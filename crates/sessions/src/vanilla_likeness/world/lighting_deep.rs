use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec};
use crate::vanilla_likeness::vanilla::{self, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS};

async fn start_server() -> Server {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    s
}

#[derive(Clone, Debug)]
struct LightLayers {
    sky_mask: u64,
    block_mask: u64,
    empty_sky_mask: u64,
    empty_block_mask: u64,
    sky_updates: Vec<[u8; 2048]>,
    block_updates: Vec<[u8; 2048]>,
}

impl LightLayers {
    fn sky_light(&self, world_pos: [i32; 3]) -> Option<u8> {
        layer_value(
            self.sky_mask,
            self.empty_sky_mask,
            &self.sky_updates,
            world_pos,
        )
    }

    fn block_light(&self, world_pos: [i32; 3]) -> Option<u8> {
        layer_value(
            self.block_mask,
            self.empty_block_mask,
            &self.block_updates,
            world_pos,
        )
    }
}

fn light_section(y: i32) -> u32 {
    ((y - OVERWORLD_MIN_Y).div_euclid(16) + 1) as u32
}

fn layer_value(
    mask: u64,
    empty_mask: u64,
    updates: &[[u8; 2048]],
    world_pos: [i32; 3],
) -> Option<u8> {
    let sec = light_section(world_pos[1]);
    let bit = 1u64 << sec;
    if empty_mask & bit != 0 {
        return Some(0);
    }
    if mask & bit == 0 {
        return None;
    }
    let layer = &updates[(mask & (bit - 1)).count_ones() as usize];
    let lx = world_pos[0].rem_euclid(16) as usize;
    let ly = world_pos[1].rem_euclid(16) as usize;
    let lz = world_pos[2].rem_euclid(16) as usize;
    // `DataLayer.getIndex`: y << 8 | z << 4 | x, lower nibble first.
    let idx = (ly << 8) | (lz << 4) | lx;
    Some((layer[idx / 2] >> (4 * (idx % 2))) & 0x0f)
}

fn read_mask(r: &mut Rd<'_>) -> u64 {
    let bits = OVERWORLD_SECTIONS + 2;
    let len = usize::try_from(r.varint().unwrap()).unwrap();
    assert!(
        len <= bits.div_ceil(8),
        "invalid overworld light mask length {len}"
    );
    let mut bytes = [0u8; 8];
    bytes[..len].copy_from_slice(r.take(len).unwrap());
    let mask = u64::from_le_bytes(bytes);
    assert_eq!(mask >> bits, 0, "light mask includes out-of-range sections");
    mask
}

fn read_layers(r: &mut Rd<'_>, mask: u64) -> Vec<[u8; 2048]> {
    let count = r.varint().unwrap();
    assert_eq!(
        count as u32,
        mask.count_ones(),
        "one 2048-byte DataLayer per populated mask bit"
    );
    (0..count)
        .map(|_| {
            assert_eq!(r.varint().unwrap(), 2048, "DataLayer length");
            let mut arr = [0u8; 2048];
            arr.copy_from_slice(r.take(2048).unwrap());
            arr
        })
        .collect()
}

/// Decodes `ClientboundLightUpdatePacketData` (`skyYMask`, `blockYMask`,
/// `emptySkyYMask`, `emptyBlockYMask`, `skyUpdates`, `blockUpdates`).
fn read_light_data(r: &mut Rd<'_>) -> LightLayers {
    let sky_mask = read_mask(r);
    let block_mask = read_mask(r);
    let empty_sky_mask = read_mask(r);
    let empty_block_mask = read_mask(r);
    assert_eq!(
        (sky_mask & empty_sky_mask, block_mask & empty_block_mask),
        (0, 0),
        "populated and empty light masks must be disjoint"
    );
    let sky_updates = read_layers(r, sky_mask);
    let block_updates = read_layers(r, block_mask);
    LightLayers {
        sky_mask,
        block_mask,
        empty_sky_mask,
        empty_block_mask,
        sky_updates,
        block_updates,
    }
}

/// Extracts `LightLayers` from `Cb::Chunk { x, z, .. }` in `ClientState`.
fn chunk_light(client: &Client, chunk_x: i32, chunk_z: i32) -> LightLayers {
    let raw = {
        client
            .st()
            .events
            .iter()
            .rev()
            .find_map(|e| match e.pkt {
                Cb::Chunk { x, z, .. } if x == chunk_x && z == chunk_z => Some(e.raw.clone()),
                _ => None,
            })
            .unwrap_or_else(|| panic!("missing chunk ({chunk_x}, {chunk_z})"))
    };
    let mut r = Rd::new(&raw);
    assert_eq!((r.i32().unwrap(), r.i32().unwrap()), (chunk_x, chunk_z));
    // Heightmaps
    for _ in 0..r.varint().unwrap() {
        r.varint().unwrap();
        let len = usize::try_from(r.varint().unwrap()).unwrap();
        r.take(8 * len).unwrap();
    }
    // Chunk sections buffer
    let sec_len = usize::try_from(r.varint().unwrap()).unwrap();
    r.take(sec_len).unwrap();
    // BlockEntityInfo list
    let be_count = r.varint().unwrap();
    for _ in 0..be_count {
        r.u8().unwrap(); // packedXZ
        r.i16().unwrap(); // y
        r.varint().unwrap(); // type
        if r.bool().unwrap() {
            r.nbt().unwrap();
        }
    }
    let light = read_light_data(&mut r);
    r.finish().unwrap();
    light
}

/// Decodes `ClientboundLightUpdatePacket` (`play_cb::LIGHT_UPDATE = 0x31`) for `(chunk_x, chunk_z)`.
fn light_updates_for(ev: &[Event], chunk_x: i32, chunk_z: i32) -> Vec<LightLayers> {
    ev.iter()
        .filter_map(|e| {
            if let Cb::Other { id, .. } = &e.pkt
                && *id == vanilla::play_cb::LIGHT_UPDATE
            {
                let mut r = Rd::new(&e.raw);
                let x = r.varint().unwrap();
                let z = r.varint().unwrap();
                let light = read_light_data(&mut r);
                r.finish().unwrap();
                if x == chunk_x && z == chunk_z {
                    return Some(light);
                }
            }
            None
        })
        .collect()
}

fn block_light_at(client: &Client, pos: [i32; 3]) -> u8 {
    let cx = pos[0].div_euclid(16);
    let cz = pos[2].div_euclid(16);
    chunk_light(client, cx, cz)
        .block_light(pos)
        .unwrap_or_else(|| panic!("no block light layer for {pos:?}"))
}

fn sky_light_at(client: &Client, pos: [i32; 3]) -> u8 {
    let cx = pos[0].div_euclid(16);
    let cz = pos[2].div_euclid(16);
    chunk_light(client, cx, cz)
        .sky_light(pos)
        .unwrap_or_else(|| panic!("no sky light layer for {pos:?}"))
}

/// VANILLA: `world/level/block/Blocks.java` gives `GLOWSTONE` (`15`),
/// `SEA_LANTERN` (`15`), `LAVA` (`15`), and `FURNACE` (`litBlockEmission(13)`).
/// `BlockLightEngine.propagateIncrease` sets emitter cell to `emission` and
/// attenuates strictly by Manhattan distance `max(0, emission - (dx + dy + dz))`.
/// EXPECT: `glowstone`, `sea_lantern`, `lava[level=0]` emit `15` at source, `14`
///   orthogonally (`d=1`), `13` at `d=2`, and `12` at `(dx=1, dy=1, dz=1)` (`d=3`);
///   `furnace[lit=true]` emits `13` -> `12` -> `11` -> `10`.
/// DETECTS: wrong emitter light values (e.g. lit furnace 15 vs 13), missing lava
///   or sea_lantern emission, or Euclidean instead of Manhattan falloff.
#[tokio::test(start_paused = true)]
async fn level_15_emitters_and_lit_furnace_13_manhattan_attenuation() {
    let cases: [(&str, &[(&str, &str)], u8); 4] = [
        ("glowstone", &[], 15),
        ("sea_lantern", &[], 15),
        ("lava", &[("level", "0")], 15),
        ("furnace", &[("lit", "true")], 13),
    ];

    for (block, props, emission) in cases {
        let s = start_server().await;
        // The lava source floats on air. `LavaFluid.getTickDelay` is 30
        // ticks in the overworld, so it has not spread yet when observed,
        // which the elapsed-tick check below enforces. Flowing lava under the
        // source would emit 15 at (0, -1, 0) instead of 14. (Cleaned
        // 2026-12-06: the timing was previously an unchecked assumption.)
        let src = [4, 66, 4];
        let placed_at = s.now();
        s.fixture_block(src, block, props).await;
        s.tick(3).await;
        let view = s.join("View").await;
        let elapsed = s.now() - placed_at;
        assert!(
            elapsed < 30,
            "{block}: observed {elapsed} ticks after placement; lava would have spread by tick 30"
        );

        assert_eq!(block_light_at(&view, src), emission, "{block} source light");
        for (dx, dy, dz) in [
            (1i32, 0i32, 0i32),
            (-1, 0, 0),
            (0, 1, 0),
            (0, -1, 0),
            (0, 0, 1),
            (0, 0, -1),
            (2, 0, 0),
            (1, 1, 0),
            (1, 1, 1),
            (3, 1, 1),
        ] {
            let d = (dx.abs() + dy.abs() + dz.abs()) as u8;
            let want = emission.saturating_sub(d);
            let p = [src[0] + dx, src[1] + dy, src[2] + dz];
            assert_eq!(
                block_light_at(&view, p),
                want,
                "{block} (emission {emission}) at offset ({dx},{dy},{dz}) manhattan={d}"
            );
        }
        view.assert_healthy();
    }
}

/// VANILLA: `Blocks.java` defines `TORCH` (`14`), `SOUL_TORCH` (`10`), and
/// `REDSTONE_TORCH` (`litBlockEmission(7)` -> `7` when `lit=true`, `0` when
/// `lit=false`). `BlockLightEngine` propagates `max(0, emission - (dx+dy+dz))`.
/// EXPECT: `torch` gives `[14, 13, 12, 11]`, `soul_torch` gives `[10, 9, 8, 7]`,
///   `redstone_torch[lit=true]` gives `[7, 6, 5, 4, ..., 0]`, and
///   `redstone_torch[lit=false]` gives `0`.
/// DETECTS: uniform level-14/15 emission for all torches, or lit/unlit redstone_torch mismatch.
#[tokio::test(start_paused = true)]
async fn torch_14_soul_torch_10_redstone_torch_7_attenuation_profiles() {
    let cases: [(&str, &[(&str, &str)], u8); 4] = [
        ("torch", &[], 14),
        ("soul_torch", &[], 10),
        ("redstone_torch", &[("lit", "true")], 7),
        ("redstone_torch", &[("lit", "false")], 0),
    ];

    for (block, props, emission) in cases {
        let s = start_server().await;
        let src = [4, 64, 4];
        s.fixture_block(src, block, props).await;
        s.tick(3).await;
        let view = s.join("View").await;

        let got: Vec<u8> = (0..=8)
            .map(|dx| block_light_at(&view, [src[0] + dx, src[1], src[2]]))
            .collect();
        let want: Vec<u8> = (0u8..=8).map(|dx| emission.saturating_sub(dx)).collect();
        assert_eq!(got, want, "{block} {props:?} attenuation profile along +X");
        view.assert_healthy();
    }
}

/// VANILLA: `BlockBehaviour.getLightDampening` returns `15` for opaque solid
/// `stone` (`isSolidRender() == true`), blocking `BlockLightEngine.propagateIncrease`
/// (`fromLevel - 15 <= 0`). Light must travel around the obstacle via the
/// shortest open Manhattan air path (`14 - path_len`).
/// EXPECT: with a `torch` (`14`) at `[4, 65, 8]` and a 3x3 `stone` wall at
///   `x=5, y=64..=66, z=7..=9`, inside `[5, 65, 8]` is `0`, and behind the wall
///   at `[6, 65, 8]` the light equals `14 - 6 = 8` (via 6-step detour around
///   `z=6`/`z=10` or `y=67`), NOT `14 - 2 = 12`.
/// DETECTS: light piercing solid stone walls or using Euclidean distance.
#[tokio::test(start_paused = true)]
async fn opaque_stone_wall_occludes_and_forces_manhattan_detour() {
    let s = start_server().await;
    s.fixture_block([4, 64, 8], "stone", &[]).await;
    s.fixture_block([4, 65, 8], "torch", &[]).await;
    for y in 64..=66 {
        for z in 7..=9 {
            s.fixture_block([5, y, z], "stone", &[]).await;
        }
    }
    s.tick(3).await;
    let view = s.join("View").await;

    assert_eq!(block_light_at(&view, [4, 65, 8]), 14);
    assert_eq!(
        block_light_at(&view, [5, 65, 8]),
        0,
        "solid stone must block light"
    );
    // Detour path around z=6: (4,65,8)->(4,65,7)->(4,65,6)->(5,65,6)->(6,65,6)->(6,65,7)->(6,65,8)
    assert_eq!(block_light_at(&view, [4, 65, 6]), 12);
    assert_eq!(block_light_at(&view, [5, 65, 6]), 11);
    assert_eq!(block_light_at(&view, [6, 65, 6]), 10);
    assert_eq!(block_light_at(&view, [6, 65, 7]), 9);
    assert_eq!(
        block_light_at(&view, [6, 65, 8]),
        8,
        "behind 3x3 stone wall must receive 14 - 6 = 8 via Manhattan detour"
    );
    view.assert_healthy();
}

/// VANILLA: `TransparentBlock` (`glass`) has `propagatesSkylightDown() = true`
/// (`lightDampening = 0`); `LiquidBlock` (`water`) has `propagatesSkylightDown() = false`
/// (`lightDampening = 1`). In `BlockLightEngine.propagateIncrease`, `getOpacity(state)`
/// is `max(1, state.getLightDampening())`, so both `glass` and `water` attenuate
/// block light by `1` per block.
/// EXPECT: `glowstone` (`15`) shining through 2 blocks of `glass` gives `14 -> 13 -> 12`;
///   shining through 2 blocks of `water[level=0]` also gives `14 -> 13 -> 12` (`max(1, 1)`).
/// DETECTS: opaque glass blocking block light, or water over-attenuating/under-attenuating
///   block light relative to `max(1, lightBlock)`.
#[tokio::test(start_paused = true)]
async fn glass_and_water_attenuate_block_light_by_max_one_and_light_block() {
    let s = start_server().await;

    // 1) Glass line: glowstone at [3, 66, 3], glass at [4, 66, 3] and [5, 66, 3].
    s.fixture_block([3, 66, 3], "glowstone", &[]).await;
    s.fixture_block([4, 66, 3], "glass", &[]).await;
    s.fixture_block([5, 66, 3], "glass", &[]).await;

    // 2) Water line at z=12 enclosed by glass/stone so water[level=0] does not spread.
    s.fixture_block([3, 66, 12], "glowstone", &[]).await;
    for x in [4, 5] {
        s.fixture_block([x, 65, 12], "stone", &[]).await;
        s.fixture_block([x, 66, 11], "stone", &[]).await;
        s.fixture_block([x, 66, 13], "stone", &[]).await;
        s.fixture_block([x, 66, 12], "water", &[("level", "0")])
            .await;
    }
    s.fixture_block([6, 66, 12], "glass", &[]).await;
    s.tick(4).await;

    let view = s.join("View").await;
    assert_eq!(
        [3, 4, 5, 6].map(|x| block_light_at(&view, [x, 66, 3])),
        [15, 14, 13, 12],
        "glass must pass block light with unit attenuation (max(1, 0) = 1)"
    );
    assert_eq!(
        [3, 4, 5, 6, 7].map(|x| block_light_at(&view, [x, 66, 12])),
        [15, 14, 13, 12, 11],
        "water must attenuate block light by max(1, 1) = 1 per block"
    );
    view.assert_healthy();
}

/// VANILLA: `ChunkSkyLightSources.isEdgeOccluded` checks `bottomState.getLightDampening() != 0`.
/// `glass` (`lightDampening = 0`) allows vertical sky light (`15`) to pass straight
/// down unattenuated, whereas `water` (`lightDampening = 1`) terminates the direct
/// sky column above the water surface so sky light attenuates `15 -> 14 -> 13 -> 12`
/// downward through water.
/// EXPECT: under `glass` at `[4, 68, 4]`, sky light is `15`; inside a 3x3x3
///   `water[level=0]` pool at `[10, 68..=66, 10]`, sky light drops `14 -> 13 -> 12`.
/// DETECTS: glass blocking sky light, or water failing to attenuate downward sky light.
#[tokio::test(start_paused = true)]
async fn glass_passes_sky_light_while_water_attenuates_sky_light() {
    let s = start_server().await;
    s.fixture_block([4, 68, 4], "glass", &[]).await;

    // 3x3 water column at x=9..=11, z=9..=11, y=66..=68 inside a stone basin.
    for x in 8..=12 {
        for z in 8..=12 {
            s.fixture_block([x, 65, z], "stone", &[]).await;
            let edge = x == 8 || x == 12 || z == 8 || z == 12;
            for y in 66..=68 {
                if edge {
                    s.fixture_block([x, y, z], "stone", &[]).await;
                } else {
                    s.fixture_block([x, y, z], "water", &[("level", "0")]).await;
                }
            }
        }
    }
    s.tick(4).await;

    let view = s.join("View").await;
    assert_eq!(sky_light_at(&view, [4, 67, 4]), 15, "sky light under glass");
    assert_eq!(
        sky_light_at(&view, [4, 66, 4]),
        15,
        "sky light 2 below glass"
    );

    assert_eq!(sky_light_at(&view, [10, 69, 10]), 15, "air above water");
    assert_eq!(
        [68, 67, 66].map(|y| sky_light_at(&view, [10, y, 10])),
        [14, 13, 12],
        "water (lightDampening=1) must attenuate downward sky light by 1 per block"
    );
    view.assert_healthy();
}

/// VANILLA: `BlockLightEngine.checkNode` / `propagateDecrease`: when a `torch`
/// is broken (`START_DESTROY_BLOCK` -> air, emission `14 -> 0`), `checkNode`
/// sets stored level to `0` and enqueues `decreaseAllDirections(14)`, clearing
/// propagated block light back to `0` and sending `ClientboundLightUpdatePacket`.
/// EXPECT: after placing then breaking a `torch` at `[4, 64, 4]`, live `LIGHT_UPDATE`
///   and a late-joiner chunk both show block light `0` at `[4, 64, 4]` and `[5, 64, 4]`.
/// DETECTS: stale block light remaining after breaking a light source, or missing
///   `ClientboundLightUpdatePacket` on torch removal.
#[tokio::test(start_paused = true)]
async fn breaking_placed_torch_clears_block_light_to_zero() {
    let s = start_server().await;
    let builder = s.join("Builder").await;
    s.fixture_inventory(&builder, &[(36, "torch", 1)]).await;
    builder.move_to([3.5, 64.0, 3.5], true);
    s.tick(1).await;

    let torch_pos = [4, 64, 4];
    builder.send(out::use_item_on(
        0,
        [4, 63, 4],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    let torch = vanilla::default_state("torch");
    s.until(&builder, 8, "torch placed", |st| {
        st.block(torch_pos) == Some(torch)
    })
    .await;

    let late_lit = s.join("LateLit").await;
    assert_eq!(block_light_at(&late_lit, torch_pos), 14);
    assert_eq!(block_light_at(&late_lit, [5, 64, 4]), 13);

    // Break the torch (destroyTime = 0.0 -> insta-mine on START_DESTROY_BLOCK).
    let mark = builder.mark();
    builder.send(out::player_action(
        out::START_DESTROY_BLOCK,
        torch_pos,
        1,
        2,
    ));
    s.until(&builder, 8, "torch broken to air", |st| {
        st.block(torch_pos) == Some(0)
    })
    .await;
    s.tick(3).await;

    let ev = builder.events_since(mark);
    let updates = light_updates_for(&ev, 0, 0);
    assert!(
        updates.iter().any(|l| {
            l.block_light(torch_pos) == Some(0) && l.block_light([5, 64, 4]) == Some(0)
        }),
        "expected LIGHT_UPDATE clearing [4,64,4] and [5,64,4] block light to 0; updates={updates:?}"
    );

    let late_dark = s.join("LateDark").await;
    assert_eq!(block_light_at(&late_dark, torch_pos), 0);
    assert_eq!(block_light_at(&late_dark, [5, 64, 4]), 0);

    builder.assert_healthy();
    late_lit.assert_healthy();
    late_dark.assert_healthy();
}

/// VANILLA: placing an opaque `stone` block into a lit air path triggers
/// `BlockLightEngine.checkNode` -> `propagateDecrease` (`oldLevel -> 0`), then
/// re-propagates around the new obstacle via `propagateIncrease`.
/// EXPECT: closing the center hole `[5, 65, 8]` of a 3x3 stone wall in front of
///   a `torch` at `[4, 65, 8]` updates `[5, 65, 8]` to `0` and lowers `[6, 65, 8]`
///   from `12` to `8` in both live `LIGHT_UPDATE` and a late-joiner chunk.
/// DETECTS: missing light re-occlusion when placing a solid block into lit air.
#[tokio::test(start_paused = true)]
async fn placing_opaque_block_on_lit_path_updates_light_dynamically() {
    let s = start_server().await;
    s.fixture_block([4, 64, 8], "stone", &[]).await;
    s.fixture_block([4, 65, 8], "torch", &[]).await;
    for y in 64..=66 {
        for z in 7..=9 {
            if !(y == 65 && z == 8) {
                s.fixture_block([5, y, z], "stone", &[]).await;
            }
        }
    }
    s.tick(3).await;

    let builder = s.join("Builder").await;
    s.fixture_inventory(&builder, &[(36, "stone", 1)]).await;
    builder.move_to([3.5, 64.0, 8.5], true);
    s.tick(1).await;
    assert_eq!(block_light_at(&builder, [6, 65, 8]), 12);

    let mark = builder.mark();
    builder.send(out::use_item_on(
        0,
        [5, 64, 8],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    let stone = vanilla::default_state("stone");
    s.until(&builder, 8, "stone placed at [5, 65, 8]", |st| {
        st.block([5, 65, 8]) == Some(stone)
    })
    .await;
    s.tick(3).await;

    let updates = light_updates_for(&builder.events_since(mark), 0, 0);
    assert!(
        updates
            .iter()
            .any(|l| l.block_light([5, 65, 8]) == Some(0) && l.block_light([6, 65, 8]) == Some(8)),
        "placing stone at [5,65,8] must send LIGHT_UPDATE dropping [6,65,8] from 12 to 8; got {updates:?}"
    );

    let late = s.join("Late").await;
    assert_eq!(block_light_at(&late, [5, 65, 8]), 0);
    assert_eq!(block_light_at(&late, [6, 65, 8]), 8);

    builder.assert_healthy();
    late.assert_healthy();
}

/// VANILLA: `BlockLightEngine` propagates across chunk boundaries (`x=15 -> x=16`
/// into chunk `(1, 0)` and `z=15 -> z=16` into chunk `(0, 1)`) using identical
/// unit attenuation, and placing an opaque block at `x=16` updates both chunks.
/// EXPECT: `glowstone` (`15`) at `[15, 65, 8]` lights `[16, 65, 8]` = `14` and
///   `[17, 65, 8]` = `13`; `glowstone` (`15`) at `[8, 65, 15]` lights
///   `[8, 65, 16]` = `14` and `[8, 65, 17]` = `13`.
/// DETECTS: chunk-local light clamping at border `15`/`16` or missing cross-chunk updates.
#[tokio::test(start_paused = true)]
async fn block_light_propagates_symmetrically_across_chunk_borders() {
    let s = start_server().await;
    s.fixture_block([15, 65, 8], "glowstone", &[]).await;
    s.fixture_block([8, 65, 15], "glowstone", &[]).await;
    s.tick(3).await;

    let view = s.join("BorderView").await;
    assert_eq!(
        [13, 14, 15, 16, 17].map(|x| block_light_at(&view, [x, 65, 8])),
        [13, 14, 15, 14, 13],
        "symmetric light across X chunk border (x=15 -> x=16)"
    );
    assert_eq!(
        [13, 14, 15, 16, 17].map(|z| block_light_at(&view, [8, 65, z])),
        [13, 14, 15, 14, 13],
        "symmetric light across Z chunk border (z=15 -> z=16)"
    );

    // Dynamic update at x=16 across the chunk border: placing stone at [16, 65, 8] blocks east path.
    s.fixture_block([16, 65, 8], "stone", &[]).await;
    s.tick(3).await;
    let late = s.join("AfterWall").await;
    assert_eq!(block_light_at(&late, [15, 65, 8]), 15);
    assert_eq!(block_light_at(&late, [16, 65, 8]), 0);
    assert_eq!(
        block_light_at(&late, [17, 65, 8]),
        11,
        "detour around single stone at [16,65,8] is length 4 -> 15 - 4 = 11"
    );

    view.assert_healthy();
    late.assert_healthy();
}

/// VANILLA: `SkyLightEngine` sets `15` for all cells at or above `lowestSourceY`;
/// under an opaque `5x5` `stone` roof at `x in 3..=7, z in 3..=7, y = 67`,
/// sky light is `0` inside the stone and attenuates inward horizontally from
/// the open-sky perimeter (`15` -> `14` -> `13` -> `12` at center).
/// EXPECT: open sky `[12, 66, 12]` and edge `[2, 66, 5]` are `15`, `[3, 66, 5]`
///   is `14`, `[4, 66, 5]` is `13`, `[5, 66, 5]` is `12`, and `[5, 67, 5]` (stone) is `0`.
/// DETECTS: missing sky light, roof failing to shade below, or flat `0` under roofs
///   without horizontal sky propagation.
#[tokio::test(start_paused = true)]
async fn sky_light_open_sky_15_and_five_by_five_stone_roof_gradient() {
    let s = start_server().await;
    for x in 3..=7 {
        for z in 3..=7 {
            s.fixture_block([x, 67, z], "stone", &[]).await;
        }
    }
    s.tick(3).await;

    let view = s.join("SkyView").await;
    assert_eq!(sky_light_at(&view, [12, 66, 12]), 15, "open sky air");
    assert_eq!(sky_light_at(&view, [5, 67, 5]), 0, "inside stone roof");
    assert_eq!(
        [2, 3, 4, 5, 6, 7, 8].map(|x| sky_light_at(&view, [x, 66, 5])),
        [15, 14, 13, 12, 13, 14, 15],
        "sky light gradient beneath 5x5 stone roof"
    );
    view.assert_healthy();
}

/// VANILLA: `BlockLightEngine.propagateIncrease` updates `toNode` only when
/// `newToLevel > toLevel`, so overlapping light sources take `max(light_a, light_b)`
/// and never add levels together.
/// EXPECT: two `torch` blocks (`14`) at `[4, 64, 8]` and `[8, 64, 8]` yield
///   `[14, 13, 12, 13, 14]` along `x = 4..=8`; two `glowstone` (`15`) at
///   `[4, 64, 12]` and `[6, 64, 12]` yield `[15, 14, 15]` (midpoint `14`, not `> 15`).
/// DETECTS: additive light summation or clamping overflow above `15`.
#[tokio::test(start_paused = true)]
async fn double_light_overlap_uses_maximum_never_additive() {
    let s = start_server().await;
    s.fixture_block([4, 64, 8], "torch", &[]).await;
    s.fixture_block([8, 64, 8], "torch", &[]).await;

    s.fixture_block([4, 64, 12], "glowstone", &[]).await;
    s.fixture_block([6, 64, 12], "glowstone", &[]).await;
    s.tick(3).await;

    let view = s.join("OverlapView").await;
    assert_eq!(
        [4, 5, 6, 7, 8].map(|x| block_light_at(&view, [x, 64, 8])),
        [14, 13, 12, 13, 14],
        "two torches separated by 4 blocks must combine via max()"
    );
    assert_eq!(
        [4, 5, 6].map(|x| block_light_at(&view, [x, 64, 12])),
        [15, 14, 15],
        "two glowstone blocks separated by 2 blocks must combine via max() = 14"
    );
    view.assert_healthy();
}
