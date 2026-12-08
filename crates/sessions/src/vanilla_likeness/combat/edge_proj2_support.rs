//! Shared ports and helpers for the `edge_proj2_*` projectile follow-ups.
//! Awaiting independent validation.
//!
//! Every expectation that depends on projectile spread is derived here from
//! a port of the vanilla flight code and checked over a dense grid of
//! spread outcomes (`Projectile.getMovementToShoot`: each axis gets
//! `triangle(0, 0.0172275 * uncertainty)`, a value strictly inside
//! `(-a, a)`). A port panics with "test design" when an outcome a test
//! asserts as exact would differ between spread samples or lies within
//! `1e-6` of a decision threshold, so a scenario only asserts what holds
//! for every seed.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/projectile/Projectile.java` `shootFromRotation`,
//!   `getMovementToShoot`; `world/entity/projectile/ProjectileUtil.java`
//!   `computeMargin` (`max(0, min(0.3F, (tickCount - 2) / 20F))`),
//!   `getEntityHitResult` (clip on the target box inflated by the margin);
//!   `world/phys/AABB.java` `clip`, `intersects`, `distanceToSqr`;
//!   `server/level/ServerLevel.java` `tickNonPassenger` →
//!   `Entity.commonTick` (`++tickCount` before `tick`).
//! - `world/entity/projectile/arrow/AbstractArrow.java` `tick` (movement
//!   captured first; physics: step and hit, inertia `0.99F`, gravity 0.05;
//!   no physics: `setPos(position + movement)`, inertia only),
//!   `stepMoveAndHit` (an entity hit ends the step at the hit point),
//!   mob constructor (`getEyeY() - 0.10000000149011612D`).
//! - `world/entity/projectile/arrow/ThrownTrident.java` `tick` (Loyalty
//!   return), `onHitEntity` (`deflect(REVERSE, ..., (0.02, 0.2, 0.02))`);
//!   `world/entity/projectile/ProjectileDeflection.java` `REVERSE`
//!   (motion times `-power * 0.5` per axis).
//! - `world/entity/projectile/ThrowableProjectile.java` `tick` (gravity,
//!   then inertia `0.99F`, then the hit test on the move vector);
//!   `world/item/ThrowablePotionItem.java` `use` (yOffset -20, power 0.5,
//!   uncertainty 1); `ThrownSplashPotion.onHitAsPotion`.
//! - `world/entity/player/Player.java` `aiStep` (pickup area
//!   `getBoundingBox().inflate(1.0, 0.5, 1.0)`); `EntityDimensions.
//!   makeBoundingBox` (`width / 2.0F`, `height` as floats).

use super::edge_proj_support::SPREAD;
use super::formulas::{mth_cos, mth_sin, normalize};
use super::pvp_support::{op_command, settle_exact, ticks_exact};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// `Avatar.DEFAULT_EYE_HEIGHT` 1.62F widened.
pub(super) const EYE: f64 = 1.62f32 as f64;
/// Player half width `0.6F / 2.0F` widened.
pub(super) const HALF_W: f64 = (0.6f32 / 2.0f32) as f64;
/// Player height 1.8F widened.
pub(super) const HEIGHT: f64 = 1.8f32 as f64;
/// `AbstractArrow`/`ThrowableItemProjectile` spawn offset below the eye.
pub(super) const BELOW_EYE: f64 = 0.10000000149011612;
/// Float `0.99F` widened (`applyInertia`).
pub(super) const INERTIA: f64 = 0.99f32 as f64;

/// Box as (min, max).
pub(super) type Aabb = ([f64; 3], [f64; 3]);

/// `EntityDimensions.makeBoundingBox` for a standing player at `feet`.
pub(super) fn player_box(feet: [f64; 3]) -> Aabb {
    (
        [feet[0] - HALF_W, feet[1], feet[2] - HALF_W],
        [feet[0] + HALF_W, feet[1] + HEIGHT, feet[2] + HALF_W],
    )
}

pub(super) fn inflate(b: Aabb, x: f64, y: f64, z: f64) -> Aabb {
    (
        [b.0[0] - x, b.0[1] - y, b.0[2] - z],
        [b.1[0] + x, b.1[1] + y, b.1[2] + z],
    )
}

/// `AABB.intersects` (strict).
pub(super) fn intersects(a: Aabb, b: Aabb) -> bool {
    a.0[0] < b.1[0]
        && a.1[0] > b.0[0]
        && a.0[1] < b.1[1]
        && a.1[1] > b.0[1]
        && a.0[2] < b.1[2]
        && a.1[2] > b.0[2]
}

/// `AABB.distanceToSqr(AABB)`.
pub(super) fn box_dist_sq(a: Aabb, b: Aabb) -> f64 {
    let d = |i: usize| (a.0[i] - b.1[i]).max(b.0[i] - a.1[i]).max(0.0);
    let (x, y, z) = (d(0), d(1), d(2));
    x * x + y * y + z * z
}

/// `ProjectileUtil.computeMargin` for the projectile's `tick_count`-th tick.
pub(super) fn margin(tick_count: u32) -> f64 {
    f64::from(0.0f32.max(0.3f32.min((tick_count as f32 - 2.0) / 20.0)))
}

/// Entry through the box's -x face of the segment `from -> to`, as
/// `AABB.clip` reports it for a segment that starts on the -x side. Panics
/// (test design) when the crossing lies within 1e-6 of a y/z edge, where
/// another face could win.
pub(super) fn clip_min_x(b: Aabb, from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]> {
    if !(from[0] < b.0[0] && to[0] > b.0[0]) {
        return None;
    }
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let s = (b.0[0] - from[0]) / d[0];
    let p = [from[0] + s * d[0], from[1] + s * d[1], from[2] + s * d[2]];
    for i in [1, 2] {
        let inside = p[i] > b.0[i] && p[i] < b.1[i];
        let near = (p[i] - b.0[i]).abs() < 1e-6 || (p[i] - b.1[i]).abs() < 1e-6;
        assert!(
            !near,
            "test design: projectile crosses the target face at an edge ({p:?} vs {b:?})"
        );
        if !inside {
            return None;
        }
    }
    Some(p)
}

/// `Projectile.shootFromRotation` direction (float trigonometry), then
/// `getMovementToShoot` with per-axis spread `n` (already scaled by the
/// uncertainty) and power `pow`. The shooter's known movement is zero.
pub(super) fn shoot_vec(x_rot: f32, y_rot: f32, y_offset: f32, pow: f32, n: [f64; 3]) -> [f64; 3] {
    let r = 0.017453292f32;
    let xd = -mth_sin(f64::from(y_rot * r)) * mth_cos(f64::from(x_rot * r));
    let yd = -mth_sin(f64::from((x_rot + y_offset) * r));
    let zd = mth_cos(f64::from(y_rot * r)) * mth_cos(f64::from(x_rot * r));
    let u = normalize([f64::from(xd), f64::from(yd), f64::from(zd)]);
    let p = f64::from(pow);
    [(u[0] + n[0]) * p, (u[1] + n[1]) * p, (u[2] + n[2]) * p]
}

/// A grid of `k` points per axis over the open spread cube `(-a, a)^3`
/// (the end points are pulled in by 1e-12).
pub(super) fn spread_grid(a: f64, k: usize) -> Vec<[f64; 3]> {
    let lim = a - 1e-12;
    let pts: Vec<f64> = (0..k)
        .map(|i| -lim + 2.0 * lim * i as f64 / (k - 1) as f64)
        .collect();
    let mut out = Vec::with_capacity(k * k * k);
    for &x in &pts {
        for &y in &pts {
            for &z in &pts {
                out.push([x, y, z]);
            }
        }
    }
    out
}

/// Player eye position for feet at `feet`.
pub(super) fn eye_of(feet: [f64; 3]) -> [f64; 3] {
    [feet[0], feet[1] + EYE, feet[2]]
}

// ---------------------------------------------------------------- trident

/// Outcome of one ported trident throw from `A_POS` (yaw -90, pitch 0,
/// power 2.5, uncertainty 1) at a player standing at `target`.
#[derive(Debug, Clone, Copy)]
pub(super) struct TridentRun {
    /// Trident tick (1-based) that hits the target.
    pub hit_tick: u32,
    /// The trident's position after the hit (the clip point).
    pub hit_pos: [f64; 3],
    /// Position of the TRIDENT_RETURN sound (Loyalty > 0).
    pub return_sound: Option<[f64; 3]>,
    /// Server tick (1-based, = trident tick) of the owner's pickup.
    pub pickup_tick: Option<u32>,
}

/// Ports one trident throw with spread `n` (per axis, unscaled by power)
/// and Loyalty `loyalty`, for at most `max_ticks` ticks.
pub(super) fn trident_run(
    n: [f64; 3],
    target: [f64; 3],
    loyalty: i32,
    max_ticks: u32,
) -> TridentRun {
    trident_run_path(n, target, loyalty, max_ticks, &|_| A_POS, None)
}

/// `trident_run` with the owner's feet at `owner_at(k)` during trident
/// tick `k` (the throw always starts from `A_POS`; a position packet the
/// owner sends before server tick `k` is applied before that tick's level
/// phase, `ServerGamePacketListenerImpl.handlePlayerPositionChange` →
/// `absSnapTo`). The return steers to that tick's eye
/// (`currentOwner.getEyePosition()`) and the pickup area is that tick's
/// box (`Player.aiStep` runs after the level phase of the same tick).
/// `trace`, when given, receives the trident's position after every tick.
pub(super) fn trident_run_path(
    n: [f64; 3],
    target: [f64; 3],
    loyalty: i32,
    max_ticks: u32,
    owner_at: &dyn Fn(u32) -> [f64; 3],
    mut trace: Option<&mut Vec<[f64; 3]>>,
) -> TridentRun {
    let owner = A_POS;
    let mut pos = [owner[0], owner[1] + EYE - BELOW_EYE, owner[2]];
    let mut v = shoot_vec(0.0, YAW_POS_X, 0.0, 2.5, n);
    let target_box = player_box(target);
    let mut run = TridentRun {
        hit_tick: 0,
        hit_pos: [0.0; 3],
        return_sound: None,
        pickup_tick: None,
    };
    let mut dealt = false;
    for k in 1..=max_ticks {
        let eye = eye_of(owner_at(k));
        let pickup_area = inflate(player_box(owner_at(k)), 1.0, 0.5, 1.0);
        if dealt && loyalty > 0 {
            // ThrownTrident.tick: return towards the owner's eye.
            let vec = [eye[0] - pos[0], eye[1] - pos[1], eye[2] - pos[2]];
            let l = f64::from(loyalty);
            pos[1] += vec[1] * 0.015 * l;
            let acc = 0.05 * l;
            let nv = normalize(vec);
            v = [
                v[0] * 0.95 + nv[0] * acc,
                v[1] * 0.95 + nv[1] * acc,
                v[2] * 0.95 + nv[2] * acc,
            ];
            if run.return_sound.is_none() {
                run.return_sound = Some(pos);
            }
            // AbstractArrow.tick without physics.
            let movement = v;
            pos = [
                pos[0] + movement[0],
                pos[1] + movement[1],
                pos[2] + movement[2],
            ];
            v = [v[0] * INERTIA, v[1] * INERTIA, v[2] * INERTIA];
            if let Some(t) = trace.as_deref_mut() {
                t.push(pos);
            }
            let tbox = (
                [pos[0] - 0.25, pos[1], pos[2] - 0.25],
                [pos[0] + 0.25, pos[1] + 0.5, pos[2] + 0.25],
            );
            // Decision robustness: no face of the trident box may lie
            // within 1e-6 of the opposite face of the pickup area.
            for i in 0..3 {
                assert!(
                    (tbox.0[i] - pickup_area.1[i]).abs() > 1e-6
                        && (tbox.1[i] - pickup_area.0[i]).abs() > 1e-6,
                    "test design: trident pickup on an edge (axis {i}) at tick {k}"
                );
            }
            if intersects(tbox, pickup_area) {
                run.pickup_tick = Some(k);
                return run;
            }
        } else if !dealt {
            let movement = v;
            let to = [
                pos[0] + movement[0],
                pos[1] + movement[1],
                pos[2] + movement[2],
            ];
            assert!(
                to[1] > 64.5,
                "test design: trident reaches the ground before the target"
            );
            let m = margin(k);
            match clip_min_x(inflate(target_box, m, m, m), pos, to) {
                Some(p) => {
                    pos = p;
                    dealt = true;
                    run.hit_tick = k;
                    run.hit_pos = p;
                    v = [
                        v[0] * (-0.02 * 0.5),
                        v[1] * (-0.2 * 0.5),
                        v[2] * (-0.02 * 0.5),
                    ];
                }
                None => pos = to,
            }
            if let Some(t) = trace.as_deref_mut() {
                t.push(pos);
            }
            v = [v[0] * INERTIA, v[1] * INERTIA - 0.05, v[2] * INERTIA];
        } else {
            // Loyalty 0 after the hit: not modelled (no return).
            return run;
        }
    }
    run
}

/// The trident outcome every spread sample agrees on: hit tick, pickup
/// tick, and the bounds of the hit position and return-sound position.
#[derive(Debug, Clone, Copy)]
pub(super) struct TridentBounds {
    pub hit_tick: u32,
    pub pickup_tick: Option<u32>,
    pub hit_lo: [f64; 3],
    pub hit_hi: [f64; 3],
    pub sound_lo: [f64; 3],
    pub sound_hi: [f64; 3],
}

pub(super) fn trident_bounds(target: [f64; 3], loyalty: i32) -> TridentBounds {
    trident_bounds_path(target, loyalty, &|_| A_POS)
}

/// `trident_bounds` for an owner following `owner_at` (see
/// `trident_run_path`).
pub(super) fn trident_bounds_path(
    target: [f64; 3],
    loyalty: i32,
    owner_at: &dyn Fn(u32) -> [f64; 3],
) -> TridentBounds {
    let mut out: Option<TridentBounds> = None;
    for n in spread_grid(SPREAD, 9) {
        let r = trident_run_path(n, target, loyalty, 120, owner_at, None);
        assert!(r.hit_tick > 0, "test design: trident never hits {target:?}");
        let s = r.return_sound.unwrap_or([0.0; 3]);
        match &mut out {
            None => {
                out = Some(TridentBounds {
                    hit_tick: r.hit_tick,
                    pickup_tick: r.pickup_tick,
                    hit_lo: r.hit_pos,
                    hit_hi: r.hit_pos,
                    sound_lo: s,
                    sound_hi: s,
                })
            }
            Some(b) => {
                assert_eq!(
                    (b.hit_tick, b.pickup_tick),
                    (r.hit_tick, r.pickup_tick),
                    "test design: trident timing depends on the spread ({n:?})"
                );
                for i in 0..3 {
                    b.hit_lo[i] = b.hit_lo[i].min(r.hit_pos[i]);
                    b.hit_hi[i] = b.hit_hi[i].max(r.hit_pos[i]);
                    b.sound_lo[i] = b.sound_lo[i].min(s[i]);
                    b.sound_hi[i] = b.sound_hi[i].max(s[i]);
                }
            }
        }
    }
    out.unwrap()
}

// ---------------------------------------------------------------- potions

/// Where a thrown potion from `A_POS` (yaw -90, pitch 20, so
/// `xRot + yOffset = 0`: a level throw) hits a player at `target`.
#[derive(Debug, Clone, Copy)]
pub(super) struct PotionHit {
    pub tick: u32,
    pub hit: [f64; 3],
    pub margin: f64,
}

pub(super) fn potion_hit(n: [f64; 3], target: [f64; 3]) -> PotionHit {
    let mut pos = [A_POS[0], A_POS[1] + EYE - BELOW_EYE, A_POS[2]];
    let mut v = shoot_vec(20.0, YAW_POS_X, -20.0, 0.5, n);
    let target_box = player_box(target);
    for k in 1..=40u32 {
        v[1] -= 0.05;
        v = [v[0] * INERTIA, v[1] * INERTIA, v[2] * INERTIA];
        let to = [pos[0] + v[0], pos[1] + v[1], pos[2] + v[2]];
        assert!(
            to[1] > 64.3,
            "test design: potion reaches the ground before the target"
        );
        let m = margin(k);
        if let Some(p) = clip_min_x(inflate(target_box, m, m, m), pos, to) {
            return PotionHit {
                tick: k,
                hit: p,
                margin: m,
            };
        }
        pos = to;
    }
    panic!("test design: potion never hits {target:?}");
}

/// `ThrownSplashPotion.onHitAsPotion` scale for a player at `feet`, or
/// `None` when the player is outside the `inflate(4, 2, 4)` query box or
/// at `distSqr >= 16`.
pub(super) fn splash_scale(h: PotionHit, feet: [f64; 3]) -> Option<f64> {
    let potion = (
        [h.hit[0] - 0.125, h.hit[1], h.hit[2] - 0.125],
        [h.hit[0] + 0.125, h.hit[1] + 0.25, h.hit[2] + 0.125],
    );
    let query = inflate(potion, 4.0, 2.0, 4.0);
    let body = player_box(feet);
    // Level.getEntitiesOfClass: AABB.intersects with the entity box.
    let qa = (query.1[0] - body.0[0])
        .abs()
        .min((body.1[0] - query.0[0]).abs());
    assert!(qa > 1e-6, "test design: player on the splash query edge");
    if !intersects(query, body) {
        return None;
    }
    let d = box_dist_sq(potion, inflate(body, h.margin, h.margin, h.margin));
    assert!(
        (d - 16.0).abs() > 1e-6,
        "test design: player on the splash distance edge"
    );
    if d < 16.0 {
        Some(1.0 - d.sqrt() / 4.0)
    } else {
        None
    }
}

/// Splash outcome for a player at `feet` holding for every spread sample:
/// `(poison duration or 0 when not applied, harming damage)` for a
/// 900-tick poison and an amplifier-0 harming potion.
pub(super) fn splash_outcome(target: [f64; 3], feet: [f64; 3]) -> (i32, i32) {
    let mut out: Option<(u32, i32, i32)> = None;
    for n in spread_grid(SPREAD, 9) {
        let h = potion_hit(n, target);
        let (poison, harm) = match splash_scale(h, feet) {
            None => (0, 0),
            Some(s) => {
                // `(int)(scale * dx * durationScale + 0.5)`, durationScale 1.0F.
                let raw = s * 900.0 * 1.0 + 0.5;
                assert!(
                    (raw - raw.floor()).min(raw.ceil() - raw) > 1e-6,
                    "test design: poison duration on an integer edge"
                );
                let d = raw as i32;
                let raw_h = s * 6.0 + 0.5;
                assert!(
                    (raw_h - raw_h.floor()).min(raw_h.ceil() - raw_h) > 1e-6,
                    "test design: harming amount on an integer edge"
                );
                // `endsWithin(20)` drops short effects.
                (if d <= 20 { 0 } else { d }, raw_h as i32)
            }
        };
        match out {
            None => out = Some((h.tick, poison, harm)),
            Some(o) => assert_eq!(
                o,
                (h.tick, poison, harm),
                "test design: splash outcome at {feet:?} depends on the spread ({n:?})"
            ),
        }
    }
    let o = out.unwrap();
    (o.1, o.2)
}

// ---------------------------------------------------------------- punch

/// `LivingEntity.computeModifiedFriction(friction, 1.0F)`.
fn modified_friction(f: f32) -> f32 {
    (1.0f32 - (1.0f32 - f) * 1.0f32).clamp(0.0, 1.0)
}

/// Horizontal speed and vertical motion a grounded resting player has after
/// an arrow hit with Punch `level` and one server travel step:
/// `LivingEntity.hurtServer` → `knockback(0.4000000059604645, -v.x, -v.z)`
/// on the resting motion `(0, -0.08 * 0.98F, 0)`; `AbstractArrow.doKnockback`
/// → `push(u * 0.6 * level, 0.1, ...)`; `LivingEntity.travelInAir`
/// (grass friction 0.6F times air drag 0.91F horizontally, gravity 0.08
/// then `0.98F` vertically). The direction `u` of the arrow's horizontal
/// motion depends on the spread, the magnitude does not.
pub(super) fn punch_motion(level: i32) -> (f64, f64) {
    let rest_y = -0.08 * f64::from(0.98f32);
    let kb = 0.4000000059604645;
    let y1 = (0.4f64).min(rest_y / 2.0 + kb);
    let horizontal = kb
        + if level > 0 {
            f64::from(level as f32) * 0.6
        } else {
            0.0
        };
    let y2 = y1 + if level > 0 { 0.1 } else { 0.0 };
    let friction = f64::from(modified_friction(0.6) * modified_friction(0.91));
    let vertical = f64::from(modified_friction(0.98));
    (horizontal * friction, (y2 - 0.08) * vertical)
}

/// `punch_motion` for a victim that is airborne when the arrow hits: it
/// was teleported (`/tp` absolute: `TeleportTransition` delta `Vec3.ZERO`,
/// no DELTA relatives, so `teleportSetPosition` zeroes the motion; the
/// accepted teleport calls `handlePlayerPositionChange(..., false, false)`:
/// not on ground) and has run exactly one server travel step since
/// (`travelInAir` off the ground: block friction 1.0F, so motion y
/// `(0 - 0.08) * 0.98F`, `move` leaves `onGround` false;
/// `ServerGamePacketListenerImpl.tickPlayer` then restores the position
/// with `absSnapTo(firstGood...)`, so the victim stays where it was
/// teleported while its motion accumulates). The hit then
/// keeps the vertical motion (`LivingEntity.knockback`: `onGround() ? ... :
/// deltaMovement.y`), Punch adds 0.1, and the victim's next travel step is
/// airborne too: horizontal drag 0.91F only, vertical `(y - 0.08) * 0.98F`.
pub(super) fn punch_motion_airborne(level: i32) -> (f64, f64) {
    let vertical = f64::from(modified_friction(0.98));
    let fall = (0.0 - 0.08) * vertical;
    let kb = 0.4000000059604645;
    let horizontal = kb
        + if level > 0 {
            f64::from(level as f32) * 0.6
        } else {
            0.0
        };
    let y = fall + if level > 0 { 0.1 } else { 0.0 };
    let friction = f64::from(1.0f32 * modified_friction(0.91));
    (horizontal * friction, (y - 0.08) * vertical)
}

// ---------------------------------------------------------------- helpers

/// `TakeItem` packets for `item`: (collector, amount).
pub(super) fn takes(events: &[Event], item: i32) -> Vec<(i32, i32)> {
    events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::TakeItem {
                item: i,
                collector,
                amount,
            } if i == item => Some((collector, amount)),
            _ => None,
        })
        .collect()
}

/// AddEntity packets of `kind`: (id, position).
pub(super) fn added_at(events: &[Event], kind: &str) -> Vec<(i32, [f64; 3])> {
    let want = vanilla::entity_type(kind);
    events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, pos, .. } if kind == want => Some((id, pos)),
            _ => None,
        })
        .collect()
}

/// Joins an extra player `name` at `pos` facing `yaw` with exactly `items`
/// (food 17 on SmolMC; natural regeneration is off on stock).
pub(super) async fn extra(
    b: &Backend,
    name: &str,
    pos: [f64; 3],
    yaw: f32,
    items: &[(usize, &str, i32)],
) -> Client {
    let c = b.join(name).await;
    b.move_player(&c, name, pos, Some((yaw, 0.0))).await;
    c.send_all(vec![
        out::move_pos_rot(pos, yaw, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
    super::pvp_support::equip(b, &c, name, items).await;
    if let Backend::SmolMc(s) = b {
        s.fixture_vitals(&c, 20.0, 17, 0.0, 0.0).await;
    }
    b.tick_bulk(2).await;
    assert_health(&c, 20.0, &format!("PRECONDITION: healthy {name}"));
    c
}

/// Sets a player's game mode (`/gamemode` on stock, the fixture on SmolMC).
pub(super) async fn game_mode(b: &Backend, c: &Client, name: &str, mode: &str, id: u8) {
    match b {
        Backend::Stock(s) => {
            s.run(
                &format!("gamemode {mode} {name}"),
                &format!("Set {name}'s game mode to"),
            )
            .await;
        }
        Backend::SmolMc(s) => s.fixture_game_mode(c, id).await,
    }
    b.tick_bulk(2).await;
}

/// `/weather <kind>` (operator), then `wait` ticks so the rain/thunder
/// levels ramp (`ServerLevel.advanceWeatherCycle`: 0.01 per tick each).
pub(super) async fn weather(b: &Backend, operator: &Client, kind: &str, wait: u64) {
    op_command(
        b,
        operator,
        &format!("weather {kind}"),
        "weather",
        &format!("commands.weather.set.{kind}"),
    )
    .await;
    b.tick_bulk(wait).await;
}

/// Exact driver: drives `n` ticks one at a time and returns, for each, the
/// events `c` received during it (index 0 = first driven tick).
pub(super) async fn per_tick(b: &Backend, c: &Client, n: u64) -> Vec<Vec<Event>> {
    let mut out = Vec::new();
    for _ in 0..n {
        let m = c.mark();
        ticks_exact(b, 1).await;
        settle_exact(b).await;
        out.push(c.events_since(m));
    }
    out
}

#[cfg(test)]
mod port_checks {
    use super::*;

    /// Anchors for the ports above, hand-derived from the cited source.
    #[test]
    fn edge_proj2_port_anchors() {
        // Level potion throw at a player 2 blocks away: 4th tick, margin 0.1F.
        let h = potion_hit([0.0; 3], B_POS);
        assert_eq!(h.tick, 4);
        assert_eq!(h.margin, f64::from(0.1f32));
        // Margin cancels in the x gap behind the target: 1.875 -> scale 0.53125.
        let s = splash_scale(h, [4.5, 64.0, 0.5]).unwrap();
        assert!((s - 0.53125).abs() < 1e-7, "{s}");
        // Airborne Punch: drag 0.91F only, vertical motion kept.
        let (ah, av) = punch_motion_airborne(0);
        assert!(
            (ah - 0.4000000059604645 * f64::from(0.91f32)).abs() < 1e-12,
            "{ah}"
        );
        assert!(
            (av - (-0.08 * f64::from(0.98f32) - 0.08) * f64::from(0.98f32)).abs() < 1e-12,
            "{av}"
        );
        // A static owner path reproduces trident_run exactly.
        let n = [0.003, -0.002, 0.001];
        let (p, q) = (
            trident_run(n, [6.5, 64.0, 0.5], 2, 120),
            trident_run_path(n, [6.5, 64.0, 0.5], 2, 120, &|_| A_POS, None),
        );
        assert_eq!(
            (p.hit_tick, p.pickup_tick, p.hit_pos),
            (q.hit_tick, q.pickup_tick, q.hit_pos)
        );
        // Punch: friction 0.6F * 0.91F.
        let (hz, _) = punch_motion(0);
        assert!(
            (hz - 0.4000000059604645 * f64::from(0.6f32 * 0.91f32)).abs() < 1e-7,
            "{hz}"
        );
        // Trident at 6.5 hits on its 3rd tick.
        assert_eq!(trident_run([0.0; 3], [6.5, 64.0, 0.5], 1, 120).hit_tick, 3);
    }
}
