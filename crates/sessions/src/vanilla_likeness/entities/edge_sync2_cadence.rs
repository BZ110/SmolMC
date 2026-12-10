//! Per-type entity replication cadence matrix (`edge_sync2`, scout H1).
//! Status: awaiting independent validation.
//!
//! The generated `edge_sync2_rows` matrix records, for every one of the 161
//! `EntityTypes` registrations, the `clientTrackingRange`, `updateInterval`
//! and `trackDeltas` vanilla registers (`EntityTypes.java` + the
//! `EntityType.Builder` defaults). This file (a) anchors that generator
//! against hand-read registrations and (b) asserts the position-sync cadence
//! those values imply.
//!
//! Cadence source (paths relative to `unz/net/minecraft/`):
//! - `server/level/ServerEntity.java` `sendChanges`: the sync gate
//!   `needsSync || updateInterval.test(tickCount) || entityData.isDirty()`
//!   (line 147); inside it `shouldSendPosition = positionChanged ||
//!   tickCount % FORCED_POS_UPDATE_PERIOD(60) == 0` (lines 189-190, constant
//!   at line 64); `createMovePacket` (lines 265-279) chooses the packet.
//! - `world/entity/UpdateInterval.java` `periodic(n)`: `test(tick) =
//!   tick % n == 0`; `NEVER.test` is always false.
//! - `server/level/ChunkMap.java` `addEntity` (lines 1281-1288):
//!   `range = clientTrackingRange() * 16`; `updateInterval =
//!   hasUpdateInterval() ? periodic(updateInterval()) : NEVER`.
use super::edge_phys_support::*;
use super::edge_sync2_rows::{ENTITY_SYNC_MATRIX, sync_spec};
use super::edge_sync2_support::{STILL, position_refreshes};
use crate::vanilla_likeness::harness::backend::Backend;

// ------------------------------------------------------------- generator anchor

/// VANILLA: hand-derived from `world/entity/EntityTypes.java` (line per row)
///   and `world/entity/EntityType.java` Builder defaults (clientTrackingRange
///   = 5, updateInterval = 3, trackDeltas = true; lines 512-533). `noUpdateInterval()`
///   (`EntityType.java:643`) stores `Integer.MAX_VALUE` == `i32::MAX` here.
/// EXPECT: the generated matrix matches those registrations for a spread of
///   categories and interval/range values, and covers all 161 registrations.
/// DETECTS: a derive-script parsing error (wrong range, interval, category or
///   flag) or a missing/duplicated registration.
#[test]
fn matrix_anchor_values_match_entitytypes_java() {
    assert_eq!(
        ENTITY_SYNC_MATRIX.len(),
        161,
        "EntityTypes.java has exactly 161 `register(EntityTypeIds.` entries"
    );
    // :197 COW clientTrackingRange(10), default interval 3, CREATURE.
    let cow = sync_spec("cow");
    assert_eq!(
        (
            cow.client_tracking_range,
            cow.update_interval,
            cow.category,
            cow.track_deltas
        ),
        (10, 3, "CREATURE", true)
    );
    // :199 CREEPER clientTrackingRange(8) notInPeaceful, default interval 3.
    let creeper = sync_spec("creeper");
    assert_eq!(
        (
            creeper.client_tracking_range,
            creeper.update_interval,
            creeper.category,
            creeper.allowed_in_peaceful
        ),
        (8, 3, "MONSTER", false)
    );
    // :331 TNT clientTrackingRange(10) updateInterval(10).
    let tnt = sync_spec("tnt");
    assert_eq!((tnt.client_tracking_range, tnt.update_interval), (10, 10));
    // :354 PLAYER clientTrackingRange(32) updateInterval(2) dontTrackDeltas.
    let player = sync_spec("player");
    assert_eq!(
        (
            player.client_tracking_range,
            player.update_interval,
            player.track_deltas
        ),
        (32, 2, false)
    );
    // :161 ARROW clientTrackingRange(4) updateInterval(20).
    let arrow = sync_spec("arrow");
    assert_eq!(
        (arrow.client_tracking_range, arrow.update_interval),
        (4, 20)
    );
    // :169 BAT clientTrackingRange(5) dontTrackDeltas, default interval 3.
    let bat = sync_spec("bat");
    assert_eq!(
        (
            bat.client_tracking_range,
            bat.update_interval,
            bat.track_deltas,
            bat.category
        ),
        (5, 3, false, "AMBIENT")
    );
    // :355 FISHING_BOBBER clientTrackingRange(4) updateInterval(5).
    let bobber = sync_spec("fishing_bobber");
    assert_eq!(
        (bobber.client_tracking_range, bobber.update_interval),
        (4, 5)
    );
    // :253 LIGHTNING_BOLT clientTrackingRange(16) noUpdateInterval.
    let lightning = sync_spec("lightning_bolt");
    assert_eq!(
        (
            lightning.client_tracking_range,
            lightning.update_interval,
            lightning.never()
        ),
        (16, i32::MAX, true)
    );
    // :243 ITEM clientTrackingRange(6) updateInterval(20).
    let item = sync_spec("item");
    assert_eq!((item.client_tracking_range, item.update_interval), (6, 20));
    // Remaining MobCategories, each with the default interval 3:
    // :194 COD clientTrackingRange(4) WATER_AMBIENT.
    let cod = sync_spec("cod");
    assert_eq!(
        (cod.client_tracking_range, cod.category),
        (4, "WATER_AMBIENT")
    );
    // :162 AXOLOTL clientTrackingRange(10) AXOLOTLS.
    let axolotl = sync_spec("axolotl");
    assert_eq!(
        (axolotl.client_tracking_range, axolotl.category),
        (10, "AXOLOTLS")
    );
    // :325 SQUID clientTrackingRange(8) WATER_CREATURE.
    let squid = sync_spec("squid");
    assert_eq!(
        (squid.client_tracking_range, squid.category),
        (8, "WATER_CREATURE")
    );
    // :233 GLOW_SQUID clientTrackingRange(10) UNDERGROUND_WATER_CREATURE.
    let glow = sync_spec("glow_squid");
    assert_eq!(
        (glow.client_tracking_range, glow.category),
        (10, "UNDERGROUND_WATER_CREATURE")
    );
    // :207 DOLPHIN has no clientTrackingRange -> Builder default 5.
    let dolphin = sync_spec("dolphin");
    assert_eq!(dolphin.client_tracking_range, 5);
}

// ------------------------------------------------- 60-tick position refresh

/// VANILLA: `server/level/ServerEntity.java` `sendChanges` line 190:
///   `shouldSendPosition = positionChanged || this.tickCount %
///   FORCED_POS_UPDATE_PERIOD(60) == 0` (constant line 64). For a stationary
///   entity (`NoAI`, resting, no metadata change) `positionChanged` is false,
///   so a position packet is emitted only when `tickCount % 60 == 0` AND the
///   gate `updateInterval.test(tickCount)` (line 147) passes. A cow's
///   registered `updateInterval` is 3 (`EntityTypes.java:197`, the Builder
///   default); 3 divides 60, so every multiple of 60 also passes the gate.
///   `createMovePacket` (lines 265-279) then encodes the unchanged position:
///   a Mob has `getRequiresPrecisePosition() == false`, `teleportDelay` stays
///   `<= 400` inside the window and the on-ground state is stable, so the
///   refresh is a zero-delta `ClientboundMoveEntityPacket.Pos`
///   (`VecDeltaCodec.tryEncode` of an unchanged position returns
///   `VecDelta.Linear(0,0,0)`, `network/protocol/game/VecDeltaCodec.java:115-121`).
/// EXPECT: over one contiguous 180-tick window a stationary `NoAI` cow emits
///   exactly 3 position refreshes. Any 180 consecutive ticks contain exactly
///   3 multiples of 60 (180 = 3 * 60), independent of the entity's tick phase.
/// WHY: 180 / 60 = 3; the count is phase-independent because the window length
///   is an exact multiple of the 60-tick period, and the interval-3 gate
///   passes at every multiple of 60.
/// DETECTS: per-tick position spam for an interval type, a missing 60-tick
///   refresh, or a refresh period other than 60.
/// LIMITS: stock honours `NoAI` (`Entity.load` -> `setNoAi`) so the cow is
///   stationary; SmolMC's `/summon` ignores mob NBT (ENT-edge_sync-04 family),
///   so on SmolMC the mob keeps its AI and wanders — the stationary count is a
///   documented setup mask there, and the stock witness is the execution proof
///   of the vanilla cadence.
async fn position_refresh_60(b: &Backend, kind: &str) {
    let w = watcher(b).await;
    let id = summon(b, &w, kind, [SITE_X, GROUND, SITE_Z], STILL).await;
    // Settle: let the mob rest on the ground and the pairing packets arrive.
    b.tick(5).await;
    b.quiet().await;
    let mark = w.mark();
    // One contiguous 180-tick window (a single `tick step 180` on stock).
    b.tick_bulk(180).await;
    b.quiet().await;
    let ev = w.events_since(mark);
    let refreshes = position_refreshes(&ev, id);
    assert_eq!(
        refreshes.len(),
        3,
        "{kind}: a stationary NoAI mob must emit exactly 3 position refreshes \
         in a contiguous 180-tick window (FORCED_POS_UPDATE_PERIOD = 60):\n{}",
        quiet(&ev)
    );
    w.assert_healthy();
}

dual! {
    stationary_cow_position_refreshes_every_60_ticks / stock_stationary_cow_position_refreshes_every_60_ticks => position_refresh_60("cow");
}
