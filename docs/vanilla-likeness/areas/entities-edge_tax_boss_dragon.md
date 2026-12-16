# Area: `entities::edge_tax_boss_dragon_*` — Ender Dragon minimal fight slice

Status of every test: **gate-1 validated — ACCEPT (2026-12-15, automated non-author
review; NOT independent human review); integrated on main (`1fe17ef`, local, NOT
pushed).** The 13 SmolMC reds are the uniform D1 `commands.summon.failed` setup mask
(defect row: dragon absent from `MobKind`), not weakened. Mutation M1 (PHASE_TAKEOFF
4→5) is an expectation-constant control (expected-value sensitivity / non-vacuity):
SmolMC cannot summon the dragon, so no production-phase mutant was formable — labeled
per the validation rules.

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
| D1 | MISSING | all 13 SmolMC legs | dragon summonable (`SummonCommand.java`, `EntityTypes.java:215`) | `commands.summon.failed` uniform setup mask — dragon not in SmolMC `MobKind` (gate-2 log: 13/13 identical SETUP panic) | `test.sh vanilla_likeness::entities::edge_tax_boss_dragon_` |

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