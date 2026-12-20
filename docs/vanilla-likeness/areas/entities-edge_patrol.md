# Entities edge slice `edge_patrol` — PATROL + CAPTAIN FAMILY (PatrolSpawner cycle, captain roll/banner/drop, group behavior)

Module: `crates/sessions/src/vanilla_likeness/entities/` (files `edge_patrol_support.rs`,
`edge_patrol_captain.rs`, `edge_patrol_group.rs`)
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_patrol`
Status of every test: **gate-1 validated — ACCEPT_WITH_RESIDUALS blocking EMPTY, INTEGRATED in `d012ddc` (automated review, 2026-12-12)**; see STATUS below. UNMASK wave U12 (2026-12-20, pin `0e4e320`): all 8 rows re-verified setup-blocked at the pillager roster surface → mask STANDS with corrected pin wording (see "Unmask wave U12").

Coverage-ledger slot: Tier 2 #2 (G5 patrol family), M81-M82 — the family after G4
raid (`edge_raid` integrated `d9ef2b3` + `d14cc30`).

## Scope and dedup (verified by reading the covering files)

- **`edge_raid_waves::wave_leader_carries_the_ominous_banner` OWNS the raid-leader
  banner contract**: the `white_banner` item + the four-component patch
  (`Raid.getBannerComponentPatch` :689-700 via `Raid.setLeader` :775-779), the
  EVENT-spawn-exempt leader path, and the wire-verified patch VALUES
  (`entities-edge_raid.md` Open questions 1). NOT duplicated: this slice asserts
  component-id PRESENCE in the PATROL-captain contexts (HEAD equipment + the
  guaranteed drop) and cites edge_raid for the value-level contract. The spawn
  paths are disjoint (PatrolSpawner/`PatrollingMonster.finalizeSpawn` vs
  `Raid.spawnGroup`/`Raid.setLeader`).
- **`edge_raid_bottle` OWNS the ominous-bottle amplifier 0..=4 + default**
  (`edge_raid_bottle.rs` amp-matrix rows; CHECKED per the task instruction —
  `grep -rn 'amplifier\|ominous' .../edge_raid_*` confirms the bottle-consumable
  + raid-omen context). NOT re-pinned here; the patrol slice touches no bottle
  surface.
- **`world::gamerules_catalog` OWNS the `spawn_patrols` gamerule surface**
  (default + roundtrip tests exist there; `gamerules.rs:122`). NOT duplicated:
  this slice cites the rule as one gate of the spawner chain (matrix row).
- **`edge_spawn_despawn` OWNS despawn.** The patrol-specific despawn nuance
  (`PatrollingMonster.removeWhenFarAway` :89-91 — patrolling mobs never despawn
  within 16384 = 128², consumed by `Mob.checkDespawn` :754-780) is cited, not
  tested (same boundary ruling edge_raid made for `updateRaiders`).
- **XP slices own the death-XP surface** (`Mob.getBaseExperienceReward`
  :345-365 — the banner at chance 2.0 > 1.0 adds NOTHING; the crossbow adds
  1+nextInt(3)). Cited in the drop scenario's LIMITS, not asserted.
- This slice owns: the PatrolSpawner SOURCE MATRIX (cycle cadence, 1/5 roll,
  groupSize formula, gate chain, biome/EARLY_GAME gating — delivered as a
  derived matrix + cost exclusion, see "Not covered" 1-7), the captain family
  as TESTS (6% roll contract, banner HEAD + drop guarantee, NBT-no-finalize
  boundary, peaceful summon gate, witch canBeLeader exclusion), and the group
  family as TESTS (waypoint walk, companion-gated patrol end, leader routing
  broadcast + radius).
- Adjacent owned surfaces (gate-1 ruling R5, 2026-12-12):
  `edge_spawn_summon::summon_finalizes_only_without_nbt` (:259+)
  substantially overlaps C3's mechanism (pillager→crossbow, `{}`→no-equipment);
  C3's novelty is the patrol-flags framing + the banner-not-NBT-fakeable
  angle. `edge_spawn_summon::summon_in_peaceful_refuses_exactly_not_in_peaceful_types`
  (:195-243, 38-type matrix incl. pillager) covers C4's REFUSAL side; C4's
  RELEASE direction (normal→success) is new coverage. No contradiction, no
  weakening; both mutation-killed.

## The mechanism (source inventory)

The full citation map lives in the module doc of `edge_patrol_support.rs`
(every expectation traces to a `unz/net/minecraft/**` path + line + branch).
Summary:

1. **PatrolSpawner** (`world/level/levelgen/PatrolSpawner.java`, OVERWORLD-only
   — `MinecraftServer.java:448-450`): `tick(level, spawnEnemies)` gated by
   `spawnEnemies` (= `do_mob_spawning ∧ do_monsters` gamerules —
   `ServerChunkCache.java:68,420,587-589` ← `MinecraftServer.updateMobSpawningFlags`
   :1437-1445 ← `ServerLevel.isSpawningMonsters` :1924-1926) and
   `GameRules.SPAWN_PATROLS` (:26, `GameRules.java:74` default true); the
   `nextTick` countdown starts at 0 → the FIRST tick fires immediately and then
   resets `12000 + random.nextInt(1200)` (cycle 12000..13199, :19,29-31);
   `isBrightOutside()` (:32 — `Level.java:355-357`: `skyDarken < 4`); the 1/5
   roll `nextInt(5) == 0` (:33); ≥1 non-spectator player (:34-39);
   `!isCloseToVillage(playerPos, 2)` (:40 — POI sections,
   `ServerLevel.java:1608-1610`); spawn offset `(24+nextInt(24))*±1` per axis
   (:41-43); chunks at ±10 (:46); `CAN_PILLAGER_PATROL_SPAWN` (:47 — default
   true `EnvironmentAttributes.java:66`, mushroomFields FALSE
   `OverworldBiomes.java:240`, EARLY_GAME timeline FALSE for totalTicks
   [0,120000) `Timelines.java:114-116` + `BooleanModifier` constant-step lerp
   `LerpFunction.java:13,36-39`); `groupSize = ceil(effectiveDifficulty)+1`
   (:48 — `DifficultyInstance.java:24-59`, `Difficulty.java:13`; at world start:
   easy 0.75→group 2, normal 1.5→group 3, hard 2.25→group 4); member loop with
   leader-first + ±4 jitter (:50-62); `spawnPatrolMember` spawn rules
   (:76-100 — `isValidEmptySpawnBlock`, block light ≤ 8, valid spawn below,
   `EntitySpawnReason.PATROL` → `patrolling = true`; ONLY the leader gets
   `findPatrolTarget`).
2. **PatrollingMonster** (`world/entity/monster/PatrollingMonster.java`): the
   6% captain roll on non-{PATROL,EVENT,STRUCTURE} spawns (:68 — a plain
   `/summon` is COMMAND, so ACTIVE); leader HEAD = ominous banner
   (`Raid.getOminousBannerInstance` :704-705) + `setDropChance(HEAD, 2.0F)`
   (:72-75); `canBeLeader()` true (:62-64), Witch/Ravager FALSE
   (`Witch.java:255-257`, `Ravager.java:365-367`); NBT state `patrol_target`
   (`[I,x,y,z]` — `BlockPos.CODEC`, `BlockPos.java:32`), `PatrolLeader`,
   `Patrolling` (:47-60); `findPatrolTarget` ±500 (:119-122);
   `removeWhenFarAway` despawn resistance (:89-91 — cited, despawn boundary).
3. **LongDistancePatrolGoal** (:132-212 — the 26.3 name for the patrol move
   goal; priority 4, MOVE flag; speeds 0.7 / leader 0.595, :43; pillager base
   speed 0.35, `Pillager.java:86`): body runs only on `navigation.isDone()`
   (:166 — TRUE at spawn: no path yet, `PathNavigation.java:363-365`);
   companions = PatrollingMonsters within `bbox.inflate(16)` with
   `canJoinPatrol()` (:200-204); NO companions → `setPatrolling(false)` — the
   patrol ENDS (:169-170); leader within 10.0 of target → new random target
   (:171-172); else the waypoint branch (:173-185): waypoint = target bottom
   center + `(self−center).yRot(90.0F)×0.4` — **90 RADIANS, not degrees**
   (`Vec3.yRot` takes radians, `Vec3.java:248`; cos(90.0) = −0.4535961214255773,
   sin(90.0) = 0.8912073600614354), then the 10-block projection
   `moveTarget = normalize(waypoint − self)×10 + self` (:179), pathTarget =
   `BlockPos.containing(moveTarget)` heightmapped (:180-182 — flat world:
   grass y 63, `MOTION_BLOCKING_NO_LEAVES` value **64** — the heightmap stores
   `y + 1`, the first position above the highest matching block:
   `world/level/levelgen/Heightmap.java:84,117,126` `setHeight(x, z, y + 1)`;
   empirically confirmed by the group-5 broadcast `[I; 37, 64, -31]`),
   `moveTo(pathTarget,
   leader ? 0.595 : 0.7)` (reach 1); failure → `moveRandomly` + 200-tick
   cooldown (:134,184-185,206-211); success && leader → EVERY companion gets
   `setPatrolTarget(pathTarget)` (:186-194) — **in the SAME goal tick as the
   successful `moveTo`** — and `setPatrolTarget` sets
   `patrolling = true` (:93-96), WAKING targetless members (natural patrol
   members spawn WITHOUT targets — `PatrolSpawner.java:87-90`). `setPatrolling(false)`
   has exactly ONE call site (:170) — `Patrolling:0b` in a live tag proves the
   companion gate fired.
 3b. **Spawn-settling cooldown + stroll noise** (root causes 2-3 of the group
   runs): a freshly summoned mob's `onGround` is FALSE until the first
   physics tick, and `GroundPathNavigation.canUpdatePath()` =
   `mob.onGround() || isInLiquid() || isPassenger()` makes the FIRST goal
   tick's `moveTo` fail (`createPath` null, `PathNavigation.java:154-160`) →
   the 200-tick `NAVIGATION_FAILED_COOLDOWN` (:134,185) — observed exactly
   in `patrol_stock_group4.log` (the retry walked from t270 = t70 + 200).
   During that gap the targetless `RandomStrollGoal` wanders (canUse rolls
   1/60 on every OTHER tick — `Mob.serverAiStep` :791-807 parity — while
   `noActionTime < 100`, `RandomStrollGoal.java:43`; `Mob.checkDespawn`
   :775-776 resets `noActionTime` within 32 blocks of a player). A mob with
   a VALID target never strolls: the patrol goal (priority 4) preempts the
   stroll (priority 8) in the same tick (`GoalSelector` flag locking +
   `WrappedGoal.canBeReplacedBy` + `Goal.isInterruptable` default true).
   Fixes: the `OnGround:1b` summon tag (`Entity.load` applies it,
   `Entity.java:2344`; `snapTo` does not reset it — `SummonCommand.java:63`)
   for every patrolling mob; `NoAI:1b` for stationary controls; `/data get
   entity <uuid> <path>` state reads (support module doc section 9) for the
   broadcast/end mechanics.
4. **SummonCommand** (`server/commands/SummonCommand.java`): the NBT grammar
   branch passes `finalize = false` (:37-45) — the NBT is applied via
   `EntityType.loadEntityRecursive` (:49-83, `EntityType.java:340-397` — no
   `finalizeSpawn` inside) but NO equipment is granted; the plain branches run
   `finalizeSpawn` with `EntitySpawnReason.COMMAND` (:71-75 — the 6% roll is
   active; `Pillager.finalizeSpawn` :147-159 adds the crossbow). Peaceful
   refuses `!isAllowedInPeaceful()` types with
   `commands.summon.failed.peaceful` (:52-54; all five illagers
   `.notInPeaceful()` — `EntityTypes.java:218,291,303,339,343`).
5. **Banner drop chance 2.0**: `Mob.dropCustomDeathLoot` (:968-1000) drops iff
   `!empty && !PREVENT_EQUIPMENT_DROP && (killedByPlayer || preserve) &&
   nextFloat() < dropChance` (:993); chance 2.0 (`DropChances.isPreserved` =
   >1.0, `DropChances.java:56-58`) ⇒ preserved + always-true comparison ⇒
   GUARANTEED on any death; the banner has no durability (`Blocks.java:1080-1082`)
   ⇒ drops pristine; `spawnAtLocation` offset (0,0,0) (`Entity.java:2426-2438`)
   ⇒ exactly at the captain's position. Death removal: `tickDeath`
   (`LivingEntity.java:579-586`) — EntityEvent 60 + remove at `deathTime >= 20`;
   frozen-stock mobs tick only on stepped iterations ⇒ REMOVE at kill+20 exactly.
6. **mobGriefing**: NO interaction in the patrol family (no block touches in
   PatrolSpawner/PatrollingMonster/LongDistancePatrolGoal). Adjacent context
   (not patrol): the vindicator door-break goal IS griefing-gated
   (`BreakDoorGoal.java:36` requires `GameRules.MOB_GRIEFING`) — a combat-goal
   of the vindicator mob, outside this slice.

## SmolMC surface investigation (the classification evidence)

**RE-VERIFIED AT UNMASK WAVE U12 (pin `0e4e320`, 2026-12-20)** — the uniform
mask STANDS for all 8 rows; the investigation below was refreshed with pin
cites and the stale blanket claims corrected (details: the support module
header's "SmolMC surface reality" section + `unmask-u12-gates/REPORT.txt`):

- `/summon` roster: tnt/lightning_bolt/projectile+display surface
  (`commands/handlers.rs:1284` `summoned()`) + the **39-kind** MobKind
  (`replication/mobs.rs:44`; `from_name` :175-219). Rostered illagers:
  vindicator (:187), evoker (:188), witch (:192) — the original
  "no pillager/vindicator/evoker/witch/ravager" claim is stale for
  vindicator/evoker/witch; **PILLAGER and ravager remain absent** (grep
  "pillager" over mobs.rs/handlers.rs/lib.rs: zero hits). Every row of
  this family summons pillager (C5's in-scenario control batch included),
  so the summon misses the roster → `commands.summon.failed`
  (`handlers.rs:1505-1506`; the check PRECEDES the peaceful gate
  :1509-1510).
- The patrol NBT fields (`patrol_target`/`Patrolling`/`PatrolLeader`/
  `OnGround`) are parsed NOWHERE in production (grep over handlers.rs +
  replication*: zero hits) — summon NBT is parsed broadly now
  (handlers.rs:1512-1533 field list) but the patrol fields are dropped
  (U2 ruling: dropped-NBT premise = setup-blocked).
- No PatrolSpawner, no village/POI/structure/jigsaw generation anywhere
  (grep at pin: zero hits; `spawn_patrols` exists only as a stored gamerule
  value `gamerules.rs:122`, no consumer; other grep matches are false
  positives — timeline ids, the HeroOfTheVillage effect, scoreboard
  criteria, block-tag lists). No `/place` structure command.
- C2's kill driver is also absent: `/kill` (handlers.rs:661) kills players
  + `@e[type=<mob>]` selector mobs — no per-entity UUID kill (U1 `/damage @e`
  player-only + U2 R9a notfound precedent class).

Classification per the task rules: the family is a **roster/NBT/command/
structure-surface limit → uniform SETUP MASK (ENT-edge_patrol-01)** — NOT a
reachable-path parity failure (no SmolMC path can exercise any patrol behavior;
the missing behavior has no reachable entry point). Every scenario is therefore
stock-first: the SmolMC twin panics at `require_surface` with the uniform mask
message (the combat slice's `summon_configured` fixture-panic precedent), and
the ignored stock witness carries the vanilla contract. The PatrolSpawner cycle
additionally has NO stock witness within a bounded window (cost exclusion —
"Not covered" 1-7): the first spawner fire is consumed at world load with zero
players, the cadence is ≥ 12000 ticks, and EARLY_GAME gates
`CAN_PILLAGER_PATROL_SPAWN` false until totalTicks 120000.

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| 6% captain roll on COMMAND summons | `monster/PatrollingMonster.java:67-82` (:68 roll, :72-75 banner); `server/commands/SummonCommand.java:71-75` (COMMAND reason) | `edge_patrol_captain::summoned_pillagers_roll_captains_at_six_percent_with_the_banner_contract` | 200 plain summons: every pillager slot-0 `crossbow` (finalizeSpawn); slot-5 = `white_banner` + ALL FOUR patch component ids OR absent; ≥1 captain (bound 0.94^200 ≈ 4.2e-6, disclosed); slot hygiene (no slots 1-4) |
| Banner drop chance 2.0 = guaranteed + pristine + exact position | `Mob.java:968-1000` (:993 condition), `DropChances.java:56-58` (preserved >1.0), `Blocks.java:1080-1082` (no durability), `Entity.java:2426-2438` (offset 0) | `edge_patrol_captain::captain_banner_drop_is_guaranteed_on_death` | rounds of 20 until a captain (≤10 rounds, bound disclosed); console kill (no player entity — the preserve branch carries it); `item` AddEntity at the captain's EXACT position, stamp [t_kill−1, t_kill+1]; DATA_8 stack `white_banner` count 1 + four patch component ids; EntityEvent 60 AND RemoveEntities at t_kill+20 EXACTLY (frozen-mob tick rule) |
| NBT summon skips finalizeSpawn (no banner/weapon from flags) | `SummonCommand.java:37-45,49-83` (finalize flag), `EntityType.java:340-397` (load only) | `edge_patrol_captain::nbt_captain_flags_alone_grant_no_banner_or_weapon` | NBT `{Patrolling:1b,PatrolLeader:1b}` captain: NO slot-0/slot-5 equipment; plain control in the same window carries the crossbow (channel proof) |
| Witch canBeLeader exclusion | `Witch.java:255-257`; `PatrollingMonster.java:68` (`&& canBeLeader()`) | `edge_patrol_captain::witch_never_rolls_a_captain_while_pillagers_do` | 60 witches: ZERO slot-5 (deterministic — no draw); 200-pillager in-scenario control: ≥1 captain (bound disclosed) + full patch on every captain banner |
| Peaceful summon gate (illagers notInPeaceful) | `SummonCommand.java:52-54`; `EntityTypes.java:291` (pillager) | `edge_patrol_captain::peaceful_difficulty_blocks_illager_summon` | `difficulty peaceful` → exactly one red `commands.summon.failed.peaceful` (the EXACT key, not the generic one) + ZERO AddEntity; `difficulty normal` → success + AddEntity (the gate is difficulty-specific) |
| Waypoint walk (formula + moveTo 0.7) | `PatrollingMonster.java:162-198` (:174-185 waypoint/heightmap/moveTo), `Vec3.java:248-255` (yRot — RADIANS), `levelgen/Heightmap.java:84,117,126` (setHeight y+1) | `edge_patrol_group::patrol_target_makes_a_patrolling_mob_walk_its_waypoint` | NBT `{Patrolling:1b,OnGround:1b,patrol_target:[I;0,63,-11]}` 20 south → arrival within 3.0 horizontal of the COMPUTED first-leg pathTarget (-3, 64, -21) (support `first_path_target` — the full :174-183 chain), feet y ∈ [63,65], bounded 300 ticks; then max +z displacement ≥ 15 over the window (legs 1+2 ≈ 18.5); `{NoAI:1b}` anchor stationary ≤ 0.25 (instance-based companion search keeps the patrol alive) |
| Companion-gated patrol end | `PatrollingMonster.java:169-170` (the ONLY `setPatrolling(false)` call site) + `PathNavigation.java:363-365` (isDone at spawn); state read: `EntityDataAccessor.getData` = `saveWithoutId` | `edge_patrol_group::patrol_ends_without_companions_while_anchored_patrol_walks` | LONE NBT patroller (no companion within 16³): `/data get entity <lone> Patrolling` = `0b` after 30 ticks (the gate fired — attribution-clean) while its `patrol_target` is UNCHANGED (`[I; 0, 63, 60]` — the end flips the flag only); the anchored twin with the IDENTICAL tag keeps `Patrolling:1b` AND walks to its computed pathTarget (motion positive evidence); `{NoAI:1b}` anchor stationary ≤ 0.25. The lone's MOTION is deliberately unasserted (post-end stroll eligibility — module doc revision-cause 2) |
| Leader routing broadcast + 16-block radius + wake | `PatrollingMonster.java:186-194` (broadcast — same tick as the successful `moveTo`), :93-96 (setPatrolTarget wakes), :200-204 (radius), `PatrolSpawner.java:87-90` (members spawn targetless); state reads: `commands.data.entity.query` + `TextComponentTagVisitor` pretty form | `edge_patrol_group::patrol_leader_routes_companions_to_its_waypoint` | leader (OnGround:1b, target 29.5 from spawn) broadcasts its first-leg pathTarget `[I; 37, 64, -31]` EXACTLY: wake companion C (`{}` empty NBT — no 6% roll) 9.85 blocks from the leader's summon position (< 16) gains `patrol_target` = the computed value + `Patrolling:1b`; control D 35.36 blocks away (> 16) gains NOTHING (`patrol_target` absent + `Patrolling:0b`); the leader keeps its own NBT target + `PatrolLeader:1b`; PRECONDITION (ordering): C starts with `Patrolling:0b` + no target. Reads happen mid-leg-1 (after the leader's first moved report, broadcast₁ already done; broadcast₂ needs leg-1 completion — ≥ ~50 ticks later at any walk speed); all 8 reads in the SAME frozen tick (console commands pass no game time) |

8 dual scenarios = 8 SmolMC tests (uniform mask reds) + 8 ignored stock
witnesses (16 test functions). Every scenario is one function run identically
on both backends (`dual!` from `edge_phys_support`; the captain/group files
register it like the G4 raid files).

## Defects

SmolMC has NO patrol production code (investigation above). The SmolMC-side
result of every scenario is the uniform SETUP mask ENT-edge_patrol-01; no
parity-failure (defect-class) red is expected because no patrol path is
reachable on SmolMC. Stock-side results: see "Stock witness results".

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| ENT-edge_patrol-01 | SETUP (uniform mask — roster/NBT/worldgen surface; U12-corrected wording, mask ID unchanged) | all 8 scenarios | any pillager summon / patrol surface exists on SmolMC | SmolMC twin panics at `require_surface`: pillager absent from the 39-kind roster (`replication/mobs.rs:44` + `from_name` :175-219 — vindicator :187/evoker :188/witch :192 ARE rostered; `commands/handlers.rs:1505-1506` → `commands.summon.failed`), patrol NBT fields dropped (parser field list handlers.rs:1512-1533 lacks them), no PatrolSpawner/village/POI/structure worldgen (grep evidence above, pin `0e4e320`) | the SmolMC shard run (see below) |

(Stock-side defect rows are appended here if any stock witness fails — the
stock-failure discipline applies: root-cause in `unz/` before any expectation
change.)

## Traps found while tracing

1. **The goal body runs on the FIRST goal tick** — `navigation.isDone()` is
   TRUE at spawn (no path yet, `PathNavigation.java:363-365`), so the
   companions check (:167-170) executes before any navigation: a LONE
   patroller ends its patrol (`setPatrolling(false)`) without ever moving.
   The G3 contrast design hinges on this.
2. **The routing broadcast needs the leader's POSITION > 10 from the
   target block's center (y+0.5)** — the re-target branch (:171-172) is
   `closerToCenterThan(position, 10.0)`; inside 10 the leader takes
   `findPatrolTarget` (random ±500) and NEVER broadcasts. G2's leader
   spawns 29.5 blocks from its target → the waypoint branch → broadcast
   in the SAME goal tick as the first successful `moveTo` (:183-194 —
   the broadcast is NOT deferred to the leg landing; the G2 reads
   therefore happen MID-leg-1).
3. **`setPatrolTarget` also sets `patrolling = true`** (:93-96) — the
   leader's broadcast WAKES a targetless companion (natural patrol members
   spawn without targets, `PatrolSpawner.java:87-90`); the wake is the
   observable in G2 (the anchor was stationary and targetless before).
4. **The NBT summon path skips `finalizeSpawn`** (`SummonCommand` finalize
   flag :37-45) — the patrol flags apply (loadEntityRecursive) but NO banner
   and NO crossbow: the captain banner cannot be NBT-faked; a flags-only
   captain is equipment-less (C3 pins the boundary).
5. **The first leg's navigation target is NOT the raw target and NOT the
   0.4 waypoint itself** — `yRot(90.0F)` is 90 RADIANS (~5156.6°, not
   90°; `Vec3.yRot` takes radians, `Vec3.java:248`), and the rotated
   0.4 waypoint is then projected to a point exactly 10 blocks from the
   mob (:179) before the floor + heightmap (:180-182) — the support
   `first_path_target` mirrors the FULL chain; the arrival assertions use
   it, never the raw target. The 90-rad vs 90° variants land ~1.41 apart
   after the projection + floor — below the 3.0 arrival tolerance (so the
   tolerance witnesses do NOT discriminate), but G2's EXACT-value gate
   DOES (degrees ⇒ [I; 36, 64, -32] ≠ the observed [I; 37, 64, -31]) —
   the formula is pinned by the helper's construction + that exact gate,
   not by the gate width. (A dedicated radians→degrees mutant is an
   optional tracked follow-up.)
6. **Frozen-stock mobs tick only on stepped iterations** — between the
   summons and the kill, the captain CANNOT move (drop position = summon
   position exactly); `deathTime` advances only on stepped ticks ⇒ REMOVE at
   kill+20 exactly under the step driver (the G4 trap-9 command-stamp model).
7. **The banner has no durability** (`Blocks.java:1080-1082` — no
   `durability(...)` property) ⇒ the damageable-drop branch (`Mob.java:995-997`)
   is skipped ⇒ the drop is pristine (no RNG damage value to bound).
8. **`closerToCenterThan` measures from the mob's POSITION (feet, y 64) to
   the target block's CENTER (`Vec3i.distToCenterSqr:200-206` adds y+0.5
   ⇒ y 64.5)** — the 0.5 y offset is part of the 10.0 threshold; the
   geometry in G2 (29.5 horizontal ⇒ ~19.5 margin) absorbs it.
9. **The first spawner fire is consumed at world load** — `nextTick` starts at
   0 (:19) so the first `tick()` fires immediately; at that moment there are
   ZERO players (the harness joins after boot; `pause-when-empty-seconds=0`)
   → the playerCount gate (:34-36) fails and the 12000+ cadence starts;
   combined with EARLY_GAME (false until 120000), a live patrol witness needs
   ≥ 120000 stepped ticks (cost exclusion).
10. **EARLY_GAME boundary convention** — the boolean keyframe track uses the
    constant-step lerp (`ofStep(1.0)`, `LerpFunction.java:13,36-39`): the gate
    is FALSE for totalTicks ∈ [0, 120000) and TRUE at ≥ 120000 (the sampler
    takes `toValue` at `sampleTicks >= toTicks`, `KeyframeTrackSampler.sample`).
11. **`summon_batch` position multiplicity** — the drop scenario reuses one
    grid across rounds; the helper counts AddEntity multiplicity per position
    (`edge_spawn_support.rs:517,528-537`), so stacking is handled.
12. **The SNBT int-array form is `[I;x,y,z]`** — semicolon after the `I`
    type prefix, COMMAS between elements (the `UUIDUtil.CODEC` array form
    the green slices use — `edge_drops_support.rs:463-466`). The
    all-comma form `[I,x,y,z]` parses as a LIST of strings → the
    `BlockPos.CODEC` decode fails, `EntityType` logs "Serialization
    errors" and the field stays NULL while the summon still SUCCEEDS
    (silent corruption — `patrol_stock_group1.log`); the all-semicolon
    form `[I;x;y;z]` is a PARSE error (`argument.literal.incorrect`,
    `patrol_stock_group3.log`).
13. **A freshly summoned mob's `onGround` is FALSE until the first physics
    tick** → `GroundPathNavigation.canUpdatePath()` blocks the FIRST goal
    tick's `moveTo` → the 200-tick `NAVIGATION_FAILED_COOLDOWN` + a
    `RandomStrollGoal` gap (observed: the retry walked from t270 =
    t70 + 200, `patrol_stock_group4.log`). The `OnGround:1b` summon tag
    (`Entity.load` applies it, `Entity.java:2344`; `snapTo` does not reset
    it) makes the first `moveTo` succeed — deterministic legs from the
    first goal tick.
14. **The full goal-selector tick (the only place `canUse` is checked) runs
    on ALTERNATE ticks** — `Mob.serverAiStep` :791-807 `(tickCount + id)
    % 2` parity — so the stroll roll is ~1/120 per tick, and a targetless
    pillager is stroll-eligible indefinitely within 32 blocks of a player
    (`Mob.checkDespawn` :775-776 pins `noActionTime` to 0 there). Stationary
    controls are `NoAI:1b`; state mechanics are read through `/data get`.
15. **The `MOTION_BLOCKING_NO_LEAVES` heightmap value is 64, not 63** —
    the heightmap stores `y + 1` (the first position above the highest
    matching block: `levelgen/Heightmap.java:84,117,126` `setHeight(x, z,
    y + 1)`); grass at y 63 → 64. Empirically confirmed: the group-5
    broadcast value was `[I; 37, 64, -31]` (revision 4).

## Open questions and uncertainties

1. **EntityEvent 60 on death removal** — derived from `LivingEntity.tickDeath`
   (`broadcastEntityEvent(this, (byte) 60)` then `remove`); the stock run
   confirms the byte and the tick. (If the harness/stock diverge, investigate
   before any expectation change.)
2. **RESOLVED (revision 4) — MOTION_BLOCKING_NO_LEAVES heightmap y on the
   flat world is 64, not 63**: the heightmap stores `y + 1` — the first
   position above the highest matching block (`world/level/levelgen/
   Heightmap.java:84,117,126` `setHeight(x, z, y + 1)`; predicate :178-179
   `BLOCKS_MOTION_IN_HEIGHTMAP_NO_LEAVES`). The group-5 broadcast value
   `[I; 37, 64, -31]` witnessed it directly; the G2 expectation now pins
   y = 64 exactly.
3. **Witch idle behavior** — the witch batch assumes witches stay put (no
   stroll goal like the vindicator's); the assertions are equipment-only, so
   witch movement would not affect C5. Noted, not load-bearing.

## Not covered (with reasons)

1. **PatrolSpawner live spawn — the whole cycle** (cadence 12000+nextInt(1200),
   the 1/5 roll, `nextTick` first-fire/reset, `isBrightOutside`, the player
   gates, the 24..47 spawn offset, ±4 jitter, `hasChunksAt`): COST EXCLUSION —
   the first fire is consumed at world load with zero players (Traps 9), the
   cadence is ≥ 12000 ticks, and EARLY_GAME gates the attribute false until
   totalTicks 120000 → the first player-eligible opportunity is ≥ 120000
   stepped ticks (~100 minutes of game time; hours of real stepping at the G4
   driver rate). Precedent: `Raid.RAID_TIMEOUT` 48000 excluded in
   `entities-edge_raid.md`. Delivered as the source matrix (module doc of
   `edge_patrol_support.rs`, sections 1 + 9-13 below).
2. **`groupSize = ceil(effectiveDifficulty)+1` per difficulty** — requires a
   live spawn (exclusion 1). Matrix row: the formula + the `DifficultyInstance`
   computation (easy 0.75→2, normal 1.5→3, hard 2.25→4 at world start;
   peaceful 0 → the pillagers would be `notInPeaceful`-discarded anyway).
3. **`isCloseToVillage(playerPos, 2)` gating** — requires a village fixture +
   a live spawn (exclusion 1); the POI mechanism is `entities-edge_raid`'s
   witnessed surface (cited).
4. **Biome gating** (`CAN_PILLAGER_PATROL_SPAWN`: mushroomFields false,
   default true; the flat reference world is PLAINS —
   `FlatLevelGeneratorSettings.java:48`) — requires biome control + a live
   spawn (exclusion 1).
5. **The 1/5 roll distribution** — requires many live spawn attempts
   (exclusion 1); bounded-invariant authoring cannot pin a per-cycle draw
   without the spawn opportunity.
6. **Spawn rules of `spawnPatrolMember`** (`isValidEmptySpawnBlock`, block
   light ≤ 8 via `checkPatrollingMonsterSpawnRules` :84-86, valid spawn below
   via `checkMobSpawnRules` `Mob.java:883-887`) — requires a live spawn
   (exclusion 1); cited in the matrix.
7. **Spectator-player gate** (:39) and the random-player choice (:37) —
   require a live spawn (exclusion 1).
8. **`NAVIGATION_FAILED_COOLDOWN` 200 as a DESIGNED scenario**
   (`PatrollingMonster.java:134,184-185`) — forcing a `moveTo` failure needs
   an obstacle fixture on the flat world; it would test pathfinding failure
   handling, not patrol logic. Excluded as a scenario. NOTE: the cooldown
   was OBSERVED incidentally as root cause 3 (the spawn-settling failure,
   `patrol_stock_group4.log` t270 = t70 + 200) and is now deliberately
   avoided via the `OnGround:1b` summon tag; the `moveRandomly` jitter
   branch (:206-211) remains cited, not witnessed.
9. **`findPatrolTarget` ±500 RNG** (:119-122) — a single RNG draw with no
   every-seed invariant; the leader's random re-target phase is cited in the
   G2 doc (it ends L's patrol there because no companion is within 16).
10. **`removeWhenFarAway` patrolling despawn resistance** (:89-91) —
    despawn-adjacent; `edge_spawn_despawn` owns the boundary (cited).
11. **`Raider.canJoinPatrol = !hasActiveRaid`** (`Raider.java:149-151`) —
    raid-context boundary; `edge_raid` owns the raid side (cited).
12. **Ominous-bottle amplifier 0..=4** — OWNED by `edge_raid_bottle` (checked
    per the task instruction; cited, not re-pinned).
13. **The raid-leader banner** — OWNED by `edge_raid_waves` (cited, not
    re-pinned; this slice's presence-assertions are the patrol-captain
    contexts only).
14. **mobGriefing interaction** — NONE in the patrol family (no block touches;
    the vindicator door goal's griefing gate is combat context,
    `BreakDoorGoal.java:36`). Recorded N/A, no test possible or needed.
15. **Death XP/orbs on captain kill** — XP slices own the surface (cited: the
    banner adds nothing at chance > 1.0; the crossbow adds 1..3 RNG).
16. **Ravager canBeLeader exclusion** — the same one-line override as the
    witch (`Ravager.java:365-367`); the fact class is witnessed once (C5);
    cited, not summoned.
17. **`hasControllingPassenger` branch** (`PatrollingMonster.java:152`) —
    requires a ridden patrol mob; `edge_ride` boundary (cited).
18. **Evoker/vindicator as patrol members** — the goal code is shared across
    the PatrollingMonster hierarchy (class citations in the module doc); the
    pillager rows witness the family. Per-kind equipment/weapons belong to the
    combat slice (`combat/edge_mobcfg_weapons.rs`).

Count: 18 entries.

## Negative / mutation validation evidence

Mutation controls ran in the throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-patrol-mut`
(APFS clone of the authoring copy with a warm target; slice bytes re-synced and
`cmp`-verified against the authoring copy before the round, and `cmp`-verified
CLEAN again after it). Driver `patrol_mut.sh` enforces the full discipline per
mutant: exact-once anchor flip (INVALID otherwise), a NO-TEST-MATCH `--list`
pre-check on the FULL-path witness filter ("running 0 tests" = INVALID), a
KILLED verdict requires the mutant-specific kill-grep AND `panicked at` AND a
nonzero cargo exit (never a compile, setup or timeout failure), post-run
restore with `cmp` verify + `touch` fingerprint invalidation, and append-only
per-tag logs. The round aborts on the first INVALID.

**Table infrastructure incident (recorded, not hidden)**: round 1 aborted at
mutant m08 with INVALID (flip) — the anchor `nbt_slots.and_then(|m| ...)`
contains pipe characters that shattered the pipe-delimited table fields (the
truncated anchor then occurred twice → FLIP-INVALID). The driver behaved
exactly as designed (abort, restore, `cmp`-clean copy). Fix: m08 moved to an
`@file` anchor (pipes are safe inside file contents); round 2 re-ran m08 under
a fresh tag `m08r2` so round 1's INVALID record (`patrol_mut_m08-nbt-captain-present.log`)
stays untouched. Round 1's summary (`patrol_mut_round_summary.txt`) is preserved
as-is; round 2 used `patrol_mut_round2_summary.txt`.

15 mutants, ≥1 per assertion family (C1 roll/banner x3, C2 drop x4,
C3 nbt-boundary x2, C5 witch x1, C4 peaceful x1, G1 walk x2, G2 routing x1,
G3 companion-gate x1). Each is a WRONG EXPECTATION VALUE about the vanilla
outcome — never a compile/setup change. The G2 mutant (m16) flips `HEIGHTMAP_Y`
64→63: the exact wrong belief the revision-4 stock run root-caused (the
heightmap stores `y + 1`).

| Tag | Family | Flip (wrong expectation) | Witness | Verdict |
| --- | --- | --- | --- | --- |
| m01-captain-head-slot | C1 | slot-5 excluded from the hygiene check (`*slot != 5` → `!= 4`) | C1 roll contract | KILLED — "carries unexpected slot 5" |
| m02-captain-patch-rarity | C1 | patch component `rarity` → `max_stack_size` | C1 roll contract | KILLED — "banner lacks ... component" |
| m03-captain-weapon-bow | C1 | slot-0 expectation `crossbow` → `bow` | C1 roll contract | KILLED — "mainhand ... != crossbow" |
| m04-drop-remove-tick | C2 | RemoveEntities expected at kill+20 → kill+21 | C2 guaranteed drop | KILLED — "RemoveEntities lands at kill+20" |
| m05-drop-event-id | C2 | EntityEvent id 60 → 2 | C2 guaranteed drop | KILLED — "exactly one EntityEvent 60" |
| m06-drop-position | C2 | drop position → `[0.5, 64.0, 0.5]` | C2 guaranteed drop | KILLED — "must drop guaranteed" |
| m07-drop-count | C2 | drop count 1 → 2 | C2 guaranteed drop | KILLED — "must drop guaranteed" |
| m08-nbt-captain-present | C3 | `is_none()` → `is_some()` | C3 nbt boundary | INVALID (flip) — round-1 table-parse incident above; FIXED |
| m08r2-nbt-captain-present | C3 | same flip via `@file` anchor | C3 nbt boundary | KILLED — "must NOT carry slot" |
| m09-nbt-control-sword | C3 | control summon's crossbow → sword | C3 nbt boundary | KILLED — "equipment channel proof" |
| m10-witch-control-inverted | C5 | control `captains == 0` → `> 0` | C5 witch exclusion | KILLED — "witch exclusion / pillager control rows" |
| m12-peaceful-key | C4 | exact key `...failed.peaceful` → generic | C4 peaceful gate | KILLED — "peaceful must fail with exactly one red" |
| m14-walker-waypoint-scale | G1 | waypoint scale 0.4 → 1.0 (helper) | G1 walk witness | KILLED — "`patrol walker reaches its first computed pathTarget` not reached within 300 ticks" |
| m15-walker-south-threshold | G1 | south displacement ≥ 15 → ≥ 100 | G1 walk witness | KILLED — "must really move toward its patrol target" |
| m16-routing-heightmap-y | G2 | `HEIGHTMAP_Y` 64 → 63 | G2 routing witness | KILLED — expected `[I; 37, 63, -31]`, observed `[I; 37, 64, -31]` (the revision-4 root cause reproduced as a control) |
| m18-lone-flag-inverted | G3 | lone `Patrolling` expectation 0b → 1b | G3 companion gate | KILLED — "must END its patrol" (observed 0b) |

**Result: 15 mutants, 15 KILLED, 0 SURVIVED, 1 INVALID (infrastructure — the
m08 round-1 table-parse bug; the mutant itself is killed via m08r2).** All runs:
`VL_REFERENCE_ROOT` = the main checkout, `-- --ignored --test-threads=1` (the
exact-tick C2 witnesses are single-threaded per protocol), gated by the shared
memory/lock admission (strict phase, swap < 2000 MB). Logs: `patrol_mut_<tag>.log`
(append-only, one per tag), summaries `patrol_mut_round_summary.txt` (round 1) +
`patrol_mut_round2_summary.txt` (round 2); every KILLED log carries FLIP-OK,
guard ≥ 1, `panicked at`, exit 101 and RESTORED-CMP-OK.

## Stock witness results

Run 1 (`patrol_gated.sh` → `patrol_stock_captain.log`, 2026-12-12, captain
batch, `-- --ignored --test-threads=2`, cargo exit 101): **4 passed, 1 failed**
in 61.59s — C1 (200-summon roll contract), C2 (guaranteed drop), C3 (NBT
no-finalize boundary), C4 (peaceful gate) GREEN on the first execution; C5
(witch exclusion) failed on a SLICE expectation bug (revision 1 below — the
equipment-wait assumed every summoned kind syncs equipment; the witch grants
none).

Run 2 (`patrol_stock_captain_r2.log`, C5 alone, `--test-threads=1`):
**1 passed** in 18.63s (exit 0) — the captain family is 5/5 GREEN after
revision 1.

Group batch iteration (all on the gated driver, `VL_REFERENCE_ROOT` = the
main checkout, `-- --ignored`):

- Run G1 (`patrol_stock_group1.log`, 2026-12-12, `--test-threads=2`, exit
  101): **0 passed, 3 failed** in 209.68s — every mob stationary. Root
  cause 1 (comma-NBT): the reference-server logs show `EntityType`
  "Serialization errors: Failed to decode value '["I",0,63,-11]' from
  field 'patrol_target'" — the patrol flags applied but the target stayed
  NULL; the observed "strolls" were `RandomStrollGoal` (root cause 2
  analysis began here).
- Run G2 (`patrol_stock_group2.log`, exit 101): **0 passed, 3 failed** —
  the summon itself failed: `[I;0;63;-11]` (all-semicolon) is a PARSE
  error (`argument.literal.incorrect`). Root cause: the correct form is
  `[I;x,y,z]` (revision 3).
- Run G3 (`patrol_stock_group3.log`, exit 101): **0 passed, 3 failed** —
  same parse error confirmed per-scenario (the fix landed afterwards).
- Run G4 (`patrol_stock_group4.log`, exit 101): **1 passed, 2 failed** in
  219.02s — G3 GREEN; G1/G2 timed out on the arrival gate. Root cause 3
  diagnosed from the dump: the first goal tick's `moveTo` failed
  (`onGround` FALSE at spawn → `canUpdatePath`), the 200-tick cooldown
  delayed the leg to t270 = t70 + 200 exactly, and a stroll filled the
  gap (t84-t228, 45° diagonal). The formula itself was CONFIRMED: the
  t270 retry walked toward `first_path_target` evaluated at the post-stroll
  position (hand-check: (1, 63, -16) from (9.7, -21.3) — matched the
  observed leg direction).
- Run G5 (`patrol_stock_group5.log`, exit 101): **2 passed, 1 failed** in
  130.29s — G1/G3 GREEN (the `OnGround:1b` fix works: legs start at the
  first goal tick); G2 failed on the broadcast VALUE only: observed
  `[I; 37, 64, -31]` vs expected `[I; 37, 63, -31]` — the heightmap y
  (root cause 4; the read window itself was PROVEN by the failure: x/z
  exact, read mid-leg-1 before broadcast₂).
- Run G6 (`patrol_stock_group6.log`, exit 0): **3 passed, 0 failed** in
  125.75s — the group family is 3/3 GREEN after revision 4.

Captain confirmation on the final binary (`patrol_stock_captain_r3.log`,
`-- --ignored --test-threads=1` — C2 is the exact-tick witness, single-
threaded per protocol): **5 passed, 0 failed** in 73.97s (exit 0). Stock
suite total: **8/8 witnesses GREEN**.

## SmolMC shard results

Shard 1 (`patrol_smol1.log`, 2026-12-12, current slice bytes,
`--test-threads=4`, cargo exit 101 = expected reds): **0 passed, 8 failed,
8 ignored** (16 tests; 15148 filtered out; 0.10s). Every failure is the
uniform SETUP mask ENT-edge_patrol-01 — the `require_surface` panic carrying
the roster/NBT/worldgen evidence (one message per scenario, identical class,
differing only in the `what` label). No slice-side green is possible on
SmolMC for this family (no patrol surface exists); the stock witnesses carry
the contract.

Shard 2 (`patrol_smol2.log`, 2026-12-12, FINAL rev-3/4 slice bytes,
`--test-threads=4`, cargo exit 101 = expected reds): **0 passed, 8 failed,
8 ignored** (16 tests; 15148 filtered out; 0.11s). Every failure is the
uniform SETUP mask ENT-edge_patrol-01 (one message per scenario, identical
class, differing only in the `what` label) — the uniform-mask class is
confirmed on the final bytes.

## Slice revisions (found during authoring and the first stock batch)

1. **The witch equipment-wait bug** (stock run 1, `patrol_stock_captain.log`,
   2026-12-12: C5 failed `stock: 60 Equipment packets of witch not observed
   within 80 quiet periods`). The shared helper `summon_plain_with_equipment`
   waited for one `SetEquipment` per summoned entity — true for the pillager
   (the `finalizeSpawn` crossbow always rides the tracking-start pairing
   bundle; C1/C2 proved it on 200+ summons) but FALSE for the witch: the
   witch spawn chain grants NO equipment (no `setItemSlot` anywhere in
   `Witch`/`Raider.finalizeSpawn`/`PatrollingMonster.finalizeSpawn` for
   reason COMMAND), and `ServerEntity` sends no equipment packet when there
   is nothing to sync — the observed dump: 60 witch AddEntity + EntityData
   (index 9 = Float(26.0), the witch max health), zero Equipment packets. A
   slice expectation bug, NOT a vanilla divergence. Fix: the witch phase uses
   the new `summon_plain_bare` (the `summon_batch` AddEntity assertions + a
   scan of whatever equipment arrived — zero expected); the slot-5 absence
   remains the contract and the in-scenario 200-pillager control carries the
   positive evidence that the equipment channel works (a globally broken
   channel now fails the CONTROL row, not the witch row). Re-run
   `patrol_stock_captain_r2.log`: GREEN (1 passed, 18.63s, exit 0). The C1
   witness's own equipment-wait is unchanged (pillagers always carry the
   crossbow).
2. **The G2 leader post-leg-2 narrative** (authoring recheck, pre-first-run):
   the first draft claimed the leader's patrol ENDS at its leg-2 landing
   (no companion within 16) — wrong: the routed anchor is MID-WALK ~12
   blocks from the landing point (inside the companion search), so the
   leader SURVIVES (:169-170) and lands within 10 of its old target → a
   fresh RANDOM ±500 target (:171-172, :119-122) whose ~200-block waypoint
   `moveTo` fails (path too long) → `moveRandomly` + the 200-tick cooldown
   (:184-185) — and no further broadcast is possible from there (broadcasts
   need a successful waypoint `moveTo`). The scenario's assertions are
   scan-max based and unaffected; the doc comment and LIMITS were corrected
   before the first stock run.
3. **The group-witness determinism rebuild** (stock runs G1-G5,
   `patrol_stock_group1/2/3/4/5.log`, 2026-12-12) — three stacked root
   causes, each fixed to source-derived truth (never weakened):
   (a) the comma-NBT `patrol_target:[I,...]` silently decoded to NULL
   (root cause 1) → the observation strategy moved from motion to `/data
   get entity <uuid> <path>` state reads (support module section 9:
   `EntityDataAccessor.getData` = `saveWithoutId`; the pretty form pins
   the exact ints); stationary controls moved to `NoAI:1b`; the 6% captain
   roll was excluded on C/D via the empty-NBT `{}` summon (finalize=false).
   (b) the all-semicolon `[I;x;y;z]` form is a PARSE error (run G2/G3)
   → the correct `[I;x,y,z]` form (trap 12; the green slices' precedent).
   (c) the spawn-settling `moveTo` failure + 200-tick cooldown + stroll
   gap (root cause 3, run G4) → `OnGround:1b` on every patrolling summon
   (`Entity.load:2344`) + the G2 reads moved to MID-leg-1 (the broadcast
   fires in the same goal tick as the first successful `moveTo` — not at
   the leg landing) + arrival budgets 250→300. Run G5: G1/G3 GREEN; G2
   failed on the heightmap y only.
4. **The heightmap y correction** (stock run G5→G6, `patrol_stock_group5.log`
   → `patrol_stock_group6.log`, exit 0) — the observed broadcast value
   `[I; 37, 64, -31]` root-caused in `unz/`: the `MOTION_BLOCKING_NO_LEAVES`
   heightmap stores `y + 1` (the first position above the highest matching
   block — `world/level/levelgen/Heightmap.java:84,117,126`
   `setHeight(x, z, y + 1)`), so the flat-profile value is 64, not 63
   (the earlier "63" assumption was wrong; open question 2 is now RESOLVED
   and witnessed). `HEIGHTMAP_Y` 63→64 + every citation/docstring updated;
   the G2 expectation is built from the helper (no hand-typed constant).
   Run G6: **3/3 GREEN** (125.75s, exit 0).

## Harness issues and requests

The slice registers only in its isolated copy (`entities/mod.rs` append-only)
and adds no shared-harness changes. The equipment/drop witnesses ride the
integrated G4 item-component codecs (`tooltip_display`, `rarity` + the five
preventive codecs — all present in the shared harness at `d14cc30`) and the
pre-existing `banner_patterns`/`item_name`/`enchantments` codecs. If a witness
hits a DecodeError on a component NOT in that set, it is documented here as a
NEW harness gap (blocker + proposal pattern), not patched in the copy.

## Unmask wave U12 (2026-12-20) — candidate #13 (patrol, partial)

Task: ENTITIES EXPAND unmask wave U12 (FINAL wave), TEST-ONLY staging. Copy
`/tmp/vl-work/ent-unmask-u12` @ base `0e4e32019afd1ac17ed7f9173788cee161ffa578`.
Evidence: `.agent-state/agent/runs/unmask-u12-gates/` (MANIFEST/REPORT/witnesses/).

**Scope undercount**: the task headline said "7 rows"; the enumeration
(`edge_patrol_captain.rs` :154,:253,:395,:458,:520 + `edge_patrol_group.rs`
:211,:336,:494) is **8** (memo line 191 enumerates the same 8). Scope = 8
enumerated rows (U10 precedent: "memo said 10, 11 enumerated").

**Pin re-verification outcome**: memo candidate #13's stale-mask premise was
correct (the mask cited a 21-kind "no illager" roster) BUT the enumerated
rows are NOT unmaskable: every row summons **pillager** — absent from the
39-kind roster (`from_name` mobs.rs:175-219; vindicator :187/evoker :188/
witch :192 are rostered — no row summons vindicator or evoker; C5's witch
batch IS summonable but the row stays blocked by its 200-pillager positive
control, row-atomicity; validator U12 F1 fold; exclusion "Not covered" 18
covers evoker/vindicator as patrol members) — and C5's in-scenario positive
control is a 200-pillager batch. The group rows additionally need patrol NBT fields the
summon parser drops (U2 ruling). U2 ruling applies: setup-blocked rows are
MASK territory → the mask helper (`require_surface`, stock no-op) STAYS and
its text was corrected to pin facts (mask-ID-identical ENT-edge_patrol-01
text edit; module header + captain header + C4 LIMITS cite + area doc
investigation/defect row). Wire-index mechanism (task point 8): NOT
APPLICABLE — no row asserts a synched-data index (observations are
AddEntity/Equipment/EntityData packets + console `/data get` reads).

| # | row (file:line) | setup-block mechanism (pin cites) | dual-flip outcome |
|---|---|---|---|
| 1 | captain :154 roll | pillager roster-miss → `commands.summon.failed` handlers.rs:1505-1506 | re-mask (setup-blocked) |
| 2 | captain :253 drop | same + UUID-kill surface absent (kill() handlers.rs:661) | re-mask (setup-blocked) |
| 3 | captain :395 nbt-boundary | same + patrol NBT fields unparsed (handlers.rs:1512-1533) | re-mask (setup-blocked) |
| 4 | captain :458 peaceful | roster check :1505-1506 precedes peaceful :1509-1510 → exact `.peaceful` key unreachable for pillager (row's own LIMITS) | re-mask (setup-blocked) |
| 5 | captain :520 witch-exclusion | witch rostered (:192) but the 200-pillager control batch is roster-blocked; row atomic | re-mask (setup-blocked) |
| 6 | group :211 waypoint | pillager absent + patrol_target/Patrolling/OnGround dropped | re-mask (setup-blocked) |
| 7 | group :336 routing | same | re-mask (setup-blocked) |
| 8 | group :494 companion-gate | same | re-mask (setup-blocked) |

**Gates** (all evidence `.agent-state/agent/runs/unmask-u12-gates/` unless
noted): gate-1 compile + rustfmt (pinned rustc 1.99.1 / rustfmt
1.10.0-stable 58cf8f9c35) — see REPORT; stock-first 8/8 threads=1 base
bytes (`shard-su_xptll`, 259.54s, exit 0, named results all ok —
`witnesses/stock-first-base-bytes.log`); smolmc FINAL shape pre-registered
in REPORT.txt BEFORE the run; gate-4 mutation EXEMPT per task (pre-existing
stock-backed law rows). All 8 smolmc rows remain uniform SETUP-mask reds —
no row reaches assertions, so no defect-class red arises; the stock
witnesses carry the contracts. Status of the family contracts: unchanged,
**Awaiting validation** per the standing gate-1 record above (the U12 pass
added no new contracts — text-only mask correction).

## STATUS

**gate-1 validated — ACCEPT_WITH_RESIDUALS (automated review, 2026-12-12;
fresh non-author validator: every expectation independently re-derived from
`unz/`; HEIGHTMAP_Y=64 CONFIRMED source-true through the full tag chain;
the G1→G6 trail every-fix-grounded none-weakened; the G2 read window NOT
weakened; all captain contracts verified; yRot radians helper source-exact;
m08 INVALID governance compliant; exclusions complete; shard class correct;
boundaries clean) → coordinator polish (R1/R2/R3 comment+doc corrections,
comment-stripped equivalence proven; R5 dedup ruling recorded) → INTEGRATED
in `d012ddc` + mod.rs rustfmt-hygiene `9aac113`.** Four-gate record:
gate-1 source ACCEPT (blocking EMPTY; residuals R1-R8 all LOW/INFO — R2
optional radians mutant tracked, R6/R7/R8 recorded, R4 bookkeeping
variances confirmed); gate-2 integrated-tree slice 0/8/8 rc=101 ==
patrol_smol2 EXACTLY + entities 144/599/462 vs expected 145/598/462 — the
one flip = the KNOWN lifecycle flake
(`lifecycle::mob_death_drops_within_vanilla_loot_table_bounds`, exact
signature match: 8.16096 + attack.weak + "did not die after 4 hits";
single-test re-run CONFIRMED recovery, 1/1 ok exit 0 → effective surface
145/598/462, ZERO patrol regressions); gate-3 stock 8/8 GREEN on final bytes
(captain 5/5 + group 3/3, same dep-hash binary); gate-4 mutations 15/15
KILLED 0 SURVIVED + 1 INVALID archived (all 15 panic bodies verified
mutant-specific by the validator). Pre-existing tracked residual surfaced by
the recheck: `edge_raid_bottle.rs:362` unused-variable warning (G4 slice,
warning-only, no byte change warranted — fix in a future hygiene pass).

The delivery-time narrative below is accurate at its run times:

**State of the slice at delivery** — authored in the isolated copy
`${VL_WORK_DIR:-/tmp/vl-work}/ent-patrol` (from main `d14cc30`), self-reviewed
against `unz/`, staged to the entities `staging/` area with a hash manifest.
All review labels: automated review. No independent human review performed or
claimed.