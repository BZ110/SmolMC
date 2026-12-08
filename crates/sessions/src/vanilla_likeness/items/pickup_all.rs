//! `ContainerInput.PICKUP_ALL` (double-click collect).
//!
//! VANILLA: `world/inventory/AbstractContainerMenu.java` `doClick` PICKUP_ALL
//! branch: requires a non-empty cursor and a clicked slot that is empty or
//! `!mayPickup`. Iterates slots from 0 upwards (button 0) or from the last
//! slot downwards (otherwise), in two passes; pass 0 skips full stacks
//! (`count == maxStackSize`), pass 1 takes from them too. A slot is used if
//! `canItemQuickReplace(target, carried, true)` (same item+components),
//! `mayPickup`, and `canTakeItemForPickAll` (InventoryMenu: not the result
//! container). Stops when the cursor reaches its max stack size.
//! A vanilla client sends PICKUP then PICKUP_ALL on the same (now empty)
//! slot; the tests do the same.
//! PATH: handleContainerClick → doClick (PICKUP_ALL branch).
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

case!(
    /// VANILLA: button 0, ascending: slot 9 (20) taken fully → 30; slot 10
    /// is full (skipped in pass 0); slot 36 gives 34 → cursor 64, stop.
    /// EXPECT: 9 empty, 10 = 64, 36 = 6, cursor 64.
    /// DETECTS: wrong order, taking full stacks first, overfilling.
    pickup_all_ascending_order_skips_full_stack: init [(30, "stone", 10), (9, "stone", 20), (10, "stone", 64), (36, "stone", 40)], clicks [(30, 0, PICKUP), (30, 0, PICKUP_ALL)] => [(10, "stone", 64), (36, "stone", 6)], cursor Some(("stone", 64)));
case!(
    /// VANILLA: button 1 iterates from the last slot downwards: 36 (40) → 50,
    /// 10 full skipped, 9 gives 14 → 64.
    /// EXPECT: 9 = 6, 10 = 64, 36 empty, cursor 64.
    /// DETECTS: ignoring the reverse direction.
    pickup_all_button_1_descending_order: init [(30, "stone", 10), (9, "stone", 20), (10, "stone", 64), (36, "stone", 40)], clicks [(30, 0, PICKUP), (30, 1, PICKUP_ALL)] => [(9, "stone", 6), (10, "stone", 64)], cursor Some(("stone", 64)));
case!(
    /// VANILLA: pass 1 takes from full stacks when partials did not suffice:
    /// pass 0 takes 5 from slot 11 → 15; pass 1 takes 49 from slot 10.
    /// EXPECT: 10 = 15, 11 empty, cursor 64.
    /// DETECTS: single-pass implementations.
    pickup_all_second_pass_takes_from_full_stack: init [(30, "stone", 10), (10, "stone", 64), (11, "stone", 5)], clicks [(30, 0, PICKUP), (30, 0, PICKUP_ALL)] => [(10, "stone", 15)], cursor Some(("stone", 64)));
case!(
    /// VANILLA: only same item+components is collected.
    /// EXPECT: dirt untouched, stone collected: cursor 15.
    /// DETECTS: collecting different items.
    pickup_all_ignores_different_items: init [(30, "stone", 10), (9, "dirt", 20), (36, "stone", 5)], clicks [(30, 0, PICKUP), (30, 0, PICKUP_ALL)] => [(9, "dirt", 20)], cursor Some(("stone", 15)));
case!(
    /// VANILLA: stops at the item max (16 for pearls).
    /// EXPECT: 4 + 10 + 2 → cursor 16, slot 36 left with 8.
    /// DETECTS: global 64 cap for max-16 items.
    pickup_all_pearls_stop_at_16: init [(30, "ender_pearl", 4), (9, "ender_pearl", 10), (36, "ender_pearl", 10)], clicks [(30, 0, PICKUP), (30, 0, PICKUP_ALL)] => [(36, "ender_pearl", 8)], cursor Some(("ender_pearl", 16)));
case!(
    /// VANILLA: the clicked slot must be empty (or not pickable): a double
    /// click whose second packet targets an occupied slot does nothing.
    /// EXPECT: unchanged after the PICKUP_ALL on slot 9.
    /// DETECTS: collect running regardless of the clicked slot.
    pickup_all_on_occupied_slot_does_nothing: init [(30, "stone", 10), (9, "stone", 20), (36, "stone", 5)], clicks [(30, 0, PICKUP), (9, 0, PICKUP_ALL)] => [(9, "stone", 20), (36, "stone", 5)], cursor Some(("stone", 10)));
case!(
    /// VANILLA: an empty cursor → nothing.
    /// EXPECT: unchanged.
    /// DETECTS: collecting into an empty cursor.
    pickup_all_with_empty_cursor_does_nothing: init [(9, "stone", 20), (36, "stone", 5)], clicks [(30, 0, PICKUP_ALL)] => [(9, "stone", 20), (36, "stone", 5)], cursor None);
case!(
    /// VANILLA: grid (1-4), armor and offhand slots take part; ascending
    /// order starts at slot 1. Dirt: no recipe.
    /// EXPECT: grid 1 (5) and offhand (5) collected with the cursor 10 → 20.
    /// DETECTS: collect limited to main/hotbar.
    pickup_all_collects_from_grid_and_offhand: init [(30, "dirt", 10), (36, "dirt", 5), (45, "dirt", 5)], clicks [(36, 0, PICKUP), (1, 0, PICKUP), (30, 0, PICKUP), (30, 0, PICKUP_ALL)] => [], cursor Some(("dirt", 20)));
case!(
    /// VANILLA: `InventoryMenu.canTakeItemForPickAll` excludes the result
    /// container. A log in the grid shows 4 oak_planks in slot 0
    /// (`recipe/oak_planks.json`); collecting planks takes slot 9's 3 but not
    /// the output.
    /// EXPECT: result keeps 4 planks, grid keeps the log, cursor 2 + 3 = 5.
    /// DETECTS: crafting by double-click (free items without consuming).
    pickup_all_does_not_take_from_result_slot: init [(36, "oak_log", 1), (30, "oak_planks", 2), (9, "oak_planks", 3)], clicks [(36, 0, PICKUP), (1, 0, PICKUP), (30, 0, PICKUP), (30, 0, PICKUP_ALL)] => [(0, "oak_planks", 4), (1, "oak_log", 1)], cursor Some(("oak_planks", 5)));
case!(
    /// VANILLA: a cursor already at max (64) collects nothing (loop condition
    /// `carried.count < max`).
    /// EXPECT: unchanged.
    /// DETECTS: overfilled cursor.
    pickup_all_full_cursor_collects_nothing: init [(30, "stone", 64), (9, "stone", 20)], clicks [(30, 0, PICKUP), (30, 0, PICKUP_ALL)] => [(9, "stone", 20)], cursor Some(("stone", 64)));
