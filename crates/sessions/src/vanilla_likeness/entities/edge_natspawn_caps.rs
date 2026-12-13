//! Per-category GLOBAL spawn caps of the natural-spawn pipeline
//! (`NaturalSpawner.SpawnState.canSpawnForCategoryGlobal`) and the PER-PLAYER
//! local cap (`LocalMobCapCalculator`), end to end on stock 26.3
//! (Awaiting validation). The SmolMC twins carry the uniform
//! ENT-edge_natspawn-01 SETUP mask (see `edge_natspawn_support`).
//!
//! Shared VANILLA block (all scenarios here): `MobCategory.java:8`
//! per-category maxima — MONSTER 70, CREATURE 10, AMBIENT 15, AXOLOTLS 5,
//! UNDERGROUND_WATER_CREATURE 5, WATER_CREATURE 5, WATER_AMBIENT 20, MISC
//! -1 (MISC is excluded from `SPAWNING_CATEGORIES`,
//! `NaturalSpawner.java:65-69`). The global cap is
//! `max * spawnableChunkCount / 289` (`NaturalSpawner.java:503-507`,
//! `MAGIC_NUMBER = 17² = 289` at :64); `spawnableChunkCount` is the number
//! of chunks in the `FixedPlayerDistanceChunkTracker(8)` of
//! `DistanceManager.java:45,188-191` — Chebyshev distance <= 8 chunks
//! (`ChunkTracker.java:18-35` 8-neighbour propagation; `setLevel` drops
//! levels > 8, `DistanceManager.java:246-256`), i.e. 17x17 = 289 per
//! player, disjoint while the players are far enough apart. Counted mobs:
//! every loaded non-persistence-required `Mob` (`NaturalSpawner.createState`
//! :73-111); `/summon ... {NoAI:1b}` never sets PersistenceRequired, so
//! counted summons fill the cap deterministically. The category filter runs
//! in `getFilteredSpawningCategories` (:113-127) BEFORE any per-chunk work;
//! CREATURE is `isPersistent`, so its attempts additionally require
//! `gameTime % 400 == 0` (`ServerChunkCache.java:388`) — a 2400-tick window
//! holds >= 5 such attempt ticks (`floor(2400/400) - 1`), while AMBIENT and
//! MONSTER (`isPersistent` false) are attempted every tick.
use super::edge_natspawn_support::{
    NATS_NIGHT_CREATIVE, NATS_NOON_CREATIVE, carve_dark_pocket, is_ambient_type, is_creature_type,
    is_hostile_kind, removed_for_any, require_natural_spawn_surface, window,
};
use super::edge_spawn_support::{OP, adds, dual, setup, summon_batch};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Two players 320 blocks apart: disjoint Chebyshev-8-chunk spawn disks
/// (17x17 chunks = 272 blocks wide, gap >= 32 blocks between them) and
/// mutually > 128 blocks, so every chunk of one disk sees exactly one
/// player for `LocalMobCapCalculator` (`ChunkMap.java:1106-1114` Euclidean
/// < 128, spectators excluded) and `getNaturalSpawnChunkCount()` counts
/// both disks (578).
const PLAYER_A: [f64; 3] = [-160.0, 64.0, 0.5];
const PLAYER_B: [f64; 3] = [160.0, 64.0, 0.5];

/// Joins A through the shared setup (natural spawning ON, night, creative),
/// moves A to [`PLAYER_A`], joins the creative witness B at [`PLAYER_B`],
/// and returns both clients. The chunk generation animals B's teleport may
/// create near B are CREATURE-category only (`NaturalSpawner.
/// spawnMobsForChunkGeneration` :332-336) and cannot interact with the
/// MONSTER assertions below.
async fn two_player_setup(b: &Backend) -> (Client, Client) {
    let a = setup(b, NATS_NIGHT_CREATIVE).await;
    b.move_player(&a, OP, PLAYER_A, Some((0.0, 0.0))).await;
    let ob = b.join("SpawnB").await;
    match b {
        Backend::Stock(s) => s.gamemode("creative", "SpawnB").await,
        Backend::SmolMc(s) => s.fixture_game_mode(&ob, 1).await,
    };
    b.move_player(&ob, "SpawnB", PLAYER_B, Some((0.0, 0.0)))
        .await;
    b.quiet().await;
    (a, ob)
}

/// Format the AddEntity rows of a client's event slice that pass `pred`.
fn hostile_rows(ev: &[Event]) -> Vec<String> {
    adds(ev)
        .into_iter()
        .filter(|x| is_hostile_kind(x.2))
        .map(|x| format!("{} #{} at {:?}", vanilla::entity_type_name(x.2), x.1, x.3))
        .collect()
}

/// VANILLA: `MobCategory.java:8` CREATURE max 10; `NaturalSpawner.java:503-507`
/// global cap `10 * 289 / 289 = 10` for the one player (`DistanceManager.java:45`
/// tracker(8) = 289 chunks); `:113-127` filters CREATURE out of the attempted
/// categories once `createState` (:73-111) counts >= 10 loaded non-persistent
/// mobs; CREATURE is `isPersistent` so its attempts happen only on
/// `gameTime % 400 == 0` ticks (`ServerChunkCache.java:388`).
/// PATH: ServerChunkCache.tickChunks -> createState -> getFilteredSpawningCategories
///   (CREATURE dropped) -> spawnForChunk never attempts the category.
/// EXPECT: with 10 counted NoAI cows loaded within ~7 blocks of the only
///   player at noon, NO creature-category entity is added in a 2400-tick
///   window (>= 5 attempt ticks), and the 10 cows are never removed.
/// WHY: 10 < 10 is false — the integer-division cap is exactly the category
///   maximum for one player; the filter runs before any position check, so
///   the zero is guaranteed, not probabilistic.
/// DETECTS: summoned (non-persistent) mobs not counted (count 0 releases
///   BOTH caps -> creatures leak); a cap value HIGHER than the category
///   maximum (the local cap then unblocks: 10 < 11 -> `MobCounts.canSpawn`
///   true -> spawns leak); and a "cap" implemented as immediate despawn (the
///   liveness leg). OVER-DETERMINED — this row does NOT isolate the GLOBAL
///   filter: with the 10 counted cows the sole player's local CREATURE count
///   is 10 >= 10 (`LocalMobCapCalculator.MobCounts.canSpawn` :74-76), so
///   every chunk within 128 of the player is locally blocked (`canSpawn`
///   :44-60), and the spawn-set corners beyond 128 have no player in range
///   -> `canSpawn` returns false (:50-52); CREATURE cannot leak even if
///   `canSpawnForCategoryGlobal` were forced true. The shared global
///   formula's removal IS caught by T2's B-leg (B's local count is 0, so a
///   MONSTER leak is visible there); a too-LOW cap is indistinguishable here
///   (10 >= 9 and 10 >= 10 both filter to zero).
/// LIMITS: the partner row (9 counted cows -> animals MAY spawn) is random
///   and not asserted (coverage-ledger exclusion 1); noon keeps MONSTER off
///   the board via the light gate (`edge_spawn_natural` owns that row); the
///   10 cows are paired and liveness-checked as the positive precondition.
async fn creature_cap_ten(b: &Backend) {
    require_natural_spawn_surface(b, "creature_cap_ten");
    let c = setup(b, NATS_NOON_CREATIVE).await;
    let positions: Vec<[f64; 3]> = (0..10)
        .map(|i| {
            [
                -6.5 + 2.0 * (i % 5) as f64,
                64.0,
                -2.5 + 2.0 * (i / 5) as f64,
            ]
        })
        .collect();
    let ids = summon_batch(b, &c, "cow", &positions, "{NoAI:1b}").await;
    assert_eq!(ids.len(), 10, "PRECONDITION: 10 counted cows paired");
    let (found, ev, dump) = window(b, &c, 2400, is_creature_type).await;
    assert!(
        found.is_empty(),
        "creature cap reached (10 counted, cap 10*289/289 = 10): no natural \
         CREATURE-category entity in 2400 ticks; got {found:?}\n{dump}"
    );
    let removed = removed_for_any(&ev, &ids);
    assert!(
        removed.is_empty(),
        "the 10 counted cows must stay loaded through the window; \
         RemoveEntities at ticks {removed:?}\n{dump}"
    );
    c.assert_healthy();
}

/// VANILLA: `MobCategory.java:8` AMBIENT max 15, `isPersistent` false
/// (attempted every tick); `Bat.java:222-224` `checkBatSpawnRules`:
/// `pos.getY() < WORLD_SURFACE heightmap`, `random.nextBoolean()` rejection,
/// `getMaxLocalRawBrightness(pos) > random.nextInt(4)` rejection (brightness
/// 0 passes always), `BATS_SPAWNABLE_ON` block below
/// (`tags/block/bats_spawnable_on.json` = `#minecraft:base_stone_overworld`
/// = stone/granite/diorite/andesite/tuff/deepslate), `Mob.checkMobSpawnRules`
/// (`Mob.java:883-887`); registered ON_GROUND (`SpawnPlacements.java:101`).
/// The smolmc-flat profile is air y -64..59 / bedrock y 60 / dirt y 61-62 /
/// grass y 63, so the only bat-legal position is a placed floor layer inside
/// the void under the bedrock: a carved dark pocket (floor y 20, candidate
/// cells y 21-22 already air, void sealed from sky light → raw brightness 0)
/// gives a cap-broken implementation somewhere to spawn while the intact cap
/// filters AMBIENT globally
/// (`NaturalSpawner.java:503-507`, 15*289/289 = 15).
/// PATH: ServerChunkCache.tickChunks -> createState (counts the 15 NoAI bats)
///   -> getFilteredSpawningCategories (AMBIENT dropped at 15) -> no attempt.
/// EXPECT: with 15 counted NoAI bats and one dark stone pocket, NO
///   AMBIENT-category entity is added in an 800-tick noon window, and the
///   15 bats are never removed.
/// WHY: the pocket is the detection target — with the category filtered, the
///   pocket is never attempted. OVER-DETERMINED — this row does NOT isolate
///   the GLOBAL filter: the 15 counted bats sit near the sole player and are
///   attributed to it (`NaturalSpawner:101-103` -> `LocalMobCapCalculator.
///   addMob` :31-42), so that player's local AMBIENT count is 15 >= 15;
///   pocket P1 is ~36-56 blocks from the player — far inside the 128-block
///   gate (`ChunkMap:1106-1114`, Euclidean < 16384) — so `canSpawn(AMBIENT,
///   P1)` fails on the LOCAL cap alone (:44-60/:74-76) even if
///   `canSpawnForCategoryGlobal` were forced true, and no other bat-legal
///   position exists on the flat profile (the surface fails BATS_SPAWNABLE_ON).
///   The shared global formula's removal IS caught by T2's B-leg; a too-HIGH
///   AMBIENT cap is caught here (the local cap then unblocks the pocket).
/// DETECTS: bats not counted (count 0 releases BOTH caps -> bats leak into
///   the pocket); a cap value HIGHER than the AMBIENT maximum (the local cap
///   then unblocks the pocket: 15 < 16 -> spawns leak); and a "cap"
///   implemented as immediate despawn (the liveness leg). Like C1, OVER-
///   DETERMINED — does NOT isolate the GLOBAL filter (the local cap blocks
///   P1 independently); the shared formula's removal is caught by T2's B-leg.
/// LIMITS: the pocket is the only bat position on flat ground (surface bats
///   fail the y < heightmap rule); dark-pocket MONSTER spawns are possible
///   (irrelevant — AMBIENT-only predicate); the partner row (14 bats) is
///   RNG and not asserted.
async fn ambient_cap_fifteen(b: &Backend) {
    require_natural_spawn_surface(b, "ambient_cap_fifteen");
    let c = setup(b, NATS_NOON_CREATIVE).await;
    carve_dark_pocket(b, 0, "stone").await;
    // TRAP (fill_stock doc): frozen-time block changes become client-visible
    // only via the next stepped tick — step once, then read the state.
    b.tick(2).await;
    b.quiet().await;
    let surface = c.st().block([0, 63, 0]);
    let floor = c.st().block([45, 20, 0]);
    assert_eq!(
        surface,
        Some(vanilla::default_state("grass_block")),
        "PRECONDITION: the surface under the player is still grass \
         (the pocket is carved underground only)"
    );
    assert_eq!(
        floor,
        Some(vanilla::default_state("stone")),
        "PRECONDITION: pocket P1 floor at [45, 20, 0] is stone \
         (BATS_SPAWNABLE_ON via #minecraft:base_stone_overworld)"
    );
    let positions: Vec<[f64; 3]> = (0..15)
        .map(|i| {
            [
                -6.5 + 2.0 * (i % 5) as f64,
                64.0,
                -2.5 + 2.0 * (i / 5) as f64,
            ]
        })
        .collect();
    let ids = summon_batch(b, &c, "bat", &positions, "{NoAI:1b}").await;
    assert_eq!(ids.len(), 15, "PRECONDITION: 15 counted bats paired");
    let (found, ev, dump) = window(b, &c, 800, is_ambient_type).await;
    assert!(
        found.is_empty(),
        "ambient cap reached (15 counted, cap 15*289/289 = 15): no natural \
         AMBIENT-category entity in 800 ticks; got {found:?}\n{dump}"
    );
    let removed = removed_for_any(&ev, &ids);
    assert!(
        removed.is_empty(),
        "the 15 counted bats must stay loaded through the window; \
         RemoveEntities at ticks {removed:?}\n{dump}"
    );
    c.assert_healthy();
}

/// VANILLA: `LocalMobCapCalculator.java:44-60` `canSpawn(category, pos)`:
/// a chunk may spawn a category only while SOME player within Euclidean < 128
/// (`ChunkMap.java:1106-1114` `playerIsCloseEnoughForSpawning`, spectators
/// excluded; `:1085-1104` `getPlayersCloseForSpawning`) has fewer than
/// `getMaxInstancesPerChunk()` of it (`MobCounts.canSpawn` :74-76); mobs are
/// attributed to the nearby players by `createState`/`afterSpawn`
/// (`NaturalSpawner.java:101-103,492` -> `LocalMobCapCalculator.addMob`
/// :31-42); `spawnForChunk` (`NaturalSpawner.java:129-148`) checks
/// `canSpawnForCategoryLocal` per chunk (`SpawnState` :509-511). The global
/// cap for two far-apart players is `70 * 578 / 289 = 140`
/// (`NaturalSpawner.java:503-507`; two disjoint 289-chunk disks), so with 70
/// counted monsters the MONSTER category stays GLOBALLY active while each
/// player's own disk is locally gated.
/// PATH: two players 320 apart -> 70 NoAI zombies near A -> A's disk chunks
///   see only A (B is > 128 away from every A-disk chunk) -> A's count
///   70 >= 70 -> `canSpawn` false for every A-disk chunk -> no MONSTER
///   attempt lands in A's disk; B-disk spawns (if any) are >= 192 blocks
///   from A, outside A's 10-chunk view.
/// EXPECT: in a 300-tick night window, client A observes NO monster-category
///   AddEntity at all.
/// WHY: the only gate that can silence A's disk while the global cap (140)
///   is not reached is the per-player LOCAL cap — a global-only or
///   missing-local-cap implementation would spawn in A's disk (24-128 blocks
///   from A, fully tracked by A).
/// DETECTS: a missing local cap, a local cap that ignores which player is
///   near the chunk, and counting summoned monsters to the wrong player.
/// LIMITS: B-disk natural spawns are possible and not asserted (B is
///   creative, far outside A's view); a monster may spawn near A during the
///   one stepped tick of A's teleport (before the window mark) — it only
///   raises A's counted total, keeping the cap condition true.
async fn local_cap_two_players(b: &Backend) {
    require_natural_spawn_surface(b, "local_cap_two_players");
    let (a, ob) = two_player_setup(b).await;
    let positions: Vec<[f64; 3]> = (0..70)
        .map(|i| {
            [
                -166.5 + 2.0 * (i % 7) as f64,
                64.0,
                -8.5 + 2.0 * (i / 7) as f64,
            ]
        })
        .collect();
    let ids = summon_batch(b, &a, "zombie", &positions, "{NoAI:1b}").await;
    assert_eq!(
        ids.len(),
        70,
        "PRECONDITION: 70 counted zombies paired around A"
    );
    let ma = a.mark();
    b.tick_bulk(300).await;
    let ev_a = a.events_since(ma);
    let found = hostile_rows(&ev_a);
    assert!(
        found.is_empty(),
        "local cap: A's disk is gated by A's own 70 counted (70 >= 70) while \
         the two-player global cap (70*578/289 = 140) is NOT reached — A must \
         see no monster AddEntity in 300 ticks; got {found:?}\n{}",
        fmt_events(&ev_a)
    );
    a.assert_healthy();
    ob.assert_healthy();
}

/// VANILLA: same global formula with `spawnableChunkCount = 578` (two
/// disjoint Chebyshev-8-chunk disks, `DistanceManager.java:188-191` counts
/// both): MONSTER cap `70 * 578 / 289 = 140` (`NaturalSpawner.java:503-507`).
/// The filter (`:113-127`) runs before any per-chunk/per-player work, so at
/// count >= 140 NO disk — including a disk whose own player has zero counted
/// monsters — is attempted.
/// PATH: 140 NoAI zombies near A -> global MONSTER count 140 >= 140 ->
///   MONSTER dropped from the category list -> neither disk spawns.
/// EXPECT: in a 300-tick night window, NEITHER client A nor client B (whose
///   local count is 0) observes any monster-category AddEntity.
/// WHY: 140 < 140 is false — the scaled global cap excludes the category for
///   the whole state; B's empty local cap cannot re-enable it because the
///   global filter precedes the local check.
/// DETECTS: a missing global cap (B's disk would spawn at local count
///   0 < 70), and a global cap that does not apply to multi-player states.
/// LIMITS: this row witnesses the 140 exclusion boundary; the positive side
///   of the scaling (139 counted -> B's disk MAY spawn) is random and not
///   asserted (coverage-ledger exclusion 1). R2 — the SCALING FACTOR itself
///   is witnessed only on the EXCLUSION side: a no-scaling mutant
///   (`maxMobCount = getMaxInstancesPerChunk()`, ignoring spawnableChunkCount)
///   SURVIVES this row (140 >= 70 filters identically to 140 >= 140), T1
///   (no-scaling cap 70 -> 70 >= 70 filters -> A silent -> passes), and
///   C1/C2/animals, because the sole discriminator (139 counted -> B's disk may
///   spawn under scaled 140 but not under no-scaling 70) is RNG. The self-
///   check pins the arithmetic (70*578/289 == 140); vanilla's USE of the
///   factor is witnessed only via the exclusion side (count >= cap holds
///   under both scalings). Tracked limitation, not a defect. Monsters that
///   spawned near B before the window mark (teleport step) stay silent —
///   they never emit AddEntity during the window.
async fn global_cap_two_players(b: &Backend) {
    require_natural_spawn_surface(b, "global_cap_two_players");
    let (a, ob) = two_player_setup(b).await;
    let positions: Vec<[f64; 3]> = (0..140)
        .map(|i| {
            [
                -173.5 + 2.0 * (i % 14) as f64,
                64.0,
                -8.5 + 2.0 * (i / 14) as f64,
            ]
        })
        .collect();
    let ids = summon_batch(b, &a, "zombie", &positions, "{NoAI:1b}").await;
    assert_eq!(
        ids.len(),
        140,
        "PRECONDITION: 140 counted zombies paired around A"
    );
    let ma = a.mark();
    let mb = ob.mark();
    b.tick_bulk(300).await;
    let ev_a = a.events_since(ma);
    let ev_b = ob.events_since(mb);
    let found_a = hostile_rows(&ev_a);
    let found_b = hostile_rows(&ev_b);
    assert!(
        found_a.is_empty(),
        "global cap: 140 counted >= 70*578/289 = 140 -> MONSTER filtered \
         globally; A must see no monster AddEntity in 300 ticks; got {found_a:?}\n{}",
        fmt_events(&ev_a)
    );
    assert!(
        found_b.is_empty(),
        "global cap scaled to the two-player state: 140 counted >= 140 even \
         though B's own local count is 0 — B's disk must stay silent too; \
         got {found_b:?}\n{}",
        fmt_events(&ev_b)
    );
    a.assert_healthy();
    ob.assert_healthy();
}

dual! {
    creature_cap_ten_blocks_natural_animal_spawning => creature_cap_ten();
    ambient_cap_fifteen_blocks_natural_bat_spawning => ambient_cap_fifteen();
    local_cap_gates_the_counted_players_disk_under_two_far_apart_players => local_cap_two_players();
    global_cap_scales_to_one_hundred_forty_under_two_far_apart_players => global_cap_two_players();
}
