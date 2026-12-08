use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Server, Spec};
use crate::vanilla_likeness::vanilla::{self, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS};

fn chunk_raw(client: &Client, cx: i32, cz: i32) -> Vec<u8> {
    client
        .st()
        .events
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::Chunk { x, z, .. } if *x == cx && *z == cz => Some(e.raw.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("chunk ({cx}, {cz}) not received"))
}

fn decode_biomes_at(client: &Client, cx: i32, cz: i32) -> Vec<Vec<u32>> {
    let raw = chunk_raw(client, cx, cz);
    let mut r = Rd::new(&raw);
    assert_eq!((r.i32().unwrap(), r.i32().unwrap()), (cx, cz));
    for _ in 0..r.varint().unwrap() {
        r.varint().unwrap();
        let len = usize::try_from(r.varint().unwrap()).unwrap();
        r.take(8 * len).unwrap();
    }
    let len = usize::try_from(r.varint().unwrap()).unwrap();
    let mut sec = Rd::new(r.take(len).unwrap());
    let mut biomes = Vec::with_capacity(OVERWORLD_SECTIONS);
    for _ in 0..OVERWORLD_SECTIONS {
        sec.i16().unwrap();
        sec.i16().unwrap();
        sec.paletted(false).unwrap();
        biomes.push(sec.paletted(true).unwrap());
    }
    sec.finish().unwrap();
    biomes
}

/// VANILLA: `world/level/levelgen/flat/FlatLevelGeneratorSettings.java`
/// `getDefault` + `world/level/levelgen/FlatLevelSource.java` `buildTerrain`:
/// layers start at `chunk.getMinY()` (-64): 1 bedrock (y=-64), 2 dirt
/// (y=-63..-62), 1 grass_block (y=-61), air above, and fixed biome
/// `minecraft:plains` across every section.
/// PATH: `FlatLevelSource.buildTerrain` → `LevelChunkSection` →
///   `ClientboundLevelChunkWithLightPacket`.
/// EXPECT: column (0, 0) has bedrock at y=-64, dirt at y=-63/-62,
///   grass_block at y=-61, air from y=-60 up, and `minecraft:plains` biome.
/// WHY: `BuiltinDimensionTypes.OVERWORLD` minY is -64; `FlatLevelSource`
///   iterates `layerIndex` from 0 at `minY`.
/// DETECTS: shifted flat-world base Y (e.g. y=60..63), wrong layer
///   thickness or materials, wrong default biome.
/// LIMITS: `Spec::survival()` configures SmolMC's `Flat` preset.
#[tokio::test(start_paused = true)]
async fn flat_default_layers_match_vanilla_y_levels_and_plains_biome() {
    let s = Server::start(Spec::survival()).await;
    let c = s.join("Geo").await;

    let plains = c
        .st()
        .registry_index("minecraft:worldgen/biome", "minecraft:plains")
        .expect("minecraft:plains in biome registry") as u32;
    let biomes = decode_biomes_at(&c, 0, 0);
    assert_eq!(biomes.len(), OVERWORLD_SECTIONS);
    for (sy, sec) in biomes.iter().enumerate() {
        assert!(
            sec.iter().all(|&b| b == plains),
            "section {sy} biome mismatch: expected all {plains} (plains), got {sec:?}"
        );
    }

    let bedrock = vanilla::default_state("bedrock");
    let dirt = vanilla::default_state("dirt");
    let grass = vanilla::default_state("grass_block");
    let air = vanilla::default_state("air");
    let expected = [
        (OVERWORLD_MIN_Y, bedrock, "bedrock"),
        (OVERWORLD_MIN_Y + 1, dirt, "dirt"),
        (OVERWORLD_MIN_Y + 2, dirt, "dirt"),
        (OVERWORLD_MIN_Y + 3, grass, "grass_block"),
        (OVERWORLD_MIN_Y + 4, air, "air"),
        (60, air, "air"),
        (63, air, "air"),
        (64, air, "air"),
    ];
    for (y, want, name) in expected {
        let got = c.st().block([0, y, 0]).expect("column (0, 0) loaded");
        assert_eq!(
            got,
            want,
            "vanilla default flat at y={y} expects {name} ({want}), got {}",
            vanilla::describe_state(got)
        );
    }
    c.assert_healthy();
}

/// VANILLA: `FlatLevelSource.buildTerrain` applies identical layer states to
/// every column `(x, z)` in every chunk.
/// EXPECT: spawn-neighborhood chunks `(0,0)`, `(1,0)`, `(0,1)`, `(-1,-1)` share
///   the same vertical surface height and layer profile.
/// DETECTS: asymmetric chunk borders, unpopulated edge chunks.
/// LIMITS: samples four columns across four chunks around spawn.
#[tokio::test(start_paused = true)]
async fn flat_world_has_consistent_surface_across_spawn_chunks() {
    let s = Server::start(Spec::survival()).await;
    let c = s.join("FlatCheck").await;
    // Wait until all nearby spawn chunks have streamed in.
    s.until(&c, 40, "surrounding spawn chunks loaded", |st| {
        [(0, 0), (1, 0), (0, 1), (-1, -1)]
            .iter()
            .all(|k| st.chunks.contains_key(k))
    })
    .await;

    let origin_col: Vec<i32> = (-64..=66)
        .map(|y| c.st().block([0, y, 0]).unwrap())
        .collect();
    for [x, z] in [[16, 0], [0, 16], [-1, -1]] {
        let col: Vec<i32> = (-64..=66)
            .map(|y| c.st().block([x, y, z]).unwrap())
            .collect();
        assert_eq!(
            col, origin_col,
            "flat column ({x}, {z}) differs from (0, 0)"
        );
    }
    c.assert_healthy();
}

/// VANILLA: `FlatLevelSource.buildTerrain` is deterministic and independent
/// of clock/wall time.
/// EXPECT: two independent servers send identical block states for spawn chunk `(0, 0)`.
/// DETECTS: non-deterministic terrain initialization or cross-test contamination.
#[tokio::test(start_paused = true)]
async fn flat_world_is_deterministic_across_independent_servers() {
    let s1 = Server::start(Spec::survival()).await;
    let c1 = s1.join("One").await;
    let s2 = Server::start(Spec::survival()).await;
    let c2 = s2.join("Two").await;

    let sec1 = c1.st().chunks.get(&(0, 0)).unwrap().clone();
    let sec2 = c2.st().chunks.get(&(0, 0)).unwrap().clone();
    assert_eq!(sec1, sec2, "chunk (0, 0) differed between two flat servers");
    c1.assert_healthy();
    c2.assert_healthy();
}

/// VANILLA: `ServerPlayer` initial spawn must place feet in non-solid air with
/// headroom and valid loaded terrain (`PlayerList.placeNewPlayer`).
/// EXPECT: `Spec::islands()` generates non-empty terrain at spawn chunk, places
///   the player's feet and head in air, and decodes all chunk packets cleanly.
/// DETECTS: spawning inside solid terrain, empty/corrupt chunk sections.
/// LIMITS: `islands` is a SmolMC built-in preset, not a vanilla noise generator.
#[tokio::test(start_paused = true)]
async fn islands_preset_generates_non_empty_terrain_and_valid_spawn() {
    let s = Server::start(Spec::islands()).await;
    let c = s.join("Islander").await;
    let pos = c.position();
    let bx = pos[0].floor() as i32;
    let by = pos[1].floor() as i32;
    let bz = pos[2].floor() as i32;
    let feet = c.st().block([bx, by, bz]).expect("spawn feet chunk loaded");
    let head = c
        .st()
        .block([bx, by + 1, bz])
        .expect("spawn head chunk loaded");
    assert_eq!(
        feet,
        0,
        "player feet spawned inside {}",
        vanilla::describe_state(feet)
    );
    assert_eq!(
        head,
        0,
        "player head spawned inside {}",
        vanilla::describe_state(head)
    );
    let non_empty = c
        .st()
        .chunks
        .get(&(bx.div_euclid(16), bz.div_euclid(16)))
        .expect("spawn chunk loaded")
        .iter()
        .any(|sec| sec.iter().any(|&b| b != 0));
    assert!(non_empty, "islands spawn chunk is completely empty");
    c.assert_healthy();
}

/// VANILLA: `world/level/levelgen/flat/FlatLevelGeneratorPresets.java:90`
///   registers `the_void` with one air layer, biome `the_void` and
///   `decoration = true`. Its layers are all air, so `voidGen` is true
///   (`FlatLevelGeneratorSettings.java:209`), and decoration still runs for
///   the `the_void` biome (`FlatLevelGeneratorSettings.java:145`).
///   `data/minecraft/worldgen/biome/the_void.json` lists
///   `void_start_platform` in step 10 (TOP_LAYER_MODIFICATION).
///   `ChunkGenerator.applyBiomeDecoration` places it with the chunk's
///   minimum-section origin, y = -64 (`overworld.json` `min_y`).
///   `VoidStartPlatformFeature.place` sets stone at
///   `y = origin.y + 3 = -61` wherever the checkerboard distance to `(8, 8)` is
///   at most 16, and cobblestone at `(8, -61, 8)`.
/// EXPECT: column `(0, 0)` is air from `-64..=319` except stone at `y = -61`;
///   `(8, -61, 8)` is cobblestone; `(24, -61, 8)` is stone and
///   `(25, -61, 8)` is air (radius 16 is inclusive).
/// DETECTS: a missing or misplaced start platform, wrong platform height or
///   radius, stray solid layers, or invalid empty-section palettes.
/// LIMITS: assumes `Spec::void()` is the vanilla `minecraft:the_void` flat
///   preset. Chunks `(0, 0)` and `(1, 0)` must be loaded for the joining player.
/// CORRECTION 2026-12-06: the earlier version expected an all-air column.
///   Its own doc left the start platform as an unresolved question; the
///   source above settles it.
#[tokio::test(start_paused = true)]
async fn void_preset_has_start_platform_and_otherwise_air_column() {
    let s = Server::start(Spec::void()).await;
    let c = s.join("Voider").await;
    let stone = vanilla::default_state("stone");
    let cobble = vanilla::default_state("cobblestone");
    let block = |p: [i32; 3]| -> i32 {
        c.st()
            .block(p)
            .unwrap_or_else(|| panic!("void chunk containing {p:?} not loaded"))
    };
    for y in -64..=319 {
        let b = block([0, y, 0]);
        let want = if y == -61 { stone } else { 0 };
        assert_eq!(
            b,
            want,
            "void column (0, {y}, 0): expected {}, got {}",
            vanilla::describe_state(want),
            vanilla::describe_state(b)
        );
    }
    for (p, want) in [
        ([8, -61, 8], cobble),
        ([24, -61, 8], stone),
        ([25, -61, 8], 0),
    ] {
        let b = block(p);
        assert_eq!(
            b,
            want,
            "void platform at {p:?}: expected {}, got {}",
            vanilla::describe_state(want),
            vanilla::describe_state(b)
        );
    }
    c.assert_healthy();
}
