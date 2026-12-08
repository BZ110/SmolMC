//! World generation presets against the vanilla flat definitions
//! (`data/minecraft/worldgen/world_preset/flat.json`,
//! `data/minecraft/worldgen/flat_level_generator_preset/the_void.json`).
//! Closes gaps in `generation.rs` (layers, plains biome, determinism,
//! void start platform). Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/dedicated/DedicatedServerProperties.java`
//!   `WorldDimensionData.create`: `level-type=minecraft:flat` parses
//!   `generator-settings` with `FlatLevelGeneratorSettings.CODEC`; an empty
//!   object has no required `layers` field, so the preset's own generator
//!   (`world_preset/flat.json`) is kept: layers bedrock 1, dirt 2,
//!   grass_block 1, biome plains, `features` false, `lakes` false,
//!   `structure_overrides` [strongholds, villages].
//! - `the_void` preset: one air layer, biome `the_void`, features true,
//!   `structure_overrides` [] (`FlatLevelGeneratorPresets.java:90`,
//!   `ImmutableSet.of()`).
//! - `world/level/storage/PrimaryLevelData.java` `isFlatWorld`: the
//!   overworld generator is a `FlatLevelSource` (`SpecialWorldProperty.FLAT`);
//!   `ServerLevel.isFlat` returns it for every level.
//! - `world/level/levelgen/FlatLevelSource.java` `getSeaLevel` = -63;
//!   `ServerLevel.getSeaLevel` = the generator's.
//! - Both reach the client in `CommonPlayerSpawnInfo` (`isFlat`,
//!   `seaLevel`) of the Play Login.
use super::edge_dims_support::*;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, OVERWORLD_SECTIONS};

/// VANILLA: module docs (`isFlatWorld`, `FlatLevelSource.getSeaLevel`).
/// EXPECT: on a flat world the Play Login carries `isFlat` = true and sea
///   level -63.
/// DETECTS: a flat world announced as non-flat (client sky/fog horizon) or
///   with the noise overworld's sea level 63.
async fn flat_login(r: &mut Rig) {
    let c = r.join("DimsGen").await;
    let ev = c.events_since(0);
    let info = last_login(&ev);
    assert_eq!(
        (info.flat, info.sea_level),
        (true, -63),
        "Login isFlat / seaLevel:\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

#[tokio::test(start_paused = true)]
async fn flat_login_is_flat_with_sea_level_minus_63() {
    let mut r = Rig::smolmc(Spec::survival(), "flat_login").await;
    flat_login(&mut r).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_flat_login_is_flat_with_sea_level_minus_63() {
    let mut r = Rig::stock("vanilla-flat").await;
    flat_login(&mut r).await;
}

/// VANILLA: module docs: the default flat preset keeps the
///   `strongholds` and `villages` structure sets
///   (`ChunkGeneratorStructureState.createForFlat` with
///   `structure_overrides`). `server/commands/LocateCommand.java`
///   `locateStructure` → `ChunkGenerator.findNearestMapStructure`
///   (radius 100 chunks; concentric-ring strongholds are computed directly)
///   succeeds with `commands.locate.structure.success`.
/// EXPECT: `/locate structure minecraft:village_plains` and `/locate
///   structure minecraft:stronghold` both succeed on the default flat
///   world.
/// WHY: villages use random spread (spacing 34, separation 8) over an
///   all-plains world, so many candidate starts lie inside 100 chunks for
///   any seed; strongholds are placed on rings for every seed.
/// DETECTS: a "flat" world generated without the preset's structures.
/// LIMITS: SmolMC's `Spec::survival()` is taken to be the default flat
///   preset, as `generation.rs` does.
async fn flat_structures(r: &mut Rig) {
    let op = r.join("DimsGen").await;
    for s in ["minecraft:village_plains", "minecraft:stronghold"] {
        r.admin(
            &op,
            &format!("locate structure {s}"),
            "The nearest",
            "commands.locate.structure.success",
        )
        .await;
    }
    healthy(&op);
}

#[tokio::test(start_paused = true)]
async fn default_flat_preset_keeps_villages_and_strongholds() {
    let mut r = Rig::smolmc(Spec::survival(), "flat_structures").await;
    flat_structures(&mut r).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_default_flat_preset_keeps_villages_and_strongholds() {
    let mut r = Rig::stock("vanilla-flat").await;
    flat_structures(&mut r).await;
}

/// Biome ids of every section of chunk (cx, cz) (24 overworld sections;
/// `LevelChunkSection.write`: block count, fluid count, block states,
/// biomes).
fn biomes(c: &Client, cx: i32, cz: i32) -> Vec<Vec<u32>> {
    let raw = c
        .st()
        .events
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::Chunk { x, z, .. } if *x == cx && *z == cz => Some(e.raw.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("chunk ({cx}, {cz}) not received"));
    let mut r = Rd::new(&raw);
    r.i32().unwrap();
    r.i32().unwrap();
    for _ in 0..r.varint().unwrap() {
        r.varint().unwrap();
        let len = usize::try_from(r.varint().unwrap()).unwrap();
        r.take(8 * len).unwrap();
    }
    let len = usize::try_from(r.varint().unwrap()).unwrap();
    let mut sec = Rd::new(r.take(len).unwrap());
    (0..OVERWORLD_SECTIONS)
        .map(|_| {
            sec.i16().unwrap();
            sec.i16().unwrap();
            sec.paletted(false).unwrap();
            sec.paletted(true).unwrap()
        })
        .collect()
}

/// VANILLA: `the_void.json` `biome: minecraft:the_void`; `FlatLevelSource`
///   uses a `FixedBiomeSource` for the preset biome.
/// EXPECT: every biome entry of every section of chunks (0, 0) and (-1, -1)
///   is `minecraft:the_void`.
/// DETECTS: the void preset generated with plains (or another) biome.
/// LIMITS: no stock profile generates the void preset (SmolMC only).
#[tokio::test(start_paused = true)]
async fn void_preset_biome_is_the_void_everywhere() {
    let r = Rig::smolmc(Spec::void(), "void_biome").await;
    let c = r.join("DimsVoid").await;
    let void = c
        .st()
        .registry_index("minecraft:worldgen/biome", "minecraft:the_void")
        .expect("minecraft:the_void in the synchronised biome registry") as u32;
    for (cx, cz) in [(0, 0), (-1, -1)] {
        r.wait(&c, 40, "chunk loaded", move |st| {
            st.chunks.contains_key(&(cx, cz))
        })
        .await;
        for (sy, sec) in biomes(&c, cx, cz).iter().enumerate() {
            assert!(
                sec.iter().all(|&b| b == void),
                "chunk ({cx}, {cz}) section {sy}: expected all the_void ({void}), got {sec:?}"
            );
        }
    }
    healthy(&c);
}

/// VANILLA: module docs (`isFlatWorld` is true for any `FlatLevelSource`,
///   including the void preset; sea level -63).
/// EXPECT: the void preset's Login carries `isFlat` = true and sea level -63.
/// DETECTS: the void preset announced as a non-flat world.
/// LIMITS: SmolMC only (no stock void profile).
#[tokio::test(start_paused = true)]
async fn void_preset_login_is_flat_with_sea_level_minus_63() {
    let mut r = Rig::smolmc(Spec::void(), "void_login").await;
    flat_login(&mut r).await;
}

/// VANILLA: `MinecraftServer.setInitialSpawn`: flat origin chunk (0, 0)
///   (`ChunkGenerator.getOrigin`), `PlayerSpawnFinder.getSpawnPosInChunk`
///   takes the first valid column scanning x then z from (0, 0): the start
///   platform (`VoidStartPlatformFeature`, stone at y = -61 within
///   checkerboard distance 16 of (8, 8)) gives (0, -60, 0), yaw 0, pitch 0.
///   A new player then spawns by `PlayerSpawnFinder.findSpawn` with radius
///   10: columns outside the platform have no full-faced block
///   (`getLevelRespawnPos` returns null), so only platform columns
///   (x, z >= -8) inside the 21 x 21 square qualify, at y = -60.
/// EXPECT: SetDefaultSpawnPosition (overworld, (0, -60, 0), 0, 0); the
///   first PlayerPosition is (x + 0.5, -60.0, z + 0.5) with integer x, z in
///   [-8, 10].
/// DETECTS: spawning in the void beside the platform, a world spawn not on
///   the platform.
/// LIMITS: SmolMC only; assumes SmolMC's default `respawn_radius` 10.
#[tokio::test(start_paused = true)]
async fn void_preset_first_join_lands_on_start_platform() {
    let r = Rig::smolmc(Spec::void(), "void_spawn").await;
    let c = r.join("DimsVoid").await;
    let ev = c.events_since(0);
    assert_eq!(
        last_default_spawn(&ev),
        Some(("minecraft:overworld".to_owned(), [0, -60, 0], 0.0, 0.0)),
        "SetDefaultSpawnPosition:\n{}",
        fmt_events(&ev)
    );
    let pos = positions(&ev).first().map(|p| p.0).expect("PlayerPosition");
    let ok = |v: f64| (v - 0.5).fract() == 0.0 && (-8.0..=10.0).contains(&(v - 0.5));
    assert!(
        ok(pos[0]) && ok(pos[2]) && pos[1] == -60.0,
        "first-join position {pos:?} is not on the start platform"
    );
    let below = c
        .st()
        .block([pos[0].floor() as i32, -61, pos[2].floor() as i32]);
    assert!(
        below == Some(vanilla::default_state("stone"))
            || below == Some(vanilla::default_state("cobblestone")),
        "block under the spawn: {below:?}"
    );
    healthy(&c);
}

/// VANILLA: `the_void.json` `structure_overrides: []`: no structure set is
///   placed, so `LocateCommand.locateStructure` fails with
///   `commands.locate.structure.not_found` (an `ERROR_STRUCTURE_NOT_FOUND`
///   failure reply).
/// EXPECT: `/locate structure minecraft:stronghold` on the void preset
///   replies `commands.locate.structure.not_found`.
/// DETECTS: structures generated on the void preset.
/// LIMITS: SmolMC only (no stock void profile).
#[tokio::test(start_paused = true)]
async fn void_preset_has_no_strongholds() {
    let r = Rig::smolmc(Spec::void(), "void_structures").await;
    let op = r.join("DimsVoid").await;
    r.admin(
        &op,
        "locate structure minecraft:stronghold",
        "Could not find",
        "commands.locate.structure.not_found",
    )
    .await;
    healthy(&op);
}
