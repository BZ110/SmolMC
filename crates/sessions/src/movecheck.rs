//! Vanilla inbound player-movement validation
//! (`ServerGamePacketListenerImpl.handleMovePlayer`,
//! `handlePlayerPositionChange` and the movement part of `tickPlayer`).
//!
//! Fixed-size per-connection state: no allocation, no lock and no timer,
//! except one float-kick deadline while the client reports floating. Player
//! ticks are derived lazily from the service tick epoch when a packet
//! arrives (`advance`), so an idle player costs nothing.
use smolmc_world::{
    BLOCKS, Material,
    collision::{self, Aabb, TerrainSnapshot},
};
use std::sync::LazyLock;

/// `LivingEntity.travelInAir` on a resting player: `(0 - 0.08) * (double) 0.98F`.
pub const RESTING_DM_Y: f64 = -0.08 * 0.98f32 as f64;
/// `LivingEntity.getJumpPower` (`JUMP_STRENGTH` 0.42F) widened to double.
pub const JUMP_DM_Y: f64 = 0.42f32 as f64;
/// `getMaximumFlyingTicks` at the default gravity 0.08.
pub const MAX_FLYING_TICKS: u64 = 80;
/// `Entity.isEntityCollidingWithAnythingNew` deflation.
const DEFLATE: f64 = 9.999_999_747_378_752e-6;

/// What the connection does with a movement packet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// Snap to the (clamped) target and rotation.
    Accept {
        position: [f64; 3],
        rotation: [f32; 2],
    },
    /// `teleport(to, rotation)`: absolute, zero motion, no relatives.
    Reject { to: [f64; 3], rotation: [f32; 2] },
}

/// Per-player state the vanilla checks need between packets.
#[derive(Clone, Debug)]
pub struct MoveCheck {
    tick: u64,
    first_good: [f64; 3],
    received: u32,
    known: u32,
    /// `getDeltaMovement().y` of the server player (horizontal motion is
    /// not simulated; it only matters after knockback).
    dm_y: f64,
    /// `verticalCollisionBelow` from the last move or player tick.
    collision_below: bool,
    /// `onGround()` as set by the last accepted packet.
    on_ground: bool,
    /// `stuckSpeedMultiplier`, set at the end of a player tick.
    stuck: Option<[f64; 3]>,
    floating: bool,
    /// Tick index whose packet started the current float.
    float_from: Option<u64>,
    /// `isFallFlying` (shared flag 7).
    pub fall_flying: bool,
}

/// Per-packet inputs from the connection.
pub struct Context<'a> {
    pub tick: u64,
    /// `level.tickRateManager().runsNormally()`.
    pub runs_normally: bool,
    /// `player_movement_check` and `elytra_movement_check`.
    pub movement_check: bool,
    pub elytra_check: bool,
    /// Game mode 0..3.
    pub mode: u8,
    /// `server.allowFlight()` (`allow-flight`).
    pub allow_flight: bool,
    pub crouching: bool,
    /// `!player.hasEffect(LEVITATION)` term of the `clientIsFloating`
    /// guard (`ServerGamePacketListenerImpl.java:1348`); a levitating
    /// player is exempt from the floating kick, and `:336-344` resets
    /// the float counter while this holds.
    pub levitation: bool,
    pub geometry: Option<&'a TerrainSnapshot>,
}

impl MoveCheck {
    pub fn new(tick: u64, position: [f64; 3]) -> Self {
        Self {
            tick,
            first_good: position,
            received: 0,
            known: 0,
            dm_y: RESTING_DM_Y,
            collision_below: true,
            on_ground: true,
            stuck: None,
            floating: false,
            float_from: None,
            fall_flying: false,
        }
    }

    /// `teleport` / respawn / world switch: the baselines restart at the
    /// destination (`resetPosition` on the next tick) and floating ends.
    pub fn reset(&mut self, tick: u64, position: [f64; 3]) {
        let received = self.received;
        *self = Self::new(tick, position);
        self.received = received;
        self.known = received;
    }

    /// Runs the movement-relevant part of every player tick that started
    /// since the last call (`tickPlayer` → `resetPosition`, travel physics
    /// on the motion, `entityInside` stuck multipliers).
    pub fn advance(
        &mut self,
        tick: u64,
        position: [f64; 3],
        crouching: bool,
        geometry: Option<&TerrainSnapshot>,
    ) {
        if tick <= self.tick {
            return;
        }
        let elapsed = tick - self.tick;
        self.tick = tick;
        self.first_good = position;
        self.known = self.received;
        if !self.floating {
            self.float_from = None;
        }
        let Some(geometry) = geometry else {
            self.dm_y = RESTING_DM_Y;
            self.collision_below = true;
            return;
        };
        if geometry.grounded(position, crouching) {
            // Landing zeroes the vertical motion, then gravity applies.
            self.dm_y = RESTING_DM_Y;
            self.collision_below = true;
            self.fall_flying = false;
        } else {
            // Terminal velocity is reached long before 400 ticks.
            for _ in 0..elapsed.min(400) {
                self.dm_y = (self.dm_y - 0.08) * f64::from(0.98f32);
            }
            self.collision_below = false;
        }
        self.stuck = stuck_multiplier(geometry, position, crouching);
    }

    /// When the float kick lands: the start of tick `float_from + max + 1`
    /// (`++aboveGroundTickCount > getMaximumFlyingTicks`).
    pub fn kick_tick(&self) -> Option<u64> {
        self.float_from.map(|t| t + MAX_FLYING_TICKS + 1)
    }

    /// Ends floating without a packet (death, respawn, game-mode change).
    pub fn stop_floating(&mut self) {
        self.floating = false;
        self.float_from = None;
    }

    /// `handlePlayerPositionChange` for a non-passenger, non-sleeping
    /// player. `target`/`rotation` are the packet values with the current
    /// ones substituted for absent fields; `current` is the player's
    /// position and rotation.
    pub fn handle(
        &mut self,
        cx: &Context<'_>,
        current: ([f64; 3], [f32; 2]),
        target: [f64; 3],
        rotation: [f32; 2],
        on_ground: bool,
    ) -> Verdict {
        let target = [
            target[0].clamp(-3.0e7, 3.0e7),
            target[1].clamp(-2.0e7, 2.0e7),
            target[2].clamp(-3.0e7, 3.0e7),
        ];
        let rotation = [wrap_degrees(rotation[0]), wrap_degrees(rotation[1])];
        let (start, start_rotation) = current;
        if cx.runs_normally {
            self.received = self.received.wrapping_add(1);
            let mut packets = self.received.wrapping_sub(self.known);
            if packets > 5 {
                packets = 1;
            }
            if cx.movement_check && (!self.fall_flying || cx.elytra_check) {
                let limit = if self.fall_flying { 300.0f32 } else { 100.0f32 };
                let xd = target[0] - self.first_good[0];
                let yd = target[1] - self.first_good[1];
                let zd = target[2] - self.first_good[2];
                let moved = xd * xd + yd * yd + zd * zd;
                let expected = 0.0 * 0.0 + self.dm_y * self.dm_y + 0.0 * 0.0;
                if moved - expected > f64::from(limit * packets as f32) {
                    return Verdict::Reject {
                        to: start,
                        rotation: start_rotation,
                    };
                }
            }
        }
        let delta = [
            target[0] - start[0],
            target[1] - start[1],
            target[2] - start[2],
        ];
        let moved_up = delta[1] > 0.0;
        if self.on_ground && !on_ground && moved_up {
            self.dm_y = self.dm_y.max(JUMP_DM_Y);
        }
        let stands = self.collision_below;
        let stuck = self.stuck.take();
        if let Some(geometry) = cx.geometry {
            let wanted = match stuck {
                Some(m) => [delta[0] * m[0], delta[1] * m[1], delta[2] * m[2]],
                None => delta,
            };
            // `Entity.move` resolves with the entity's collision context;
            // the movement check uses the old box's bottom as the context
            // position (`CollisionContext.withPosition`).
            let ctx = (start[1], cx.crouching);
            let block = check_block(geometry, ctx.0, ctx.1);
            let resolved = collision::resolve(start, wanted, cx.crouching, self.on_ground, block);
            let reached = resolved.map_or(start, |r| {
                [
                    start[0] + r.delta[0],
                    start[1] + r.delta[1],
                    start[2] + r.delta[2],
                ]
            });
            self.collision_below =
                resolved.is_some_and(|r| wanted[1] < 0.0 && r.delta[1] != wanted[1]);
            let xd = target[0] - reached[0];
            let zd = target[2] - reached[2];
            let moved = xd * xd + 0.0 * 0.0 + zd * zd;
            let fail = moved > 0.0625 && !matches!(cx.mode, 1 | 3);
            let old = Aabb::player(start, cx.crouching);
            let no_physics = cx.mode == 3;
            if !no_physics
                && ((fail && no_collision(geometry, old, ctx))
                    || colliding_new(geometry, old, delta, ctx))
            {
                return Verdict::Reject {
                    to: start,
                    rotation,
                };
            }
            self.floating = delta[1] >= -0.03125
                && !stands
                && cx.mode != 3
                && !cx.allow_flight
                && !matches!(cx.mode, 1 | 3)
                && !self.fall_flying
                && !cx.levitation
                && no_blocks_around(geometry, target, cx.crouching);
        } else {
            self.collision_below = delta[1] < 0.0 && target[1] <= f64::from(smolmc_world::SURFACE);
            self.floating = false;
        }
        if self.floating {
            self.float_from.get_or_insert(cx.tick);
        } else {
            self.float_from = None;
        }
        self.on_ground = on_ground;
        if on_ground {
            self.fall_flying = false;
        }
        Verdict::Accept {
            position: target,
            rotation,
        }
    }

    /// `Player.tryToStartFallFlying` → `canGlide` for a player wearing a
    /// glider in the chest slot. Returns true when gliding starts.
    pub fn start_fall_flying(&mut self, glider: bool) -> bool {
        if self.on_ground || self.fall_flying || !glider {
            return false;
        }
        self.fall_flying = true;
        true
    }

    /// `getDeltaMovement().y` of the server player — the vertical motion a
    /// glide inherits when `tryToStartFallFlying` succeeds.
    pub fn motion_y(&self) -> f64 {
        self.dm_y
    }

    /// `LivingEntity.stopFallFlying` / `updateFallFlying` `!canGlide`: the
    /// shared-flag-7 state ends (landing, liquid, elytra removed).
    pub fn stop_fall_flying(&mut self) {
        self.fall_flying = false;
    }
}

/// `Mth.wrapDegrees(float)`.
pub fn wrap_degrees(angle: f32) -> f32 {
    let mut a = angle % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// `Mth.atan2(y, x)` (table-based approximation), ported exactly — the
/// production twin of the parity suite's `formulas::mth_atan2` so wire yaws
/// match the vanilla float bit-for-bit (used by the bed stand-up look-at).
pub fn mth_atan2(y: f64, x: f64) -> f64 {
    let mut y = y;
    let mut x = x;
    let d2 = x * x + y * y;
    if d2.is_nan() {
        return f64::NAN;
    }
    let neg_y = y < 0.0;
    if neg_y {
        y = -y;
    }
    let neg_x = x < 0.0;
    if neg_x {
        x = -x;
    }
    let steep = y > x;
    if steep {
        std::mem::swap(&mut x, &mut y);
    }
    let rinv = fast_inv_sqrt(d2);
    x *= rinv;
    y *= rinv;
    let frac_bias = f64::from_bits(4805340802404319232);
    let yp = frac_bias + y;
    let index = yp.to_bits() as i32 as usize;
    let v = index as f64 / 256.0;
    let phi = v.asin();
    let c_phi = phi.cos();
    let s_phi = yp - frac_bias;
    let sd = y * c_phi - x * s_phi;
    let d = (6.0 + sd * sd) * sd * 0.16666666666666666;
    let mut theta = phi + d;
    if steep {
        theta = std::f64::consts::FRAC_PI_2 - theta;
    }
    if neg_x {
        theta = std::f64::consts::PI - theta;
    }
    if neg_y {
        theta = -theta;
    }
    theta
}

/// `Mth.fastInvSqrt(double)`.
fn fast_inv_sqrt(x: f64) -> f64 {
    let xhalf = 0.5 * x;
    let i = 6910469410427058090i64 - ((x.to_bits() as i64) >> 1);
    let x = f64::from_bits(i as u64);
    x * (1.5 - xhalf * x * x)
}

fn cells(b: Aabb) -> impl Iterator<Item = [i32; 3]> {
    let lo = b.min.map(|v| v.floor() as i32);
    let hi = b.max.map(|v| v.floor() as i32);
    (lo[1]..=hi[1]).flat_map(move |y| {
        (lo[2]..=hi[2]).flat_map(move |z| (lo[0]..=hi[0]).map(move |x| [x, y, z]))
    })
}

/// `ScaffoldingBlock.getCollisionShape` for the movement-check context
/// (`CollisionContext.withPosition(player, oldPos.y)`; `isDescending` is
/// `isShiftKeyDown`). A `bottom=false` scaffold collides only when the
/// context's bottom is strictly above the whole block and the player is
/// not crouching (`SHAPE_STABLE`); otherwise it is empty. `bottom=true`
/// keeps the table shape (`SHAPE_UNSTABLE` collides unconditionally).
/// LIMIT: a player holding scaffolding would collide with the full block;
/// the check state does not track the held item.
fn scaffold_empty(m: Material, ctx_bottom: f64, crouching: bool, pos: [i32; 3]) -> bool {
    m.block().name == "minecraft:scaffolding"
        && m.property("bottom") != Some("true")
        && !(ctx_bottom > pos[1] as f64 + 1.0 - 1e-5 && !crouching)
}

/// The movement-check block lookup with the scaffolding context applied
/// (`Entity.move`'s `getCollisionShapes` uses the entity's own context).
fn check_block<'a>(
    geometry: &'a TerrainSnapshot,
    ctx_bottom: f64,
    crouching: bool,
) -> impl Fn([i32; 3]) -> Material + 'a {
    move |p| {
        let m = geometry.block(p);
        if scaffold_empty(m, ctx_bottom, crouching, p) {
            Material::Air
        } else {
            m
        }
    }
}

fn shapes(
    geometry: &TerrainSnapshot,
    b: Aabb,
    ctx_bottom: f64,
    crouching: bool,
) -> impl Iterator<Item = Aabb> + '_ {
    // One extra cell below covers fences and walls (1.5 high shapes).
    let search = Aabb {
        min: [b.min[0], b.min[1] - 0.5, b.min[2]],
        max: b.max,
    };
    cells(search).flat_map(move |p| {
        let m = geometry.block(p);
        let n = if scaffold_empty(m, ctx_bottom, crouching, p) {
            0
        } else {
            m.boxes().len()
        };
        (0..n).map(move |i| {
            let s = &m.boxes()[i];
            Aabb {
                min: [
                    f64::from(p[0]) + s[0],
                    f64::from(p[1]) + s[1],
                    f64::from(p[2]) + s[2],
                ],
                max: [
                    f64::from(p[0]) + s[3],
                    f64::from(p[1]) + s[4],
                    f64::from(p[2]) + s[5],
                ],
            }
        })
    })
}

fn overlaps(a: Aabb, b: Aabb) -> bool {
    (0..3).all(|i| a.min[i] < b.max[i] && a.max[i] > b.min[i])
}

fn deflate(b: Aabb, d: f64) -> Aabb {
    Aabb {
        min: b.min.map(|v| v + d),
        max: b.max.map(|v| v - d),
    }
}

/// `level.noCollision(player, oldAABB)` for block shapes. The context's
/// bottom is the old box's bottom (`CollisionContext.of(player)` /
/// `withPosition(player, oldPos.y)`).
fn no_collision(geometry: &TerrainSnapshot, old: Aabb, ctx: (f64, bool)) -> bool {
    let probe = deflate(old, 1.0e-7);
    !shapes(geometry, probe, ctx.0, ctx.1).any(|s| overlaps(s, probe))
}

/// `isEntityCollidingWithAnythingNew`: a block shape inside the deflated
/// target box that does not already intersect the deflated old box.
fn colliding_new(geometry: &TerrainSnapshot, old: Aabb, delta: [f64; 3], ctx: (f64, bool)) -> bool {
    let new = deflate(old.moved(delta), DEFLATE);
    let old = deflate(old, DEFLATE);
    shapes(geometry, new, ctx.0, ctx.1).any(|s| overlaps(s, new) && !overlaps(s, old))
}

/// `noBlocksAround`: every block in the box inflated by 0.0625 and
/// extended 0.55 down is air.
fn no_blocks_around(geometry: &TerrainSnapshot, pos: [f64; 3], crouching: bool) -> bool {
    let b = Aabb::player(pos, crouching);
    let area = Aabb {
        min: [
            b.min[0] - 0.0625,
            b.min[1] - 0.0625 - 0.55,
            b.min[2] - 0.0625,
        ],
        max: [b.max[0] + 0.0625, b.max[1] + 0.0625, b.max[2] + 0.0625],
    };
    cells(area).all(|p| is_air(geometry.block(p)))
}

struct Kinds {
    air: [usize; 3],
    cobweb: usize,
    powder_snow: usize,
    sweet_berry_bush: usize,
}

static KINDS: LazyLock<Kinds> = LazyLock::new(|| {
    let index = |name: &str| smolmc_world::block_index(name).unwrap_or(usize::MAX);
    Kinds {
        air: [
            index("minecraft:air"),
            index("minecraft:cave_air"),
            index("minecraft:void_air"),
        ],
        cobweb: index("minecraft:cobweb"),
        powder_snow: index("minecraft:powder_snow"),
        sweet_berry_bush: index("minecraft:sweet_berry_bush"),
    }
});

fn kind(m: Material) -> usize {
    let row: *const smolmc_world::BlockRow = m.block();
    (row as usize - BLOCKS.as_ptr() as usize) / std::mem::size_of::<smolmc_world::BlockRow>()
}

fn is_air(m: Material) -> bool {
    KINDS.air.contains(&kind(m))
}

/// `entityInside` → `makeStuckInBlock` for the blocks the player's box
/// overlaps at the end of a player tick (the last one applied wins).
fn stuck_multiplier(
    geometry: &TerrainSnapshot,
    pos: [f64; 3],
    crouching: bool,
) -> Option<[f64; 3]> {
    let kinds = &*KINDS;
    let b = deflate(Aabb::player(pos, crouching), 1.0e-7);
    let mut stuck = None;
    for p in cells(b) {
        let k = kind(geometry.block(p));
        if k == kinds.cobweb {
            stuck = Some([0.25, 0.05, 0.25]);
        } else if k == kinds.powder_snow {
            stuck = Some([f64::from(0.9f32), 1.5, f64::from(0.9f32)]);
        } else if k == kinds.sweet_berry_bush {
            stuck = Some([f64::from(0.8f32), 0.75, f64::from(0.8f32)]);
        }
    }
    stuck
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cx(tick: u64) -> Context<'static> {
        Context {
            tick,
            runs_normally: true,
            movement_check: true,
            elytra_check: true,
            mode: 0,
            allow_flight: false,
            crouching: false,
            levitation: false,
            geometry: None,
        }
    }

    #[test]
    fn speed_limit_uses_first_good_packet_count_and_resting_motion() {
        let base = [0.5, 64.0, 0.5];
        let mut c = MoveCheck::new(0, base);
        c.advance(1, base, false, None);
        let limit = (100.0 + RESTING_DM_Y * RESTING_DM_Y).sqrt();
        let ok = [0.5 + limit - 1e-9, 64.0, 0.5];
        assert!(matches!(
            c.handle(&cx(1), (base, [0.0; 2]), ok, [0.0; 2], true),
            Verdict::Accept { .. }
        ));
        let mut c = MoveCheck::new(0, base);
        c.advance(1, base, false, None);
        let far = [0.5 + 10.5, 64.0, 0.5];
        assert_eq!(
            c.handle(&cx(1), (base, [0.0; 2]), far, [0.0; 2], true),
            Verdict::Reject {
                to: base,
                rotation: [0.0; 2]
            }
        );
        // A second packet in the tick doubles the allowance.
        let mut c = MoveCheck::new(0, base);
        c.advance(1, base, false, None);
        let first = [0.625, 64.0, 0.5];
        assert!(matches!(
            c.handle(&cx(1), (base, [0.0; 2]), first, [0.0; 2], true),
            Verdict::Accept { .. }
        ));
        let second = [0.5 + 12.25, 64.0, 0.5];
        assert!(matches!(
            c.handle(&cx(1), (first, [0.0; 2]), second, [0.0; 2], true),
            Verdict::Accept { .. }
        ));
        // Infinity is clamped and then fails the check.
        let mut c = MoveCheck::new(0, base);
        assert!(matches!(
            c.handle(
                &cx(0),
                (base, [0.0; 2]),
                [f64::INFINITY, 64.0, 0.5],
                [0.0; 2],
                true
            ),
            Verdict::Reject { .. }
        ));
    }

    #[test]
    fn float_deadline_and_wrap() {
        let mut c = MoveCheck::new(0, [0.0; 3]);
        c.float_from = Some(5);
        assert_eq!(c.kick_tick(), Some(86));
        assert_eq!(wrap_degrees(270.0), -90.0);
        assert_eq!(wrap_degrees(-180.0), -180.0);
        assert!(std::mem::size_of::<MoveCheck>() <= 128);
    }

    /// Resource profile: per-packet cost on generated flat terrain (walk,
    /// collision, new-collision and floating probes). Prints ns/packet.
    #[test]
    fn packet_cost_on_flat_terrain() {
        let (base, spawn) =
            smolmc_world::generate_world(smolmc_world::BuiltinPreset::Flat, 0).unwrap();
        let geometry = TerrainSnapshot {
            base,
            overlay: smolmc_world::InstanceOverlay::new(),
        };
        let mut c = MoveCheck::new(0, spawn);
        let mut pos = spawn;
        let n = 20_000u64;
        let started = std::time::Instant::now();
        for i in 0..n {
            let tick = i + 1;
            c.advance(tick, pos, false, Some(&geometry));
            let x = if i % 40 < 20 { 0.2 } else { -0.2 };
            let target = [pos[0] + x, pos[1], pos[2]];
            let cx = Context {
                geometry: Some(&geometry),
                ..cx(tick)
            };
            match c.handle(&cx, (pos, [0.0; 2]), target, [0.0; 2], true) {
                Verdict::Accept { position, .. } => pos = position,
                Verdict::Reject { .. } => panic!("walking step rejected at {pos:?}"),
            }
        }
        let per = started.elapsed().as_nanos() / u128::from(n);
        eprintln!("movecheck: {per} ns per packet (advance + handle)");
        assert!(per < 200_000);
    }
}
