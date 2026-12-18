# Entities edge slice `edge_tax_monsters_ranged_enderman` — ENDERMAN (anger/calm synched-data contract: `/damage ... by` → CREEPY(17) before STARED_AT(18) ordering; creative calm clears both after a 420-tick still-angry negative; `/summon` NBT `carriedBlockState` → wire 16 OPTIONAL_BLOCK_STATE; kill drops: carried dirt only from the carrier + pearl stacks capped at 1 (loot `uniform(0,1)`); water-sensitivity first accepted drown hit (39.0 + synced drown DamageEvent) + conditional water-flight signature; generic-damage teleport sample bounds |dx|,|dz| < 32, dy ∈ [-32,31] + no-water gates over three 9/10 triggers with at-least-one-displacement; aggro towards-teleport ≤ 8.95 bound derived from the displacement formula + fixture geometry; first-ambient scream-when-angry / plain-when-calm dichotomy with the zero-sound negatives)

Slice: **edge_tax_monsters_ranged_enderman** (entities E-family;
entity-type-taxonomy scout rank-9 row "enderman behavior"). Mode:
EXPAND/TESTS-ONLY (no production, no shared-harness application, no
existing-test edits). Copy: `${VL_WORK_DIR:-/tmp/vl-work}/ent-enderman` (fresh rsync of main
HEAD `c3f8c40`; `unz` symlinked read-only; NOT refreshed over unrecovered
work). Staging: `staging/entities/` in the copy (manifest
`staging/entities/MANIFEST.txt`, sha256). All tests are **gate-1 validated —
ACCEPT (2026-12-16, automated non-author review; NOT independent human
review); integrated on main (`e59aa01`, local, NOT pushed)** — after a
REJECT-fix cycle (R7 bound re-derived + assertion-inversion sensitivity; R4
numeric item identity; R3 reclassified as an UNRESOLVED ORACLE GAP; R5/R6
wording corrected; MEDIUM P≤0.001 claim removed at re-audit) (gate results
below). The
SmolMC reds are the uniform `commands.summon.failed` D1 setup mask —
the blocker for THESE 9 rows is their `/summon` precondition (the existing
`mobs_deep.rs:1493` rows fail earlier on the `fixture_mob` path with the
`MISSING FUNCTIONALITY` panic; both stem from the same roster absence:
SmolMC can create an enderman through NEITHER `/summon` NOR `spawn_mob`),
not weakened.

Files (all new; registered by inserting an alphabetical block in the copy's
`entities/mod.rs` after the `edge_tax_monsters_melee_*` block — `melee` <
`ranged` < `small`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_ranged_enderman_support.rs`
  (constants + the wire-index derivation / SmolMC mask inventory / RNG
  surface inventory / exclusions; helpers `pos_of`, `horiz`, `bool_reports`,
  `stone_pen`)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_ranged_enderman_core.rs`
  (9 dual scenarios, listed below)

`mod.rs` lines inserted (exact):

```rust
mod edge_tax_monsters_ranged_enderman_core;
mod edge_tax_monsters_ranged_enderman_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 9 scenarios →
**18 registered tests**.

## Feasibility trace (re-verified from unz/, 2026-12-16)

**SmolMC summonability — NEGATIVE (verified, not assumed).**
`Service::spawn_mob` (`crates/sessions/src/lib.rs:1291-1299`) resolves the
kind through `replication::mobs::MobKind::from_name`
(`replication/mobs.rs:57-67`): only `cow`, `pig`, `sheep`, `zombie`,
`skeleton`, `creeper` → `enderman` = `InvalidRequest` → `fixture_mob`
panics `MISSING FUNCTIONALITY` (`harness/mod.rs:853-859`). `/summon
minecraft:enderman` → `commands/handlers.rs` `summon`: `summoned()` None
(`:858-876`) → `MobKind::from_name` None → `Err(commands.summon.failed)`
(`:912-914`). Every SmolMC-side test therefore fails at the summon
precondition with the full vanilla assertion written after it (accepted D1
pattern; stock carries the contract).

**Stock reachability — POSITIVE.** `/summon minecraft:enderman` works on
stock 26.3 (`SummonCommand.java:50-62` → `EntityType.loadEntityRecursive`
applies NBT, incl. `carriedBlockState` via
`Enderman.readAdditionalSaveData` `Enderman.java:205-211`);
`/damage ... by <player>` (`DamageCommand.java:27-48`), `/kill`
(`KillCommand.java:33-44`), `/setblock`, `/gamemode` all stock-reachable.

**Wire indices (derivation, `SynchedEntityData.java:31,41-53` +
`ClassTreeIdRegistry.java:12-43` + JLS static-init order).** Entity 0-7
(`Entity.java:257,265-271`), LivingEntity 8-14 (HEALTH **9**,
`LivingEntity.java:184-190`, live-probed by the golem slice), Mob 15
(`Mob.java:308-310`), Monster none, Enderman `:81-83` declaration order →
CARRY_STATE **16** (OPTIONAL_BLOCK_STATE: VarInt block id, 0 = empty,
`EntityDataSerializers.java:73-89`), CREEPY **17**, STARED_AT **18**. The
stock witnesses observe 16/17/18 directly (each run is the live probe).

**Entry points traced (Enderman.java line numbers):** `setTarget`
:121-138 (CREEPY + speed modifier), `defineSynchedData` :141-146,
persistent anger :86,149-171 (`TimeUtil.rangeOfSeconds(20,39) =
UniformInt.of(400,780)`, `TimeUtil.java:17-19`), `playStareSound` :173-181
(client-side only — sole caller `onSyncedDataUpdated` :184-190 behind
`isClientSide`; whole-`unz/` grep: no other caller), `isSensitiveToWater`
:234-236, `customServerAiStep` :239-250 (excluded, see below), `teleport`
:252-262 + :277-300 (sample ranges + `randomTeleport` gate chain
`LivingEntity.java:3928-3975` + tag
`enderman_does_not_teleport_to.json` = `#dangerous_for_teleportation` +
bedrock), `teleportTowards` :264-274 (16 ∓ 4 toward target),
`canRandomlyTeleportTo` :303-308 (water-below gate), `getAmbientSound`
:322-324 (screamer/plain dichotomy; interval 80 `Mob.java:313-315`; first
ambient guaranteed ≤ 1001 `Mob.java:128,322-331`), `dropCustomDeathLoot`
:337-356 (carried block; pearl comes from the loot table), `setCarriedBlock`
:358-364, `hurtServer` :367-404 (projectile branch :384-386 — dedup
`mobs_deep.rs`; non-living branch :396-398 9/10 teleport), goals :435-639
(freeze-when-looked-at :435-468, leave/take block :470-546 — RNG, excluded,
look-for-player :548-639 — towards-teleport :630-632).

**Loot (`unz/data/minecraft/loot_table/entities/enderman.json`):** 1 roll,
`ender_pearl`, `set_count uniform(0,1)` + looting increase (0 without
looting) → observed stacks exactly 1; NO `killed_by_player` condition in
this build (any death rolls; `LivingEntity.java:1648-1659` +
`shouldDropLoot` :592-594). `/kill` drops NO XP orb (no killer →
`dropExperience` gate `:1663-1667`).

## Coverage

| Mechanic | Vanilla source | Tests (sc_/stock_) | Boundaries / paths covered |
| --- | --- | --- | --- |
| Anger sets CREEPY; STARED_AT ordering | `Enderman.java:121-138,574-578`; `HurtByTargetGoal.java:34-58`; `LivingEntity.java:655-658,1309,1469-1477` | `enderman_hurt_by_player_angers_creepy_before_stared_at` | tick(CREEPY) ≤ tick(STARED_AT) within 12t (observed +1/+3); health 40→39; **trap**: damage in the SAME tick as summon stores timestamp 0 = the goal's initial field → `canUse` false forever — the row steps 5 ticks first (live probe `probe-latedamage.log`) |
| Anger never expires with live target; creative calm | `NeutralMob.updatePersistentAnger` (`stayAngryIfTargetPresent=true` from `aiStep:227`); `Enderman.java:125-129`; `TargetGoal.java:42-72` | `enderman_creative_calm_resets_creepy_and_stared` | 420 survival ticks still CREEPY (negative vs one-shot 400–780 impl); creative → both flags false ≤ 3t; **operator Resistance V** (`effect_to` amp 4) so the melee-ing enderman cannot kill the player (`playerDied` forgiveness would break the window); NO pen (3-high pen blocks LOS → aggro delay +50 / expiry +350, `probe-calm-full.log`) |
| Carried-block NBT → wire 16 | `SummonCommand.java:45-46,50-62` (NBT form `finalize=false`); `Enderman.java:205-211,358-360`; `EntityDataSerializers.java:73-89`; `BlockState.java:11-18` | `enderman_summon_nbt_carried_block_syncs_index_16` | non-zero VarInt at index 16 (empty-encoding rejected); position snap; exact runtime block id NOT asserted — **UNRESOLVED ORACLE GAP, not approved coverage** (Blocks.java:85-94 order + datagen both give 9; live wire = 10 — see Harness issues); **`BlockState.CODEC` = `either(name, FULL_CODEC)`** — a default state encodes as the plain NAME STRING; the compound `{Name:...}` form is NOT read (live probe: NoAI from the same compound applied, carriedBlockState did not) |
| Kill drops: carried block + pearl cap | `Enderman.java:337-354`; loot table `entities/enderman.json`; `LivingEntity.java:1648-1659`; `Items.java:126-127` | `enderman_kill_drops_only_carried_block_and_pearls_max_one` | exactly 1 dirt (NUMERIC registry id == `vanilla::item_id("minecraft:dirt")` = 55, wire-verified; grass-block id 54 rejected — support self-check control) at carrier (<2.0); plain enderman drops none; every pearl stack == 1; ≤ 2 pearls; both removals (30t window, deathTime 20) |
| Water sensitivity: first hit + water flight | `Enderman.java:234-236,395-398`; `LivingEntity.java:3358-3360` + cooldown gate :1292-1307 (`bypasses_cooldown.json` empty) | `enderman_water_drown_hit_then_flees_water` | dry control; health 39.0 + `minecraft:drown` DamageEvent (synced registry id); conditional flee signature (EntityEvent 46 / LevelEvent 2018) when displaced. NOTE: no GUARANTEED golem-style MULTI-HIT cadence exists — the drown source has no entity, so `hurtServer`'s non-living branch (:396-398) usually teleports the enderman out of the water with p=9/10 per accepted hit (live probe: first hit came with the flight) — but IMPOSSIBILITY IS NOT ESTABLISHED (consecutive `nextInt(10)` 0-draws and exhausted 64-attempt retries `:310-318` can keep it in water for a re-hit) |
| Generic-damage teleport bounds | `Enderman.java:396-398,252-262`; `LivingEntity.java:3928-3975,3955-3959`; tag `enderman_does_not_teleport_to.json` | `enderman_generic_damage_applies_and_teleport_stays_in_bounds` | THREE 21t-spaced `/damage 4.0` triggers: health exactly 36.0/32.0/28.0 + DamageEvent each; EVERY observed displacement > 1.0: \|dx\|,\|dz\| < 32+1/4096, dy ∈ [-32-ε, 31+ε], dest/below not water; AND ≥ 1 displacement across the three (bounded trigger set; a failure probability is NOT source-derived — a successful teleport does not guarantee independence of subsequent draws); run prints each displacement (R6-TELEPORT-CHECK) |
| Anger towards-teleport bound | `Enderman.java:630-632,264-274`; `Goal.java:48-54` (adjustedTickDelay(30)=15); step height 1.0 (`Enderman.java:117`) | `enderman_anger_teleports_towards_player_within_bound` | displacement > 1.0 within 200t ⇒ distance ≤ 8.95 AT the displacement tick — bound derived from the displacement formula (Enderman.java:269,271) + fixture geometry: xx ∈ [22.4988, 30.4988), zz ∈ [4.5, 12.5) → d < sqrt(8.0012²+4²) ≈ 8.945 + 1/4096 margin; **2-high stone ring** (`stone_ring2`) blocks the MeleeAttack walk (0.89/tick observed — `probe-towards2.log`) while keeping the operator→enderman-eyes ray clear over the ring top (66.0); NO pen (pen delays/blocks the goal path) |
| First ambient: scream when angry | `Mob.java:128,313-315,322-342`; `Enderman.java:322-324`; `SoundEvent.java:40-42` (range 16); `PlayerList.java:670-685` | `enderman_first_ambient_is_scream_when_angry` | ≥1 `entity.enderman.scream` ≤ 1200t; ZERO `entity.enderman.ambient` (strict dichotomy) |
| First ambient: plain when calm | same | `enderman_first_ambient_is_plain_when_calm` | ≥1 `entity.enderman.ambient` ≤ 1100t (guarantee 1001; observed first ambient t71, sound id 598 = `vanilla::sound` index, `probe-ambient.log`); ZERO scream; no removal |

## Traps found while tracing (live probes, 2026-12-16)

1. **Same-tick damage never aggros**: `setLastHurtByMob` stores the
   entity's `tickCount` as the timestamp (`LivingEntity.java:655-658`);
   `/damage` in the summon tick stores 0, which equals
   `HurtByTargetGoal`'s initial `timestamp` field → `canUse`
   (`timestamp != this.timestamp`) stays false forever. Step ≥1 tick
   between summon and damage (probes `probe-enderman.log` damage vs
   `probe-latedamage.log`).
2. **`BlockState.CODEC` name-string form**: default block states encode
   as the plain block name (`BlockState.java:11-18` `either` LEFT);
   `/summon` NBT `carriedBlockState:{Name:"minecraft:dirt"}` silently
   fails the read (NoAI in the SAME compound applies).
3. **Drown triggers the enderman's water flight**: the non-living-entity
   branch of `hurtServer` (`Enderman.java:396-398`) has no
   damage-type/source exemption — drown (no entity) teleports the
   enderman out of water with p=9/10 per accepted hit; the golem-slice
   multi-hit drown cadence does NOT transfer.
4. **Goal handoff flaps CREEPY once** (see open questions): stable angry
   state requires stepping past damage+2..+8.
5. **`universal_anger` gamerule is FALSE by default in this build**
   (`GameRules.java:82`, queried live on the reference server) — the
   HurtByTargetGoal player-block branch is inert here; the universal
   anger path (`isAngryAtAllPlayers`) needs the gamerule true.
6. **An angered enderman WALKS to its target (~0.89 blocks/tick observed,
   accelerating)** — `MeleeAttackGoal` closes distance fast enough to
   cross the 16-block `teleportTowards` gate before the 15-tick delay
   elapses from short ranges (`probe-towards2.log`: from 20 blocks the
   gate is crossed at ~t+5, so no towards-teleport ever fires). The
   towards-teleport row needs the walk blocked (2-high stone ring: step
   height 1.0 < 2) while keeping LOS clear (ray over the ring top).
7. **A 3-high LOS-blocking pen delays damage-aggro ~50 ticks and expires
   the target at +300** (`unseenTicks` through walls, `TargetGoal.
   canContinueToUse` mustSee) — `probe-calm-full.log` (CREEPY t76→t376);
   long-window rows must not pen the enderman against the operator.

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| ERD-01 | MISSING | all 9 `sc_enderman_*` | a `/summon minecraft:enderman` world must contain the enderman and expose `commands.summon.success` (`SummonCommand.java`); Enderman behavior per `Enderman.java` | `commands.summon.failed` — enderman absent from `MobKind` (`replication/mobs.rs:57-67`) and the summon roster (`commands/handlers.rs:858-876,912-914`); all assertions after the precondition unexercised on SmolMC | `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_tax_monsters_ranged_enderman` |

Stock side: **no defects** — all 9 stock witnesses pass on the final
pinned bytes (Gate-3, `gate3-stock.log`, rc=0).

## Open questions and uncertainties

- **Water-cadence divergence from the golem slice**: the golem row asserts
  multi-hit drown cadence (~10t accepted hits). For an enderman the drown
  source has no entity → `hurtServer`'s non-living branch
  (`Enderman.java:396-398`) usually teleports it out of the water with
  p=9/10 per accepted hit (live probe: the first hit arrived WITH the
  flight observables — EntityEvent 46 + LevelEvent 2018 + position jump),
  so NO GUARANTEED sustained cadence exists — but impossibility is NOT
  established: consecutive `nextInt(10)` draws can both be 0 and
  `repeatedlyTryToTeleport()` (`:310-318`) can exhaust its 64 attempts
  without moving, leaving a subsequent accepted hit in the water. The
  enderman water row asserts the first deterministic hit (39.0 + drown
  DamageEvent) + the conditional flight signature; the multi-hit cadence
  stays unasserted (not-yet-covered).
- **Goal handoff flap**: after damage-aggro, CREEPY flips true at
  damage+1 (HurtByTargetGoal), false at damage+2..+4 while
  `EndermanLookForPlayerGoal` takes over the TARGET flag (STARED_AT true
  at +3), then true again at +6..+8 (its `aggroTime = 3`). Rows that need
  a STABLE angry state step past the handoff first (R2's 420-tick check
  observes the stable state). The flap itself is asserted nowhere (narrow
  window, ordering-only evidence) — candidate follow-up row.
- `customServerAiStep` daylight teleport (`Enderman.java:239-250`): needs
  `isBrightOutside()` + `tickCount ≥ targetChangeTime + 600` + the RNG gate
  `nextFloat()·30 < (br − 0.4)·2` with `getLightLevelDependentMagicValue()`
  — no deterministic finite-tick trigger surface was DEMONSTRATED in a test
  world; left UNRESOLVED (not proven unobservable); not authored.
- The persistent-anger range [400, 780] (`TimeUtil.rangeOfSeconds(20,39)`)
  is NOT wire-observable (`persistentAngerEndTime` never synced) and is
  re-sampled every tick while a target lives, so only the still-angry
  invariant at 420 ticks is assertable (done).
- `playStareSound` / `entity.enderman.stare` is client-side only
  (`Enderman.java:184-190` `isClientSide` gate; no other caller in `unz/`)
  — no server wire surface to assert.
- Pearl drop per kill is `uniform{0,1}` (no looting): a 0-outcome is legal
  vanilla (P = 1/2 per kill), so the kill row constrains only observed
  stacks (count == 1) — disclosed in LIMITS.

## Not yet covered (investigated or known, no test)

- `EndermanTakeBlockGoal` / `EndermanLeaveBlockGoal` (`Enderman.java:470-546`):
  attempt probability 1/10 per tick (`reducedTickDelay(20)`,
  `Goal.java:52-54`) at uniformly random positions in ±2/±1 boxes — no
  strict finite-tick invariant (attempts may sample non-holdable blocks;
  `enderman_holdable.json` excludes stone). Carried-block surface covered
  deterministically via `/summon` NBT instead.
- Arrow immunity + projectile-branch teleport: existing coverage
  `mobs_deep.rs` `enderman_teleports_away_from_arrow_and_takes_no_damage`
  (deduplicated).
- Basic one-hit drown damage: existing coverage `mobs_deep.rs`
  `enderman_takes_1_drown_damage_in_water` (deduplicated); the multi-hit
  cadence remains UNASSERTED here (see the water-sensitivity row).
- Daylight teleport (open question above), stare sound (client-only),
  XP orbs on `/kill` (no killer → gate `LivingEntity.java:1663-1667`).

## Negative / mutation validation evidence

**Mutation (GATE-4, LABEL: expectation-constant form)** — throwaway copy
`${VL_WORK_DIR:-/tmp/vl-work}/ent-enderman-mut` (rsync of the final bytes; NOT the author
copy), run against live stock 26.3:

- Baseline: `stock_enderman_hurt_by_player_angers_creepy_before_stared_at`
  PASS (preserved as `retired-mut-baseline.log`, rc=0, 13.21 s).
- Mutant 1 (RETIRED for this verdict, RETAINED here relabeled):
  `IDX_CREEPY: u8 = 17 → 16` — the SAME witness FAILED
  (preserved as `retired-mut-target.log`, rc=101) via the `await_event` TIMEOUT: the mutant's
  index-16 Bool lookup never matched, so the kill is TIMEOUT-LEVEL — the
  assertion-level sensitivity (a wrong VALUE at the correct index failing
  the predicate) was NOT demonstrated by this mutant. Label: timeout kill
  only; assertion-level kill unproven.
- Companion control: `stock_enderman_generic_damage_applies_and_teleport_
  stays_in_bounds` (does not use `IDX_CREEPY`) PASS under the mutant
  (preserved as `retired-mut-companion.log`, rc=0) — no leakage.
- Revert: constant restored; sha256 of both slice files matches the
  staging manifest exactly (core `d267db4f…`, support `db644ff0…`).

- Mutant 2 (R7 targeted sensitivity, this verdict; LABEL:
  assertion-inversion — the jar-side `- dir → + dir` mutation is NOT
  executable because the stock witness runs the unmodified 26.3 jar and
  `unz/` is read-only; this is the closest executable equivalent and it
  demonstrates the bound check is LIVE and direction-sensitive: an
  inverted assertion fails IMMEDIATELY at the displacement tick against
  correct towards-behaviour, and a real +dir vanilla teleport (landing
  at ~28-36 blocks) would fail the corrected `d <= 8.95` the same way):
  throwaway re-synced to the corrected bytes (core `97e57ebe…`, support
  `7642b095…`); baseline `stock_enderman_anger_teleports_towards_player_
  within_bound` PASS (`mut2-baseline.log`, rc=0, 30.69 s); mutant
  `d <= TOWARDS_BOUND → d >= TOWARDS_BOUND` (only the comparison
  flipped) → SAME witness FAILS IMMEDIATELY at the bound assertion
  ("vanilla: a towards-teleport lands … ≈ 8.945 …, got 3.7947" — the
  observed distance inside the derived (0, 8.945) range;
  `mut2-target.log`, rc=101, NOT a timeout); companion control
  `stock_enderman_hurt_by_player_angers…` (no TOWARDS_BOUND use) PASS
  under the mutant (`mut2-companion.log`, rc=0); revert verified —
  sha256 of both files matches the corrected manifest exactly. The
  observed 3.7947 also corroborates the corrected bound derivation.

Not performed: production-code mutations (SmolMC can create an enderman
through neither `/summon` nor `spawn_mob` — the roster absence means the
SmolMC side of these rows executes nothing past the summon precondition,
so no production surface is reachable for a behavioral mutant; the
stock witness runs the unmodified 26.3 jar, which is read-only).

## Gate evidence (2026-12-16, isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-enderman`)

- **Gate-1 (compile)**: `cargo check -p smolmc-sessions
  --features vanilla-likeness --tests` — zero errors, zero warnings from
  the two slice files (post-correction bytes).
- **Gate-2 (SmolMC)**: local log (`gate2-smolmc.log`) —
  `1 passed; 9 failed; 9 ignored; 15633 filtered out`, rc=101; the 1
  pass is the support self-check (pure local identity control); all 9
  failures at the single summon-precondition site
  (`edge_spawn_support.rs:356`, reply `commands.summon.failed`) = the
  uniform D1 mask (ERD-01). No assertion after the precondition executed.
- **Gate-3 (stock 26.3, `--ignored --test-threads=1 --nocapture`,
  `VL_REFERENCE_ROOT` = main checkout)** — CORRECTED bytes:
  local log (`gate3-stock.log`) —
  `9 passed; 0 failed; 0 ignored`, rc=0, 192.80 s, on the final pinned
  bytes (manifest `staging/entities/MANIFEST.txt`: core
  `97e57ebe…`, support `7642b095…`, mod.rs `d2c71d7e…`). `--nocapture`
  records the R6 instrumentation: hit 1 displacement 0.0000 (legal 1/10),
  hit 2 displacement 9.7558 (in bounds — the teleport branch WAS
  exercised), hit 3 displacement 0.0000. Intermediate rounds (8/9, 7/9,
  5/9, 1/9) are preserved in the probe logs below; every stock failure
  was root-caused from `unz/` + live probes, never by weakening an
  expectation.
- **Diagnostic probes** (temporary, deleted after use; logs preserved):
  `probe-enderman.log` (stare geometry + wire indices + compound-NBT
  failure), `probe-data.log` (`ticks_since_last_hurt_by_mob`),
  `probe-latedamage.log` (timestamp-0 trap), `probe-calm-full.log` /
  `probe-nopen.log` (LOS pen delay/expiry vs clean handoff),
  `probe-towards2.log` / `probe-towards3.log` (walk-to-target crosses the
  16-block gate), `probe-ambient.log` / `probe-r8b.log` (ambient cadence,
  sound id 598), `r4-retest.log` (short-name item match fix).

## Harness issues and requests

- **UNRESOLVED ORACLE GAP (R3 exact block-id — NOT approved coverage)**:
  the wire carries `Block.getId(state)` (`EntityDataSerializers.java:73-89`)
  — the RUNTIME `BuiltInRegistries.BLOCK` id (`BuiltInRegistries.java:196-198,367-375`
  intrusive-holders loader). The unz declaration order (`Blocks.java:85-94`:
  air, stone, granite, polished-granite, diorite, polished-diorite,
  andesite, polished-andesite, grass-block, dirt) gives dirt = 9
  zero-based, and the generated datagen table agrees (9) — but the live
  server's wire value is 10 (gate-3 R3 run: `left: 10, right: 9`); the
  runtime insertion order carries one entry before dirt that the static
  derivations do not reproduce, and blocks are not join-time synced
  registries. The discrepancy is UNRESOLVED — the carried-block row
  asserts index-16 presence + non-empty encoding only; the exact-id
  equality is NOT covered and must not be read as covered. (Item ids, by
  contrast, ARE consistent: dirt = 55 wire == table, `Items.java:126-127`
  — the R4 row asserts the numeric item identity.)
- No shared-harness patch was applied; the slice reuses the established
`edge_drops_support` → `edge_tax_golem_support` chain (`dual!`, `cmd`,
`op_player`, `await_event`, `await_event_bulk`, `bulk_steps`,
`meta_reports`, `sound_reports`, `set_creative`, `IDX_HEALTH`).