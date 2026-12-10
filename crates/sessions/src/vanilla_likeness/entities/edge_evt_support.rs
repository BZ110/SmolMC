//! Shared helpers for the EntityEvent catalog slice (`edge_evt`).
//! Status: awaiting independent validation.
//!
//! The generated `edge_evt_rows` matrix records, for every code number
//! 0..=72, the `EntityEvent.java` constant (if any) and every emission site
//! in the 26.3 sources (`EntityEvent.java` + the broadcast scan). This slice
//! adds the behavioural rows on top: the SmolMC-reachable deterministic
//! scenarios (`edge_evt_smolmc.rs`), the stock-first catalog rows for codes
//! whose trigger mobs are not SmolMC-spawnable (`edge_evt_stock.rs`), and the
//! plain catalog anchors (`edge_evt_catalog.rs`).
//!
//! It reuses the `edge_phys_support` dual-backend setup (`watcher`, `summon`,
//! `cmd`, `setblock`, `fill`, `gamerule`, `dual!`, `until_bulk`) and the
//! `edge_sync_support` bounded waits. Every expected value is sourced from
//! `unz/` and cited per test; nothing here computes an expectation from
//! SmolMC. Paths below are relative to `unz/net/minecraft/`.
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::packets::Cb;

pub(super) use super::edge_phys_support::{
    GROUND, SITE, SITE_X, SITE_Z, added_at, cmd, dual, explosions, fill, quiet, setblock, summon,
    until_bulk, watcher,
};
pub(super) use super::edge_sync2_support::STILL;

/// `(tick, code)` of every `ClientboundEntityEventPacket` for `id`, in
/// arrival order. Wire source: `network/protocol/game/ClientboundEntityEventPacket.java`
/// (raw int entity id, byte event id); the emission broadcast is
/// `server/level/ServerLevel.java:1263 broadcastEntityEvent` ->
/// `sendToTrackingPlayersAndSelf`.
pub(super) fn evt_at(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityEvent { id: i, event } if *i == id => Some((e.tick, *event)),
            _ => None,
        })
        .collect()
}

/// The codes of every `ClientboundEntityEventPacket` for `id` (order kept).
pub(super) fn evt_codes(ev: &[Event], id: i32) -> Vec<i8> {
    evt_at(ev, id).into_iter().map(|(_, c)| c).collect()
}

/// `(tick, entity_id, code)` of every EntityEvent in the window, in arrival
/// order — for catalog-negative assertions over ALL entities.
pub(super) fn all_evt(ev: &[Event]) -> Vec<(u64, i32, i8)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityEvent { id, event } => Some((e.tick, *id, *event)),
            _ => None,
        })
        .collect()
}

/// True when the window contains an EntityEvent for `id` with `code`.
pub(super) fn has_evt(ev: &[Event], id: i32, code: i8) -> bool {
    evt_codes(ev, id).contains(&code)
}

/// The tick of the first EntityEvent `code` for `id`, if any.
pub(super) fn first_evt_tick(ev: &[Event], id: i32, code: i8) -> Option<u64> {
    evt_at(ev, id)
        .into_iter()
        .find(|(_, c)| *c == code)
        .map(|(t, _)| t)
}

/// True when any entity in the window received an EntityEvent with `code`.
pub(super) fn any_evt_code(ev: &[Event], code: i8) -> bool {
    all_evt(ev).iter().any(|(_, _, c)| *c == code)
}

/// Positive-evidence helpers: damage events and hurt animation for `id`.
pub(super) fn damaged(ev: &[Event], id: i32) -> bool {
    ev.iter()
        .any(|e| matches!(e.pkt, Cb::DamageEvent { id: i, .. } if i == id))
}

pub(super) fn hurt_anim(ev: &[Event], id: i32) -> bool {
    ev.iter()
        .any(|e| matches!(e.pkt, Cb::HurtAnimation { id: i, .. } if i == id))
}

/// True when `ids` contains `id` in a `RemoveEntities` packet.
pub(super) fn removed(ev: &[Event], id: i32) -> bool {
    ev.iter()
        .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
}
