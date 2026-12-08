//! Entity-tracking side packets: `ClientboundSetEntityLinkPacket` (leash
//! restore, pairing, drop) and `ClientboundAddTransientBlockPacket` (falling
//! block landing) — audit slice `edge_waudit` (Awaiting validation).

use super::edge_chunks_support::{dual, settle_load};
use super::edge_cmds_support::idle;
use super::edge_waudit_trk_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Event, Spec};
use crate::vanilla_likeness::vanilla;

/// `ClientboundSetEntityLinkPacket`: int sourceId, int destId (0 = none).
fn links(ev: &[Event]) -> Vec<(i32, i32)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SET_ENTITY_LINK)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let v = (r.i32().unwrap(), r.i32().unwrap());
            r.finish().unwrap();
            v
        })
        .collect()
}

fn added(ev: &[Event], kind: &str) -> Vec<i32> {
    let k = vanilla::entity_type(kind);
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == k => Some(id),
            _ => None,
        })
        .collect()
}

/// VANILLA: `world/entity/Leashable.java`: `leash` is `LeashData.CODEC`
///   (`Codec.xor(UUID, BlockPos.CODEC)`; a block position is an int array);
///   `Entity.baseTick` → `tickLeash` → `restoreLeashFromSave` →
///   `LeashFenceKnotEntity.getOrCreateKnot(pos)` + `setLeashedTo(.., true)` →
///   `sendToTrackingPlayers(ClientboundSetEntityLinkPacket(pig, knot))`;
///   `ServerEntity.sendPairingData` ends the pairing bundle of a leashed
///   entity with `SetEntityLink(entity, holder)`; when the knot is removed,
///   `tickLeash` sees `!holder.canInteractWithLevel()` and, with
///   `entity_drops` true, `dropLeash` → `SetEntityLink(pig, null)` (destId 0)
///   and a lead item.
/// PATH: oak fence at (3, 64, 6); `/summon pig 3.5 64 4.5 {NoAI:1b,
///   leash:[I;3,64,6]}`; late joiner B; `/kill @e[type=leash_knot]`.
/// EXPECT: A: AddEntity pig, then SetEntityLink(pig, knot) where knot is the
///   leash_knot A was given; B's pig pairing bundle (between delimiters)
///   contains SetEntityLink(pig, knot) as its last packet; after the kill A
///   receives SetEntityLink(pig, 0) and an item entity is added.
/// DETECTS: missing link packets on restore, pairing without the link, no
///   unlink on holder loss, a stale destination id.
async fn leash_link_restore_pairing_and_drop(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    b.set_block([3, 64, 6], "oak_fence", &[]).await;
    let mark = a.mark();
    let pig = summon(b, &a, "pig", [3.5, 64.0, 4.5], "{NoAI:1b,leash:[I;3,64,6]}").await;
    let ev = wait(
        b,
        &a,
        mark,
        20,
        "leash restored (SetEntityLink for the pig)",
        |ev| links(ev).iter().any(|(s, _)| *s == pig),
    )
    .await;
    let knots = added(&ev, "leash_knot");
    assert_eq!(knots.len(), 1, "one leash knot created:\n{}", quiet(&ev));
    let knot = knots[0];
    assert_eq!(links(&ev), vec![(pig, knot)], "live link on restore");
    let late = b.join("B").await;
    let ev = wait(b, &late, 0, 40, "B tracks the pig", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { id, .. } if id == pig))
    })
    .await;
    let start = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::AddEntity { id, .. } if id == pig))
        .unwrap();
    let end = start
        + ev[start..]
            .iter()
            .position(|e| e.id == vanilla::play_cb::BUNDLE_DELIMITER)
            .expect("pairing bundle closed");
    assert!(
        start >= 1 && ev[start - 1].id == vanilla::play_cb::BUNDLE_DELIMITER,
        "pig pairing is a bundle"
    );
    assert_eq!(
        links(&ev[end - 1..end]),
        vec![(pig, knot)],
        "pairing bundle ends with SetEntityLink(pig, knot):\n{}",
        quiet(&ev[start - 1..=end])
    );
    let mark = a.mark();
    setup(b, "kill @e[type=minecraft:leash_knot]", "Killed ").await;
    let ev = wait(b, &a, mark, 20, "unlink after the knot is removed", |ev| {
        links(ev).contains(&(pig, 0))
    })
    .await;
    idle(b, 3).await;
    let ev2 = a.events_since(mark);
    assert_eq!(
        links(&ev2),
        vec![(pig, 0)],
        "one unlink packet:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        added(&ev2, "item").len(),
        1,
        "entity_drops: the lead is dropped"
    );
    a.assert_healthy();
    late.assert_healthy();
}

/// `ClientboundAddTransientBlockPacket`: `BlockPos` (packed long:
/// x << 38 | z << 12 | y, 26/26/12 bits signed) + VarInt state id
/// (`ByteBufCodecs.idMapper(Block.BLOCK_STATE_REGISTRY)`).
fn transient(e: &Event) -> ([i32; 3], i32) {
    let mut r = Rd::new(&e.raw);
    let p = r.block_pos().unwrap();
    let s = r.varint().unwrap();
    r.finish().unwrap();
    (p, s)
}

/// VANILLA: `world/entity/item/FallingBlockEntity.java` `tick`: on landing
///   (`onGround`, replaceable, survivable, not still falling)
///   `setBlockAndUpdate(pos, state)`, then
///   `chunkMap.sendToTrackingPlayers(this, BlockUpdate(pos, state))` and
///   `sendToTrackingPlayers(this, AddTransientBlock(pos, state))` back to back,
///   then `discard()` (→ `ChunkMap.removeEntity` → RemoveEntities); the block
///   change itself is also broadcast by `ChunkHolder.broadcastChanges` to the
///   chunk's players (a second BlockUpdate).
/// PATH: `/summon falling_block 6.5 70 6.5 {BlockState:{Name:"minecraft:sand"}}`
///   over the flat grass (top y 63).
/// EXPECT: the watcher's first BlockUpdate at (6, 64, 6) (sand) is immediately
///   followed by AddTransientBlock((6, 64, 6), sand); RemoveEntities for the
///   falling block follows; exactly two BlockUpdates for that position overall.
/// DETECTS: missing transient-block packet, a different order, landing at the
///   wrong height, no direct tracking-player update.
async fn falling_block_landing_sends_transient_block(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    let sand = vanilla::default_state("sand");
    let at = [6, 64, 6];
    let mark = a.mark();
    let fb = summon(
        b,
        &a,
        "falling_block",
        [6.5, 70.0, 6.5],
        "{BlockState:{Name:\"minecraft:sand\"}}",
    )
    .await;
    let gone = |ev: &[Event]| {
        ev.iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&fb)))
    };
    wait(b, &a, mark, 40, "falling block landed and removed", gone).await;
    idle(b, 5).await;
    let ev = a.events_since(mark);
    let updates: Vec<usize> = ev
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e.pkt, Cb::BlockUpdate { pos, .. } if pos == at))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        updates.len(),
        2,
        "two BlockUpdates at {at:?} (entity tracking + chunk broadcast):\n{}",
        quiet(&ev)
    );
    let first = updates[0];
    assert!(
        matches!(ev[first].pkt, Cb::BlockUpdate { state, .. } if state == sand),
        "first BlockUpdate is sand"
    );
    let next = &ev[first + 1];
    assert!(
        next.id == vanilla::play_cb::ADD_TRANSIENT_BLOCK && transient(next) == (at, sand),
        "AddTransientBlock(pos, sand) right after the entity's BlockUpdate:\n{}",
        quiet(&ev[first..(first + 3).min(ev.len())])
    );
    let removed = ev
        .iter()
        .position(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&fb)))
        .unwrap();
    assert!(
        removed > first + 1,
        "RemoveEntities after the landing packets"
    );
    a.assert_healthy();
}

dual! {
    leash_restore_pairing_and_drop_send_set_entity_link: leash_link_restore_pairing_and_drop();
    falling_block_landing_sends_block_update_then_transient_block: falling_block_landing_sends_transient_block();
}
