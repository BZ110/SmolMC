//! Movement speed check ("moved too quickly") edge cases. Awaiting
//! independent validation.
//!
//! VANILLA (all cases): `server/network/ServerGamePacketListenerImpl.java`
//! `handleMovePlayer` → `handlePlayerPositionChange`. When
//! `level.tickRateManager().runsNormally()`, every movement packet (position,
//! rotation-only and status-only alike) increments `receivedMovePacketCount`;
//! `deltaPackets = receivedMovePacketCount - knownMovePacketCount`
//! (`knownMovePacketCount` is caught up in `tickPlayer` after every player
//! tick) and is reset to 1 when it exceeds 5. If `shouldCheckPlayerMovement`
//! (gamerule `player_movement_check`, and `elytra_movement_check` while
//! fall flying; no game-mode exemption) the move is rejected when
//! `movedDist - expectedDist > (double) (metersPerTick * (float)
//! deltaPackets)`, `metersPerTick` 300 when fall flying else 100,
//! `movedDist` the squared distance from `firstGood*` (the position at the
//! start of the tick, `resetPosition` in `tickPlayer`) and `expectedDist`
//! `player.getDeltaMovement().lengthSqr()`. The rejection is
//! `teleport(getX(), getY(), getZ(), getYRot(), getXRot())`: a
//! `ClientboundPlayerPositionPacket` with the current position, zero
//! motion, the current rotation and no relative flags. Requested
//! coordinates are first clamped (`clampHorizontal` ±3.0E7,
//! `clampVertical` ±2.0E7); only NaN is an invalid value
//! (`containsInvalidValues`), so an infinite coordinate is clamped and then
//! speed-checked.
//!
//! Trap: a resting server player's motion is `(0, RESTING_DM_Y, 0)`, so the
//! single-packet limit is `100 + 0.0784000015258789²`, not 100.

use super::edge_move_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;

const MOVER: &str = "Mover";
const WATCHER: &str = "Watcher";
const WATCH_POS: [f64; 3] = [X0, Y0, Z0 - 4.0];
/// Watcher view of an accepted move: `VecDeltaCodec` quantises tracked
/// deltas to 1/4096 block.
const SEEN_TOL: f64 = 1.0 / 4096.0;

/// Sends `packets` in one gap between player ticks, lets 3 ticks pass and
/// returns every PlayerPosition the mover received.
async fn drive(
    b: &Backend,
    m: &crate::vanilla_likeness::harness::Client,
    packets: Vec<Vec<u8>>,
) -> (Vec<Tp>, String) {
    begin_exact(b).await;
    let mark = m.mark();
    send_exact(b, m, packets).await;
    ticks_exact(b, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    (teleports(&ev), quiet(&ev))
}

fn assert_rejected(tps: &[Tp], at: [f64; 3], ctx: &str, what: &str) {
    let got: Vec<_> = tps.iter().map(|t| (t.1, t.2, t.3, t.4, t.5)).collect();
    assert_eq!(
        got,
        [(at, [0.0; 3], 0.0, 0.0, 0)],
        "{what}: vanilla rejects with one absolute teleport to {at:?}, zero motion, yaw/pitch 0:\n{ctx}"
    );
}

fn assert_accepted(
    tps: &[Tp],
    w: &crate::vanilla_likeness::harness::Client,
    id: i32,
    to: [f64; 3],
    ctx: &str,
    what: &str,
) {
    assert!(
        tps.is_empty(),
        "{what}: vanilla accepts the move (no PlayerPosition):\n{ctx}"
    );
    let seen = seen_pos(w, id);
    for i in 0..3 {
        assert!(
            (seen[i] - to[i]).abs() <= SEEN_TOL,
            "{what}: watcher must see the accepted position {to:?}, saw {seen:?}"
        );
    }
}

/// VANILLA: see module docs; one packet, `deltaPackets = 1`, resting motion.
/// EXPECT: the largest x whose `(x - 0.5)² - 0.0784000015258789² <= 100` is
///   accepted (watcher sees it); the next double is rejected back to the
///   start with zero motion and relatives 0.
/// WHY: boundary computed with vanilla's double arithmetic (`first_true`).
/// DETECTS: ignoring `expectedDist` (limit exactly 100), `>=` vs `>`,
///   squared-vs-linear distance.
async fn single_move(b: &Backend, above: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    let bound = speed_bound_x(BASE, Y0, Z0, RESTING_DM_Y, 100.0);
    assert!(
        bound > X0 + 10.0,
        "test design: the motion term widens the limit"
    );
    let x = if above { bound } else { bound.next_down() };
    let target = [x, Y0, Z0];
    let (tps, ctx) = drive(b, &m, mv(target, true)).await;
    if above {
        assert_rejected(&tps, BASE, &ctx, "one double above the resting limit");
    } else {
        assert_accepted(&tps, &w, m.entity(), target, &ctx, "at the resting limit");
    }
    m.assert_healthy();
}

/// VANILLA: second position packet of one server tick (separated by
///   ClientTickEnd, `receivedPositionThisTick`): `deltaPackets = 2`, the
///   distance is still measured from the start-of-tick position.
/// EXPECT: 0.125 then the limit-200 boundary: accepted at the last good
///   double, rejected one double above, back to the first packet's
///   position (x 0.625).
/// DETECTS: per-packet distance (from the last packet), no packet scaling.
async fn second_move(b: &Backend, above: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    let first = [X0 + 0.125, Y0, Z0];
    let bound = speed_bound_x(BASE, Y0, Z0, RESTING_DM_Y, 200.0);
    let x = if above { bound } else { bound.next_down() };
    let target = [x, Y0, Z0];
    let mut packets = mv(first, true);
    packets.extend(mv(target, true));
    let (tps, ctx) = drive(b, &m, packets).await;
    if above {
        assert_rejected(&tps, first, &ctx, "second packet one double above 200");
    } else {
        assert_accepted(&tps, &w, m.entity(), target, &ctx, "second packet at 200");
    }
    m.assert_healthy();
}

/// VANILLA: `if (deltaPackets > 5) deltaPackets = 1`.
/// EXPECT: `n - 1` steps of 1/16 then a final move to x0 + 12.25 (squared
///   distance 150.0625): the fifth packet has a 500 allowance and is
///   accepted; the sixth is back to 100 and is rejected to the fifth
///   packet's position (x0 + 5/16).
/// DETECTS: unbounded multiplier, or a missing multiplier.
async fn burst(b: &Backend, n: usize) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    let mut packets = Vec::new();
    let mut last = BASE;
    for k in 1..n {
        last = [X0 + 0.0625 * k as f64, Y0, Z0];
        packets.extend(mv(last, true));
    }
    let target = [X0 + 12.25, Y0, Z0];
    packets.extend(mv(target, true));
    let (tps, ctx) = drive(b, &m, packets).await;
    if n > 5 {
        assert_rejected(&tps, last, &ctx, &format!("packet {n} of a tick"));
    } else {
        assert_accepted(
            &tps,
            &w,
            m.entity(),
            target,
            &ctx,
            &format!("packet {n} of a tick"),
        );
    }
    m.assert_healthy();
}

/// VANILLA: rotation-only and status-only packets also reach
///   `handlePlayerPositionChange` (with the current position) and count
///   towards `deltaPackets`, without setting `receivedPositionThisTick`.
/// EXPECT: a rotation-only (or status-only) packet followed by a move to
///   x0 + 12.25 in the same tick is accepted (allowance 200); the same move
///   alone is rejected by the single-packet case above.
/// DETECTS: counting only position packets.
async fn non_position_then_move(b: &Backend, status: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    let target = [X0 + 12.25, Y0, Z0];
    let lead = if status {
        out::move_status(true)
    } else {
        out::move_rot(0.0, 0.0, true)
    };
    let mut packets = vec![lead];
    packets.extend(mv(target, true));
    let (tps, ctx) = drive(b, &m, packets).await;
    assert_accepted(
        &tps,
        &w,
        m.entity(),
        target,
        &ctx,
        "move after a non-position packet",
    );
    m.assert_healthy();
}

/// VANILLA: `shouldCheckPlayerMovement` has no game-mode exemption (only
///   `isSingleplayerOwner`, dimension change and the gamerules).
/// EXPECT: an 11-block move by a creative or spectator player is rejected
///   back to the start.
/// DETECTS: exempting creative/spectator from the speed check (they are
///   exempt only from "moved wrongly").
async fn mode_speed(b: &Backend, mode: &str) {
    let m = joined_at(b, MOVER, BASE).await;
    set_mode(b, &m, MOVER, mode).await;
    place(b, &m, MOVER, BASE).await;
    let (tps, ctx) = drive(b, &m, mv([X0 + 11.0, Y0, Z0], true)).await;
    assert_rejected(&tps, BASE, &ctx, &format!("{mode} 11-block move"));
    m.assert_healthy();
}

/// VANILLA: `containsInvalidValues` rejects only NaN; ±Infinity is clamped
///   by `clampHorizontal`/`clampVertical` to ±3.0E7 / ±2.0E7 and then fails
///   the speed check.
/// EXPECT: no Disconnect; one rejection teleport back to the start.
/// DETECTS: treating infinity as NaN (kick), or moving to the clamp bound.
async fn infinite(b: &Backend, axis: usize, value: f64, with_rot: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    let mut p = BASE;
    p[axis] = value;
    let packet = if with_rot {
        out::move_pos_rot(p, 0.0, 0.0, true)
    } else {
        out::move_pos(p, true)
    };
    let mark = m.mark();
    let (tps, ctx) = drive(b, &m, vec![packet, out::client_tick_end()]).await;
    assert!(
        disconnects(&m.events_since(mark)).is_empty(),
        "infinite coordinate is clamped, not a disconnect:\n{ctx}"
    );
    assert_rejected(&tps, BASE, &ctx, &format!("axis {axis} = {value}"));
    m.assert_healthy();
}

/// VANILLA: `shouldCheckPlayerMovement` returns false when gamerule
///   `player_movement_check` is false (`world/level/gamerules/GameRules.java`).
/// EXPECT: an 11-block move (rejected by default) is accepted.
/// DETECTS: ignoring the gamerule.
async fn movement_check_off(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    op_setup(
        b,
        &m,
        "gamerule player_movement_check false",
        "is now set to",
        "commands.gamerule.set[",
    )
    .await;
    let target = [X0 + 11.0, Y0, Z0];
    let (tps, ctx) = drive(b, &m, mv(target, true)).await;
    assert_accepted(
        &tps,
        &w,
        m.entity(),
        target,
        &ctx,
        "player_movement_check false",
    );
    m.assert_healthy();
}

/// VANILLA: one tick: (1) move up 3 with onGround false from the ground:
///   `player.onGround() && !isOnGround && movedUpwards` → `jumpFromGround`,
///   motion `(0, (double) 0.42F, 0)`; (2) START_FALL_FLYING:
///   `Player.tryToStartFallFlying` → `canGlide` (not on ground — the packet
///   set `onGround` false —, not a passenger, no levitation, an item with
///   `GLIDER` in its `EQUIPPABLE` slot that `!nextDamageWillBreak`) →
///   shared flag 7; (3) a horizontal move: `isFallFlying`, so
///   `metersPerTick = 300`, `deltaPackets = 2`, `expectedDist = 0.42F²`.
/// EXPECT: with an elytra the boundary of `600 + 0.42F²` holds (accepted at
///   the last good double, rejected one above, back to (x0, y0 + 3, z0));
///   without an elytra the same accepted distance is rejected (limit 200).
/// DETECTS: no fall-flying allowance, wrong multiplier, not scaling it by
///   packets, using the pre-jump motion.
async fn glide(b: &Backend, elytra: bool, above: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    if elytra {
        equip_chest(b, &m, MOVER, "elytra").await;
        place(b, &m, MOVER, BASE).await;
    }
    let up = [X0, Y0 + 3.0, Z0];
    let bound = speed_bound_x(BASE, Y0 + 3.0, Z0, JUMP_DM_Y, 600.0);
    let x = if above { bound } else { bound.next_down() };
    let target = [x, Y0 + 3.0, Z0];
    let mut packets = mv(up, false);
    packets.push(out::player_command(m.entity(), START_FALL_FLYING, 0));
    packets.extend(mv(target, false));
    let (tps, ctx) = drive(b, &m, packets).await;
    if elytra && !above {
        assert_accepted(
            &tps,
            &w,
            m.entity(),
            target,
            &ctx,
            "gliding at 600 + 0.42F²",
        );
    } else {
        assert_rejected(
            &tps,
            up,
            &ctx,
            if elytra {
                "gliding one double above 600 + 0.42F²"
            } else {
                "no elytra: limit 200"
            },
        );
    }
    m.assert_healthy();
}

/// VANILLA: `shouldCheckPlayerMovement`: `!isFallFlying ||
///   elytra_movement_check`; with the gamerule false a gliding player is
///   not speed-checked at all.
/// EXPECT: the glide sequence with a 30-block second move is accepted.
/// DETECTS: ignoring `elytra_movement_check`.
async fn glide_check_off(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    equip_chest(b, &m, MOVER, "elytra").await;
    place(b, &m, MOVER, BASE).await;
    op_setup(
        b,
        &m,
        "gamerule elytra_movement_check false",
        "is now set to",
        "commands.gamerule.set[",
    )
    .await;
    let up = [X0, Y0 + 3.0, Z0];
    let target = [X0 + 30.0, Y0 + 3.0, Z0];
    let mut packets = mv(up, false);
    packets.push(out::player_command(m.entity(), START_FALL_FLYING, 0));
    packets.extend(mv(target, false));
    let (tps, ctx) = drive(b, &m, packets).await;
    assert_accepted(
        &tps,
        &w,
        m.entity(),
        target,
        &ctx,
        "elytra_movement_check false",
    );
    m.assert_healthy();
}

dual! {
    single_move_at_resting_limit_accepted / stock_single_move_at_resting_limit_accepted => single_move(false);
    single_move_one_double_above_resting_limit_rejected / stock_single_move_one_double_above_resting_limit_rejected => single_move(true);
    second_move_in_tick_at_limit_200_accepted / stock_second_move_in_tick_at_limit_200_accepted => second_move(false);
    second_move_in_tick_above_limit_200_rejected / stock_second_move_in_tick_above_limit_200_rejected => second_move(true);
    fifth_move_in_tick_keeps_multiplier_500 / stock_fifth_move_in_tick_keeps_multiplier_500 => burst(5);
    sixth_move_in_tick_resets_multiplier_to_one / stock_sixth_move_in_tick_resets_multiplier_to_one => burst(6);
    rotation_only_packet_counts_towards_allowance / stock_rotation_only_packet_counts_towards_allowance => non_position_then_move(false);
    status_only_packet_counts_towards_allowance / stock_status_only_packet_counts_towards_allowance => non_position_then_move(true);
    creative_player_is_speed_checked / stock_creative_player_is_speed_checked => mode_speed("creative");
    spectator_player_is_speed_checked / stock_spectator_player_is_speed_checked => mode_speed("spectator");
    positive_infinite_x_is_clamped_and_rejected / stock_positive_infinite_x_is_clamped_and_rejected => infinite(0, f64::INFINITY, false);
    negative_infinite_y_is_clamped_and_rejected / stock_negative_infinite_y_is_clamped_and_rejected => infinite(1, f64::NEG_INFINITY, false);
    positive_infinite_z_pos_rot_is_clamped_and_rejected / stock_positive_infinite_z_pos_rot_is_clamped_and_rejected => infinite(2, f64::INFINITY, true);
    negative_infinite_x_pos_rot_is_clamped_and_rejected / stock_negative_infinite_x_pos_rot_is_clamped_and_rejected => infinite(0, f64::NEG_INFINITY, true);
    player_movement_check_false_accepts_eleven_blocks / stock_player_movement_check_false_accepts_eleven_blocks => movement_check_off();
    gliding_second_move_at_limit_600_accepted / stock_gliding_second_move_at_limit_600_accepted => glide(true, false);
    gliding_second_move_above_limit_600_rejected / stock_gliding_second_move_above_limit_600_rejected => glide(true, true);
    without_elytra_same_move_rejected_at_limit_200 / stock_without_elytra_same_move_rejected_at_limit_200 => glide(false, false);
    elytra_movement_check_false_accepts_thirty_block_glide / stock_elytra_movement_check_false_accepts_thirty_block_glide => glide_check_off();
}

#[test]
fn edge_move_speed_bounds_self_check() {
    // Resting single-packet limit lies strictly above 10 blocks.
    let b1 = speed_bound_x(BASE, Y0, Z0, RESTING_DM_Y, 100.0);
    assert!(too_fast(BASE, [b1, Y0, Z0], RESTING_DM_Y, 100.0));
    assert!(!too_fast(
        BASE,
        [b1.next_down(), Y0, Z0],
        RESTING_DM_Y,
        100.0
    ));
    assert!((b1 - X0 - (100.0 + RESTING_DM_Y * RESTING_DM_Y).sqrt()).abs() < 1e-9);
    // Without the motion term 10.0 exactly would already be the last good x.
    assert!(!too_fast(BASE, [X0 + 10.0, Y0, Z0], 0.0, 100.0));
    assert!(too_fast(BASE, [(X0 + 10.0).next_up(), Y0, Z0], 0.0, 100.0));
    // 12.25 blocks: above 100 + E, below 200 + E.
    assert!(too_fast(BASE, [X0 + 12.25, Y0, Z0], RESTING_DM_Y, 100.0));
    assert!(!too_fast(BASE, [X0 + 12.25, Y0, Z0], RESTING_DM_Y, 200.0));
}
