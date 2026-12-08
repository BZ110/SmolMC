//! Hopper, dispenser, dropper, trapped chest, comparator-container, sponge,
//! cauldron, and water source-conversion parity tests derived from `unz/`.
//!
//! Sources (`unz/net/minecraft/...`):
//! - `world/level/block/entity/HopperBlockEntity.java`, `world/level/block/HopperBlock.java`
//! - `world/level/block/DispenserBlock.java`, `world/level/block/DropperBlock.java`
//! - `core/dispenser/DefaultDispenseItemBehavior.java`, `ProjectileDispenseBehavior.java`
//! - `world/level/block/TrappedChestBlock.java`, `world/level/block/entity/TrappedChestBlockEntity.java`
//! - `world/level/block/ComparatorBlock.java`, `world/inventory/AbstractContainerMenu.java`
//! - `world/level/block/SpongeBlock.java`
//! - `world/level/block/AbstractCauldronBlock.java`, `LayeredCauldronBlock.java`, `core/cauldron/CauldronInteractions.java`
//! - `world/level/material/WaterFluid.java`, `FlowingFluid.java`, `world/level/gamerules/GameRules.java`

use super::util::*;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec};
use crate::vanilla_likeness::vanilla;

async fn setup_controlled(item: &str) -> (Server, Client, i32) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Operator").await;
    if item != "hand" {
        s.fixture_inventory(&a, &[(36, item, 1)]).await;
    }
    let pos = a.position();
    let y = pos[1].floor() as i32;
    let stand = [pos[0].floor() + 0.5, f64::from(y), pos[2].floor() + 0.5];
    a.move_to(stand, true);
    s.tick(1).await;
    (s, a, y)
}

fn send_step(a: &Client, pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) {
    {
        a.st().position = Some(pos);
    }
    a.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, on_ground),
        out::client_tick_end(),
    ]);
}

fn assert_prop(a: &Client, pos: [i32; 3], block: &str, prop: &str) {
    let got = describe(block_at(a, pos));
    let has_property = got
        .strip_prefix(block)
        .and_then(|state| state.strip_prefix('['))
        .and_then(|properties| properties.strip_suffix(']'))
        .is_some_and(|properties| properties.split(',').any(|value| value == prop));
    assert!(
        has_property,
        "at {pos:?}: expected {block} with `{prop}`, got {got}"
    );
}

fn heard_block_sound(events: &[Event], name: &str) -> bool {
    let registered = vanilla::sound(name);
    let inline_name = format!("minecraft:{name}");
    events.iter().any(|event| {
        matches!(&event.pkt, Cb::Sound { sound, inline, source: SOURCE_BLOCKS, .. }
            if inline.as_deref().map_or(*sound == registered, |value| value == inline_name.as_str()))
    })
}

async fn place_block(
    s: &Server,
    a: &Client,
    item: &str,
    support: [i32; 3],
    face: u8,
    target: [i32; 3],
    seq: i32,
) {
    s.fixture_inventory(a, &[(36, item, 1)]).await;
    use_on(a, support, face, face_center(face), seq);
    s.until(a, 10, &format!("placed {item} at {target:?}"), |st| {
        st.block(target)
            .is_some_and(|id| describe(id).starts_with(item))
    })
    .await;
}

async fn open_menu(
    s: &Server,
    a: &Client,
    pos: [i32; 3],
    face: u8,
    menu_name: &str,
    expected_len: usize,
    seq: i32,
) -> i32 {
    let want_menu = vanilla::menu(menu_name);
    let mark = a.mark();
    use_on(a, pos, face, face_center(face), seq);
    s.until(a, 10, &format!("open {menu_name} at {pos:?}"), |st| {
        // Closing a screen from the client does not require a server echo.
        // Require a fresh OpenScreen and its own initial contents.
        let mut replies = st.events[mark..].iter();
        let opened = replies.find_map(|event| match &event.pkt {
            Cb::OpenScreen { window, menu, .. } if *menu == want_menu => Some(*window),
            _ => None,
        });
        opened.is_some_and(|opened| {
            st.window == Some((opened, want_menu))
                && replies.any(|event| {
                    matches!(&event.pkt, Cb::ContainerContent { window, items, .. }
                        if *window == opened && items.len() == expected_len)
                })
        })
    })
    .await;
    a.st().window.expect("open window").0
}

async fn close_menu(s: &Server, a: &Client, window: i32) {
    a.send(out::container_close(window));
    s.settle().await;
    s.tick(1).await;
}

async fn click_slot(s: &Server, a: &Client, window: i32, slot: i16) {
    let state = a.st().window_state;
    a.send(out::container_click(
        window,
        state,
        slot,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    s.settle().await;
    s.tick(1).await;
}

async fn move_stack_in_menu(s: &Server, a: &Client, window: i32, from_slot: i16, to_slot: i16) {
    click_slot(s, a, window, from_slot).await;
    click_slot(s, a, window, to_slot).await;
}

// ============================================================================
// 1. Hoppers (`HopperBlockEntity.java`, `HopperBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/entity/HopperBlockEntity.java` (`MOVE_ITEM_SPEED = 8`,
/// `pushItemsTick`, `tryMoveItems`, `ejectItems`, `setCooldown(8)`):
/// when unpowered (`enabled=true`), a hopper transfers 1 item into an attached
/// container in its `facing` direction and enters an 8-tick transfer cooldown.
/// EXPECT: a `hopper[facing=east]` loaded with 3 `stone` pushes 1 item into the
///   adjacent `chest` at `[3, y, 0]`, waits 8 ticks (still 1 item at +7 ticks),
///   pushes the 2nd at +8 ticks, and the 3rd by +16 ticks.
/// DETECTS: instant stack dumping, wrong cooldown (`!= 8` ticks), or broken push into chest.
#[tokio::test(start_paused = true)]
async fn hopper_pushes_one_item_per_8_ticks_into_adjacent_chest() {
    let (s, a, y) = setup_controlled("hand").await;
    let hopper = [2, y, 0];
    let chest = [3, y, 0];

    // Use a temporary stone at [3, y, 0] to orient hopper[facing=east], then replace with chest.
    s.fixture_block(chest, "stone", &[]).await;
    place_block(&s, &a, "hopper", chest, WEST, hopper, 1).await;
    assert_prop(&a, hopper, "hopper", "facing=east");
    assert_prop(&a, hopper, "hopper", "enabled=true");
    s.fixture_block(chest, "air", &[]).await;
    place_block(&s, &a, "chest", [3, y - 1, 0], UP, chest, 2).await;

    // Give 3 stone in main inventory slot 9 -> HopperMenu slot 5 (5 hopper slots + 0..36 inv).
    s.fixture_inventory(&a, &[(9, "stone", 3)]).await;
    let hw = open_menu(&s, &a, hopper, UP, "hopper", 41, 3).await;
    move_stack_in_menu(&s, &a, hw, 5, 0).await;
    close_menu(&s, &a, hw).await;

    // Wait for first item to land in chest, then measure exact 8-tick cadence for item #2.
    let cw = open_menu(&s, &a, chest, UP, "generic_9x3", 63, 4).await;
    s.until(&a, 10, "first stone pushed into chest", |st| {
        st.window_items
            .first()
            .is_some_and(|i| i.name() == "stone" && i.count >= 1)
    })
    .await;
    let count_at_first = a.st().window_items[0].count;
    assert_eq!(
        count_at_first, 1,
        "hopper must push only 1 item per cooldown cycle"
    );

    s.tick(7).await;
    assert_eq!(
        a.st().window_items[0].count,
        1,
        "hopper must remain on 8-tick cooldown through tick +7"
    );
    s.tick(1).await;
    assert_eq!(
        a.st().window_items[0].count,
        2,
        "hopper must push 2nd item on tick +8 (`MOVE_ITEM_SPEED = 8`)"
    );
    s.tick(8).await;
    assert_eq!(
        a.st().window_items[0].count,
        3,
        "hopper must push 3rd item on tick +16"
    );
    close_menu(&s, &a, cw).await;

    // Confirm hopper is now empty.
    let _hw2 = open_menu(&s, &a, hopper, UP, "hopper", 41, 5).await;
    assert!(
        a.st().window_items[0].is_empty(),
        "hopper slot 0 should be empty"
    );
    a.assert_healthy();
}

/// VANILLA: `HopperBlockEntity.java` (`suckInItems`, `getSourceContainer` at `y + 1.0`,
/// `tryTakeInItemFromSlot`, `setCooldown(8)`):
/// an enabled hopper pulls 1 item per 8 ticks from a container directly above it.
/// EXPECT: a `hopper` at `[2, y, 0]` pulls 3 `cobblestone` from a `chest` at
///   `[2, y + 1, 0]` one item per 8 ticks until the chest is empty and hopper holds 3.
/// DETECTS: missing upward pull (`suckInItems`), pulling whole stack at once, or wrong interval.
#[tokio::test(start_paused = true)]
async fn hopper_pulls_one_item_per_8_ticks_from_chest_above() {
    let (s, a, y) = setup_controlled("hand").await;
    let hopper = [2, y, 0];
    let upper_chest = [2, y + 1, 0];

    place_block(&s, &a, "hopper", [2, y - 1, 0], UP, hopper, 1).await;
    // Place upper chest by sneaking or clicking stone adjacent to [2, y+1, 0].
    s.fixture_block([3, y + 1, 0], "stone", &[]).await;
    place_block(&s, &a, "chest", [3, y + 1, 0], WEST, upper_chest, 2).await;
    s.fixture_block([3, y + 1, 0], "air", &[]).await;

    s.fixture_inventory(&a, &[(9, "cobblestone", 3)]).await;
    let cw = open_menu(&s, &a, upper_chest, WEST, "generic_9x3", 63, 3).await;
    move_stack_in_menu(&s, &a, cw, 27, 0).await;
    close_menu(&s, &a, cw).await;

    let hw = open_menu(&s, &a, hopper, WEST, "hopper", 41, 4).await;
    s.until(&a, 10, "hopper pulled 1st cobblestone", |st| {
        st.window_items
            .first()
            .is_some_and(|i| i.name() == "cobblestone" && i.count >= 1)
    })
    .await;
    assert_eq!(a.st().window_items[0].count, 1);

    s.tick(7).await;
    assert_eq!(
        a.st().window_items[0].count,
        1,
        "must wait full 8 ticks before 2nd pull"
    );
    s.tick(1).await;
    assert_eq!(
        a.st().window_items[0].count,
        2,
        "2nd item pulled on tick +8"
    );
    s.tick(8).await;
    assert_eq!(
        a.st().window_items[0].count,
        3,
        "3rd item pulled on tick +16"
    );
    close_menu(&s, &a, hw).await;

    let _cw2 = open_menu(&s, &a, upper_chest, WEST, "generic_9x3", 63, 5).await;
    assert!(
        a.st().window_items[0].is_empty(),
        "upper chest should be emptied"
    );
    a.assert_healthy();
}

/// VANILLA: `HopperBlock.java` (`checkPoweredState`: `shouldBeOn = !level.hasNeighborSignal(pos)`,
/// sets `ENABLED = false`) + `HopperBlockEntity.java` (`tryMoveItems`: requires `ENABLED == true`).
/// EXPECT: powering an adjacent `lever` sets `hopper[enabled=false]` and blocks item transfer
///   for 20 ticks; turning the lever off restores `enabled=true` and resumes transfer into chest.
/// DETECTS: hopper ignoring redstone power (`enabled=false`) or failing to resume on unpower.
#[tokio::test(start_paused = true)]
async fn powered_hopper_sets_enabled_false_and_stops_transfer() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [1, y, 0];
    let hopper = [2, y, 0];
    let chest = [3, y, 0];

    s.fixture_block(chest, "stone", &[]).await;
    place_block(&s, &a, "hopper", chest, WEST, hopper, 1).await;
    s.fixture_block(chest, "air", &[]).await;
    place_block(&s, &a, "chest", [3, y - 1, 0], UP, chest, 2).await;

    s.fixture_block([1, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;

    // Power lever BEFORE putting items in hopper so none leak prematurely.
    use_on(&a, lever, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, hopper, "hopper", "enabled=false");

    s.fixture_inventory(&a, &[(9, "stone", 2)]).await;
    let hw = open_menu(&s, &a, hopper, UP, "hopper", 41, 4).await;
    move_stack_in_menu(&s, &a, hw, 5, 0).await;
    close_menu(&s, &a, hw).await;

    s.tick(20).await;
    let cw = open_menu(&s, &a, chest, UP, "generic_9x3", 63, 5).await;
    assert!(
        a.st().window_items[0].is_empty(),
        "powered hopper must not transfer items"
    );
    close_menu(&s, &a, cw).await;

    // Unpower lever -> hopper resumes and transfers both stone.
    use_on(&a, lever, UP, face_center(UP), 6);
    s.settle().await;
    s.tick(20).await;
    assert_prop(&a, hopper, "hopper", "enabled=true");

    let _cw2 = open_menu(&s, &a, chest, UP, "generic_9x3", 63, 7).await;
    assert_eq!(
        (a.st().window_items[0].name(), a.st().window_items[0].count),
        ("stone", 2),
        "unpowered hopper must resume transferring into chest"
    );
    a.assert_healthy();
}

// ============================================================================
// 2. Dispensers & Droppers (`DispenserBlock.java`, `DropperBlock.java`)
// ============================================================================

/// VANILLA: `DispenserBlock.java` (`TRIGGER_DURATION = 4`, `scheduleTick(pos, this, 4)`) +
/// `ProjectileDispenseBehavior.java` (`playSound` emits `LevelEvent(1002)`, `execute` spawns
/// `Projectile` via `ArrowItem.asProjectile` with `power = 1.1F` along `FACING`).
/// EXPECT: powering a `dispenser[facing=east]` holding `arrow`s sets `triggered=true`,
///   spawns nothing through tick 3, and on tick 4 emits `Cb::AddEntity` (`arrow`)
///   moving eastward (`vel[0] > 0.3`) plus `LevelEvent(1002)`.
/// DETECTS: dispenser dropping arrows as item entities, wrong 4-tick delay, or missing sound event.
#[tokio::test(start_paused = true)]
async fn dispenser_shoots_arrow_projectile_at_tick_4() {
    let (s, a, y) = setup_controlled("hand").await;
    let dispenser = [2, y, 0];
    let lever = [1, y, 0];

    // Stand east of [2, y, 0] looking west so DispenserBlock places with facing=east.
    send_step(&a, [4.5, f64::from(y), 0.5], 90.0, 0.0, true);
    s.tick(1).await;
    place_block(&s, &a, "dispenser", [2, y - 1, 0], UP, dispenser, 1).await;
    assert_prop(&a, dispenser, "dispenser", "facing=east");

    send_step(&a, [0.5, f64::from(y), 0.5], -90.0, 0.0, true);
    s.fixture_block([1, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;

    s.fixture_inventory(&a, &[(9, "arrow", 2)]).await;
    let dw = open_menu(&s, &a, dispenser, UP, "generic_3x3", 45, 2).await;
    move_stack_in_menu(&s, &a, dw, 9, 0).await;
    close_menu(&s, &a, dw).await;

    let mark = a.mark();
    use_on(&a, lever, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, dispenser, "dispenser", "triggered=true");

    s.tick(2).await;
    let arrow_kind = vanilla::entity_type("arrow");
    assert!(
        !a.events_since(mark)
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind)),
        "dispenser must not fire before TRIGGER_DURATION=4"
    );

    s.tick(1).await;
    let ev = a.events_since(mark);
    let arrows: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { kind, pos, vel, .. } if kind == arrow_kind => Some((pos, vel)),
            _ => None,
        })
        .collect();
    assert_eq!(
        arrows.len(),
        1,
        "expected 1 arrow projectile:\n{}",
        show(&ev)
    );
    assert!(
        arrows[0].1[0] > 0.3,
        "east-facing dispenser must shoot arrow +X: vel={:?}",
        arrows[0].1
    );
    assert!(
        !level_events(&ev, 1002).is_empty(),
        "expected LevelEvent 1002 (dispenser projectile launch):\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `DispenserBlock.java` + `DefaultDispenseItemBehavior.java`:
/// non-special items (`stone`) spawn an `ItemEntity` at `getDispensePosition`,
/// emit `LevelEvent(1000)` (`SOUND_DISPENSER_DISPENSE`) and `LevelEvent(2000)` (`PARTICLES_SHOOT`).
/// EXPECT: powering `dispenser[facing=east]` holding `stone` spawns 1 `stone` `ItemEntity`
///   at tick 4 and emits `LevelEvent(1000)` and `LevelEvent(2000)`.
/// DETECTS: dispenser failing to drop default items or omitting dispense level events.
#[tokio::test(start_paused = true)]
async fn dispenser_drops_stone_as_item_entity_with_level_events() {
    let (s, a, y) = setup_controlled("hand").await;
    let dispenser = [2, y, 0];
    let lever = [1, y, 0];

    send_step(&a, [4.5, f64::from(y), 0.5], 90.0, 0.0, true);
    s.tick(1).await;
    place_block(&s, &a, "dispenser", [2, y - 1, 0], UP, dispenser, 1).await;
    assert_prop(&a, dispenser, "dispenser", "facing=east");

    send_step(&a, [0.5, f64::from(y), 0.5], -90.0, 0.0, true);
    s.fixture_block([1, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;

    s.fixture_inventory(&a, &[(9, "stone", 2)]).await;
    let dw = open_menu(&s, &a, dispenser, UP, "generic_3x3", 45, 2).await;
    move_stack_in_menu(&s, &a, dw, 9, 0).await;
    close_menu(&s, &a, dw).await;

    let mark = a.mark();
    use_on(&a, lever, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(4).await;

    let ev = a.events_since(mark);
    let drops = item_drops(&ev);
    assert_eq!(drops.len(), 1, "expected 1 item drop:\n{}", show(&ev));
    assert_eq!(drops[0].3, Some(("stone".to_string(), 1)));
    assert!(
        !level_events(&ev, 1000).is_empty(),
        "expected LevelEvent 1000 (dispenser dispense):\n{}",
        show(&ev)
    );
    assert!(
        !level_events(&ev, 2000).is_empty(),
        "expected LevelEvent 2000 (dispenser smoke):\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `DropperBlock.java` (`getDispenseMethod` always returns `DefaultDispenseItemBehavior`,
/// never firing projectiles; `dispenseFrom` checks `HopperBlockEntity.getContainerAt` in front
/// and inserts directly via `HopperBlockEntity.addItem` if a container is present, otherwise
/// spawns an `ItemEntity`).
/// EXPECT: (1) `dropper[facing=east]` into air drops `arrow` as `ItemEntity` (not projectile);
///   (2) with a `chest` at `[3, y, 0]`, `dropper` pushes 1 `stone` directly into the chest
///   without spawning any `ItemEntity`.
/// DETECTS: dropper shooting arrows like a dispenser or failing to push into facing chest.
#[tokio::test(start_paused = true)]
async fn dropper_drops_item_into_air_and_pushes_directly_into_facing_chest() {
    let (s, a, y) = setup_controlled("hand").await;
    let dropper = [2, y, 0];
    let chest = [3, y, 0];
    let lever = [1, y, 0];

    send_step(&a, [4.5, f64::from(y), 0.5], 90.0, 0.0, true);
    s.tick(1).await;
    place_block(&s, &a, "dropper", [2, y - 1, 0], UP, dropper, 1).await;
    assert_prop(&a, dropper, "dropper", "facing=east");

    send_step(&a, [0.5, f64::from(y), 0.5], -90.0, 0.0, true);
    s.fixture_block([1, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;

    // Part 1: Dropper into air drops `arrow` as an ItemEntity (never shoots).
    s.fixture_inventory(&a, &[(9, "arrow", 1)]).await;
    let dw = open_menu(&s, &a, dropper, UP, "generic_3x3", 45, 2).await;
    move_stack_in_menu(&s, &a, dw, 9, 0).await;
    close_menu(&s, &a, dw).await;

    let mark1 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(4).await;
    let ev1 = a.events_since(mark1);
    assert!(
        !ev1.iter().any(
            |e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("arrow"))
        ),
        "dropper must NEVER shoot arrow projectiles"
    );
    let drops1 = item_drops(&ev1);
    assert_eq!(drops1.len(), 1, "dropper must spawn 1 ItemEntity into air");
    assert_eq!(drops1[0].3, Some(("arrow".to_string(), 1)));

    // Reset lever OFF.
    use_on(&a, lever, UP, face_center(UP), 4);
    s.settle().await;
    s.tick(1).await;

    // Part 2: Place chest at [3, y, 0] and load dropper with 1 stone -> pushes directly into chest.
    place_block(&s, &a, "chest", [3, y - 1, 0], UP, chest, 5).await;
    s.fixture_inventory(&a, &[(9, "stone", 1)]).await;
    let dw2 = open_menu(&s, &a, dropper, UP, "generic_3x3", 45, 6).await;
    move_stack_in_menu(&s, &a, dw2, 9, 0).await;
    close_menu(&s, &a, dw2).await;

    let mark2 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 7);
    s.settle().await;
    s.tick(4).await;
    let ev2 = a.events_since(mark2);
    assert!(
        item_drops(&ev2).is_empty(),
        "dropper facing a chest must NOT spawn an ItemEntity:\n{}",
        show(&ev2)
    );

    let _cw = open_menu(&s, &a, chest, UP, "generic_9x3", 63, 8).await;
    assert_eq!(
        (a.st().window_items[0].name(), a.st().window_items[0].count),
        ("stone", 1),
        "dropper must insert 1 stone directly into facing chest"
    );
    a.assert_healthy();
}

// ============================================================================
// 3. Trapped Chest & Comparator (`TrappedChestBlock.java`, `ComparatorBlock.java`)
// ============================================================================

/// VANILLA: `TrappedChestBlock.java` (`isSignalSource = true`, `ownSignal = clamp(getOpenCount, 0, 15)`) +
/// `TrappedChestBlockEntity.java` (`signalOpenCount` updates neighbors on `pos` and `pos.below()`):
/// opening a `trapped_chest` outputs redstone signal equal to active opener count (`0 -> 1 -> 2 -> 1 -> 0`),
/// toggling adjacent `redstone_wire` and `redstone_lamp`, whereas a regular `chest` outputs `0`.
/// EXPECT: 1 opener -> wire `power=1`, lamp `lit=true`; 2 openers -> wire `power=2`;
///   both close -> wire `power=0`, lamp `lit=false` after 4 ticks; regular `chest` keeps wire `power=0`.
/// DETECTS: trapped chest emitting 0 or fixed 15 instead of opener count, or regular chest emitting signal.
#[tokio::test(start_paused = true)]
async fn trapped_chest_outputs_signal_equal_to_opener_count_unlike_regular_chest() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("OpenerA").await;
    let b = s.join("OpenerB").await;
    let y = a.position()[1].floor() as i32;
    a.move_to([0.5, f64::from(y), 0.5], true);
    b.move_to([0.5, f64::from(y), 2.5], true);
    s.tick(1).await;

    let trapped = [2, y, 0];
    let trap_wire = [3, y, 0];
    let trap_lamp = [2, y, 1];
    let regular = [2, y, 3];
    let reg_wire = [3, y, 3];
    let reg_lamp = [2, y, 4];

    s.fixture_block([3, y - 1, 0], "stone", &[]).await;
    s.fixture_block([3, y - 1, 3], "stone", &[]).await;
    place_block(&s, &a, "trapped_chest", [2, y - 1, 0], UP, trapped, 1).await;
    s.fixture_block(trap_wire, "redstone_wire", &[("power", "0")])
        .await;
    s.fixture_block(trap_lamp, "redstone_lamp", &[("lit", "false")])
        .await;

    place_block(&s, &a, "chest", [2, y - 1, 3], UP, regular, 2).await;
    s.fixture_block(reg_wire, "redstone_wire", &[("power", "0")])
        .await;
    s.fixture_block(reg_lamp, "redstone_lamp", &[("lit", "false")])
        .await;
    s.tick(1).await;

    // 1st opener opens trapped_chest -> power=1, lamp lit=true.
    let wa = open_menu(&s, &a, trapped, UP, "generic_9x3", 63, 3).await;
    s.tick(1).await;
    assert_prop(&a, trap_wire, "redstone_wire", "power=1");
    assert_prop(&a, trap_lamp, "redstone_lamp", "lit=true");

    // 2nd opener opens trapped_chest -> power=2.
    let wb = open_menu(&s, &b, trapped, UP, "generic_9x3", 63, 1).await;
    s.tick(1).await;
    assert_prop(&a, trap_wire, "redstone_wire", "power=2");

    // Opener A closes -> power=1, lamp stays lit.
    close_menu(&s, &a, wa).await;
    assert_prop(&a, trap_wire, "redstone_wire", "power=1");
    assert_prop(&a, trap_lamp, "redstone_lamp", "lit=true");

    // Opener B closes -> power=0, lamp turns off after 4 ticks (RedstoneLampBlock).
    close_menu(&s, &b, wb).await;
    assert_prop(&a, trap_wire, "redstone_wire", "power=0");
    s.tick(4).await;
    assert_prop(&a, trap_lamp, "redstone_lamp", "lit=false");

    // Regular chest opened by B -> adjacent wire stays power=0 and lamp stays lit=false.
    let _wreg = open_menu(&s, &b, regular, UP, "generic_9x3", 63, 2).await;
    s.tick(2).await;
    assert_prop(&a, reg_wire, "redstone_wire", "power=0");
    assert_prop(&a, reg_lamp, "redstone_lamp", "lit=false");
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ComparatorBlock.java` (`getInputSignal`: reads `getAnalogOutputSignal`) +
/// `AbstractContainerMenu.getRedstoneSignalFromContainer`:
/// `Mth.lerpDiscrete(totalPercent, 0, 15)` (`0` when empty, `floor(totalPercent * 14) + 1` when > 0).
/// For a 27-slot single chest:
/// - empty: `0`
/// - 1 `stone`: `totalPercent = (1/64)/27` -> `floor(0.0081) + 1 = 1`
/// - 2 full stacks of 64 `stone`: `totalPercent = 2/27` -> `floor(28/27) + 1 = 2`
/// - full chest (27 stacks of 64 `stone`): `totalPercent = 1.0` -> `floor(14) + 1 = 15`.
/// EXPECT: comparator output wire reads `0`, then `1`, then `2`, then `15`.
/// DETECTS: comparator ignoring container fullness or using wrong `lerpDiscrete` scaling.
#[tokio::test(start_paused = true)]
async fn comparator_reads_container_signal_from_chest_fill_level() {
    let (s, a, y) = setup_controlled("hand").await;
    let chest = [2, y, 0];
    let comp = [3, y, 0];
    let out_wire = [4, y, 0];

    s.fixture_block([3, y - 1, 0], "stone", &[]).await;
    s.fixture_block([4, y - 1, 0], "stone", &[]).await;
    place_block(&s, &a, "chest", [2, y - 1, 0], UP, chest, 1).await;
    // Comparator facing=west: back is WEST (chest at x=2), front is EAST (out_wire at x=4).
    s.fixture_block(
        comp,
        "comparator",
        &[
            ("facing", "west"),
            ("mode", "compare"),
            ("powered", "false"),
        ],
    )
    .await;
    s.fixture_block(
        out_wire,
        "redstone_wire",
        &[("west", "side"), ("power", "0")],
    )
    .await;
    s.tick(3).await;

    // Empty chest -> 0.
    assert_prop(&a, comp, "comparator", "powered=false");
    assert_prop(&a, out_wire, "redstone_wire", "power=0");

    // 1 item in chest -> signal 1.
    s.fixture_inventory(&a, &[(9, "stone", 1)]).await;
    let cw = open_menu(&s, &a, chest, UP, "generic_9x3", 63, 2).await;
    move_stack_in_menu(&s, &a, cw, 27, 0).await;
    s.tick(3).await;
    assert_prop(&a, comp, "comparator", "powered=true");
    assert_prop(&a, out_wire, "redstone_wire", "power=1");
    close_menu(&s, &a, cw).await;

    // 2 full stacks (128 stone) -> floor((2/27)*14) + 1 = 2.
    s.fixture_inventory(&a, &[(9, "stone", 63), (10, "stone", 64)])
        .await;
    let cw2 = open_menu(&s, &a, chest, UP, "generic_9x3", 63, 3).await;
    move_stack_in_menu(&s, &a, cw2, 27, 0).await; // tops slot 0 to 64
    move_stack_in_menu(&s, &a, cw2, 28, 1).await; // fills slot 1 to 64
    s.tick(3).await;
    assert_prop(&a, out_wire, "redstone_wire", "power=2");
    close_menu(&s, &a, cw2).await;

    // Fill remaining 25 chest slots (slots 2..27) with 64 stone -> total 27/27 -> signal 15.
    let inv_slots: Vec<(usize, &str, i32)> = (9..34).map(|i| (i, "stone", 64)).collect();
    s.fixture_inventory(&a, &inv_slots).await;
    let cw3 = open_menu(&s, &a, chest, UP, "generic_9x3", 63, 4).await;
    for i in 0..25i16 {
        move_stack_in_menu(&s, &a, cw3, 27 + i, 2 + i).await;
    }
    s.tick(3).await;
    assert_prop(&a, out_wire, "redstone_wire", "power=15");
    a.assert_healthy();
}

// ============================================================================
// 4. Sponge (`SpongeBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/SpongeBlock.java` (`onPlace` -> `tryAbsorbWater` ->
/// `removeWaterBreadthFirstSearch`, `MAX_DEPTH = 6`, `MAX_COUNT = 64`):
/// placing `sponge` absorbs contiguous water blocks, replaces `sponge` with `wet_sponge`,
/// and plays `SoundEvents.SPONGE_ABSORB` (`minecraft:block.sponge.absorb`, `SoundSource.BLOCKS`).
/// EXPECT: placing `sponge` inside a 5x5 water pool removes all 24 surrounding contiguous
///   water cells, converts the sponge to `wet_sponge`, emits `block.sponge.absorb`, and
///   leaves a disconnected water cell behind a stone wall untouched.
/// DETECTS: sponge failing to absorb, missing `wet_sponge` conversion, or absorbing across walls.
#[tokio::test(start_paused = true)]
async fn sponge_absorbs_contiguous_water_and_becomes_wet_sponge() {
    let (s, a, y) = setup_controlled("sponge").await;
    // Build stone floor & border around x=1..=7, z=-3..=3 (inner 5x5 water at x=2..=6, z=-2..=2).
    for x in 1..=7 {
        for z in -3..=3 {
            s.fixture_block([x, y - 1, z], "stone", &[]).await;
            if x == 1 || x == 7 || z == -3 || z == 3 {
                s.fixture_block([x, y, z], "stone", &[]).await;
            } else {
                s.fixture_block([x, y, z], "water", &[("level", "0")]).await;
            }
        }
    }
    // Isolated water outside the stone wall at [8, y, 0].
    s.fixture_block([8, y - 1, 0], "stone", &[]).await;
    s.fixture_block([8, y, 0], "water", &[("level", "0")]).await;
    s.tick(1).await;

    let center = [4, y, 0];
    let mark = a.mark();
    use_on(&a, [4, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;

    assert_eq!(block_at(&a, center), vanilla::default_state("wet_sponge"));
    for x in 2..=6 {
        for z in -2..=2 {
            if [x, y, z] != center {
                assert_eq!(
                    block_at(&a, [x, y, z]),
                    vanilla::default_state("air"),
                    "contiguous water at [{x}, {y}, {z}] should be absorbed"
                );
            }
        }
    }
    assert_eq!(
        block_at(&a, [8, y, 0]),
        vanilla::state("water", &[("level", "0")]),
        "disconnected water beyond stone wall must remain untouched"
    );
    let ev = a.events_since(mark);
    assert!(
        heard_block_sound(&ev, "block.sponge.absorb"),
        "expected block.sponge.absorb sound:\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `SpongeBlock.java` (`MAX_DEPTH = 6`, `MAX_COUNT = 64`):
/// `BlockPos.breadthFirstTraversal(startPos, 6, 65, ...)` stops at Manhattan distance 6.
/// EXPECT: in a 1-wide water channel extending east (`x = 3..=10`), placing `sponge` at
///   `[2, y, 0]` absorbs distances 1..=6 (`x = 3..=8`) to `air` while leaving distance 7+
///   (`x = 9..=10`) as `water`.
/// DETECTS: unlimited sponge flood-fill ignoring `MAX_DEPTH = 6`.
#[tokio::test(start_paused = true)]
async fn sponge_respects_max_depth_6_along_water_channel() {
    let (s, a, y) = setup_controlled("sponge").await;
    // Stone-lined 1-wide east channel at z=0, x=2..=10.
    for x in 1..=11 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
        s.fixture_block([x, y, -1], "stone", &[]).await;
        s.fixture_block([x, y, 1], "stone", &[]).await;
    }
    s.fixture_block([1, y, 0], "stone", &[]).await;
    s.fixture_block([11, y, 0], "stone", &[]).await;
    for x in 3..=10 {
        s.fixture_block([x, y, 0], "water", &[("level", "0")]).await;
    }
    s.tick(1).await;

    let sponge_pos = [2, y, 0];
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    // Observe the neighbor changes after the chunk broadcast and before refill.
    s.tick(1).await;
    assert_eq!(
        block_at(&a, sponge_pos),
        vanilla::default_state("wet_sponge")
    );
    for x in 3..=8 {
        assert_eq!(
            block_at(&a, [x, y, 0]),
            vanilla::default_state("air"),
            "distance {} <= 6 at x={x} should be absorbed",
            x - 2
        );
    }
    assert_eq!(
        block_at(&a, [9, y, 0]),
        vanilla::state("water", &[("level", "0")]),
        "distance 7 (> MAX_DEPTH=6) at x=9 must NOT be absorbed"
    );
    assert_eq!(
        block_at(&a, [10, y, 0]),
        vanilla::state("water", &[("level", "0")]),
        "distance 8 (> MAX_DEPTH=6) at x=10 must NOT be absorbed"
    );
    a.assert_healthy();
}

// ============================================================================
// 5. Cauldrons (`AbstractCauldronBlock.java`, `LayeredCauldronBlock.java`, `CauldronInteractions.java`)
// ============================================================================

/// VANILLA: `CauldronInteractions.java`:
/// - `water_bucket` on `cauldron` -> `water_cauldron[level=3]`, returns `bucket`, sound `item.bucket.empty`.
/// - `glass_bottle` on `water_cauldron` -> lowers fill level (`3 -> 2 -> 1 -> cauldron`), returns water `potion`, sound `item.bottle.fill`.
/// - `lava_bucket` on `cauldron` -> `lava_cauldron`, returns `bucket`, sound `item.bucket.empty_lava`.
/// - `bucket` on `lava_cauldron` -> `cauldron`, returns `lava_bucket`, sound `item.bucket.fill_lava`.
/// EXPECT: all cauldron transitions, item exchanges, and sounds match vanilla.
/// DETECTS: broken cauldron state levels, missing bottle/bucket return items, or missing sounds.
#[tokio::test(start_paused = true)]
async fn cauldron_water_bottle_and_lava_bucket_interactions() {
    let (s, a, y) = setup_controlled("hand").await;
    let cpos = [2, y, 0];
    s.fixture_block(cpos, "cauldron", &[]).await;
    s.tick(1).await;

    // 1. water_bucket -> water_cauldron[level=3] + empty bucket
    s.fixture_inventory(&a, &[(36, "water_bucket", 1)]).await;
    let m1 = a.mark();
    use_on(&a, cpos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, cpos),
        vanilla::state("water_cauldron", &[("level", "3")])
    );
    assert_eq!((held(&a).name(), held(&a).count), ("bucket", 1));
    assert!(
        heard_block_sound(&a.events_since(m1), "item.bucket.empty"),
        "expected item.bucket.empty"
    );

    // 2. glass_bottle -> water_cauldron[level=2] + potion (water)
    s.fixture_inventory(&a, &[(36, "glass_bottle", 1)]).await;
    let m2 = a.mark();
    use_on(&a, cpos, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, cpos),
        vanilla::state("water_cauldron", &[("level", "2")])
    );
    assert_eq!((held(&a).name(), held(&a).count), ("potion", 1));
    assert!(
        heard_block_sound(&a.events_since(m2), "item.bottle.fill"),
        "expected item.bottle.fill"
    );

    // Drain remaining 2 levels -> level 1 -> empty cauldron.
    s.fixture_inventory(&a, &[(36, "glass_bottle", 2)]).await;
    use_on(&a, cpos, UP, face_center(UP), 3);
    s.settle().await;
    assert_eq!(
        block_at(&a, cpos),
        vanilla::state("water_cauldron", &[("level", "1")])
    );
    use_on(&a, cpos, UP, face_center(UP), 4);
    s.settle().await;
    assert_eq!(block_at(&a, cpos), vanilla::default_state("cauldron"));

    // 3. lava_bucket -> lava_cauldron + bucket, then empty bucket -> cauldron + lava_bucket.
    s.fixture_inventory(&a, &[(36, "lava_bucket", 1)]).await;
    let m3 = a.mark();
    use_on(&a, cpos, UP, face_center(UP), 5);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(block_at(&a, cpos), vanilla::default_state("lava_cauldron"));
    assert_eq!((held(&a).name(), held(&a).count), ("bucket", 1));
    assert!(
        heard_block_sound(&a.events_since(m3), "item.bucket.empty_lava"),
        "expected item.bucket.empty_lava"
    );

    let m4 = a.mark();
    use_on(&a, cpos, UP, face_center(UP), 6);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(block_at(&a, cpos), vanilla::default_state("cauldron"));
    assert_eq!((held(&a).name(), held(&a).count), ("lava_bucket", 1));
    assert!(heard_block_sound(
        &a.events_since(m4),
        "item.bucket.fill_lava"
    ));
    a.assert_healthy();
}

/// VANILLA: `LayeredCauldronBlock.java` (`entityInside`: when `entity.isOnFire()`, calls
/// `handleEntityOnFireInside` -> `lowerFillLevel` (`level=3 -> level=2`) and
/// `effectApplier.apply(InsideBlockEffectType.EXTINGUISH)`).
/// EXPECT: a player ignited in `lava` who steps into `water_cauldron[level=3]` has their
///   on-fire shared flag (metadata index 0 bit 0) cleared within 3 ticks and the cauldron
///   drops to `water_cauldron[level=2]`.
/// DETECTS: water cauldron failing to extinguish burning players or not consuming 1 water level.
#[tokio::test(start_paused = true)]
async fn water_cauldron_extinguishes_burning_player_and_lowers_level() {
    let (s, a, y) = setup_controlled("hand").await;
    // Lava pit at [0, y - 1, 0] and full water_cauldron at [0, y, 3].
    s.fixture_block([0, y - 1, 0], "lava", &[("level", "0")])
        .await;
    s.fixture_block([0, y, 3], "water_cauldron", &[("level", "3")])
        .await;
    s.tick(2).await;

    // Step into lava to ignite player.
    let ignite_mark = a.mark();
    send_step(&a, [0.5, f64::from(y - 1), 0.5], 0.0, 0.0, true);
    s.tick(2).await;
    let ignited = a.events_since(ignite_mark).iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == a.entity()
                && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 1 != 0))
        )
    });
    assert!(ignited, "player must be on fire after entering lava");

    // Leave the lava, clear the full-height rim, then descend inside the cauldron.
    send_step(&a, [0.5, f64::from(y), 1.5], 0.0, 0.0, true);
    s.tick(1).await;
    let ext_mark = a.mark();
    send_step(&a, [0.5, f64::from(y) + 1.25, 3.5], 0.0, 0.0, false);
    s.settle().await;
    s.tick(1).await;
    send_step(&a, [0.5, f64::from(y) + 0.25, 3.5], 0.0, 0.0, true);
    s.settle().await;
    s.tick(4).await;

    let ext_ev = a.events_since(ext_mark);
    assert!(
        !ext_ev
            .iter()
            .any(|event| matches!(event.pkt, Cb::PlayerPosition { .. })),
        "entry over the cauldron rim must avoid a collision correction:\n{}",
        show(&ext_ev)
    );
    let cleared = ext_ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == a.entity()
                && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 1 == 0))
        )
    });
    assert!(
        cleared,
        "water_cauldron must clear player on-fire flag:\n{}",
        show(&ext_ev)
    );
    assert_eq!(
        block_at(&a, [0, y, 3]),
        vanilla::state("water_cauldron", &[("level", "2")]),
        "extinguishing a burning player must lower water_cauldron from level=3 to level=2"
    );
    a.assert_healthy();
}

// ============================================================================
// 6. Water Source Conversion (`WaterFluid.java`, `FlowingFluid.java`)
// ============================================================================

/// VANILLA: `WaterFluid.java` (`getTickDelay = 5`, `canConvertToSource` reads
/// `GameRules.WATER_SOURCE_CONVERSION`) + `FlowingFluid.java` (`getNewLiquid`:
/// `neighbourSources >= 2 && canConvertToSource(level)` over solid block -> `getSource(false)`).
/// PATH: `LiquidBlock.onPlace` schedules the middle cell when the first spread
/// reaches it at T+5. `LevelChunkTicks.schedule` retains that T+10 tick when
/// a second source is added at T+7.
/// EXPECT: the middle cell forms a source at T+10, three ticks after the
/// second source. With `water_source_conversion=false` it stays flowing.
/// DETECTS: a missing or rescheduled conversion tick, or ignoring the gamerule.
#[tokio::test(start_paused = true)]
async fn water_source_conversion_uses_already_scheduled_tick_and_respects_gamerule() {
    let (s, a, y) = setup_controlled("water_bucket").await;
    // Recessed 3x1 trough at y-1 (z=2, x=1..=3) over solid stone at y-2,
    // surrounded by flat grass at y-1 so BucketItem.use() raycast hits [3, y-2, 2] UP cleanly.
    for x in 1..=3 {
        s.fixture_block([x, y - 2, 2], "stone", &[]).await;
        s.fixture_block([x, y - 1, 2], "air", &[]).await;
    }
    // Pre-place first source at [1, y-1, 2] and let it spread to [2, y-1, 2] (level=1).
    s.fixture_block([1, y - 1, 2], "water", &[("level", "0")])
        .await;
    s.tick(6).await;
    let middle = [2, y - 1, 2];
    let flowing = vanilla::state("water", &[("level", "1")]);
    let source = vanilla::state("water", &[("level", "0")]);
    assert_eq!(
        block_at(&a, middle),
        flowing,
        "first source has reached the middle cell"
    );

    // Stand at [3.5, y, 1.0] (eye y+1.62) looking south (yaw=0) pitch=55 -> hits [3, y-2, 2] UP.
    send_step(&a, [3.5, f64::from(y), 1.0], 0.0, 55.0, true);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 0.0, 55.0));
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, [3, y - 1, 2]),
        source,
        "BucketItem must place 2nd water source at [3, {}, 2]",
        y - 1
    );

    s.tick(1).await;
    assert_eq!(block_at(&a, middle), flowing, "middle stays flowing at T+9");
    s.tick(1).await;
    assert_eq!(block_at(&a, middle), source, "middle converts at T+10");

    // Disable WATER_SOURCE_CONVERSION and repeat in a fresh recessed trough at z=6.
    // The operator gate is taken only here, so the enabled-rule phase above
    // is assessed independently of permission support.
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule water_source_conversion false",
        "commands.gamerule.set[water_source_conversion,false]",
        5,
    )
    .await;
    for x in 1..=3 {
        s.fixture_block([x, y - 2, 6], "stone", &[]).await;
        s.fixture_block([x, y - 1, 6], "air", &[]).await;
    }
    s.fixture_block([1, y - 1, 6], "water", &[("level", "0")])
        .await;
    s.tick(6).await;

    s.fixture_inventory(&a, &[(36, "water_bucket", 1)]).await;
    send_step(&a, [3.5, f64::from(y), 5.0], 0.0, 55.0, true);
    s.tick(1).await;
    a.send(out::use_item(0, 2, 0.0, 55.0));
    s.settle().await;
    s.tick(6).await;

    assert_ne!(
        block_at(&a, [2, y - 1, 6]),
        vanilla::state("water", &[("level", "0")]),
        "WATER_SOURCE_CONVERSION=false must prevent creating a new water[level=0] source"
    );
    assert_eq!(
        block_at(&a, [2, y - 1, 6]),
        vanilla::state("water", &[("level", "1")]),
        "middle cell should remain flowing water[level=1] when conversion is disabled"
    );
    a.assert_healthy();
}
