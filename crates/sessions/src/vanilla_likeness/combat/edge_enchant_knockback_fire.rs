//! Knockback and Fire Aspect edge cases. Awaiting validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `data/minecraft/enchantment/knockback.json`: `minecraft:knockback` add
//!   linear(1, 1). `LivingEntity.getKnockback` (1676-1685):
//!   `modifyKnockback(weapon, ATTACK_KNOCKBACK = 0) / 2`. `Player.attack`
//!   passes `getKnockback + (sprint && fullStrength ? 0.5 : 0)` to
//!   `causeExtraKnockback` (1089-1116), which calls `LivingEntity.knockback`
//!   (1748-1763: power *= 1 - KNOCKBACK_RESISTANCE) along the attacker's yaw
//!   and then sends one `ClientboundSetEntityMotionPacket` to the victim.
//!   The bonus is never multiplied by the attack charge.
//! - `data/minecraft/enchantment/fire_aspect.json`: post_attack `ignite`
//!   linear(4, 4) seconds on the victim, requiring `is_direct`.
//!   `Ignite.apply` → `Entity.igniteForSeconds` (`floor(s * 20)` ticks) →
//!   `LivingEntity.igniteForTicks` (`ceil(ticks * BURNING_TIME)`, 1.0) →
//!   80 L ticks. `Entity.baseTick` (580-600): while `remainingFireTicks >
//!   0`, `on_fire` 1.0 every tick where `remaining % 20 == 0`, then
//!   decrement; `on_fire` is in `#bypasses_armor`.
//!   `LivingEntity.hurtServer` (1253-1305): an `#is_fire` source does
//!   nothing while the victim has FIRE_RESISTANCE; a hit inside the
//!   damage-cooldown window (`damageCooldownTime > 10`) with
//!   `damage <= lastHurt` is rejected, so the first fire tick (remaining
//!   80 L, one tick after the hit) never lands: 3 hits for level I, 7 for II.
//!   `WaterFluid.entityInside` applies `InsideBlockEffectType.EXTINGUISH`
//!   (`Entity.clearFire`) from `LivingEntity.aiStep` →
//!   `applyEffectsFromBlocks`, on the first tick after the hit.
use super::edge_enchant_support::*;
use super::formulas::*;
use super::pvp_support::{begin_exact, end_exact, send_exact, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Expected motion sent to B by `causeExtraKnockback` after the default
/// knockback (`dealDefaultKnockback`, power 0.4000000059604645 away from A)
/// and the extra knockback `extra` along A's yaw (-90), both scaled by
/// `1 - resistance`.
/// WHY: the victim's resting motion before the hit has x = z = 0; its y
///   component cannot change the result here: every case below adds an
///   extra power of at least 0.3, and `min(0.4, y/2 + power)` is 0.4 for
///   any resting y in [-0.08, 0]. The LpVec3 round trip is the only wire
///   error (`formulas::lp_vec3_roundtrip`).
fn kb_motion(extra: f64, resistance: f64) -> [f64; 3] {
    let first = knockback(
        [0.0; 3],
        DEFAULT_KNOCKBACK,
        A_POS[0] - B_POS[0],
        A_POS[2] - B_POS[2],
        resistance,
        true,
    );
    let r = yaw_rad(YAW_POS_X);
    lp_vec3_roundtrip(knockback(
        first,
        extra,
        f64::from(mth_sin(r)),
        -f64::from(mth_cos(r)),
        resistance,
        true,
    ))
}

#[derive(Clone, Copy, Debug)]
enum Kb {
    /// Sprinting full-strength hit (+0.5).
    Sprint,
    /// Hit at ticker 0 after a punch (s = 0.04).
    Weak,
    /// Full-strength grounded hit against full netherite (resistance 0.4).
    Netherite,
    /// Full-strength grounded hit, the enchanted item in the off hand.
    Offhand,
    /// Full-strength grounded hit with the given item.
    Plain,
}

/// EXPECT: exactly one SetEntityMotion to B equal to `kb_motion` with
///   extra = L/2 (+0.5 sprint), scaled by 0.6 against netherite; a weak
///   hit keeps the full enchantment knockback; an off-hand Knockback II adds
///   nothing (x and z of the default knockback only); B's health drops by
///   the plain weapon damage.
/// DETECTS: Knockback scaled by charge, the sprint bonus missing or
///   replacing the enchantment, resistance ignored, off-hand or
///   level-blind knockback.
async fn kb_row(
    b: &Backend,
    ar: &Arena,
    item: &'static str,
    ench: &'static [(&'static str, i32)],
    mode: Kb,
) {
    let armor = [
        (HEAD, kit("netherite_helmet", &[])),
        (CHEST, kit("netherite_chestplate", &[])),
        (LEGS, kit("netherite_leggings", &[])),
        (FEET, kit("netherite_boots", &[])),
    ];
    let d = ar.d();
    if matches!(mode, Kb::Netherite) {
        equip(b, d, DEF, &armor).await;
    }
    let level = ench
        .iter()
        .find(|(n, _)| *n == "knockback")
        .map_or(0, |e| e.1);
    let (main, extra_slots) = match mode {
        Kb::Offhand => (kit(item, &[]), vec![(OFFHAND, kit(item, ench))]),
        _ => (kit(item, ench), vec![]),
    };
    arm(b, ar, main, &extra_slots).await;
    let id = d.entity();
    let m = d.mark();
    let ev = match mode {
        Kb::Weak => {
            begin_exact(b).await;
            send_exact(b, &ar.a, vec![out::punch(), out::attack(id)]).await;
            ticks_exact(b, 2).await;
            settle_exact(b).await;
            end_exact(b).await;
            b.tick_bulk(2).await;
            ar.a.events_since(0)
        }
        Kb::Sprint => {
            ar.a.send(out::player_command(ar.a.entity(), out::START_SPRINTING, 0));
            b.quiet().await;
            b.tick(1).await;
            let aid = ar.a.entity();
            b.until(d, 5, "PRECONDITION: attacker sprinting", |st| {
                matches!(st.entities.get(&aid).and_then(|e| e.meta.get(&0)), Some(MetaValue::Byte(f)) if f & FLAG_SPRINTING != 0)
            })
            .await;
            strike(b, &ar.a, id).await
        }
        _ => strike(b, &ar.a, id).await,
    };
    let _ = ev;
    let got = motions(&d.events_since(m), id);
    let eff_level = if matches!(mode, Kb::Offhand) {
        0
    } else {
        level
    };
    let extra =
        f64::from(eff_level as f32 / 2.0) + if matches!(mode, Kb::Sprint) { 0.5 } else { 0.0 };
    // KNOCKBACK_RESISTANCE: four `(double) 0.1F` modifiers (`ArmorMaterials.NETHERITE`).
    let res = if matches!(mode, Kb::Netherite) {
        0.0 + f64::from(0.1f32) + f64::from(0.1f32) + f64::from(0.1f32) + f64::from(0.1f32)
    } else {
        0.0
    };
    let want = kb_motion(extra, res);
    let what = format!("{item} {ench:?} {mode:?}: extra knockback {extra}");
    if matches!(mode, Kb::Offhand) {
        assert_eq!(got.len(), 1, "{what}: one SetEntityMotion: {got:?}");
        let plain = lp_vec3_roundtrip(knockback(
            [0.0; 3],
            DEFAULT_KNOCKBACK,
            A_POS[0] - B_POS[0],
            A_POS[2] - B_POS[2],
            0.0,
            true,
        ));
        assert_eq!(
            (got[0][0], got[0][2]),
            (plain[0], plain[2]),
            "{what}: only the default knockback horizontally"
        );
    } else {
        assert_eq!(got, vec![want], "{what}: SetEntityMotion to the victim");
    }
    let s = if matches!(mode, Kb::Weak) {
        strength_scale(0, strength_delay(attack_speed(-2.4)))
    } else {
        1.0
    };
    let raw = melee_ench(attr_of(item), 0.0, s, false);
    let dealt = if matches!(mode, Kb::Netherite) {
        after_armor(raw, 20.0, 12.0)
    } else {
        raw
    };
    assert_health(d, 20.0 - dealt, &what);
    ar.a.assert_healthy();
    d.assert_healthy();
}

macro_rules! kb {
    ($($name:ident: $item:literal, $lvl:literal, $mode:expr;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let ar = arena(&b, true, false).await;
            kb_row(&b, &ar, $item, &[("knockback", $lvl)], $mode).await;
        }
    )*};
}
kb! {
    knockback_1_sprint_stacks_half: "diamond_sword", 1, Kb::Sprint;
    knockback_2_sprint_stacks_half: "diamond_sword", 2, Kb::Sprint;
    knockback_2_weak_hit_keeps_full_knockback: "diamond_sword", 2, Kb::Weak;
    knockback_1_vs_full_netherite: "diamond_sword", 1, Kb::Netherite;
    knockback_2_vs_full_netherite: "diamond_sword", 2, Kb::Netherite;
    knockback_2_offhand_adds_nothing: "diamond_sword", 2, Kb::Offhand;
    // Axes are not in `#enchantable/melee_weapon` (no /enchant), but a
    // component-applied Knockback still works (`modifyKnockback` has no
    // supported-item check).
    knockback_2_on_axe_component_applies: "diamond_axe", 2, Kb::Plain;
}

// ---- Fire Aspect --------------------------------------------------------------

/// Fire Aspect on a player B with a wooden sword (4 damage).
#[derive(Clone, Copy, Debug)]
enum FireCase {
    /// B has Fire Resistance: ignited (flag set for the whole burn) but no
    /// `on_fire` damage lands.
    FireResistance,
    /// B stands in a water source: extinguished on its next tick.
    InWater,
}

/// EXPECT (fire resistance): flag set at +40, clear at +90, zero `on_fire`
///   DamageEvents, health exactly 16. (water): no `on_fire` DamageEvent,
///   flag clear from +5 and at +90, health exactly 16.
/// DETECTS: Fire Aspect damaging through Fire Resistance or not igniting
///   at all; water not extinguishing an enchantment fire.
/// LIMITS: the one-tick flag flicker in water (set by `baseTick`, cleared
///   by `aiStep` the same tick, sent one tick apart) is not asserted.
async fn fire_player(b: &Backend, ar: &Arena, case: FireCase) {
    let d = ar.d();
    match case {
        FireCase::FireResistance => {
            super::pvp_layers::effect(b, d, DEF, "fire_resistance", 0).await
        }
        FireCase::InWater => {
            // Stone on the four sides keeps the source from spreading.
            for p in [[1, 64, 0], [3, 64, 0], [2, 64, -1], [2, 64, 1]] {
                b.set_block(p, "stone", &[]).await;
            }
            b.set_block([2, 64, 0], "water", &[]).await;
            b.tick_bulk(2).await;
        }
    }
    arm(b, ar, kit("wooden_sword", &[("fire_aspect", 1)]), &[]).await;
    let id = d.entity();
    let m = d.mark();
    strike(b, &ar.a, id).await;
    b.tick_bulk(3).await;
    let at5 = on_fire(d, id);
    b.tick_bulk(35).await;
    let at40 = on_fire(d, id);
    b.tick_bulk(50).await;
    let at90 = on_fire(d, id);
    let ev = d.events_since(m);
    let what = format!("Fire Aspect I vs player, {case:?}");
    assert_eq!(
        damage_of_type(d, &ev, id, "minecraft:on_fire"),
        0,
        "{what}: no on_fire damage\n{}",
        quiet(&ev)
    );
    match case {
        FireCase::FireResistance => assert_eq!(
            (at40, at90),
            (true, false),
            "{what}: burning flag at +40 and +90"
        ),
        FireCase::InWater => assert_eq!(
            (at5, at40, at90),
            (false, false, false),
            "{what}: flag at +5, +40, +90"
        ),
    }
    assert_health(d, 16.0, &what);
    d.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn fire_aspect_1_vs_fire_resistance_burns_without_damage() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    fire_player(&b, &ar, FireCase::FireResistance).await;
}
#[tokio::test(start_paused = true)]
async fn fire_aspect_1_vs_player_in_water_is_extinguished() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    fire_player(&b, &ar, FireCase::InWater).await;
}

/// EXPECT: a fresh mob hit by a Fire Aspect L wooden sword ends at
///   `max - after_armor(4, armor) - (4 L - 1)` after the burn (3 / 7
///   `on_fire` DamageEvents), is flagged on fire at +40 and not at
///   `80 L + 10`; when that total reaches the mob's health it dies
///   (EntityEvent 3) instead.
/// DETECTS: mobs not ignited, wrong burn length per level, the first fire
///   tick landing inside the hit's damage window, fire damage reduced by
///   armor.
async fn fire_mob(b: &Backend, ar: &Arena, mob: Mob, level: i32) {
    static LV: [&[(&str, i32)]; 2] = [&[("fire_aspect", 1)], &[("fire_aspect", 2)]];
    arm(b, ar, kit("wooden_sword", LV[level as usize - 1]), &[]).await;
    let id = target_id(b, ar, Tgt::Mob(mob)).await;
    let m = ar.a.mark();
    strike(b, &ar.a, id).await;
    b.tick_bulk(38).await;
    let at40 = on_fire(&ar.a, id);
    let end = 80 * level as u64 + 10;
    b.tick_bulk(end - 40).await;
    let ev = ar.a.events_since(m);
    let hits = (4 * level - 1) as f32;
    let want = mob.health - after_armor(4.0, mob.armor, 0.0) - hits;
    let what = format!("Fire Aspect {level} vs {}", mob.kind);
    assert!(
        at40,
        "{what}: on fire 40 ticks after the hit\n{}",
        quiet(&ev)
    );
    if want > 0.0 {
        assert_eq!(
            damage_of_type(&ar.a, &ev, id, "minecraft:on_fire"),
            hits as usize,
            "{what}: on_fire hits\n{}",
            quiet(&ev)
        );
        assert_eq!(
            tracked_health(&ar.a, id),
            Some(want),
            "{what}: health after the burn"
        );
        assert!(!on_fire(&ar.a, id), "{what}: flag clear at +{end}");
    } else {
        assert!(
            entity_events(&ev, id).contains(&3),
            "{what}: burns to death (needs {hits} fire hits)\n{}",
            quiet(&ev)
        );
    }
    ar.a.assert_healthy();
}

macro_rules! fire {
    ($($name:ident: $mob:expr, $lvl:literal;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let ar = arena(&b, false, false).await;
            fire_mob(&b, &ar, $mob, $lvl).await;
        }
    )*};
}
fire! {
    fire_aspect_1_zombie: ZOMBIE, 1;
    fire_aspect_2_zombie: ZOMBIE, 2;
    fire_aspect_1_skeleton: SKELETON, 1;
    fire_aspect_2_skeleton: SKELETON, 2;
    fire_aspect_1_creeper: CREEPER, 1;
    fire_aspect_2_creeper: CREEPER, 2;
    fire_aspect_1_cow: COW, 1;
    fire_aspect_2_cow_burns_to_death: COW, 2;
    fire_aspect_1_pig: PIG, 1;
    fire_aspect_2_pig_burns_to_death: PIG, 2;
    fire_aspect_1_sheep: SHEEP, 1;
    fire_aspect_2_sheep_burns_to_death: SHEEP, 2;
}

/// VANILLA: `doSweepAttack` calls `EnchantmentHelper.doPostAttackEffects`
///   for each bystander it hurts, so Fire Aspect also ignites swept
///   entities. The bystander's first fire tick (1.0) equals its `lastHurt`
///   (sweep 1.0) and is rejected.
/// EXPECT: diamond sword Fire Aspect I: B at 20 - 7 - 3 = 10, bystander C
///   at 20 - 1 - 3 = 16 after 90 ticks, C flagged on fire at +40.
/// DETECTS: post-attack effects skipped for sweep targets.
async fn fire_sweep(b: &Backend, ar: &Arena) {
    arm(b, ar, kit("diamond_sword", &[("fire_aspect", 1)]), &[]).await;
    let (d, c) = (ar.d(), ar.c());
    strike(b, &ar.a, d.entity()).await;
    b.tick_bulk(38).await;
    let c_burning = on_fire(c, c.entity());
    b.tick_bulk(50).await;
    assert!(c_burning, "swept bystander ignited by Fire Aspect");
    assert_health(d, 10.0, "primary: 7 + 3 fire ticks");
    assert_health(c, 16.0, "bystander: sweep 1 + 3 fire ticks");
    ar.a.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn fire_aspect_1_ignites_sweep_bystander() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, true).await;
    fire_sweep(&b, &ar).await;
}

// ---- stock witnesses -------------------------------------------------------------

macro_rules! stock {
    ($($name:ident: $body:expr;)*) => {$(
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $name() {
            $body.await;
        }
    )*};
}
stock! {
    stock_knockback_rows: run_stock_knockback_rows();
    stock_knockback_netherite: run_stock_knockback_netherite();
    stock_fire_resistance: stock_fire_player(FireCase::FireResistance);
    stock_fire_water: stock_fire_player(FireCase::InWater);
    stock_fire_undead_and_creeper: stock_fire_mobs(&[ZOMBIE, SKELETON, CREEPER]);
    stock_fire_animals: stock_fire_mobs(&[COW, PIG, SHEEP]);
    stock_fire_sweep: run_stock_fire_sweep();
}

async fn run_stock_knockback_rows() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, false).await;
    let rows: [(&'static str, &'static [(&'static str, i32)], Kb); 5] = [
        ("diamond_sword", &[("knockback", 1)], Kb::Sprint),
        ("diamond_sword", &[("knockback", 2)], Kb::Sprint),
        ("diamond_sword", &[("knockback", 2)], Kb::Weak),
        ("diamond_sword", &[("knockback", 2)], Kb::Offhand),
        ("diamond_axe", &[("knockback", 2)], Kb::Plain),
    ];
    for (item, ench, mode) in rows {
        kb_row(&b, &ar, item, ench, mode).await;
        heal(&b, ar.d(), DEF).await;
    }
}
async fn run_stock_knockback_netherite() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, false).await;
    for level in [1, 2] {
        static LV: [&[(&str, i32)]; 2] = [&[("knockback", 1)], &[("knockback", 2)]];
        kb_row(&b, &ar, "diamond_sword", LV[level - 1], Kb::Netherite).await;
        heal(&b, ar.d(), DEF).await;
    }
}
async fn stock_fire_player(case: FireCase) {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, false).await;
    fire_player(&b, &ar, case).await;
}
async fn stock_fire_mobs(mobs: &[Mob]) {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, false, false).await;
    for &mob in mobs {
        for level in [1, 2] {
            fire_mob(&b, &ar, mob, level).await;
            clear_mobs(&b).await;
        }
    }
}
async fn run_stock_fire_sweep() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, true).await;
    fire_sweep(&b, &ar).await;
}
