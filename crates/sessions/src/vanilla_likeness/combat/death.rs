//! Death by melee, death feedback and respawn.
//!
//! VANILLA:
//! - `LivingEntity.hurtServer`: when dead after the hit (and no totem):
//!   `makeSound(getDeathSound())` (entity.player.death via `Player.playSound`,
//!   victim excluded) then `die(source)`; no hurt sound.
//! - `ServerPlayer.die`: SHOW_DEATH_MESSAGES (default true) →
//!   `ClientboundPlayerCombatKillPacket(id, CombatTracker.getDeathMessage())`
//!   to the victim and `broadcastSystemMessage(deathMessage, false)` to all;
//!   message = `DamageSource.getLocalizedDeathMessage`:
//!   `translatable("death.attack.player", victim.getDisplayName(), killer.getDisplayName())`
//!   (player_attack msgId "player"; killer holds no named item);
//!   `dropAllDeathLoot` → `Player.dropEquipment`: KEEP_INVENTORY default false →
//!   `inventory.dropAll()`; `broadcastEntityEvent(this, 3)` (trackers and self);
//!   `connection.markClientUnloadedAfterDeath()` (→ `hasClientLoaded()` false:
//!   attacks from the dead player are ignored, and `ServerPlayer.isInvulnerableTo`
//!   is true for hits on it).
//! - `LivingEntity.tickDeath`: deathTime ≥ 20 → entity event 60 and
//!   `remove(KILLED)`.
//! - `handleClientCommand(PERFORM_RESPAWN)`: ignored while health > 0;
//!   otherwise `PlayerList.respawn(player, false, KILLED)` →
//!   `ClientboundRespawnPacket(createCommonSpawnInfo, dataToKeep 0)` with the
//!   last death location, a teleport, a fresh player (health 20, food 20,
//!   saturation 5.0, `FoodData` defaults); `restartClientLoadTimerAfterRespawn`:
//!   not loaded until ServerboundPlayerLoaded or 60 ticks.
use super::*;

/// B at 1 health, killed by A's punch. Returns (A mark, B mark) taken
/// before the killing blow.
async fn kill_b(f: &Fight) -> (usize, usize) {
    f.s.fixture_vitals(&f.b, 1.0, 20, 5.0, 0.0).await;
    let m = (f.a.mark(), f.b.mark());
    f.a_hits(f.b.entity()).await;
    m
}

/// VANILLA: health 1 − 1 → `setHealth(0)` → SetHealth(0.0, ...).
/// EXPECT: B's last health is 0.
/// DETECTS: lethal hits clamped above 0.
#[tokio::test(start_paused = true)]
async fn lethal_hit_sets_health_zero() {
    let f = duel(None, &[]).await;
    kill_b(&f).await;
    assert_health(&f.b, 0.0, "after a lethal punch");
}

/// VANILLA: PlayerCombatKill(B, death.attack.player[B, A]) to the victim.
/// EXPECT: exactly one such packet at B.
/// DETECTS: generic death message, wrong argument order, missing packet.
#[tokio::test(start_paused = true)]
async fn combat_kill_packet_message() {
    let f = duel(None, &[]).await;
    let (_, mb) = kill_b(&f).await;
    let got: Vec<_> =
        f.b.events_since(mb)
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::PlayerCombatKill { id, message } => Some((
                    *id,
                    message.translate_key().map(str::to_owned),
                    message.plain(),
                )),
                _ => None,
            })
            .collect();
    assert_eq!(
        got,
        vec![(
            f.b.entity(),
            Some("death.attack.player".to_string()),
            "death.attack.player[B,A]".to_string()
        )]
    );
}

/// VANILLA: the death message is broadcast as system chat (overlay false).
/// EXPECT: A receives SystemChat death.attack.player[B,A] once.
/// DETECTS: death messages not broadcast, sent as action bar.
#[tokio::test(start_paused = true)]
async fn death_message_broadcast_to_others() {
    let f = duel(None, &[]).await;
    let (ma, _) = kill_b(&f).await;
    let got: Vec<_> =
        f.a.events_since(ma)
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::SystemChat { text, overlay }
                    if text
                        .translate_key()
                        .is_some_and(|k| k.starts_with("death.")) =>
                {
                    Some((text.plain(), *overlay))
                }
                _ => None,
            })
            .collect();
    assert_eq!(got, vec![("death.attack.player[B,A]".to_string(), false)]);
}

/// VANILLA: `broadcastSystemMessage` reaches every player, the victim too.
/// EXPECT: B receives the same SystemChat once.
/// DETECTS: victim excluded from its own death broadcast.
#[tokio::test(start_paused = true)]
async fn death_message_also_in_victim_chat() {
    let f = duel(None, &[]).await;
    let (_, mb) = kill_b(&f).await;
    let got: Vec<_> =
        f.b.events_since(mb)
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::SystemChat { text, overlay }
                    if text
                        .translate_key()
                        .is_some_and(|k| k.starts_with("death.")) =>
                {
                    Some((text.plain(), *overlay))
                }
                _ => None,
            })
            .collect();
    assert_eq!(got, vec![("death.attack.player[B,A]".to_string(), false)]);
}

/// VANILLA: `broadcastEntityEvent(this, 3)` → trackers and self.
/// EXPECT: both A and B receive EntityEvent(B, 3) once.
/// DETECTS: no death animation for observers or for the victim.
#[tokio::test(start_paused = true)]
async fn death_entity_event_three() {
    let f = duel(None, &[]).await;
    let (ma, mb) = kill_b(&f).await;
    let bid = f.b.entity();
    assert_eq!(
        entity_events(&f.a.events_since(ma), bid)
            .iter()
            .filter(|e| **e == 3)
            .count(),
        1,
        "at A:\n{}",
        quiet(&f.a.events_since(ma))
    );
    assert_eq!(
        entity_events(&f.b.events_since(mb), bid)
            .iter()
            .filter(|e| **e == 3)
            .count(),
        1,
        "at B:\n{}",
        quiet(&f.b.events_since(mb))
    );
}

/// VANILLA: lethal hit plays entity.player.death (PLAYERS, 1, 1, at B) and
///   not entity.player.hurt.
/// EXPECT: A hears the death sound once and no hurt sound.
/// DETECTS: hurt sound on a killing blow, missing death sound.
#[tokio::test(start_paused = true)]
async fn lethal_hit_plays_death_not_hurt_sound() {
    let f = duel(None, &[]).await;
    let (ma, _) = kill_b(&f).await;
    let s = sounds(&f.a.events_since(ma));
    let death: Vec<_> = s
        .iter()
        .filter(|s| s.name == "entity.player.death")
        .map(|s| (s.source, s.pos, s.volume, s.pitch))
        .collect();
    assert_eq!(
        death,
        vec![(SRC_PLAYERS, sound_pos(B_POS), 1.0, 1.0)],
        "death sound; all {s:?}"
    );
    assert!(
        !s.iter().any(|s| s.name == "entity.player.hurt"),
        "no hurt sound on a lethal hit: {s:?}"
    );
}

/// VANILLA: the full-damage branch broadcasts the DamageEvent before `die`.
/// EXPECT: A receives DamageEvent(B, player_attack, A, A).
/// DETECTS: killing blows without hurt feedback.
#[tokio::test(start_paused = true)]
async fn lethal_hit_still_sends_damage_event() {
    let f = duel(None, &[]).await;
    let (ma, _) = kill_b(&f).await;
    let a = f.a.entity();
    assert_eq!(
        damage_events(&f.a.events_since(ma), f.b.entity()),
        vec![(player_attack_type(&f.a), a, a, None)]
    );
}

/// VANILLA: KEEP_INVENTORY default false → `Inventory.dropAll` drops each
///   stack as an item entity (`ItemEntity.DATA_ITEM`, index 8).
/// EXPECT: A sees an item entity carrying 5x dirt.
/// DETECTS: keep-inventory by default (product policy), lost items.
#[tokio::test(start_paused = true)]
async fn death_drops_inventory() {
    let f = duel(None, &[(HOTBAR0, "dirt", 5)]).await;
    kill_b(&f).await;
    f.s.tick(3).await;
    let item = vanilla::entity_type("item");
    let stacks: Vec<String> =
        f.a.st()
            .entities
            .values()
            .filter(|e| e.kind == item)
            .filter_map(|e| match e.meta.get(&8) {
                Some(MetaValue::Stack(s)) => Some(s.show()),
                _ => None,
            })
            .collect();
    assert!(
        stacks.contains(&"5xdirt".to_string()),
        "dropped item entities seen by A: {stacks:?}"
    );
}

/// VANILLA: dead player's entity removed 20 ticks after death
///   (`tickDeath`, after entity event 60).
/// EXPECT: A receives EntityEvent(B, 60) and RemoveEntities([.., B, ..])
///   exactly 20 ticks after the death event.
/// DETECTS: corpses removed immediately or never.
#[tokio::test(start_paused = true)]
async fn dead_player_removed_after_twenty_ticks() {
    let f = duel(None, &[]).await;
    let (ma, _) = kill_b(&f).await;
    f.s.tick(25).await;
    let bid = f.b.entity();
    let ev = f.a.events_since(ma);
    let died = ev
        .iter()
        .find(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 3 } if id == bid))
        .map(|e| e.tick)
        .expect("death event");
    let poof = ev
        .iter()
        .find(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 60 } if id == bid))
        .map(|e| e.tick);
    let removed = ev
        .iter()
        .find(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&bid)))
        .map(|e| e.tick);
    assert_eq!(
        (poof.map(|t| t - died), removed.map(|t| t - died)),
        (Some(20), Some(20)),
        "ticks after death:\n{}",
        quiet(&ev)
    );
}

/// VANILLA: a dead player's connection is not loaded → `handleAttack` returns.
/// EXPECT: A stays at 20 after dead B attacks it.
/// DETECTS: attacks from beyond the grave.
#[tokio::test(start_paused = true)]
async fn dead_player_cannot_attack() {
    let f = duel(None, &[]).await;
    kill_b(&f).await;
    f.s.tick(10).await;
    f.b.send(out::attack(f.a.entity()));
    f.s.tick(2).await;
    assert_health(&f.a, 20.0, "A after the dead B attacked");
}

/// VANILLA: hitting the dead (not yet removed) player: `isInvulnerableTo` is
///   true (`!connection.hasClientLoaded()`), so `hurtServer` is false →
///   PLAYER_ATTACK_NODAMAGE.
/// EXPECT: A hears nodamage and no DamageEvent for B.
/// DETECTS: corpses taking hits.
#[tokio::test(start_paused = true)]
async fn attacking_dead_player_plays_nodamage() {
    let f = duel(None, &[]).await;
    kill_b(&f).await;
    f.s.tick(10).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let ev = f.a.events_since(m);
    assert!(
        has_sound(&ev, "entity.player.attack.nodamage"),
        "sounds {:?}",
        sound_names(&ev)
    );
    assert!(damage_events(&ev, f.b.entity()).is_empty());
}

/// Raw ClientboundRespawnPacket: CommonPlayerSpawnInfo (dimensionType
/// VarInt, dimension, seed, gameType, previousGameType, isDebug, isFlat,
/// lastDeathLocation Optional<GlobalPos>, portalCooldown, seaLevel) +
/// dataToKeep byte. Returns (dimension, game mode, death location, keep).
fn respawn_fields(raw: &[u8]) -> (String, i32, Option<(String, [i32; 3])>, i8) {
    let mut r = crate::vanilla_likeness::harness::codec::Rd::new(raw);
    r.varint().unwrap();
    let dim = r.identifier().unwrap();
    r.i64().unwrap();
    let gm = r.varint().unwrap();
    r.varint().unwrap();
    r.bool().unwrap();
    r.bool().unwrap();
    let loc = if r.bool().unwrap() {
        Some((r.identifier().unwrap(), r.block_pos().unwrap()))
    } else {
        None
    };
    r.varint().unwrap();
    r.varint().unwrap();
    (dim, gm, loc, r.i8().unwrap())
}

async fn respawn_b(f: &Fight) -> usize {
    f.s.tick(5).await;
    let m = f.b.mark();
    f.b.send(out::client_command(0));
    f.s.tick(3).await;
    m
}

/// VANILLA: `PlayerList.respawn` builds the Respawn packet from the live
///   level — `createCommonSpawnInfo(player.level())` (`PlayerList.java:448-451`;
///   field order `CommonPlayerSpawnInfo.java:15-17`), so the dimension and the
///   death-location dimension are the level key (`ServerPlayer.java:2356-2358`
///   `level.dimension()`), equal to Login's (same factory, `PlayerList.java:167`);
///   `dataToKeep = keepAll ? 1 : 0` → 0 on a death respawn (`PlayerList.java:447`,
///   caller `ServerGamePacketListenerImpl.java:2203` passes false). AMENDED
///   2026-12-24: the expectation encoded the pre-s119 SmolMC divergence
///   (`smolmc:bootstrap` hardcoded in both slots); s119 (`627eb47`) made Login
///   carry the level key and the respawn-fallback unification followed — the
///   stale expectation is replaced by the vanilla-derived one (unz proof +
///   area record per the amendment contract; fresh re-audit).
/// EXPECT: one Respawn with dimension `minecraft:overworld`, mode 0, death
///   location (`minecraft:overworld`, (2, 64, 0)), dataToKeep 0.
/// DETECTS: kept data flags, missing death location, wrong dimension/mode,
///   and any bootstrap-name divergence from the Login level key.
#[tokio::test(start_paused = true)]
async fn respawn_packet_fields() {
    let f = duel(None, &[]).await;
    kill_b(&f).await;
    let m = respawn_b(&f).await;
    let got: Vec<_> =
        f.b.events_since(m)
            .iter()
            .filter(|e| e.id == vanilla::play_cb::RESPAWN)
            .map(|e| respawn_fields(&e.raw))
            .collect();
    assert_eq!(
        got,
        vec![(
            "minecraft:overworld".to_string(),
            0,
            Some(("minecraft:overworld".to_string(), [2, 64, 0])),
            0
        )]
    );
}

/// VANILLA: the respawned player is a fresh entity: health 20, food 20,
///   saturation 5.0.
/// EXPECT: B's last SetHealth is (20.0, 20, 5.0) even though it died hungry.
/// DETECTS: hunger carried over a death.
#[tokio::test(start_paused = true)]
async fn respawn_resets_health_and_food() {
    let f = duel(None, &[]).await;
    f.s.fixture_vitals(&f.b, 1.0, 6, 0.0, 0.0).await;
    f.a_hits(f.b.entity()).await;
    respawn_b(&f).await;
    assert_eq!(f.b.st().health, Some((20.0, 20, 5.0)));
}

/// VANILLA: items were dropped at death, so `initInventoryMenu` after respawn
///   sends an empty inventory.
/// EXPECT: no non-empty slot in B's inventory after respawning.
/// DETECTS: keep-inventory (policy), duplicated items.
#[tokio::test(start_paused = true)]
async fn respawn_inventory_empty() {
    let f = duel(None, &[(HOTBAR0, "dirt", 5)]).await;
    kill_b(&f).await;
    respawn_b(&f).await;
    let full: Vec<String> =
        f.b.st()
            .inventory
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .map(|(i, s)| format!("{i}:{}", s.show()))
            .collect();
    assert!(full.is_empty(), "inventory after respawn: {full:?}");
}

/// VANILLA: PERFORM_RESPAWN while health > 0 returns early.
/// EXPECT: no Respawn packet for a living player.
/// DETECTS: respawn exploits (free teleport to spawn).
#[tokio::test(start_paused = true)]
async fn respawn_ignored_while_alive() {
    let f = duel(None, &[]).await;
    let m = f.b.mark();
    f.b.send(out::client_command(0));
    f.s.tick(3).await;
    let n =
        f.b.events_since(m)
            .iter()
            .filter(|e| e.id == vanilla::play_cb::RESPAWN)
            .count();
    assert_eq!(n, 0);
}

/// Moves `c` to `to` in steps of at most 3 blocks (one position packet per
/// tick), then repeats the final position so its last movement is zero.
async fn walk(s: &Server, c: &Client, to: [f64; 3], yaw: f32) {
    let mut p = c.position();
    loop {
        let d = [to[0] - p[0], to[2] - p[2]];
        let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
        if len <= 3.0 {
            break;
        }
        p = [p[0] + d[0] / len * 3.0, to[1], p[2] + d[1] / len * 3.0];
        place(c, p, yaw, true);
        s.tick(1).await;
    }
    place(c, to, yaw, true);
    s.tick(1).await;
    place(c, to, yaw, true);
    s.tick(1).await;
}
/// After respawn, A walks to 2 blocks on B's -x side facing +x.
async fn approach_respawned_b(f: &Fight) {
    let p = f.b.position();
    walk(&f.s, &f.a, [p[0] - 2.0, p[1], p[2]], YAW_POS_X).await;
}

/// VANILLA: after respawn `clientLoadedTimeoutTimer = 60`; until
///   ServerboundPlayerLoaded the player is invulnerable (`!hasClientLoaded()`).
/// EXPECT: a hit a few ticks after respawning (no PlayerLoaded) leaves B at 20.
/// DETECTS: spawn-killing during the loading screen.
#[tokio::test(start_paused = true)]
async fn respawned_player_invulnerable_until_loaded() {
    let f = duel(None, &[]).await;
    kill_b(&f).await;
    respawn_b(&f).await;
    approach_respawned_b(&f).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 20.0, "hit before PlayerLoaded");
}

/// VANILLA: `handleAcceptPlayerLoad` clears the timer → vulnerable.
/// EXPECT: after B sends PlayerLoaded, a punch takes B to 19.
/// DETECTS: permanent invulnerability after respawn.
#[tokio::test(start_paused = true)]
async fn respawned_player_vulnerable_after_loaded() {
    let f = duel(None, &[]).await;
    kill_b(&f).await;
    respawn_b(&f).await;
    f.b.send(out::player_loaded());
    approach_respawned_b(&f).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 19.0, "hit after PlayerLoaded");
}

/// VANILLA: without PlayerLoaded the timer (60, −1 per tick in
///   `ServerPlayer.tick`) reaches 0 after 60 ticks: a hit 59 ticks after the
///   respawn is ignored, one at 60 ticks lands.
/// EXPECT: B at 20 for the 59-tick hit; B at 19 for the 60-tick hit.
/// DETECTS: wrong load timeout.
async fn timeout_case(after: u64) -> f32 {
    let f = duel(None, &[]).await;
    kill_b(&f).await;
    f.s.tick(5).await;
    f.b.send(out::client_command(0));
    let t0 = f.s.now();
    f.s.tick(1).await;
    approach_respawned_b(&f).await;
    let spent = f.s.now() - t0;
    assert!(spent < after, "walking took {spent} ticks");
    f.s.tick(after - spent).await;
    f.a_hits(f.b.entity()).await;
    health(&f.b)
}
#[tokio::test(start_paused = true)]
async fn respawn_load_timeout_59_ticks_still_invulnerable() {
    assert_eq!(timeout_case(59).await, 20.0);
}
#[tokio::test(start_paused = true)]
async fn respawn_load_timeout_60_ticks_vulnerable() {
    assert_eq!(timeout_case(60).await, 19.0);
}
