//! Status effects on the attacker's side of melee: attack-speed effects
//! (Haste, Mining Fatigue) and the attack strength they produce, Strength and
//! Weakness boundaries the existing suites do not reach, crit eligibility
//! under Slow Falling, Levitation and Darkness, Invisibility on the target,
//! and how effects are shown to other players.
//! Status: AWAITING INDEPENDENT VALIDATION.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/effect/MobEffects.java`: HASTE / MINING_FATIGUE add
//!   `±0.10000000149011612 × (amp + 1)` to `attack_speed` as
//!   ADD_MULTIPLIED_TOTAL; STRENGTH `+3.0 × (amp + 1)` and WEAKNESS
//!   `-4.0 × (amp + 1)` to `attack_damage` as ADD_VALUE
//!   (`MobEffect.AttributeTemplate.create`).
//! - `world/entity/ai/attributes/AttributeInstance.java` `calculateValue`:
//!   base + ADD_VALUE sum, then × (1 + amount) per ADD_MULTIPLIED_TOTAL, then
//!   `RangedAttribute.sanitizeValue` (attack_damage [0, 2048], attack_speed
//!   [0, 1024], `Attributes.java`).
//! - `world/entity/player/Player.java` `attack`: `baseDamage = (float)
//!   getAttributeValue(ATTACK_DAMAGE)`, `baseDamage *= baseDamageScaleFactor()`,
//!   `onAttack()`, then only `if (baseDamage > 0.0F || magicBoost > 0.0F)`
//!   does anything else happen (sounds, hurt, knockback, sweep);
//!   `fullStrengthAttack = attackStrengthScale > 0.9F`;
//!   `getCurrentItemAttackStrengthDelay` = `(float)(1.0D / speed * 20.0D)`;
//!   `canCriticalAttack` (`isMobilityRestricted` = BLINDNESS only);
//!   `doSweepAttack`: `sweepDamage = 1.0F + SWEEPING_DAMAGE_RATIO × baseDamage`.
//! - `server/network/ServerGamePacketListenerImpl.java` `handlePunch` →
//!   `resetAttackStrengthTicker()`; `Player.tick` increments the ticker once
//!   per tick, so an attack `k` ticks after a Punch sees ticker `k`.
//! - `world/entity/LivingEntity.java` `aiStep`: `if (hasEffect(SLOW_FALLING) ||
//!   hasEffect(LEVITATION)) resetFallDistance()` on every player tick.
use super::edge_effects_support::*;
use super::formulas::*;
use super::*;

/// Gives `effect` to A, punches (charge 0), waits `k` ticks and attacks B.
/// Returns A's events since the punch.
async fn charged_hit_after(f: &Fight, effect: &str, amp: u8, k: u64) -> Vec<Event> {
    f.s.fixture_effect(&f.a, effect, amp, 2400).await;
    f.s.tick(2).await;
    let m = f.a.mark();
    f.a.send(out::punch());
    f.s.tick(k).await;
    f.a_hits(f.b.entity()).await;
    f.a.events_since(m)
}

macro_rules! fist_charge {
    ($($(#[$doc:meta])* $name:ident: $effect:literal, amount = $amount:expr, amp = $amp:expr, k = $k:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let f = duel_ctl(None, &[]).await;
            let ev = charged_hit_after(&f, $effect, $amp, $k).await;
            let s = strength_scale($k, delay_for(speed_with_effect(BASE_ATTACK_SPEED, $amount, $amp)));
            assert_health(&f.b, 20.0 - melee_damage(1.0, s, false), &format!("fist {} ticks after a punch with {} amp {} (scale {s})", $k, $effect, $amp));
            let want = if s > 0.9f32 { "entity.player.attack.strong" } else { "entity.player.attack.weak" };
            assert_eq!(attack_sounds(&ev), vec![want.to_string()], "attack sound for scale {s} (> 0.9 is full strength); events:\n{}", quiet(&ev));
            f.a.assert_healthy();
        }
    )*};
}
fist_charge! {
    /// VANILLA: fist speed 4.0 × (1 + 0.10000000149011612) = 4.40000000596…,
    ///   delay (float) 4.5454545; ticker 4 → s = 4.5 / 4.5454545 ≈ 0.99.
    /// EXPECT: damage 1.0 × (0.2 + s² × 0.8) (just below 1) and the STRONG
    ///   sound (s > 0.9). Without Haste the same attack has s = 0.9 exactly
    ///   and is weak (`cooldown::fist_at_exactly_point_nine_is_weak`).
    /// DETECTS: Haste ignored for attack speed, Haste applied to the base
    ///   instead of as ADD_MULTIPLIED_TOTAL, full-strength threshold moved.
    haste_i_fist_four_ticks_is_full_strength_partial_damage: "haste", amount = HASTE_AMOUNT, amp = 0, k = 4;
    /// VANILLA: Haste II: speed 4.8, delay 4.1666665 → 4.5 / 4.1666665 > 1 →
    ///   clamped to 1.0.
    /// EXPECT: full 1.0 damage 4 ticks after a punch (amp 0 → 1 boundary).
    /// DETECTS: amplifier not multiplied into the modifier.
    haste_ii_fist_four_ticks_is_fully_charged: "haste", amount = HASTE_AMOUNT, amp = 1, k = 4;
    /// VANILLA: Haste III: speed 5.2, delay 3.8461537 → ticker 3: 3.5 / 3.85 ≈ 0.91 > 0.9.
    /// EXPECT: strong sound and partial damage 3 ticks after a punch.
    /// DETECTS: Haste capped at II, wrong per-level step.
    haste_iii_fist_three_ticks_is_full_strength: "haste", amount = HASTE_AMOUNT, amp = 2, k = 3;
    /// VANILLA: Mining Fatigue I: speed 4 × (1 - 0.1) = 3.6, delay 5.5555553;
    ///   ticker 5 → 5.5 / 5.5555553 ≈ 0.99 (no Fatigue: full 1.0).
    /// EXPECT: partial damage just below 1, strong sound.
    /// DETECTS: Mining Fatigue only slowing mining, not attacks.
    mining_fatigue_i_fist_five_ticks_is_not_fully_charged: "mining_fatigue", amount = FATIGUE_AMOUNT, amp = 0, k = 5;
    /// VANILLA: Mining Fatigue III: speed 2.8, delay 7.142857; ticker 5 →
    ///   5.5 / 7.142857 ≈ 0.77 (not > 0.9).
    /// EXPECT: weak sound and damage factor 0.2 + 0.77² × 0.8.
    mining_fatigue_iii_fist_five_ticks_is_weak: "mining_fatigue", amount = FATIGUE_AMOUNT, amp = 2, k = 5;
    /// VANILLA: Mining Fatigue III, ticker 6 → 6.5 / 7.142857 ≈ 0.91 > 0.9.
    /// EXPECT: strong sound (the 5 / 6 tick boundary pair).
    mining_fatigue_iii_fist_six_ticks_is_full_strength: "mining_fatigue", amount = FATIGUE_AMOUNT, amp = 2, k = 6;
    /// VANILLA: Mining Fatigue IX: 1 - 0.9000000134110451 = 0.09999998658…,
    ///   speed 0.39999994…, delay (float) 50.000008; ticker 49 →
    ///   49.5 / 50.000008 < 1.
    /// EXPECT: partial damage just below 1.0 (strong sound).
    mining_fatigue_ix_fist_49_ticks_is_not_fully_charged: "mining_fatigue", amount = FATIGUE_AMOUNT, amp = 8, k = 49;
    /// VANILLA: Mining Fatigue IX, ticker 50 → 50.5 / 50.000008 ≥ 1 → 1.0.
    /// EXPECT: full 1.0 damage (the 49 / 50 boundary pair).
    /// DETECTS: integer delay rounding, amplifier cap below IX.
    mining_fatigue_ix_fist_50_ticks_is_fully_charged: "mining_fatigue", amount = FATIGUE_AMOUNT, amp = 8, k = 50;
    /// VANILLA: Mining Fatigue X: 1 + (-0.10000000149011612 × 10) is
    ///   negative, `sanitizeValue` clamps attack speed to 0.0, the delay is
    ///   +Infinity and `getAttackStrengthScale` is 0 forever.
    /// EXPECT: after 200 ticks of charging the hit still deals exactly
    ///   1.0 × 0.2 and plays the weak sound.
    /// DETECTS: negative attack speed not clamped, NaN/inf handling, a hard
    ///   amplifier cap that keeps attacks charging.
    mining_fatigue_x_fist_never_charges: "mining_fatigue", amount = FATIGUE_AMOUNT, amp = 9, k = 200;
}

/// VANILLA: diamond sword speed 4.0 + (double)(-2.4F) = 1.5999999046…;
///   Haste II × 1.2000000029802322 → delay (float) 10.416667; ticker 10 →
///   10.5 / 10.416667 ≥ 1 (without Haste 10.5 / 12.500001 = 0.84).
/// EXPECT: the full 7.0 damage 10 ticks after a punch (B at 13).
/// DETECTS: Haste applied before the weapon's ADD_VALUE modifier.
#[tokio::test(start_paused = true)]
async fn haste_ii_diamond_sword_ten_ticks_is_fully_charged() {
    let f = duel_ctl(Some("diamond_sword"), &[]).await;
    charged_hit_after(&f, "haste", 1, 10).await;
    let s = strength_scale(
        10,
        delay_for(speed_with_effect(attack_speed(-2.4), HASTE_AMOUNT, 1)),
    );
    assert_eq!(s, 1.0, "port self-check");
    assert_health(
        &f.b,
        13.0,
        "diamond sword 10 ticks after a punch with Haste II",
    );
    f.a.assert_healthy();
}

/// VANILLA: `Player.attack`: Strength's +6 (amp 1) is part of the attribute
///   value and is multiplied by `baseDamageScaleFactor()` like the rest:
///   fist ticker 2 → s = 2.5 / 5 = 0.5 → (1 + 6) × (0.2 + 0.25 × 0.8) = 2.8.
/// EXPECT: B at 20 - 2.8 two ticks after a punch.
/// DETECTS: the Strength bonus added after the charge scaling (would be 6.4).
#[tokio::test(start_paused = true)]
async fn strength_ii_bonus_is_scaled_by_partial_charge() {
    let f = duel_ctl(None, &[]).await;
    charged_hit_after(&f, "strength", 1, 2).await;
    assert_health(
        &f.b,
        20.0 - melee_damage(7.0, strength_scale(2, 5.0), false),
        "fist + Strength II at half charge",
    );
    f.a.assert_healthy();
}

/// Gives A `effects` (name, amp), waits for them, attacks B once and
/// returns (A events, B events) of the attack.
async fn hit_with_effects(f: &Fight, effects: &[(&str, u8)]) -> (Vec<Event>, Vec<Event>) {
    for &(e, amp) in effects {
        f.s.fixture_effect(&f.a, e, amp, 2400).await;
    }
    f.s.tick(2).await;
    let (ma, mb) = (f.a.mark(), f.b.mark());
    f.a_hits(f.b.entity()).await;
    (f.a.events_since(ma), f.b.events_since(mb))
}

/// VANILLA: wooden sword attack_damage = 1 + 3 + 0 = 4.0
///   (`ToolMaterial.WOOD`, `Items.WOODEN_SWORD` baseline 3.0) and Weakness I
///   adds -4.0 → exactly 0.0. `Player.attack` then skips everything after
///   `onAttack()`: no hurt, no DamageEvent, no attack/nodamage sound.
/// EXPECT: B stays at 20, no DamageEvent for B, and no
///   `entity.player.attack.*` sound at all.
/// DETECTS: zero-damage hits that still hurt/knock back, a nodamage or weak
///   sound for a skipped attack, an off-by-one clamp.
#[tokio::test(start_paused = true)]
async fn weakness_i_wooden_sword_exactly_zero_skips_the_attack() {
    let f = duel_ctl(Some("wooden_sword"), &[]).await;
    let (ea, eb) = hit_with_effects(&f, &[("weakness", 0)]).await;
    assert_health(&f.b, 20.0, "wooden sword + Weakness I = 0 damage");
    assert_eq!(
        damage_events(&eb, f.b.entity()),
        vec![],
        "no DamageEvent for a skipped attack:\n{}",
        quiet(&eb)
    );
    assert_eq!(
        attack_sounds(&ea),
        Vec::<String>::new(),
        "no attack sound at all:\n{}",
        quiet(&ea)
    );
    f.a.assert_healthy();
}

/// VANILLA: stone sword 1 + 3 + 1 = 5.0 with Weakness I → 1.0 (> 0).
/// EXPECT: B at 19 (the positive side of the zero boundary).
/// DETECTS: Weakness subtracting more or less than 4 per level.
#[tokio::test(start_paused = true)]
async fn weakness_i_stone_sword_deals_one() {
    let f = duel_ctl(Some("stone_sword"), &[]).await;
    hit_with_effects(&f, &[("weakness", 0)]).await;
    assert_health(&f.b, 19.0, "stone sword + Weakness I");
    f.a.assert_healthy();
}

/// VANILLA: Weakness II: -4 × 2 = -8; diamond sword 7 - 8 = -1 → clamped to
///   0.0 by `sanitizeValue` → the attack is skipped.
/// EXPECT: B stays at 20, no DamageEvent.
/// DETECTS: per-level Weakness missing (would deal 3), negative damage
///   healing the target.
#[tokio::test(start_paused = true)]
async fn weakness_ii_diamond_sword_clamps_to_zero() {
    let f = duel_ctl(Some("diamond_sword"), &[]).await;
    let (_, eb) = hit_with_effects(&f, &[("weakness", 1)]).await;
    assert_health(&f.b, 20.0, "diamond sword + Weakness II");
    assert_eq!(damage_events(&eb, f.b.entity()), vec![], "{}", quiet(&eb));
}

/// VANILLA: both modifiers are ADD_VALUE on the same attribute, so they are
///   summed before the single clamp: 1 + 9 (Strength III) - 8 (Weakness II) = 2.
/// EXPECT: B at 18.
/// DETECTS: clamping after each modifier (1 - 8 → 0, + 9 → 9), effects
///   applied in sequence to damage instead of to the attribute.
#[tokio::test(start_paused = true)]
async fn strength_iii_and_weakness_ii_sum_before_clamping() {
    let f = duel_ctl(None, &[]).await;
    hit_with_effects(&f, &[("weakness", 1), ("strength", 2)]).await;
    assert_health(&f.b, 18.0, "fist + Strength III + Weakness II");
    f.a.assert_healthy();
}

/// VANILLA: `doSweepAttack`: `sweepDamage = 1.0F + SWEEPING_DAMAGE_RATIO ×
///   baseDamage`; the ratio is 0 without Sweeping Edge, so Strength (part of
///   `baseDamage`) does not reach swept bystanders. Target: 7 + 6 = 13.
/// EXPECT: B at 7, bystander C at 19.
/// DETECTS: sweep damage computed from the Strength-boosted damage.
#[tokio::test(start_paused = true)]
async fn strength_ii_does_not_raise_sweep_damage() {
    let w = [(HOTBAR0, "diamond_sword", 1)];
    let f = fight_ctl(
        Spec::survival(),
        at(A_POS, YAW_POS_X, &w),
        at(B_POS, YAW_NEG_X, &[]),
        Some(at([2.5, 64.0, 1.5], YAW_NEG_X, &[])),
    )
    .await;
    let mc = f.c().mark();
    hit_with_effects(&f, &[("strength", 1)]).await;
    assert_health(&f.b, 7.0, "sweep target with Strength II");
    assert_health(f.c(), 19.0, "swept bystander");
    assert!(
        !damage_events(&f.c().events_since(mc), f.c().entity()).is_empty(),
        "PRECONDITION: the bystander was swept"
    );
}

/// VANILLA: Invisibility only sets the invisible flag and a waypoint
///   modifier (`MobEffects.INVISIBILITY`); `Player.attack`/`hurtServer`
///   never read it.
/// EXPECT: an invisible B takes the full 7.0 (B at 13) and a DamageEvent.
/// DETECTS: invisibility treated as untargetable or damage-reducing.
#[tokio::test(start_paused = true)]
async fn invisible_target_takes_full_damage() {
    let f = duel_ctl(Some("diamond_sword"), &[]).await;
    f.s.fixture_effect(&f.b, "invisibility", 0, 2400).await;
    f.s.tick(2).await;
    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 13.0, "invisible target");
    assert_eq!(damage_events(&f.b.events_since(mb), f.b.entity()).len(), 1);
}

/// A jumps (up 1, reported airborne) and lands the fall of 0.5 one tick
/// before attacking, like `crit::jump_and_fall`.
async fn jump_fall_tick_then_hit(f: &Fight) -> Vec<Event> {
    super::crit::jump_and_fall(f).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    f.a.events_since(m)
}

macro_rules! crit_effect {
    ($($(#[$doc:meta])* $name:ident: $effect:literal, crit = $crit:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let f = duel_ctl(Some("diamond_sword"), &[]).await;
            f.s.fixture_effect(&f.a, $effect, 0, 2400).await;
            f.s.tick(1).await;
            let ev = jump_fall_tick_then_hit(&f).await;
            let want = if $crit { 20.0 - 7.0 * 1.5 } else { 13.0 };
            assert_health(&f.b, want, &format!("falling hit with {} (crit = {})", $effect, $crit));
            assert_eq!(attack_sounds(&ev).contains(&"entity.player.attack.crit".to_string()), $crit, "crit sound; events:\n{}", quiet(&ev));
            f.a.assert_healthy();
        }
    )*};
}
crit_effect! {
    /// VANILLA: `LivingEntity.aiStep` resets the fall distance on every player
    ///   tick while Slow Falling is active. The downward move adds 0.5, then
    ///   the next player tick clears it, so `canCriticalAttack` sees
    ///   `fallDistance == 0`.
    /// EXPECT: no crit: B at 13, no crit sound.
    /// DETECTS: Slow Falling ignored for crit eligibility.
    slow_falling_clears_fall_distance_before_the_hit: "slow_falling", crit = false;
    /// VANILLA: the same reset runs for Levitation.
    /// EXPECT: no crit: B at 13.
    levitation_clears_fall_distance_before_the_hit: "levitation", crit = false;
    /// VANILLA: `isMobilityRestricted()` checks BLINDNESS only; Darkness is
    ///   a different effect and does not block crits.
    /// EXPECT: a crit: B at 20 - 10.5, crit sound.
    /// DETECTS: Darkness treated like Blindness.
    darkness_does_not_block_crits: "darkness", crit = true;
}

/// VANILLA: the reset happens in the player tick, not in the movement
///   handler, so a downward move and an attack handled in the same gap
///   between ticks still see `fallDistance = 0.5` even under Slow Falling.
/// EXPECT: a crit: B at 20 - 10.5 and the crit sound.
/// DETECTS: Slow Falling blocking crits outright, fall distance discarded
///   in the movement handler.
#[tokio::test(start_paused = true)]
async fn slow_falling_fall_and_hit_in_one_gap_still_crits() {
    let f = duel_ctl(Some("diamond_sword"), &[]).await;
    f.s.fixture_effect(&f.a, "slow_falling", 0, 2400).await;
    f.s.tick(1).await;
    place(&f.a, [0.5, 65.0, 0.5], YAW_POS_X, false);
    f.s.tick(1).await;
    let m = f.a.mark();
    f.a.st().position = Some([0.5, 64.5, 0.5]);
    f.a.send_all(vec![
        out::move_pos_rot([0.5, 64.5, 0.5], YAW_POS_X, 0.0, false),
        out::attack(f.b.entity()),
    ]);
    f.s.tick(2).await;
    let ev = f.a.events_since(m);
    assert_health(
        &f.b,
        20.0 - 7.0 * 1.5,
        "fall and hit in the same gap under Slow Falling",
    );
    assert!(
        attack_sounds(&ev).contains(&"entity.player.attack.crit".to_string()),
        "crit sound:\n{}",
        quiet(&ev)
    );
    f.a.assert_healthy();
}

/// VANILLA: `LivingEntity.updateSynchronizedMobEffectParticles` (via
///   `updateDataBeforeSync`) sets DATA_EFFECT_PARTICLES (index 10) to the
///   visible effects' `ColorParticleOption(ENTITY_EFFECT, ARGB.color(255,
///   color))` and DATA_EFFECT_AMBIENCE_ID (index 11) to
///   `areAllEffectsAmbient` (false for a non-ambient effect). Strength's
///   colour is 16762624 (0xFFC700) → ARGB 0xFFFFC700. Entity data goes to
///   trackers; `ClientboundUpdateMobEffectPacket` goes only to the player
///   itself and passengers (`ServerPlayer.onEffectAdded`,
///   `LivingEntity.sendEffectToPassengers`).
/// EXPECT: B's view of A has index 10 = [entity_effect, argb 0xFFFFC700] and
///   index 11 = false, and B receives no UpdateMobEffect for A.
/// DETECTS: effect particles not synchronised, wrong colour/alpha, ambient
///   flag wrong, effect packets leaked to other players.
#[tokio::test(start_paused = true)]
async fn strength_particles_shown_to_trackers_without_effect_packets() {
    let f = duel_ctl(None, &[]).await;
    let mb = f.b.mark();
    f.s.fixture_effect(&f.a, "strength", 0, 2400).await;
    f.s.tick(3).await;
    let eb = f.b.events_since(mb);
    let aid = f.a.entity();
    let particles =
        f.b.st()
            .entities
            .get(&aid)
            .and_then(|e| e.meta.get(&META_EFFECT_PARTICLES).cloned());
    let want = Particle {
        kind: vanilla::particle("entity_effect"),
        block_state: None,
        item: None,
        data: 0xFFFF_C700u32.to_be_bytes().to_vec(),
    };
    assert_eq!(
        particles,
        Some(MetaValue::Particles(vec![want])),
        "A's effect particles as seen by B; events:\n{}",
        quiet(&eb)
    );
    let ambient =
        f.b.st()
            .entities
            .get(&aid)
            .and_then(|e| e.meta.get(&META_EFFECT_AMBIENCE).cloned());
    assert_eq!(
        ambient,
        Some(MetaValue::Bool(false)),
        "A's ambient flag as seen by B"
    );
    let leaked: Vec<_> = eb
        .iter()
        .filter(|e| matches!(e.pkt, Cb::UpdateMobEffect { id, .. } if id == aid))
        .collect();
    assert!(
        leaked.is_empty(),
        "UpdateMobEffect for A must not reach B: {leaked:?}"
    );
    f.b.assert_healthy();
}

use crate::vanilla_likeness::harness::packets::Particle;
