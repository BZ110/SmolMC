//! `ContainerInput.SWAP` (number keys 1-9 and the offhand key).
//!
//! VANILLA: `world/inventory/AbstractContainerMenu.java` `doClick`, branch
//! `SWAP && (0 <= button < 9 || button == 40)`: `source = inventory.getItem(button)`
//! (Inventory index: 0-8 hotbar = menu 36-44, 40 offhand = menu 45),
//! `clicked = slot.getItem()`:
//! - both empty: nothing.
//! - source empty: if `slot.mayPickup` → source := clicked, slot := empty.
//! - clicked empty: if `slot.mayPlace(source)` → place `min(count, slot max)`
//!   (split when the source is larger), else nothing.
//! - both present: if `mayPickup && mayPlace(source)`: when
//!   `source.count > slot max`, the slot gets `source.split(max)` and the old
//!   item goes through `inventory.add` (or is dropped); otherwise exchange.
//! - any other button: no branch matches → nothing.
//! PATH: handleContainerClick → doClick (SWAP branch).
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
    /// VANILLA: source (hotbar 0 = menu 36) empty, clicked main 9 → moved to 36.
    /// EXPECT: 36 stone 10, 9 empty.
    /// DETECTS: wrong button → slot mapping.
    swap_main_into_empty_hotbar_0: init [(9, "stone", 10)], clicks [(9, 0, SWAP)] => [(36, "stone", 10)], cursor None);
case!(
    /// VANILLA: button 8 = Inventory 8 = menu 44.
    /// EXPECT: 44 stone 10.
    /// DETECTS: off-by-one hotbar mapping.
    swap_main_into_empty_hotbar_8: init [(9, "stone", 10)], clicks [(9, 8, SWAP)] => [(44, "stone", 10)], cursor None);
case!(
    /// VANILLA: clicked empty, source hotbar 3 (menu 39) → moved into slot 9.
    /// EXPECT: 9 stone 10, 39 empty.
    /// DETECTS: swap only working from occupied slots.
    swap_hotbar_into_empty_main: init [(39, "stone", 10)], clicks [(9, 3, SWAP)] => [(9, "stone", 10)], cursor None);
case!(
    /// VANILLA: both present, plain slots → exchange.
    /// EXPECT: 9 dirt 5, 36 stone 10.
    /// DETECTS: merge or loss instead of exchange.
    swap_exchanges_main_and_hotbar: init [(9, "stone", 10), (36, "dirt", 5)], clicks [(9, 0, SWAP)] => [(9, "dirt", 5), (36, "stone", 10)], cursor None);
case!(
    /// VANILLA: same item in both: still an exchange (no merge rule in SWAP).
    /// EXPECT: 9 = 20, 36 = 10.
    /// DETECTS: merging same items on number-key swap.
    swap_same_items_exchange_not_merge: init [(9, "stone", 10), (36, "stone", 20)], clicks [(9, 0, SWAP)] => [(9, "stone", 20), (36, "stone", 10)], cursor None);
case!(
    /// VANILLA: hovering hotbar slot 36 with button 0 swaps the slot with
    /// itself → no change.
    /// EXPECT: unchanged.
    /// DETECTS: duplication on self-swap.
    swap_hotbar_slot_with_itself_is_noop: init [(36, "stone", 10)], clicks [(36, 0, SWAP)] => [(36, "stone", 10)], cursor None);
case!(
    /// VANILLA: both empty → nothing.
    /// EXPECT: unchanged.
    /// DETECTS: phantom items.
    swap_both_empty_is_noop: init [(20, "stone", 1)], clicks [(9, 0, SWAP)] => [(20, "stone", 1)], cursor None);
case!(
    /// VANILLA: hotbar → hotbar via buttons: hover 37 with button 0.
    /// EXPECT: 36 and 37 exchanged.
    /// DETECTS: hotbar-to-hotbar swaps refused.
    swap_between_hotbar_slots: init [(36, "stone", 1), (37, "dirt", 2)], clicks [(37, 0, SWAP)] => [(36, "dirt", 2), (37, "stone", 1)], cursor None);
case!(
    /// VANILLA: button 40 = offhand (menu 45); empty offhand receives the clicked stack.
    /// EXPECT: 45 stone 10.
    /// DETECTS: offhand key unsupported in menus.
    swap_button_40_moves_into_empty_offhand: init [(9, "stone", 10)], clicks [(9, 40, SWAP)] => [(45, "stone", 10)], cursor None);
case!(
    /// VANILLA: button 40, clicked empty → offhand item placed into the slot.
    /// EXPECT: 9 stone 10, 45 empty.
    /// DETECTS: one-directional offhand swaps.
    swap_button_40_moves_offhand_into_empty_slot: init [(45, "stone", 10)], clicks [(9, 40, SWAP)] => [(9, "stone", 10)], cursor None);
case!(
    /// VANILLA: button 40 exchange with a main slot.
    /// EXPECT: 9 dirt, 45 stone.
    /// DETECTS: offhand exchange missing.
    swap_button_40_exchanges_with_main: init [(9, "stone", 10), (45, "dirt", 3)], clicks [(9, 40, SWAP)] => [(9, "dirt", 3), (45, "stone", 10)], cursor None);
case!(
    /// VANILLA: hovering offhand 45 with button 0 exchanges hotbar 0 and offhand.
    /// EXPECT: 36 dirt, 45 stone.
    /// DETECTS: offhand slot excluded as swap target.
    swap_hover_offhand_with_button_0: init [(36, "stone", 10), (45, "dirt", 3)], clicks [(45, 0, SWAP)] => [(36, "dirt", 3), (45, "stone", 10)], cursor None);
case!(
    /// VANILLA: button 9 is outside 0..9 and not 40 → no branch.
    /// EXPECT: unchanged.
    /// DETECTS: unchecked button index (Inventory 9 = main slot 9).
    swap_button_9_is_ignored: init [(9, "stone", 10), (20, "dirt", 1)], clicks [(20, 9, SWAP)] => [(9, "stone", 10), (20, "dirt", 1)], cursor None);
case!(
    /// VANILLA: button 39 (Inventory head-armor index) is not a valid SWAP button.
    /// EXPECT: unchanged.
    /// DETECTS: swaps reaching armor through the button index.
    swap_button_39_is_ignored: init [(5, "iron_helmet", 1), (20, "dirt", 1)], clicks [(20, 39, SWAP)] => [(5, "iron_helmet", 1), (20, "dirt", 1)], cursor None);
case!(
    /// VANILLA: button 41 (body armor index) is not valid.
    /// EXPECT: unchanged.
    /// DETECTS: unchecked button index.
    swap_button_41_is_ignored: init [(20, "dirt", 1)], clicks [(20, 41, SWAP)] => [(20, "dirt", 1)], cursor None);
case!(
    /// VANILLA: negative button → no branch.
    /// EXPECT: unchanged.
    /// DETECTS: sign errors in button decoding.
    swap_negative_button_is_ignored: init [(20, "dirt", 1), (36, "stone", 1)], clicks [(20, -1, SWAP)] => [(20, "dirt", 1), (36, "stone", 1)], cursor None);
case!(
    /// VANILLA: hovering the head slot with stone on hotbar 0: clicked empty,
    /// `ArmorSlot.mayPlace(stone)` false → nothing.
    /// EXPECT: unchanged.
    /// DETECTS: number keys bypassing the armor check.
    swap_stone_into_head_slot_rejected: init [(36, "stone", 1)], clicks [(5, 0, SWAP)] => [(36, "stone", 1)], cursor None);
case!(
    /// VANILLA: hovering the head slot with a helmet on hotbar 0 → equipped.
    /// EXPECT: 5 helmet, 36 empty.
    /// DETECTS: number-key equip missing.
    swap_helmet_into_head_slot: init [(36, "iron_helmet", 1)], clicks [(5, 0, SWAP)] => [(5, "iron_helmet", 1)], cursor None);
case!(
    /// VANILLA: hovering the chest slot with a helmet → `mayPlace` false.
    /// EXPECT: unchanged.
    /// DETECTS: wrong-slot armor via number keys.
    swap_helmet_into_chest_slot_rejected: init [(36, "iron_helmet", 1)], clicks [(6, 0, SWAP)] => [(36, "iron_helmet", 1)], cursor None);
case!(
    /// VANILLA: worn helmet, empty hotbar 0 → helmet moves to the hotbar.
    /// EXPECT: 36 helmet, 5 empty.
    /// DETECTS: armor removal via number keys missing.
    swap_worn_helmet_to_empty_hotbar: init [(5, "iron_helmet", 1)], clicks [(5, 0, SWAP)] => [(36, "iron_helmet", 1)], cursor None);
case!(
    /// VANILLA: worn helmet, stone on hotbar 0 → `mayPlace(stone)` false → nothing.
    /// EXPECT: unchanged.
    /// DETECTS: armor replaced by non-armor items.
    swap_worn_helmet_with_stone_rejected: init [(5, "iron_helmet", 1), (36, "stone", 4)], clicks [(5, 0, SWAP)] => [(5, "iron_helmet", 1), (36, "stone", 4)], cursor None);
case!(
    /// VANILLA: worn helmet, other helmet on hotbar 0 → exchange.
    /// EXPECT: 5 diamond, 36 iron.
    /// DETECTS: armor exchange refused.
    swap_exchanges_helmets: init [(5, "iron_helmet", 1), (36, "diamond_helmet", 1)], clicks [(5, 0, SWAP)] => [(5, "diamond_helmet", 1), (36, "iron_helmet", 1)], cursor None);
case!(
    /// VANILLA: crafting grid slots are swappable: dirt in grid 1 ↔ hotbar 0.
    /// EXPECT: grid 1 stone, 36 dirt.
    /// DETECTS: grid excluded from number keys.
    swap_with_crafting_grid_slot: init [(36, "dirt", 2), (9, "stone", 3)], clicks [(9, 0, PICKUP), (1, 0, PICKUP), (1, 0, SWAP)] => [(1, "dirt", 2), (36, "stone", 3)], cursor None);
case!(
    /// VANILLA: clicked empty head slot, source 2 carved pumpkins (EQUIPPABLE
    /// HEAD): `source.count 2 > slot max 1` → slot gets `split(1)`.
    /// EXPECT: 5 one pumpkin, 36 one pumpkin.
    /// DETECTS: whole stacks placed into armor slots.
    swap_pumpkin_stack_splits_into_head_slot: init [(36, "carved_pumpkin", 2)], clicks [(5, 0, SWAP)] => [(5, "carved_pumpkin", 1), (36, "carved_pumpkin", 1)], cursor None);
case!(
    /// VANILLA: worn helmet, source 2 pumpkins: slot gets `split(1)`, the
    /// helmet goes through `inventory.add` → first free Inventory index:
    /// index 0 still holds a pumpkin, so index 1 = menu 37.
    /// EXPECT: 5 pumpkin, 36 pumpkin, 37 helmet.
    /// DETECTS: armor lost on oversized swaps.
    swap_pumpkin_stack_over_worn_helmet_returns_helmet_to_inventory: init [(5, "iron_helmet", 1), (36, "carved_pumpkin", 2)], clicks [(5, 0, SWAP)] => [(5, "carved_pumpkin", 1), (36, "carved_pumpkin", 1), (37, "iron_helmet", 1)], cursor None);
