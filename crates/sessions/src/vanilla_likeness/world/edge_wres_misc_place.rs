//! `/place feature|structure|jigsaw|template`: the 10 `commands.place.*`
//! keys of `PlaceCommand` plus the two its arguments raise
//! (`structure.invalid`, `jigsaw.invalid`) (World residual pass, fork 5). Status: awaiting independent
//! validation.
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`, data
//! `unz/data/minecraft/`)
//! - `server/commands/PlaceCommand.java` (gamemaster): `placeFeature`
//!   (chunks ±1 loaded, `Feature.place` false → `feature.failed`; a
//!   registered holder → `feature.success` [id, x, y, z], an inline one →
//!   `feature.success.inline` [x, y, z]); `placeJigsaw`
//!   (`JigsawPlacement.generateJigsaw` false → `jigsaw.failed`, else
//!   `jigsaw.success` [x, y, z]); `placeStructure` (`Structure.generate`
//!   with `validBiome` always true; `!start.isValid()` → `structure.failed`,
//!   else `structure.success` [id, x, y, z]); `placeTemplate`
//!   (`StructureTemplateManager.get` empty → `template.invalid` [id];
//!   `StructureTemplate.placeInWorld` false → `template.failed`, else
//!   `template.success` [`Component.translationArg(Identifier)` = literal
//!   id, x, y, z]).
//! - `world/level/levelgen/feature/SimpleBlockFeature.java` `place`: false
//!   when `!state.canSurvive`; else `setBlock`. Its codec: `to_place`
//!   (`BlockStateProvider.CODEC`: a holder of `xor(BlockState.FULL_CODEC,
//!   TYPED_CODEC)`; `BlockState` codec = `id` + `properties`,
//!   `StateHolder.codec`). `worldgen/feature/pumpkin.json` (pumpkin, which
//!   survives anywhere), `worldgen/feature/spore_blossom.json`
//!   (`SporeBlossomBlock.canSurvive` needs a sturdy face above).
//! - `commands/arguments/ResourceKeyArgument.java`: `getStructure` /
//!   `getStructureTemplatePool` of an id missing from the registry throw
//!   `commands.place.structure.invalid` / `commands.place.jigsaw.invalid`
//!   [id] (`translatableEscape`) when the command executes.
//! - `world/level/levelgen/structure/structures/OceanMonumentStructure.java`
//!   `findGenerationPoint`: any biome within 29 blocks of the chunk's (9, 9)
//!   that is not `#required_ocean_monument_surrounding` (`#is_ocean`,
//!   `#is_river`) → empty → invalid start. The `smolmc-flat` world is all
//!   `minecraft:plains`. `IglooStructure`: `onTopOfChunkCenter` (biome check
//!   passes through `validBiome`) always yields its top piece → valid.
//! - `world/level/levelgen/structure/pools/JigsawPlacement.java`
//!   `addPieces`: no jigsaw named `target` in the chosen start element →
//!   empty ("No starting jigsaw"). `worldgen/template_pool/trial_chambers/
//!   decor/disposal.json` has one element, template
//!   `trial_chambers/decor/disposal`, whose one jigsaw is named
//!   `minecraft:disposal`.
//! - `world/level/levelgen/structure/templatesystem/StructureTemplate.java`
//!   `placeInWorld` (false when the chosen palette has no blocks and there
//!   are no entities, or a size component < 1), `processBlockInfos`
//!   (position = `transform(pos, mirror, rotation, pivot 0)` + origin;
//!   state `.mirror(mirror).rotate(rotation)`), `transform` (FRONT_BACK:
//!   x = -x; then CLOCKWISE_90: (x, z) → (-z, x)).
//!   `world/level/block/RotatedPillarBlock.rotate`: a 90° rotation swaps
//!   axis x and z; mirroring leaves the axis.
//!   `structure/nether_fossils/fossil_1.nbt`: size 4×4×5, palette
//!   `bone_block[axis=y]`, `bone_block[axis=x]`, `air` (decoded in
//!   [`FOSSIL_1`]).
use super::edge_cmds_support::*;
use super::edge_waudit_cmd_support::{err, ok};
use super::edge_wres_misc_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::vanilla;

async fn placer(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    op(b, &c).await;
    idle(b, 20).await;
    c
}

/// Waits (bounded) until `c` sees `want` at `p`, then asserts it.
async fn expect_block(b: &Backend, c: &Client, p: [i32; 3], want: i32, what: &str) {
    for _ in 0..40 {
        if block_at(c, p) == Some(want) {
            return;
        }
        idle(b, 2).await;
    }
    panic!(
        "{what}: block at {p:?} is {:?} ({}), vanilla places {}",
        block_at(c, p),
        block_at(c, p)
            .map(vanilla::describe_state)
            .unwrap_or_default(),
        vanilla::describe_state(want)
    );
}

/// VANILLA: module docs (`placeFeature`, `SimpleBlockFeature`).
/// EXPECT: `place feature minecraft:pumpkin 3 64 3` → `feature.success`
///   [minecraft:pumpkin, 3, 64, 3] and a pumpkin there; the inline
///   `{type:"minecraft:simple_block",to_place:{id:"minecraft:stone"}}` at
///   (4, 64, 3) → `feature.success.inline` [4, 64, 3] and stone there;
///   `place feature minecraft:spore_blossom 5 64 3` (open sky above) →
///   `feature.failed` and the block stays air.
/// DETECTS: inline features reported with an id, failed placements
///   reported as success, wrong argument order.
async fn place_feature(b: &Backend) {
    let c = placer(b, "PlaceFeat").await;
    ok(
        b,
        &c,
        "place feature minecraft:pumpkin 3 64 3",
        "commands.place.feature.success",
        &["minecraft:pumpkin", "3", "64", "3"],
    )
    .await;
    expect_block(
        b,
        &c,
        [3, 64, 3],
        vanilla::default_state("pumpkin"),
        "pumpkin feature",
    )
    .await;
    ok(
        b,
        &c,
        "place feature {type:\"minecraft:simple_block\",to_place:{id:\"minecraft:stone\"}} 4 64 3",
        "commands.place.feature.success.inline",
        &["4", "64", "3"],
    )
    .await;
    expect_block(
        b,
        &c,
        [4, 64, 3],
        vanilla::default_state("stone"),
        "inline feature",
    )
    .await;
    err(
        b,
        &c,
        "place feature minecraft:spore_blossom 5 64 3",
        "commands.place.feature.failed",
        &[],
    )
    .await;
    idle(b, 5).await;
    assert_eq!(
        block_at(&c, [5, 64, 3]),
        Some(0),
        "failed feature placed nothing"
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`placeStructure`, ocean monument, igloo).
/// EXPECT: `place structure minecraft:wres_missing 32 64 32` →
///   `structure.invalid` [minecraft:wres_missing]; `place structure
///   minecraft:monument 32 64 32` (`worldgen/structure/monument.json`, an
///   `OceanMonumentStructure`) → `structure.failed`; `place structure minecraft:igloo 32 64 32` →
///   `structure.success` [minecraft:igloo, 32, 64, 32].
/// DETECTS: structures whose own generation check fails reported as
///   placed, the biome filter applied by the command (vanilla passes
///   `b -> true`), a wrong id or position in the reply.
/// LIMITS: the igloo's pieces are random (rotation, basement); only the
///   reply is asserted.
async fn place_structure(b: &Backend) {
    let c = placer(b, "PlaceStruct").await;
    err(
        b,
        &c,
        "place structure minecraft:wres_missing 32 64 32",
        "commands.place.structure.invalid",
        &["minecraft:wres_missing"],
    )
    .await;
    err(
        b,
        &c,
        "place structure minecraft:monument 32 64 32",
        "commands.place.structure.failed",
        &[],
    )
    .await;
    ok(
        b,
        &c,
        "place structure minecraft:igloo 32 64 32",
        "commands.place.structure.success",
        &["minecraft:igloo", "32", "64", "32"],
    )
    .await;
    c.assert_healthy();
}

/// VANILLA: module docs (`placeJigsaw`, `addPieces`).
/// EXPECT: `place jigsaw minecraft:wres_missing minecraft:disposal 1 -16
///   64 16` → `jigsaw.invalid` [minecraft:wres_missing]; `place jigsaw
///   minecraft:trial_chambers/decor/disposal minecraft:wres_missing 1 -16
///   64 16` → `jigsaw.failed`; with target
///   `minecraft:disposal` → `jigsaw.success` [-16, 64, 16].
/// DETECTS: a missing start jigsaw ignored, the reply naming the wrong
///   position.
/// LIMITS: the placed pieces (random rotation) are not asserted.
async fn place_jigsaw(b: &Backend) {
    let c = placer(b, "PlaceJig").await;
    err(
        b,
        &c,
        "place jigsaw minecraft:wres_missing minecraft:disposal 1 -16 64 16",
        "commands.place.jigsaw.invalid",
        &["minecraft:wres_missing"],
    )
    .await;
    err(
        b,
        &c,
        "place jigsaw minecraft:trial_chambers/decor/disposal minecraft:wres_missing 1 -16 64 16",
        "commands.place.jigsaw.failed",
        &[],
    )
    .await;
    ok(
        b,
        &c,
        "place jigsaw minecraft:trial_chambers/decor/disposal minecraft:disposal 1 -16 64 16",
        "commands.place.jigsaw.success",
        &["-16", "64", "16"],
    )
    .await;
    c.assert_healthy();
}

/// `structure/nether_fossils/fossil_1.nbt` blocks: (x, y, z, palette index)
/// with palette 0 = `bone_block[axis=y]`, 1 = `bone_block[axis=x]`,
/// 2 = `air` (decoded from the 26.3 data; 80 blocks, size 4×4×5).
const FOSSIL_1: &[([i32; 3], u8)] = &[
    ([0, 0, 0], 0),
    ([0, 0, 1], 2),
    ([0, 0, 2], 0),
    ([0, 0, 3], 2),
    ([0, 0, 4], 0),
    ([0, 1, 0], 0),
    ([0, 1, 1], 2),
    ([0, 1, 2], 0),
    ([0, 1, 3], 2),
    ([0, 1, 4], 2),
    ([0, 2, 0], 0),
    ([0, 2, 1], 2),
    ([0, 2, 2], 2),
    ([0, 2, 3], 2),
    ([0, 2, 4], 2),
    ([0, 3, 0], 2),
    ([0, 3, 1], 2),
    ([0, 3, 2], 2),
    ([0, 3, 3], 2),
    ([0, 3, 4], 2),
    ([1, 0, 0], 2),
    ([1, 0, 1], 2),
    ([1, 0, 2], 2),
    ([1, 0, 3], 2),
    ([1, 0, 4], 2),
    ([1, 1, 0], 2),
    ([1, 1, 1], 2),
    ([1, 1, 2], 2),
    ([1, 1, 3], 2),
    ([1, 1, 4], 2),
    ([1, 2, 0], 2),
    ([1, 2, 1], 2),
    ([1, 2, 2], 2),
    ([1, 2, 3], 2),
    ([1, 2, 4], 2),
    ([1, 3, 0], 1),
    ([1, 3, 1], 2),
    ([1, 3, 2], 2),
    ([1, 3, 3], 2),
    ([1, 3, 4], 2),
    ([2, 0, 0], 2),
    ([2, 0, 1], 2),
    ([2, 0, 2], 2),
    ([2, 0, 3], 2),
    ([2, 0, 4], 2),
    ([2, 1, 0], 2),
    ([2, 1, 1], 2),
    ([2, 1, 2], 2),
    ([2, 1, 3], 2),
    ([2, 1, 4], 2),
    ([2, 2, 0], 2),
    ([2, 2, 1], 2),
    ([2, 2, 2], 2),
    ([2, 2, 3], 2),
    ([2, 2, 4], 2),
    ([2, 3, 0], 2),
    ([2, 3, 1], 2),
    ([2, 3, 2], 2),
    ([2, 3, 3], 2),
    ([2, 3, 4], 2),
    ([3, 0, 0], 0),
    ([3, 0, 1], 2),
    ([3, 0, 2], 0),
    ([3, 0, 3], 2),
    ([3, 0, 4], 2),
    ([3, 1, 0], 0),
    ([3, 1, 1], 2),
    ([3, 1, 2], 2),
    ([3, 1, 3], 2),
    ([3, 1, 4], 2),
    ([3, 2, 0], 2),
    ([3, 2, 1], 2),
    ([3, 2, 2], 2),
    ([3, 2, 3], 2),
    ([3, 2, 4], 2),
    ([3, 3, 0], 2),
    ([3, 3, 1], 2),
    ([3, 3, 2], 2),
    ([3, 3, 3], 2),
    ([3, 3, 4], 2),
];

/// World position and state of each fossil block placed at `origin` with
/// FRONT_BACK then CLOCKWISE_90 (module docs: x → -x, then (x, z) →
/// (-z, x); axis y stays, axis x becomes z).
fn fossil_cw90_front_back(origin: [i32; 3]) -> Vec<([i32; 3], i32)> {
    FOSSIL_1
        .iter()
        .map(|&([x, y, z], s)| {
            let mx = -x;
            let (rx, rz) = (-z, mx);
            let state = match s {
                0 => vanilla::state("bone_block", &[("axis", "y")]),
                1 => vanilla::state("bone_block", &[("axis", "z")]),
                _ => 0,
            };
            ([origin[0] + rx, origin[1] + y, origin[2] + rz], state)
        })
        .collect()
}

/// VANILLA: module docs (`placeTemplate`, `placeInWorld`, `transform`).
/// EXPECT: `place template minecraft:wres_missing 8 64 8` →
///   `template.invalid` [minecraft:wres_missing]; a template with size 1×1×1
///   and no blocks (world `generated/wres/structure/no_blocks.nbt`) →
///   `template.failed`; `place template minecraft:nether_fossils/fossil_1
///   8 64 8 clockwise_90 front_back` → `template.success`
///   [minecraft:nether_fossils/fossil_1, 8, 64, 8], and each of the 80
///   template blocks is at origin + transform(pos) with axis x turned to
///   z (10 of them bone blocks: 9 axis y, 1 axis x, the rest air).
/// DETECTS: rotation or mirror ignored or applied in the wrong order,
///   block states not rotated, empty templates reported as placed.
async fn place_template(b: &Backend) {
    let c = placer(b, "PlaceTpl").await;
    err(
        b,
        &c,
        "place template minecraft:wres_missing 8 64 8",
        "commands.place.template.invalid",
        &["minecraft:wres_missing"],
    )
    .await;
    write_generated_template(b, "wres", "no_blocks", &empty_template_nbt([1, 1, 1]));
    err(
        b,
        &c,
        "place template wres:no_blocks 8 64 8",
        "commands.place.template.failed",
        &[],
    )
    .await;
    ok(
        b,
        &c,
        "place template minecraft:nether_fossils/fossil_1 8 64 8 clockwise_90 front_back",
        "commands.place.template.success",
        &["minecraft:nether_fossils/fossil_1", "8", "64", "8"],
    )
    .await;
    let want = fossil_cw90_front_back([8, 64, 8]);
    assert_eq!(want.iter().filter(|w| w.1 != 0).count(), 10);
    for (p, s) in &want {
        expect_block(b, &c, *p, *s, "fossil_1 clockwise_90 front_back").await;
    }
    c.assert_healthy();
}

dual_with! {
    place_feature_registered_inline_and_failed => place_feature() [StockOptions::default()];
    place_structure_invalid_failed_and_success => place_structure() [StockOptions::default()];
    place_jigsaw_invalid_failed_and_success => place_jigsaw() [StockOptions::default()];
    place_template_invalid_failed_and_rotated_mirrored_success => place_template() [StockOptions::default()];
}

#[test]
fn edge_wres_misc_place_fossil_anchor() {
    assert_eq!(FOSSIL_1.len(), 4 * 4 * 5);
    assert_eq!(FOSSIL_1.iter().filter(|b| b.1 != 2).count(), 10);
    let w = fossil_cw90_front_back([0, 0, 0]);
    // (1, 3, 0) axis x → mirror (-1, 3, 0) → cw90 (0, 3, -1), axis z.
    assert!(w.contains(&([0, 3, -1], vanilla::state("bone_block", &[("axis", "z")]))));
    // (0, 0, 4) axis y → mirror (0, 0, 4) → cw90 (-4, 0, 0).
    assert!(w.contains(&([-4, 0, 0], vanilla::state("bone_block", &[("axis", "y")]))));
}
