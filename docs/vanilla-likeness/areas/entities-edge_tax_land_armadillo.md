# Entities edge slice `edge_tax_land_armadillo` — TYPE-AXIS LAND-ARMADILLO family: ARMADILLO_STATE wire/NBT-load matrix + first-tick unroll of a summoned scared armadillo + exact-tick shed scute (scute_time NBT) + attack→roll→scared exact-tick chain + scared reduced-hurt-sound branch + brush scute/sound contract + baby brush rejection + empty death-loot negative

Slice: **edge_tax_land_armadillo** (entities E-family; entity-type-taxonomy
scout gap row "armadillo state/brush/scute" — no pre-existing BEHAVIORAL
witness (grep-verified 2026-12-16: no `edge_*armadillo*` files; the only
`armadillo` hits inside `entities/edge_*` are data/attribute rows —
edge_loot2_rows.rs:92, edge_sync2_rows.rs:87, attr_base_rows.rs:520,
edge_natspawn_support.rs:269, edge_evt_rows.rs:1012). Mode: EXPAND/TESTS-ONLY (no production, no
shared-harness, no existing-test edits). Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-armadillo`
(fresh rsync of main HEAD `ab36328`; `unz` symlinked read-only; the copy was
NOT refreshed over unrecovered work). Staging:
`staging/` in the copy (manifest `staging/MANIFEST.txt`, sha256). All tests
are **gate-1 validated — ACCEPT (2026-12-16, automated non-author review;
NOT independent human review); integrated on main (`cffd847`, local, NOT
pushed).** The 7 SmolMC reds are the uniform `commands.summon.failed` D1
setup mask (armadillo absent from `MobKind` + the summon roster), not
weakened; the unit self-check leg passes (pure local arithmetic).

Files (all new; registered by inserting an alphabetical block in the copy's
`entities/mod.rs` between the equine and livestock blocks):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_land_armadillo_support.rs`
  (constants + the wire-shape/loot/mask inventory; 1 pure unit test —
  `edge_tax_land_armadillo_support_self_check`: the scared-damage port and
  the four enum ids)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_land_armadillo_state.rs`
  (4 dual scenarios — S1 state NBT pairing matrix, S2 first-tick unroll,
  S3 exact-tick shed scute + baby negative, S4 attack→roll→scared +
  reduced-hurt + idle control)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_land_armadillo_brush.rs`
  (3 dual scenarios — B1 brush scute ×2, B2 baby brush rejection, B3
  empty death-loot negative)

`mod.rs` lines inserted (exact, rustfmt order):

```rust
mod edge_tax_land_armadillo_brush;
mod edge_tax_land_armadillo_state;
mod edge_tax_land_armadillo_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 7 scenarios
→ 7 SmolMC tests + 7 stock witnesses + 1 support unit test = 15
registered tests.

## Feasibility trace (re-verified from unz/, 2026-12-16)

### SmolMC summonability — SETUP MASK (uniform `commands.summon.failed`)

- `MobKind` = exactly 6 kinds (cow/pig/sheep/zombie/skeleton/creeper —
  `crates/sessions/src/replication/mobs.rs:43-50`); NO armadillo kind.
- `/summon` special roster (`crates/sessions/src/commands/handlers.rs:854-877`):
  tnt/lightning_bolt/snowball/egg/ender_pearl/arrow ONLY; `armadillo` falls
  to `MobKind::from_name` → None → `commands.summon.failed`
  (`handlers.rs:881-886,913-914`).
- `armadillo`/`armadillo_scute`/`armadillo_spawn_egg` appear ONLY in the
  command-argument registries (`commands/registries.rs:237,290,389`) and
  the protocol item catalog — no spawn path, no scute drop, no state
  machine, no peek concept anywhere in production (grep-verified).
- Consequence: EVERY SmolMC leg panics at the first `/summon` with the
  vanilla-key SETUP message (the documented MISSING FUNCTIONALITY
  setup-mask class, ENT-edge_tame2-01 family). The stock witnesses carry
  the contract.

### Stock reachability (all server-side, unz/-cited)

| Mechanism | Source | Asserted here |
|---|---|---|
| ARMADILLO_STATE wire index 18, ids IDLE 0 / ROLLING 1 / SCARED 2 / UNROLLING 3 | `Armadillo.java:70,94-97,404-429,433`; `EntityDataSerializers.java:126` | S1 |
| `state` NBT load (StringRepresentable names; default-omitted pairing) | `Armadillo.java:267-273,431`; `ServerEntity.java:97` | S1 |
| First-tick unroll (CORE one-shot, no danger → `rollOut`) | `ArmadilloAi.java` (ARMADILLO_ROLLING_OUT); `Armadillo.java:285-291` | S2 |
| Shed scute at exact tick (`--scuteTime <= 0` per entity tick; NBT `scute_time`) | `Armadillo.java:148-155,160-162,263,270-272` | S3 |
| Shed loot = 1 `armadillo_scute` (gift table) | `unz/data/minecraft/loot_table/gameplay/armadillo_shed.json`; `BuiltInLootTables.java:104` | S3 |
| SCUTE_DROP sound 1.0 / pitch (rand−rand)·0.2+1.0 | `Armadillo.java:150` | S3 |
| Reset ≥ 6000 ticks (`nextInt(6000)+6000`) | `Armadillo.java:160-162` | S3 negative window |
| Baby never sheds (`shouldDropLoot` = !baby && mobDrops) | `LivingEntity.java:592-594`; baby = negative `Age` (`AgeableMob.java:145-151,176-182`) | S3 baby row |
| Attack → `actuallyHurt` → `rollUp` (LivingEntity attacker, canStayRolledUp) | `Armadillo.java:275-283,303-316,348-350` | S4 |
| ROLLING→SCARED at inStateTicks > 10 (+ LAND iff onGround) | `Armadillo.java:107-109,119-126,175,412`; `ArmadilloAi.java` | S4 exact tick |
| Scared hurt branch: (dmg−1)/2 damage; HURT_REDUCED vs HURT sound | `Armadillo.java:294-300,373-375` | S4 |
| Brush loot = 1 `armadillo_scute` (entity_interact table) + BRUSH sound 1.0/1.0 | `Armadillo.java:319-328,330-346`; `unz/data/minecraft/loot_table/brush/armadillo.json`; `BuiltInLootTables.java:117`; `Entity.java:1611-1614` | B1 |
| Brush works while scared (branch precedes the isScared FAIL) | `Armadillo.java:322,326` | documented only (brush.rs:28-29) — B1 never scares |
| Baby rejects brush (gate first; no loot, no sound) | `Armadillo.java:331-333` | B2 |
| Death loot table EMPTY (no pools) → no items on kill; DEATH sound 1.0/(0.8,1.2) | `unz/data/minecraft/loot_table/entities/armadillo.json`; `Armadillo.java:368-370`; `LivingEntity.java:2201-2205` | B3 |
| `armadillo_food.json` = spider_eye (breed food — NOT covered, see below) | `unz/data/minecraft/tags/item/armadillo_food.json` | — |

## Witness list → unz citations

1. `armadillo_state_nbt_pairing_matrix` — S1 above (Armadillo.java:267-273,404-433; ServerEntity.java:97).
2. `armadillo_scared_summon_unrolls_at_first_tick` — S2 (ArmadilloAi ARMADILLO_ROLLING_OUT; Armadillo.java:285-291; LivingEntity.java:2453-2459).
3. `armadillo_shed_scute_exact_ticks` — S3 (Armadillo.java:148-162; armadillo_shed.json; LivingEntity.java:592-594).
4. `armadillo_attack_roll_scared_hurt` — S4 (Armadillo.java:275-316,348-350,373-375; ArmadilloAi BallUp; DamageCommand.java:28).
5. `armadillo_brush_drops_scute_with_sound` — B1 (Armadillo.java:319-346; brush/armadillo.json).
6. `armadillo_brush_on_baby_is_rejected` — B2 (Armadillo.java:331-333; AgeableMob.java:145-151).
7. `armadillo_death_drops_no_scute` — B3 (entities/armadillo.json; Armadillo.java:368-370; LivingEntity.java:2201-2205).

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
|---|---|---|---|---|---|
| ENT-edge_tax_land_armadillo-01 | MISSING (setup mask) | all 7 SmolMC legs | `/summon minecraft:armadillo` → `commands.summon.success` (SummonCommand; EntityTypes.ARMADILLO) | SmolMC replies `commands.summon.failed` (MobKind has no armadillo — replication/mobs.rs:43-50; handlers.rs:854-877) | `armadillo --test-threads=2` on the copy's test binary |

(Stock-witness results and any further defect rows are appended by the gate
runs below — gate-1 validated, see the status line above.)

## Gate results

### Gate-1 compile (2026-12-16, copy)

`cargo test -p smolmc-sessions --features vanilla-likeness --no-run`
rc=0; the ONLY warning in the build is pre-existing
(`edge_raid_bottle.rs:362` unused variable — NOT a slice file). Zero
warnings from the three slice files. Test binary:
`target/debug/build/smolmc-sessions/f3648ab460b4027c/out/smolmc_sessions-f3648ab460b4027c`
(the feature-gated suite; the default-feature binary does not contain it).

### Gate-2 SmolMC filter run (2026-12-16, log `staging/gate2_smolmc.log`)

`armadillo --test-threads=2` → **1 passed / 7 failed / 7 ignored**, rc=101.
The 1 pass is the support self-check unit test; all 7 scenario legs fail
at the FIRST `/summon minecraft:armadillo` with the uniform
`commands.summon.failed` SETUP mask (ENT-edge_tax_land_armadillo-01 — the
predicted D1 mask class, verified by the feasibility trace: MobKind has
no armadillo). No assertion ever executed on SmolMC — the mask lands
before any contract row.

### Gate-3 stock witnesses (log `staging/gate3_stock.log`)

**Final (2026-12-16, `--test-threads=2`, 81.42 s): 7/7 PASS, rc=0.**
Every witness green against unmodified vanilla 26.3 (VL_REFERENCE_ROOT =
the copy; `.tools/mc-26.3` symlinked read-only from the main checkout;
native JDK 25). Intermediates below — all four root causes were fixed in
the SLICE files (no expectation weakened; two fixes were corrections of
MY OWN vanilla derivation, one a harness-shape discovery, one a window
widening around an observed removal latency):

**Run 1 (84.52 s): 3/7 green.** Two harness-shape root causes:

1. **The ARMADILLO_STATE wire value is an INT, not a byte**: the
   pairing rows read `(18, Int(1))` / `(18, Int(2))` / `(18, Int(0))`
   (S1/S2/S4 dumps) — consistent with `EntityDataSerializer.forValueType`
   over the idMapper STREAM_CODEC VarInt (`EntityDataSerializers.java:126`,
   `Armadillo.java:433`). The `Byte`-matched readers returned `None`;
   fixed to `MetaValue::Int` (support `last_state` + state `state_rows`).
2. **`/damage 2 100` → `argument.entity.notfound.entity`**: a bare
   numeric entity id is not a valid `EntityArgument` (gate3 log); the
   UUID form `damage <uuid> 100` is (the aquatic nautilus row pins the
   same form — `edge_tax_aquatic_nautilus.rs:96`). Fixed in S4 + B3 via
   `uuid_str`.

**Run 2 (94.36 s): 5/7 green.** Remaining two, root-caused from the dumps:

3. **S4 exact-tick anchor (two corrections)**: first anchored on the
   AddEntity tick (missed by one — the tracker can pair AddEntity late);
   then anchored on the roll-sound tick with +11 (missed by one — MY
   vanilla derivation had the increment order wrong). The source-correct
   chain: `Armadillo.tick` (`Armadillo.java:164-176`) runs `super.tick()`
   FIRST (reaching customServerAiStep → BallUp.tick) and increments
   `inStateTicks` AFTER — the BallUp check sees k−1 at entity tick k, so
   `shouldSwitchToScaredState` (k−1 > 10) fires at k = 12: SCARED at
   attack tick + **12** EXACTLY. Stock-verified: roll T=21 → SCARED t33 +
   LAND (1.0/1.0) t33. The wait is permissive (any SCARED row) and the
   EXACT assert carries the observed tick in its message (no bare
   timeouts).
4. **B3 removal latency**: the kill stamps DEATH sound + EntityEvent 3 +
   DYING pose + health 0 immediately (`LivingEntity.die` only sets
   `dead`/DYING — `LivingEntity.java:1581-1615`), but RemoveEntities did
   NOT arrive within 5 ticks (corpse kept ticking physics t21-t26+). The
   window was extended to 30 ticks (observation, not a weakened
   expectation — the load-bearing asserts are the DEATH sound and ZERO
   item entities; removal is bounded-waited, not exact-tick). Retry log
   `staging/gate3_retry_death.log`: green.

### Gate-4 mutation (expected-constant form — the only executable form)

Form label: **expected-constant**. An implementation mutation is NOT
executable here: SmolMC production has no armadillo path (the SmolMC legs
are setup masks before any contract row), and the stock backend runs
UNMODIFIED vanilla 26.3 (jar), so a production edit cannot reach either
leg. The mutation therefore targets the test's own expected constant:

- **M1** (`staging/gate4_mutation.log`): `let want = t0 + 12;` →
  `t0 + 13` in `edge_tax_land_armadillo_state.rs` (S4 exact-tick
  transition). Mutant sha256 `991eb0d2efd7b76ad1023640fc55d7beeb54c07951824af7a4fd6df62db13e73`
  (`staging/mutation_mutant.sha`); pre-mutation sha256
  `386298f4f72c0ca98cbce9742982fdba90fe27e84c7e9f4041c2843a7af5a1a7`
  (`staging/mutation_pre.sha`). Result: **KILLED** — failed at the
  INTENDED assertion (state.rs:423, "the SCARED row must land at
  attack+34 EXACTLY ... got [(33, 2)]"), rc=101.
- Revert + hash verify: reverted file diffs CLEAN against the pre-mutation
  sha (REVERT_VERIFIED); rebuild rc=0; companion re-run
  `stock_armadillo_attack_roll_scared_hurt` **GREEN** rc=0
  (`staging/gate4_mutation_companion.log`).

## Not yet covered (source-backed exclusions)

- **Peek / EntityEvent 64 cycle**: `ArmadilloBallUp.pickNextPeekTimer` =
  SCARED.animationDuration (50) + `nextIntBetweenInclusive(100, 400)` ≥ 150,
  and the peek fires only while `dangerTickCounter > 75` — DANGER memory is
  set with expiry 80 (`Armadillo.java:307`) — so a SINGLE scare can never
  produce a peek; continuous danger refresh is required, and every refresh
  is an `actuallyHurt` — and bare-hand hits on a SCARED armadillo deal
  `(1−1)/2 = 0` damage, while the 10-tick damage cooldown
  (`LivingEntity.java:1293-1307`) blocks sub-cooldown re-hits, so refresh
  cadence ≥ 11 ticks can never keep the counter > 75; `/damage`-based
  refresh kills the 12.0-HP mob (`Armadillo.java:90`) in 6 accepted hits
  (2 dmg each while scared), far below the ≥ 150-tick window. Needs a
  health-boost fixture (`/attribute`/effect) — deferred, documented rather
  than guessed.
- **Scare-by-approach** (`isScaredBy` Armadillo.java:243-257: player
  sprint/passenger/spectator + bbox inflate 7/2/7; undead; lastHurtBy):
  sensor-driven (`SensorType.ARMADILLO_SCARE_DETECTED`) — movement-state
  dependent, churn-fragile; the attack-driven scare covers the state
  machine deterministically.
- **Breeding** (`armadillo_food.json` = spider_eye; AnimalMakeLove): T2,
  deferred (the edge_breed family owns the generic love/baby wire rows).
- **Ambient/step/eat sounds**: RNG cadence (`Mob.aiStep` ambient
  `setAmbientSound` interval, `playStepSound` 0.15 volume on movement) —
  not exact-assertable in a bounded window; `getVoicePitch` baby variant
  ((rand−rand)·0.2+1.5 — LivingEntity.java:2457-2459) recorded, unasserted.
- **Brush durability** (16/use of 64 — `Armadillo.java:323`,
  `Items.java:1915`): the harness item rows carry name/count only —
  durability loss is not wire-observable here.
- **`canStayRolledUp` negatives** (panicking/liquid/leashed/passenger —
  Armadillo.java:348-350): each needs its own fixture; recorded.
- **Shed RNG window** [6000, 11999]: only the NEGATIVE (no re-shed in
  < 6000) is asserted — the raw value is RNG (`Armadillo.java:160-162`).
- **`hurtServer` halved AMOUNT**: entity health is not wire-synced for
  non-players — the HURT_REDUCED sound branch is the observable contract.
