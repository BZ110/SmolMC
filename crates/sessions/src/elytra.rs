//! Server-side elytra fall-flying: the `START_FALL_FLYING` state gates and
//! the per-tick glide travel, ported from decompiled vanilla 26.3
//! (`unz/net/minecraft/`). One simulated player tick per connection tick
//! while `isFallFlying` (`MoveCheck.fall_flying`, shared flag 7).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/network/ServerGamePacketListenerImpl.java` `handlePlayerCommand`
//!   `START_FALL_FLYING`: `!player.tryToStartFallFlying()` →
//!   `player.stopFallFlying()`. `world/entity/player/Player.java`
//!   `tryToStartFallFlying` (1423-1430): `!isFallFlying && canGlide &&
//!   !isInLiquid` → `startFallFlying` (`setSharedFlag(7, true)`), else
//!   false. `Player.canGlide` (1387-1389): `!abilities.flying &&
//!   super.canGlide()`. `LivingEntity.canGlide` (3406-3424): `!onGround &&
//!   !isPassenger && !LEVITATION` and any equipment slot `canGlideUsing`.
//! - `LivingEntity.java` `aiStep` (3295-3297) → `updateFallFlying`
//!   (3378-3404): `!canGlide` → `setSharedFlag(7, false)`; every 10 ticks
//!   `GameEvent.ELYTRA_GLIDE` and every other interval −1 durability on a
//!   random glider slot. LIMIT: the durability drain and the game event are
//!   not modelled.
//! - `travel` (2562-2570) dispatches to `travelFallFlying` while
//!   `isFallFlying`. `travelFallFlying` (2728-2745): `onClimbable()` →
//!   `travelInAir` + `stopFallFlying`; else `lastSpeed` = horizontal
//!   distance, `setDeltaMovement(updateFallFlyingMovement(lastMovement))`,
//!   `move(MoverType.SELF, delta)`, and on the server
//!   `handleFallFlyingCollisions(lastSpeed, newSpeed)`.
//! - `updateFallFlyingMovement` (2752-2778): gravity `getEffectiveGravity`
//!   (`minecraft:gravity` default 0.08; SLOW_FALLING while falling caps it
//!   at 0.01), `liftForce = Mth.square(Math.cos(leanAngle))` with
//!   `leanAngle = getXRot() * 0.017453292F` (float), `y += gravity *
//!   (-1 + liftForce * 0.75)`, the `y < 0 && lookHorLength > 0` convert
//!   `y * -0.1 * liftForce` along the look, the `leanAngle < 0` branch
//!   (`-Mth.sin` * 0.04, ×3.2 on y), look alignment 0.1, then
//!   `multiply(0.99F, 0.98F, 0.99F)`. LIMIT: no `/attribute` gravity
//!   override is modelled.
//! - `Entity.java` `move` (823-868): `horizontalCollision = xCollision ||
//!   zCollision` from `!Mth.equal(delta, movement)` per axis (1.0E-5);
//!   `restituteMovementAfterCollisions` with the player's suppressing
//!   bounce zeroes each colliding axis. `handleFallFlyingCollisions`
//!   (2780-2791): `dmg = (float)(diff * 10.0 - 3.0)` on `horizontalCollision`;
//!   `dmg > 0` → `playSound(getFallDamageSound((int) dmg), 1, 1)`
//!   (`getFallDamageSound` 1779-1781: `(int) dmg > 4` → big;
//!   `Player.getFallSounds` 1468-1470: `entity.player.small_fall` /
//!   `entity.player.big_fall`) + `hurt(damageSources().flyIntoWall(), dmg)`.
//!   `data/damage_type/fly_into_wall.json`: no entity, scaling
//!   `when_caused_by_living_non_player` (never scaled here), tags
//!   `bypasses_armor`, `no_knockback`. `Player.playSound` (401-402) plays
//!   through `level.playSound(this, ...)`, which excludes the player itself.
//! - The server player simulates its travel and is snapped back
//!   (`ServerGamePacketListenerImpl.tickPlayer` 326-334: `resetPosition`
//!   records `firstGood`, `doTick`, `absSnapTo(firstGood)`), so the motion
//!   persists tick to tick while the position only changes with client move
//!   packets. `LivingEntity.aiStep` (3232-3250) clamps a player's motion
//!   first: `horizontalDistanceSqr < 9.0E-6` → x/z zero, `|y| < 0.003` → y
//!   zero.

use smolmc_world::collision::{self, TerrainSnapshot};

/// `Mth.equal`: |a - b| ≤ 1.0E-5 (the per-axis collision flags).
const MTH_EQUAL: f64 = 1.0e-5;
/// `Attributes.GRAVITY` default base (`minecraft:gravity`).
pub const GRAVITY: f64 = 0.08;
/// `LivingEntity.getEffectiveGravity` with SLOW_FALLING while falling.
pub fn effective_gravity(slow_falling: bool, delta_y: f64) -> f64 {
    if slow_falling && delta_y <= 0.0 {
        GRAVITY.min(0.01)
    } else {
        GRAVITY
    }
}

/// `LivingEntity.aiStep` player clamp (3234-3250): the horizontal pair
/// zeroes below `9.0E-6` squared, each axis zeroes below `0.003`.
pub fn clamp_player_motion(m: [f64; 3]) -> [f64; 3] {
    let mut m = m;
    if m[0] * m[0] + m[2] * m[2] < 9.0e-6 {
        m[0] = 0.0;
        m[2] = 0.0;
    }
    if m[1].abs() < 0.003 {
        m[1] = 0.0;
    }
    m
}

/// `Entity.calculateViewVector(getXRot(), getYRot())` — the look angle as
/// float products widened to double (`Mth.sin`/`Mth.cos` table values).
pub fn look_angle(yaw: f32, pitch: f32) -> [f64; 3] {
    let real_x = f64::from(pitch * 0.017453292f32);
    let real_y = f64::from(-yaw * 0.017453292f32);
    let y_sin = crate::gameplay::mth_sin(real_y);
    let y_cos = crate::gameplay::mth_cos(real_y);
    let x_sin = crate::gameplay::mth_sin(real_x);
    let x_cos = crate::gameplay::mth_cos(real_x);
    [
        f64::from(y_sin * x_cos),
        f64::from(-x_sin),
        f64::from(y_cos * x_cos),
    ]
}

/// `getXRot() * 0.017453292F` (float multiply) — the glide lean angle.
pub fn lean_angle(pitch: f32) -> f32 {
    pitch * 0.017453292f32
}

/// `LivingEntity.updateFallFlyingMovement` (2752-2778), same operation
/// order and float constants (`0.99F`/`0.98F` widened to double) so the
/// wire motion matches vanilla bit-for-bit.
pub fn update_fall_flying_movement(
    movement: [f64; 3],
    look: [f64; 3],
    lean: f32,
    gravity: f64,
) -> [f64; 3] {
    let look_hor = (look[0] * look[0] + look[2] * look[2]).sqrt();
    let move_hor = (movement[0] * movement[0] + movement[2] * movement[2]).sqrt();
    // `Mth.square(Math.cos((double) leanAngle))`: a strict double cos
    // narrowed to float, squared in float, widened.
    let cos = (f64::from(lean)).cos() as f32;
    let lift = f64::from(cos * cos);
    let mut x = movement[0];
    let mut y = movement[1];
    let mut z = movement[2];
    y += gravity * (-1.0 + lift * 0.75);
    if y < 0.0 && look_hor > 0.0 {
        let convert = y * -0.1 * lift;
        x += look[0] * convert / look_hor;
        y += convert;
        z += look[2] * convert / look_hor;
    }
    let lean_angle = f64::from(lean);
    if lean < 0.0 && look_hor > 0.0 {
        let convert = move_hor * f64::from(-crate::gameplay::mth_sin(lean_angle)) * 0.04;
        x += -look[0] * convert / look_hor;
        y += convert * 3.2;
        z += -look[2] * convert / look_hor;
    }
    if look_hor > 0.0 {
        x += (look[0] / look_hor * move_hor - x) * 0.1;
        z += (look[2] / look_hor * move_hor - z) * 0.1;
    }
    [
        x * f64::from(0.99f32),
        y * f64::from(0.98f32),
        z * f64::from(0.99f32),
    ]
}

/// Per-connection `travelFallFlying` state: the server-simulated
/// `getDeltaMovement()` persisted between player ticks and the last tick
/// simulated.
#[derive(Clone, Debug)]
pub struct Glide {
    pub delta: [f64; 3],
    pub last_tick: u64,
}

impl Glide {
    pub fn new(tick: u64, delta: [f64; 3]) -> Self {
        Self {
            delta,
            last_tick: tick,
        }
    }
}

/// One simulated player tick: what the connection loop must publish.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Nothing to publish (free glide, or a collision at/below the 0.3
    /// threshold).
    None,
    /// `handleFallFlyingCollisions` with `dmg > 0`: `playSound(
    /// getFallDamageSound((int) dmg), 1, 1)` then `hurt(flyIntoWall(), dmg)`.
    Wall { damage: f32 },
    /// `travelFallFlying` climbable branch: `travelInAir` +
    /// `stopFallFlying` (the caller clears `isFallFlying` and the flag).
    Climbable,
    /// `updateFallFlying`: `!canGlide` → `setSharedFlag(7, false)` (the
    /// caller clears `isFallFlying` and the flag).
    CannotGlide,
    /// `travelFallFlying` landed (`verticalCollisionBelow`): the client
    /// move packet's `onGround` clears `isFallFlying` on the next packet;
    /// the flag follows (LIMIT: not published here).
    Landed,
}

/// Inputs of one `travelFallFlying` tick.
pub struct Travel<'a> {
    /// `firstGood`: the tick-start (client-acked) position the move
    /// resolves from.
    pub anchor: [f64; 3],
    pub crouching: bool,
    pub geometry: Option<&'a TerrainSnapshot>,
    /// `Player.canGlide` minus the elytra/ground checks the caller gates.
    pub can_glide: bool,
    /// `LivingEntity.onClimbable` (LIMIT: feet-block ladder only).
    pub climbable: bool,
    pub look: [f64; 3],
    pub lean: f32,
    pub slow_falling: bool,
}

/// One `LivingEntity.aiStep` travel tick while fall-flying: the player
/// clamp, `travelFallFlying`, the `Entity.move` collision and
/// `handleFallFlyingCollisions`. Updates `glide.delta` in place.
pub fn travel_tick(glide: &mut Glide, t: &Travel<'_>) -> Step {
    // `updateFallFlying` runs before travel.
    if !t.can_glide {
        return Step::CannotGlide;
    }
    // `travelFallFlying`: climbable → travelInAir + stopFallFlying.
    if t.climbable {
        return Step::Climbable;
    }
    // `aiStep` player clamp, then `lastSpeed` and the updated motion.
    let motion = clamp_player_motion(glide.delta);
    let last_speed = (motion[0] * motion[0] + motion[2] * motion[2]).sqrt();
    let gravity = effective_gravity(t.slow_falling, motion[1]);
    let next = update_fall_flying_movement(motion, t.look, t.lean, gravity);
    let Some(geometry) = t.geometry else {
        glide.delta = next;
        return Step::None;
    };
    let Some(resolved) =
        collision::resolve(t.anchor, next, t.crouching, false, |p| geometry.block(p))
    else {
        glide.delta = next;
        return Step::None;
    };
    // `Entity.move` collision flags and `restituteMovementAfterCollisions`
    // (the player suppresses bounce, so a colliding axis zeroes).
    let x_hit = (resolved.delta[0] - next[0]).abs() > MTH_EQUAL;
    let z_hit = (resolved.delta[2] - next[2]).abs() > MTH_EQUAL;
    let horizontal = x_hit || z_hit;
    let mut delta = next;
    if x_hit {
        delta[0] = 0.0;
    }
    if z_hit {
        delta[2] = 0.0;
    }
    glide.delta = delta;
    // `handleFallFlyingCollisions` checks `horizontalCollision` regardless
    // of the vertical state, so a combined ground+wall tick still deals the
    // wall damage (the landing flag-clear is the NEXT tick's `updateFallFlying`).
    if horizontal {
        let new_speed = (delta[0] * delta[0] + delta[2] * delta[2]).sqrt();
        let dmg = ((last_speed - new_speed) * 10.0 - 3.0) as f32;
        if dmg > 0.0 {
            return Step::Wall { damage: dmg };
        }
    }
    if resolved.grounded {
        return Step::Landed;
    }
    Step::None
}

/// `LivingEntity.getFallDamageSound` (1779-1781): `(int) dmg > 4` → the
/// big player fall sound, else the small one.
pub fn fall_damage_sound(dmg: f32) -> &'static str {
    if dmg as i32 > 4 {
        "minecraft:entity.player.big_fall"
    } else {
        "minecraft:entity.player.small_fall"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parity port anchors (`edge_residual_support::glide_*`), traced
    /// from the same source: the tick-1 z motion from rest, the 0.3 damage
    /// threshold pair and the small/big sound pair.
    #[test]
    fn glide_port_matches_reference_anchors() {
        let look = look_angle(0.0, 0.0);
        assert_eq!(look, [0.0, -0.0, 1.0]);
        // `glide_sequence` free glide: lastSpeed is the speed at the START
        // of the tick, before `updateFallFlyingMovement`.
        let mut m = [0.0, -0.0784000015258789, 0.0];
        let mut speeds = Vec::new();
        let mut zs = Vec::new();
        for _ in 1..=80 {
            m = clamp_player_motion(m);
            speeds.push((m[0] * m[0] + m[2] * m[2]).sqrt());
            m = update_fall_flying_movement(m, look, lean_angle(0.0), GRAVITY);
            zs.push(m[2]);
        }
        assert_eq!(zs[0], 0.00876744022041321);
        assert!(speeds[25] < 0.3 && speeds[26] > 0.3);
        assert_eq!((speeds[25] * 10.0 - 3.0) as f32, -0.07551258);
        assert_eq!((speeds[26] * 10.0 - 3.0) as f32, 0.043515377);
        assert_eq!((speeds[78] * 10.0 - 3.0) as f32 as i32, 4);
        assert_eq!((speeds[79] * 10.0 - 3.0) as f32 as i32, 5);
        assert_eq!(
            fall_damage_sound((speeds[78] * 10.0 - 3.0) as f32),
            "minecraft:entity.player.small_fall"
        );
        assert_eq!(
            fall_damage_sound((speeds[79] * 10.0 - 3.0) as f32),
            "minecraft:entity.player.big_fall"
        );
    }

    /// A pure +z glide into a z wall zeroes the z motion
    /// (`restituteMovementAfterCollisions`, bounce 0), so the collision
    /// damage is `lastSpeed * 10 - 3` — the `wall_damage` formula.
    #[test]
    fn travel_tick_wall_collision_damage() {
        use smolmc_world::{BuiltinPreset, Material, generate_world};
        use std::sync::Arc;
        let (base, _spawn) = generate_world(BuiltinPreset::Flat, 0).unwrap();
        let mut terrain = smolmc_world::collision::TerrainSnapshot {
            base: Arc::clone(&base),
            overlay: smolmc_world::InstanceOverlay::new(),
        };
        // A wall face at z = 3 across the glide path at y 81.
        let stone = Material::parse("minecraft:stone", None).unwrap();
        for x in -2..=-1 {
            for y in 76..=84 {
                terrain.overlay.set_block([x, y, 3], stone).unwrap();
            }
        }
        let look = look_angle(0.0, 0.0);
        // Tick 27 from rest (the above-threshold anchor): lastSpeed 0.30435.
        let mut m = [0.0, -0.0784000015258789, 0.0];
        for _ in 1..27 {
            m = clamp_player_motion(m);
            m = update_fall_flying_movement(m, look, lean_angle(0.0), GRAVITY);
        }
        let mut glide = Glide::new(0, m);
        let t = Travel {
            anchor: [-0.5, 81.0, 3.0 - 0.3 - 0.1],
            crouching: false,
            geometry: Some(&terrain),
            can_glide: true,
            climbable: false,
            look,
            lean: lean_angle(0.0),
            slow_falling: false,
        };
        let step = travel_tick(&mut glide, &t);
        match step {
            Step::Wall { damage } => {
                assert_eq!(damage, 0.043515377);
                assert_eq!(glide.delta[2], 0.0);
            }
            other => panic!("expected wall damage, got {other:?}"),
        }
    }
}
