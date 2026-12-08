//! `ClientboundLevelChunkWithLightPacket` contents: heightmaps, paletted
//! containers, biome palettes and block-entity entries (Awaiting validation).

use super::edge_chunks_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Spec};
use crate::vanilla_likeness::vanilla;

/// Lets fixtures reach the world before a late joiner loads the chunk.
async fn settle(b: &Backend) {
    for _ in 0..3 {
        pace(b).await;
    }
}

async fn late_joiner(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    wait_for(b, &c, 40, "chunk (1, 0) received", |st| {
        st.chunks.contains_key(&(1, 0))
    })
    .await;
    c
}

/// Surface heightmap value in the flat world: grass top at y = 63, so the
/// first free y is 64 and the stored value is 64 - minY(-64) = 128.
const FLAT: u32 = 128;

/// VANILLA: `ClientboundLevelChunkPacketData` keeps only heightmaps whose
///   `Heightmap.Types.sendToClient()` (usage CLIENT): `WORLD_SURFACE` (1),
///   `MOTION_BLOCKING` (4), `MOTION_BLOCKING_NO_LEAVES` (5), each as the raw
///   `SimpleBitStorage(ceillog2(384 + 1) = 9, 256)` long array (37 longs,
///   7 values per long). Predicates: `NOT_AIR`; `#blocks_motion_in_heightmap`
///   or a fluid; `#blocks_motion_in_heightmap_no_leaves` or a fluid
///   (`data/minecraft/tags/block/blocks_motion*.json`: glass in both,
///   oak_leaves only in the leaves tag, torch in neither).
/// EXPECT: types {1, 4, 5}; flat columns 128; glass top at y = 70 → 135 in all
///   three; torch at y = 64 → WORLD_SURFACE 129, others 128; leaves at y = 66
///   → 131, 131, 128.
/// DETECTS: sending worldgen/live-only maps, a wrong bit width or long count,
///   leaves counted as solid for NO_LEAVES, torches as motion blocking.
async fn heightmap_types_and_values(b: &Backend) {
    let a = b.join("A").await;
    b.set_block([19, 70, 3], "glass", &[]).await;
    b.set_block([21, 64, 5], "torch", &[]).await;
    b.set_block([23, 66, 7], "oak_leaves", &[("persistent", "true")])
        .await;
    settle(b).await;
    let late = late_joiner(b, "B").await;
    let chunk = last_chunk(&late, 1, 0);
    for (p, n, props) in [
        ([19, 70, 3], "glass", &[][..]),
        ([21, 64, 5], "torch", &[]),
        ([23, 66, 7], "oak_leaves", &[("persistent", "true")]),
    ] {
        assert_eq!(
            wire_state(&chunk, p),
            vanilla::state(n, props) as u32,
            "{n} at {p:?} in the chunk packet itself"
        );
    }
    let mut kinds: Vec<i32> = chunk.heightmaps.iter().map(|(k, _)| *k).collect();
    kinds.sort();
    assert_eq!(kinds, vec![1, 4, 5], "heightmap types sent to the client");
    for (kind, longs) in &chunk.heightmaps {
        assert_eq!(longs.len(), 37, "type {kind}: long count");
        for z in 0..16 {
            for x in 0..16 {
                let want = match (x, z, kind) {
                    (3, 3, _) => 135,
                    (5, 5, 1) => 129,
                    (7, 7, 1 | 4) => 131,
                    _ => FLAT,
                };
                assert_eq!(
                    heightmap_value(longs, x, z),
                    want,
                    "type {kind} column ({}, {z})",
                    16 + x
                );
            }
        }
    }
    a.assert_healthy();
    late.assert_healthy();
}

const DISTINCT: [&str; 16] = [
    "stone",
    "granite",
    "polished_granite",
    "diorite",
    "polished_diorite",
    "andesite",
    "polished_andesite",
    "cobblestone",
    "oak_planks",
    "spruce_planks",
    "birch_planks",
    "jungle_planks",
    "acacia_planks",
    "dark_oak_planks",
    "bricks",
    "glass",
];

fn assert_section(
    c: &Client,
    chunk: (i32, i32),
    y: i32,
    bits: u8,
    longs: usize,
    palette: &[i32],
    what: &str,
) {
    let wire = last_chunk(c, chunk.0, chunk.1);
    let present: std::collections::BTreeSet<u32> = wire.sections[section_index(y)]
        .states
        .values
        .iter()
        .copied()
        .collect();
    let placed: std::collections::BTreeSet<u32> = c
        .st()
        .events
        .iter()
        .flat_map(|e| match &e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::BlockUpdate { pos, state }
                if pos[1].div_euclid(16) == y.div_euclid(16) =>
            {
                vec![*state as u32]
            }
            crate::vanilla_likeness::harness::packets::Cb::SectionBlocks { updates } => {
                updates.iter().map(|(_, s)| *s as u32).collect()
            }
            _ => vec![],
        })
        .collect();
    assert!(
        placed.is_empty(),
        "{what}: the late joiner received block updates for states {placed:?} instead of a chunk packet holding the live section (states in the packet: {present:?})"
    );
    let s = &wire.sections[section_index(y)].states;
    let PaletteKind::Indirect(p) = &s.palette else {
        panic!(
            "{what}: expected an indirect palette, got {:?} with {} bits",
            s.palette, s.bits
        )
    };
    let mut got: Vec<u32> = p.clone();
    got.sort();
    let mut want: Vec<u32> = palette.iter().map(|v| *v as u32).collect();
    want.sort();
    assert_eq!(
        (s.bits, s.longs, got),
        (bits, longs, want),
        "{what}: (bits, longs, sorted palette)"
    );
}

/// VANILLA: `world/level/chunk/Strategy.java` `createForBlockStates`
///   `getConfigurationForBitCount`: 0 → single value, 1..=4 → `FOUR_BITS_LINEAR`,
///   5..=8 → hash-map palettes of that width, otherwise global.
///   `PalettedContainer.onResize` asks for `bits + 1` when a palette fills;
///   `Data.write` writes the storage bits, the palette (`LinearPalette` /
///   `HashMapPalette`: VarInt size + global ids) and the fixed long array
///   (`SimpleBitStorage`: `64 / bits` entries per long).
/// EXPECT: an empty section above the ground is single-value air (0 bits);
///   air + 1 state → 4 bits, 256 longs; air + 15 states (16 entries) → 4 bits;
///   air + 16 states (17 entries) → 5 bits, ceil(4096 / 12) = 342 longs.
/// DETECTS: 1-bit block palettes, global palettes too early, palette size
///   off by one at 16/17, wrong long counts.
async fn block_palette_bit_thresholds(b: &Backend) {
    let a = b.join("A").await;
    let y = 72;
    let state = |n: &str| vanilla::default_state(n);
    b.set_block([16, y, 2], DISTINCT[0], &[]).await;
    settle(b).await;
    let one = late_joiner(b, "B1").await;
    assert_section(
        &one,
        (1, 0),
        y,
        4,
        256,
        &[0, state(DISTINCT[0])],
        "air + 1 state",
    );
    let empty = &last_chunk(&one, 1, 0).sections[section_index(y + 16)].states;
    assert_eq!(
        (empty.bits, &empty.palette),
        (0, &PaletteKind::Single(0)),
        "empty section above"
    );
    for (i, name) in DISTINCT.iter().enumerate().take(15).skip(1) {
        b.set_block([16 + i as i32, y, 2], name, &[]).await;
    }
    settle(b).await;
    let sixteen = late_joiner(b, "B2").await;
    let mut want: Vec<i32> = std::iter::once(0)
        .chain(DISTINCT[..15].iter().map(|n| state(n)))
        .collect();
    assert_section(&sixteen, (1, 0), y, 4, 256, &want, "16 palette entries");
    b.set_block([31, y, 2], DISTINCT[15], &[]).await;
    settle(b).await;
    let seventeen = late_joiner(b, "B3").await;
    want.push(state(DISTINCT[15]));
    assert_section(&seventeen, (1, 0), y, 5, 342, &want, "17 palette entries");
    let wire = last_chunk(&seventeen, 1, 0);
    let s = &wire.sections[section_index(y)].states;
    for (i, name) in DISTINCT.iter().enumerate() {
        let idx = ((y & 15) << 8 | 2 << 4 | i as i32) as usize;
        assert_eq!(
            s.values[idx],
            state(name) as u32,
            "decoded state at x = {}",
            16 + i
        );
    }
    a.assert_healthy();
}

/// VANILLA: palettes only grow at run time: `PalettedContainer.getAndSet`
///   resizes on a new value (`onResize`) but setting a value back to one already
///   in the palette (air) keeps the palette and its bit width; only
///   serialisation to disk (`pack`) recomputes it.
/// EXPECT: after placing and then removing stone in an all-air section, a
///   late joiner receives a 4-bit linear palette {air, stone} with every entry
///   air and a non-empty count of 0.
/// DETECTS: palettes recomputed from contents on every send (a different wire
///   encoding than vanilla's live chunk).
/// LIMITS: holds while the chunk stays loaded (player A keeps it in view).
async fn palette_keeps_removed_state(b: &Backend) {
    let a = b.join("A").await;
    b.set_block([-8, 72, 2], "stone", &[]).await;
    settle(b).await;
    b.set_block([-8, 72, 2], "air", &[]).await;
    settle(b).await;
    let late = b.join("B").await;
    wait_for(b, &late, 40, "chunk (-1, 0)", |st| {
        st.chunks.contains_key(&(-1, 0))
    })
    .await;
    assert_section(
        &late,
        (-1, 0),
        72,
        4,
        256,
        &[0, vanilla::default_state("stone")],
        "stone removed again",
    );
    let wire = last_chunk(&late, -1, 0);
    let s = &wire.sections[section_index(72)];
    assert_eq!(s.non_empty, 0, "non-empty block count");
    assert!(s.states.values.iter().all(|v| *v == 0), "every entry air");
    a.assert_healthy();
}

/// VANILLA: `LevelChunkSection` biomes use `Strategy.createForBiomes` (0 bits
///   single value; 1..=3 linear); a flat plains world fills every section with
///   `minecraft:plains`, so each biome container is a single value written as
///   bits 0 + the biome's id (`ByteBufCodecs.holderRegistry` index in the
///   synchronised `minecraft:worldgen/biome` registry) and no longs.
/// EXPECT: all 24 sections of chunk (0, 0): bits 0, `Single(plains)`, 0 longs.
/// DETECTS: indirect or global biome palettes for uniform sections, ids not
///   matching the synchronised registry order.
async fn biome_containers_single_plains(b: &Backend) {
    let a = b.join("A").await;
    wait_for(b, &a, 40, "chunk (0, 0) received", |st| {
        st.chunks.contains_key(&(0, 0))
    })
    .await;
    let plains = a
        .st()
        .registry_index("minecraft:worldgen/biome", "minecraft:plains")
        .expect("plains in registry");
    let wire = last_chunk(&a, 0, 0);
    for (i, s) in wire.sections.iter().enumerate() {
        assert_eq!(
            (s.biomes.bits, &s.biomes.palette, s.biomes.longs),
            (0, &PaletteKind::Single(plains as u32), 0),
            "section {i} biome container"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `ClientboundLevelChunkPacketData(LevelChunk)` adds one
///   `BlockEntityInfo` per block entity: `packedXZ = (x & 15) << 4 | (z & 15)`,
///   `y` as a short, the `block_entity_type` registry id and
///   `getUpdateTag()` as an optional compound (absent when empty; chests and
///   furnaces do not override `BlockEntity.getUpdateTag`, which returns an
///   empty tag).
/// PATH: A places a chest and a furnace from the hotbar (`ServerboundUseItemOnPacket`
///   → `BlockItem.place`), then B joins.
/// EXPECT: chunk (0, 0) lists exactly {(0x22, 64, chest, no tag), (0x32, 64,
///   furnace, no tag)}; chunk (1, 0) lists none.
/// DETECTS: missing block entities in chunk data, swapped x/z nibbles, absolute
///   coordinates, sending full save NBT.
async fn block_entities_listed_in_chunk(b: &Backend) {
    let a = b.join("A").await;
    settle_load(b, &a).await;
    hotbar(b, &a, "A", &[(0, "chest", 1), (1, "furnace", 1)]).await;
    a.send(out::use_item_on(
        0,
        [2, 63, 2],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    settle(b).await;
    a.send_all(vec![
        out::set_carried_item(1),
        out::use_item_on(0, [3, 63, 2], 1, [0.5, 1.0, 0.5], false, 2),
    ]);
    settle(b).await;
    let late = late_joiner(b, "B").await;
    let w0 = last_chunk(&late, 0, 0);
    let names: Vec<String> = [[2, 64, 2], [3, 64, 2]]
        .iter()
        .map(|p| vanilla::describe_state(wire_state(&w0, *p) as i32))
        .collect();
    assert!(
        names[0].starts_with("chest") && names[1].starts_with("furnace"),
        "placed blocks in the late joiner's chunk packet: {names:?}"
    );
    let mut got: Vec<(u8, i16, i32, bool)> = w0
        .block_entities
        .iter()
        .map(|e| (e.packed_xz, e.y, e.kind, e.has_tag))
        .collect();
    got.sort();
    let want = vec![
        (0x22, 64, block_entity_type("chest"), false),
        (0x32, 64, block_entity_type("furnace"), false),
    ];
    assert_eq!(got, want, "block entity entries of chunk (0, 0)");
    assert!(
        last_chunk(&late, 1, 0).block_entities.is_empty(),
        "chunk (1, 0) has no block entities"
    );
    a.assert_healthy();
}

dual! {
    chunk_heightmaps_are_three_client_types_with_9_bit_values: heightmap_types_and_values();
    block_palette_widens_from_4_to_5_bits_at_17_entries: block_palette_bit_thresholds();
    live_palette_keeps_removed_state_and_width: palette_keeps_removed_state();
    flat_plains_biome_containers_are_single_value: biome_containers_single_plains();
    chunk_lists_placed_chest_and_furnace_block_entities_without_tags: block_entities_listed_in_chunk();
}
