//! Game-mode surface: abilities packets per mode and transition, flight
//! kept or cleared by `isInRangeOfGround`, previous game mode in Respawn,
//! and `/gamemode` feedback. Awaiting independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/level/GameType.java` `updatePlayerAbilities` 66-84: CREATIVE sets
//!   mayfly, instabuild, invulnerable and leaves `flying` alone; SPECTATOR
//!   sets mayfly, invulnerable, flying and clears instabuild; SURVIVAL and
//!   ADVENTURE clear all four.
//! - `server/level/ServerPlayerGameMode.java` `changeGameModeForPlayer`
//!   65-85: after updating abilities, `flying` is cleared when the new mode
//!   is not spectator and `isInRangeOfGround()` (95-99: nothing collides with
//!   the player's box and `getAvailableSpaceBelow(1.0) < 1.0`); then
//!   `onUpdateAbilities` and the UPDATE_GAME_MODE broadcast.
//! - `world/entity/Entity.java` `getAvailableSpaceBelow` 1212-1218: a box from
//!   `minY - 1` to `minY`; no collider → 1.0 (so exactly one block of air
//!   below the feet is "not in range"); otherwise the collide distance.
//! - `server/level/ServerPlayer.java` `setGameMode` 1945-1967 (GameEvent
//!   CHANGE_GAME_MODE, second `onUpdateAbilities`), `restoreFrom` 1795-1800
//!   (copies mode and previous mode), `createCommonSpawnInfo` 2356.
//! - `network/protocol/game/ClientboundPlayerAbilitiesPacket.java`: flags
//!   1 invulnerable, 2 flying, 4 can fly, 8 instabuild; then flying speed and
//!   walking speed (`Abilities`: 0.05 and 0.1, unchanged by game modes).
//! - `server/network/ServerGamePacketListenerImpl.java` `handlePlayerAbilities`
//!   2402-2405: `flying = packet.isFlying() && mayfly`, no reply.
//! - `server/commands/GameModeCommand.java`: unchanged mode → no message;
//!   self → `commands.gamemode.success.self`; other → the target receives
//!   `gameMode.changed` (gamerule `send_command_feedback`, default true) and
//!   the source `commands.gamemode.success.other`.
//!
//! GEOMETRY: flat world, ground surface y = 64 (blocks up to y = 63).
use super::edge_social_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

const GROUND: f64 = 64.0;

/// Every PlayerAbilities in `ev` as `(flags, fly, walk)`.
fn abilities(ev: &[Event]) -> Vec<(u8, f32, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerAbilities {
                flags,
                fly_speed,
                walk_speed,
            } => Some((flags, fly_speed, walk_speed)),
            _ => None,
        })
        .collect()
}

/// Changes `c`'s mode and returns the abilities packets the change sent,
/// asserting both copies (`changeGameModeForPlayer` and `setGameMode` each
/// call `onUpdateAbilities`) are identical, carry the default speeds and
/// that one CHANGE_GAME_MODE event with `mode` arrived.
async fn change(b: &Backend, c: &Client, name: &str, mode: u8) -> u8 {
    let m = c.mark();
    set_mode(b, c, name, mode).await;
    b.tick(1).await;
    let ev = c.events_since(m);
    let ab = abilities(&ev);
    let events: Vec<f32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event: 3, param } => Some(param),
            _ => None,
        })
        .collect();
    assert_eq!(
        events,
        vec![mode as f32],
        "one CHANGE_GAME_MODE event for mode {mode}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        ab.len(),
        2,
        "two abilities packets per change (mode {mode}):\n{}",
        fmt_events(&ev)
    );
    assert_eq!(ab[0], ab[1], "both abilities packets identical");
    assert_eq!(
        (ab[0].1, ab[0].2),
        (0.05, 0.1),
        "Abilities default flying/walking speeds are untouched by game modes"
    );
    ab[0].0
}

/// VANILLA: see module doc (`changeGameModeForPlayer` 74-76,
///   `isInRangeOfGround`, `getAvailableSpaceBelow`).
/// EXPECT: a spectator (flying) that becomes creative with its feet `h`
///   blocks above the ground keeps flying (flags 15) when `h >= 1.0` and
///   lands (flags 13) when `h < 1.0`: h = 0 → 13, 0.5 → 13, 0.99 → 13,
///   1.0 → 15, 1.01 → 15, 5 → 15.
/// DETECTS: always clearing or always keeping flight on spectator→creative,
///   an off-by-boundary range check (<= vs <), or measuring from the eyes.
async fn spectator_to_creative_at(b: &Backend, h: f64, expect: u8) {
    let name = "FlyHeight";
    let c = plain_join(b, name).await;
    b.freeze().await;
    assert_eq!(
        change(b, &c, name, 3).await,
        7,
        "PRECONDITION spectator flags"
    );
    place(b, &c, name, [0.5, GROUND + h, 0.5], h == 0.0).await;
    b.tick(1).await;
    let got = change(b, &c, name, 1).await;
    assert_eq!(
        got, expect,
        "spectator → creative with feet {h} above ground: flags"
    );
    c.assert_healthy();
}

/// VANILLA: `GameType.updatePlayerAbilities` (survival clears `flying`,
///   creative does not set it) and `handlePlayerAbilities`.
/// EXPECT: creative (13); the client starts flying 5 blocks up (server sends
///   no abilities reply); survival → 0; creative again → 13, not 15: flight
///   is not restored. Then flying 5 blocks up as creative → spectator 7 →
///   creative 15 (still airborne) → adventure 0.
/// DETECTS: echoing the client's flying request, restoring a previous
///   flight state, or clearing flight on spectator→creative mid-air.
async fn creative_flight_transitions(b: &Backend) {
    let name = "FlyState";
    let c = plain_join(b, name).await;
    b.freeze().await;
    assert_eq!(change(b, &c, name, 1).await, 13, "survival → creative");
    let m = c.mark();
    c.send(out::player_abilities(true));
    b.quiet().await;
    b.tick(1).await;
    assert!(
        abilities(&c.events_since(m)).is_empty(),
        "handlePlayerAbilities sends no reply"
    );
    place(b, &c, name, [0.5, GROUND + 5.0, 0.5], false).await;
    assert_eq!(
        change(b, &c, name, 0).await,
        0,
        "flying creative → survival"
    );
    assert_eq!(
        change(b, &c, name, 1).await,
        13,
        "survival → creative: flight not restored"
    );
    c.send(out::player_abilities(true));
    b.quiet().await;
    b.tick(1).await;
    assert_eq!(
        change(b, &c, name, 3).await,
        7,
        "flying creative → spectator"
    );
    assert_eq!(
        change(b, &c, name, 1).await,
        15,
        "airborne spectator → creative keeps flying"
    );
    assert_eq!(
        change(b, &c, name, 2).await,
        0,
        "flying creative → adventure"
    );
    c.assert_healthy();
}

/// Kills `c` in place. Stock: console `kill` (`KillCommand`,
/// "Killed <name>"). SmolMC: health 1 (`fixture_vitals`) and a
/// client-reported 4-block fall (`LivingEntity.calculateFallDamage`:
/// floor(4 - 3) = 1). Waits for SetHealth 0.
async fn kill(b: &Backend, c: &Client, name: &str) {
    match b {
        Backend::Stock(s) => {
            s.run(&format!("kill {name}"), &format!("Killed {name}"))
                .await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => {
            s.fixture_vitals(c, 1.0, 17, 0.0, 0.0).await;
            let p = c.position();
            for (dy, ground) in [
                (4.0, false),
                (3.0, false),
                (2.0, false),
                (1.0, false),
                (0.0, true),
            ] {
                let q = [p[0], p[1] + dy, p[2]];
                c.st().position = Some(q);
                c.send_all(vec![out::move_pos(q, ground), out::client_tick_end()]);
                s.settle().await;
                s.tick(1).await;
            }
        }
    }
    b.until(c, 20, "death (SetHealth 0)", |st| {
        st.health.is_some_and(|h| h.0 <= 0.0)
    })
    .await;
}

/// PERFORM_RESPAWN, then ServerboundPlayerLoaded; returns the events.
async fn respawn(b: &Backend, c: &Client) -> Vec<Event> {
    let m = c.mark();
    c.send(out::client_command(0));
    b.quiet().await;
    b.until(c, 20, "Respawn", |st| {
        st.events[m..].iter().any(|e| e.id == cb::RESPAWN)
    })
    .await;
    c.send(out::player_loaded());
    b.quiet().await;
    b.tick(2).await;
    c.events_since(m)
}

/// VANILLA: `PlayerList.respawn` 416-451 → `ServerPlayer.restoreFrom`
///   (mode and previous mode copied) → `ClientboundRespawnPacket(
///   createCommonSpawnInfo)`: previous mode is `Optional.ofNullable` of
///   `ServerPlayerGameMode.previousGameModeForPlayer` (decoded -1 when
///   absent).
/// EXPECT: `path` modes applied in order before death; the Respawn carries
///   (`mode`, `prev`); the last abilities after respawn have `flags`; no
///   CHANGE_GAME_MODE event accompanies the respawn.
/// DETECTS: resetting the mode or previous mode on respawn, reporting the
///   current mode as previous, a spurious GameEvent.
async fn respawn_previous_mode(b: &Backend, path: &[u8], mode: i8, prev: i8) {
    let name = "Respawner";
    let c = plain_join(b, name).await;
    b.freeze().await;
    for &m in path {
        change(b, &c, name, m).await;
    }
    kill(b, &c, name).await;
    let ev = respawn(b, &c).await;
    let r = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::Respawn {
                game_mode,
                prev_game_mode,
                ..
            } => Some((game_mode, prev_game_mode)),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        r,
        (mode, prev),
        "Respawn (game mode, previous) after {path:?}"
    );
    assert_eq!(
        abilities(&ev).last().map(|a| a.0),
        Some(0),
        "abilities after respawn ({mode})"
    );
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::GameEvent { event: 3, .. })),
        "respawn sends no CHANGE_GAME_MODE:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `GameModeCommand.logGamemodeChange`/`setMode` (module doc).
/// EXPECT: `/gamemode creative` → `commands.gamemode.success.self
///   [gameMode.creative]`; repeated → no message and no abilities; `/gamemode
///   adventure GmTarget` → the target gets `gameMode.changed
///   [gameMode.adventure]`, the operator `commands.gamemode.success.other
///   [GmTarget,gameMode.adventure]`; `/gamemode adventure @a` changes only
///   the operator (target unchanged, nothing sent to it) and replies
///   `success.self`.
/// DETECTS: feedback for unchanged modes, missing target notification,
///   re-sending to players already in the mode.
async fn gamemode_command_feedback(b: &Backend) {
    let op = op_join(b, OP).await;
    let ev = cmd(
        b,
        &op,
        "gamemode creative",
        "commands.gamemode.success.self",
    )
    .await;
    assert_eq!(
        args(&feedback(&ev, "commands.gamemode.success.self")),
        vec!["gameMode.creative".to_string()]
    );
    let ev = silent(b, &op, OP, "gamemode creative").await;
    assert!(
        abilities(&ev).is_empty(),
        "unchanged mode sends no abilities"
    );
    let t = plain_join(b, "GmTarget").await;
    let mt = t.mark();
    let ev = cmd(
        b,
        &op,
        "gamemode adventure GmTarget",
        "commands.gamemode.success.other",
    )
    .await;
    let fb = feedback(&ev, "commands.gamemode.success.other");
    assert_eq!(
        args(&fb),
        vec!["GmTarget".to_string(), "gameMode.adventure".to_string()]
    );
    let tev = t.events_since(mt);
    let notice = feedback(&tev, "gameMode.changed");
    assert_eq!(args(&notice), vec!["gameMode.adventure".to_string()]);
    let mt = t.mark();
    let ev = cmd(
        b,
        &op,
        "gamemode adventure @a",
        "commands.gamemode.success.self",
    )
    .await;
    assert_eq!(
        args(&feedback(&ev, "commands.gamemode.success.self")),
        vec!["gameMode.adventure".to_string()]
    );
    assert!(
        chats(&ev)
            .iter()
            .all(|t| !key_matches(t, "commands.gamemode.success.other")),
        "the target already in adventure is not reported"
    );
    b.tick(1).await;
    let tev = t.events_since(mt);
    assert!(
        abilities(&tev).is_empty() && chats(&tev).is_empty(),
        "nothing sent to a player already in the mode:\n{}",
        fmt_events(&tev)
    );
    op.assert_healthy();
    t.assert_healthy();
}

social_cases! {
    spectator_to_creative_on_ground_lands: spectator_to_creative_at(0.0, 13);
    spectator_to_creative_half_block_up_lands: spectator_to_creative_at(0.5, 13);
    spectator_to_creative_0_99_up_lands: spectator_to_creative_at(0.99, 13);
    spectator_to_creative_exactly_1_up_keeps_flying: spectator_to_creative_at(1.0, 15);
    spectator_to_creative_1_01_up_keeps_flying: spectator_to_creative_at(1.01, 15);
    spectator_to_creative_5_up_keeps_flying: spectator_to_creative_at(5.0, 15);
    creative_flight_not_restored_and_kept_midair: creative_flight_transitions();
    respawn_previous_mode_absent_on_first_death: respawn_previous_mode(&[], 0, -1);
    respawn_previous_mode_creative_after_switch_back: respawn_previous_mode(&[1, 0], 0, 1);
    respawn_previous_mode_survival_in_adventure: respawn_previous_mode(&[2], 2, 0);
    gamemode_command_self_other_unchanged_feedback: gamemode_command_feedback();
}
