//! Shared support for `world::edge_wres_dbg_*`: the debug subscriptions the
//! World audit left without a per-subscription test (`bees`, `breezes`,
//! `bee_hives`, `entity_block_intersections`, `game_event_listeners`,
//! `game_events`, `village_sections`, `structures`). Status: awaiting
//! independent validation.
//!
//! Nothing here computes an expected value; the scenario modules derive them
//! from `unz/net/minecraft/**`. This module subscribes, waits and decodes.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `util/debug/DebugSubscriptions.java` registration order = registry ids
//!   (see `edge_waudit_net_debug` module docs): bees 1, breezes 3,
//!   entity_block_intersections 6, bee_hives 7, village_sections 10,
//!   raids 11, structures 12, game_event_listeners 13, game_events 15.
//! - `util/debug/DebugSubscription.java`: `Update` = registry VarInt +
//!   `optional(value)`; `Event` = registry VarInt + value.
//!   `ClientboundDebugBlockValuePacket(BlockPos, Update)`,
//!   `ClientboundDebugEntityValuePacket(VarInt entity, Update)`,
//!   `ClientboundDebugChunkValuePacket(ChunkPos long, Update)`,
//!   `ClientboundDebugEventPacket(Event)`.
//! - Only operators receive debug packets (`ServerPlayer.debugSubscriptions`
//!   → `ServerDebugSubscribers.hasRequiredPermissions`).
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

use super::edge_cmds_support::{idle, op};
use super::edge_session_support::position;
use super::edge_waudit_net_support::{debug_subscriptions, raws, sync};

pub(super) const SUB_BEES: i32 = 1;
pub(super) const SUB_BREEZES: i32 = 3;
pub(super) const SUB_ENTITY_BLOCK_INTERSECTIONS: i32 = 6;
pub(super) const SUB_BEE_HIVES: i32 = 7;
pub(super) const SUB_VILLAGE_SECTIONS: i32 = 10;
pub(super) const SUB_RAIDS: i32 = 11;
pub(super) const SUB_STRUCTURES: i32 = 12;
pub(super) const SUB_GAME_EVENT_LISTENERS: i32 = 13;
pub(super) const SUB_GAME_EVENTS: i32 = 15;

const DEBUG_PACKETS: [i32; 4] = [
    cb::DEBUG_EVENT,
    cb::DEBUG_BLOCK_VALUE,
    cb::DEBUG_ENTITY_VALUE,
    cb::DEBUG_CHUNK_VALUE,
];

/// Joins and waits for the first position.
pub(super) async fn join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    c
}

/// Operator + non-operator peer, both subscribed to `subs`, the request
/// processed (UseItemOn sentinel) and the synchronizers awake.
pub(super) async fn setup(
    b: &Backend,
    op_name: &str,
    peer_name: &str,
    subs: &[i32],
) -> (Client, Client) {
    let o = join(b, op_name).await;
    op(b, &o).await;
    let p = join(b, peer_name).await;
    for c in [&o, &p] {
        let m = c.mark();
        c.send(debug_subscriptions(subs));
        sync(b, c, m).await;
    }
    idle(b, 5).await;
    (o, p)
}

/// The non-operator peer received no debug packet since `mark`.
pub(super) fn assert_peer_silent(p: &Client, mark: usize) {
    let ev = p.events_since(mark);
    assert!(
        !ev.iter().any(|e| DEBUG_PACKETS.contains(&e.id)),
        "non-operator must receive no debug packet:\n{}",
        fmt_events(&ev)
    );
}

fn update(rd: &mut Rd) -> (i32, Option<Vec<u8>>) {
    let sub = rd.varint().unwrap();
    let v = if rd.bool().unwrap() {
        Some(rd.rest().to_vec())
    } else {
        rd.finish().unwrap();
        None
    };
    (sub, v)
}

/// `ClientboundDebugBlockValuePacket`: (pos, sub, value bytes if present).
pub(super) fn block_values(ev: &[Event]) -> Vec<([i32; 3], i32, Option<Vec<u8>>)> {
    raws(ev, cb::DEBUG_BLOCK_VALUE)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let pos = rd.block_pos().unwrap();
            let (sub, v) = update(&mut rd);
            (pos, sub, v)
        })
        .collect()
}

/// `ClientboundDebugEntityValuePacket`: (entity, sub, value bytes).
pub(super) fn entity_values(ev: &[Event]) -> Vec<(i32, i32, Option<Vec<u8>>)> {
    raws(ev, cb::DEBUG_ENTITY_VALUE)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let id = rd.varint().unwrap();
            let (sub, v) = update(&mut rd);
            (id, sub, v)
        })
        .collect()
}

/// `ClientboundDebugChunkValuePacket`: ((x, z), sub, value bytes)
/// (`FriendlyByteBuf.writeChunkPos`: x low 32 bits, z high 32 bits).
pub(super) fn chunk_values(ev: &[Event]) -> Vec<((i32, i32), i32, Option<Vec<u8>>)> {
    raws(ev, cb::DEBUG_CHUNK_VALUE)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let l = rd.i64().unwrap();
            let (sub, v) = update(&mut rd);
            ((l as i32, (l >> 32) as i32), sub, v)
        })
        .collect()
}

/// `ClientboundDebugEventPacket`: (sub, event bytes).
pub(super) fn debug_events(ev: &[Event]) -> Vec<(i32, Vec<u8>)> {
    raws(ev, cb::DEBUG_EVENT)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let sub = rd.varint().unwrap();
            (sub, rd.rest().to_vec())
        })
        .collect()
}

/// Entity id of the first AddEntity of `kind` in `ev`.
pub(super) fn added(ev: &[Event], kind: &str) -> Option<i32> {
    let want = vanilla::entity_type(kind);
    ev.iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id, kind, .. } if kind == want => Some(id),
        _ => None,
    })
}

/// Index of `name` in the `minecraft:game_event` registry
/// (`world/level/gameevent/GameEvent.java` registration order).
pub(super) fn game_event_id(name: &str) -> i32 {
    crate::vanilla_likeness::generated::ids::GAME_EVENTS
        .iter()
        .position(|n| *n == name)
        .unwrap_or_else(|| panic!("unknown game event {name}")) as i32
}

#[test]
fn edge_wres_dbg_support_self_check() {
    // `GameEvent.java`: block_activate first, block_place ninth.
    assert_eq!(game_event_id("block_activate"), 0);
    assert_eq!(game_event_id("block_place"), 8);
    assert_eq!(game_event_id("step"), 42);
}
