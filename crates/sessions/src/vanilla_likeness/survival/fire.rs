//! Fire and lava.
//!
//! VANILLA:
//! - LavaFluid.entityInside → LAVA_IGNITE (Entity.lavaIgnite →
//!   igniteForSeconds(15) = 300 ticks unless already higher) then
//!   Entity.lavaHurt → hurtServer(lava, 4.0). Applied from
//!   LivingEntity.aiStep → applyEffectsFromBlocks along this tick's
//!   movements (Entity.applyEffectsFromBlocks/checkInsideBlocks).
//! - Entity.baseTick: `if (remainingFireTicks > 0) { if (remaining % 20 == 0
//!   && !isInLava()) hurtServer(onFire, 1.0); remaining--; }`, then
//!   `setSharedFlagOnFire(remaining > 0)` (shared flags bit 0, entity data
//!   index 0).
//! - LivingEntity.hurtServer: `IS_FIRE && hasEffect(FIRE_RESISTANCE)` → no
//!   damage; damage cooldown `damageCooldownTime > 10 && dmg <= lastHurt`
//!   blocks repeats (ServerPlayer.tick decrements it), so 4.0 lava hits land
//!   every 10 ticks.
//! - WaterFluid.entityInside → EXTINGUISH (Entity.clearFire).
//! - BaseFireBlock.entityInside → FIRE_IGNITE, then hurt(inFire,
//!   fireDamage = 1.0 for FireBlock).
//! - damage_type lava/in_fire: exhaustion 0.1; on_fire 0.0; all three are
//!   in no_knockback.
//!
//! SETUP: a lava source replaces the grass at (0, 63, 0) (enclosed pit); the
//! player steps down to y = 63.0 (standing on dirt), feet in lava. The step
//! is sent at tick `n`.
use super::food::observed;
use super::*;
use crate::vanilla_likeness::harness::Events;

async fn lava_pit(s: &Server) {
    s.fixture_block([0, 63, 0], "lava", &[("level", "0")]).await;
    s.tick(2).await;
}
async fn enter_lava(s: &Server, a: &Client) -> u64 {
    send_move(a, [0.5, 63.0, 0.5], true);
    let n = s.now();
    s.tick(1).await;
    n
}
fn on_fire_flag(ev: &[Event], me: i32) -> Vec<(u64, bool)> {
    meta(ev, me, META_SHARED_FLAGS)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Byte(b) => Some((t, b & 1 != 0)),
            _ => None,
        })
        .collect()
}

/// VANILLA: first lava contact (doTick n+1): lavaHurt 4.0, type lava.
/// EXPECT: DamageEvent minecraft:lava and SetHealth (16, 20, 5) at n+1.
/// DETECTS: lava damage missing, wrong amount (vanilla is 4), delayed.
#[tokio::test(start_paused = true)]
async fn lava_contact_deals_four() {
    let (s, a) = setup().await;
    lava_pit(&s).await;
    let m = a.mark();
    let n = enter_lava(&s, &a).await;
    s.tick(4).await;
    let ev = a.events_since(m);
    assert_eq!(
        damage_events(&a, &ev, a.entity()).first().cloned(),
        Some((n + 1, "minecraft:lava".to_string())),
        "{}",
        ctx(&ev)
    );
    assert_eq!(
        observed(&ev, n, 4).first().copied(),
        Some((1, 16.0, 20, 5.0))
    );
}
/// VANILLA: lava hurts every tick but the damage cooldown (20 on a full hit,
///   `> 10` blocks equal damage) lets a 4.0 hit through every 10 ticks:
///   n+1, n+11, n+21, n+31 → 16, 12, 8, 4 HP.
/// EXPECT: lava DamageEvents exactly at n+1, n+11, n+21, n+31 and health 4 at n+31.
/// DETECTS: per-tick lava damage, 20-tick cooldown, wall-clock cooldown.
#[tokio::test(start_paused = true)]
async fn lava_damage_every_10_ticks() {
    let (s, a) = setup().await;
    lava_pit(&s).await;
    // Food 17 / saturation 0 (the :148/:208 sibling pattern): out of BOTH
    // natural-regen branches (`FoodData.java:48-58` needs food >= 20 and
    // saturation > 0; `:59-65` needs food >= 18), so the health assertion
    // measures exactly the lava hits — sat-5 regen previously masked it
    // (+2.0 at t10/20/30 = the observed 6.000001 vs 4.0).
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    let m = a.mark();
    let n = enter_lava(&s, &a).await;
    s.tick(35).await;
    let ev = a.events_since(m);
    let d: Vec<u64> = damage_events(&a, &ev, a.entity())
        .into_iter()
        .filter(|x| x.1 == "minecraft:lava")
        .map(|x| x.0)
        .collect();
    assert_eq!(d, vec![n + 1, n + 11, n + 21, n + 31], "{}", ctx(&ev));
    let last = observed(&ev, n, 35)
        .into_iter()
        .filter(|x| x.0 == 31)
        .map(|x| x.1)
        .last();
    assert_eq!(last, Some(4.0));
}
/// VANILLA: lava ignites (remaining fire ticks 300) and Entity.baseTick sets
///   shared flag bit 0 while remaining > 0.
/// EXPECT: an entity-data update with bit 0 set reaches the player within 5 ticks.
/// DETECTS: no burning visual while in lava.
#[tokio::test(start_paused = true)]
async fn lava_sets_on_fire_flag() {
    let (s, a) = setup().await;
    lava_pit(&s).await;
    let m = a.mark();
    let n = enter_lava(&s, &a).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    assert!(
        on_fire_flag(&ev, a.entity())
            .iter()
            .any(|&(t, f)| f && t <= n + 5),
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: LivingEntity.hurtServer returns false for IS_FIRE damage while
///   the entity has FIRE_RESISTANCE (lava is in tags/damage_type/is_fire).
/// EXPECT: health never drops below 20 during 40 ticks in lava.
/// DETECTS: fire resistance ignored.
#[tokio::test(start_paused = true)]
async fn fire_resistance_blocks_lava_damage() {
    let (s, a) = setup().await;
    lava_pit(&s).await;
    s.fixture_effect(&a, "fire_resistance", 0, 2000).await;
    s.tick(1).await;
    let m = a.mark();
    let n = enter_lava(&s, &a).await;
    s.tick(40).await;
    let ev = a.events_since(m);
    assert!(
        observed(&ev, n, 40).iter().all(|x| x.1 == 20.0),
        "{}",
        ctx(&ev)
    );
    assert!(damage_events(&a, &ev, a.entity()).is_empty());
}
/// VANILLA: damage_type/lava.json exhaustion 0.1 (Player.actuallyHurt).
///   Food 17 / saturation 0 / exhaustion 3.91: the first lava hit makes it
///   4.01 → one food consumed in the same doTick.
/// EXPECT: first SetHealth after entering is (16, 16, 0) at n+1.
/// DETECTS: damage exhaustion missing for lava.
#[tokio::test(start_paused = true)]
async fn lava_damage_adds_exhaustion() {
    let (s, a) = setup().await;
    lava_pit(&s).await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 3.91).await;
    s.tick(1).await;
    let m = a.mark();
    let n = enter_lava(&s, &a).await;
    s.tick(3).await;
    let ev = a.events_since(m);
    assert_eq!(
        observed(&ev, n, 3).first().copied(),
        Some((1, 16.0, 16, 0.0)),
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: lava/on_fire are in no_knockback → no HurtAnimation.
/// EXPECT: no HurtAnimation during 15 ticks in lava (two lava hits).
#[tokio::test(start_paused = true)]
async fn lava_damage_sends_no_hurt_animation() {
    let (s, a) = setup().await;
    lava_pit(&s).await;
    let m = a.mark();
    enter_lava(&s, &a).await;
    s.tick(15).await;
    let ev = a.events_since(m);
    assert!(
        !damage_events(&a, &ev, a.entity()).is_empty(),
        "precondition: lava damage\n{}",
        ctx(&ev)
    );
    assert!(
        ev.of(|p| matches!(p, Cb::HurtAnimation { .. })).is_empty(),
        "{}",
        ctx(&ev)
    );
}

/// Enter lava (n), climb out to (0.5, 64, 0.5) at n+1 (path still touches
/// the lava block: re-ignite to 300), walk to (0.5, 64, 2.5) at n+2.
async fn burn_and_leave(s: &Server, a: &Client) -> u64 {
    let n = enter_lava(s, a).await;
    step(s, a, [0.5, 64.0, 0.5], false).await;
    step(s, a, [0.5, 64.0, 2.5], true).await;
    n
}
/// VANILLA: after leaving lava with 300 remaining fire ticks, Entity.baseTick
///   deals on_fire 1.0 whenever `remaining % 20 == 0`; the hits at 300 fall
///   inside the lava hit's damage cooldown, the remaining ones land every
///   20 ticks.
/// EXPECT: every on_fire DamageEvent is exactly 20 ticks after the previous
///   one, and each lowers health by exactly 1.0.
/// DETECTS: wrong burn interval or amount.
/// PRECONDITION (corrected 2026-12-06): food 17 / saturation 0 disables
///   FoodData natural regeneration (needs food >= 18). With the default
///   food 20 / saturation 5, the fast regen heal every 10 ticks coincides
///   with burn ticks, and vanilla's single per-tick SetHealth
///   (`ServerPlayer.doTick`: sent once when health changed) would then
///   show a net drop of 0, so the original precondition contradicted the
///   expectation.
#[tokio::test(start_paused = true)]
async fn burning_deals_one_every_20_ticks() {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    lava_pit(&s).await;
    let m = a.mark();
    let n = burn_and_leave(&s, &a).await;
    s.tick(120).await;
    let ev = a.events_since(m);
    let d: Vec<u64> = damage_events(&a, &ev, a.entity())
        .into_iter()
        .filter(|x| x.1 == "minecraft:on_fire")
        .map(|x| x.0)
        .collect();
    assert!(
        d.len() >= 4,
        "expected several on_fire hits in 120 ticks; got {d:?}\n{}",
        ctx(&ev)
    );
    assert!(
        d.windows(2).all(|w| w[1] - w[0] == 20),
        "on_fire hits must be 20 ticks apart: {d:?}"
    );
    let hs = healths(&ev);
    for t in &d {
        let before = hs.iter().filter(|x| x.0 < *t).map(|x| x.1).last();
        let at = hs.iter().filter(|x| x.0 == *t).map(|x| x.1).last();
        assert_eq!(
            at.zip(before).map(|(a, b)| b - a),
            Some(1.0),
            "health drop at on_fire tick {t} (n={n}); health {hs:?}"
        );
    }
}
/// VANILLA: timeline from Entity.baseTick + applyEffectsFromBlocks:
///   n+1: lava ignites to 300 and hits 4.0 (damage cooldown 20).
///   n+2: baseTick sees 300 (outside lava; on_fire 1.0 blocked by the
///        cooldown, 19 > 10 and 1 <= 4), decrements to 299; the exit path
///        (63 → 64) still crosses the lava AABB → re-ignite to 300.
///   n+3: baseTick sees 300 (blocked, cooldown 18) → 299; no more lava.
///   n+3+i sees 300 - i: hits when it is 280, 260, ..., 20 → 14 hits from
///   n+23 to n+283; at 0 burning stops.
/// EXPECT: 14 on_fire DamageEvents, consecutive gaps of 20, first hit at
///   n+23 (vanilla anchor) or n+24 (bounded alternation — see LIMITS).
/// DETECTS: wrong burn length (15 s from lava), extra/missing hits, burn
///   hits that ignore the damage cooldown, and the pre-sweep production
///   defect (pose-only hazards under ingress-first delivery hit at n+22,
///   outside the bound).
/// LIMITS: the absolute phase depends on pass delivery. The exit-tick
///   re-ignition sweep (Entity.checkInsideBlocks along the movement
///   segment) anchors the first hit at n+23 whenever the exit is observed
///   within one pass; a one-pass ingress lag (harness ENV — the pass
///   observes the stale pose twice, single current_thread runtime with
///   codegen-sensitive wake ordering) shifts every hit one tick later
///   (n+24). Both phases share count 14 + 20-tick cadence + full 300-tick
///   burn; deeper lags are not bounded (not observed in 16 runs).
#[tokio::test(start_paused = true)]
async fn lava_burn_lasts_fourteen_hits_after_leaving() {
    let (s, a) = setup().await;
    lava_pit(&s).await;
    let m = a.mark();
    let n = burn_and_leave(&s, &a).await;
    s.tick(320).await;
    let ev = a.events_since(m);
    let d: Vec<u64> = damage_events(&a, &ev, a.entity())
        .into_iter()
        .filter(|x| x.1 == "minecraft:on_fire")
        .map(|x| x.0)
        .collect();
    assert_eq!(d.len(), 14, "14 on_fire hits expected; {}", ctx(&ev));
    assert!(
        d.windows(2).all(|w| w[1] - w[0] == 20),
        "20-tick cadence expected; {d:?} (n={n})"
    );
    assert!(
        d[0] == n + 23 || d[0] == n + 24,
        "first hit must be the vanilla anchor (n+23) or the one-pass-lag
         phase (n+24); got n+{} (n={n})",
        d[0] - n
    );
}
/// VANILLA: WaterFluid.entityInside → EXTINGUISH → clearFire; the next
///   baseTick clears shared flag bit 0 and no further on_fire damage occurs.
/// EXPECT: after stepping into a water pit at (0, 63, 3), the on-fire flag
///   is cleared within 3 ticks and no on_fire DamageEvent follows in 60 ticks.
/// DETECTS: water not extinguishing burning players.
#[tokio::test(start_paused = true)]
async fn water_extinguishes_burning_player() {
    let (s, a) = setup().await;
    lava_pit(&s).await;
    s.fixture_block([0, 63, 3], "water", &[("level", "0")])
        .await;
    s.tick(2).await;
    enter_lava(&s, &a).await;
    step(&s, &a, [0.5, 64.0, 0.5], false).await;
    step(&s, &a, [0.5, 64.0, 3.5], false).await;
    let m = a.mark();
    send_move(&a, [0.5, 63.0, 3.5], true);
    let w = s.now();
    s.tick(60).await;
    let ev = a.events_since(m);
    let flags = on_fire_flag(&ev, a.entity());
    assert!(
        flags.iter().any(|&(t, f)| !f && t <= w + 3),
        "flag must clear within 3 ticks: {flags:?}\n{}",
        ctx(&ev)
    );
    let burns: Vec<_> = damage_events(&a, &ev, a.entity())
        .into_iter()
        .filter(|x| x.1 == "minecraft:on_fire")
        .collect();
    assert!(burns.is_empty(), "{burns:?}");
}
/// VANILLA: FireBlock (fireDamage 1.0): BaseFireBlock.entityInside → hurt
///   (in_fire, 1.0) on the first tick inside, regardless of ignition state.
/// EXPECT: DamageEvent minecraft:in_fire and SetHealth (19, 20, 5) at n+1.
/// DETECTS: fire blocks harmless, wrong damage type.
#[tokio::test(start_paused = true)]
async fn fire_block_deals_one_in_fire_damage() {
    let (s, a) = setup().await;
    s.fixture_block([3, 64, 0], "fire", &[]).await;
    s.tick(2).await;
    let m = a.mark();
    send_move(&a, [3.5, 64.0, 0.5], true);
    let n = s.now();
    s.tick(3).await;
    let ev = a.events_since(m);
    assert_eq!(
        damage_events(&a, &ev, a.entity()).first().cloned(),
        Some((n + 1, "minecraft:in_fire".to_string())),
        "{}",
        ctx(&ev)
    );
    assert_eq!(
        observed(&ev, n, 3).first().copied(),
        Some((1, 19.0, 20, 5.0))
    );
}
