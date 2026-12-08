//! Respawn packet contents and order, respawn position and radius, corpse
//! replacement, game-mode retention, effects, death screen, and the
//! death-related statistics. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   `handleClientCommand` PERFORM_RESPAWN: ignored while health > 0;
//!   else `PlayerList.respawn(player, false, KILLED)`,
//!   `restartClientLoadTimerAfterRespawn`. REQUEST_STATS →
//!   `ServerStatsCounter.sendStats` (dirty stats only).
//! - `server/players/PlayerList.java` `respawn`: `findRespawnPosition
//!   AndUseSpawnBlock`, `removePlayerImmediately(old, KILLED)`, new
//!   `ServerPlayer` with the old id (`setId`), `restoreFrom(old, false)`,
//!   `snapTo(pos, yRot, xRot)`, then in order: Respawn(`createCommonSpawnInfo`,
//!   dataToKeep 0), `teleport` (PlayerPosition), SetDefaultSpawnPosition,
//!   ChangeDifficulty, SetExperience(progress, total, level),
//!   `sendActivePlayerEffects` (the new player has none), ...
//! - `server/level/ServerPlayer.java` `restoreFrom(old, false)`: game mode
//!   and previous game mode copied; health = max; inventory/XP only with
//!   KEEP_INVENTORY; effects NOT copied; last death location copied.
//!   `createCommonSpawnInfo`: dimension type, dimension, obfuscated seed,
//!   game mode, `Optional.ofNullable(previous)`, isDebug, isFlat, last
//!   death location, portal cooldown, sea level. `die`: `resetStat`
//!   TIME_SINCE_DEATH and TIME_SINCE_REST, `awardStat(DEATHS)`,
//!   `setLastDeathLocation(level.dimension(), blockPosition())`.
//!   `doTick`: PLAY_TIME and TOTAL_WORLD_TIME every tick; TIME_SINCE_DEATH
//!   only while `isAlive()`; TIME_SINCE_REST while not sleeping (dead or
//!   alive).
//! - `world/level/portal/TeleportTransition.java` `createDefault`: position
//!   `atBottomCenterOf(adjustSpawnLocation(level, respawnData.pos()))`,
//!   rotation = respawn data yaw/pitch. `server/level/PlayerSpawnFinder.java`
//!   `findSpawn`: radius = `max(0, respawn_radius)` (default 10,
//!   `GameRules.RESPAWN_RADIUS`); candidates `spawn + delta - radius`, delta in
//!   [0, 2r]; radius 0 → the spawn column itself.
//! - `world/level/gamerules/GameRules.java` IMMEDIATE_RESPAWN default false:
//!   the server never respawns a dead player on its own.
//! - `stats/Stats.java` custom stat registration order: play_time 1,
//!   total_world_time 2, time_since_death 3, time_since_rest 4, deaths 32;
//!   `Stats.CUSTOM` is stat type 8 (as decoded in `pvp_statistics.rs`).

use std::collections::BTreeMap;

use super::edge_death_common::*;
use super::pvp_layers::hit;
use super::pvp_support::{begin_exact, end_exact, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;

/// Kills D with one punch from A (D weakened to 1 HP first). Returns the
/// tick-independent block position D died at.
async fn kill_d(b: &Backend, a: &Client, d: &Client) {
    weaken(b, a, d, DEFENDER, 1.0).await;
    hit(b, a, d).await;
    assert_health(d, 0.0, "PRECONDITION lethal punch");
}

fn login_info(c: &Client) -> SpawnInfo {
    let st = c.st();
    let e = st
        .events
        .iter()
        .find(|e| e.id == vanilla::play_cb::LOGIN)
        .expect("Login packet");
    login_spawn_info(&e.raw)
}
fn respawns(ev: &[Event]) -> Vec<(SpawnInfo, i8)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::RESPAWN)
        .map(|e| respawn_packet(&e.raw))
        .collect()
}

/// VANILLA: Respawn's `CommonPlayerSpawnInfo` is built from the same level
///   as Login's, so dimension type, dimension, obfuscated seed, isDebug,
///   isFlat and sea level are equal; game mode survival (0) is kept; the
///   previous game mode was never set (None, `OPTIONAL_VAR_INT` 0); the
///   last death location is (Login's dimension, D's block (2, 64, 0));
///   portal cooldown 0; dataToKeep 0.
/// EXPECT: exactly that, compared field by field with D's own Login.
/// DETECTS: previous game mode encoded as survival, a different seed or
///   flat flag after respawn, kept-data flags on a death respawn, missing
///   death location.
async fn spawn_info_matches_login(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    kill_d(b, &a, &d).await;
    let login = login_info(&d);
    let ev = respawn(b, &d).await;
    let want = SpawnInfo {
        previous: None,
        death: Some((login.dimension.clone(), [2, 64, 0])),
        portal_cooldown: 0,
        ..login.clone()
    };
    assert_eq!(respawns(&ev), vec![(want, 0)], "Respawn vs Login {login:?}");
    d.assert_healthy();
}

/// VANILLA: `PlayerList.respawn` sends Respawn, PlayerPosition,
///   SetDefaultSpawnPosition, ChangeDifficulty, SetExperience in this order
///   (other packets may follow or interleave later).
/// EXPECT: the first occurrence of each of these five packets after the
///   request is in that order.
/// DETECTS: teleporting before the Respawn (the client would discard it),
///   missing difficulty/spawn/experience resync.
async fn respawn_packet_order(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    kill_d(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    use vanilla::play_cb as cb;
    let wanted = [
        cb::RESPAWN,
        cb::PLAYER_POSITION,
        cb::SET_DEFAULT_SPAWN_POSITION,
        cb::CHANGE_DIFFICULTY,
        cb::SET_EXPERIENCE,
    ];
    let mut firsts: Vec<(usize, i32)> = wanted
        .iter()
        .filter_map(|id| ev.iter().position(|e| e.id == *id).map(|i| (i, *id)))
        .collect();
    firsts.sort();
    let order: Vec<i32> = firsts.into_iter().map(|(_, id)| id).collect();
    assert_eq!(
        order,
        wanted.to_vec(),
        "first-occurrence order of respawn packets:\n{}",
        quiet(&ev)
    );
    d.assert_healthy();
}

/// VANILLA: without KEEP_INVENTORY the new player has no experience:
///   SetExperience(progress 0.0, total 0, level 0).
/// EXPECT: the first SetExperience after the request is (0.0, level 0,
///   total 0).
/// DETECTS: no experience resync after respawn, carried-over experience.
async fn respawn_experience_zero(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    kill_d(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    let xp = ev.iter().find_map(|e| match e.pkt {
        Cb::Experience {
            progress,
            level,
            total,
        } => Some((progress, level, total)),
        _ => None,
    });
    assert_eq!(
        xp,
        Some((0.0, 0, 0)),
        "SetExperience after respawn:\n{}",
        quiet(&ev)
    );
    d.assert_healthy();
}

/// Respawn position and rotation relative to the world spawn.
/// VANILLA: `PlayerSpawnFinder.findSpawn` with radius r → block (sx + dx,
///   surface, sz + dz), |dx|, |dz| <= r, position `atBottomCenterOf` (x and z
///   end in .5), rotation from `RespawnData` (yaw, pitch of
///   SetDefaultSpawnPosition). The flat preset's surface is y = 64.
/// EXPECT: radius 10 (vanilla default; set explicitly on stock, whose
///   reference script starts at 0): within ±10 blocks; radius 0 (`/gamerule
///   respawn_radius 0`): exactly (sx + 0.5, 64, sz + 0.5).
/// DETECTS: ignoring respawn_radius, respawning at the death point, a
///   rotation not taken from the respawn data, off-centre positions.
async fn respawn_position(b: &Backend, radius: i32) {
    let (a, d) = duelists(b, &[], &[]).await;
    match b {
        // `scripts/vanilla_likeness/reference_server.py` already set the
        // stock rule to 0, and `GameRuleCommand.setRule` rejects an
        // unchanged value (`commands.gamerule.not_set`): query it instead.
        Backend::Stock(s) if radius == 0 => {
            let q = s
                .run("gamerule respawn_radius", "is currently set to")
                .await;
            assert!(
                q.trim_end().ends_with(" 0"),
                "PRECONDITION stock respawn_radius 0: {q}"
            );
        }
        Backend::SmolMc(_) if radius == 10 => {}
        _ => gamerule(b, &a, "respawn_radius", &radius.to_string()).await,
    }
    kill_d(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    let (_, spawn, syaw, spitch) = last_default_spawn(&ev)
        .unwrap_or_else(|| panic!("SetDefaultSpawnPosition after respawn:\n{}", quiet(&ev)));
    let tp = ev.iter().find_map(|e| match e.pkt {
        Cb::PlayerPosition {
            pos,
            yaw,
            pitch,
            relatives,
            ..
        } => Some((pos, yaw, pitch, relatives)),
        _ => None,
    });
    let (pos, yaw, pitch, relatives) =
        tp.unwrap_or_else(|| panic!("PlayerPosition after respawn:\n{}", quiet(&ev)));
    assert_eq!(relatives, 0, "absolute respawn teleport");
    assert_eq!(
        (yaw, pitch),
        (syaw, spitch),
        "respawn rotation = respawn data rotation"
    );
    assert_eq!(pos[1], 64.0, "flat surface");
    let (bx, bz) = (pos[0] - 0.5, pos[2] - 0.5);
    assert!(
        bx.fract() == 0.0 && bz.fract() == 0.0,
        "bottom-centre position {pos:?}"
    );
    let (dx, dz) = (bx as i32 - spawn[0], bz as i32 - spawn[2]);
    assert!(
        dx.abs() <= radius && dz.abs() <= radius,
        "respawn {pos:?} vs spawn {spawn:?}: offset ({dx}, {dz}) beyond radius {radius}"
    );
    d.assert_healthy();
}
async fn respawn_default_radius(b: &Backend) {
    respawn_position(b, 10).await;
}
async fn respawn_radius_zero(b: &Backend) {
    respawn_position(b, 0).await;
}

/// VANILLA: a respawn 5 ticks after death (before `tickDeath` reaches 20):
///   `removePlayerImmediately(old, KILLED)` removes the corpse for
///   observers (RemoveEntities, no entity event 60), and the new player
///   with the SAME entity id (`setId(old.getId())`) is added again at the
///   respawn position.
/// EXPECT: A sees RemoveEntities containing D's id, then AddEntity(D's id,
///   type player) at D's respawn PlayerPosition, and no EntityEvent(D, 60).
/// DETECTS: new entity ids on respawn (observers lose track), ghost corpses,
///   the despawn animation on an early respawn.
async fn early_respawn_replaces_corpse(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    let id = d.entity();
    let (am, dm) = (a.mark(), d.mark());
    // Stock players tick in real time while frozen; the exact driver makes
    // "5 ticks after death" exact (otherwise `tickDeath` could remove the
    // corpse first).
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(id), out::client_tick_end()]).await;
    ticks_exact(b, 5).await;
    send_exact(b, &d, vec![out::client_command(0)]).await;
    ticks_exact(b, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    d.send(out::player_loaded());
    b.quiet().await;
    let dev = d.events_since(dm);
    assert!(
        dev.iter()
            .any(|e| matches!(e.pkt, Cb::Health { health, .. } if health == 0.0)),
        "PRECONDITION lethal punch:\n{}",
        quiet(&dev)
    );
    let respawns_n = dev
        .iter()
        .filter(|e| e.id == vanilla::play_cb::RESPAWN)
        .count();
    assert_eq!(respawns_n, 1, "PRECONDITION one Respawn");
    let respawn_pos = dev
        .iter()
        .skip_while(|e| e.id != vanilla::play_cb::RESPAWN)
        .find_map(|e| match e.pkt {
            Cb::PlayerPosition { pos, .. } => Some(pos),
            _ => None,
        });
    let ev = a.events_since(am);
    let died = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::EntityEvent { id: i, event: 3 } if i == id));
    let removed = ev
        .iter()
        .position(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)));
    let player = vanilla::entity_type("player");
    let added: Vec<(usize, [f64; 3])> = ev
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match e.pkt {
            Cb::AddEntity {
                id: eid, kind, pos, ..
            } if eid == id && kind == player => Some((i, pos)),
            _ => None,
        })
        .collect();
    assert!(
        died.is_some() && removed > died,
        "death event then corpse removal for observers:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        added.len(),
        1,
        "one AddEntity with the old id:\n{}",
        quiet(&ev)
    );
    assert!(Some(added[0].0) > removed, "AddEntity after RemoveEntities");
    assert_eq!(
        Some(added[0].1),
        respawn_pos,
        "observer sees the respawn position"
    );
    assert!(
        !entity_events(&ev, id).contains(&60),
        "no poof event on an early respawn"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: two PERFORM_RESPAWN in one handling gap: the first respawns
///   (health 20), the second sees `getHealth() > 0` and returns.
/// EXPECT: exactly one Respawn packet.
/// DETECTS: double respawn (two new players, two teleports).
async fn double_respawn_request(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    kill_d(b, &a, &d).await;
    let m = d.mark();
    d.send_all(vec![out::client_command(0), out::client_command(0)]);
    b.quiet().await;
    b.tick_bulk(3).await;
    let n = d
        .events_since(m)
        .iter()
        .filter(|e| e.id == vanilla::play_cb::RESPAWN)
        .count();
    assert_eq!(n, 1, "Respawn packets:\n{}", quiet(&d.events_since(m)));
    d.assert_healthy();
}

/// VANILLA: `restoreFrom(old, false)` does not copy effects and
///   `sendActivePlayerEffects` sends the new player's (none).
/// EXPECT: after D dies with Speed I and respawns, no UpdateMobEffect for
///   D's entity id arrives.
/// DETECTS: effects surviving death.
async fn effects_cleared_on_respawn(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    super::pvp_layers::effect(b, &d, DEFENDER, "speed", 0).await;
    kill_d(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    b.tick_bulk(5).await;
    let ev = [ev, d.events_since(d.mark())].concat();
    let id = d.entity();
    let upd: Vec<_> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::UpdateMobEffect { id: t, .. } if t == id))
        .collect();
    assert!(upd.is_empty(), "effects re-sent after respawn: {upd:?}");
    d.assert_healthy();
}

/// VANILLA: IMMEDIATE_RESPAWN defaults to false and nothing on the server
///   respawns a dead player without PERFORM_RESPAWN (the death screen
///   waits for the client).
/// EXPECT: no Respawn within 100 ticks of death; health stays 0.
/// DETECTS: automatic server-side respawns.
async fn no_respawn_without_request(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let m = d.mark();
    kill_d(b, &a, &d).await;
    b.tick_bulk(100).await;
    assert_eq!(
        d.events_since(m)
            .iter()
            .filter(|e| e.id == vanilla::play_cb::RESPAWN)
            .count(),
        0
    );
    assert_health(&d, 0.0, "still dead");
    d.assert_healthy();
}

/// VANILLA: `restoreFrom` copies `gameMode.getGameModeForPlayer()` and the
///   previous mode; D switched survival → adventure, so Respawn carries
///   game type 2 and previous Some(0).
/// EXPECT: Respawn game type 2, previous Some(0).
/// DETECTS: game mode reset to the server default on respawn.
async fn adventure_kept(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    match b {
        Backend::SmolMc(s) => s.fixture_game_mode(&d, 2).await,
        Backend::Stock(s) => {
            s.gamemode("adventure", DEFENDER).await;
            b.tick_bulk(2).await;
        }
    }
    kill_d(b, &a, &d).await;
    let ev = respawn(b, &d).await;
    let got: Vec<(i32, Option<i32>)> = respawns(&ev)
        .into_iter()
        .map(|(i, _)| (i.game_type, i.previous))
        .collect();
    assert_eq!(got, vec![(2, Some(0))]);
    d.assert_healthy();
}

/// `ClientboundAwardStatsPacket` after REQUEST_STATS, as (type, stat) → value.
fn stats_in(ev: &[Event]) -> BTreeMap<(i32, i32), i32> {
    let p = ev
        .iter()
        .find(|e| e.id == vanilla::play_cb::AWARD_STATS)
        .expect("AwardStats reply");
    let mut r = Rd::new(&p.raw);
    let n = r.varint().unwrap();
    let mut m = BTreeMap::new();
    for _ in 0..n {
        let k = (r.varint().unwrap(), r.varint().unwrap());
        m.insert(k, r.varint().unwrap());
    }
    m
}
const CUSTOM: i32 = 8;
const TIME_SINCE_DEATH: (i32, i32) = (CUSTOM, 3);
const TIME_SINCE_REST: (i32, i32) = (CUSTOM, 4);
const DEATHS: (i32, i32) = (CUSTOM, 32);

/// VANILLA: death resets time_since_death and time_since_rest to 0 and
///   adds 1 death. During 10 dead ticks only time_since_rest grows (the
///   dead player is not alive); after the respawn both grow for 7 ticks.
/// EXPECT: stats requested 7 ticks after the respawn: deaths 1,
///   time_since_death 7, time_since_rest 17.
/// DETECTS: no reset at death, time_since_death counting while dead,
///   time_since_rest paused while dead, stats reset by the respawn.
/// LIMITS: stock uses the exact player-tick driver.
async fn death_statistics(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    let m = d.mark();
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 10).await;
    send_exact(b, &d, vec![out::client_command(0)]).await;
    ticks_exact(b, 7).await;
    send_exact(b, &d, vec![out::client_command(1)]).await;
    settle_exact(b).await;
    end_exact(b).await;
    b.until(&d, 5, "AwardStats", |st| {
        st.events[m..]
            .iter()
            .any(|e| e.id == vanilla::play_cb::AWARD_STATS)
    })
    .await;
    let s = stats_in(&d.events_since(m));
    let got = (
        s.get(&DEATHS).copied(),
        s.get(&TIME_SINCE_DEATH).copied(),
        s.get(&TIME_SINCE_REST).copied(),
    );
    assert_eq!(
        got,
        (Some(1), Some(7), Some(17)),
        "(deaths, time_since_death, time_since_rest); all stats {s:?}"
    );
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $f:ident)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            $f(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $f(&b).await;
        }
    )*};
}

cases! {
    (respawn_spawn_info_matches_login, stock_respawn_spawn_info_matches_login, spawn_info_matches_login),
    (respawn_packet_order_vanilla, stock_respawn_packet_order_vanilla, respawn_packet_order),
    (respawn_experience_zeroed, stock_respawn_experience_zeroed, respawn_experience_zero),
    (respawn_within_default_radius_10, stock_respawn_within_default_radius_10, respawn_default_radius),
    (respawn_radius_zero_exact_spawn, stock_respawn_radius_zero_exact_spawn, respawn_radius_zero),
    (early_respawn_replaces_corpse_same_id, stock_early_respawn_replaces_corpse_same_id, early_respawn_replaces_corpse),
    (double_respawn_request_one_respawn, stock_double_respawn_request_one_respawn, double_respawn_request),
    (effects_not_kept_after_death, stock_effects_not_kept_after_death, effects_cleared_on_respawn),
    (dead_player_not_respawned_without_request, stock_dead_player_not_respawned_without_request, no_respawn_without_request),
    (adventure_mode_kept_after_respawn, stock_adventure_mode_kept_after_respawn, adventure_kept),
    (death_resets_time_since_death_not_rest, stock_death_resets_time_since_death_not_rest, death_statistics),
}
