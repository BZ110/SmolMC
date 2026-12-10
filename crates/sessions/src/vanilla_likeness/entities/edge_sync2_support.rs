//! Shared helpers for the per-type entity replication matrix slice
//! (`edge_sync2`). Status: awaiting independent validation.
//!
//! This slice extends the `edge_sync` wire-format slice with the SYSTEMATIC
//! per-type matrices the scout found missing (SCOUT_INVENTORY H1/H2/H3): the
//! registered `clientTrackingRange`/`updateInterval`/`trackDeltas` of every
//! `EntityTypes` registration, the 60-tick position-refresh cadence those
//! values imply, and the per-type base attributes.
//!
//! It reuses `edge_phys_support`'s dual-backend setup (`watcher`, `summon`,
//! `track`, `dual!`) and adds only the position-refresh counter and the
//! stationary-mob NBT this slice needs. Every expected value is sourced from
//! `unz/` and cited per test; nothing here computes an expectation from
//! SmolMC. Paths below are relative to `unz/net/minecraft/`.
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::packets::Cb;

/// NBT for a summoned mob that must not run AI and stands on the ground:
/// `Mob.isEffectiveAi()` false (no `travel`, no gravity, no goals), resting
/// (`OnGround`), never despawning (`PersistenceRequired`). Stock honours
/// `NoAI` (`Entity.load` -> `setNoAi`); SmolMC's `/summon` ignores mob NBT
/// (documented setup mask ENT-edge_sync-04 family), so on SmolMC the mob
/// keeps its AI.
pub(super) const STILL: &str = "{NoAI:1b,OnGround:1b,PersistenceRequired:1b}";

/// Position-refresh packets for `id`, in arrival order: a relative move that
/// carries a delta (`ClientboundMoveEntityPacket.Pos`/`PosRot`,
/// `delta: Some(..)`) or an absolute `ClientboundEntityPositionSyncPacket`.
///
/// VANILLA: `server/level/ServerEntity.java` `sendChanges` — the forced
///   refresh `shouldSendPosition = positionChanged || tickCount %
///   FORCED_POS_UPDATE_PERIOD(60) == 0` (line 190) reaches `createMovePacket`
///   (line 265), which emits a `Pos` delta packet, or `EntityPositionSync`
///   when `getRequiresPrecisePosition()` / `teleportDelay > 400` /
///   `wasRiding` / the on-ground state changed (lines 266-278).
/// DETECTS: counting rotation-only moves (`delta: None`) or the `AddEntity`
///   pairing as a refresh. LIMITS: the caller supplies an event window that
///   starts after pairing, so the returned set is refreshes only.
pub(super) fn position_refreshes(ev: &[Event], id: i32) -> Vec<&Event> {
    ev.iter()
        .filter(|e| match &e.pkt {
            Cb::MoveEntity {
                id: i,
                delta: Some(_),
                ..
            } => *i == id,
            Cb::EntityPositionSync { id: i, .. } => *i == id,
            _ => false,
        })
        .collect()
}

/// The tick stamps of `ev` entries that are position refreshes for `id`.
pub(super) fn position_refresh_ticks(ev: &[Event], id: i32) -> Vec<u64> {
    position_refreshes(ev, id)
        .into_iter()
        .map(|e| e.tick)
        .collect()
}
