//! `ContainerInput.QUICK_MOVE` (shift-click) on the player inventory menu.
//!
//! VANILLA: `world/inventory/InventoryMenu.java` `quickMoveStack`, evaluated
//! in this order for the clicked slot index i and
//! `eqSlot = player.getEquipmentSlotForItem(stack)`:
//! 1. i == 0 (result): `moveItemStackTo(stack, 9, 45, backwards=true)`.
//! 2. 1 <= i < 5 (grid): `moveItemStackTo(stack, 9, 45, false)`.
//! 3. 5 <= i < 9 (armor): `moveItemStackTo(stack, 9, 45, false)`.
//! 4. eqSlot is HUMANOID_ARMOR and slot `8 - eqSlot.getIndex()` is empty:
//!    move into that armor slot (FEET idx 0 → 8, LEGS 1 → 7, CHEST 2 → 6,
//!    HEAD 3 → 5; `world/entity/EquipmentSlot.java`).
//! 5. eqSlot == OFFHAND and slot 45 empty: move into 45.
//! 6. 9 <= i < 36 (main): `moveItemStackTo(stack, 36, 45, false)`.
//! 7. 36 <= i < 45 (hotbar): `moveItemStackTo(stack, 9, 36, false)`.
//! 8. otherwise (offhand 45): `moveItemStackTo(stack, 9, 45, false)`.
//! `AbstractContainerMenu.moveItemStackTo`: first pass merges into
//! same-item stacks in range order, second pass puts the rest into the
//! first empty slot. `doClick` repeats `quickMoveStack` while it returns a
//! non-empty stack and the slot still holds the same item.
//! Buttons: QUICK_MOVE only acts for button 0/1 (`isContainerClickButton`).
//! `getEquipmentSlotForItem` (`world/entity/LivingEntity.java`): the
//! EQUIPPABLE component's slot, else MAINHAND; shield = OFFHAND
//! (`Items.SHIELD equippableUnswappable(OFFHAND)`).
//! PATH: handleContainerClick → doClick (QUICK_MOVE branch) → quickMoveStack.
use super::*;

macro_rules! case {
    ($(#[$m:meta])* $name:ident: init $i:expr, clicks [$($c:expr),* $(,)?] => $e:expr, cursor $cur:expr) => {
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let init: Vec<Slot3> = $i;
            let expect: Vec<Slot3> = $e;
            run_clicks(&init, &[$($c),*], &expect, $cur, stringify!($name)).await;
        }
    };
}

/// Every main slot (9..36) filled with 64 dirt except `skip`, plus `extra`.
fn main_full_of_dirt(skip: &[usize], extra: &[Slot3]) -> Vec<Slot3> {
    let mut v: Vec<Slot3> = (9..36)
        .filter(|i| !skip.contains(i))
        .map(|i| (i, "dirt", 64))
        .collect();
    v.extend_from_slice(extra);
    v
}
/// Every hotbar slot (36..45) filled with 64 dirt except `skip`, plus `extra`.
fn hotbar_full_of_dirt(skip: &[usize], extra: &[Slot3]) -> Vec<Slot3> {
    let mut v: Vec<Slot3> = (36..45)
        .filter(|i| !skip.contains(i))
        .map(|i| (i, "dirt", 64))
        .collect();
    v.extend_from_slice(extra);
    v
}

// ---- hotbar / main ---------------------------------------------------------

case!(
    /// VANILLA: rule 7: hotbar → main 9..36 forward; first empty is 9.
    /// EXPECT: 10 stone moves from 36 to 9.
    /// DETECTS: wrong destination range or direction.
    quick_move_hotbar_to_first_empty_main_slot: init vec![(36, "stone", 10)], clicks [(36, 0, QUICK_MOVE)] => vec![(9, "stone", 10)], cursor None);
case!(
    /// VANILLA: rule 7 from the last hotbar slot also targets 9.
    /// EXPECT: 44 → 9.
    /// DETECTS: nearest-slot heuristics.
    quick_move_last_hotbar_slot_to_slot_9: init vec![(44, "stone", 3)], clicks [(44, 0, QUICK_MOVE)] => vec![(9, "stone", 3)], cursor None);
case!(
    /// VANILLA: merge pass first: 50 + 14 → slot 20 full, remaining 50 to
    /// the first empty main slot 9.
    /// EXPECT: 9 = 50, 20 = 64.
    /// DETECTS: placing into an empty slot before merging.
    quick_move_hotbar_merges_into_main_partial_first: init vec![(36, "stone", 64), (20, "stone", 50)], clicks [(36, 0, QUICK_MOVE)] => vec![(9, "stone", 50), (20, "stone", 64)], cursor None);
case!(
    /// VANILLA: merge pass fills partial stacks in ascending order.
    /// EXPECT: 9 = 64, 10 = 64, remaining 36 into 11.
    /// DETECTS: merge order, remainder placement.
    quick_move_hotbar_merges_two_partials_then_empty: init vec![(36, "stone", 64), (9, "stone", 50), (10, "stone", 50)], clicks [(36, 0, QUICK_MOVE)] => vec![(9, "stone", 64), (10, "stone", 64), (11, "stone", 36)], cursor None);
case!(
    /// VANILLA: the merge pass skips full same-item stacks (64 + n > 64 and
    /// target already 64 → no change) and different items.
    /// EXPECT: 9 (full) and 10 (dirt) untouched; stone goes to 11.
    /// DETECTS: merging into full stacks, merging different items.
    quick_move_hotbar_skips_full_and_different_stacks: init vec![(36, "stone", 5), (9, "stone", 64), (10, "dirt", 5)], clicks [(36, 0, QUICK_MOVE)] => vec![(9, "stone", 64), (10, "dirt", 5), (11, "stone", 5)], cursor None);
case!(
    /// VANILLA: rule 6: main → hotbar 36..45; first empty is 36.
    /// EXPECT: 9 → 36.
    /// DETECTS: main → main moves.
    quick_move_main_to_first_empty_hotbar_slot: init vec![(9, "stone", 10)], clicks [(9, 0, QUICK_MOVE)] => vec![(36, "stone", 10)], cursor None);
case!(
    /// VANILLA: main → hotbar merges into the partial stack at 40 first.
    /// EXPECT: 40 = 64, remaining 6 into 36.
    /// DETECTS: merging skipped for hotbar targets.
    quick_move_main_merges_into_hotbar_partial: init vec![(9, "stone", 10), (40, "stone", 60)], clicks [(9, 0, QUICK_MOVE)] => vec![(36, "stone", 6), (40, "stone", 64)], cursor None);
case!(
    /// VANILLA: no room in 36..45 → `moveItemStackTo` false → EMPTY; the
    /// main slot keeps the stack (no fallback into other main slots).
    /// EXPECT: nothing moves.
    /// DETECTS: overflow into other regions, item loss.
    quick_move_main_with_full_hotbar_does_nothing: init hotbar_full_of_dirt(&[], &[(9, "stone", 10)]), clicks [(9, 0, QUICK_MOVE)] => hotbar_full_of_dirt(&[], &[(9, "stone", 10)]), cursor None);
case!(
    /// VANILLA: no room in 9..36 → hotbar stack stays.
    /// EXPECT: nothing moves.
    /// DETECTS: hotbar → hotbar fallback.
    quick_move_hotbar_with_full_main_does_nothing: init main_full_of_dirt(&[], &[(36, "stone", 10)]), clicks [(36, 0, QUICK_MOVE)] => main_full_of_dirt(&[], &[(36, "stone", 10)]), cursor None);
case!(
    /// VANILLA: partial move: only 4 fit into slot 9 (stone 60); the other
    /// 60 stay in the hotbar. The repeat loop calls `quickMoveStack` again,
    /// which now moves nothing and returns EMPTY.
    /// EXPECT: 9 = 64, 36 = 60.
    /// DETECTS: all-or-nothing moves, duplication by the repeat loop.
    quick_move_partial_when_only_some_room: init main_full_of_dirt(&[9], &[(9, "stone", 60), (36, "stone", 64)]), clicks [(36, 0, QUICK_MOVE)] => main_full_of_dirt(&[9], &[(9, "stone", 64), (36, "stone", 60)]), cursor None);
case!(
    /// VANILLA: max-16 items merge to 16 then spill: 16 pearls from 36 with
    /// 10 pearls at 9 → 9 = 16, rest 10 into slot 10.
    /// EXPECT: 9 = 16, 10 = 10.
    /// DETECTS: merging past the 16 limit.
    quick_move_pearls_respect_max_16: init vec![(36, "ender_pearl", 16), (9, "ender_pearl", 10)], clicks [(36, 0, QUICK_MOVE)] => vec![(9, "ender_pearl", 16), (10, "ender_pearl", 10)], cursor None);
case!(
    /// VANILLA: QUICK_MOVE with button 1 is also a container click button →
    /// same behaviour as button 0.
    /// EXPECT: 36 → 9.
    /// DETECTS: right shift-click ignored.
    quick_move_button_1_same_as_button_0: init vec![(36, "stone", 10)], clicks [(36, 1, QUICK_MOVE)] => vec![(9, "stone", 10)], cursor None);
case!(
    /// VANILLA: QUICK_MOVE with button 2 matches no doClick branch.
    /// EXPECT: nothing moves.
    /// DETECTS: unknown buttons treated as shift-click.
    quick_move_button_2_is_ignored: init vec![(36, "stone", 10)], clicks [(36, 2, QUICK_MOVE)] => vec![(36, "stone", 10)], cursor None);
case!(
    /// VANILLA: `quickMoveStack` on an empty slot returns EMPTY.
    /// EXPECT: nothing changes.
    /// DETECTS: phantom moves.
    quick_move_empty_slot_is_noop: init vec![(36, "stone", 10)], clicks [(20, 0, QUICK_MOVE)] => vec![(36, "stone", 10)], cursor None);
case!(
    /// VANILLA: a sword's eqSlot is MAINHAND → no armor/offhand rule; hotbar
    /// → main.
    /// EXPECT: 36 → 9.
    /// DETECTS: swords auto-equipped into the offhand.
    quick_move_sword_from_hotbar_goes_to_main: init vec![(36, "diamond_sword", 1)], clicks [(36, 0, QUICK_MOVE)] => vec![(9, "diamond_sword", 1)], cursor None);

// ---- armor auto-equip -----------------------------------------------------

case!(
    /// VANILLA: rule 4: helmet in hotbar, head slot empty → slot 5.
    /// EXPECT: 36 → 5.
    /// DETECTS: missing shift-click equip.
    quick_move_helmet_from_hotbar_equips_head: init vec![(36, "iron_helmet", 1)], clicks [(36, 0, QUICK_MOVE)] => vec![(5, "iron_helmet", 1)], cursor None);
case!(
    /// VANILLA: rule 4 for a chestplate in main → slot 6.
    /// EXPECT: 9 → 6.
    /// DETECTS: equip only from the hotbar.
    quick_move_chestplate_from_main_equips_chest: init vec![(9, "diamond_chestplate", 1)], clicks [(9, 0, QUICK_MOVE)] => vec![(6, "diamond_chestplate", 1)], cursor None);
case!(
    /// VANILLA: leggings → slot 7 (8 - LEGS.index 1).
    /// EXPECT: 40 → 7.
    /// DETECTS: armor index mapping errors.
    quick_move_leggings_equip_legs: init vec![(40, "iron_leggings", 1)], clicks [(40, 0, QUICK_MOVE)] => vec![(7, "iron_leggings", 1)], cursor None);
case!(
    /// VANILLA: boots → slot 8 (8 - FEET.index 0).
    /// EXPECT: 20 → 8.
    /// DETECTS: armor index mapping errors.
    quick_move_boots_equip_feet: init vec![(20, "diamond_boots", 1)], clicks [(20, 0, QUICK_MOVE)] => vec![(8, "diamond_boots", 1)], cursor None);
case!(
    /// VANILLA: head occupied → rule 4 skipped → rule 7 (hotbar → main).
    /// EXPECT: helmet 36 → 9, worn helmet unchanged.
    /// DETECTS: replacing worn armor by shift-click.
    quick_move_helmet_with_head_occupied_goes_to_main: init vec![(5, "diamond_helmet", 1), (36, "iron_helmet", 1)], clicks [(36, 0, QUICK_MOVE)] => vec![(5, "diamond_helmet", 1), (9, "iron_helmet", 1)], cursor None);
case!(
    /// VANILLA: head occupied, helmet in main → rule 6 (main → hotbar).
    /// EXPECT: 9 → 36.
    /// DETECTS: armor swapped or lost.
    quick_move_helmet_in_main_with_head_occupied_goes_to_hotbar: init vec![(5, "diamond_helmet", 1), (9, "iron_helmet", 1)], clicks [(9, 0, QUICK_MOVE)] => vec![(5, "diamond_helmet", 1), (36, "iron_helmet", 1)], cursor None);
case!(
    /// VANILLA: rule 3: worn armor → 9..45 forward → first empty 9.
    /// EXPECT: 5 → 9.
    /// DETECTS: un-equip going to the hotbar first.
    quick_move_worn_helmet_to_first_main_slot: init vec![(5, "iron_helmet", 1)], clicks [(5, 0, QUICK_MOVE)] => vec![(9, "iron_helmet", 1)], cursor None);
case!(
    /// VANILLA: rule 3 forward order: 9 occupied → 10.
    /// EXPECT: boots 8 → 10.
    /// DETECTS: backwards search for armor slots.
    quick_move_worn_boots_skip_occupied_slot_9: init vec![(8, "iron_boots", 1), (9, "stone", 1)], clicks [(8, 0, QUICK_MOVE)] => vec![(9, "stone", 1), (10, "iron_boots", 1)], cursor None);
case!(
    /// VANILLA: rule 3 with all main slots full → continues into the hotbar
    /// range (9..45) → 36.
    /// EXPECT: helmet 5 → 36.
    /// DETECTS: armor stuck when main is full.
    quick_move_worn_helmet_with_full_main_goes_to_hotbar: init main_full_of_dirt(&[], &[(5, "iron_helmet", 1)]), clicks [(5, 0, QUICK_MOVE)] => main_full_of_dirt(&[], &[(36, "iron_helmet", 1)]), cursor None);
case!(
    /// VANILLA: rule 4 applies to the offhand slot too: a chestplate in
    /// slot 45 with an empty chest slot equips (rule 4 precedes rule 8).
    /// EXPECT: 45 → 6.
    /// DETECTS: offhand items always going to main.
    quick_move_chestplate_from_offhand_equips_chest: init vec![(45, "iron_chestplate", 1)], clicks [(45, 0, QUICK_MOVE)] => vec![(6, "iron_chestplate", 1)], cursor None);
case!(
    /// VANILLA: rule 2 precedes rule 4: a helmet in the crafting grid goes to
    /// 9..45, not to the head slot.
    /// EXPECT: helmet placed in grid slot 1 then shift-clicked → 9.
    /// DETECTS: auto-equip from the crafting grid.
    quick_move_helmet_from_grid_does_not_equip: init vec![(36, "iron_helmet", 1)], clicks [(36, 0, PICKUP), (1, 0, PICKUP), (1, 0, QUICK_MOVE)] => vec![(9, "iron_helmet", 1)], cursor None);

// ---- offhand ---------------------------------------------------------------

case!(
    /// VANILLA: rule 5: shield (eqSlot OFFHAND), offhand empty → 45.
    /// EXPECT: 36 → 45.
    /// DETECTS: missing shift-click into offhand.
    quick_move_shield_from_hotbar_goes_to_offhand: init vec![(36, "shield", 1)], clicks [(36, 0, QUICK_MOVE)] => vec![(45, "shield", 1)], cursor None);
case!(
    /// VANILLA: offhand occupied → rule 6 (main → hotbar).
    /// EXPECT: shield 9 → 36.
    /// DETECTS: replacing the offhand item.
    quick_move_shield_with_offhand_occupied_goes_to_hotbar: init vec![(9, "shield", 1), (45, "stone", 1)], clicks [(9, 0, QUICK_MOVE)] => vec![(36, "shield", 1), (45, "stone", 1)], cursor None);
case!(
    /// VANILLA: rule 8: offhand stone → 9..45 forward → 9.
    /// EXPECT: 45 → 9.
    /// DETECTS: offhand shift-click ignored.
    quick_move_offhand_stone_to_first_main_slot: init vec![(45, "stone", 10)], clicks [(45, 0, QUICK_MOVE)] => vec![(9, "stone", 10)], cursor None);
case!(
    /// VANILLA: rule 8 merges first: 45 stone 10, 20 stone 60 → 20 = 64,
    /// remaining 6 → 9.
    /// EXPECT: 9 = 6, 20 = 64.
    /// DETECTS: merge pass missing for the offhand.
    quick_move_offhand_merges_into_main: init vec![(45, "stone", 10), (20, "stone", 60)], clicks [(45, 0, QUICK_MOVE)] => vec![(9, "stone", 6), (20, "stone", 64)], cursor None);
case!(
    /// VANILLA: rule 8 merges into hotbar stacks too (range 9..45): main
    /// full of dirt, 36 stone 60 → 36 = 64, remaining 6 → 37.
    /// EXPECT: 36 = 64, 37 = 6.
    /// DETECTS: offhand range limited to main.
    quick_move_offhand_spills_into_hotbar: init main_full_of_dirt(&[], &[(45, "stone", 10), (36, "stone", 60)]), clicks [(45, 0, QUICK_MOVE)] => main_full_of_dirt(&[], &[(36, "stone", 64), (37, "stone", 6)]), cursor None);

// ---- crafting grid ----------------------------------------------------------

case!(
    /// VANILLA: rule 2: grid slot → 9..45 forward → 9.
    /// EXPECT: dirt placed in grid 3 then shift-clicked → 9.
    /// DETECTS: grid items not movable.
    quick_move_grid_slot_to_first_main_slot: init vec![(36, "dirt", 7)], clicks [(36, 0, PICKUP), (3, 0, PICKUP), (3, 0, QUICK_MOVE)] => vec![(9, "dirt", 7)], cursor None);
case!(
    /// VANILLA: rule 2 merges into existing same stacks in 9..45 order: the
    /// hotbar stack at 40 is merged before empty 9 is used.
    /// EXPECT: 40 = 12 (5 + 7), grid empty.
    /// DETECTS: merge pass missing for grid moves.
    quick_move_grid_merges_into_hotbar_stack: init vec![(36, "dirt", 7), (40, "dirt", 5)], clicks [(36, 0, PICKUP), (2, 0, PICKUP), (2, 0, QUICK_MOVE)] => vec![(40, "dirt", 12)], cursor None);
