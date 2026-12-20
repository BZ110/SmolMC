# Entities edge slice `edge_tax_small_animals` — TYPE-AXIS SMALL-ANIMALS family: cat collar dye/sit-toggle matrix + collar NBT-load matrix (ByIdMap ZERO) + beg-for-food 100-tick cadence + tame gate + same-level-bed not-a-lying-target negative (stock scan refutation); ocelot trusting NBT flag; fox trusted-list wire matrix + spawn-egg trust offspring + berry-breeding trust/variant inheritance; bee sting full contract (stinger/poison/flags/anger) + difficulty poison legs + anger/nectar flag wire matrix; killer-rabbit attribute/name contract + console matrix + engagement damage/hop cycle + brown-rabbit no-attack control

Slice: **edge_tax_small_animals** (entities E-family; entity-type-taxonomy
scout gap row "cat variant/collar/gift; fox trust/prey/sleep; bee
nectar/pollinate/sting; rabbit killer/variant" —
`COVERAGE_ENTITIES.md` §ENTITY-TYPE TAXONOMY scout). Mode:
EXPAND/TESTS-ONLY (no production, no shared-harness, no existing-test
edits). Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-tax-small-animals` (created from the main
checkout via `scripts/vanilla_likeness/isolated_copy.sh
ent-tax-small-animals` at base `44f12b1`; the copy was NOT refreshed over
unrecovered work). Staging:
local staging directory (manifest
`edge_tax_small_animals_staging.sha`, patch
`edge_tax_small_animals_registration.patch`). All tests are
**Gate-1 validated — INTEGRATED in `de79a81` (automated review, 2026-12-13; fresh non-author sessions; NOT independent human review).** The full arc: gate-1 ACCEPT_WITH_RESIDUALS (blocking EMPTY; contracts independently re-derived from unz/ behind a phase-1 firewall; wire-index system, S-C4 scan math, ByIdMap.ZERO, poison lattice, mask census all verified; dedup grep-verified incl. rabbit among attr_base's 84 masked species) -> fix round r1 (D-1..D-7; the author's unz-first verification escalated three sites to COMPILED message strings — D-3/D-4/D-7 — with conditions proven byte-identical + confirmation re-runs S-C3/S-F3/S-R2 green, found the old D-7 "10-tick" constant itself wrong — `adjustedTickDelay(20)` real, `requiresUpdateEveryTick()` -> no halving — and swept 3 extra bee.rs D-6 sites beyond the validator's list) -> r1 re-audit CORRECTIONS-ACCEPTED (six-point NO: no constant/assertion/logic/scenario changed; bee.rs expansion LEGITIMATE) -> r2 sibling sweep (D-8 + 4 same-defect-family cadence sites, batch-fixed in one round; untouched-list independently verified) -> r2 re-audit VALIDATED (blocking EMPTY) -> R2-F1 packet item (2 missing proof-log hunks; root cause disclosed: per-tuple reverse-apply + per-file overwrite — display-only) -> confirmation CLOSED, GO. **Gate-2 EXACT**: compile rc=0; slice **1 passed / 15 failed / 15 ignored** rc=101 (unit + 15 uniform `commands.summon.failed` SETUP masks + 15 ignored stock); entities namespace **163 / 667 / 545 == predicted exactly** (no inherited flip; `zombie_and_skeleton` + `lifecycle mob_death` still ok). Gate-3 stock 15/15 green (run 3 authoritative 311.48s). Gate-4 mutations 26/26 KILLED (m03 two-round stale-needle episode disclosed/fixed/re-run; coordinator AST anchor verification 26/26, twice independently). See the revision trail at the end.

Files (all new; registered by APPENDING to the copy's
`entities/mod.rs` — rustfmt-alphabetical block):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_small_animals_support.rs`
  (helpers + the wire-shape/mechanism inventory; 1 pure unit test —
  `edge_tax_small_animals_trusted_nbt_shape`, the fox `Trusted` SNBT list
  layout self-check against `EntityReference.codec()` = `UUIDUtil.CODEC`
  int-array semantics)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_small_animals_cat.rs`
  (5 dual scenarios — S-C1 collar dye/sit-toggle matrix, S-C2 collar NBT
  load matrix incl. the ZERO-strategy out-of-range rows, S-C3 beg-for-food
  cadence + tame gate, S-C4 same-level-bed not-a-lying-target negative, S-C5 ocelot
  trusting NBT flag)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_small_animals_fox.rs`
  (3 dual scenarios — S-F1 trusted-list wire matrix, S-F2 spawn-egg trust
  offspring, S-F3 berry-breeding trust/variant inheritance)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_small_animals_bee.rs`
  (3 dual scenarios — S-B1 sting full contract NORMAL, S-B2 difficulty
  poison/damage legs EASY+HARD, S-B3 anger/nectar flag wire matrix)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_small_animals_rabbit.rs`
  (4 dual scenarios — S-R1 killer attribute/name wire contract, S-R1b
  killer console attribute matrix, S-R2 killer engagement damage + hop
  cycle, S-R3 brown-rabbit no-attack control with the love positive)

`mod.rs` lines appended (exact, rustfmt order):

```rust
mod edge_tax_small_animals_bee;
mod edge_tax_small_animals_cat;
mod edge_tax_small_animals_fox;
mod edge_tax_small_animals_rabbit;
mod edge_tax_small_animals_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 15 scenarios
→ 15 SmolMC tests + 15 stock witnesses + 1 support unit test = 31
registered tests.

## Scope and dedup (verified by reading the covering files)

This slice owns the TYPE-AXIS SMALL-ANIMALS residuals the scout row
named, MINUS what the integrated slices already pin. Per-family
disposition:

- **Cat FEED-taming** (1/3 per cod/salmon, EntityEvent 6/7, tamed flag
  0x04) — CLOSED by `edge_breed_tame` (`cat taming (1/3 per cod,
  EntityEvent 6/7, no health side effect)` — `edge_breed_tame.rs` header
  + the `tame_with_food` helper). CITED, not re-pinned. This slice's cat
  fixtures use the DETERMINISTIC NBT owner path instead
  (`TamableAnimal.readAdditionalSaveData:67-85` — `Owner` int array →
  `setTame(true, false)`), which that slice never exercised.
- **Ocelot TRUST feed path** (1/3 per cod, EntityEvent 40/41,
  DATA_TRUSTING index 18) — CLOSED by `edge_breed_tame` (header: "ocelot
  TRUST (1/3 per cod, EntityEvent 40/41, `DATA_TRUSTING` index 18 — the
  26.3 replacement for ocelot taming)"). CITED. S-C5 owns only the
  `Trusting` NBT-LOAD wire row (the feed path's flag assertion and the
  load-path sync are different mechanisms).
- **Cat/fox/rabbit variant SYNC** — `edge_spawn_nbt::
  registry_variant_tags` pins all 11 `cat_variant` registry values at
  index 20 (default black omitted); `int_variant_tags` pins
  `RabbitType:0-5/99/7` at index 18 (unknown → BROWN default-omitted) +
  fox `Type:"red"` default-omitted / `"snow"` = 1. CITED, not re-pinned
  (used here only as fixture preconditions: the S-F2/S-F3 snow-parent
  proof + the S-R1 variant anchor).
- **Breeding lifecycle** (love entry, BreedGoal, offspring spawn,
  growth) — the `edge_breed*` family (cow/pig/sheep et al.) +
  `edge_breed2` (equine). CITED. This slice owns ONLY the fox-specific
  trust-inheritance leg (S-F3: the offspring trusts the love cause, the
  single-love-cause degenerate slot, the parent-set variant membership)
  — the generic lifecycle is not re-asserted.
- **Attributes** — `attr_base` is the 90-SPECIES base-attribute matrix
  (`attr_base_support.rs:143-145` asserts `SPECIES_ATTRS.len() == 90`)
  whose GENERATED rows DO carry bee/cat/fox/ocelot/rabbit (grep-verified
  2026-12-13 — the equine C-1 discipline): cat attack_damage 3.0
  (`attr_base_rows.rs:2125+`), fox 2.0 (`:4951+`), bee 2.0 (`:1051+`),
  ocelot 3.0 (`:8167+`), rabbit 3.0/max_health 3.0 (`:10138+`), all with
  tempt_range 10.0; its console `supplier_base_get_chunk` stock witnesses
  cover the 4 ATTR_DISPLAY attributes (attack_damage/armor/max_health/
  movement_speed — `attr_base_support.rs:157-162`) for rabbit among the
  84 stock-only species → the BROWN rabbit's armor 0.0 / attack_damage
  3.0 base reads are ALREADY PINNED there. CITED. S-R1b owns only the
  EVIL overrides (armor base 8.0 + the base-vs-transient-modifier
  distinction on attack_damage).
- **Loot** — `edge_loot2` is the 109-table loot DATA catalog
  (`loot_table/entities/**` incl. cat/fox/bee/rabbit/ocelot —
  `edge_loot2_rows.rs` generated rows); `loot_xp_matrix` the 9-species
  WIRE ranges (cat/fox/bee/rabbit NOT among the 9 — the 9 are cow/pig/
  sheep/chicken/skeleton/creeper/enderman + the gated-pool negatives,
  `loot_xp_matrix.rs:258-370`). CITED — no loot-table row is re-asserted
  here. The `gameplay/cat_morning_gift.json` table (7 gifts: rabbit_hide/
  rabbit_foot/chicken/feather/rotten_flesh/string @10 + phantom_membrane
  @2) is OUTSIDE the 109 (gameplay/ dir) — recorded in "Not yet covered"
  (the gift BEHAVIOR is excluded below).
- **Sounds** — `edge_sounds` (G16) covered cow/pig ambient/cadence/step +
  the cow/pig sound-VARIANT forcing; the cat/fox/bee/rabbit AMBIENT
  variant registries are a named gap of that slice — not owned here. The
  ACTION sounds this slice asserts (beg_for_food/purr cadence + shapes,
  FOX_EAT love-feed literals, BEE_STING, RABBIT_ATTACK/RABBIT_JUMP
  call-site shapes) are distinct from the ambient-variant family.
- **Projectiles** — `edge_proj3` owns the projectile residuals; the bee
  has NO projectile (the sting is MELEE/contact — `Bee.doHurtTarget`
  `Bee.java:232-262`, grep-verified: no sting projectile exists in the
  bee package) — the scout's "bee sting projectile?" question is
  REFUTED (below).
- **Tame-flag readers / summon masks / roll windows / mount-sweep
  discipline** — `edge_tame2`/`edge_tax_equine` support helpers re-used
  via the established chain (`edge_tax_small_animals_support`
  re-exports `edge_tax_equine_support::*`).

## Scout-row refutations (source-derived — the brief's "grounded scoping")

1. **"fox trust — the temporary-trust mechanic `Fox.trust`/
   `Fox.nearestVisibleCarrotOrHoe`"** — REFUTED for this build: there is
   NO `Fox.trust` field and NO `nearestVisibleCarrotOrHoe` method
   (grep-verified 2026-12-13: zero matches in `Fox.java`). The REAL 26.3
   contract: trust = up to TWO `EntityReference<LivingEntity>` slots
   (`DATA_TRUSTED_ID_0/1` — `Fox.java:124-125`, indices 20/21,
   OPTIONAL_LIVING_ENTITY_REFERENCE → harness `MetaValue::OptUuid`);
   `trusts(entity)` (`Fox.java:714-718`) matches ANY slot; the effects are
   (a) the player-avoid EXEMPTION (`AvoidEntityGoal` predicate
   `Fox.java:190-193`: AVOID_PLAYERS && !trusts && !defending — a trusted
   player is not fled from), (b) `DefendTrustedTargetGoal`
   (`Fox.java:212-216` — the fox attacks whatever attacks a trusted
   entity), (c) prey-targeting exclusions (`Fox.java:1618`). Trust is
   granted by: the `Trusted` NBT list (`Fox.java:448`), the spawn-egg
   offspring path (`onOffspringSpawnedFromEgg` — `Fox.java:607-610` via
   `Mob.java:1270-1272`), and breeding (`FoxBreedGoal.breed`
   `Fox.java:909-935` — the love causes). There is NO feed-to-trust path
   for foxes (no `mobInteract` override — grep-verified). S-F1/S-F2/S-F3
   own these legs.
2. **"fox sleep (daytime curl-up)"** — PARTIALLY REFUTED: the sleep flag
   EXISTS (`FLAG_SLEEPING` 32 — `Fox.java:121,489-495`; NBT `Sleeping`
   `Fox.java:449`) and the `SleepGoal` (`Fox.java:1189-1234`: countdown
   `nextInt(reducedTickDelay(140))` = nextInt(70) + `isBrightOutside &&
   hasShelter && !alertable && !isInPowderSnow`) — but the daytime
   curl-up is an AI-convergence behavior (countdown RNG + shelter
   detection + immobility windows), and the flag's wire surface is the
   only deterministic observable. S-F4 (sleep/sit/crouch flag NBT matrix)
   was DROPPED during authoring in favor of the higher-value rows — the
   flag layout is recorded in the support doc + "Not yet covered"
   (honest gap, not an omission-by-mask).
3. **"bee nectar — `Bee.beenGatheredFrom`"** — REFUTED: no such method
   (grep-verified). The REAL contract: `hasNectar()/setHasNectar`
   (`Bee.java:502-512` — flag 0x08 of index 18; NBT `HasNectar`
   `Bee.java:222`); nectar is gathered from flowers by the
   `BeeGoToKnownFlowerGoal`/`BeePollinateGoal` AI families and deposited
   at the hive (`BeeEnterHiveGoal` — the hive honey level lives in
   `BeehiveBlockEntity`, block-entity data). S-B3 owns the NBT→wire flag
   row; the gather/deposit cycle is "Not yet covered" (block-entity +
   navigation-bound).
4. **"bee sting — `Bee.sting`/anger → `BeeAngerLevel` + the bee dies
   after stinging? "** — REFUTED on both names: there is NO `BeeAngerLevel`
   type and NO bee death after stinging in this build (grep-verified:
   `die`/`hasStung` interaction — `doHurtTarget` sets the flag and calls
   `stopBeingAngry()` but NEVER `die()`; the bee survives). The REAL
   anger state: `DATA_ANGER_END_TIME` LONG index 19 (`Bee.java:106`,
   default -1 = `NeutralMob.NO_ANGER_END_TIME` `NeutralMob.java:18`) +
   the `NeutralMob` interface (anger end time, `angry_at` reference,
   `isAngry()` 131-141, `stopBeingAngry` 158-163). The sting consequence
   chain is on the VICTIM: stinger count +1 (`Bee.java:242` —
   `LivingEntity.DATA_STINGER_COUNT_ID` index 13 SYNCABLE) + difficulty
   poison (243-253) + `BEE_STING` sound (258). S-B1/S-B2/S-B3 own these.
5. **"rabbit killer — jump-attack? drop, hop movement"** — CONFIRMED with
   corrections: the EVIL (99) rabbit DOES jump-attack (`customServerAiStep`
   `Rabbit.java:240-249`: onGround && target < 16 distSqr →
   `startJumping` + EntityEvent 1 via `jumpFromGround` 173-189) and DOES
   melee-attack (MeleeAttackGoal 1.4 — `Rabbit.java:403`; damage 3+5 = 8
   — 105-106,407); the DROP leg is loot-table data (`entities/rabbit.json`
   — `edge_loot2` catalog, cited); hop movement is the general rabbit
   locomotion (startJumping/setJumping — not EVIL-specific: a strolling
   rabbit hops too, so hop presence is NOT an EVIL discriminator — S-R3
   deliberately does not assert hop absence). The EVIL-only surfaces:
   armor base 8.0 (402), the transient evil +5 (407), the goals
   (403-406), the name (408-410), the never-flee gate (`RabbitAvoidEntity
   Goal.canUse` 608-611), `playAttackSound` (350-355), the HOSTILE sound
   source (357-360). S-R1/S-R1b/S-R2/S-R3 own these.
6. **"cat ... the morning-gift behavior `Cat`/`Ocelot`? "** — the gift
   mechanism EXISTS and was fully traced (`CatRelaxOnOwnerGoal.stop`
   `Cat.java:630-652`: sleep timer ≥ 100 + `nextFloat() <
   EnvironmentAttributes.CAT_WAKING_UP_GIFT_CHANCE` → random teleport
   (±5 x/z, −2..+2 y) + `dropFromGiftLootTable(CAT_MORNING_GIFT)`) — but
   the row is EXCLUDED: (a) the chance attribute DEFAULTS TO 0.0
   (`EnvironmentAttributes.java:63` — `nextFloat() < 0.0` is unsatisfiable
   → NO gift at default conditions, provable negative), and (b) the
   positive path needs the owner SLEEPING in a bed — the harness has NO
   bed/sleep support (grep-verified: zero bed/sleep usage in the suite;
   `CatRelaxOnOwnerGoal.canUse` 558-595 requires `owner.isSleeping()`).
   Recorded as an open question with the full derivation.
7. **"cat lie-on-bed (the scout's implied positive)"** — STOCK-REFUTED as
   a positive on the flat profile: `CatLieOnBlockGoal` sets
   `verticalSearchStart = -2` (`CatLieOnBlockGoal.java:17`) and
   `MoveToBlockGoal.findNearestBlock` (`MoveToBlockGoal.java:113`)
   alternates `y = y > 0 ? -y : 1 - y` from that start — the simulated
   y-offsets **{-3, 2, -4, 3, -5, 4, -6, 5, -7}** SKIP 0 and +1, so a
   SAME-LEVEL bed is never a scan target; the goal never starts. Two
   stock runs confirmed (bed placement logged server-side; the tamed cat
   stationary, zero index-21 rows, 200+ ticks). Every scannable offset
   (+2..+5 / -3..-7) is unreachable by cat pathfinding on a flat world —
   the positive lying + purr mechanism needs a staircase/pillar fixture
   (not-yet-covered). S-C4 pins the NEGATIVE contract instead (the
   parity direction: observed 26.3 behavior, bug or not).

## SmolMC surface investigation (evidence-based, per the brief)

**U3 SUPERSESSION NOTE (2026-12-20)**: this section records the
2026-12-13 census (6-kind roster era). It is superseded for the BEE leg —
Bee IS rostered at HEAD `8eb336b` (39 kinds; mobs.rs:102-105/:198) and the
3 bee rows UNMASKED in wave U3 (defect reds carried; see "U3 unmask
outcomes" + the support-file SmolMC-surface section, corrected in place).
The cat/ocelot/fox/rabbit census stands (kinds still absent).

- **Spawnable roster**: `MobKind` = exactly 6 kinds
  (cow/pig/sheep/zombie/skeleton/creeper —
  `crates/sessions/src/replication/mobs.rs:43-63`); `MobKind::from_name`
  returns None for cat/ocelot/fox/bee/rabbit. NOTE: not even chicken is
  in the roster — there is NO small-animal-adjacent kind at all (the
  closest adjacent entities are the special-summon projectiles
  tnt/lightning_bolt/snowball/egg/ender_pearl/arrow — `commands/handlers.rs`
  `summoned` 854-877 — none animal).
- **`/summon` rejection**: the special roster (`handlers.rs:854-877`)
  covers tnt/lightning_bolt/snowball/egg/ender_pearl/arrow ONLY;
  everything else falls to `MobKind::from_name` → None →
  `CommandError::new("commands.summon.failed")` (`handlers.rs:913-914`).
  Verified behavior: every cat/ocelot/fox/bee/rabbit summon replies
  `commands.summon.failed` → the shared `cmd` helper panics with the
  vanilla key (the documented MISSING FUNCTIONALITY setup-mask class,
  ENT-edge_tame2-01 family).
- **Command-argument registry**: `commands/registries.rs:387+` ENTITY_TYPES
  (161 entries) lists cat/fox/bee/rabbit for COMMAND-ARGUMENT parsing
  only (e.g. entity-type arguments) — there is NO spawn path behind it.
- **No small-animal concepts in production**: grep-verified 2026-12-13 —
  zero `trust`/`nectar`/`sting`/`pollinat`/`collar`/`killer_rabbit`
  matches outside `vanilla_likeness/` in `crates/sessions/src/`
  (replication/commands/protocol-777); `replication/entities.rs` has no
  bee/sting projectile roster. No trust/gift/nectar/sting/variant
  concept exists anywhere.
- **Bed representability**: `red_bed` IS in
  `crates/world/src/block_catalog.rs` — the S-C4 bed fixture may succeed
  on SmolMC; the mask still lands on the cat summon (the first
  unsupported step) for every cat row.
- Classification: every SmolMC leg is a SETUP MASK (uniform
  `commands.summon.failed`); the stock witnesses carry the contract.

## The mechanism (source inventory — all verified in `unz/`)

The full per-family inventory lives in `edge_tax_small_animals_support.rs`
(module doc: wire indices 0-24 layout, the NBT-load contracts, the killer
contract, the sting chain, the lying/purr + beg-for-food arithmetic, the
fox trust chains, the SmolMC mask evidence). Highlights with the exact
line citations the scenarios depend on:

- **Wire indices (26.3 layout)**: Entity 0-7 (CUSTOM_NAME 2),
  LivingEntity 8-14 (HEALTH 9, STINGER_COUNT 13 — static-field order
  `LivingEntity.java:184-190`), Mob 15, AgeableMob 16-17, TamableAnimal
  18-19 (TAMED 0x04), Cat 20-24 (VARIANT 20 cited, IS_LYING 21, RELAX
  22, COLLAR 23, SOUND_VARIANT 24 — Cat.java:84-88 order), Ocelot 18 (TRUSTING), Fox 18-21
  (TYPE 18 cited, FLAGS 19, TRUSTED 20/21), Bee 18-19 (FLAGS,
  ANGER_END_TIME LONG), Rabbit 18 (TYPE only).
- **Cat collar**: `Cat.mobInteract:417-469` if/else-if chain (dye →
  collar+consume+persistence; ELSE IF food+damaged → feed; ELSE fall-
  through sit-toggle 444-448); NBT `CollarColor` via
  `DyeColor.LEGACY_ID_CODEC` (`DyeColor.java:48-50`) + `ByIdMap.continuous
  ZERO` (`DyeColor.java:36-38`, `ByIdMap.java:83-95` case 0 — out-of-range
  → WHITE 0, NOT the default RED, NOT a clamp); default RED 14 omitted
  (`ServerEntity.java:97`).
- **Cat beg-for-food**: `Cat.tick:299-306` (`temptGoal.isRunning() &&
  !isTame && tickCount % 100 == 0` → 1.0/1.0 EXACT); `CatTemptGoal`
  (`Cat.java:515-545`); `TemptGoal` (`TemptGoal.java:56-64,99-112,133-135`
  — range = TEMPT_RANGE 10.0 attr, CAT_FOOD selector, calmDown 50);
  tickCount arithmetic (`Entity.commonTick:542-553` increments FIRST +
  the next-server-tick first-entity-tick rule → sounds at T_w+100k).
- **Cat lie-on-bed**: `CatLieOnBlockGoal` (goal 5 — `Cat.java:117`;
  canUse tame+!sitting+!lying+target; `CATS_CAN_LIE_ON` = `#minecraft:
  beds` — `cats_can_lie_on.json`; reached → setLying(true)); the sit goal
  (goal 7) is flag-blocked while the lying goal runs (MOVE conflict —
  `MoveToBlockGoal.java:35`); purr every `tickCount % 5 == 0` while
  lying (`Cat.handleLieDown:308-311` — volume 0.6+0.4·(rand−rand) ∈
  (0.2,1.0) OPEN, pitch 1.0 EXACT); the goal runs ≥ 1200 ticks
  (`MoveToBlockGoal.java:54-63`).
- **Fox trust**: the trusted-list NBT/wire matrix (S-F1); the spawn-egg
  offspring trust (`SpawnEggItem.java:168-194` — partner == parent makes
  the variant coin-flip DEGENERATE → the offspring variant EQUALS the
  parent's; `Mob.java:1270-1272` → `Fox.java:607-610`); the breeding
  trust (`FoxBreedGoal.breed:909-935` — the love cause(s), the
  single-slot degenerate for one feeder); the love entry
  (`Animal.java:144-174,178-188` — Event 18 + FOX_EAT 1.0/1.0
  `Fox.java:378-381`).
- **Bee sting**: `Bee.doHurtTarget:232-262` (damage (int)2.0 via
  `damageSources().sting` — `sting.json` scaling when_caused_by_living_
  non_player; stinger +1 index 13; poison 200/360/0 by difficulty
  `Bee.java:243-253`; hasStung 0x04; stopBeingAngry → anger end −1;
  BEE_STING 1.0/1.0); the rolling pre-state (`Bee.aiStep:484-486` —
  distSqr < 4 annulus vs the ≈1.404 melee reach — bee half-width 0.275
  `EntityTypes.java:170` + player 0.3 + reach 0.82829 `Mob.java:117`);
  the anger NBT (`NeutralMob.java:42-61` — `anger_end_time` LONG
  absolute / legacy `AngerTime` int / `angry_at` EntityReference +
  load-time setTarget).
- **POISON-TICK INTERFERENCE (the load-bearing fixture fact)**:
  `PoisonMobEffect` DAMAGE_INTERVAL 25 + `MobEffectInstance.tickServer:
  206` (finite effects tick on the REMAINING duration — `duration % 25 ==
  0`) → the first damage attempt (duration 200, one tick post-sting) is
  NULLIFIED by the hurt-cooldown delta rule (`LivingEntity.
  hurtServer:1293-1300`: cooldown > 10 → `damage <= lastHurt` → 1.0 ≤
  2.0 → false), but the second (duration 175, ~26 ticks later) WOULD
  land → both sting rows CLEAR the poison IMMEDIATELY after observation
  (`effect clear <player> minecraft:poison` — the exact 26.3 single-target
  key `commands.effect.clear.specific.success.single`,
  `EffectCommands.java:42-43`, stock-verified — trap 15), ≥ 20 ticks before
  the second tick could land. Without this fixture step the exact health reads are unreachable.
- **Killer rabbit**: `Rabbit.setVariant:400-416` (EVIL: ARMOR base 8.0
  SYNCABLE → materialized at load → the pairing bundle carries it —
  `ServerEntity.java:344-352` non-empty syncable only; the transient
  evil +5 attack modifier — non-syncable + transient → NO wire surface;
  goals 403-406; the name 408-410 = `entity.minecraft.killer_bunny` via
  `Util.makeDescriptionId` `Util.java:190-192`); the brown control pairs
  an EMPTY bundle (the else branch 412 materializes nothing syncable);
  the engagement chain (target acquisition nextInt(5)/tick
  `NearestAttackableTargetGoal.java:43-45` + follow_range 32
  `Attributes.java:27`; MeleeAttackGoal cadence `MeleeAttackGoal.java:
  35-53,85,146-148`; damage 8.0 = 3+5 NORMAL `Mob.java:1493-1519` +
  `Player.java:689-700` — EASY min(8/2+1,8)=5.0, HARD 12.0;
  RABBIT_ATTACK 1.0/(0.8,1.2) `Rabbit.java:350-355`; the EVIL jump cycle
  `Rabbit.java:240-249,209-213,200-207` — RABBIT_JUMP 1.0/((rand−rand)·
  0.2+1)·0.8 ∈ (0.64,0.96) OPEN + EntityEvent 1 `Rabbit.java:185-187`;
  the never-flee gate 608-611).

## Coverage

| ID | Mechanic | Vanilla source | Test (+stock twin) | Boundaries / paths |
| --- | --- | --- | --- | --- |
| S-C1 | Collar dye/sit-toggle matrix: dye → collar index 23 exact + consume; SAME-color → no collar row + sit toggle 0x04→0x05; green/red legs; unowned control no-op | Cat.java:417-469; DyeColor.java:33; cat_collar_dyes.json (#dyes) | `cat_collar_dye_and_sit_toggle_matrix` | 4 dye legs + 1 control; slot-read consumption proof (menu slot 36 = hotbar 0); the if/else-if branch order |
| S-C2 | Collar NBT-load matrix: explicit 0/15, out-of-range 99/−1 → WHITE 0 (ZERO strategy), default 14 omitted; owner+tame precondition rows ×5 | Cat.java:229-236; DyeColor.java:36-38,48-50; ByIdMap.java:83-95; TamableAnimal.java:67-85 | `cat_collar_nbt_load_matrix` | 5 cats; the out-of-range rows are the clamp/default discriminators |
| S-C3 | Beg-for-food cadence: EXACTLY 2 rows at T_w+100/T_w+200, 1.0/1.0; tamed cat contributes ZERO (the count-2-not-4 gate) | Cat.java:299-306,515-545; TemptGoal.java:56-64,99-112; Entity.java:542-553 | `cat_beg_for_food_cadence_and_tame_gate` | per-tick 230-tick window (exact stamps); CLASSIC sound variant via the `{}`-finalize skip |
| S-C4 | Same-level bed NOT a lying target (stock-REFUTED positive → negative contract): ZERO index-21 rows + ZERO purrs for the tamed cat over 200 ticks; wild control never lies | CatLieOnBlockGoal.java:17,23; MoveToBlockGoal.java:113 (scan-offset trace {-3,2,-4,3,-5,4,-6,5,-7} — 0/+1 skipped); Cat.java:308-311,662 | `cat_same_level_bed_not_lying_target` | the scan-offset arithmetic is exact (simulated); two stock runs as evidence; the positive path needs a staircase fixture (not-yet-covered) |
| S-C5 | Ocelot `Trusting` NBT flag: true → index 18 paired; absent/explicit-false → omitted | Ocelot.java:65,80-94; ServerEntity.java:97 | `ocelot_trusting_nbt_flag_wire` | 3 ocelots; the feed-trust path is edge_breed_tame-cited |
| S-F1 | Trusted-list wire matrix: single → 20 = OptUuid(player), 21 absent; double → 20+21 IN ORDER (player, cow); none → both absent | Fox.java:144,425-432,444-457; UUIDUtil.CODEC | `fox_trusted_nbt_wire_matrix` | 3 foxes + 1 cow (the second reference); the slot-order contract |
| S-F2 | Spawn-egg trust offspring: egg-on-fox → ONE offspring; baby 16 true; variant EQUALS parent (degenerate coin-flip); trusted 20 = spawner; egg consumed; parent survives | Mob.java:1262-1276; SpawnEggItem.java:168-194; Fox.java:322-331,607-610 | `fox_spawn_egg_trust_offspring` | awaited offspring AddEntity; slot-read consumption |
| S-F3 | Berry-breeding trust/variant: 2 love events (18) + 2 FOX_EAT (1.0/1.0) + 64→62 berries; ONE offspring ≤ 300 ticks; baby + variant ∈ {0,1} (disclosed 50/50) + trusted 20 = the feeder, 21 ABSENT (the single-love-cause `!=` guard) | Animal.java:144-188; Fox.java:378-381,909-935; fox_food.json | `fox_berry_breeding_trust_and_variant_inheritance` | adjacent snow+red parents; the breeding lifecycle itself is edge_breed*-cited |
| S-B1 | Sting full contract NORMAL: rolling row pre-sting; ONE BEE_STING 1.0/1.0; first drop EXACTLY 18.0 + no second; ONE poison row (0, 200); stinger 1; bee flags final 0x04; anger final −1; quiet window clean | Bee.java:232-262,468-492; NeutralMob.java:42-61,158-163; LivingEntity.java:1293-1300; PoisonMobEffect.java; Player.java:689-700 | `bee_sting_player_full_contract_normal` | the poison-clear fixture step (interference fix); AngerTime+angry_at NBT; difficulty normal pinned |
| S-B2 | Difficulty legs: EASY → 18.0 + NO poison + stinger 1; HARD → 15.0 (×1.5) + poison 360 + stinger 2 | Bee.java:243-253; Player.java:694-700; sting.json scaling; DifficultyCommand.java:44-48 (the no-op rejection) | `bee_sting_difficulty_poison_legs` | 2 fresh bees; per-leg marks; the EASY formula no-op at d=2; the EASY leg pins the WORLD DEFAULT via the join-time packet (a no-op `/difficulty easy` is vanilla-rejected — trap 10) |
| S-B3 | Anger/nectar flag wire matrix: anger_end_time 1000000 → index 19 Long exact; HasNectar/HasStung → 0x08/0x0C/0x04; defaults omitted; target-less bees never roll | Bee.java:219-230,502-528; NeutralMob.java:42-46; ServerEntity.java:97 | `bee_anger_and_nectar_flag_wire_matrix` | 5 bees; the absolute anger form (no gameTime arithmetic); the row assertions are NON-EMPTY + ALL-EQUAL (the observed pairing bundle + same-tick dirty re-send form — trap 13) |
| S-R1 | Killer attribute/name wire contract: EVIL AddEntity-tick flattened snapshots = all armor 8.0 / no modifiers (the observed form: pairing bundle + same-tick dirty re-send — trap 13) + name OptText `entity.minecraft.killer_bunny`; BROWN = empty bundle + no name | Rabbit.java:400-416,104-108; ServerEntity.java:331-352; Util.java:190-192 | `killer_rabbit_attribute_and_name_contract` | the AddEntity-tick filter excludes the cited 1-packet movement_speed class |
| S-R1b | Killer console matrix: armor base get 8.0; attack_damage base get 3.0 (the transient +5 is NOT the base) | Rabbit.java:105-106,402,407,312-314; AttributeCommand 117-125; AttributeMap 72-76 | `killer_rabbit_console_attribute_matrix` | NoAI calm fixture; the brown companions are attr_base-cited |
| S-R2 | Killer engagement: first drop EXACTLY 12.0 (8.0 = 3+5 NORMAL) + no second in the tight window; ≥ 1 RABBIT_ATTACK (1.0,(0.8,1.2)); ≥ 1 RABBIT_JUMP (1.0,(0.64,0.96) OPEN) + ≥ 1 EntityEvent 1 | Rabbit.java:240-249,209-213,200-207,350-355,173-189,105-108; Mob.java:1493-1519; MeleeAttackGoal.java; Player.java:689-700 | `killer_rabbit_engagement_damage_and_hop_cycle` | per-tick awaited window ≤ 300; the hop counts are bounded invariants (≥ 1) |
| S-R3 | Brown control: the carrot-feed love positive (Event 18 + 64→63) then 200 ticks of ZERO RABBIT_ATTACK + ZERO damage (health unchanged) | Rabbit.java:403-406,350-355,608-611; Animal.java:144-188; rabbit_food.json | `brown_rabbit_no_attack_control_with_love_positive` | the structural negative (no attack goals/target goals/sound for brown); the feed is SILENT (no playEatingSound override — Animal.java:176) |

## Defects

| ID | Class | Test | Vanilla expectation + source | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| SA-01 | SETUP-MASK (missing functionality — NOT a test defect) | all 15 SmolMC legs | `/summon minecraft:<cat\|ocelot\|fox\|bee\|rabbit> ...` → `commands.summon.success` | `commands.summon.failed` — `MobKind` roster is 6 kinds (no small animals; `replication/mobs.rs:43-63`), summon falls to `commands.summon.failed` (`commands/handlers.rs:913-914`) | `smallanimals_smol1.log` — 15/15 uniform mask, 0 non-mask failures (census 2026-12-13) |
| SA-02 | FIXTURE-REVISION (found by the first run — fixed in authoring) | `bee_sting_difficulty_poison_legs` | a no-op `/difficulty easy` is REJECTED by vanilla itself (`ERROR_ALREADY_SAME_DIFFICULTY` — `DifficultyCommand.java:44-48`); EASY is the world default (`DedicatedServerProperties.java:125`) | first run: SmolMC replied `commands.difficulty.failure[options.difficulty.easy]` (the vanilla-conformant rejection) → leg panicked at the setup gate, never reaching the sting | fixed: the EASY leg pins the default via the join-time ChangeDifficulty(1) on stock + relies on the vanilla default on SmolMC (the combat `edge_mobs_support::set_difficulty` pattern); trap 10 records it |
| SA-03 | FIXTURE-REVISION (stock-REFUTED draft indices — fixed) | S-C1/S-C2/S-C4 | COLLAR = index **23**, IS_LYING = **21** (Cat.java:84-88 declaration order) | first stock run: collar rows read at the draft's index 24 came back EMPTY while the S-C1 dump showed the blue collar at `(23, Int(11))`; S-C4's await watched RELAX (22) which the lying goal never sets | fixed: the constants + every doc/comment ref; trap 11 records the derivation |
| SA-04 | FIXTURE-REVISION (read bug — fixed) | S-F2/S-F3/S-R3 consumption proofs | hotbar 0 = menu slot **36** | first stock run: three consumption reads returned 0 (`slot(&a, 0)` = the crafting-result slot) | fixed: all 8 read sites → `slot(&a, 36)`; trap 12 |
| SA-05 | STOCK-REFUTATION → CONTRACT REDESIGN | S-B3/S-R1 | the non-default values can arrive TWICE at the AddEntity tick (pairing bundle + same-tick dirty re-send — two identical index-19 rows at tick 88; two identical UpdateAttributes bundles) | the draft's exact COUNT claims ("exactly one row"/"EXACTLY ONE bundle") failed on stock | redesigned: NON-EMPTY + ALL-ROWS-EQUAL (S-B3) / FLATTENED snapshot set all-armor-8.0 (S-R1); discrimination preserved; trap 13 |
| SA-06 | FIXTURE-REVISION (wrong key — fixed) | S-B1/S-B2 poison-clear | the 26.3 single-target clear key is `commands.effect.clear.specific.success.single` (`EffectCommands.java:42-43`) | first stock run: the clear replied the `.single` key; the draft asserted the combat area's SmolMC-side key | fixed: the helper's exact key; trap 15 |
| SA-07 | FIXTURE-REVISION (root-caused via the stock world log — fixed) | S-F1 trusted-list wire matrix | `{Trusted:[[I;a,b,c,d]]}` (4-int elements, single wrap) | run 1+2: index 20 paired NOTHING; the stock server's world log (`smolmc-flat-52263/logs/latest.log`) showed `Failed to decode value '[[[I;...]]]' from field 'Trusted': Some elements are not ints` — the scenario's `format!` DOUBLE-WRAPPED the list (trusted_nbt already emits the brackets) | fixed: `{{Trusted:{}}}` (single wrap); trap 17 records the diagnosis path |
| SA-08 | STOCK-REFUTATION → CONTRACT REDESIGN | S-C4 (renamed `cat_same_level_bed_not_lying_target`) | a same-level bed is NOT a lying target: the scan offsets {-3,2,-4,3,-5,4,-6,5,-7} skip 0/+1 (CatLieOnBlockGoal.java:17 + MoveToBlockGoal.java:113) | the draft's positive expectation (IS_LYING ≤ 200 ticks + ≥3 purrs) never fired: two stock runs, cat stationary, zero rows, bed confirmed placed | redesigned as the negative contract (zero lying rows + zero purrs + wild control); refutation 7 + trap list record the derivation |
| SA-09 | FIXTURE-REVISION (window leak — fixed) | S-B1/S-R2 (and S-B2 leg 2 for robustness) | the setup broadcasts (`chat.type.admin[Server,commands.difficulty.success[...]]`) can land in the NEXT command's reply window — `ok` takes `texts.first()` | run 2: the bee/rabbit summons saw the difficulty broadcast as the first text → the exact-key assert failed with a vanilla-correct summon behind it | fixed: `steps(b, 10)` drains after every setup command before the next mark; trap 16 |

**SA-01 SUPERSESSION NOTE (U3, 2026-12-20)**: the SA-01 census (15/15
uniform `commands.summon.failed` SETUP masks) was TRUE at integration
(`de79a81`, 6-kind roster era) but is superseded for the 3 BEE legs: Bee
IS rostered at HEAD `8eb336b` (39 kinds) → the bee rows UNMASKED in wave
U3 and now carry genuine defect reds (U3-BEE-ANGER-WIRE /
U3-BEE-STINGER-ACCUM / U3-BEE-NBT-TAGS — see "U3 unmask outcomes" below).
The 12 cat/ocelot/fox/rabbit legs keep the SA-01 mask (kinds still absent).

## Open questions

1. **Cat morning gift** — fully traced but EXCLUDED: the chance attribute
   `gameplay/cat_waking_up_gift_chance` DEFAULTS TO 0.0
   (`EnvironmentAttributes.java:63` — `nextFloat() < 0.0` unsatisfiable →
   no gift at default conditions), and the positive path needs the owner
   SLEEPING in a bed (`Cat.java:571,633` — `owner.isSleeping()` +
   sleep timer ≥ 100) — the harness has NO bed/sleep support (zero
   usage in the suite; the sleep packet chain is unbuilt). Question for
   the suite owner: is a bed+sleep fixture worth building for the gift
   family (the gift table `gameplay/cat_morning_gift.json` — 7 gifts —
   is also outside `edge_loot2`'s 109 entities/ tables)?
2. **Fox prey hunting** (StalkPreyGoal `Fox.java:949-979` — target > 6
   blocks + !crouching + !interested; FoxPounceGoal 1008+ — fully
   crouched + clear path + motion alignment) and **DefendTrustedTarget
   Goal** (212-216): multi-agent AI convergence with RNG gates
   (pathfinding, crouch ramp, pounce timing) — bounded-invariant design
   constrained (ledger exclusion class 4: "RNG branches without
   wire-separable invariants — bounded-invariant tests possible but
   design-constrained"). NOT excluded forever — an open hypothesis.
3. **Bee pollination + hive cycle** — `BeeGrowCropGoal` (`Bee.java:1255-
   1323`: canBeeUse needs `hasNectar && isHiveValid` + a 0.3 RNG gate +
   a 1/`adjustedTickDelay(30)`=15 roll per goal-tick (the goal ticks on the EVEN id-based ticks only — no `requiresUpdateEveryTick` override, `Goal.java:29-31` + `Mob.java:791-805`; effective 1/30 per server tick) + the bee hovering
   DIRECTLY above the crop; grow = age+1 + levelEvent 2011 +
   numCropsGrown++ < 10) and `BeeEnterHiveGoal`/the `BeehiveBlockEntity`
   honey level (block-entity data — the sync surface needs verification).
   RNG-constrained + block-entity-bound — open hypothesis, not excluded.
4. **Ocelot behavioral legs** — the trusting flag's consumers (avoid-goal
   removal `Ocelot.java:223-234`, the 2400-tick despawn exemption
   `Ocelot.java:141-144`) are position/time-bound; the `checkOcelotSpawn
   Rules` 2/3 gate (253-255) is natural-spawn family (edge_natspawn
   territory). Recorded, not asserted.
5. **Cat relax-on-owner (sleeping) + RELAX_STATE_ONE (index 22)** — the
   same bed/sleep gap as the morning gift (open question 1).
6. **Rabbit RaidGardenGoal** (carrot raiding — `Rabbit.java:614-697`:
   mobGriefing gate + the carrot age decrement + levelEvent 2001 +
   moreCarrotTicks 40) — block-editing heavy; a candidate for a future
   slice, not owned here.
7. **Fox sleep/sit/crouch flag NBT matrix** (S-F4 dropped during
   authoring — the flag layout FLAG_SLEEPING 0x20/SITTING 0x01/CROUCHING
   0x04 + the NBT keys `Sleeping`/`Sitting`/`Crouching` `Fox.java:438-452`
   are recorded in the support doc; the wire rows are trivially authorable
   on top of the S-F1 rig) — honest gap, queued.

## Not yet covered (this slice's explicit omissions — each justified)

- **Cat morning gift** — open question 1 (harness bed/sleep gap +
  chance-default 0.0).
- **Fox prey/pounce + defend-trusted** — open question 2 (RNG-constrained
  design).
- **Bee pollination/hive/honey-level** — open question 3 (RNG +
  block-entity-bound).
- **Fox sleep/sit/crouch flag rows** — open question 7 (dropped for
  budget; trivially authorable).
- **Cat positive lying + purr cadence** — stock-REFUTED on the flat
  profile (refutation 7): the scan skips offsets 0/+1 and every scannable
  offset is pathfinding-unreachable without a staircase/pillar fixture;
  S-C4 pins the negative. The purr arithmetic (volume (0.2,1.0) OPEN,
  pitch 1.0, %5 cadence) is recorded in the support doc for the future
  fixture.
- **Rabbit RaidGardenGoal** — open question 6 (future slice).
- **Ambient sound variants** (cat classic/royal ambient families, fox
  ambient/sleep sounds, bee loop/loop_aggressive, rabbit ambient) — the
  `edge_sounds` family's named gap; not owned here.
- **Variant SYNC rows** (cat 11-registry, fox red/snow, rabbit 0-5/99/7)
  — `edge_spawn_nbt` cited (this slice uses them only as fixture
  preconditions).
- **Loot tables + XP** — `edge_loot2` (data catalog, incl.
  cat/fox/bee/rabbit/ocelot) + `loot_xp_matrix` (9-species wire) cited.
- **Attribute bases** (bee/cat/fox/ocelot/rabbit supplier rows + the
  brown-rabbit console reads) — `attr_base` cited (grep-verified present:
  `attr_base_rows.rs:1051/2125/4951/8167/10138`).
- **Breeding lifecycle** — `edge_breed*`/`edge_breed2` cited (this slice
  owns only the fox trust-inheritance leg).
- **Tame/trust FEED paths** — `edge_breed_tame` cited (this slice owns
  the NBT-load paths).

## Traps found while tracing

1. **The POISON-tick interference** (the load-bearing one): poison ticks
   1.0 magic damage on every REMAINING-duration multiple of 25
   (`PoisonMobEffect.DAMAGE_INTERVAL` + `MobEffectInstance.tickServer:206`
   — finite effects use `this.duration` as the tickCount) — the first
   attempt is cooldown-nullified (`LivingEntity.hurtServer:1293-1300` —
   `damage <= lastHurt` → 1.0 ≤ 2.0 → false) but the SECOND lands ~26
   ticks later. Exact health reads REQUIRE the immediate
   `effect clear <player> minecraft:poison` fixture step (the exact 26.3
   key `commands.effect.clear.specific.success.single` — stock-verified;
   trap 15). A build that "fixed" the cooldown model or a
   future duration change would shift the lattice — the clear keeps the
   rows robust either way.
2. **The finalizeSpawn sound-variant lottery**: a NO-NBT summon runs
   `finalizeSpawn` → `CatSoundVariants.pickRandomSoundVariant` (50/50
   classic/royal — `Cat.java:413`) → the beg-for-food id could be
   `entity.cat_royal.beg_for_food`. ANY NBT argument (even `{}`) skips
   finalize (tame2 trap 5 — `SummonCommand.java:41-46`) → the CLASSIC
   default stands. Every sound-asserting cat fixture carries `{}` or a
   populated NBT.
3. **The two `summon` helpers**: the support chain (drops) exports a
   tuple-returning `summon`; `edge_spawn_support::summon` returns the
   `Summoned` struct (id/uuid/tick). Files needing the UUID (S-F1's cow)
   or the named fields import `edge_spawn_support::summon` EXPLICITLY
   (explicit imports shadow the glob — no collision).
4. **`added()` yields tuples, not ids**: `(tick, id, pos, vel)` — the
   offspring extraction must map `f.1` (found the hard way via E0308).
5. **`Stack.count` is a FIELD** (packets.rs:14) — `.count()` compiles as
   `Iterator::count` on... nothing (E0599). The slot-read consumption
   proof is `.count`.
6. **The `ByIdMap.ZERO` surprise**: an out-of-range `CollarColor` maps to
   WHITE (sortedValues[0]) — NOT the default RED and NOT a clamp — the
   S-C2 rows 99/−1 pin the strategy's `idx >= 0 && idx < length ? ... :
   sortedValues[0]` clause (`ByIdMap.java:92-94`).
7. **The bulk-step stamp loss**: stock `tick step N` stamps the whole
   batch at its END tick (edge_breed_support comment) — the S-C3 exact
   tick assertions (T_w+100/T_w+200) REQUIRE per-tick stepping
   (`steps(b, 230)` = 230 × `step(1)`); a bulk window would shift every
   stamp to a chunk boundary.
8. **The rolling-vs-sting tick order**: `Bee.aiStep` runs the rolling
   check AFTER `super.aiStep()` (which ends in `serverAiStep()` — the
   goals, `LivingEntity.java:3255-3264`) — a bee ALREADY in melee range
   at its first goal tick could sting before the rolling check ever runs.
   The S-B1 fixture spawns the bee ≥ 2 blocks out so the approach
   crosses the distSqr < 4 annulus for several ticks BEFORE the melee
   range (≈1.404) closes — the rolling row is then guaranteed. A future
   geometry change (summon closer) would race the order — the annulus
   margin is the load-bearing fixture fact.
9. **The EVIL rabbit engages during S-R1**: the attribute/name row's
   rabbit WILL target + attack the player (harmless to the filtered
   assertions — the bundle filter is the AddEntity tick + the name/armor
   rows are load-time set). The console row (S-R1b) uses `NoAI:1b` to
   stay calm (NoAI does NOT touch the load-time setVariant — the NBT
   read is not AI-gated).
10. **The stock world ships `difficulty=easy`** (server.properties — the
    edge_proj3 shulker-row finding; `DedicatedServerProperties.java:125` —
    EASY is the dedicated-server DEFAULT): every NORMAL/HARD damage row
    pins the difficulty EXPLICITLY (a real change — vanilla accepts it) +
    `natural_health_regeneration false` (the FoodData.tick regen drift —
    the same decomposition the shulker row documents). **The EASY leg
    CANNOT set the difficulty**: vanilla rejects a no-op change
    (`ERROR_ALREADY_SAME_DIFFICULTY` — `DifficultyCommand.java:15-17,
    44-48` → `commands.difficulty.failure` with the
    `options.difficulty.<name>` arg), and SmolMC mirrors that rejection
    (observed live on the first shard run, 2026-12-13 — S-B2's `/difficulty
    easy` reply was exactly that dynamic exception). The S-B2 EASY leg
    therefore PINS the default via the join-time
    `ClientboundChangeDifficultyPacket(1)` on stock (`PlayerList.java:168`)
    and relies on the vanilla default on SmolMC (which never sends
    ChangeDifficulty — the combat `edge_mobs_support::set_difficulty`
    pattern, whose doc comments record the same trap).
11. **The Cat field-order surprise (stock-REFUTED draft indices)**: the 26.3
    Cat defines are declared VARIANT (Cat.java:84) / IS_LYING (85) /
    RELAX_STATE_ONE (86) / COLLAR (87) / SOUND_VARIANT (88) — so the wire
    indices are COLLAR **23** and IS_LYING **21** (NOT the draft's 24/22,
    which assumed a sound-variant-before-lying order). The first stock run
    paired a blue-dye collar at `(23, Int(11))` — the dump that refuted the
    draft. LESSON: derive subclass indices from the DECLARATION order in
    the decompiled source, never from a remembered layout; the S-C1 event
    dump is the proof pattern.
12. **The hotbar slot read**: `slot(&c, 0)` is the CRAFTING-RESULT menu
    slot (empty → `Stack::default()` count 0); hotbar index 0 is menu slot
    **36** (the `inventory` helper maps logical 0-8 → 36+i on SmolMC; the
    stock `/item replace ... container.0` lands at menu 36 — proven by the
    S-C1 stock dump's `ContainerSlot { slot: 36, ... }` and the
    `edge_breed_tame` pattern). Reading slot 0 made every consumption proof
    read 0 (first stock run: three "left 0" failures that were read bugs,
    not mechanism failures).
13. **The same-tick double send**: a freshly tracked entity's non-default
    values can be sent TWICE at the AddEntity tick — the pairing bundle
    (`ServerEntity.sendPairingData`) plus the same-tick dirty re-send
    (stock-verified: S-B3's index-19 `Long(1000000)` appeared as TWO
    identical rows at tick 88; S-R1's UpdateAttributes appeared as TWO
    identical bundles at the AddEntity tick). Exact row/bundle COUNT claims
    are therefore REFUTED by stock; the robust contract is NON-EMPTY +
    ALL-ROWS-EQUAL (EntityData) or the FLATTENED snapshot set (attributes)
    — the discrimination (wrong value / wrong attribute / missing row) is
    fully preserved. The paired_meta "first row" pattern exists for the
    same reason.
14. **The UUID NBT form is EXACTLY 4 ints**: `Util.fixedSize(list, 4)`
    (`UUIDUtil.CODEC` → `Codec.INT_STREAM`) rejects any other length —
    "Input is not a list of 4 ints" (probe-verified 2026-12-13: a 16-value
    list fails to decode; the 4-int big-endian split `[I;m>>32, m, l>>32, l]`
    parses, and the nested list form `Trusted:[[I;a,b,c,d]]` for the fox
    trusted list decodes cleanly — probe #2). And the harness log does NOT
    surface the server's serialization warnings — a failed NBT decode is
    SILENT (the field reads empty via `orElse`), so a missing wire row is
    the only symptom; `fmt_events` dumps in the assertion messages are the
    diagnosis path.
15. **The effect-clear key is the `.single` form**: `effect clear <one
    target> <effect>` replies `commands.effect.clear.specific.success.single`
    (`EffectCommands.java:42-43` — `CommandResponseTracker.messages` picks
    `.single`/`.multiple` by target count; stock-verified). The combat
    area's `commands.effect.clear.specific.success` citation is its
    SmolMC-side key (its stock leg matches the legacy text, not the key) —
    do NOT copy it into an exact-key assertion against stock.
16. **The setup-broadcast window leak**: `set_difficulty`/`gamerule`
    replies carry a BROADCAST copy (`chat.type.admin[Server,<key>]` —
    `sendSuccess(..., true)`), and the broadcast packet can land AFTER the
    next command's reply-window mark — the exact-key `ok`/`cmd` helpers
    take `texts.first()`, so a queued broadcast fails the assert with the
    broadcast as the "got" (stock-verified: S-B1/S-R2's summon saw the
    difficulty broadcast first — `smallanimals_stock1.log` run 2). The
    fixture fix: DRAIN setup broadcasts with `steps(b, 10)` after the
    setup commands and before the next command mark (all three sites).
    LESSON: any command with `sendSuccess(..., true)` needs a drain before
    the next marked window.
17. **The silent NBT decode failure path**: a failed entity-NBT codec read
    is SILENT on the wire (the field reads empty via `orElse` — the summon
    still succeeds); the only trace is the SERVER-side serialization WARN —
    which the harness does NOT capture in its log, but which IS in the
    stock server's world log
    (`$VL_REFERENCE_ROOT/target/vl-reference/<profile>-<port>/logs/latest.log`).
    S-F1's root cause (a double-wrapped `Trusted:[[[I;...]]]` — the
    scenario's `format!` added a second bracket layer over `trusted_nbt`'s
    own) was found ONLY in that world log ("Some elements are not ints").
    LESSON: for silent-NBT symptoms, read the stock server's world log
    before theorizing about codecs.

## Run evidence

All logs under local scratch logs (the authoring scratch area; paths
sanitized out of the staged bytes per the census). Isolated copy:
`${VL_WORK_DIR:-/tmp/vl-work}/ent-tax-small-animals` (base `44f12b1`); mutation copy:
`${VL_WORK_DIR:-/tmp/vl-work}/ent-tax-small-animals-mut`.

- **Compile + rustfmt**: `smallanimals_gate.log` (gated `cargo check`,
  rc=0 each round); `smallanimals_fmt_proof.log` — `FMT_CLEAN` on all 5
  staged .rs + the mod.rs copy (rustfmt 1.11.0, `--edition 2024`; the
  HARD bar re-run after every revision).
- **SmolMC shard (run 3, post-revision)**: `smallanimals_smol1.log` —
  1 passed (the support unit test) / 15 failed / 15 ignored; the 15
  failures are the UNIFORM `commands.summon.failed` setup mask (census:
  15/15 SUMMON-MASK, 0 non-mask — SA-01). Run 1 had additionally exposed
  the S-B2 EASY-difficulty no-op rejection (SA-02) — fixed via
  `pin_easy_leg`.
- **Stock run 1** (log since overwritten by the driver's per-run
  rewrite; the per-test verdicts are recorded in the defects table):
  4 passed / 11 failed. The failures root-caused into
  SA-02..SA-07 (draft index errors, the slot-36 read, the effect-clear
  key, the double-send count claims, the Trusted double-wrap, the EASY
  no-op) — every one a FIXTURE bug or a stock-refuted draft
  claim; none a production defect finding.
- **Stock run 2**: 9 passed / 6 failed. PASSED: S-B2 (difficulty legs —
  the EASY pin + the `.single` clear key work), S-B3 (the all-equal row
  contract), S-C1 (the collar index 23 + consumption), S-C3 (the
  beg-for-food cadence), S-C5 (the ocelot trusting flag), S-F2 (the
  spawn-egg trust offspring — slot-36 fix), S-R1 (the flattened armor
  bundle), S-R1b (the console base matrix). FAILED: S-B1/S-R2 (the
  broadcast window leak — SA-09), S-C2 (the double-send count — fixed to
  all-equal), S-C4 (the scan refutation — SA-08), S-F1 (the Trusted
  double-wrap — SA-07), S-F3 (the variant None form — fixed).
- **Stock run 3 (post-revision)**: `smallanimals_stock1.log` — **15 passed
  / 0 failed / 0 ignored, STOCK EXIT=0** (311.48 s; the authoritative
  log — the driver rewrites it per run). Every witness green against
  unmodified vanilla 26.3, including the renamed S-C4 negative, the
  single-wrapped S-F1 trusted matrix, the drained S-B1/S-R2 windows and
  the all-equal S-C2/S-B3 row contracts. This green baseline is the
  precondition the mutation round judges against.
- **Probes** (standalone reference servers, `reference_server.py serve`):
  `smallanimals_probe.log` (16-value UUID forms REJECTED — "Input is not
  a list of 4 ints"), `smallanimals_probe2.log` (the 4-int forms DECODE
  cleanly — no serialization WARN), `smallanimals_probe3.log`
  (methodology issues — superseded by the world-log diagnosis). The
  authoritative NBT-decode evidence for the S-F1 root cause is the stock
  server world log `smolmc-flat-52263/logs/latest.log` ("Some elements
  are not ints" — the triple-bracket form).
- **Mutation round** (throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-tax-small-animals-mut`,
  baseline integrity pre-verified, judged on the STOCK witness side):
  **26/26 KILLED** (`edge_tax_small_animals_mutations.log`; one mutant
  per assertion family — m01-m07 cat incl. the redesigned S-C4 negative
  flip, m08-m12 fox, m13-m19 bee, m20-m25 rabbit, m26 the support unit
  test). Judge protocol: NO-TEST-MATCH guard (ran==1) + rc!=0 +
  panicked-at + needle + FAILED-this-test; the needle is never echoed
  into the log header. One anomaly, resolved: m03's FIRST verdict was
  SURVIVED-WRONG-NEEDLE — a stale needle (the S-C2 redesign changed the
  message text) while the mutant itself failed+panicked at the intended
  assertion (`edge_tax_small_animals_mut_m03.log`: the out-of-range
  `CollarColor:99` row read WHITE(0) against the mutant's RED(14) —
  the ByIdMap-ZERO discriminator); the needle was corrected and m03
  re-run alone → KILLED (both rounds archived in the log). The mut copy
  was cmp-verified fully restored after the round.
- **Verdict discipline**: every stock failure was root-caused in `unz/`
  (or refuted BY stock and the row redesigned to the real contract); no
  parity test was weakened or skipped; all tests remain AWAITING
  VALIDATION.

## U3 unmask outcomes (bee family, 2026-12-20 — AWAITING VALIDATION)

Wave U3 (`.agent-state/SCOUT_UNMASK_MEMO.md` candidate #12) UNMASKED the 3
BEE rows. Copy `/tmp/vl-work/ent-unmask-u3` @ base `8eb336b`; staging
`.agent-state/agent/runs/unmask-u3-gates/` (MANIFEST-baseline/MANIFEST-final/
REPORT/witnesses/). Mask class was EMERGENT (the shared `summon` helper's
`commands.summon.success` assert — U1 precedent): ZERO test-body change;
the unmask is the support-file mask-text correction + this section.

Basis (re-verified at pinned HEAD): the roster is 39 kinds
(`replication/mobs.rs:44-172`, `from_name` :175-219) and includes BEE
(:102-105; `"bee"` arm :198); the bee is NOT hostile (`is_hostile`
:445-464 → no peaceful refusal); `/summon minecraft:bee` succeeds
(`commands/handlers.rs` summon() :1482-1537). The AngerTime+angry_at NBT
IS parsed (handlers.rs `anger_nbt` :968-981; spawn wiring
`replication/ui.rs` :539-554) and partial bee mechanics EXIST (angry
targeting mobs.rs :2439-2440; sting melee :2696-2711; sting tail :2931-2967
— stinger idx 13 = 1 hardcoded, poison {NORMAL 200 / HARD 360 / EASY none},
flag idx 18 = 4, `entity.bee.sting`, anger clear; post-sting death clock
:2239-2254; damage scaling `gamerules.rs` scale_damage :249-256).

### Gate results (all logs under unmask-u3-gates/witnesses/)

- **Stock-first 3/3 GREEN** (threads=1, exact names, `1 passed` accepted
  only): S-B1 shard-hd1pvpxk 71.06s; S-B2 shard-lvc6n9sq 54.95s; S-B3
  shard-9u5lryms 23.95s — all exit 0.
- **Gate-1**: rustfmt --check --edition 2024 CLEAN (support file);
  cargo check rc=0, 9 warnings ALL pre-existing in production files
  (zero in any small_animals file).
- **smolmc family run on FINAL bytes** (shard-0ukwljod, threads=1):
  16 selected = 1 passed / 15 failed / 15 ignored, exit 101. Per name:
  - **S-B1 `bee_sting_player_full_contract_normal`: DEFECT RED** at
    bee.rs:170 PRECONDITION — "the AngerTime fixture must pair a positive
    anger end (index 19): []". Class **U3-BEE-ANGER-WIRE (MISSING)**: the
    anger NBT IS parsed and `anger_target` set server-side (the summon
    succeeded — the log shows `commands.summon.success[entity.minecraft.bee]`),
    but production NEVER syncs index 19 (no SetEntityData path for the
    anger end time). Downstream asserts (rolling pre-state, final flags,
    quiet window) masked behind the precondition per AGENT_DEBRIEF §7.
  - **S-B2 `bee_sting_difficulty_poison_legs`: DEFECT RED** at bee.rs:466 —
    "LEG 2 — the stinger count steps to 2". Class **U3-BEE-STINGER-ACCUM
    (DISCREPANCY)**: LEG 1 (EASY) PASSED EVERY assert (drop 18.0, no
    poison, stinger Int(1), one sting); LEG 2 (HARD) passed drop 15.0
    (scale_damage ×1.5) + poison 360 (proven: the poison-clear replied
    `commands.effect.clear.specific.success.single`, which requires the
    effect) then failed at the stinger count — production hardcodes
    `entity_data_int(pid, 13, 1)` (mobs.rs:2937) and never accumulates;
    vanilla `LivingEntity.setStingerCount(getStingerCount()+1)` steps 1→2.
  - **S-B3 `bee_anger_and_nectar_flag_wire_matrix`: DEFECT RED** at
    bee.rs:552 — "{anger_end_time:1000000} — index 19 must pair at least
    once, got []". Class **U3-BEE-NBT-TAGS (MISSING)**: the
    `anger_end_time` summon tag is NOT parsed (`anger_nbt` requires
    AngerTime+angry_at; `HasNectar`/`HasStung` likewise unparsed) AND
    index 19 has no wire sync. Bees 2-5 masked behind bee 1.
  - 12 cat/ocelot/fox/rabbit legs: UNCHANGED SETUP MASKS
    (`commands.summon.failed` — kinds absent from the roster;
    edge_drops_support.rs:193 / edge_spawn_support.rs:356).
  - Support unit self-check: GREEN (1 passed).
- **Flips by name**: NONE pass→fail. The 3 bee rows were SETUP-mask reds
  before and are DEFECT reds now (red→red, failure site moved deeper =
  the unmask executed); the 12 non-bee legs stayed masked; self-check
  stayed green. Totals identical to the integrated census
  (1/15/15 rc=101) with the 3 bee failure MODES converted mask→defect.
- **Gate-4 mutation**: NONE by design (pre-existing stock-backed law
  rows — U1/U2 precedent).

### Cat/fox/rabbit leg verification (task requirement)

Cat, ocelot, fox and rabbit are ABSENT from the 39-kind roster (grep: no
`from_name` arms; no enum variants) → their small-animals legs KEEP their
mask claims with mechanism wording (from_name miss →
`commands.summon.failed`, handlers.rs:1505-1506). The support-file mask
text now states this split explicitly; scout Ruling C confirmed for this
family.

## Revision trail

- **r0 (initial delivery)**: 5 new .rs + mod.rs registration + this doc;
  stock runs 1-3 (4/11 → 9/6 → 15/15 authoritative); smol shard uniform
  SETUP-mask (SA-01); mutation 26/26 KILLED (m03 needle episode disclosed);
  gate-1 automated review (fresh non-author session): ACCEPT_WITH_RESIDUALS,
  blocking set empty, D-1..D-7 LOW findings (report:
  `VALIDATION_SMALLANIMALS_GATE1.md`).
- **r1 (micro-correction round, 2026-12-13)**: D-1..D-7 applied, every
  citation re-verified against `unz/` FIRST (bytes-not-memory):
  - D-1 doc Cat mapping → IS_LYING 21 / RELAX 22 / COLLAR 23 / SOUND 24
    (`Cat.java:84-88` declaration order; validator's independent
    `ClassTreeIdRegistry.java:41-47` derivation agrees).
  - D-2 cat.rs comment 24 → 23 (comment-only).
  - D-3 cat.rs message 260 → 230 ticks (re-derived: `steps(b, 230)` is the
    actual window; sounds at T_w+100/T_w+200 per `Cat.java:299-306` +
    `Entity.commonTick:542-553`).
  - D-4 fox.rs message citation → `Fox.java:937 offspring.setAge(-24000)`
    → `AgeableMob.setAge:145-154` (the `DATA_BABY_ID` set is line 150);
    `Animal.java:219` is the GENERIC `spawnChildFromBreeding` path — foxes
    bypass it via `FoxBreedGoal.breed`. DISCLOSED: the validator's
    "comment-only" label is inexact — this site is an assertion MESSAGE
    string (compiled); handled under the equine C-4/C-10 precedent.
  - D-5 reach 0.8286 → **0.82829** at all five sites (computed from the
    EXACT float literals `Mob.java:117`: sqrt(2.0399999618530273) −
    0.6000000238418579 = 0.8282856485…).
  - D-6 `DifficultyCommand.java:42-45` → **44-48** at all six sites (the
    setDifficulty method starts at 44; the already-same check is 47; the
    throw is 48 — the old range covered the register() tail instead).
  - D-7 rabbit S-R2 drop-count message: the cooldown-rejection claim
    replaced by the real protection — the tight window ends 2 ticks after
    the first drop; the next attack attempt is `adjustedTickDelay(20)`
    later (`MeleeAttackGoal.java:147` — the old "10-tick" constant was
    WRONG) + `causeExtraKnockback` (`Mob.java:1505-1506`) delays
    re-approach; the hurt-cooldown delta rule
    (`LivingEntity.java:1293-1300`) remains a documented secondary layer.
    COMPILED change (message string) — conditions byte-identical.
  - **Neutrality proof** (persisted:
    `smallanimals_micro_neutrality_proof.log`): line-count check 7/7 SAME
    (no shifts anywhere); per-site classification — D-1/D-2/D-5/D-6
    comment/doc-only (codegen-neutral), D-3/D-4/D-7 message strings with
    the diff hunks touching ONLY message-text lines (conditions do not
    appear in any hunk).
  - **Needle re-verification**: 26/26 mutation anchors intact + 25/25
    table needles present in the final bytes (m26's needle is the runtime
    default assert_eq text); no needle corrections needed; no mutant
    re-runs needed.
  - **Confirmation re-runs** on the final bytes (lock-held,
    `--ignored --test-threads=1`, log `smallanimals_micro_confirm.log`):
    the three compiled-site scenarios — ALL GREEN on the final bytes
    (`smallanimals_micro_confirm.log`, lock-held, `--ignored
    --test-threads=1`, each ran==1 / EXIT=0): S-C3 beg cadence 85.43 s,
    S-F3 berry breeding 37.69 s, S-R2 engagement 48.11 s.
  - rustfmt re-run on every touched .rs: FMT_CLEAN (persisted
    `smallanimals_fmt_proof.log`); sanitization re-census 0×5; manifest +
    patch re-verified (PATCH-CLEAN at 44f12b1); compile rc=0 (gated).
- **r2 (micro-fix round, 2026-12-13)**: D-8 + FOUR sibling sites fixed
  (one round, not two — per the coordinator's batch-fix mandate). The
  validator's re-audit report: `VALIDATION_SMALLANIMALS_GATE1_REAUDIT.md`
  (RA-1..RA-8 ALL ACCEPT; mandate item 1 answered NO with six-point
  evidence; O-1 style note honored below).
  - **D-8 (support.rs:152, [COMMENT])**: "cooldown
    `adjustedTickDelay(20)` = 10 (146-148)" → "= 20 (MeleeAttackGoal.java:
    146-148; `requiresUpdateEveryTick()` true :101-103 → Goal.java:48-49,
    no halving)". unz-verified FIRST: MeleeAttackGoal.java:100-103 overrides
    `requiresUpdateEveryTick()` → true; Goal.java:48-49
    `adjustedTickDelay = requiresUpdateEveryTick() ? ticks :
    reducedTickDelay(ticks)`; Goal.java:52-54 `reducedTickDelay` =
    ceil-div-2 applies ONLY when the override is false → the cooldown is
    **20** game-ticks. Resolves the internal inconsistency with :149
    ("canUse throttled 20 game-ticks" — verified MeleeAttackGoal.java:38).
  - **Sibling sweep** (patterns: `adjustedTickDelay`, `reducedTickDelay`,
    `ticksUntilNextAttack`, `= 10`, `=10`, `10-tick`, `10 tick`, `10
    game-tick`, `halv`, `per tick`, `every tick`, `each tick`,
    `per-server-tick` over all five .rs + this doc) found FOUR more
    mis-evaluated-tick sites — ALL fixed, all [COMMENT]/[DOC]:
    - S-2 support.rs:137 + S-3 rabbit.rs:288: "canUse re-rolls
      `nextInt(5) != 0` per tick" → "on each canUse evaluation — canUse
      runs on the EVEN id-based ticks only (`Mob.java:791-805`)".
      unz-verified: `Mob.serverAiStep:791-805` odd/even split (odd →
      `tickRunningGoals(false)`: only `requiresUpdateEveryTick` goals
      tick, canUse NOT evaluated; even → `tick()`: canUse evaluation +
      `tickRunningGoals(true)`); `GoalSelector.java:142` gate.
    - S-4 rabbit.rs:317 [COMMENT]: the WHY bound "(4/5)^290 < 1e-28" →
      "(4/5)^150 ≈ 3e-15 (~150 canUse evaluations — the even-id-based-tick
      cadence)". Arithmetic: (4/5)^150 ≈ 2.9e-15; the conclusion
      (acquisition near-certain; S-R2 empirically green) UNCHANGED; no
      assertion depends on the comment.
    - S-5 doc:393 [DOC]: "1/`adjustedTickDelay(30)`=15 roll per tick" →
      "roll per goal-tick (the goal ticks on the EVEN id-based ticks only
      — no `requiresUpdateEveryTick` override, `Goal.java:29-31` +
      `Mob.java:791-805`; effective 1/30 per server tick)". unz-verified:
      `BeeGrowCropGoal` (Bee.java:1255-1324) does NOT override
      `requiresUpdateEveryTick` (the only Bee.java override is :931-934,
      inside `BeePollinateGoal`); the roll is inside `tick()`
      (:1274-1276); the =15 VALUE is correct, the cadence was not.
  - **Verified-correct sites left untouched** (census hygiene):
    support.rs:257 (TemptGoal `reducedTickDelay(100)` = 50 —
    TemptGoal.java:110 exact); doc:151 (fox SleepGoal
    `nextInt(reducedTickDelay(140))` = nextInt(70) — Fox.java:1191/:1197
    exact); rabbit.rs:286/support.rs:135 (`randomInterval 10` →
    `reducedTickDelay(10)` = 5 — NearestAttackableTargetGoal.java:38
    exact); rabbit.rs:312/:364 (r1 text cites `adjustedTickDelay(20)` as
    the CALL, not an evaluated number — RA-7 confirmed); doc:687 (r1 trail
    historical record); cat.rs:361/:404 (harness step semantics, not goal
    ticks).
  - **Neutrality**: all five edits SAME-LINE (line counts unchanged:
    support 495 / rabbit 522 / doc 711 — **6/6 code files SAME + doc
    same-line in-place edit + appended trail**, per O-1 phrasing);
    comment/doc-only → diff proof only, NO re-runs (validator ruling); rustfmt parsed all files clean
    (syntactic proof; comments are lexically stripped — no compile
    needed). Diff + classification persisted:
    `smallanimals_micro_neutrality_proof.log` (r2 section).
  - **Anchors**: 26/26 intact (old×1 uniqueness) on the final bytes; the
    m26 anchor region (support.rs unit test :460-475) untouched by the
    :137/:152 edits; m23/m24 regions (rabbit.rs :360-395) untouched by
    the :288/:317 edits.
