//! Status effects: packets, durations, periodic effects, instant effects,
//! attribute modifiers, overlap rules.
//!
//! VANILLA:
//! - `fixture_effect` is the `/effect give` analogue (EffectCommands
//!   .giveEffect: `new MobEffectInstance(effect, duration, amplifier, false,
//!   particles=true)` → ambient false, visible true, showIcon true).
//! - LivingEntity.addEffect: new → onEffectAdded (ServerPlayer: UpdateMobEffect
//!   with blend=true → flags ambient 1 | visible 2 | icon 4 | blend 8 = 14);
//!   existing → MobEffectInstance.update, and if changed onEffectUpdated
//!   (UpdateMobEffect, blend=false → flags 6).
//! - LivingEntity.tickEffects (in baseTick, every doTick): MobEffectInstance
//!   .tickServer: `shouldApplyEffectTickThisTick(duration_remaining, amp)`
//!   then applyEffectTick, then duration - 1; at 0 the effect is removed
//!   (onEffectsRemoved → RemoveMobEffect); when the remaining duration after
//!   the decrement is a multiple of 600 it is re-sent (onEffectUpdated).
//! - Interval effects use the remaining duration as the clock:
//!   regeneration `50 >> amp`, poison `25 >> amp`, wither `40 >> amp`
//!   (interval 0 → every tick).
//!
//! TIMING: the effect is given at virtual tick `t0` (between ticks, no tick
//! elapsed); the k-th following doTick (k = 1, 2, ...) is observed at
//! `t0 + k` and sees remaining duration `D - k + 1`. Vitals are fixtured to
//! food 17 / saturation 0 so natural regeneration (HEAL_LEVEL 18) is off.
use super::*;
use crate::vanilla_likeness::harness::packets::AttributeSnapshot;

/// Fixture vitals (food 17, no natural regeneration), settle, then give the
/// effect. Returns (server, client, t0, mark taken before the effect).
async fn given(health: f32, effect: &str, amp: u8, ticks: i32) -> (Server, Client, u64, usize) {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, health, 17, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, effect, amp, ticks).await;
    (s, a, t0, m)
}
fn updates(ev: &[Event], me: i32, effect: i32) -> Vec<(u64, i32, i32, u8)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect {
                id,
                effect: f,
                amplifier,
                duration,
                flags,
            } if id == me && f == effect => Some((e.tick, amplifier, duration, flags)),
            _ => None,
        })
        .collect()
}
fn removals(ev: &[Event], me: i32, effect: i32) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::RemoveMobEffect { id, effect: f } if id == me && f == effect => Some(e.tick),
            _ => None,
        })
        .collect()
}
/// Health values of SetHealth packets with tick > t0, as (k, health).
fn health_steps(ev: &[Event], t0: u64) -> Vec<(u64, f32)> {
    healths(ev)
        .into_iter()
        .filter(|x| x.0 > t0)
        .map(|x| (x.0 - t0, x.1))
        .collect()
}
/// Ticks k (1-based, k <= duration) at which an interval effect applies.
fn interval_ticks(duration: i32, base: i32, amp: u8) -> Vec<u64> {
    let interval = base >> amp;
    (1..=duration)
        .filter(|&k| {
            let rem = duration - k + 1;
            if interval > 0 {
                rem % interval == 0
            } else {
                true
            }
        })
        .map(|k| k as u64)
        .collect()
}

macro_rules! add_packet {
    ($($name:ident: $effect:literal;)*) => {$(
        /// VANILLA: ServerPlayer.onEffectAdded → ClientboundUpdateMobEffectPacket
        ///   (entity id, effect holder id, amplifier, duration, flags) with
        ///   blend = true; `/effect give` instance: ambient false, visible
        ///   true, showIcon true → flags 2 | 4 | 8 = 14.
        /// EXPECT: the first UpdateMobEffect for this effect is (amp 0,
        ///   duration 200, flags 14), addressed to the player's entity id.
        /// DETECTS: unsupported effect, missing blend/icon/visible flag bits,
        ///   duration in seconds, wrong registry id.
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a, _t0, m) = given(20.0, $effect, 0, 200).await;
            s.tick(1).await;
            let ev = a.events_since(m);
            let u: Vec<_> = updates(&ev, a.entity(), vanilla::mob_effect($effect)).into_iter().map(|x| (x.1, x.2, x.3)).collect();
            assert_eq!(u.first().copied(), Some((0, 200, 14)), "UpdateMobEffect for {}; context:\n{}", $effect, ctx(&ev));
            a.assert_healthy();
        }
    )*};
}
add_packet! {
    add_packet_speed: "speed";
    add_packet_slowness: "slowness";
    add_packet_haste: "haste";
    add_packet_mining_fatigue: "mining_fatigue";
    add_packet_strength: "strength";
    add_packet_jump_boost: "jump_boost";
    add_packet_nausea: "nausea";
    add_packet_regeneration: "regeneration";
    add_packet_resistance: "resistance";
    add_packet_fire_resistance: "fire_resistance";
    add_packet_water_breathing: "water_breathing";
    add_packet_invisibility: "invisibility";
    add_packet_blindness: "blindness";
    add_packet_night_vision: "night_vision";
    add_packet_hunger: "hunger";
    add_packet_weakness: "weakness";
    add_packet_poison: "poison";
    add_packet_wither: "wither";
    add_packet_health_boost: "health_boost";
    add_packet_absorption: "absorption";
    add_packet_glowing: "glowing";
    add_packet_levitation: "levitation";
    add_packet_luck: "luck";
    add_packet_unluck: "unluck";
    add_packet_slow_falling: "slow_falling";
    add_packet_conduit_power: "conduit_power";
    add_packet_dolphins_grace: "dolphins_grace";
    add_packet_bad_omen: "bad_omen";
    add_packet_hero_of_the_village: "hero_of_the_village";
    add_packet_darkness: "darkness";
    add_packet_trial_omen: "trial_omen";
    add_packet_raid_omen: "raid_omen";
    add_packet_wind_charged: "wind_charged";
    add_packet_weaving: "weaving";
    add_packet_oozing: "oozing";
    add_packet_infested: "infested";
    add_packet_breath_of_the_nautilus: "breath_of_the_nautilus";
}

/// VANILLA: MobEffectInstance.amplifier is clamped to [0, 255]
///   (MAX_AMPLIFIER); `/effect give ... 100` keeps amplifier 100.
/// EXPECT: UpdateMobEffect amplifier 100.
/// DETECTS: implementation-specific amplifier caps.
#[tokio::test(start_paused = true)]
async fn large_amplifier_is_preserved() {
    let (s, a, _t0, m) = given(20.0, "speed", 100, 200).await;
    s.tick(1).await;
    let ev = a.events_since(m);
    assert_eq!(
        updates(&ev, a.entity(), vanilla::mob_effect("speed"))
            .first()
            .map(|x| x.1),
        Some(100),
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: an effect with duration D is removed in the D-th doTick after it
///   was added (tickDownDuration reaches 0 → tickServer false → removed).
/// EXPECT: RemoveMobEffect(speed) exactly at t0+40 for D = 40, and nothing
///   else removed earlier.
/// DETECTS: off-by-one expiry, wall-clock expiry.
#[tokio::test(start_paused = true)]
async fn effect_expires_after_exact_duration() {
    let (s, a, t0, m) = given(20.0, "speed", 0, 40).await;
    s.tick(45).await;
    let ev = a.events_since(m);
    assert_eq!(
        removals(&ev, a.entity(), vanilla::mob_effect("speed")),
        vec![t0 + 40],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: duration 1 → removed in the first doTick (t0+1).
/// EXPECT: RemoveMobEffect at t0+1.
#[tokio::test(start_paused = true)]
async fn one_tick_effect_expires_next_tick() {
    let (s, a, t0, m) = given(20.0, "speed", 0, 1).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    assert_eq!(
        removals(&ev, a.entity(), vanilla::mob_effect("speed")),
        vec![t0 + 1],
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: LivingEntity.tickEffects: `else if (effect.getDuration() % 600 ==
///   0) onEffectUpdated(effect, false, null)`, checked after the decrement.
///   D = 601 → remaining 600 after the first tick → re-sent at t0+1 with
///   duration 600 and flags 6 (no blend).
/// EXPECT: UpdateMobEffect stream [(add, 601, 14), (t0+1, 600, 6)].
/// DETECTS: missing periodic duration resync (client timers drift).
#[tokio::test(start_paused = true)]
async fn duration_resynced_at_multiple_of_600() {
    let (s, a, t0, m) = given(20.0, "speed", 0, 601).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    let u: Vec<_> = updates(&ev, a.entity(), vanilla::mob_effect("speed"))
        .into_iter()
        .map(|x| (x.0, x.2, x.3))
        .collect();
    assert_eq!(
        u.get(1).copied(),
        Some((t0 + 1, 600, 6)),
        "updates {u:?}; context:\n{}",
        ctx(&ev)
    );
}
/// VANILLA: D = 1200: resync when remaining hits 600 after the decrement,
///   i.e. at t0+600.
/// EXPECT: second UpdateMobEffect at t0+600 with duration 600, flags 6.
#[tokio::test(start_paused = true)]
async fn duration_resync_at_600_remaining_of_1200() {
    let (s, a, t0, m) = given(20.0, "speed", 0, 1200).await;
    s.tick(605).await;
    let ev = a.events_since(m);
    let u: Vec<_> = updates(&ev, a.entity(), vanilla::mob_effect("speed"))
        .into_iter()
        .map(|x| (x.0, x.2, x.3))
        .collect();
    assert_eq!(u.get(1).copied(), Some((t0 + 600, 600, 6)), "updates {u:?}");
}

macro_rules! interval_heal {
    ($($(#[$doc:meta])* $name:ident: amp = $amp:expr, duration = $d:expr, health = $h:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a, t0, m) = given($h, "regeneration", $amp, $d).await;
            s.tick($d as u64 + 3).await;
            let ev = a.events_since(m);
            let mut hp: f32 = $h;
            let want: Vec<(u64, f32)> = interval_ticks($d, 50, $amp).into_iter().filter_map(|k| if hp < 20.0 { hp = (hp + 1.0).min(20.0); Some((k, hp)) } else { None }).collect();
            assert_eq!(health_steps(&ev, t0), want, "regeneration amp {} duration {}: (ticks after /effect, health); context:\n{}", $amp, $d, ctx(&ev));
        }
    )*};
}
interval_heal! {
    /// VANILLA: RegenerationMobEffect: interval `50 >> 0` = 50 on the
    ///   remaining duration; D = 200 → remaining 200, 150, 100, 50 → heals at
    ///   k = 1, 51, 101, 151 (+1.0 each, only while health < max).
    /// EXPECT: SetHealth 11, 12, 13, 14 at t0+1, +51, +101, +151.
    /// DETECTS: interval counted from the start instead of remaining duration,
    ///   wrong interval.
    regeneration_0_duration_200_heals_on_remaining_multiples: amp = 0, duration = 200, health = 10.0;
    /// VANILLA: D = 199 → remaining 150, 100, 50 at k = 50, 100, 150 (no heal
    ///   at k = 1).
    /// EXPECT: SetHealth 11, 12, 13 at t0+50, +100, +150.
    /// DETECTS: first heal on the first tick regardless of duration.
    regeneration_0_duration_199_first_heal_at_50: amp = 0, duration = 199, health = 10.0;
    /// VANILLA: amp 1 → interval 25; D = 100 (golden apple) → k = 1, 26, 51, 76.
    /// EXPECT: SetHealth 11..14 at those ticks.
    regeneration_1_heals_every_25_ticks: amp = 1, duration = 100, health = 10.0;
    /// VANILLA: amp 2 → interval 12; D = 60 → remaining 60, 48, 36, 24, 12 →
    ///   k = 1, 13, 25, 37, 49.
    /// EXPECT: SetHealth 11..15 at those ticks.
    regeneration_2_heals_every_12_ticks: amp = 2, duration = 60, health = 10.0;
    /// VANILLA: amp 5 → interval `50 >> 5` = 1 → every tick; D = 8 → 8 heals.
    /// EXPECT: SetHealth 11..18 at t0+1..t0+8.
    regeneration_5_heals_every_tick: amp = 5, duration = 8, health = 10.0;
    /// VANILLA: amp 6 → `50 >> 6` = 0 → `interval > 0 ? ... : true` → every tick.
    /// EXPECT: SetHealth 11..15 at t0+1..t0+5 for D = 5.
    /// DETECTS: division by a zero interval / no healing at high amplifiers.
    regeneration_6_zero_interval_heals_every_tick: amp = 6, duration = 5, health = 10.0;
    /// VANILLA: RegenerationMobEffect heals only `if (health < maxHealth)`;
    ///   at 19.5 the first heal clamps to 20 and later ones do nothing.
    /// EXPECT: one SetHealth 20.0 at t0+1, nothing else.
    regeneration_clamps_at_max_health: amp = 1, duration = 100, health = 19.5;
}
/// VANILLA: regeneration at full health changes nothing → no SetHealth.
/// EXPECT: no SetHealth during the effect.
#[tokio::test(start_paused = true)]
async fn regeneration_at_full_health_sends_nothing() {
    let (s, a, t0, m) = given(20.0, "regeneration", 1, 100).await;
    s.tick(103).await;
    assert_eq!(health_steps(&a.events_since(m), t0), vec![]);
}

macro_rules! interval_harm {
    ($($(#[$doc:meta])* $name:ident: $effect:literal, base = $base:expr, amp = $amp:expr, duration = $d:expr, health = $h:expr, floor = $floor:expr, dtype = $dtype:literal;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a, t0, m) = given($h, $effect, $amp, $d).await;
            s.tick($d as u64 + 3).await;
            let ev = a.events_since(m);
            let mut hp: f32 = $h;
            let want: Vec<(u64, f32)> = interval_ticks($d, $base, $amp).into_iter().filter_map(|k| if hp > $floor { hp -= 1.0; Some((k, hp.max(0.0))) } else { None }).collect();
            assert_eq!(health_steps(&ev, t0), want, "{} amp {} duration {}: (ticks after /effect, health); context:\n{}", $effect, $amp, $d, ctx(&ev));
            let types: Vec<String> = damage_events(&a, &ev, a.entity()).into_iter().map(|x| x.1).collect();
            assert!(types.iter().all(|t| t == $dtype), "damage types {types:?}");
        }
    )*};
}
interval_harm! {
    /// VANILLA: PoisonMobEffect: interval `25 >> amp`; `if (health > 1)
    ///   hurtServer(magic, 1.0)`. D = 100, amp 0 → k = 1, 26, 51, 76.
    /// EXPECT: SetHealth 19, 18, 17, 16 at those ticks; DamageEvents minecraft:magic.
    poison_0_hits_every_25_ticks: "poison", base = 25, amp = 0, duration = 100, health = 20.0, floor = 1.0, dtype = "minecraft:magic";
    /// VANILLA: poison amp 1 → interval 12; D = 50 → remaining 48, 36, 24, 12
    ///   → k = 3, 15, 27, 39.
    poison_1_hits_every_12_ticks: "poison", base = 25, amp = 1, duration = 50, health = 20.0, floor = 1.0, dtype = "minecraft:magic";
    /// VANILLA: poison never takes the last heart: from 3 HP with amp 1 /
    ///   D = 100 (k = 5, 17, ...) health goes 2, 1 and then stays at 1.
    poison_stops_at_one_health: "poison", base = 25, amp = 1, duration = 100, health = 3.0, floor = 1.0, dtype = "minecraft:magic";
    /// VANILLA: WitherMobEffect: interval `40 >> amp`, hurtServer(wither, 1.0)
    ///   unconditionally. D = 100, amp 0 → remaining 80, 40 → k = 21, 61.
    /// EXPECT: SetHealth 19, 18; DamageEvents minecraft:wither.
    wither_0_hits_every_40_ticks: "wither", base = 40, amp = 0, duration = 100, health = 20.0, floor = 0.0, dtype = "minecraft:wither";
    /// VANILLA: wither amp 1 → interval 20; D = 60 → remaining 60, 40, 20 → k = 1, 21, 41.
    wither_1_hits_every_20_ticks: "wither", base = 40, amp = 1, duration = 60, health = 20.0, floor = 0.0, dtype = "minecraft:wither";
}
/// VANILLA: wither has no health floor (WitherMobEffect hurts regardless):
///   from 1 HP, D = 40 (remaining 40 → k = 1) kills the player.
/// EXPECT: SetHealth 0.0 at t0+1.
/// DETECTS: wither treated like poison (stopping at 1 HP).
#[tokio::test(start_paused = true)]
async fn wither_can_kill() {
    let (s, a, t0, m) = given(1.0, "wither", 0, 40).await;
    s.tick(3).await;
    let ev = a.events_since(m);
    assert_eq!(
        health_steps(&ev, t0).first().copied(),
        Some((1, 0.0)),
        "{}",
        ctx(&ev)
    );
}
/// VANILLA: poison amp 5 applies every tick (`25 >> 5` = 0), but each 1.0
///   magic hit sets damageCooldownTime = 20 and LivingEntity.hurtServer
///   rejects equal damage while it is > 10 (ServerPlayer.tick decrements it
///   once per tick), so hits land at k = 1, 11, 21, 31.
/// EXPECT: SetHealth 19, 18, 17, 16 at t0+1, +11, +21, +31 for D = 40.
/// DETECTS: missing damage cooldown for effect damage (one heart per tick).
#[tokio::test(start_paused = true)]
async fn poison_every_tick_is_limited_by_damage_cooldown() {
    let (s, a, t0, m) = given(20.0, "poison", 5, 40).await;
    s.tick(43).await;
    let ev = a.events_since(m);
    assert_eq!(
        health_steps(&ev, t0),
        vec![(1, 19.0), (11, 18.0), (21, 17.0), (31, 16.0)],
        "{}",
        ctx(&ev)
    );
}

macro_rules! instant {
    ($($(#[$doc:meta])* $name:ident: $effect:literal, amp = $amp:expr, health = $h:expr, after = $after:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a, t0, m) = given($h, $effect, $amp, 1).await;
            s.tick(3).await;
            let ev = a.events_since(m);
            assert_eq!(health_steps(&ev, t0), vec![(1, $after)], "{} amp {}; context:\n{}", $effect, $amp, ctx(&ev));
        }
    )*};
}
instant! {
    /// VANILLA: `/effect give instant_health` → duration 1 (EffectCommands
    ///   default for instantaneous effects) → InstantaneousMobEffect applies
    ///   while remaining >= 1 → HealOrHarmMobEffect.applyEffectTick heals
    ///   `4 << amp` = 4.
    /// EXPECT: SetHealth 14 at t0+1 (from 10).
    instant_health_0_heals_four: "instant_health", amp = 0, health = 10.0, after = 14.0;
    /// VANILLA: `4 << 1` = 8.
    /// EXPECT: SetHealth 18 at t0+1.
    instant_health_1_heals_eight: "instant_health", amp = 1, health = 10.0, after = 18.0;
    /// VANILLA: `4 << 2` = 16, clamped at max health.
    /// EXPECT: SetHealth 20 at t0+1.
    instant_health_2_clamps_at_max: "instant_health", amp = 2, health = 10.0, after = 20.0;
    /// VANILLA: HealOrHarmMobEffect harm: hurtServer(magic, `6 << amp`) = 6;
    ///   magic bypasses armor, no difficulty scaling (no causing entity).
    /// EXPECT: SetHealth 14 at t0+1 (from 20).
    instant_damage_0_deals_six: "instant_damage", amp = 0, health = 20.0, after = 14.0;
    /// VANILLA: `6 << 1` = 12.
    /// EXPECT: SetHealth 8 at t0+1.
    instant_damage_1_deals_twelve: "instant_damage", amp = 1, health = 20.0, after = 8.0;
}
/// VANILLA: SaturationMobEffect.applyEffectTick → FoodData.eat(amp + 1, 1.0)
///   → add(amp + 1, (amp + 1) × 1.0 × 2.0). From food 10 / saturation 0:
///   amp 0 → (11, 2.0), amp 1 → (12, 4.0).
/// EXPECT: SetHealth (h, 11, 2.0) resp. (h, 12, 4.0) at t0+1.
/// DETECTS: saturation effect missing or with wrong amounts.
async fn saturation_case(amp: u8, food: i32, sat: f32) {
    let (s, a) = setup().await;
    s.fixture_vitals(&a, 20.0, 10, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "saturation", amp, 1).await;
    s.tick(3).await;
    let ev = a.events_since(m);
    let got: Vec<_> = healths(&ev)
        .into_iter()
        .filter(|x| x.0 > t0)
        .map(|x| (x.0 - t0, x.2, x.3))
        .collect();
    assert_eq!(got, vec![(1, food, sat)], "{}", ctx(&ev));
}
#[tokio::test(start_paused = true)]
async fn saturation_0_adds_one_food_two_saturation() {
    saturation_case(0, 11, super::model::saturation(1, 1.0)).await;
}
#[tokio::test(start_paused = true)]
async fn saturation_1_adds_two_food_four_saturation() {
    saturation_case(1, 12, super::model::saturation(2, 1.0)).await;
}
/// VANILLA: getDamageAfterMagicAbsorb: resistance amp 0 → damage × 20 / 25:
///   instant damage 6 → 4.8 → health 15.2.
/// EXPECT: SetHealth 15.2 at the instant damage tick.
/// DETECTS: resistance ignored for magic, integer rounding.
#[tokio::test(start_paused = true)]
async fn resistance_0_reduces_instant_damage_by_a_fifth() {
    let (s, a, _t0, _m) = given(20.0, "resistance", 0, 600).await;
    s.tick(2).await;
    let m = a.mark();
    let t1 = s.now();
    s.fixture_effect(&a, "instant_damage", 0, 1).await;
    s.tick(3).await;
    let ev = a.events_since(m);
    let want = 20.0f32 - (6.0f32 * 20.0 / 25.0);
    assert_eq!(health_steps(&ev, t1), vec![(1, want)], "{}", ctx(&ev));
}
/// VANILLA: resistance amp 4 → `25 - 25 = 0` → damage 0 → health unchanged.
/// EXPECT: no SetHealth after instant damage.
/// DETECTS: resistance capped below immunity.
#[tokio::test(start_paused = true)]
async fn resistance_4_makes_immune_to_instant_damage() {
    let (s, a, _t0, _m) = given(20.0, "resistance", 4, 600).await;
    s.tick(2).await;
    let m = a.mark();
    let t1 = s.now();
    s.fixture_effect(&a, "instant_damage", 0, 1).await;
    s.tick(3).await;
    assert_eq!(health_steps(&a.events_since(m), t1), vec![]);
}
/// VANILLA: starve is in bypasses_effects → resistance does not reduce
///   starvation damage (getDamageAfterMagicAbsorb returns early).
/// EXPECT: with Resistance V, the starvation hit 80 ticks after food reaches 0
///   still deals 1.0.
#[tokio::test(start_paused = true)]
async fn resistance_does_not_reduce_starvation() {
    let (s, a) = setup().await;
    s.fixture_effect(&a, "resistance", 4, 2000).await;
    s.fixture_vitals(&a, 20.0, 1, 0.0, 3.96).await;
    s.tick(1).await;
    let m = a.mark();
    let n = super::food::jump(&s, &a).await;
    s.tick(85).await;
    let ev = a.events_since(m);
    assert_eq!(
        super::food::observed(&ev, n, 85),
        vec![(1, 20.0, 0, 0.0), (80, 19.0, 0, 0.0)],
        "{}",
        ctx(&ev)
    );
}

macro_rules! absorption_amount {
    ($($name:ident: amp = $amp:expr, value = $v:expr;)*) => {$(
        /// VANILLA: AbsorptionMobEffect.onEffectStarted →
        ///   setAbsorptionAmount(max(current, 4 × (1 + amp))); Player entity
        ///   data index 17 (FLOAT).
        /// EXPECT: the last absorption data value is 4 × (amp + 1).
        /// DETECTS: missing absorption hearts, wrong scaling.
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a, _t0, m) = given(20.0, "absorption", $amp, 600).await;
            s.tick(2).await;
            let ev = a.events_since(m);
            assert_eq!(meta(&ev, a.entity(), META_ABSORPTION).last().map(|x| x.1.clone()), Some(MetaValue::Float($v)), "{}", ctx(&ev));
        }
    )*};
}
absorption_amount! {
    absorption_0_grants_four: amp = 0, value = 4.0;
    absorption_1_grants_eight: amp = 1, value = 8.0;
    absorption_3_grants_sixteen: amp = 3, value = 16.0;
}

/// The last UpdateAttributes snapshot for `attribute` addressed to the player.
fn last_attribute(ev: &[Event], me: i32, attribute: &str) -> Option<AttributeSnapshot> {
    let want = vanilla::attribute(attribute);
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id, values } if *id == me => {
                values.iter().find(|v| v.attribute == want).cloned()
            }
            _ => None,
        })
        .last()
}
macro_rules! attribute_modifier {
    ($($(#[$doc:meta])* $name:ident: $effect:literal, amp = $amp:expr, attribute = $attr:literal, base = $base:expr, id = $id:literal, amount = $amount:expr, op = $op:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a, _t0, m) = given(20.0, $effect, $amp, 600).await;
            s.tick(2).await;
            let ev = a.events_since(m);
            let snap = last_attribute(&ev, a.entity(), $attr);
            let want = AttributeSnapshot { attribute: vanilla::attribute($attr), base: $base, modifiers: vec![($id.to_string(), $amount, $op)] };
            assert_eq!(snap, Some(want), "UpdateAttributes {} after {} amp {}; context:\n{}", $attr, $effect, $amp, ctx(&ev));
        }
    )*};
}
attribute_modifier! {
    /// VANILLA: MobEffects.SPEED: movement_speed modifier id
    ///   minecraft:effect.speed, amount 0.20000000298023224 × (amp + 1),
    ///   ADD_MULTIPLIED_TOTAL (op 2); movement_speed is syncable, player base
    ///   0.10000000149011612 (Player.createAttributes). ServerEntity
    ///   .sendDirtyEntityData sends the dirty attribute to the player itself.
    /// EXPECT: snapshot {movement_speed, base 0.10000000149011612,
    ///   [(minecraft:effect.speed, 0.20000000298023224, 2)]}.
    /// DETECTS: speed folded into the base value, wrong id/operation.
    speed_0_attribute_modifier: "speed", amp = 0, attribute = "movement_speed", base = 0.10000000149011612, id = "minecraft:effect.speed", amount = 0.20000000298023224, op = 2;
    /// VANILLA: AttributeTemplate.create: amount × (amp + 1) → 0.4000000059604645.
    speed_1_attribute_modifier: "speed", amp = 1, attribute = "movement_speed", base = 0.10000000149011612, id = "minecraft:effect.speed", amount = 0.20000000298023224 * 2.0, op = 2;
    /// VANILLA: MobEffects.SLOWNESS: -0.15000000596046448 × (amp + 1), op 2.
    slowness_0_attribute_modifier: "slowness", amp = 0, attribute = "movement_speed", base = 0.10000000149011612, id = "minecraft:effect.slowness", amount = -0.15000000596046448, op = 2;
    /// VANILLA: slowness amp 3 → -0.15000000596046448 × 4.
    slowness_3_attribute_modifier: "slowness", amp = 3, attribute = "movement_speed", base = 0.10000000149011612, id = "minecraft:effect.slowness", amount = -0.15000000596046448 * 4.0, op = 2;
    /// VANILLA: MobEffects.JUMP_BOOST: safe_fall_distance (base 3.0) +1.0 × (amp + 1), op 0.
    jump_boost_1_attribute_modifier: "jump_boost", amp = 1, attribute = "safe_fall_distance", base = 3.0, id = "minecraft:effect.jump_boost", amount = 2.0, op = 0;
    /// VANILLA: MobEffects.HEALTH_BOOST: max_health (base 20) +4.0 × (amp + 1), op 0.
    health_boost_0_attribute_modifier: "health_boost", amp = 0, attribute = "max_health", base = 20.0, id = "minecraft:effect.health_boost", amount = 4.0, op = 0;
    /// VANILLA: MobEffects.ABSORPTION: max_absorption (base 0) +4.0 × (amp + 1), op 0.
    absorption_1_attribute_modifier: "absorption", amp = 1, attribute = "max_absorption", base = 0.0, id = "minecraft:effect.absorption", amount = 8.0, op = 0;
    /// VANILLA: MobEffects.LUCK: luck (syncable, base 0) +1.0 × (amp + 1), op 0.
    luck_0_attribute_modifier: "luck", amp = 0, attribute = "luck", base = 0.0, id = "minecraft:effect.luck", amount = 1.0, op = 0;
    /// VANILLA: MobEffects.UNLUCK: luck -1.0 × (amp + 1), op 0.
    unluck_0_attribute_modifier: "unluck", amp = 0, attribute = "luck", base = 0.0, id = "minecraft:effect.unluck", amount = -1.0, op = 0;
}
/// VANILLA: MobEffects.HASTE (`MobEffects.java:18`): attack_speed (syncable,
///   base 4.0, `Attributes.java:16`; `Player.createAttributes` `Player.java:210`)
///   modifier `minecraft:effect.haste` +0.10000000149011612 × (amp + 1)
///   (`MobEffect.AttributeTemplate.create` `MobEffect.java:214-218`),
///   ADD_MULTIPLIED_TOTAL (op 2); amp 0 → +0.10000000149011612. The snapshot
///   carries EVERY instance modifier (`AttributeInstance.getModifiers`
///   `AttributeInstance.java:61-63`,
///   `ClientboundUpdateAttributesPacket.java:25-36`). Join-empty (Row 3): a
///   fresh `Player` has an empty `Container` (`placeNewPlayer`), the hand
///   holds nothing, so the sword's MAINHAND `minecraft:base_attack_speed`
///   -2.4 modifier ((double) -2.4F, `Items.java:1317 sword(IRON, 3.0, -2.4)`
///   + `ToolMaterial.createSwordAttributes`, `Item.BASE_ATTACK_SPEED_ID`,
///   ADD_VALUE op 0) is absent — `LivingEntity.collectEquipmentChanges`
///   (`LivingEntity.java:3105+`) sees no held item to apply.
/// EXPECT: snapshot {attack_speed, base 4.0, [(minecraft:effect.haste,
///   0.10000000149011612, 2)]} — exactly one modifier; any equipment
///   modifier (sword or otherwise) reappearing fails the equality.
/// DETECTS: missing/duplicated effect modifier, wrong op or amp scaling,
///   and any equipment modifier in the snapshot.
/// LIMITS: amendment 2026-12-24 (SUR-16, join-empty Row 3): the 2026-12-22
///   (G-A) EXPECT encoded the factory iron sword's equipment modifier; under
///   the join-empty policy the hand is empty and the effect-only snapshot is
///   re-derived term-by-term from the unz cites above (amended bytes equal
///   the captured left stream, `sur16-observed-stream.log`). Fresh
///   non-author validator re-audit pending — not self-accepted.
#[tokio::test(start_paused = true)]
async fn haste_0_attribute_modifier() {
    let (s, a, _t0, m) = given(20.0, "haste", 0, 600).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let snap = last_attribute(&ev, a.entity(), "attack_speed");
    let want = AttributeSnapshot {
        attribute: vanilla::attribute("attack_speed"),
        base: 4.0,
        modifiers: vec![(
            "minecraft:effect.haste".to_string(),
            0.10000000149011612,
            2,
        )],
    };
    assert_eq!(
        snap,
        Some(want),
        "UpdateAttributes attack_speed after haste amp 0; context:\n{}",
        ctx(&ev)
    );
}
/// VANILLA: MobEffects.MINING_FATIGUE (`MobEffects.java:19`): attack_speed
///   modifier `minecraft:effect.mining_fatigue` -0.10000000149011612 ×
///   (amp + 1) (`MobEffect.AttributeTemplate.create` `MobEffect.java:214-218`),
///   ADD_MULTIPLIED_TOTAL (op 2); amp 2 → -0.30000000447034836. Join-empty
///   (Row 3): the hand is empty, so — exactly as in `haste_0_attribute_modifier`
///   above — the sword's MAINHAND `minecraft:base_attack_speed` -2.4 modifier
///   (`Items.java:1317` + `ToolMaterial.createSwordAttributes`, op 0) is
///   absent (`LivingEntity.collectEquipmentChanges` `LivingEntity.java:3105+`);
///   the snapshot carries every remaining instance modifier
///   (`AttributeInstance.java:61-63`, `ClientboundUpdateAttributesPacket.java:25-36`).
/// EXPECT: snapshot {attack_speed, base 4.0, [(minecraft:effect.mining_fatigue,
///   -0.30000000447034836, 2)]} — exactly one modifier; any equipment
///   modifier reappearing fails the equality.
/// DETECTS: missing/duplicated effect modifier, wrong op or amp scaling (×3),
///   and any equipment modifier in the snapshot.
/// LIMITS: amendment 2026-12-24 (SUR-16, join-empty Row 3): the 2026-12-22
///   (G-A) EXPECT encoded the factory iron sword's equipment modifier; under
///   the join-empty policy the hand is empty and the effect-only snapshot is
///   re-derived term-by-term from the unz cites above (amended bytes equal
///   the captured left stream, `sur16-observed-stream.log`). Fresh
///   non-author validator re-audit pending — not self-accepted.
#[tokio::test(start_paused = true)]
async fn mining_fatigue_2_attribute_modifier() {
    let (s, a, _t0, m) = given(20.0, "mining_fatigue", 2, 600).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let snap = last_attribute(&ev, a.entity(), "attack_speed");
    let want = AttributeSnapshot {
        attribute: vanilla::attribute("attack_speed"),
        base: 4.0,
        modifiers: vec![(
            "minecraft:effect.mining_fatigue".to_string(),
            -0.30000000447034836,
            2,
        )],
    };
    assert_eq!(
        snap,
        Some(want),
        "UpdateAttributes attack_speed after mining_fatigue amp 2; context:\n{}",
        ctx(&ev)
    );
}
/// VANILLA: onEffectsRemoved → MobEffect.removeAttributeModifiers; the
///   attribute becomes dirty and is re-sent without the modifier.
/// EXPECT: after speed (D = 20) expires, the last movement_speed snapshot is
///   {base 0.10000000149011612, no modifiers}.
/// DETECTS: modifiers left on the client after expiry.
#[tokio::test(start_paused = true)]
async fn speed_modifier_removed_on_expiry() {
    let (s, a, _t0, m) = given(20.0, "speed", 1, 20).await;
    s.tick(25).await;
    let ev = a.events_since(m);
    let want = AttributeSnapshot {
        attribute: vanilla::attribute("movement_speed"),
        base: 0.10000000149011612,
        modifiers: vec![],
    };
    assert_eq!(
        last_attribute(&ev, a.entity(), "movement_speed"),
        Some(want),
        "{}",
        ctx(&ev)
    );
}
macro_rules! unsynced_attribute {
    ($($(#[$doc:meta])* $name:ident: $effect:literal, attribute = $attr:literal;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a, _t0, m) = given(20.0, $effect, 0, 600).await;
            s.tick(3).await;
            let ev = a.events_since(m);
            assert_eq!(last_attribute(&ev, a.entity(), $attr), None, "{} is not syncable (Attributes.java); context:\n{}", $attr, ctx(&ev));
        }
    )*};
}
unsynced_attribute! {
    /// VANILLA: Attributes.ATTACK_DAMAGE is not `setSyncable(true)`, so the
    ///   strength modifier (+3 × (amp + 1)) never appears in
    ///   ClientboundUpdateAttributesPacket (AttributeMap.getAttributesToSync).
    /// EXPECT: no attack_damage snapshot after strength.
    /// DETECTS: server-only attributes leaked to the client.
    strength_does_not_sync_attack_damage: "strength", attribute = "attack_damage";
    /// VANILLA: weakness (-4 × (amp + 1) attack_damage) likewise unsynced.
    weakness_does_not_sync_attack_damage: "weakness", attribute = "attack_damage";
    /// VANILLA: invisibility's waypoint_transmit_range modifier is not syncable.
    invisibility_does_not_sync_waypoint_range: "invisibility", attribute = "waypoint_transmit_range";
}
/// VANILLA: LivingEntity.updateInvisibilityStatus → setInvisible(true) →
///   shared flag bit 5 (Entity.FLAG_INVISIBLE) in entity data index 0;
///   cleared again when the effect ends.
/// EXPECT: a shared-flags value with 0x20 set after the effect is given and a
///   later one with 0x20 clear after it expires (D = 20).
/// DETECTS: invisibility without the entity flag, flag stuck after expiry.
#[tokio::test(start_paused = true)]
async fn invisibility_sets_and_clears_shared_flag() {
    let (s, a, t0, m) = given(20.0, "invisibility", 0, 20).await;
    s.tick(25).await;
    let ev = a.events_since(m);
    let f: Vec<(u64, bool)> = meta(&ev, a.entity(), META_SHARED_FLAGS)
        .into_iter()
        .filter_map(|(t, v)| match v {
            MetaValue::Byte(b) => Some((t, b & 0x20 != 0)),
            _ => None,
        })
        .collect();
    assert!(
        f.iter().any(|&(t, inv)| inv && t <= t0 + 2),
        "invisible flag not set: {f:?}"
    );
    assert_eq!(
        f.last().map(|x| x.1),
        Some(false),
        "invisible flag not cleared after expiry: {f:?}"
    );
}

// ---- overlap rules (MobEffectInstance.update) ------------------------------

/// Gives speed (amp1, d1) at t0, waits `gap` ticks, gives speed (amp2, d2)
/// at t1; returns (client, t0, t1, speed UpdateMobEffect list, removal ticks).
async fn overlap(
    amp1: u8,
    d1: i32,
    gap: u64,
    amp2: u8,
    d2: i32,
    total: u64,
) -> (u64, u64, Vec<(u64, i32, i32, u8)>, Vec<u64>, String) {
    let (s, a, t0, m) = given(20.0, "speed", amp1, d1).await;
    s.tick(gap).await;
    let t1 = s.now();
    s.fixture_effect(&a, "speed", amp2, d2).await;
    s.tick(total).await;
    let ev = a.events_since(m);
    let me = a.entity();
    let id = vanilla::mob_effect("speed");
    (
        t0,
        t1,
        updates(&ev, me, id),
        removals(&ev, me, id),
        ctx(&ev),
    )
}
/// VANILLA: update(): higher amplifier with SHORTER duration → the old
///   instance becomes the hidden effect, the new one is active (packet amp 1,
///   200, flags 6). Both tick down; when the active one reaches 0
///   (t1+200) it downgrades to the hidden one (amp 0, 590 - 200 = 390) and
///   onEffectUpdated re-sends it.
/// EXPECT: updates [(add amp0 600 14), (t1, 1, 200, 6), (t1+200, 0, 390, 6)],
///   no removal before t1+390.
/// DETECTS: stronger effect discarding the weaker longer one.
#[tokio::test(start_paused = true)]
async fn stronger_shorter_effect_hides_and_restores_weaker() {
    let (t0, t1, u, r, c) = overlap(0, 600, 10, 1, 200, 205).await;
    let _ = t0;
    assert_eq!(
        u.get(1..).map(|x| x.to_vec()),
        Some(vec![(t1, 1, 200, 6), (t1 + 200, 0, 390, 6)]),
        "updates {u:?}\n{c}"
    );
    assert!(r.is_empty(), "removed {r:?}");
}
/// VANILLA: update(): lower amplifier with LONGER duration → stored as the
///   hidden effect silently (changed = false, no packet); at t1+190 (active
///   amp 1 runs out) it becomes active with 600 - 190 = 410 remaining.
/// EXPECT: updates [(add amp1 200 14), (t1+190, 0, 410, 6)].
/// DETECTS: weaker effect overriding the stronger one, or being dropped.
#[tokio::test(start_paused = true)]
async fn weaker_longer_effect_is_hidden_until_stronger_expires() {
    let (_t0, t1, u, r, c) = overlap(1, 200, 10, 0, 600, 195).await;
    assert_eq!(
        u.get(1..).map(|x| x.to_vec()),
        Some(vec![(t1 + 190, 0, 410, 6)]),
        "updates {u:?}\n{c}"
    );
    assert!(r.is_empty(), "removed {r:?}");
}
/// VANILLA: same amplifier, longer duration → duration replaced (packet
///   flags 6); removal t1+300.
/// EXPECT: updates [(add), (t1, 0, 300, 6)]; RemoveMobEffect at t1+300.
#[tokio::test(start_paused = true)]
async fn same_amplifier_longer_duration_extends() {
    let (_t0, t1, u, r, c) = overlap(0, 100, 10, 0, 300, 305).await;
    assert_eq!(
        u.get(1..).map(|x| x.to_vec()),
        Some(vec![(t1, 0, 300, 6)]),
        "updates {u:?}\n{c}"
    );
    assert_eq!(r, vec![t1 + 300]);
}
/// VANILLA: same amplifier, shorter duration → no change, no packet; the
///   original expires at t0+300.
/// EXPECT: only the add packet; RemoveMobEffect at t0+300.
/// DETECTS: shorter re-application truncating an effect.
#[tokio::test(start_paused = true)]
async fn same_amplifier_shorter_duration_is_ignored() {
    let (t0, _t1, u, r, c) = overlap(0, 300, 10, 0, 100, 295).await;
    assert_eq!(u.len(), 1, "updates {u:?}\n{c}");
    assert_eq!(r, vec![t0 + 300]);
}
/// VANILLA: higher amplifier with longer duration → replaced, no hidden
///   effect; removal at t1+300.
/// EXPECT: updates [(add), (t1, 1, 300, 6)]; RemoveMobEffect at t1+300.
#[tokio::test(start_paused = true)]
async fn stronger_longer_effect_replaces() {
    let (_t0, t1, u, r, c) = overlap(0, 100, 10, 1, 300, 305).await;
    assert_eq!(
        u.get(1..).map(|x| x.to_vec()),
        Some(vec![(t1, 1, 300, 6)]),
        "updates {u:?}\n{c}"
    );
    assert_eq!(r, vec![t1 + 300]);
}
/// VANILLA: lower amplifier and shorter duration → nothing changes.
/// EXPECT: only the add packet; removal at t0+300.
#[tokio::test(start_paused = true)]
async fn weaker_shorter_effect_is_ignored() {
    let (t0, _t1, u, r, c) = overlap(1, 300, 10, 0, 100, 295).await;
    assert_eq!(u.len(), 1, "updates {u:?}\n{c}");
    assert_eq!(r, vec![t0 + 300]);
}
/// VANILLA: stronger-shorter hides the weaker one, and the movement_speed
///   modifier follows the active instance (onEffectUpdated refreshes
///   attribute modifiers): amount 0.4000000059604645 while amp 1 is active.
/// EXPECT: movement_speed snapshot after the upgrade has amount 0.20000000298023224 × 2.
#[tokio::test(start_paused = true)]
async fn upgrade_refreshes_speed_modifier() {
    let (s, a, _t0, m) = given(20.0, "speed", 0, 600).await;
    s.tick(10).await;
    s.fixture_effect(&a, "speed", 1, 200).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let want = AttributeSnapshot {
        attribute: vanilla::attribute("movement_speed"),
        base: 0.10000000149011612,
        modifiers: vec![(
            "minecraft:effect.speed".into(),
            0.20000000298023224 * 2.0,
            2,
        )],
    };
    assert_eq!(
        last_attribute(&ev, a.entity(), "movement_speed"),
        Some(want),
        "{}",
        ctx(&ev)
    );
}
