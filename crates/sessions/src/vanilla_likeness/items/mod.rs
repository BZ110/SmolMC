//! Item entities and inventory/container interaction parity.
//!
//! VANILLA SOURCE (all paths relative to `unz/net/minecraft/`)
//! - `world/entity/item/ItemEntity.java`: tick, merge, pickup, lifetime.
//! - `world/entity/LivingEntity.java` `drop`, `createItemStackToDrop`, `take`,
//!   `swing`, equipment change broadcast.
//! - `server/level/ServerPlayer.java` `drop(boolean)`, container synchroniser.
//! - `world/entity/player/Inventory.java` `add`, `placeItemBackInInventory`,
//!   `removeFromSelected`, `getSlotWithRemainingSpace`, `getFreeSlot`.
//! - `world/inventory/AbstractContainerMenu.java` `doClick`, `moveItemStackTo`,
//!   quick-craft state machine, `broadcastChanges`/`broadcastFullState`.
//! - `world/inventory/InventoryMenu.java` `quickMoveStack`, `removed`.
//! - `world/inventory/{Slot,ArmorSlot,ResultSlot}.java`.
//! - `server/network/ServerGamePacketListenerImpl.java` `handleContainerClick`,
//!   `handlePlayerAction`, `handleSetCarriedItem`, `handleSetCreativeModeSlot`.
//! - `world/level/block/Block.java` `popResource`.
//! - `server/level/ServerEntity.java` `sendChanges`, `sendPairingData`.
//!
//! OBSERVATION METHOD FOR CLICKS: every click sent by [`click`] carries a
//! deliberately wrong `HashedStack` prediction for all 46 slots and for the
//! cursor. `handleContainerClick` stores the client predictions as the remote
//! state (`setRemoteSlotUnsafe`, `setRemoteCarried`) and `broadcastChanges`
//! then sends a ContainerSetSlot for every slot and a SetCursorItem, because
//! no real stack matches the bogus hash. The client model
//! (`ClientState.inventory`/`cursor`) is therefore refreshed from the server
//! after every click, whatever the server's sync strategy. A vanilla client
//! may legitimately send a wrong prediction (desync), so this is in-contract.
#![allow(clippy::needless_range_loop)]
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Stack, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb, play_sb as sb};

mod clicks;
mod containers;
mod crafting;
mod drag;
mod durability_components;
mod entity;
mod hands;
mod pickup_all;
mod quick_move;
mod stack_limits_catalog;
mod swap;
mod sync;
mod throw;

pub use crate::vanilla_likeness::harness::packets::out as act;
pub use out::{CLONE, PICKUP, PICKUP_ALL, QUICK_CRAFT, QUICK_MOVE, SWAP, THROW};

/// `AbstractContainerMenu.SLOT_CLICKED_OUTSIDE`.
pub const OUTSIDE: i16 = -999;

/// One expected slot: (menu slot, item name, count).
pub type Slot3 = (usize, &'static str, i32);

/// A prediction no real stack can match (bedrock x77 with no components).
pub fn bogus() -> out::Predicted {
    out::Predicted {
        item: vanilla::item_id("bedrock"),
        count: 77,
    }
}

/// Starts a survival server, joins "Alice", reports her spawn position once
/// (a vanilla client sends a movement packet every tick after loading) and
/// installs `slots` with the inventory fixture.
pub async fn setup(slots: &[Slot3]) -> (Server, Client) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Alice").await;
    let p = a.position();
    a.move_to(p, true);
    s.tick(1).await;
    s.fixture_inventory(&a, slots).await;
    s.tick(1).await;
    (s, a)
}

/// Sends a window-0 click with the client's current stateId and bogus
/// predictions for every slot and the cursor, then lets two ticks pass.
pub async fn click(s: &Server, c: &Client, slot: i16, button: i8, input: i32) {
    click_window(s, c, 0, slot, button, input).await;
}
pub async fn click_window(s: &Server, c: &Client, window: i32, slot: i16, button: i8, input: i32) {
    let state = c.st().inventory_state;
    let preds: Vec<(i16, Option<out::Predicted>)> = (0..46).map(|i| (i, Some(bogus()))).collect();
    c.send(out::container_click(
        window,
        state,
        slot,
        button,
        input,
        &preds,
        Some(bogus()),
    ));
    s.tick(2).await;
}
/// Sends a click with explicit stateId/predictions (sync tests).
pub fn raw_click(
    c: &Client,
    state: i32,
    slot: i16,
    button: i8,
    input: i32,
    changed: &[(i16, Option<out::Predicted>)],
    carried: Option<out::Predicted>,
) {
    c.send(out::container_click(
        0, state, slot, button, input, changed, carried,
    ));
}
pub fn pred(item: &str, count: i32) -> Option<out::Predicted> {
    Some(out::Predicted {
        item: vanilla::item_id(item),
        count,
    })
}

/// `ServerboundPlayerActionPacket` with the 26.3 ordinals; position/face
/// are ignored by vanilla for drop/swap actions.
pub fn action(a: i32) -> Vec<u8> {
    out::player_action(a, [0, 0, 0], 0, 0)
}

/// `ServerboundSetCreativeModeSlotPacket`: SHORT slot,
/// `ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC` (VarInt count; if > 0 item
/// VarInt + `DataComponentPatch.DELIMITED_STREAM_CODEC`: VarInt added 0,
/// VarInt removed 0 for a plain stack).
pub fn creative_slot(slot: i16, item: &str, count: i32) -> Vec<u8> {
    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot).varint(count);
    if count > 0 {
        w.varint(vanilla::item_id(item)).varint(0).varint(0);
    }
    w.finish()
}

pub fn show_inv(st: &[Stack], cursor: &Stack) -> String {
    let v: Vec<String> = st
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| format!("{i}:{}", s.show()))
        .collect();
    format!("[{}] cursor {}", v.join(", "), cursor.show())
}
fn norm(expected: &[Slot3]) -> Vec<(usize, String, i32)> {
    let mut v: Vec<(usize, String, i32)> = expected
        .iter()
        .filter(|e| e.2 > 0)
        .map(|&(s, n, c)| (s, n.to_string(), c))
        .collect();
    v.sort();
    v
}
/// Asserts the full 46-slot window-0 model and the cursor.
pub fn assert_inv(c: &Client, expected: &[Slot3], cursor: Option<(&str, i32)>, ctx: &str) {
    let st = c.st();
    assert_eq!(st.inventory.len(), 46, "{ctx}: window 0 must have 46 slots");
    let got: Vec<(usize, String, i32)> = st
        .inventory
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| (i, s.name().to_string(), s.count))
        .collect();
    let want = norm(expected);
    let got_cur = if st.cursor.is_empty() {
        None
    } else {
        Some((st.cursor.name().to_string(), st.cursor.count))
    };
    let want_cur = cursor.map(|(n, c)| (n.to_string(), c));
    assert!(
        got == want && got_cur == want_cur,
        "{ctx}\n  vanilla expects: {want:?} cursor {want_cur:?}\n  server state:    {got:?} cursor {got_cur:?}"
    );
}

/// Runs a click sequence from an initial inventory and checks the result.
pub async fn run_clicks(
    init: &[Slot3],
    clicks: &[(i16, i8, i32)],
    expected: &[Slot3],
    cursor: Option<(&str, i32)>,
    ctx: &str,
) -> (Server, Client) {
    let (s, a) = setup(init).await;
    for &(slot, button, input) in clicks {
        click(&s, &a, slot, button, input).await;
    }
    assert_inv(
        &a,
        expected,
        cursor,
        &format!("{ctx}; clicks {clicks:?} from {init:?}"),
    );
    a.assert_healthy();
    (s, a)
}

/// Item entities currently known to the client: (id, item name, count).
pub fn item_entities(c: &Client) -> Vec<(i32, String, i32)> {
    let st = c.st();
    let kind = vanilla::entity_type("item");
    let mut v: Vec<(i32, String, i32)> = st
        .entities
        .iter()
        .filter(|(_, e)| e.kind == kind)
        .map(|(id, e)| {
            let (n, k) = match e.meta.get(&ITEM_DATA_INDEX) {
                Some(MetaValue::Stack(s)) => (s.name().to_string(), s.count),
                _ => ("<no DATA_ITEM>".to_string(), 0),
            };
            (*id, n, k)
        })
        .collect();
    v.sort();
    v
}
/// AddEntity events for item entities in `ev`.
pub fn item_spawns(ev: &[Event]) -> Vec<(u64, i32, [f64; 3], [f64; 3], i32)> {
    let kind = vanilla::entity_type("item");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity {
                id,
                kind: k,
                pos,
                vel,
                data,
                ..
            } if *k == kind => Some((e.tick, *id, *pos, *vel, *data)),
            _ => None,
        })
        .collect()
}
/// `ItemEntity.DATA_ITEM` index: Entity defines 8 accessors
/// (`DATA_SHARED_FLAGS_ID` .. `DATA_TICKS_FROZEN`, indices 0-7,
/// `world/entity/Entity.java` lines 257-271); ItemEntity's first and only
/// accessor is therefore index 8.
pub const ITEM_DATA_INDEX: u8 = 8;

/// Compact event listing for diagnostics (drops chunk/keepalive noise).
pub fn brief(ev: &[Event]) -> String {
    ev.iter()
        .filter(|e| {
            !matches!(
                e.pkt,
                Cb::KeepAlive { .. }
                    | Cb::Chunk { .. }
                    | Cb::ChunkBatchStart
                    | Cb::ChunkBatchFinished { .. }
                    | Cb::SetTime { .. }
                    | Cb::UpdateAttributes { .. }
            )
        })
        .map(|e| match &e.pkt {
            Cb::ContainerContent {
                window,
                state,
                items,
                carried,
            } => format!(
                "t{} SetContent w{window} s{state} {}",
                e.tick,
                show_inv(items, carried)
            ),
            Cb::ContainerSlot {
                window,
                state,
                slot,
                item,
            } => format!(
                "t{} SetSlot w{window} s{state} {slot}={}",
                e.tick,
                item.show()
            ),
            Cb::Other { id, len } => format!("t{} Other {id:#04x} len {len}", e.tick),
            p => format!("t{} {p:?}", e.tick),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Entity ID carried at the start of a SwingAnimation payload
/// (`ClientboundSwingAnimationPacket.STREAM_CODEC`: VAR_INT entityId first).
pub fn swing_entity(e: &Event) -> Option<i32> {
    if e.id != cb::SWING_ANIMATION {
        return None;
    }
    Rd::new(&e.raw).varint().ok()
}

/// Waits up to `max` ticks for the first item AddEntity after `mark`.
pub async fn await_item_spawn(
    s: &Server,
    c: &Client,
    mark: usize,
    max: u64,
    what: &str,
) -> (u64, i32, [f64; 3], [f64; 3], i32) {
    let kind = vanilla::entity_type("item");
    s.until(c, max, what, |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == kind))
    })
    .await;
    item_spawns(&c.events_since(mark))[0]
}

mod drag_boundaries;

mod pickup_boundaries;

mod equip_use_matrix;

mod use_selection;

mod clone_matrix;

mod creative_count_matrix;
mod creative_slot_matrix;
mod spyglass_use;
mod table_collection;

mod entity_merge_matrix;
