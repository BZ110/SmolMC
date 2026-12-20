//! `edge_ride2` boats: the paddle-state wire sync (V06), the IN_WATER
//! buoyancy drift (V07) and the ON_LAND ground-friction coast (V08). Status:
//! AWAITING INDEPENDENT VALIDATION.
//!
//! Stock-first slice — premise REFRESHED 2026-12-20 (OP-14B R4 residual):
//! the old "SmolMC cannot summon any boat" (ENT-edge_ride-01) claim is
//! STALE — `replication/mobs.rs:215` maps `"oak_boat"` and `/summon`
//! dispatches through `from_name` (`commands/handlers.rs:1482`) at base
//! e68d68d, so these setups EXECUTE on SmolMC; remaining reds are genuine
//! defect reports (U2 ruling — no mask, no weakened assertion). The stock
//! witnesses carry the contracts. The mount/eject `SetPassengers` doubling and
//! the boat pairing matrix are CITED from the existing `edge_ride` slice, not
//! re-pinned here.
//!
//! All paths below are relative to `unz/net/minecraft/`.

use super::edge_ride_support::*;
use super::edge_ride2_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;

/// VANILLA: `world/entity/vehicle/boat/AbstractBoat.java`: `DATA_ID_PADDLE_LEFT`
///   (index 11) and `DATA_ID_PADDLE_RIGHT` (index 12) are BOOLEAN synched data
///   (default false, `defineSynchedData`); `setPaddleState(left, right)` sets
///   BOTH values (lines 385-388), dirtying the synched data so
///   `server/level/ServerEntity.java` `sendChanges` → `sendDirtyEntityData`
///   sends one `SetEntityData` per changed index to tracking players. The
///   server sets the state from `server/network/
///   ServerGamePacketListenerImpl.java` `handlePaddleBoat` (lines 1686-1694):
///   `this.player.getControlledVehicle()` (`world/entity/Entity.java:4029-4031`:
///   the vehicle ONLY when its `getControllingPassenger()` is this player —
///   `AbstractBoat.getControllingPassenger` is the first Player passenger,
///   lines 836-847) — and only then `boat.setPaddleState(packet.getLeft(),
///   packet.getRight())`; on foot the packet is a no-op. `AbstractBoat.tick`
///   (lines 237-240): while the first passenger is NOT a `Player`, the server
///   clears both paddles every tick (`setPaddleState(false, false)`), so a
///   dismount clears a leftover paddle state on the boat's next tick.
/// PATH: unmounted negative control → interact mount → PADDLE_BOAT(left) →
///   PADDLE_BOAT(right) → shift dismount.
/// EXPECT: the unmounted boat emits NO paddle metadata for the packet; the
///   mounted boat syncs LEFT=true on the first packet (RIGHT unchanged, no
///   report), then LEFT=false AND RIGHT=true on the second packet (both
///   changed), then RIGHT=false after the dismount (LEFT already false, no
///   report).
/// WHY: `setPaddleState` writes both indices, but only a VALUE CHANGE dirties
///   an index (`SynchedEntityData`); the clearing pass runs on the boat's own
///   tick after the passenger list empties. The doubling of the mount
///   `SetPassengers` is cited from `edge_ride_boats`, not re-asserted.
/// DETECTS: a paddle packet that moves the boat or the rider, metadata for an
///   uncontrolled boat, a stale paddle state after dismount, missing or
///   phantom SetEntityData reports.
/// LIMITS: one rider; the client-side `controlBoat` rotation (client-only, no
///   `net/minecraft/client` in `unz/`) is out of scope.
async fn boat_paddle_state_sync(b: &Backend) {
    let w = observer(b, "Coaster", [1.5, 64.0, 0.5]).await;
    let boat = summon(b, &w, "oak_boat", [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;
    // Phase 0 (negative control): an UNMOUNTED boat ignores the paddle packet.
    let neg = w.mark();
    w.send(paddle_boat(true, false));
    b.tick(5).await;
    let neg_left = meta_bools(&w.events_since(neg), boat, META_PADDLE_LEFT);
    let neg_right = meta_bools(&w.events_since(neg), boat, META_PADDLE_RIGHT);
    assert!(
        neg_left.is_empty() && neg_right.is_empty(),
        "an unmounted boat must not sync paddle metadata (the packet targets \
         the player's CONTROLLED vehicle; on foot it is a no-op):\n\
         left={neg_left:?} right={neg_right:?}\n{}",
        quiet(&w.events_since(neg))
    );
    // Mount (the mount SetPassengers doubling is cited from edge_ride_boats).
    let rider = w.entity();
    let mount_mark = w.mark();
    w.send(out::interact(boat, 0, [0.0, 0.2, 0.0], false));
    b.until(&w, 10, "SetPassengers mounts the rider", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == boat && *ps == vec![rider])
    })
    .await;
    // Phase 1: paddle LEFT — only index 11 changes (12 stays false).
    let p1 = w.mark();
    w.send(paddle_boat(true, false));
    b.until(&w, 10, "paddle LEFT syncs", |st| {
        meta_bools(&st.events[p1..], boat, META_PADDLE_LEFT)
            .iter()
            .any(|(_, v)| *v)
    })
    .await;
    let l1 = meta_bools(&w.events_since(p1), boat, META_PADDLE_LEFT);
    let r1 = meta_bools(&w.events_since(p1), boat, META_PADDLE_RIGHT);
    assert_eq!(
        l1.iter().map(|&(_, v)| v).collect::<Vec<_>>(),
        vec![true],
        "exactly one LEFT=true report:\n{l1:?}"
    );
    assert!(
        r1.is_empty(),
        "RIGHT is unchanged (false) and must not be reported:\n{r1:?}"
    );
    // Phase 2: paddle RIGHT — both indices change, both must be reported.
    let p2 = w.mark();
    w.send(paddle_boat(false, true));
    b.until(&w, 10, "paddle RIGHT syncs", |st| {
        meta_bools(&st.events[p2..], boat, META_PADDLE_RIGHT)
            .iter()
            .any(|(_, v)| *v)
    })
    .await;
    let l2 = meta_bools(&w.events_since(p2), boat, META_PADDLE_LEFT);
    let r2 = meta_bools(&w.events_since(p2), boat, META_PADDLE_RIGHT);
    assert_eq!(
        l2.iter().map(|&(_, v)| v).collect::<Vec<_>>(),
        vec![false],
        "LEFT must flip back to false:\n{l2:?}"
    );
    assert_eq!(
        r2.iter().map(|&(_, v)| v).collect::<Vec<_>>(),
        vec![true],
        "RIGHT must be reported true:\n{r2:?}"
    );
    // Phase 3: dismount — the boat's next tick clears the paddle state
    // (first passenger is no longer a Player). The clear can land in the SAME
    // server-tick flush as the dismount SetPassengers (the boat's entity tick
    // runs before the chunk sendChanges phase), so the window opens BEFORE
    // the dismount input and the Phase-2 reports (all before `dmark`) are
    // excluded by the index-based mark.
    w.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    let dmark = w.mark();
    b.until(&w, 10, "dismount SetPassengers", |st| {
        set_passengers_events(&st.events[dmark..])
            .iter()
            .any(|(_, v, p)| *v == boat && p.is_empty())
    })
    .await;
    b.until(&w, 10, "paddle cleared after dismount", |st| {
        meta_bools(&st.events[dmark..], boat, META_PADDLE_RIGHT)
            .iter()
            .any(|(_, v)| !*v)
    })
    .await;
    b.tick(2).await;
    let ev3 = w.events_since(dmark);
    let l3 = meta_bools(&ev3, boat, META_PADDLE_LEFT);
    let r3 = meta_bools(&ev3, boat, META_PADDLE_RIGHT);
    assert!(
        l3.is_empty(),
        "LEFT was already false and must not be re-reported:\n{l3:?}"
    );
    assert_eq!(
        r3.iter().map(|&(_, v)| v).collect::<Vec<_>>(),
        vec![false],
        "the dismount clearing pass must report RIGHT=false:\n{r3:?}\n{}",
        fmt_events(&ev3)
    );
    assert!(
        w.st().entities.contains_key(&boat),
        "the boat stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/vehicle/boat/AbstractBoat.java` `tick` →
///   `getStatus` → `checkInWater` (lines 527-557): a hull whose bottom band
///   intersects water gets `Status.IN_WATER` and
///   `waterLevel = max((float) y + getHeight)` over the scanned blocks — for
///   this pool (water `level=0` at y 62-63, air above) the top scanned block
///   is y 63 and a source with air above has height `getOwnHeight` =
///   amount/9 = 8/9 (`world/level/material/FlowingFluid.java`
///   `getHeight`/`getOwnHeight`, `WaterFluid.Source.getAmount` = 8), so the
///   water level is the float chain `(float)63 + 8.0F/9.0F`. `floatBoat`
///   IN_WATER branch (lines 613-639): per tick `vx *= 0.9F` (widened),
///   `vy += -0.04` (`getDefaultGravity`), then the buoyancy term
///   `vy = (vy + buoyancy·(0.04/0.65))·0.75` with
///   `buoyancy = (waterLevel - y)/0.5625` (`getBbHeight`, hull
///   `sized(1.375F, 0.5625F)`); the buoyancy uses the TICK-START position
///   (`getStatus` runs before `floatBoat`, `move` after). `Entity.move`
///   applies the motion (water has no collision; the water block's
///   `getSpeedFactor` is the 1.0F default — `BlockBehaviour.Properties`).
/// PATH: a 13-wide pool (x 3..15, water y 62-63), an oak boat summoned with
///   `Motion:[0.3d,0,0]` at the surface (4.5, 63.5, 0.5), observed 30 ticks.
/// EXPECT: the x position reports lie on the ported path
///   `x_k = 4.5 + 0.3·0.9·(1-0.9^k)/(1-0.9)` (asymptote 7.2), every motion
///   report equals the full ported `(vx, vy, 0)` vector on the LpVec3 grid
///   (the buoyancy oscillation included), the hull stays within 0.35 of the
///   summon depth (it floats, never sinks or launches) and ends near the
///   63.5233 equilibrium; the hull survives and stays tracked.
/// WHY: 0.9/0.6/8/9/0.5625 are exact source values; the float chain for the
///   water level is transcribed with the same float32 operations; wire
///   position error ≤ 1/8192 (VecDeltaCodec), motion ≤ scale/32766 (LpVec3).
///   The buoyancy fixed point solves `vy = (vy - 0.04 + buoy·0.04/0.65)·0.75`
///   at `vy = 0` → `buoy = 0.65` → `y = waterLevel - 0.65·0.5625 = 63.5233`.
/// DETECTS: living-style 0.08 gravity or 0.98 drag on boats, a missing or
///   mis-scaled buoyancy term, a sinking or launching hull, wrong friction,
///   and motion syncs that drop the vertical component.
/// LIMITS: the pool is source-water (no flow); the splash/particle effects of
///   the fluid transitions are not asserted; the exact buoyancy oscillation
///   phase depends on the summon depth (asserted through the ported path).
async fn boat_water_buoyancy_drift(b: &Backend) {
    let w = observer(b, "Mariner", [4.5, 64.0, 6.5]).await;
    // Thirteen-wide pool: water at y 62 and 63, x 3..15, z -1..1.
    fill(b, &w, [3, 62, -1], [15, 63, 1], "water[level=0]").await;
    let boat = summon(
        b,
        &w,
        "oak_boat",
        [4.5, 63.5, 0.5],
        "{Motion:[0.3d,0.0d,0.0d]}",
    )
    .await;
    b.tick(30).await;
    let ev = w.events_since(0);
    let water = pool_water_level(63.0);
    let (positions, motions) = boat_water_float(4.5, 63.5, 0.5, 0.3, water, 30);
    let reports = track(&ev, boat);
    let xs: Vec<f64> = positions.iter().map(|p| p[0]).collect();
    let matched = assert_axis_on_path("boat drift x", &reports, &xs, 0, &ev);
    assert!(
        matched.len() >= 8,
        "at least eight drift reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>()
    );
    let matched_m = assert_motion_on_path("boat drift motion", &ev, boat, &motions);
    assert!(
        matched_m.len() >= 8,
        "at least eight motion reports expected, got {:?} — the buoyancy \
         oscillation rides in the vertical component",
        matched_m
    );
    // The hull floats: every report stays within 0.35 of the summon depth and
    // the final reports sit at the buoyancy equilibrium.
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[1] - 63.5).abs() <= 0.35,
            "the hull must float at the surface (IN_WATER buoyancy), not sink \
             or launch: {r:?}"
        );
    }
    let last_y = reports.last().unwrap().pos[1];
    assert!(
        (last_y - 63.5233).abs() <= 0.06,
        "the hull settles at the buoyancy equilibrium 63.5233, saw {last_y}"
    );
    assert!(
        removed_at(&ev, boat).is_none(),
        "the floating hull is never removed"
    );
    assert!(
        w.st().entities.contains_key(&boat),
        "the boat stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/vehicle/boat/AbstractBoat.java` `getStatus` (lines
///   419-437): no water under the hull and `getGroundFriction() > 0` →
///   `Status.ON_LAND` with `landFriction` = the mean friction of the blocks
///   under the hull's footprint ring — uniform grass gives the
///   `BlockBehaviour.Properties` default `0.6F` (`GrassBlock` does not
///   override `getFriction`). `floatBoat` ON_LAND branch (lines 624-629):
///   `invFriction = landFriction`, so x/z scale by `0.6F` (widened) per tick;
///   the `vy += -0.04` term is zeroed by the ground collision every tick
///   (`Entity.restituteMovementAfterCollisions` with zero bounciness on grass
///   — `getEntityBounciness` 0.0 and the grass `getBounceRestitution`
///   default), so y stays pinned at the ground and only the x path moves.
/// PATH: an oak boat summoned with `Motion:[0.3d,0,0]` on flat grass at
///   (4.5, 64.0, 0.5), observed 30 ticks.
/// EXPECT: the x position reports lie on `x_k = 4.5 + 0.3·0.6·(1-0.6^k)/(1-0.6)`
///   (asymptote 4.95), every motion report equals `(vx, 0, 0)` on the LpVec3
///   grid, y stays pinned to 64.0 within 1/8192, and the hull survives and
///   stays tracked.
/// WHY: 0.6F is the exact grass friction (float-widened 0.6000000238418579);
///   the collision zeroing of vy is why the motion reports carry no vertical
///   component at rest.
/// DETECTS: the IN_WATER 0.9 factor or the IN_AIR 0.9 factor on a land hull,
///   a missing friction decay, a hull that sinks through the ground or bounces,
///   and phantom vertical motion at rest.
/// LIMITS: uniform grass only (the friction average is 0.6 by construction);
///   the rider-halving of `landFriction` is inert (getStatus re-seeds it every
///   tick) and untested here.
async fn boat_on_land_friction_coast(b: &Backend) {
    let w = observer(b, "Drayman", [2.5, 64.0, 6.5]).await;
    let boat = summon(
        b,
        &w,
        "oak_boat",
        [4.5, 64.0, 0.5],
        "{Motion:[0.3d,0.0d,0.0d]}",
    )
    .await;
    b.tick(30).await;
    let ev = w.events_since(0);
    let (xs, vxs) = boat_land_coast(4.5, 0.3, 30);
    let reports = track(&ev, boat);
    let matched = assert_axis_on_path("land coast x", &reports, &xs, 0, &ev);
    assert!(
        matched.len() >= 8,
        "at least eight coast reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>()
    );
    let motions: Vec<[f64; 3]> = vxs.iter().map(|&v| [v, 0.0, 0.0]).collect();
    let matched_m = assert_motion_on_path("land coast motion", &ev, boat, &motions);
    assert!(
        matched_m.len() >= 8,
        "at least eight motion reports expected, got {:?}",
        matched_m
    );
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[1] - 64.0).abs() <= POS_TOL,
            "the hull rests on the ground: {r:?}"
        );
    }
    let last_x = reports.last().unwrap().pos[0];
    assert!(
        last_x > 4.9 && last_x < 4.9501,
        "the coast approaches the 4.95 asymptote, saw {last_x}"
    );
    assert!(
        removed_at(&ev, boat).is_none(),
        "the coasting hull is never removed"
    );
    assert!(
        w.st().entities.contains_key(&boat),
        "the boat stays tracked"
    );
    w.assert_healthy();
}

dual! {
    boat_paddle_packet_syncs_the_paddle_metadata_and_the_dismount_clears_it / stock_boat_paddle_packet_syncs_the_paddle_metadata_and_the_dismount_clears_it => boat_paddle_state_sync();
    boat_with_motion_in_water_drifts_on_the_0_9_buoyancy_path_and_floats / stock_boat_with_motion_in_water_drifts_on_the_0_9_buoyancy_path_and_floats => boat_water_buoyancy_drift();
    boat_on_land_coasts_at_the_0_6_ground_friction / stock_boat_on_land_coasts_at_the_0_6_ground_friction => boat_on_land_friction_coast();
}
