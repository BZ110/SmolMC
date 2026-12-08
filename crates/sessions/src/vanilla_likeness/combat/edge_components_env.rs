//! Effect and damage-type follow-ups: hidden-particle effects, Fire
//! Resistance in a fire block, `bypasses_shield` from a source directly
//! above a blocking player (positioned `/damage` and a real falling
//! anvil), and the motion of `no_knockback` / `no_impact` damage and of a
//! position-less knockback. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/commands/EffectCommands.java` `giveEffect`
//!   (`new MobEffectInstance(effect, duration, amp, false, particles)`,
//!   `hideParticles` → visible false, icon false), `ServerPlayer.onEffectAdded`
//!   (UpdateMobEffect, blend true), `ClientboundUpdateMobEffectPacket`
//!   flags, `LivingEntity.updateSynchronizedMobEffectParticles` (only
//!   visible effects enter DATA_EFFECT_PARTICLES, index 10).
//! - `world/level/block/BaseFireBlock.java` `entityInside` (FIRE_IGNITE,
//!   then `hurt(inFire, 1.0)`), `fireIgnite` (`igniteForSeconds(8)` for a
//!   non-fire-immune entity), `world/entity/LivingEntity.java` `hurtServer`
//!   (`is_fire` with FIRE_RESISTANCE → false before anything else),
//!   `world/entity/Entity.java` `baseTick` (`setSharedFlagOnFire(
//!   remainingFireTicks > 0)`, shared flag bit 0).
//! - `world/entity/LivingEntity.java` `applyItemBlocking` (`bypassed_by`
//!   first; angle `acos(dot)` of the horizontal unit vector to the source
//!   position: a source straight above normalises to `Vec3.ZERO`, dot 0,
//!   `acos(0)` = 1.5707963267948966 ≤ `0.017453292F * 90.0F` =
//!   1.5707963705062866 → inside the shield's arc), `hurtServer`.
//!   `world/item/Items.java` SHIELD: `bypassed_by #bypasses_shield`,
//!   item damage `(3, 1, 1)`; `data/minecraft/tags/damage_type/
//!   bypasses_shield.json` (has `falling_anvil`, lacks `falling_block`).
//! - `world/entity/item/FallingBlockEntity.java` `causeFallDamage`,
//!   `world/level/block/AnvilBlock.java` (`setHurtsEntities(2.0F, 40)`).
//! - `world/entity/LivingEntity.java` `hurtServer` (`markHurt` unless
//!   `#no_impact`; `dealDefaultKnockback` unless `#no_knockback`),
//!   `dealDefaultKnockback` / `knockback` (random direction while `xd² + zd²
//!   < 1e-5`), `Entity.markHurt` (`syncVelocity`),
//!   `server/level/ServerEntity.java` `sendChanges` (SetEntityMotion to
//!   trackers and self when `syncVelocity`), `data/minecraft/tags/
//!   damage_type/{no_knockback,no_impact}.json`.
//! BASE MOTION: a grounded server player rests at (0, -0.08·0.98F, 0)
//!   (`edge_melee_support::resting`, stock-witnessed in wave 1). Motion is
//!   compared after the exact LpVec3 write/read
//!   (`formulas::lp_vec3_roundtrip`).
use super::edge_components_support::*;
use super::edge_defense_support::{dtype_names, step, wear};
use super::edge_effects_support::{META_EFFECT_PARTICLES, effect_packets, meta_values};
use super::edge_melee_support::{arena, dual_cases, p, resting};
use super::formulas::{knockback, lp_vec3_roundtrip};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: `/effect give PvpDefender minecraft:strength 30 0 true` →
///   `MobEffectInstance(strength, 600, 0, ambient false, visible false)`,
///   icon = visible = false; `onEffectAdded` sends flags = blend (8) only.
///   The hidden effect is filtered out of DATA_EFFECT_PARTICLES, so the
///   tracker never receives a non-empty particle list for the defender.
/// EXPECT: own UpdateMobEffect (strength, 0, 600, flags 8); within 10 ticks
///   no index-10 value with a particle for the defender at the attacker.
/// DETECTS: hideParticles ignored (flags 14), hidden effects still shown to
///   other players.
async fn hidden_particles(b: &Backend) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let dm = f.d.mark();
    let am = f.a.mark();
    super::pvp_support::op_command(
        b,
        &f.d,
        &format!("effect give {D_NAME} minecraft:strength 30 0 true"),
        "Applied effect",
        "commands.effect.give.success.single[",
    )
    .await;
    b.tick_bulk(10).await;
    let did = f.d.entity();
    let got: Vec<_> = effect_packets(&f.d.events_since(dm), did, "strength")
        .into_iter()
        .map(|(_, a, d, fl)| (a, d, fl))
        .collect();
    assert_eq!(
        got,
        vec![(0, 600, 8)],
        "hidden effect: (amplifier, duration, flags)"
    );
    let shown: Vec<_> = meta_values(&f.a.events_since(am), did, META_EFFECT_PARTICLES)
        .into_iter()
        .filter(|(_, v)| !matches!(v, MetaValue::Particles(list) if list.is_empty()))
        .collect();
    assert!(
        shown.is_empty(),
        "hidden effect particles reached the tracker: {shown:?}"
    );
    f.d.assert_healthy();
}

/// VANILLA: with Fire Resistance a fire block still ignites the player
///   (`fireIgnite` checks only `fireImmune`), but every `in_fire` and
///   `on_fire` hit is rejected at the top of `hurtServer` (`is_fire`).
///   The fire sits on grass (sturdy), so it cannot burn out within the
///   window (removal needs age > 3).
/// EXPECT: for 40 ticks in the fire: health stays 20, no DamageEvent for
///   the defender; the defender's own shared flag bit 0 (on fire) is set.
/// DETECTS: Fire Resistance not consulted for fire blocks, or treated as
///   fire immunity (no ignition).
async fn fire_resistance_in_fire(b: &Backend) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    super::pvp_layers::effect(b, &f.d, D_NAME, "fire_resistance", 0).await;
    b.set_block([4, 64, 0], "fire", &[]).await;
    b.tick_bulk(2).await;
    let m = f.d.mark();
    step(b, &f.d, [4.5, 64.0, 0.5], true).await;
    b.until(
        &f.d,
        20,
        "the defender is set on fire (shared flag bit 0)",
        |st| matches!(st.self_meta.get(&0), Some(MetaValue::Byte(v)) if v & 1 == 1),
    )
    .await;
    b.tick(40).await;
    let ev = f.d.events_since(m);
    assert!(
        damage_events(&ev, f.d.entity()).is_empty(),
        "no fire damage under Fire Resistance: {}",
        quiet(&ev)
    );
    assert_health(&f.d, 20.0, "Fire Resistance in a fire block");
    f.d.assert_healthy();
}

/// VANILLA: shield raised facing -x; `/damage PvpDefender 4 <type> at 2.5
///   67 0.5` (straight above the feet). `falling_anvil` is in
///   `#bypasses_shield` → not blocked: 4.0 (no head item, so no helmet
///   branch), DamageEvent `falling_anvil`, shield not worn.
///   `falling_block` is not: angle `acos(0)` is inside 90° → fully blocked,
///   shield worn `floor(1 + 4)` = 5, block sound, the command fails
///   (`hurtServer` false).
/// EXPECT: anvil: health 16, one `falling_anvil` DamageEvent, shield 0;
///   block: health 20, no DamageEvent, `item.shield.block`, shield 5.
/// DETECTS: `bypasses_shield` ignored, vertical sources treated as outside
///   the arc (or the zero vector normalised to NaN).
async fn from_above(b: &Backend, ty: &str, bypass: bool) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p(B_POS, YAW_NEG_X, &[(OFFHAND, "shield", 1)]),
        None,
    )
    .await;
    raise(b, &f.a, &f.d, OFFHAND, YAW_NEG_X).await;
    let dm = f.d.mark();
    let am = f.a.mark();
    let args = format!("{D_NAME} 4 minecraft:{ty} at 2.5 67 0.5");
    if bypass {
        damage_cmd(b, &f.d, &args).await;
    } else {
        damage_cmd_rejected(b, &f.d, &args).await;
    }
    b.tick_bulk(2).await;
    let de = f.d.events_since(dm);
    let ae = f.a.events_since(am);
    let names = dtype_names(&f.d, &de, f.d.entity());
    if bypass {
        assert_health(&f.d, 16.0, "falling_anvil bypasses the shield");
        assert_eq!(
            names,
            vec!["minecraft:falling_anvil".to_string()],
            "DamageEvent"
        );
        assert_eq!(
            wear(b, &f.d, &[OFFHAND]).await,
            vec![Some(0)],
            "bypassed: shield not worn"
        );
    } else {
        assert_health(&f.d, 20.0, "falling_block from straight above is blocked");
        assert!(names.is_empty(), "no DamageEvent: {}", quiet(&de));
        assert!(
            has_sound(&ae, "item.shield.block"),
            "block sound: {:?}",
            sound_names(&ae)
        );
        assert_eq!(
            wear(b, &f.d, &[OFFHAND]).await,
            vec![Some(5)],
            "shield worn floor(1 + 4)"
        );
    }
    f.d.assert_healthy();
}

/// VANILLA: a real anvil placed at (4, 69, 0) falls onto the defender
///   standing on a bottom slab at (4.5, 64.5, 0.5) with a raised shield
///   (setup and damage from wave 1's `falling_anvil_on_bare_head`: fall
///   distance 4.5 → `min(floor(ceil(3.5) * 2), 40)` = 8). The source is the
///   anvil entity straight above (inside the arc), but `falling_anvil` is in
///   `#bypasses_shield`.
/// EXPECT: health 12, exactly one `falling_anvil` DamageEvent, shield
///   damage 0, no block sound.
/// DETECTS: anvils blocked by shields from above.
async fn real_anvil_on_shield(b: &Backend) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p(B_POS, YAW_NEG_X, &[(OFFHAND, "shield", 1)]),
        None,
    )
    .await;
    b.set_block([4, 64, 0], "smooth_stone_slab", &[("type", "bottom")])
        .await;
    b.tick_bulk(2).await;
    step(b, &f.d, [2.5, 65.0, 0.5], false).await;
    step(b, &f.d, [4.5, 65.0, 0.5], false).await;
    step(b, &f.d, [4.5, 64.5, 0.5], true).await;
    raise(b, &f.a, &f.d, OFFHAND, YAW_NEG_X).await;
    let dm = f.d.mark();
    let am = f.a.mark();
    b.set_block([4, 69, 0], "anvil", &[]).await;
    b.until(&f.d, 60, "anvil lands on the defender", |st| {
        st.health.is_some_and(|(h, ..)| h < 20.0)
    })
    .await;
    b.tick(1).await;
    let de = f.d.events_since(dm);
    assert_eq!(
        dtype_names(&f.d, &de, f.d.entity()),
        vec!["minecraft:falling_anvil".to_string()],
        "one anvil hit: {}",
        quiet(&de)
    );
    assert_health(&f.d, 12.0, "anvil through a raised shield");
    assert!(
        !has_sound(&f.a.events_since(am), "item.shield.block"),
        "no block sound"
    );
    assert_eq!(
        wear(b, &f.d, &[OFFHAND]).await,
        vec![Some(0)],
        "shield not worn"
    );
    f.d.assert_healthy();
}

/// VANILLA: `/damage PvpDefender 4 minecraft:<ty> by PvpAttacker`.
///   `generic` is in `#no_knockback` (not `#no_impact`): `markHurt` only, so
///   the next `sendChanges` sends SetEntityMotion with the unchanged resting
///   motion. `drown` is in both: no `markHurt`, no knockback, no motion
///   packet. `mob_attack` is in neither: `dealDefaultKnockback` from the
///   attacker's position (xd = -2, zd = 0) on the resting motion.
/// EXPECT: health 16; first SetEntityMotion for the defender =
///   lp(resting) (generic), none within 5 ticks (drown),
///   lp(knockback(resting, 0.4, -2, 0)) (mob_attack).
/// DETECTS: no_knockback / no_impact tags ignored or conflated.
async fn command_motion(b: &Backend, ty: &str) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let m = f.d.mark();
    damage_cmd(b, &f.d, &format!("{D_NAME} 4 minecraft:{ty} by {A_NAME}")).await;
    b.tick_bulk(5).await;
    let ev = f.d.events_since(m);
    assert_health(&f.d, 16.0, &format!("{ty} 4.0"));
    let first = motions(&ev, f.d.entity()).first().copied();
    let want = match ty {
        "generic" => Some(lp_vec3_roundtrip(resting())),
        "drown" => None,
        _ => Some(lp_vec3_roundtrip(knockback(
            resting(),
            super::formulas::DEFAULT_KNOCKBACK,
            A_POS[0] - B_POS[0],
            A_POS[2] - B_POS[2],
            0.0,
            true,
        ))),
    };
    assert_eq!(
        first,
        want,
        "{ty}: defender's first SetEntityMotion; events:\n{}",
        quiet(&ev)
    );
    f.d.assert_healthy();
}

/// VANILLA: `/damage PvpDefender 4 minecraft:mob_attack` (no entity, no
///   position): `dealDefaultKnockback` keeps xd = zd = 0, so `knockback`
///   draws a random direction, but the result is still bounded: the
///   horizontal part is `normalize(xd, 0, zd) * 0.4000000059604645` (rest x
///   = z = 0), and y = `min(0.4, -0.0784.../2 + 0.4000000059604645)` on the
///   ground.
/// EXPECT: first SetEntityMotion y equals the LpVec3 round trip of that y
///   exactly (scale 1, the largest component is below 1); its horizontal
///   length is 0.4 within the LpVec3 quantisation (each component within
///   1/32766, so |length - 0.4| ≤ 2/32766).
/// WHY: the direction is RNG-dependent; only the magnitude and y are
///   guaranteed for every seed.
/// DETECTS: no knockback without a source position, a fixed direction with
///   the wrong magnitude, vertical knockback missing.
async fn positionless_knockback(b: &Backend) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let m = f.d.mark();
    damage_cmd(b, &f.d, &format!("{D_NAME} 4 minecraft:mob_attack")).await;
    b.tick_bulk(5).await;
    let ev = f.d.events_since(m);
    let got = motions(&ev, f.d.entity())
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no SetEntityMotion: {}", quiet(&ev)));
    let y = (0.4f64).min(resting()[1] / 2.0 + super::formulas::DEFAULT_KNOCKBACK);
    assert_eq!(
        got[1],
        lp_vec3_roundtrip([0.0, y, 0.0])[1],
        "vertical knockback {y}: {got:?}"
    );
    let len = (got[0] * got[0] + got[2] * got[2]).sqrt();
    assert!(
        (len - super::formulas::DEFAULT_KNOCKBACK).abs() <= 2.0 / 32766.0,
        "horizontal length {len} vs 0.4: {got:?}"
    );
    f.d.assert_healthy();
}

dual_cases! {
    effect_give_hide_particles_sends_blend_only_and_no_tracker_particles: hidden_particles();
    fire_resistance_in_fire_block_ignites_without_damage: fire_resistance_in_fire();
    falling_anvil_from_straight_above_bypasses_raised_shield: from_above("falling_anvil", true);
    falling_block_from_straight_above_is_blocked_by_shield: from_above("falling_block", false);
    real_falling_anvil_bypasses_raised_shield: real_anvil_on_shield();
    generic_by_entity_is_no_knockback_motion_is_resting: command_motion("generic");
    drown_by_entity_is_no_impact_sends_no_motion: command_motion("drown");
    mob_attack_by_entity_knocks_back_from_the_attacker: command_motion("mob_attack");
    positionless_mob_attack_knockback_has_fixed_magnitude: positionless_knockback();
}
