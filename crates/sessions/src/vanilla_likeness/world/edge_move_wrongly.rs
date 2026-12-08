//! "Moved wrongly", collision and stuck-in-block edge cases. Awaiting
//! independent validation.
//!
//! VANILLA (all cases): `server/network/ServerGamePacketListenerImpl.java`
//! `handlePlayerPositionChange`, after the speed check:
//! `player.move(MoverType.PLAYER, target - lastGood)`; then
//! `xDist = targetX - getX()`, `yDist = targetY - getY()` and
//! `if (yDist > -0.5D || yDist < 0.5D) yDist = 0.0D` (always true: the
//! vertical error never counts), `zDist = targetZ - getZ()`; `fail` when
//! `movedDist > 0.0625D` unless changing dimension, sleeping, creative,
//! spectator or in the post-impulse grace time. The move is reverted
//! (`teleport(startX, startY, startZ, targetYRot, targetXRot)`, zero motion,
//! relatives 0) when `!noPhysics && !sleeping && (fail &&
//! level.noCollision(player, oldAABB) || isEntityCollidingWithAnythingNew)`;
//! the latter is true only for a collision shape at the target box
//! (deflated 1.0E-5) that does not already intersect the old box. Otherwise
//! the player is snapped to the requested target.
//!
//! `world/entity/Entity.java` `move`: a non-zero `stuckSpeedMultiplier`
//! multiplies the whole delta (any mover except PISTON) and is then cleared.
//! It is set again at the end of every player tick by
//! `LivingEntity.aiStep` → `applyEffectsFromBlocks` → `entityInside`
//! (`WebBlock` (0.25, 0.05, 0.25), or (0.5, 0.25, 0.5) with Weaving;
//! `PowderSnowBlock` (0.8999999761581421, 1.5, ...); `SweetBerryBushBlock`
//! (0.800000011920929, 0.75, ...); `Player.makeStuckInBlock` skips flying
//! players). So the first move packet after a tick inside such a block falls
//! short of its target and may be "moved wrongly".

use super::edge_move_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Spec};

const MOVER: &str = "Mover";
const WATCHER: &str = "Watcher";
const WATCH_POS: [f64; 3] = [X0, Y0, Z0 - 4.0];
/// `VecDeltaCodec` quantisation of tracked positions.
const SEEN_TOL: f64 = 1.0 / 4096.0;

async fn drive(b: &Backend, m: &Client, packets: Vec<Vec<u8>>) -> (Vec<Tp>, String) {
    begin_exact(b).await;
    let mark = m.mark();
    send_exact(b, m, packets).await;
    ticks_exact(b, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    (teleports(&ev), quiet(&ev))
}

fn reverted(tps: &[Tp], start: [f64; 3], ctx: &str, what: &str) {
    let got: Vec<_> = tps.iter().map(|t| (t.1, t.2, t.3, t.4, t.5)).collect();
    assert_eq!(
        got,
        [(start, [0.0; 3], 0.0, 0.0, 0)],
        "{what}: vanilla reverts to the start {start:?} (zero motion, relatives 0):\n{ctx}"
    );
}

fn accepted(tps: &[Tp], w: &Client, id: i32, to: [f64; 3], ctx: &str, what: &str) {
    assert!(tps.is_empty(), "{what}: vanilla accepts the move:\n{ctx}");
    let seen = seen_pos(w, id);
    for i in 0..3 {
        assert!(
            (seen[i] - to[i]).abs() <= SEEN_TOL,
            "{what}: watcher must see {to:?}, saw {seen:?}"
        );
    }
}

/// VANILLA: see module docs. A 2-high stone wall at x 2; the target
///   (3.5, 64, 0.5) is clear, but `move` stops the box at x 1.7, 1.8 short.
/// EXPECT: survival: `fail` and a clear old box → reverted to the start.
///   creative: no `fail`, nothing new at the target → accepted.
/// DETECTS: no path check (wall phasing), or path check in creative.
async fn through_wall(b: &Backend, mode: &str) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    block(b, [2, 64, 0], "stone", &[]).await;
    block(b, [2, 65, 0], "stone", &[]).await;
    if mode != "survival" {
        set_mode(b, &m, MOVER, mode).await;
    }
    place(b, &m, MOVER, BASE).await;
    let target = [3.5, Y0, Z0];
    let (tps, ctx) = drive(b, &m, mv(target, true)).await;
    if mode == "survival" {
        reverted(&tps, BASE, &ctx, "survival through a wall");
    } else {
        accepted(
            &tps,
            &w,
            m.entity(),
            target,
            &ctx,
            "creative through a wall",
        );
    }
    m.assert_healthy();
}

/// VANILLA: `isEntityCollidingWithAnythingNew` applies in every non-spectator
///   mode; spectators have `noPhysics` (`Player.tick`: `noPhysics =
///   isSpectator()`), which skips the revert entirely.
/// EXPECT: a move into the wall (target box x 2.2..2.8 overlaps stone at x 2):
///   creative → reverted to the start; spectator → accepted.
/// DETECTS: creative wall clipping, or reverting spectators.
async fn into_wall(b: &Backend, mode: &str) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    block(b, [2, 64, 0], "stone", &[]).await;
    block(b, [2, 65, 0], "stone", &[]).await;
    set_mode(b, &m, MOVER, mode).await;
    if mode == "spectator" {
        spectator_watcher(b, &w, WATCHER, &m).await;
    }
    place(b, &m, MOVER, BASE).await;
    let target = [2.5, Y0, Z0];
    let (tps, ctx) = drive(b, &m, mv(target, true)).await;
    if mode == "spectator" {
        accepted(&tps, &w, m.entity(), target, &ctx, "spectator into a wall");
    } else {
        reverted(&tps, BASE, &ctx, &format!("{mode} into a wall"));
    }
    m.assert_healthy();
}

/// VANILLA: `isEntityCollidingWithAnythingNew` skips shapes that already
///   intersect the old box (`Shapes.joinIsNotEmpty(shape, oldShape, AND)`);
///   `Entity.collide` ignores a shape the box is already inside. A stone at
///   the player's feet also blocks `Player.updatePlayerPose` (no pose fits),
///   so the standing box keeps overlapping it.
/// EXPECT: inside the stone at (0, 64, 0), a move to x 0.625 is accepted; a
///   move to x 1.25 whose box reaches a second stone at (1, 64, 0) is
///   reverted to the start.
/// DETECTS: rejecting every move of a player inside a block, or not checking
///   newly reached blocks.
async fn inside_block(b: &Backend, into_other: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    block(b, [1, 64, 0], "stone", &[]).await;
    block(b, [0, 64, 0], "stone", &[]).await;
    b.tick(2).await;
    let target = if into_other {
        [1.25, Y0, Z0]
    } else {
        [0.625, Y0, Z0]
    };
    let (tps, ctx) = drive(b, &m, mv(target, true)).await;
    if into_other {
        reverted(&tps, BASE, &ctx, "from inside one block into another");
    } else {
        accepted(
            &tps,
            &w,
            m.entity(),
            target,
            &ctx,
            "within the block it is inside",
        );
    }
    m.assert_healthy();
}

/// VANILLA: the vertical error is always discarded (`yDist = 0.0D`), so a
///   vertical move whose path is blocked but whose target box is clear is
///   neither `fail` nor a new collision.
/// EXPECT: down: standing on a one-block stone floor (top y 70), a move to
///   y 66 below it is accepted. up: under a ceiling at y 66, a move to y 67
///   above it is accepted. The watcher sees the target.
/// DETECTS: vertical path checks that vanilla does not perform.
async fn vertical_phase(b: &Backend, down: bool) {
    let start = if down { [X0, 70.0, Z0] } else { BASE };
    let m = joined_at(b, MOVER, start).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    if down {
        block(b, [0, 69, 0], "stone", &[]).await;
    } else {
        block(b, [0, 66, 0], "stone", &[]).await;
    }
    place(b, &m, MOVER, start).await;
    let target = if down { [X0, 66.0, Z0] } else { [X0, 67.0, Z0] };
    let (tps, ctx) = drive(b, &m, mv(target, !down)).await;
    accepted(
        &tps,
        &w,
        m.entity(),
        target,
        &ctx,
        if down {
            "through the floor"
        } else {
            "through the ceiling"
        },
    );
    m.assert_healthy();
}

/// Vanilla's "moved wrongly" test for a +x move of a player standing still
/// in a block with stuck multiplier `mult` (`Vec3.multiply`, `pos.add`).
fn stuck_fails(x: f64, mult: f64) -> bool {
    let xd = x - X0;
    let nx = X0 + xd * mult;
    let r = x - nx;
    r * r + 0.0 * 0.0 + 0.0 * 0.0 > 0.0625
}

/// VANILLA: see module docs (stuck multipliers).
/// EXPECT: standing in `name` at (0, 64, 0), a +x move whose shortfall
///   `(1 - m) * dx` squared is at most 0.0625 is accepted at the full target
///   (watcher); one double further is reverted to the start.
/// WHY: boundary computed with vanilla's double arithmetic.
/// DETECTS: no server-side stuck multiplier, applying it to the result
///   instead of the check, wrong multipliers per block.
async fn stuck(
    b: &Backend,
    name: &str,
    props: &[(&str, &str)],
    weaving: bool,
    mult: f64,
    above: bool,
) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    if weaving {
        give_effect(b, &m, MOVER, "weaving", 0, 60).await;
    }
    block(b, [0, 64, 0], name, props).await;
    b.tick(2).await;
    let bound = first_true(X0, X0 + 1.0 / (1.0 - mult), |x| stuck_fails(x, mult));
    let x = if above { bound } else { bound.next_down() };
    let target = [x, Y0, Z0];
    let (tps, ctx) = drive(b, &m, mv(target, true)).await;
    let what = format!("{name} (multiplier {mult}) move to x {x}");
    if above {
        reverted(&tps, BASE, &ctx, &what);
    } else {
        accepted(&tps, &w, m.entity(), target, &ctx, &what);
    }
    m.assert_healthy();
}

/// VANILLA: creative players are stuck too (`Player.makeStuckInBlock` only
///   skips `abilities.flying`), but are exempt from `fail`.
/// EXPECT: a creative player in a cobweb moves 1 block in one packet: accepted.
/// DETECTS: enforcing the stuck shortfall on creative players.
async fn creative_in_cobweb(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    set_mode(b, &m, MOVER, "creative").await;
    block(b, [0, 64, 0], "cobweb", &[]).await;
    b.tick(2).await;
    let target = [X0 + 1.0, Y0, Z0];
    let (tps, ctx) = drive(b, &m, mv(target, true)).await;
    accepted(&tps, &w, m.entity(), target, &ctx, "creative in a cobweb");
    m.assert_healthy();
}

/// VANILLA: on revert, `teleport(start...)` is followed by
///   `player.doCheckFallDamage(getX() - startX, getY() - startY, getZ() -
///   startZ, isOnGround)`: zero delta, but `isOnGround` from the packet, so
///   `Entity.checkFallDamage` lands the accumulated fall distance
///   (`Block.fallOn` → `LivingEntity.causeFallDamage`,
///   `floor(fallDistance + 1.0E-6 - 3.0)`).
/// PATH: up to y 72 (resets the fall distance), across to x 4.5, down to 69
///   and 66 off ground (fall distance 6), then a landing packet into the
///   stone at (4, 64, 0) with onGround true: a new collision → reverted.
/// EXPECT: the revert to (4.5, 66, 0.5) and health 20 → 17.
/// DETECTS: discarding the fall when the landing move is rejected.
async fn reverted_landing(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    block(b, [4, 64, 0], "stone", &[]).await;
    b.tick(1).await;
    let path = [
        ([X0, 72.0, Z0], false),
        ([4.5, 72.0, Z0], false),
        ([4.5, 69.0, Z0], false),
        ([4.5, 66.0, Z0], false),
    ];
    begin_exact(b).await;
    for (p, g) in path {
        send_exact(b, &m, mv(p, g)).await;
        ticks_exact(b, 1).await;
    }
    let mark = m.mark();
    send_exact(b, &m, mv([4.5, 64.5, Z0], true)).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    reverted(
        &teleports(&ev),
        [4.5, 66.0, Z0],
        &quiet(&ev),
        "landing inside stone",
    );
    // The first SetHealth after the landing (natural regeneration heals only
    // after 10 hurt ticks, `FoodData.tick`).
    let health = ev.iter().find_map(|e| match e.pkt {
        Cb::Health { health, .. } => Some(health),
        _ => None,
    });
    assert_eq!(
        health,
        Some(17.0),
        "fall distance 6 lands on the reverted move: 3 damage:\n{}",
        quiet(&ev)
    );
    m.assert_healthy();
}

dual! {
    survival_move_through_wall_is_reverted / stock_survival_move_through_wall_is_reverted => through_wall("survival");
    creative_move_through_wall_is_accepted / stock_creative_move_through_wall_is_accepted => through_wall("creative");
    creative_move_into_wall_is_reverted / stock_creative_move_into_wall_is_reverted => into_wall("creative");
    spectator_move_into_wall_is_accepted / stock_spectator_move_into_wall_is_accepted => into_wall("spectator");
    move_within_block_player_is_inside_is_accepted / stock_move_within_block_player_is_inside_is_accepted => inside_block(false);
    move_from_inside_block_into_another_is_reverted / stock_move_from_inside_block_into_another_is_reverted => inside_block(true);
    move_down_through_one_block_floor_is_accepted / stock_move_down_through_one_block_floor_is_accepted => vertical_phase(true);
    move_up_through_ceiling_is_accepted / stock_move_up_through_ceiling_is_accepted => vertical_phase(false);
    cobweb_shortfall_at_limit_accepted / stock_cobweb_shortfall_at_limit_accepted => stuck("cobweb", &[], false, 0.25, false);
    cobweb_shortfall_above_limit_reverted / stock_cobweb_shortfall_above_limit_reverted => stuck("cobweb", &[], false, 0.25, true);
    weaving_cobweb_shortfall_at_limit_accepted / stock_weaving_cobweb_shortfall_at_limit_accepted => stuck("cobweb", &[], true, 0.5, false);
    weaving_cobweb_shortfall_above_limit_reverted / stock_weaving_cobweb_shortfall_above_limit_reverted => stuck("cobweb", &[], true, 0.5, true);
    powder_snow_shortfall_at_limit_accepted / stock_powder_snow_shortfall_at_limit_accepted => stuck("powder_snow", &[], false, 0.8999999761581421, false);
    powder_snow_shortfall_above_limit_reverted / stock_powder_snow_shortfall_above_limit_reverted => stuck("powder_snow", &[], false, 0.8999999761581421, true);
    sweet_berry_bush_shortfall_at_limit_accepted / stock_sweet_berry_bush_shortfall_at_limit_accepted => stuck("sweet_berry_bush", &[("age", "0")], false, 0.800000011920929, false);
    sweet_berry_bush_shortfall_above_limit_reverted / stock_sweet_berry_bush_shortfall_above_limit_reverted => stuck("sweet_berry_bush", &[("age", "0")], false, 0.800000011920929, true);
    creative_cobweb_long_step_is_accepted / stock_creative_cobweb_long_step_is_accepted => creative_in_cobweb();
    reverted_landing_still_applies_fall_damage / stock_reverted_landing_still_applies_fall_damage => reverted_landing();
}

#[test]
fn edge_move_stuck_bounds_self_check() {
    for m in [0.25, 0.5, 0.8999999761581421, 0.800000011920929] {
        let b = first_true(X0, X0 + 1.0 / (1.0 - m), |x| stuck_fails(x, m));
        assert!(stuck_fails(b, m) && !stuck_fails(b.next_down(), m));
        assert!(
            (b - X0 - 0.25 / (1.0 - m)).abs() < 1e-9,
            "multiplier {m}: {b}"
        );
    }
}
