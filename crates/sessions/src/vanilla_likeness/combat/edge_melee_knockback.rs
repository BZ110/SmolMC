//! Melee-core edges of knockback (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/LivingEntity.java` `hurtServer` (full hit) → `markHurt()`
//!   (`Entity.markHurt`: `syncVelocity = true`) and `dealDefaultKnockback`:
//!   `xd/zd = sourcePosition − victim`, `knockback(0.4000000059604645D, xd, zd)`.
//! - `LivingEntity.knockback`: `power *= 1 − KNOCKBACK_RESISTANCE`; only if
//!   `power > 0`: while `xd² + zd² < 1e-5` pick a random direction
//!   (`(nextDouble − nextDouble) × 0.01`); `delta = (d.x/2 − n.x·power,
//!   onGround ? min(0.4, d.y/2 + power) : d.y, d.z/2 − n.z·power)`.
//! - `world/entity/player/Player.java` `attack` → `causeExtraKnockback(target,
//!   getKnockback() + (knockbackAttack ? 0.5F : 0.0F), ...)`:
//!   `getKnockback` = `EnchantmentHelper.modifyKnockback(ATTACK_KNOCKBACK) /
//!   2` (`LivingEntity.getKnockback`); if `> 0`:
//!   `knockback(amount, sin(yRot·π/180), −cos(yRot·π/180))`, attacker motion
//!   ×(0.6, 1, 0.6) and `setSprinting(false)`. Then, for a ServerPlayer target
//!   with `syncVelocity`, `ClientboundSetEntityMotionPacket(target)` to the
//!   target only and the old motion is restored.
//! - `ArmorMaterials.NETHERITE` knockbackResistance `0.1F` per piece
//!   (`ArmorMaterial.createAttributes`), `Attributes.KNOCKBACK_RESISTANCE`
//!   range [−2, 1].
//! BASE MOTION: a grounded server player between ticks has motion
//!   (0, −0.08·0.98F, 0) (`LivingEntity.travelInAir`; see `resting()`).
//!   Expectations add the knockback to that value.
//! WHY (tolerance): motion travels as LpVec3; expectations are passed through
//!   the exact LpVec3 write/read (`formulas::lp_vec3_roundtrip`) and compared
//!   exactly, except the random-direction row (see there).
use super::edge_melee_support::*;
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const NETHERITE: [(usize, &str, i32); 4] = [
    (HEAD, "netherite_helmet", 1),
    (FEET, "netherite_boots", 1),
    (LEGS, "netherite_leggings", 1),
    (CHEST, "netherite_chestplate", 1),
];

fn sprint_extra(base: [f64; 3], amount: f64, res: f64) -> [f64; 3] {
    let r = yaw_rad(YAW_POS_X);
    knockback(
        base,
        amount,
        f64::from(mth_sin(r)),
        -f64::from(mth_cos(r)),
        res,
        true,
    )
}
fn expect_first_motion(f: &Arena, ev: &[Event], want: [f64; 3], what: &str) {
    let q = lp_vec3_roundtrip(want);
    assert_eq!(
        first_motion(ev, f.d.entity()),
        Some(q),
        "{what}: vanilla motion {want:?} (wire {q:?}); events:\n{}",
        quiet(ev)
    );
}

/// VANILLA: default knockback on a victim wearing `n` netherite pieces
///   (resistance `n × 0.1F`), optionally a sprint hit adding
///   `knockback(0.5, …)` with the same resistance.
/// EXPECT: D's first SetEntityMotion equals the wire value of the ported
///   formula on top of the resting motion.
/// DETECTS: resistance applied per piece incorrectly (only full sets, rounded
///   to 0.1 in double), resistance skipped for the sprint bonus.
async fn resisted(b: &Backend, pieces: usize, sprint: bool) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[]),
        p(B_POS, YAW_NEG_X, &NETHERITE[..pieces]),
        None,
    )
    .await;
    let res = netherite_resistance(pieces);
    let m = f.d.mark();
    let mut steps = vec![];
    if sprint {
        steps.push(S::Send(
            &f.a,
            vec![
                out::player_command(f.a.entity(), out::START_SPRINTING, 0),
                out::client_tick_end(),
            ],
        ));
        steps.push(S::Ticks(1));
    }
    steps.push(S::Send(&f.a, atk(f.d.entity())));
    steps.push(S::Ticks(2));
    exact(b, steps).await;
    let mut want = knockback(
        resting(),
        DEFAULT_KNOCKBACK,
        A_POS[0] - B_POS[0],
        A_POS[2] - B_POS[2],
        res,
        true,
    );
    if sprint {
        want = sprint_extra(want, 0.5, res);
    }
    expect_first_motion(
        &f,
        &f.d.events_since(m),
        want,
        &format!("{pieces} netherite pieces, sprint {sprint}"),
    );
    assert_health(&f.d, 20.0 - punch_through(pieces), "fist through netherite");
    f.d.assert_healthy();
}
/// Health lost by D to a 1.0 punch through `pieces` netherite pieces in the
/// [`NETHERITE`] order (`ArmorMaterials.NETHERITE` defense: helmet 3, boots 3,
/// leggings 6, chestplate 8; toughness 3.0 each), per
/// `CombatRules.getDamageAfterAbsorb`.
fn punch_through(pieces: usize) -> f32 {
    let armor = [3.0f32, 3.0, 6.0, 8.0][..pieces].iter().sum::<f32>();
    let tough = 3.0f32 * pieces as f32;
    after_armor(1.0, armor, tough)
}

/// VANILLA: `causeExtraKnockback` → `setSprinting(false)` (shared flag bit 3),
///   synced to trackers by `ServerEntity.sendDirtyEntityData`. A weak sprint
///   hit (2 ticks after a Punch, s = 0.5) is no knockback attack and keeps
///   the flag.
/// EXPECT: D (tracking A) sees A's sprint bit cleared after a full-strength
///   sprint hit and still set after a weak one.
/// DETECTS: sprint not cancelled for observers, or cancelled by weak hits.
async fn observed_sprint_flag(b: &Backend, full: bool) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let aid = f.a.entity();
    let flag = |c: &Client| match c.st().entities.get(&aid).and_then(|e| e.meta.get(&0)) {
        Some(MetaValue::Byte(v)) => Some(*v & FLAG_SPRINTING),
        _ => None,
    };
    exact(
        b,
        vec![
            S::Send(
                &f.a,
                vec![
                    out::player_command(aid, out::START_SPRINTING, 0),
                    out::client_tick_end(),
                ],
            ),
            S::Ticks(2),
        ],
    )
    .await;
    b.quiet().await;
    assert_eq!(
        flag(&f.d),
        Some(FLAG_SPRINTING),
        "PRECONDITION: D sees A sprinting"
    );
    let mut steps = vec![];
    if !full {
        steps.push(S::Send(&f.a, vec![out::punch(), out::client_tick_end()]));
        steps.push(S::Ticks(2));
    }
    steps.push(S::Send(&f.a, atk(f.d.entity())));
    steps.push(S::Ticks(2));
    exact(b, steps).await;
    b.quiet().await;
    assert_eq!(
        flag(&f.d),
        Some(if full { 0 } else { FLAG_SPRINTING }),
        "A's sprint bit as seen by D after a {} sprint hit",
        if full { "full" } else { "weak" }
    );
}

/// VANILLA: A directly above D (same x and z) → `xd = zd = 0` → random
///   direction of length `power` (`Vec3.normalize().scale(power)`).
/// EXPECT: one SetEntityMotion for D with horizontal length 0.4 and y the
///   wire value of `min(0.4, resting.y / 2 + 0.4)`.
/// WHY: the direction is random; its length is not. Each LpVec3 component is
///   quantised to 1/32766 (scale 1), so the decoded length is within
///   √2/32766 < 1e-4 of 0.4000000059604645; y is independent of x and z.
/// DETECTS: no knockback (or vertical only) for a zero horizontal offset,
///   NaN from normalising a zero vector.
async fn zero_direction(b: &Backend) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let m = f.d.mark();
    let above = [B_POS[0], 66.0, B_POS[2]];
    let hit = vec![
        out::move_pos_rot(above, YAW_POS_X, 90.0, false),
        out::attack(f.d.entity()),
        out::client_tick_end(),
    ];
    exact(b, vec![S::Send(&f.a, hit), S::Ticks(2)]).await;
    let ev = f.d.events_since(m);
    let got = first_motion(&ev, f.d.entity())
        .unwrap_or_else(|| panic!("no SetEntityMotion for D:\n{}", quiet(&ev)));
    let len = (got[0] * got[0] + got[2] * got[2]).sqrt();
    assert!(
        (len - DEFAULT_KNOCKBACK).abs() < 1e-4,
        "horizontal knockback length {len} (motion {got:?}), vanilla 0.4000000059604645"
    );
    let y = (0.4f64).min(resting()[1] / 2.0 + DEFAULT_KNOCKBACK);
    assert_eq!(
        got[1],
        lp_vec3_roundtrip([0.0, y, 0.0])[1],
        "vertical knockback"
    );
    assert_health(&f.d, 19.0, "punch from directly above");
    f.d.assert_healthy();
}

#[derive(Clone, Copy)]
enum Extra {
    /// `/attribute PvpAttacker attack_knockback base set 1`.
    Attribute,
    /// Diamond sword with Knockback I.
    Enchant,
}
/// VANILLA: `getKnockback` = `modifyKnockback(ATTACK_KNOCKBACK) / 2`:
///   attribute base 1 → 0.5; Knockback I (`enchantment/knockback.json`:
///   add `linear(1, 1)` = 1 at level I) → 0.5. Non-sprinting hit:
///   `causeExtraKnockback(0.5)`; sprinting: 0.5 + 0.5 = 1.0.
/// EXPECT: D's first motion = default knockback on the resting motion, then
///   `knockback(amount, sin(yaw), −cos(yaw))` along A's facing (+x).
/// DETECTS: ATTACK_KNOCKBACK / Knockback ignored, not halved, or not added to
///   the sprint bonus.
async fn extra_knockback(b: &Backend, extra: Extra, sprint: bool) {
    let items: &[(usize, &str, i32)] = match extra {
        Extra::Attribute => &[],
        Extra::Enchant => &[(HOTBAR0, "diamond_sword", 1)],
    };
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, items),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    match extra {
        Extra::Attribute => {
            op(
                b,
                &f.a,
                &format!("attribute {NA} minecraft:attack_knockback base set 1"),
                "The base value for attribute",
                "commands.attribute.base_value.set.success[",
            )
            .await
        }
        Extra::Enchant => super::pvp_layers::equip_enchantment(b, &f.a, "knockback", 1).await,
    }
    b.tick_bulk(CHARGE).await;
    let m = f.d.mark();
    let mut steps = vec![];
    if sprint {
        steps.push(S::Send(
            &f.a,
            vec![
                out::player_command(f.a.entity(), out::START_SPRINTING, 0),
                out::client_tick_end(),
            ],
        ));
        steps.push(S::Ticks(1));
    }
    steps.push(S::Send(&f.a, atk(f.d.entity())));
    steps.push(S::Ticks(2));
    exact(b, steps).await;
    let base = knockback(
        resting(),
        DEFAULT_KNOCKBACK,
        A_POS[0] - B_POS[0],
        A_POS[2] - B_POS[2],
        0.0,
        true,
    );
    let amount = f64::from(0.5f32 + if sprint { 0.5f32 } else { 0.0 });
    expect_first_motion(
        &f,
        &f.d.events_since(m),
        sprint_extra(base, amount, 0.0),
        &format!("extra knockback {amount}"),
    );
}

/// VANILLA: KNOCKBACK_RESISTANCE 1.0 → `power = 0` → no knockback at all, but
///   the full hit still calls `markHurt()`, so `causeExtraKnockback` sends D
///   its unchanged motion (the resting motion).
/// EXPECT: D's first SetEntityMotion is the wire value of `resting()`.
/// DETECTS: knockback despite full resistance, or no motion packet at all.
async fn full_resistance(b: &Backend) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    op(
        b,
        &f.a,
        &format!("attribute {ND} minecraft:knockback_resistance base set 1"),
        "The base value for attribute",
        "commands.attribute.base_value.set.success[",
    )
    .await;
    b.tick_bulk(2).await;
    let m = f.d.mark();
    exact(b, vec![S::Send(&f.a, atk(f.d.entity())), S::Ticks(2)]).await;
    expect_first_motion(
        &f,
        &f.d.events_since(m),
        resting(),
        "full knockback resistance",
    );
    assert_health(&f.d, 19.0, "punch");
}

dual_cases! {
    one_netherite_piece_resists: resisted(1, false);
    two_netherite_pieces_resist: resisted(2, false);
    three_netherite_pieces_resist: resisted(3, false);
    sprint_hit_one_netherite_piece: resisted(1, true);
    sprint_hit_full_netherite: resisted(4, true);
    sprint_hit_unarmored_on_resting_motion: resisted(0, true);
    observer_sees_sprint_cleared_by_full_hit: observed_sprint_flag(true);
    observer_sees_sprint_kept_after_weak_hit: observed_sprint_flag(false);
    zero_horizontal_offset_random_direction: zero_direction();
    attack_knockback_attribute_adds_half: extra_knockback(Extra::Attribute, false);
    attack_knockback_attribute_with_sprint: extra_knockback(Extra::Attribute, true);
    knockback_i_adds_half: extra_knockback(Extra::Enchant, false);
    knockback_i_with_sprint: extra_knockback(Extra::Enchant, true);
    full_knockback_resistance_sends_resting_motion: full_resistance();
}
