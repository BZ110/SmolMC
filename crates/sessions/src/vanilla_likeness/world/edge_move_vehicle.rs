//! Vehicle movement validation and rider commands. Awaiting independent
//! validation.
//!
//! VANILLA: `server/network/ServerGamePacketListenerImpl.java`
//! `handleMoveVehicle`: invalid values (NaN position, non-finite rotation)
//! disconnect with `multiplayer.disconnect.invalid_vehicle_movement` before
//! anything else, ridden or not. For the vehicle the player controls (and
//! that `tickPlayer` recorded as `lastVehicle`): target clamped like the
//! player's; rejected with `ClientboundMoveVehiclePacket.fromEntity(vehicle)`
//! when `movedDist - vehicle.getDeltaMovement().lengthSqr() > 100.0D`,
//! measured from `vehicleFirstGood*` (start of the tick), with no
//! per-packet multiplier and no gamerule; then `vehicle.move(PLAYER, ...)`,
//! the same always-zeroed vertical error and 0.0625 "moved wrongly"
//! threshold, reverting with `absSnapTo(old)` plus the same packet. For a
//! vehicle the player rides but does not control: the vehicle position is
//! re-sent when `tickCount - vehiclePositionLastResetAt > 20 ||
//! distanceToSqr(target) > 1`, which then records `tickCount`.
//! `AbstractBoat.tick`: a player-controlled boat is not simulated on the
//! server and its motion is zero; `getControllingPassenger` is the first
//! player passenger. Minecarts keep `Entity.getControllingPassenger` (null).
//!
//! `handlePlayerCommand`: START_RIDING_JUMP calls `handleStartJump(data)`
//! on `getControlledVehicle()` when it `canJump()` (`AbstractHorse`: saddled)
//! and `data > 0` (`AbstractHorse.handleStartJump` → `playJumpSound` →
//! `entity.horse.jump`, volume 0.4, pitch 1.0, NEUTRAL); OPEN_INVENTORY calls
//! `openCustomInventoryScreen` on `getVehicle()` (`AbstractHorse`: tamed only
//! → `ClientboundMountScreenOpenPacket`).

use super::edge_move_support::*;
use crate::vanilla_likeness::combat::{SRC_NEUTRAL, sounds};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Spec};
use crate::vanilla_likeness::vanilla::play_cb as cb;

const MOVER: &str = "Mover";
const WATCHER: &str = "Watcher";
const WATCH_POS: [f64; 3] = [X0, Y0, Z0 - 4.0];
const VEHICLE_AT: [f64; 3] = [X0, Y0, Z0 + 2.0];

/// Rider on a fresh `kind` (with `nbt`), a watcher, and the vehicle's id and
/// exact position.
async fn ride(b: &Backend, kind: &str, nbt: &str) -> (Client, Client, i32, [f64; 3]) {
    let m = joined_at(b, MOVER, BASE).await;
    let w = watcher(b, WATCHER, WATCH_POS, &m).await;
    let v = summon(b, &m, &w, kind, VEHICLE_AT, nbt).await;
    b.tick(3).await;
    mount(b, &m, v).await;
    let p = seen_pos(&w, v);
    (m, w, v, p)
}

/// Sends vehicle packets in one tick gap and returns the vehicle
/// corrections and the event listing.
async fn drive(
    b: &Backend,
    m: &Client,
    packets: Vec<Vec<u8>>,
) -> (Vec<([f64; 3], f32, f32)>, String) {
    begin_exact(b).await;
    let mark = m.mark();
    send_exact(b, m, packets).await;
    ticks_exact(b, 3).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    (vehicle_corrections(&ev), quiet(&ev))
}

fn corrected_to(c: &[([f64; 3], f32, f32)], to: [f64; 3], ctx: &str, what: &str) {
    let got: Vec<_> = c.iter().map(|c| c.0).collect();
    assert_eq!(got, [to], "{what}: one MoveVehicle back to {to:?}:\n{ctx}");
}

/// VANILLA: see module docs; boat motion zero, so the limit is exactly 100.
/// EXPECT: a move to `x0 + 10` is accepted (watcher sees it, no
///   MoveVehicle); the next double is rejected to the old position.
/// DETECTS: no vehicle speed check, `>=` vs `>`, the player's motion term.
async fn boat_speed(b: &Backend, above: bool) {
    let (m, w, v, p) = ride(b, "oak_boat", "").await;
    let bound = speed_bound_x(p, p[1], p[2], 0.0, 100.0);
    let x = if above { bound } else { bound.next_down() };
    assert_eq!(
        bound.next_down(),
        p[0] + 10.0,
        "test design: exact 100 at +10"
    );
    let target = [x, p[1], p[2]];
    let (c, ctx) = drive(b, &m, vec![move_vehicle(target, 0.0, 0.0, true)]).await;
    if above {
        corrected_to(&c, p, &ctx, "one double above 100");
        assert_eq!(seen_pos(&w, v), p, "rejected vehicle stays");
    } else {
        assert!(c.is_empty(), "at exactly 100: accepted:\n{ctx}");
        let seen = seen_pos(&w, v);
        assert!(
            (seen[0] - x).abs() <= 1.0 / 4096.0,
            "watcher sees the boat at {x}, saw {seen:?}"
        );
    }
    m.assert_healthy();
}

/// VANILLA: no `deltaPackets` multiplier for vehicles; the distance is from
///   the start of the tick.
/// EXPECT: +5 accepted, then +10.5 in the same tick (110.25) rejected back to
///   +5.
/// DETECTS: scaling the vehicle limit with packets, per-packet distance.
async fn boat_two_packets(b: &Backend) {
    let (m, _w, _v, p) = ride(b, "oak_boat", "").await;
    let first = [p[0] + 5.0, p[1], p[2]];
    let (c, ctx) = drive(
        b,
        &m,
        vec![
            move_vehicle(first, 0.0, 0.0, true),
            move_vehicle([p[0] + 10.5, p[1], p[2]], 0.0, 0.0, true),
        ],
    )
    .await;
    corrected_to(&c, first, &ctx, "second vehicle packet at 10.5");
    m.assert_healthy();
}

/// VANILLA: infinite coordinates are clamped (`clampHorizontal`) and then
///   fail the vehicle speed check; only NaN is invalid.
/// EXPECT: +Infinity x: one MoveVehicle back, no disconnect.
/// DETECTS: kicking for infinity, or moving to the clamp bound.
async fn boat_infinite(b: &Backend) {
    let (m, _w, _v, p) = ride(b, "oak_boat", "").await;
    let mark = m.mark();
    let (c, ctx) = drive(
        b,
        &m,
        vec![move_vehicle([f64::INFINITY, p[1], p[2]], 0.0, 0.0, true)],
    )
    .await;
    assert!(
        disconnects(&m.events_since(mark)).is_empty(),
        "no disconnect:\n{ctx}"
    );
    corrected_to(&c, p, &ctx, "infinite vehicle x");
    m.assert_healthy();
}

/// VANILLA: vehicle "moved wrongly": a 2-high wall at x 2 stops the boat
///   (half width 0.6875) at x 1.3125, 2.1875 short of x 3.5; the old box is
///   clear → `absSnapTo(old)` and MoveVehicle.
/// EXPECT: one MoveVehicle back to the start; the watcher's boat stays.
/// DETECTS: vehicles phasing through walls.
async fn boat_through_wall(b: &Backend) {
    let (m, w, v, p) = ride(b, "oak_boat", "").await;
    block(b, [2, 64, 2], "stone", &[]).await;
    block(b, [2, 65, 2], "stone", &[]).await;
    b.tick(1).await;
    let (c, ctx) = drive(b, &m, vec![move_vehicle([3.5, p[1], p[2]], 0.0, 0.0, true)]).await;
    corrected_to(&c, p, &ctx, "boat through a wall");
    assert_eq!(seen_pos(&w, v), p, "reverted boat stays");
    m.assert_healthy();
}

/// VANILLA: `containsInvalidValues` is checked first, even on foot.
/// EXPECT: `multiplayer.disconnect.invalid_vehicle_movement` for a NaN x or
///   an infinite yaw from a player who rides nothing.
/// DETECTS: ignoring vehicle packets without a vehicle before validation.
async fn invalid_on_foot(b: &Backend, nan: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    let packet = if nan {
        move_vehicle([f64::NAN, Y0, Z0], 0.0, 0.0, true)
    } else {
        move_vehicle(BASE, f32::INFINITY, 0.0, true)
    };
    let mark = m.mark();
    m.send(packet);
    b.quiet().await;
    b.until(&m, 3, "disconnect", |st| st.closed.is_some()).await;
    let ev = m.events_since(mark);
    assert_eq!(
        disconnects(&ev),
        ["multiplayer.disconnect.invalid_vehicle_movement"],
        "{}",
        quiet(&ev)
    );
}

/// VANILLA: the non-controlling branch (see module docs); the counter
///   starts at 0, so the first packet long after joining is re-sent.
/// EXPECT: a 0.25 move: MoveVehicle with the cart's position; after `wait`
///   more ticks another 0.25 move: re-sent only if `wait > 20`.
/// DETECTS: off-by-one reset cadence, a minecart following the rider.
async fn cart_cadence(b: &Backend, wait: u64) {
    let (m, _w, _v, p) = ride(b, "minecart", "").await;
    let small = [p[0] + 0.25, p[1], p[2]];
    begin_exact(b).await;
    let mark = m.mark();
    send_exact(b, &m, vec![move_vehicle(small, 0.0, 0.0, true)]).await;
    ticks_exact(b, wait).await;
    settle_exact(b).await;
    let first: Vec<_> = vehicle_corrections(&m.events_since(mark))
        .iter()
        .map(|c| c.0)
        .collect();
    let mark2 = m.mark();
    send_exact(b, &m, vec![move_vehicle(small, 0.0, 0.0, true)]).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    assert_eq!(
        first,
        [p],
        "first packet re-sends the cart position:\n{}",
        quiet(&ev)
    );
    let second: Vec<_> = vehicle_corrections(&m.events_since(mark2))
        .iter()
        .map(|c| c.0)
        .collect();
    let want: Vec<[f64; 3]> = if wait > 20 { vec![p] } else { vec![] };
    assert_eq!(
        second,
        want,
        "packet {wait} ticks after the reset:\n{}",
        quiet(&ev)
    );
    m.assert_healthy();
}

/// VANILLA: within 20 ticks of a reset, only `distanceToSqr(target) > 1`
///   re-sends.
/// EXPECT: 5 ticks after the first reset, a target exactly 1.0 away: no
///   MoveVehicle; one double further: re-sent.
/// DETECTS: `>=` vs `>`, a different distance rule.
async fn cart_distance(b: &Backend, beyond: bool) {
    let (m, _w, _v, p) = ride(b, "minecart", "").await;
    begin_exact(b).await;
    send_exact(
        b,
        &m,
        vec![move_vehicle([p[0] + 0.25, p[1], p[2]], 0.0, 0.0, true)],
    )
    .await;
    ticks_exact(b, 5).await;
    let x = if beyond {
        (p[0] + 1.0).next_up()
    } else {
        p[0] + 1.0
    };
    assert_eq!(x - p[0] > 1.0, beyond, "test design: distance");
    let mark = m.mark();
    send_exact(b, &m, vec![move_vehicle([x, p[1], p[2]], 0.0, 0.0, true)]).await;
    ticks_exact(b, 2).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    let got: Vec<_> = vehicle_corrections(&ev).iter().map(|c| c.0).collect();
    let want: Vec<[f64; 3]> = if beyond { vec![p] } else { vec![] };
    assert_eq!(got, want, "target {} away:\n{}", x - p[0], quiet(&ev));
    m.assert_healthy();
}

const SADDLED: &str = "{NoAI:1b,Tame:1b,equipment:{saddle:{id:\"minecraft:saddle\",count:1}}}";
const TAME: &str = "{NoAI:1b,Tame:1b}";
const WILD: &str = "{NoAI:1b}";

/// VANILLA: START_RIDING_JUMP (see module docs).
/// EXPECT: on a tamed, saddled horse, jump power 0: no `entity.horse.jump`;
///   power 1: exactly one, NEUTRAL, volume 0.4, pitch 1.0.
/// DETECTS: jumping with power 0, missing jump sound/handling.
async fn horse_jump(b: &Backend, power: i32) {
    let (m, _w, _v, _p) = ride(b, "horse", SADDLED).await;
    let mark = m.mark();
    m.send(out::player_command(m.entity(), START_RIDING_JUMP, power));
    b.quiet().await;
    b.tick(2).await;
    let ev = m.events_since(mark);
    let jumps: Vec<_> = sounds(&ev)
        .into_iter()
        .filter(|s| s.name == "entity.horse.jump")
        .map(|s| (s.source, s.volume, s.pitch))
        .collect();
    let want = if power > 0 {
        vec![(SRC_NEUTRAL, 0.4f32, 1.0f32)]
    } else {
        vec![]
    };
    assert_eq!(jumps, want, "jump power {power}:\n{}", quiet(&ev));
    m.assert_healthy();
}

/// VANILLA: OPEN_INVENTORY (see module docs).
/// EXPECT: riding a tamed horse: one MountScreenOpen; riding an untamed
///   horse: none.
/// DETECTS: opening untamed inventories, ignoring the command.
async fn horse_inventory(b: &Backend, tamed: bool) {
    let (m, _w, _v, _p) = ride(b, "horse", if tamed { TAME } else { WILD }).await;
    let mark = m.mark();
    m.send(out::player_command(m.entity(), OPEN_INVENTORY, 0));
    b.quiet().await;
    b.tick(2).await;
    let ev = m.events_since(mark);
    let opened = ev.iter().filter(|e| e.id == cb::MOUNT_SCREEN_OPEN).count();
    assert_eq!(opened, usize::from(tamed), "tamed {tamed}:\n{}", quiet(&ev));
    m.assert_healthy();
}

dual! {
    boat_move_of_exactly_ten_blocks_accepted / stock_boat_move_of_exactly_ten_blocks_accepted => boat_speed(false);
    boat_move_one_double_above_ten_blocks_rejected / stock_boat_move_one_double_above_ten_blocks_rejected => boat_speed(true);
    boat_second_packet_has_no_multiplier / stock_boat_second_packet_has_no_multiplier => boat_two_packets();
    boat_infinite_x_is_clamped_and_rejected / stock_boat_infinite_x_is_clamped_and_rejected => boat_infinite();
    boat_through_wall_is_reverted / stock_boat_through_wall_is_reverted => boat_through_wall();
    move_vehicle_nan_on_foot_disconnects / stock_move_vehicle_nan_on_foot_disconnects => invalid_on_foot(true);
    move_vehicle_infinite_yaw_on_foot_disconnects / stock_move_vehicle_infinite_yaw_on_foot_disconnects => invalid_on_foot(false);
    minecart_rider_reset_not_repeated_after_20_ticks / stock_minecart_rider_reset_not_repeated_after_20_ticks => cart_cadence(20);
    minecart_rider_reset_repeated_after_21_ticks / stock_minecart_rider_reset_repeated_after_21_ticks => cart_cadence(21);
    minecart_rider_target_exactly_one_block_away_not_reset / stock_minecart_rider_target_exactly_one_block_away_not_reset => cart_distance(false);
    minecart_rider_target_beyond_one_block_reset / stock_minecart_rider_target_beyond_one_block_reset => cart_distance(true);
    horse_jump_with_power_zero_is_ignored / stock_horse_jump_with_power_zero_is_ignored => horse_jump(0);
    horse_jump_with_power_one_plays_jump_sound / stock_horse_jump_with_power_one_plays_jump_sound => horse_jump(1);
    open_inventory_on_tamed_horse_opens_mount_screen / stock_open_inventory_on_tamed_horse_opens_mount_screen => horse_inventory(true);
    open_inventory_on_untamed_horse_does_nothing / stock_open_inventory_on_untamed_horse_does_nothing => horse_inventory(false);
}
