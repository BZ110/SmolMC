//! Shared physics ports, decoders and constants for the `edge_ride2_*`
//! modules (the queued V-family rows of the vehicles/riding scout report).
//! Status: AWAITING INDEPENDENT VALIDATION.
//!
//! Nothing here computes an expected value from SmolMC. Every port below is a
//! line-by-line transcription of vanilla 26.3 (paths relative to
//! `unz/net/minecraft/`) using the same float/double operations in the same
//! order:
//!
//! - `world/entity/vehicle/boat/AbstractBoat.java` `floatBoat` IN_WATER /
//!   ON_LAND branches + `checkInWater`: the IN_WATER branch scales x/z by
//!   `0.9F` (widened) and applies the buoyancy term
//!   `(vy - 0.04 + buoyancy·(0.04/0.65))·0.75` with
//!   `buoyancy = (waterLevel - y)/0.5625`; the water level of the existing
//!   `edge_ride` pool (top water block y 63, air above) is the float chain
//!   `(float)63 + 8.0F/9.0F` (`FlowingFluid.getOwnHeight` = amount/9 with the
//!   water-source amount 8 — `WaterFluid.Source.getAmount`). The ON_LAND
//!   branch scales x/z by the ground friction (grass default `0.6F` —
//!   `BlockBehaviour.Properties` default) and the ground collision zeroes the
//!   vertical motion every tick (`Entity.restituteMovementAfterCollisions`
//!   with zero bounciness).
//! - `world/entity/vehicle/minecart/OldMinecartBehavior.java` `moveAlongTrack`
//!   on an ASCENDING_EAST staircase: the `slideSpeed` term (0.0078125, ×0.2 in
//!   water — V27), the per-tick renormalisation/projection (identity for a
//!   pure-x motion on the line), the `clamp(xx·v, ±maxSpeed)` move (xx 1.0
//!   empty, maxSpeed 0.4 dry / 0.2 water — `getMaxSpeed`),
//!   `applyNaturalSlowdown` (×0.96 empty, plus the water ×0.949999988079071 —
//!   `AbstractMinecart.applyNaturalSlowdown`), the y-snap plus speed coupling
//!   (`speed = (oldY - newY)·0.05`, lines 236-250) and the block-change
//!   redirect (identity for a pure-x motion). The wet variant models the
//!   `wasTouchingWater` one-tick lag (`Entity.updateFluidInteraction` runs
//!   after `behavior.tick` in `AbstractMinecart.tick`).
//! - `OldMinecartBehavior.moveAlongTrack` powerTrack boost (V17): the
//!   `speedLength > 0.01` branch adds `unit·0.06`; the stationary branch kicks
//!   `±0.02` from the redstone conductor on `pos.west()`/`pos.east()`
//!   (`isRedstoneConductor`).
//! - `AbstractMinecart.comeOffTrack` + `Entity.applyGravity` (V18): gravity
//!   0.04 (`AbstractMinecart.getDefaultGravity`), air drag ×0.95
//!   (`getAirDrag`) applied after the move while `!onGround`, and the landing
//!   collision zeroing the vertical motion (restitution 0 on grass).
//! - `OldMinecartBehavior.pushAndPickupEntities` + `Entity.push(Entity)`
//!   (V19) and `AbstractMinecart.push` + `pushOtherMinecart` (V20): the push
//!   impulse formulas transcribed verbatim.
//! - `OldMinecartBehavior.tick` rotation block (V21): `setYRot` from the
//!   motion via `atan2`, the ±170° flip rule and the `% 360` wrap.
//!
//! The wire decoders follow the vanilla codecs:
//! - `network/protocol/game/ClientboundMoveVehiclePacket.java` =
//!   `core/PositionAndRotation.java` STREAM_CODEC = Vec3 (three doubles) +
//!   yRot float + xRot float.
//! - `util/Mth.java` `unpackDegrees(byte)` = `(float)(rot * 360) / 256.0F`.

use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

/// `AbstractBoat.getBbHeight` — the boat hull is `sized(1.375F, 0.5625F)`
/// (`world/entity/EntityTypes.java` boat factories).
pub(super) const BOAT_BB_HEIGHT: f64 = 0.5625;

/// `world/entity/vehicle/boat/AbstractBoat.java` `getStatus` →
/// `checkInWater`: `waterLevel` is the float chain `(float) y + getHeight`
/// over the boat's bottom band; for the `edge_ride` pool (water `level=0` at
/// y 62-63, air above) the top scanned block is y 63 and the height of a
/// source with air above is `getOwnHeight` = amount/9 = 8/9
/// (`world/level/material/FlowingFluid.java` `getHeight`/`getOwnHeight`,
/// `WaterFluid.Source.getAmount` = 8).
pub(super) fn pool_water_level(top_water_y: f64) -> f64 {
    (top_water_y as f32 + 8.0f32 / 9.0f32) as f64
}

/// `AbstractBoat.floatBoat` IN_WATER branch (lines 613-639): per tick
/// `vx *= 0.9F`, `vy += -0.04`, then the buoyancy term
/// `vy = (vy + buoyancy·(0.04/0.65))·0.75` with
/// `buoyancy = (waterLevel - y)/0.5625` evaluated at the TICK-START position
/// (`getStatus` runs before `floatBoat`, `move` after it). Returns the
/// position (`[x, y, z]`, z constant) and the motion after each tick
/// (`out[0]` = the spawn state).
pub(super) fn boat_water_float(
    x0: f64,
    y0: f64,
    z0: f64,
    vx0: f64,
    water_level: f64,
    ticks: usize,
) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let inv = 0.9f32 as f64; // `invFriction = 0.9F` widened to double
    let g = 0.04f64; // `getDefaultGravity` = 0.04D
    let mut x = x0;
    let mut y = y0;
    let mut vx = vx0;
    let mut vy = 0.0f64;
    let mut positions = vec![[x0, y0, z0]];
    let mut motions = vec![[vx0, 0.0, 0.0]];
    for _ in 0..ticks {
        let buoyancy = (water_level - y) / BOAT_BB_HEIGHT;
        vx *= inv;
        vy += -g;
        if buoyancy > 0.0 {
            vy = (vy + buoyancy * (g / 0.65)) * 0.75;
        }
        x += vx;
        y += vy;
        positions.push([x, y, z0]);
        motions.push([vx, vy, 0.0]);
    }
    (positions, motions)
}

/// `AbstractBoat.floatBoat` ON_LAND branch (lines 624-629) on uniform grass:
/// `invFriction = landFriction` = `getGroundFriction()` = the grass friction
/// `0.6F` widened (`BlockBehaviour.Properties` default; `GrassBlock` does not
/// override `getFriction`). The vertical motion (`vy += -0.04`) is zeroed by
/// the ground collision every tick (`Entity.restituteMovementAfterCollisions`
/// with zero bounciness), so y stays pinned and only the x path is ported.
/// Returns the x position and the x motion after each tick.
pub(super) fn boat_land_coast(x0: f64, vx0: f64, ticks: usize) -> (Vec<f64>, Vec<f64>) {
    let inv = 0.6f32 as f64;
    let mut x = x0;
    let mut vx = vx0;
    let mut xs = vec![x0];
    let mut vxs = vec![vx0];
    for _ in 0..ticks {
        vx *= inv;
        x += vx;
        xs.push(x);
        vxs.push(vx);
    }
    (xs, vxs)
}

/// `OldMinecartBehavior.moveAlongTrack` on an ASCENDING_EAST staircase, a
/// riderless cart sliding from rest. `(x0, y0)` is the SUMMON point on the
/// 45° rail-surface line (the scenarios pass `X0 + 0.5`, `Y0 + 0.5625` —
/// the surface at the start column), so the surface law across the whole
/// line is `y = y0 + (x - x0)` with NO extra slab offset: the summon y
/// already IS the surface (`Y0 + 0.5625 = Y0 + 0.0625 + 0.5`;
/// `OldMinecartBehavior.getPos`: each column's `yt` resolves through the
/// rail-below shift to the same linear surface — observed stock: the Add
/// report and every Move delta ride `y0 + (x - x0)` exactly). The y-snap
/// coupling `speed = (oldY - newY)·0.05` reduces to the transcribed form.
/// Per tick:
/// the `slideSpeed` term (`ASCENDING_EAST` adds `-slideSpeed` to x), the
/// renormalisation/projection (identity for a pure-x motion with `|v| < 2`),
/// the `clamp(xx·v, ±maxSpeed)` move with xx = 1.0 (riderless) and maxSpeed
/// 0.4 dry / 0.2 water (`getMaxSpeed`), `applyNaturalSlowdown` ×0.96 (plus
/// ×0.949999988079071 in water — `AbstractMinecart.applyNaturalSlowdown`),
/// the speed coupling, and the block-change redirect (identity for a pure-x
/// motion). `wet` models V27: tick 1 uses the DRY values because
/// `wasTouchingWater` only flips after the first `updateFluidInteraction`
/// (`AbstractMinecart.tick` runs `behavior.tick` BEFORE
/// `updateFluidInteraction`), ticks 2+ use `slideSpeed ×0.2`, maxSpeed 0.2
/// and the extra water slowdown. `current_x` is the per-tick water-current
/// impulse added AFTER the coupling (V27, waterlogged rails): the cart's
/// fluid box (bbox deflated 0.001 — `Entity.getFluidInteractionBox`
/// 4518-4528) intersects the waterlogged water inside the rail cell, whose
/// `getFlow` resolves WEST along the ramp (`FlowingFluid.getFlow` 59-115:
/// the west neighbour is empty and the block below it — the next ramp rail
/// south-west — holds water at height 8/9, so `distance = 8/9 - (8/9 -
/// 0.8888889) = 0.8888889` on stepX -1), and `CurrentAccumulator.applyTo`
/// (254-275) normalises it to `0.014·unit` (`Entity.updateFluidInteraction`
/// 1785-1788 `applyCurrentTo(WATER, this, 0.014D)`; the min-0.003 boost is
/// inert: `|old.x| ≥ 0.003`). Dry scenarios pass 0.0. Returns the x, y and
/// motion after each tick (`out[0]` = the spawn state; y = the rail
/// surface).
pub(super) fn slope_slide(
    x0: f64,
    y0: f64,
    v0: f64,
    ticks: usize,
    wet: bool,
    current_x: f64,
) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut xs = vec![x0];
    let mut ys = vec![y0];
    let mut vs = vec![v0];
    let mut x = x0;
    let mut vx = v0;
    for k in 1..=ticks {
        // `wasTouchingWater` lags one tick behind the fluid state.
        let wet_now = wet && k > 1;
        let slide = if wet_now { 0.0078125 * 0.2 } else { 0.0078125 };
        let max_speed = if wet_now { 0.2 } else { 0.4 };
        // ASCENDING_EAST: `movement.add(-slideSpeed, 0.0D, 0.0D)`.
        vx -= slide;
        // Renormalisation (`pow = min(2.0, |v|)` along the flipped axis) and
        // the rail-line projection are both the identity for a pure-x motion.
        let old_x = x;
        x += vx.clamp(-max_speed, max_speed);
        // `applyNaturalSlowdown`: multiply(0.96, 0.0, 0.96) + water scale.
        vx *= 0.96;
        if wet_now {
            vx *= 0.949999988079071;
        }
        // y-snap + speed coupling (lines 236-250): the surface law makes
        // `oldY - newY = old_x - x`, and the snapped y is the surface — the
        // 45° line through the SUMMON point (`y0`): the summon y already is
        // the surface (`Y0 + 0.5625 = Y0 + 0.0625 + 0.5`), so the law is
        // `y = y0 + (x - x0)` with NO extra slab offset (an earlier draft
        // added 0.0625 on top and sat a full slab above the observed line —
        // observed stock: the Add report and every Move delta ride
        // `y0 + (x - x0)` exactly, dy = dx on the 45° ramp).
        let old_y = y0 + (old_x - x0);
        let new_y = y0 + (x - x0);
        let speed = (old_y - new_y) * 0.05;
        let speed_length = vx.abs();
        if speed_length > 0.0 {
            vx *= (speed_length + speed) / speed_length;
        }
        // The water current lands after the behavior's coupling (the
        // `updateFluidInteraction` runs after `behavior.tick` in
        // `AbstractMinecart.tick` 271-272) and BEFORE the next tick's
        // behavior reads the motion.
        vx += current_x;
        xs.push(x);
        ys.push(new_y);
        vs.push(vx);
    }
    (xs, ys, vs)
}

/// `OldMinecartBehavior.moveAlongTrack` powerTrack block (lines 261-293) on
/// a flat powered east-west rail, a riderless cart starting at rest: the move
/// uses the tick-start motion clamped to ±0.4, `applyNaturalSlowdown` scales
/// by 0.96, then the boost adds `unit·0.06` while the horizontal speed is
/// > 0.01; from standstill the redstone conductor on `pos.west()` kicks
/// `dx = +0.02` east (or `pos.east()` kicks `dx = -0.02` west). Returns the x
/// position and the motion after each tick (`xs[1] == x0`: the first tick is
/// motionless, the kick lands in the motion).
pub(super) fn powered_run(x0: f64, kick: f64, ticks: usize) -> (Vec<f64>, Vec<f64>) {
    let mut xs = vec![x0];
    let mut vs = vec![0.0];
    let mut x = x0;
    let mut v = 0.0f64;
    for _ in 0..ticks {
        // moveAlongTrack: move first (xx 1.0 riderless, land max speed 0.4),
        // then the slowdown, then the powerTrack boost.
        x += v.clamp(-0.4, 0.4);
        v *= 0.96;
        let speed_length = v.abs();
        if speed_length > 0.01 {
            v += 0.06 * if v > 0.0 { 1.0 } else { -1.0 };
        } else {
            v = kick;
        }
        xs.push(x);
        vs.push(v);
    }
    (xs, vs)
}

/// `AbstractMinecart.comeOffTrack` (lines 360-374) + `Entity.applyGravity`
/// for a riderless minecart falling through the air (no rails below): per
/// tick gravity adds `-0.04` (`AbstractMinecart.getDefaultGravity`), the move
/// applies the full motion, and while `!onGround` the air drag scales the
/// motion by 0.95 (`getAirDrag`). The landing tick clips y to the ground and
/// zeroes the vertical motion (`Entity.restituteMovementAfterCollisions` with
/// zero bounciness on grass); resting ticks keep y pinned with vy = 0.
/// Returns the y and the vertical motion after each tick and the first
/// landing tick (`None` when it never lands within `ticks`).
pub(super) fn off_track_fall(
    y0: f64,
    ground: f64,
    ticks: usize,
) -> (Vec<f64>, Vec<f64>, Option<usize>) {
    let mut ys = vec![y0];
    let mut vs = vec![0.0];
    let mut y = y0;
    let mut vy = 0.0f64;
    let mut landing = None;
    for k in 1..=ticks {
        // Entity.applyGravity (run at the top of the behavior tick).
        let w = vy - 0.04;
        let y_next = y + w;
        if y_next <= ground {
            // Entity.move collide: y clipped, verticalCollisionBelow with
            // zero restitution zeroes the vertical motion; onGround stops
            // the air drag for this tick.
            y = ground;
            vy = 0.0;
            if landing.is_none() {
                landing = Some(k);
            }
        } else {
            y = y_next;
            // comeOffTrack: `!onGround()` -> scale(airDrag = 0.95).
            vy = w * 0.95;
        }
        ys.push(y);
        vs.push(vy);
    }
    (ys, vs, landing)
}

/// Flat-rail coast of a riderless minecart with `Motion` `v0`, where the cart
/// picks up a passenger at the end of tick `contact` (the first tick whose
/// post-move x reaches `cow_x - 1.14`: the cart bbox half-width 0.49 + the
/// 0.2 hitbox inflation + the cow bbox half-width 0.45). Before the contact
/// tick the move uses xx = 1.0 with the 0.96 slowdown (`getSlowdownFactor`,
/// not a vehicle); from the next tick the cart `isVehicle()` so the move uses
/// xx = 0.75 with the 0.997 ridden slowdown. Returns the x positions, the
/// motions and the contact tick (`None` when no contact happens within
/// `ticks`).
pub(super) fn cart_pickup_coast(
    x0: f64,
    v0: f64,
    cow_x: f64,
    ticks: usize,
) -> (Vec<f64>, Vec<f64>, Option<usize>) {
    let mut xs = vec![x0];
    let mut vs = vec![v0];
    let mut x = x0;
    let mut v = v0;
    let mut contact = None;
    for k in 1..=ticks {
        let xx = if contact.is_none() { 1.0 } else { 0.75 };
        let factor = if contact.is_none() { 0.96 } else { 0.997 };
        x += (xx * v).clamp(-0.4, 0.4);
        v *= factor;
        xs.push(x);
        vs.push(v);
        if contact.is_none() && x >= cow_x - 1.14 {
            contact = Some(k);
        }
    }
    (xs, vs, contact)
}

/// Flat-rail coast of a minecart WITH a passenger from the first tick
/// (xx = 0.75, slowdown 0.997 — `OldMinecartBehavior.moveAlongTrack` lines
/// 225/235 and `getSlowdownFactor`). Returns the x positions and the motions.
pub(super) fn ridden_coast(x0: f64, v0: f64, ticks: usize) -> (Vec<f64>, Vec<f64>) {
    let mut xs = vec![x0];
    let mut vs = vec![v0];
    let mut x = x0;
    let mut v = v0;
    for _ in 0..ticks {
        x += (0.75 * v).clamp(-0.4, 0.4);
        v *= 0.997;
        xs.push(x);
        vs.push(v);
    }
    (xs, vs)
}

/// Ridden flat-rail coast that ENDS in an entity-bbox collision stop: the
/// first tick whose unclipped post-move bbox (center + half-width 0.49) would
/// reach `stop_x` (the cart center that puts the east face exactly on the
/// obstacle's west face) clips the center to `stop_x` and zeroes the motion —
/// `Entity.collide` → `collideWithShapes` clip plus `restituteMovementAfterCollisions`
/// (restitution 0 — `Entity.getEntityBounciness` default). After the stop the
/// cart is pinned (`v = 0` on rails: no slide term, `haltTrack` only for
/// unpowered `POWERED_RAIL`). Returns (xs, vs, contact tick).
/// Source: `Entity.java` collide/restitution (1220-1258, 872-905, 936-938),
/// `AbstractMinecart.canCollideWith` → `AbstractBoat.canVehicleCollide`
/// (136-138 + 119-122: vehicles collide with `isPushable` entities —
/// `LivingEntity.isPushable` 3593-3608).
pub(super) fn ridden_coast_stopped(
    x0: f64,
    v0: f64,
    ticks: usize,
    stop_x: f64,
) -> (Vec<f64>, Vec<f64>, Option<usize>) {
    let mut xs = vec![x0];
    let mut vs = vec![v0];
    let mut x = x0;
    let mut v = v0;
    let mut contact = None;
    for k in 1..=ticks {
        if contact.is_none() {
            let step = (0.75 * v).clamp(-0.4, 0.4);
            if x + step >= stop_x {
                x = stop_x;
                v = 0.0;
                contact = Some(k);
            } else {
                x += step;
                v *= 0.997;
            }
        }
        xs.push(x);
        vs.push(v);
    }
    (xs, vs, contact)
}

/// Plain empty-cart flat-rail coast (xx = 1.0, slowdown 0.96) with NO
/// obstacle — the clean reference law for a cart that never touches anything
/// (`OldMinecartBehavior.moveAlongTrack` 124-150 + `applyNaturalSlowdown`).
/// Returns the travel-axis positions and the motions.
pub(super) fn plain_coast(x0: f64, v0: f64, ticks: usize) -> (Vec<f64>, Vec<f64>) {
    let mut xs = vec![x0];
    let mut vs = vec![v0];
    let mut x = x0;
    let mut v = v0;
    for _ in 0..ticks {
        x += (1.0 * v).clamp(-0.4, 0.4);
        v *= 0.96;
        xs.push(x);
        vs.push(v);
    }
    (xs, vs)
}

/// `Entity.push(Entity)` (lines 2013-2044) x impulse delivered to the PUSHED
/// entity when the pusher sits at `offset_x` on the x axis (z offsets are 0
/// in these scenarios): `dd = max(|xa|, |za|)`, gate `dd >=
/// 0.009999999776482582`, `dd = sqrt(dd)`, normalise, `pow = min(1, 1/dd)`,
/// scale by `0.05000000074505806`; the pushed entity (a cow — `isPushable`,
/// not a vehicle) gains `-xa`. Returns the Δv.x applied to the pushed entity.
pub(super) fn entity_push_impulse_x(offset_x: f64) -> f64 {
    let za = 0.0f64;
    let dd = offset_x.abs().max(za.abs());
    if dd < 0.009999999776482582 {
        return 0.0;
    }
    let dd = dd.sqrt();
    let mut xa = offset_x / dd;
    let mut pow = 1.0 / dd;
    if pow > 1.0 {
        pow = 1.0;
    }
    xa *= pow;
    xa *= 0.05000000074505806;
    // `this.push(-xa, 0.0D, -za)` — the cow moves AWAY from the cart.
    -xa
}

/// `AbstractMinecart.push` (lines 504-541) + `pushOtherMinecart` (lines
/// 543-582, the OLD-behavior branch: `xo/zo` = the raw other-cart offset)
/// first-exchange law for two plain carts: the minecart-normalised impulse
/// `xa` (Euclidean normalisation, `pow = min(1, 1/dd)`, factor 0.1 × 0.5)
/// feeds the momentum exchange `xdd = (vA + vB)/2`; B first scales its motion
/// by `(0.2, 1, 0.2)` then adds `(xdd - xa, 0, zdd - za)`, A likewise adds
/// `(xdd + xa, 0, zdd + za)`. `offset_x` = A.x - B.x (negative when A is
/// west of B). Returns the new motions of A and B. The facing gate
/// (`dot >= 0.8`) is the scenario's responsibility (the geometry below).
pub(super) fn minecart_exchange(v_a: f64, v_b: f64, offset_x: f64) -> (f64, f64) {
    let za = 0.0f64;
    let dd = offset_x * offset_x + za * za;
    assert!(
        dd >= 9.999999747378752e-5,
        "test design: the carts must be apart enough to push"
    );
    let dd = dd.sqrt();
    let mut xa = offset_x / dd;
    let mut pow = 1.0 / dd;
    if pow > 1.0 {
        pow = 1.0;
    }
    xa *= pow;
    xa *= 0.10000000149011612;
    xa *= 0.5;
    // pushOtherMinecart, both plain carts (the scenarios are pure-x, so the
    // z terms of the exchange are 0):
    let xdd = (v_a + v_b) / 2.0;
    let new_b = v_b * 0.2 + (xdd - xa);
    let new_a = v_a * 0.2 + (xdd + xa);
    (new_a, new_b)
}

/// `util/Mth.java` `unpackDegrees(byte)`: `(float) (rot * 360) / 256.0F`
/// (the int multiply first, then the float division).
pub(super) fn unpack_degrees(rot: i8) -> f32 {
    ((rot as i32 * 360) as f32) / 256.0f32
}

/// `ClientboundMoveVehiclePacket` (`network/protocol/game/
/// ClientboundMoveVehiclePacket.java`: `PositionAndRotation.STREAM_CODEC` =
/// `core/PositionAndRotation.java` = Vec3 (three doubles) + yRot float +
/// xRot float) decoded from the untyped `Cb::Other` stream, as in
/// `entities/edge_ride_support::set_passengers_events`.
pub(super) fn move_vehicle_corrections(ev: &[Event]) -> Vec<(u64, [f64; 3], f32, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Other { id, .. } if *id == vanilla::play_cb::MOVE_VEHICLE => {
                let mut r = Rd::new(&e.raw);
                let x = r.f64().expect("MoveVehicle x double");
                let y = r.f64().expect("MoveVehicle y double");
                let z = r.f64().expect("MoveVehicle z double");
                let yaw = r.f32().expect("MoveVehicle yRot float");
                let pitch = r.f32().expect("MoveVehicle xRot float");
                r.finish().expect("MoveVehicle trailing bytes");
                Some((e.tick, [x, y, z], yaw, pitch))
            }
            _ => None,
        })
        .collect()
}

/// Every rotation-carrying report for `id`: the `MoveEntity` rot bytes
/// (`Mth.unpackDegrees`) and the absolute `EntityPositionSync` yaw
/// (`Cb::EntityPositionSync { yaw, .. }`).
pub(super) fn rotation_reports(
    ev: &[Event],
    id: i32,
) -> Vec<(u64, f32, super::edge_ride_support::Via)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::MoveEntity {
                id: i,
                rot: Some((y, _)),
                ..
            } if *i == id => Some((
                e.tick,
                unpack_degrees(*y),
                super::edge_ride_support::Via::Move,
            )),
            Cb::EntityPositionSync { id: i, yaw, .. } if *i == id => {
                Some((e.tick, *yaw, super::edge_ride_support::Via::Sync))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn edge_ride2_port_self_check() {
    // Pool water level: the float chain (float)63 + 8/9 widened.
    let water = pool_water_level(63.0);
    assert!(
        (water - 63.88888931274414).abs() < 1e-12,
        "water = {water:?}"
    );
    // Dry slope slide, tick 1 from rest at x0 = 30: the slide term moves
    // -0.0078125, the slowdown ×0.96 and the coupling ×(1 + 0.05/0.96) give
    // -0.007890625; the y follows the surface law through the summon point,
    // y = y0 + (x - x0) (the summon y already includes the 0.0625 slab).
    let (xs, ys, vs) = slope_slide(30.0, 64.0, 0.0, 3, false, 0.0);
    assert!((xs[1] - 29.9921875).abs() < 1e-12, "xs[1] = {}", xs[1]);
    assert!((vs[1] - -0.007890625).abs() < 1e-12, "vs[1] = {}", vs[1]);
    assert!(
        (ys[1] - (64.0 + (xs[1] - 30.0))).abs() < 1e-12,
        "ys[1] = {}",
        ys[1]
    );
    // Wet slope slide WITH the water current (-0.014/tick, applied after the
    // coupling): tick 1 stays dry in the behavior (wasTouchingWater lag) but
    // the current already lands (updateFluidInteraction runs after the
    // behavior on the SAME tick); tick 2 uses slideSpeed ×0.2 = 0.0015625,
    // maxSpeed 0.2 and the extra water slowdown. The numbers mirror the
    // observed stock V27 chain (motions -0.0219/-0.0366/... within the
    // port's dry-coupling offset).
    let (wx, _, wv) = slope_slide(30.0, 64.0, 0.0, 2, true, -0.014);
    assert!(
        (wv[1] - (-0.007890625 - 0.014)).abs() < 1e-12,
        "wet tick 1 = dry behavior + current: {}",
        wv[1]
    );
    let expected_t2 = {
        let mut v: f64 = (-0.007890625 - 0.014) - 0.0078125 * 0.2;
        v *= 0.96;
        v *= 0.949999988079071;
        let speed_length = v.abs();
        let speed = (wx[1] - wx[2]) * 0.05;
        v *= (speed_length + speed) / speed_length;
        v - 0.014
    };
    assert!(
        (wv[2] - expected_t2).abs() < 1e-12,
        "wet tick 2: {} vs {expected_t2}",
        wv[2]
    );
    // Powered run: first tick motionless, kick 0.02, then v_{k+1} = 0.96·v + 0.06.
    let (px, pv) = powered_run(10.5, 0.02, 4);
    assert_eq!(px[1], 10.5, "the first tick is motionless");
    assert!((pv[1] - 0.02).abs() < 1e-15, "pv[1] = {}", pv[1]);
    assert!((pv[2] - 0.0792).abs() < 1e-15, "pv[2] = {}", pv[2]);
    assert!((pv[3] - 0.136032).abs() < 1e-15, "pv[3] = {}", pv[3]);
    assert!((px[2] - 10.52).abs() < 1e-12, "px[2] = {}", px[2]);
    // Off-track fall: tick 1 moves -0.04 with motion -0.038; from y 70 the
    // landing on the y 64 ground is tick 20 with the motion zeroed.
    let (fy, fv, landing) = off_track_fall(70.0, 64.0, 25);
    assert!((fy[1] - 69.96).abs() < 1e-12, "fy[1] = {}", fy[1]);
    assert!((fv[1] - -0.038).abs() < 1e-15, "fv[1] = {}", fv[1]);
    assert_eq!(landing, Some(20), "landing tick");
    assert_eq!(fy[20], 64.0, "y clipped at the ground");
    assert_eq!(fv[20], 0.0, "the landing zeroes the vertical motion");
    assert_eq!(fv[21], 0.0, "resting ticks stay pinned");
    // Boat water float, tick 1 from (4.5, 63.5) with vx 0.3: vx ×0.9F,
    // buoyancy 0.691358... -> vy 0.001908867...
    let (pos, mot) = boat_water_float(4.5, 63.5, 0.5, 0.3, water, 2);
    assert!(
        (mot[1][0] - 0.3 * (0.9f32 as f64)).abs() < 1e-15,
        "mot[1][0] = {}",
        mot[1][0]
    );
    let buoy1 = (water - 63.5) / BOAT_BB_HEIGHT;
    let vy1 = (0.0 - 0.04 + buoy1 * (0.04 / 0.65)) * 0.75;
    assert!((mot[1][1] - vy1).abs() < 1e-15, "vy1 = {}", mot[1][1]);
    assert!(
        (pos[1][1] - (63.5 + vy1)).abs() < 1e-12,
        "y1 = {}",
        pos[1][1]
    );
    // Boat land coast: vx ×0.6F per tick, x0 4.5 -> 4.68 -> 4.788.
    let (lx, lv) = boat_land_coast(4.5, 0.3, 2);
    assert!(
        (lx[1] - (4.5 + 0.3 * (0.6f32 as f64))).abs() < 1e-12,
        "lx[1] = {}",
        lx[1]
    );
    assert!(
        (lv[1] - 0.3 * (0.6f32 as f64)).abs() < 1e-15,
        "lv[1] = {}",
        lv[1]
    );
    // Push impulse: unit offset -> exactly 0.05 away; sub-gate offset -> 0.
    let imp = entity_push_impulse_x(-1.0);
    assert!((imp - 0.05000000074505806).abs() < 1e-15, "imp = {imp:?}");
    assert_eq!(entity_push_impulse_x(0.005), 0.0, "the push gate");
    // Cart exchange with round numbers: vA 0.2, vB 0, offset -1 ->
    // xa = -0.05000000074505806 (the 0.1F-widened factor), xdd = 0.1 ->
    // B 0.15000000074505806, A 0.08999999925494194.
    let (na, nb) = minecart_exchange(0.2, 0.0, -1.0);
    assert!((nb - 0.15).abs() < 1e-9, "nb = {nb}");
    assert!((na - 0.09).abs() < 1e-9, "na = {na}");
    // unpackDegrees: 0 -> 0, -128 -> -180 (the Java byte cast wraps 128 to
    // -128, so packDegrees(180) = -128 and the client decodes -180 ≡ 180).
    assert_eq!(unpack_degrees(0), 0.0);
    assert_eq!(unpack_degrees(-128), -180.0);
    assert_eq!(unpack_degrees(64), 90.0);
    // Pickup coast: the law switches after the contact tick.
    let (_cx, cv, contact) = cart_pickup_coast(2.5, 0.4, 6.5, 12);
    assert_eq!(contact, Some(9), "contact tick: {contact:?}");
    // Empty coast ticks 1..=9 use xx 1.0 / 0.96; tick 10 uses 0.75 / 0.997.
    let v9 = 0.4 * 0.96f64.powi(9);
    assert!((cv[9] - v9).abs() < 1e-12, "cv[9] = {}", cv[9]);
    assert!(
        (cv[10] - v9 * 0.997).abs() < 1e-12,
        "cv[10] = {} (the ridden factor must apply)",
        cv[10]
    );
    // Plain coast (V20b's clean reference): xx 1.0 / 0.96, no switch.
    let (pcx, pcv) = plain_coast(0.0, 0.4, 3);
    assert!((pcx[1] - 0.4).abs() < 1e-12, "pcx[1] = {}", pcx[1]);
    assert!((pcx[2] - 0.784).abs() < 1e-12, "pcx[2] = {}", pcx[2]);
    assert!((pcv[1] - 0.384).abs() < 1e-12, "pcv[1] = {}", pcv[1]);
    assert!((pcv[3] - 0.4 * 0.96f64.powi(3)).abs() < 1e-12, "pcv[3]");
    // Ridden coast stopped (V19b): the clip zeroes the motion and pins the
    // center; from 30.5 with stop 38.86 the ridden steps are 0.75·v.
    let (sx, sv, scontact) = ridden_coast_stopped(30.5, 0.4, 6, 31.0);
    assert_eq!(scontact, Some(2), "clip tick: {scontact:?}");
    assert_eq!(sx[2], 31.0, "the clipped center: {}", sx[2]);
    assert_eq!(sv[2], 0.0, "restitution zeroes the motion");
    assert_eq!(sx[3], 31.0, "the cart stays pinned");
    assert_eq!(sv[3], 0.0, "and keeps v = 0");
    // The pre-clip step: 30.5 + 0.75·0.4 = 30.8.
    assert!((sx[1] - 30.8).abs() < 1e-12, "sx[1] = {}", sx[1]);
}
