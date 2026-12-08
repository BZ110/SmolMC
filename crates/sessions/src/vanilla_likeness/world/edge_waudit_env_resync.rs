//! `ServerEntity` forced position resync of a non-player entity after 400
//! updates (`FORCED_TELEPORT_PERIOD`), interleaved with the 60-tick forced
//! position update. Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `server/level/ChunkMap.java` `tick`: `serverEntity.sendChanges()` for
//!   every tracked entity in entity-ticking range, every server tick
//!   (`ServerChunkCache.tick` runs even while `tick freeze` is active).
//! - `server/level/ServerEntity.java` `sendChanges`: an update happens when
//!   `needsSync || updateInterval.test(tickCount) || data dirty`
//!   (`UpdateInterval.periodic(3)`: `tickCount % 3 == 0`; armor stands use
//!   the builder default 3); per update `++teleportDelay`, then
//!   `createMovePacket`: if `teleportDelay <= 400` (and no riding / ground
//!   change) a position is sent only when it moved or `tickCount % 60 == 0`
//!   (`ClientboundMoveEntityPacket.Pos`, zero delta for a still entity);
//!   otherwise `teleportDelay = 0` and `ClientboundEntityPositionSyncPacket`
//!   regardless of movement. `tickCount` starts at 0 and increments after
//!   every call.
//!
//! DERIVATION: update k (k = 1, 2, ...) happens at tickCount 3(k - 1) with
//! teleportDelay k (until the first resync). Updates with tickCount % 60 ==
//! 0 are k = 1, 21, ..., 381 (20 zero-delta `Pos`), k = 401 (tickCount
//! 1200) has teleportDelay 401 → `EntityPositionSync` (instead of `Pos`);
//! counting restarts: k = 421 .. 801 (tickCount 1260 .. 2400) give 20 more
//! `Pos`, k = 802 (tickCount 2403, teleportDelay 401 again) the second
//! `EntityPositionSync`, then `Pos` again at tickCount 2460.
//!
//! ENVIRONMENT: a `NoGravity` armor stand summoned in the air at (4.5, 66,
//! 4.5) next to the operator (no movement, `onGround` stays false, no
//! data changes); stock frozen, then `tick sprint 2600`.

use super::edge_env_support::*;
use super::edge_waudit_env_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA: module docs.
/// EXPECT: the position-carrying packets for the armor stand start with
///   exactly 20 zero-delta `MoveEntity` (Pos/PosRot), one
///   `EntityPositionSync`, 20 zero-delta `MoveEntity`, one
///   `EntityPositionSync`, one zero-delta `MoveEntity`.
/// DETECTS: no forced resync, a period other than 400 updates, the resync
///   counted in ticks instead of updates, a missing 60-tick update, a
///   counter that is not reset by the resync.
async fn armor_stand_resync(b: &Backend) {
    let c = op_join(b, "ResyncWatcher").await;
    let m = c.mark();
    let ev = run(
        b,
        &c,
        "summon minecraft:armor_stand 4.5 66 4.5 {NoGravity:1b}",
    )
    .await;
    assert_eq!(
        feedback(&ev).first().map(|t| t.key.as_str()),
        Some("commands.summon.success"),
        "PRECONDITION: armor stand summoned"
    );
    let kind = vanilla::entity_type("armor_stand");
    let id = c
        .events_since(m)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "no AddEntity for the armor stand:\n{}",
                fmt_events(&c.events_since(m))
            )
        });
    sprint(b, 2600).await;
    let ev = c.events_since(m);
    let mut seq = Vec::new();
    for e in &ev {
        match &e.pkt {
            Cb::MoveEntity {
                id: i,
                delta: Some(d),
                ..
            } if *i == id => {
                seq.push(if *d == [0, 0, 0] {
                    "P".to_owned()
                } else {
                    format!("P{d:?}")
                });
            }
            Cb::MoveEntity {
                id: i, delta: None, ..
            } if *i == id => seq.push("R".to_owned()),
            Cb::EntityPositionSync { id: i, .. } if *i == id => seq.push("S".to_owned()),
            _ => {}
        }
    }
    let mut want = vec!["P".to_owned(); 20];
    want.push("S".to_owned());
    want.extend(vec!["P".to_owned(); 20]);
    want.push("S".to_owned());
    want.push("P".to_owned());
    assert!(
        seq.len() >= want.len() && seq[..want.len()] == want[..],
        "armor stand position packets (P = zero-delta MoveEntity, S = EntityPositionSync, R = rotation only):\n got  {}\n want {} ...",
        seq.join(" "),
        want.join(" ")
    );
    c.assert_healthy();
}

dual! {
    edge_waudit_env_resync_armor_stand_after_400_updates / edge_waudit_env_resync_armor_stand_after_400_updates_stock
        => armor_stand_resync();
}
