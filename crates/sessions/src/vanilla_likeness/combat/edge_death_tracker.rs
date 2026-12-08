//! Combat-status packets: ClientboundPlayerCombatEnter/End/Kill timing and
//! ordering. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/damagesource/CombatTracker.java`:
//!   `recordDamage`: `recheckStatus()`, add the entry, `lastDamageTime =
//!   tickCount`, `takingDamage = true`; if not in combat, the mob is alive
//!   and `source.getEntity() instanceof LivingEntity` → `inCombat = true`,
//!   `combatStartTime = combatEndTime = tickCount`, `onEnterCombat()`.
//!   `recheckStatus`: reset = 300 in combat else 100; if `takingDamage` and
//!   (`!isAlive()` or `tickCount - lastDamageTime > reset`): leave combat,
//!   `combatEndTime = tickCount`, `onLeaveCombat()` if it was in combat,
//!   clear entries. `getCombatDuration`: out of combat → `combatEndTime -
//!   combatStartTime`.
//! - `world/entity/LivingEntity.java` `tick`: `recheckStatus()` when
//!   `tickCount % 20 == 0`; `world/entity/Entity.java` `commonTick`
//!   increments `tickCount` before the player's tick.
//! - `world/entity/player/Player.java` `actuallyHurt`: `recordDamage`
//!   BEFORE `setHealth`, so a lethal first hit still enters combat.
//! - `server/level/ServerPlayer.java` `onEnterCombat` →
//!   `ClientboundPlayerCombatEnterPacket` (unit); `onLeaveCombat` →
//!   `ClientboundPlayerCombatEndPacket(duration)`; `die`: CombatKill first,
//!   ..., then `getCombatTracker().recheckStatus()` (dead → ends combat).
//!
//! Consequences used below: with one hit at player tickCount N, the End
//! packet is sent on the first tick T with `T % 20 == 0` and `T - N > 300`,
//! so `T - N` is in [301, 320] and the packet's duration field equals
//! `T - N`. The phase of `tickCount` is not observable, so only that range
//! and (on the virtual clock) the equality of duration and elapsed ticks
//! are asserted.

use super::edge_death_common::*;
use super::pvp_layers::hit;
use super::pvp_support::{begin_exact, end_exact, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn status(c: &Client, mark: usize) -> Vec<(Combat, u64)> {
    combat_status(&c.events_since(mark))
}
fn kinds(v: &[(Combat, u64)]) -> Vec<Combat> {
    v.iter().map(|(k, _)| k.clone()).collect()
}

/// VANILLA: A's punch is `player_attack` with causing entity A (a
///   LivingEntity) → D enters combat → one EnterCombat to D. A records no
///   damage, so A gets nothing.
/// EXPECT: D: exactly [Enter] within 20 ticks of the hit; A: nothing.
/// DETECTS: missing EnterCombat, combat packets to the attacker, an early
///   End.
async fn first_hit_enters_combat(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let (am, dm) = (a.mark(), d.mark());
    hit(b, &a, &d).await;
    assert_health(&d, 19.0, "PRECONDITION punch landed");
    b.tick_bulk(20).await;
    assert_eq!(
        kinds(&status(&d, dm)),
        vec![Combat::Enter],
        "victim combat packets:\n{}",
        quiet(&d.events_since(dm))
    );
    assert_eq!(kinds(&status(&a, am)), vec![], "attacker combat packets");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: fall damage has no causing entity (`shouldEnterCombat` false):
///   the tracker only sets `takingDamage`, and after 100 ticks
///   `recheckStatus` clears it without `onLeaveCombat`.
/// EXPECT: a non-lethal 5-block fall (2 damage) produces no Enter and no
///   End within 130 ticks.
/// DETECTS: entering combat for environmental damage, End packets for a
///   non-combat reset.
async fn fall_does_not_enter_combat(b: &Backend) {
    let (_a, d) = duelists(b, &[], &[]).await;
    let dm = d.mark();
    fall(b, &d, B_POS[1] + 5.0, None, B_POS).await;
    assert_health(&d, 18.0, "PRECONDITION fall damage landed");
    b.tick_bulk(130).await;
    assert_eq!(
        kinds(&status(&d, dm)),
        vec![],
        "combat packets after fall damage:\n{}",
        quiet(&d.events_since(dm))
    );
    d.assert_healthy();
}

/// VANILLA: one hit at tickCount N, nothing else → End on the first
///   `tickCount % 20 == 0` with `tickCount - N > 300`.
/// EXPECT: exactly [Enter, End(d)] after 330 ticks with d in [301, 320];
///   on the virtual clock the End arrives exactly d ticks after the Enter.
/// DETECTS: wrong timeout (100 vs 300), End sent every tick or never,
///   duration not measured in ticks, End sent before the timeout.
/// LIMITS: stock players tick in real time while the game is frozen
///   (`pvp_support`), so on stock only the duration field is checked.
async fn combat_ends_after_timeout(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let dm = d.mark();
    hit(b, &a, &d).await;
    assert_health(&d, 19.0, "PRECONDITION punch landed");
    b.tick_bulk(330).await;
    let got = status(&d, dm);
    let k = kinds(&got);
    assert_eq!(k.len(), 2, "victim combat packets: {got:?}");
    assert_eq!(k[0], Combat::Enter, "{got:?}");
    let Combat::End(dur) = k[1] else {
        panic!("second combat packet must be End: {got:?}")
    };
    assert!(
        (301..=320).contains(&dur),
        "End duration {dur}, vanilla in [301, 320]: {got:?}"
    );
    if !b.is_stock() {
        assert_eq!(
            (got[1].1 - got[0].1) as i32,
            dur,
            "End must arrive `duration` ticks after Enter: {got:?}"
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: a second hit 200 ticks later moves `lastDamageTime`; the start
///   stays at the first hit, so End comes 301..320 ticks after the second
///   hit with duration 501..520.
/// EXPECT: [Enter, End(d)] with d in [501, 520], End arriving d ticks after
///   Enter and 301..320 ticks after the second hit; no second Enter.
/// DETECTS: combat timer not refreshed by later hits, duration measured
///   from the last hit, re-entering combat on every hit.
/// LIMITS: no stock witness: the 200-tick gap is wall-clock on stock
///   (players are not frozen), so d is not determined there.
async fn second_hit_extends_combat(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let dm = d.mark();
    hit(b, &a, &d).await;
    b.tick_bulk(198).await;
    let m2 = d.mark();
    hit(b, &a, &d).await;
    assert_health(&d, 18.0, "PRECONDITION both punches landed");
    let second_tick = d
        .events_since(m2)
        .iter()
        .find(|e| matches!(e.pkt, Cb::Health { .. }))
        .map(|e| e.tick)
        .expect("SetHealth of the second punch");
    b.tick_bulk(340).await;
    let got = status(&d, dm);
    let k = kinds(&got);
    assert_eq!(k.len(), 2, "victim combat packets: {got:?}");
    assert_eq!(k[0], Combat::Enter);
    let Combat::End(dur) = k[1] else {
        panic!("second combat packet must be End: {got:?}")
    };
    assert!(
        (501..=520).contains(&dur),
        "End duration {dur}, vanilla in [501, 520]: {got:?}"
    );
    assert_eq!(
        (got[1].1 - got[0].1) as i32,
        dur,
        "End must arrive `duration` ticks after Enter: {got:?}"
    );
    let after_second = got[1].1 - second_tick;
    assert!(
        (301..=320).contains(&after_second),
        "End {after_second} ticks after the second hit, vanilla 301..320"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: after the End, entries are cleared and `inCombat` is false; the
///   next living-source hit enters combat again.
/// EXPECT: [Enter, End(_), Enter].
/// DETECTS: a tracker stuck out of combat after the first timeout.
async fn reenter_after_end(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    let dm = d.mark();
    hit(b, &a, &d).await;
    b.tick_bulk(330).await;
    hit(b, &a, &d).await;
    assert_health(&d, 18.0, "PRECONDITION both punches landed");
    let got = status(&d, dm);
    let k: Vec<&str> = got
        .iter()
        .map(|(c, _)| match c {
            Combat::Enter => "Enter",
            Combat::End(_) => "End",
            Combat::Kill => "Kill",
        })
        .collect();
    assert_eq!(k, vec!["Enter", "End", "Enter"], "{got:?}");
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: D at 2 HP: punch (Enter) then, exactly 30 player ticks later, a
///   lethal punch: `die` sends CombatKill, then `recheckStatus` (dead)
///   ends combat with duration `tickCount - combatStartTime` = 30.
/// EXPECT: [Enter, Kill, End(30)] and Kill and End in the same tick.
/// DETECTS: End before Kill, no End on death, duration from the last hit.
/// LIMITS: stock uses the exact player-tick driver.
async fn death_ends_combat(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 2.0).await;
    let dm = d.mark();
    begin_exact(b).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 30).await;
    send_exact(b, &a, vec![out::attack(d.entity()), out::client_tick_end()]).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let got = status(&d, dm);
    assert_eq!(
        kinds(&got),
        vec![Combat::Enter, Combat::Kill, Combat::End(30)],
        "victim combat packets: {got:?}\n{}",
        quiet(&d.events_since(dm))
    );
    assert_eq!(
        got[1].1, got[2].1,
        "Kill and End are sent by the same `die` call: {got:?}"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: a lethal first hit from full combat-free state: `recordDamage`
///   runs while still alive → Enter; `die` → CombatKill, then
///   `recheckStatus` → End with duration 0.
/// EXPECT: [Enter, Kill, End(0)], all in the tick of the hit.
/// DETECTS: skipping combat for one-hit kills, End before Kill, nonzero
///   duration.
async fn one_hit_kill(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 1.0).await;
    let dm = d.mark();
    hit(b, &a, &d).await;
    assert_health(&d, 0.0, "PRECONDITION lethal punch");
    let got = status(&d, dm);
    assert_eq!(
        kinds(&got),
        vec![Combat::Enter, Combat::Kill, Combat::End(0)],
        "victim combat packets: {got:?}"
    );
    assert!(
        got.iter().all(|(_, t)| *t == got[0].1),
        "same tick: {got:?}"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: a lethal fall without any living attacker: no Enter; `die`
///   sends CombatKill; `recheckStatus` leaves the non-combat state without
///   `onLeaveCombat`.
/// EXPECT: [Kill] only.
/// DETECTS: End packets for deaths outside combat.
async fn environment_death_no_combat(b: &Backend) {
    let (a, d) = duelists(b, &[], &[]).await;
    weaken(b, &a, &d, DEFENDER, 2.0).await;
    let dm = d.mark();
    fall(b, &d, B_POS[1] + 5.0, None, B_POS).await;
    assert_health(&d, 0.0, "PRECONDITION lethal fall");
    assert_eq!(
        kinds(&status(&d, dm)),
        vec![Combat::Kill],
        "{}",
        quiet(&d.events_since(dm))
    );
    a.assert_healthy();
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
    (player_hit_enters_combat_victim_only, stock_player_hit_enters_combat_victim_only, first_hit_enters_combat),
    (fall_damage_never_enters_combat, stock_fall_damage_never_enters_combat, fall_does_not_enter_combat),
    (combat_end_after_300_idle_ticks, stock_combat_end_after_300_idle_ticks, combat_ends_after_timeout),
    (combat_reentered_after_end, stock_combat_reentered_after_end, reenter_after_end),
    (death_in_combat_kill_then_end_30, stock_death_in_combat_kill_then_end_30, death_ends_combat),
    (one_hit_kill_enter_kill_end_zero, stock_one_hit_kill_enter_kill_end_zero, one_hit_kill),
    (environment_death_kill_without_combat, stock_environment_death_kill_without_combat, environment_death_no_combat),
}

#[tokio::test(start_paused = true)]
async fn second_hit_extends_combat_end() {
    let b = Backend::smolmc(Spec::survival()).await;
    second_hit_extends_combat(&b).await;
}
