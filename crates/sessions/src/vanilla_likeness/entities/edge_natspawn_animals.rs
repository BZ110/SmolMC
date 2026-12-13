//! Animal-spawn negative geometry: the `ANIMALS_SPAWNABLE_ON` block tag and
//! the `getRawBrightness(pos, 0) > 8` light gate of
//! `Animal.checkAnimalSpawnRules` (`world/entity/animal/Animal.java:116-124`),
//! witnessed end to end on stock 26.3 (Awaiting validation). The SmolMC twin
//! carries the uniform ENT-edge_natspawn-01 SETUP mask (see
//! `edge_natspawn_support`).
//!
//! Shared VANILLA block: `Animal.checkAnimalSpawnRules` requires BOTH
//! `level.getBlockState(pos.below()).is(BlockTags.ANIMALS_SPAWNABLE_ON)`
//! — the tag holds `minecraft:grass_block` ONLY
//! (`unz/data/minecraft/tags/block/animals_spawnable_on.json`) — AND
//! `EntitySpawnReason.ignoresLightRequirements(reason) ||
//! isBrightEnoughToSpawn(level, pos)`, where `isBrightEnoughToSpawn` is
//! `level.getRawBrightness(pos, 0) > 8` (strictly greater). NATURAL does NOT
//! ignore light (`EntitySpawnReason.java:13-15` — only TRIAL_SPAWNER does).
//! `getRawBrightness(pos, 0)` is `max(blockLight, skyLight - 0)`
//! (`LevelLightEngine.java:150-155`) — the sky LAYER value, which the light
//! engine keeps at 15 on the open flat surface day AND night (day/night
//! darkening applies only through the `skyDarken` read parameter used by the
//! MONSTER checks, `Monster.java:87-102` — animals pass 0). The smolmc-flat
//! profile is air y -64..59 / bedrock y 60 / dirt y 61-62 / grass y 63, so
//! the only animal-legal SURFACE position is y 64 (below = y 63; every lower
//! y has dirt/bedrock below, failing the tag), and the void under the
//! bedrock has air but no solid floor — the two conjuncts are separable
//! only with fixtures:
//!
//! - TAG gate: paving the whole Chebyshev-8-chunk spawn disk at y 63 with
//!   stone removes every tag-legal position. Stone still passes the
//!   placement leg (`BlockBehaviour.java:459-461` default `isValidSpawn` =
//!   `isFaceSturdy(UP) && lightEmission < 14`; `SpawnPlacementTypes.ON_GROUND`
//!   `isValidEmptySpawnBlock` at pos/above, `NaturalSpawner.java:328-330`),
//!   so the tag check is the only remaining barrier — a tag-blind
//!   implementation would spawn on the stone.
//! - LIGHT gate: six 20x20 pockets whose grass floor layer is placed at
//!   y 20 INSIDE the void (the smolmc-flat profile is air y -64..59 under
//!   the bedrock at y 60, so the candidate cells y 21-22 are already air).
//!   The void is sealed from the sky by the bedrock/dirt/grass layers, so
//!   the pocket cells have raw brightness 0 (no sky, no block light) while
//!   the grass floor keeps the tag leg satisfied — the only placement-legal
//!   dark positions on the flat world. A light-blind implementation would
//!   spawn in the pockets.
//!
//! With the disk paved AND the pockets dark, EVERY candidate position fails
//! at least one conjunct, so the zero-creature window is deterministic; each
//! fixture isolates one gate for a broken implementation to leak through.
use super::edge_natspawn_support::{
    DARK_POCKETS, NATS_NOON_CREATIVE, carve_dark_pocket, is_creature_type, pave_spawn_disk,
    require_natural_spawn_surface, window,
};
use super::edge_spawn_support::{dual, setup};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::vanilla;

/// One structural sample per pocket: the pocket floor cell (x centre, 20, z
/// centre) that must read as grass_block after carving.
const POCKET_FLOOR_SAMPLES: [[i32; 3]; 6] = [
    [45, 20, 0],    // P1 east
    [-45, 20, 30],  // P2 north-west
    [0, 20, 55],    // P3 north
    [30, 20, -45],  // P4 south-east
    [-45, 20, -45], // P5 south-west
    [30, 20, 30],   // P6 north-east
];

/// Three surface samples inside the paved disk that must read as stone.
const SURFACE_SAMPLES: [[i32; 3]; 3] = [[0, 63, 0], [40, 63, 0], [-100, 63, 100]];

/// VANILLA: `Animal.java:116-124` `checkAnimalSpawnRules` (grass-only tag +
/// `getRawBrightness(pos, 0) > 8`); `SpawnPlacements.java:108-160` registers
/// the plains animals (cow/pig/sheep/chicken/horse/donkey and the rest of the
/// category) ON_GROUND with this predicate; `NaturalSpawner.java:268-272`
/// `isValidSpawnPostitionForType` runs `SpawnPlacements.isSpawnPositionOk`
/// (ON_GROUND: `SpawnPlacementTypes.java:28-54` — below `isValidSpawn`, pos
/// and above empty per `NaturalSpawner.isValidEmptySpawnBlock` :328-330) and
/// `SpawnPlacements.checkSpawnRules` (:80-88, peaceful first, then the
/// registered predicate) before `isValidPositionForMob` (:290-292) and
/// `addFreshEntityWithPassengers` (:225).
/// PATH: ServerChunkCache.tickChunks -> (gameTime % 400 == 0 attempt ticks)
///   -> spawnForChunk -> spawnCategoryForPosition -> per-position
///   isSpawnPositionOk + checkSpawnRules -> the two conjuncts above.
/// EXPECT: with the spawn disk paved at y 63 (stone), six dark grass pocket
///   floors placed in the void under the bedrock, and noon light, NO
///   creature-category entity is added in a 4800-tick window (>= 11 creature
///   attempt ticks); the three surface samples read stone and all six pocket
///   floors read grass.
/// WHY: every candidate position fails >= 1 conjunct — surface positions
///   (the only y-64 candidates) have stone below (tag fail), pocket
///   positions have raw brightness 0 (0 > 8 fail) — so the zero is a
///   deterministic consequence of the two gates, not a probability.
/// DETECTS: a missing/inverted tag check (leak: animals on the stone
///   surface, ~12 expected spawns per attempt tick), a missing light check
///   (leak: animals in the dark pockets, ~1 expected spawn per attempt
///   tick), and fixture failure (the structural samples prove the world is
///   in the asserted state before the window).
/// LIMITS: no positive control that animals CAN spawn on normal grass —
///   that moment is random and excluded (coverage-ledger exclusion 1; the
///   `edge_spawn` slice documents the same exclusion); the strictness of
///   `> 8` at exactly brightness 8 is not constructible on the flat world
///   without breaking the deterministic-zero design (documented, not
///   asserted); dark-pocket MONSTER spawns are possible (irrelevant —
///   creature-only predicate); bats cannot use the grass pockets
///   (BATS_SPAWNABLE_ON fails on grass).
async fn animal_geometry(b: &Backend) {
    require_natural_spawn_surface(b, "animal_geometry");
    let c = setup(b, NATS_NOON_CREATIVE).await;
    // 1. Pave the whole spawn disk: no tag-legal surface position remains.
    pave_spawn_disk(b).await;
    // 2. Place six dark pocket floors (grass) in the void under the
    //    bedrock: tag-legal but brightness-0 positions (the light gate's
    //    only flat-world target). The candidate cells y 21-22 are already
    //    air, so only the floor layer is filled.
    for i in 0..DARK_POCKETS.len() {
        carve_dark_pocket(b, i, "grass_block").await;
    }
    // TRAP (fill_stock doc): frozen-time block changes become client-visible
    // only via the next stepped tick — step once, then read the state.
    b.tick(2).await;
    b.quiet().await;
    // 3. Structural proof of the fixture state (fresh client reads).
    for p in SURFACE_SAMPLES {
        assert_eq!(
            c.st().block(p),
            Some(vanilla::default_state("stone")),
            "PRECONDITION: surface sample {p:?} is stone (ANIMALS_SPAWNABLE_ON \
             holds grass_block only)"
        );
    }
    for p in POCKET_FLOOR_SAMPLES {
        assert_eq!(
            c.st().block(p),
            Some(vanilla::default_state("grass_block")),
            "PRECONDITION: pocket floor sample {p:?} is grass_block"
        );
    }
    // 4. The deterministic zero window (>= 11 creature attempt ticks).
    let (found, _ev, dump) = window(b, &c, 4800, is_creature_type).await;
    assert!(
        found.is_empty(),
        "animal geometry: surface is tag-blocked (stone) and the only grass \
         pockets are dark (brightness 0 <= 8) — no creature-category entity \
         may spawn in 4800 ticks; got {found:?}\n{dump}"
    );
    c.assert_healthy();
}

dual! {
    animals_spawn_neither_on_stone_nor_in_the_dark_pockets => animal_geometry();
}
