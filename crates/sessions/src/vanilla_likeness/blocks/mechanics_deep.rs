//! Deep vanilla 26.3 block mechanics parity tests derived from `unz/`.
//!
//! Status: **Awaiting validation**
//!
//! Covers 24 uncovered block mechanic families and cross-subsystem interactions:
//! 1. `ObserverBlock` (`world/level/block/ObserverBlock.java`)
//! 2. `DaylightDetectorBlock` (`world/level/block/DaylightDetectorBlock.java`, `world/timeline/Timelines.java`, `world/level/Level.java`)
//! 3. `TargetBlock` (`world/level/block/TargetBlock.java`)
//! 4. `CopperBulbBlock` (`world/level/block/CopperBulbBlock.java`, `world/level/block/Blocks.java`)
//! 5. `CauldronBlock` / `LayeredCauldronBlock` / `LavaCauldronBlock` (`world/level/block/LayeredCauldronBlock.java`, `LavaCauldronBlock.java`, `core/cauldron/CauldronInteractions.java`)
//! 6. `SpongeBlock` (`world/level/block/SpongeBlock.java`)
//! 7. `WaterFluid` 2x2 infinite source conversion (`world/level/material/WaterFluid.java`, `FlowingFluid.java`)
//! 8. `ConcretePowderBlock` (`world/level/block/ConcretePowderBlock.java`, `world/entity/item/FallingBlockEntity.java`)
//! 9. `CactusBlock` (`world/level/block/CactusBlock.java`)
//! 10. `SweetBerryBushBlock` (`world/level/block/SweetBerryBushBlock.java`, `data/loot/packs/VanillaBlockInteractLoot.java`)
//! 11. `SugarCaneBlock` & `BambooStalkBlock` (`world/level/block/SugarCaneBlock.java`, `BambooStalkBlock.java`)
//! 12. `AnvilBlock` / `FallingBlockEntity` (`world/level/block/AnvilBlock.java`, `world/entity/item/FallingBlockEntity.java`)
//! 13. `ComposterBlock` (`world/level/block/ComposterBlock.java`, `world/item/Items.java`, `world/level/storage/loot/providers/number/ints/ContextIntProviders.java`)
//! 14. `JukeboxBlock` (`world/level/block/JukeboxBlock.java`, `world/level/block/entity/JukeboxBlockEntity.java`, `world/item/JukeboxSongs.java`, `world/item/JukeboxSongPlayer.java`)
//! 15. `LecternBlock` (`world/level/block/LecternBlock.java`, `world/level/block/entity/LecternBlockEntity.java`, `world/inventory/LecternMenu.java`)
//! 16. `NoteBlock` (`world/level/block/NoteBlock.java`, `world/level/block/state/properties/NoteBlockInstrument.java`, `server/level/ServerLevel.java`)
//! 17. `BellBlock` (`world/level/block/BellBlock.java`, `world/level/block/entity/BellBlockEntity.java`)
//! 18. `CandleBlock` (`world/level/block/CandleBlock.java`, `AbstractCandleBlock.java`, `world/item/FlintAndSteelItem.java`)
//! 19. `RespawnAnchorBlock` (`world/level/block/RespawnAnchorBlock.java`)
//! 20. `LightningRodBlock` (`world/level/block/LightningRodBlock.java`)
//! 21. `BedBlock` (`world/level/block/BedBlock.java`, `AbstractBedBlock.java`, `Blocks.java`, `Block.java`, `world/entity/Entity.java`, `LivingEntity.java`)
//! 22. `ShulkerBoxBlock` (`world/level/block/ShulkerBoxBlock.java`, `world/level/block/entity/ShulkerBoxBlockEntity.java`, `data/loot/BlockLootSubProvider.java`)
//! 23. `EnderChestBlock` (`world/level/block/EnderChestBlock.java`)
//! 24. `BarrelBlock` vs `ChestBlock` (`world/level/block/BarrelBlock.java`, `world/level/block/ChestBlock.java`)

use super::util::*;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, Component, MetaValue, Stack, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec};
use crate::vanilla_likeness::vanilla::{self, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS, play_sb as sb};

/// `SoundSource.RECORDS` ordinal (`sounds/SoundSource.java:5`: MASTER=0, MUSIC=1, RECORDS=2).
const SOURCE_RECORDS: i32 = 2;

async fn setup_controlled(tool: &str) -> (Server, Client, i32) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Tester").await;
    if tool != "hand" {
        s.fixture_inventory(&a, &[(36, tool, 64)]).await;
    }
    let pos = a.position();
    let y = pos[1].floor() as i32;
    let stand = [pos[0].floor() + 0.5, f64::from(y), pos[2].floor() + 0.5];
    a.move_to(stand, true);
    s.tick(1).await;
    (s, a, y)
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

fn send_step(a: &Client, pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) {
    {
        a.st().position = Some(pos);
    }
    a.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, on_ground),
        out::client_tick_end(),
    ]);
}

fn heard_sound(events: &[Event], name: &str, expected_source: i32) -> bool {
    let registered = vanilla::sound(name);
    let inline_name = format!("minecraft:{name}");
    events.iter().any(|event| {
        matches!(
            &event.pkt,
            Cb::Sound { sound, inline, source, .. }
                if *source == expected_source
                    && inline
                        .as_deref()
                        .map_or(*sound == registered, |value| value == inline_name.as_str())
        )
    })
}

async fn mine_full(s: &Server, a: &Client, pos: [i32; 3], ticks: u64, seq: i32) {
    start(a, pos, seq);
    s.settle().await;
    if ticks > 0 {
        s.tick(ticks).await;
        stop(a, pos, seq + 1);
        s.settle().await;
    }
    s.tick(2).await;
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
        let mut replies = st.events[mark..].iter();
        let opened = replies.find_map(|event| match &event.pkt {
            Cb::OpenScreen { window, menu, .. } if *menu == want_menu => Some(*window),
            _ => None,
        });
        opened.is_some_and(|opened| {
            st.window == Some((opened, want_menu))
                && replies.any(|event| {
                    matches!(
                        &event.pkt,
                        Cb::ContainerContent { window, items, .. }
                            if *window == opened && items.len() == expected_len
                    )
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

/// `ServerboundContainerButtonClickPacket` (`network/protocol/game/ServerboundContainerButtonClickPacket.java:11`):
/// `ByteBufCodecs.CONTAINER_ID` (VarInt), `ByteBufCodecs.VAR_INT` buttonId.
fn container_button_click(window: i32, button_id: i32) -> Vec<u8> {
    let mut w = Wr::packet(sb::CONTAINER_BUTTON_CLICK);
    w.varint(window).varint(button_id);
    w.finish()
}

/// `ServerboundSetCreativeModeSlotPacket` with one added data component.
/// (`world/item/ItemStack.java` `OPTIONAL_UNTRUSTED_STREAM_CODEC` length-prefixed component entry).
fn creative_slot_with_component(
    slot: i16,
    item: &str,
    count: i32,
    component: &str,
    payload: &[u8],
) -> Vec<u8> {
    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(count)
        .varint(vanilla::item_id(item))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id(component))
        .varint(payload.len() as i32)
        .raw(payload);
    w.finish()
}

/// Gives a `leather_chestplate` with `DataComponents.DYED_COLOR` (`DyedItemColor.STREAM_CODEC`: i32 rgb).
async fn fixture_dyed_leather(s: &Server, a: &Client, slot: i16, rgb: i32) {
    let mut payload = Wr::default();
    payload.i32(rgb);
    s.fixture_game_mode(a, 1).await;
    a.send(creative_slot_with_component(
        slot,
        "leather_chestplate",
        1,
        "dyed_color",
        &payload.0,
    ));
    s.tick(2).await;
    s.fixture_game_mode(a, 0).await;
    s.tick(1).await;
}

/// Gives a `written_book` with `pages` plain-text pages encoded via `WrittenBookContent.STREAM_CODEC`
/// (`world/item/component/WrittenBookContent.java:48` + network NBT `TAG_String` per `ComponentSerialization`).
async fn fixture_written_book(
    s: &Server,
    a: &Client,
    slot: i16,
    title: &str,
    author: &str,
    pages: &[&str],
) {
    let mut payload = Wr::default();
    payload
        .string(title)
        .bool(false)
        .string(author)
        .varint(0) // generation = 0 (original)
        .varint(pages.len() as i32);
    for page in pages {
        // Filterable<Component>: raw unnamed TAG_String (tag 8, u16 len, bytes), then Optional filtered = false.
        payload
            .u8(8)
            .i16(page.len() as i16)
            .raw(page.as_bytes())
            .bool(false);
    }
    payload.bool(true); // resolved
    s.fixture_game_mode(a, 1).await;
    a.send(creative_slot_with_component(
        slot,
        "written_book",
        1,
        "written_book_content",
        &payload.0,
    ));
    s.tick(2).await;
    s.fixture_game_mode(a, 0).await;
    s.tick(1).await;
}

async fn shoot_bow(
    s: &Server,
    a: &Client,
    yaw: f32,
    pitch: f32,
    draw_ticks: u64,
    seq_base: i32,
) -> i32 {
    let pos = a.position();
    send_step(a, pos, yaw, pitch, true);
    s.tick(1).await;
    let mark = a.mark();
    a.send(out::use_item(0, seq_base, yaw, pitch));
    s.settle().await;
    s.tick(draw_ticks).await;
    a.send(out::player_action(
        out::RELEASE_USE_ITEM,
        [0; 3],
        0,
        seq_base + 1,
    ));
    s.settle().await;
    let arrow_kind = vanilla::entity_type("arrow");
    s.until(a, 5, "bow releases arrow", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_kind))
    })
    .await;
    a.events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == arrow_kind => Some(id),
            _ => None,
        })
        .expect("spawned arrow id")
}

async fn fall_onto(s: &Server, a: &Client, peak_y: f64, land: [f64; 3], step_size: f64) {
    let mut p = a.position();
    send_step(a, p, 0.0, 0.0, false);
    s.tick(1).await;
    let mut cur_y = p[1];
    while cur_y < peak_y {
        cur_y = (cur_y + 4.0).min(peak_y);
        p = [p[0], cur_y, p[2]];
        send_step(a, p, 0.0, 0.0, false);
        s.tick(1).await;
    }
    if (land[0], land[2]) != (p[0], p[2]) {
        p = [land[0], cur_y, land[2]];
        send_step(a, p, 0.0, 0.0, false);
        s.tick(1).await;
    }
    loop {
        let ny = (cur_y - step_size).max(land[1]);
        let next = [land[0], ny, land[2]];
        let on_ground = ny <= land[1];
        send_step(a, next, 0.0, 0.0, on_ground);
        s.tick(1).await;
        if on_ground {
            break;
        }
        cur_y = ny;
    }
}

/// Decodes block light nibble at `pos` from `client`'s latest `LEVEL_CHUNK_WITH_LIGHT` packet
/// (`network/protocol/game/ClientboundLightUpdatePacketData.java`, `DataLayer.getIndex`).
fn block_light_at(client: &Client, pos: [i32; 3]) -> u8 {
    let cx = pos[0].div_euclid(16);
    let cz = pos[2].div_euclid(16);
    let raw = {
        client
            .st()
            .events
            .iter()
            .rev()
            .find_map(|e| match e.pkt {
                Cb::Chunk { x, z, .. } if x == cx && z == cz => Some(e.raw.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing chunk ({cx}, {cz})"))
    };
    let mut r = Rd::new(&raw);
    assert_eq!((r.i32().unwrap(), r.i32().unwrap()), (cx, cz));
    for _ in 0..r.varint().unwrap() {
        r.varint().unwrap();
        let len = usize::try_from(r.varint().unwrap()).unwrap();
        r.take(8 * len).unwrap();
    }
    let sec_len = usize::try_from(r.varint().unwrap()).unwrap();
    r.take(sec_len).unwrap();
    let be_count = r.varint().unwrap();
    for _ in 0..be_count {
        r.u8().unwrap();
        r.i16().unwrap();
        r.varint().unwrap();
        if r.bool().unwrap() {
            r.nbt().unwrap();
        }
    }
    let read_mask = |r: &mut Rd<'_>| -> u64 {
        let len = usize::try_from(r.varint().unwrap()).unwrap();
        let mut bytes = [0u8; 8];
        bytes[..len].copy_from_slice(r.take(len).unwrap());
        u64::from_le_bytes(bytes)
    };
    let sky_mask = read_mask(&mut r);
    let block_mask = read_mask(&mut r);
    let _empty_sky_mask = read_mask(&mut r);
    let empty_block_mask = read_mask(&mut r);
    let sky_count = r.varint().unwrap();
    assert_eq!(sky_count as u32, sky_mask.count_ones());
    for _ in 0..sky_count {
        let n = usize::try_from(r.varint().unwrap()).unwrap();
        r.take(n).unwrap();
    }
    let block_count = r.varint().unwrap();
    assert_eq!(block_count as u32, block_mask.count_ones());
    let mut layers = Vec::with_capacity(block_count as usize);
    for _ in 0..block_count {
        assert_eq!(r.varint().unwrap(), 2048);
        let mut arr = [0u8; 2048];
        arr.copy_from_slice(r.take(2048).unwrap());
        layers.push(arr);
    }
    r.finish().unwrap();
    let sec = ((pos[1] - OVERWORLD_MIN_Y).div_euclid(16) + 1) as u32;
    assert!(sec < (OVERWORLD_SECTIONS + 2) as u32);
    let bit = 1u64 << sec;
    if empty_block_mask & bit != 0 {
        return 0;
    }
    if block_mask & bit == 0 {
        return 0;
    }
    let layer = &layers[(block_mask & (bit - 1)).count_ones() as usize];
    let lx = pos[0].rem_euclid(16) as usize;
    let ly = pos[1].rem_euclid(16) as usize;
    let lz = pos[2].rem_euclid(16) as usize;
    let idx = (ly << 8) | (lz << 4) | lx;
    (layer[idx / 2] >> (4 * (idx % 2))) & 0x0f
}

/// Extracts `ItemEntity` full `Stack` payloads spawned in `ev` (`ItemEntity.DATA_ITEM` = index 8).
fn spawned_item_stacks(ev: &[Event]) -> Vec<Stack> {
    let item = vanilla::entity_type("item");
    let mut out = Vec::new();
    for e in ev {
        if let Cb::AddEntity { id, kind, .. } = &e.pkt
            && *kind == item
            && let Some(stack) = ev.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: i, values } if i == id => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Stack(s)) => Some(s.clone()),
                        _ => None,
                    })
                }
                _ => None,
            })
        {
            out.push(stack);
        }
    }
    out
}

// ============================================================================
// 1. ObserverBlock (`world/level/block/ObserverBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/ObserverBlock.java` `updateShape` (58-64),
/// `startSignal` (66-71), `tick` (46-55), `getSignal` (103-105):
/// when the neighbor in direction `FACING` changes, `startSignal` schedules a
/// tick in 2 ticks; `tick` sets `powered=true` and schedules another 2-tick
/// tick to turn `powered=false`, outputting signal 15 from the opposite face.
/// EXPECT: placing `stone` in front of a west-facing observer at `[3, y, 0]`
///   leaves `powered=false` at T+1, sets `powered=true` and powers east wire
///   `[4, y, 0]` to `power=15` at T+2 and T+3, then returns to `powered=false`
///   and `power=0` at T+4.
/// DETECTS: wrong observer delay, missing 2-tick pulse width, or wrong output face.
#[tokio::test(start_paused = true)]
async fn observer_emits_2_tick_pulse_2_ticks_after_observed_block_change() {
    let (s, a, y) = setup_controlled("stone").await;
    let watched = [2, y, 0];
    let obs = [3, y, 0];
    let wire = [4, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([3, y - 1, 0], "stone", &[]).await;
    s.fixture_block([4, y - 1, 0], "stone", &[]).await;
    s.fixture_block(obs, "observer", &[("facing", "west"), ("powered", "false")])
        .await;
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.tick(1).await;

    let mark = a.mark();
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    assert_eq!(block_at(&a, watched), vanilla::default_state("stone"));

    // T+1: scheduled tick is at +2, so observer is still unpowered.
    s.tick(1).await;
    assert_prop(&a, obs, "observer", "powered=false");
    assert_prop(&a, wire, "redstone_wire", "power=0");

    // T+2: pulse rises for 2 ticks.
    s.tick(1).await;
    assert_prop(&a, obs, "observer", "powered=true");
    assert_prop(&a, wire, "redstone_wire", "power=15");

    // T+3: still powered.
    s.tick(1).await;
    assert_prop(&a, obs, "observer", "powered=true");
    assert_prop(&a, wire, "redstone_wire", "power=15");

    // T+4: pulse falls.
    s.tick(1).await;
    assert_prop(&a, obs, "observer", "powered=false");
    assert_prop(&a, wire, "redstone_wire", "power=0");

    let transitions = state_ticks(&a.events_since(mark), obs);
    assert!(
        transitions.len() >= 2,
        "expected powered=true and powered=false transitions for observer:\n{}",
        show(&a.events_since(mark))
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/ObserverBlock.java` `updateShape` (59:
/// `state.getValue(FACING) == directionToNeighbour`) and `getSignal` (104:
/// `state.getValue(FACING) == direction ? ownSignal : 0`):
/// an observer only detects changes on its `FACING` face and only emits redstone
/// signal out of `FACING.getOpposite()`.
/// EXPECT: placing a block on the north side of a west-facing observer does not
///   trigger it; placing on the west side powers only the east wire (`power=15`)
///   while north/south wires remain `power=0`.
/// DETECTS: omnidirectional observer triggering or leaking signal to side faces.
#[tokio::test(start_paused = true)]
async fn observer_ignores_non_facing_sides_and_outputs_only_from_back() {
    let (s, a, y) = setup_controlled("stone").await;
    let obs = [3, y, 0];
    let back_wire = [4, y, 0];
    let side_wire_s = [3, y, 1];
    let non_facing_side = [3, y, -1];
    for p in [
        [2, y - 1, 0],
        [3, y - 1, 0],
        [4, y - 1, 0],
        [3, y - 1, 1],
        [3, y - 1, -1],
    ] {
        s.fixture_block(p, "stone", &[]).await;
    }
    s.fixture_block(obs, "observer", &[("facing", "west"), ("powered", "false")])
        .await;
    s.fixture_block(
        back_wire,
        "redstone_wire",
        &[("west", "side"), ("power", "0")],
    )
    .await;
    s.fixture_block(
        side_wire_s,
        "redstone_wire",
        &[("north", "side"), ("power", "0")],
    )
    .await;
    s.tick(1).await;

    // Modify north side (not FACING=west) -> must NOT pulse.
    use_on(&a, [3, y - 1, -1], UP, face_center(UP), 1);
    s.settle().await;
    assert_eq!(
        block_at(&a, non_facing_side),
        vanilla::default_state("stone")
    );
    for _ in 0..4 {
        s.tick(1).await;
        assert_prop(&a, obs, "observer", "powered=false");
        assert_prop(&a, back_wire, "redstone_wire", "power=0");
    }

    // Modify west side (FACING=west) -> pulses back wire only.
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 2);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, obs, "observer", "powered=true");
    assert_prop(&a, back_wire, "redstone_wire", "power=15");
    assert_prop(&a, side_wire_s, "redstone_wire", "power=0");
    s.tick(2).await;
    assert_prop(&a, obs, "observer", "powered=false");
    a.assert_healthy();
}

// ============================================================================
// 2. DaylightDetectorBlock (`world/level/block/DaylightDetectorBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/DaylightDetectorBlock.java` `updateSignalStrength` (49-68)
/// and `tickEntity` (107-111: updates when `gameTime % 20 == 0`), plus
/// `world/timeline/Timelines.java:45-62` (`NOON = 6000`, `SUN_ANGLE = 0 deg`,
/// `SKY_LIGHT_LEVEL = 15`; `MIDNIGHT = 18000`, `SUN_ANGLE = 180 deg`,
/// `SKY_LIGHT_LEVEL = 4`, `cos(1.2*pi) < 0` -> clamped to 0).
/// EXPECT: an open-sky `daylight_detector[inverted=false]` outputs `power=15`
///   at noon (`6000`) and `power=0` at midnight (`18000`) within 20 ticks.
/// DETECTS: daylight detector not polling every 20 ticks or wrong noon/midnight signal.
#[tokio::test(start_paused = true)]
async fn daylight_detector_outputs_power_15_at_noon_and_0_at_midnight() {
    let (s, a, y) = setup_controlled("daylight_detector").await;
    let det = [2, y, 0];
    s.fixture_time(6000, true).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(21).await;

    assert_prop(&a, det, "daylight_detector", "inverted=false");
    assert_prop(&a, det, "daylight_detector", "power=15");

    s.fixture_time(18000, true).await;
    s.tick(21).await;
    assert_prop(&a, det, "daylight_detector", "inverted=false");
    assert_prop(&a, det, "daylight_detector", "power=0");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/DaylightDetectorBlock.java` `useWithoutItem` (71-85)
/// cycles `INVERTED` and immediately calls `updateSignalStrength`:
/// when `inverted=true`, `target = 15 - level.getEffectiveSkyBrightness(pos)`.
/// At midnight (`18000`), `SKY_LIGHT_LEVEL = 4` (`Level.java:524`: `skyDarken = 11`,
/// `effectiveSkyBrightness = 15 - 11 = 4`), so `inverted=true` outputs `15 - 4 = 11`.
/// At noon (`6000`), `effectiveSkyBrightness = 15`, so `inverted=true` outputs `0`.
/// EXPECT: right-clicking at midnight flips `inverted=true` and immediately sets
///   `power=11`; advancing to noon drops inverted power to `0`; right-clicking
///   again flips `inverted=false` and immediately sets `power=15`.
/// DETECTS: missing inverted toggle, delayed recalculation on click, or wrong night power.
#[tokio::test(start_paused = true)]
async fn daylight_detector_right_click_toggles_inverted_mode_and_updates_immediately() {
    let (s, a, y) = setup_controlled("daylight_detector").await;
    let det = [2, y, 0];
    s.fixture_time(18000, true).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(21).await;
    assert_prop(&a, det, "daylight_detector", "inverted=false");
    assert_prop(&a, det, "daylight_detector", "power=0");

    // Right-click at midnight -> immediate inverted=true, power=11.
    s.fixture_inventory(&a, &[]).await;
    use_on(&a, det, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, det, "daylight_detector", "inverted=true");
    assert_prop(&a, det, "daylight_detector", "power=11");

    // Switch to noon -> inverted drops to power=0 on next 20-tick update.
    s.fixture_time(6000, true).await;
    s.tick(21).await;
    assert_prop(&a, det, "daylight_detector", "inverted=true");
    assert_prop(&a, det, "daylight_detector", "power=0");

    // Right-click at noon -> immediate inverted=false, power=15.
    use_on(&a, det, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, det, "daylight_detector", "inverted=false");
    assert_prop(&a, det, "daylight_detector", "power=15");
    a.assert_healthy();
}

// ============================================================================
// 3. TargetBlock (`world/level/block/TargetBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/TargetBlock.java` `onProjectileHit` (37-46),
/// `updateRedstoneOutput` (48-57: `AbstractArrow` -> `ACTIVATION_TICKS_ARROWS = 20`),
/// `getRedstoneStrength` (59-76: `max(1, ceil(15 * clamp((0.5 - dist) / 0.5, 0, 1)))`),
/// `tick` (84-89: resets `power=0`).
/// EXPECT: shooting an arrow into `target` sets `power` in `1..=15`, propagates
///   the same power into adjacent redstone wire, holds it for 19 ticks, and
///   resets `target[power=0]` at exact tick `hit_tick + 20`.
/// DETECTS: target block ignoring arrows, wrong signal range, or wrong 20-tick pulse.
#[tokio::test(start_paused = true)]
async fn target_block_arrow_hit_outputs_signal_for_exactly_20_ticks() {
    let (s, a, y) = setup_controlled("hand").await;
    let target = [0, y + 1, 4];
    let wire = [1, y + 1, 4];
    s.fixture_block([0, y, 4], "stone", &[]).await;
    s.fixture_block([1, y, 4], "stone", &[]).await;
    s.fixture_block(target, "target", &[("power", "0")]).await;
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.fixture_inventory(&a, &[(36, "bow", 1), (9, "arrow", 2)])
        .await;
    s.tick(1).await;

    let mark = a.mark();
    let _arrow_id = shoot_bow(&s, &a, 0.0, 2.0, 20, 1).await;
    s.until(&a, 20, "arrow hits target block", |st| {
        st.block(target).is_some_and(|id| {
            let d = describe(id);
            d.starts_with("target[power=") && !d.contains("power=0")
        })
    })
    .await;

    let hit_events = state_ticks(&a.events_since(mark), target);
    let (hit_tick, hit_state) = *hit_events
        .iter()
        .find(|(_, st)| *st != vanilla::state("target", &[("power", "0")]))
        .expect("nonzero target power state");
    let hit_desc = describe(hit_state);
    let power: i32 = hit_desc
        .strip_prefix("target[power=")
        .and_then(|s| s.strip_suffix(']'))
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| panic!("unexpected target state {hit_desc}"));
    assert!(
        (1..=15).contains(&power),
        "target power must be in 1..=15, got {power}"
    );
    assert_prop(&a, wire, "redstone_wire", &format!("power={power}"));

    // Must remain active until hit_tick + 19 and reset at hit_tick + 20.
    while s.now() < hit_tick + 19 {
        s.tick(1).await;
    }
    assert_prop(&a, target, "target", &format!("power={power}"));
    s.tick(1).await;
    assert_eq!(s.now(), hit_tick + 20);
    assert_prop(&a, target, "target", "power=0");
    assert_prop(&a, wire, "redstone_wire", "power=0");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/TargetBlock.java:29,50`:
/// `int duration = entity instanceof AbstractArrow ? 20 : 8;`
/// (`ACTIVATION_TICKS_OTHER = 8` for non-arrow projectiles such as snowballs).
/// EXPECT: throwing a `snowball` into `target` sets `power` in `1..=15`, holds
///   through `hit_tick + 7`, and resets to `power=0` at exact tick `hit_tick + 8`.
/// DETECTS: using arrow 20-tick duration for all projectiles or ignoring snowballs.
#[tokio::test(start_paused = true)]
async fn target_block_snowball_hit_pulses_for_exactly_8_ticks() {
    let (s, a, y) = setup_controlled("snowball").await;
    let target = [0, y + 1, 3];
    s.fixture_block([0, y, 3], "stone", &[]).await;
    s.fixture_block(target, "target", &[("power", "0")]).await;
    send_step(&a, a.position(), 0.0, 2.0, true);
    s.tick(1).await;

    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 2.0));
    s.settle().await;
    s.until(&a, 20, "snowball hits target block", |st| {
        st.block(target).is_some_and(|id| {
            let d = describe(id);
            d.starts_with("target[power=") && !d.contains("power=0")
        })
    })
    .await;

    let hit_events = state_ticks(&a.events_since(mark), target);
    let (hit_tick, hit_state) = *hit_events
        .iter()
        .find(|(_, st)| *st != vanilla::state("target", &[("power", "0")]))
        .expect("nonzero target power state");
    let hit_desc = describe(hit_state);
    assert!(hit_desc.starts_with("target[power=") && !hit_desc.contains("power=0"));

    while s.now() < hit_tick + 7 {
        s.tick(1).await;
    }
    assert_eq!(
        block_at(&a, target),
        hit_state,
        "target must remain active at hit_tick + 7"
    );
    s.tick(1).await;
    assert_eq!(s.now(), hit_tick + 8);
    assert_prop(&a, target, "target", "power=0");
    a.assert_healthy();
}

// ============================================================================
// 4. CopperBulbBlock (`world/level/block/CopperBulbBlock.java`, `Blocks.java`)
// ============================================================================

/// VANILLA: `world/level/block/CopperBulbBlock.java` `checkAndFlip` (44-57),
/// `getAnalogOutputSignal` (70-72):
/// rising edge (`!powered && hasNeighborSignal`) toggles `lit`, plays
/// `block.copper_bulb.turn_on` / `block.copper_bulb.turn_off` (`SoundSource.BLOCKS`),
/// and sets `powered=true`. Falling edge sets `powered=false` without changing `lit`
/// or playing a sound. Comparator reads `lit ? 15 : 0`.
/// EXPECT: four lever toggles step `(lit, powered)` through
///   `(true, true) -> (true, false) -> (false, true) -> (false, false)` with
///   exact turn_on / silent / turn_off / silent sounds and comparator output `15 / 15 / 0 / 0`.
/// DETECTS: level-triggered bulb, toggling on falling edge, missing sounds, or wrong comparator output.
#[tokio::test(start_paused = true)]
async fn copper_bulb_toggles_lit_on_rising_edge_and_holds_on_falling_edge() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [2, y, 0];
    let bulb = [3, y, 0];
    let comp = [4, y, 0];
    let wire = [5, y, 0];
    for x in 2..=5 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
    }
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        bulb,
        "copper_bulb",
        &[("lit", "false"), ("powered", "false")],
    )
    .await;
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
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.tick(2).await;

    // 1. Rising edge: lit=true, powered=true, turn_on sound, comparator=15.
    let m1 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(3).await;
    assert_prop(&a, bulb, "copper_bulb", "lit=true");
    assert_prop(&a, bulb, "copper_bulb", "powered=true");
    assert_prop(&a, wire, "redstone_wire", "power=15");
    assert!(
        heard_sound(
            &a.events_since(m1),
            "block.copper_bulb.turn_on",
            SOURCE_BLOCKS
        ),
        "expected block.copper_bulb.turn_on:\n{}",
        show(&a.events_since(m1))
    );

    // 2. Falling edge: lit stays true, powered=false, no bulb sound, comparator stays 15.
    let m2 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(3).await;
    assert_prop(&a, bulb, "copper_bulb", "lit=true");
    assert_prop(&a, bulb, "copper_bulb", "powered=false");
    assert_prop(&a, wire, "redstone_wire", "power=15");
    assert!(
        !heard_sound(
            &a.events_since(m2),
            "block.copper_bulb.turn_on",
            SOURCE_BLOCKS
        ) && !heard_sound(
            &a.events_since(m2),
            "block.copper_bulb.turn_off",
            SOURCE_BLOCKS
        ),
        "falling edge must not emit copper bulb sound:\n{}",
        show(&a.events_since(m2))
    );

    // 3. Second rising edge: lit=false, powered=true, turn_off sound, comparator=0.
    let m3 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(3).await;
    assert_prop(&a, bulb, "copper_bulb", "lit=false");
    assert_prop(&a, bulb, "copper_bulb", "powered=true");
    assert_prop(&a, wire, "redstone_wire", "power=0");
    assert!(
        heard_sound(
            &a.events_since(m3),
            "block.copper_bulb.turn_off",
            SOURCE_BLOCKS
        ),
        "expected block.copper_bulb.turn_off:\n{}",
        show(&a.events_since(m3))
    );

    // 4. Second falling edge: lit=false, powered=false.
    use_on(&a, lever, UP, face_center(UP), 4);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, bulb, "copper_bulb", "lit=false");
    assert_prop(&a, bulb, "copper_bulb", "powered=false");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/Blocks.java:1758-1784`: unaffected `copper_bulb`
/// uses `.lightLevel(litBlockEmission(15))` (light level 15 when `lit=true`, 0 when `lit=false`).
/// EXPECT: toggling a `copper_bulb` at `[4, y, 4]` to `lit=true` raises block
///   light in adjacent air `[5, y, 4]` to `14` (15 minus 1 attenuation), and
///   toggling it back to `lit=false` returns `[5, y, 4]` block light to `0`.
/// DETECTS: copper bulb missing light emission or stale block light after turning off.
#[tokio::test(start_paused = true)]
async fn copper_bulb_emits_block_light_15_when_lit_and_0_when_unlit() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [3, y, 4];
    let bulb = [4, y, 4];
    let adj_air = [5, y, 4];
    s.fixture_block([3, y - 1, 4], "stone", &[]).await;
    s.fixture_block([4, y - 1, 4], "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        bulb,
        "copper_bulb",
        &[("lit", "false"), ("powered", "false")],
    )
    .await;
    send_step(&a, [2.5, f64::from(y), 4.5], -90.0, 0.0, true);
    s.tick(2).await;

    // Pulse lever ON -> bulb lit=true (emission 15 -> adjacent air 14).
    use_on(&a, lever, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, bulb, "copper_bulb", "lit=true");
    let lit_viewer = s.join("LitViewer").await;
    assert_eq!(
        block_light_at(&lit_viewer, adj_air),
        14,
        "lit copper_bulb (emission 15) must give adjacent air block light 14"
    );
    lit_viewer.assert_healthy();

    // Toggle OFF then ON -> bulb lit=false (emission 0 -> adjacent air 0).
    use_on(&a, lever, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(1).await;
    use_on(&a, lever, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, bulb, "copper_bulb", "lit=false");
    let dark_viewer = s.join("DarkViewer").await;
    assert_eq!(
        block_light_at(&dark_viewer, adj_air),
        0,
        "unlit copper_bulb must clear adjacent air block light to 0"
    );
    dark_viewer.assert_healthy();
    a.assert_healthy();
}

// ============================================================================
// 5. Cauldrons (`LayeredCauldronBlock.java`, `LavaCauldronBlock.java`, `CauldronInteractions.java`)
// ============================================================================

/// VANILLA: `core/cauldron/CauldronInteractions.java:76-80` + `LayeredCauldronBlock.java:114-116`:
/// scooping a `water_cauldron` with an empty `bucket` requires `level == 3`;
/// lower levels reject scooping. On `level == 3`, it resets to `cauldron`, gives
/// `water_bucket`, and plays `item.bucket.fill` (`SoundSource.BLOCKS`). Comparator
/// output equals `level` (`3`, `2`, `0`).
/// EXPECT: empty `bucket` leaves `water_cauldron[level=2]` unchanged, scoops
///   `water_cauldron[level=3]` into `cauldron` + `water_bucket` + `item.bucket.fill`,
///   and drops comparator output from `3` to `0`.
/// DETECTS: allowing bucket scoop at partial levels, missing sound, or wrong comparator output.
#[tokio::test(start_paused = true)]
async fn cauldron_empty_bucket_scoops_only_full_level_3_water_cauldron() {
    let (s, a, y) = setup_controlled("bucket").await;
    let cpos = [2, y, 0];
    let comp = [3, y, 0];
    let wire = [4, y, 0];
    for x in 2..=4 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
    }
    s.fixture_block(cpos, "water_cauldron", &[("level", "2")])
        .await;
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
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.fixture_inventory(&a, &[(36, "bucket", 1)]).await;
    s.tick(3).await;
    assert_prop(&a, wire, "redstone_wire", "power=2");

    // Partial level=2 cannot be scooped by empty bucket.
    use_on(&a, cpos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, cpos),
        vanilla::state("water_cauldron", &[("level", "2")])
    );
    assert_eq!((held(&a).name(), held(&a).count), ("bucket", 1));

    // Upgrade to full level=3 -> comparator reads 3, empty bucket scoops to cauldron + water_bucket.
    s.fixture_block(cpos, "water_cauldron", &[("level", "3")])
        .await;
    s.tick(3).await;
    assert_prop(&a, wire, "redstone_wire", "power=3");

    let mark = a.mark();
    use_on(&a, cpos, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(3).await;
    assert_eq!(block_at(&a, cpos), vanilla::default_state("cauldron"));
    assert_eq!((held(&a).name(), held(&a).count), ("water_bucket", 1));
    assert!(
        heard_sound(&a.events_since(mark), "item.bucket.fill", SOURCE_BLOCKS),
        "expected item.bucket.fill:\n{}",
        show(&a.events_since(mark))
    );
    assert_prop(&a, wire, "redstone_wire", "power=0");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/LavaCauldronBlock.java:40-50`:
/// `entityInside` applies `LAVA_IGNITE` and runs `Entity::lavaHurt` (`DamageTypes.LAVA`,
/// 4.0 damage, sets on-fire metadata bit 0); `getAnalogOutputSignal` returns `3`.
/// EXPECT: comparator reads `power=3` from `lava_cauldron`, and stepping inside
///   deals `minecraft:lava` damage, reduces player health, and sets on-fire bit 0.
/// DETECTS: lava cauldron failing to burn entities inside or wrong comparator level.
#[tokio::test(start_paused = true)]
async fn lava_cauldron_burns_entity_inside_and_outputs_comparator_signal_3() {
    let (s, a, y) = setup_controlled("hand").await;
    let cpos = [2, y, 0];
    let comp = [3, y, 0];
    let wire = [4, y, 0];
    for x in 2..=4 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
    }
    s.fixture_block(cpos, "lava_cauldron", &[]).await;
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
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.tick(3).await;
    assert_prop(&a, wire, "redstone_wire", "power=3");

    let lava_dmg = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:lava")
        .expect("minecraft:lava damage_type");
    let mark = a.mark();
    // Clear rim then descend inside lava cauldron cavity (y + 0.25).
    send_step(&a, [2.5, f64::from(y) + 1.25, 0.5], 0.0, 0.0, false);
    s.tick(1).await;
    send_step(&a, [2.5, f64::from(y) + 0.25, 0.5], 0.0, 0.0, true);
    s.tick(4).await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == a.entity() && source_type == lava_dmg)),
        "expected minecraft:lava DamageEvent inside lava_cauldron:\n{}",
        show(&ev)
    );
    let hp = a.st().health.expect("health").0;
    assert!(hp < 20.0, "lava_cauldron must damage player, health={hp}");
    let on_fire = ev.iter().any(|e| {
        matches!(
            &e.pkt,
            Cb::EntityData { id, values } if *id == a.entity()
                && values.iter().any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 1 != 0))
        )
    });
    assert!(on_fire, "lava_cauldron must ignite player:\n{}", show(&ev));
    a.assert_healthy();
}

/// VANILLA: `core/cauldron/CauldronInteractions.java:117,227-239`:
/// `dyedItemIteration` removes `DataComponents.DYED_COLOR` from items in
/// `ItemTags.CAULDRON_CAN_REMOVE_DYE` (e.g. `leather_chestplate`) and calls
/// `LayeredCauldronBlock.lowerFillLevel` (`level 3 -> 2`). Undyed leather armor
/// returns `TRY_WITH_EMPTY_HAND` and leaves the cauldron level untouched.
/// EXPECT: clicking `water_cauldron[level=3]` with dyed `leather_chestplate`
///   strips `dyed_color` and lowers cauldron to `level=2`; clicking again with
///   the now-clean tunic leaves cauldron at `level=2`.
/// DETECTS: cauldron failing to wash `dyed_color` or consuming water for clean armor.
#[tokio::test(start_paused = true)]
async fn water_cauldron_washes_dyed_leather_armor_and_consumes_one_level() {
    let (s, a, y) = setup_controlled("hand").await;
    let cpos = [2, y, 0];
    s.fixture_block(cpos, "water_cauldron", &[("level", "3")])
        .await;
    fixture_dyed_leather(&s, &a, 36, 0x00B0_2E26).await;

    let dyed_id = vanilla::component_id("dyed_color");
    assert!(
        held(&a)
            .components
            .iter()
            .any(|(c, v)| *c == dyed_id && matches!(v, Component::DyedColor(0x00B0_2E26))),
        "precondition: held leather_chestplate must have dyed_color, got {}",
        held(&a).show()
    );

    use_on(&a, cpos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;

    assert_eq!(
        block_at(&a, cpos),
        vanilla::state("water_cauldron", &[("level", "2")])
    );
    let washed = held(&a);
    assert_eq!(washed.name(), "leather_chestplate");
    assert!(
        !washed.components.iter().any(|(c, _)| *c == dyed_id),
        "washed leather_chestplate must no longer carry dyed_color: {}",
        washed.show()
    );

    // Second click with already-clean leather_chestplate must NOT consume another water level.
    use_on(&a, cpos, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, cpos),
        vanilla::state("water_cauldron", &[("level", "2")]),
        "clean leather armor must not consume cauldron water"
    );
    a.assert_healthy();
}

// ============================================================================
// 6. SpongeBlock (`world/level/block/SpongeBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/SpongeBlock.java:20-21,29-47,49-97`:
/// `MAX_DEPTH = 6`, `MAX_COUNT = 64` (`BlockPos.breadthFirstTraversal(startPos, 6, 65, ...)`
/// counts start + at most 64 water blocks). Converts `sponge -> wet_sponge`,
/// emits `block.sponge.absorb` (`SoundSource.BLOCKS`), and also triggers via
/// `neighborChanged` when water is later placed next to a dry sponge.
/// EXPECT: placing `sponge` in an 80-block enclosed water tank absorbs at most
///   64 water blocks (leaving >= 15 water cells) and converts to `wet_sponge`;
///   a dry `sponge` in air stays dry until adjacent water arrives, then absorbs it.
/// DETECTS: uncapped sponge absorption (>64 blocks) or missing `neighborChanged` absorption.
#[tokio::test(start_paused = true)]
async fn sponge_caps_absorption_at_64_water_blocks_and_triggers_on_neighbor_water() {
    let (s, a, y) = setup_controlled("sponge").await;
    // Build a 5x4x4 = 80-cell water tank at x=3..=7, y..=y+3, z=-1..=2 enclosed by stone walls.
    for x in 2..=8 {
        for yy in (y - 1)..=(y + 4) {
            for z in -2..=3 {
                let inside =
                    (3..=7).contains(&x) && (y..=(y + 3)).contains(&yy) && (-1..=2).contains(&z);
                if inside {
                    s.fixture_block([x, yy, z], "water", &[("level", "0")])
                        .await;
                } else if yy == y - 1 || x == 2 || x == 8 || z == -2 || z == 3 {
                    s.fixture_block([x, yy, z], "stone", &[]).await;
                }
            }
        }
    }
    // Stand next to the top opening and place sponge at [5, y + 3, 0] (replacing 1 of 80 water cells -> 79 remain).
    send_step(&a, [5.5, f64::from(y + 4), -2.5], 0.0, 45.0, true);
    s.tick(1).await;

    let sponge_pos = [5, y + 3, 0];
    let mark = a.mark();
    use_on(&a, [5, y + 3, -1], SOUTH, face_center(SOUTH), 1);
    s.settle().await;
    s.tick(1).await;

    assert_eq!(
        block_at(&a, sponge_pos),
        vanilla::default_state("wet_sponge")
    );
    assert!(
        heard_sound(&a.events_since(mark), "block.sponge.absorb", SOURCE_BLOCKS),
        "expected block.sponge.absorb:\n{}",
        show(&a.events_since(mark))
    );
    let mut cleared = 0usize;
    let mut remaining_water = 0usize;
    for x in 3..=7 {
        for yy in y..=(y + 3) {
            for z in -1..=2 {
                if [x, yy, z] == sponge_pos {
                    continue;
                }
                let st = block_at(&a, [x, yy, z]);
                if st == vanilla::default_state("air") {
                    cleared += 1;
                } else if describe(st).starts_with("water[") {
                    remaining_water += 1;
                }
            }
        }
    }
    assert!(
        cleared > 0 && cleared <= 64,
        "sponge must absorb at most MAX_COUNT=64 water cells, absorbed {cleared} (remaining {remaining_water})"
    );
    assert!(
        remaining_water >= 15,
        "with 79 surrounding water cells and MAX_COUNT=64, >=15 water cells must remain, got {remaining_water}"
    );

    // Part 2: dry sponge placed in air stays dry until neighbor water is added.
    send_step(&a, [0.5, f64::from(y), 5.5], 0.0, 0.0, true);
    s.tick(1).await;
    let dry_pos = [0, y, 7];
    let water_pos = [1, y, 7];
    s.fixture_block([0, y - 1, 7], "stone", &[]).await;
    s.fixture_block([1, y - 1, 7], "stone", &[]).await;
    use_on(&a, [0, y - 1, 7], UP, face_center(UP), 2);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(block_at(&a, dry_pos), vanilla::default_state("sponge"));

    s.fixture_inventory(&a, &[(36, "water_bucket", 1)]).await;
    // Aim at [1, y-1, 7] top face from [1.5, y, 5.5] (yaw=0, pitch=45 hits z=7).
    send_step(&a, [1.5, f64::from(y), 5.5], 0.0, 45.0, true);
    s.tick(1).await;
    a.send(out::use_item(0, 3, 0.0, 45.0));
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, dry_pos),
        vanilla::default_state("wet_sponge"),
        "neighborChanged from newly placed water must trigger sponge absorption"
    );
    assert_eq!(block_at(&a, water_pos), vanilla::default_state("air"));
    a.assert_healthy();
}

// ============================================================================
// 7. WaterFluid 2x2 infinite source (`WaterFluid.java`, `FlowingFluid.java`)
// ============================================================================

/// VANILLA: `world/level/material/FlowingFluid.java:199-206` + `WaterFluid.java:69-71`:
/// when `neighbourSources >= 2` and `WATER_SOURCE_CONVERSION` is enabled (default true)
/// and the block below is solid (or a source), a flowing water cell converts to
/// `water[level=0]` on its scheduled 5-tick water tick.
/// EXPECT: in a 2x2 stone-rimmed basin over solid stone, two diagonal `water[level=0]`
///   sources convert both empty corners to `water[level=0]` within 11 ticks, and
///   scooping one corner with a `bucket` refills it back to `water[level=0]`.
/// DETECTS: missing 2x2 infinite water conversion or non-regenerating corner source.
#[tokio::test(start_paused = true)]
async fn water_2x2_pool_converts_diagonal_flowing_cells_into_infinite_sources() {
    let (s, a, y) = setup_controlled("bucket").await;
    // 2x2 recessed basin at x=2..=3, z=2..=3, y-1 over stone at y-2.
    for x in 2..=3 {
        for z in 2..=3 {
            s.fixture_block([x, y - 2, z], "stone", &[]).await;
            s.fixture_block([x, y - 1, z], "air", &[]).await;
        }
    }
    let source = vanilla::state("water", &[("level", "0")]);
    s.fixture_block([2, y - 1, 2], "water", &[("level", "0")])
        .await;
    s.fixture_block([3, y - 1, 3], "water", &[("level", "0")])
        .await;
    s.tick(12).await;

    assert_eq!(
        block_at(&a, [3, y - 1, 2]),
        source,
        "corner [3, y-1, 2] must become water source"
    );
    assert_eq!(
        block_at(&a, [2, y - 1, 3]),
        source,
        "corner [2, y-1, 3] must become water source"
    );

    // Scoop [2, y-1, 2] with empty bucket -> refills to source from its two orthogonal source neighbors.
    s.fixture_inventory(&a, &[(36, "bucket", 1)]).await;
    send_step(&a, [2.5, f64::from(y), 1.0], 0.0, 55.0, true);
    s.tick(1).await;
    a.send(out::use_item(0, 1, 0.0, 55.0));
    s.settle().await;
    s.tick(1).await;
    assert_eq!((held(&a).name(), held(&a).count), ("water_bucket", 1));

    s.tick(12).await;
    assert_eq!(
        block_at(&a, [2, y - 1, 2]),
        source,
        "scooped corner of 2x2 pool must regenerate to water[level=0]"
    );
    a.assert_healthy();
}

// ============================================================================
// 8. ConcretePowderBlock (`world/level/block/ConcretePowderBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/ConcretePowderBlock.java:34-44,46-71`:
/// `getStateForPlacement` calls `shouldSolidify(level, pos, replacedBlock)` which
/// checks `FluidTags.WATER` at `pos` or any non-DOWN neighbor (`touchesLiquid`),
/// immediately returning `this.concrete.defaultBlockState()`.
/// EXPECT: placing `white_concrete_powder`, `red_concrete_powder`, and
///   `blue_concrete_powder` adjacent to `water[level=0]` immediately produces
///   `white_concrete`, `red_concrete`, and `blue_concrete`.
/// DETECTS: concrete powder not solidifying on placement next to water or mapping wrong colors.
#[tokio::test(start_paused = true)]
async fn concrete_powder_solidifies_on_placement_adjacent_to_water() {
    let (s, a, y) = setup_controlled("hand").await;
    // Recessed water cell at [3, y, 0] walled on 3 sides; open on west [2, y, 0].
    for p in [
        [3, y - 1, 0],
        [4, y, 0],
        [3, y, -1],
        [3, y, 1],
        [2, y - 1, 0],
    ] {
        s.fixture_block(p, "stone", &[]).await;
    }
    s.fixture_block([3, y, 0], "water", &[("level", "0")]).await;
    s.tick(1).await;

    let target = [2, y, 0];
    for (idx, (powder, solid)) in [
        ("white_concrete_powder", "white_concrete"),
        ("red_concrete_powder", "red_concrete"),
        ("blue_concrete_powder", "blue_concrete"),
    ]
    .into_iter()
    .enumerate()
    {
        s.fixture_block(target, "air", &[]).await;
        s.fixture_inventory(&a, &[(36, powder, 1)]).await;
        use_on(&a, [2, y - 1, 0], UP, face_center(UP), (idx + 1) as i32);
        s.settle().await;
        s.tick(1).await;
        assert_eq!(
            block_at(&a, target),
            vanilla::default_state(solid),
            "placing {powder} adjacent to water must solidify to {solid}"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `world/level/block/ConcretePowderBlock.java:26-31,74-76` +
/// `world/entity/item/FallingBlockEntity.java:172-183`:
/// (a) `updateShape` solidifies dry concrete powder when water arrives next to it;
/// (b) falling concrete powder touching water (`isStuckInWater`) lands and calls
/// `onLand` -> `shouldSolidify` -> replaces with concrete.
/// EXPECT: (a) dry `red_concrete_powder` becomes `red_concrete` when water is
///   placed adjacent; (b) unsupported `blue_concrete_powder` falling into a
///   water pool becomes `blue_concrete`.
/// DETECTS: missing `updateShape` solidification or falling powder not solidifying in water.
#[tokio::test(start_paused = true)]
async fn concrete_powder_solidifies_on_water_arrival_and_when_falling_into_water() {
    let (s, a, y) = setup_controlled("hand").await;
    // Part A: dry red_concrete_powder at [2, y, 0], walled basin at [3, y, 0].
    for p in [
        [2, y - 1, 0],
        [3, y - 1, 0],
        [4, y, 0],
        [3, y, -1],
        [3, y, 1],
    ] {
        s.fixture_block(p, "stone", &[]).await;
    }
    s.fixture_block([2, y, 0], "red_concrete_powder", &[]).await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, [2, y, 0]),
        vanilla::default_state("red_concrete_powder")
    );

    s.fixture_block([3, y, 0], "water", &[("level", "0")]).await;
    s.tick(2).await;
    assert_eq!(
        block_at(&a, [2, y, 0]),
        vanilla::default_state("red_concrete"),
        "water arriving adjacent to red_concrete_powder must trigger updateShape solidification"
    );

    // Part B: unsupported blue_concrete_powder placed at [2, y + 3, 3] above water at [2, y, 3].
    for p in [
        [2, y - 1, 3],
        [1, y, 3],
        [3, y, 3],
        [2, y, 2],
        [2, y, 4],
        [1, y + 3, 3],
    ] {
        s.fixture_block(p, "stone", &[]).await;
    }
    s.fixture_block([2, y, 3], "water", &[("level", "0")]).await;
    s.fixture_inventory(&a, &[(36, "blue_concrete_powder", 1)])
        .await;
    send_step(&a, [0.5, f64::from(y), 3.5], -90.0, -30.0, true);
    s.tick(1).await;
    use_on(&a, [1, y + 3, 3], EAST, face_center(EAST), 1);
    s.settle().await;
    s.until(
        &a,
        40,
        "falling blue_concrete_powder solidifies in water",
        |st| st.block([2, y, 3]) == Some(vanilla::default_state("blue_concrete")),
    )
    .await;
    assert_eq!(block_at(&a, [2, y + 3, 3]), vanilla::default_state("air"));
    a.assert_healthy();
}

// ============================================================================
// 9. CactusBlock (`world/level/block/CactusBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/CactusBlock.java:127-129`:
/// `entityInside` calls `entity.hurt(level.damageSources().cactus(), 1.0F)`.
/// Collision shape is 14/16 wide (`[2.0625, 2.9375]`), so stepping into `[1.72, y, 0.5]`
/// places player AABB (`x in [1.42, 2.02]`) inside the cactus cell without colliding.
/// EXPECT: stepping against a `cactus` deals `1.0` damage (`20.0 -> 19.0`) with
///   `DamageEvent` source `minecraft:cactus`.
/// DETECTS: missing cactus contact damage, wrong damage amount, or wrong damage type.
#[tokio::test(start_paused = true)]
async fn cactus_contact_deals_1_cactus_damage_to_player() {
    let (s, a, y) = setup_controlled("hand").await;
    s.fixture_block([2, y - 1, 0], "sand", &[]).await;
    s.fixture_block([2, y, 0], "cactus", &[("age", "0")]).await;
    s.tick(1).await;

    let cactus_dmg = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:cactus")
        .expect("minecraft:cactus damage_type");
    let mark = a.mark();
    send_step(&a, [1.72, f64::from(y), 0.5], -90.0, 0.0, true);
    s.tick(3).await;

    let ev = a.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == a.entity() && source_type == cactus_dmg)),
        "expected minecraft:cactus DamageEvent:\n{}",
        show(&ev)
    );
    let hp = a.st().health.expect("health").0;
    assert_eq!(
        hp, 19.0,
        "cactus contact must deal exactly 1.0 damage (20 -> 19), got {hp}"
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/CactusBlock.java:43-48,97-124`:
/// (a) `canSurvive` requires `SUPPORTS_CACTUS` (`sand`/`red_sand`/`cactus`) below
/// and no horizontally adjacent solid block; placing `cactus` on `stone` is rejected.
/// (b) `updateShape` schedules a 1-tick tick (`ticks.scheduleTick(pos, this, 1)`)
/// when a horizontally adjacent solid block is placed; `tick` destroys the cactus
/// and drops a `cactus` item entity.
/// EXPECT: placing `cactus` on `stone` fails; placing `stone` next to a `cactus`
///   on `sand` breaks the cactus on the 1-tick scheduled tick and spawns `1x cactus`.
/// DETECTS: allowing cactus on stone, immediate break instead of 1-tick tick, or missing drop.
#[tokio::test(start_paused = true)]
async fn cactus_rejects_stone_base_and_breaks_on_1_tick_scheduled_tick_next_to_solid() {
    let (s, a, y) = setup_controlled("cactus").await;
    // Placing cactus on stone must be rejected.
    s.fixture_block([2, y - 1, 1], "stone", &[]).await;
    s.tick(1).await;
    use_on(&a, [2, y - 1, 1], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, [2, y, 1]),
        vanilla::default_state("air"),
        "cactus must not be placeable on stone"
    );

    // Valid cactus on sand at [2, y, 0]; place stone horizontally adjacent at [3, y, 0].
    s.fixture_block([2, y - 1, 0], "sand", &[]).await;
    s.fixture_block([3, y - 1, 0], "stone", &[]).await;
    s.fixture_block([2, y, 0], "cactus", &[("age", "0")]).await;
    s.fixture_inventory(&a, &[(36, "stone", 1)]).await;
    s.tick(1).await;

    let mark = a.mark();
    use_on(&a, [3, y - 1, 0], UP, face_center(UP), 2);
    s.settle().await;
    // On the placement tick itself, updateShape scheduled a 1-tick break.
    s.tick(2).await;
    let ev = a.events_since(mark);
    assert_eq!(
        block_at(&a, [2, y, 0]),
        vanilla::default_state("air"),
        "cactus must break when solid stone is placed horizontally adjacent:\n{}",
        show(&ev)
    );
    let drops: Vec<_> = item_drops(&ev)
        .into_iter()
        .filter_map(|(_, _, _, stack)| stack)
        .filter(|(name, _)| name == "cactus")
        .collect();
    assert_eq!(
        drops,
        vec![("cactus".to_string(), 1)],
        "expected 1x cactus drop:\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

// ============================================================================
// 10. SweetBerryBushBlock (`world/level/block/SweetBerryBushBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/SweetBerryBushBlock.java:151-165`:
/// `isValidBonemealTarget` is `age < 3`, `isBonemealSuccess` is always `true`,
/// and `performBonemeal` sets `age = min(3, age + 1)`, consuming 1 `bone_meal`
/// and emitting `LevelEvent 1505` (bonemeal particles). At `age=3`, bonemeal is unused.
/// EXPECT: applying `bone_meal` 3 times advances `sweet_berry_bush` deterministically
///   `age=0 -> 1 -> 2 -> 3` (consuming 3 bonemeal, 3x `LevelEvent 1505`); a 4th
///   click at `age=3` with `bone_meal` falls through to harvest (`age=1`) without
///   consuming `bone_meal` or emitting `LevelEvent 1505`.
/// DETECTS: random bonemeal failure, multi-step jumps, or consuming bonemeal at max age.
#[tokio::test(start_paused = true)]
async fn sweet_berry_bush_bonemeal_grows_age_0_to_3_and_stops_at_max() {
    let (s, a, y) = setup_controlled("bone_meal").await;
    let bush = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "grass_block", &[]).await;
    s.fixture_block(bush, "sweet_berry_bush", &[("age", "0")])
        .await;
    s.fixture_inventory(&a, &[(36, "bone_meal", 5)]).await;
    s.tick(1).await;

    let mark = a.mark();
    for expected_age in 1..=3 {
        use_on(&a, bush, UP, face_center(UP), expected_age);
        s.settle().await;
        s.tick(1).await;
        assert_prop(&a, bush, "sweet_berry_bush", &format!("age={expected_age}"));
        assert_eq!(
            held(&a).count,
            5 - expected_age,
            "bonemeal consumed for age={expected_age}"
        );
    }
    let ev = a.events_since(mark);
    assert_eq!(
        level_events(&ev, 1505).len(),
        3,
        "expected 3 bonemeal LevelEvent(1505) events:\n{}",
        show(&ev)
    );

    // At age=3, useItemOn returns TRY_WITH_EMPTY_HAND -> harvests to age=1 without consuming bone_meal.
    let m4 = a.mark();
    use_on(&a, bush, UP, face_center(UP), 4);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        held(&a).count,
        2,
        "bonemeal must NOT be consumed at max age=3"
    );
    assert!(
        level_events(&a.events_since(m4), 1505).is_empty(),
        "no bonemeal particle event at max age=3"
    );
    assert_prop(&a, bush, "sweet_berry_bush", "age=1");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/SweetBerryBushBlock.java:90-113`:
/// `entityInside` checks `age != 0` and horizontal movement `>= 0.003` blocks/tick,
/// dealing `1.0F` damage with `DamageTypes.SWEET_BERRY_BUSH` (`minecraft:sweet_berry_bush`).
/// EXPECT: moving horizontally through `sweet_berry_bush[age=0]` deals 0 damage;
///   moving horizontally through `sweet_berry_bush[age=1]` deals `1.0`
///   `minecraft:sweet_berry_bush` damage (`20.0 -> 19.0`).
/// DETECTS: damaging players at age=0, ignoring movement hurt at age>=1, or wrong damage type.
#[tokio::test(start_paused = true)]
async fn sweet_berry_bush_damages_moving_player_at_age_1_plus_and_not_at_age_0() {
    let (s, a, y) = setup_controlled("hand").await;
    let bush = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "grass_block", &[]).await;
    s.fixture_block(bush, "sweet_berry_bush", &[("age", "0")])
        .await;
    s.tick(1).await;

    let berry_dmg = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:sweet_berry_bush")
        .expect("minecraft:sweet_berry_bush damage_type");

    // Walk through age=0 bush -> zero damage.
    let m0 = a.mark();
    send_step(&a, [2.2, f64::from(y), 0.5], -90.0, 0.0, true);
    s.tick(1).await;
    send_step(&a, [2.7, f64::from(y), 0.5], -90.0, 0.0, true);
    s.tick(2).await;
    assert_eq!(
        a.st().health.expect("health").0,
        20.0,
        "age=0 bush must not deal damage"
    );
    assert!(
        !a.events_since(m0).iter().any(
            |e| matches!(e.pkt, Cb::DamageEvent { source_type, .. } if source_type == berry_dmg)
        ),
        "age=0 bush must not emit sweet_berry_bush DamageEvent"
    );

    // Upgrade to age=1 and move horizontally inside it -> 1.0 damage.
    s.fixture_block(bush, "sweet_berry_bush", &[("age", "1")])
        .await;
    s.tick(1).await;
    let m1 = a.mark();
    send_step(&a, [2.3, f64::from(y), 0.5], 90.0, 0.0, true);
    s.tick(1).await;
    send_step(&a, [2.6, f64::from(y), 0.5], -90.0, 0.0, true);
    s.tick(2).await;

    let ev = a.events_since(m1);
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == a.entity() && source_type == berry_dmg)),
        "age=1 bush must emit minecraft:sweet_berry_bush DamageEvent:\n{}",
        show(&ev)
    );
    assert_eq!(
        a.st().health.expect("health").0,
        19.0,
        "sweet_berry_bush must deal 1.0 damage"
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/SweetBerryBushBlock.java:124-143` +
/// `data/loot/packs/VanillaBlockInteractLoot.java:36` (`HARVEST_SWEET_BERRY_BUSH`):
/// right-clicking with `age > 1` pops `sweet_berries` (`1..=2` at `age=2`; `2..=3`
/// at `age=3`), plays `block.sweet_berry_bush.pick_berries` (`SoundSource.BLOCKS`,
/// vol `1.0`, pitch `0.8..=1.2`), and resets the bush to `age=1`. At `age=1`,
/// right-clicking returns `PASS` with no drops.
/// EXPECT: harvesting `age=2` drops `1..=2` berries and resets to `age=1`;
///   harvesting `age=3` drops `2..=3` berries and resets to `age=1`; clicking
///   `age=1` drops nothing.
/// DETECTS: wrong berry drop range, resetting to age=0 instead of 1, or missing pick sound.
#[tokio::test(start_paused = true)]
async fn sweet_berry_bush_right_click_harvest_at_age_2_and_3_drops_berries_and_resets_to_age_1() {
    let (s, a, y) = setup_controlled("hand").await;
    let bush = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "grass_block", &[]).await;

    for (seq, start_age, min_berries, max_berries) in [(1, "2", 1, 2), (2, "3", 2, 3)] {
        s.fixture_block(bush, "sweet_berry_bush", &[("age", start_age)])
            .await;
        s.tick(1).await;
        let mark = a.mark();
        use_on(&a, bush, WEST, face_center(WEST), seq);
        s.settle().await;
        s.tick(2).await;

        assert_prop(&a, bush, "sweet_berry_bush", "age=1");
        let ev = a.events_since(mark);
        let total: i32 = item_drops(&ev)
            .into_iter()
            .filter_map(|(_, _, _, st)| st)
            .filter(|(name, _)| name == "sweet_berries")
            .map(|(_, c)| c)
            .sum();
        assert!(
            (min_berries..=max_berries).contains(&total),
            "harvesting age={start_age} must drop {min_berries}..={max_berries} sweet_berries, got {total}:\n{}",
            show(&ev)
        );
        let pick_sounds = sounds_named(&ev, "minecraft:block.sweet_berry_bush.pick_berries");
        assert!(
            pick_sounds
                .iter()
                .any(|(_, _, src, _, vol, pitch)| *src == SOURCE_BLOCKS
                    && (*vol - 1.0).abs() < 1e-4
                    && (0.8..=1.2).contains(pitch)),
            "expected block.sweet_berry_bush.pick_berries (vol=1.0, pitch in 0.8..=1.2):\n{}",
            show(&ev)
        );
    }

    // Clicking age=1 must not harvest or drop anything.
    let m3 = a.mark();
    use_on(&a, bush, WEST, face_center(WEST), 3);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, bush, "sweet_berry_bush", "age=1");
    assert!(
        item_drops(&a.events_since(m3)).is_empty(),
        "age=1 bush must not drop berries on right-click"
    );
    a.assert_healthy();
}

// ============================================================================
// 11. SugarCaneBlock & BambooStalkBlock (`SugarCaneBlock.java`, `BambooStalkBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/SugarCaneBlock.java:69-101`:
/// `canSurvive` requires `SUPPORTS_SUGAR_CANE` below AND horizontal adjacent
/// water next to `pos.below()` (or another `sugar_cane` below). Breaking the base
/// triggers `updateShape -> scheduleTick(1) -> destroyBlock(true)` cascading upward.
/// EXPECT: placing `sugar_cane` on dry grass fails; adding adjacent water lets
///   3 stacked `sugar_cane` blocks be placed; breaking the base clears all 3 blocks
///   and drops 3 `sugar_cane` items.
/// DETECTS: allowing dry sugar cane placement, non-cascading stalks, or lost drops.
#[tokio::test(start_paused = true)]
async fn sugar_cane_requires_adjacent_water_and_base_break_cascades_upward() {
    let (s, a, y) = setup_controlled("sugar_cane").await;
    let base = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "grass_block", &[]).await;
    s.tick(1).await;

    // Dry grass (no adjacent water) must reject placement.
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, base),
        vanilla::default_state("air"),
        "sugar_cane must not place without adjacent water"
    );

    // Place water adjacent to [2, y-1, 0] at [3, y-1, 0], then stack 3 sugar cane.
    s.fixture_block([3, y - 1, 0], "water", &[("level", "0")])
        .await;
    s.tick(1).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 2);
    s.settle().await;
    use_on(&a, [2, y, 0], UP, face_center(UP), 3);
    s.settle().await;
    use_on(&a, [2, y + 1, 0], UP, face_center(UP), 4);
    s.settle().await;
    s.tick(1).await;
    for dy in 0..=2 {
        assert!(
            describe(block_at(&a, [2, y + dy, 0])).starts_with("sugar_cane["),
            "stacked sugar_cane missing at y+{dy}"
        );
    }

    // Break base (sugar_cane is instabreak) -> cascade clears y+1 and y+2.
    let mark = a.mark();
    mine_full(&s, &a, base, 0, 5).await;
    s.tick(5).await;
    for dy in 0..=2 {
        assert_eq!(
            block_at(&a, [2, y + dy, 0]),
            vanilla::default_state("air"),
            "sugar_cane at y+{dy} must cascade-break when base is mined"
        );
    }
    let dropped: i32 = item_drops(&a.events_since(mark))
        .into_iter()
        .filter_map(|(_, _, _, st)| st)
        .filter(|(n, _)| n == "sugar_cane")
        .map(|(_, c)| c)
        .sum();
    assert_eq!(
        dropped, 3,
        "breaking 3-tall sugar cane must drop 3 sugar_cane items"
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/BambooStalkBlock.java:105-110,132-143,160-180`:
/// `canSurvive` checks `SUPPORTS_BAMBOO` below; `updateShape` schedules a 1-tick
/// break when unsupported (`tick -> destroyBlock(true)`), cascading upward.
/// `performBonemeal` grows `1 + random.nextInt(2)` (`1..=2`) bamboo blocks above the top.
/// EXPECT: breaking the base of a 3-tall `bamboo` stalk cascades breaks upward
///   (clearing all 3 cells and dropping 3 `bamboo`); bonemealing a single `bamboo`
///   grows 1 or 2 new `bamboo` blocks above it.
/// DETECTS: floating bamboo stalks after base break or non-functional bamboo bonemeal.
#[tokio::test(start_paused = true)]
async fn bamboo_stalk_cascades_upward_on_base_break_and_grows_with_bonemeal() {
    let (s, a, y) = setup_controlled("diamond_axe").await;
    s.fixture_block([2, y - 1, 0], "grass_block", &[]).await;
    for dy in 0..=2 {
        s.fixture_block(
            [2, y + dy, 0],
            "bamboo",
            &[("age", "0"), ("leaves", "none"), ("stage", "0")],
        )
        .await;
    }
    s.tick(1).await;

    let mark = a.mark();
    // bamboo strength 1.0, diamond_axe speed 8.0 -> 4 ticks >= 1.0.
    mine_full(&s, &a, [2, y, 0], 4, 1).await;
    s.tick(6).await;
    for dy in 0..=2 {
        assert_eq!(
            block_at(&a, [2, y + dy, 0]),
            vanilla::default_state("air"),
            "bamboo at y+{dy} must cascade-break when base is mined"
        );
    }
    let dropped: i32 = item_drops(&a.events_since(mark))
        .into_iter()
        .filter_map(|(_, _, _, st)| st)
        .filter(|(n, _)| n == "bamboo")
        .map(|(_, c)| c)
        .sum();
    assert_eq!(
        dropped, 3,
        "breaking 3-tall bamboo must drop 3 bamboo items"
    );

    // Bonemeal a fresh bamboo stalk -> grows 1 or 2 blocks upward.
    s.fixture_block(
        [2, y, 0],
        "bamboo",
        &[("age", "0"), ("leaves", "none"), ("stage", "0")],
    )
    .await;
    s.fixture_inventory(&a, &[(36, "bone_meal", 1)]).await;
    s.tick(1).await;
    use_on(&a, [2, y, 0], WEST, face_center(WEST), 3);
    s.settle().await;
    s.tick(2).await;

    assert!(
        describe(block_at(&a, [2, y + 1, 0])).starts_with("bamboo["),
        "bonemealing bamboo must grow at least 1 block upward"
    );
    assert_eq!(
        block_at(&a, [2, y + 3, 0]),
        vanilla::default_state("air"),
        "single bonemeal grows at most 2 bamboo blocks (y+1..=y+2)"
    );
    a.assert_healthy();
}

// ============================================================================
// 12. AnvilBlock / FallingBlockEntity (`AnvilBlock.java`, `FallingBlockEntity.java`)
// ============================================================================

/// VANILLA: `world/level/block/AnvilBlock.java:72-95` +
/// `world/entity/item/FallingBlockEntity.java:288-330`:
/// `falling` calls `setHurtsEntities(2.0F, 40)`. On landing,
/// `fallDistanceInt = Mth.ceil(fallDistance - 1.0)`,
/// `damage = min(Mth.floor(fallDistanceInt * 2.0F), 40)`,
/// source = `DamageTypes.FALLING_ANVIL` (`minecraft:falling_anvil`), and
/// `onLand` emits `LevelEvent 1031` (`ANVIL_LAND`) (or `1029` if broken).
/// EXPECT: dropping an `anvil` 5 blocks (`y + 5 -> y`) onto a standing player
///   deals `floor(ceil(5 - 1) * 2) = 8.0` `minecraft:falling_anvil` damage
///   (`20.0 -> 12.0` health) and emits `LevelEvent 1031` (or `1029`) at `[2, y, 0]`.
/// DETECTS: falling anvil not hurting entities, wrong damage formula, or missing land event.
#[tokio::test(start_paused = true)]
async fn falling_anvil_deals_exact_falling_anvil_damage_and_emits_land_event() {
    let (s, placer, y) = setup_controlled("anvil").await;
    let victim = s.join("Victim").await;
    // Build a stone ledge at [1, y + 5, 0] for placer and stand victim directly under [2, y + 5, 0].
    s.fixture_block([1, y + 4, 0], "stone", &[]).await;
    s.fixture_block([1, y + 5, 0], "stone", &[]).await;
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    send_step(&placer, [1.5, f64::from(y + 6), 0.5], -90.0, 45.0, true);
    send_step(&victim, [2.5, f64::from(y), 0.5], 0.0, 0.0, true);
    s.tick(2).await;

    let anvil_dmg = victim
        .st()
        .registry_index("minecraft:damage_type", "minecraft:falling_anvil")
        .expect("minecraft:falling_anvil damage_type");
    let vmark = victim.mark();
    // Place anvil on east face of [1, y + 5, 0] -> unsupported at [2, y + 5, 0], falls 5 blocks to y.
    use_on(&placer, [1, y + 5, 0], EAST, face_center(EAST), 1);
    s.settle().await;
    s.until(&victim, 40, "falling anvil lands on victim", |st| {
        st.events[vmark..].iter().any(
            |e| matches!(e.pkt, Cb::LevelEvent { kind: 1031 | 1029, pos, .. } if pos == [2, y, 0]),
        )
    })
    .await;
    s.tick(2).await;

    let vev = victim.events_since(vmark);
    assert!(
        vev.iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == victim.entity() && source_type == anvil_dmg)),
        "expected minecraft:falling_anvil DamageEvent on victim:\n{}",
        show(&vev)
    );
    let hp = victim.st().health.expect("victim health").0;
    assert_eq!(
        hp,
        12.0,
        "5-block anvil drop must deal floor(ceil(5-1)*2) = 8.0 damage (20 -> 12), got {hp}:\n{}",
        show(&vev)
    );
    victim.assert_healthy();
    placer.assert_healthy();
}

/// VANILLA: `world/entity/item/FallingBlockEntity.java:315-325` + `AnvilBlock.java:77-99`:
/// on landing from height `d`, degradation chance is `0.05 + ceil(d - 1) * 0.05`.
/// For `d = 22` blocks (`ceil(21) = 21`), chance = `1.10 >= 1.0` (100% deterministic):
/// `anvil -> chipped_anvil` (`LevelEvent 1031`), `chipped_anvil -> damaged_anvil`
/// (`LevelEvent 1031`), and `damaged_anvil -> null` (`cancelDrop = true`, block breaks
/// to `air` with no item drop and `LevelEvent 1029` `ANVIL_DESTROY`).
/// EXPECT: dropping `anvil`, `chipped_anvil`, and `damaged_anvil` from `y + 22`
///   deterministically degrades each stage and shatters `damaged_anvil` with `LevelEvent 1029`.
/// DETECTS: anvil never degrading on fall, losing facing, or missing `LevelEvent 1029`.
#[tokio::test(start_paused = true)]
async fn falling_anvil_degrades_through_chipped_and_damaged_to_break_with_event_1029() {
    let (s, a, y) = setup_controlled("hand").await;
    let drop_y = y + 22;
    s.fixture_block([1, drop_y - 1, 0], "stone", &[]).await;
    s.fixture_block([1, drop_y, 0], "stone", &[]).await;
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    send_step(&a, [1.5, f64::from(drop_y + 1), 0.5], -90.0, 45.0, true);
    s.tick(2).await;

    // 1. anvil -> chipped_anvil + LevelEvent 1031
    // 2. chipped_anvil -> damaged_anvil + LevelEvent 1031
    for (seq, item, expected_block) in [
        (1, "anvil", "chipped_anvil"),
        (2, "chipped_anvil", "damaged_anvil"),
    ] {
        s.fixture_block([2, y, 0], "air", &[]).await;
        s.fixture_inventory(&a, &[(36, item, 1)]).await;
        let mark = a.mark();
        use_on(&a, [1, drop_y, 0], EAST, face_center(EAST), seq);
        s.settle().await;
        s.until(
            &a,
            80,
            &format!("{item} lands and degrades to {expected_block}"),
            |st| {
                st.events[mark..].iter().any(
                    |e| matches!(e.pkt, Cb::LevelEvent { kind: 1031, pos, .. } if pos == [2, y, 0]),
                )
            },
        )
        .await;
        let got = describe(block_at(&a, [2, y, 0]));
        assert!(
            got.starts_with(&format!("{expected_block}[")),
            "22-block drop of {item} must degrade deterministically to {expected_block}, got {got}"
        );
    }

    // 3. damaged_anvil -> breaks (air, no item drop, LevelEvent 1029).
    s.fixture_block([2, y, 0], "air", &[]).await;
    s.fixture_inventory(&a, &[(36, "damaged_anvil", 1)]).await;
    let mark3 = a.mark();
    use_on(&a, [1, drop_y, 0], EAST, face_center(EAST), 3);
    s.settle().await;
    s.until(
        &a,
        80,
        "damaged_anvil shatters with LevelEvent 1029",
        |st| {
            st.events[mark3..].iter().any(
                |e| matches!(e.pkt, Cb::LevelEvent { kind: 1029, pos, .. } if pos == [2, y, 0]),
            )
        },
    )
    .await;
    s.tick(2).await;
    assert_eq!(block_at(&a, [2, y, 0]), vanilla::default_state("air"));
    assert!(
        item_drops(&a.events_since(mark3)).is_empty(),
        "shattered damaged_anvil must not drop an item (cancelDrop=true)"
    );
    a.assert_healthy();
}

// ============================================================================
// 13. ComposterBlock (`world/level/block/ComposterBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/ComposterBlock.java:114-211` + `world/item/Items.java:1714`
/// + `ContextIntProviders.java:93`:
/// `pumpkin_pie` uses `COMPOSTABLE_ALWAYS_ADD_ONE` (100% +1 level per click).
/// Filling to `level=7` schedules a **20-tick** tick (`level.scheduleTick(pos, block, 20)`),
/// which advances `7 -> 8` and plays `block.composter.ready` (`SoundSource.BLOCKS`).
/// Right-clicking at `level=8` pops `1x bone_meal`, resets `level=0`, and plays
/// `block.composter.empty` (`SoundSource.BLOCKS`).
/// EXPECT: 7 clicks of `pumpkin_pie` reach `level=7` (emitting 7x `LevelEvent 1500`
///   with data=1), stay at `level=7` at T+19, become `level=8` + `block.composter.ready`
///   at T+20, and empty-hand click pops `bone_meal`, resets `level=0`, and plays `block.composter.empty`.
/// DETECTS: wrong 7->8 delay (e.g. 1 tick instead of 20), missing ready/empty sounds, or missing bonemeal pop.
#[tokio::test(start_paused = true)]
async fn composter_fills_to_7_transitions_to_8_after_20_ticks_and_pops_bonemeal() {
    let (s, a, y) = setup_controlled("pumpkin_pie").await;
    let cpos = [2, y, 0];
    s.fixture_block(cpos, "composter", &[("level", "0")]).await;
    s.fixture_inventory(&a, &[(36, "pumpkin_pie", 10)]).await;
    s.tick(1).await;

    let fill_mark = a.mark();
    for lvl in 1..=7 {
        use_on(&a, cpos, UP, face_center(UP), lvl);
        s.settle().await;
        assert_prop(&a, cpos, "composter", &format!("level={lvl}"));
    }
    let fill_ev = a.events_since(fill_mark);
    let fill_events: Vec<_> = level_events(&fill_ev, 1500)
        .into_iter()
        .filter(|(_, p, d)| *p == cpos && *d == 1)
        .collect();
    assert_eq!(
        fill_events.len(),
        7,
        "expected 7 LevelEvent(1500, data=1) fill events"
    );
    assert_eq!(held(&a).count, 3, "7 pumpkin_pie items must be consumed");

    // 20-tick scheduled tick from level=7 -> level=8.
    let ready_mark = a.mark();
    s.tick(19).await;
    assert_prop(&a, cpos, "composter", "level=7");
    s.tick(1).await;
    assert_prop(&a, cpos, "composter", "level=8");
    assert!(
        heard_sound(
            &a.events_since(ready_mark),
            "block.composter.ready",
            SOURCE_BLOCKS
        ),
        "expected block.composter.ready at tick 20:\n{}",
        show(&a.events_since(ready_mark))
    );

    // Empty-hand right-click harvests bone_meal and resets to level=0.
    s.fixture_inventory(&a, &[]).await;
    let harvest_mark = a.mark();
    use_on(&a, cpos, UP, face_center(UP), 8);
    s.settle().await;
    s.tick(2).await;

    let hev = a.events_since(harvest_mark);
    assert_prop(&a, cpos, "composter", "level=0");
    assert!(
        heard_sound(&hev, "block.composter.empty", SOURCE_BLOCKS),
        "expected block.composter.empty:\n{}",
        show(&hev)
    );
    let drops: Vec<_> = item_drops(&hev)
        .into_iter()
        .filter_map(|(_, _, _, st)| st)
        .filter(|(n, _)| n == "bone_meal")
        .collect();
    assert_eq!(
        drops,
        vec![("bone_meal".to_string(), 1)],
        "expected 1x bone_meal pop:\n{}",
        show(&hev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/ComposterBlock.java:214-221`:
/// `hasAnalogOutputSignal = true`, `getAnalogOutputSignal` returns `state.getValue(LEVEL)` (`0..=8`).
/// EXPECT: a comparator behind a `composter` drives redstone wire to exact
///   `power=0`, `power=3`, `power=7`, and (after 20 ticks) `power=8`.
/// DETECTS: comparator ignoring composter fill level or clamping at 7 instead of 8.
#[tokio::test(start_paused = true)]
async fn composter_comparator_signal_matches_exact_fill_level_0_through_8() {
    let (s, a, y) = setup_controlled("pumpkin_pie").await;
    let cpos = [2, y, 0];
    let comp = [3, y, 0];
    let wire = [4, y, 0];
    for x in 2..=4 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
    }
    s.fixture_block(cpos, "composter", &[("level", "0")]).await;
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
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.tick(3).await;
    assert_prop(&a, wire, "redstone_wire", "power=0");

    for i in 1..=3 {
        use_on(&a, cpos, UP, face_center(UP), i);
        s.settle().await;
    }
    s.tick(3).await;
    assert_prop(&a, wire, "redstone_wire", "power=3");

    for i in 4..=7 {
        use_on(&a, cpos, UP, face_center(UP), i);
        s.settle().await;
    }
    s.tick(3).await;
    assert_prop(&a, wire, "redstone_wire", "power=7");

    s.tick(20).await;
    assert_prop(&a, cpos, "composter", "level=8");
    assert_prop(&a, wire, "redstone_wire", "power=8");
    a.assert_healthy();
}

// ============================================================================
// 14. JukeboxBlock (`JukeboxBlock.java`, `JukeboxBlockEntity.java`, `JukeboxSongs.java`)
// ============================================================================

/// VANILLA: `world/level/block/JukeboxBlock.java` + `JukeboxBlockEntity.java:73-75` +
/// `world/item/JukeboxSongs.java:47` (`THIRTEEN`: `comparatorOutput = 1`) +
/// `world/item/JukeboxSongPlayer.java:52,61` (`LevelEvent 1010` start, `1011` stop):
/// inserting `music_disc_13` sets `has_record=true`, consumes the disc, emits
/// `LevelEvent 1010`, and outputs comparator signal `1`. Right-clicking again
/// pops `music_disc_13`, resets `has_record=false`, emits `LevelEvent 1011`,
/// and drops comparator signal to `0`.
/// EXPECT: full insert -> comparator `1` -> eject -> `music_disc_13` drop -> comparator `0` cycle.
/// DETECTS: missing disc insertion/ejection, wrong comparator signal for disc 13, or missing level events.
#[tokio::test(start_paused = true)]
async fn jukebox_inserts_music_disc_13_outputs_comparator_1_and_ejects() {
    let (s, a, y) = setup_controlled("hand").await;
    let jpos = [2, y, 0];
    let comp = [3, y, 0];
    let wire = [4, y, 0];
    for x in 2..=4 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
    }
    s.fixture_block(jpos, "jukebox", &[("has_record", "false")])
        .await;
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
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.fixture_inventory(&a, &[(36, "music_disc_13", 1)]).await;
    s.tick(2).await;

    let ins_mark = a.mark();
    use_on(&a, jpos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(3).await;

    let ins_ev = a.events_since(ins_mark);
    assert_prop(&a, jpos, "jukebox", "has_record=true");
    assert!(
        held(&a).is_empty(),
        "music_disc_13 must be consumed into jukebox"
    );
    assert!(
        !level_events(&ins_ev, 1010).is_empty(),
        "inserting disc must emit LevelEvent 1010 (PLAY_RECORD):\n{}",
        show(&ins_ev)
    );
    assert_prop(&a, wire, "redstone_wire", "power=1");

    let ej_mark = a.mark();
    use_on(&a, jpos, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(3).await;

    let ej_ev = a.events_since(ej_mark);
    assert_prop(&a, jpos, "jukebox", "has_record=false");
    assert!(
        !level_events(&ej_ev, 1011).is_empty(),
        "ejecting disc must emit LevelEvent 1011 (STOP_RECORD):\n{}",
        show(&ej_ev)
    );
    let drops: Vec<_> = item_drops(&ej_ev)
        .into_iter()
        .filter_map(|(_, _, _, st)| st)
        .filter(|(n, _)| n == "music_disc_13")
        .collect();
    assert_eq!(
        drops,
        vec![("music_disc_13".to_string(), 1)],
        "expected ejected music_disc_13:\n{}",
        show(&ej_ev)
    );
    assert_prop(&a, wire, "redstone_wire", "power=0");
    a.assert_healthy();
}

/// VANILLA: `world/item/JukeboxSongs.java:48,61` (`CAT` -> `comparatorOutput = 2`,
/// `FIVE` -> `comparatorOutput = 15`) + `world/level/block/JukeboxBlock.java:89-104`
/// (`isSignalSource = true`, `ownSignal` returns `15` while `isPlaying()`).
/// EXPECT: `music_disc_cat` yields comparator `power=2` AND direct adjacent wire
///   `power=15`; replacing with `music_disc_5` yields comparator `power=15`.
/// DETECTS: hardcoded comparator output or missing jukebox playing direct signal 15.
#[tokio::test(start_paused = true)]
async fn jukebox_outputs_per_disc_comparator_signals_and_direct_signal_15_while_playing() {
    let (s, a, y) = setup_controlled("hand").await;
    let jpos = [2, y, 0];
    let comp = [3, y, 0];
    let comp_wire = [4, y, 0];
    let direct_wire = [2, y, 1];
    for p in [[2, y - 1, 0], [3, y - 1, 0], [4, y - 1, 0], [2, y - 1, 1]] {
        s.fixture_block(p, "stone", &[]).await;
    }
    s.fixture_block(jpos, "jukebox", &[("has_record", "false")])
        .await;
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
        comp_wire,
        "redstone_wire",
        &[("west", "side"), ("power", "0")],
    )
    .await;
    s.fixture_block(
        direct_wire,
        "redstone_wire",
        &[("north", "side"), ("power", "0")],
    )
    .await;
    s.fixture_inventory(&a, &[(36, "music_disc_cat", 1)]).await;
    s.tick(2).await;

    use_on(&a, jpos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(3).await;
    assert_prop(&a, comp_wire, "redstone_wire", "power=2");
    assert_prop(&a, direct_wire, "redstone_wire", "power=15");

    // Eject cat, insert disc 5 -> comparator signal 15.
    use_on(&a, jpos, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(3).await;
    assert_prop(&a, direct_wire, "redstone_wire", "power=0");

    s.fixture_inventory(&a, &[(36, "music_disc_5", 1)]).await;
    use_on(&a, jpos, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(3).await;
    assert_prop(&a, comp_wire, "redstone_wire", "power=15");
    assert_prop(&a, direct_wire, "redstone_wire", "power=15");
    a.assert_healthy();
}

// ============================================================================
// 15. LecternBlock (`LecternBlock.java`, `LecternBlockEntity.java`, `LecternMenu.java`)
// ============================================================================

/// VANILLA: `world/level/block/LecternBlock.java:116-145,212-243`:
/// right-clicking an empty `lectern` with `written_book` (`ItemTags.LECTERN_BOOKS`)
/// consumes 1 book, sets `has_book=true`, and plays `item.book.put` (`SoundSource.BLOCKS`,
/// vol `1.0`, pitch `1.0`). Right-clicking the populated lectern opens `MenuType.LECTERN`.
/// EXPECT: placing a `written_book` sets `has_book=true`, consumes the item, plays
///   `item.book.put`, and a subsequent click opens the `lectern` menu.
/// DETECTS: lectern rejecting written books, missing `item.book.put`, or failing to open lectern menu.
#[tokio::test(start_paused = true)]
async fn lectern_accepts_written_book_sets_has_book_and_opens_lectern_menu() {
    let (s, a, y) = setup_controlled("hand").await;
    let lpos = [2, y, 0];
    s.fixture_block(
        lpos,
        "lectern",
        &[
            ("facing", "west"),
            ("has_book", "false"),
            ("powered", "false"),
        ],
    )
    .await;
    fixture_written_book(&s, &a, 36, "Notes", "Tester", &["Page 1", "Page 2"]).await;

    let mark = a.mark();
    use_on(&a, lpos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;

    assert_prop(&a, lpos, "lectern", "has_book=true");
    assert!(
        held(&a).is_empty(),
        "written_book must be consumed onto lectern"
    );
    assert!(
        heard_sound(&a.events_since(mark), "item.book.put", SOURCE_BLOCKS),
        "expected item.book.put sound:\n{}",
        show(&a.events_since(mark))
    );

    let win = open_menu(&s, &a, lpos, UP, "lectern", 1, 2).await;
    close_menu(&s, &a, win).await;
    a.assert_healthy();
}

/// VANILLA: `world/level/block/entity/LecternBlockEntity.java:188-192` +
/// `world/level/block/LecternBlock.java:51,147-167` + `world/inventory/LecternMenu.java:14-17,46-63`:
/// `pageProgress = pageCount > 1 ? page / (pageCount - 1) : 1.0`,
/// `signal = floor(pageProgress * 14.0) + 1`. For a 5-page book:
/// page 0 -> `1`, page 2 -> `floor(0.5 * 14) + 1 = 8`, page 4 -> `15`.
/// Turning a page sets `powered=true` for `PAGE_CHANGE_IMPULSE_TICKS = 2` ticks
/// and emits `LevelEvent 1043` (`SOUND_PAGE_TURN`).
/// EXPECT: comparator reads `1` on page 0, `8` after jumping to page 2 (`button 102`),
///   `15` after jumping to page 4 (`button 104`), and page turns emit `LevelEvent 1043`
///   and pulse `lectern[powered=true]` for 2 ticks.
/// DETECTS: wrong lectern comparator formula, ignored `ContainerButtonClick`, or missing 2-tick page pulse.
#[tokio::test(start_paused = true)]
async fn lectern_comparator_reads_page_signal_and_page_turn_pulses_2_ticks() {
    let (s, a, y) = setup_controlled("hand").await;
    let lpos = [2, y, 0];
    let comp = [3, y, 0];
    let wire = [4, y, 0];
    for x in 2..=4 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
    }
    s.fixture_block(
        lpos,
        "lectern",
        &[
            ("facing", "north"),
            ("has_book", "false"),
            ("powered", "false"),
        ],
    )
    .await;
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
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    fixture_written_book(
        &s,
        &a,
        36,
        "Manual",
        "Tester",
        &["P0", "P1", "P2", "P3", "P4"],
    )
    .await;

    use_on(&a, lpos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(3).await;
    assert_prop(&a, lpos, "lectern", "has_book=true");
    assert_prop(&a, wire, "redstone_wire", "power=1");

    let win = open_menu(&s, &a, lpos, UP, "lectern", 1, 2).await;

    // Jump to page 2 (button 100 + 2 = 102) -> comparator = floor(2/4 * 14) + 1 = 8, 2-tick pulse + event 1043.
    let turn_mark = a.mark();
    a.send(container_button_click(win, 102));
    s.settle().await;
    assert_prop(&a, lpos, "lectern", "powered=true");
    s.tick(1).await;
    assert_prop(&a, lpos, "lectern", "powered=true");
    s.tick(1).await;
    assert_prop(&a, lpos, "lectern", "powered=false");
    s.tick(2).await;
    assert_prop(&a, wire, "redstone_wire", "power=8");
    assert!(
        !level_events(&a.events_since(turn_mark), 1043).is_empty(),
        "page turn must emit LevelEvent 1043:\n{}",
        show(&a.events_since(turn_mark))
    );

    // Jump to page 4 (button 100 + 4 = 104) -> comparator = floor(4/4 * 14) + 1 = 15.
    a.send(container_button_click(win, 104));
    s.settle().await;
    s.tick(3).await;
    assert_prop(&a, wire, "redstone_wire", "power=15");
    close_menu(&s, &a, win).await;
    a.assert_healthy();
}

// ============================================================================
// 16. NoteBlock (`world/level/block/NoteBlock.java`, `NoteBlockInstrument.java`)
// ============================================================================

/// VANILLA: `world/level/block/NoteBlock.java:102-155` + `server/level/ServerLevel.java:1336-1350`:
/// right-clicking cycles `note` `0 -> 1 -> ... -> 24 -> 0`, calls `level.blockEvent(pos, this, 0, 0)`,
/// and `triggerEvent` plays `block.note_block.<instrument>` on `SoundSource.RECORDS` (`2`)
/// at volume `3.0F` and pitch `2^((note - 12) / 12)`.
/// EXPECT: 25 right-clicks on a `note_block` over `grass_block` (`harp`) cycle
///   `note` through `1..=24` and wrap back to `0`, playing `block.note_block.harp`
///   with exact pitch `2^((note - 12) / 12)` (`1.0` at 12, `2.0` at 24, `0.5` at 0)
///   and emitting `BlockEvent(b0=0, b1=0)`.
/// DETECTS: wrong note wrap range, wrong pitch formula, wrong sound source/volume, or missing BlockEvent.
#[tokio::test(start_paused = true)]
async fn note_block_right_click_cycles_note_0_to_24_wraps_and_plays_exact_pitch() {
    let (s, a, y) = setup_controlled("hand").await;
    let npos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "grass_block", &[]).await;
    s.fixture_block(
        npos,
        "note_block",
        &[("instrument", "harp"), ("note", "0"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;

    let note_block_id = vanilla::block_id("note_block");
    for click in 1..=25 {
        let expected_note = click % 25;
        let mark = a.mark();
        use_on(&a, npos, WEST, face_center(WEST), click);
        s.settle().await;
        s.tick(1).await;

        assert_prop(&a, npos, "note_block", &format!("note={expected_note}"));
        let ev = a.events_since(mark);
        if matches!(expected_note, 1 | 12 | 24 | 0) {
            let expected_pitch = 2.0_f32.powf((expected_note - 12) as f32 / 12.0);
            let matching = sounds_named(&ev, "minecraft:block.note_block.harp");
            assert!(
                matching.iter().any(|(_, _, src, _, vol, pitch)| {
                    *src == SOURCE_RECORDS
                        && (*vol - 3.0).abs() < 1e-4
                        && (*pitch - expected_pitch).abs() < 1e-3
                }),
                "note={expected_note} expected block.note_block.harp (source=RECORDS(2), vol=3.0, pitch={expected_pitch}):\n{}",
                show(&ev)
            );
            assert!(
                ev.iter().any(|e| matches!(e.pkt, Cb::BlockEvent { pos, b0: 0, b1: 0, block } if pos == npos && block == note_block_id)),
                "note={expected_note} expected BlockEvent(0, 0) for note_block:\n{}",
                show(&ev)
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `world/level/block/NoteBlock.java:75-86`:
/// redstone rising edge (`!powered && hasNeighborSignal`) plays the current note
/// without cycling `NOTE` and sets `powered=true`; falling edge sets `powered=false`
/// without playing.
/// EXPECT: powering `note_block[note=12, powered=false]` plays `block.note_block.harp`
///   at pitch `1.0` and keeps `note=12`; unpowering sets `powered=false` silently.
/// DETECTS: redstone tuning the note block, missing rising-edge play, or playing on falling edge.
#[tokio::test(start_paused = true)]
async fn note_block_redstone_rising_edge_plays_without_cycling_note() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [2, y, 0];
    let npos = [3, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([3, y - 1, 0], "grass_block", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        npos,
        "note_block",
        &[("instrument", "harp"), ("note", "12"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;

    let m1 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, npos, "note_block", "powered=true");
    assert_prop(&a, npos, "note_block", "note=12");
    let ev1 = a.events_since(m1);
    assert!(
        sounds_named(&ev1, "minecraft:block.note_block.harp")
            .iter()
            .any(|(_, _, src, _, vol, pitch)| *src == SOURCE_RECORDS
                && (*vol - 3.0).abs() < 1e-4
                && (*pitch - 1.0).abs() < 1e-3),
        "rising edge must play harp at pitch 1.0:\n{}",
        show(&ev1)
    );

    let m2 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, npos, "note_block", "powered=false");
    assert_prop(&a, npos, "note_block", "note=12");
    assert!(
        sounds_named(&a.events_since(m2), "minecraft:block.note_block.harp").is_empty(),
        "falling edge must not play note_block sound"
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/NoteBlock.java:49-65,88-94`:
/// (a) `setInstrument` derives instrument from the block below (`stone` -> `basedrum`);
/// (b) `playNote` requires `level.getBlockState(pos.above()).isAir()` for base-block
/// instruments — a solid block directly above mutes sound/BlockEvent while still
/// allowing right-click to cycle `note`.
/// EXPECT: placing `note_block` on `stone` sets `instrument=basedrum` and plays
///   `block.note_block.basedrum`; placing `stone` directly above mutes sound while
///   still cycling `note`.
/// DETECTS: ignoring base block instrument or playing note blocks covered by solid blocks.
#[tokio::test(start_paused = true)]
async fn note_block_selects_instrument_from_block_below_and_requires_air_above() {
    let (s, a, y) = setup_controlled("note_block").await;
    let npos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.tick(1).await;

    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, npos, "note_block", "instrument=basedrum");

    s.fixture_inventory(&a, &[]).await;
    let m1 = a.mark();
    use_on(&a, npos, WEST, face_center(WEST), 2);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, npos, "note_block", "note=1");
    assert!(
        heard_sound(
            &a.events_since(m1),
            "block.note_block.basedrum",
            SOURCE_RECORDS
        ),
        "expected block.note_block.basedrum over stone:\n{}",
        show(&a.events_since(m1))
    );

    // Cover top with solid stone -> note still cycles (1 -> 2), but NO sound is emitted.
    s.fixture_block([2, y + 1, 0], "stone", &[]).await;
    s.tick(1).await;
    let m2 = a.mark();
    use_on(&a, npos, WEST, face_center(WEST), 3);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, npos, "note_block", "note=2");
    assert!(
        sounds_named(&a.events_since(m2), "minecraft:block.note_block.basedrum").is_empty(),
        "covered note_block (non-air above) must not play sound:\n{}",
        show(&a.events_since(m2))
    );
    a.assert_healthy();
}

// ============================================================================
// 17. BellBlock (`world/level/block/BellBlock.java`, `BellBlockEntity.java`)
// ============================================================================

/// VANILLA: `world/level/block/BellBlock.java:93-161` + `BellBlockEntity.java:93-104`:
/// `useWithoutItem` checks `isProperHit`: for `attachment=floor, facing=north`,
/// clicking a face on `facing.getAxis()` (`NORTH` or `SOUTH`) with `clickY <= 0.8124`
/// calls `attemptToRing`, which plays `SoundEvents.BELL_BLOCK` (`block.bell.use`,
/// `SoundSource.BLOCKS`, vol `2.0F`, pitch `1.0F`) and emits `BlockEvent(b0=1, b1=dir)`.
/// Clicking `UP` (`axis == Y`) fails `isProperHit` and does not ring.
/// EXPECT: clicking the `NORTH` face of a north-facing floor bell emits
///   `block.bell.use` (vol 2.0, pitch 1.0) and `BlockEvent(1, NORTH)`; clicking
///   the `UP` face does not ring it.
/// DETECTS: missing bell ring sound/event or skipping `isProperHit` face validation.
#[tokio::test(start_paused = true)]
async fn bell_right_click_on_proper_face_rings_with_sound_and_block_event() {
    let (s, a, y) = setup_controlled("hand").await;
    let bpos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        bpos,
        "bell",
        &[
            ("attachment", "floor"),
            ("facing", "north"),
            ("powered", "false"),
        ],
    )
    .await;
    s.tick(1).await;

    let bell_id = vanilla::block_id("bell");
    let m1 = a.mark();
    use_on(&a, bpos, NORTH, [0.5, 0.5, 0.0], 1);
    s.settle().await;
    s.tick(2).await;

    let ev1 = a.events_since(m1);
    assert!(
        sounds_named(&ev1, "minecraft:block.bell.use").iter().any(
            |(_, _, src, _, vol, pitch)| *src == SOURCE_BLOCKS
                && (*vol - 2.0).abs() < 1e-4
                && (*pitch - 1.0).abs() < 1e-4
        ),
        "expected block.bell.use (vol=2.0, pitch=1.0):\n{}",
        show(&ev1)
    );
    assert!(
        ev1.iter().any(|e| matches!(e.pkt, Cb::BlockEvent { pos, b0: 1, b1, block } if pos == bpos && b1 == NORTH && block == bell_id)),
        "expected BlockEvent(b0=1, b1=NORTH) for bell:\n{}",
        show(&ev1)
    );

    // Clicking UP face fails isProperHit -> must NOT ring.
    let m2 = a.mark();
    use_on(&a, bpos, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(2).await;
    let ev2 = a.events_since(m2);
    assert!(
        sounds_named(&ev2, "minecraft:block.bell.use").is_empty(),
        "clicking UP face of floor bell must not ring it:\n{}",
        show(&ev2)
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/BellBlock.java:63-74`:
/// `neighborChanged` checks `hasNeighborSignal`; on rising edge (`!powered && signal`),
/// calls `attemptToRing(level, pos, null)` (defaulting direction to `FACING`) and
/// sets `powered=true`. Falling edge sets `powered=false` silently.
/// EXPECT: toggling an adjacent lever ON sets `bell[powered=true]` and emits
///   `block.bell.use` + `BlockEvent(b0=1)`; toggling OFF sets `powered=false` without ringing.
/// DETECTS: redstone failing to ring bells or ringing on falling edge.
#[tokio::test(start_paused = true)]
async fn bell_redstone_rising_edge_rings_and_tracks_powered_state() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [2, y, 0];
    let bpos = [3, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([3, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        bpos,
        "bell",
        &[
            ("attachment", "floor"),
            ("facing", "north"),
            ("powered", "false"),
        ],
    )
    .await;
    s.tick(1).await;

    let bell_id = vanilla::block_id("bell");
    let m1 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, bpos, "bell", "powered=true");
    let ev1 = a.events_since(m1);
    assert!(
        heard_sound(&ev1, "block.bell.use", SOURCE_BLOCKS),
        "redstone rising edge must play block.bell.use:\n{}",
        show(&ev1)
    );
    assert!(
        ev1.iter().any(|e| matches!(e.pkt, Cb::BlockEvent { pos, b0: 1, block, .. } if pos == bpos && block == bell_id)),
        "redstone rising edge must emit bell BlockEvent(1):\n{}",
        show(&ev1)
    );

    let m2 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, bpos, "bell", "powered=false");
    assert!(
        sounds_named(&a.events_since(m2), "minecraft:block.bell.use").is_empty(),
        "redstone falling edge must not ring bell"
    );
    a.assert_healthy();
}

// ============================================================================
// 18. CandleBlock (`CandleBlock.java`, `AbstractCandleBlock.java`, `FlintAndSteelItem.java`)
// ============================================================================

/// VANILLA: `world/level/block/CandleBlock.java:62-88` + `AbstractCandleBlock.java:77-91`
/// + `world/item/FlintAndSteelItem.java:35,58-66`:
/// placing candles onto an existing `candle` increments `candles` `1 -> 2 -> 3 -> 4`
/// (capped at 4). Using `flint_and_steel` sets `lit=true` and wears the tool by 1.
/// Right-clicking a lit candle with an empty hand sets `lit=false` and plays
/// `block.candle.extinguish` (`SoundSource.BLOCKS`, vol `1.0`, pitch `1.0`).
/// EXPECT: 4 placements reach `candles=4,lit=false`, `flint_and_steel` sets
///   `lit=true` with wear 1, and empty-hand click sets `lit=false` + `block.candle.extinguish`.
/// DETECTS: broken candle stacking, flint_and_steel failing to light candles, or missing extinguish sound.
#[tokio::test(start_paused = true)]
async fn candle_stacks_1_to_4_lights_with_flint_and_steel_and_extinguishes_by_hand() {
    let (s, a, y) = setup_controlled("candle").await;
    let cpos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_inventory(&a, &[(36, "candle", 5)]).await;
    s.tick(1).await;

    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, cpos, "candle", "candles=1");
    assert_prop(&a, cpos, "candle", "lit=false");

    for count in 2..=4 {
        use_on(&a, cpos, UP, face_center(UP), count);
        s.settle().await;
        s.tick(1).await;
        assert_prop(&a, cpos, "candle", &format!("candles={count}"));
        assert_prop(&a, cpos, "candle", "lit=false");
    }
    assert_eq!(
        held(&a).count,
        1,
        "4 candles placed from stack of 5 must leave 1"
    );

    // Light with flint_and_steel -> lit=true, damage=1.
    s.fixture_inventory(&a, &[(36, "flint_and_steel", 1)]).await;
    use_on(&a, cpos, UP, face_center(UP), 5);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, cpos, "candle", "candles=4");
    assert_prop(&a, cpos, "candle", "lit=true");
    assert_eq!(
        held(&a).damage(),
        Some(1),
        "lighting candle must wear flint_and_steel by 1"
    );

    // Extinguish with empty hand -> lit=false + block.candle.extinguish.
    s.fixture_inventory(&a, &[]).await;
    let mark = a.mark();
    use_on(&a, cpos, UP, face_center(UP), 6);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, cpos, "candle", "lit=false");
    assert!(
        heard_sound(
            &a.events_since(mark),
            "block.candle.extinguish",
            SOURCE_BLOCKS
        ),
        "expected block.candle.extinguish:\n{}",
        show(&a.events_since(mark))
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/CandleBlock.java:43-45,115-130`:
/// `LIGHT_EMISSION = lit ? 3 * candles : 0` (`3`, `6`, `9`, `12`).
/// `placeLiquid` with `Fluids.WATER` on a lit candle sets `waterlogged=true`,
/// calls `extinguish` (`lit=false` + `block.candle.extinguish`), and clears its light.
/// EXPECT: `candle[candles=1,lit=true]` emits block light `3`; `candle[candles=4,lit=true]`
///   emits block light `12`; waterlogging the 4-candle cluster sets `waterlogged=true,lit=false`,
///   emits `block.candle.extinguish`, and drops its block light to `0`.
/// DETECTS: wrong `3 * candles` light formula or water failing to extinguish lit candles.
#[tokio::test(start_paused = true)]
async fn candle_emits_light_3_times_count_and_water_extinguishes_it() {
    let (s, a, y) = setup_controlled("water_bucket").await;
    let c1 = [4, y, 4];
    let c4 = [12, y, 4];
    s.fixture_block([4, y - 1, 4], "stone", &[]).await;
    s.fixture_block([12, y - 1, 4], "stone", &[]).await;
    s.fixture_block(
        c1,
        "candle",
        &[("candles", "1"), ("lit", "true"), ("waterlogged", "false")],
    )
    .await;
    s.fixture_block(
        c4,
        "candle",
        &[("candles", "4"), ("lit", "true"), ("waterlogged", "false")],
    )
    .await;
    s.tick(2).await;

    let lit_viewer = s.join("CandleLitViewer").await;
    assert_eq!(
        block_light_at(&lit_viewer, c1),
        3,
        "1 lit candle must emit block light 3"
    );
    assert_eq!(
        block_light_at(&lit_viewer, c4),
        12,
        "4 lit candles must emit block light 12"
    );
    lit_viewer.assert_healthy();

    // Stand near [12, y, 4] and pour water_bucket directly onto the candle to waterlog & extinguish it.
    send_step(&a, [10.5, f64::from(y), 4.5], -90.0, 45.0, true);
    s.fixture_inventory(&a, &[(36, "water_bucket", 1)]).await;
    s.tick(1).await;
    let mark = a.mark();
    a.send(out::use_item(0, 1, -90.0, 45.0));
    s.settle().await;
    s.tick(2).await;

    assert_prop(&a, c4, "candle", "waterlogged=true");
    assert_prop(&a, c4, "candle", "lit=false");
    assert!(
        heard_sound(
            &a.events_since(mark),
            "block.candle.extinguish",
            SOURCE_BLOCKS
        ),
        "waterlogging lit candle must play block.candle.extinguish:\n{}",
        show(&a.events_since(mark))
    );
    let wet_viewer = s.join("CandleWetViewer").await;
    assert_eq!(
        block_light_at(&wet_viewer, c4),
        0,
        "extinguished candle must emit block light 0"
    );
    wet_viewer.assert_healthy();
    a.assert_healthy();
}

// ============================================================================
// 19. RespawnAnchorBlock (`world/level/block/RespawnAnchorBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/RespawnAnchorBlock.java:62-70,158-164,188-199`:
/// right-clicking with `glowstone` increments `charges` `0 -> 1 -> 2 -> 3 -> 4`,
/// consuming 1 `glowstone` and playing `block.respawn_anchor.charge` (`SoundSource.BLOCKS`,
/// vol `1.0`, pitch `1.0`). Comparator signal is `floor(charges / 4.0 * 15.0)`
/// (`0 -> 0`, `1 -> 3`, `2 -> 7`, `3 -> 11`, `4 -> 15`).
/// EXPECT: 4 `glowstone` clicks advance `charges` 1..=4, play `block.respawn_anchor.charge`,
///   consume 4 glowstone, and drive comparator output to `0, 3, 7, 11, 15`.
/// DETECTS: wrong charge cap, missing charge sound, or wrong comparator scaling.
#[tokio::test(start_paused = true)]
async fn respawn_anchor_charges_0_to_4_with_glowstone_and_outputs_comparator_signal() {
    let (s, a, y) = setup_controlled("glowstone").await;
    let apos = [2, y, 0];
    let comp = [3, y, 0];
    let wire = [4, y, 0];
    for x in 2..=4 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
    }
    s.fixture_block(apos, "respawn_anchor", &[("charges", "0")])
        .await;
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
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.fixture_inventory(&a, &[(36, "glowstone", 6)]).await;
    s.tick(3).await;
    assert_prop(&a, wire, "redstone_wire", "power=0");

    for (charge, expected_power) in [(1, 3), (2, 7), (3, 11), (4, 15)] {
        let mark = a.mark();
        use_on(&a, apos, WEST, face_center(WEST), charge);
        s.settle().await;
        s.tick(3).await;
        assert_prop(&a, apos, "respawn_anchor", &format!("charges={charge}"));
        assert_eq!(held(&a).count, 6 - charge);
        assert!(
            heard_sound(
                &a.events_since(mark),
                "block.respawn_anchor.charge",
                SOURCE_BLOCKS
            ),
            "expected block.respawn_anchor.charge at charges={charge}:\n{}",
            show(&a.events_since(mark))
        );
        assert_prop(
            &a,
            wire,
            "redstone_wire",
            &format!("power={expected_power}"),
        );
    }
    a.assert_healthy();
}

/// VANILLA: `world/level/block/RespawnAnchorBlock.java:73-82,130-156`:
/// using a charged (`charges >= 1`) `respawn_anchor` when `RESPAWN_ANCHOR_WORKS`
/// is false (Overworld) removes the anchor and calls
/// `level.explode(null, badRespawnPointExplosion, ..., 5.0F, true, BLOCK)`.
/// EXPECT: right-clicking `respawn_anchor[charges=1]` with an empty hand in the
///   Overworld removes the block, emits `Cb::Explode` with `radius == 5.0`, and
///   deals `minecraft:bad_respawn_point` damage to the nearby player.
/// DETECTS: allowing respawn anchor spawn-set in Overworld or missing radius-5 explosion.
#[tokio::test(start_paused = true)]
async fn respawn_anchor_explodes_when_used_in_overworld() {
    let (s, a, y) = setup_controlled("hand").await;
    let apos = [2, y, 0];
    s.fixture_block(apos, "respawn_anchor", &[("charges", "1")])
        .await;
    s.tick(1).await;

    let bad_respawn = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:bad_respawn_point")
        .expect("minecraft:bad_respawn_point damage_type");
    let mark = a.mark();
    use_on(&a, apos, WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    assert_eq!(
        block_at(&a, apos),
        vanilla::default_state("air"),
        "exploded respawn_anchor must be removed"
    );
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::Explode { radius, .. } if (radius - 5.0).abs() < 1e-4)),
        "expected Cb::Explode(radius=5.0) from Overworld respawn anchor:\n{}",
        show(&ev)
    );
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::DamageEvent { id, source_type, .. } if id == a.entity() && source_type == bad_respawn)),
        "expected minecraft:bad_respawn_point DamageEvent:\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

// ============================================================================
// 20. LightningRodBlock (`world/level/block/LightningRodBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/LightningRodBlock.java:40-88,106-123`:
/// (a) `getStateForPlacement` sets `FACING = clickedFace` and `WATERLOGGED` from
/// replaced water source;
/// (b) `isSignalSource = true`, `ownSignal = powered ? 15 : 0`,
/// `getDirectSignal(dir) = powered && facing == dir ? 15 : 0` (strongly powers
/// `pos.relative(facing.getOpposite())`);
/// (c) `onPlace` with `powered=true` schedules `ACTIVATION_TICKS = 8` ticks,
/// after which `tick` sets `powered=false`.
/// EXPECT: floor placement sets `facing=up`, side placement sets `facing=east`,
///   placement inside water sets `waterlogged=true`; a `lightning_rod[facing=up,powered=true]`
///   strongly powers the stone block beneath it (driving adjacent wire to `power=15`)
///   and resets to `powered=false` after 8 ticks.
/// DETECTS: wrong rod facing/waterlogging, missing strong direct power, or wrong 8-tick pulse.
#[tokio::test(start_paused = true)]
async fn lightning_rod_placement_waterlogging_and_powered_8_tick_direct_signal() {
    let (s, a, y) = setup_controlled("lightning_rod").await;
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([2, y, 2], "stone", &[]).await;
    // Walled water cell for waterlogged placement at [2, y, -2].
    for p in [
        [2, y - 1, -2],
        [1, y, -2],
        [3, y, -2],
        [2, y, -3],
        [2, y, -1],
    ] {
        s.fixture_block(p, "stone", &[]).await;
    }
    s.fixture_block([2, y, -2], "water", &[("level", "0")])
        .await;
    s.tick(1).await;

    // 1. Floor placement -> facing=up, waterlogged=false.
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, [2, y, 0], "lightning_rod", "facing=up");
    assert_prop(&a, [2, y, 0], "lightning_rod", "waterlogged=false");
    assert_prop(&a, [2, y, 0], "lightning_rod", "powered=false");

    // 2. Side placement on EAST face -> facing=east.
    use_on(&a, [2, y, 2], EAST, face_center(EAST), 2);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, [3, y, 2], "lightning_rod", "facing=east");

    // 3. Placement into water source -> waterlogged=true.
    use_on(&a, [2, y - 1, -2], UP, face_center(UP), 3);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, [2, y, -2], "lightning_rod", "facing=up");
    assert_prop(&a, [2, y, -2], "lightning_rod", "waterlogged=true");

    // 4. Powered rod [2, y+1, 4] facing=up strongly powers stone [2, y, 4] -> wire [3, y, 4] = 15, then turns off at tick 8.
    let support = [2, y, 4];
    let rod = [2, y + 1, 4];
    let wire = [3, y, 4];
    s.fixture_block([3, y - 1, 4], "stone", &[]).await;
    s.fixture_block(support, "stone", &[]).await;
    s.fixture_block(wire, "redstone_wire", &[("west", "side"), ("power", "0")])
        .await;
    s.fixture_block(
        rod,
        "lightning_rod",
        &[
            ("facing", "up"),
            ("powered", "true"),
            ("waterlogged", "false"),
        ],
    )
    .await;
    s.tick(1).await;
    assert_prop(&a, wire, "redstone_wire", "power=15");
    s.tick(8).await;
    assert_prop(&a, rod, "lightning_rod", "powered=false");
    assert_prop(&a, wire, "redstone_wire", "power=0");
    a.assert_healthy();
}

// ============================================================================
// 21. BedBlock (`BedBlock.java`, `AbstractBedBlock.java`, `Blocks.java`, `Entity.java`)
// ============================================================================

/// VANILLA: `world/level/block/AbstractBedBlock.java:148-183,273-278`:
/// placing a bed creates `part=foot` at `clickedPos` and `part=head` at
/// `clickedPos.relative(facing)`. Breaking either half removes the partner via
/// `updateShape` (`Blocks.AIR`) and drops exactly 1 bed item.
/// EXPECT: placing `white_bed` facing east creates `foot` at `[2, y, 0]` and
///   `head` at `[3, y, 0]`; breaking `foot` removes `head` (dropping 1 `white_bed`),
///   and on a second placement breaking `head` removes `foot` (dropping 1 `white_bed`).
/// DETECTS: single-block bed placement, orphaned partner half, or duplicate 2-bed drops.
#[tokio::test(start_paused = true)]
async fn bed_two_part_placement_and_breaking_either_half_removes_both() {
    let (s, a, y) = setup_controlled("white_bed").await;
    let foot = [2, y, 0];
    let head = [3, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([3, y - 1, 0], "stone", &[]).await;
    // Look east (yaw = -90) so horizontalDirection = EAST.
    send_step(&a, [0.5, f64::from(y), 0.5], -90.0, 20.0, true);
    s.tick(1).await;

    // 1. Place bed, break FOOT -> both halves air + 1x white_bed drop.
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, foot, "white_bed", "part=foot");
    assert_prop(&a, foot, "white_bed", "facing=east");
    assert_prop(&a, head, "white_bed", "part=head");
    assert_prop(&a, head, "white_bed", "facing=east");

    let m1 = a.mark();
    // Bed hardness 0.2 -> 6 ticks by hand >= 1.0 (use 7 ticks).
    s.fixture_inventory(&a, &[]).await;
    mine_full(&s, &a, foot, 7, 2).await;
    assert_eq!(block_at(&a, foot), vanilla::default_state("air"));
    assert_eq!(
        block_at(&a, head),
        vanilla::default_state("air"),
        "head must break when foot is broken"
    );
    let drops1: i32 = item_drops(&a.events_since(m1))
        .into_iter()
        .filter_map(|(_, _, _, st)| st)
        .filter(|(n, _)| n == "white_bed")
        .map(|(_, c)| c)
        .sum();
    assert_eq!(drops1, 1, "breaking foot must drop exactly 1 white_bed");

    // 2. Place bed again, break HEAD -> both halves air + 1x white_bed drop.
    s.fixture_inventory(&a, &[(36, "white_bed", 1)]).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 4);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, head, "white_bed", "part=head");

    let m2 = a.mark();
    s.fixture_inventory(&a, &[]).await;
    mine_full(&s, &a, head, 7, 5).await;
    assert_eq!(block_at(&a, head), vanilla::default_state("air"));
    assert_eq!(
        block_at(&a, foot),
        vanilla::default_state("air"),
        "foot must break when head is broken"
    );
    let drops2: i32 = item_drops(&a.events_since(m2))
        .into_iter()
        .filter_map(|(_, _, _, st)| st)
        .filter(|(n, _)| n == "white_bed")
        .map(|(_, c)| c)
        .sum();
    assert_eq!(drops2, 1, "breaking head must drop exactly 1 white_bed");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/Blocks.java:289` (`bounceRestitution(0.75F).fallDistanceReduction(0.5F)`),
/// `world/level/block/Block.java:468-472` (`reducedFallDistance = fallDistance * (1.0 - 0.5)`),
/// `world/entity/LivingEntity.java:1962-1974` (`floor(reducedFallDistance + 1e-6 - 3.0)`),
/// `world/entity/Entity.java:880-934` (`restituteMovementAfterCollisions` rebounds upward with 0.75 restitution).
/// EXPECT:
///   (a) player falling `10.0` blocks onto a `white_bed` (`y + 10.5625 -> y + 0.5625`)
///       takes `floor(10.0 * 0.5 - 3.0) = 2.0` damage (`20.0 -> 18.0`), versus `7.0` on stone;
///   (b) a server-simulated `pig` dropped onto the bed rebounds upward (`vy > 0` / positive Y delta).
/// DETECTS: bed applying full fall damage, using pre-26.3 damage halving (3 instead of 2), or missing upward bounce.
#[tokio::test(start_paused = true)]
async fn bed_reduces_fall_distance_by_50_percent_and_bounces_falling_mob() {
    let (s, a, y) = setup_controlled("hand").await;
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([3, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        [2, y, 0],
        "white_bed",
        &[("facing", "east"), ("part", "foot"), ("occupied", "false")],
    )
    .await;
    s.fixture_block(
        [3, y, 0],
        "white_bed",
        &[("facing", "east"), ("part", "head"), ("occupied", "false")],
    )
    .await;
    s.tick(1).await;

    // Part A: 10-block fall onto bed top (height 9/16 = 0.5625) -> 10 * 0.5 = 5.0 effective -> 2.0 damage.
    let bed_top = f64::from(y) + 0.5625;
    fall_onto(&s, &a, bed_top + 10.0, [2.5, bed_top, 0.5], 1.0).await;
    s.tick(2).await;
    let hp = a.st().health.expect("health").0;
    assert_eq!(
        hp, 18.0,
        "10-block fall onto bed (fallDistanceReduction=0.5) must deal 2.0 damage (20 -> 18), got {hp}"
    );

    // Move player away, spawn a pig 4.5 blocks above the bed, and observe upward bounce after impact.
    send_step(&a, [0.5, f64::from(y), 4.5], 0.0, 0.0, true);
    s.tick(1).await;
    let pig_id = s.fixture_mob("pig", [2.5, f64::from(y) + 4.5, 0.5]).await;
    let mut min_y = f64::INFINITY;
    let mut bounced_up = false;
    let mark = a.mark();
    for _ in 0..40 {
        s.tick(1).await;
        if let Some(ent) = a.st().entities.get(&pig_id) {
            let py = ent.pos[1];
            if py < min_y {
                min_y = py;
            } else if min_y <= bed_top + 0.35 && py > min_y + 0.15 {
                bounced_up = true;
                break;
            }
        }
    }
    let ev = a.events_since(mark);
    let upward_vel = ev
        .iter()
        .any(|e| matches!(e.pkt, Cb::EntityMotion { id, vel } if id == pig_id && vel[1] > 0.15));
    assert!(
        bounced_up || upward_vel,
        "pig dropped onto bed (bounceRestitution=0.75) must bounce upward (min_y={min_y}):\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

// ============================================================================
// 22. ShulkerBoxBlock (`ShulkerBoxBlock.java`, `ShulkerBoxBlockEntity.java`, `BlockLootSubProvider.java`)
// ============================================================================

/// VANILLA: `world/level/block/ShulkerBoxBlock.java:65-79,92-94` +
/// `ShulkerBoxBlockEntity.java:41,274-276` + `data/loot/BlockLootSubProvider.java:177-179`:
/// opening a `shulker_box` opens `MenuType.SHULKER_BOX` (27 container + 36 player = 63 slots).
/// Breaking the shulker box drops a `shulker_box` item with `DataComponents.CONTAINER`
/// copying the stored items (`CopyComponentsFunction`).
/// EXPECT: placing `shulker_box`, opening `shulker_box` (63 slots), moving `16x diamond`
///   into slot 0, closing, and mining it with `diamond_pickaxe` spawns a `shulker_box`
///   item entity whose `container` component contains `16x diamond` at slot 0.
/// DETECTS: wrong shulker menu type, lost items on break, or missing `container` component on drop.
#[tokio::test(start_paused = true)]
async fn shulker_box_opens_27_slot_menu_and_break_preserves_container_component() {
    let (s, a, y) = setup_controlled("shulker_box").await;
    let spos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_inventory(&a, &[(36, "shulker_box", 1)]).await;
    s.tick(1).await;

    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, spos, "shulker_box", "facing=up");

    // Put 16 diamonds in hotbar slot 0 (menu slot 54 in 27+36 shulker menu), store in shulker slot 0.
    s.fixture_inventory(&a, &[(36, "diamond", 16)]).await;
    let win = open_menu(&s, &a, spos, UP, "shulker_box", 63, 2).await;
    move_stack_in_menu(&s, &a, win, 54, 0).await;
    let slot0 = a.st().window_items[0].clone();
    assert_eq!(
        (slot0.name(), slot0.count),
        ("diamond", 16),
        "shulker box slot 0 must hold 16 diamonds"
    );
    close_menu(&s, &a, win).await;

    // Mine shulker_box (strength 2.0, diamond_pickaxe speed 8.0 -> 8 ticks >= 1.0).
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1)]).await;
    let mark = a.mark();
    mine_full(&s, &a, spos, 8, 3).await;
    assert_eq!(block_at(&a, spos), vanilla::default_state("air"));

    let ev = a.events_since(mark);
    let container_id = vanilla::component_id("container");
    let dropped_shulker = spawned_item_stacks(&ev)
        .into_iter()
        .find(|st| st.name() == "shulker_box")
        .unwrap_or_else(|| {
            panic!(
                "mining shulker_box must drop a shulker_box item:\n{}",
                show(&ev)
            )
        });
    let contents = dropped_shulker
        .components
        .iter()
        .find_map(|(cid, comp)| match comp {
            Component::Container(items) if *cid == container_id => Some(items.clone()),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "dropped shulker_box must carry `container` data component, got {}",
                dropped_shulker.show()
            )
        });
    let slot0 = contents
        .first()
        .and_then(|o| o.as_ref())
        .expect("shulker_box container slot 0 must contain stored stack");
    assert_eq!(
        (slot0.name(), slot0.count),
        ("diamond", 16),
        "dropped shulker_box container slot 0 must preserve 16x diamond"
    );
    a.assert_healthy();
}

// ============================================================================
// 23. EnderChestBlock (`world/level/block/EnderChestBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/EnderChestBlock.java:74-100`:
/// `useWithoutItem` opens `ChestMenu.threeRows` (`generic_9x3`, 63 slots) backed by
/// `player.getEnderChestInventory()`, which is strictly per-player.
/// EXPECT: Player A stores `5x diamond` in slot 0 of an `ender_chest`; Player B
///   opening the SAME `ender_chest` sees slot 0 empty and stores `3x emerald`;
///   Player A re-opening the SAME `ender_chest` still sees `5x diamond` in slot 0.
/// DETECTS: ender chest sharing global container state across players.
#[tokio::test(start_paused = true)]
async fn ender_chest_isolates_per_player_inventories_on_same_block() {
    let (s, a, y) = setup_controlled("hand").await;
    let b = s.join("PlayerB").await;
    send_step(&b, [0.5, f64::from(y), 2.5], -45.0, 0.0, true);
    let epos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        epos,
        "ender_chest",
        &[("facing", "west"), ("waterlogged", "false")],
    )
    .await;
    s.fixture_inventory(&a, &[(36, "diamond", 5)]).await;
    s.fixture_inventory(&b, &[(36, "emerald", 3)]).await;
    s.tick(1).await;

    // Player A stores 5x diamond in slot 0.
    let win_a1 = open_menu(&s, &a, epos, UP, "generic_9x3", 63, 1).await;
    move_stack_in_menu(&s, &a, win_a1, 54, 0).await;
    let a1_slot0 = a.st().window_items[0].clone();
    assert_eq!((a1_slot0.name(), a1_slot0.count), ("diamond", 5));
    close_menu(&s, &a, win_a1).await;

    // Player B opens the SAME ender_chest -> slot 0 must be empty, then stores 3x emerald.
    let win_b = open_menu(&s, &b, epos, UP, "generic_9x3", 63, 1).await;
    let b_initial = b.st().window_items[0].clone();
    assert!(
        b_initial.is_empty(),
        "Player B must NOT see Player A's ender chest contents, got {}",
        b_initial.show()
    );
    move_stack_in_menu(&s, &b, win_b, 54, 0).await;
    let b_after = b.st().window_items[0].clone();
    assert_eq!((b_after.name(), b_after.count), ("emerald", 3));
    close_menu(&s, &b, win_b).await;

    // Player A re-opens -> still sees 5x diamond, isolated from Player B's emerald.
    let win_a2 = open_menu(&s, &a, epos, UP, "generic_9x3", 63, 2).await;
    let a2_slot0 = a.st().window_items[0].clone();
    assert_eq!(
        (a2_slot0.name(), a2_slot0.count),
        ("diamond", 5),
        "Player A's ender chest must retain 5x diamond"
    );
    close_menu(&s, &a, win_a2).await;
    b.assert_healthy();
    a.assert_healthy();
}

// ============================================================================
// 24. BarrelBlock vs ChestBlock (`BarrelBlock.java`, `ChestBlock.java`)
// ============================================================================

/// VANILLA: `world/level/block/BarrelBlock.java:37-49` vs
/// `world/level/block/ChestBlock.java:322-330`:
/// `BarrelBlock.useWithoutItem` opens `generic_9x3` (63 slots) unconditionally,
/// even when a solid opaque block sits directly above. `ChestBlock.isBlockedChestByBlock`
/// checks `level.getBlockState(pos.above()).isRedstoneConductor(...)` and refuses
/// to open the chest menu when a solid block (`stone`) is directly above.
/// EXPECT: with `stone` directly above both a `barrel` and a `chest`, right-clicking
///   the `barrel` opens `generic_9x3` (63 slots), while right-clicking the `chest`
///   emits no `OpenScreen`.
/// DETECTS: blocking barrels under solid blocks or failing to block chests under solid blocks.
#[tokio::test(start_paused = true)]
async fn barrel_opens_with_solid_block_above_while_chest_is_blocked() {
    let (s, a, y) = setup_controlled("hand").await;
    let barrel = [2, y, 0];
    let chest = [2, y, 2];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([2, y - 1, 2], "stone", &[]).await;
    s.fixture_block(barrel, "barrel", &[("facing", "west"), ("open", "false")])
        .await;
    s.fixture_block([2, y + 1, 0], "stone", &[]).await;
    s.fixture_block(
        chest,
        "chest",
        &[
            ("facing", "west"),
            ("type", "single"),
            ("waterlogged", "false"),
        ],
    )
    .await;
    s.fixture_block([2, y + 1, 2], "stone", &[]).await;
    s.tick(1).await;

    // Barrel opens generic_9x3 despite solid stone directly above.
    let win = open_menu(&s, &a, barrel, WEST, "generic_9x3", 63, 1).await;
    close_menu(&s, &a, win).await;

    // Chest with solid stone directly above must NOT emit OpenScreen.
    let mark = a.mark();
    use_on(&a, chest, WEST, face_center(WEST), 2);
    s.settle().await;
    s.tick(3).await;
    let ev = a.events_since(mark);
    assert!(
        opened_menus(&ev).is_empty(),
        "chest with solid stone directly above must be blocked from opening:\n{}",
        show(&ev)
    );
    a.assert_healthy();
}
