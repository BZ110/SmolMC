//! Periodic effects in combat: Poison / Wither / Regeneration amplifier
//! boundaries the survival suite does not reach, their interaction with the
//! damage cooldown, Resistance and Absorption, the Wither death message and
//! its kill credit window, and a totem triggered by Wither.
//! Status: AWAITING INDEPENDENT VALIDATION.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/effect/PoisonMobEffect.java`: interval `25 >> amp`,
//!   `if (getHealth() > 1.0F) hurtServer(magic, 1.0F)`.
//! - `world/effect/WitherMobEffect.java`: interval `40 >> amp`,
//!   `hurtServer(wither, 1.0F)` unconditionally.
//! - `world/effect/RegenerationMobEffect.java`: interval `50 >> amp`,
//!   `heal(1.0F)` while below max health.
//!   All three: `interval > 0 ? tickCount % interval == 0 : true` where
//!   `tickCount` is the remaining duration (`MobEffectInstance.tickServer`).
//!   Java `>>` masks the distance to 5 bits, so amp 32 acts like amp 0.
//! - `world/effect/AbsorptionMobEffect.java`: `applyEffectTick` returns
//!   `getAbsorptionAmount() > 0` (false removes the effect).
//! - `world/entity/LivingEntity.java` `hurtServer` (cooldown window),
//!   `getDamageAfterMagicAbsorb` (Resistance: `damage × (25 - 5(amp+1)) / 25`;
//!   magic and wither are not in `bypasses_resistance`), `actuallyHurt`
//!   (absorption first), `baseTick` (`lastHurtByPlayerMemoryTime` decremented
//!   before `tickEffects`; `lastHurtByMob` cleared when `tickCount -
//!   lastHurtByMobTimestamp > 100`), `resolvePlayerResponsibleForDamage`
//!   (memory 100), `checkTotemDeathProtection`.
//! - `world/damagesource/DamageSource.java` `getLocalizedDeathMessage`: no
//!   source entity → `death.attack.<msgId>.player` with `getKillCredit()` if
//!   any, else `death.attack.<msgId>`; `damage_type/wither.json` msgId
//!   `wither`.
use super::edge_effects_support::*;
use super::*;

/// Lone player at `health`; gives `effects` (name, amp, duration) in one gap
/// at `t0`, lets `ticks` pass. Returns (server, client, t0, events).
async fn periodic(
    health: f32,
    effects: &[(&str, u8, i32)],
    ticks: u64,
) -> (Server, Client, u64, Vec<Event>) {
    let (s, a) = lone("Target", health).await;
    let m = a.mark();
    let t0 = s.now();
    for &(e, amp, d) in effects {
        s.fixture_effect(&a, e, amp, d).await;
    }
    s.tick(ticks).await;
    let ev = a.events_since(m);
    (s, a, t0, ev)
}

/// Expected SetHealth steps for 1.0-per-hit damage at `ticks`, from `health`.
fn one_per_hit(health: f32, ticks: &[u64]) -> Vec<(u64, f32)> {
    let mut h = health;
    ticks
        .iter()
        .map(|&k| {
            h -= 1.0;
            (k, h)
        })
        .collect()
}

/// VANILLA: Poison checks `getHealth() > 1.0F` before hurting, not the
///   health after the hit: 1.5 > 1 → 1.0 magic → 0.5. At 0.5 the check fails.
///   D = 50, amp 0 → due at k = 1 (remaining 50) and k = 26 (remaining 25).
/// EXPECT: one SetHealth 0.5 at t0+1 and nothing at t0+26.
/// DETECTS: "never below one heart" implemented as a clamp to 1.0.
#[tokio::test(start_paused = true)]
async fn poison_from_one_and_a_half_drops_to_half_a_heart() {
    let (_s, _a, t0, ev) = periodic(1.5, &[("poison", 0, 50)], 55).await;
    assert_eq!(health_steps(&ev, t0), vec![(1, 0.5)], "{}", quiet(&ev));
}

macro_rules! harm_interval {
    ($($(#[$doc:meta])* $name:ident: $effect:literal, base = $base:expr, amp = $amp:expr, duration = $d:expr, want = $want:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (_s, _a, t0, ev) = periodic(20.0, &[($effect, $amp, $d)], $d as u64 + 3).await;
            let model = through_cooldown(&due_ticks($d, $base, $amp), 0);
            let want: Vec<u64> = $want.to_vec();
            assert_eq!(model, want, "port self-check for {} amp {}", $effect, $amp);
            assert_eq!(health_steps(&ev, t0), one_per_hit(20.0, &want), "{} amp {} D {}: (ticks after the effect, health); events:\n{}", $effect, $amp, $d, quiet(&ev));
        }
    )*};
}
harm_interval! {
    /// VANILLA: Poison IV: `25 >> 3` = 3, D = 60 → due every 3 ticks from
    ///   k = 1; each 1.0 hit sets cooldown 20, the next accepted hit needs
    ///   cooldown <= 10 → hits at 1, 13, 25, 37, 49 (k = 10 still has 11).
    /// EXPECT: SetHealth 19..15 at those ticks.
    /// DETECTS: cooldown ignored (20 hits), interval rounding.
    poison_iv_every_three_ticks_is_limited_by_the_cooldown: "poison", base = 25, amp = 3, duration = 60, want = [1, 13, 25, 37, 49];
    /// VANILLA: Poison V: `25 >> 4` = 1 (the `interval > 0` branch, every
    ///   tick) → 1, 11, 21, 31 for D = 40.
    poison_v_interval_one_hits_every_ten_ticks: "poison", base = 25, amp = 4, duration = 40, want = [1, 11, 21, 31];
    /// VANILLA: amp 31: `25 >> 31` = 0 → every tick → 1, 11, 21 for D = 30.
    poison_amp_31_zero_interval_hits_every_ten_ticks: "poison", base = 25, amp = 31, duration = 30, want = [1, 11, 21];
    /// VANILLA: amp 32: the shift distance is masked to 0 → interval 25 →
    ///   D = 50 → k = 1, 26 only.
    /// EXPECT: SetHealth 19 at t0+1 and 18 at t0+26.
    /// DETECTS: amplifier clamped to a small cap (would hit every 10 ticks).
    poison_amp_32_wraps_to_interval_25: "poison", base = 25, amp = 32, duration = 50, want = [1, 26];
    /// VANILLA: Wither III: `40 >> 2` = 10; each hit leaves cooldown exactly
    ///   10 at the next due tick, and `> 10` is false → every due tick lands:
    ///   D = 60 → 1, 11, 21, 31, 41, 51.
    /// DETECTS: window boundary off by one (would drop every other hit).
    wither_iii_lands_every_ten_ticks_at_the_cooldown_boundary: "wither", base = 40, amp = 2, duration = 60, want = [1, 11, 21, 31, 41, 51];
    /// VANILLA: Wither IV: `40 >> 3` = 5; k + 5 sees cooldown 15 (rejected),
    ///   k + 10 sees 10 → 1, 11, 21, 31 for D = 40.
    wither_iv_every_five_ticks_is_limited_by_the_cooldown: "wither", base = 40, amp = 3, duration = 40, want = [1, 11, 21, 31];
}

macro_rules! regen_interval {
    ($($(#[$doc:meta])* $name:ident: amp = $amp:expr, duration = $d:expr, want = $want:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (_s, _a, t0, ev) = periodic(10.0, &[("regeneration", $amp, $d)], $d as u64 + 3).await;
            let want: Vec<u64> = $want.to_vec();
            assert_eq!(due_ticks($d, 50, $amp), want, "port self-check");
            let mut h = 10.0f32;
            let steps: Vec<(u64, f32)> = want.iter().map(|&k| { h += 1.0; (k, h) }).collect();
            assert_eq!(health_steps(&ev, t0), steps, "regeneration amp {} D {}; events:\n{}", $amp, $d, quiet(&ev));
        }
    )*};
}
regen_interval! {
    /// VANILLA: Regeneration IV: `50 >> 3` = 6; D = 30 → remaining 30, 24,
    ///   18, 12, 6 → k = 1, 7, 13, 19, 25 (healing has no cooldown).
    /// EXPECT: SetHealth 11..15 at those ticks.
    regeneration_iv_heals_every_six_ticks: amp = 3, duration = 30, want = [1, 7, 13, 19, 25];
    /// VANILLA: Regeneration V: `50 >> 4` = 3; D = 12 → k = 1, 4, 7, 10.
    regeneration_v_heals_every_three_ticks: amp = 4, duration = 12, want = [1, 4, 7, 10];
}

/// VANILLA: Poison (D = 100: k = 1, 26, 51, 76) and Wither (D = 80: k = 1,
///   41) are both due at k = 1. Whichever ticks first deals 1.0 and sets
///   lastHurt 1.0 / cooldown 20; the other's equal 1.0 is rejected. Later:
///   26 (cooldown 0), 41 (cooldown 5 after 26 → 20 - 15 = 5), 51 (10 → ok),
///   76.
/// EXPECT: SetHealth 19, 18, 17, 16, 15 at k = 1, 26, 41, 51, 76 and exactly
///   one DamageEvent at k = 1.
/// DETECTS: two hearts lost when two damage-over-time effects coincide.
/// LIMITS: which effect lands at k = 1 depends on HashMap iteration order,
///   so the damage type at k = 1 is not asserted.
#[tokio::test(start_paused = true)]
async fn poison_and_wither_due_in_the_same_tick_cost_one_heart() {
    let (_s, a, t0, ev) = periodic(20.0, &[("poison", 0, 100), ("wither", 0, 80)], 85).await;
    assert_eq!(
        health_steps(&ev, t0),
        one_per_hit(20.0, &[1, 26, 41, 51, 76]),
        "{}",
        quiet(&ev)
    );
    let at_one = damage_types(&a, &ev, a.entity())
        .into_iter()
        .filter(|x| x.0 == t0 + 1)
        .count();
    assert_eq!(at_one, 1, "DamageEvents at t0+1:\n{}", quiet(&ev));
}

macro_rules! resisted {
    ($($(#[$doc:meta])* $name:ident: $effect:literal, duration = $d:expr, ticks = $ticks:expr;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let (s, a) = lone("Target", 20.0).await;
            s.fixture_effect(&a, "resistance", 0, 2400).await;
            s.tick(2).await;
            let m = a.mark();
            let t0 = s.now();
            s.fixture_effect(&a, $effect, 0, $d).await;
            s.tick($d as u64 + 3).await;
            let ev = a.events_since(m);
            let mut h = 20.0f32;
            let want: Vec<(u64, f32)> = $ticks.iter().map(|&k: &u64| { h -= after_resistance(1.0, 0); (k, h) }).collect();
            assert_eq!(health_steps(&ev, t0), want, "{} under Resistance I; events:\n{}", $effect, quiet(&ev));
        }
    )*};
}
resisted! {
    /// VANILLA: magic is not in `bypasses_resistance`: 1.0 × 20 / 25 = 0.8.
    ///   Poison D = 50 → k = 1, 26.
    /// EXPECT: SetHealth 19.2 then 18.4 (float arithmetic).
    /// DETECTS: Resistance ignored for effect damage, rounding to whole hearts.
    resistance_i_reduces_poison_ticks_to_point_eight: "poison", duration = 50, ticks = [1u64, 26];
    /// VANILLA: wither is not in `bypasses_resistance` either; D = 80 → k = 1, 41.
    resistance_i_reduces_wither_ticks_to_point_eight: "wither", duration = 80, ticks = [1u64, 41];
}

/// VANILLA: the Poison check reads health only: at exactly 1.0 health
///   `getHealth() > 1.0F` is false, so Absorption is never touched.
/// EXPECT: absorption stays 4.0 (no change synchronised) and no DamageEvent
///   for 55 ticks of Poison (k = 1 and 26 due).
/// DETECTS: Poison draining absorption hearts of a one-heart player.
#[tokio::test(start_paused = true)]
async fn poison_does_not_drain_absorption_at_one_health() {
    let (s, a) = lone("Target", 1.0).await;
    s.fixture_effect(&a, "absorption", 0, 2400).await;
    s.tick(3).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "poison", 0, 50).await;
    s.tick(55).await;
    let ev = a.events_since(m);
    assert_eq!(
        absorption_steps(&ev, a.entity(), t0),
        vec![],
        "{}",
        quiet(&ev)
    );
    assert_eq!(damage_types(&a, &ev, a.entity()), vec![]);
    assert_eq!(
        a.st().self_meta.get(&META_ABSORPTION).cloned(),
        Some(MetaValue::Float(4.0)),
        "PRECONDITION: Absorption I gave 4.0"
    );
}

/// VANILLA: `actuallyHurt` takes damage from absorption first. Poison D =
///   100 (k = 1, 26, 51, 76) on 20 health with Absorption I (4.0): absorption
///   4 → 3 → 2 → 1 → 0, health stays 20. Once absorption is 0
///   `AbsorptionMobEffect.applyEffectTick` returns false and the effect is
///   removed (k = 76 or 77, depending on effect iteration order that tick).
/// EXPECT: absorption values 3, 2, 1, 0 synchronised one tick after each
///   hit (k = 2, 27, 52, 77), no SetHealth, and RemoveMobEffect(absorption)
///   at k = 76 or 77 (never earlier).
/// DETECTS: effect damage bypassing absorption, absorption effect lingering
///   at 0.
#[tokio::test(start_paused = true)]
async fn poison_drains_absorption_before_health() {
    let (s, a) = lone("Target", 20.0).await;
    s.fixture_effect(&a, "absorption", 0, 2400).await;
    s.tick(3).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "poison", 0, 100).await;
    s.tick(85).await;
    let ev = a.events_since(m);
    assert_eq!(
        absorption_steps(&ev, a.entity(), t0),
        vec![(2, 3.0), (27, 2.0), (52, 1.0), (77, 0.0)],
        "{}",
        quiet(&ev)
    );
    assert_eq!(health_steps(&ev, t0), vec![], "health must not change");
    let removed: Vec<u64> = effect_removals(&ev, a.entity(), "absorption")
        .into_iter()
        .map(|t| t - t0)
        .collect();
    assert!(
        removed.len() == 1 && (76..=77).contains(&removed[0]),
        "RemoveMobEffect(absorption) ticks {removed:?}\n{}",
        quiet(&ev)
    );
}

/// VANILLA: Wither with no attacker and no kill credit:
///   `death.attack.wither` with the victim's display name.
/// EXPECT: PlayerCombatKill(Target, death.attack.wither[Target]) one tick
///   after Wither (D = 40, due at k = 1) hits a 1-health player.
/// DETECTS: generic or magic death message for Wither.
#[tokio::test(start_paused = true)]
async fn wither_death_message_without_attacker() {
    let (_s, a, _t0, ev) = periodic(1.0, &[("wither", 0, 40)], 3).await;
    assert_eq!(
        kill_messages(&ev),
        vec![(
            a.entity(),
            Some("death.attack.wither".to_string()),
            "death.attack.wither[Target]".to_string()
        )],
        "{}",
        quiet(&ev)
    );
}

/// A's diamond sword takes B from 8 to 1 health in the gap before
/// tick 1; Wither (D = 40, due on its first tick) is given so that it kills B
/// at tick `j` after the hit. Returns B's PlayerCombatKill messages.
async fn wither_kill_after_hit(j: u64) -> (Fight, Vec<(i32, Option<String>, String)>) {
    let f = duel_ctl(Some("diamond_sword"), &[]).await;
    f.s.fixture_vitals(&f.b, 8.0, 17, 0.0, 0.0).await;
    f.s.tick(20).await;
    f.a_hits(f.b.entity()).await;
    assert_health(&f.b, 1.0, "PRECONDITION: B at 1 after the hit");
    f.s.tick(j - 3).await;
    let mb = f.b.mark();
    f.s.fixture_effect(&f.b, "wither", 0, 40).await;
    f.s.tick(3).await;
    let msgs = kill_messages(&f.b.events_since(mb));
    (f, msgs)
}

/// VANILLA: the hit sets `lastHurtByPlayer` with memory 100 and
///   `lastHurtByMob` (timestamp = tickCount at the hit). At tick 100 after
///   the hit `baseTick` decrements the memory 1 → 0 (still set) before
///   `tickEffects`, and `tickCount - timestamp = 100` is not `> 100`, so
///   Wither's killing blow has kill credit A.
/// EXPECT: PlayerCombatKill(B, death.attack.wither.player[B, A]).
/// DETECTS: kill credit expiring early, credit ignored for effect deaths.
#[tokio::test(start_paused = true)]
async fn wither_kill_100_ticks_after_a_hit_credits_the_attacker() {
    let (f, msgs) = wither_kill_after_hit(100).await;
    assert_eq!(
        msgs,
        vec![(
            f.b.entity(),
            Some("death.attack.wither.player".to_string()),
            "death.attack.wither.player[B,A]".to_string()
        )],
        "B's last events:\n{}",
        tail(&f.b, 12)
    );
}

/// VANILLA: at tick 101 the memory is already 0 → `lastHurtByPlayer = null`,
///   and `tickCount - timestamp = 101 > 100` clears `lastHurtByMob`, both
///   before `tickEffects`.
/// EXPECT: PlayerCombatKill(B, death.attack.wither[B]).
/// DETECTS: kill credit kept forever / for longer than 100 ticks.
#[tokio::test(start_paused = true)]
async fn wither_kill_101_ticks_after_a_hit_has_no_credit() {
    let (f, msgs) = wither_kill_after_hit(101).await;
    assert_eq!(
        msgs,
        vec![(
            f.b.entity(),
            Some("death.attack.wither".to_string()),
            "death.attack.wither[B]".to_string()
        )],
        "B's last events:\n{}",
        tail(&f.b, 12)
    );
}

/// VANILLA: a lethal Wither tick is not `bypasses_invulnerability`, so
///   `checkTotemDeathProtection` consumes the off-hand totem: `setHealth(1)`,
///   `TOTEM_OF_UNDYING` death effects (`ClearAllStatusEffectsConsumeEffect` →
///   `removeAllEffects` → RemoveMobEffect for Wither and Poison; then
///   Regeneration II 900, Absorption II 100, Fire Resistance I 800, each new →
///   UpdateMobEffect with flags visible|icon|blend = 14) and entity event 35,
///   all inside tick 1's `tickEffects`. Health stays 1.0 = last sent, so no
///   SetHealth that tick; the new Regeneration II (remaining 900, `900 % 25 ==
///   0`) heals at k = 2 → SetHealth 2.0.
/// EXPECT: event 35, the two removals and three additions at t0+1, first
///   SetHealth (2, 2.0), no PlayerCombatKill.
/// DETECTS: totem not triggered by effect damage, pre-existing effects
///   surviving the pop, Wither continuing after the pop.
#[tokio::test(start_paused = true)]
async fn totem_pops_on_lethal_wither_and_clears_it() {
    let (s, a) = lone("Target", 1.0).await;
    s.fixture_inventory(&a, &[(OFFHAND, "totem_of_undying", 1)])
        .await;
    s.fixture_vitals(&a, 1.0, 17, 0.0, 0.0).await;
    s.tick(2).await;
    let m = a.mark();
    let t0 = s.now();
    s.fixture_effect(&a, "poison", 0, 2400).await;
    s.fixture_effect(&a, "wither", 0, 40).await;
    s.tick(5).await;
    let ev = a.events_since(m);
    let me = a.entity();
    assert_eq!(entity_events(&ev, me), vec![35], "{}", quiet(&ev));
    assert_eq!(
        effect_removals(&ev, me, "wither"),
        vec![t0 + 1],
        "{}",
        quiet(&ev)
    );
    assert_eq!(effect_removals(&ev, me, "poison"), vec![t0 + 1]);
    assert_eq!(
        effect_packets(&ev, me, "regeneration"),
        vec![(t0 + 1, 1, 900, 14)]
    );
    assert_eq!(
        effect_packets(&ev, me, "absorption"),
        vec![(t0 + 1, 1, 100, 14)]
    );
    assert_eq!(
        effect_packets(&ev, me, "fire_resistance"),
        vec![(t0 + 1, 0, 800, 14)]
    );
    assert_eq!(
        health_steps(&ev, t0).first().copied(),
        Some((2, 2.0)),
        "{}",
        quiet(&ev)
    );
    assert_eq!(kill_messages(&ev), vec![]);
}
