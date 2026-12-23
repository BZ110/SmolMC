//! Air supply and drowning.
//!
//! VANILLA: LivingEntity.baseTick (inside ServerPlayer.doTick): if
//! `isEyeInFluid(WATER)` and the player can drown (no water breathing,
//! not invulnerable): `setAirSupply(decreaseAirSupply(air))` (air - 1;
//! respiration may skip), and when `air <= -20` (shouldTakeDrowningDamage):
//! `setAirSupply(0)`, broadcastEntityEvent(67), hurtServer(drown, 2.0).
//! Otherwise, if air < max (300, Entity.getMaxAirSupply): `air =
//! min(air + 4, 300)`. Air is entity data index 1 (INT), synced to the
//! player by its tracker (ServerEntity.sendDirtyEntityData) in the next
//! level tick.
//!
//! SETUP: a 1×1 shaft of water sources at (0, 61..=63, 0) replacing dirt
//! and grass under spawn; the player stands on bedrock top (y = 61.0) with
//! eyes at 62.62, inside water (EntityFluidInteraction eyesInside). The
//! shaft is enclosed by dirt/grass, so it cannot spread. The move into the
//! shaft is sent at tick `n`; the first underwater doTick is `n + 1`.
use super::*;

pub(super) async fn water_shaft(s: &Server) {
    for y in 61..=63 {
        s.fixture_block([0, y, 0], "water", &[("level", "0")]).await;
    }
    s.tick(2).await;
}
/// Enters the shaft; returns `n`.
async fn submerge(s: &Server, a: &Client) -> u64 {
    send_move(a, [0.5, 61.0, 0.5], true);
    // No settle: the move must land one virtual tick AFTER the send so the
    // first underwater doTick is n + 1 (the row anchor; same pattern as
    // fire.rs `enter_lava`, whose first lava hit is n + 1). Settling here
    // pinned ingress into tick n itself, letting tick n's hazard pass see
    // the water and shifting every air event one tick early (observed
    // drown at n + 319). The pre-settle variant slipped to n + 2 in 1/5
    // repeats; if that reappears, the ingress wake ordering is the defect
    // to fix in production/harness — not a settle here.
    let n = s.now();
    s.tick(1).await;
    n
}
fn air_values(ev: &[Event], me: i32) -> Vec<(u64, i32)> {
    meta(ev, me, META_AIR)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Int(i) => Some((t, i)),
            _ => None,
        })
        .collect()
}

/// VANILLA: air decreases by exactly 1 per underwater tick (no respiration).
/// EXPECT: the first 30 air values the player receives are 299, 298, ..., 270.
/// DETECTS: faster/slower air loss, batched air updates.
#[tokio::test(start_paused = true)]
async fn air_decreases_one_per_tick_underwater() {
    let (s, a) = setup().await;
    water_shaft(&s).await;
    let m = a.mark();
    submerge(&s, &a).await;
    s.tick(35).await;
    let ev = a.events_since(m);
    let v: Vec<i32> = air_values(&ev, a.entity())
        .into_iter()
        .map(|x| x.1)
        .take(30)
        .collect();
    assert_eq!(v, (270..=299).rev().collect::<Vec<_>>(), "{}", ctx(&ev));
}
/// VANILLA: air goes 300 → 0 in 300 ticks and to -20 after 20 more; the
///   first drowning hit is in the 320th underwater doTick (n+320).
/// EXPECT: first minecraft:drown DamageEvent at n+320.
/// DETECTS: drowning at air 0, wrong start air (not 300).
#[tokio::test(start_paused = true)]
async fn first_drowning_damage_after_320_ticks() {
    let (s, a) = setup().await;
    water_shaft(&s).await;
    let m = a.mark();
    let n = submerge(&s, &a).await;
    s.tick(330).await;
    let ev = a.events_since(m);
    let d = damage_events(&a, &ev, a.entity());
    assert_eq!(
        d.first().cloned(),
        Some((n + 320, "minecraft:drown".to_string())),
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: after a drowning hit air is set to 0, so the next hit comes 20
///   ticks later (air 0 → -20).
/// EXPECT: drown DamageEvents at n+320, n+340, n+360.
/// DETECTS: per-tick drowning, air not reset to 0.
#[tokio::test(start_paused = true)]
async fn drowning_repeats_every_20_ticks() {
    let (s, a) = setup().await;
    water_shaft(&s).await;
    let m = a.mark();
    let n = submerge(&s, &a).await;
    s.tick(365).await;
    let ev = a.events_since(m);
    let d: Vec<u64> = damage_events(&a, &ev, a.entity())
        .into_iter()
        .filter(|x| x.1 == "minecraft:drown")
        .map(|x| x.0)
        .collect();
    assert_eq!(d, vec![n + 320, n + 340, n + 360], "{}", ctx(&ev));
}
/// VANILLA: drowning damage is 2.0 (`hurtServer(drown, 2.0F)`); drown is
///   not scaled (no causing entity) and bypasses armor.
/// EXPECT: health 18.0 after the first hit, 16.0 after the second.
/// LIMITS: food 17 and no saturation disable natural regeneration, which
/// otherwise changes health between the two hits 20 ticks apart.
#[tokio::test(start_paused = true)]
async fn drowning_damage_is_two() {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    water_shaft(&s).await;
    let m = a.mark();
    let n = submerge(&s, &a).await;
    s.tick(345).await;
    let ev = a.events_since(m);
    let h: Vec<f32> = healths(&ev)
        .into_iter()
        .filter(|x| x.0 > n)
        .map(|x| x.1)
        .collect();
    assert_eq!(
        h.get(..2),
        Some(&[18.0f32, 16.0][..]),
        "health values {h:?}; context:\n{}",
        ctx(&ev)
    );
}
/// VANILLA: the drowning tick sets air to 0 before the data is synced, so
///   the client sees ..., -18, -19, 0, -1, ... (never -20).
/// EXPECT: the air values received around the first hit are -19 then 0 then -1.
/// DETECTS: air left at -20, negative air not synced.
#[tokio::test(start_paused = true)]
async fn air_resets_to_zero_on_drowning() {
    let (s, a) = setup().await;
    water_shaft(&s).await;
    let m = a.mark();
    submerge(&s, &a).await;
    s.tick(330).await;
    let ev = a.events_since(m);
    let v: Vec<i32> = air_values(&ev, a.entity())
        .into_iter()
        .map(|x| x.1)
        .collect();
    let i = v
        .iter()
        .position(|&x| x == -19)
        .unwrap_or_else(|| panic!("air never reached -19: {v:?}"));
    assert_eq!(v.get(i..i + 3), Some(&[-19, 0, -1][..]), "air values {v:?}");
    assert!(!v.contains(&-20), "-20 must never be synced: {v:?}");
}
/// VANILLA: each drowning hit broadcasts entity event 67 (drown bubbles) via
///   Level.broadcastEntityEvent, which includes the player itself.
/// EXPECT: EntityEvent(self, 67) at n+320 (the damage tick).
#[tokio::test(start_paused = true)]
async fn drowning_sends_entity_event_67() {
    let (s, a) = setup().await;
    water_shaft(&s).await;
    let m = a.mark();
    let n = submerge(&s, &a).await;
    s.tick(325).await;
    let ev = a.events_since(m);
    let me = a.entity();
    let e67: Vec<u64> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id, event: 67 } if id == me => Some(e.tick),
            _ => None,
        })
        .collect();
    assert_eq!(e67, vec![n + 320], "{}", ctx(&ev));
}
/// VANILLA: out of water air regenerates by 4 per tick up to 300
///   (`increaseAirSupply`: min(air + 4, maxAirSupply)).
/// EXPECT: after 50 ticks underwater and climbing out, every received air
///   value is the previous + 4 (capped at 300) and the last is 300.
/// DETECTS: instant refill, +1 per tick refill, refill past 300.
#[tokio::test(start_paused = true)]
async fn air_regenerates_four_per_tick() {
    let (s, a) = setup().await;
    water_shaft(&s).await;
    submerge(&s, &a).await;
    s.tick(50).await;
    let me = a.entity();
    let all = a.st().events.clone();
    let before = air_values(&all, me)
        .last()
        .map(|x| x.1)
        .expect("air values while submerged");
    let m = a.mark();
    step(&s, &a, [0.5, 64.0, 0.5], false).await;
    step(&s, &a, [2.5, 64.0, 0.5], true).await;
    s.tick(40).await;
    let ev = a.events_since(m);
    let v: Vec<i32> = air_values(&ev, a.entity())
        .into_iter()
        .map(|x| x.1)
        .collect();
    // Vanilla `ServerEntity.sendDirtyEntityData` syncs inside `level.tick()` BEFORE
    // `tickConnection()` -> `ServerPlayer.doTick()`, so `before` was tick n+50's air
    // while doTick left `before - 1` at the end of tick n+51; refilling by +4 starts
    // from `(before - 1).min(300)` (`249 -> 253 -> 257 ... -> 300`).
    let mut want = Vec::new();
    let mut x = (before - 1).max(-20);
    while x < 300 {
        x = (x + 4).min(300);
        want.push(x);
    }
    let start = v.iter().position(|&y| y > before).unwrap_or(v.len());
    assert_eq!(
        v[start..].to_vec(),
        want,
        "air after leaving water (last underwater {before}): {v:?}"
    );
}
/// VANILLA: MobEffectUtil.hasWaterBreathing (WATER_BREATHING or
///   CONDUIT_POWER) → canDrownInWater false → air is not decreased.
/// EXPECT: no air value below 300 during 60 ticks underwater.
#[tokio::test(start_paused = true)]
async fn water_breathing_keeps_full_air() {
    let (s, a) = setup().await;
    water_shaft(&s).await;
    s.fixture_effect(&a, "water_breathing", 0, 2000).await;
    s.tick(1).await;
    let m = a.mark();
    submerge(&s, &a).await;
    s.tick(60).await;
    let ev = a.events_since(m);
    let low: Vec<_> = air_values(&ev, a.entity())
        .into_iter()
        .filter(|x| x.1 < 300)
        .collect();
    assert!(low.is_empty(), "{low:?}");
}
/// VANILLA: air only decreases when the EYES are in water
///   (`isEyeInFluid(WATER)`); feet-deep water (one source at y=64, eyes at
///   65.62 in air) does not consume air.
/// EXPECT: no air value below 300 during 60 ticks standing in shallow water.
/// DETECTS: drowning based on feet/body contact.
#[tokio::test(start_paused = true)]
async fn shallow_water_does_not_consume_air() {
    let (s, a) = setup().await;
    s.fixture_block([3, 64, 0], "water", &[("level", "0")])
        .await;
    s.tick(2).await;
    let m = a.mark();
    step(&s, &a, [3.5, 64.0, 0.5], true).await;
    s.tick(60).await;
    let ev = a.events_since(m);
    let low: Vec<_> = air_values(&ev, a.entity())
        .into_iter()
        .filter(|x| x.1 < 300)
        .collect();
    assert!(low.is_empty(), "{low:?}");
}
