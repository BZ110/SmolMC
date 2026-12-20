# Area: `entities::edge_tax_boss_dragon_*` — Ender Dragon minimal fight slice

Status of every test: **gate-1 validated — ACCEPT (2026-12-15, automated non-author
review; NOT independent human review); integrated on main (`1fe17ef`, local, NOT
pushed).** The 13 SmolMC reds are the uniform D1 `commands.summon.failed` setup mask
(defect row: dragon absent from `MobKind`), not weakened. Mutation M1 (PHASE_TAKEOFF
4→5) is an expectation-constant control (expected-value sensitivity / non-vacuity):
SmolMC cannot summon the dragon, so no production-phase mutant was formable — labeled
per the validation rules.

## UNMASK U11 (2026-12-20, base `0e4e320`, copy `/tmp/vl-work/ent-unmask-u11`) — AWAITING VALIDATION

The D1 premise is STALE: the dragon IS in the current 39-kind `MobKind` roster
(`replication/mobs.rs:123-126` variant, `from_name` :203, hostile :461, max_health
200 :364-365; refusal for unknown kinds `commands.summon.failed`
`commands/handlers.rs:1505-1507`, peaceful :1509-1511 — default difficulty 1 = EASY,
`gamerules.rs:185` — does not trigger). The mask was EMERGENT (shared `summon()`
helper requires `commands.summon.success`), so it self-lifted with zero
test-body change (U1 precedent). `end_crystal` summons via `summoned()`
(`handlers.rs:1361-1363`) and simulates (`entities.rs:330/:350/:370`,
`ui.rs:442`). Wire chain RE-DERIVED from unz: Entity 0-7 (`Entity.java:257-271`),
LivingEntity FLAGS=8 **HEALTH=9** (:184-190 declaration order — `defineSynchedData`
CALL order differs; the registry uses declaration order), Mob=15 (`Mob.java:103`),
EnderDragon DATA_PHASE=16 (`EnderDragon.java:59`, default HOVERING=10,
`EnderDragonPhase.java:10-20`); mechanism `ClassTreeIdRegistry.define:41-47`.
Support constants DATA_HEALTH=9/DATA_PHASE=16 CORRECT.

Per-row outcomes on FINAL bytes (gate-2 `shard-ltr7488e`: 5 passed / 8 failed /
13 ignored, rc 101; stock-first 13/13 threads=1, see below):

| Row | SmolMC outcome | Class / mechanism |
| --- | --- | --- |
| `dragon_pairing_phase_and_health` | **GREEN** | health 200.0 idx-9 row + no idx-16 phase row — parity |
| `dragon_non_player_damage_ignored` | **GREEN** | gate `combat.rs:1591-1599` returns true before damage — parity |
| `dragon_body_part_scaling` | **GREEN** | 100/4+1=26 → 174.0 + DamageEvent — parity |
| `dragon_zero_damage_rejected` | **GREEN** | `amount <= 0.0` pre-refusal (`combat.rs:1529-1531`) → `commands.damage.invulnerable` (vanilla: post-scale `< 0.01`, `EnderDragon.java:493-494`; identical observable for this input) |
| `dragon_has_no_boss_bar` | **GREEN** | positive health trigger + zero BossEvent — parity |
| `dragon_sitting_threshold_takeoff` | **DEFECT RED** | MISSING — no DATA_PHASE/sitting-damage mechanism (grep-verified); health rows [150.0]/[148.0] PASS, phase-4 row never arrives (`combat.rs:270`) |
| `dragon_lethal_while_sitting_death_sequence` | **DEFECT RED** | MISSING — health 0.0 + EntityEvent 3 PASS (`hurt_mob` death branch), phase-4 row never arrives (`combat.rs:342`); downstream masked: LevelEvent 1028, XP 500, removal timing |
| `dragon_kill_removes_without_death_sequence` | **DEFECT RED** | DISCREPANCY — reply key `commands.kill.success.multiple[1]` vs vanilla `commands.kill.success.single` (players-only count, `handlers.rs:703-710`); even if matched, zero-EntityEvent assert fails (SmolMC `/kill` routes `hurt_mob` → EE3 via `pvp::death`, `mobs.rs:1839-1856`) vs vanilla `kill` override bypassing `die()` (`EnderDragon.java:539-549`). Label left to parent |
| `dragon_effect_give_fails` | **DEFECT RED** | MISSING — `/effect` mob-target surface absent: `select()` Type filter player-only (`handlers.rs:112`) → `argument.entity.notfound.entity` vs vanilla `commands.effect.give.failed` (`addEffect` false, `EnderDragon.java:935-938`). Label left to parent |
| `dragon_dying_phase_gates_damage` | **RE-MASK** (U2) | setup-blocked: CELL_FAR 80.5 > 48-block harness tracking window (`harness/mod.rs:523`, `replication.rs:81-93` min(160,48)) — `require_dragon_far_tracking_window` (stock no-op) |
| `dragon_crystal_heals_1_per_10_ticks` | **DEFECT RED** | MISSING — `checkCrystals` heal mechanic absent (`EnderDragon.java:373-401`); precondition 189.0 + crystal AddEntity PASS, heal-row wait times out at 200 ticks |
| `dragon_crystal_out_of_range_no_heal` | **RE-MASK** (U2) | setup-blocked: CRYSTAL_FAR 60.5 > 48 window — crystal AddEntity (positive trigger) never pairs; `require_dragon_far_tracking_window` (stock no-op) |
| `dragon_crystal_destruction_explodes_and_hurts_dragon` | **RE-MASK** (U2) | setup-blocked (EN_CRYSTAL gap): `/damage` mob targeting resolves MobKind only (`commands/combat.rs` `selector_mob` :29-46); `end_crystal` is `Summoned::EndCrystal` outside the roster; control API routes only 3 projectile types (`lib.rs:1504-1506`) — action not issuable; `require_crystal_damage_targeting` (stock no-op) |

Stock-first gate (threads=1, exact names, only `1 passed` accepted): 13/13 PASS.
`stock_dragon_lethal_while_sitting_death_sequence` attempt-1 FAILED at the XP
collection assert (493/500 — one 7-orb stranded beyond the fixed ±5 sweep; the
death sequence itself fully observed: health 0.0 + phase 4 + EE3 at t68,
LevelEvent 1028 at t69) → classified ENV (documented stranded-orb failure mode,
area-doc trap 7), attempt-2 PASSED; both logs preserved
(`unmask-u11-gates/witnesses/gate-stock-06-*`). Witness-stability follow-up
recorded, NOT a contract change (U2 EV6 precedent).

Flips by NAME (not totals): baseline gate-2 (2026-12-15) all 13 smolmc legs
FAILED (D1 mask) → final 5 pass + 8 fail: 5 fail→pass (mask lift), 8 fail→fail
(mechanism change), ZERO pass→fail. No gate-4 mutation round (task ruling:
pre-existing stock-backed law rows). Gates: gate-1 compile+rustfmt clean
(warning parity 29=29, `gate1-*.log`); area doc + REPORT at
`.agent-state/agent/runs/unmask-u11-gates/`. All rows remain **Awaiting
validation** (parent integrates alone).

## Original slice record (2026-12-15)

Module: `crates/sessions/src/vanilla_likeness/entities/`
Run: `cargo test -p smolmc-sessions --features vanilla-likeness vanilla_likeness::entities::edge_tax_boss_dragon_`
New files (copy only, prefix `edge_tax_boss_dragon_`):

- `edge_tax_boss_dragon_support.rs` (fixtures, decoders, full feasibility trace)
- `edge_tax_boss_dragon_combat.rs` (10 scenarios)
- `edge_tax_boss_dragon_crystals.rs` (3 scenarios)
- `entities/mod.rs` — 3 registration lines (copy only)

## Feasibility trace (summary)

`/summon minecraft:ender_dragon` has no dimension gate (`SummonCommand.java`;
`EntityType.Builder` defaults `allowedInPeaceful = true`,
`EntityType.java:528`; ENDER_DRAGON registration `EntityTypes.java:215` does
not call `notInPeaceful()`). In the flat overworld the dragon's lazy
`dragonFight` lookup (`EnderDragon.java:163-174`) never binds —
`ServerLevel.dragonFight` exists only for `hasEnderDragonFight()` dimensions
(`ServerLevel.java:270-273`, the End). Everything below is reachable
deterministically with `dragonFight == null`:

| Mechanic | Source | Test |
| --- | --- | --- |
| Pairing: AddEntity + health 200.0 (idx 9, value-invariant rows) + NO DATA_PHASE row (default-excluded) | `EnderDragon.java:109,126-128,147-150`; `SynchedEntityData.java:103-112`; `ServerEntity.java:97,341,410-417` | `dragon_pairing_phase_and_health` |
| Non-player generic damage ignored, command still succeeds | `EnderDragon.java:484-512` (`:496` gate); `DamageCommand.java:26-27` | `dragon_non_player_damage_ignored` |
| Body-part scaling `d/4 + min(d,1)` (hurtServer routes BODY) | `EnderDragon.java:489-491,514-517` | `dragon_body_part_scaling` |
| Zero damage rejected (`dmg < 0.01` → false → `commands.damage.invulnerable`) | `EnderDragon.java:493-494` | `dragon_zero_damage_rejected` |
| Sitting-damage threshold: cumulative `> 50.0` (strict) → TAKEOFF; boundary 50.0 stays | `EnderDragon.java:63,500-505`; `DragonHoverPhase.isSitting() == true` (`DragonHoverPhase.java:26-29`) | `dragon_sitting_threshold_takeoff` |
| Lethal-while-sitting death sequence: EntityEvent 3 + LevelEvent 1028 + player XP total exactly 500 (merge-invariant) + RemoveEntities | `LivingEntity.java:1331-1341,1581-1615`; `EnderDragon.java:524-530,551-615`; `ExperienceOrb.java:210-236,300-318`; `Player.java:1487-1491` | `dragon_lethal_while_sitting_death_sequence` |
| DYING-phase damage immunity + non-sitting killing blow (health 1 + phase 9; wire [124, 1]) | `EnderDragon.java:485-487,524-530`; `DragonDeathPhase.java:37-53` | `dragon_dying_phase_gates_damage` |
| `/kill` immediate removal, no death sequence, no XP | `EnderDragon.java:540-548`; `KillCommand.java:16-20,34-44` | `dragon_kill_removes_without_death_sequence` |
| No boss bar (absence, positive trigger = applied hit) | no `ServerBossEvent` in `EnderDragon.java` | `dragon_has_no_boss_bar` |
| `addEffect` false → `commands.effect.give.failed` | `EnderDragon.java:936-938`; `EffectCommands.java:29,74-91` | `dragon_effect_give_fails` |
| Crystal heal link: +1.0 HP per 10 ticks (scan `bbox.inflate(32)`, 10%/tick discovery RNG) | `EnderDragon.java:373-401` | `dragon_crystal_heals_1_per_10_ticks` |
| Out-of-range crystal → no heal (deterministic negative) | `EnderDragon.java:382-383` | `dragon_crystal_out_of_range_no_heal` |
| Crystal destruction: removal + 6.0 BLOCK explosion damages dragon on a FRESH cooldown (DamageEvent + strict decrease + no TAKEOFF) | `EndCrystal.java:87-105`; `LivingEntity.java:1293-1318`; `data/minecraft/tags/damage_type/always_hurts_ender_dragons.json`, `is_explosion.json` | `dragon_crystal_destruction_explodes_and_hurts_dragon` |

Wire-index derivation (DATA_PHASE = 16): Entity defines 8 accessors
(`Entity.java:338-345`), LivingEntity 7 (health = 9, pinned by `pairing.rs`),
Mob 1 (`Mob.java:310`), EnderDragon 1 (`EnderDragon.java:147-150`); class-tree
ids follow static-init order (`util/ClassTreeIdRegistry.java`).

## Defects

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| D1 | MISSING | all 13 SmolMC legs | dragon summonable (`SummonCommand.java`, `EntityTypes.java:215`) | **RETIRED by UNMASK U11**: `commands.summon.failed` uniform setup mask — premise stale at `0e4e320` (39-kind roster, `mobs.rs:123-126/:203`); mask self-lifted, superseded by D-U11-1..5 below | `test.sh vanilla_likeness::entities::edge_tax_boss_dragon_` |
| D-U11-1 | MISSING | `dragon_sitting_threshold_takeoff`, `dragon_lethal_while_sitting_death_sequence` | sitting-damage accumulation > 0.25·maxHealth → TAKEOFF phase row (DATA_PHASE=16) + phase mechanics (`EnderDragon.java:63,500-505`; `EnderDragonPhase.java`) | no DATA_PHASE mechanism (grep-verified absent): health rows 150.0/148.0 + 0.0 and EntityEvent 3 PASS, phase rows `[]` at both TAKEOFF asserts | gate-2 `shard-ltr7488e` (`combat.rs:270`, `:342`) |
| D-U11-2 | MISSING | `dragon_lethal_while_sitting_death_sequence` (downstream) | `tickDeath`: LevelEvent 1028 + XP total 500 + removal ≥ 200 (`EnderDragon.java:551-615`) | masked behind D-U11-1 on SmolMC (phase assert first); stock witness carries (493/500 stranded-orb ENV note above) | same gate-2 |
| D-U11-3 | DISCREPANCY | `dragon_kill_removes_without_death_sequence` | `/kill` one mob → `commands.kill.success.single` + immediate removal, NO EntityEvent 3 (`EnderDragon.java:539-549` kill override; `KillCommand.java`) | reply `commands.kill.success.multiple[1]` (players-only count, `handlers.rs:703-710`); kill routes `hurt_mob` → EE3 (`mobs.rs:1839-1856`). Label left to parent | gate-2 `shard-ltr7488e` (`edge_drops_support.rs:193`) |
| D-U11-4 | MISSING | `dragon_effect_give_fails` | `addEffect` false → `commands.effect.give.failed` (`EnderDragon.java:935-938`; `EffectCommands.java`) | `/effect` has no mob-target surface: `argument.entity.notfound.entity` (`select()` Type player-only, `handlers.rs:112`). Label left to parent | gate-2 `shard-ltr7488e` (`edge_spawn_support.rs:368`) |
| D-U11-5 | MISSING | `dragon_crystal_heals_1_per_10_ticks` | crystal heal link +1 HP/10t within `bbox.inflate(32)` (`EnderDragon.java:373-401`) | heal mechanic absent (grep-verified): precondition 189.0 + crystal AddEntity PASS, 200-tick heal-row wait times out | gate-2 `shard-ltr7488e` (`edge_spawn_support.rs:203`) |
| R-U11-1 | U2 re-mask (INFRA) | `dragon_dying_phase_gates_damage`, `dragon_crystal_out_of_range_no_heal` | (setup surface) | CELL_FAR 80.5 / CRYSTAL_FAR 60.5 > 48-block harness tracking window (`view_distance=3`, `replication.rs:81-93`) — stock (view-distance=10) carries; `require_dragon_far_tracking_window` | gate-2 `shard-ltr7488e` (`support.rs:385`) |
| R-U11-2 | U2 re-mask (EN_CRYSTAL) | `dragon_crystal_destruction_explodes_and_hurts_dragon` | (action surface) | `/damage` cannot target `end_crystal`: `selector_mob` MobKind-only (`commands/combat.rs:29-46`); control API routes 3 projectile types (`lib.rs:1504-1506`) — `require_crystal_damage_targeting` | gate-2 `shard-ltr7488e` (`support.rs:412`) |

## Gate-3 traps found while tracing (stock differential evidence)

1. **Pairing double health row**: the constructor's `setHealth(200)` marks
   the synched data dirty (`SynchedEntityData.set`, `SynchedEntityData.java:65-75`);
   `sendPairingData` sends the non-default snapshot (`ServerEntity.java:97,341`)
   WITHOUT clearing the flag, so the first `sendChanges` re-flushes health
   (`sendDirtyEntityData`/`packDirty`, `ServerEntity.java:410-417`). Observed
   `[200.0, 200.0]` — the test asserts value invariance, not row count.
   DATA_PHASE (10 == define-time default) is never dirty → never sent.
2. **Expected-failure replies need `exec_fail`** (exactly one red
   `sendFailure` wrapper + key); the success-only `cmd` helper misreads them
   (observed "got `commands.damage.invulnerable`" against an identical key).
3. **Damage-cooldown DIFF branch**: a stronger repeat hit within the 20-tick
   cooldown applies `damage - lastHurt` with `tookFullDamage = false` → NO
   `DamageEvent` (`LivingEntity.java:1293-1300`). Gate-3 crystal scenario
   originally pre-damaged the dragon (lastHurt 11.0); the explosion's
   body-scaled ≈17.29 then took the diff path (observed drop exactly
   6.29167 = 17.29167 − 11.0, no DamageEvent). The scenario now runs on a
   fresh cooldown so the gate + event contract is cleanly observable.
4. **Same-tick coalescing**: hit2's internal health 0.0 and
   `handleKillingBlow`'s `setHealth(1)` both happen before the flush → the
   wire shows one row (1.0), not [0.0, 1.0].
5. **Explosion knockback bypasses the `knockback` override**:
   `ServerExplosion.hurtEntities` uses `entity.pushFromExplosion`
   (`ServerExplosion.java:208-211`); the sitting-phase override
   (`EnderDragon.java:532-537`) does not intercept it (observed
   `EntityMotion vel [-0.235, 0.799, 0]` on a sitting dragon). Not asserted
   (out of slice scope) — recorded here for the combat area.
6. **Stock side-observation**: the killing blow fired the
   `advancements.end.kill_dragon` criterion (game-event driven) even in the
   overworld — advancement area, out of scope, recorded only.
7. **Award-time orb merge removes entities**: at `dragonDeathTime == 200`
   the 40-award (37+3) and the 100-award (73+17+7+3) spawn into the same
   1x1x1 box; `tryMergeToExisting` (`ExperienceOrb.java:210-236`) can absorb
   the trailing 3 into the existing 3-orb (1/40 id-match), so the wire shows
   23 AddEntitys / sum 497 (gate-3 observed). `DATA_VALUE` is set once at
   construction (`:72`) and merges bump the PRIVATE `count` (`:232`) — the
   wire orb sum/multiset is therefore NOT a faithful XP contract; the
   player total (`playerTouch` → `giveExperiencePoints` per count unit,
   `:300-318`) IS merge-invariant. The lethal witness asserts the player
   `Cb::Experience` total == 500 via the Stock collection driver: re-tp
   into the orb column every 5 ticks while waves spawn + bounded ground
   sweep (spawn drift ≤ 0.2/tick/axis, `:57`, scatters landed orbs ~±7 —
   one fixed tp stranded them; two gate-3 runs failed collection before
   the sweep was added).

## Open questions and uncertainties

1. RESOLVED (gate-3): `Cb::LevelEvent { kind: 1028, pos }` arrived as traced
   (lethal-while-sitting witness passed: EntityEvent 3 + LevelEvent 1028 +
   orb sum 500 + RemoveEntities all observed on live 26.3).
2. Orb merge RNG (`tryMergeToExisting`/`scanForMerges`, id%40 + value) makes
   orb COUNT non-deterministic; only the SUM (500) is asserted — stock run
   confirmed the sum.
3. The explosion damage float chain
   (`(pow²+pow)/2*7*2r+1`, `ExplosionDamageCalculator.java:30-37`) is not
   asserted exactly (ray-trace exposure input); the gate-3 run observed the
   diff-path drop 6.29167 consistent with exposure 1.0 at 2 blocks. If a
   future slice needs the exact value, re-derive `getSeenPercent` for the
   16x8 body first.

## Not yet covered (investigated, source-backed exclusions)

- `EnderDragonFight` binding + everything fight-driven (crystal respawn,
  portal, egg, 12000 XP, boss music/fog, `onCrystalDestroyed` head damage,
  LANDING/SITTING_*/CHARGING/STRAFE/HOLDING phases): require the End
  dimension (`ServerLevel.java:270-273`). TAKEOFF→HOLDING_PATTERN flight is
  RNG-path dependent (24-node graph + `random.nextFloat()*20` y-offsets).
- Growl/flap sounds: `isClientSide()`-only (`EnderDragon.java:140,157`).
- Wing/neck contact damage (`:403-442`): push-only while sitting; post-takeoff
  geometry is flight-RNG dependent.
- Movement/flap physics: zero-packet species already pinned by
  `attr_base_matrix.rs:82,448-459,682,707` (dedup — not repeated).
- `checkDespawn` empty override (`:836-837`): despawn machinery + long window.
- Save-data keys `DragonPhase`/`DragonDeathTime`/`sitting_damage_received`
  (`:818-834`): persistence area.
- Dragon-fireball surface: `edge_proj3_stock.rs:823`, `edge_sync2_rows.rs:495`,
  `edge_evt_catalog.rs` (dedup — not repeated).

## Negative / mutation validation evidence

**Gate 1 (compile)**: zero warnings from the slice's files; the ONE crate
warning (`edge_raid_bottle.rs:362` unused `a`) pre-exists this work.

**Gate 2 (SmolMC)**: `logs/gate2_smolmc_final.log` — 0 passed / 13 failed /
13 ignored, rc 101; all 13 failures are the identical uniform
`commands.summon.failed` SETUP mask (defect D1), 0.20 s.

**Gate 3 (stock 26.3, `--ignored --test-threads=2`, VL_REFERENCE_ROOT = main
checkout)**: `logs/gate3_stock_final4.log` — **13 passed / 0 failed**,
rc 0, 203.98 s, against the exact staged bytes (manifest below). (Identical
result in `gate3_stock_final3.log`; earlier runs `gate3_stock.log` /
`_v2` / `final2` drove the trap fixes listed above — preserved, not
overwritten.)

**M1 EXECUTED — KILL confirmed (2026-12-15)**: mutant = `PHASE_TAKEOFF:
i32 = 4 → 5` (SITTING_FLAMING's id) in the support constants, applied
in-place in the authoring copy (wither-slice precedent); target =
`stock_dragon_sitting_threshold_takeoff`: **FAILED** at the intended
assertion — `TAKEOFF after cumulative 52.0 > 50.0: left: [4] right: [5]`
(`logs/mutation_M1_target.log`, rc 101 — a mutant-specific behavioral
failure, not a compile error/timeout/setup panic). Companion =
`stock_dragon_pairing_phase_and_health`: **PASSED** 1/1 (`logs/
mutation_M1_companion.log`, rc 0 — asserts phase rows EMPTY, immune to the
constant). Reverted; support hash back to `b66cf4b1…` (== manifest);
gate-3 final4 re-run on the reverted bytes passed 13/13.

**Staged manifest** (`logs/MANIFEST.sha256`, verified `shasum -c` OK):

```
1b14d1e2… edge_tax_boss_dragon_combat.rs
ea5c604f… edge_tax_boss_dragon_crystals.rs
b66cf4b1… edge_tax_boss_dragon_support.rs
a6684470… entities/mod.rs (3 registration lines, copy only)
9ae1c54e… docs/vanilla-likeness/areas/entities-edge_tax_boss_dragon.md
```

(all hashes full-length in `logs/MANIFEST.sha256`; the doc hash predates
the final doc touch-up — re-verify with `shasum -c` after integration).

## Harness issues and requests

None. (The `exec_fail` vs success-only `cmd` confusion was author error,
fixed in-slice; `Stock::tp` covered the collection driver without harness
changes.)