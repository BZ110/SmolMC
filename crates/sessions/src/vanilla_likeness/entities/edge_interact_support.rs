//! Fresh inventory evidence for bucket and shearing interactions.
use super::edge_drops_support::slot;
use crate::vanilla_likeness::harness::{Client, backend::Backend, packets::Cb};

/// ServerGamePacketListenerImpl.java:2247-2278 sends the full state on a
/// stale state ID. ServerPlayer.java:336-338 sends window 0 including the
/// first hotbar slot. A cached unchanged hand cannot prove a rejection.
pub(super) async fn refresh_hand(b: &Backend, c: &Client) {
    let mark = c.mark();
    b.refresh_inventory(c).await;
    let events = c.events_since(mark);
    let hand = events
        .iter()
        .rev()
        .find_map(|e| match &e.pkt {
            Cb::ContainerContent {
                window: 0, items, ..
            } => items.get(36),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no authoritative hotbar snapshot after refresh: {events:?}"));
    assert_eq!(
        &slot(c, 36),
        hand,
        "cached hand disagrees with authoritative snapshot"
    );
}
