//! Teleport acknowledgement and relative-flag edge cases. Awaiting
//! independent validation.
//!
//! VANILLA: `server/network/ServerGamePacketListenerImpl.java`:
//! - `teleport(PositionMoveRotation, Set<Relative>)` sets
//!   `awaitingTeleportTime = tickCount`, increments `awaitingTeleport`,
//!   applies the destination (`Entity.teleportSetPosition`, which also sets
//!   the motion to the destination's — zero without DELTA flags), stores
//!   `awaitingPositionFromClient` and sends
//!   `ClientboundPlayerPositionPacket(id, destination, relatives)`.
//! - `handleAcceptTeleportPacket`: only `id == awaitingTeleport` is
//!   considered; then a null `awaitingPositionFromClient` or invalid values
//!   (`containsInvalidValues`: NaN position, non-finite rotation) disconnect
//!   with `multiplayer.disconnect.invalid_player_movement`; otherwise the
//!   player snaps to the awaited position (`lastGood*` too), the awaited
//!   position is cleared and the packet's own position goes through
//!   `handlePlayerPositionChange(x, y, z, yRot, xRot, false, false)`.
//! - `handleMovePlayer` while a teleport is awaited: `updateAwaitingTeleport`
//!   resends (`teleport(awaited, getYRot(), getXRot())`, new id) when
//!   `tickCount - awaitingTeleportTime > 20`, and the packet only applies
//!   its rotation (`absSnapRotationTo(wrapDegrees(yRot), wrapDegrees(xRot))`).
//! - `world/entity/Relative.java`: X 0, Y 1, Z 2, Y_ROT 3, X_ROT 4,
//!   DELTA_X 5, DELTA_Y 6, DELTA_Z 7, ROTATE_DELTA 8 (bit = 1 << ordinal).
//!
//! Pending teleports without operator commands come from a reverted move
//! into a wall (`isEntityCollidingWithAnythingNew` → `teleport(start)`);
//! the client's automatic acknowledgement is switched off for those cases.

use super::edge_move_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Spec};

const MOVER: &str = "Mover";
const WATCHER: &str = "Watcher";
const WATCH_POS: [f64; 3] = [X0, Y0, Z0 - 4.0];
const INVALID: &str = "multiplayer.disconnect.invalid_player_movement";
const SEEN_TOL: f64 = 1.0 / 4096.0;

/// Inside an exact segment: a move into a wall is reverted (a new
/// collision: `teleport(start)`, motion zeroed), the reply is read after
/// one player tick, and the pending teleport id is returned. The automatic
/// acknowledgement is switched off. Stock handles client packets at the
/// start of the next tick (`MinecraftServer` `packetProcessor
/// .processQueuedPackets` before `tickServer`), i.e. before that tick's
/// player tick, exactly as SmolMC's virtual clock is driven here.
async fn pending(b: &Backend, m: &Client) -> i32 {
    m.st().auto.teleport = false;
    let mark = m.mark();
    send_exact(b, m, mv([X0 - 2.0, Y0, Z0], true)).await;
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    let ev = m.events_since(mark);
    let tps = teleports(&ev);
    assert_eq!(
        tps.len(),
        1,
        "PRECONDITION: one revert teleport for the move into the wall:\n{}",
        quiet(&ev)
    );
    tps[0].0
}

/// Wall at x -2 (y 64 and 65) used by [`pending`].
async fn wall(b: &Backend) {
    block(b, [-2, 64, 0], "stone", &[]).await;
    block(b, [-2, 65, 0], "stone", &[]).await;
    b.tick(1).await;
}

/// VANILLA: matching id, invalid values → disconnect (see module docs);
///   with a non-matching id the packet is ignored before any value check.
/// EXPECT: matching id with NaN x → `invalid_player_movement`; id + 1 with
///   NaN x → no disconnect, connection healthy.
/// DETECTS: checking values before the id, or ignoring invalid
///   acknowledgements.
async fn accept_nan(b: &Backend, matching: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    wall(b).await;
    begin_exact(b).await;
    let id = pending(b, &m).await;
    let mark = m.mark();
    let ack_id = if matching { id } else { id + 1 };
    send_exact(
        b,
        &m,
        vec![out::accept_teleport(ack_id, [f64::NAN, Y0, Z0], 0.0, 0.0)],
    )
    .await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    if matching {
        assert_eq!(
            disconnects(&ev),
            [INVALID],
            "NaN acknowledgement:\n{}",
            quiet(&ev)
        );
    } else {
        assert!(
            disconnects(&ev).is_empty(),
            "wrong-id acknowledgement is ignored:\n{}",
            quiet(&ev)
        );
        m.assert_healthy();
    }
}

/// VANILLA: the first matching acknowledgement clears
///   `awaitingPositionFromClient`; a second one with the same id finds it
///   null → disconnect.
/// EXPECT: two identical valid acknowledgements: `invalid_player_movement`
///   after the second.
/// DETECTS: idempotent acknowledgement handling.
async fn duplicate_accept(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    wall(b).await;
    begin_exact(b).await;
    let id = pending(b, &m).await;
    let mark = m.mark();
    send_exact(b, &m, vec![out::accept_teleport(id, BASE, 0.0, 0.0)]).await;
    let after_first = disconnects(&m.events_since(mark));
    send_exact(b, &m, vec![out::accept_teleport(id, BASE, 0.0, 0.0)]).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    assert!(
        after_first.is_empty(),
        "first acknowledgement is valid:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        disconnects(&ev),
        [INVALID],
        "duplicate acknowledgement:\n{}",
        quiet(&ev)
    );
}

/// VANILLA: see module docs (`updateAwaitingTeleport`, `absSnapRotationTo`).
/// PATH: the revert is handled before player tick 1 of the window; 19 more
///   ticks make age 20.
/// EXPECT: at age 20 a position+rotation packet to x 3.5 (yaw 90, pitch
///   30) gets no resend; at age 21 a status-only packet triggers exactly one
///   resend: id + 1, the awaited start position (not 3.5), zero motion,
///   yaw 90, pitch 30, relatives 0.
/// DETECTS: applying positions while awaiting, dropping the rotation,
///   off-by-one resend age, resending only for position packets.
async fn pending_rotation(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    wall(b).await;
    begin_exact(b).await;
    let id = pending(b, &m).await;
    ticks_exact(b, 19).await;
    let mark = m.mark();
    send_exact(
        b,
        &m,
        vec![
            out::move_pos_rot([3.5, Y0, Z0], 90.0, 30.0, true),
            out::client_tick_end(),
        ],
    )
    .await;
    settle_exact(b).await;
    let at_20 = teleports(&m.events_since(mark));
    ticks_exact(b, 1).await;
    send_exact(b, &m, vec![out::move_status(true), out::client_tick_end()]).await;
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    assert!(at_20.is_empty(), "no resend at age 20:\n{}", quiet(&ev));
    assert_eq!(
        teleports(&ev),
        [(id + 1, BASE, [0.0; 3], 90.0, 30.0, 0)],
        "status-only packet at age 21 resends with the applied rotation:\n{}",
        quiet(&ev)
    );
    m.assert_healthy();
}

/// VANILLA: the acknowledged position is a movement from the awaited one.
///   It is sent one player tick after the revert: that tick's travel gave
///   the teleport-zeroed player its resting motion again and reset the
///   packet count, so the acknowledgement is speed-checked like a single
///   packet (`100 + RESTING_DM_Y²`) from the awaited start.
/// EXPECT: small: acknowledging at start + (0.5, 0, 0) moves the player there
///   (watcher), no further teleport. bound: acknowledging at the last good
///   x of the resting single-packet limit is accepted; one double above is
///   rejected with one more teleport (id + 1) to the start.
/// DETECTS: ignoring the acknowledged position, or not speed-checking it.
async fn accept_moves(b: &Backend, kind: &str) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    wall(b).await;
    let bound = speed_bound_x(BASE, Y0, Z0, RESTING_DM_Y, 100.0);
    let target = match kind {
        "small" => [X0 + 0.5, Y0, Z0],
        "at" => [bound.next_down(), Y0, Z0],
        _ => [bound, Y0, Z0],
    };
    begin_exact(b).await;
    let id = pending(b, &m).await;
    let mark = m.mark();
    send_exact(b, &m, vec![out::accept_teleport(id, target, 0.0, 0.0)]).await;
    ticks_exact(b, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    let tps = teleports(&ev);
    if kind == "above" {
        let got: Vec<_> = tps.iter().map(|t| (t.0, t.1, t.5)).collect();
        assert_eq!(
            got,
            [(id + 1, BASE, 0)],
            "acknowledged position above 200:\n{}",
            quiet(&ev)
        );
    } else {
        assert!(
            tps.is_empty(),
            "acknowledged position {target:?} accepted:\n{}",
            quiet(&ev)
        );
        let seen = seen_pos(&w, m.entity());
        for i in 0..3 {
            assert!(
                (seen[i] - target[i]).abs() <= SEEN_TOL,
                "watcher must see {target:?}, saw {seen:?}"
            );
        }
    }
    m.assert_healthy();
}

/// VANILLA: `server/commands/TeleportCommand.java` `getRelatives`:
///   `Relative.direction` (DELTA_*) and `Relative.position` for each relative
///   coordinate, `Relative.ROTATION` when no rotation is given, otherwise
///   `Relative.rotation(yaw relative, pitch relative)`; `performTeleport`
///   sends relative components as differences to the current value and
///   absolute ones as is (`WorldCoordinate` centres absolute integer x/z).
///   `ServerPlayer.teleport` → `connection.teleport(PositionMoveRotation.of
///   (transition), relatives)` with zero motion.
/// EXPECT: the exact (pos, vel, yaw, pitch, relatives) of the PlayerPosition
///   for each command, sent by the operator player itself at (0.5, 64, 0.5)
///   with the given yaw and pitch 0.
/// DETECTS: wrong bit layout, missing DELTA bits, absolute values sent as
///   relative or vice versa, uncentred coordinates.
async fn tp_flags(b: &Backend, cmd: &str, yaw: f32, want: ([f64; 3], f32, f32, i32)) {
    let m = joined_at(b, MOVER, BASE).await;
    make_operator(b, &m, MOVER).await;
    m.send_all(vec![out::move_rot(yaw, 0.0, true), out::client_tick_end()]);
    b.quiet().await;
    b.tick(2).await;
    let mark = m.mark();
    m.send(out::chat_command(cmd));
    b.quiet().await;
    b.until(&m, 5, "teleport packet", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    let ev = m.events_since(mark);
    let got: Vec<_> = teleports(&ev)
        .iter()
        .map(|t| (t.1, t.2, t.3, t.4, t.5))
        .collect();
    assert_eq!(
        got,
        [(want.0, [0.0; 3], want.1, want.2, want.3)],
        "`/{cmd}` (yaw {yaw}):\n{}",
        quiet(&ev)
    );
    m.assert_healthy();
}

/// VANILLA: `server/commands/RotateCommand.java` `rotate`: relative
///   components as differences; `ServerPlayer.forceSetRotation` sends
///   `ClientboundPlayerRotationPacket(yRot, relativeY, xRot, relativeX)`.
/// EXPECT: the exact rotation packet, no PlayerPosition.
/// DETECTS: sending rotation as a teleport, wrong relative flags.
async fn rotate(b: &Backend, cmd: &str, yaw: f32, want: (f32, bool, f32, bool)) {
    let m = joined_at(b, MOVER, BASE).await;
    make_operator(b, &m, MOVER).await;
    m.send_all(vec![out::move_rot(yaw, 0.0, true), out::client_tick_end()]);
    b.quiet().await;
    b.tick(2).await;
    let mark = m.mark();
    m.send(out::chat_command(cmd));
    b.quiet().await;
    b.until(&m, 5, "rotation packet", |st| {
        !rotations(&st.events[mark..]).is_empty()
    })
    .await;
    let ev = m.events_since(mark);
    assert_eq!(
        rotations(&ev),
        [want],
        "`/{cmd}` (yaw {yaw}):\n{}",
        quiet(&ev)
    );
    assert!(teleports(&ev).is_empty(), "/rotate sends no PlayerPosition");
    m.assert_healthy();
}

/// VANILLA: `FarmlandBlock.fallOn`: `nextFloat() < fallDistance - 0.5`
///   (certain for a fall of 3) by a player outside spawn protection with
///   `0.6² * 1.8 > 0.512` → `turnToBaseBlock` → `Block.pushEntitiesUp(farmland,
///   dirt)`: `offset = Shapes.collide(Y, box.move(0, 1, 0), [dirt minus
///   farmland], -1.0)` = 64.0 - 64.9375 → `teleportRelative(0, 1 + offset,
///   0)`; `ServerPlayer.teleportRelative` uses `Relative.ALL`.
/// PATH: farmland at (0, 63, 0); up to y 66.9375 off ground; land at 63.9375
///   on ground (`Entity.checkFallDamage` adds the 3-block drop before
///   `fallOn`; fall damage floor(3 + 1.0E-6 - 3) = 0).
/// EXPECT: PlayerPosition pos (0, 0.0625, 0), zero motion, yaw 0, pitch 0,
///   relatives 511 (all nine flags, including ROTATE_DELTA).
/// DETECTS: no trampling push, absolute push, missing flag bits.
async fn farmland_push(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    block(b, [0, 63, 0], "farmland", &[]).await;
    b.tick(1).await;
    begin_exact(b).await;
    send_exact(b, &m, mv([X0, 66.9375, Z0], false)).await;
    ticks_exact(b, 1).await;
    let mark = m.mark();
    send_exact(b, &m, mv([X0, 63.9375, Z0], true)).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    let got: Vec<_> = teleports(&ev)
        .iter()
        .map(|t| (t.1, t.2, t.3, t.4, t.5))
        .collect();
    assert_eq!(
        got,
        [([0.0, 0.0625, 0.0], [0.0; 3], 0.0, 0.0, 511)],
        "trampled farmland pushes the player up with every relative flag:\n{}",
        quiet(&ev)
    );
    m.assert_healthy();
}

dual! {
    accept_with_nan_and_matching_id_disconnects / stock_accept_with_nan_and_matching_id_disconnects => accept_nan(true);
    accept_with_nan_and_wrong_id_is_ignored / stock_accept_with_nan_and_wrong_id_is_ignored => accept_nan(false);
    duplicate_accept_disconnects / stock_duplicate_accept_disconnects => duplicate_accept();
    pending_teleport_applies_rotation_and_resends_on_status_at_age_21 / stock_pending_teleport_applies_rotation_and_resends_on_status_at_age_21 => pending_rotation();
    accept_position_offset_is_applied_as_movement / stock_accept_position_offset_is_applied_as_movement => accept_moves("small");
    accept_position_at_two_packet_limit_accepted / stock_accept_position_at_two_packet_limit_accepted => accept_moves("at");
    accept_position_above_two_packet_limit_rejected / stock_accept_position_above_two_packet_limit_rejected => accept_moves("above");
    tp_relative_position_sets_all_position_and_delta_bits / stock_tp_relative_position_sets_all_position_and_delta_bits => tp_flags("tp Mover ~1 ~ ~", 0.0, ([1.0, 0.0, 0.0], 0.0, 0.0, 255));
    tp_absolute_without_rotation_keeps_rotation_relative / stock_tp_absolute_without_rotation_keeps_rotation_relative => tp_flags("tp Mover 10 64 10", 45.0, ([10.5, 64.0, 10.5], 0.0, 0.0, 24));
    tp_absolute_with_rotation_has_no_relative_bits / stock_tp_absolute_with_rotation_has_no_relative_bits => tp_flags("tp Mover 10 64 10 90 45", 45.0, ([10.5, 64.0, 10.5], 90.0, 45.0, 0));
    tp_relative_rotation_sends_differences / stock_tp_relative_rotation_sends_differences => tp_flags("tp Mover 10 64 10 ~30 ~-10", 45.0, ([10.5, 64.0, 10.5], 30.0, -10.0, 24));
    tp_relative_yaw_only_sets_y_rot_bit / stock_tp_relative_yaw_only_sets_y_rot_bit => tp_flags("tp Mover 10 64 10 ~30 20", 45.0, ([10.5, 64.0, 10.5], 30.0, 20.0, 8));
    tp_relative_y_only_sets_y_and_delta_y_bits / stock_tp_relative_y_only_sets_y_and_delta_y_bits => tp_flags("tp Mover 10 ~ 10", 0.0, ([10.5, 0.0, 10.5], 0.0, 0.0, 90));
    rotate_absolute_sends_rotation_packet / stock_rotate_absolute_sends_rotation_packet => rotate("rotate Mover 30 40", 45.0, (30.0, false, 40.0, false));
    rotate_relative_sends_differences / stock_rotate_relative_sends_differences => rotate("rotate Mover ~10 ~-5", 45.0, (10.0, true, -5.0, true));
    trampled_farmland_pushes_player_with_all_relative_flags / stock_trampled_farmland_pushes_player_with_all_relative_flags => farmland_push();
}
