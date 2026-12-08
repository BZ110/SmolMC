//! Dual-backend status-effect combat scenarios: each runs once against
//! SmolMC (`#[tokio::test(start_paused = true)]`) and once against
//! unmodified vanilla 26.3 (`#[ignore = "requires stock vanilla 26.3"]`
//! witness, run with `-- --ignored`). Expectations come only from `unz/`;
//! a stock failure means the expectation or the harness use is wrong.
//! Status: AWAITING INDEPENDENT VALIDATION.
//!
//! The scenarios avoid exact player-tick timing: on stock, `tick freeze`
//! does not freeze players (`TickRateManager.isEntityFrozen`), so effect
//! ticks run in real time. Each one waits long enough for the asserted end
//! state to be reached and stable.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`): see the per-scenario
//! blocks; shared: `server/commands/EffectCommands.java` `giveEffect`
//! (`new MobEffectInstance(effect, duration, amp, false, true)`, duration
//! `seconds × 20`, or `seconds` ticks for instantaneous effects),
//! `server/commands/DamageCommand.java` (generic damage with no source
//! entity is not difficulty-scaled: `DamageSource.scalesWithDifficulty`).
use super::edge_effects_support::*;
use super::formulas::*;
use super::pvp_layers::{hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const ATTACKER: &str = "PvpAttacker";
const DEFENDER: &str = "PvpDefender";

/// Gives `kind` amplifier `amp` for `ticks` (a multiple of 20, or 1 for an
/// instantaneous effect): SmolMC `fixture_effect`, stock console
/// `/effect give`.
async fn give(b: &Backend, c: &Client, name: &str, kind: &str, amp: u8, ticks: i32) {
    match b {
        Backend::SmolMc(s) => s.fixture_effect(c, kind, amp, ticks).await,
        Backend::Stock(s) => {
            let amount = if ticks == 1 { 1 } else { ticks / 20 };
            s.run(
                &format!("effect give {name} minecraft:{kind} {amount} {amp}"),
                "Applied effect",
            )
            .await;
        }
    }
}
/// Puts `c` at `health` (SmolMC `fixture_vitals`; stock console
/// `/damage <name> <20 - health> minecraft:generic`) and waits 30 ticks so
/// the damage cooldown of the stock setup hit has expired.
async fn set_health(b: &Backend, c: &Client, name: &str, health: f32) {
    match b {
        // INFRA workaround: SmolMC sends no SetHealth when `fixture_vitals`
        // changes only the health (food already 17 from `prepare`), so
        // toggle the food level to force the sync. Setup only.
        Backend::SmolMc(s) => {
            s.fixture_vitals(c, health, 16, 0.0, 0.0).await;
            s.fixture_vitals(c, health, 17, 0.0, 0.0).await;
        }
        Backend::Stock(s) => {
            s.run(
                &format!("damage {name} {} minecraft:generic", 20.0 - health),
                "Applied",
            )
            .await;
        }
    }
    b.tick_bulk(30).await;
    assert_health(c, health, "PRECONDITION: fixture health");
}

macro_rules! dual {
    ($($(#[$doc:meta])* $smol:ident / $stock:ident => $scenario:ident;)*) => {$(
        $(#[$doc])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let b = Backend::smolmc(Spec::survival()).await;
            $scenario(&b).await;
        }
        /// Stock vanilla 26.3 witness for the SmolMC test of the same scenario.
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $scenario(&b).await;
        }
    )*};
}

/// Mining Fatigue X: attack speed `4 × (1 - 1.0000000149011612)` < 0 →
/// `sanitizeValue` 0.0 → delay +Infinity → strength scale 0 forever.
async fn fatigue_x_fist(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    give(b, &a, ATTACKER, "mining_fatigue", 9, 1200).await;
    b.tick_bulk(60).await;
    let (ae, _) = hit(b, &a, &d).await;
    assert_health(
        &d,
        20.0 - melee_damage(1.0, 0.0, false),
        "fist under Mining Fatigue X after 60+ ticks",
    );
    assert_eq!(
        attack_sounds(&ae),
        vec!["entity.player.attack.weak".to_string()],
        "{}",
        quiet(&ae)
    );
}

/// Instant Damage amp 29: `6 << 29` = -1073741824; `Player.hurtServer`
/// passes the non-zero raw amount on, `LivingEntity.hurtServer` clamps it to
/// 0 and still broadcasts a magic DamageEvent.
async fn instant_damage_amp_29(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    let m = d.mark();
    give(b, &d, DEFENDER, "instant_damage", 29, 1).await;
    b.tick_bulk(5).await;
    let ev = d.events_since(m);
    assert_health(&d, 20.0, "Instant Damage amp 29");
    let types: Vec<String> = damage_types(&d, &ev, d.entity())
        .into_iter()
        .map(|x| x.1)
        .collect();
    assert_eq!(types, vec!["minecraft:magic".to_string()], "{}", quiet(&ev));
}

/// Instant Damage amp 32: `6 << 32` = `6 << 0` = 6.
async fn instant_damage_amp_32(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    give(b, &d, DEFENDER, "instant_damage", 32, 1).await;
    b.tick_bulk(5).await;
    assert_health(&d, 14.0, "Instant Damage amp 32");
}

/// Instant Health amp 29: `Math.max(4 << 29, 0)` = 0 → no heal.
async fn instant_health_amp_29(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    set_health(b, &d, DEFENDER, 10.0).await;
    give(b, &d, DEFENDER, "instant_health", 29, 1).await;
    b.tick_bulk(5).await;
    assert_health(&d, 10.0, "Instant Health amp 29");
}

/// Poison: `getHealth() > 1.0F` then 1.0 → 1.5 becomes 0.5 and stays.
async fn poison_one_and_a_half(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    set_health(b, &d, DEFENDER, 1.5).await;
    give(b, &d, DEFENDER, "poison", 0, 100).await;
    b.tick_bulk(60).await;
    assert_health(&d, 0.5, "Poison from 1.5 health");
    b.tick_bulk(40).await;
    assert_health(&d, 0.5, "Poison never acts at or below 1.0");
}

/// Absorption II hiding Absorption I: the downgrade restores amp 0 and
/// clamps the amount to the new max_absorption 4.
async fn absorption_downgrade(b: &Backend) {
    let (_a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    give(b, &d, DEFENDER, "absorption", 0, 1200).await;
    give(b, &d, DEFENDER, "absorption", 1, 20).await;
    b.tick_bulk(5).await;
    assert_eq!(
        d.st().self_meta.get(&META_ABSORPTION).cloned(),
        Some(MetaValue::Float(8.0)),
        "PRECONDITION: Absorption II amount"
    );
    b.tick_bulk(40).await;
    let id = vanilla::mob_effect("absorption");
    assert_eq!(
        d.st().effects.get(&id).map(|e| e.0),
        Some(0),
        "downgraded to Absorption I"
    );
    assert_eq!(
        d.st().self_meta.get(&META_ABSORPTION).cloned(),
        Some(MetaValue::Float(4.0)),
        "amount clamped to 4"
    );
}

/// Wooden sword (4.0) + Weakness I (-4.0) = 0.0 → `Player.attack` skips
/// everything after `onAttack`.
async fn weakness_wooden_zero(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "wooden_sword", 1)], &[]).await;
    give(b, &a, ATTACKER, "weakness", 0, 1200).await;
    b.tick_bulk(5).await;
    let (ae, de) = hit(b, &a, &d).await;
    assert_health(&d, 20.0, "wooden sword + Weakness I");
    assert_eq!(damage_events(&de, d.entity()), vec![], "{}", quiet(&de));
    assert_eq!(attack_sounds(&ae), Vec::<String>::new(), "{}", quiet(&ae));
}

/// Fist 1 + Strength III 9 + Weakness II -8 = 2 (ADD_VALUE sum, one clamp).
async fn strength_weakness_sum(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    give(b, &a, ATTACKER, "weakness", 1, 1200).await;
    give(b, &a, ATTACKER, "strength", 2, 1200).await;
    b.tick_bulk(5).await;
    hit(b, &a, &d).await;
    assert_health(&d, 18.0, "fist + Strength III + Weakness II");
}

/// A diamond sword hit (7.0) then, inside the 10-tick window, Instant Damage
/// I (6.0 <= lastHurt: rejected) and Instant Damage II (12.0: the
/// difference 5.0 lands).
///
/// Stock timing: players tick in real time, and the harness overhead of a
/// full `hit()` exceeds 10 ticks, so the attack packet is sent and the two
/// console commands follow at once (each runs in the next tick's console
/// phase and applies in the tick after). On SmolMC one tick separates the
/// two fixtures so that I is applied on its own before II is added (given
/// in one gap, `MobEffectInstance.update` would let II replace I).
async fn instant_inside_window(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    let m = d.mark();
    a.send_all(vec![out::attack(d.entity()), out::client_tick_end()]);
    if !b.is_stock() {
        // Let the attack packet be handled in this gap before the fixture.
        b.quiet().await;
    }
    give(b, &d, DEFENDER, "instant_damage", 0, 1).await;
    if !b.is_stock() {
        b.tick(1).await;
    }
    give(b, &d, DEFENDER, "instant_damage", 1, 1).await;
    b.tick_bulk(10).await;
    let ev = d.events_since(m);
    let healths: Vec<f32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Health { health, .. } => Some(health),
            _ => None,
        })
        .collect();
    assert_eq!(
        healths,
        vec![13.0, 8.0],
        "B's SetHealth sequence: 7.0 hit, Instant Damage I rejected, Instant Damage II deals 12 - 7:\n{}",
        quiet(&ev)
    );
}

/// Oozing on a Wither death: 2 slimes at `(x, y + 0.5, z)` when the corpse
/// is removed (`tickDeath`, 20 ticks), without any respawn.
async fn oozing_wither_death(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    set_health(b, &d, DEFENDER, 1.0).await;
    give(b, &d, DEFENDER, "oozing", 0, 1200).await;
    b.tick_bulk(2).await;
    let m = a.mark();
    give(b, &d, DEFENDER, "wither", 0, 40).await;
    let want = vanilla::entity_type("slime");
    b.until(&a, 60, "two slimes from Oozing", |st| {
        st.events[m..]
            .iter()
            .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == want))
            .count()
            >= 2
    })
    .await;
    b.tick_bulk(5).await;
    let slimes: Vec<[f64; 3]> = added_of(&a.events_since(m), "slime")
        .into_iter()
        .map(|x| x.2)
        .collect();
    assert_eq!(
        slimes,
        vec![[2.5, 64.5, 0.5], [2.5, 64.5, 0.5]],
        "slimes seen by the attacker"
    );
}

dual! {
    /// VANILLA: `MobEffects.MINING_FATIGUE` (-0.10000000149011612 × 10,
    ///   ADD_MULTIPLIED_TOTAL), `AttributeInstance.calculateValue`,
    ///   `RangedAttribute.sanitizeValue`, `Player.getAttackStrengthScale`.
    /// EXPECT: the fist deals exactly 0.2 (B at 19.8) and plays the weak
    ///   sound even after more than 60 ticks of charging.
    /// DETECTS: negative attack speed, missing clamp, amplifier caps.
    edge_effects_stock_fatigue_x_fist / stock_edge_effects_fatigue_x_fist => fatigue_x_fist;
    /// VANILLA: `HealOrHarmMobEffect.applyEffectTick`, `Player.hurtServer`,
    ///   `LivingEntity.hurtServer` (negative → 0, DamageEvent still sent).
    /// EXPECT: health 20 and exactly one minecraft:magic DamageEvent.
    edge_effects_stock_instant_damage_amp_29 / stock_edge_effects_instant_damage_amp_29 => instant_damage_amp_29;
    /// VANILLA: Java `<<` masks the distance to 5 bits.
    /// EXPECT: health 14.
    edge_effects_stock_instant_damage_amp_32 / stock_edge_effects_instant_damage_amp_32 => instant_damage_amp_32;
    /// VANILLA: `heal((float) Math.max(4 << amp, 0))`.
    /// EXPECT: health stays 10.
    edge_effects_stock_instant_health_amp_29 / stock_edge_effects_instant_health_amp_29 => instant_health_amp_29;
    /// VANILLA: `PoisonMobEffect.applyEffectTick` health check.
    /// EXPECT: 1.5 → 0.5, still 0.5 40 ticks later.
    edge_effects_stock_poison_one_and_a_half / stock_edge_effects_poison_one_and_a_half => poison_one_and_a_half;
    /// VANILLA: `MobEffectInstance.update`/`downgradeToHiddenEffect`,
    ///   `LivingEntity.onEffectUpdated` → `onAttributeUpdated(MAX_ABSORPTION)`.
    /// EXPECT: amount 8 while II is active; amp 0 and amount 4 afterwards.
    edge_effects_stock_absorption_downgrade / stock_edge_effects_absorption_downgrade => absorption_downgrade;
    /// VANILLA: `Player.attack` `if (baseDamage > 0.0F || magicBoost > 0.0F)`.
    /// EXPECT: no damage, no DamageEvent, no attack sound.
    edge_effects_stock_weakness_wooden_zero / stock_edge_effects_weakness_wooden_zero => weakness_wooden_zero;
    /// VANILLA: `AttributeInstance.calculateValue` sums ADD_VALUE before the clamp.
    /// EXPECT: B at 18.
    edge_effects_stock_strength_weakness_sum / stock_edge_effects_strength_weakness_sum => strength_weakness_sum;
    /// VANILLA: `LivingEntity.hurtServer` window (`damageCooldownTime > 10`,
    ///   `damage <= lastHurt` rejected, else the difference).
    /// EXPECT: SetHealth sequence exactly [13, 8] (Instant Damage I leaves no
    ///   trace; landing it would give 13, 7, 1).
    edge_effects_stock_instant_inside_window / stock_edge_effects_instant_inside_window => instant_inside_window;
    /// VANILLA: `LivingEntity.tickDeath` → `remove(KILLED)` →
    ///   `triggerOnDeathMobEffects` → `OozingMobEffect.onMobRemoved`.
    /// EXPECT: exactly two slimes at (2.5, 64.5, 0.5) with no respawn.
    edge_effects_stock_oozing_wither_death / stock_edge_effects_oozing_wither_death => oozing_wither_death;
}
