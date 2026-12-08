//! Player states that change how a hit resolves (audit slice): sleeping,
//! absorption soaking the whole hit, creative invulnerability per damage
//! type, the join-time client-load window, and attack strength of a fresh
//! player entity after respawn or reconnect. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/LivingEntity.java` `hurtServer`: `if (isSleeping())
//!   stopSleeping()` before any damage arithmetic; `stopSleeping` clears the
//!   bed's OCCUPIED, sets the stand-up position and pose; `Player.stopSleeping`
//!   → `ServerPlayer.stopSleepInBed`: `ClientboundAnimatePacket(this, 0)`
//!   (`WAKE_UP = 0`) to trackers and self, then `connection.teleport(...)`.
//! - `world/entity/player/Player.java` `actuallyHurt`: absorption is spent
//!   first; only `if (dmg != 0.0F)` does it call `causeFoodExhaustion`,
//!   `getCombatTracker().recordDamage` and `setHealth`;
//!   `CombatTracker.recordDamage` → `recheckStatus` → `onEnterCombat` →
//!   `ClientboundPlayerCombatEnterPacket` (`ServerPlayer.onEnterCombat`).
//!   `LivingEntity.hurtServer` still broadcasts the DamageEvent.
//! - `Player.hurtServer`: `abilities.invulnerable &&
//!   !source.is(BYPASSES_INVULNERABILITY)` → false;
//!   `tags/damage_type/bypasses_invulnerability.json`: `out_of_world`,
//!   `generic_kill`.
//! - `server/network/ServerGamePacketListenerImpl.java`: the constructor calls
//!   `restartClientLoadTimerAfterRespawn` (timer 60); `hasClientLoaded` =
//!   `!waitingForRespawn && clientLoadedTimeoutTimer <= 0`;
//!   `ServerPlayer.tick` → `tickClientLoadTimeout` (−1 per tick);
//!   `handlePlayerLoaded` → `markClientLoaded`. `ServerPlayer.isInvulnerableTo`
//!   includes `!connection.hasClientLoaded()`, so `Player.attack`'s
//!   `hurtOrSimulate` fails and plays `PLAYER_ATTACK_NODAMAGE`.
//! - `world/entity/LivingEntity.java` field `attackStrengthTicker` (0 on a new
//!   entity); `ServerPlayer.restoreFrom` does not copy it;
//!   `PlayerList.respawn` and a reconnect both create a new `ServerPlayer`.
//!   `Player.tick` increments it and resets it on a main-hand item change;
//!   `Player.attack`: `fullStrengthAttack = attackStrengthScale > 0.9F`;
//!   `attackVisualEffects` plays `PLAYER_ATTACK_WEAK` otherwise.
use super::edge_audit_support::*;
use super::edge_death_common::{ATTACKER, DEFENDER, damage, duelists, gamerule, weaken};
use super::edge_death_common::{Combat, combat_status};
use super::edge_defense_support::{dtype, health_after_first, own_absorption};
use super::edge_mobs_support::dual;
use super::pvp_layers::{effect, hit};
use super::pvp_support::{begin_exact, end_exact, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{AutoReply, Server};

// ------------------------------------------------------------------- sleeping

const BED_FOOT: [i32; 3] = [4, 64, 0];
const BED_HEAD: [i32; 3] = [4, 64, -1];
const POSE_STANDING: i32 = 0;
const POSE_SLEEPING: i32 = 2;
/// `Entity.DATA_POSE` index (Entity defines 0-7; pose is 6).
const META_POSE: u8 = 6;

fn bed_occupied(c: &Client, p: [i32; 3]) -> Option<bool> {
    let s = c.st().block(p)?;
    let d = vanilla::describe_state(s);
    if d.contains("occupied=true") {
        Some(true)
    } else if d.contains("occupied=false") {
        Some(false)
    } else {
        None
    }
}

/// VANILLA: module docs (`hurtServer` → `stopSleeping`). The defender places
///   a white bed (foot (4, 64, 0), head (4, 64, -1), facing north) with the
///   real item path, the time is set to 13000 and it uses the bed
///   (`ServerPlayer.startSleepInBed`; the attacker stays awake, so the night
///   is not skipped). The attacker then punches it.
/// EXPECT: the defender receives `Animate(defender, 0)` and so does the
///   attacker; the defender's Animate arrives before its DamageEvent; the
///   defender then receives a PlayerPosition (stand-up teleport); the
///   attacker sees the defender's pose return to STANDING (0) and the bed
///   head become `occupied=false`; the punch still lands (health 19.0).
/// DETECTS: sleeping players not woken by damage, wake-up without the
///   Animate/teleport, the bed left occupied, damage cancelled by sleep.
async fn damage_wakes_sleeper(b: &Backend) {
    let (a, d) = duelists(b, &[], &[(HOTBAR0, "white_bed", 1)]).await;
    d.send_all(vec![
        out::move_pos_rot(B_POS, 180.0, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
    d.send(out::use_item_on(
        0,
        [4, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    b.tick_bulk(2).await;
    b.until(&a, 10, "PRECONDITION: bed placed", |st| {
        st.block(BED_HEAD)
            .is_some_and(|s| vanilla::describe_state(s).starts_with("white_bed["))
    })
    .await;
    b.time_set(13_000).await;
    d.send(out::use_item_on(
        0,
        BED_FOOT,
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    b.quiet().await;
    b.tick_bulk(3).await;
    let did = d.entity();
    b.until(&a, 10, "PRECONDITION: defender sleeping", |st| {
        matches!(
            st.entities.get(&did).and_then(|e| e.meta.get(&META_POSE)),
            Some(MetaValue::Pose(POSE_SLEEPING))
        )
    })
    .await;
    assert_eq!(
        bed_occupied(&a, BED_HEAD),
        Some(true),
        "PRECONDITION: occupied bed"
    );
    let (am, dm) = (a.mark(), d.mark());
    hit(b, &a, &d).await;
    b.tick_bulk(2).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    let wake = |ev: &[Event]| {
        ev.iter()
            .position(|e| matches!(e.pkt, Cb::Animate { id, action: 0 } if id == did))
    };
    let dw = wake(&dev).unwrap_or_else(|| {
        panic!(
            "defender must receive Animate(self, WAKE_UP): {}",
            quiet(&dev)
        )
    });
    assert!(
        wake(&aev).is_some(),
        "attacker must receive Animate(defender, WAKE_UP): {}",
        quiet(&aev)
    );
    let dmg = dev
        .iter()
        .position(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == did));
    assert!(
        dmg.is_some_and(|i| i > dw),
        "wake-up precedes the DamageEvent: {}",
        quiet(&dev)
    );
    assert!(
        dev[dw..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
        "stand-up teleport after waking: {}",
        quiet(&dev)
    );
    assert_eq!(
        meta_of(&a, did, META_POSE),
        Some(MetaValue::Pose(POSE_STANDING)),
        "pose after waking: {}",
        quiet(&aev)
    );
    assert_eq!(
        bed_occupied(&a, BED_HEAD),
        Some(false),
        "bed head after waking"
    );
    assert_eq!(
        health_after_first(&dev, did, player_attack_type(&d)),
        Some(19.0),
        "the punch lands: {}",
        quiet(&dev)
    );
    a.assert_healthy();
    d.assert_healthy();
}

// ----------------------------------------------------------------- absorption

/// VANILLA: module docs (`Player.actuallyHurt`). Absorption I gives 4.0
///   (`AbsorptionMobEffect.onEffectStarted`: `4 * (amplifier + 1)`); it is
///   entity data index 17 (`Player.DATA_PLAYER_ABSORPTION_ID`).
/// EXPECT: a 1.0 punch fully absorbed: health 20.0, absorption 3.0, one
///   `player_attack` DamageEvent, and NO PlayerCombatEnter within 20 ticks.
///   A 7.0 diamond-sword hit: absorption 0.0, health 17.0 and exactly one
///   PlayerCombatEnter.
/// DETECTS: combat entered (or exhaustion/stats applied) for a hit that
///   absorption soaked entirely, a missing DamageEvent for an absorbed hit,
///   absorption not spent before health.
async fn absorbed(b: &Backend, sword: bool) {
    let items: Vec<(usize, &str, i32)> = if sword {
        vec![(HOTBAR0, "diamond_sword", 1)]
    } else {
        vec![]
    };
    let (a, d) = duelists(b, &items, &[]).await;
    effect(b, &d, DEFENDER, "absorption", 0).await;
    b.until(
        &d,
        5,
        "PRECONDITION: absorption 4.0 synced",
        |st| matches!(st.self_meta.get(&17), Some(MetaValue::Float(x)) if *x == 4.0),
    )
    .await;
    let dm = d.mark();
    hit(b, &a, &d).await;
    b.tick_bulk(20).await;
    let dev = d.events_since(dm);
    assert_eq!(
        damage_events(&dev, d.entity()).len(),
        1,
        "one DamageEvent: {}",
        quiet(&dev)
    );
    let enters = combat_status(&dev)
        .into_iter()
        .filter(|(k, _)| *k == Combat::Enter)
        .count();
    if sword {
        assert_eq!(own_absorption(&d), Some(0.0), "absorption spent");
        assert_health(&d, 17.0, "7 through 4 absorption");
        assert_eq!(
            enters,
            1,
            "a hit that reached health enters combat: {}",
            quiet(&dev)
        );
    } else {
        assert_eq!(
            own_absorption(&d),
            Some(3.0),
            "absorption after a 1.0 punch"
        );
        assert_health(&d, 20.0, "fully absorbed punch");
        assert_eq!(
            enters,
            0,
            "a fully absorbed hit records no combat damage: {}",
            quiet(&dev)
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn fully_absorbed_punch(b: &Backend) {
    absorbed(b, false).await;
}
async fn partially_absorbed_sword(b: &Backend) {
    absorbed(b, true).await;
}

// ------------------------------------------------- creative per damage type

/// VANILLA: module docs (`Player.hurtServer` creative gate).
/// EXPECT: creative defender: `/damage 5 generic` is rejected
///   (`commands.damage.invulnerable`), no DamageEvent, health 20.0;
///   `/damage 5 generic_kill` applies: SetHealth 15.0 after the
///   `generic_kill` DamageEvent.
/// DETECTS: creative players hurt by ordinary damage, or immune to
///   `generic_kill` (`/kill`'s type).
async fn creative_damage(b: &Backend, ty: &str) {
    let (a, d) = duelists(b, &[], &[]).await;
    game_mode(b, &d, DEFENDER, "creative", 1).await;
    let dm = d.mark();
    if ty == "generic" {
        damage_rejected(b, &a, DEFENDER, 5.0, ty).await;
        b.tick_bulk(3).await;
        let dev = d.events_since(dm);
        assert!(
            damage_events(&dev, d.entity()).is_empty(),
            "no DamageEvent for a creative player: {}",
            quiet(&dev)
        );
        assert_health(&d, 20.0, "creative player, generic damage");
    } else {
        damage(b, &a, DEFENDER, 5.0, ty, None).await;
        b.tick_bulk(2).await;
        let dev = d.events_since(dm);
        assert_eq!(
            health_after_first(&dev, d.entity(), dtype(&d, ty)),
            Some(15.0),
            "creative player, {ty}: {}",
            quiet(&dev)
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
async fn creative_generic(b: &Backend) {
    creative_damage(b, "generic").await;
}
async fn creative_generic_kill(b: &Backend) {
    creative_damage(b, "generic_kill").await;
}

// ------------------------------------------ attack strength of a new entity

/// VANILLA: module docs (fresh `attackStrengthTicker`). The attacker is
///   killed by the defender (weakened to 1 HP, one punch) and respawns at
///   the world spawn column (stock: `setworldspawn 0 64 0`, respawn radius 0
///   from the reference script; SmolMC: `/gamerule respawn_radius 0`). Exact
///   driver: PERFORM_RESPAWN before tick 1; PlayerLoaded, Attack(defender)
///   and ClientTickEnd before tick 2.
/// EXPECT: the respawned attacker's PlayerPosition is (0.5, 64, 0.5); the
///   punch is weak: the defender hears `entity.player.attack.weak` and no
///   `attack.strong`, and its health ends strictly between 19.0 and 20.0
///   (fist delay 5 ticks: ticker ≤ 2 → scale ≤ 0.5 → damage
///   `0.2 + 0.8·s²` ≤ 0.4).
/// DETECTS: the attack charge carried over from the dead entity (a full
///   1.0 punch and `attack.strong`), attacks from a respawned player dropped.
async fn charge_after_respawn(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    match b {
        Backend::Stock(s) => {
            let q = s
                .run("gamerule respawn_radius", "is currently set to")
                .await;
            assert!(
                q.trim_end().ends_with(" 0"),
                "PRECONDITION stock respawn_radius 0: {q}"
            );
        }
        Backend::SmolMc(_) => gamerule(b, &d, "respawn_radius", "0").await,
    }
    weaken(b, &d, &a, ATTACKER, 1.0).await;
    hit(b, &d, &a).await;
    assert_health(&a, 0.0, "PRECONDITION: attacker killed");
    b.tick_bulk(5).await;
    let am = a.mark();
    begin_exact(b).await;
    send_exact(b, &a, vec![out::client_command(0)]).await;
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    let respawned = a
        .events_since(am)
        .iter()
        .any(|e| e.id == vanilla::play_cb::RESPAWN);
    assert!(
        respawned,
        "PRECONDITION: Respawn after PERFORM_RESPAWN: {}",
        quiet(&a.events_since(am))
    );
    let dm = d.mark();
    send_exact(
        b,
        &a,
        vec![
            out::player_loaded(),
            out::attack(d.entity()),
            out::client_tick_end(),
        ],
    )
    .await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let pos = a.events_since(am).iter().rev().find_map(|e| match e.pkt {
        Cb::PlayerPosition { pos, .. } => Some(pos),
        _ => None,
    });
    assert_eq!(
        pos,
        Some(A_POS),
        "PRECONDITION: respawn at the spawn column"
    );
    let dev = d.events_since(dm);
    let names = sound_names(&dev);
    assert!(
        names.iter().any(|n| n == "entity.player.attack.weak"),
        "weak attack sound expected: {names:?}\n{}",
        quiet(&dev)
    );
    assert!(
        !names.iter().any(|n| n == "entity.player.attack.strong"),
        "no strong attack sound: {names:?}"
    );
    let h = health(&d);
    assert!(
        h > 19.0 && h < 20.0,
        "a fresh entity's punch is weak: vanilla health in (19, 20), got {h}\n{}",
        quiet(&dev)
    );
    d.assert_healthy();
}

/// VANILLA: module docs. On reconnect the attacker gets a new `ServerPlayer`
///   (ticker 0; `Player.tick` also resets it on its first tick because
///   `lastItemInMainHand` starts empty and the axe differs). A diamond axe
///   has attack speed 1.0 → delay 20 ticks; the attack is sent one driven
///   player tick after the join completes. Stock restores the axe from the
///   player data; the harness gives a SmolMC reconnect a new UUID, so there
///   the axe and position are re-applied by fixtures (setup only).
/// EXPECT: the defender hears `entity.player.attack.weak` (no
///   `attack.strong`) and its health ends strictly between 11.0 and 20.0
///   (full strength would deal 9.0).
/// WHY: on stock the join itself takes some real-time player ticks at the
///   driver's 4 TPS; weak holds for any ticker ≤ 17 (scale ≤ 0.875).
/// DETECTS: attack charge persisted across a reconnect.
async fn charge_after_reconnect(b: &Backend) {
    let (a, d) = duelists(b, &[(HOTBAR0, "diamond_axe", 1)], &[]).await;
    a.disconnect().await;
    b.tick_bulk(5).await;
    begin_exact(b).await;
    let a2 = b.join(ATTACKER).await;
    if let Backend::SmolMc(s) = b {
        place(&a2, A_POS, YAW_POS_X, true);
        s.fixture_inventory(&a2, &[(HOTBAR0, "diamond_axe", 1)])
            .await;
    }
    let did = d.entity();
    b.until(
        &a2,
        10,
        "PRECONDITION: defender tracked after reconnect",
        |st| st.entities.contains_key(&did),
    )
    .await;
    ticks_exact(b, 1).await;
    {
        let st = a2.st();
        assert_eq!(
            st.inventory.get(HOTBAR0).map(|s| s.name()),
            Some("diamond_axe"),
            "PRECONDITION: axe in hand after reconnect"
        );
    }
    let dm = d.mark();
    send_exact(b, &a2, vec![out::attack(did), out::client_tick_end()]).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let dev = d.events_since(dm);
    let names = sound_names(&dev);
    assert!(
        names.iter().any(|n| n == "entity.player.attack.weak"),
        "weak attack sound expected: {names:?}\n{}",
        quiet(&dev)
    );
    assert!(
        !names.iter().any(|n| n == "entity.player.attack.strong"),
        "no strong attack sound: {names:?}"
    );
    let h = health(&d);
    assert!(
        h > 11.0 && h < 20.0,
        "the first axe hit after reconnect is weak: got {h}\n{}",
        quiet(&dev)
    );
    a2.assert_healthy();
    d.assert_healthy();
}

// ------------------------------------------------ creative fire-tick clamp

/// VANILLA: `Entity.lavaIgnite` → `igniteForSeconds(15.0F)` →
///   `Player.setRemainingFireTicks`: `abilities.invulnerable ?
///   Math.min(remainingTicks, 1) : remainingTicks`. `Entity.baseTick` runs
///   before `aiStep` applies the lava, decrements the remaining ticks and
///   then syncs `DATA_SHARED_FLAGS_ID` bit 0 (`FLAG_ONFIRE`) from
///   `remainingFireTicks > 0`; so a creative player's 1 tick is spent before
///   the flag is computed and the flag is never set. A survival player would
///   get 300 ticks and the flag on the next tick. Exact driver: the creative
///   defender stands in a lava source at (4, 63, 0) for two player ticks,
///   then steps back onto the grass.
/// EXPECT: PRECONDITION the attacker saw the defender at y = 63.0 (inside
///   the lava); from entering the lava until 10 ticks after leaving it the
///   attacker never receives the defender's shared flags with bit 0 set; no
///   `lava` DamageEvent; health 20.0.
/// DETECTS: creative players set on fire by lava (the full 15 s), creative
///   players hurt by lava.
async fn creative_fire_clamp(b: &Backend) {
    use super::edge_defense_support::step;
    let (a, d) = duelists(b, &[], &[]).await;
    game_mode(b, &d, DEFENDER, "creative", 1).await;
    b.set_block([4, 63, 0], "lava", &[("level", "0")]).await;
    b.tick_bulk(2).await;
    step(b, &d, [3.5, 64.0, 0.5], true).await;
    step(b, &d, [4.5, 64.0, 0.5], false).await;
    let (am, dm) = (a.mark(), d.mark());
    let did = d.entity();
    begin_exact(b).await;
    let inside = [4.5, 63.0, 0.5];
    d.st().position = Some(inside);
    send_exact(
        b,
        &d,
        vec![out::move_pos(inside, true), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    let seen_y = a.st().entities.get(&did).map(|e| e.pos[1]);
    let outside = [3.5, 64.0, 0.5];
    d.st().position = Some(outside);
    send_exact(
        b,
        &d,
        vec![out::move_pos(outside, true), out::client_tick_end()],
    )
    .await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    b.tick_bulk(10).await;
    assert_eq!(
        seen_y,
        Some(63.0),
        "PRECONDITION: the creative defender stood in the lava"
    );
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    assert_eq!(
        count_hits(&d, &dev, did, "lava"),
        0,
        "creative players take no lava damage: {}",
        quiet(&dev)
    );
    let burning: Vec<_> = super::edge_effects_support::meta_values(&aev, did, 0)
        .into_iter()
        .filter(|(_, v)| matches!(v, MetaValue::Byte(f) if f & 1 != 0))
        .collect();
    assert!(
        burning.is_empty(),
        "creative defender's on-fire flag must never be set: {burning:?}\n{}",
        quiet(&aev)
    );
    assert_health(&d, 20.0, "creative defender after lava");
    a.assert_healthy();
    d.assert_healthy();
}

dual! {
    damage_wakes_sleeping_player / stock_damage_wakes_sleeping_player => damage_wakes_sleeper();
    fully_absorbed_punch_sends_damage_event_but_no_combat_enter / stock_fully_absorbed_punch_sends_damage_event_but_no_combat_enter => fully_absorbed_punch();
    partially_absorbed_hit_enters_combat / stock_partially_absorbed_hit_enters_combat => partially_absorbed_sword();
    creative_player_rejects_generic_damage / stock_creative_player_rejects_generic_damage => creative_generic();
    creative_player_takes_generic_kill / stock_creative_player_takes_generic_kill => creative_generic_kill();
    creative_player_fire_ticks_clamped_after_lava / stock_creative_player_fire_ticks_clamped_after_lava => creative_fire_clamp();
    first_punch_after_respawn_is_weak / stock_first_punch_after_respawn_is_weak => charge_after_respawn();
    first_axe_hit_after_reconnect_is_weak / stock_first_axe_hit_after_reconnect_is_weak => charge_after_reconnect();
}

// ------------------------------------------------- join-time load window

/// VANILLA: module docs (client-load timer from the listener constructor).
///   The victim connects without ever sending ServerboundPlayerLoaded; the
///   attacker (fully charged, empty hand) punches it once well inside the
///   60-tick window and once after it.
/// EXPECT: first punch: no DamageEvent, the victim's health stays 20.0 and
///   the attacker hears `entity.player.attack.nodamage`; after 70 more ticks
///   the second punch deals 1.0 (victim SetHealth 19.0).
/// LIMITS: SmolMC only. The stock client in `harness/stock.rs` always sends
///   PlayerLoaded (`AutoReply::default()`), so no stock witness can withhold
///   it without a shared-harness change.
/// DETECTS: newly joined players vulnerable before they load, or never
///   becoming vulnerable when the client stays silent.
#[tokio::test(start_paused = true)]
async fn joining_player_invulnerable_until_load_timeout() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("A").await;
    s.tick(2).await;
    let v = s
        .connect(
            "V",
            AutoReply {
                player_loaded: false,
                ..AutoReply::default()
            },
        )
        .await;
    s.until(&v, 40, "victim joined (login, teleport, chunks)", |st| {
        st.entity != 0 && st.position.is_some() && st.pending_teleport.is_none() && st.batches > 0
    })
    .await;
    let vid = v.entity();
    s.until(&a, 10, "PRECONDITION: victim tracked", |st| {
        st.entities.contains_key(&vid)
    })
    .await;
    s.fixture_inventory(&a, &[]).await;
    s.tick(6).await;
    let (am, vm) = (a.mark(), v.mark());
    a.send(out::attack(vid));
    s.tick(3).await;
    let (aev, vev) = (a.events_since(am), v.events_since(vm));
    assert!(
        damage_events(&vev, vid).is_empty(),
        "victim not yet loaded must not be damaged: {}",
        quiet(&vev)
    );
    assert!(
        has_sound(&aev, "entity.player.attack.nodamage"),
        "attacker hears nodamage: {}",
        quiet(&aev)
    );
    assert_health(&v, 20.0, "victim before its load timeout");
    s.tick(70).await;
    let vm = v.mark();
    a.send(out::attack(vid));
    s.tick(3).await;
    let vev = v.events_since(vm);
    assert_eq!(
        damage_events(&vev, vid).len(),
        1,
        "after the 60-tick timeout the punch lands: {}",
        quiet(&vev)
    );
    assert_health(&v, 19.0, "victim after its load timeout");
    a.assert_healthy();
    v.assert_healthy();
}
