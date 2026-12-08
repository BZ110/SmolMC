//! 2x2 crafting grid (slots 1-4), result slot 0, and closing the inventory.
//!
//! VANILLA:
//! - `world/inventory/CraftingMenu.java` `slotChangedCraftingGrid`: result =
//!   first matching CRAFTING recipe; `resultSlots.setItem(0, result)`.
//!   Recipes: `data/minecraft/recipe/oak_planks.json` (shapeless,
//!   #oak_logs → 4 oak_planks), `stone_button.json` (shapeless, stone → 1
//!   stone_button), `stick.json` (2 planks vertical → 4 sticks),
//!   `crafting_table.json` (2x2 planks → crafting_table).
//! - `world/inventory/ResultSlot.java`: `mayPlace` false; `remove` delegates
//!   to `ResultContainer.removeItem`, which takes the whole stack regardless
//!   of count; `onTake` removes one item from every non-empty grid slot.
//!   `Slot.tryRemove`: `allowModification` is false for the result slot
//!   (`mayPlace` false), so when `maxAmount < count` nothing is taken.
//! - `InventoryMenu.quickMoveStack(0)`: `moveItemStackTo(9, 45, backwards)`;
//!   `doClick` repeats while the result still holds the same item.
//! - Closing: `ServerGamePacketListenerImpl.handleContainerClose` →
//!   `ServerPlayer.doCloseContainer` → `InventoryMenu.removed`:
//!   `AbstractContainerMenu.removed` returns the cursor via
//!   `placeItemBackInInventory`, then the grid is cleared with
//!   `clearContainer` → `dropOrPlaceInInventory` → `placeItemBackInInventory`
//!   (connected player) which uses `getSlotWithRemainingSpace` (selected,
//!   offhand 40, then 0..35) else `getFreeSlot` (0..35; Inventory 0 = menu
//!   36), and drops only what does not fit.
use super::*;

macro_rules! case {
    ($(#[$m:meta])* $name:ident: init [$($i:expr),* $(,)?], clicks [$($c:expr),* $(,)?] => [$($e:expr),* $(,)?], cursor $cur:expr) => {
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            run_clicks(&[$($i),*], &[$($c),*], &[$($e),*], $cur, stringify!($name)).await;
        }
    };
}
const L: i8 = 0;
const R: i8 = 1;

case!(
    /// VANILLA: one oak_log in the grid → result slot 0 shows 4 oak_planks.
    /// EXPECT: 0 = 4 planks, 1 = log.
    /// DETECTS: 2x2 crafting not evaluated in the inventory menu.
    craft_log_in_grid_shows_four_planks: init [(36, "oak_log", 1)], clicks [(36, L, PICKUP), (1, L, PICKUP)] => [(0, "oak_planks", 4), (1, "oak_log", 1)], cursor None);
case!(
    /// VANILLA: shapeless recipe matches in any grid slot (slot 4).
    /// EXPECT: 0 = 4 planks.
    /// DETECTS: position-dependent shapeless matching.
    craft_log_in_last_grid_slot_shows_planks: init [(36, "oak_log", 1)], clicks [(36, L, PICKUP), (4, L, PICKUP)] => [(0, "oak_planks", 4), (4, "oak_log", 1)], cursor None);
case!(
    /// VANILLA: one stone → stone_button (`stone_button.json`).
    /// EXPECT: 0 = 1 stone_button.
    /// DETECTS: missing single-ingredient recipes.
    craft_stone_in_grid_shows_stone_button: init [(36, "stone", 1)], clicks [(36, L, PICKUP), (2, L, PICKUP)] => [(0, "stone_button", 1), (2, "stone", 1)], cursor None);
case!(
    /// VANILLA: 4 planks in the 2x2 grid → crafting_table.
    /// EXPECT: result crafting_table x1.
    /// DETECTS: shaped 2x2 recipes missing.
    craft_four_planks_show_crafting_table: init [(36, "oak_planks", 4)], clicks [(36, L, PICKUP), (1, R, PICKUP), (2, R, PICKUP), (3, R, PICKUP), (4, R, PICKUP)] => [(0, "crafting_table", 1), (1, "oak_planks", 1), (2, "oak_planks", 1), (3, "oak_planks", 1), (4, "oak_planks", 1)], cursor None);
case!(
    /// VANILLA: two planks stacked vertically (grid 1 over 3) → 4 sticks.
    /// EXPECT: result 4 sticks.
    /// DETECTS: shaped vertical recipes in the 2x2 grid.
    craft_two_planks_vertical_show_sticks: init [(36, "oak_planks", 2)], clicks [(36, L, PICKUP), (1, R, PICKUP), (3, R, PICKUP)] => [(0, "stick", 4), (1, "oak_planks", 1), (3, "oak_planks", 1)], cursor None);
case!(
    /// VANILLA: removing the ingredient clears the result.
    /// EXPECT: log back on the cursor, result empty.
    /// DETECTS: stale result after the grid changes.
    craft_removing_ingredient_clears_result: init [(36, "oak_log", 1)], clicks [(36, L, PICKUP), (1, L, PICKUP), (1, L, PICKUP)] => [], cursor Some(("oak_log", 1)));
case!(
    /// VANILLA: PICKUP on the result with an empty cursor takes 4 planks;
    /// `onTake` consumes the log; the grid is empty so no new result.
    /// EXPECT: cursor 4 planks, everything else empty.
    /// DETECTS: ingredients not consumed (duplication), output not given.
    craft_take_result_consumes_ingredient: init [(36, "oak_log", 1)], clicks [(36, L, PICKUP), (1, L, PICKUP), (0, L, PICKUP)] => [], cursor Some(("oak_planks", 4)));
case!(
    /// VANILLA: with 2 logs, taking the result leaves 1 log and the result is
    /// recomputed (4 planks again).
    /// EXPECT: cursor 4, grid 1 log, result 4.
    /// DETECTS: whole grid stack consumed per craft.
    craft_take_result_consumes_one_per_craft: init [(36, "oak_log", 2)], clicks [(36, L, PICKUP), (1, L, PICKUP), (0, L, PICKUP)] => [(0, "oak_planks", 4), (1, "oak_log", 1)], cursor Some(("oak_planks", 4)));
case!(
    /// VANILLA: second take with planks on the cursor: same item, `mayPlace`
    /// false → `tryRemove(4, 64 - 4)` and `carried.grow`.
    /// EXPECT: cursor 8 planks, grid empty, result empty.
    /// DETECTS: repeated crafting onto the cursor refused.
    craft_take_result_twice_stacks_on_cursor: init [(36, "oak_log", 2)], clicks [(36, L, PICKUP), (1, L, PICKUP), (0, L, PICKUP), (0, L, PICKUP)] => [], cursor Some(("oak_planks", 8)));
case!(
    /// VANILLA: SECONDARY on the result requests `(4 + 1) / 2 = 2`, but
    /// `ResultContainer.removeItem` ignores the count and returns all 4.
    /// EXPECT: cursor 4 planks, log consumed.
    /// DETECTS: half-crafts that leave 2 planks in the output.
    craft_right_click_result_takes_whole_output: init [(36, "oak_log", 1)], clicks [(36, L, PICKUP), (1, L, PICKUP), (0, R, PICKUP)] => [], cursor Some(("oak_planks", 4)));
case!(
    /// VANILLA: cursor with 62 planks: room 2 < 4 → `tryRemove` refuses
    /// (`!allowModification && maxAmount < count`).
    /// EXPECT: nothing changes; log stays, result 4, cursor 62.
    /// DETECTS: partial takes from the result, lost overflow.
    craft_take_result_refused_when_cursor_lacks_room: init [(36, "oak_log", 1), (9, "oak_planks", 62)], clicks [(36, L, PICKUP), (1, L, PICKUP), (9, L, PICKUP), (0, L, PICKUP)] => [(0, "oak_planks", 4), (1, "oak_log", 1)], cursor Some(("oak_planks", 62)));
case!(
    /// VANILLA: cursor with 60 planks: room 4 == count → taken.
    /// EXPECT: cursor 64, grid empty.
    /// DETECTS: boundary off-by-one in the room check.
    craft_take_result_accepted_when_room_exactly_fits: init [(36, "oak_log", 1), (9, "oak_planks", 60)], clicks [(36, L, PICKUP), (1, L, PICKUP), (9, L, PICKUP), (0, L, PICKUP)] => [], cursor Some(("oak_planks", 64)));
case!(
    /// VANILLA: different item on the cursor: `mayPlace` false and not the
    /// same item → nothing.
    /// EXPECT: unchanged; cursor dirt.
    /// DETECTS: swapping into the output, crafting onto unrelated cursor.
    craft_take_result_with_different_cursor_does_nothing: init [(36, "oak_log", 1), (9, "dirt", 3)], clicks [(36, L, PICKUP), (1, L, PICKUP), (9, L, PICKUP), (0, L, PICKUP)] => [(0, "oak_planks", 4), (1, "oak_log", 1)], cursor Some(("dirt", 3)));
case!(
    /// VANILLA: shift-click result with 3 logs: crafts 3 times, each time
    /// `moveItemStackTo(9, 45, backwards)` → first into empty slot 44, then
    /// merged there.
    /// EXPECT: 44 = 12 planks, grid and result empty.
    /// DETECTS: single craft per shift-click, forward placement.
    craft_quick_move_result_crafts_all_into_slot_44: init [(36, "oak_log", 3)], clicks [(36, L, PICKUP), (1, L, PICKUP), (0, L, QUICK_MOVE)] => [(44, "oak_planks", 12)], cursor None);
case!(
    /// VANILLA: backwards merge pass first: existing planks at 36 receive the
    /// crafted planks before any empty slot (slot 44) is used.
    /// EXPECT: 36 = 14 planks.
    /// DETECTS: forward merge order or empty-first placement.
    craft_quick_move_result_merges_into_existing_planks: init [(36, "oak_planks", 10), (9, "oak_log", 1)], clicks [(9, L, PICKUP), (1, L, PICKUP), (0, L, QUICK_MOVE)] => [(36, "oak_planks", 14)], cursor None);
case!(
    /// VANILLA: 17 logs → 68 planks: 16 crafts fill 44 to 64, the 17th goes
    /// into the next empty slot searching backwards, 43.
    /// EXPECT: 44 = 64, 43 = 4.
    /// DETECTS: overfilling, wrong spill slot.
    craft_quick_move_result_spills_backwards: init [(36, "oak_log", 17)], clicks [(36, L, PICKUP), (1, L, PICKUP), (0, L, QUICK_MOVE)] => [(43, "oak_planks", 4), (44, "oak_planks", 64)], cursor None);
case!(
    /// VANILLA: SWAP button 0 on the result with an empty hotbar 0: source
    /// empty → `inventory.setItem(0, result)`, `onTake` consumes the log.
    /// EXPECT: 36 = 4 planks, grid empty.
    /// DETECTS: number-key crafting missing or not consuming.
    craft_swap_result_into_empty_hotbar: init [(9, "oak_log", 1)], clicks [(9, L, PICKUP), (1, L, PICKUP), (0, 0, SWAP)] => [(36, "oak_planks", 4)], cursor None);
case!(
    /// VANILLA: SWAP with an occupied hotbar 0: `mayPlace(source)` false on
    /// the result → nothing.
    /// EXPECT: unchanged.
    /// DETECTS: items swapped into the output.
    craft_swap_result_with_occupied_hotbar_does_nothing: init [(36, "dirt", 1), (9, "oak_log", 1)], clicks [(9, L, PICKUP), (1, L, PICKUP), (0, 0, SWAP)] => [(0, "oak_planks", 4), (1, "oak_log", 1), (36, "dirt", 1)], cursor None);
case!(
    /// VANILLA: DOUBLE crafting via SWAP: the result is recomputed after the
    /// first craft; a second SWAP to hotbar 1 crafts again.
    /// EXPECT: 36 = 4, 37 = 4, grid empty.
    /// DETECTS: result not refreshed after SWAP crafting.
    craft_swap_result_twice: init [(9, "oak_log", 2)], clicks [(9, L, PICKUP), (1, L, PICKUP), (0, 0, SWAP), (0, 1, SWAP)] => [(36, "oak_planks", 4), (37, "oak_planks", 4)], cursor None);

/// VANILLA: THROW button 0 on the result: `safeTake(1, ...)` →
/// `ResultContainer.removeItem` returns the whole 4 → one entity of 4
/// planks; the log is consumed.
/// EXPECT: one dropped entity with 4 oak_planks; grid empty.
/// DETECTS: Q on the output dropping 1 plank, or not consuming.
#[tokio::test(start_paused = true)]
async fn craft_throw_result_drops_whole_output() {
    let (s, a) = setup(&[(36, "oak_log", 1)]).await;
    click(&s, &a, 36, L, PICKUP).await;
    click(&s, &a, 1, L, PICKUP).await;
    let m = a.mark();
    click(&s, &a, 0, 0, THROW).await;
    s.tick(2).await;
    assert_inv(&a, &[], None, "after THROW on result");
    let ents = item_entities(&a);
    let got: Vec<(String, i32)> = ents.iter().map(|e| (e.1.clone(), e.2)).collect();
    assert_eq!(
        got,
        vec![("oak_planks".to_string(), 4)],
        "dropped entities; events:\n{}",
        brief(&a.events_since(m))
    );
    a.assert_healthy();
}

/// VANILLA: THROW button 1 on the result with 3 logs repeats while the
/// result slot holds the same item: three drops of 4 planks.
/// EXPECT: three item spawns each carrying 4 planks; grid empty.
/// DETECTS: Ctrl+Q crafting once.
#[tokio::test(start_paused = true)]
async fn craft_throw_all_result_crafts_repeatedly() {
    let (s, a) = setup(&[(36, "oak_log", 3)]).await;
    click(&s, &a, 36, L, PICKUP).await;
    click(&s, &a, 1, L, PICKUP).await;
    let m = a.mark();
    click(&s, &a, 0, 1, THROW).await;
    s.tick(1).await;
    assert_inv(&a, &[], None, "after Ctrl+THROW on result");
    let ev = a.events_since(m);
    let spawns: Vec<i32> = item_spawns(&ev).iter().map(|s| s.1).collect();
    let counts: Vec<i32> = spawns
        .iter()
        .map(|id| {
            ev.iter()
                .find_map(|e| match &e.pkt {
                    Cb::EntityData { id: i, values } if i == id => {
                        values.iter().find_map(|(k, v)| match v {
                            MetaValue::Stack(s)
                                if *k == ITEM_DATA_INDEX && s.name() == "oak_planks" =>
                            {
                                Some(s.count)
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .unwrap_or(0)
        })
        .collect();
    assert_eq!(
        counts,
        vec![4, 4, 4],
        "three dropped crafts of 4 planks; events:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}

// ---- closing the inventory --------------------------------------------------

async fn close_case(
    init: &[Slot3],
    clicks: &[(i16, i8, i32)],
    expected: &[Slot3],
    dropped: &[(&str, i32)],
    ctx: &str,
) {
    let (s, a) = setup(init).await;
    for &(slot, button, input) in clicks {
        click(&s, &a, slot, button, input).await;
    }
    let m = a.mark();
    a.send(out::container_close(0));
    s.tick(3).await;
    // Force a fresh view of the whole menu (bogus prediction on a no-op click).
    click(&s, &a, -1, 0, PICKUP).await;
    assert_inv(&a, expected, None, ctx);
    let ev = a.events_since(m);
    let spawned: Vec<(String, i32)> = item_spawns(&ev)
        .iter()
        .map(|sp| {
            ev.iter()
                .find_map(|e| match &e.pkt {
                    Cb::EntityData { id, values } if *id == sp.1 => {
                        values.iter().find_map(|(k, v)| match v {
                            MetaValue::Stack(s) if *k == ITEM_DATA_INDEX => {
                                Some((s.name().to_string(), s.count))
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .unwrap_or(("<no DATA_ITEM>".into(), 0))
        })
        .collect();
    let want: Vec<(String, i32)> = dropped.iter().map(|(n, c)| (n.to_string(), *c)).collect();
    assert_eq!(
        spawned,
        want,
        "{ctx}: items dropped on close; events:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `InventoryMenu.removed` → `clearContainer(craftSlots)` →
/// `placeItemBackInInventory`: an empty inventory receives the grid item in
/// the first free Inventory slot (index 0 = menu 36). Nothing is dropped.
/// EXPECT: dirt back in 36, grid empty, no item entity.
/// DETECTS: grid items lost or dropped on close.
#[tokio::test(start_paused = true)]
async fn close_returns_grid_item_to_first_hotbar_slot() {
    close_case(
        &[(20, "dirt", 5)],
        &[(20, L, PICKUP), (1, L, PICKUP)],
        &[(36, "dirt", 5)],
        &[],
        "close with dirt in grid",
    )
    .await;
}
/// VANILLA: `getSlotWithRemainingSpace` prefers the selected slot (0 = menu
/// 36) holding the same item: grid dirt merges into it.
/// EXPECT: 36 = 15 dirt.
/// DETECTS: returning into a new slot instead of merging.
#[tokio::test(start_paused = true)]
async fn close_merges_grid_item_into_selected_stack() {
    close_case(
        &[(36, "dirt", 10), (20, "dirt", 5)],
        &[(20, L, PICKUP), (1, L, PICKUP)],
        &[(36, "dirt", 15)],
        &[],
        "close merges into selected",
    )
    .await;
}
/// VANILLA: after selected and offhand, the first partial same stack in
/// Inventory order 0..35 is used: main slot 9 (Inventory 9) before an empty
/// hotbar slot.
/// EXPECT: grid dirt merges into slot 9 (6 + 5 = 11).
/// DETECTS: free-slot-first placement.
#[tokio::test(start_paused = true)]
async fn close_merges_grid_item_into_existing_main_stack() {
    close_case(
        &[(9, "dirt", 6), (20, "dirt", 5)],
        &[(20, L, PICKUP), (1, L, PICKUP)],
        &[(9, "dirt", 11)],
        &[],
        "close merges into main stack",
    )
    .await;
}
/// VANILLA: `AbstractContainerMenu.removed` returns the cursor with
/// `placeItemBackInInventory` (the player is connected), not `drop`.
/// EXPECT: cursor stone back in 36 (first free), nothing dropped.
/// DETECTS: cursor dropped on close (vanilla only drops when the player
/// is removed/disconnected or the inventory is full).
#[tokio::test(start_paused = true)]
async fn close_returns_cursor_to_inventory() {
    close_case(
        &[(20, "stone", 10)],
        &[(20, L, PICKUP)],
        &[(36, "stone", 10)],
        &[],
        "close with cursor",
    )
    .await;
}
/// VANILLA: both cursor and grid items are returned: cursor first
/// (`super.removed`), then the grid slots in order.
/// EXPECT: cursor stone → 36, grid dirt → 37.
/// DETECTS: one of them lost.
#[tokio::test(start_paused = true)]
async fn close_returns_cursor_and_grid_items() {
    close_case(
        &[(20, "stone", 10), (21, "dirt", 3)],
        &[(21, L, PICKUP), (2, L, PICKUP), (20, L, PICKUP)],
        &[(36, "stone", 10), (37, "dirt", 3)],
        &[],
        "close with cursor and grid",
    )
    .await;
}
/// VANILLA: with no free Inventory slot (0..35 all full of dirt) the cursor
/// stack is dropped (`placeItemBackInInventory` → `player.drop`) even though
/// the offhand slot is empty (`getFreeSlot` only scans 0..35).
/// EXPECT: one item entity with 10 stone; offhand stays empty.
/// DETECTS: items vanishing, stuffing the offhand.
#[tokio::test(start_paused = true)]
async fn close_with_full_inventory_drops_cursor() {
    let full: Vec<Slot3> = (9..45)
        .map(|i| (i, "dirt", 64))
        .chain(std::iter::once((45, "stone", 10)))
        .collect();
    let after: Vec<Slot3> = (9..45).map(|i| (i, "dirt", 64)).collect();
    close_case(
        &full,
        &[(45, L, PICKUP)],
        &after,
        &[("stone", 10)],
        "close with full inventory",
    )
    .await;
}
/// VANILLA: closing with a log in the grid: the result (planks) is cleared
/// (`resultSlots.clearContent()`), only the log returns.
/// EXPECT: 36 = 1 oak_log, no planks anywhere.
/// DETECTS: free crafts from the result on close.
#[tokio::test(start_paused = true)]
async fn close_discards_result_and_returns_ingredient() {
    close_case(
        &[(20, "oak_log", 1)],
        &[(20, L, PICKUP), (3, L, PICKUP)],
        &[(36, "oak_log", 1)],
        &[],
        "close with log in grid",
    )
    .await;
}

/// VANILLA: `placeItemBackInInventory(..., shouldSendSetSlotPacket=true)`
/// sends `ClientboundSetPlayerInventoryPacket(slot, item)` for each slot it
/// fills (`Inventory.createInventoryUpdatePacket`).
/// EXPECT: after closing with dirt in the grid, a SetPlayerInventory for
/// Inventory slot 0 carrying 5 dirt.
/// DETECTS: missing per-slot update packets on return.
#[tokio::test(start_paused = true)]
async fn close_sends_set_player_inventory_for_returned_item() {
    let (s, a) = setup(&[(20, "dirt", 5)]).await;
    click(&s, &a, 20, L, PICKUP).await;
    click(&s, &a, 1, L, PICKUP).await;
    let m = a.mark();
    a.send(out::container_close(0));
    s.tick(3).await;
    let ev = a.events_since(m);
    let hits: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::PlayerInventory { slot, item } => {
                Some((*slot, item.name().to_string(), item.count))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        hits,
        vec![(0, "dirt".to_string(), 5)],
        "SetPlayerInventory packets after close; events:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}
