# Entities edge slice `edge_tax_golem` — GOLEM family: SNOW GOLEM (snowball volley at enemies: AddEntity owner-data + motion envelope + shoot-sound pitch band + first-shot 20-tick gate + onHit resolution; water-sensitivity drown 1.0/tick death at 4 HP; snow-layer trail placement + `mobGriefing` gate negative; shear → `carved_pumpkin` drop + pumpkin metadata flip + second-shear PASS) · IRON GOLEM (iron-ingot repair lattice: full-health PASS-before-consume, heal 25, cap 100, consume ordering; crackiness `entity.iron_golem.damage` threshold matrix 0.75/0.5/0.25 with exact-boundary negatives via spaced `/damage`) · COPPER GOLEM (honeycomb-wax/axe-scrape state machine `-1→-2→-1→-2` via level events 3003/3004 + sounds + consume ordering)

Slice: **edge_tax_golem** (entities E-family; entity-type-taxonomy scout
rank-8 row "golem behavior"). Mode: EXPAND/TESTS-ONLY (no production, no
shared-harness application, no existing-test edits). Copy:
`${VL_WORK_DIR:-/tmp/vl-work}/ent-golem` (fresh rsync of main HEAD `12c3839`; `unz` symlinked
read-only; NOT refreshed over unrecovered work). Staging: `staging/` in the
copy (manifest `staging/MANIFEST.sha256`, sha256). All tests are
**gate-1 validated — ACCEPT (2026-12-16, automated non-author review; NOT
independent human review); integrated on main (`aba8a73`, local, NOT
pushed)** (gate results below).

**UNMASK U1 (2026-12-20, this lane)**: the 2 IRON-golem rows are UNMASKED —
the uniform `commands.summon.failed` setup mask premise is stale (iron_golem
is rostered: `MobKind::IronGolem` `replication/mobs.rs:66`, `from_name`
:185; `/summon` succeeds, non-peaceful difficulty — fixture default EASY=1,
`gamerules.rs:185`; hostile :451 is irrelevant at difficulty>0). Dual-flip
outcome: **0/2 green parity — both iron legs stay RED as genuine defects**
(IG-01 heal/repair MISSING, IG-02 crackiness sound MISSING below). The 5
snow/copper legs STAY MASKED (kinds absent from the roster; copper
additionally INFRA-blocked by the harness codec gap). Stock witnesses
re-verified exact FIRST (2/2 `1 passed`, threads=1). See the U1 section.

Files (all new; registered by inserting an alphabetical block in the copy's
`entities/mod.rs` between the equine and land blocks — `equine` < `golem` <
`land`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_golem_support.rs`
  (constants + the wire-index/harness-codec-gap/mask/exclusion inventory;
  1 pure unit test — `edge_tax_golem_support_self_check`: the golem synched
  indices, the antenna slot id + command slot name, the three copper
  level-event ids, the heal/health constants)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_golem_snow.rs`
  (4 dual scenarios — S1 snowball volley launch contract, S2 water-sensitivity
  drown lattice + dry control, S3 snow-layer trail + griefing-gate negative,
  S4 shear drop + second-shear PASS)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_golem_iron.rs`
  (2 dual scenarios — I1 ingot heal lattice (PASS/heal/cap/re-PASS), I2
  crackiness damage-sound threshold matrix with exact 0.25 boundary)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_golem_copper.rs`
  (1 dual scenario — C1 wax/scrape/re-wax ordering matrix with two PASS
  negatives; the antenna-shear row is setup-unreachable, see exclusions)

`mod.rs` lines inserted (exact, rustfmt order):

```rust
mod edge_tax_golem_copper;
mod edge_tax_golem_iron;
mod edge_tax_golem_snow;
mod edge_tax_golem_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 7 scenarios
→ 7 SmolMC tests + 7 stock witnesses + 1 support unit test = **15 registered
tests**.

## Feasibility trace (re-verified from unz/, 2026-12-16)

### SmolMC summonability — MASK INVENTORY (re-verified 2026-12-20, UNMASK U1)

- `MobKind` = 39 kinds (`crates/sessions/src/replication/mobs.rs:44-172`;
  `from_name` :175-219). Historical text below (6-kind era) is SUPERSEDED.
- **iron_golem: UNMASKED.** `MobKind::IronGolem` (:66, hostile `is_hostile`
  :451; `from_name` :185); `/summon` dispatch `handlers.rs summon()`
  :1472-1525 (unknown-kind refusal :1495-1497; peaceful-refusal :1499-1501
  gates on `difficulty()==0` only — the fixture default is EASY=1
  (`gamerules.rs:185 DEFAULT_DIFFICULTY`, cited at the time as "normal" in
  the scout memo; either way not peaceful), NoAI NBT parsed :1500). Summon
  observed `commands.summon.success[entity.minecraft.iron_golem]`; the
  `/damage @e[type=minecraft:iron_golem]` selector leg works (the
  `combat::damage` `selector_mob` path, `commands/combat.rs:29-46` — health
  rows 74.0/70.0 sync). Both iron legs now execute their real assertions
  and stay RED as defects IG-01/IG-02 below.
- **snow_golem / copper_golem: mask STANDS.** Kinds absent from `from_name`
  → `commands.summon.failed` → the shared `summon` helper panics at the
  precondition (uniform MISSING setup mask class, ENT-edge_tame2-01 family).
  The copper row is additionally INFRA-blocked by the harness codec gap
  below. Verified by the original gate-2 run (all masked legs fail at the
  summon with the exact `commands.summon.failed` reply).

### Stock reachability (all server-side, unz/-cited)

- Snow golem: `SnowGolem.java` — `performRangedAttack:127-143` (snowball
  `shoot(xd, yd+yo−y, zd, 1.6F, 12.0F)`; `rangedAttackUncertainty:146-148` =
  12.0; shoot sound `:142`), goal gate `RangedAttackGoal:59` +
  `RangedAttackGoal.java:28-34,91-113` (first shot ≥20 ticks after
  acquisition), water sensitivity `:91-93` + `LivingEntity.java:3356-3361`
  (`isSensitiveToWater && isInWaterOrRain` → `hurtServer(drown, 1.0F)` EVERY
  tick; `Mob.java:506-507` + `Mob.java:1418-1419` + `LivingEntity.java:3261-3264`:
  NoAI keeps `aiStep` but disables the brain/goals), snow trail `:96-124`
  (4 corner cells; at `n+0.5` all four floor to cell `n`; `MOB_GRIEFING`
  gate `:105-107`; default state `layers=1` `SnowLayerBlock.java:32-34`),
  shear `:151-198` + `unz/data/minecraft/loot_table/shearing/snow_golem.json`
  (rolls 1, `carved_pumpkin`).
- Iron golem: `IronGolem.java` — `mobInteract:268-287` (ingot → `heal(25)`
  `:56,276`; PASS-before-consume at full health `:277-279`; repair pitch
  `1.0+(r−r)·0.2` `:280`; consume `:283`), `createAttributes:93` (100 HP),
  `hurtServer:212-221` + `Crackiness.java:7,18-21` (GOLEM 0.75/0.5/0.25,
  strict `<`), `DamageCommand.java:25-27,42-53` (`/damage <t> <a>` via
  `generic()`), `LivingEntity.java:1292-1307` (damage-cooldown gate → 21-tick
  spacing), `LivingEntity.java:1228-1235,1241-1243` (heal + clamp).
- Copper golem: `CopperGolem.java` — `mobInteract:208-265` (honeycomb
  `:235-242` → levelEvent 3003 + `HONEYCOMB_WAX_ON` + `tick=-2`; axes
  `:243-248` → `AXE_SCRAPE` + 3004 + `tick=-1`; de-oxidising axe
  `:250-260` needs weather ≠ UNAFFECTED — fresh is UNAFFECTED `:163`),
  `shear:433-444` (antenna = `EquipmentSlot.SADDLE` `:88`; poppy tag
  `unz/data/minecraft/tags/item/shearable_from_copper_golem.json`; drop at
  +1.5 `:438`), `SlotRanges.java:52` (`"saddle"` → slot 106 for
  `/item replace entity … saddle`), equipment sync
  `LivingEntity.java:3093-3103,3180-3190` (`Cb::Equipment` slot id 7,
  `EquipmentSlot.java:14`).

## Coverage

| Row | Source | Observable | Backend status |
| --- | --- | --- | --- |
| S1 volley | `SnowGolem.java:127-148` + `RangedAttackGoal.java:28-34,91-113` + `Projectile.java:169-171,398-402` + `Snowball.java:110-117` | AddEntity(snowball, data=golem id), window [add+20, add+60], per-axis motion envelope 1.6·dir ± (1.6·0.20673 + 3/32766), 1× shoot 1.0 pitch (1/3, 0.5], EntityEvent(3)+removal ≤60 | gate-3 below |
| S2 water | `SnowGolem.java:91-93` + `LivingEntity.java:3356-3361` | dry control silent; health 3.0/2.0/1.0/0.0 + DamageEvent per tick; death Event(3) at tick 4 | gate-3 below |
| S3 trail | `SnowGolem.java:96-124` + `SnowLayerBlock.java:32-34` | foot cell air → `default_state("minecraft:snow")` ≤2 ticks; `mobGriefing false` golem stays air | gate-3 below |
| S4 shear | `SnowGolem.java:151-198` + loot json | index-16 Byte(0), 1× shear 1.0/1.0, 1× carved_pumpkin item; second shear PASS | gate-3 below |
| I1 heal | `IronGolem.java:56,268-287` + `LivingEntity.java:1228-1243` | PASS at full (no sound/consume); 70→95→100 rows; repair 1.0 pitch (0.8,1.2); ingots 3→2→1→1 | gate-3 below |
| I2 crackiness | `IronGolem.java:212-225` + `Crackiness.java:7,18-21` | damage-sound counts 1,0,1,0,1 at health 74,65,45,25,24 (exact 0.25 boundary) | gate-3 below |
| C1 wax/scrape | `CopperGolem.java:208-289` | 3003/wax_on/consume → PASS → 3004/scrape → 3003/wax_on/consume-to-0 | gate-3 below |

## UNMASK U1 (2026-12-20) — dual-flip outcome per row (iron leg)

Operation: remove the stale uniform SETUP mask premise (emergent — the
`summon` helper precondition), re-verify the summon path (difficulty ≠
peaceful: fixture default EASY=1, `gamerules.rs:185`; synced spawn health
reads: phase-A health rows observed), run stock FIRST, then the unmasked
smolmc side. No assertion touched (comment-only text corrections). Base
`e9f2c1b` + combat-lane working tree; copy `/tmp/vl-work/ent-unmask-u1`.

| Row | Stock witness (exact, threads=1) | SmolMC leg after unmask | Classification |
| --- | --- | --- | --- |
| `iron_golem_ingot_heal_lattice` | PASS `1 passed` (17.25 s, `test-j4__5w8h`) | RED — phase A (full-health PASS) + `/damage 30`→70.0 pass; ingot interact never produces the repair sound/health change | IG-01 MISSING |
| `iron_golem_crackiness_damage_sound_thresholds` | PASS `1 passed` (45.61 s, `test-g1c0smt2`) | RED — phase-0 health 74.0 exact; `entity.iron_golem.damage` rows `[]` at the crossing | IG-02 MISSING |

Shape: **0 green parity / 2 defect reds**, contracts carried (none masked,
none weakened). Evidence: `.agent-state/agent/runs/unmask-u1-gates/`
(stock logs `witnesses/stock-6..7`; smolmc shard `shard-pekm01kp`). No
gate-4 mutation round (task directive). Remaining masked legs: snow (4) +
copper (1) keep the family mask (kinds absent from the roster; copper
additionally INFRA-blocked by the codec gap below) — mechanism wording in
`edge_tax_golem_support.rs` mask inventory.

## Defects

| ID | Class | Vanilla expectation and source | Observed | Test |
| --- | --- | --- | --- | --- |
| GOLEM-01 | MISSING (setup mask) — **PARTIALLY RETIRED by UNMASK U1** | golems summonable + full behaviour (all rows above) | was: `/summon minecraft:<golem>` replies `commands.summon.failed` (no golem kind) — all masked legs fail at the precondition. Now: iron_golem IS summonable (`commands.summon.success[entity.minecraft.iron_golem]` observed) → superseded by IG-01/IG-02; the 5 snow/copper legs keep the mask (kinds absent from `from_name` :175-219) | the 5 `edge_tax_golem_snow_*`/`edge_tax_golem_copper_*` SmolMC legs |
| IG-01 | MISSING (unmask U1) | `IronGolem.mobInteract` (`IronGolem.java:268-287`): iron ingot → `heal(25)` + `entity.iron_golem.repair` sound (pitch band (0.8,1.2)) + `consume(1)`; PASS-before-consume at full health | after `/damage 30` (health 70.0 synced — the damage leg works) the interact with an ingot produces NO repair sound and NO health change within the bounded window (`the repair` not observed within 6 ticks); phase A (full-health PASS) passes — interact surface exists generally (breed family), the golem heal path is absent | `iron_golem_ingot_heal_lattice` |
| IG-02 | MISSING (unmask U1) | `IronGolem.hurtServer` (`IronGolem.java:212-225`) + `Crackiness.GOLEM` (0.75/0.5/0.25, strict `<`): `entity.iron_golem.damage` (1.0/1.0) on every crackiness CHANGE | health rows sync exactly (74.0 at phase 0 — `/damage` + health metadata work) but the crackiness sound rows are `[]` at the NONE→LOW crossing (and every later phase is downstream-masked by the first assert) | `iron_golem_crackiness_damage_sound_thresholds` |

## Exclusions (source-backed, traced)

- **Iron flower offer** (`OfferFlowerGoal.java:32-41`: `isBrightOutside()` +
  `getRandom().nextInt(8000) != 0` ≈ 1/8000 per goal-check tick): unbounded
  RNG, no invariant; non-flaky bounded window (>30k ticks) exceeds the stock
  step budget. AUTHORING §3 exclusion class.
- **Iron persistent-anger expiry** (`IronGolem.aiStep:121-124` →
  `NeutralMob.updatePersistentAnger(level, true)` `NeutralMob.java:63-79`:
  the timer RESTARTS EVERY TICK while a target exists (`:75-78`), so expiry is
  unreachable while targeting; reachable clears (`:93-97` creative/
  spectator/peaceful, `:143-151` player death) are generic player-state
  mechanics. Restart persistence (`:39-57`) has no harness restart facility.
- **Copper oxidation progress** (`CopperGolem.java:66-67,267-289`: ≥
  504000–552000-tick wait) and **statue conversion** (`:291-293`: 0.0058/tick
  RNG): outside any bounded window / no invariant.
- **Copper lightning de-oxidation** (`:459-473`): BLOCKED by the harness
  codec gap below (INFRA) — proposed patch saved, NOT applied.
- **Copper antenna shear** (positive): the only vanilla writer of the
  antenna slot is the iron-golem flower gift (`OfferFlowerGoal.stop:60-65`,
  RNG-excluded above); the `/item replace entity … saddle` surface is
  REJECTED by vanilla 26.3 (observed
  `commands.item.target.failed.known_item[1 minecraft:poppy]`, gate-3 run
  1 + trap 3 below) → setup unreachable, excluded (not deferred).
- **Snow golem melt** (`:100-103` via `EnvironmentAttributes.SNOW_GOLEM_MELTS`
  `world/attribute/EnvironmentAttributes.java:60`: default false; true only in
  desert-like biomes `OverworldBiomes.java:188,275,306` + nether
  `DimensionTypes.java:39`): the flat world is a single non-desert biome.

## Harness codec gap (INFRA — patch proposed, NOT applied)

`CopperGolem` accessors 16/17 use `WEATHERING_COPPER_STATE` /
`COPPER_GOLEM_STATE` (`EntityDataSerializers`, both `ByteBufCodecs.idMapper`
VarInts — `WeatheringCopper.java:84`, `CopperGolemState.java:20`). The shared
`read_meta` (`harness/packets.rs:964-1026`) has no arm for either name
(they ARE in the registry, `generated/ids.rs:7413-7414`) → any `SetEntityData`
carrying them lands in `decode_errors` (`assert_healthy` fails). Fresh copper
golems sync neither accessor (define defaults omitted at pairing), so every
C-row above avoids them. Minimal patch:
`docs/vanilla-likeness/areas/entities-edge_tax_golem-harness.patch`
(add `"COPPER_GOLEM_STATE" | "WEATHERING_COPPER_STATE" =>
MetaValue::Int(r.varint()?)` to `read_meta`). Suite-owner review required;
with it, the lightning de-oxidation row becomes authorable.

## Gates

- Gate 1 (compile): local log (`compile14.log`) rc=0; zero
  warnings from the four new files (the single remaining warning is the
  pre-existing `edge_raid_bottle.rs:362`).
- Gate 2 (SmolMC filter run): local log (`gate2-smolmc-run3.log`)
  — 15 registered, **1 passed** (self-check), **7 failed** (uniform
  `commands.summon.failed` setup mask ×7, GOLEM-01), 7 ignored (stock),
  rc=101.
- Gate 3 (stock `--ignored --test-threads=1`, `VL_REFERENCE_ROOT` = the
  copy, `.tools` symlinked from main read-only):
  local log (`gate3-stock-run3.log`) — **7 passed / 0 failed /
  0 ignored, rc=0, 138.45 s**. Every witness green against unmodified
  vanilla 26.3 (native JDK 25, macOS arm64).
- Intermediate gate-3 runs preserved: `gate3-stock.log` (run 1: 2/6 —
  setup bugs below), `gate3-stock-run2.log` (run 2: 6/1).

### Gate-3 traps found while tracing (stock differential evidence)

1. **Mob health is synched at entity-data index 9, NOT 13.** The wire id
   comes from `SynchedEntityData.defineId` → `ID_REGISTRY.define(clazz)`
   (`network/syncher/SynchedEntityData.java:31,44` — a per-class-tree
   counter fed by STATIC FIELD DECLARATION order, not the
   `defineSynchedData` call order): `LivingEntity.java:184-190` declares
   flags, HEALTH, particles, … so flags=8, **HEALTH=9**. Confirmed by the
   live stock probe (local log (`probe-water.log`): after one
   drown tick `EntityData { values: [(9, Float(3.0))] }` for the golem) and
   consistent with the committed entities E2E note "initial float at
   metadata index 9". The committed `edge_tax_land_allay_support.rs`
   inventory claim "health 13" is WRONG for this build (its own 16/17
   indices are unaffected — the LivingEntity block spans seven ids either
   way); reported to the coordinator, not edited here.
2. **`/gamerule` rule names are snake_case** in 26.3
   (`GameRules.java:56` `registerBoolean("mob_griefing", …)`):
   `gamerule mobGriefing false` replies `command.unknown.argument`.
3. **`/item replace entity <golem> saddle with poppy` is REJECTED by
   vanilla 26.3**: the entity slot collection does not expose the copper
   golem antenna through that surface — observed
   `commands.item.target.failed.known_item[1 minecraft:poppy]` (gate-3 run
   1 log). The only vanilla writer of the antenna slot is the iron golem
   flower gift (`OfferFlowerGoal.stop:60-65`), which is RNG-excluded
   (above) → the C2 antenna-shear row is EXCLUDED (setup unreachable),
   not deferred.
4. **A missing `poke` in the shear scenario** (test-derivation bug, fixed
   within the slice — the interact packet was never sent, so the shear
   never ran; isolated via probes `probe-shear*.log`, which proved the
   mechanism works when the interact is sent). No expectation was weakened.

## Mutation evidence (gate 4)

Form label: **expected-constant** — the only executable form: SmolMC
production has NO golem path (the SmolMC legs are uniform summon masks, so
a production mutation is invisible to them) and the stock backend must stay
unmodified. Throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-golem-mut` (rsync of the final
bytes, APFS-cloned target, deleted after the gate; logs preserved under
local log directory):

- Baseline (final bytes, hash `88e790d2…`):
  `stock_iron_golem_ingot_heal_lattice` PASS (`mut-baseline.log`,
  `mut-revert.log`).
- Mutant: heal expectation `Some(95.0)` → `Some(96.0)` (hash `df59efc7…`)
  → the witness FAILED at the intended phase-B health assertion with
  vanilla's true value `left: Some(95.0)` vs `right: Some(96.0)`
  (`mut-mutant2.log`) — killed.
- Revert: hash back to `88e790d2…` (matches the staged manifest byte for
  byte) → PASS (`mut-revert.log`).
- Note: an early mutant run (`mut-mutant.log`, "PASS") used a stale
  `target/debug` binary instead of test.sh's
  `target/vanilla-likeness-opt` binary — discarded; the correct-binary run
  above is the evidence.

## Open questions

- None blocking. The copper de-oxidation row awaits the suite-owner decision
  on the `read_meta` patch.

## Status

All 7 rows **gate-1 validated — ACCEPT (automated non-author review; NOT
independent human review); integrated on main (`aba8a73`)** — gates 1-4
executed (compile clean,
SmolMC uniform summon mask, stock 7/7 green, expected-constant mutation
killed + reverted with hash match). The drown row's reviewer cadence
contradiction was resolved on reproduced evidence (per-call window
semantics; docblock corrected comment-only) and WITHDRAWN; the
WEATHERING_COPPER_STATE/COPPER_GOLEM_STATE harness patch rides as a
recorded proposal (not applied) for the de-oxidation follow-up.

**UNMASK U1 update (2026-12-20)**: the iron-golem leg (I1/I2) is unmasked —
stock 2/2 re-verified exact first, smolmc legs 0/2 green / 2/2 defect red
(IG-01/IG-02, above); snow/copper legs remain masked (roster-absent; copper
INFRA-blocked). All rows remain **Awaiting validation** (independent review
pending); no production change; no assertion weakened.