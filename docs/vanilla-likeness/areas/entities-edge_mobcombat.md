# Entities edge_mobcombat — G12 MOB-COMBAT DIFFICULTY (F19 core + F2/F4/F18 consumers)

Module: `crates/sessions/src/vanilla_likeness/entities/` (`edge_mobcombat_support.rs`,
`edge_mobcombat_ignite.rs`, `edge_mobcombat_reinforce.rs`, `edge_mobcombat_home.rs`)
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_mobcombat`
Status of every test: **gate-1 validated — INTEGRATED in `fcff318` (automated review, 2026-12-13; fresh non-author sessions; NOT independent human review).** Four-gate record: gate-1 source **ACCEPT_WITH_RESIDUALS, blocking EMPTY** — the F19/F2/F4/F18 contracts were independently re-derived from `unz/` and matched (DifficultyInstance.java:40-59 fresh-world eff = base·0.75 → 2.25/1.5/0.75; Zombie.java:297-309 ignite `(int)`-truncation → 4s/2s/0s + Entity.java:685-694 `igniteForSeconds(0.0)` no-op; Zombie.java:246-294 reinforce integral-coordinate gate + Attributes.java:43 base **0.0**; Mob.java:1305-1336 + TargetGoal.canAttack:95-119 dead-code-for-zombies → home-free acquisition) → coordinator corrections applied, each verified against the artifacts first: **C1** stock1 "6/4/4"→"3/4/5" (A=3 `stock1.log:595` / B=4 `:59` / C=5 `:1109`; the "6" belongs to the separate smol3 setup-mask run) ×3 + citation note, **C2** `replication/gamerules.rs`→`gamerules.rs` ×3, **RES-1** ENT-02 confounded-positive-row disclosure, **RES-2** ENT-01 SmolMC-leg P(miss)≈1.1% disclosure → **gate-2** integrated tree: compile rc=0 on the FINAL post-rustfmt bytes (closes the validator's P1 — the staged bytes were unexecuted at gate-1) + slice **11 passed / 3 failed / 14 ignored** rc=101 (reds = ENT-edge_mobcombat-01 ×2 ignite + -02 ×1 reinforce positive, designed MISSING) + entities namespace **161 / 638 / 516 == predicted EXACTLY** (no inherited flip; `ai::zombie_and_skeleton_burn_in_direct_daylight` still ok) → **gate-3** stock 14/14 green (pre-fmt bytes; rustfmt neutrality validator-verified hunk-by-hunk) → **gate-4** mutations 6/7 KILLED + m01 quasi-equivalent (bound() HARD=65 is source-derived; the mutant 65→30 sits below the latest legitimate event and would false-fail correct vanilla; no source-derived tighter bound can kill it) + 1 INVALID (the NO-TEST-RUN guard caught a filter-prefix bug). The counts above are observed run results; the delivery-time narrative is accurate at its run times.
Mode: EXPAND/TESTS-ONLY. No production file, no existing test, no shared harness and no
main-checkout file was touched; registration lives in the copy's `entities/mod.rs` only.

## Scope

The coverage-ledger Tier-3 family **G12** (launched after `edge_ride2` closed, base
`72d9a8e`): the difficulty-system core and its mob-combat consumers.

| Ledger row | Mechanic | Owner of this slice |
| --- | --- | --- |
| **F19** | `DifficultyInstance` continuous effective difficulty + gamerule dependencies | FOUNDATION — witnessed through the F2 durations (below); gamerule legs witnessed through the F4 negatives; formula/ramp/moon analysis in "Source matrix" |
| **F2** | zombie fire-ignite band `rand < eff·0.3` → `igniteForSeconds(2·(int)eff)` | `edge_mobcombat_ignite.rs` (3 dual rows) |
| **F4** | zombie reinforcements on hurt (`SPAWN_REINFORCEMENTS_CHANCE` + `isSpawningMonsters`) | `edge_mobcombat_reinforce.rs` (6 dual rows) |
| **F18** | home-key semantics (`home_radius`/`home_pos` NBT): proactive acquisition is HOME-FREE on a 26.3 zombie; retention is not a leash; the strict-`<` gate lives only in the retaliation goals | `edge_mobcombat_home.rs` (5 dual rows) |
| **F1** | mob melee damage difficulty scaling | **CITED, NOT RE-PINNED** — already covered (see Dedup) |

14 scenarios × 2 backends = 14 SmolMC tests + 14 stock witnesses (`#[ignore]`d,
`dual!` pattern from `edge_spawn_support`).

## SmolMC difficulty-surface investigation (the slice's critical question)

**Does SmolMC support difficulty control at all? YES — and it is partially consumed:**

1. `/difficulty <name|query>` exists: `crates/sessions/src/commands/gamerule.rs:153-217`
   (`difficulty_name`, `set_difficulty` → `rules.set_difficulty` + server.properties
   persistence `update_property("difficulty", …)` :179 + `ChangeDifficulty` packet :180;
   same-value rejection :212-217 mirrors vanilla `DifficultyCommand`; lock support
   :186-195). Handler registered `commands/mod.rs:365`. Default EASY
   (`properties.rs:44` default map, `:526` `unwrap_or(1)`).
2. The enum IS consumed in mob combat: `gamerules.rs:249-256` `scale_damage`
   (peaceful 0 / easy `min(d/2+1, d)` / hard `d·3/2` — exactly `Player.java:689-700`),
   consumed at `replication/mobs.rs:1121` (mob melee), `replication/combat.rs:923`
   (mob-shot arrows), `replication/combat.rs:687-688` (player-hurt path, gated by
   `damage.rs:103-109` `scales_with_difficulty`), `replication/mobs.rs:786` (skeleton
   arrow uncertainty `14 − 4·difficulty`), `replication/mobs.rs:806` (peaceful despawn).
3. **No `DifficultyInstance`/continuous effective difficulty exists** (zero production
   hits) — the F19 continuous layer is a surface gap; its consumers below are
   therefore either unimplemented or enum-only.
4. Gamerules `spawn_mobs`/`spawn_monsters` are STORED but unconsumed
   (`gamerules.rs:120-121`; G7 finding); `mob_griefing` is partially
   consumed (edge_drops2 D17 TNT-vs-MOB asymmetry — cited). NOTE: the 26.3 ids are
   `spawn_mobs`/`spawn_monsters` (`GameRules.java:72-73`); the older
   `doMobSpawning`/`spawningReinforcements` ids DO NOT exist in this build — the
   ledger/task naming is superseded by source.
5. Mob NBT is never applied except `Motion` (+ creeper fuse):
   `commands/handlers.rs:854-896` `summoned()` — `Fire`, `home_radius`, `home_pos`
   are silently dropped (G7 / ENT-LIFE-01 family).
6. `/attribute` does NOT exist on SmolMC (no `HANDLERS` entry, `commands/mod.rs:352-418`;
   committed reds `world::commands_matrix::attribute_base_*`, class MISSING per
   `areas/entities-attr_base.md`). Fire Aspect DOES exist with the vanilla duration
   (`enchant.rs:122-128` = 80 ticks @ lvl 1; ignite `replication/combat.rs:1958` →
   `replication/mobs.rs:671-678`; both-backend proof: `edge_drops2_smelt.rs` S3).
    Resistance exists (`survival/effects.rs:418-423`). `/damage` exists on both
    (`commands/combat.rs:28-84` mirrors `DamageCommand.java:27-46`) — BUT on
    SmolMC its entity selectors resolve against PLAYERS ONLY ("SmolMC keeps no
    selectable non-player entity directory for commands yet",
    `commands/selector.rs:1-8`; observed `argument.entity.notfound.entity` in
    run mobcombat_smol1), so a `/damage`-on-mob trigger is unconstructible
    there — the F4 rows use player melee hits instead (trap 7).

**Classification per the rules:**

- F2 (ignite band): REACHABLE on SmolMC (zombie summonable + fire-aspect ignite works
  + `/difficulty` works) → the SmolMC legs are **parity tests**; missing ignite roll =
  defect class MISSING (expected red, recorded below).
- F4 (reinforcements): REACHABLE on SmolMC (zombie summonable + melee attack packets
  + `/difficulty hard`; NOT via `/damage` — selectors are players-only, trap 7);
  no reinforcement code exists at all (zero production `reinforce` hits) → SmolMC leg
  of the positive row is a **parity failure** (MISSING); negative rows pass vacuously
  there (no code to violate) with their trigger evidence still asserted (landed-hit
  counts + acquisition wait).
- F18 (home): the REDESIGNED rows pin the actual 26.3 contract — home-free proactive
  acquisition + retention (the first design's acquisition-gate expectation was
  refuted by the stock witnesses, run `mobcombat_stock1`, and by the goal-flow
  trace: `TargetGoal.canAttack:100` is dead code for `NearestAttackableTargetGoal`,
  trap 6). The home NBT precondition is stock-only (SmolMC drops all summon NBT
  except Motion, finding 5) and witnessed there by a `/data get` read-back; the
  SmolMC legs run the same behavior without the keys (documented fixture
  divergence) — both sides are expected GREEN.
- The stock-only `/attribute` pin in F4 is a documented fixture divergence (SmolMC
  lacks the command — finding 6); assertion bodies are identical on both backends.

## Coverage

| Mechanic | Vanilla source (`unz/net/minecraft/...`) | Tests | Boundaries / paths covered |
| --- | --- | --- | --- |
| F2 ignite roll gate | `world/entity/monster/zombie/Zombie.java:297-310` (`doHurtTarget`: result-gated, empty hand ∧ onFire ∧ `rand < eff·0.3`) | `burning_zombie_melee_hit_ignites_the_player_on_hard` / `_on_normal` / `_never_ignites_..._on_easy` (dual ×3) | per-hit probability band at the three fresh-world difficulties; victim-side fire damage + flag sync |
| F19 eff formula (fresh world) | `world/DifficultyInstance.java:41-59` + `server/level/ServerLevel.java:708-719` + `world/level/Level.java:683-685` | witnessed through the F2 rows: `(int)` truncation → 4 s / 2 s / **0 s** | HARD 2.25→4 s, NORMAL 1.5→2 s, EASY 0.75→**0 s (truncation-to-zero no-op)** — the first behavioral ASSERTION of the fresh-world formula (prior art: `edge_patrol_support.rs:34-43` derivation only) |
| F2 fire-damage cadence | `world/entity/Entity.java:582-592` (`%20==0` → 1.0 `on_fire`, self-caused ⇒ never difficulty-scaled via `Player.java:689-700`) | same rows: ≥4/≥2/0 deterministic per-episode counts + expiry bounds | exact counts 4 (80 ticks) / 2 (40 ticks) / 0; over-long-fire rejection |
| F2 ignite max-semantics | `Entity.java:685-694` (`igniteForSeconds` = floor(s·20); `if (remaining < ticks)`) | EASY row (zero-row determinism) + HARD/NORMAL refresh bounds | 0-second ignite is a guaranteed no-op |
| F2 fire flag channel | `Entity.java:603` `setSharedFlagOnFire`; `ChunkMap.TrackedEntity.updatePlayer` (self-skip) | HARD/NORMAL rows (ON observed; final OFF bounded and unconditional) | idx-0 bit-0x01 transitions on the victim's EntityData **as seen by a second tracking player** (a player's own flags are never delivered to itself — trap 11) |
| F4 reinforcement gate | `Zombie.java:246-295`: target ∧ HARD ∧ `rand < chance` ∧ `isSpawningMonsters`; 50-attempt positional search | `damaged_zombie_on_hard_spawns_a_reinforcement` (positive) + 5 negatives | integral-coordinate spawn signature (`:274` int `setPos`) vs natural half-integral (`NaturalSpawner.java:194-195,271`); y=64-only feasibility on the flat profile |
| F4 chance attribute | `Attributes.java:43` (default 0.0, range [0,1]); `Zombie.java:521-523` (`nextDouble()·0.1`); `SummonCommand.java:38-45` (NBT variant skips finalize) | positive row (pin 1.0 + `base get` read-back), `zero_reinforcement_chance_attribute_blocks_spawns` (pin 0.0) | attribute consumed at hurt time (0.0 blocks, 1.0 enables); leader-zombie RNG probe (0.625%) |
| F4 gamerule dependency (F19) | `ServerLevel.java:1924-1926` = `spawn_mobs ∧ spawn_monsters`; `GameRules.java:72-73` | `spawn_monsters_gamerule_blocks_reinforcements`, `spawn_mobs_gamerule_blocks_reinforcements` | both legs of the conjunction, deterministic negatives with landed-hit count == round budget as trigger evidence |
| F4 enum dependency (F19) | `Zombie.java:256` `getDifficulty() == HARD` (base enum, not `isHard()`) | `no_reinforcements_on_easy_...`, `no_reinforcements_on_normal_...` | EASY default (DedicatedServerProperties.java:125) + NORMAL via command; hard-only gate |
| F4 hurt entry | `ServerGamePacketListenerImpl.handleAttack:2080-2091` (3.0-block buffer, no aim check) → `Player.attack` → `Zombie.hurtServer`; per-row landed `player_attack` DamageEvents == round budget (positive trigger evidence) | all 6 rows (15 positive / 10 negative rounds × 11 ticks; window-clearing cadence `LivingEntity.java:1293-1307` + :472-473) | every round is a full-damage hurt (cooldown 20 → 9 ≤ 10); bare-hand ≈ 0.984/hit after ARMOR 2.0 — zombie survives the budget |
| F18 home load/save | `Mob.java:425-428,451-455` (`home_radius` int saved only when `hasHome()`, default −1; `home_pos` BlockPos int-array) | all 5 home rows (summon NBT fixture) | with/without the keys; stock legs witness the key with a `/data get entity … home_radius` read-back (`commands.data.entity.query`; `EntityDataAccessor.java:67-69,77-79`) |
| F18 acquisition is home-free | `Zombie.java:129` (`NearestAttackableTargetGoal(Player, mustSee)`); `NearestAttackableTargetGoal.canUse/findTarget` → `getNearestPlayer(TargetingConditions.forCombat())`; `TargetingConditions.test:75` → `Mob.canAttack:295-297` (no home); the strict-`<` gate `TargetGoal.canAttack:95-102` is invoked ONLY by `HurtByTargetGoal:54`/`OwnerHurtByTargetGoal:37` | rows A/B/C vs control D | player at dx=R+1 / dx=R exactly / dx=r±1 (r=2): the hit lands within 300 ticks (≥60 rolls at the 5-tick cadence, `Goal.java:52-54`); control D proves home-independence at the same distance |
| F18 retention ≠ leash | `TargetGoal.java:40-77` (no home re-check); `MeleeAttackGoal.java:56-78` (home only in the `followingTargetEvenIfNotSeen` branch, :65); `Zombie.java:125` (zombie built `trackTarget=false`); `MoveTowardsRestrictionGoal` not registered for zombies (`Blaze.java:48`, `Guardian.java:73`) | row E (`leaving_the_home_keeps_an_existing_engagement`) | engagement continues after the target exits the home (dx=3 → dx=6) |
| F1 mob-melee difficulty scaling | `Player.java:687-700` + `Mob.java:1493-1518` | **CITED**: `combat/edge_mobs_zombie.rs` (`zombie_first_hit` EASY 2.5 / NORMAL 3.0 / HARD 4.5 + swing + attribution), `combat/edge_mobs_skeleton.rs` (arrow scaling, `14−4·d` uncertainty, spawn-fixed interval), `entities/edge_proj3_stock.rs:977-990` | not re-pinned (dedup ruling below) |

## Source matrix (F19 core — full trace)

`DifficultyInstance.calculateDifficulty` (`world/DifficultyInstance.java:41-59`):

- PEACEFUL → 0.0 exactly (:43-45).
- else `scale = 0.75 + globalScale + localScale`, result `base.id · scale`:
  - `globalScale = clamp((totalGameTime − 72000)/1440000, 0, 1)·0.25` — `totalGameTime`
    is the OVERWORLD CLOCK totalTicks (`ServerLevel.java:708-719` →
    `Level.java:683-685` `getClockTimeTicks(WorldClocks.OVERWORLD)`), monotonic since
    world start and NOT the day time (`/time set` does not feed it). A fresh test
    world (a few hundred ticks) ⇒ globalScale = 0.
  - `localScale = clamp(localGameTime/3600000, 0, 1)·(hard?1:0.75) + clamp(moon·0.25, 0, globalScale)`;
    `localGameTime` = the chunk's inhabitedTime (`ServerLevel.java:712-716`); moon
    term clamped to `[0, globalScale]` = 0 on a fresh world; moon phase itself is
    time-derived (`MoonPhase.java: startTick = index·24000`; fresh world = FULL_MOON,
    brightness 1.0 `DimensionType.java:40`) but inert while globalScale = 0.
  - EASY halves localScale (:52-54) — inert at test scale.
- ⇒ **fresh-world effective difficulty = base.id · 0.75**: PEACEFUL 0, EASY 0.75,
  NORMAL 1.5, HARD 2.25 (the same derivation `edge_patrol_support.rs:34-43` recorded
  for `groupSize = ceil(eff)+1` = 2/3/4 and `mobs_deep.rs:1187-1188` for husk hunger
  `140·(int)eff`).
- `getSpecialMultiplier` (:35-37): eff < 2 → 0; > 4 → 1; else `(eff−2)/2` ⇒ fresh
  HARD 0.125, EASY/NORMAL 0. Consumers on a fresh world: equipment 0.15·mul
  (`Mob.java:1055`), zombie loot/break-doors/leader rolls (`Zombie.java:424,458,509`),
  follow-range bonus (`Zombie.java:503-507`) — all RNG-gated at ≤2% on a fresh world:
  NOT asserted here (weak observability; recorded as uncovered).
- `isHard()` (eff ≥ 3, :29-31) / `isHarderThan` (:33-35): consumers in this build are
  `Illusioner.java:251` and `PhantomSpawner.java:49` — neither summonable on SmolMC nor
  in this slice's stock scenes ⇒ uncovered (recorded).
- **Continuous ramp exclusion (derived):** globalScale > 0 requires the overworld
  clock > 72000 ticks (≈1 h of game time) and its maximum at 1 512 000 ticks; the
  local term needs up to 3 600 000 inhabited ticks. A bounded virtual-tick budget
  cannot reach either (stock `step_bulk` processes ~20 ticks/s of wall time) ⇒ the
  time-ramp and moon-phase legs are documented EXCLUSIONS, with the fresh-world
  floor (base·0.75) witnessed behaviorally by the F2 durations.
- Gamerule dependencies of the family: `isSpawningMonsters` = `spawn_mobs ∧
  spawn_monsters` (`ServerLevel.java:1924-1926`, `GameRules.java:72-73`) — witnessed
  by the two F4 negatives; `mob_griefing` (`GameRules.java:56`) — CITED
  (`edge_ai_goals2_*`, `edge_drops2_griefing` D17); existence/default/roundtrip of all
  three — CITED (`world/gamerules_catalog.rs`).

## Dedup (cite, never re-pin)

| Out-of-scope surface | Owner / existing coverage | This slice |
| --- | --- | --- |
| F1 mob-melee difficulty scaling (EASY 2.5 / NORMAL 3.0 / HARD 4.5; swing; attribution; interval) | `combat/edge_mobs_zombie.rs` | cited only |
| Skeleton arrow difficulty scaling + uncertainty `14−4·d` + spawn-fixed interval | `combat/edge_mobs_skeleton.rs` | cited only |
| `Player.hurtServer` EASY-scaling pin note (mob_projectile) | `entities/edge_proj3_stock.rs:977-990` | cited only |
| F9 undead sun-burn + fire immunity | `entities/ai.rs` `zombie_and_skeleton_burn_in_direct_daylight` (gate-2 load-flake this cycle, root-caused, NOT a coverage gap), `entities/lifecycle_deep.rs:854` `cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage` (baseline FAILED — save-data path read only), `entities/attributes_matrix.rs:377-386` | cited only |
| F17 mob item pickup (`Mob.aiStep:505-534`) | `entities/edge_drops2_griefing.rs` D18 (integrated) | cited only |
| F3 zombie→villager conversion (NORMAL 50% / HARD 100%, `Zombie.java:385-397`) | `entities/edge_conv_*`, `entities/vehicles_villagers.rs:539` | cited only — no villager in any scene here |
| C18/C19 zombie door breaking (HARD predicate `Zombie.java:92-95`, mobGriefing gate) | `entities/edge_ai_goals2_*` (integrated) | cited only |
| Peaceful: hostile-summon rejection / peaceful despawn | `world/commands_deep.rs:555-588`, `entities/edge_spawn_summon.rs:182`, B10 despawn family | cited only |
| Gamerule catalog existence/default/roundtrip; ChangeDifficulty persistence | `world/gamerules_catalog.rs`, `world/edge_wres_rst_level.rs`, `world/edge_dims_level.rs` | cited only |
| Attribute registry rows incl. `spawn_reinforcements` default 0.0 / non-syncable | `entities/attr_base_*` (A12/A13 family) | cited only — this slice consumes the attribute, never re-pins its wire row |
| Player-side combat pipeline (`/damage` grammar, PvP, attack reach) | combat shard (139 files) | attack packets used strictly as the F4 trigger fixture; reach/grammar not re-asserted |
| F5-F16 (husk/stray/creeper-matrix/skeleton-AI/blaze/enderman/slime/spider/golem/drowned) | separate mob-mechanic rows / later `edge_tax_*` type-axis slices | out of scope by the ledger |

## Defects

Confirmed by the SmolMC shard (run `mobcombat_smol3`, 2026-12-13; all tests
remain **gate-1 validated** — automated review only):

- **ENT-edge_mobcombat-01 (MISSING) — F2 zombie ignite-on-hit absent on
  SmolMC.** `burning_zombie_melee_hit_ignites_the_player_on_hard` /
  `_on_normal` fail at the episode-count assertion with zero `on_fire`
  DamageEvents while the first-hit anchor proves the trigger fired (4 / 3
  hits). The reachable path is fully proven in-scenario: zombie summonable,
  `/difficulty` consumed, fire-aspect ignite works elsewhere
  (`edge_drops2_smelt.rs` S3), resistance amp 3 keeps the victim's `hurtServer`
  true. Vanilla contract: `Zombie.doHurtTarget:297-310` rolls
  `rand < eff·0.3` per successful hit and calls `igniteForSeconds`
  (`Entity.java:685-694`). EASY's deterministic-zero row is GREEN on both
  sides (truncation no-op matches vacuously).
  **SmolMC-leg false-negative disclosure (RES-2):** the SmolMC leg burns
  only 80 ticks (fire-aspect, ~4 roll opportunities), so its P(no ignite)
  ~ 0.325^4 ~ 1.1% — NOT the stock-derived 1.3e-5 (`ignite.rs:70-73`,
  which assumes the 240-tick stock burn, ~10 opportunities). The MISSING
  classification does not rest on this bound: stock GREEN + proven trigger
  + grep-absence of the roll carry it.
- **ENT-edge_mobcombat-02 (MISSING) — F4 reinforcements absent on SmolMC.**
  `damaged_zombie_on_hard_spawns_a_reinforcement` fails at the
  `!adds.is_empty()` assertion: 15 landed bare-hand melee hits (each a
  proven full-damage `hurtServer` entry) produced ZERO integral-coordinate
  zombie AddEntities. Zero production `reinforce` hits exist. Vanilla
  contract: `Zombie.hurtServer:256-295` (target ∧ HARD ∧ chance roll ∧
  `isSpawningMonsters` → 50-attempt positional search, integral `setPos`
  :267-274). The five negative rows are GREEN on SmolMC (no code to violate;
  their trigger evidence — landed-hit counts + acquisition — still asserts).
  **Confounded-positive-row disclosure (RES-1):** the SmolMC positive row's
  chance stays at the registry default 0.0 (SmolMC lacks `/attribute`; the
  1.0 pin is stock-only, `reinforce.rs:46/147`). With chance=0.0,
  `rand < 0.0` is never true, so even correct vanilla would spawn no
  reinforcement — the row's `!adds.is_empty()` RED cannot by itself
  distinguish MISSING from correct-but-chance-0.0. ENT-02 therefore rests
  on the grep-verified source-level absence of any reinforcement mechanics
  (zero `reinforce`/`SPAWN_REINFORCEMENTS` hits in `crates/sessions/src`),
  not on this row; the m07 mutant (9 integral-coordinate reinforcements at
  chance=1.0) confirms stock-side power.
- **F18 expectation correction (superseded run):** the first design encoded
  "home gates acquisition" (rows A/B/C phase-1 zero-assertions). The stock
  witnesses refuted it (`mobcombat_stock1`: A/B/C phase-1 failed with 3/4/5
  hits — A=3 `stock1.log:595`, B=4 `:59`, C=5 `:1109` (the '6' belongs to the separate smol3 SmolMC setup-mask run, `smol3.log:65`); the zombie attacked from outside the home) and the goal-flow trace
  (trap 6) shows the gate is dead code for `NearestAttackableTargetGoal`.
  The rows were REDESIGNED to pin the actual 26.3 contract (home-free
  acquisition + retention + stock-only `/data` read-back precondition);
  the smol3 home reds and stock1 home failures are recorded as the discovery
  evidence, superseded by the post-redesign runs (smol5/stock2).
- **Fixture divergences (documented, not defects):** F4's chance pin is
  stock-only (`/attribute`; SmolMC lacks the handler — the committed
  `world::commands_matrix::attribute_base_*` reds are the MISSING family);
  the SmolMC default-kit IronSword (`inventory.rs:208-217`) is cleared per
  row (trap 13) so both backends run the bare-hand survival arithmetic.

## Traps found while tracing

1. **26.3 gamerule ids ≠ ledger ids.** The task/ledger names `doMobSpawning` /
   `spawningReinforcements` do not exist in 26.3: `GameRules.java:72-73` registers
   `spawn_mobs` / `spawn_monsters`, and `ServerLevel.isSpawningMonsters:1924-1926`
   consumes the conjunction. Source wins; the mapping is recorded here.
2. **The NBT summon variant skips `finalizeSpawn`** (`SummonCommand.java:38-45`,
   `finalize=false`): a `{Fire:…}`-style NBT zombie therefore has EMPTY hands by
   construction (the F2 gate's `getMainHandItem().isEmpty()` leg is fixture-guaranteed
   on stock), and `randomizeReinforcementsChance` never runs (chance stays at the
   registry default 0.0) — F4 must summon WITHOUT NBT (or pin) or the chance roll is
   `rand < 0.0`, never true.
3. **`(int)` truncation makes EASY a zero-row, not a weak row.** eff 0.75 →
   `(int)0.75 = 0` → `igniteForSeconds(0.0)` → `igniteForTicks(0)` →
   `if (remaining < 0)` never fires (`Entity.java:689-693`): the EASY roll (p=0.225)
   is wire-invisible BY SOURCE. The EASY row is deterministic, not RNG-weak.
4. **Reinforcement coordinates are integral; natural spawns are half-integral.**
   `Zombie.java:267-274` builds int candidates (`Mth.floor` + `Mth.nextInt(7,40)·
   Mth.nextInt(-1,1)`, both inclusive — `Mth.java:140-142`) and `setPos((double) xt, …)`;
   `NaturalSpawner.java:194-195,271` always places at `x+0.5, z+0.5`. That signature
   is what makes the positive row attributable in a `natural: true` scene (the gate
   requires the spawn gamerules at defaults).
5. **Flat-profile y-feasibility of the 50 attempts.** Candidate y = 64 + {0} ∪ ±[7,40]
   = {64} ∪ [24,57] ∪ [71,104]; only y=64 has ground (grass y63) with empty position+above
   (`SpawnPlacementTypes.ON_GROUND:28-40`) — the void below bedrock (y<60) and open air
   above fail. Night light chain: SKY-layer `15 > rand(32)` passes P=17/32; block-light
   limit 0 (`overworld.json monster_spawn_block_light_limit`) passes on open surface;
   raw brightness `max(0, 15 − skyDarken 11) = 4` (`Level.java:524`; night SKY_LIGHT_LEVEL
   4.0 = 15·0.26667, `Timelines.java:30,61-63`) passes `≤ uniform[0,7]` with P=1/2.
6. **The home gate is DEAD CODE for a zombie's proactive acquisition — the first
   design of this slice got it wrong.** `TargetGoal.canAttack(target, conditions):95-102`
   carries the strict-`<` `isWithinHome` gate (:100), but its only callers are the
   retaliation goals (`HurtByTargetGoal.java:54`, `OwnerHurtByTargetGoal.java:37`).
   The zombie's player goal (`NearestAttackableTargetGoal`, `Zombie.java:129`) goes
   `canUse → findTarget → getNearestPlayer(TargetingConditions.forCombat())` and
   `TargetingConditions.test:75` checks only `Mob.canAttack:295-297` — never home.
   With `universal_anger` default FALSE (`GameRules.java:82`) the retaliation gate
   IS reachable for player attackers, but observable only against a
   line-of-sight-blocked player (a proactive-visible player is acquired anyway).
   Empirical proof: the first design's stock witnesses (run `mobcombat_stock1`,
   rows A/B/C phase-1) — the zombie attacked from OUTSIDE the home (3/4/5 hits).
   Retention is likewise home-free: `MeleeAttackGoal.canContinueToUse:63-66` checks
   home only in the `followingTargetEvenIfNotSeen` branch and the zombie is built
   `trackTarget=false` (`Zombie.java:125`). The redesigned rows pin the real
   contract (acquisition home-free + retention) and keep the boundary geometry so
   a future implementation that WIRES the gate into acquisition would fail them.
7. **SmolMC command selectors resolve against PLAYERS ONLY** — `commands/selector.rs:1-8`
    ("SmolMC keeps no selectable non-player entity directory for commands yet"), so
    the first F4 design (`/damage @e[type=minecraft:zombie,...] 0.1`, stock-uniform by
    `DamageCommand.java:27-46`) is unconstructible on SmolMC (observed
    `argument.entity.notfound.entity`, run mobcombat_smol1). The shipped trigger is
    player melee hits: backend-uniform, each landed hit is a `hurtServer` entry whose
    DamageSource `cause` IS the player — a LivingEntity — which satisfies the gate's
    `source.getEntity() instanceof LivingEntity` target fallback (`Zombie.java:250-253`)
    even before acquisition; every row still waits for the first zombie melee hit
    (in-scenario positive evidence of the acquired `target != null` path).
8. **Resistance must stay > 0 for F2.** The ignite roll runs only when
   `super.doHurtTarget` returned true — a fully-nullifying resistance (amp ≥ 4… i.e.
   absorb 25) would make `hurtServer` return false and silently suppress the roll.
   Amp 3 (×0.2 → 0.9 per HARD hit) keeps the trigger alive while the player survives.
9. **Leader-zombie RNG vs the 0.0 pin.** `handleAttributes:508-517` (roll
   `specialMul·0.05` = 0.625% on fresh HARD) adds a PERMANENT +[0.5,0.75) chance
   modifier that `base set 0.0` does not remove — the R6 row probes the zombie's first
   synced health (> 20 ⇒ leader ⇒ documented re-run) instead of assuming.
10. **The damage-cooldown window is the cadence contract.** `LivingEntity`
    (:1293-1307) suppresses `damage <= lastHurt` while `damageCooldownTime > 10`
    (decremented every tick for non-players, :472-473) and even the
    `damage > lastHurt` differential path broadcasts NO DamageEvent
    (`tookFullDamage = false`); the 11-tick round gap guarantees `cooldown == 9 ≤ 10`
    → every round takes the full-damage + broadcast path (the only entry into the
    reinforcement block, and the only source of the landed-event counts). Mutant m04
    (gap 11→2) collapses the landed count to 1 and is judged on the R1 witness.
11. **A player's own shared flags are NEVER delivered to that player.**
    `ChunkMap.TrackedEntity.updatePlayer` starts with `if (player != this.entity)`,
    and a player's own vitals ride the dedicated `ClientboundSetHealthPacket`
    (`ServerPlayer.java:775`, `generated/ids.rs:182` SET_HEALTH 0x6a — the packet
    exists in 26.3). The victim's fire-flag transitions (idx 0 bit 0x01) are only
    observable through a SECOND tracking player — the F2 rows join an observer at
    (−8.5, 64, 0.5) (9 blocks: the nearest-target rule keeps the zombie on the
    victim at 3 blocks). The zombie's OWN flag precondition is read from the
    victim's stream (zombie ≠ victim ⇒ normal tracking).
12. **Stock-only victim health insurance.** F4 reinforcements ADD attackers and
    the F2 NORMAL window (~520 ticks) approaches 20 HP against one HARD zombie;
    the stock legs therefore raise `max_health` base to 10000 (`/attribute` —
    `setAttributeBase` stores the raw value, `AttributeCommand.java:149-155`;
    the effective max clamps to the attribute range 1024 on read,
    `Attributes.java:34` + `RangedAttribute.sanitizeValue`) and refill with one
    `instant_health` (amplifier 10 ⇒ `4 << 10 = 4096` heal,
    `HealOrHarmMobEffect.applyInstantaneousEffect` — fills to the clamped max;
    assertion-invisible — no row asserts a player health VALUE). SmolMC has no
    `/attribute`, but its exposure is bounded (single attacker, ≤18.9 damage
    over the longest SmolMC window) — documented.
13. **SmolMC rig players join with a DEFAULT KIT.**
    `Inventory::default` (`crates/sessions/src/inventory.rs:208-217`) places an
    `IronSword` in the main hand (`slots[36]`, `selected=0` ⇒ `main()`) and a
    `DiamondSword` at slot 9 — every rig player hits for 6.0 base (5.904 after
    the zombie's ARMOR 2.0; the sword sweep + `base_attack_speed −2.4`
    modifier confirm the weapon) instead of the bare-hand 0.984 the F4
    survival arithmetic assumes. Observed: the F4 loop's own rounds killed the
    zombie by round 4 (run mobcombat_smol2diag2 diagnostic dump). Fix: every
    F4 row runs `/clear` first (`edge_drops_support::clear` — backend-uniform;
    stock players are already empty and reply `clear.failed.single`, which the
    helper accepts). The ignite/home rows are unaffected (the ignite SmolMC
    leg already clears via `equip_enchanted` → `clear`; the home rows never
    have the player attack).

14. **A second client is a targeting competitor — stock players spawn at
    HOME.** The reference-server world spawn is (0.5, 64.0, 0.5) (= `HOME`;
    login-line witness `harness/stock.rs:1522`). The F2 rows join an
    observer for the flag channel BEFORE the scene; while the observer still
    sat at spawn, EVERY acquisition roll (5-tick cadence, `Goal.java:52-54`)
    inside the 2-tick precondition window faced a PERFECT distance tie with
    the victim — and `getNearestPlayer` keeps the first-found best, so the
    join-order tie-break handed the zombie to the OBSERVER (observed: the
    hard/normal first-hit timeouts of run `mobcombat_stock1`; EASY passed
    only because no roll fired in the window, P ≈ 36%/row). Fix: the
    observer moves to its final post (−8.5, 64, 0.5) IMMEDIATELY after
    joining — 12 blocks from the zombie vs the victim's 3 (strictly
    nearest) and 9 blocks from the victim (tracking intact). Any future
    multi-client scenario must place every non-target player outside the
    subject's follow range (35) or outside tie distance BEFORE the summon.

    The first fix attempt hit the SECOND layer (run `mobcombat_stock2` — all
    three ignite rows died at an ENV panic): `move_player`'s stock path is
    tp + `tick step 1`, and **`tick step` is rejected before `tick freeze`**
    ("Unable to step the game - the game must be frozen first", console
    echo never arrives → the harness's 20 s step-timeout panics). The
    observer's pre-scene move must use the no-step primitive `place`
    (`edge_drops_support::place` — tp + quiet + a matching client position
    packet; the same primitive loot2's `approach` builds on), which works
    pre-freeze. Methodology: any stock move outside the frozen regime needs
    `place`/`approach`, never `move_player`/`Backend::move_player`.

## Open questions

1. Does stock send the player's OWN EntityData idx-0 (shared flags) to that player
   promptly (health idx 9 demonstrably flows — the harness reads it)? The F2 rows
   assert the flag channel as a supplementary witness; if the first stock run shows
   the channel absent for the self-player, the assertions get revised to the
   damage-event window only (documented revision, never weakened silently).
2. Measured per-hurt reinforcement probability vs the ≈0.87-0.92 source-derived
   estimate (the light/geometry chain has three RNG factors per attempt); the stock
   run is the witness — a miss triggers a documented re-run, not a weakened window.
3. SmolMC row-E behavior: whether its zombie keeps engaging after the player exits
   the (ignored) home — if it fails, the failure is inherited by ENT-edge_targets-02
   (no retention state) and cited, not re-pinned.

## Not yet covered (investigated or known, no test)

- F19 continuous legs: global-time ramp (>72000 ticks), local inhabited-time ramp
  (up to 3.6M), moon-phase modulation — EXCLUDED with derivation (bounded-tick
  budget; see Source matrix).
- F19 `getSpecialMultiplier` consumers on a fresh world (equipment 0.15·mul,
  canBreakDoors 0.1·mul, loot 0.55·mul, leader 0.05·mul, follow-range bonus): all
  RNG-gated ≤2% per spawn — weak observability, recorded, not asserted.
- F19 `isHard()`/`isHarderThan` consumers (Illusioner, PhantomSpawner): not in this
  family's reachable surface.
- F4 charge modifiers (caller −0.05/hurt, callee −0.05): non-syncable attributes
  (`Attributes.java:43`) — not wire-observable; behaviorally visible only through
  later hurt probabilities (RNG-flooded) — recorded, not asserted.
- F4 reinforcement baby/jockey rolls (5%): kind- and coordinate-invariant; not
  separately asserted.
- F2 empty-hand leg negative (a WEAPON-armed burning zombie must NOT ignite):
  stock equipment rolls are RNG (5%/1% `Zombie.java:355`) and SmolMC has no
  equipment concept — an armed-burning-zombie fixture is not constructible on
  either backend without NBT equipment support (SmolMC: masked; stock: NBT
  `HandItems` summon was not exercised by this slice) — recorded as a gap, not
  faked.
- F18 `setHomeTo` runtime mutation (breeding/offspring path) and `clearHome`:
  no command-reachable setter besides summon NBT in this build's test surface.
- F18 retaliation gate (`HurtByTargetGoal:54` → `TargetGoal.canAttack:100`,
  the ONLY live home effect on zombies; `universal_anger` default false):
  observable only against a line-of-sight-BLOCKED attacker (a visible player
  is proactively acquired regardless) — requires a wall/terrain fixture and
  careful unseen-memory timing (`TargetGoal.unseenMemoryTicks=60`), outside
  this slice's no-terrain-edit constraint. Recorded as a gap, not faked.

## Negative / mutation validation evidence

Throwaway copy `ent-mobcombat-mut` (rsync of the final working tree, `target/`
excluded); judged on STOCK witnesses single-threaded per the drops2/ride2
table pattern (`mobcombat_mut_table.py` apply/judge/restore, `mobcombat_mut.sh`
wrapper; verdicts append-only in `mobcombat_mut_table.txt`, logs
`mobcombat_mut_m*.log`). Every needle verified against the actual assertion
text before the round; the judge's NO-TEST-MATCH guard (ran≠1 → INVALID, never
SURVIVED) caught two table bugs mid-round — both recorded append-only:

1. First chain: the filter prefix omitted the FILE submodule
   (`edge_mobcombat::stock::` instead of `edge_mobcombat_ignite::stock::` …)
   → m01 `INVALID-NO-TEST-RAN(0)`; filters fixed per-module, chain relaunched.
2. m06 first attempt: the replacement text embedded the anchor as a substring
   (`...is_empty() && false` contains `...is_empty()`) → the apply post-check
   (old×0) correctly refused (`ANCHOR-POSTCHECK-FAILED`, auto-restore); the
   anchor was re-cut to `...len() > 9999` (never matches, no substring
   conflict) → rerun KILLED.

| Mutant | Family | Mutation | Judge (stock witness) | Verdict |
| --- | --- | --- | --- | --- |
| m01 | F2 HARD duration bound | ignite.rs Row::Hard bound 65→30 | ignite `_on_hard` | **SURVIVED ×2** (r2+r3 — documented RNG dependence, below) |
| m02 | F2 EASY truncation | zero-row inverted to expect ≥1 event | ignite `_never_..._on_easy` | KILLED |
| m03 | F4 coordinate signature | support y filter 64.0→63.0 | reinforce R1 | KILLED |
| m04 | F4 cadence | support ROUND_GAP_TICKS 11→2 | reinforce R1 | KILLED |
| m05 | F18 acquisition window | home WINDOW 300→20 | home A | KILLED |
| m06 | F18 retention | home E continuation predicate never matches | home E | KILLED |
| m07 | F4 attribute consumption | reinforce ChanceZero pin 0.0→1.0 | reinforce R6 | KILLED |

**m01 survivor analysis (documented, re-run used):** the mutant tightens the
late-event bound to expiry+30; it trips only when an ignite episode lands in
the LAST ~30 ticks of the zombie's 240-tick burn (episode ticks are
ignition+{0,20,40,60}; kill ⟺ ignition > expiry−30). The scene's hit cadence
is AI-driven (walk + attack cooldown + per-hit roll p=0.675), so the kill is
RNG-gated — both runs happened to have no late ignition. The ASSERTION itself
is source-verified correct with margin: the latest possible ignition is
expiry+1 (the roll requires `isOnFire`), so the latest episode tick is
expiry+61 < expiry+65 (the shipped bound). The protocol's single documented
re-run was used; no further re-runs. Deterministic duration coverage for the
F2 family comes from m02 (KILLED) plus the episode-count assertions
(≥4/≥2 deterministic given any ignition).

## Run results

Append-only logs in local log/artifact (`mobcombat_*.log`) (working copy
`${VL_WORK_DIR:-/tmp/vl-work}/ent-mobcombat`, base main `72d9a8e`). All results
remain **gate-1 validated** (automated review).

### SmolMC shard — intermediate run `mobcombat_smol3` (rc=101: 8 passed / 6 failed /
### 14 ignored; 6.56 s, `--test-threads=4`)

| Test (SmolMC leg) | Result | Assertion point / class |
| --- | --- | --- |
| ignite `_on_hard` | RED | on-fire episode count 0 (anchor 4) — **ENT-edge_mobcombat-01 MISSING** |
| ignite `_on_normal` | RED | on-fire episode count 0 (anchor 3) — **ENT-edge_mobcombat-01 MISSING** |
| ignite `_never_..._on_easy` | GREEN | deterministic zero on both sides |
| reinforce `damaged_zombie_on_hard_...` | RED | 15/15 landed hits, zero integral adds — **ENT-edge_mobcombat-02 MISSING** |
| reinforce `no_reinforcements_on_easy_..._ten_hits` | GREEN | landed==10 ∧ zero adds (vacuous on SmolMC, trigger asserted) |
| reinforce `no_reinforcements_on_normal_..._ten_hits` | GREEN | same |
| reinforce `spawn_monsters_gamerule_blocks_...` | GREEN | same |
| reinforce `spawn_mobs_gamerule_blocks_...` | GREEN | same |
| reinforce `zero_reinforcement_chance_attribute_blocks_spawns` | GREEN | same |
| home `home_radius_five_gates_...` (A) | RED | phase-1 zero-attack: got 4 — **SETUP MASK** (home NBT ignored) |
| home `home_radius_boundary_...` (B) | RED | phase-1: got 4 — **SETUP MASK** |
| home `home_radius_two_excludes_...` (C) | RED | phase-1: got 6 — **SETUP MASK** |
| home `mob_without_home_radius_...` (D) | GREEN | control at dx6 unrestricted |
| home `leaving_the_home_keeps_...` (E) | GREEN | retention ≠ leash |

### Diagnostic history (same slice, superseded runs kept for the record)

- `mobcombat_smol1` (rc=101, 11F/6G): the first `/damage`-trigger design died
  at `argument.entity.notfound.entity` on all six F4 rows — SmolMC command
  selectors resolve against PLAYERS ONLY (`commands/selector.rs:1-8`); led to
  the melee-trigger redesign.
- `mobcombat_smol2` (rc=101, 3G/11R): the melee redesign died at the loop's
  tracked-position precondition on all six rows.
- `mobcombat_smol2diag` / `mobcombat_smol2diag2` (rc=101): diagnostic dumps
  (the first dump attempt hit the harness deadlock guard — `events_since`
  inside a live `st` guard; restructured). diag2's dump identified the
  **default-kit IronSword** (`inventory.rs:208-217`): the rig player hit for
  5.904/round (6.0 base × 0.984 armor factor; sweep + attack-speed −2.4
  modifier confirm the weapon) and killed the zombie by round 4. Fixed with
  `/clear` (trap 13) → `mobcombat_build5` green → smol3 as above.

### SmolMC shard — FINAL run `mobcombat_smol5` (rc=101: 11 passed / 3 failed /
### 14 ignored; 6.09 s, `--test-threads=4`) — post F18 redesign + observer fix
### (`mobcombat_build7` green)

| Test (SmolMC leg) | Result | Assertion point / class |
| --- | --- | --- |
| ignite `_on_hard` | RED | on-fire episode count 0 (trigger fired) — **ENT-edge_mobcombat-01 MISSING** |
| ignite `_on_normal` | RED | on-fire episode count 0 (trigger fired) — **ENT-edge_mobcombat-01 MISSING** |
| ignite `_never_..._on_easy` | GREEN | deterministic zero on both sides |
| reinforce `damaged_zombie_on_hard_...` | RED | landed==15 proven, zero integral adds — **ENT-edge_mobcombat-02 MISSING** |
| reinforce R2–R6 (5 negatives) | GREEN | landed==budget ∧ zero adds (vacuous on SmolMC, trigger asserted) |
| home A `home_radius_five_does_not_gate_acquisition_at_six_blocks` | GREEN | home-free acquisition contract (trap 6) — matches SmolMC's NBT-free behavior |
| home B `home_radius_boundary_at_exactly_the_radius_still_acquires` | GREEN | dx=R exactly still acquired |
| home C `home_radius_two_acquires_at_the_adjacent_block_distance` | GREEN | r=2 point-blank acquired |
| home D `mob_without_home_radius_is_unrestricted_at_six_blocks` | GREEN | control identical to A |
| home E `leaving_the_home_keeps_an_existing_engagement` | GREEN | retention ≠ leash |

The three remaining reds are the designed parity-MISSING failures
(ENT-edge_mobcombat-01/02); the six smol3 home reds converted to GREEN
because the redesigned rows pin behavior SmolMC already exhibits (home-free
acquisition) — the home NBT fixture is stock-only-witnessed (read-back), so
the SmolMC legs are no longer setup masks.

`mobcombat_smol6` (post observer-`place` fix, `mobcombat_build8` green)
reproduced this classification exactly: **11 passed / 3 failed** — the
place primitive is a no-op change on SmolMC (its SmolMC branch IS
`move_player`). smol5/smol6 are the final SmolMC evidence.

### Stock witnesses — run `mobcombat_stock1` (rc=101: 9 passed / 5 failed;
### 720.61 s, `--test-threads=2`, `VL_REFERENCE_ROOT` = main root)

| Test (stock leg) | Result | Meaning |
| --- | --- | --- |
| ignite `_on_hard` / `_on_normal` | RED | **first-hit wait TIMEOUT** — the observer (join-order tie-break at the shared spawn, trap 14) locked the zombie; fixture bug, NOT a vanilla violation — fixed by moving the observer before the summon (superseded by the post-fix stock run) |
| ignite `_never_..._on_easy` | GREEN | deterministic zero confirmed on stock |
| reinforce R1 `damaged_zombie_on_hard_...` | GREEN | **reinforcements empirically materialize on stock** — integral-coordinate y=64.0 AddEntity, pinned 1.0 chance, HARD gate |
| reinforce R2–R6 (5 negatives) | GREEN | landed==budget + zero adds on every gated leg (enum ×2, gamerule ×2, attribute pin) |
| home A/B/C | RED | **first design's acquisition-gate expectation refuted** (trap 6 — the gate is dead code for `NearestAttackableTargetGoal`; the zombie attacked from outside the home, 3/4/5 hits) — rows REDESIGNED (superseded by the post-redesign stock run) |
| home D/E | GREEN | no-home control attacks at dx=6; retention continues after exit |

Two discovery runs paid for themselves here: stock1's home failures forced
the goal-flow trace that found the dead-code gate (trap 6), and its ignite
timeouts forced the spawn-position check that found the observer tie-hijack
(trap 14).

### Stock witnesses — run `mobcombat_stock2` (rc=101: 11 passed / 3 failed;
### 434.44 s, `--test-threads=2`) — post F18 redesign, observer pre-move via
### `move_player`

| Group | Result | Meaning |
| --- | --- | --- |
| home A–E (5, redesigned + `/data` read-back) | GREEN | **home-free acquisition + retention contract confirmed on stock**, with the summon-NBT precondition witnessed per row |
| reinforce R1–R6 (6) | GREEN | stock1's reinforcements result reproduced on the final tree |
| ignite `_on_hard` / `_on_normal` / `_never_..._on_easy` | RED (ENV) | **not test logic**: the observer's PRE-scene `move_player` ran `tick step 1` before `tick freeze` — "Unable to step the game - the game must be frozen first" (console echo never arrived → the harness's 20 s step-timeout ENV panic; trap 14 second layer). Fixed by switching the pre-scene observer move to the no-step `place` primitive (superseded by the post-fix stock run) |

The 11 GREENs are the final stock evidence for home (5) and reinforce (6) —
their code is unchanged since stock2, so no full-shard rerun is needed for
them; the ignite module gets its own post-fix stock run.

### Stock witnesses — run `mobcombat_stock3` (rc=0: 3 passed / 0 failed;
### 395.62 s, `--test-threads=2`) — ignite module on the final tree
### (observer pre-move via `place`)

| Test (stock leg) | Result | Meaning |
| --- | --- | --- |
| ignite `_on_hard` | GREEN | ≥4 on_fire events + flag ON/OFF channel confirmed on stock (the observer channel had never been exercised before this run) |
| ignite `_on_normal` | GREEN | ≥2 on_fire events + flag channel |
| ignite `_never_..._on_easy` | GREEN | deterministic zero (no on_fire events, no flag ON) |

**Stock evidence is complete: 14/14 witnesses green** — stock2 (home ×5 +
reinforce ×6, code unchanged since) + stock3 (ignite ×3, post-fix).

## Harness issues and requests

(none blocking — the slice uses only existing harness surfaces: `Backend::{join,
freeze, tick, until, move_player, quiet}`, `edge_spawn_support::{setup, ok, summon,
wait_events, dual}`, `edge_loot2_support::equip_enchanted`, `edge_drops_support::clear`,
`Cb::DamageEvent`, `Cb::EntityData`, `Cb::AddEntity`. One methodology note recorded
as trap-adjacent: the deadlock guard (harness/mod.rs:108-117) fires correctly when a
panic message calls `events_since` while a `st` guard is alive — diagnostic dumps must
read events AFTER the guard's scope.)
