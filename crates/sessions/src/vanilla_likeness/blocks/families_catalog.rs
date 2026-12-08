//! Generated vanilla 26.3 block-family behavioral matrices (`Awaiting validation`).
//! Derived from bootstrapped `BuiltInRegistries.BLOCK` in 26.3 (`ExtractCatalog26_3.java`):
//! 22 doors, 13 fence gates, 15 buttons, 15 pressure plates, 16 concrete powders,
//! 16 beds, 17 candles, 17 shulker boxes, and 56 default light-emitting blocks.
//! VANILLA: `DoorBlock.java`, `FenceGateBlock.java`, `ButtonBlock.java`,
//!   `PressurePlateBlock.java`, `ConcretePowderBlock.java`, `BedBlock.java`,
//!   `CandleBlock.java`, `ShulkerBoxBlock.java`, `BlockLightEngine.java`.

use super::util::*;
use crate::vanilla_likeness::harness::packets::{Cb, Component, MetaValue, out};
use crate::vanilla_likeness::harness::{Server, Spec};
use crate::vanilla_likeness::vanilla;

async fn setup_flat(tool: &str) -> (Server, crate::vanilla_likeness::harness::Client, i32) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Builder").await;
    if tool != "hand" {
        s.fixture_inventory(&a, &[(36, tool, 16)]).await;
    }
    let y = a.position()[1].floor() as i32;
    a.move_to([0.5, f64::from(y), 0.5], true);
    s.tick(1).await;
    (s, a, y)
}

async fn check_door(block: &str, can_open_by_hand: bool) {
    let (s, a, y) = setup_flat("hand").await;
    let lo = [2, y, 0];
    let hi = [2, y + 1, 0];
    s.fixture_block(
        lo,
        block,
        &[
            ("facing", "east"),
            ("half", "lower"),
            ("hinge", "left"),
            ("open", "false"),
        ],
    )
    .await;
    s.fixture_block(
        hi,
        block,
        &[
            ("facing", "east"),
            ("half", "upper"),
            ("hinge", "left"),
            ("open", "false"),
        ],
    )
    .await;
    s.tick(1).await;
    use_on(&a, lo, WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(1).await;
    let want = if can_open_by_hand {
        "open=true"
    } else {
        "open=false"
    };
    assert!(
        describe(block_at(&a, lo)).contains(want),
        "{block} lower expected {want}, got {}",
        describe(block_at(&a, lo))
    );
    assert!(
        describe(block_at(&a, hi)).contains(want),
        "{block} upper expected {want}, got {}",
        describe(block_at(&a, hi))
    );
    a.assert_healthy();
}

async fn check_fence_gate(block: &str) {
    let (s, a, y) = setup_flat("hand").await;
    let pos = [2, y, 0];
    s.fixture_block(pos, block, &[("facing", "north"), ("open", "false")])
        .await;
    s.tick(1).await;
    use_on(&a, pos, WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(1).await;
    assert!(
        describe(block_at(&a, pos)).contains("open=true"),
        "{block} must open on interact"
    );
    use_on(&a, pos, WEST, face_center(WEST), 2);
    s.settle().await;
    s.tick(1).await;
    assert!(
        describe(block_at(&a, pos)).contains("open=false"),
        "{block} must close on second interact"
    );
    a.assert_healthy();
}

async fn check_button(block: &str, pulse_ticks: u64) {
    let (s, a, y) = setup_flat("hand").await;
    let pos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        pos,
        block,
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;
    use_on(&a, pos, UP, face_center(UP), 1);
    s.settle().await;
    assert!(
        describe(block_at(&a, pos)).contains("powered=true"),
        "{block} pressed"
    );
    s.tick(pulse_ticks - 1).await;
    assert!(
        describe(block_at(&a, pos)).contains("powered=true"),
        "{block} still powered at tick {}",
        pulse_ticks - 1
    );
    s.tick(1).await;
    assert!(
        describe(block_at(&a, pos)).contains("powered=false"),
        "{block} released at exact tick {pulse_ticks}"
    );
    a.assert_healthy();
}

async fn check_pressure_plate(block: &str, reacts_to_items: bool) {
    let (s, a, y) = setup_flat("stone").await;
    let pos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(pos, block, &[("powered", "false")]).await;
    s.tick(1).await;
    a.send_all(vec![
        out::move_pos_rot([2.5, f64::from(y), 0.5], 0.0, 90.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    assert!(
        describe(block_at(&a, pos)).contains("powered=true"),
        "{block} must activate when player stands on it"
    );
    a.send(out::player_action(out::DROP_ITEM, [0, 0, 0], DOWN, 0));
    s.settle().await;
    a.send_all(vec![
        out::move_pos([0.5, f64::from(y), 0.5], true),
        out::client_tick_end(),
    ]);
    s.tick(25).await;
    let want = if reacts_to_items {
        "powered=true"
    } else {
        "powered=false"
    };
    assert!(
        describe(block_at(&a, pos)).contains(want),
        "{block} item sensitivity expected {want}, got {}",
        describe(block_at(&a, pos))
    );
    a.assert_healthy();
}

async fn check_concrete_powder(powder: &str, concrete: &str) {
    let (s, a, y) = setup_flat(powder).await;
    s.fixture_block([3, y, 0], "water", &[("level", "0")]).await;
    s.tick(1).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        block_at(&a, [2, y, 0]),
        vanilla::default_state(concrete),
        "{powder} placed next to water must solidify to {concrete}"
    );
    a.assert_healthy();
}

async fn check_bed(block: &str) {
    let (s, a, y) = setup_flat(block).await;
    a.send_all(vec![
        out::move_pos_rot([0.5, f64::from(y), 0.5], -90.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert!(
        describe(block_at(&a, [2, y, 0])).starts_with(&format!("{block}[")),
        "{block} foot placed"
    );
    assert!(
        describe(block_at(&a, [3, y, 0])).starts_with(&format!("{block}[")),
        "{block} head placed"
    );
    // Break foot -> head must also clear to air.
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [2, y, 0],
        WEST,
        2,
    ));
    s.tick(8).await;
    a.send(out::player_action(
        out::STOP_DESTROY_BLOCK,
        [2, y, 0],
        WEST,
        3,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        block_at(&a, [2, y, 0]),
        vanilla::default_state("air"),
        "{block} foot broken"
    );
    assert_eq!(
        block_at(&a, [3, y, 0]),
        vanilla::default_state("air"),
        "{block} head removed with foot"
    );
    a.assert_healthy();
}

async fn check_candle(block: &str) {
    let (s, a, y) = setup_flat("flint_and_steel").await;
    let pos = [2, y, 0];
    s.fixture_block(
        pos,
        block,
        &[("candles", "1"), ("lit", "false"), ("waterlogged", "false")],
    )
    .await;
    s.tick(1).await;
    use_on(&a, pos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert!(
        describe(block_at(&a, pos)).contains("lit=true"),
        "{block} lit by flint_and_steel"
    );
    a.assert_healthy();
}

async fn check_shulker_box(block: &str) {
    let (s, a, y) = setup_flat("diamond_pickaxe").await;
    let pos = [2, y, 0];
    s.fixture_block(pos, block, &[("facing", "up")]).await;
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1), (37, "stone", 4)])
        .await;
    s.tick(1).await;
    use_on(&a, pos, WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(1).await;
    let (win, menu) = a.st().window.expect("shulker box menu opened");
    assert_eq!(
        menu,
        vanilla::menu("shulker_box"),
        "{block} must open shulker_box menu"
    );
    let st_id = a.st().window_state;
    // Hotbar slot 1 in a 27-slot container is menu slot 27 + 27 + 1 = 55.
    a.send(out::container_click(
        win,
        st_id,
        55,
        0,
        out::QUICK_MOVE,
        &[],
        None,
    ));
    s.tick(1).await;
    a.send(out::container_close(win));
    s.tick(1).await;
    let mark = a.mark();
    a.send(out::player_action(out::START_DESTROY_BLOCK, pos, WEST, 2));
    s.tick(10).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, pos, WEST, 3));
    s.settle().await;
    s.tick(2).await;
    let ev = a.events_since(mark);
    let container_cid = vanilla::component_id("container");
    let kept = ev.iter().any(|e| match &e.pkt {
        Cb::EntityData { values, .. } => values.iter().any(|(k, v)| match v {
            MetaValue::Stack(st) if *k == 8 && st.name() == block => {
                st.components.iter().any(|(cid, c)| *cid == container_cid && matches!(c, Component::Container(slots) if slots.iter().any(|o| o.as_ref().is_some_and(|i| i.name() == "stone" && i.count == 4))))
            }
            _ => false,
        }),
        _ => false,
    });
    assert!(
        kept,
        "{block} drop must preserve 4x stone in `container` component"
    );
    a.assert_healthy();
}

async fn check_light_emitter(block: &str, emission: u8) {
    let (s, a, y) = setup_flat("hand").await;
    let pos = [2, y, 0];
    let mark = a.mark();
    s.fixture_block(pos, block, &[]).await;
    s.tick(2).await;
    assert_eq!(
        block_at(&a, pos),
        vanilla::default_state(block),
        "{block} placed"
    );
    // Vanilla sends ClientboundLightUpdatePacket (play_cb::LIGHT_UPDATE) whenever block light changes.
    let ev = a.events_since(mark);
    let has_light_pkt = ev.iter().any(|e| e.id == vanilla::play_cb::LIGHT_UPDATE);
    assert!(
        has_light_pkt,
        "{block} (light={emission}) must emit LightUpdate on placement"
    );
    a.assert_healthy();
}

macro_rules! door_cases { ($($n:ident: ($b:literal, $h:expr),)*) => { mod doors { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_door($b, $h).await; })* } }; }
macro_rules! gate_cases { ($($n:ident: $b:literal,)*) => { mod fence_gates { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_fence_gate($b).await; })* } }; }
macro_rules! button_cases { ($($n:ident: ($b:literal, $t:expr),)*) => { mod buttons { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_button($b, $t).await; })* } }; }
macro_rules! plate_cases { ($($n:ident: ($b:literal, $i:expr),)*) => { mod pressure_plates { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_pressure_plate($b, $i).await; })* } }; }
macro_rules! concrete_cases { ($($n:ident: ($p:literal, $c:literal),)*) => { mod concrete_powders { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_concrete_powder($p, $c).await; })* } }; }
macro_rules! bed_cases { ($($n:ident: $b:literal,)*) => { mod beds { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_bed($b).await; })* } }; }
macro_rules! candle_cases { ($($n:ident: $b:literal,)*) => { mod candles { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_candle($b).await; })* } }; }
macro_rules! shulker_cases { ($($n:ident: $b:literal,)*) => { mod shulker_boxes { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_shulker_box($b).await; })* } }; }
macro_rules! light_cases { ($($n:ident: ($b:literal, $l:expr),)*) => { mod light_emitters { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_light_emitter($b, $l).await; })* } }; }

door_cases! {
    acacia_door: ("acacia_door", true),
    bamboo_door: ("bamboo_door", true),
    birch_door: ("birch_door", true),
    cherry_door: ("cherry_door", true),
    copper_door: ("copper_door", true),
    crimson_door: ("crimson_door", true),
    dark_oak_door: ("dark_oak_door", true),
    exposed_copper_door: ("exposed_copper_door", true),
    iron_door: ("iron_door", false),
    jungle_door: ("jungle_door", true),
    mangrove_door: ("mangrove_door", true),
    oak_door: ("oak_door", true),
    oxidized_copper_door: ("oxidized_copper_door", true),
    pale_oak_door: ("pale_oak_door", true),
    poplar_door: ("poplar_door", true),
    spruce_door: ("spruce_door", true),
    warped_door: ("warped_door", true),
    waxed_copper_door: ("waxed_copper_door", true),
    waxed_exposed_copper_door: ("waxed_exposed_copper_door", true),
    waxed_oxidized_copper_door: ("waxed_oxidized_copper_door", true),
    waxed_weathered_copper_door: ("waxed_weathered_copper_door", true),
    weathered_copper_door: ("weathered_copper_door", true),
}
gate_cases! {
    acacia_fence_gate: "acacia_fence_gate",
    bamboo_fence_gate: "bamboo_fence_gate",
    birch_fence_gate: "birch_fence_gate",
    cherry_fence_gate: "cherry_fence_gate",
    crimson_fence_gate: "crimson_fence_gate",
    dark_oak_fence_gate: "dark_oak_fence_gate",
    jungle_fence_gate: "jungle_fence_gate",
    mangrove_fence_gate: "mangrove_fence_gate",
    oak_fence_gate: "oak_fence_gate",
    pale_oak_fence_gate: "pale_oak_fence_gate",
    poplar_fence_gate: "poplar_fence_gate",
    spruce_fence_gate: "spruce_fence_gate",
    warped_fence_gate: "warped_fence_gate",
}
button_cases! {
    acacia_button: ("acacia_button", 30u64),
    bamboo_button: ("bamboo_button", 30u64),
    birch_button: ("birch_button", 30u64),
    cherry_button: ("cherry_button", 30u64),
    crimson_button: ("crimson_button", 30u64),
    dark_oak_button: ("dark_oak_button", 30u64),
    jungle_button: ("jungle_button", 30u64),
    mangrove_button: ("mangrove_button", 30u64),
    oak_button: ("oak_button", 30u64),
    pale_oak_button: ("pale_oak_button", 30u64),
    polished_blackstone_button: ("polished_blackstone_button", 20u64),
    poplar_button: ("poplar_button", 30u64),
    spruce_button: ("spruce_button", 30u64),
    stone_button: ("stone_button", 20u64),
    warped_button: ("warped_button", 30u64),
}
plate_cases! {
    acacia_pressure_plate: ("acacia_pressure_plate", true),
    bamboo_pressure_plate: ("bamboo_pressure_plate", true),
    birch_pressure_plate: ("birch_pressure_plate", true),
    cherry_pressure_plate: ("cherry_pressure_plate", true),
    crimson_pressure_plate: ("crimson_pressure_plate", true),
    dark_oak_pressure_plate: ("dark_oak_pressure_plate", true),
    jungle_pressure_plate: ("jungle_pressure_plate", true),
    mangrove_pressure_plate: ("mangrove_pressure_plate", true),
    oak_pressure_plate: ("oak_pressure_plate", true),
    pale_oak_pressure_plate: ("pale_oak_pressure_plate", true),
    polished_blackstone_pressure_plate: ("polished_blackstone_pressure_plate", false),
    poplar_pressure_plate: ("poplar_pressure_plate", true),
    spruce_pressure_plate: ("spruce_pressure_plate", true),
    stone_pressure_plate: ("stone_pressure_plate", false),
    warped_pressure_plate: ("warped_pressure_plate", true),
}
concrete_cases! {
    black_concrete_powder: ("black_concrete_powder", "black_concrete"),
    blue_concrete_powder: ("blue_concrete_powder", "blue_concrete"),
    brown_concrete_powder: ("brown_concrete_powder", "brown_concrete"),
    cyan_concrete_powder: ("cyan_concrete_powder", "cyan_concrete"),
    gray_concrete_powder: ("gray_concrete_powder", "gray_concrete"),
    green_concrete_powder: ("green_concrete_powder", "green_concrete"),
    light_blue_concrete_powder: ("light_blue_concrete_powder", "light_blue_concrete"),
    light_gray_concrete_powder: ("light_gray_concrete_powder", "light_gray_concrete"),
    lime_concrete_powder: ("lime_concrete_powder", "lime_concrete"),
    magenta_concrete_powder: ("magenta_concrete_powder", "magenta_concrete"),
    orange_concrete_powder: ("orange_concrete_powder", "orange_concrete"),
    pink_concrete_powder: ("pink_concrete_powder", "pink_concrete"),
    purple_concrete_powder: ("purple_concrete_powder", "purple_concrete"),
    red_concrete_powder: ("red_concrete_powder", "red_concrete"),
    white_concrete_powder: ("white_concrete_powder", "white_concrete"),
    yellow_concrete_powder: ("yellow_concrete_powder", "yellow_concrete"),
}
bed_cases! {
    black_bed: "black_bed",
    blue_bed: "blue_bed",
    brown_bed: "brown_bed",
    cyan_bed: "cyan_bed",
    gray_bed: "gray_bed",
    green_bed: "green_bed",
    light_blue_bed: "light_blue_bed",
    light_gray_bed: "light_gray_bed",
    lime_bed: "lime_bed",
    magenta_bed: "magenta_bed",
    orange_bed: "orange_bed",
    pink_bed: "pink_bed",
    purple_bed: "purple_bed",
    red_bed: "red_bed",
    white_bed: "white_bed",
    yellow_bed: "yellow_bed",
}
candle_cases! {
    black_candle: "black_candle",
    blue_candle: "blue_candle",
    brown_candle: "brown_candle",
    candle: "candle",
    cyan_candle: "cyan_candle",
    gray_candle: "gray_candle",
    green_candle: "green_candle",
    light_blue_candle: "light_blue_candle",
    light_gray_candle: "light_gray_candle",
    lime_candle: "lime_candle",
    magenta_candle: "magenta_candle",
    orange_candle: "orange_candle",
    pink_candle: "pink_candle",
    purple_candle: "purple_candle",
    red_candle: "red_candle",
    white_candle: "white_candle",
    yellow_candle: "yellow_candle",
}
shulker_cases! {
    black_shulker_box: "black_shulker_box",
    blue_shulker_box: "blue_shulker_box",
    brown_shulker_box: "brown_shulker_box",
    cyan_shulker_box: "cyan_shulker_box",
    gray_shulker_box: "gray_shulker_box",
    green_shulker_box: "green_shulker_box",
    light_blue_shulker_box: "light_blue_shulker_box",
    light_gray_shulker_box: "light_gray_shulker_box",
    lime_shulker_box: "lime_shulker_box",
    magenta_shulker_box: "magenta_shulker_box",
    orange_shulker_box: "orange_shulker_box",
    pink_shulker_box: "pink_shulker_box",
    purple_shulker_box: "purple_shulker_box",
    red_shulker_box: "red_shulker_box",
    shulker_box: "shulker_box",
    white_shulker_box: "white_shulker_box",
    yellow_shulker_box: "yellow_shulker_box",
}
light_cases! {
    amethyst_cluster: ("amethyst_cluster", 5u8),
    beacon: ("beacon", 15u8),
    brewing_stand: ("brewing_stand", 1u8),
    brown_mushroom: ("brown_mushroom", 1u8),
    calibrated_sculk_sensor: ("calibrated_sculk_sensor", 1u8),
    campfire: ("campfire", 15u8),
    conduit: ("conduit", 15u8),
    copper_lantern: ("copper_lantern", 15u8),
    copper_torch: ("copper_torch", 14u8),
    copper_wall_torch: ("copper_wall_torch", 14u8),
    crying_obsidian: ("crying_obsidian", 10u8),
    dragon_egg: ("dragon_egg", 1u8),
    enchanting_table: ("enchanting_table", 7u8),
    end_gateway: ("end_gateway", 15u8),
    end_portal: ("end_portal", 15u8),
    end_portal_frame: ("end_portal_frame", 1u8),
    end_rod: ("end_rod", 14u8),
    ender_chest: ("ender_chest", 7u8),
    exposed_copper_lantern: ("exposed_copper_lantern", 15u8),
    fire: ("fire", 15u8),
    firefly_bush: ("firefly_bush", 2u8),
    glowstone: ("glowstone", 15u8),
    jack_o_lantern: ("jack_o_lantern", 15u8),
    lantern: ("lantern", 15u8),
    large_amethyst_bud: ("large_amethyst_bud", 4u8),
    lava: ("lava", 15u8),
    lava_cauldron: ("lava_cauldron", 15u8),
    light: ("light", 15u8),
    magma_block: ("magma_block", 3u8),
    medium_amethyst_bud: ("medium_amethyst_bud", 2u8),
    nether_portal: ("nether_portal", 11u8),
    ochre_froglight: ("ochre_froglight", 15u8),
    oxidized_copper_lantern: ("oxidized_copper_lantern", 15u8),
    pearlescent_froglight: ("pearlescent_froglight", 15u8),
    redstone_torch: ("redstone_torch", 7u8),
    redstone_wall_torch: ("redstone_wall_torch", 7u8),
    sculk_catalyst: ("sculk_catalyst", 6u8),
    sculk_sensor: ("sculk_sensor", 1u8),
    sea_lantern: ("sea_lantern", 15u8),
    sea_pickle: ("sea_pickle", 6u8),
    shroomlight: ("shroomlight", 15u8),
    small_amethyst_bud: ("small_amethyst_bud", 1u8),
    soul_campfire: ("soul_campfire", 10u8),
    soul_fire: ("soul_fire", 10u8),
    soul_lantern: ("soul_lantern", 10u8),
    soul_torch: ("soul_torch", 10u8),
    soul_wall_torch: ("soul_wall_torch", 10u8),
    torch: ("torch", 14u8),
    vault: ("vault", 6u8),
    verdant_froglight: ("verdant_froglight", 15u8),
    wall_torch: ("wall_torch", 14u8),
    waxed_copper_lantern: ("waxed_copper_lantern", 15u8),
    waxed_exposed_copper_lantern: ("waxed_exposed_copper_lantern", 15u8),
    waxed_oxidized_copper_lantern: ("waxed_oxidized_copper_lantern", 15u8),
    waxed_weathered_copper_lantern: ("waxed_weathered_copper_lantern", 15u8),
    weathered_copper_lantern: ("weathered_copper_lantern", 15u8),
}
