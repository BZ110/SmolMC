# Entities edge slice `edge_tax_monsters_witch` — WITCH (ranged monster family: fresh-witch wire pairing {9}=26.0 under NON-DEFAULT-value semantics — the Raider-16 / Witch-17 false defaults never sync and the accessor space ENDS at 17 — heal-drink cycle (the using-item wire-17 TRUE→FALSE pair at EXACTLY T+33, the WITCH_DRINK sound vol 1.0 pitch (0.8,1.2) and the MAINHAND POTION→empty equipment at EXACTLY T+1 carrying the HEALING potion id 24 — the sole eligible branch pins the TYPE; dist 8 — 0.05/tick, window 400t, miss ≈1.23e-9) — close-geometry splash throw (the POISON branch at dist 6 < 8 + victim health 20 ≥ 8: the splash_potion AddEntity + the WITCH_THROW sound + the projectile's wire-8 item stack carrying `potion_contents` with the POISON registry id 28; the flight is RNG uncertainty 8.0 — no direction/landing assertion) — retaliation Raider-ignore pair (a witch hurt by a PILLAGER — a Raider — NEVER arms, `HurtByTargetGoal(this, Raider.class)`; hurt by a BLAZE it DOES → it throws at the attacker; the op sits 21.4 blocks from both, BEYOND the FOLLOW_RANGE 16, so the hurt-by goal is the ONLY possible target source) — kill matrix (player-kill XP 5 → {3,1,1} mergeable under the 1/40 orb-merge law + the no-condition loot table + the death sound band; the `/kill` negative drops ZERO orbs BUT STILL drops loot — the witch-table contrast vs the hoglin `killed_by_player` gate) — fire-branch drink under NoAI (the `{Fire:200}` fixture burns the witch from tick 1 — `remainingFireTicks % 20 == 0` — the drink body runs despite NoAI because it is gated only by `isAlive && !isClientSide`; P(drink/tick) = 0.15 + 0.85×0.05 = 0.1925, window 250t, miss ≈6.1e-24; the drink stack's potion id is bounded {11, 24} — the self-effect APPLICATION is the oracle gap))

## U4 UNMASK STATUS (2026-12-20, base `366a5ec`, copy `ent-unmask-u4`) — Awaiting validation

**The uniform D1 mask described in the header below is STALE and RETIRED.**
The witch IS in the CURRENT `MobKind` roster — 39 kinds (`replication/mobs.rs`
enum :44-172, `from_name` :175-219; Witch variant :77-80, from_name arm
:192) — so the EMERGENT summon mask (shared `edge_spawn_support::summon` →
`ok(..., "commands.summon.success")`) no longer fires; current refusal cites:
`commands.summon.failed` at `commands/handlers.rs:1506`, peaceful at :1510.
The mask was EMERGENT (zero explicit `require_*` calls in the family) — the
unmask needed NO test-body change for W1/W2/W3/W5. The header's
"absent from BOTH summon rosters / 16 variants" enumeration below is
historical (superseded; kept for the record).

**Gate record (U4):** stock-first 6/6 EXACT witnesses, threads=1, each
`test result: ok. 1 passed` (logs
`.agent-state/agent/runs/unmask-u4-gates/witnesses/stock-w{1..6}-*.log`,
base bytes). Exploratory smolmc-side run on base bytes recorded the
failure modes (`explore-smolmc-w{1..6}-*.log`); the re-masks below were
then applied and the FINAL-bytes gate re-run (REPORT.txt +
`final-gate2-smolmc.log`). rustfmt 1.10.0-stable (58cf8f9c35) `--edition
2024` CLEAN on both edited files; cargo check clean (no new warnings).

**Per-row outcome (flips by NAME; no inherited pass→fail flips):**

| Row | Stock-first | SmolMC-side FINAL outcome | Classification |
| --- | --- | --- | --- |
| W1 pairing | 1 passed | **GREEN parity** (`sc_witch_wire_pairing_health26_using_item_17_ends_at_17` passed — SmolMC pairs {9}=26.0, accessor space ends at 17) | green parity |
| W2 heal-drink | 1 passed | defect red @ `edge_drops_support.rs:193`: SETUP `/damage @e[name=Wd,…]` → `argument.entity.notfound.entity` | **MISSING** — `/damage` mob-targeting surface absent (`commands/combat.rs` `selector_mob` :29-46 resolves `Filter::Type` only; `CustomName` not parsed by the summon path); the drink mechanics are DOWNSTREAM-MASKED behind the dead driver. U1 AS-01 precedent (same shape shipped as defect red). |
| W3 splash-throw | 1 passed | defect red: `the witch's first splash throw` not observed within 160 ticks | **MISSING** — witch ranged-throw AI absent; the window ran on a VALID scene (witch + player summoned, geometry live) — genuine behavioral absence. |
| W4 retaliation | 1 passed | **RE-MASKED** (setup-blocked): the pillager Raider fixture is ABSENT from the roster → the row never executes (`/summon minecraft:pillager` → `commands.summon.failed` @ `edge_spawn_support.rs:356` in the exploratory run); re-masked via the precise `require_pillager_surface` (ENT-edge_witch-01) per the U2 ruling. The row is DOUBLY blocked: the `/damage @e[name=…]` driver surface is also absent. | SETUP MASK (U2 EV-precedent) |
| W5 kill-matrix | 1 passed | defect red @ `edge_drops_support.rs:193`: SETUP `/damage @e[name=Wk1,…]` → `argument.entity.notfound.entity` | **MISSING** — same `/damage` surface gap as W2; XP-orb / loot-table / death-sound mechanics DOWNSTREAM-MASKED. U1 AS-01 precedent. |
| W6 fire-drink | 1 passed | **RE-MASKED** (setup-blocked): the `{Fire:200}` fixture premise is UNMATERIALIZABLE — the summon parser DROPS `Fire` (no Fire parse at the pin; vanilla reads it at `Entity.java:2342`) → the witch never burns; the exploratory run's drink-window timeout was VACUOUS (no fire + undamaged + NoAI + no water → no drink branch eligible even with a perfect drink AI — P(drink/tick)=0 structurally). Re-masked via `require_fire_fixture_surface` (ENT-edge_witch-01) per the U2 ruling (never ship setup-blocked reds). | SETUP MASK (fixture surface absent) |

**Defects added by U4 (classes per AUTHORING §6):**

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| U4-D1 | MISSING | `sc_witch_heal_drink_cycle_using_item_32_sound_equipment` | `/damage @e[name=…] <n> <type> by @s` targets the named mob (`DamageCommand` grammar; the row's damage driver) | `argument.entity.notfound.entity` — `selector_mob` (`commands/combat.rs:29-46`) resolves `Filter::Type` only; `CustomName` not parsed by the summon path | `sc_witch_heal_drink_cycle_using_item_32_sound_equipment` (base bytes, log `explore-smolmc-w2-heal-drink.log`) |
| U4-D2 | MISSING | `sc_witch_splash_throw_poison_close_add_entity_sound_item` | witch throws a splash_potion at a player within 10 blocks (`Witch.performRangedAttack :205-244` + `RangedAttackGoal` cadence) | no splash AddEntity within 3 of the witch in 160t (no witch ranged AI in SmolMC) | `sc_witch_splash_throw_poison_close_add_entity_sound_item` (base bytes, log `explore-smolmc-w3-splash-throw.log`) |
| U4-D3 | MISSING | `sc_witch_kill_matrix_xp5_loot_kill_negative_still_drops` | same `/damage` driver as U4-D1; downstream XP 5 → {3,1,1} (`Monster.java:34`), no-condition loot (`witch.json`), death sound | `argument.entity.notfound.entity` at the K1 kill driver; XP/loot/sound mechanics downstream-masked (witch loot `mobs.rs` `Self::Witch => vec![]` "not modelled") | `sc_witch_kill_matrix_xp5_loot_kill_negative_still_drops` (base bytes, log `explore-smolmc-w5-kill-matrix.log`) |
| U4-M1 | SETUP MASK (re-mask, not a defect red) | `sc_witch_retaliation_raider_ignore_non_raider_arms_throw` | — | pillager absent from the 39-kind roster → the Raider-attacker fixture unsummonable; `/damage` driver also absent | precise mask `require_pillager_surface` (support) |
| U4-M2 | SETUP MASK (re-mask, not a defect red) | `sc_witch_fire_branch_drink_noai_oracle_gap` | — | `{Fire:...}` summon NBT dropped → burning premise unmaterializable; drink window vacuous | precise mask `require_fire_fixture_surface` (support) |

The MISSING-vs-DISCREPANCY labelling of U4-D1 (command-surface gap vs
selector-modelling choice) is left to the parent (U1 AS-01 precedent).
Gate-4 mutation: NOT PERFORMED by the task directive (pre-existing
stock-backed law rows; the slice's original M1-M4 mutation record below
stands as the historical evidence).

Slice: **edge_tax_monsters_witch** (entities E-family; entity-type-taxonomy
scout row: `SCOUT_ENTITIES_REMAINING.md` witch row — fully readable in
`unz/`; the ranged-monster wave follows the blaze/hoglin/piglin pattern:
stock witnesses carry the contract, SmolMC reds are the uniform D1 setup
mask).
Mode: EXPAND/TESTS-ONLY (no production, no shared-harness application, no
existing-test edits). Copy: isolated copy `ent-witch` under the vl-work dir
(rsync of main HEAD `65d41cd` + the 19 concurrent working-tree production
changes, carried as-is; NOT refreshed over unrecovered work).
Staging: local gate-run logs (manifest
`MANIFEST.txt`, sha256 copy-root-relative; `MOD_RS_INSERT.txt`;
`mutate.sh`; build lock). All tests are **Awaiting validation**.
The SmolMC reds are the uniform `commands.summon.failed` D1 setup mask —
the witch is absent from BOTH summon rosters (`replication/mobs.rs:44-76`
MobKind = 16 variants cow/pig/sheep/zombie/vindicator/skeleton/creeper/
blaze/wither_skeleton/armor_stand/item_frame/glow_item_frame/painting/
leash_knot/oak_boat/minecart — no witch;
`commands/handlers.rs` `summoned()` = tnt/lightning_bolt/snowball/egg/
ender_pearl/arrow) — not weakened; stock carries the contract (the
accepted blaze/hoglin pattern).

Files (all new; registered by inserting a block in the copy's
`entities/mod.rs` AFTER the `edge_tax_monsters_ranged_shulker_guardian_support`
line and BEFORE the `edge_tax_small_animals_bee` line — the slice sorts
monsters < small against the CURRENT mod.rs, anchor verified 2026-12-17):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_witch_support.rs`
  (constants + wire-index derivation for the Witch chain / summon-NBT
  determinism (`Fire`/`NoAI`/`PersistenceRequired`/`CustomName`) / D1 status /
  drink+throw+goal+retaliation+XP+loot+sound surfaces / exclusions / cells;
  self-check)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_witch_core.rs`
  (6 dual scenarios + the area-local `nearest_cell_sound`/`first_using_true`
  helpers; `summon` imported explicitly from `edge_spawn_support` — the
  blaze/hoglin chain import pattern)

Chains `edge_tax_monsters_blaze_support::*` (the SAME chain the hoglin and
piglin supports use: blaze → shulker-guardian → golem → equine → tame2 →
breed → drops; verified link-by-link 2026-12-17).

`mod.rs` lines inserted (exact):

```rust
mod edge_tax_monsters_witch_core;
mod edge_tax_monsters_witch_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 6 scenarios →
**12 registered tests** (+1 support self-check = 13 total registrations).

## Feasibility trace (re-verified from unz/, 2026-12-17)

**SmolMC summonability — NEGATIVE (verified, not assumed).** `MobKind::from_name`
covers the 16 roster variants (`replication/mobs.rs:44-76` — none is
witch) → `witch` = `InvalidRequest`; `/summon minecraft:witch ...` → `summoned()` None →
`commands.summon.failed`. The `summon` helper requires
`commands.summon.success`, so every SmolMC-side test fails at the summon
precondition with the MISSING FUNCTIONALITY message (uniform D1; the
accepted blaze/hoglin pattern — gate-2 round-1 live-verified the same shape:
1 self-check pass + 6 uniform reds @ `edge_spawn_support.rs:356`, rc=101).

**Stock reachability — POSITIVE.** `/summon <type> <pos> <nbt>` with NBT
runs `SummonCommand.createEntity(..., finalize = false)`
(`SummonCommand.java:39-47`) → `finalizeSpawn` NEVER runs; the NBT is read
by `loadEntityRecursive`: `Fire` (TICKS — `Entity.java:2342`
`getShortOr("Fire", 0)`; written `:2252`), `NoAI` (`Mob.java:459`),
`PersistenceRequired`, `CustomName` (the `/damage @e[name=...]`
disambiguation — the hoglin trap #16/#21 form: ONE quote layer
`CustomName:"Wa"`, NOT `CustomName:'"Wa"'`).

**Deterministic fixtures.** Hit/kill: `/damage @e[name=...,limit=1] <n>
minecraft:generic by @s` (`DamageCommand.java:24-28` — the grammar
`damage <target> <amount> [<type>] [by <entity>]`; the `by` leg `@s` arms
`lastHurtByPlayerMemoryTime`, the hoglin-proven form). Retaliation:
`damage @e[name=Wa,limit=1] 1 minecraft:player_attack by
@e[type=minecraft:pillager,limit=1]` — the source leg makes the pillager
the `lastHurtByMob` (`LivingEntity.resolveMobResponsibleForDamage
:1470-1478`).

**Registry anchors.** `EntityTypes.WITCH :343` — `MobCategory.MONSTER`,
sized 0.6×1.95, eyeHeight 1.62, `clientTrackingRange(8)` (CHUNKS —
`EntityType.java:633` the builder arg is `clientChunkRange` → 8 chunks =
128 blocks of tracking), `notInPeaceful()`, NO `fireImmune()`, NO
`dontTrackDeltas()`. Peaceful: `/summon` of a `notInPeaceful` type FAILS
(`SummonCommand.java:34,55-56`); the witch is in `edge_spawn_support.rs`
`NOT_IN_PEACEFUL` (verified in this copy) → no peaceful row in this wave
(dedup `edge_spawn_summon.rs` peaceful-refusal pattern).

**Fire fixture arithmetic.** `Entity.baseTick` burns when
`remainingFireTicks % 20 == 0` (`Entity.java:582-590`) → `{Fire:200}`
(200 % 20 == 0) damages the witch on the FIRST server tick (1.0 per
20-tick mark) — the W6 "health < max" precondition materialises at tick 1,
before any drink roll can fire.

## Coverage

| # | Mechanic | Vanilla source (`unz/`) | Test(s) | Boundaries / paths covered |
| --- | --- | --- | --- | --- |
| W1 | fresh-witch wire pairing {9}=26.0, accessor space ENDS at 17 | `Witch.java:53,80-83` (DATA_USING_ITEM 17), `Raider.java:48,73-76` (IS_CELEBRATING 16), `PathfinderMob`/`Monster`/`PatrollingMonster` define NOTHING (whole-file `defineId` greps), `ServerEntity.java:97,415` + `SynchedEntityData.getNonDefaultValues :103-115`, `Witch.createAttributes :108-110` (MAX_HEALTH 26), `LivingEntity.java:331` (SYNCHED health default 1.0F — the 20.0 is the ATTRIBUTE default) | `sc_/stock_witch_wire_pairing_health26_using_item_17_ends_at_17` | set == {9} EXACTLY (false defaults never sync); wire 9 == 26.0 f32; NO index ≥18 EVER; 16/17 ABSENT at their false defaults |
| W2 | heal-drink cycle: using-item 17 TRUE→FALSE at EXACTLY T+33 + sound + equipment (id 24) | `Witch.aiStep :138-158` (branch 3 `< 0.05 && health < max` → HEALING; `:150-158` pick → setItemSlot MAINHAND potion, `usingTime = getUseDuration` = 32, setUsingItem(true), WITCH_DRINK vol 1.0 pitch 0.8+rand×0.4∈(0.8,1.2)), `:123` completion `usingTime-- <= 0` (post-decrement: first check T0+1 sees 32 → passes T0+33), `Consumable.consumeTicks :92-94` ((int)(1.6×20)=32), `Consumables.java:36-37` + `Items.java:1571` (DEFAULT_DRINK 1.6s), `PotionIds.java:33` (HEALING = 25th contiguous registration from WATER 0 at :9 → id 24), `LivingEntity.java:2943` (detectEquipmentUpdates — BEFORE `aiStep` `:2954` ⇒ the diff lands at T+1), `:3093-3099` + `:3192-3194` (sendToTrackingPlayers) | `sc_/stock_witch_heal_drink_cycle_using_item_32_sound_equipment` | the heal branch is the SOLE eligible branch (op at 8: branch 4 blocked by dist² 64 ≤ 121; no water/fire) → HEALING deterministic; wire-17 TRUE row + FALSE row at T+33 EXACT; drink sound ×≥1 vol 1.0 pitch (0.8,1.2); MAINHAND(0) POTION equipment row at EXACTLY T+1 with potion id 24 (a swiftness/water-breathing drink fails); a SECOND await extends the window past T+33+1 (round-1 diagnosis); window 400+35t (miss 0.95^400 ≈ 1.23e-9) |
| W3 | close-geometry splash throw: POISON branch — AddEntity + sound + wire-8 potion_contents (id 28) | `Witch.performRangedAttack :205-244` (player target, dist 6 < 8 slowness gate `:221`, health 20 ≥ 8 `:224` → POISON `:225`; `spawnProjectileUsingShoot` `:236` speed 0.75 at dist > 2; uncertainty 8.0 `:247-249`; WITCH_THROW `:240`), `ThrowableItemProjectile.java:19` (DATA_ITEM_STACK wire 8), `PotionIds.java:9→:37` (WATER 0 contiguous → POISON 29th = id 28), `RangedAttackGoal.java:26-44,88-103` (first throw at goal-tick 61), `NearestAttackableTargetGoal.java:44-50` (10%/tick scan), `TargetGoal.getFollowDistance :78-80` + `Mob.java:175` (FOLLOW_RANGE 16) | `sc_/stock_witch_splash_throw_poison_close_add_entity_sound_item` | ≥1 splash_potion AddEntity within 3 of the witch in 160t; throw sound vol 1.0 pitch (0.8,1.2); the projectile's wire-8 stack name `splash_potion` + `potion_contents` with the POISON registry id **28** (the harness `effects` field counts CUSTOM effects — 0 for a stock potion, round-1 diagnosis — the id pins the branch) |
| W4 | retaliation: Raider attacker NEVER arms; non-Raider arms → throw | `Witch.registerGoals :74` (`HurtByTargetGoal(this, Raider.class)`), `HurtByTargetGoal.java:31-38` (vararg = ignoreDamageFromTheseTypes), `:39` canUse timestamp guard (`lastHurtByMobTimestamp != goal.timestamp(0)` — a same-tick summon+damage leaves tickCount 0 → never arms; step 5 ticks first — round-2 diagnosis), `:41-62` ignore-list + `canAttack`, `TargetGoal.java:95-120` (test → isWithinHome −1 `Mob.java:157` → true), `GameRules.java:82` UNIVERSAL_ANGER default FALSE, `LivingEntity.java:1470-1478` (NO_ANGER tag = `mob_attack_no_aggro` only), `AbstractIllager.java:13` (pillager IS a Raider → ignored) | `sc_/stock_witch_retaliation_raider_ignore_non_raider_arms_throw` | anti-vacuity: BOTH health rows drop < 26 (hits landed); NO splash within 4 of A (pillager = Raider → ignored); ≥1 splash within 4 of B (blaze arms); op 21.4 from both > FOLLOW_RANGE 16 (no auto-target) — the hurt-by goal is the ONLY target source; window 160t (heal-drink gate: a drink overlapping the FIRST attempt (~61 goal ticks after arming) GATES it (`performRangedAttack :206`) but the goal resets `attackTime = 60` → the SECOND attempt ~121 goal ticks after arming is clean — after the heal no drink branch is eligible; probe round-2 observed hp 25→26 at t73/t78) |
| W5 | kill matrix: XP 5 → {3,1,1} mergeable + no-condition loot + death sound; /kill → ZERO orbs BUT loot | `Monster.java:32-35` (xpReward 5, no Witch override), `Mob.getBaseExperienceReward :346-365` (empty hands → 5), `ExperienceOrb.java:357-359` (Fibonacci ≥3→3) + `:222-235` (1/40 merge), `LivingEntity.dropExperience :1663-1667` (killer gate), `:1329-1334` (death sound), `witch.json` (pool 1 rolls 1-3 over 6 entries 0-2 + stick w2, each +looting 0-1; pool 2 redstone 4-8 rolls 1; NO conditions), `dropAllDeathLoot :1649-1658` | `sc_/stock_witch_kill_matrix_xp5_loot_kill_negative_still_drops` | K1 player-kill: orbs ∈ {2,3} — sum 5 ⟺ [3,1,1], sum 4 ⟺ [3,1] (trap #30 law); values {3,1}; death ×1 nearest K1 vol 1.0 pitch (0.8,1.2); removed ≤30t; loot stacks ⊆ the 7 names, redstone 4-8 ALWAYS, pool-1 observed counts 1-2 (count-0 drops no entity); K2 /kill: ZERO orbs (no killer) BUT ≥1 loot stack (the no-condition table — the hoglin contrast) |
| W6 | fire-branch drink under NoAI (bounded id {11, 24}; effect-application oracle gap) | `Witch.aiStep :114` (gated only `!isClientSide() && isAlive()` — NOT NoAI; NoAI gates `serverAiStep`/goals — `Mob.isEffectiveAi` `Mob.java:1418-1419`, call site `LivingEntity.java:3261-3263`), `:142-143` branch 2 (`< 0.15 && (isOnFire() \|\| lastDamageSource.is(IS_FIRE)) && !FIRE_RESISTANCE`), `Entity.java:582-590` (`% 20 == 0` burn → Fire:200 damages tick 1), `:2342` (Fire NBT TICKS), `PotionIds.java:20/:33` (FIRE_RESISTANCE 11 / HEALING 24), `LivingEntity.java:2943,3192-3194` (per-tick equipment diff) | `sc_/stock_witch_fire_branch_drink_noai_oracle_gap` | NoAI burning witch NEVER targets (no goals) → NO throw contamination; P(drink/tick) = 0.15 + 0.85×0.05 = 0.1925 (branches 2+3), window 250+35t (miss 0.8075^250 ≈ 6.1e-24); the same wire-17 T/T+33 + sound + equipment contract as W2 (second await past T+33+1); the drink stack's potion id ∈ {11, 24} (the branch CHOICE is wire-observable; the effect APPLICATION is the oracle gap); health < 26 observed (fire damage — the fixture-positive) |

## Per-test blocks (VANILLA / PATH / EXPECT / WHY / DETECTS / LIMITS)

The full six-field block for each scenario lives in the test file's doc
comments (`edge_tax_monsters_witch_core.rs` — one `///` block directly
above each `async fn`); the coverage table above carries the same
derivations in compact form. Summary of the WHY/DETECTS core:

- W1 — WHY: 26.0 is the ONLY non-default accessor on a fresh witch;
  getNonDefaultValues filters the false defaults. DETECTS: a misplaced
  chain (16/17), a pairing bundle syncing false defaults, an out-of-chain
  index ≥18, a wrong max health. LIMITS: the using-item TRUE row is the
  W2/W6 subject; attribute VALUES are deduped.
- W2 — WHY: 33 = 32 decrements + 1 (the start tick does not decrement);
  0.05/tick is the sole eligible roll; the sole eligible branch pins the
  drink TYPE (HEALING id 24). DETECTS: a missing drink, a wrong duration
  (≠ 32/33), a missing sound/equipment, a WRONG drink TYPE (a swiftness/
  water-breathing drink fails the id 24), a using-item flag that never
  clears. LIMITS: the witch ALSO throws at the op (tolerated); the
  self-effect APPLICATION is unobservable (the stack id pins the TYPE).
- W3 — WHY: the poison branch is the deterministic selection at dist < 8 +
  health ≥ 8; the item stack's registry id pins the potion.
  DETECTS: a witch that never throws, a wrong potion id, a missing throw
  sound, a non-splash entity. LIMITS: the harness `effects` field counts
  CUSTOM effects (0 for a stock potion — the registry id is the observable:
  POISON 28); the flight/landing is RNG (uncertainty 8.0); the area effect
  is unobservable.
- W4 — WHY: A's silence is the `Raider.class` ignore branch; B's throw
  proves the witch CAN throw when armed (so A's absence is the ignore, not
  a dead witch). DETECTS: a witch that retaliates against raiders, a witch
  that never retaliates, a wrong arm branch. LIMITS: the arming is observed
  via the throw (no direct target wire row); the op is beyond the 16 sound
  range (sounds not asserted).
- W5 — WHY: the /kill loot drop is the distinguishing row vs the hoglin
  (whose table carries `killed_by_player`). DETECTS: a wrong XP total, a
  missing loot pool, orbs on a /kill'd witch, a loot table that gated on
  the killer. LIMITS: the loot TABLE inventory rows are deduped; orb
  positions + loot draws are RNG (ranges only).
- W6 — WHY: 0.1925/tick is the derived per-tick probability; 33 = the
  drink countdown; the two eligible branches bound the drink stack's id.
  DETECTS: a witch that never drinks on fire, a wrong duration, a missing
  sound/equipment, a drink stack outside {11, 24}. LIMITS: the self-effect
  APPLICATION is the oracle gap (the branch CHOICE is wire-observable
  through the bounded stack id).

## Traps found while tracing

1. **The drink completion is T0+33, NOT T0+32.** `usingTime = 32` is set at
   the START tick; the start tick skips the `<= 0` check (the drinking
   branch ran false then); `usingTime-- <= 0` is a POST-decrement check —
   the first check runs at T0+1 seeing 32 and passes when the checked value
   is 0 → T0+33. The TRUE→FALSE wire gap is 33. (The initial trace wrote
   32; corrected before any gate run — `DRINK_COMPLETE_GAP = 33` in the
   support.)
2. **Pairing vs UPDATE semantics are distinct.** The spawn pairing bundle
   syncs ONLY non-default values (`getNonDefaultValues :103-115`); the
   UPDATE path (`ServerEntity.sendChanges`) DOES sync a dirty value
   returning to default — the using-item true→false pair at the drink
   completion is an UPDATE-path row, the fresh witch's {9} a pairing row.
3. **The witch's accessor space ENDS at 17.** `Raider` defines 16, `Witch`
   defines 17; no index ≥18 may ever appear on a witch (a whole-file
   `defineId` grep over the chain confirms nothing further).
4. **Swiftness needs dist² > 121 (11 blocks).** The W2 op at dist 8 (64)
   BLOCKS branch 4, making heal the sole eligible branch — the cell choice
   is load-bearing, not decorative.
5. **NoAI does NOT gate the drink body.** `Witch.aiStep` runs the drink
   logic gated only by `!isClientSide() && isAlive()`; NoAI gates
   `serverAiStep`/goals (`LivingEntity.java:3261-3265`) → the W6 NoAI witch
   still drinks but NEVER acquires a target (no throw contamination).
6. **`{Fire:200}` burns from tick 1.** `baseTick` damages at
   `remainingFireTicks % 20 == 0` (`Entity.java:586`) → 200 % 20 == 0 →
   immediate damage; the heal-branch precondition (health < max) exists
   before any drink roll.
7. **XP sum law.** 5 → [3,1,1] Fibonacci with the 1/40 spawn-time merge
   absorption → observed sums are 5 ([3,1,1]) or 4 ([3,1]); sum 3 would be
   a DIFFERENT reward (the hoglin trap #30 law, re-applied).
8. **The witch loot table has NO `killed_by_player` condition** — `/kill`
   STILL drops loot (the hoglin-table contrast); the XP gate is separate
   (`dropExperience :1663-1667`) and /kill drops ZERO orbs.
9. **Sound attribution by truncated position.** `Cb::Sound.pos` is
   `floor(pos × 8)` wire ints — attribution is nearest-cell over the wire
   position (the hoglin `nearest_cell_sound` pattern).
10. **CustomName is ONE quote layer** (`CustomName:"Wa"`, not
    `'"Wa"'`) — the hoglin trap #16/#21 form; the `/damage` `by` leg is
    `@s` (a bare player name fails `argument.entity.notfound.entity`).
11. **Tracking ranges differ per entity.** The witch tracks at 8 chunks
    (128 blocks) but `splash_potion` at 4 chunks (`EntityTypes.java:299`) —
    the W4 op at 21.4 blocks sees both; a farther observer would lose the
    splash rows.
12. **Flat-world bounds.** The builtin `flat` generator spans [-32..32] —
    every cell sits inside ±31 on both backends (an out-of-bounds summon
    would fail for two reasons — the hoglin trap #11 confound guard).
13. **The drink await window TRUNCATES at the TRUE row — a SECOND await is
    load-bearing (round-1 diagnosis).** The equipment diff is PER-TICK
    (`detectEquipmentUpdates` — `LivingEntity.java:2943,3093-3099` →
    `:3192-3194` sendToTrackingPlayers) → the MAINHAND POTION row arrives
    at T+1; the completion FALSE row at T+33. An await that returns at the
    first TRUE row never sees either → W2/W6 failed with `eq == []` in
    round-1. The fix: a second await (window + DRINK_COMPLETE_GAP + 2)
    before the assertions read the full stream.
14. **The heal-drink GATES the retaliation throw (round-1 diagnosis, W4).**
    A damaged witch is heal-drink eligible (0.05/tick branch 3); a drink
    overlapping the FIRST throw attempt (~61 goal ticks after arming) makes
    `performRangedAttack :206` return early — but `RangedAttackGoal.tick`
    still resets `attackTime = 60` after the (gated) call → the SECOND
    attempt lands ~121 goal ticks after arming. The probe observed hp
    25→26 at t73/t78 with NO splash in a 90t window. After the heal the
    witch is at max health → no drink branch is eligible → the second
    attempt is clean → window 160t. (The `!hasLineOfSight` early-return
    path does NOT reset attackTime — the LOS-to-blaze path does.)
15. **The harness `Component::Potion.effects` counts CUSTOM effects** — 0
    for a stock potion (the effects come from the potion definition, not
    the component's `custom_effects` list). Assert the potion REGISTRY ID
    instead: POISON = 28 (PotionIds.java registration order — WATER 0 (:9)
    contiguous through POISON 29th (:37); round-1 observed `Some(28)` —
    derivation and wire value agree).
16. **`HurtByTargetGoal.canUse` has a timestamp guard — a same-tick
    summon+damage NEVER arms (round-2 diagnosis, W4).** `canUse :39`
    requires `lastHurtByMobTimestamp != goal.timestamp` and the goal's
    `timestamp` field is 0; a witch summoned and damaged in the SAME tick
    (frozen server, sequential console commands) has `tickCount = 0` at
    the hit → `0 != 0` false → canUse false forever — the hit lands
    (hp 25.0) but the witch never arms (probe: no splash in 160t, both
    witches heal-drink instead). Fix: step ≥1 tick between summon and
    damage (W4 uses 5). The `TargetGoal.canAttack` chain itself passes
    (`TargetingConditions.test` — `canAttack`/`isAlliedTo`/range −1/LOS
    ignored; `isWithinHome` — `homeRadius = -1`, `Mob.java:157`).

## Defects

None recorded by this slice. The witch is absent from the SmolMC roster
(D1 mask — the expected negative, not a defect); no production behaviour
was observed red beyond the summon precondition. (The gate-3 stock
witnesses are the contract carriers; any red there is diagnosed below /
in the Defects ledger on collection.)

## Oracle gaps (investigated, NOT asserted — with mechanism)

1. **The witch's OWN drink effect APPLICATION** (healing/swiftness/
   fire_resistance/water_breathing): `LivingEntity.onEffectAdded
   :1120-1127` sends `ClientboundUpdateMobEffectPacket` ONLY to player
   PASSENGERS (`sendEffectToPassengers :1129-1140`); `effectsDirty` only
   refreshes invisibility/glowing (`updateDirtyEffects :916-922`). A
   passenger-less witch's self-effect has NO wire row. The drink
   observables are the using-item flag + the drink sound + the equipment
   potion→empty — and the equipment stack's potion id pins the drink
   branch (W2 HEALING 24; W6 bounded {11, 24}): only the APPLICATION is
   unobservable, the branch CHOICE is not.
2. **Splash-potion AREA effects on landing**: 26.3 applies them DIRECTLY
   (`ThrownSplashPotion.onHitAsPotion :24-77` — inflate(4,2,4), dist² < 16,
   scale 1 − √dist/4); there is NO AreaEffectCloud for a splash potion in
   26.3 (the cloud is the lingering-potion path) — and the applied effects
   hit entities, producing no wire row for the witch's observers.
3. **The throw flight/landing**: uncertainty 8.0 → `getMovementToShoot`
   triangle spread ±0.138/component (`Projectile.java`) → the direction and
   landing are RNG; only the AddEntity + sound + item stack are asserted.
4. **Hat-magic event 15** (`aiStep :167-170`, 7.5E-4/tick RNG + particles)
   — `edge_evt_rows.rs:397` exclusion (no bounded invariant).
5. **Ambient sound** — RNG cadence (`Mob.baseTick :322-331`); the
   hoglin exclusion.
6. **The witch's self-damage immunity** (`getDamageAfterMagicAbsorb
   :191-201` — `source.getEntity() == this → 0`): needs the witch's own
   splash to land on it (RNG uncertainty 8.0); not cheaply assertable.

## Not yet covered (investigated or known, no test)

- The dist ≥ 8 SLOWNESS (id 16) / victim-health < 8 HARMING (id 26) /
  dist ≤ 3 WEAKNESS (25% RNG, id 37) throw branches: GENUINE UNCOVERED
  BRANCHES (fixture/geometry budget — SLOWNESS needs target dist 8-16,
  HARMING needs victim health < 8, WEAKNESS needs dist ≤ 3 + the 25% roll),
  NOT oracle gaps: the potion registry ids are sufficient to assert them
  (W3 proves the id observable — POISON 28; ids derive from the
  contiguous PotionIds registration order, WATER 0 at :9). The
  close-geometry POISON row IS asserted (id 28).
- The water-branch drink (needs an eye-in-water witch fixture — a water
  source build is out of this slice's determinism budget).
- `healRaidersGoal` (`NearestHealableRaiderTargetGoal` — requires
  `hasActiveRaid()`; no raid fixture) + `applyRaidBuffs` (empty override
  `:251-253`) + `canBeLeader` false (`:255-257`, no wire) +
  `getCelebrateSound` (raid-celebration only).
- `removeWhenFarAway` despawn (wire-conformed — the hoglin exclusion).
- Peaceful summon refusal (the witch is in `NOT_IN_PEACEFUL` — dedup
  `edge_spawn_summon.rs`).

## Dedup (cited, not duplicated)

Witch magic resistance ×0.15 (`WITCH_RESISTANT_TO` —
`combat/edge_audit_mobtags.rs` `witch_takes_15_percent_of_magic` /
`witch_takes_full_generic`); attributes (`attr_base_rows.rs:14525` —
MAX_HEALTH 26 / MOVEMENT_SPEED 0.25 / FOLLOW_RANGE 16); loot TABLE
inventory rows (`edge_loot2_rows.rs:4054`); SyncSpec row
(`edge_sync2_rows.rs:1839`); hat-magic event 15 exclusion
(`edge_evt_rows.rs:397`); peaceful summon refusal (`edge_spawn_summon.rs`
+ `edge_spawn_support.rs` NOT_IN_PEACEFUL — hoglin/zoglin both listed,
verified in this copy).

## Negative / mutation validation evidence

FORM: assertion-level EXPECTATION mutations applied to the AUTHORING test
bytes inside a throwaway root-anchored rsync sibling (`ent-witch-mut`; the
witch has NO production implementation to mutate — the STOCK witnesses
carry the contract). Harness: `mutate.sh` (self-contained; exact tokens +
file:line below); each run re-writes the baseline hash file from the
authoring bytes, mutates ONLY the throwaway, requires the targeted stock
witness to fail rc=101, deletes the throwaway and re-verifies the authoring
hashes (`shasum -c`).

- **M1** — support `DRINK_COMPLETE_GAP: u64 = 33` → `34`
  (`edge_tax_monsters_witch_support.rs`):
  `stock_witch_heal_drink_cycle_using_item_32_sound_equipment` MUST fail at
  the T+33 using-item assertion — the actual vanilla wire gap
  is 33 (usingTime=32 set at T0; the first `usingTime-- <= 0` check runs at
  T0+1 seeing 32; it passes at T0+33), the mutated expected 34 can never
  match. RESULT (fix-round final bytes): rc=101 CAUGHT — panicked at the
  T+33 using-item assertion (`gate4-mutation-M1.log`, 23.41 s), authoring
  bytes verified unchanged.
- **M2** — support `WITCH_MAX_HEALTH: f32 = 26.0` → `20.0`
  (`edge_tax_monsters_witch_support.rs`):
  `stock_witch_wire_pairing_health26_using_item_17_ends_at_17` MUST fail at
  the wire-9 == 26.0 assertion — the actual pairing value is
  26.0 (`Witch.createAttributes :108-110`), the mutated expected 20.0 cannot
  match. RESULT (fix-round final bytes): rc=101 CAUGHT — panicked at the
  wire-9 == 26.0 assertion (`gate4-mutation-M2.log`, 8.52 s), authoring
  bytes verified unchanged.
- **M3** — core W3 potion-id expectation `Some(28)` → `Some(16)` (SLOWNESS):
  `stock_witch_splash_throw_poison_close_add_entity_sound_item` MUST fail at
  the potion-id assertion — `Witch.performRangedAttack :224-225` selects
  POISON at dist 6 < 8 + health ≥ 8; the actual wire id is 28
  (PotionIds.java:37 = the 29th contiguous registration → id 28); the
  mutated expected SLOWNESS id 16 cannot match. RESULT (fix-round final
  bytes): rc=101 CAUGHT — panicked at the potion-id assertion
  (`gate4-mutation-M3.log`, 33.25 s), authoring bytes verified unchanged.
- **M4** — core W4 splash-proximity cells swapped (A↔B):
  `stock_witch_retaliation_raider_ignore_non_raider_arms_throw` MUST fail at
  the `splash_a.is_empty()` assertion — the mutation inverts the
  Raider-ignore / non-Raider-arm contract (rows near B checked for
  emptiness; A's absence no longer checked); the actual wire has a splash
  near B and none near A, so the mutated assertion cannot hold. RESULT
  (fix-round final bytes): rc=101 CAUGHT — panicked at the
  `splash_a.is_empty()` assertion (`gate4-mutation-M4.log`, 36.53 s),
  authoring bytes verified unchanged.

All four mutations must be CAUGHT by their targeted stock witnesses
(rc=101); the throwaway copies are deleted; the authoring copy was NEVER
mutated (baseline hashes re-verified after each run). The N-round re-runs
CAUGHT all four again on the NEW bytes (`gate4-mutation-M{1..4}.log` now
hold those runs — see the Gate evidence N-round section; the F-round
times recorded per form above are the historical record of the overwritten
files).

## Gate evidence

All logs under local gate-run logs (git-ignored).

**gate-2 (smolmc, FINAL bytes)** — `round-3-gate2-smolmc.log`:
`cargo test -p smolmc-sessions --features vanilla-likeness --lib
vanilla_likeness::entities::edge_tax_monsters_witch -- --test-threads=1` →
1 passed (the support self-check) + 6 failed — every `sc_` witness red at
the uniform D1 setup mask (`/summon minecraft:witch ...` →
`commands.summon.failed`, `edge_spawn_support.rs:356`; the witch is absent
from the MobKind roster), rc=101, 2.43 s. Not weakened; the stock
witnesses carry the contract.

**gate-3 round-1** — `round-1-gate3-stock.log` (`--ignored
--test-threads=1`, `VL_REFERENCE_ROOT=<copy>`): 2 passed (W1 pairing, W5
kill matrix) / 4 failed, rc=101, 169.88 s. Diagnoses: W2/W6 — the await
window TRUNCATED at the first TRUE row, so the per-tick equipment diff
(`LivingEntity.java:2943,3093-3099` → `:3192-3194`) and the T+33 FALSE row
were never observed (`eq == []`); W3 — the harness `Component::Potion.effects`
counts CUSTOM effects (observed `Potion { potion: Some(28), effects: 0 }` —
the id 28 = POISON per the PotionIds.java registration order, the `effects`
field is the wrong observable); W4 — the heal-drink GATED the first throw
(probe `probe-r2-w4.log`: hp 25→26 at t73/t78, no splash in 75t).

**gate-3 round-2** — `round-2-gate3-stock.log`: 5 passed (W1/W2/W3/W5/W6 —
the window restructure + potion-id fixes confirmed) / 1 failed (W4), rc=101,
200.42 s. Diagnosis: `HurtByTargetGoal.canUse :39` timestamp guard — the
summon and `/damage` ran in the SAME tick (frozen server) →
`lastHurtByMobTimestamp = tickCount = 0 == goal.timestamp` → canUse false
forever (both witches took the hit — hp 25.0 — yet never armed; no splash
in 160t). Fix: `steps(5)` between the summons and the damage (W4 core).

**gate-3 round-3 (FINAL bytes)** — `round-3-gate3-stock.log`: **6 passed /
0 failed**, rc=0, 158.53 s — all six stock witnesses green on the staged
bytes (W1 pairing {9}=26.0 ends-at-17; W2 heal-drink T/T+33 + sound +
equipment; W3 poison splash id 28 + sound + AddEntity; W4 Raider-ignore /
blaze-arm retaliation; W5 XP {3,1,1} + no-condition loot + /kill negative;
W6 fire-branch drink under NoAI).

**gate-2 reruns**: round-1 `round-1-gate2-smolmc.log` (pre-fix bytes —
same shape), round-2 `round-2-gate2-smolmc.log` (W2/W3/W4-window bytes —
same shape), round-3 `round-3-gate2-smolmc.log` (pre-fix-round bytes —
same shape).

**FIX ROUND (F1–F10 + M3/M4) — final lineage.** The fix round applied
F1–F10 (doc stale wording, W2 HEALING-id-24 + T+1-exact assertions, W6
bounded {11, 24} drink-stack invariant, genuine-uncovered-branch wording,
MobKind enumeration, 6.1e-24 recompute, citation drift, orbs() panic
dump, W6/W4 naming alignment, dead-constant removal) + the M3/M4 mutation
forms. The asserted behaviour changed (F2/F3/F8), so the full shard below
IS the required fresh stock run (§8.4):

- **gate-2 (fix-round FINAL bytes)** — `final-gate2-smolmc.log`:
  1 passed (the support self-check) + 6 failed — the uniform D1 mask
  (`commands.summon.failed` @ `edge_spawn_support.rs:356` ×6), rc=101,
  2.46 s.
- **gate-3 (fix-round FINAL bytes, hash-pinned)** —
  `final-gate3-stock.log`: the log HEADER carries the three sha256s
  (core `226bcae0…`, support `ac26d18e…`, doc `0a90bdb8…`) as of shard
  start; RESULT: **6 passed / 0 failed**, rc=0, 169.50 s — all six stock
  witnesses green on the fix-round bytes INCLUDING the new F2/F3/F8
  assertions (W2 HEALING-id-24 + T+1-exact equipment row; W6 bounded
  {11, 24} drink-stack id). Lineage note: the area doc was edited AFTER
  shard start (this gate-evidence/mutation fill — the fix round's own
  instruction), so the FINAL doc hash differs from the header's; the
  core/support hashes in the header ARE the final code bytes (the
  MANIFEST re-verified below).
- **gate-4 (fix-round FINAL bytes)** — M1–M4 via `mutate.sh`
  (`gate4-mutation-M{1..4}.log` — superseding the round-3 M1/M2 records +
  `gate4-m{1..4}-stdout.log`; baseline: `mutation-baseline-hashes.txt`):
  ALL FOUR CAUGHT — M1 rc=101 @ core.rs:367 (23.41 s), M2 rc=101 @
  core.rs:190 (8.52 s), M3 rc=101 @ core.rs:467 (33.25 s), M4 rc=101 @
  core.rs:602 (36.53 s); each run re-verified the authoring bytes
  unchanged (baseline `ac26d18e…`/`226bcae0…` = the shard-header code
  hashes); throwaway copies deleted.

**TEXT-FIX ROUND (N1/N2/N3/OQ1) — final lineage.** Text-only + one
identifier rename (N1 swiftness id 16→13 in prose/message — SWIFTNESS is
`PotionIds.java:22` → id 13, 16 = SLOWNESS; N2 `OP_W5`→`OP_W4`; N3
1.1e-9→1.23e-9; OQ1 the W2 goal-precedence LIMITS sentence). Asserted
behaviour UNCHANGED — the full re-run below is the hash-pinned confirmation.
The diff proof is `staging/witch/EDIT_INVENTORY_FIXROUND.txt` (R2: F-round
before/after + N-round exact hunks + the full W1-W6 assert-site
enumeration cross-checked against the validator's list).

- **gate-2 (N-round bytes)** — `final2-gate2-smolmc.log`: 1 passed
  (self-check) + 6 failed — uniform D1 (`commands.summon.failed` @
  `edge_spawn_support.rs:356` ×6), rc=101, 2.48 s.
- **gate-3 (N-round FINAL bytes, hash-pinned)** — `final2-gate3-stock.log`:
  header sha256s core `5ed25d64…`, support `743503d0…`, doc `1ed994a1…`;
  RESULT: **6 passed / 0 failed**, rc=0, 153.37 s. The header's core/
  support hashes ARE the final code hashes (= the mutation baseline); the
  doc hash pins shard-start bytes (the gate-evidence fill edited the doc
  after start — the final doc hash is in the MANIFEST; code bytes
  unchanged).
- **gate-4 (N-round bytes)** — M1–M4 RE-RUN, ALL FOUR CAUGHT AGAIN
  (tokens unchanged — text-only round): M1 rc=101 @ core.rs:373 (26.10 s),
  M2 rc=101 @ core.rs:190 (8.92 s), M3 rc=101 @ core.rs:473 (27.63 s),
  M4 rc=101 @ core.rs:608 (56.57 s); baseline `5ed25d64…`/`743503d0…` =
  the shard-header code hashes; authoring bytes re-verified per run;
  throwaway deleted. NOTE: the N-round re-runs OVERWROTE
  `gate4-mutation-M{1..4}.log` — the files now hold the N-round runs;
  the F-round times above are the historical record (same four forms).