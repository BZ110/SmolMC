//! Instant Health / Instant Damage in combat: amplifier boundaries (Java int
//! shift overflow), exact lethal boundary and death message, interaction
//! with the melee damage cooldown, and Health Boost raising the heal cap.
//! Status: AWAITING INDEPENDENT VALIDATION.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/effect/HealOrHarmMobEffect.java` `applyEffectTick`:
//!   heal `(float) Math.max(4 << amp, 0)`, harm
//!   `hurtServer(magic, (float)(6 << amp))` (`isHarm ==
//!   isInvertedHealAndHarm()` selects heal). Java masks the shift distance to
//!   5 bits and wraps on overflow, so amp 29/30 give a negative harm, amp 31
//!   gives 0 and amp 32 behaves like amp 0.
//! - `world/effect/InstantaneousMobEffect.java`: applies while remaining
//!   duration >= 1; `/effect give` uses duration 1 for instantaneous effects
//!   (`server/commands/EffectCommands.java` `computeDurationInTicks`).
//! - `world/entity/player/Player.java` `hurtServer`: `damage == 0.0F ? false :
//!   super.hurtServer(...)` (raw amount, before clamping).
//! - `world/entity/LivingEntity.java` `hurtServer`: `if (damage < 0.0F) damage
//!   = 0.0F`; cooldown window `damageCooldownTime > 10` → reject `damage <=
//!   lastHurt` or apply the difference with `tookFullDamage = false` (no
//!   DamageEvent); otherwise `lastHurt = damage`, cooldown 20, full damage and
//!   `broadcastDamageEvent`. `magic` is in `no_knockback`.
//! - `world/entity/LivingEntity.java` `heal`/`setHealth`: clamp to
//!   `getMaxHealth()` (Health Boost: `max_health +4 × (amp + 1)`).
//! - `world/damagesource/DamageSource.java` `getLocalizedDeathMessage`:
//!   no entity and no kill credit → `death.attack.magic` with the victim.
use super::edge_effects_support::*;
use super::*;

/// Gives `effect` amp `amp` (duration 1, as `/effect give` for an
/// instantaneous effect) to a lone player at `health` and lets 4 ticks pass.
/// Returns (server, client, t0, events since the fixture).
async fn instant_on_lone(effect: &str, amp: u8, health: f32) -> (Server, Client, u64, Vec<Event>) {
    let (s, a) = lone("Target", health).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, effect, amp, 1).await;
    s.tick(4).await;
    let ev = a.events_since(m);
    (s, a, t0, ev)
}

macro_rules! harm_amp {
    ($($(#[$doc:meta])* $name:ident: amp = $amp:expr, health = $h:expr, event = $event:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (_s, a, t0, ev) = instant_on_lone("instant_damage", $amp, $h).await;
            let dmg = instant_harm($amp);
            // Player.hurtServer drops a raw 0; LivingEntity clamps negatives to 0.
            let after = if dmg == 0.0 { $h } else { ($h - dmg.max(0.0)).max(0.0) };
            let want: Vec<(u64, f32)> = if after == $h { vec![] } else { vec![(1, after)] };
            assert_eq!(health_steps(&ev, t0), want, "instant_damage amp {} (6 << amp = {dmg}); events:\n{}", $amp, quiet(&ev));
            let types: Vec<(u64, String)> = damage_types(&a, &ev, a.entity()).into_iter().map(|x| (x.0 - t0, x.1)).collect();
            let want_types: Vec<(u64, String)> = if $event { vec![(1, "minecraft:magic".into())] } else { vec![] };
            assert_eq!(types, want_types, "DamageEvents (ticks after the effect, type) for instant_damage amp {}", $amp);
        }
    )*};
}
harm_amp! {
    /// VANILLA: 6 << 2 = 24 magic (bypasses armor) from 20 → dead, health 0.
    /// EXPECT: SetHealth 0.0 one tick after the effect, one magic DamageEvent.
    /// DETECTS: Instant Damage capped below III, lethal hit clamped above 0.
    instant_damage_iii_kills_from_full_health: amp = 2, health = 20.0, event = true;
    /// VANILLA: 6 << 28 = 1610612736 (largest positive shift) → lethal.
    /// EXPECT: SetHealth 0.0 at t0+1 with a magic DamageEvent.
    /// DETECTS: amplifier capped (e.g. at 10) changing the amount.
    instant_damage_amp_28_is_lethal: amp = 28, health = 20.0, event = true;
    /// VANILLA: 6 << 29 overflows to -1073741824. `Player.hurtServer` only
    ///   rejects a raw 0, so `LivingEntity.hurtServer` runs, clamps the amount
    ///   to 0 and still takes the full-damage branch: a magic DamageEvent is
    ///   broadcast, health is unchanged (no SetHealth).
    /// EXPECT: no SetHealth, exactly one minecraft:magic DamageEvent.
    /// DETECTS: unchecked shift (huge damage), amplifier clamping, negative
    ///   damage healing the player.
    instant_damage_amp_29_overflows_to_harmless_hit: amp = 29, health = 20.0, event = true;
    /// VANILLA: 6 << 30 = -2147483648 → clamped to 0 as for amp 29.
    /// EXPECT: no SetHealth, one magic DamageEvent.
    instant_damage_amp_30_overflows_to_harmless_hit: amp = 30, health = 20.0, event = true;
    /// VANILLA: 6 << 31 = 0 (both set bits shifted out) → `Player.hurtServer`
    ///   returns false before `LivingEntity.hurtServer`.
    /// EXPECT: no SetHealth and no DamageEvent.
    /// DETECTS: zero-damage effects still broadcasting a hurt.
    instant_damage_amp_31_is_a_no_op: amp = 31, health = 20.0, event = false;
    /// VANILLA: the shift distance is masked to 5 bits: 6 << 32 = 6 << 0 = 6.
    /// EXPECT: SetHealth 14 at t0+1, one magic DamageEvent.
    /// DETECTS: amplifier handling that is not Java's masked shift.
    instant_damage_amp_32_wraps_to_amp_0: amp = 32, health = 20.0, event = true;
}

macro_rules! heal_amp {
    ($($(#[$doc:meta])* $name:ident: amp = $amp:expr, health = $h:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (_s, _a, t0, ev) = instant_on_lone("instant_health", $amp, $h).await;
            let after = ($h + instant_heal($amp)).min(20.0);
            let want: Vec<(u64, f32)> = if after == $h { vec![] } else { vec![(1, after)] };
            assert_eq!(health_steps(&ev, t0), want, "instant_health amp {} (max(4 << amp, 0) = {}); events:\n{}", $amp, instant_heal($amp), quiet(&ev));
        }
    )*};
}
heal_amp! {
    /// VANILLA: 4 << 28 = 1073741824 → `setHealth` clamps to max 20.
    /// EXPECT: SetHealth 20 at t0+1 (from 10).
    instant_health_amp_28_heals_to_max: amp = 28, health = 10.0;
    /// VANILLA: 4 << 29 = -2147483648 → `Math.max(.., 0)` = 0 → `heal(0)`.
    /// EXPECT: no SetHealth (health stays 10).
    /// DETECTS: amplifier clamping (would heal), negative heal hurting.
    instant_health_amp_29_overflows_to_no_heal: amp = 29, health = 10.0;
    /// VANILLA: 4 << 32 = 4 << 0 = 4.
    /// EXPECT: SetHealth 14 at t0+1.
    instant_health_amp_32_wraps_to_amp_0: amp = 32, health = 10.0;
}

/// VANILLA: Instant Damage II = 12 magic; `setHealth(12 - 12 = 0)` →
///   `isDeadOrDying` (health <= 0) → `die`; ServerPlayer.die sends
///   PlayerCombatKill with `death.attack.magic` (no entity, no kill credit).
/// EXPECT: SetHealth 0 and PlayerCombatKill(A, death.attack.magic[Target]).
/// DETECTS: equal damage leaving the player at 0+ alive, wrong death message
///   for effect damage.
#[tokio::test(start_paused = true)]
async fn instant_damage_ii_equal_to_health_kills_with_magic_message() {
    let (_s, a, t0, ev) = instant_on_lone("instant_damage", 1, 12.0).await;
    assert_eq!(health_steps(&ev, t0), vec![(1, 0.0)], "{}", quiet(&ev));
    assert_eq!(
        kill_messages(&ev),
        vec![(
            a.entity(),
            Some("death.attack.magic".to_string()),
            "death.attack.magic[Target]".to_string()
        )]
    );
}

/// VANILLA: 12.5 - 12 = 0.5 > 0 → alive (the other side of the boundary).
/// EXPECT: SetHealth 0.5 at t0+1 and no PlayerCombatKill.
#[tokio::test(start_paused = true)]
async fn instant_damage_ii_half_heart_over_survives() {
    let (_s, _a, t0, ev) = instant_on_lone("instant_damage", 1, 12.5).await;
    assert_eq!(health_steps(&ev, t0), vec![(1, 0.5)], "{}", quiet(&ev));
    assert_eq!(kill_messages(&ev), vec![]);
}

/// A hits B with a diamond sword (7.0) in the gap before tick 1; the instant
/// effect is given so that it applies at tick `j` after the hit. Returns
/// B's events from the hit on.
async fn instant_after_melee(effect_amp: u8, j: u64) -> (Fight, Vec<Event>) {
    assert!(j >= 3);
    let f = duel_ctl(Some("diamond_sword"), &[]).await;
    let mb = f.b.mark();
    f.a_hits(f.b.entity()).await;
    f.s.tick(j - 3).await;
    f.s.fixture_effect(&f.b, "instant_damage", effect_amp, 1)
        .await;
    f.s.tick(3).await;
    let eb = f.b.events_since(mb);
    (f, eb)
}

/// VANILLA: at tick 9 after the hit the cooldown is 20 - 9 = 11 > 10 and the
///   6.0 magic hit is <= lastHurt 7.0 → `hurtServer` returns false.
/// EXPECT: B stays at 13 and receives only the melee DamageEvent.
/// DETECTS: effect damage bypassing the damage cooldown.
#[tokio::test(start_paused = true)]
async fn instant_damage_i_nine_ticks_after_melee_is_rejected() {
    let (f, eb) = instant_after_melee(0, 9).await;
    assert_health(&f.b, 13.0, "Instant Damage I 9 ticks after a 7.0 hit");
    let types: Vec<String> = damage_types(&f.b, &eb, f.b.entity())
        .into_iter()
        .map(|x| x.1)
        .collect();
    assert_eq!(
        types,
        vec!["minecraft:player_attack".to_string()],
        "{}",
        quiet(&eb)
    );
}

/// VANILLA: at tick 10 the cooldown is exactly 10 (`> 10` is false) → the
///   full 6.0 lands with a new DamageEvent.
/// EXPECT: B at 7, DamageEvents player_attack then magic.
/// DETECTS: window off by one (>= 10).
#[tokio::test(start_paused = true)]
async fn instant_damage_i_ten_ticks_after_melee_lands() {
    let (f, eb) = instant_after_melee(0, 10).await;
    assert_health(&f.b, 7.0, "Instant Damage I 10 ticks after a 7.0 hit");
    let types: Vec<String> = damage_types(&f.b, &eb, f.b.entity())
        .into_iter()
        .map(|x| x.1)
        .collect();
    assert_eq!(
        types,
        vec![
            "minecraft:player_attack".to_string(),
            "minecraft:magic".to_string()
        ],
        "{}",
        quiet(&eb)
    );
}

/// VANILLA: inside the window a larger hit deals only the difference:
///   Instant Damage II (12) at tick 3 → `actuallyHurt(12 - 7 = 5)` with
///   `tookFullDamage = false` (no DamageEvent).
/// EXPECT: B at 20 - 7 - 5 = 8, only the melee DamageEvent.
/// DETECTS: full 12 applied (B at 1), a second DamageEvent for a partial hit.
#[tokio::test(start_paused = true)]
async fn instant_damage_ii_inside_melee_window_deals_the_difference() {
    let (f, eb) = instant_after_melee(1, 3).await;
    assert_health(&f.b, 8.0, "Instant Damage II 3 ticks after a 7.0 hit");
    let types: Vec<String> = damage_types(&f.b, &eb, f.b.entity())
        .into_iter()
        .map(|x| x.1)
        .collect();
    assert_eq!(
        types,
        vec!["minecraft:player_attack".to_string()],
        "{}",
        quiet(&eb)
    );
}

/// VANILLA: Health Boost I adds +4 max_health (ADD_VALUE, 20 → 24) without
///   changing the current health; Instant Health I then heals 4 and
///   `setHealth` clamps to the new maximum 24.
/// EXPECT: SetHealth 24 after Instant Health I at full (20) health.
/// DETECTS: healing clamped to the base 20, Health Boost not applied to the
///   max_health attribute used by heals.
#[tokio::test(start_paused = true)]
async fn health_boost_i_lets_instant_health_exceed_twenty() {
    let (s, a) = lone("Target", 20.0).await;
    s.fixture_effect(&a, "health_boost", 0, 2400).await;
    s.tick(2).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "instant_health", 0, 1).await;
    s.tick(3).await;
    let ev = a.events_since(m);
    assert_eq!(health_steps(&ev, t0), vec![(1, 24.0)], "{}", quiet(&ev));
}
