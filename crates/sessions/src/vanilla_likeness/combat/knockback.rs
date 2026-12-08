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
//! - The server never simulates player motion (`Player.isClientAuthoritative`),
//!   so an untouched victim's server-side delta movement is zero.
//! WHY (tolerance): the motion travels as LpVec3 (15-bit quantisation); the
//! expected value is the vanilla value passed through the exact LpVec3
//! write/read (`formulas::lp_vec3_roundtrip`), compared exactly.
use super::formulas::*;
use super::*;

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
///   xd = -2 → (0.4000000059604645, min(0.4, 0.4000000059604645) = 0.4, 0).
/// EXPECT: B receives one SetEntityMotion with that value.
/// DETECTS: wrong strength, wrong direction, vertical component not capped,
///   motion not sent to the victim.
#[tokio::test(start_paused = true)]
async fn default_knockback_velocity() {
    let f = duel(Some("diamond_axe"), &[]).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let want = knockback(
        [0.0; 3],
        DEFAULT_KNOCKBACK,
        A_POS[0] - B_POS[0],
        A_POS[2] - B_POS[2],
        0.0,
        true,
    );
    expect_motion(only_motion(&f, m), want, "non-sprint hit");
}

/// VANILLA: attacker on the -z side: knockback along +z.
/// EXPECT: SetEntityMotion (0, 0.4, 0.4000000059604645).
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
    let want = knockback([0.0; 3], DEFAULT_KNOCKBACK, 0.0, -2.0, 0.0, true);
    expect_motion(only_motion(&f, m), want, "hit from -z");
}

/// VANILLA: victim reported in the air: `onGround() ? ... : d.y` keeps y = 0.
///   The victim reports on_ground=false without moving (an upward move from
///   the ground would call `jumpFromGround` and give it vertical motion), so
///   its server-side motion stays zero and `setOnGroundWithMovement(false)`.
/// EXPECT: SetEntityMotion (0.4000000059604645, 0, 0).
/// DETECTS: vertical knockback applied to airborne targets.
#[tokio::test(start_paused = true)]
async fn airborne_victim_gets_no_vertical_knockback() {
    let f = duel(None, &[]).await;
    place(&f.b, B_POS, YAW_NEG_X, false);
    f.s.tick(1).await;
    let m = f.b.mark();
    f.a_hits(f.b.entity()).await;
    let want = knockback([0.0; 3], DEFAULT_KNOCKBACK, -2.0, 0.0, 0.0, false);
    expect_motion(only_motion(&f, m), want, "airborne victim");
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

/// VANILLA: full netherite: KNOCKBACK_RESISTANCE = 4 × (double)0.1F;
///   power 0.4000000059604645 × (1 - 0.4000000059604645).
/// EXPECT: SetEntityMotion (p, p, 0) with p ≈ 0.24 (exact wire value).
/// DETECTS: knockback resistance ignored or applied to damage only.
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
    let want = knockback([0.0; 3], DEFAULT_KNOCKBACK, -2.0, 0.0, res, true);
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
