//! `ContainerInput.THROW` (Q / Ctrl+Q over a slot) and clicks outside the
//! window (slot -999).
//!
//! VANILLA: `world/inventory/AbstractContainerMenu.java` `doClick`:
//! - `(PICKUP || QUICK_MOVE) && button in {0,1} && slot == -999`: with a
//!   non-empty cursor, PRIMARY → `player.drop(carried, true)` and clear the
//!   cursor; SECONDARY → `player.drop(carried.split(1), true)`.
//! - `THROW && carried.isEmpty() && slot >= 0`: amount = button 0 ? 1 :
//!   whole stack; `slot.safeTake(amount, MAX, player)` then `player.drop`.
//!   Button 1 repeats while the slot still holds the same item.
//! - `PICKUP`/`QUICK_MOVE` with slot -1 (`isValidSlotIndex(-1)` true) return
//!   early (`slotIndex < 0`).
//! `LivingEntity.drop` → `createItemStackToDrop` → ItemEntity with
//! `setPickUpDelay(40)` added to the level (AddEntity to trackers, incl. the
//! dropper: `ChunkMap` tracks the item for every player in range).
//! PATH: handleContainerClick → doClick → Player.drop → Level.addFreshEntity.
use super::*;

/// Spawned item entity stacks (name, count) after `mark`, from the pairing
/// SetEntityData DATA_ITEM of each new item entity.
fn spawned_stacks(c: &Client, mark: usize) -> Vec<(String, i32)> {
    let ev = c.events_since(mark);
    let ids: Vec<i32> = item_spawns(&ev).iter().map(|s| s.1).collect();
    let mut out = Vec::new();
    for id in ids {
        let meta = ev.iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => {
                values.iter().find_map(|(k, v)| match v {
                    MetaValue::Stack(s) if *k == ITEM_DATA_INDEX => {
                        Some((s.name().to_string(), s.count))
                    }
                    _ => None,
                })
            }
            _ => None,
        });
        out.push(meta.unwrap_or(("<no DATA_ITEM>".into(), 0)));
    }
    out
}

async fn throw_case(
    init: &[Slot3],
    clicks: &[(i16, i8, i32)],
    expected: &[Slot3],
    cursor: Option<(&str, i32)>,
    spawned: &[(&str, i32)],
    ctx: &str,
) {
    let (s, a) = setup(init).await;
    let m = a.mark();
    for &(slot, button, input) in clicks {
        click(&s, &a, slot, button, input).await;
    }
    s.tick(2).await;
    assert_inv(&a, expected, cursor, ctx);
    let got = spawned_stacks(&a, m);
    let want: Vec<(String, i32)> = spawned.iter().map(|(n, c)| (n.to_string(), *c)).collect();
    assert_eq!(
        got,
        want,
        "{ctx}: dropped item entities (vanilla expects {want:?}); events:\n{}",
        brief(&a.events_since(m))
    );
    a.assert_healthy();
}

macro_rules! case {
    ($(#[$m:meta])* $name:ident: init [$($i:expr),* $(,)?], clicks [$($c:expr),* $(,)?] => [$($e:expr),* $(,)?], cursor $cur:expr, spawned [$($sp:expr),* $(,)?]) => {
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $name() {
            throw_case(&[$($i),*], &[$($c),*], &[$($e),*], $cur, &[$($sp),*], stringify!($name)).await;
        }
    };
}

case!(
    /// VANILLA: THROW button 0 takes 1 from the slot and drops it.
    /// EXPECT: slot 36 = 9; one item entity with 1 stone.
    /// DETECTS: Q-in-menu dropping the stack, not dropping at all.
    throw_button_0_drops_one: init [(36, "stone", 10)], clicks [(36, 0, THROW)] => [(36, "stone", 9)], cursor None, spawned [("stone", 1)]);
case!(
    /// VANILLA: THROW button 1 drops the whole stack.
    /// EXPECT: slot empty; one item entity with 10 stone.
    /// DETECTS: Ctrl+Q dropping one, splitting into many entities.
    throw_button_1_drops_whole_stack: init [(36, "stone", 10)], clicks [(36, 1, THROW)] => [], cursor None, spawned [("stone", 10)]);
case!(
    /// VANILLA: THROW from a main slot (not only hotbar).
    /// EXPECT: slot 20 = 4; one entity of 1.
    /// DETECTS: THROW limited to the selected slot.
    throw_from_main_slot: init [(20, "dirt", 5)], clicks [(20, 0, THROW)] => [(20, "dirt", 4)], cursor None, spawned [("dirt", 1)]);
case!(
    /// VANILLA: THROW requires an empty cursor (`getCarried().isEmpty()`).
    /// EXPECT: nothing dropped, cursor and slot unchanged.
    /// DETECTS: throwing while holding a cursor stack.
    throw_with_cursor_does_nothing: init [(36, "stone", 10), (9, "dirt", 2)], clicks [(9, 0, PICKUP), (36, 0, THROW)] => [(36, "stone", 10)], cursor Some(("dirt", 2)), spawned []);
case!(
    /// VANILLA: THROW on an empty slot: `safeTake` returns EMPTY,
    /// `LivingEntity.drop(EMPTY)` returns null → no entity.
    /// EXPECT: nothing.
    /// DETECTS: empty item entities.
    throw_empty_slot_spawns_nothing: init [(36, "stone", 10)], clicks [(20, 1, THROW)] => [(36, "stone", 10)], cursor None, spawned []);
case!(
    /// VANILLA: armor can be thrown from its slot (`ArmorSlot.mayPickup` true).
    /// EXPECT: helmet dropped, slot 5 empty.
    /// DETECTS: armor slots excluded from THROW.
    throw_worn_helmet: init [(5, "iron_helmet", 1)], clicks [(5, 0, THROW)] => [], cursor None, spawned [("iron_helmet", 1)]);
case!(
    /// VANILLA: THROW from the offhand slot.
    /// EXPECT: offhand 3 → 2, one entity.
    /// DETECTS: offhand excluded from THROW.
    throw_from_offhand: init [(45, "stone", 3)], clicks [(45, 0, THROW)] => [(45, "stone", 2)], cursor None, spawned [("stone", 1)]);
case!(
    /// VANILLA: THROW button 0 twice → two separate entities of 1.
    /// EXPECT: slot 8 left, two spawns (merging, if any, happens later).
    /// DETECTS: throws coalesced into one spawn.
    throw_twice_spawns_two_entities: init [(36, "stone", 10)], clicks [(36, 0, THROW), (36, 0, THROW)] => [(36, "stone", 8)], cursor None, spawned [("stone", 1), ("stone", 1)]);
case!(
    /// VANILLA: slot -999 PRIMARY drops the whole cursor.
    /// EXPECT: cursor empty, entity with 10.
    /// DETECTS: outside clicks not dropping.
    outside_left_drops_whole_cursor: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, 0, PICKUP)] => [], cursor None, spawned [("stone", 10)]);
case!(
    /// VANILLA: slot -999 SECONDARY drops one (`carried.split(1)`).
    /// EXPECT: cursor 9, entity with 1.
    /// DETECTS: right click outside dropping everything.
    outside_right_drops_one: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, 1, PICKUP)] => [], cursor Some(("stone", 9)), spawned [("stone", 1)]);
case!(
    /// VANILLA: slot -999 with an empty cursor does nothing.
    /// EXPECT: nothing.
    /// DETECTS: dropping from the inventory on outside clicks.
    outside_click_with_empty_cursor_does_nothing: init [(36, "stone", 10)], clicks [(OUTSIDE, 0, PICKUP)] => [(36, "stone", 10)], cursor None, spawned []);
case!(
    /// VANILLA: QUICK_MOVE shares the -999 branch → drops the whole cursor.
    /// EXPECT: cursor empty, entity with 10.
    /// DETECTS: shift-click outside ignored.
    outside_quick_move_drops_whole_cursor: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, 0, QUICK_MOVE)] => [], cursor None, spawned [("stone", 10)]);
case!(
    /// VANILLA: slot -999 with button 2 is not a container click button and
    /// no other branch handles -999 for PICKUP.
    /// EXPECT: cursor kept, nothing dropped.
    /// DETECTS: unknown buttons dropping items.
    outside_button_2_does_nothing: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, 2, PICKUP)] => [], cursor Some(("stone", 10)), spawned []);
case!(
    /// VANILLA: THROW at slot -999 fails `slotIndex >= 0` → nothing.
    /// EXPECT: cursor kept, nothing dropped.
    /// DETECTS: THROW on the outside slot dropping the cursor.
    outside_throw_does_nothing: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (OUTSIDE, 0, THROW)] => [], cursor Some(("stone", 10)), spawned []);
case!(
    /// VANILLA: slot -1 is a valid index (`isValidSlotIndex`) but PICKUP returns
    /// early for `slotIndex < 0`.
    /// EXPECT: cursor kept, nothing dropped.
    /// DETECTS: -1 treated like -999.
    slot_minus_one_pickup_does_nothing: init [(36, "stone", 10)], clicks [(36, 0, PICKUP), (-1, 0, PICKUP)] => [], cursor Some(("stone", 10)), spawned []);
case!(
    /// VANILLA: outside drop of a sword (unstackable).
    /// EXPECT: cursor empty, sword entity.
    /// DETECTS: unstackables lost on outside drop.
    outside_left_drops_sword: init [(36, "diamond_sword", 1)], clicks [(36, 0, PICKUP), (OUTSIDE, 0, PICKUP)] => [], cursor None, spawned [("diamond_sword", 1)]);

/// VANILLA: `Player.drop`/`createItemStackToDrop` spawn position is
/// `(x, getEyeY() - 0.3, z)`; standing eye height 1.62F
/// (`world/entity/Avatar.java` DEFAULT_EYE_HEIGHT).
/// EXPECT: the THROW entity spawns at the player's x/z and y + 1.32.
/// WHY: tolerance 1e-6 covers `(double)1.62F - 0.30000001192092896` vs 1.32.
/// DETECTS: drops spawned at the feet or at the cursor's world position.
#[tokio::test(start_paused = true)]
async fn throw_spawns_at_eye_height_minus_0_3() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let p = a.position();
    let m = a.mark();
    click(&s, &a, 36, 0, THROW).await;
    let (_, _, pos, _, _) = await_item_spawn(&s, &a, m, 5, "THROW spawns an item").await;
    let want = [p[0], p[1] + f64::from(1.62f32) - f64::from(0.3f32), p[2]];
    for i in 0..3 {
        assert!(
            (pos[i] - want[i]).abs() <= 1e-6,
            "spawn position {pos:?}, vanilla {want:?}"
        );
    }
    a.assert_healthy();
}
