//! Crafting & Furnace Menu Lifecycles parity tests.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`):
//! - `world/inventory/CraftingMenu.java`: `stillValid`, `removed`.
//! - `world/inventory/InventoryMenu.java`: `removed` (`clearContainer`).
//! - `world/inventory/AbstractContainerMenu.java`: `stillValid(access, player, block)`,
//!   `clearContainer`, `dropOrPlaceInInventory`.
//! - `world/entity/player/Player.java`: `isWithinBlockInteractionRange`,
//!   `blockInteractionRange` (`Attributes.BLOCK_INTERACTION_RANGE = 4.5`).
//! - `world/entity/player/Inventory.java`: `placeItemBackInInventory` (drops when full).
//! - `server/level/ServerPlayer.java`: `tick` (`!containerMenu.stillValid` -> `closeContainer`),
//!   `doCloseContainer`.
//! - `world/level/block/entity/AbstractFurnaceBlockEntity.java`: `preRemoveSideEffects` ->
//!   `Containers.dropContents` + `getRecipesToAwardAndPopExperience`, `ContainerData` sync.
//! - `world/level/block/Blocks.java`: `CRAFTING_TABLE` (strength `2.5F`), `FURNACE` (`3.5F`).

use super::kit::{FURNACE, Kit, TABLE, Win, assert_stack};
use super::smelting::{COOKING_PROGRESS, COOKING_TOTAL, FUEL, INGREDIENT, LIT_TIME, RESULT};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

async fn walk_to(s: &Server, c: &Client, target: [f64; 3]) {
    let start = c.position();
    let dx = target[0] - start[0];
    let dy = target[1] - start[1];
    let dz = target[2] - start[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
    let steps = (dist / 0.5).ceil().max(1.0) as usize;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let p = [start[0] + dx * t, start[1] + dy * t, start[2] + dz * t];
        c.move_to(p, true);
        c.send(out::client_tick_end());
        s.tick(1).await;
    }
}

fn spawned_items(ev: &[Event]) -> Vec<(String, i32)> {
    let item_kind = vanilla::entity_type("item");
    let mut out_items = Vec::new();
    for e in ev {
        if let Cb::AddEntity { id, kind, .. } = e.pkt
            && kind == item_kind
        {
            let stack = ev.iter().find_map(|m| match &m.pkt {
                Cb::EntityData { id: mid, values } if *mid == id => {
                    values.iter().find_map(|(idx, val)| match val {
                        MetaValue::Stack(st) if *idx == 8 => Some((st.name().to_owned(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            });
            if let Some(s) = stack {
                out_items.push(s);
            }
        }
    }
    out_items
}

/// VANILLA: `CraftingMenu.stillValid` -> `AbstractContainerMenu.stillValid`
/// (`AbstractContainerMenu.java:109-113`) -> `Player.isWithinBlockInteractionRange(pos, 4.0)`
/// (`Player.java:1994-1998`). With `BLOCK_INTERACTION_RANGE = 4.5` (`Attributes.java:19`),
/// max distance from `AABB(TABLE)` (`[1..2, 64..65, 0..1]`) to eye position (`y = 65.62`)
/// is `8.5` (`8.5^2 = 72.25`).
/// `ServerPlayer.tick` (`ServerPlayer.java:674-677`) calls `closeContainer()` when
/// `stillValid` becomes `false`, sending `ClientboundContainerClosePacket` and
/// returning grid items to the player's inventory.
/// EXPECT: At `x = 10.0` (distance `~8.02 < 8.5`), the crafting table stays open;
/// at `x = 11.0` (distance `~9.02 >= 8.5`), `ContainerClose` arrives and the
/// grid item (`oak_log`) is returned to player inventory.
/// DETECTS: Missing `stillValid` distance check, wrong range threshold, or lost
/// grid items on forced close.
#[tokio::test(start_paused = true)]
async fn crafting_menu_distance_validation_closes_when_out_of_range() {
    let kit = Kit::new().await;
    kit.give(&[(9, "oak_log", 1)]).await;
    let w = kit.open_table().await;
    kit.move_stack(&w, w.inv(9), w.cell(0)).await;
    assert_stack(
        "grid cell 0",
        &kit.slot(&w, w.cell(0)),
        "oak_log",
        1,
        "setup",
    );

    // Within 8.5 blocks of TABLE AABB ([1.0, 64.0, 0.5] -> [-7.0, 65.62, 0.5] = 8.024).
    // Walk west (-X) so the path does not collide with the crafting table at [1, 64, 0].
    walk_to(&kit.s, &kit.c, [-7.0, 64.0, 0.5]).await;
    kit.s.tick(2).await;
    assert_eq!(
        kit.c.st().window.map(|(id, _)| id),
        Some(w.id),
        "CraftingMenu must remain open within 8.5 blocks of TABLE"
    );

    // Beyond 8.5 blocks ([-8.0, 65.62, 0.5] -> dist ~9.02 >= 8.5).
    let m = kit.c.mark();
    walk_to(&kit.s, &kit.c, [-8.0, 64.0, 0.5]).await;
    kit.s
        .until(
            &kit.c,
            10,
            "ContainerClose when moving out of range",
            |st| {
                st.window.is_none()
                    && st.events[m..]
                        .iter()
                        .any(|e| matches!(e.pkt, Cb::ContainerClose { window } if window == w.id))
            },
        )
        .await;

    let inv_has_log = {
        let st = kit.c.st();
        st.inventory
            .iter()
            .skip(9)
            .take(36)
            .any(|s| s.name() == "oak_log" && s.count == 1)
    };
    assert!(
        inv_has_log,
        "oak_log must be returned to inventory when CraftingMenu closes out of range"
    );
    kit.c.assert_healthy();
}

/// VANILLA: `CraftingMenu.removed` (`CraftingMenu.java:98-103`) calls
/// `clearContainer(player, craftSlots)` -> `Inventory.placeItemBackInInventory`
/// (`Inventory.java:304-335`).
/// EXPECT: Closing a crafting table containing `3x oak_planks` and `2x stick`
/// returns both stacks to player inventory without spawning `ItemEntity` drops.
/// DETECTS: Grid items lost or unnecessarily dropped on close when inventory has space.
#[tokio::test(start_paused = true)]
async fn crafting_menu_close_returns_grid_items_to_inventory() {
    let kit = Kit::new().await;
    kit.give(&[(9, "oak_planks", 3), (10, "stick", 2)]).await;
    let w = kit.open_table().await;
    kit.move_stack(&w, w.inv(9), w.cell(0)).await;
    kit.move_stack(&w, w.inv(10), w.cell(4)).await;

    let m = kit.c.mark();
    kit.close(&w).await;
    kit.s.tick(2).await;

    let ev = kit.c.events_since(m);
    assert!(
        spawned_items(&ev).is_empty(),
        "no ItemEntity may drop when inventory has free slots: {:?}",
        spawned_items(&ev)
    );
    let (planks, sticks) = {
        let st = kit.c.st();
        let p: i32 = st
            .inventory
            .iter()
            .skip(9)
            .take(36)
            .filter(|s| s.name() == "oak_planks")
            .map(|s| s.count)
            .sum();
        let s: i32 = st
            .inventory
            .iter()
            .skip(9)
            .take(36)
            .filter(|s| s.name() == "stick")
            .map(|s| s.count)
            .sum();
        (p, s)
    };
    assert_eq!(
        (planks, sticks),
        (3, 2),
        "all grid items must return to inventory"
    );
    kit.c.assert_healthy();
}

/// VANILLA: `CraftingMenu.removed` -> `AbstractContainerMenu.clearContainer` ->
/// `Inventory.placeItemBackInInventory` (`Inventory.java:330`): when no free
/// or stackable slot exists across the 36 storage slots, `player.drop(stack, false, ...)`
/// spawns an `ItemEntity` with `pickupDelay = 40`.
/// EXPECT: Closing a crafting table while all 36 storage slots hold unstackable
/// `wooden_sword`s drops the grid `oak_log` as a spawned `ItemEntity`.
/// DETECTS: Grid items silently deleted or overwriting occupied slots when inventory is full.
#[tokio::test(start_paused = true)]
async fn crafting_menu_close_drops_grid_items_as_item_entity_when_inventory_full() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("FullCrafter").await;
    let b = s.join("Helper").await;

    let kit = Kit { s, c: a };
    kit.place_block_item("crafting_table", TABLE).await;

    // B stands west of spawn at [-2.0, 64.0, 0.5], drops 2 separate wooden_swords, and walks away.
    kit.s
        .fixture_inventory(&b, &[(36, "wooden_sword", 1), (37, "wooden_sword", 1)])
        .await;
    walk_to(&kit.s, &b, [-2.0, 64.0, 0.5]).await;
    let m_drop = kit.c.mark();
    b.send(out::set_carried_item(0));
    b.send(out::player_action(out::DROP_ITEM, [0, 0, 0], 0, 1));
    kit.s.tick(1).await;
    b.send(out::set_carried_item(1));
    b.send(out::player_action(out::DROP_ITEM, [0, 0, 0], 0, 2));
    let sword_kind = vanilla::entity_type("item");
    kit.s
        .until(&kit.c, 15, "2 wooden_sword ItemEntities spawned", |st| {
            st.events[m_drop..]
                .iter()
                .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == sword_kind))
                .count()
                >= 2
        })
        .await;
    let sword_ids: Vec<i32> = kit
        .c
        .events_since(m_drop)
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == sword_kind => Some(id),
            _ => None,
        })
        .collect();
    walk_to(&kit.s, &b, [-2.0, 64.0, 6.5]).await;
    kit.s.tick(45).await;
    let sword_pos = kit
        .c
        .st()
        .entities
        .get(&sword_ids[0])
        .map(|e| e.pos)
        .expect("dropped sword still present");

    // Give A 34 wooden_swords (slots 10..35, 37..44) + 1 oak_log (slot 9), leaving slot 36 empty
    // so hotbar slot 0 opens the crafting table cleanly with an empty hand.
    let mut inv_setup: Vec<(usize, &str, i32)> = (10..36)
        .chain(37..45)
        .map(|slot| (slot, "wooden_sword", 1))
        .collect();
    inv_setup.push((9, "oak_log", 1));
    kit.s.fixture_inventory(&kit.c, &inv_setup).await;
    kit.c.move_to([0.5, 64.0, 0.5], true);
    kit.c.send(out::set_carried_item(0));
    kit.s.tick(1).await;

    kit.open_at(TABLE, 8).await;
    let w = super::kit::Win {
        id: kit.c.st().window.expect("crafting window").0,
        kind: super::kit::Kind::Table,
    };
    kit.move_stack(&w, w.inv(9), w.cell(0)).await;

    // Walk onto the exact settled sword_pos (staying clear of TABLE) to fill slots 9 and 36.
    walk_to(&kit.s, &kit.c, [sword_pos[0], 64.0, sword_pos[2]]).await;
    kit.s
        .until(
            &kit.c,
            25,
            "all 36 storage slots filled with wooden_swords",
            |st| {
                st.window_items
                    .get(w.inv(9) as usize)
                    .is_some_and(|s| s.name() == "wooden_sword")
                    && st
                        .window_items
                        .get(w.inv(36) as usize)
                        .is_some_and(|s| s.name() == "wooden_sword")
            },
        )
        .await;

    // Close crafting table -> all 36 slots are full of wooden_swords, so oak_log must drop as ItemEntity!
    let m = kit.c.mark();
    kit.close(&w).await;
    kit.s
        .until(&kit.c, 10, "oak_log ItemEntity dropped on close", |st| {
            !spawned_items(&st.events[m..])
                .into_iter()
                .filter(|(n, _)| n == "oak_log")
                .collect::<Vec<_>>()
                .is_empty()
        })
        .await;

    let drops = spawned_items(&kit.c.events_since(m));
    assert!(
        drops.iter().any(|(n, c)| n == "oak_log" && *c == 1),
        "expected 1x oak_log drop when inventory full, got {drops:?}"
    );
    kit.c.assert_healthy();
}

/// VANILLA: Breaking the crafting table block causes `CraftingMenu.stillValid`
/// (`AbstractContainerMenu.java:109-113`: `!level.getBlockState(pos).is(Blocks.CRAFTING_TABLE)`)
/// to return `false`, so `ServerPlayer.tick` calls `closeContainer()`, emitting
/// `ClientboundContainerClosePacket` and returning grid items.
/// EXPECT: When Player B mines the open crafting table (`CRAFTING_TABLE` strength
/// `2.5F` with `diamond_axe` speed `8.0` -> 10 ticks), Player A receives
/// `ContainerClose` and recovers `oak_log` in inventory.
/// DETECTS: Open crafting menu remaining valid after block removal or losing grid items.
#[tokio::test(start_paused = true)]
async fn breaking_crafting_table_while_open_closes_menu_and_returns_grid_items() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Crafter").await;
    let b = s.join("Breaker").await;
    s.fixture_inventory(&a, &[(9, "oak_log", 1)]).await;
    s.fixture_inventory(&b, &[(36, "diamond_axe", 1)]).await;

    let kit = Kit { s, c: a };
    let w = kit.open_table().await;
    kit.move_stack(&w, w.inv(9), w.cell(0)).await;

    b.move_to([1.5, 64.0, 2.0], true);
    b.send(out::set_carried_item(0));
    kit.s.tick(1).await;

    let m = kit.c.mark();
    b.send(out::player_action(out::START_DESTROY_BLOCK, TABLE, 3, 1));
    kit.s.tick(10).await;
    b.send(out::player_action(out::STOP_DESTROY_BLOCK, TABLE, 3, 2));

    kit.s
        .until(
            &kit.c,
            15,
            "table broken and A receives ContainerClose",
            |st| {
                st.block(TABLE) == Some(0)
                    && st.window.is_none()
                    && st.events[m..]
                        .iter()
                        .any(|e| matches!(e.pkt, Cb::ContainerClose { window } if window == w.id))
            },
        )
        .await;

    let has_log = {
        let st = kit.c.st();
        st.inventory
            .iter()
            .skip(9)
            .take(36)
            .any(|s| s.name() == "oak_log" && s.count == 1)
    };
    assert!(
        has_log,
        "oak_log must return to A's inventory when crafting table is broken"
    );
    kit.c.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `AbstractFurnaceBlockEntity.preRemoveSideEffects`
/// (`AbstractFurnaceBlockEntity.java:452-460`) calls `Containers.dropContents`
/// (`BlockEntity.java:306-312`) AND `getRecipesToAwardAndPopExperience`
/// (`AbstractFurnaceBlockEntity.java:412-437`) -> `ExperienceOrb.award`.
/// `iron_ingot_from_smelting_raw_iron.json` gives `0.7` XP per item; smelting
/// 2 `raw_iron` stores `1.4` XP (`floor(1.4) = 1` + fractional `0.4`).
/// EXPECT: Breaking a burning furnace with 2 smelted `iron_ingot`s, 2 remaining
/// `raw_iron`, and 1 `coal` still burning closes any open viewer (`ContainerClose`),
/// drops `iron_ingot` (`2`), `raw_iron` (`2`), and `furnace` (`1`), and spawns
/// at least one `experience_orb` entity.
/// DETECTS: Missing `preRemoveSideEffects` item drops, lost stored XP on furnace
/// break, or viewer remaining open after block destruction.
#[tokio::test(start_paused = true)]
async fn breaking_burning_furnace_closes_viewer_drops_contents_and_spawns_xp() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Smelter").await;
    let b = s.join("Miner").await;
    let kit = Kit { s, c: a };

    kit.place_block_item("furnace", FURNACE).await;
    kit.give(&[(9, "raw_iron", 4), (10, "coal", 1)]).await;
    kit.s
        .fixture_inventory(&b, &[(36, "diamond_pickaxe", 1)])
        .await;

    let w = kit.open_furnace().await;
    kit.move_stack(&w, w.inv(9), INGREDIENT).await;
    kit.move_stack(&w, w.inv(10), FUEL).await;

    // Wait for 2 raw_iron to finish smelting (2 * 200 = 400 ticks; coal burns 1600 ticks).
    kit.s
        .until(&kit.c, 430, "2 iron_ingots smelted in slot 2", |st| {
            st.window_items
                .get(RESULT as usize)
                .is_some_and(|s| s.name() == "iron_ingot" && s.count >= 2)
        })
        .await;

    walk_to(&kit.s, &b, [1.5, 64.0, 0.5]).await;
    b.send(out::set_carried_item(0));
    kit.s.tick(1).await;

    let m = kit.c.mark();
    // Furnace strength = 3.5F, diamond_pickaxe speed = 8.0 -> 8.0 / 3.5 / 30 = 0.07619/tick -> 14 ticks.
    b.send(out::player_action(out::START_DESTROY_BLOCK, FURNACE, 2, 1));
    kit.s.tick(15).await;
    b.send(out::player_action(out::STOP_DESTROY_BLOCK, FURNACE, 2, 2));

    let xp_kind = vanilla::entity_type("experience_orb");
    kit.s
        .until(
            &kit.c,
            15,
            "furnace broken, viewer closed, XP orb spawned",
            |st| {
                st.block(FURNACE) == Some(0)
                    && st.window.is_none()
                    && st.events[m..]
                        .iter()
                        .any(|e| matches!(e.pkt, Cb::ContainerClose { window } if window == w.id))
                    && st.events[m..]
                        .iter()
                        .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == xp_kind))
            },
        )
        .await;

    let ev = kit.c.events_since(m);
    let drops = spawned_items(&ev);
    let count_of = |name: &str| -> i32 {
        drops
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, c)| *c)
            .sum()
    };
    assert_eq!(
        count_of("iron_ingot"),
        2,
        "2 smelted iron_ingots must drop: {drops:?}"
    );
    assert_eq!(
        count_of("raw_iron"),
        2,
        "2 remaining raw_iron must drop: {drops:?}"
    );
    assert_eq!(
        count_of("furnace"),
        1,
        "broken furnace block must drop itself: {drops:?}"
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == xp_kind)),
        "smelted XP must spawn ExperienceOrb on break:\n{}",
        fmt_events(&ev)
    );
    kit.c.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: Two players opening the same `AbstractFurnaceBlockEntity` share the
/// underlying `Container` and `ContainerData`. Each `ServerPlayer.tick` calls
/// `containerMenu.broadcastChanges()`, syncing `ContainerSetSlot` and
/// `ContainerSetData` (`0=litTime, 1=litDuration, 2=cookProgress, 3=cookTotal`)
/// to all viewers.
/// EXPECT: When Player A inserts `2x cobblestone` and `1x coal`, Player B
/// observes the slots, `COOKING_TOTAL=200`, `LIT_TIME > 0`, `COOKING_PROGRESS`
/// advancing, and `stone` in slot 2 after 200 ticks; when Player B takes the
/// `stone` from slot 2, Player A observes slot 2 become empty.
/// DETECTS: Per-player furnace state copies instead of shared block entity state,
/// or missing `ContainerSetSlot` / `ContainerSetData` sync to secondary viewers.
#[tokio::test(start_paused = true)]
async fn multiple_viewers_share_furnace_slots_and_progress() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("ViewerA").await;
    let b = s.join("ViewerB").await;

    let kit_a = Kit { s, c: a };
    kit_a.place_block_item("furnace", FURNACE).await;
    kit_a.give(&[(9, "cobblestone", 2), (10, "coal", 1)]).await;

    let wa = kit_a.open_furnace().await;
    b.send(out::use_item_on(0, FURNACE, 1, [0.5, 1.0, 0.5], false, 1));
    kit_a
        .s
        .until(&b, 40, "ViewerB opens furnace", |st| {
            st.window.is_some() && st.window_items.len() == 39
        })
        .await;
    let wb_id = b.st().window.expect("B furnace window").0;

    kit_a.move_stack(&wa, wa.inv(9), INGREDIENT).await;
    kit_a.move_stack(&wa, wa.inv(10), FUEL).await;

    kit_a
        .s
        .until(&b, 20, "ViewerB sees furnace lit and input synced", |st| {
            st.window_items
                .get(INGREDIENT as usize)
                .is_some_and(|s| s.name() == "cobblestone" && s.count == 2)
                && st.window_data.get(&LIT_TIME).is_some_and(|&v| v > 0)
                && st.window_data.get(&COOKING_TOTAL) == Some(&200)
                && st
                    .window_data
                    .get(&COOKING_PROGRESS)
                    .is_some_and(|&v| v > 0)
        })
        .await;

    // Wait for first cobblestone -> stone completion on both clients.
    kit_a
        .s
        .until(&b, 210, "ViewerB sees smelted stone in slot 2", |st| {
            st.window_items
                .get(RESULT as usize)
                .is_some_and(|s| s.name() == "stone" && s.count == 1)
        })
        .await;
    assert_stack(
        "ViewerA sees stone in slot 2",
        &kit_a.slot(&wa, RESULT),
        "stone",
        1,
        "shared result slot",
    );

    // ViewerB takes the stone from slot 2; ViewerA must observe slot 2 cleared.
    let b_state = b.st().window_state;
    b.send(out::container_click(
        wb_id,
        b_state,
        RESULT,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    kit_a
        .s
        .until(
            &kit_a.c,
            10,
            "ViewerA sees slot 2 cleared after B takes result",
            |st| {
                st.window_items
                    .get(RESULT as usize)
                    .is_some_and(|s| s.is_empty())
            },
        )
        .await;

    kit_a.c.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `InventoryMenu.removed` (`InventoryMenu.java:92-98`) clears
/// `resultSlots` and calls `clearContainer(player, craftSlots)`, returning
/// 2x2 crafting grid items back to the player's inventory on
/// `ServerboundContainerClosePacket(0)` (`ServerPlayer.doCloseContainer`).
/// EXPECT: Placing `oak_log` in `InventoryMenu` slot 1 yields `4x oak_planks` in
/// slot 0; sending `container_close(0)` clears slots 0..=4 and returns `oak_log`
/// to inventory (`9..44`).
/// DETECTS: 2x2 inventory crafting grid persisting items across close instead of
/// returning them to inventory.
#[tokio::test(start_paused = true)]
async fn closing_inventory_menu_returns_2x2_grid_items_not_persisted() {
    let kit = Kit::new().await;
    kit.give(&[(9, "oak_log", 1)]).await;
    let inv = Win::inventory();
    kit.move_stack(&inv, inv.inv(9), inv.cell(0)).await;
    assert_stack(
        "result before closing InventoryMenu",
        &kit.slot(&inv, 0),
        "oak_planks",
        4,
        "precondition",
    );

    kit.close(&inv).await;
    kit.s.tick(1).await;

    let (items, cursor) = kit
        .resync(&inv)
        .await
        .expect("resync after closing InventoryMenu");
    assert!(cursor.is_empty(), "cursor must be empty");
    assert!(
        items[0].is_empty(),
        "result slot 0 must be cleared on close"
    );
    for cell in 1..=4 {
        assert!(
            items[cell].is_empty(),
            "2x2 grid slot {cell} must be empty after close, got {}",
            items[cell].show()
        );
    }
    let returned = items
        .iter()
        .skip(9)
        .take(36)
        .any(|s| s.name() == "oak_log" && s.count == 1);
    assert!(
        returned,
        "oak_log must return to player inventory after closing window 0"
    );
    kit.c.assert_healthy();
}
