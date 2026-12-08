//! `redstone_wire_orientations` debug values (redstone experiment world).
//! Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/block/RedstoneWireBlock.java` `updatePowerStrength`: with
//!   `FeatureFlags.REDSTONE_EXPERIMENTS` (pack `redstone_experiments`) a new
//!   `ExperimentalRedstoneWireEvaluator` per call, otherwise the default
//!   evaluator (which sends no debug value). `neighborChanged` skips updates
//!   whose source is another wire in experimental mode.
//! - `world/level/redstone/ExperimentalRedstoneWireEvaluator.java`
//!   `updatePowerStrength`: initial orientation =
//!   `incoming.withUp(UP).withSideBias(LEFT)` (`getInitialOrientation`;
//!   random only in its front); `calculateCurrentChanges` records
//!   (orientation, power) per wire; `propagateChangeToNeighbors` passes
//!   `orientation.withFront(dir)` for the horizontal neighbour in `dir`;
//!   `setPower` keeps an existing entry's orientation. Wires whose power did
//!   not change are removed; `causeNeighborUpdates` then sends, when anyone
//!   subscribes, one `sendBlockValue(wirePos, REDSTONE_WIRE_ORIENTATIONS,
//!   orientation)` per remaining wire.
//! - `world/level/redstone/Orientation.java`: `STREAM_CODEC` = VarInt
//!   index; `generateIndex` = `((up.ordinal() << 2) + frontKey << 1) +
//!   sideBias.ordinal()`, frontKey (up on Y) = `(front on X ? 1 : 0) << 1 |
//!   axisDirection.ordinal()` (POSITIVE 0, NEGATIVE 1). `withFront(f)` for a
//!   horizontal f keeps up and side bias. So up UP (ordinal 1), LEFT (0):
//!   index 8 (front SOUTH), 10 (NORTH), 12 (EAST), 14 (WEST).
//! - `util/debug/LevelDebugSynchronizers.sendBlockValue` →
//!   `ClientboundDebugBlockValuePacket(pos, packUpdate(value))` to players
//!   tracking the chunk with the subscription (operators only).
//!
//! SCENARIO: wires `redstone_wire[east=side,west=side]` at x 3, 4, 5 (y 64,
//! z 8), operator subscribed to `redstone_wire_orientations` (id 9), then a
//! `redstone_block` at (2, 64, 8): its neighbour update reaches the wire at
//! x 3 (`ServerLevel.updateNeighboursOnBlockSet`); one evaluator call powers
//! x 3, 4, 5 (15, 14, 13). x 4 is reached from x 3 going EAST and x 5 from x
//! 4 going EAST: front EAST, index 12, whatever the random front of x 3.
use super::edge_cmds_support::idle;
use super::edge_waudit_net_support::{debug_subscriptions, sync};
use super::edge_wres_feat_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
#[allow(unused_imports)]
use crate::vanilla_likeness::harness::stock::StockOptions;

const LAST_WIRE: [i32; 3] = [5, 64, 8];

/// Builds the wires, subscribes, places the redstone block and returns the
/// `redstone_wire_orientations` values received (pos, value bytes).
async fn power_line(b: &Backend) -> (Vec<([i32; 3], Option<Vec<u8>>)>, Vec<Event>) {
    let c = join_op(b, "WireOp").await;
    for x in 3..=5 {
        console(
            b,
            &format!("setblock {x} 64 8 minecraft:redstone_wire[east=side,west=side]"),
            &["Changed the block"],
        )
        .await;
    }
    idle(b, 5).await;
    let m = c.mark();
    c.send(debug_subscriptions(&[SUB_REDSTONE_WIRE_ORIENTATIONS]));
    sync(b, &c, m).await;
    idle(b, 5).await;
    let m = c.mark();
    console(
        b,
        "setblock 2 64 8 minecraft:redstone_block",
        &["Changed the block"],
    )
    .await;
    wait_ev(
        b,
        &c,
        m,
        20,
        "block update (BlockUpdate / SectionBlocks) of the last wire",
        |ev| {
            ev.iter().any(|e| match &e.pkt {
                Cb::BlockUpdate { pos, .. } => *pos == LAST_WIRE,
                Cb::SectionBlocks { updates } => updates.iter().any(|u| u.0 == LAST_WIRE),
                _ => false,
            })
        },
    )
    .await;
    idle(b, 10).await;
    let ev = c.events_since(m);
    c.assert_healthy();
    let vals = block_values(&ev)
        .into_iter()
        .filter(|v| v.1 == SUB_REDSTONE_WIRE_ORIENTATIONS)
        .map(|v| (v.0, v.2))
        .collect();
    (vals, ev)
}

/// VANILLA: module docs.
/// EXPECT: exactly three `redstone_wire_orientations` DebugBlockValues, one
///   per wire (the last wire's block update, single or in a
///   SectionBlocksUpdate, is the positive control): (4, 64, 8) and (5, 64, 8) with value VarInt 12 (up UP,
///   front EAST, LEFT); (3, 64, 8) with one of 8, 10, 12, 14 (up UP, LEFT,
///   random horizontal front).
/// WHY: the front of the first wire comes from `Orientation.random`, so only
///   its up / side-bias part is guaranteed for every seed.
/// DETECTS: no orientation values in an experimental world, values for
///   unchanged wires, duplicated values, a wrong up / side bias or front
///   propagation.
async fn experimental_wire_sends_orientations(b: &Backend) {
    let (mut vals, ev) = power_line(b).await;
    vals.sort_by_key(|v| v.0);
    if vals.len() != 3
        || vals[0].0 != [3, 64, 8]
        || vals[1] != ([4, 64, 8], Some(vec![12]))
        || vals[2] != ([5, 64, 8], Some(vec![12]))
        || !matches!(vals[0].1.as_deref(), Some([8 | 10 | 12 | 14]))
    {
        fail(
            &format!(
                "redstone_wire_orientations values {vals:?}, want x3 in {{8,10,12,14}}, x4 12, x5 12"
            ),
            &ev,
        );
    }
}

/// VANILLA: module docs (default evaluator: no `sendBlockValue`).
/// EXPECT: in a default world the same powering sends no
///   `redstone_wire_orientations` value (the last wire's BlockUpdate is the
///   positive control).
/// DETECTS: orientation debug values without the redstone experiment.
async fn default_wire_sends_nothing(b: &Backend) {
    let (vals, ev) = power_line(b).await;
    if !vals.is_empty() {
        fail(
            &format!("default world must send no orientation value: {vals:?}"),
            &ev,
        );
    }
}

dual_with! {
    edge_wres_feat_wire_experimental_orientations_up_left_front_east => experimental_wire_sends_orientations()
        [packs("vanilla,redstone_experiments")];
    edge_wres_feat_wire_default_world_sends_no_orientations => default_wire_sends_nothing()
        [StockOptions::default()];
}
