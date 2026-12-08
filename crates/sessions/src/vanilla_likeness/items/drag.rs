//! `ContainerInput.QUICK_CRAFT` (mouse drag) state machine.
//!
//! VANILLA: `world/inventory/AbstractContainerMenu.java` `doClick` QUICK_CRAFT
//! branch. Button mask: header = `button & 3` (0 start, 1 add, 2 end),
//! type = `(button >> 2) & 3` (0 charitable/left, 1 greedy/right, 2 clone).
//! - transition check: `(expected != 1 || new != 2) && expected != new` →
//!   `resetQuickCraft()` (so only 0→0 (start), 1→1 (add), 1→2 (end) proceed).
//! - start with an empty cursor → reset; type must be valid
//!   (`isValidQuickcraftType`: clone only with infinite materials).
//! - add: slot accepted if `canItemQuickReplace(slot, carried, true)` (empty
//!   or same item, size ignored), `mayPlace`, `type == 2 || carried.count >
//!   slots.size()`, `canDragTo`.
//! - end: one slot → `doClick(slot, type, PICKUP)`; else each slot gets
//!   `min(placeCount + existing, min(maxStack, slotMax))`, with
//!   placeCount = `floor(count / n)` (left) or 1 (right); the cursor keeps
//!   the remainder.
//! - any non-QUICK_CRAFT click while `quickcraftStatus != 0` only resets the
//!   drag; the click itself is not performed.
//! A vanilla client sends start and end with slot -999.
//! PATH: handleContainerClick → doClick (QUICK_CRAFT branch).
use super::*;

const LS: i8 = 0; // left start
const LA: i8 = 1; // left add
const LE: i8 = 2; // left end
const RS: i8 = 4;
const RA: i8 = 5;
const RE: i8 = 6;
const MS: i8 = 8;
const MA: i8 = 9;
const ME: i8 = 10;
const Q: i32 = QUICK_CRAFT;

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
    /// VANILLA: left drag of 9 over 3 empty slots: floor(9/3) = 3 each.
    /// EXPECT: 9, 10, 11 = 3 each; cursor empty.
    /// DETECTS: missing drag support, uneven split.
    drag_left_even_split_over_three: init [(36, "stone", 9)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 3), (10, "stone", 3), (11, "stone", 3)], cursor None);
case!(
    /// VANILLA: left drag of 10 over 3: floor(10/3) = 3 each, remainder 1 on the cursor.
    /// EXPECT: 3/3/3, cursor 1.
    /// DETECTS: remainder distributed or lost.
    drag_left_split_keeps_remainder_on_cursor: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 3), (10, "stone", 3), (11, "stone", 3)], cursor Some(("stone", 1)));
case!(
    /// VANILLA: left drag of 64 over 9 slots: floor(64/9) = 7 each, remainder 1.
    /// EXPECT: nine slots of 7, cursor 1.
    /// DETECTS: rounding errors with many slots.
    drag_left_64_over_nine_slots: init [(36, "stone", 64)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (12, LA, Q), (13, LA, Q), (14, LA, Q), (15, LA, Q), (16, LA, Q), (17, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 7), (10, "stone", 7), (11, "stone", 7), (12, "stone", 7), (13, "stone", 7), (14, "stone", 7), (15, "stone", 7), (16, "stone", 7), (17, "stone", 7)], cursor Some(("stone", 1)));
case!(
    /// VANILLA: left drag over a slot holding 62: that slot is capped at 64
    /// (min(2 + 62, 64), uses 2), others get 2: 10 - 8 = 2 left.
    /// EXPECT: 9/10/11 = 2, 12 = 64, cursor 2.
    /// DETECTS: overfilled stacks during drag.
    drag_left_caps_partial_slot_at_max: init [(36, "stone", 10), (12, "stone", 62)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (12, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 2), (10, "stone", 2), (11, "stone", 2), (12, "stone", 64)], cursor Some(("stone", 2)));
case!(
    /// VANILLA: slot with 63 only takes 1 of its share of 2: 10 - 1 - 6 = 3 left.
    /// EXPECT: 9/10/11 = 2, 12 = 64, cursor 3.
    /// DETECTS: share removed from the cursor even when it does not fit.
    drag_left_partial_slot_returns_unplaced_share: init [(36, "stone", 10), (12, "stone", 63)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (12, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 2), (10, "stone", 2), (11, "stone", 2), (12, "stone", 64)], cursor Some(("stone", 3)));
case!(
    /// VANILLA: a full same-item stack is still accepted by add
    /// (`canItemQuickReplace(..., ignoreSize=true)`: 64 + 0 <= 64) and counts
    /// towards n = 2; it receives nothing (min(5 + 64, 64) = 64).
    /// EXPECT: 9 stays 64, 10 = 5, cursor 5.
    /// DETECTS: n computed without the full slot (would place 10 into slot 10).
    drag_left_full_slot_counts_towards_split: init [(36, "stone", 10), (9, "stone", 64)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 64), (10, "stone", 5)], cursor Some(("stone", 5)));
case!(
    /// VANILLA: right drag places one per slot.
    /// EXPECT: 9/10/11 = 1, cursor 7.
    /// DETECTS: right drag splitting evenly.
    drag_right_places_one_each: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, RS, Q), (9, RA, Q), (10, RA, Q), (11, RA, Q), (OUTSIDE, RE, Q)] => [(9, "stone", 1), (10, "stone", 1), (11, "stone", 1)], cursor Some(("stone", 7)));
case!(
    /// VANILLA: right drag adds one onto an existing same stack.
    /// EXPECT: 9 = 6, 10 = 1, cursor 8.
    /// DETECTS: right drag skipping occupied same-item slots.
    drag_right_adds_one_to_existing_stack: init [(36, "stone", 10), (9, "stone", 5)], clicks [(36, 0, PICKUP), (OUTSIDE, RS, Q), (9, RA, Q), (10, RA, Q), (OUTSIDE, RE, Q)] => [(9, "stone", 6), (10, "stone", 1)], cursor Some(("stone", 8)));
case!(
    /// VANILLA: add requires `carried.count > slots.size()`: with 2 items only
    /// two slots can join a right drag; the third add is refused.
    /// EXPECT: 9 = 1, 10 = 1, 11 empty, cursor empty.
    /// DETECTS: negative cursor counts, extra slots.
    drag_right_limited_by_cursor_count: init [(36, "stone", 2)], clicks [(36, 0, PICKUP), (OUTSIDE, RS, Q), (9, RA, Q), (10, RA, Q), (11, RA, Q), (OUTSIDE, RE, Q)] => [(9, "stone", 1), (10, "stone", 1)], cursor None);
case!(
    /// VANILLA: same limit for left drag: 2 items, 3 adds → 2 slots, 1 each.
    /// EXPECT: 9 = 1, 10 = 1, cursor empty.
    /// DETECTS: zero-count placements into the third slot.
    drag_left_limited_by_cursor_count: init [(36, "stone", 2)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 1), (10, "stone", 1)], cursor None);
case!(
    /// VANILLA: single-slot left drag = `doClick(slot, 0, PICKUP)` → places all.
    /// EXPECT: 9 = 10, cursor empty.
    /// DETECTS: single-slot drags placing one or nothing.
    drag_left_single_slot_places_all: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 10)], cursor None);
case!(
    /// VANILLA: single-slot right drag = `doClick(slot, 1, PICKUP)` → places one.
    /// EXPECT: 9 = 1, cursor 9.
    /// DETECTS: single-slot right drags placing all.
    drag_right_single_slot_places_one: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, RS, Q), (9, RA, Q), (OUTSIDE, RE, Q)] => [(9, "stone", 1)], cursor Some(("stone", 9)));
case!(
    /// VANILLA: add refuses a slot holding a different item
    /// (`canItemQuickReplace` false), so the set stays empty and end only
    /// resets (`if (!quickcraftSlots.isEmpty())` fails); no PICKUP fallback.
    /// EXPECT: 9 dirt 3, cursor stone 10.
    /// DETECTS: drag end swapping with a different item.
    drag_left_onto_only_different_item_does_nothing: init [(36, "stone", 10), (9, "dirt", 3)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (OUTSIDE, LE, Q)] => [(9, "dirt", 3)], cursor Some(("stone", 10)));
case!(
    /// VANILLA: add refuses a slot with a different item
    /// (`canItemQuickReplace` false); n = 2 for the remaining slots.
    /// EXPECT: dirt untouched, 10/11 = 5 each, cursor empty.
    /// DETECTS: overwriting different items during drag.
    drag_left_skips_different_item_slot: init [(36, "stone", 10), (9, "dirt", 3)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (OUTSIDE, LE, Q)] => [(9, "dirt", 3), (10, "stone", 5), (11, "stone", 5)], cursor None);
case!(
    /// VANILLA: add refuses armor slots for stone (`mayPlace` false).
    /// EXPECT: 5 empty, 9/10 = 5 each.
    /// DETECTS: drag bypassing slot restrictions.
    drag_left_skips_armor_slot: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (5, LA, Q), (9, LA, Q), (10, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 5), (10, "stone", 5)], cursor None);
case!(
    /// VANILLA: add refuses the result slot (`ResultSlot.mayPlace` false).
    /// EXPECT: 0 empty, 9/10 = 5 each.
    /// DETECTS: items dragged into the crafting output.
    drag_left_skips_result_slot: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (0, LA, Q), (9, LA, Q), (10, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 5), (10, "stone", 5)], cursor None);
case!(
    /// VANILLA: grid and offhand slots are valid drag targets (`canDragTo`
    /// true in InventoryMenu/AbstractCraftingMenu). Dirt has no recipe.
    /// EXPECT: grid 1 = 3, offhand = 3, 9 = 3, cursor 1.
    /// DETECTS: drag limited to main/hotbar.
    drag_left_into_grid_and_offhand: init [(36, "dirt", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (1, LA, Q), (45, LA, Q), (9, LA, Q), (OUTSIDE, LE, Q)] => [(1, "dirt", 3), (45, "dirt", 3), (9, "dirt", 3)], cursor Some(("dirt", 1)));
case!(
    /// VANILLA: `quickcraftSlots` is a Set: adding slot 9 twice counts once (n = 2).
    /// EXPECT: 9/10 = 5 each.
    /// DETECTS: duplicate slots doubling the share.
    drag_left_duplicate_add_counts_once: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (9, LA, Q), (10, LA, Q), (OUTSIDE, LE, Q)] => [(9, "stone", 5), (10, "stone", 5)], cursor None);
case!(
    /// VANILLA: pearls (max 16): 16 over 3 → 5 each, cursor 1.
    /// EXPECT: 5/5/5, cursor 1.
    /// DETECTS: max-stack mistakes in drag.
    drag_left_pearls_split: init [(36, "ender_pearl", 16)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (OUTSIDE, LE, Q)] => [(9, "ender_pearl", 5), (10, "ender_pearl", 5), (11, "ender_pearl", 5)], cursor Some(("ender_pearl", 1)));
case!(
    /// VANILLA: add without start: expected 0, new 1 → reset; end: 0 → 2 → reset.
    /// EXPECT: nothing placed, cursor keeps 10.
    /// DETECTS: drags accepted without a start.
    drag_add_without_start_is_ignored: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (9, LA, Q), (10, LA, Q), (OUTSIDE, LE, Q)] => [], cursor Some(("stone", 10)));
case!(
    /// VANILLA: end without start → reset, nothing.
    /// EXPECT: unchanged.
    /// DETECTS: end alone placing items.
    drag_end_without_start_is_ignored: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LE, Q)] => [], cursor Some(("stone", 10)));
case!(
    /// VANILLA: start twice: second start sees expected 1, new 0 → reset; the
    /// following add (0 → 1) and end (0 → 2) also reset.
    /// EXPECT: nothing placed.
    /// DETECTS: restart without reset.
    drag_double_start_resets: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (OUTSIDE, LS, Q), (10, LA, Q), (OUTSIDE, LE, Q)] => [], cursor Some(("stone", 10)));
case!(
    /// VANILLA: a PICKUP during a drag hits `else if (quickcraftStatus != 0)
    /// resetQuickCraft()`: the click is not performed; the later end resets.
    /// EXPECT: slot 10 empty (PICKUP ignored), nothing placed, cursor 10.
    /// DETECTS: interleaved clicks executing mid-drag.
    drag_interrupted_by_pickup_does_nothing: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, 0, PICKUP), (11, LA, Q), (OUTSIDE, LE, Q)] => [], cursor Some(("stone", 10)));
case!(
    /// VANILLA: start with an empty cursor → reset.
    /// EXPECT: nothing happens.
    /// DETECTS: drags with nothing on the cursor.
    drag_with_empty_cursor_is_ignored: init [(36, "stone", 10)], clicks [(OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (OUTSIDE, LE, Q)] => [(36, "stone", 10)], cursor None);
case!(
    /// VANILLA: clone drag (type 2) needs `hasInfiniteMaterials()` → invalid
    /// in survival → reset; subsequent add/end reset too.
    /// EXPECT: nothing placed, cursor keeps 10.
    /// DETECTS: survival players duplicating stacks by middle-drag.
    drag_clone_type_rejected_in_survival: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, MS, Q), (9, MA, Q), (10, MA, Q), (OUTSIDE, ME, Q)] => [], cursor Some(("stone", 10)));
case!(
    /// VANILLA: after a completed drag the state is reset, so a normal
    /// PICKUP afterwards works.
    /// EXPECT: drag 3/3/3 with 1 left, then left click 12 places the 1.
    /// DETECTS: drag state leaking into later clicks.
    drag_then_pickup_works_normally: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, LA, Q), (10, LA, Q), (11, LA, Q), (OUTSIDE, LE, Q), (12, 0, PICKUP)] => [(9, "stone", 3), (10, "stone", 3), (11, "stone", 3), (12, "stone", 1)], cursor None);
case!(
    /// VANILLA: mixing types: start left, add with the right-drag mask still
    /// has header 1 → accepted (the type is fixed at start); end with header 2
    /// distributes with the start type (left).
    /// EXPECT: 9/10 = 5 each.
    /// DETECTS: type taken from add/end packets instead of start.
    drag_type_is_fixed_by_start_packet: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, LS, Q), (9, RA, Q), (10, RA, Q), (OUTSIDE, RE, Q)] => [(9, "stone", 5), (10, "stone", 5)], cursor None);
