//! `ContainerInput.PICKUP` (left/right click) on the player inventory menu.
//!
//! VANILLA: `world/inventory/AbstractContainerMenu.java` `doClick`, branch
//! `(PICKUP || QUICK_MOVE) && isContainerClickButton(button)` with
//! `containerInput == PICKUP`:
//! - empty slot, cursor C: `setCarried(slot.safeInsert(C, PRIMARY ? C.count : 1))`.
//! - slot S, empty cursor: `slot.tryRemove(PRIMARY ? S.count : (S.count + 1) / 2, ...)`.
//! - slot S, cursor C, `slot.mayPlace(C)`: same item+components →
//!   `safeInsert(C, PRIMARY ? C.count : 1)`; otherwise, if
//!   `C.count <= slot.getMaxStackSize(C)`, swap.
//! - `Slot.safeInsert`: moves `min(amount, C.count, maxStack(C) - S.count)`;
//!   nothing when that is <= 0.
//! - `ArmorSlot`: `getMaxStackSize() = 1`, `mayPlace` = `isEquippableInSlot`
//!   (`world/entity/LivingEntity.java`: EQUIPPABLE component slot must equal
//!   the armor slot). InventoryMenu armor slots: 5 HEAD, 6 CHEST, 7 LEGS, 8 FEET
//!   (`InventoryMenu.SLOT_IDS`).
//! - `ResultSlot.mayPlace` is false.
//! - Buttons other than 0/1 are not container click buttons → no branch
//!   matches for PICKUP → nothing happens.
//! Max stack sizes: `world/item/Items.java` (stone/dirt default 64;
//! ENDER_PEARL `stacksTo(16)`; swords/armor have durability → 1).
//! PATH: ServerGamePacketListenerImpl.handleContainerClick →
//!   AbstractContainerMenu.clicked → doClick.
//! LIMITS: observation uses bogus predictions (see `items/mod.rs`).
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

// ---- empty cursor, take from slot ---------------------------------------

case!(
    /// VANILLA: PICKUP PRIMARY on S with empty cursor takes `S.count` (64).
    /// EXPECT: cursor 64 stone, slot 36 empty.
    /// DETECTS: partial takes, take capped below max stack.
    pickup_left_takes_full_64_stack: init [(36, "stone", 64)], clicks [(36, L, PICKUP)] => [], cursor Some(("stone", 64)));
case!(
    /// VANILLA: PICKUP PRIMARY takes the whole stack of 37 from a main slot.
    /// EXPECT: cursor 37, slot 9 empty.
    /// DETECTS: hotbar-only handling, wrong slot index mapping for main slots.
    pickup_left_takes_whole_partial_stack_from_main: init [(9, "stone", 37)], clicks [(9, L, PICKUP)] => [], cursor Some(("stone", 37)));
case!(
    /// VANILLA: PICKUP PRIMARY takes a non-stackable item (max 1).
    /// EXPECT: cursor 1 diamond_sword, slot empty.
    /// DETECTS: unstackable items not pickable.
    pickup_left_takes_unstackable_sword: init [(40, "diamond_sword", 1)], clicks [(40, L, PICKUP)] => [], cursor Some(("diamond_sword", 1)));
case!(
    /// VANILLA: PICKUP SECONDARY takes `(37 + 1) / 2 = 19`, leaving 18.
    /// EXPECT: slot 18, cursor 19.
    /// DETECTS: rounding the taken half down instead of up.
    pickup_right_takes_half_rounded_up_odd: init [(9, "stone", 37)], clicks [(9, R, PICKUP)] => [(9, "stone", 18)], cursor Some(("stone", 19)));
case!(
    /// VANILLA: PICKUP SECONDARY takes `(64 + 1) / 2 = 32`.
    /// EXPECT: slot 32, cursor 32.
    /// DETECTS: off-by-one halves on even stacks.
    pickup_right_takes_half_even: init [(36, "stone", 64)], clicks [(36, R, PICKUP)] => [(36, "stone", 32)], cursor Some(("stone", 32)));
case!(
    /// VANILLA: PICKUP SECONDARY on a single item takes `(1 + 1) / 2 = 1`.
    /// EXPECT: cursor 1, slot empty.
    /// DETECTS: right click on 1 item doing nothing (rounding down to 0).
    pickup_right_takes_single_item: init [(36, "stone", 1)], clicks [(36, R, PICKUP)] => [], cursor Some(("stone", 1)));
case!(
    /// VANILLA: PICKUP SECONDARY on 15 ender pearls takes 8, leaves 7.
    /// EXPECT: slot 7, cursor 8.
    /// DETECTS: halving that depends on max stack size.
    pickup_right_takes_half_of_15_pearls: init [(20, "ender_pearl", 15)], clicks [(20, R, PICKUP)] => [(20, "ender_pearl", 7)], cursor Some(("ender_pearl", 8)));
case!(
    /// VANILLA: PICKUP SECONDARY on 16 pearls (max 16) takes 8.
    /// EXPECT: slot 8, cursor 8.
    /// DETECTS: errors with max-16 items.
    pickup_right_takes_half_of_16_pearls: init [(20, "ender_pearl", 16)], clicks [(20, R, PICKUP)] => [(20, "ender_pearl", 8)], cursor Some(("ender_pearl", 8)));
case!(
    /// VANILLA: PICKUP on an empty slot with an empty cursor: `clicked.isEmpty()`
    /// and `carried.isEmpty()` → nothing.
    /// EXPECT: inventory unchanged, cursor empty.
    /// DETECTS: phantom items, desync on no-op clicks.
    pickup_left_empty_slot_empty_cursor_is_noop: init [(36, "stone", 5)], clicks [(10, L, PICKUP)] => [(36, "stone", 5)], cursor None);
case!(
    /// VANILLA: same as above with SECONDARY.
    /// EXPECT: unchanged.
    /// DETECTS: right-click side effects on empty slots.
    pickup_right_empty_slot_empty_cursor_is_noop: init [(36, "stone", 5)], clicks [(10, R, PICKUP)] => [(36, "stone", 5)], cursor None);
case!(
    /// VANILLA: PICKUP button 2 is not a container click button
    /// (`isContainerClickButton`: 0 or 1) and PICKUP matches no other branch.
    /// EXPECT: nothing changes.
    /// DETECTS: treating unknown buttons as left/right clicks.
    pickup_button_2_is_ignored: init [(36, "stone", 5)], clicks [(36, 2, PICKUP)] => [(36, "stone", 5)], cursor None);

// ---- cursor onto empty slot ---------------------------------------------

case!(
    /// VANILLA: cursor 20 on empty slot, PRIMARY: `safeInsert(C, 20)` places all.
    /// EXPECT: slot 9 = 20, cursor empty.
    /// DETECTS: partial placement, item loss.
    pickup_left_places_whole_cursor_into_empty_main_slot: init [(36, "stone", 20)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "stone", 20)], cursor None);
case!(
    /// VANILLA: cursor 20 on empty slot, SECONDARY: `safeInsert(C, 1)`.
    /// EXPECT: slot 9 = 1, cursor 19.
    /// DETECTS: right click placing more than one.
    pickup_right_places_one_into_empty_slot: init [(36, "stone", 20)], clicks [(36, L, PICKUP), (9, R, PICKUP)] => [(9, "stone", 1)], cursor Some(("stone", 19)));
case!(
    /// VANILLA: repeated SECONDARY clicks add one each (second and third go
    /// through the same-item `safeInsert(C, 1)` branch).
    /// EXPECT: slot 9 = 3, cursor 17.
    /// DETECTS: right click on an occupied same-item slot not adding.
    pickup_right_three_times_places_three: init [(36, "stone", 20)], clicks [(36, L, PICKUP), (9, R, PICKUP), (9, R, PICKUP), (9, R, PICKUP)] => [(9, "stone", 3)], cursor Some(("stone", 17)));
case!(
    /// VANILLA: right-click the last item of the cursor into a slot empties the cursor.
    /// EXPECT: slot 9 = 1, cursor empty.
    /// DETECTS: zero-count cursor stacks left behind.
    pickup_right_places_last_cursor_item: init [(36, "stone", 1)], clicks [(36, L, PICKUP), (9, R, PICKUP)] => [(9, "stone", 1)], cursor None);
case!(
    /// VANILLA: placing into a hotbar slot works like any `Slot`.
    /// EXPECT: slot 44 = 20.
    /// DETECTS: hotbar slots rejecting placement.
    pickup_left_places_into_hotbar_slot: init [(9, "stone", 20)], clicks [(9, L, PICKUP), (44, L, PICKUP)] => [(44, "stone", 20)], cursor None);
case!(
    /// VANILLA: the offhand slot (45) is a plain `Slot` over Inventory 40;
    /// any item can be placed.
    /// EXPECT: slot 45 = 20.
    /// DETECTS: offhand rejecting non-shield items.
    pickup_left_places_stack_into_offhand: init [(36, "stone", 20)], clicks [(36, L, PICKUP), (45, L, PICKUP)] => [(45, "stone", 20)], cursor None);
case!(
    /// VANILLA: SECONDARY into offhand places one.
    /// EXPECT: slot 45 = 1, cursor 19.
    /// DETECTS: offhand handling differing from other slots.
    pickup_right_places_one_into_offhand: init [(36, "stone", 20)], clicks [(36, L, PICKUP), (45, R, PICKUP)] => [(45, "stone", 1)], cursor Some(("stone", 19)));
case!(
    /// VANILLA: crafting grid slots 1-4 are plain slots of the CraftingContainer;
    /// no recipe takes a lone dirt block (`data/minecraft/recipe`), so the
    /// result slot stays empty.
    /// EXPECT: slot 1 = 20, cursor empty, result 0 empty.
    /// DETECTS: crafting grid not accepting items.
    pickup_left_places_into_crafting_grid_slot_1: init [(36, "dirt", 20)], clicks [(36, L, PICKUP), (1, L, PICKUP)] => [(1, "dirt", 20)], cursor None);
case!(
    /// VANILLA: grid slot 4 (last) accepts items.
    /// EXPECT: slot 4 = 20.
    /// DETECTS: off-by-one grid slot range.
    pickup_left_places_into_crafting_grid_slot_4: init [(36, "dirt", 20)], clicks [(36, L, PICKUP), (4, L, PICKUP)] => [(4, "dirt", 20)], cursor None);
case!(
    /// VANILLA: items placed in the grid can be picked up again.
    /// EXPECT: cursor 20, grid empty.
    /// DETECTS: grid items stuck or duplicated.
    pickup_left_takes_back_from_crafting_grid: init [(36, "dirt", 20)], clicks [(36, L, PICKUP), (2, L, PICKUP), (2, L, PICKUP)] => [], cursor Some(("dirt", 20)));
case!(
    /// VANILLA: `ResultSlot.mayPlace` false → `safeInsert` refuses.
    /// EXPECT: result slot stays empty, cursor keeps 20.
    /// DETECTS: items placeable into the crafting output.
    pickup_left_cannot_place_into_result_slot: init [(36, "stone", 20)], clicks [(36, L, PICKUP), (0, L, PICKUP)] => [], cursor Some(("stone", 20)));

// ---- cursor onto same item -----------------------------------------------

case!(
    /// VANILLA: same item, PRIMARY: `safeInsert(C, 10)` moves min(10, 64-20).
    /// EXPECT: slot 9 = 30, cursor empty.
    /// DETECTS: swapping same items instead of merging.
    pickup_left_merges_when_it_fits: init [(36, "stone", 10), (9, "stone", 20)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "stone", 30)], cursor None);
case!(
    /// VANILLA: merge capped at 64: moves 4 of 10.
    /// EXPECT: slot 9 = 64, cursor 6.
    /// DETECTS: overfilled stacks (>64), lost remainder.
    pickup_left_merge_overflow_keeps_remainder: init [(36, "stone", 10), (9, "stone", 60)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "stone", 64)], cursor Some(("stone", 6)));
case!(
    /// VANILLA: full target: transferable = 0 → `safeInsert` returns the cursor.
    /// EXPECT: unchanged (slot 64, cursor 10).
    /// DETECTS: swapping a full same-item stack with the cursor.
    pickup_left_onto_full_same_stack_is_noop: init [(36, "stone", 10), (9, "stone", 64)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "stone", 64)], cursor Some(("stone", 10)));
case!(
    /// VANILLA: same item, SECONDARY: `safeInsert(C, 1)`.
    /// EXPECT: slot 21, cursor 9.
    /// DETECTS: right click merging the whole cursor.
    pickup_right_merges_one: init [(36, "stone", 10), (9, "stone", 20)], clicks [(36, L, PICKUP), (9, R, PICKUP)] => [(9, "stone", 21)], cursor Some(("stone", 9)));
case!(
    /// VANILLA: SECONDARY onto a full same stack moves nothing.
    /// EXPECT: unchanged.
    /// DETECTS: exceeding max stack by one.
    pickup_right_onto_full_same_stack_is_noop: init [(36, "stone", 10), (9, "stone", 64)], clicks [(36, L, PICKUP), (9, R, PICKUP)] => [(9, "stone", 64)], cursor Some(("stone", 10)));
case!(
    /// VANILLA: SECONDARY onto 63 fills to 64.
    /// EXPECT: slot 64, cursor 9.
    /// DETECTS: off-by-one at the max-stack boundary.
    pickup_right_fills_63_to_64: init [(36, "stone", 10), (9, "stone", 63)], clicks [(36, L, PICKUP), (9, R, PICKUP)] => [(9, "stone", 64)], cursor Some(("stone", 9)));
case!(
    /// VANILLA: merge respects the item max (16 for ender pearls): 10 onto 10 moves 6.
    /// EXPECT: slot 16, cursor 4.
    /// DETECTS: a global 64 cap applied to max-16 items.
    pickup_left_merge_pearls_caps_at_16: init [(36, "ender_pearl", 10), (9, "ender_pearl", 10)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "ender_pearl", 16)], cursor Some(("ender_pearl", 4)));
case!(
    /// VANILLA: SECONDARY onto 16 pearls moves nothing.
    /// EXPECT: unchanged.
    /// DETECTS: pearl stacks of 17.
    pickup_right_onto_full_pearl_stack_is_noop: init [(36, "ender_pearl", 5), (9, "ender_pearl", 16)], clicks [(36, L, PICKUP), (9, R, PICKUP)] => [(9, "ender_pearl", 16)], cursor Some(("ender_pearl", 5)));
case!(
    /// VANILLA: snowballs also stack to 16 (`Items.SNOWBALL stacksTo(16)`).
    /// EXPECT: 12 onto 12 → slot 16, cursor 8.
    /// DETECTS: per-item max stack table errors.
    pickup_left_merge_snowballs_caps_at_16: init [(36, "snowball", 12), (9, "snowball", 12)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "snowball", 16)], cursor Some(("snowball", 8)));
case!(
    /// VANILLA: two identical undamaged swords are `isSameItemSameComponents`;
    /// `safeInsert` has 1 - 1 = 0 room → nothing happens (no swap).
    /// EXPECT: sword stays in 9, cursor keeps the other sword.
    /// DETECTS: swapping (or stacking) identical unstackables.
    pickup_left_identical_swords_do_not_swap: init [(36, "diamond_sword", 1), (9, "diamond_sword", 1)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "diamond_sword", 1)], cursor Some(("diamond_sword", 1)));

// ---- cursor onto different item -----------------------------------------

case!(
    /// VANILLA: different item, PRIMARY: `C.count (10) <= maxStack` → swap.
    /// EXPECT: slot 9 stone 10, cursor dirt 5.
    /// DETECTS: no swap, merge of different items.
    pickup_left_swaps_different_items: init [(36, "stone", 10), (9, "dirt", 5)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "stone", 10)], cursor Some(("dirt", 5)));
case!(
    /// VANILLA: different item, SECONDARY also swaps (the count argument
    /// only matters for same-item inserts).
    /// EXPECT: slot 9 stone 10, cursor dirt 5.
    /// DETECTS: right click placing one item onto a different stack.
    pickup_right_swaps_different_items: init [(36, "stone", 10), (9, "dirt", 5)], clicks [(36, L, PICKUP), (9, R, PICKUP)] => [(9, "stone", 10)], cursor Some(("dirt", 5)));
case!(
    /// VANILLA: swap a sword cursor with a 64 stack.
    /// EXPECT: slot 9 sword, cursor 64 stone.
    /// DETECTS: swaps limited by the cursor's max stack.
    pickup_left_swaps_sword_with_full_stack: init [(36, "diamond_sword", 1), (9, "stone", 64)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "diamond_sword", 1)], cursor Some(("stone", 64)));
case!(
    /// VANILLA: swapping into the offhand works like any slot.
    /// EXPECT: slot 45 stone 10, cursor dirt 5.
    /// DETECTS: offhand swap rejection.
    pickup_left_swaps_with_offhand: init [(36, "stone", 10), (45, "dirt", 5)], clicks [(36, L, PICKUP), (45, L, PICKUP)] => [(45, "stone", 10)], cursor Some(("dirt", 5)));
case!(
    /// VANILLA: max-16 pearls swap with a 64 stone stack (16 <= 16).
    /// EXPECT: slot 9 pearls 16, cursor stone 64.
    /// DETECTS: swap condition using the wrong stack's max.
    pickup_left_swaps_pearls_with_stone: init [(36, "ender_pearl", 16), (9, "stone", 64)], clicks [(36, L, PICKUP), (9, L, PICKUP)] => [(9, "ender_pearl", 16)], cursor Some(("stone", 64)));

// ---- armor slots -----------------------------------------------------------

case!(
    /// VANILLA: `ArmorSlot.mayPlace(stone)` false (no EQUIPPABLE) → nothing.
    /// EXPECT: head slot 5 empty, cursor keeps stone.
    /// DETECTS: non-armor items accepted in armor slots.
    pickup_left_stone_rejected_by_head_slot: init [(36, "stone", 1)], clicks [(36, L, PICKUP), (5, L, PICKUP)] => [], cursor Some(("stone", 1)));
case!(
    /// VANILLA: chest slot 6 rejects stone.
    /// EXPECT: unchanged.
    /// DETECTS: same, chest slot.
    pickup_left_stone_rejected_by_chest_slot: init [(36, "stone", 1)], clicks [(36, L, PICKUP), (6, L, PICKUP)] => [], cursor Some(("stone", 1)));
case!(
    /// VANILLA: legs slot 7 rejects stone.
    /// EXPECT: unchanged.
    /// DETECTS: same, legs slot.
    pickup_left_stone_rejected_by_legs_slot: init [(36, "stone", 1)], clicks [(36, L, PICKUP), (7, L, PICKUP)] => [], cursor Some(("stone", 1)));
case!(
    /// VANILLA: feet slot 8 rejects stone.
    /// EXPECT: unchanged.
    /// DETECTS: same, feet slot.
    pickup_left_stone_rejected_by_feet_slot: init [(36, "stone", 1)], clicks [(36, L, PICKUP), (8, L, PICKUP)] => [], cursor Some(("stone", 1)));
case!(
    /// VANILLA: SECONDARY into an armor slot also goes through `safeInsert`
    /// → `mayPlace` false.
    /// EXPECT: unchanged.
    /// DETECTS: right click bypassing the armor check.
    pickup_right_stone_rejected_by_head_slot: init [(36, "stone", 5)], clicks [(36, L, PICKUP), (5, R, PICKUP)] => [], cursor Some(("stone", 5)));
case!(
    /// VANILLA: a sword (MAINHAND, no EQUIPPABLE) is rejected by armor slots.
    /// EXPECT: unchanged.
    /// DETECTS: unstackables treated as wearable.
    pickup_left_sword_rejected_by_chest_slot: init [(36, "diamond_sword", 1)], clicks [(36, L, PICKUP), (6, L, PICKUP)] => [], cursor Some(("diamond_sword", 1)));
case!(
    /// VANILLA: diamond_helmet EQUIPPABLE slot HEAD → accepted in slot 5.
    /// EXPECT: slot 5 helmet, cursor empty.
    /// DETECTS: armor not equippable by click.
    pickup_left_helmet_into_head_slot: init [(36, "diamond_helmet", 1)], clicks [(36, L, PICKUP), (5, L, PICKUP)] => [(5, "diamond_helmet", 1)], cursor None);
case!(
    /// VANILLA: chestplate → slot 6.
    /// EXPECT: slot 6 chestplate.
    /// DETECTS: armor slot order mismatch (HEAD, CHEST, LEGS, FEET = 5..8).
    pickup_left_chestplate_into_chest_slot: init [(36, "diamond_chestplate", 1)], clicks [(36, L, PICKUP), (6, L, PICKUP)] => [(6, "diamond_chestplate", 1)], cursor None);
case!(
    /// VANILLA: leggings → slot 7.
    /// EXPECT: slot 7 leggings.
    /// DETECTS: armor slot order mismatch.
    pickup_left_leggings_into_legs_slot: init [(36, "diamond_leggings", 1)], clicks [(36, L, PICKUP), (7, L, PICKUP)] => [(7, "diamond_leggings", 1)], cursor None);
case!(
    /// VANILLA: boots → slot 8.
    /// EXPECT: slot 8 boots.
    /// DETECTS: armor slot order mismatch.
    pickup_left_boots_into_feet_slot: init [(36, "diamond_boots", 1)], clicks [(36, L, PICKUP), (8, L, PICKUP)] => [(8, "diamond_boots", 1)], cursor None);
case!(
    /// VANILLA: helmet's EQUIPPABLE slot HEAD != CHEST → rejected by slot 6.
    /// EXPECT: unchanged.
    /// DETECTS: armor accepted by any armor slot.
    pickup_left_helmet_rejected_by_chest_slot: init [(36, "diamond_helmet", 1)], clicks [(36, L, PICKUP), (6, L, PICKUP)] => [], cursor Some(("diamond_helmet", 1)));
case!(
    /// VANILLA: boots rejected by the legs slot.
    /// EXPECT: unchanged.
    /// DETECTS: adjacent slot confusion.
    pickup_left_boots_rejected_by_legs_slot: init [(36, "diamond_boots", 1)], clicks [(36, L, PICKUP), (7, L, PICKUP)] => [], cursor Some(("diamond_boots", 1)));
case!(
    /// VANILLA: chestplate rejected by the head slot.
    /// EXPECT: unchanged.
    /// DETECTS: armor accepted by any armor slot.
    pickup_left_chestplate_rejected_by_head_slot: init [(36, "iron_chestplate", 1)], clicks [(36, L, PICKUP), (5, L, PICKUP)] => [], cursor Some(("iron_chestplate", 1)));
case!(
    /// VANILLA: a worn helmet can be taken (`ArmorSlot.mayPickup`: no
    /// PREVENT_ARMOR_CHANGE enchantment).
    /// EXPECT: cursor helmet, slot 5 empty.
    /// DETECTS: armor stuck in slots.
    pickup_left_takes_worn_helmet: init [(5, "iron_helmet", 1)], clicks [(5, L, PICKUP)] => [], cursor Some(("iron_helmet", 1)));
case!(
    /// VANILLA: occupied head slot, cursor stone: `mayPlace` false and not the
    /// same item → nothing.
    /// EXPECT: unchanged.
    /// DETECTS: swapping armor out for arbitrary items.
    pickup_left_stone_onto_worn_helmet_is_noop: init [(5, "iron_helmet", 1), (36, "stone", 3)], clicks [(36, L, PICKUP), (5, L, PICKUP)] => [(5, "iron_helmet", 1)], cursor Some(("stone", 3)));
case!(
    /// VANILLA: occupied head slot, different helmet: `mayPlace` true, count
    /// 1 <= 1 → swap.
    /// EXPECT: slot 5 diamond_helmet, cursor iron_helmet.
    /// DETECTS: armor swap refused.
    pickup_left_swaps_helmets: init [(5, "iron_helmet", 1), (36, "diamond_helmet", 1)], clicks [(36, L, PICKUP), (5, L, PICKUP)] => [(5, "diamond_helmet", 1)], cursor Some(("iron_helmet", 1)));
case!(
    /// VANILLA: a shield's EQUIPPABLE slot is OFFHAND
    /// (`Items.SHIELD equippableUnswappable(OFFHAND)`) → rejected by armor slots.
    /// EXPECT: unchanged.
    /// DETECTS: shields accepted as armor.
    pickup_left_shield_rejected_by_head_slot: init [(36, "shield", 1)], clicks [(36, L, PICKUP), (5, L, PICKUP)] => [], cursor Some(("shield", 1)));
case!(
    /// VANILLA: carved_pumpkin is EQUIPPABLE HEAD (`Items.CARVED_PUMPKIN`),
    /// stackable to 64. With 2 on the cursor and an iron helmet worn, the
    /// swap branch requires `2 <= slot.getMaxStackSize(C) = 1` → nothing.
    /// EXPECT: unchanged.
    /// DETECTS: armor slots holding more than one item.
    pickup_left_two_pumpkins_cannot_swap_into_head_slot: init [(5, "iron_helmet", 1), (36, "carved_pumpkin", 2)], clicks [(36, L, PICKUP), (5, L, PICKUP)] => [(5, "iron_helmet", 1)], cursor Some(("carved_pumpkin", 2)));
case!(
    /// VANILLA: 2 pumpkins onto an empty head slot: `safeInsert(C, 2)` moves
    /// `min(2, 2, min(1, 64) - 0) = 1`.
    /// EXPECT: slot 5 one pumpkin, cursor one pumpkin.
    /// DETECTS: armor slot max stack size not 1.
    pickup_left_pumpkins_place_only_one_into_head_slot: init [(36, "carved_pumpkin", 2)], clicks [(36, L, PICKUP), (5, L, PICKUP)] => [(5, "carved_pumpkin", 1)], cursor Some(("carved_pumpkin", 1)));
