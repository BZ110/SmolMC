//! `/fillbiome` feedback, `ClientboundChunksBiomesPacket` and live biome
//! palettes (indirect 1/2/3 bits, global) — audit slice `edge_waudit`
//! (Awaiting validation).
//!
//! Shared vanilla facts (`server/commands/FillBiomeCommand.java`):
//! - `quantize` floors both corners to multiples of 4 (`QuartPos.toBlock
//!   (QuartPos.fromBlock(v))`) BEFORE the volume check; the volume is the
//!   block span product of the quantised box (`BoundingBox.fromCorners`),
//!   compared with `max_block_modifications` (`volume > limit` fails).
//! - The count is the number of 4x4x4 quarts whose block corner lies in the
//!   box, that pass the filter and are not already the target biome.
//! - `chunk.fillBiomesFromNoise` rebuilds every section's container with
//!   `PalettedContainer.recreate()` (a single-value container holding the
//!   OLD palette's entry 0) and sets the 64 quarts in x-, y-, z-loop order.
//! - Chunks with no change are removed from the list; if the count is > 0,
//!   `ChunkMap.resendBiomesForChunks` sends one `ClientboundChunksBiomesPacket`
//!   per tracking player BEFORE `sendSuccess(success.count, broadcast)`.

use super::edge_chunks_support::{dual, settle_load, wait_for};
use super::edge_cmds_support::{args_of, exec_error, expect_key, idle, int_arg, key_of, msgs};
use super::edge_waudit_trk_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Text;
use crate::vanilla_likeness::harness::{Client, Event, Spec};

const BIOMES: &str = "minecraft:worldgen/biome";

fn biome(c: &Client, name: &str) -> u32 {
    c.st()
        .registry_index(BIOMES, &format!("minecraft:{name}"))
        .unwrap_or_else(|| panic!("{name} in the synchronised biome registry")) as u32
}

fn ints(t: &Text) -> Vec<i64> {
    args_of(t)
        .iter()
        .map(|a| int_arg(a).unwrap_or_else(|| panic!("non-integer argument {a:?}")))
        .collect()
}

/// Sends `/cmd`, expects `commands.fillbiome.success.count` with `args`, and
/// returns every event since the command (the ChunksBiomes packets included).
async fn fill_ok(b: &Backend, c: &Client, cmd: &str, args: [i64; 7]) -> Vec<Event> {
    let mark = c.mark();
    let t = expect_key(b, c, cmd, "commands.fillbiome.success.count").await;
    assert_eq!(
        ints(&t),
        args.to_vec(),
        "/{cmd}: success.count arguments [count, minX, minY, minZ, maxX, maxY, maxZ]"
    );
    idle(b, 3).await;
    c.events_since(mark)
}

/// The chunk lists of every ChunksBiomes packet in `ev`.
fn listed(ev: &[Event]) -> Vec<Vec<(i32, i32)>> {
    all_chunks_biomes(ev)
        .iter()
        .map(|p| p.iter().map(|(pos, _)| *pos).collect())
        .collect()
}

/// VANILLA: `FillBiomeCommand.fill` (see module docs);
///   `LevelChunkSection.fillBiomesFromNoise` → `recreate()` keeps the old
///   palette entry 0 (plains) as the initial single value, so setting one quart
///   to desert resizes to `ONE_BIT_LINEAR` [plains, desert]
///   (`Strategy.createForBiomes`, `LinearPalette` insertion order);
///   `ChunkMap.resendBiomesForChunks` → `ClientboundChunksBiomesPacket
///   .forChunks` (`ChunkBiomeData`: packed `ChunkPos` long + byte array of the
///   24 sections' containers, `PalettedContainer.Data.write`).
/// PATH: operator A runs `/fillbiome 16 64 0 19 67 3 minecraft:desert`.
/// EXPECT: corners quantise to (16, 64, 0) twice → volume 1, count 1,
///   `commands.fillbiome.success.count` [1, 16, 64, 0, 16, 64, 0]; exactly one
///   ChunksBiomes packet, arriving before the message, listing only chunk
///   (1, 0): section 8 (y 64..79) bits 1, palette [plains, desert], 1 long,
///   value desert at quart (0, 0, 0) and plains elsewhere; the other 23
///   sections single-value plains (bits 0, no longs).
/// DETECTS: missing biome resend, a full chunk resend instead, block-based
///   counts, unquantised boxes, palettes rebuilt from contents ([desert,
///   plains] or a single value), wrong ChunkPos packing.
async fn single_quart_resends_biomes(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    let (plains, desert) = (biome(&a, "plains"), biome(&a, "desert"));
    let ev = fill_ok(
        b,
        &a,
        "fillbiome 16 64 0 19 67 3 minecraft:desert",
        [1, 16, 64, 0, 16, 64, 0],
    )
    .await;
    let packets: Vec<&Event> = ev
        .iter()
        .filter(|e| e.id == crate::vanilla_likeness::vanilla::play_cb::CHUNKS_BIOMES)
        .collect();
    assert_eq!(
        packets.len(),
        1,
        "exactly one ChunksBiomes packet:\n{}",
        quiet(&ev)
    );
    let msg_seq = ev
        .iter()
        .find(|e| {
            msgs(std::slice::from_ref(e))
                .iter()
                .any(|t| key_of(t).as_deref() == Some("commands.fillbiome.success.count"))
        })
        .map(|e| e.seq)
        .unwrap();
    assert!(
        packets[0].seq < msg_seq,
        "ChunksBiomes precedes the success message (resendBiomesForChunks runs first)"
    );
    let data = chunks_biomes(packets[0]);
    assert_eq!(
        data.iter().map(|(p, _)| *p).collect::<Vec<_>>(),
        vec![(1, 0)],
        "chunks listed"
    );
    for (i, s) in data[0].1.iter().enumerate() {
        if i == 8 {
            let mut want = vec![plains; 64];
            want[quart_index(0, 0, 0)] = desert;
            assert_eq!(
                (s.bits, s.palette.clone(), s.longs, s.values.clone()),
                (1, Some(vec![plains, desert]), 1, want),
                "section 8 biome container (bits, palette, longs, values)"
            );
        } else {
            assert_eq!(
                (s.bits, s.palette.clone(), s.longs),
                (0, Some(vec![plains]), 0),
                "section {i} biome container"
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `FillBiomeCommand.fill`: per chunk `previousChangedCount !=
///   changedCount` keeps it, else `iterator.remove()`; a quart already holding
///   the target biome is replaced but not counted (`!currentBiome.is(toFill)`);
///   count 0 → `ERROR_NO_BIOMES_SET` (`commands.fillbiome.no_changes`) and no
///   resend; `replace <filter>` only touches quarts whose current biome passes
///   `ResourceOrTagArgument` (`#minecraft:is_ocean`, `#minecraft:is_badlands`
///   from `data/minecraft/tags/worldgen/biome`).
/// EXPECT: (1) 12 64 0 → desert: [1, 12,64,0, 12,64,0], packet [(0,0)];
///   (2) 12..16 → desert: [1, 12,64,0, 16,64,0], packet [(1,0)] only;
///   (3) the same again: `no_changes`, no packet; (4) 8..16 badlands replace
///   plains: [1, 8,64,0, 16,64,0], packet [(0,0)]; (5) replace #is_ocean:
///   `no_changes`; (6) badlands replace #is_badlands (the only match is
///   already badlands): `no_changes`.
/// DETECTS: counting unchanged or already-target quarts, resending unchanged
///   chunks, a resend or success when nothing changed, ignoring the filter.
async fn counts_changed_quarts_and_lists_changed_chunks(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    let ev = fill_ok(
        b,
        &a,
        "fillbiome 12 64 0 12 64 0 minecraft:desert",
        [1, 12, 64, 0, 12, 64, 0],
    )
    .await;
    assert_eq!(
        listed(&ev),
        vec![vec![(0, 0)]],
        "(1) ChunksBiomes lists:\n{}",
        quiet(&ev)
    );
    let ev = fill_ok(
        b,
        &a,
        "fillbiome 12 64 0 16 64 0 minecraft:desert",
        [1, 12, 64, 0, 16, 64, 0],
    )
    .await;
    assert_eq!(
        listed(&ev),
        vec![vec![(1, 0)]],
        "(2) only the changed chunk is listed:\n{}",
        quiet(&ev)
    );
    for (step, cmd) in [
        ("(3)", "fillbiome 12 64 0 16 64 0 minecraft:desert"),
        (
            "(5)",
            "fillbiome 8 64 0 16 64 0 minecraft:badlands replace #minecraft:is_ocean",
        ),
    ] {
        let mark = a.mark();
        exec_error(b, &a, cmd, "commands.fillbiome.no_changes").await;
        assert!(
            listed(&a.events_since(mark)).is_empty(),
            "{step} no ChunksBiomes without a change"
        );
    }
    let ev = fill_ok(
        b,
        &a,
        "fillbiome 8 64 0 16 64 0 minecraft:badlands replace minecraft:plains",
        [1, 8, 64, 0, 16, 64, 0],
    )
    .await;
    assert_eq!(
        listed(&ev),
        vec![vec![(0, 0)]],
        "(4) ChunksBiomes lists:\n{}",
        quiet(&ev)
    );
    let mark = a.mark();
    exec_error(
        b,
        &a,
        "fillbiome 8 64 0 16 64 0 minecraft:badlands replace #minecraft:is_badlands",
        "commands.fillbiome.no_changes",
    )
    .await;
    assert!(
        listed(&a.events_since(mark)).is_empty(),
        "(6) no ChunksBiomes without a change"
    );
    a.assert_healthy();
}

/// VANILLA: `FillBiomeCommand.fill`: `volume > limit` with `limit =
///   max_block_modifications` (`GameRules.MAX_BLOCK_MODIFICATIONS`, min 1) →
///   `commands.fillbiome.toobig` [limit, volume]; the volume is computed on
///   the quantised box; `BlockPosArgument.getLoadedBlockPos` runs first:
///   `!level.hasChunkAt(pos)` → `argument.pos.unloaded`, `!isInWorldBounds` →
///   `argument.pos.outofworld` (overworld y 320 is above the build limit).
/// EXPECT: rule 125: 0 64 0 → 4 68 4 (5 x 5 x 5 = 125 blocks, 8 quarts) →
///   [8, 0,64,0, 4,68,4]; rule 124: the same box → toobig [124, 125]; 0 64 0 →
///   7 71 7 quantises to the same box → toobig [124, 125]; 0 64 0 → 3 67 3
///   quantises to one block → [1, 0,64,0, 0,64,0]; y 320 → outofworld;
///   x 100000 → unloaded.
/// DETECTS: comparing quart counts or unquantised volumes with the rule,
///   `>=` instead of `>`, missing load/bounds checks.
async fn volume_limit_on_quantised_box(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    expect_key(
        b,
        &a,
        "gamerule max_block_modifications 125",
        "commands.gamerule.set",
    )
    .await;
    fill_ok(
        b,
        &a,
        "fillbiome 0 64 0 4 68 4 minecraft:desert",
        [8, 0, 64, 0, 4, 68, 4],
    )
    .await;
    expect_key(
        b,
        &a,
        "gamerule max_block_modifications 124",
        "commands.gamerule.set",
    )
    .await;
    for cmd in [
        "fillbiome 0 64 0 4 68 4 minecraft:badlands",
        "fillbiome 0 64 0 7 71 7 minecraft:badlands",
    ] {
        let t = exec_error(b, &a, cmd, "commands.fillbiome.toobig").await;
        assert_eq!(ints(&t), vec![124, 125], "/{cmd}: toobig [limit, volume]");
    }
    fill_ok(
        b,
        &a,
        "fillbiome 0 64 0 3 67 3 minecraft:badlands",
        [1, 0, 64, 0, 0, 64, 0],
    )
    .await;
    exec_error(
        b,
        &a,
        "fillbiome 0 320 0 0 320 0 minecraft:desert",
        "argument.pos.outofworld",
    )
    .await;
    exec_error(
        b,
        &a,
        "fillbiome 100000 64 0 100000 64 0 minecraft:desert",
        "argument.pos.unloaded",
    )
    .await;
    a.assert_healthy();
}

/// Section-local quarts filled one by one, in the (x, y, z) loop order of
/// `fillBiomesFromNoise`, with eight distinct non-plains biomes.
const STEPS: [((usize, usize, usize), &str); 8] = [
    ((0, 0, 1), "desert"),
    ((0, 0, 2), "badlands"),
    ((0, 0, 3), "savanna"),
    ((0, 1, 0), "taiga"),
    ((0, 1, 1), "swamp"),
    ((0, 1, 2), "jungle"),
    ((0, 1, 3), "forest"),
    ((0, 2, 0), "snowy_plains"),
];

/// Number of `.json` biomes in `unz/data/minecraft/worldgen/biome` (the
/// synchronised `minecraft:worldgen/biome` registry size).
const BIOME_COUNT: u32 = 67;

/// VANILLA: `Strategy.createForBiomes` `getConfigurationForBitCount`: 1, 2, 3
///   bits `LinearPalette`, otherwise `Configuration.Global(ceillog2(registry
///   size), bits)`; `PalettedContainer.onResize(bits + 1)` when the palette is
///   full; `Data.write` writes `storage.getBits()` (the in-memory width: 7 for
///   67 biomes) and `GlobalPalette.write` writes nothing; after the global
///   step, `recreate()` starts from `GlobalPalette.valueFor(0)` (registry id 0).
/// PATH: eight single-quart fills in section 8 of chunk (1, 0) (y 64..79),
///   then a late joiner, then one fill of the whole section back to plains.
/// EXPECT: after fill k the ChunksBiomes section 8 palette is [plains, B1..Bk]
///   with bits 1, 2, 2, 3, 3, 3, 3 (1, 2, 4, 4, 4, 4, 4 longs) for k = 1..7 and
///   global at k = 8 (9 entries): bits 7, no palette, 8 longs, values = the
///   global ids; the late joiner's chunk packet carries the identical global
///   container; the final fill [8, 16,64,0, 28,76,12] yields bits 1, palette
///   [registry id 0, plains], 1 long, all 64 values plains.
/// DETECTS: wrong biome palette thresholds or widths, a 4-bit global width,
///   palettes recomputed from contents, global ids not matching the registry,
///   a chunk packet that differs from the live container.
async fn biome_palette_widths_and_global(b: &Backend) {
    let a = op_player(b, "A").await;
    settle_load(b, &a).await;
    let plains = biome(&a, "plains");
    assert_eq!(
        a.st().registries.get(BIOMES).map(|r| r.len() as u32),
        Some(BIOME_COUNT),
        "PRECONDITION: biome registry size"
    );
    let mut values = vec![plains; 64];
    let mut palette = vec![plains];
    for (k, ((x, y, z), name)) in STEPS.iter().enumerate() {
        let (bx, by, bz) = (16 + 4 * *x as i64, 64 + 4 * *y as i64, 4 * *z as i64);
        let cmd = format!("fillbiome {bx} {by} {bz} {bx} {by} {bz} minecraft:{name}");
        let ev = fill_ok(b, &a, &cmd, [1, bx, by, bz, bx, by, bz]).await;
        let id = biome(&a, name);
        values[quart_index(*x, *y, *z)] = id;
        palette.push(id);
        let p = all_chunks_biomes(&ev);
        assert_eq!(
            p.len(),
            1,
            "fill {}: one ChunksBiomes packet:\n{}",
            k + 1,
            quiet(&ev)
        );
        let s = &p[0][0].1[8];
        let (bits, longs, pal) = match palette.len() {
            2 => (1, 1, Some(palette.clone())),
            3 | 4 => (2, 2, Some(palette.clone())),
            5..=8 => (3, 4, Some(palette.clone())),
            _ => (7, 8, None),
        };
        assert_eq!(
            (s.bits, s.palette.clone(), s.longs, s.values.clone()),
            (bits, pal, longs, values.clone()),
            "fill {} ({name}): section 8 (bits, palette, longs, values)",
            k + 1
        );
    }
    let late = b.join("B").await;
    wait_for(b, &late, 40, "chunk (1, 0) received", |st| {
        st.chunks.contains_key(&(1, 0))
    })
    .await;
    let s = &chunk_biomes(&late, 1, 0)[8];
    assert_eq!(
        (s.bits, s.palette.clone(), s.longs, s.values.clone()),
        (7, None, 8, values),
        "late joiner: section 8 container"
    );
    let ev = fill_ok(
        b,
        &a,
        "fillbiome 16 64 0 31 79 15 minecraft:plains",
        [8, 16, 64, 0, 28, 76, 12],
    )
    .await;
    let p = all_chunks_biomes(&ev);
    assert_eq!(p.len(), 1, "final fill: one ChunksBiomes packet");
    let s = &p[0][0].1[8];
    assert_eq!(
        (s.bits, s.palette.clone(), s.longs, s.values.clone()),
        (1, Some(vec![0, plains]), 1, vec![plains; 64]),
        "after global: recreate() starts from registry id 0 (bits, palette, longs, values)"
    );
    a.assert_healthy();
    late.assert_healthy();
}

dual! {
    fillbiome_one_quart_sends_chunks_biomes_before_feedback: single_quart_resends_biomes();
    fillbiome_counts_changed_quarts_and_lists_only_changed_chunks: counts_changed_quarts_and_lists_changed_chunks();
    fillbiome_volume_limit_applies_to_the_quantised_box: volume_limit_on_quantised_box();
    biome_palette_widens_1_2_3_bits_then_global_and_restarts_from_id_0: biome_palette_widths_and_global();
}
