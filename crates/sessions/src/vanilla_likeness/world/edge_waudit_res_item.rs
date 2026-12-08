//! Item entities: full-precision position sync while sliding on the ground
//! (World audit, residual slice). Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/level/ServerEntity.java` `sendChanges` / `createMovePacket`
//!   265-279: a position update is an `ClientboundEntityPositionSyncPacket`
//!   when `teleportDelay > 400`, after riding, when `wasOnGround !=
//!   onGround` (and `wasOnGround` is then updated), or when
//!   `isFullPrecisionEncodingRequired` 281-293: only for an `ItemEntity`,
//!   `verticalCollision && (delta.hasDeltaX() && encodingPrecisionLoss(x) !=
//!   0 || delta.hasDeltaZ() && encodingPrecisionLoss(z) != 0)` (horizontal
//!   collision checks the other axis). Otherwise a relative
//!   `ClientboundMoveEntityPacket`.
//! - `network/protocol/game/VecDeltaCodec.java` 19-31: `encode(d) =
//!   Math.round(d * 4096)`, `encodingPrecisionLoss(d) = encode(d) / 4096 - d`.
//! - `world/entity/item/ItemEntity.java` `tick` 119-170: gravity every tick,
//!   `move(SELF, deltaMovement)` while sliding (horizontal speed² >
//!   1e-5), so every tick on the ground collides vertically; ground friction
//!   `0.98 * block friction` (`blue_ice` 0.989).
//! - `world/entity/EntityTypes.java` 243: `item` `updateInterval(20)`.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

use super::edge_cmds_support::{dual, idle, op, run_key, wait_events};
use super::edge_session_support::position;

/// `VecDeltaCodec.encodingPrecisionLoss` (`Math.round` = floor(x + 0.5)).
fn precision_loss(d: f64) -> f64 {
    (d * 4096.0 + 0.5).floor() / 4096.0 - d
}

async fn join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    c
}

/// Position-carrying updates of `id`: (is full sync, x delta or absolute x,
/// on_ground).
#[derive(Debug, Clone, Copy)]
enum Update {
    Sync { x: f64, on_ground: bool },
    Delta { dx: i16, on_ground: bool },
}

fn updates(ev: &[Event], id: i32) -> Vec<Update> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityPositionSync {
                id: i,
                pos,
                on_ground,
                ..
            } if i == id => Some(Update::Sync {
                x: pos[0],
                on_ground,
            }),
            Cb::MoveEntity {
                id: i,
                delta: Some(d),
                on_ground,
                ..
            } if i == id => Some(Update::Delta {
                dx: d[0],
                on_ground,
            }),
            _ => None,
        })
        .collect()
}

/// VANILLA: module docs.
/// SETUP: blue ice at y 63 for x 2..20, z 0; an item (stone, pickup delay
///   32767) summoned at (2.5, 64.0, 0.5) with Motion (0.3, 0, 0): it lands
///   in its first tick and slides along +x for about 10 blocks, z exactly
///   0.5 (no z delta).
/// EXPECT: within 120 ticks the watching operator receives, after the
///   first update with on_ground true (the landing flip, itself a full
///   sync), at least one update that moves x, every such update is an
///   EntityPositionSync (never a relative MoveEntity with dx != 0), and
///   each of their x values has a non-zero `encodingPrecisionLoss`.
/// WHY: each later update tick has `verticalCollision` (gravity into the
///   ice), `hasDeltaX` and an x that is not a multiple of 1/4096.
/// DETECTS: relative deltas for sliding items (the client's rounded item
///   position drifting from the server's), a full sync only on the
///   on-ground flip.
async fn item_slide_full_sync(b: &Backend) {
    let o = join(b, "ItemOp").await;
    op(b, &o).await;
    run_key(
        b,
        &o,
        "fill 2 63 0 20 63 0 minecraft:blue_ice",
        "commands.fill.success",
    )
    .await;
    let kind = vanilla::entity_type("item");
    let m = o.mark();
    run_key(
        b,
        &o,
        "summon minecraft:item 2.5 64.0 0.5 {Item:{id:\"minecraft:stone\",count:1},Motion:[0.3d,0.0d,0.0d],PickupDelay:32767s}",
        "commands.summon.success",
    )
    .await;
    let ev = wait_events(b, &o, m, 20, "item added", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == kind))
    })
    .await;
    let id = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == kind => Some(id),
            _ => None,
        })
        .unwrap();
    idle(b, 120).await;
    let ev = o.events_since(m);
    let all = updates(&ev, id);
    let first_ground = all
        .iter()
        .position(|u| match u {
            Update::Sync { on_ground, .. } | Update::Delta { on_ground, .. } => *on_ground,
        })
        .unwrap_or_else(|| panic!("item never reported on ground:\n{}", fmt_events(&ev)));
    let mut last_x = match all[first_ground] {
        Update::Sync { x, .. } => Some(x),
        Update::Delta { .. } => None,
    };
    let mut moving = 0;
    for u in &all[first_ground + 1..] {
        match *u {
            Update::Delta { dx, .. } => assert!(
                dx == 0,
                "sliding item sent a relative x delta {dx} (updates {all:?})"
            ),
            Update::Sync { x, .. } => {
                if last_x != Some(x) {
                    moving += 1;
                    assert!(
                        precision_loss(x) != 0.0,
                        "full sync at a 1/4096-aligned x {x} (updates {all:?})"
                    );
                }
                last_x = Some(x);
            }
        }
    }
    assert!(
        moving >= 1,
        "no x-moving update after landing (updates {all:?}):\n{}",
        fmt_events(&ev)
    );
    o.assert_healthy();
}

#[test]
fn edge_waudit_res_item_precision_anchor() {
    assert_eq!(precision_loss(0.5), 0.0);
    assert_eq!(precision_loss(1.0 / 4096.0), 0.0);
    assert!(precision_loss(2.5 + 0.3) != 0.0);
}

dual! {
    sliding_item_on_ground_sends_full_position_sync => item_slide_full_sync();
}
