//! placeholder
use super::smelting::{COOKING_PROGRESS, FUEL, INGREDIENT, LIT_TIME, RESULT, furnace_with};

/// VANILLA: `world/inventory/FurnaceFuelSlot.java` delegates `mayPlace` to
/// the furnace's fuel predicate (except an empty bucket). Stone is absent
/// from fuel providers. `AbstractContainerMenu.doClick` leaves the cursor
/// alone when the destination refuses the item.
/// EXPECT: with cobblestone input, a stone attempted in the fuel slot remains
/// on the cursor, input stays in place, and cooking never starts.
/// DETECTS: unrestricted fuel slot, item loss and starting on invalid fuel.
#[tokio::test(start_paused = true)]
async fn fuel_slot_rejects_stone_and_keeps_it_on_cursor() {
    let (kit, window) = furnace_with("furnace", &[(9, "cobblestone", 1), (10, "stone", 1)]).await;
    let mark = kit.c.mark();
    kit.move_stack(&window, window.inv(9), INGREDIENT).await;
    kit.move_stack(&window, window.inv(10), FUEL).await;
    let (items, cursor) = kit
        .resync(&window)
        .await
        .expect("vanilla authoritative resync for stale state ID");
    assert_eq!(
        (cursor.name(), cursor.count),
        ("stone", 1),
        "fuel slot rejects stone:\n{}",
        kit.events(mark)
    );
    assert!(
        items[FUEL as usize].is_empty(),
        "stone inserted into the fuel slot"
    );
    assert_eq!(
        (
            items[INGREDIENT as usize].name(),
            items[INGREDIENT as usize].count
        ),
        ("cobblestone", 1)
    );
    let state = kit.c.st();
    assert_eq!(state.window_data.get(&LIT_TIME), Some(&0));
    assert_eq!(state.window_data.get(&COOKING_PROGRESS), Some(&0));
    drop(state);
    kit.c.assert_healthy();
}

/// VANILLA: `world/level/block/entity/AbstractFurnaceBlockEntity.java`
/// `serverTick` only calls `consumeFuel` inside a valid recipe's `canBurn`
/// branch. The normal furnace has no recipe with sticks as input.
/// EXPECT: coal and the stick stay in their slots, result stays empty, and
/// lit time/progress stay zero even with fuel present.
/// DETECTS: consuming fuel just because the input slot holds any item.
#[tokio::test(start_paused = true)]
async fn invalid_ingredient_keeps_valid_fuel_unspent() {
    let (kit, window) = furnace_with("furnace", &[(9, "stick", 1), (10, "coal", 1)]).await;
    let mark = kit.c.mark();
    kit.move_stack(&window, window.inv(9), INGREDIENT).await;
    kit.move_stack(&window, window.inv(10), FUEL).await;
    kit.s.tick(4).await;
    let (items, cursor) = kit
        .resync(&window)
        .await
        .expect("vanilla authoritative resync for stale state ID");
    assert!(cursor.is_empty());
    assert_eq!(
        (items[FUEL as usize].name(), items[FUEL as usize].count),
        ("coal", 1),
        "invalid ingredient consumed fuel:\n{}",
        kit.events(mark)
    );
    assert_eq!(
        (
            items[INGREDIENT as usize].name(),
            items[INGREDIENT as usize].count
        ),
        ("stick", 1)
    );
    assert!(items[RESULT as usize].is_empty());
    let state = kit.c.st();
    assert_eq!(state.window_data.get(&LIT_TIME), Some(&0));
    assert_eq!(state.window_data.get(&COOKING_PROGRESS), Some(&0));
    drop(state);
    kit.c.assert_healthy();
}
