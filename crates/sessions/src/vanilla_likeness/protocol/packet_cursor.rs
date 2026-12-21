//! `ClientboundSetCursorItemPacket` positive-sync parity slice
//! (`.agent-state/SCOUT_PROTOCOL_PACKETS.md` partial family `set_cursor_item`,
//! top-12 item #3). **Awaiting validation** — authored from `unz/` only.
//!
//! Source map (re-verified line-by-line while authoring):
//!
//! - Wire: `network/protocol/game/ClientboundSetCursorItemPacket.java:9-12`
//!   record with `ItemStack.OPTIONAL_STREAM_CODEC`;
//!   `world/item/ItemStack.java:143-168,1248` — VarInt count, `count <= 0`
//!   encodes/decodes as the empty stack, else count + item id + component patch.
//! - Sole send site: `server/level/ServerPlayer.java:349-353`
//!   `sendCarriedChange` → `connection.send(new ClientboundSetCursorItemPacket(...))`
//!   — only to the acting player.
//! - Diff gate: `world/inventory/AbstractContainerMenu.java:331-341`
//!   `synchronizeCarriedToRemote` sends only when `!suppressRemoteUpdates` and
//!   `!remoteCarried.matches(getCarried())`; called from `broadcastChanges`
//!   (`:225-250`). `network/HashedStack.java:14-22,45-52` — `EMPTY.matches`
//!   is exactly `stack.isEmpty()`; `ActualItem.matches` compares count, item
//!   and components.
//! - Click path: `server/network/ServerGamePacketListenerImpl.java:2247-2284`
//!   `handleContainerClick` validates containerId/spectator/dead/`stillValid`/
//!   `isValidSlotIndex` (`AbstractContainerMenu.java:139-141`: `-1`, `-999` or
//!   `< slots.size()`), then `suppressRemoteUpdates` → `clicked(...)` →
//!   seeds the remote view from the client's predicted `changedSlots` via
//!   `setRemoteSlotUnsafe` (`:2264-2270`) and `carriedItem` via
//!   `setRemoteCarried` (`:2272`) → `resumeRemoteUpdates` (`:2273`) →
//!   `broadcastChanges()` (`:2277`). A cursor packet therefore appears exactly
//!   when the post-click server cursor differs from the client's reported one.
//! - Click branches: `AbstractContainerMenu.java:400-540` `doClick`
//!   (buttons 0/1 only, `:647-649`): slot `-999` PRIMARY drops the whole
//!   cursor and clears it, SECONDARY drops `split(1)`; empty slot takes the
//!   cursor via `safeInsert`; occupied slot with empty cursor takes the whole
//!   stack (`tryRemove`, `world/inventory/Slot.java:97-116`); same-item merge
//!   via `safeInsert` (`Slot.java:137-157`); different-item swap when the
//!   cursor fits the slot's max stack size (`mayPlace`/`mayPickup` default
//!   true, `Slot.java:44-46,89-91`).
//! - Menu layout: `world/inventory/InventoryMenu.java:44-76` — window 0 has
//!   46 slots; menu 9..35 = inventory raw 9..35, menu 36..44 = raw 0..8
//!   (`AbstractContainerMenu.addInventoryExtendedSlots/HotbarSlots`).
//! - Close: `ServerGamePacketListenerImpl.java:2241-2244` → `ServerPlayer
//!   .doCloseContainer` → `AbstractContainerMenu.removed` →
//!   `dropOrPlaceInInventory` → `Inventory.placeItemBackInInventory`
//!   (`world/entity/player/Inventory.java:304-336`): tries
//!   `getSlotWithRemainingSpace` first (`:307`, method `:216-230`; its
//!   `hasRemainingSpaceForItem:83-85` requires `!isEmpty()`, so an otherwise
//!   empty inventory yields -1), falls back to `getFreeSlot()` (`:310`, method
//!   `:87-95` scans raw index 0 upward → raw 0) with `Prediction.SERVER_ONLY`,
//!   then `setCarried(EMPTY)`. The pickup broadcast had forced `remoteCarried`
//!   to the stack, so the next `ServerPlayer.tick` → `broadcastChanges`
//!   (`:673`) diffs EMPTY vs that stack and sends `ClientboundSetCursorItemPacket`
//!   = the empty stack (live stock 26.3 confirms this close→empty-cursor packet).
//! - Shift-click: `InventoryMenu.quickMoveStack` moves stacks directly
//!   (menu 36..44 → `moveItemStackTo(stack, 9, 36, false)`); the QUICK_MOVE
//!   branch of `doClick` never calls `setCarried`.
//!
//! Observability note (not an expectation source): SmolMC currently carries
//! the cursor only inside `menu_contents` (`crates/protocol-777/src/pvp.rs:345`);
//! no standalone SET_CURSOR_ITEM (0x62) encoder exists, so the positive
//! `Cb::CursorItem` assertions below are expected to be RED on SmolMC until
//! the packet is implemented.
//!
//! Novelty / dedup: `items::sync::sync_wrong_carried_prediction_corrected_by_set_cursor`
//! (`items/sync.rs:185-199`, registered, live red for the same missing 0x62
//! encoder) already asserts a POSITIVE `Cb::CursorItem` on this same source
//! branch (`synchronizeCarriedToRemote` → `ServerPlayer.java:350-353`). The
//! pickup scenario here is NOT a pure duplicate of it: it sends
//! `changedSlots=&[]`, so the emptied slot 36 also produces its own
//! `ClientboundContainerSetSlotPacket` in the SAME `broadcastChanges` batch
//! (asserted same-tick), plus mirror-state asserts — the sync.rs test predicts
//! slot 36 as empty so it sees only the SetCursor packet. The overlap (both
//! prove the positive cursor packet on that branch) is recorded here; the
//! coordinator mirrors it into `areas/protocol.md` + `DEFECTS.md` at integration.
//!
//! Per-row red nuances on SmolMC (do NOT read these as extra coverage):
//! - `quick_move_shift_click_never_touches_cursor`: its cursor-negative is
//!   trivially satisfied on SmolMC (no 0x62 exists at all); the red that fires
//!   is the missing quick-move SLOT sync (`slot 9 must receive the moved stack`
//!   0 vs 1 — SmolMC resends full `menu_contents` instead of a diff SetSlot).
//!   The cursor-negative only has teeth on the stock backend.
//! - `closing_menu_returns_cursor_stack_to_inventory`: the SmolMC red fails at
//!   the PRE-assert (`pickup must have sent one cursor packet`, 0 vs 1), so the
//!   close→`CursorItem(EMPTY)` behaviour is evidenced ONLY by the stock run;
//!   SmolMC never reaches the close-phase assertion.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, Stack, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
/// tests from one shared scenario body, mirroring `protocol/differential.rs`.
macro_rules! cursor_scenario {
    ($name:ident, $body:path) => {
        mod $name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn smolmc() {
                let b = Backend::smolmc(Spec::survival()).await;
                $body(&b).await;
            }
            #[tokio::test]
            #[ignore = "needs the stock 26.3 reference server"]
            async fn stock() {
                let b = Backend::stock("smolmc-flat").await;
                $body(&b).await;
            }
        }
    };
}

fn cursor_items(ev: &[Event]) -> Vec<(u64, Stack)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::CursorItem { item } => Some((e.tick, item.clone())),
            _ => None,
        })
        .collect()
}

fn slot_sync(ev: &[Event], slot: i16) -> Vec<(u64, Stack)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::ContainerSlot {
                window: 0,
                slot: s,
                item,
                ..
            } if *s == slot => Some((e.tick, item.clone())),
            _ => None,
        })
        .collect()
}

fn item_entities(ev: &[Event]) -> Vec<u64> {
    let kind = vanilla::entity_type("item");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity { kind: k, .. } if *k == kind => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// Left/right click on window 0 (the player's always-active InventoryMenu)
/// with empty `changedSlots` predictions, so every authoritative diff must
/// produce a packet (the `items/containers.rs` trigger pattern).
fn click_window0(c: &Client, slot: i16, button: i8, input: i32, carried: Option<out::Predicted>) {
    let state = { c.st().inventory_state };
    c.send(out::container_click(
        0,
        state,
        slot,
        button,
        input,
        &[],
        carried,
    ));
}

fn pred(item: &str, count: i32) -> out::Predicted {
    out::Predicted {
        item: vanilla::item_id(item),
        count,
    }
}

fn assert_stack(s: &Stack, name: &str, count: i32, ctx: &str) {
    assert_eq!(
        (s.name(), s.count),
        (name, count),
        "{ctx}: expected {name} x{count}"
    );
}

/// Fixture: join, freeze (required before any stock `step`; no-op on
/// SmolMC), clear inventory, put `slots` on the hotbar (menu slots 36..44),
/// and verify the client mirror actually received them (bounded).
async fn fixture_hotbar(b: &Backend, name: &str, slots: &[(usize, &str, i32)]) -> Client {
    let a = b.join(name).await;
    b.freeze().await;
    b.set_hotbar_slots(&a, name, slots).await;
    for &(h, item, count) in slots {
        let menu = 36 + h;
        b.until(
            &a,
            10,
            &format!("fixture {item} x{count} synced to menu slot {menu}"),
            |st| st.inventory[menu].name() == item && st.inventory[menu].count == count,
        )
        .await;
    }
    a
}

/// VANILLA: `AbstractContainerMenu.doClick` PICKUP branch (`unz/net/minecraft/world/inventory/AbstractContainerMenu.java:518-525`):
/// occupied slot + empty cursor + PRIMARY (button 0) takes `pass =
/// clicked.getCount()` via `Slot.tryRemove(pass, Integer.MAX_VALUE)` (`:520`) and
/// `setCarried(itemsTaken)` (`:523`). `ServerGamePacketListenerImpl.handleContainerClick`
/// (`unz/net/minecraft/server/network/ServerGamePacketListenerImpl.java:2263-2277`)
/// seeds `remoteCarried` from the packet's `carriedItem` (empty here), then
/// `broadcastChanges` → `synchronizeCarriedToRemote`
/// (`AbstractContainerMenu.java:331-341`) diffs against the now-occupied
/// cursor and sends `ClientboundSetCursorItemPacket`
/// (`ServerPlayer.java:349-353`) plus the emptied-slot `ClientboundContainerSetSlotPacket`.
/// PATH: sb container_click(0, state, 36, btn 0, PICKUP) → doClick → broadcastChanges.
/// EXPECT: exactly one `Cb::CursorItem` = stone x5 and one `Cb::ContainerSlot`
/// (window 0, slot 36) = empty, both stamped at the same virtual tick (one
/// `broadcastChanges` batch); mirror cursor = stone x5.
/// WHY: fixture puts stone x5 at hotbar 0 = menu slot 36; PRIMARY pickup takes
/// the whole stack (`tryRemove(5, MAX)` → `Slot.java:97-116`).
/// DETECTS: missing cursor packet (Scout partial coverage), wrong stack/count,
/// stale cursor after pickup, pickup without slot update.
/// NOTE (dedup): `items::sync::sync_wrong_carried_prediction_corrected_by_set_cursor`
/// (`items/sync.rs:185-199`) already proves a positive `Cb::CursorItem` on this
/// same branch, but predicts slot 36 empty so it sees ONLY the SetCursor packet.
/// This scenario sends `changedSlots=&[]`, so the emptied slot 36 also yields its
/// own SetSlot in the SAME batch (same-tick assert) plus mirror-state asserts —
/// not a pure duplicate. Overlap recorded in the module doc.
/// LIMITS: survival, fresh join, window 0 (InventoryMenu), plain stone (no components).
async fn scenario_pickup_into_cursor_syncs_cursor_packet(b: &Backend) {
    let a = fixture_hotbar(b, "Picker", &[(0, "stone", 5)]).await;
    let mark = a.mark();
    click_window0(&a, 36, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(2).await;

    let ev = a.events_since(mark);
    let cursors = cursor_items(&ev);
    assert_eq!(
        cursors.len(),
        1,
        "expected exactly one cursor packet after pickup:\n{}",
        fmt_events(&ev)
    );
    let (tick, stack) = &cursors[0];
    assert_stack(stack, "stone", 5, "pickup cursor packet");
    let slots = slot_sync(&ev, 36);
    assert_eq!(
        slots.len(),
        1,
        "expected exactly one slot update for slot 36:\n{}",
        fmt_events(&ev)
    );
    assert!(slots[0].1.is_empty(), "slot 36 must be emptied");
    assert_eq!(
        slots[0].0, *tick,
        "cursor packet and slot packet belong to the same broadcastChanges batch"
    );
    {
        let model = a.st();
        assert_eq!((model.cursor.name(), model.cursor.count), ("stone", 5));
        assert!(model.inventory[36].is_empty());
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractContainerMenu.doClick:526-532`: occupied slot + non-empty
/// cursor, `slot.mayPlace(carried)` (`:526`, default true, `Slot.java:44-46`),
/// items differ (not the same-item merge at `:527-529`),
/// `carried.getCount() <= slot.getMaxStackSize(carried)` (`:530`) → swap:
/// `setCarried(clicked)` (`:531`) and `slot.setByPlayer(carried)` (`:532`). The
/// second click's empty `carriedItem` prediction vs the dirt now on the cursor
/// forces a second `ClientboundSetCursorItemPacket`
/// (`synchronizeCarriedToRemote`, `HashedStack.EMPTY.matches` = `isEmpty`,
/// `HashedStack.java:14-22`).
/// PATH: two PICKUP clicks (36 then 37) on window 0.
/// EXPECT: cursor packets exactly [(stone x5), (dirt x1)] in order; slot 37
/// synced to stone x5; mirror cursor = dirt x1.
/// WHY: first click takes stone x5; second click swaps dirt x1 (fits 64 max)
/// for stone x5.
/// DETECTS: missing second cursor packet, swap implemented as merge/drop,
/// wrong ordering, cursor count drift.
/// LIMITS: plain stone/dirt; hotbar slots 36/37.
async fn scenario_swap_click_sends_cursor_packet_with_swapped_item(b: &Backend) {
    let a = fixture_hotbar(b, "Swapper", &[(0, "stone", 5), (1, "dirt", 1)]).await;
    let start = a.mark();
    click_window0(&a, 36, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(1).await;
    let mark = a.mark();
    click_window0(&a, 37, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(2).await;

    let all = cursor_items(&a.events_since(start));
    assert_eq!(all.len(), 2, "expected two cursor packets total");
    assert_stack(&all[0].1, "stone", 5, "first cursor packet");
    assert_stack(&all[1].1, "dirt", 1, "second cursor packet (swap result)");
    assert!(
        all[1].0 >= all[0].0,
        "swap cursor packet must not precede pickup"
    );

    let ev = a.events_since(mark);
    let slots = slot_sync(&ev, 37);
    assert_eq!(
        slots.len(),
        1,
        "slot 37 must be synced once after the swap:\n{}",
        fmt_events(&ev)
    );
    assert_stack(&slots[0].1, "stone", 5, "swapped stack in slot 37");
    {
        let model = a.st();
        assert_eq!((model.cursor.name(), model.cursor.count), ("dirt", 1));
        assert!(model.inventory[36].is_empty());
        assert_stack(&model.inventory[37], "stone", 5, "mirror slot 37");
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractContainerMenu.doClick:527-529`: same-item-same-components
/// merge (`:527`) — `pass = carried.getCount()` (PRIMARY, `:528`) and `setCarried(slot
/// .safeInsert(carried, pass))` (`:529`); `Slot.safeInsert` (`Slot.java:137-157`)
/// transfers `min(inputAmount, inputCount, maxStack - slotCount)`. Because the
/// post-click cursor is EMPTY and the client's `carriedItem` prediction is
/// also empty, `remoteCarried.matches` holds and `synchronizeCarriedToRemote`
/// (`:331-341`) sends NO cursor packet — the merge is observed only through
/// the slot diff.
/// PATH: PICKUP click 36 (stone x5 onto cursor), then PICKUP click 37 (stone x3).
/// EXPECT: exactly ONE `Cb::CursorItem` in the whole scenario (stone x5 from
/// the first click); slot 37 synced to stone x8 (3 + min(5, 5, 64-3)).
/// WHY: transferable = 5 → slot x8, cursor shrinks to empty; empty == predicted
/// empty → diff gate suppresses the correction packet.
/// DETECTS: unconditional cursor packets (ignoring the prediction diff), wrong
/// merge math, stack overflow past max size 64.
/// LIMITS: plain stone only; hotbar slots 36/37.
async fn scenario_merge_same_item_leaves_cursor_empty_without_correction_packet(b: &Backend) {
    let a = fixture_hotbar(b, "Merger", &[(0, "stone", 5), (1, "stone", 3)]).await;
    let start = a.mark();
    click_window0(&a, 36, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(1).await;
    let mark = a.mark();
    click_window0(&a, 37, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(2).await;

    let all = cursor_items(&a.events_since(start));
    assert_eq!(
        all.len(),
        1,
        "merge with a correct empty prediction must not send a cursor packet:\n{}",
        fmt_events(&a.events_since(mark))
    );
    assert_stack(&all[0].1, "stone", 5, "pickup cursor packet");
    let slots = slot_sync(&a.events_since(mark), 37);
    assert_eq!(
        slots.len(),
        1,
        "slot 37 must be synced once after the merge:\n{}",
        fmt_events(&a.events_since(mark))
    );
    assert_stack(&slots[0].1, "stone", 8, "merged stack 3 + 5 in slot 37");
    {
        let model = a.st();
        assert!(model.inventory[36].is_empty());
        assert_stack(&model.inventory[37], "stone", 8, "mirror slot 37");
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractContainerMenu.doClick:479-487`: slot `-999` (valid per
/// `isValidSlotIndex:139-141`) with a non-empty cursor and PRIMARY (`:481`) →
/// `player.drop(getCarried(), true, PREDICTED)` (`:482`) spawns an item entity and
/// `setCarried(ItemStack.EMPTY)` (`:483`). The empty prediction matches the now-empty
/// cursor, so `synchronizeCarriedToRemote` sends no cursor packet; the drop is
/// proven by the `ClientboundAddEntityPacket` for the item entity.
/// PATH: PICKUP click 36, then PICKUP click slot -999 button 0.
/// EXPECT: exactly one `Cb::CursorItem` (stone x5, from the pickup) and one
/// `Cb::AddEntity` of kind `item` after the outside click.
/// WHY: whole cursor (x5) is dropped; cursor cleared to empty which equals the
/// predicted empty state.
/// DETECTS: outside-click dropping nothing (item loss), dropping only part,
/// spurious cursor packets, missing item entity.
/// LIMITS: player near spawn; single item entity expected.
async fn scenario_outside_click_primary_drops_entire_cursor(b: &Backend) {
    let a = fixture_hotbar(b, "Dropper", &[(0, "stone", 5)]).await;
    let start = a.mark();
    click_window0(&a, 36, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(1).await;
    let mark = a.mark();
    click_window0(&a, -999, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(2).await;

    let ev = a.events_since(mark);
    assert!(
        cursor_items(&ev).is_empty(),
        "predicted-empty cursor must not trigger a cursor packet:\n{}",
        fmt_events(&ev)
    );
    let spawns = item_entities(&ev);
    assert_eq!(
        spawns.len(),
        1,
        "outside primary click must drop exactly one item entity:\n{}",
        fmt_events(&ev)
    );
    let all = cursor_items(&a.events_since(start));
    assert_eq!(all.len(), 1, "only the pickup cursor packet is expected");
    assert_stack(&all[0].1, "stone", 5, "pickup cursor packet");
    {
        let model = a.st();
        assert!(model.inventory[36].is_empty(), "slot emptied by the pickup");
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractContainerMenu.doClick:485` (SECONDARY else branch
/// `:484-486`): slot `-999` (button 1) → `player.drop(getCarried().split(1),
/// true, PREDICTED)` (`:485`) — one item leaves the cursor (`ItemStack.split(1)`),
/// leaving stone x4. The empty
/// prediction no longer matches, so `synchronizeCarriedToRemote`
/// (`:331-341`) sends `ClientboundSetCursorItemPacket` = stone x4
/// (`ClientboundSetCursorItemPacket.java:11` OPTIONAL codec: VarInt count).
/// PATH: PICKUP click 36, then PICKUP click slot -999 button 1.
/// EXPECT: cursor packets [(stone x5), (stone x4)] and one `item` AddEntity
/// (the single dropped stone); mirror cursor = stone x4.
/// WHY: split(1) removes exactly 1 from the cursor stack; 4 != 0 forces the
/// diff-based correction packet.
/// DETECTS: dropping the whole stack on secondary click, count drift, missing
/// correction packet, missing item entity.
/// LIMITS: player near spawn; single item entity expected.
async fn scenario_outside_click_secondary_drops_one_and_syncs_remaining_four(b: &Backend) {
    let a = fixture_hotbar(b, "Splitter", &[(0, "stone", 5)]).await;
    click_window0(&a, 36, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(1).await;
    let mark = a.mark();
    click_window0(&a, -999, 1, out::PICKUP, None);
    b.quiet().await;
    b.tick(2).await;

    let ev = a.events_since(mark);
    let cursors = cursor_items(&ev);
    assert_eq!(
        cursors.len(),
        1,
        "secondary outside click must send exactly one cursor packet:\n{}",
        fmt_events(&ev)
    );
    assert_stack(&cursors[0].1, "stone", 4, "remaining cursor after split(1)");
    let spawns = item_entities(&ev);
    assert_eq!(
        spawns.len(),
        1,
        "secondary outside click must drop exactly one stone:\n{}",
        fmt_events(&ev)
    );
    {
        let model = a.st();
        assert_eq!((model.cursor.name(), model.cursor.count), ("stone", 4));
    }
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerClick:2264-2273`
/// seeds `remoteCarried` from the packet's `carriedItem` (`:2272`;
/// `ServerboundContainerClickPacket.java` HASHED codec;
/// `HashedStack.ActualItem.matches` compares count/item/components,
/// `HashedStack.java:45-52`). A client that wrongly predicts the merge failed
/// (carried = stone x5) diverges from the server's post-merge EMPTY cursor, so
/// `synchronizeCarriedToRemote` (`AbstractContainerMenu.java:331-341`) sends
/// `ClientboundSetCursorItemPacket` with the OPTIONAL codec's empty encoding
/// (`ItemStack.java:143-168`: VarInt 0).
/// PATH: PICKUP click 36 (cursor stone x5), then PICKUP click 37 with
/// `carried = Predicted{stone, 5}` (wrong).
/// EXPECT: second cursor packet with an EMPTY stack; slot 37 synced to stone x8.
/// WHY: merge transfers all 5 (3 + min(5,5,64-3) = 8); predicted stone x5 !=
/// actual empty forces the correction.
/// DETECTS: server ignoring the client's predicted carriedItem, sending the
/// cursor packet unconditionally or never, wrong correction payload.
/// LIMITS: plain stone only.
async fn scenario_wrong_prediction_for_merge_triggers_empty_cursor_correction(b: &Backend) {
    let a = fixture_hotbar(b, "Predictor", &[(0, "stone", 5), (1, "stone", 3)]).await;
    click_window0(&a, 36, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(1).await;
    let mark = a.mark();
    click_window0(&a, 37, 0, out::PICKUP, Some(pred("stone", 5)));
    b.quiet().await;
    b.tick(2).await;

    let ev = a.events_since(mark);
    let cursors = cursor_items(&ev);
    assert_eq!(
        cursors.len(),
        1,
        "the divergent prediction must trigger exactly one correction packet:\n{}",
        fmt_events(&ev)
    );
    assert!(
        cursors[0].1.is_empty(),
        "correction payload must be the empty cursor stack, got {} x{}",
        cursors[0].1.name(),
        cursors[0].1.count
    );
    let slots = slot_sync(&ev, 37);
    assert_eq!(
        slots.len(),
        1,
        "slot 37 must be synced once after the merge:\n{}",
        fmt_events(&ev)
    );
    assert_stack(&slots[0].1, "stone", 8, "merged stack in slot 37");
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerClose:2241-2244` →
/// `ServerPlayer.doCloseContainer` → `AbstractContainerMenu.removed` →
/// `dropOrPlaceInInventory` → `Inventory.placeItemBackInInventory`
/// (`Inventory.java:304-336`, `Prediction.SERVER_ONLY`): it tries
/// `getSlotWithRemainingSpace` first (`:307`; method `:216-230`, whose
/// `hasRemainingSpaceForItem:83-85` requires `!isEmpty()`, so the otherwise
/// empty inventory yields -1), then falls back to `getFreeSlot()` (`:310`;
/// method `:87-95` scans raw index 0 upward → raw 0 = menu 36), and
/// `createInventoryUpdatePacket` sends `ClientboundSetPlayerInventoryPacket`.
/// Then `setCarried(EMPTY)`. The pickup broadcast had forced `remoteCarried` to
/// stone x5 (`synchronizeCarriedToRemote`, `AbstractContainerMenu.java:331-341`),
/// so the next `ServerPlayer.tick` → `broadcastChanges` (`ServerPlayer.java:673`)
/// diffs EMPTY vs stone x5 and sends `ClientboundSetCursorItemPacket` = the
/// empty stack, plus the slot diff for menu 36.
/// PATH: PICKUP click 36 (cursor stone x5), then sb container_close(0).
/// EXPECT: exactly one `Cb::CursorItem` after the close, payload EMPTY;
/// mirror slot 36 back to stone x5 within bounded ticks.
/// WHY: `removed()` clears carried before the next tick's broadcast, which
/// corrects the stale non-empty `remoteCarried`; live stock 26.3 confirmed
/// the t54 batch PlayerInventory(0) + ContainerSlot(36, x5) + CursorItem(empty).
/// NOTE: on SmolMC this scenario's red fires at the PRE-assert (`pickup must
/// have sent one cursor packet`, 0 vs 1), so the close→CursorItem(EMPTY)
/// behaviour is evidenced ONLY by the stock run (see module doc).
/// DETECTS: cursor items dropped/lost on close, stale non-empty cursor on the
/// client after close.
/// LIMITS: single player; inventory otherwise empty.
async fn scenario_closing_menu_returns_cursor_stack_to_inventory(b: &Backend) {
    let a = fixture_hotbar(b, "Closer", &[(0, "stone", 5)]).await;
    let start = a.mark();
    click_window0(&a, 36, 0, out::PICKUP, None);
    b.quiet().await;
    b.tick(1).await;
    let before = cursor_items(&a.events_since(start)).len();
    assert_eq!(before, 1, "pickup must have sent one cursor packet");

    let mark = a.mark();
    a.send(out::container_close(0));
    b.quiet().await;
    b.tick(2).await;

    let ev = a.events_since(mark);
    let cursors = cursor_items(&ev);
    assert_eq!(
        cursors.len(),
        1,
        "closing must send exactly one cursor packet (remoteCarried diff to EMPTY):\n{}",
        fmt_events(&ev)
    );
    assert!(
        cursors[0].1.is_empty(),
        "close cursor packet must carry the empty stack, got {} x{}",
        cursors[0].1.name(),
        cursors[0].1.count
    );
    b.until(&a, 6, "cursor stack returned to menu slot 36", |st| {
        st.inventory[36].name() == "stone" && st.inventory[36].count == 5
    })
    .await;
    {
        let model = a.st();
        assert!(model.cursor.is_empty(), "mirror cursor cleared by close");
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractContainerMenu.doClick:488-500` QUICK_MOVE branch calls
/// `InventoryMenu.quickMoveStack` (`InventoryMenu.java`), which moves the whole
/// stack directly (`moveItemStackTo(stack, 9, 36, false)` for menu slots
/// 36..44; `AbstractContainerMenu.moveItemStackTo:818-826` empty-slot branch
/// takes `split(min(count, maxStack))` = all 5 into menu slot 9) and never
/// calls `setCarried`. The cursor stays EMPTY and matches the EMPTY
/// prediction, so `synchronizeCarriedToRemote` sends nothing.
/// PATH: QUICK_MOVE click (button 0, input 1) on menu slot 36.
/// EXPECT: zero `Cb::CursorItem` events; slot 9 synced to stone x5 and slot 36
/// synced to empty; mirror updated accordingly.
/// WHY: shift-click never routes through the cursor in the source.
/// DETECTS: shift-click touching the cursor, item duplication/loss, wrong
/// destination range.
/// NOTE: on SmolMC the cursor-negative is trivially satisfied (no 0x62 exists),
/// so the red that fires is the missing quick-move SLOT sync (`slot 9 must
/// receive the moved stack`, 0 vs 1 — SmolMC resends full `menu_contents`
/// instead of a diff SetSlot); the cursor-negative only has teeth on stock.
/// LIMITS: empty main-inventory target range 9..36.
async fn scenario_quick_move_shift_click_never_touches_cursor(b: &Backend) {
    let a = fixture_hotbar(b, "Shifter", &[(0, "stone", 5)]).await;
    let mark = a.mark();
    click_window0(&a, 36, 0, out::QUICK_MOVE, None);
    b.quiet().await;
    b.tick(2).await;

    let ev = a.events_since(mark);
    assert!(
        cursor_items(&ev).is_empty(),
        "shift-click must not touch the cursor:\n{}",
        fmt_events(&ev)
    );
    let dest = slot_sync(&ev, 9);
    assert_eq!(
        dest.len(),
        1,
        "slot 9 must receive the moved stack:\n{}",
        fmt_events(&ev)
    );
    assert_stack(&dest[0].1, "stone", 5, "stack moved to menu slot 9");
    let src = slot_sync(&ev, 36);
    assert_eq!(src.len(), 1, "source slot must be synced once");
    assert!(src[0].1.is_empty(), "source slot emptied");
    {
        let model = a.st();
        assert_stack(&model.inventory[9], "stone", 5, "mirror slot 9");
        assert!(model.inventory[36].is_empty());
    }
    a.assert_healthy();
}

cursor_scenario!(
    pickup_into_cursor_syncs_cursor_packet,
    scenario_pickup_into_cursor_syncs_cursor_packet
);
cursor_scenario!(
    swap_click_sends_cursor_packet_with_swapped_item,
    scenario_swap_click_sends_cursor_packet_with_swapped_item
);
cursor_scenario!(
    merge_same_item_leaves_cursor_empty_without_correction_packet,
    scenario_merge_same_item_leaves_cursor_empty_without_correction_packet
);
cursor_scenario!(
    outside_click_primary_drops_entire_cursor,
    scenario_outside_click_primary_drops_entire_cursor
);
cursor_scenario!(
    outside_click_secondary_drops_one_and_syncs_remaining_four,
    scenario_outside_click_secondary_drops_one_and_syncs_remaining_four
);
cursor_scenario!(
    wrong_prediction_for_merge_triggers_empty_cursor_correction,
    scenario_wrong_prediction_for_merge_triggers_empty_cursor_correction
);
cursor_scenario!(
    closing_menu_returns_cursor_stack_to_inventory,
    scenario_closing_menu_returns_cursor_stack_to_inventory
);
cursor_scenario!(
    quick_move_shift_click_never_touches_cursor,
    scenario_quick_move_shift_click_never_touches_cursor
);
