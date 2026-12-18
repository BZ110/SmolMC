# Entities edge slice `edge_natspawn` — NATURAL-SPAWN COMPLETIONS (per-category global caps, animal-spawn geometry, two-player cap differential)

Module: `crates/sessions/src/vanilla_likeness/entities/` (files `edge_natspawn_support.rs`,
`edge_natspawn_caps.rs`, `edge_natspawn_animals.rs`)
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_natspawn`
Status of every test: **gate-1 validated — fix round R1/R2/R3 CLOSED by re-audit, INTEGRATED in `4074e3e` (automated review, 2026-12-13)**; see STATUS below.

Coverage-ledger slot: Tier 2 #3 (G7 natural-spawn completions), M78-M80 — the
family after G5 patrol (`edge_patrol`).

## Scope and dedup (verified by reading the covering files)

- **`edge_spawn_natural` OWNS the five negative natural-spawn rows**
  (`edge_spawn_natural.rs:165-171`, area doc `entities-edge_spawn.md` coverage
  row "Natural spawning bounds"): `spawn_mobs false`, `spawn_monsters false`,
  the noon MONSTER light gate, the Peaceful per-type refusal, and the
  single-player MONSTER global-cap boundary row
  `seventy_counted_monsters_cap_natural_monster_spawning` (70 counted NoAI
  zombies, cap `70 * 289 / 289 = 70`, 300-tick window). NOT re-pinned here.
  Its "Not covered" section explicitly leaves "creature caps filling, the
  69-of-70 partner row" uncovered — this slice fills the CAP-COVERAGE gap
  (CREATURE 10, AMBIENT 15) and the MULTI-PLAYER gap (scaled cap, local vs
  global differential); the positive partner rows remain RNG-excluded by the
  same ruling.
- **`vehicles_villagers` OWNS the two SmolMC-side natural-spawn positive
  controls** (`natural_spawner_respects_24_block_player_exclusion_zone`
  :610+ and the dark-night + glowstone + cap-70 control; both FAIL on SmolMC
  — pre-existing red evidence cited from local run log (`recovered-entities-run1.log`)
  lines 734-736, not re-run here). The 24-block / `MIN_SPAWN_DISTANCE = 24`
  exclusion (`NaturalSpawner.java:252-254`, d² > 576) is owned there and only
  CITED by this slice's fixture geometry (the dark pockets are placed > 24
  blocks out precisely so the distance gate never interferes).
- **`edge_spawn_despawn` OWNS despawn distances** (`Mob.checkDespawn`
  :754-781). The `removeWhenFarAway` leg of
  `NaturalSpawner.isValidPositionForMob` (`NaturalSpawner.java:290-292`) is
  cited, not tested; this slice's liveness legs instead prove the counted
  summons are NOT despawned (they stay within 32 blocks:
  `Animal.java:132-134` `removeWhenFarAway = false` for the plains animals,
  and `Mob.checkDespawn`'s random leg needs `noActionTime > 600 ∧ d² > 1024 ∧
  removeWhenFarAway` — the NoAI summons near the player never satisfy it).
- **`edge_spawn_spawner` / `edge_patrol_*` OWN the custom-spawner pipelines**
  (BaseSpawner blocks, PatrolSpawner). `ServerChunkCache.tickChunks` also
  drives `tickCustomSpawners` (:418-420) — out of scope here; the custom
  spawner paths are cited as siblings, never asserted.
- **`world::gamerules_catalog` OWNS the `spawn_mobs`/`spawn_monsters` rule
  round-trips** (`gamerules.rs:120-121`); this slice relies on the defaults
  (both true) and never toggles them.
- **`edge_spawn_support` OWNS the `dual!` macro, `setup`/`Env`/`OP`,
  `summon_batch`, `adds`/`removals`, `is_monster_type`** — re-used verbatim
  (`use super::edge_spawn_support::*`), not duplicated. The MONSTER predicate
  here re-uses `edge_spawn_support`'s curated table (`is_hostile_kind` wraps
  `is_monster_type`) — one source, not two.
- This slice OWNS: the CREATURE (10) and AMBIENT (15) global-cap rows, the
  two-player local/global cap differential (T1/T2), the animal-spawn
  negative geometry (ANIMALS_SPAWNABLE_ON tag + `getRawBrightness > 8`
  light gate), and the full natural-spawn SOURCE MATRIX below (including the
  water-creature column rules, delivered as a matrix because they are
  stock-unwitnessable on the flat profile — see "Not covered" 1).

## The mechanism (source inventory)

Full citation map (all paths under `unz/net/minecraft/`):

1. **Tick entry** — `server/level/ServerLevel.java:334-390` `tick`:
   `tickTime` (:464-473, `gameTime + 1` via `LevelAccessor.getGameTime`
   `world/level/LevelAccessor.java:43-45`, monotonic per `levelData`) runs
   BEFORE `getChunkSource().tick`. `server/level/ServerChunkCache.java:323-343`
   `tick`: `runDistanceManagerUpdates()` always; `tickChunks()` only when the
   caller passes `tickChunks = true` (the freeze/step gate, see "Frozen-driver
   mechanics" below); `:344-357` `tickChunks()`: the inner spawn cycle runs
   only under `level.tickRateManager().runsNormally()`, while
   `broadcastChangedChunks` runs ungated.
2. **The attempt tick phase** — `ServerChunkCache.java:388`:
   `boolean spawnPersistent = this.level.getGameTime() % 400L == 0L;` then
   `:390` `NaturalSpawner.getFilteredSpawningCategories(state, spawnEnemies,
   spawnPersistent)`. `world/level/NaturalSpawner.java:113-127`: a category is
   attempted only if `(spawnEnemies || isFriendly) ∧
   (spawnPersistent || !isPersistent) ∧ canSpawnForCategoryGlobal`.
   `world/entity/MobCategory.java:8`: MONSTER(70, friendly false, persistent
   false), CREATURE(10, friendly true, persistent TRUE), AMBIENT(15, friendly
   true, persistent false), AXOLOTLS(5), UNDERGROUND_WATER_CREATURE(5),
   WATER_CREATURE(5), WATER_AMBIENT(20), MISC(-1, persistent true). MISC is
   excluded from `SPAWNING_CATEGORIES` (`NaturalSpawner.java:65-69`), so the
   `% 400` phase gates exactly CREATURE (and the excluded MISC). `MISC`'s
   -1 max would also fail any positive cap (`-1 * n / 289 <= 0 < 0` false →
   filtered); cited, not tested (no MISC type is spawnable on plains anyway).
   `/time set` does NOT move `gameTime` (`server/commands/TimeCommand.java:163-175`
   `setTotalTicks` is clock-only), so the attempt-tick phase inside a window
   is unobservable from commands — windows are sized with a floor bound:
   2400 ticks ≥ 5 CREATURE attempt ticks (C1), 4800 ≥ 11 (animals); AMBIENT
   and MONSTER are attempted every tick.
3. **State + global cap** — `NaturalSpawner.createState` (:73-111): counts
   every loaded, non-persistence-required `Mob` (`isPersistenceRequired ||
   requiresCustomPersistence` skipped, :101-103); `/summon ... {NoAI:1b}`
   never sets PersistenceRequired, so counted summons fill the cap
   deterministically. `SpawnState.canSpawnForCategoryGlobal` (:503-507):
   `maxMobCount = category.getMaxInstancesPerChunk() * spawnableChunkCount /
   MAGIC_NUMBER` with `MAGIC_NUMBER = 17² = 289` (:64); the category is
   attempted only while `count < maxMobCount` (strict `<`, integer division).
   `spawnableChunkCount` = `DistanceManager.getNaturalSpawnChunkCount()`
   (`server/level/DistanceManager.java:45` `FixedPlayerDistanceChunkTracker(8)`
   → :188-191 count; `ChunkTracker.java:18-35` Chebyshev 8-neighbour
   propagation; `setLevel` drops levels > 8, `DistanceManager.java:246-256`)
   = 17×17 = 289 chunks per player, disjoint while players are ≥ 272 blocks
   apart in the relevant axes.
4. **Per-chunk attempt** — `NaturalSpawner.spawnForChunk` (:129-148): for
   each collected spawning chunk, `spawnCategoryForPosition` (:150-164) runs
   the per-chunk local cap check `canSpawnForCategoryLocal` (`SpawnState`
   :509-511 → `world/level/LocalMobCapCalculator.java:44-60` `canSpawn`:
   some player within Euclidean < 128 blocks (`server/level/ChunkMap.java:1106-1114`
   `playerIsCloseEnoughForSpawning`, spectators excluded; :1085-1104
   `getPlayersCloseForSpawning`) must have fewer than
   `getMaxInstancesPerChunk()` of the category — `MobCounts.canSpawn` :74-76;
   mobs attributed per player by `createState`/`afterSpawn` :101-103, :470-493
   → `LocalMobCapCalculator.addMob` :31-42). The attempt loop (:166-250):
   up to 3 groups per chunk, `max = ceil(random.nextFloat() * 4)` per group
   (:172-175), position drift ±5 blocks (:177-181), `count.sample` re-drawn
   after the first pick (:183-186), cluster size `min(count,
   maxSpawnClusterSize)`, and the GROUP loop does NOT re-check the local cap
   mid-group — a group can overshoot the remaining headroom by up to the
   group size (probe B, "Traps" 1).
5. **Position gates** — `isRightDistanceToPlayerAndSpawnPoint` (:252-266):
   reject when d² > 576 from every player (24-block sphere) or > 24 from the
   world spawn; `getRandomPosWithin` (:318-326): x/z ∈ ±(spawnRadius),
   y ∈ [minY, WORLD_SURFACE heightmap + 1]; `isValidEmptySpawnBlock` (:328-330)
   and `isValidSpawnPostitionForType` (:268-272) →
   `world/entity/SpawnPlacements.java:80-88` `checkSpawnRules` (peaceful
   first, then the registered predicate) and `isSpawnPositionOk`
   (`world/entity/SpawnPlacementTypes.java:13-54` ON_GROUND: below
   `isValidSpawn`, pos and above air; default `isValidSpawn` =
   `world/level/block/state/BlockBehaviour.java:459-461`
   `isFaceSturdy(UP) ∧ lightEmission < 14`); `isValidPositionForMob`
   (:286-292) adds the `removeWhenFarAway` despawn-distance leg; the final
   `addFreshEntityWithPassengers` (:225) and `afterSpawn` (:470-493).
6. **Animal geometry (this slice's TESTED surface)** —
   `world/entity/animal/Animal.java:116-124` `checkAnimalSpawnRules`:
   `level.getBlockState(pos.below()).is(BlockTags.ANIMALS_SPAWNABLE_ON)` —
   the tag holds `minecraft:grass_block` ONLY
   (`unz/data/minecraft/tags/block/animals_spawnable_on.json`) — AND
   `EntitySpawnReason.ignoresLightRequirements(reason) ||
   isBrightEnoughToSpawn(level, pos)` where `isBrightEnoughToSpawn` is
   `level.getRawBrightness(pos, 0) > 8` (STRICTLY greater). NATURAL does not
   ignore light (`world/entity/EntitySpawnReason.java:13-15` — only
   TRIAL_SPAWNER does). `getRawBrightness(pos, 0)` = `max(blockLight,
   skyLight − 0)` (`world/level/lighting/LevelLightEngine.java:150-155`) —
   the sky LAYER value, kept at 15 on the open flat surface day AND night
   (the day/night darkening enters only through the `skyDarken` READ
   parameter used by the MONSTER checks, `Monster.java:87-102`; animals pass
   0). Registered via `SpawnPlacements.java:108-160` (plains animals
   ON_GROUND) and `Mob.checkMobSpawnRules` (`world/entity/Mob.java:883-887`).
7. **Bat geometry (AMBIENT row)** — `world/entity/ambient/Bat.java:222-224`
   `checkBatSpawnRules`: `pos.getY() < WORLD_SURFACE heightmap`,
   `random.nextBoolean()` rejection, `getMaxLocalRawBrightness(pos) >
   random.nextInt(4)` rejection (brightness 0 passes always), block below in
   `BATS_SPAWNABLE_ON` = `#minecraft:base_stone_overworld` =
   {stone, granite, diorite, andesite, tuff, deepslate}
   (`unz/data/minecraft/tags/block/bats_spawnable_on.json`,
   `base_stone_overworld.json`); registered ON_GROUND
   (`SpawnPlacements.java:101`).
8. **Monster light (cited; owned by `edge_spawn_natural`)** —
   `Monster.isDarkEnoughToSpawn` samples the overworld attribute
   `monster_spawn_light_level` uniform [0, 7] with
   `monster_spawn_block_light_limit` 0 (`unz/data/minecraft/dimension_type/overworld.json`,
   verified by parsing the JSON) against the `skyDarken`-dimmed raw
   brightness; the flat surface at noon reads 15 → never dark enough.
9. **Biome spawn data** — `unz/data/minecraft/worldgen/biome/plains.json`
   attribute `minecraft:gameplay/natural_mob_spawns`: creature sheep(4, w12)/
   pig(4, w10)/chicken(4, w10)/cow(4, w8)/horse U[2,6] w5/donkey U[1,3] w1;
   ambient bat(8, w10); monsters spider/zombie/zombie_villager/zombie_horse/
   skeleton/creeper/slime/enderman/witch; underground_water_creature
   glow_squid U[4,6] w10 (the ONLY water-creature entry — see "Not covered" 1).
   `world/entity/MobSpawnSettings.java` consumes `spawnsByCategory` +
   `mobSpawnCosts`; plains' empty `spawn_costs` map makes the energy-budget
   path trivial (every entry passes the cost check).
10. **Chunk-generation spawns (cited, not tested)** —
    `NaturalSpawner.spawnMobsForChunkGeneration` (:332-407): CREATURE category
    only, probability 0.1 per chunk generation, y from the heightmap — the
    only natural-spawn path that ignores the `% 400` phase; it is why the
    two-player setup's teleport can create creatures near B (documented in
    `two_player_setup`'s doc, cannot interact with the MONSTER assertions).
11. **Frozen-driver mechanics (source-traced, probe-verified)** — `tick step
    N` sets `frozenTicksToRun = N`
    (`server/ServerTickRateManager.java:38-47` `stepGameIfPaused`,
    frozen-only); `world/TickRateManager.java:64-70` `tick()` then sets
    `runGameElements = !isFrozen || frozenTicksToRun > 0`, so a stepped tick
    is a FULL world tick and `ServerChunkCache.tickChunks()` (:344-357) runs
    the spawn cycle (its `runsNormally()` gate is true exactly on stepped
    ticks). Between steps (frozen) no natural spawning runs;
    `isEntityFrozen` (`TickRateManager.java:72-74`) exempts players but is
    irrelevant to the cycle. Probe A verified empirically ("Frozen-driver
    probe" below).

## SmolMC surface investigation (the classification evidence)

**Finding: SmolMC has NO natural-spawn pipeline.** Mobs exist only via
`/summon`:

- `crates/sessions/src/replication/mobs.rs:22` `MAX_MOBS = 64` (per world
  instance); `:43-58` the six-kind `MobKind` (cow/pig/sheep/zombie/skeleton/
  creeper); `:426-428` `sim_spawn_mob` returns `None` past the cap.
- `crates/sessions/src/commands/handlers.rs:854-878`: the six non-mob
  summonables; mob NBT is never applied (so `{NoAI:1b}` is a no-op on SmolMC —
  irrelevant here because the mask fires before any summon).
- `crates/sessions/src/gamerules.rs:120-121`: `spawn_mobs`/`spawn_monsters`
  are stored values nothing consumes (grep: no `NaturalSpawner`/`tickChunks`/
  `LocalMobCapCalculator` equivalent in `replication/`, `commands/`,
  `world_save/`, `crates/world/`).
- `crates/world/src/generator.rs`: worldgen spawns no creatures.

Consequence: the whole family is a STRUCTURE-SURFACE mask, not a reachable-
path parity failure. Every scenario is stock-first (`dual!`): the SmolMC twin
panics at `require_natural_spawn_surface` with the uniform mask
**ENT-edge_natspawn-01** (the designed red carries the mask; the stock
witness carries the contract). The pre-existing red evidence for exactly this
surface is the two SmolMC-only positive-control tests in `vehicles_villagers`
(they FAIL on SmolMC — local run log (`recovered-entities-run1.log:734-736`));
cited, not re-run.

**Second structural reason (mutation control m07).** SmolMC never applies mob
NBT, so the counted summons' `{NoAI:1b}` is ignored and the mobs wander
(`replication/mobs.rs` `step_mob_motion`); `sync_mob_viewers`
(`replication/mobs.rs:497-540`) re-sends the AddEntity (`spawn_packets`) to any
viewer that newly tracks a mob, so a summoned mob oscillating across the
tracking range emits fresh AddEntity rows mid-window. Neutralizing the mask
(m07) shows the C1 twin then fails its zero-window assertion on exactly such
re-broadcasts of the SUMMONED cow ids — not on natural spawns (SmolMC has no
NaturalSpawner). So even a hypothetical SmolMC spawn pipeline could not be
witnessed with a clean zero-window here; the scenarios are stock-only for this
reason too. See "Negative / mutation validation evidence" (m07).

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| CREATURE global cap | `MobCategory.java:8` (max 10); `NaturalSpawner.java:503-507` (`10*289/289 = 10`, strict `<`); `:113-127` filter; `createState` :73-111 counting | `creature_cap_ten_blocks_natural_animal_spawning` (+ `stock::` witness) | 10 counted NoAI cows at noon, 2400-tick window (≥ 5 attempt ticks); zero CREATURE AddEntity; liveness leg (no RemoveEntities). R1: over-determined — the local cap blocks independently (player count 10 ≥ 10) and player-less corners return false, so the GLOBAL filter is NOT isolated by this row; the shared formula's removal is caught by the T2 row; see caps.rs DETECTS |
| AMBIENT global cap + bat placement | `MobCategory.java:8` (max 15, every-tick); `Bat.java:222-224`; `bats_spawnable_on.json`; `SpawnPlacements.java:101` | `ambient_cap_fifteen_blocks_natural_bat_spawning` (+ witness) | 15 counted NoAI bats + one carved dark STONE pocket (the only bat-legal flat-world position), 800-tick window; structural preconditions (surface grass, pocket floor stone). R1: over-determined — the 15 counted bats are attributed to the sole player near the pocket (< 128), so the local cap blocks P1 even with the global filter forced true; the shared formula's removal is caught by the T2 row; see caps.rs DETECTS |
| Local cap, two players | `LocalMobCapCalculator.java:44-60/:74-76`; `ChunkMap.java:1085-1114` (Euclidean < 128, spectators out); `SpawnState` :509-511 | `local_cap_gates_the_counted_players_disk_under_two_far_apart_players` (+ witness) | players at (−160, 64, 0.5)/(160, 64, 0.5) → disjoint 289-chunk disks, gap ≥ 32; 70 NoAI zombies near A; global 70 < 140 active; A's disk locally gated → A sees no monster in 300 night ticks |
| Global cap scales with players | `NaturalSpawner.java:503-507` with `spawnableChunkCount = 578` → `70*578/289 = 140`; filter precedes all per-chunk work | `global_cap_scales_to_one_hundred_forty_under_two_far_apart_players` (+ witness) | 140 NoAI zombies near A → category dropped globally; NEITHER client (B's local count is 0) sees a monster in 300 night ticks. R2: the SCALING FACTOR is witnessed only on the EXCLUSION side — a no-scaling mutant (`maxMobCount = getMaxInstancesPerChunk()`, ignoring spawnableChunkCount) SURVIVES (140 ≥ 70 filters identically to 140 ≥ 140), as do T1 (no-scaling cap 70 → 70 ≥ 70 filters → A silent → passes), C1/C2/animals; the self-check pins the arithmetic (70*578/289 == 140) but vanilla's USE of the factor is witnessed only via the exclusion side (count ≥ cap holds under both scalings); the sole discriminator (139 counted → B's disk may spawn) is RNG and excluded. Tracked limitation, not a defect |
| Animal tag + light geometry | `Animal.java:116-124` (ANIMALS_SPAWNABLE_ON = grass only ∧ `getRawBrightness(pos, 0) > 8`); `EntitySpawnReason.java:13-15`; `LevelLightEngine.java:150-155`; `BlockBehaviour.java:459-461` | `animals_spawn_neither_on_stone_nor_in_the_dark_pockets` (+ witness) | whole spawn disk paved stone at y 63 (3 `/fill` boxes ≤ 32768 blocks) + 6 dark grass pocket floors placed in the void under the bedrock (floor y 20; candidate cells y 21-22 already air — Traps 8); 4800-tick window (≥ 11 attempt ticks); 3 surface + 6 pocket-floor structural samples |
| Support self-check | arithmetic of the above (`289`, `140`, pocket geometry, tag lists) | `edge_natspawn_support_self_check` | runs on BOTH backends (pure arithmetic + table resolution); passes |

All expectations trace to `unz/` paths + lines above; fixtures only establish
preconditions (the structural samples), never the asserted outcome. Every
window is a bounded `tick_bulk` with fresh `events_since` observations; the
action proof is the AddEntity/RemoveEntities packet stream itself.

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| (none yet) | | | | | |

Stock witness results: see "Stock witness results" below (filled at report
time). The SmolMC twins are all designed-red (mask ENT-edge_natspawn-01).

## Traps found while tracing

1. **Group overshoot past the local cap.** The attempt loop's group body
   (`NaturalSpawner.java:188-240`) does NOT re-check `canSpawnForCategoryLocal`
   mid-group, and the global cap is only re-evaluated at the per-tick category
   filter. Probe B (v2, 400-tick segments): seg0 0 adds, seg1 8 adds, seg2 4
   adds → 12 live creatures with a cap of 10. This is vanilla behaviour, not
   a cap failure: with 10 COUNTED summons the count is ≥ cap at EVERY tick
   start, so the category is always filtered before any group runs — C1/C2
   stay deterministic. (Any test asserting "live creatures never exceed the
   cap" would be WRONG against vanilla; none is written.)
2. **`seaLevel = -63` on the flat profile.** `FlatLevelSource.getSeaLevel()`
   returns -63 (`world/level/levelgen/FlatLevelSource.java:139-142`), which
   moves every sea-level-relative water rule far below the world (see "Not
   covered" 1 for the full matrix).
3. **Night does NOT darken the animal light gate.** `getRawBrightness(pos,
   0)` reads the sky LAYER (15 on the open flat surface day and night;
   `LevelLightEngine.java:150-155`); the night darkening enters only via the
   `skyDarken` READ parameter used by the MONSTER checks (`Monster.java:87-102`).
   A "night darkens animals" hypothesis is FALSE — the light-gate test uses
   carved dark pockets (raw 0), not night.
4. **The `% 400` attempt phase is unobservable.** `/time set` is clock-only
   (`TimeCommand.java:163-175`); `gameTime` is monotonic per world
   (`LevelAccessor.java:43-45`). Windows are sized with floor bounds (2400 ≥ 5
   attempt ticks, 4800 ≥ 11) instead of phase alignment.
5. **Frozen-time block changes become client-visible only via the next
   stepped tick** (probes C5/C6/D, `natspawn_probe9/11.log`). A `/fill` issued
   while frozen applies SERVER-side immediately (`execute if block` confirmed
   stone between steps) but the client's decoded state stays stale until a
   stepped tick runs the `SECTION_BLOCKS_UPDATE` broadcast (id 86 observed
   across `tick step`, riding with `ClientboundTickingStepPacket` id 131).
   Fills issued AFTER the last step stay invisible until the next step. Any
   scenario asserting CLIENT block state must step (≥ 1 tick) after its fills
   and before reading `st().block` (the `pumpkin_carve` fixture pattern);
   spawn gating itself is unaffected (server-side truth is immediate).
6. **Setup op-gate flake (shared harness, transient).** `setup`'s operator
   gate (`edge_spawn_support.rs:174`, EntityEvent 28 + Commands packet within
   40 quiet periods) failed intermittently on this slice's probes: 6 failures
   across 13 probe/witness runs (probe3 noted once, probes 7/8/10, and
   `probe_frozen_spawn_cycle_and_creature_cap` in BOTH stock1 and stock2),
   each cleared by a plain re-run with a fresh world (PortLease guarantees a
   fresh work dir per launch — `harness/stock.rs:148-166`). Not reproducible
   on demand; documented, not owned (shared setup path). Retry discipline
   followed; no test weakened. The stock2 failure cleared on the retry
   `natspawn_probe12.log` (rc=0), confirming transience.
7. **`/time set` does not reset the attempt phase** — same as 4; kept
   separate because it is the command-level trap that makes 4 bite.
8. **The smolmc-flat profile has a 124-block AIR VOID under the bedrock
   floor** (`natspawn_stock1.log` failure root cause). The profile is air
   y -64..59 / bedrock y 60 / dirt y 61-62 / grass y 63
   (`scripts/vanilla_likeness/reference_server.py` `SMOLMC_FLAT`: layers
   air x124, bedrock x1, dirt x2, grass x1, bottom-up from min_y -64). A
   `/fill ... minecraft:air` inside the void is a NO-OP and answers
   "No blocks were filled" (`commands.fill.fail.unchanged`), so the first
   carve revision's air fill (y 21-22) never returned the "Successfully
   filled" needle and timed out. Fix: place ONLY the floor layer (y 20, air
   -> solid, 400 blocks, "Successfully filled"); the candidate cells y 21-22
   are already air. The void is still the correct light-gate target: it is
   sealed from sky light by the four surface layers (raw brightness 0), and
   the placed floor is the only tag-legal surface inside it.

## Frozen-driver probe section (working artifacts, NOT staged)

`edge_natspawn_probe.rs` (copy-only, `#[ignore]`d, removed from the staged
module set) verified the frozen-driver premises empirically:

- **Probe A** (`natspawn_probe1.log`): PASSED — 65-67 monster AddEntity in 200
  frozen-stepped night ticks (`tick step 200`), spawn positions y = 64.0, all
  > 24 blocks from the player. The natural spawn cycle RUNS under freeze/step.
- **Probe B** (`natspawn_probe2.log`, v2 segments): the cap mechanism —
  seg0 0 adds / seg1 8 adds / seg2 4 adds, 12 live (Traps 1). Counted
  noisy mobs near the player (d < 32) never despawn
  (`Mob.checkDespawn` :754-781) → C1/C2 liveness legs deterministic.
  The stock2 retry `natspawn_probe12.log` (rc=0) reproduced the cycle:
  Probe A 58 monster AddEntity in 200 frozen-stepped night ticks; Probe B
  segments 6/0/4 creature adds → 10 live (exactly the CREATURE cap), with
  0 creature RemoveEntities in every segment (plains farm animals
  `removeWhenFarAway=false`, `Animal.java:132-134`) → the C1/C2 liveness
  legs are deterministic.
- **Probe C** (`natspawn_probe5/6/9.log`): fill propagation — server-side
  `execute if block` confirms the fill immediately (`FILL-SERVER-OK`), client
  stays at the pre-fill state across 20 quiet polls; the post-fill Chunk
  packets are view-edge streaming (chunk coords at the tracker border,
  |x| or |z| ∈ {1..8}), not block updates.
- **Probe C5/C6/D** (`natspawn_probe9/11.log`): the step-boundary rule
  (Traps 5) — both fills became visible at poll 0 after `tick step`; a fill
  issued after the step stayed invisible (C6); probe D isolated the carrying
  packet (SECTION_BLOCKS_UPDATE id 86 across the step).

## Open questions and uncertainties

- The exact overshoot magnitude bounds in Traps 1 (group size vs headroom)
  are derived from the loop structure, not measured beyond probe B's single
  observation; no test depends on the bound.
- Whether stock's `spawnableChunkCount` can exceed 578 transiently during the
  two-player setup (chunk streaming edges) — the scenarios tolerate it
  (T1/T2 assert only the zero side, which holds for any count ≥ the asserted
  cap only while the disks stay disjoint; the 320-block spacing keeps them
  disjoint with ≥ 32 blocks of slack).
- The op-gate flake (Traps 6) root cause in the shared setup path is unknown
  (not owned by this slice).
- R4 (INFO, AUTHORING-compliant): the all-negative-window structure is
  authoring-compliant — an in-scenario positive control would itself be an RNG
  presence assertion (excluded, "Not covered" 2); positive natural-spawn
  coverage is handled elsewhere in the suite (the `vehicles_villagers`
  positive-provenance control; the owned `edge_spawn_natural` rows bound the
  same pipeline), so this slice adds none.

## Not covered (investigated or known, no test)

1. **Water-creature column rules — stock-unwitnessable on the flat profile,
   delivered as this source matrix** (the task's skip-with-demonstration
   option). Byte-verified chain:
   - The flat reference world uses `FixedBiomeSource(Biomes.PLAINS)`
     (`world/level/levelgen/FlatLevelSource.java:38-45`,
     `FlatLevelGeneratorSettings.java:48` biome fallback PLAINS) and reports
     `getSeaLevel() = -63` (`FlatLevelSource.java:139-142`).
   - `plains.json`'s `minecraft:gameplay/natural_mob_spawns` has NO
     `water_creature`, `water_ambient` or `axolotls` entries (verified by
     walking the JSON: the only water-family entry is
     `underground_water_creature[0] = glow_squid, count U[4,6], weight 10`).
   - DECISIVE gate (source-verified): an absent category's biome spawn list
     is EMPTY regardless of geometry — `ChunkGenerator.getMobsAt` :536-537
     falls back to `MobSpawnSettings.getMobsToSpawn(category)` :67-69 =
     `spawnsByCategory.getOrDefault(category, EMPTY_MOB_LIST)` with
     `EMPTY_MOB_LIST = WeightedList.of()` :32. plains.json's
     `spawns_by_category` holds only {ambient, creature, monster,
     underground_water_creature}, so water_creature / water_ambient / axolotls
     resolve to the empty list -> `mobsAt(...).getRandom()` is empty -> NO
     water-column fill can ever construct a witness for those categories on
     this profile, independent of any y-band geometry.
   - Glow squid: `GlowSquid.checkGlowSquidSpawnRules`
     (`world/entity/animal/squid/GlowSquid.java:114-116`) requires
     `pos.getY() <= getSeaLevel() - 33` = -96 — below the world's min_y -64
     (`dimension_type/overworld.json`, verified) — so the only water-category
     entry can never place on this profile.
   - Surface bands: `AgeableWaterCreature.
     checkSurfaceAgeableWaterCreatureSpawnRules` (:69-74) and `WaterAnimal.
     checkSurfaceWaterAnimalSpawnRules` (`world/entity/animal/fish/WaterAnimal.java:76-81`)
     require y ∈ [seaLevel-13, seaLevel] = [-76, -63] with water below/above
     — bottom-layer-only (the flat world has no water at all) and still
     biome-gated out.
   - Net: on the flat reference profile NO water_creature / water_ambient /
     axolotl / UWC spawn position exists, so no deterministic stock witness
     of the column rules is constructible here; the rules are cited from
     source instead. A non-flat profile would be needed (out of scope: the
     slice runs on the shared `smolmc-flat` reference profile).
2. **Positive partner rows** (9 cows → animals MAY spawn; 14 bats; 69/139
   zombies → B's disk MAY spawn; animals on normal grass): random with no
   bound that holds for every seed — the same exclusion `edge_spawn_natural`
   documents ("coverage-ledger exclusion 1"). Never weakened into flaky
   presence assertions.
3. **The `> 8` light-gate strictness at exactly brightness 8**: not
   constructible on the flat world without breaking the deterministic-zero
   design (a brightness-8 position needs a light source whose own emission
   changes the neighbourhood); documented, not asserted.
4. **MISC category** (max -1, persistent, excluded from SPAWNING_CATEGORIES,
   `NaturalSpawner.java:65-69`): cited in the mechanism; no spawnable MISC
   type on plains, no test.
5. **`spawnMobsForChunkGeneration`** (:332-407, CREATURE-only, prob 0.1 per
   chunk generation): cited; its randomness and chunk-generation timing make
   it unwitnessable deterministically. It interacts with the two-player setup
   only as documented in `two_player_setup`.
6. **TRIAL_SPAWNER light exemption** (`EntitySpawnReason.java:13-15`): cited;
   no trial spawner exists on the flat profile.
7. **Cramming damage** (1/4 per mob per tick, `Mob` push): owned-elsewhere
   territory (`edge_spawn`'s "Not covered" lists it); the 140-zombie row here
   keeps them NoAI and spread, no cramming assertion.
8. **Custom spawners** (BaseSpawner, PatrolSpawner, `tickCustomSpawners`
   :418-420): owned by `edge_spawn_spawner`/`edge_patrol_*`; cited only.
9. **`spawn costs` / energy budget** (`MobSpawnSettings.mobSpawnCosts`):
   plains' empty cost map makes the path trivial (every entry passes); no
   interesting boundary exists on this profile.
10. **The exact despawn moment after tick 601**: owned by `edge_spawn_despawn`.

## Negative / mutation validation evidence

Mutation round on the throwaway copy `ent-natspawn-mut` (never the working
copy, never main), driver local log/artifact (`natspawn_mut.sh`) +
`natspawn_mut_table.py`, loop `natspawn_mut_all.sh`, progress
`natspawn_mut_progress.log`, verdicts `natspawn_mut_table.txt`, per-mutant
logs `natspawn_mut_m0*.log`. Methodology (G5 precedent, kill-grep flaw
FIXED): mutate one expectation/assertion per family in the throwaway copy,
run the targeted STOCK witness single-threaded (`--ignored --test-threads=1`),
require rc != 0 + `panicked at` + the mutant-specific message needle +
exactly `1 failed` (NO-TEST-MATCH guard: `0 failed; 0 passed` = INVALID);
the needle is never echoed into the log header (the command line carries only
the full-path filter), so the kill-grep is a real discriminator; every mutant
is restored (cmp + touch) after its run.

| ID | Mutant (throwaway copy) | Witness run | Verdict | Panic site |
| --- | --- | --- | --- | --- |
| m01 | C1 liveness inverted (`removed.is_empty()` -> `!`) | stock C1, 2400t | **KILLED** (rc=101, 1 failed) | `edge_natspawn_caps.rs:116` |
| m02 | C2 pocket-floor expectation stone->dirt | stock C2 | **KILLED** (rc=101, 1 failed) | `edge_natspawn_caps.rs:169` |
| m03 | T1 window inverted (`found.is_empty()` -> `!`) | stock T1, 300t | **KILLED** (rc=101, 1 failed) | `edge_natspawn_caps.rs:253` |
| m04 | T2 B-assertion inverted (`found_b.is_empty()` -> `!`) | stock T2, 300t | **KILLED** (rc=101, 1 failed) | `edge_natspawn_caps.rs:315` |
| m05 | animals surface expectation stone->grass_block | stock animals | **KILLED** (rc=101, 1 failed) | `edge_natspawn_animals.rs:121` |
| m06 | animals window inverted (`found.is_empty()` -> `!`) | stock animals, 4800t | **KILLED** (rc=101, 1 failed) | `edge_natspawn_animals.rs:137` |
| m07 | mask no-op (`if !b.is_stock()` -> `if false`) | SmolMC C1 twin (no `--ignored`) | **PAST-MASK-SCENARIO-FAIL** (see below) | `edge_natspawn_caps.rs:110` |

m01-m06: each assertion family has a mutant that is KILLED by its own witness
with a mutant-specific panic at the mutated assertion's line — the tests are
not vacuous. m02/m05 fail at their PRECONDITION leg before any window (10s /
13s runs); m01/m03/m04/m06 run the full window then panic on the inverted
assertion (131s / 30s / 31s / 254s).

**m07 (mask no-op) — the informative control.** Neutralizing
`require_natural_spawn_surface` removes the SETUP MASK panic (grep for
`SETUP MASK (ENT-edge_natspawn-01)` in `natspawn_mut_m07.log` = 0 hits), which
PROVES the mask is what produces the uniform SmolMC red. The C1 twin does NOT
flip to green, though: it fails at the window assertion
(`edge_natspawn_caps.rs:110`) with two creature AddEntity rows whose ids
(`cow #1800000004`, `cow #1800000006`) are the SUMMONED cows
(`NEXT_MOB` base 1_800_000_000, `replication/mobs.rs:23`), re-broadcast mid-
window. Mechanism: SmolMC never applies mob NBT, so `{NoAI:1b}` is ignored and
the cows wander (`step_mob_motion`); `sync_mob_viewers`
(`replication/mobs.rs:497-540`) re-sends `spawn_packets` (the AddEntity) to any
viewer that newly tracks the mob, so a wandering summoned cow oscillating
across the tracking range emits fresh AddEntity rows. This is a SECOND
structural reason the natural-spawn scenarios are stock-only: beyond "no
NaturalSpawner pipeline", SmolMC's mob replication re-broadcasts AddEntity for
moving mobs, so even a hypothetical SmolMC spawn pipeline could not be
witnessed with a clean zero-window. The stock witnesses are unaffected (their
counted mobs are NoAI and stay put; vanilla tracking does not re-broadcast).

## Stock witness results

Single-threaded runs (long exact-tick witnesses), fresh world per launch,
`VL_REFERENCE_ROOT` set; logs local log/artifact (`natspawn_stock1.log`) and
`natspawn_stock2.log`.

- **stock1 (pre-fix)**: 5 passed / 3 failed. The three cap twins
  (`creature_cap_ten`, `local_cap_...`, `global_cap_...`) PASSED; the two
  probe passes (`probe_fill_propagation`, `probe_step_carries_fill`) passed;
  `animals_...` and `ambient_cap_fifteen` FAILED on the fixture bug (the
  no-op air fill in the void — Traps 8; `ENV: ... no console line for fill
  36 21 -9 55 22 10 minecraft:air within 20s`, server had answered "No
  blocks were filled"); `probe_frozen_...` FAILED on the setup op-gate flake
  (Traps 6). NOT contract failures.
- **stock2 (post-fix, rev-3 code)**: **7 passed / 1 failed** — ALL FIVE stock
  twins PASSED (`animals_spawn_neither_on_stone_nor_in_the_dark_pockets`,
  `ambient_cap_fifteen_...`, `creature_cap_ten_...`,
  `global_cap_scales_to_one_hundred_forty_...`,
  `local_cap_gates_the_counted_players_disk_...`), plus
  `probe_fill_propagation` and `probe_step_carries_fill`. The single failure
  was `probe_frozen_...` on the op-gate flake AGAIN (Traps 6); the retry
  `natspawn_probe12.log` PASSED (rc=0): Probe A 58 monster AddEntity in 200
  frozen-stepped night ticks; Probe B segments 6/0/4 creature adds → 10 live
  (exactly the CREATURE cap), 0 creature RemoveEntities in any segment
  (plains farm animals `removeWhenFarAway=false`, `Animal.java:132-134`).
- Net contract state: **5/5 stock twins green on stock 26.3**; the only red
  in either run is the documented transient setup flake, cleared by retry.

## SmolMC shard results

`natspawn_smol2` (after the rev-2 step fixes; `--test-threads=4`):
**1 passed; 5 failed; 8 ignored** — the 5 failures are ALL the uniform
`SETUP MASK (ENT-edge_natspawn-01)` panic at
`edge_natspawn_support.rs:132` (verified 5× grep on
local log/artifact (`natspawn_smol2.log`)); the 8 ignored = 5 stock twins +
3 probes. The 1 pass = `edge_natspawn_support_self_check` (pure arithmetic,
runs on both backends). Exactly the designed reds; no unexpected failure, no
compile error. Earlier shard run `natspawn_smol1` (pre-probe-`#[ignore]`)
showed the same 5 mask reds plus 3 probe failures at `stock.rs:397` (the
probes need stock; fixed by `#[ignore]`, then re-run clean).

## Slice revisions (found during authoring)

- rev-1: initial staging of the three slice files + registration patch
  (manifest `edge_natspawn_staging.sha`).
- rev-2: fill-propagation trap fixed — `fill_stock` doc (Traps 5)
  + `b.tick(2)` before the client block reads in `ambient_cap_fifteen` and
  `animal_geometry`; probes `#[ignore]`d; re-staged with fresh hashes.
- rev-3: the void carve fix — `carve_dark_pocket` places ONLY the
  y-20 floor layer (the smolmc-flat profile is air under the bedrock, so the
  earlier y21-22 air fill was a no-op that answered "No blocks were filled"
  and timed out — Traps 8); all pocket descriptions corrected to void
  semantics; area doc completed (stock1/stock2 + probe12 results). Stock
  witnesses re-run: 5/5 twins green (`natspawn_stock2.log`).
- rev-4 (current): the gate-1 fix round — R1/R2/R3 closure, COMMENTS/DOCS
  ONLY (independently class-proven twice: author's equivalence proof + the
  coordinator's own pre/post diff against the preserved mut-copy bytes —
  56 changed lines, every one a comment; caps 33613032/331 -> 943617da/363,
  animals 546dd2bb/148 -> abe650a2/148, support UNCHANGED 9c457b09/365,
  doc -> d4abde7d/559 before this entry + the N1-N3 bookkeeping): C1/C2
  DETECTS/WHY now disclose the local-cap over-determination (the GLOBAL
  filter is NOT isolated by C1/C2 — the local cap blocks independently and
  player-less corners return false; the shared formula's removal IS caught
  by T2's B-leg; a too-LOW cap is indistinguishable: 10>=9 and 10>=10 both
  filter to zero); C2 DETECTS amended for consistency (the author found the
  same overclaim class there — validator-ruled CORRECT); T2 LIMITS + the
  coverage table acknowledge the SCALING FACTOR is witnessed exclusion-side-
  only (no-scaling mutant survives ALL SIX witnesses incl. T1 — tracked
  limitation, not a defect); 4 citations corrected (EntitySpawnReason
  :13-15, server/level/DistanceManager, ambient/Bat, nextFloat
  NaturalSpawner:183); the decisive water-creature gate recorded
  (plains.json biome-empty => no water-column witness constructible —
  getMobsAt:537 -> getMobsToSpawn:67-69 -> EMPTY_MOB_LIST:32). The R1
  vanilla-side mutant run is documented-impossible (stock witnesses run
  against the real unmodifiable reference server; no slice-side surface
  mirrors the filter). Validator re-audit (same session): R1/R2/R3 CLOSED,
  no new blocking items, gate-1 ACCEPT_WITH_RESIDUALS upgraded to CLEARED
  FOR INTEGRATION. Executable bytes identical to the gate-1-audited rev-3
  (stock 5/5 + mutations 6/6 + m07 control + smol3 carry over).
- Probe file (`edge_natspawn_probe.rs`) is a temporary working artifact:
  NOT staged, and the copy's `mod.rs` probe line is removed before final
  staging (the rev-1/2 registration patch carries exactly the 3 slice mods).

## Harness issues and requests

1. **Frozen-time block updates need a step to reach the client** (Traps 5):
   a `/fill` (console or player) while frozen applies server-side immediately
   but the client's decoded block state only updates on the next stepped
   tick (`SECTION_BLOCKS_UPDATE` rides the step). Scenarios asserting CLIENT
   block state must `tick` after fixtures. Suggested harness note (NOT a
   patch — the behaviour is vanilla-correct): document it beside
   `Stock::fill`/`setblock` so future fixture authors do not re-derive it.
2. **Setup op-gate flake** (Traps 6): intermittent ~20-40% failure of
   `edge_spawn_support`'s operator gate on this slice's probes; clears on
   re-run. Shared setup path — not owned here; flagged for the harness
   owners. No test was weakened around it (retry + fresh world).

## STATUS

**gate-1 validated — fix round closed, INTEGRATED in `4074e3e` (automated
review, 2026-12-13).** Four-gate record: gate-1 source ACCEPT_WITH_RESIDUALS
blocking EMPTY (validator independently reconstructed the whole contract from
`unz/` before weighing the claims; water-creature skip ruled
JUSTIFIED-UNTESTABLE with the decisive plains-biome-empty gate; m07 control +
flake governance HONEST; self-check LEGITIMATE; dedup RESPECTED) → fix round
(R1 C1/C2 over-determination disclosed in DETECTS/WHY + the vanilla-side
mutant run documented-impossible; R2 scaling-factor exclusion-side-only
noted as a tracked limitation; R3 four citations fixed each verified; C2
DETECTS consistency amendment validator-ruled CORRECT) → re-audit (same
session): R1/R2/R3 CLOSED, upgraded to CLEARED FOR INTEGRATION → gate-2
integrated-tree slice 1/5/5 rc=101 == smol3 EXACTLY + entities 146/603/467 ==
expected EXACTLY (no inherited flips, zero regressions); gate-3 stock 5/5
twins GREEN (stock2 7/1 — the red is the documented probe op-gate flake,
retry-cleared; probes not staged); gate-4 mutations 6/6 KILLED + m07 control
(the G5-R7 driver fix: kill-grep needle never echoed; all panic bodies
mutant-specific at the exact staged lines). Coordinator bookkeeping N1-N3
applied post-re-audit (rev-4 trail, T1 in both survivor enumerations, R1
cross-reference notes — comment-stripped equivalence vs the mut-copy rev-3
bytes PROVEN for the whole chain). Tracked optional items: N2/N3 completed;
the brightness-8 torch-ring scenario remains a marginal tracked idea
(validator: gate existence already witnessed at brightness 0). All 5 dual
scenarios + the self-check are stock-first; the SmolMC twins are designed-red
under mask ENT-edge_natspawn-01 (SmolMC has no natural-spawn pipeline —
investigation above, absence grep independently re-verified). This slice
touches no production, existing-test, harness or main-index surface.