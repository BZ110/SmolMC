//! Knockback and sprint attacks.
//!
//! VANILLA:
//! - `LivingEntity.hurtServer` (full hit, not NO_KNOCKBACK, not fully blocked)
//!   → `dealDefaultKnockback`: xd/zd = source position (the attacker) minus
//!   victim position, `knockback(0.4000000059604645D, xd, zd)`.
//! - `LivingEntity.knockback`: power *= 1 - KNOCKBACK_RESISTANCE;
//!   delta = (d.x/2 - n.x*power, onGround ? min(0.4, d.y/2 + power) : d.y,
//!   d.z/2 - n.z*power).
//! - `Player.attack`: sprinting && s > 0.9 → PLAYER_ATTACK_KNOCKBACK sound and
//!   `causeExtraKnockback(target, getKnockback() + 0.5F)`; `getKnockback` =
//!   ATTACK_KNOCKBACK (0 for players) / 2 → 0.5. `causeExtraKnockback`:
//!   `target.knockback(0.5, Mth.sin(yRot·π/180), -Mth.cos(yRot·π/180))`, then the
//!   attacker's motion ×(0.6, 1, 0.6) and `setSprinting(false)`. For a
//!   ServerPlayer target with `syncVelocity` (set by `markHurt`), it sends
//!   `ClientboundSetEntityMotionPacket(target)` to the target only and
//!   restores the server-side motion.
//! - BASE MOTION: the server simulates player motion
//!   (`Player.getMoveSimulationType` = `MoveSimulationType.AUTHORITATIVE_SIDE_AND_SERVER`,
//!   `world/entity/player/Player.java:1255-1258`), so a grounded victim between
//!   ticks has motion `(0, -0.08 * 0.98F, 0)`: `LivingEntity.travelInAir`
//!   (`world/entity/LivingEntity.java:2603-2633`) moves the old delta into the
//!   floor, subtracts GRAVITY `0.08D` (`Attributes.GRAVITY` base,
//!   `world/entity/ai/attributes/Attributes.java:29`, via
//!   `LivingEntity.getDefaultGravity` :2552-2554) and scales y by
//!   `computeModifiedFriction(0.98F, 1.0F)` = `0.98F` (:515-517,
//!   `Attributes.AIR_DRAG_MODIFIER` base `1.0D`, Attributes.java:11). See
//!   `edge_melee_support::resting()`. Knockback expectations add to that base;
//!   a genuinely airborne victim keeps its delta y unchanged (the
//!   `onGround() ? … : deltaMovement.y` else-branch, LivingEntity.java:1762).
//! WHY (tolerance): the motion travels as LpVec3 (15-bit quantisation); the
//! expected value is the vanilla value passed through the exact LpVec3
//! write/read (`formulas::lp_vec3_roundtrip`), compared exactly.
use super::edge_melee_support::{S, arena, atk, exact, first_motion, mv, p, resting};
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn only_motion(f: &Fight, m: usize) -> Vec<[f64; 3]> {
    motions(&f.b.events_since(m), f.b.entity())
}
fn expect_motion(got: Vec<[f64; 3]>, want: [f64; 3], what: &str) {
    let q = lp_vec3_roundtrip(want);
    assert_eq!(
        got,
        vec![q],
        "{what}: vanilla sends exactly one SetEntityMotion {want:?} (wire {q:?})"
    );
}

/// VANILLA: default knockback only (not sprinting): A at x 0.5, B at x 2.5,
///   `dealDefaultKnockback` → `knockback(0.4000000059604645D, xd = -2, zd = 0)`
///   (`world/entity/LivingEntity.java:1748-1763`): power `0.4000000059604645 ×
///   (1 − 0)`; grounded victim (`onGround()` true: the server-simulated move
///   into the floor sets `verticalCollisionBelow`, Entity.java:830-836) with
///   resting delta `(0, -0.08·0.98F, 0)` → y = `min(0.4, -0.0392… +
///   0.4000000059604645)` = 0.36080000519752503; x = `0/2 + 0.4000000059604645`.
/// EXPECT: B receives one SetEntityMotion with that value (wire y
///   0.36080083012879194).
/// DETECTS: wrong strength, wrong direction, vertical component not capped,
///   motion not sent to the victim, grounded y computed without the victim's
///   current delta movement (`d.y/2` term dropped).
/// LIMITS: assumes the victim is at rest on the floor when hit (duel setup).
#[tokio::test(start_paused = true)]
async fn default_knockback_velocity() {
    let f = duel(Some("diamond_axe"), &[]).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let want = knockback(
        resting(),
        DEFAULT_KNOCKBACK,
        A_POS[0] - B_POS[0],
        A_POS[2] - B_POS[2],
        0.0,
        true,
    );
    expect_motion(only_motion(&f, m), want, "non-sprint hit");
}

/// VANILLA: attacker on the -z side: knockback along +z. Grounded resting
///   victim: y = `min(0.4, -0.0392… + 0.4000000059604645)` (see
///   `default_knockback_velocity`); z = `0/2 + 0.4000000059604645`.
/// EXPECT: SetEntityMotion (0, 0.36080000519752503, 0.4000000059604645)
///   (wire y 0.36080083012879194, z 0.39998779222364655).
/// DETECTS: axis mix-ups in the knockback direction.
#[tokio::test(start_paused = true)]
async fn default_knockback_along_z() {
    let f = fight_with(
        Spec::survival(),
        at(A_POS, YAW_POS_Z, &[]),
        at([0.5, 64.0, 2.5], 180.0, &[]),
        None,
    )
    .await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let want = knockback(resting(), DEFAULT_KNOCKBACK, 0.0, -2.0, 0.0, true);
    expect_motion(only_motion(&f, m), want, "hit from -z");
}

/// Shared scenario: a victim that is genuinely airborne at hit time (a real
/// upward move packet from a standing player: `handlePlayerPositionChange`
/// calls `jumpFromGround` when `onGround() && !isOnGround && movedUpwards`,
/// `server/network/ServerGamePacketListenerImpl.java:1312-1314`;
/// `LivingEntity.jumpFromGround` sets delta y to `max(JUMP_STRENGTH, d.y)`,
/// `world/entity/LivingEntity.java:2518-2524`, JUMP_STRENGTH base
/// `0.41999998688697815D` = `0.42F`, `Attributes.java:30`, jump factor 1.0F
/// for the flat arena's air/grass block, `Entity.java:1157-1161`,
/// `BlockBehaviour.java:448`). One driven tick later `travelInAir` has
/// applied gravity once: d.y = `(0.42 − 0.08) · 0.98F` = 0.33319999363422365
/// (LivingEntity.java:2619, 2625-2633). The hit then takes the airborne
/// else-branch: y = d.y unchanged (LivingEntity.java:1762).
/// VANILLA: `knockback(0.4000000059604645D, -2, 0)` on that state →
///   (0/2 + 0.4000000059604645, 0.33319999363422365, 0).
/// EXPECT: D receives one SetEntityMotion (wire 0.39998779222364655,
///   0.3332112555697979, 0.0) — NOT the grounded `min(0.4, d.y/2 + power)`.
/// DETECTS: vertical knockback applied to airborne targets; a fixture whose
///   "airborne" claim is re-grounded by the server before the hit (the old
///   zero-base premise: a victim placed at floor level stays grounded because
///   the server-simulated move re-sets `onGround`, Entity.java:830-836).
/// LIMITS: exact-tick driver; the jump trigger requires the standing victim
///   to report on_ground=false with an upward position (the server's own
///   simulation, not the client flag, decides `onGround()` at hit time).
async fn airborne_victim_scenario(b: &Backend) {
    let f = arena(b, p(A_POS, YAW_POS_X, &[]), p(B_POS, YAW_NEG_X, &[]), None).await;
    let m = f.d.mark();
    let steps = vec![
        S::Send(&f.d, mv(&f.d, [B_POS[0], 65.0, B_POS[2]], YAW_NEG_X, false)),
        S::Ticks(1),
        S::Send(&f.a, atk(f.d.entity())),
        S::Ticks(2),
    ];
    exact(b, steps).await;
    let jump = f64::from(0.42f32); // (float) JUMP_STRENGTH base × 1.0F × 1.0F
    let vy = (jump - 0.08) * f64::from(0.98f32); // travelInAir: −GRAVITY, ×0.98F
    let want = knockback([0.0, vy, 0.0], DEFAULT_KNOCKBACK, -2.0, 0.0, 0.0, false);
    let q = lp_vec3_roundtrip(want);
    assert_eq!(
        first_motion(&f.d.events_since(m), f.d.entity()),
        Some(q),
        "airborne victim: vanilla motion {want:?} (wire {q:?}); events:\n{}",
        quiet(&f.d.events_since(m))
    );
    f.a.assert_healthy();
    f.d.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn airborne_victim_gets_no_vertical_knockback() {
    let b = Backend::smolmc(Spec::survival()).await;
    airborne_victim_scenario(&b).await;
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_airborne_victim_gets_no_vertical_knockback() {
    let b = Backend::stock("smolmc-flat").await;
    airborne_victim_scenario(&b).await;
}

/// VANILLA: sprint hit: default knockback then `knockback(0.5, sin(yaw), -cos(yaw))`
///   with yaw -90: (0.4000000059604645/2 + 0.5, min(0.4, 0.4/2 + 0.5), 0).
/// EXPECT: B receives one SetEntityMotion ≈ (0.7, 0.4, 0) (exact wire value).
/// DETECTS: missing sprint bonus, sprint knockback along the target delta
///   instead of the attacker's facing, two separate motion packets.
#[tokio::test(start_paused = true)]
async fn sprint_knockback_velocity() {
    let f = duel(Some("diamond_axe"), &[]).await;
    f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
    f.s.tick(1).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let base = knockback([0.0; 3], DEFAULT_KNOCKBACK, -2.0, 0.0, 0.0, true);
    let r = yaw_rad(YAW_POS_X);
    let want = knockback(
        base,
        0.5,
        f64::from(mth_sin(r)),
        -f64::from(mth_cos(r)),
        0.0,
        true,
    );
    expect_motion(only_motion(&f, m), want, "sprint hit");
}

/// VANILLA: sprint knockback direction follows the attacker's yaw, not the
///   positions: A faces +z (yaw 0) while B is at +x → extra push along +z.
/// EXPECT: wire value of knockback(default) + knockback(0.5, sin 0, -cos 0).
/// DETECTS: sprint knockback computed from relative positions.
#[tokio::test(start_paused = true)]
async fn sprint_knockback_uses_attacker_yaw() {
    let f = duel(None, &[]).await;
    f.a.send(out::move_rot(YAW_POS_Z, 0.0, true));
    f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
    f.s.tick(1).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let base = knockback([0.0; 3], DEFAULT_KNOCKBACK, -2.0, 0.0, 0.0, true);
    let r = yaw_rad(YAW_POS_Z);
    let want = knockback(
        base,
        0.5,
        f64::from(mth_sin(r)),
        -f64::from(mth_cos(r)),
        0.0,
        true,
    );
    expect_motion(only_motion(&f, m), want, "sprint hit facing +z");
}

/// VANILLA: sprint + full strength → `playServerSideSound(PLAYER_ATTACK_KNOCKBACK)`
///   at the attacker (PLAYERS, volume 1, pitch 1) and the strong sound
///   (not a crit, not a sweep for an axe).
/// EXPECT: A hears knockback and strong sounds with those parameters.
/// DETECTS: missing sprint-hit sound or wrong sound parameters.
#[tokio::test(start_paused = true)]
async fn sprint_hit_plays_knockback_sound() {
    let f = duel(Some("diamond_axe"), &[]).await;
    f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
    f.s.tick(1).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    let s = sounds(&f.a.events_since(m));
    let kb: Vec<_> = s
        .iter()
        .filter(|s| s.name == "entity.player.attack.knockback")
        .map(|s| (s.source, s.pos, s.volume, s.pitch))
        .collect();
    assert_eq!(
        kb,
        vec![(SRC_PLAYERS, sound_pos(A_POS), 1.0, 1.0)],
        "knockback sound; all sounds {s:?}"
    );
    assert!(
        s.iter().any(|s| s.name == "entity.player.attack.strong"),
        "strong sound also plays; sounds {s:?}"
    );
}

/// VANILLA: `causeExtraKnockback` → `setSprinting(false)` → shared flags
///   (index 0) lose bit 3, synced to the attacker (`sendToTrackingPlayersAndSelf`).
/// EXPECT: A's own entity data ends without the sprint bit (it had it before).
/// DETECTS: sprint not cancelled by a sprint hit (endless sprint-knockback).
#[tokio::test(start_paused = true)]
async fn sprint_hit_stops_sprinting() {
    let f = duel(Some("diamond_axe"), &[]).await;
    f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
    f.s.tick(2).await;
    assert_eq!(
        own_flags(&f.a).map(|b| b & FLAG_SPRINTING),
        Some(FLAG_SPRINTING),
        "precondition: A sprinting after START_SPRINTING"
    );
    f.a_hits(f.b.entity()).await;
    assert_eq!(
        own_flags(&f.a).map(|b| b & FLAG_SPRINTING),
        Some(0),
        "vanilla clears sprinting after a knockback hit"
    );
}

/// VANILLA: an uncharged sprint hit (s ≤ 0.9) is not a knockback attack:
///   no knockback sound, `knockbackAmount = 0` → sprint continues.
/// EXPECT: sprint flag still set; no knockback sound.
/// DETECTS: sprint reset or bonus knockback on weak hits.
#[tokio::test(start_paused = true)]
async fn weak_sprint_hit_keeps_sprinting() {
    let f = duel(Some("diamond_axe"), &[]).await;
    f.a.send(out::player_command(f.a.entity(), out::START_SPRINTING, 0));
    f.s.tick(2).await;
    f.a.send(out::punch());
    f.s.tick(2).await;
    let m = f.a.mark();
    f.a_hits(f.b.entity()).await;
    assert!(
        !has_sound(&f.a.events_since(m), "entity.player.attack.knockback"),
        "no knockback sound on a weak hit"
    );
    assert_eq!(
        own_flags(&f.a).map(|b| b & FLAG_SPRINTING),
        Some(FLAG_SPRINTING),
        "sprint kept after a weak hit"
    );
}

/// VANILLA: full netherite: KNOCKBACK_RESISTANCE = 4 × (double)0.1F
///   (`ArmorMaterials.NETHERITE` knockbackResistance 0.1F per piece,
///   `world/item/equipment/ArmorMaterials.java:17`); power
///   `0.4000000059604645 × (1 − 0.4000000059604645)` = 0.24000000119209286.
///   Grounded resting victim: y = `min(0.4, -0.0392… + 0.24000000119209286)`
///   = 0.2008000004291534 (LivingEntity.java:1748-1763, resting base as in
///   `default_knockback_velocity`).
/// EXPECT: SetEntityMotion (p, 0.2008000004291534, 0) with p =
///   0.24000000119209286 (exact wire values 0.24000488311054147,
///   0.20081792101568707).
/// DETECTS: knockback resistance ignored or applied to damage only; grounded
///   y computed without the victim's current delta movement.
#[tokio::test(start_paused = true)]
async fn netherite_knockback_resistance() {
    let items = [
        (HEAD, "netherite_helmet", 1),
        (CHEST, "netherite_chestplate", 1),
        (LEGS, "netherite_leggings", 1),
        (FEET, "netherite_boots", 1),
    ];
    let f = duel(None, &items).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let res = 0.0 + f64::from(0.1f32) + f64::from(0.1f32) + f64::from(0.1f32) + f64::from(0.1f32);
    let want = knockback(resting(), DEFAULT_KNOCKBACK, -2.0, 0.0, res, true);
    expect_motion(only_motion(&f, m), want, "victim in full netherite");
}

/// VANILLA: a rejected hit (inside the window) returns before knockback.
/// EXPECT: no SetEntityMotion for the second, rejected punch.
/// DETECTS: knockback on hits that deal no damage.
#[tokio::test(start_paused = true)]
async fn rejected_hit_has_no_knockback() {
    let f = duel(None, &[]).await;
    f.a.send(out::attack(f.b.entity()));
    f.s.tick(5).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    assert!(
        only_motion(&f, m).is_empty(),
        "rejected hit must not knock back:\n{}",
        quiet(&f.b.events_since(m))
    );
}
