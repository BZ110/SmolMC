# Entities edge slice 2: zombie door breaking (`edge_ai_goals2`)

**STATUS: gate-1 validated — ACCEPT (automated review, 2026-12-11: full re-audit + corrected-snapshot re-audit, blocking EMPTY after BL fixes). Integrated in `7e25847`. Four-gate record: gate-1 source ACCEPT; gate-2 integrated-tree confirmation 4/7/10 rc=101 == smol6; gate-3 stock D-series + documented 2/5 drift class (ruling: fail-loudly design accepted, no fixture mandated); gate-4 mutations M1/M1b/M3/M4b/M5 genuine kills.**

Run: `scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_ai_goals2`.
Stock witnesses: `VL_REFERENCE_ROOT=<repo-root> CARGO_TARGET_DIR=$PWD/target/vl-check scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_ai_goals2 -- --ignored --test-threads=1` (the exact-sequence witness is long: up to ~1400 stepped ticks; run it alone).
All cases: **gate-1 validated — ACCEPT (2026-12-11).** Expectations come only from `unz/` (per-test citations) and the datagen-derived state tables (`scripts/vanilla_likeness/derive.py`).

Modules (all under `crates/sessions/src/vanilla_likeness/entities/`):

| File | Content |
| --- | --- |
| `edge_ai_goals2_support.rs` | derived constants with `unz/` citations (240-tick break time, stage cadence S+24k−1, removal S+239, stop S+242, continue-radius 2.0, node-scan 2.25, LOS-memory 30→~60 ticks, acquisition roll 1/5, stroll roll 1/60, 1019-roll 1/20), packet decoders (`block_destructions`, `swing_animations` raw-varint decode of `Cb::Other`/0x7b, backend-neutral `block_updates_at` covering `Cb::BlockUpdate` AND `Cb::SectionBlocks`, `level_events_full`), door-state resolution via `vanilla::state` + `describe_state` round-trip, scene builders (3-cell west pocket + corridor, close-the-door helper, `set_difficulty`/`set_griefing`/`summon_zombie`), the aggressive-flag witness (`data_values(ev, id, 15)` bit 4) and the self-check (float progression re-run in f32, race/LOS/confinement arithmetic, probability bounds, state-id round-trips) |
| `edge_ai_goals2_break.rs` | positive rows: the exact 240-tick break sequence; the open-door walk-through row |
| `edge_ai_goals2_gates.rs` | gate rows: EASY, NORMAL, mid-break difficulty abort, mobGriefing flip, iron-door control swap, missing-NBT |

## Scope correction vs the slice brief

The brief said "DoorInteractGoal / OpenDoorGoal: zombie OPENS (not breaks) doors on hard". `unz/` says otherwise: `OpenDoorGoal` has exactly one consumer in 26.3 — `AbstractIllager.RaiderOpenDoorGoal` (`world/entity/monster/illager/AbstractIllager.java:46-56`, `Vindicator.java:69`, raid-gated). The zombie's only door goal is `BreakDoorGoal` (`Zombie.java:102`) — direct CONSTRUCTION is zombie-only; `Vindicator.VindicatorBreakDoorGoal` (`Vindicator.java:181-207`, raid-gated, `seconds=6` -> `max(240,6)=240`, sets the MOVE flag) SUBCLASSES it. Zombies BREAK closed wooden doors on HARD and never open/close doors. Villager door use (`ai/behavior/InteractWithDoor.java`) is a brain behavior, out of scope (see "Not covered").

## Trigger mechanism (why the scene looks like this)

`BreakDoorGoal.canUse` needs `horizontalCollision` + a live unfinished path whose node scan finds a wooden door within 2.25 (sqr) + `mobGriefing` + HARD + closed door (`BreakDoorGoal.java:34-37`, `DoorInteractGoal.java:56-81`). A closed door blocks eye-to-eye LOS, so target acquisition cannot happen behind it — the deterministic trigger is the classic race: **door starts OPEN → acquisition through the doorway (witnessed by the aggressive flag, synched data index 15 bit 4: `Entity.java:338-345` + `LivingEntity.java:184-190` → `Mob.java:103` index 15, `Mob.java:1434-1438` bit 4; cross-confirmed by SmolMC's own encoder `crates/protocol-777/src/pvp.rs:527-535`) → `MeleeAttackGoal.canUse` creates the path (`MeleeAttackGoal.java:47-51`) → the scenario CLOSES the door mid-approach → `recomputePath` (`ServerLevel.java:1204-1219`) re-runs A*; the door cell converts `DOOR_WOOD_CLOSED`→`WALKABLE_DOOR` (`world/level/pathfinder/WalkNodeEvaluator.java:425`, malus 0 `PathType.java:11`) because the summon NBT set `canOpenDoors` (`Zombie.java:155-170`, `SummonCommand.java:46,66-71` finalize=false so the random spawn rolls `Zombie.java:458,509-516` never run) → the zombie is stopped by the slab → the goal starts.**

A stroll-only trigger was derived and REJECTED: the zombie's stroll is `WaterAvoidingRandomStrollGoal` (`Zombie.java:127`), off-water taking `LandRandomPos.getPos(mob,10,7)` with probability 0.999 (`WaterAvoidingRandomStrollGoal.java:29`) and the base `DefaultRandomPos.getPos(mob,10,7)` (`RandomStrollGoal.java:66-68`) otherwise (`:10` PROBABILITY=0.001); either generator is best-of-10 over random ±10/±7 directions (`RandomPos.java:22-28,93-111`, equal 0.0 weights `PathfinderMob.java:22-28` make the first valid candidate win) over ~460 valid surface cells; door-crossing targets are ~3 of them → ~0.7%/passing-roll → >90% failure in a 1200-tick window.

## Coverage

| Mechanic | Vanilla source (`unz/`) | Tests (SmolMC name; stock witness `stock::<name>`) | Boundaries / variants |
| --- | --- | --- | --- |
| Exact 240-tick break sequence | `ai/goal/BreakDoorGoal.java` (whole class); `monster/zombie/Zombie.java:91-93,102,155-170,378-383`; `commands/SummonCommand.java:46,66-71` (finalize=false); `ai/goal/GoalSelector.java:90-146` + `Mob.java:791-807` (parity → stop at S+242); `Level.java:261-286` + `NeighborUpdater.java:41-62` + `DoorBlock.java:70-74` + `Block.java:232-243,389-398,496-502` (cascade: 2001@lower with pre-removal id, drop, 2001@upper air-id); `data/minecraft/loot_table/blocks/oak_door.json`; `ChunkHolder.java:204-235` (SectionBlocks batching) | `hard_zombie_breaks_closed_oak_door_in_the_exact_240_tick_stage_sequence` | stages 0..10 at S+24k−1 (f32 progression self-checked), removal R=S+239 with exact direct-packet seq order, state flush windowed [R,R+2], stop −1 at S+242 exact, ≥1 1019 + ≥1 swing (0,1,6) in [S,S+241], exactly 2×2001 (lower data=oak_lower_closed id, upper data=air 0), exactly 1 drop (oak_door ×1, bounded pop), no damage in the frozen window |
| Open door never broken/opened/closed | `BreakDoorGoal.canUse:36` (`!isOpen`); `DoorInteractGoal.isOpen:27-38`; `OpenDoorGoal` sole consumer `AbstractIllager.RaiderOpenDoorGoal:46-56` (zombies never register it); `world/level/pathfinder/WalkNodeEvaluator.java:428-430` (DOOR_OPEN walkable) | `zombie_with_can_break_doors_walks_through_an_open_door_and_never_opens_or_closes_one` | crossing evidence (synced x ≥ 0.0 from spawn −2.5); zero destruction/1019/1021/2001/block-state at the door; halves stay mirrored open; swings NOT asserted (post-crossing attack swings are wire-identical to break swings) |
| Difficulty gate (EASY/NORMAL) | `BreakDoorGoal.java:36` + `Zombie.java:91-93` (HARD-only predicate); `Difficulty.java:14` | `easy_zombie_...`, `normal_zombie_...` | trigger proven live (aggressive flag + close-the-door + reached-doorway band x ≥ −0.9) → zero packets + door intact; stock EASY precondition = join-time ChangeDifficulty(1) (`PlayerList.java:168`); `/difficulty easy` same-value set fails (`DifficultyCommand`) — never run |
| Continue-gate abort (HARD→EASY mid-break) | `canContinueToUse:45-48` re-checked on full-pass cleanup (`GoalSelector.java:90-102`, every 2 ticks); `stop():50-53` sends −1 | `hard_zombie_aborts_a_running_door_break_when_difficulty_drops_below_hard` | stage 4 exact at S+95 → `/difficulty easy` + ChangeDifficulty(1) → −1 within [t_change, t_change+3]; door intact; nothing after −1 |
| mobGriefing gate + flip | `BreakDoorGoal.java:36`; `GameRules.java:56` (default true); flip restarts while the target is still held (LOS memory ≈60 ticks, `TargetGoal.java:62-66` counted on full passes) | `mob_griefing_false_blocks_the_break_and_re_enabling_it_starts_the_same_zombie` | phase-1 zeros with trigger live; phase-2 SAME zombie's stage 0 at the upper half within 30 ticks of the flip, door still intact |
| Continue-side griefing ASYMMETRY (B-1) | `BreakDoorGoal.java:45-48` — `canContinueToUse` = `breakTime <= getDoorBreakTime() && !isOpen() && closerToCenterThan(2.0) && isValidDifficulty` — **no MOB_GRIEFING predicate** (contrast canUse `:36`); the removal's pop is not griefing-gated either (no MOB_GRIEFING consumer on the `BreakDoorGoal.tick` destroy/pop path) | `hard_zombie_door_break_continues_through_a_mid_break_mob_griefing_flip` | flip at stage 4 (S+95, exact) → FULL sequence stages 0..10 at S+24k−1 + ONE −1 at S+242, NO −1 before R=S+239; cascade at R (1021@upper data 0; 2001 lower=oak_lower_closed / upper=air; direct order stage10<2001lo<1021<2001up; drop oak_door×1 bounded pop; one air observation per half in [R,R+2]); no player damage |
| Continue-side isOpen abort — player-open mid-break (B-2) | `BreakDoorGoal.java:45-48` `!isOpen` branch + `DoorInteractGoal.isOpen:28-41`; cleanup fails → `stop()` `:51-53` sends `destroyBlockProgress(−1)`; canUse's own `!isOpen` (`:36`) prevents restart while open; stock `/setblock` places regardless of entity presence (`BlockInput.place:77-84` → setBlock, no collision check) | `hard_zombie_door_break_aborts_with_stop_stage_when_the_door_is_opened_mid_break` | open at stage 4 (S+95, exact) → −1 within [t_open, t_open+3] of the first visible open flip; destruction list ends at −1 (no stage >4, nothing after); both halves stay mirrored OPEN; every in-window block observation carries the OPEN id (never air); zero 1021/2001/item-AddEntity; no player damage |
| Wooden-door type gate (iron) + swap control | `DoorInteractGoal.canUse:63-70` (`isWoodenDoor`); `DoorBlock.java:241-250` (`canOpenByHand`); `world/level/pathfinder/WalkNodeEvaluator.java:552,425` (DOOR_IRON_CLOSED never converted) + `PathType.java:11` (malus −1) + `isNeighborValid:170-172` | `iron_door_is_never_broken_and_swapping_the_same_scene_to_oak_starts_a_fresh_flagged_zombie` | phase 1: acquisition flag → close iron → re-path FAILS → zombie stops west (x < −0.25) + zeros + door intact over 600 ticks; phase 2: swap to oak → fresh identical-NBT zombie → same trigger → stage 0 (fresh zombie because phase-1's path died with the target memory — `canUse` needs a live path) |
| Missing `CanBreakDoors` NBT | `Zombie.java:155-170` (goal registration only via `setCanBreakDoors`); `:378-383` (NBT key); `SummonCommand` finalize=false (no spawn rolls `:458,509-516`); `world/level/pathfinder/WalkNodeEvaluator.java:425` (no conversion → malus −1 impassable); acquisition LOS gate `TargetingConditions.java:16,92-98` (`checkLineOfSight` default true, `forCombat` keeps it) | `zombie_without_the_can_break_doors_nbt_never_reaches_or_breaks_a_closed_door_on_hard` | HARD + reachable player + closed door from start → zero packets, x < −0.25, NO aggressive flag (no LOS → no acquisition), door intact over 600 ticks |

Self-check (plain `#[test]`): `edge_ai_goals2_support_self_check` — the Java float
progression `(int)((float)b/240*10)` re-run in Rust f32 for every stage boundary
(24k and 24k−1, k=0..10, plus 241/242 pinned at 10); the constant cross-checks
(240/24, 239/242, 2.0²/2.25, 30→60, roll intervals 5/60/20, level-event ids,
difficulty ids); the wall table (60 walls, sealed pocket, no wall overlapping
the spawn/player AABB — the `in_wall` trap below, no wall on door/doorway-top/
corridor/post cells); confinement radius arithmetic (pressed −0.3 → 2.89, mid −0.5 →
3.25, pocket −1.5 → 6.25 > 4 = the documented drag class); the close-the-door race
(2.2/0.23 ≈ 9.57 ticks to the slab vs ≈4-6 close latency; worst-case position −0.89
west of the −0.4875 overlap band); the acquisition LOS through the open doorway
(ray y ∈ (64,66) at both door columns, z=0.5 clears the open slabs by 0.3125, and
the same floor-level ray is blocked when closed); probability bounds ((4/5)^75 <
6e-8, (59/60)^600 < 5e-5, (19/20)^242 < 5e-6, drag < 5e-3); the data-index
derivation 8+7=15 (Entity.java:338-345 + LivingEntity.java:184-190 declaration
order; cross-confirmed by `protocol-777/src/pvp.rs:527-535`); and the door state-id
round-trips through `vanilla::describe_state` (oak/iron × lower/upper × open/closed,
all `facing=east`, air = 0, all distinct).

## SmolMC-side results (run `goals2_smol6.log`, 2026-12-11 — delivered code incl.
the B-1/B-2 rows + the iron phase-2 kill fix; `goals2_smol5.log`/`smol4`/`smol3`
identical for the prior rows, `goals2_smol2.log` SUPERSEDED by the scene fix)

Self-check GREEN; 4 rows GREEN, 7 RED (11 selected tests: self-check + 10
scenario rows; the 10 ignored stock twins are excluded without `--ignored`).
Every row's fixtures, commands and summon preconditions SUCCEEDED — no setup
masks. The earlier `goals2_smol2.log`
(8/8 RED) is SUPERSEDED: it ran with the fatal scene bug (spawn AABB inside
the west wall — Authoring traps §1), which also broke SmolMC pathfinding from
the occupied start cell and made the reached-doorway evidence unreachable in
the EASY/NORMAL/open-door rows. After the west wall moved to x=−4:

| Row | Result | First failure / positive evidence | Class |
| --- | --- | --- | --- |
| open-door walk-through | **GREEN** | crossing (x ≥ 0.0 within 300 ticks), zero destruction/1019/1021/2001/block-state, both halves stay mirrored OPEN, tracked | — |
| EASY gate | **GREEN** | reached-doorway band (x ≥ −0.9), door intact, zero packets | — |
| NORMAL gate | **GREEN** | reached-doorway band, door intact, zero packets | — |
| exact-sequence | RED | stage-0 wait (1200 ticks) | ENT-01 MISSING door breaking |
| difficulty abort | RED | stage-4 wait (1320 ticks) | ENT-01 MISSING door breaking |
| griefing flip | RED | phase-2 flip wait (30 ticks) — phase 1 (reached-doorway + zeros with griefing off) PASSED | ENT-01 MISSING door breaking |
| griefing flip MID-break (B-1) | RED | stage-4 wait (1320 ticks) — the break never starts, so the flip asymmetry is untestable on SmolMC until ENT-01/ENT-02 | ENT-01 MISSING door breaking |
| player-open MID-break abort (B-2) | RED | stage-4 wait (1320 ticks) — same mask | ENT-01 MISSING door breaking |
| iron + swap control | RED | control stage-0 wait (120 ticks) — phase 1 (iron zeros + x < −0.25) PASSED | ENT-01 MISSING door breaking |
| no-NBT | RED | `!aggressive_seen` (gates.rs:1232-1237 pre-BL-fix revision, smol6 panics at 1232:5; corrected snapshot: gates.rs:1245-1250) — door zeros + x < −0.25 PASSED before it | ENT-03 acquisition-LOS gate |

## Stock-witness results

Stock carries the contract; the SmolMC REDs above are the defect reports.
Two delivery rounds, all logs preserved (nothing overwritten):

- **First delivery** (`goals2_stockB1/C1/C2.log`): 8 witnesses — see history
  below. B1's 6 passes predate the 14-line iron-fix insertion (locality
  proven by the uniform +14 line shift); C2 re-ran iron post-fix.
- **Re-audit** (`goals2_stockD1..D7.log`, fresh, delivered code incl. B-1/B-2
  + the iron phase-2 kill fix):

| Stock witness | First delivery | Re-audit | Proven end-to-end |
| --- | --- | --- | --- |
| `hard_zombie_breaks_..._exact_240_tick_stage_sequence` | C1 GREEN (109.2 s) | D1 RED — west-drift flake (S=114; stages 0-9 EXACT until the drift interrupted at S+226; sampling D3/D4/D5 in the flake table); D2 skip-flagged out of the 9-row run | the full mechanism when uninterrupted: open-door acquisition (aggressive flag, index 15 bit 4 flickering 0/4 per `ZombieAttackGoal.tick`) -> close-the-door race -> `WALKABLE_DOOR` re-path -> slab contact -> stages 0..10 at S+24k-1 (f32 progression), removal R=S+239 with the direct-packet order destruction(10) < 2001@lower(data=oak_lower_closed) < AddEntity(oak_door x1, bounded pop) < 1021@upper < 2001@upper(data=air), state flush in [R,R+2], stop -1 at S+242, >=1 1019 + >=1 swing in [S,S+241], no player damage across the frozen window |
| `zombie_with_can_break_doors_walks_through_an_open_door_...` | B1 GREEN | D2 GREEN | crossing (x >= 0.0), zero break packets, halves stay mirrored open, tracked |
| `easy_...` / `normal_...` | B1 GREEN | D2 GREEN | HARD-only predicate: reached-doorway trigger live, zero packets, door intact |
| `hard_zombie_aborts_..._difficulty_drops_below_hard` | B1 GREEN | D2 GREEN | stage 4 at S+95 -> `/difficulty easy` + ChangeDifficulty(1) -> stop -1 within [t_change, t_change+3], nothing after |
| `mob_griefing_false_...` (start-gate) | B1 GREEN | D2 GREEN | phase-1 zeros with the trigger live; phase-2 SAME zombie's stage 0 within 30 ticks of the flip |
| **B-1** `hard_zombie_door_break_continues_through_a_mid_break_mob_griefing_flip` | (new) | **D2 GREEN** | the continue-side asymmetry: flip at stage 4 (S+95 exact) -> stages 5..10 at the exact cadence, NO -1 before R, full removal cascade at R (1021@upper data 0; 2001 lower=oak_lower_closed/upper=air; direct order; drop oak_door x1 bounded; air observations [R,R+2]), no player damage |
| **B-2** `hard_zombie_door_break_aborts_with_stop_stage_when_the_door_is_opened_mid_break` | (new) | **D2 GREEN** | open at stage 4 (S+95 exact) -> -1 within [t_open, t_open+3]; destruction ends at -1; both halves stay mirrored OPEN (never air); zero 1021/2001/item-AddEntity; no player damage |
| `iron_door_..._swapping_the_same_scene_to_oak_...` | C2 GREEN (81.8 s, post `clear_door` fix) | D2 RED — the phase-2 damage anchor (residual R5) met zombie A's LEGITIMATE re-acquisition + attack the moment the oak door opened (DamageEvent cause/direct = A's id); anchor REMOVED. D6 RED — same root cause, second manifestation: A's body parked at the door face BLOCKED B (B crawled to x ≈ −1.0, zero-delta MoveEntity tail t824..t846) while A itself ran stages 0-4 on the swapped door. FIX: stock-only `/kill @e[type=minecraft:zombie]` removes A before the swap (SmolMC's selector layer resolves players only — `commands/handlers.rs:112`; no door-break AI exists there to contend); phase-1 anchor kept, phase-2 anchor stays removed (B cannot acquire through the closed door in 120 ticks); **D7 GREEN** (`goals2_stockD7.log`, 80.5 s, EXIT=0 — the kill fix works on stock) | phase 1: iron never broken, A stops west, door intact over 600 ticks, A provably harmless (damage anchor); phase 2: A removed -> air-clear -> oak swap -> fresh zombie B's break starts (stage 0, upper half, within 120 ticks) |
| `zombie_without_the_can_break_doors_nbt_...` | B1 GREEN | D2 GREEN | bare zombie: no acquisition (LOS gate), x < -0.25, zero packets, door intact over 600 ticks |

Run mechanics: B1/D2 ran the short witnesses with `--test-threads=2`; C1/D1-7
the long/remaining ones with `--test-threads=1` (REFERENCE.md: one thread for
the long exact-tick witness). `B2/B3` were no-op invocations (a `--exact`
filter typo selecting 0 tests — EXIT=0, "0 measured"; superseded by C1/C2).

## Mutation / negative controls (throwaway copy `ent-goals2-mut`, all reverted + `cmp`-verified)

| Control | Mutation | Expected | Result |
| --- | --- | --- | --- |
| M1 | `walls()` reverted to the original defect geometry (west wall x=−3, 54 cells) | self-check RED | **RED** — `wall count: 9*2*3 + 3 + 3, left: 54` (count guard fires first), `goals2_mutM1.log` EXIT=101 |
| M1b | count kept at 60 but one wall moved onto the spawn AABB's upper-body cell (−3,65,0) | self-check RED with the in_wall message | **RED** — `wall [-3, 65, 0] overlaps the zombie spawn AABB (in_wall trap)` (the AABB guard itself), `goals2_mutM1b.log` EXIT=101 |
| M3 | exact-sequence stage expectation `s + 24k − 1` → `s + 24k` (cadence off by one) | stock witness RED at the sequence assert | **RED** — left (live stock) `136,159,183,…,375,378(stop)` vs right (mutated) `136,160,184,…,376,378`: divergence from stage 1 caught at the `assert_eq` (`goals2_mutM3.log` EXIT=101). The live run also re-confirms the cadence: S=136, stage k at S+24k−1, removal 375, stop −1 at 378 |
| M4 | B-1 expected sequence: inject an expected `−1` at `t4 + 2` (right after the mid-break griefing flip) — models the WRONG parity "a flip aborts a running break" | stock witness RED at the full-sequence `assert_eq` | **RED** — first attempt (`goals2_mutM4.log`) INCONCLUSIVE: the west-drift flake killed the row at S+136 before the mutated assert (flake table). Re-run `goals2_mutM4b.log` EXIT=101 (99.48 s): `assert_eq` at gates.rs:626 — left (live stock) `114,137,161,…,353,356(stop)` = the full uninterrupted sequence (the clean run re-confirms the B-1 continue-contract on stock: stages 5..10 at the exact cadence after the flip, no −1 before R), right (mutated) carries the extra `(211, −1)`; divergence at index 1 caught on the real observed values |
| M5 | B-2 stop window `[t_open, t_open+3]` → `[t_open+4, t_open+7]` | stock witness RED at the window assert, on the observed stop tick | **RED** — `goals2_mutM5.log` EXIT=101 (62.34 s): gates.rs:869 — observed stop −1 at t=212 = t_open(211)+1, inside the TRUE window but outside the mutant's; the assert fires with the real observed tick ("stage -1 at 212 must follow the open flip at 211") |

No control weakened or skipped a parity expectation; every mutation was a
single-line perturbation of an EXPECTED value (never of a production path or
the shared harness), reverted immediately, and `cmp`-verified against the
working copy.

## Defects

Repro: `CARGO_TARGET_DIR=$PWD/target/vl-check scripts/vanilla_likeness/test.sh <test path>`.
The class is the first failure class; later assertions of a test are reached only
once that is fixed.

| ID | Class | Tests | Vanilla expectation (source) | Observed on SmolMC |
| --- | --- | --- | --- | --- |
| ENT-edge_ai_goals2-01 | MISSING | `hard_zombie_breaks_closed_oak_door_in_the_exact_240_tick_stage_sequence`, `hard_zombie_aborts_a_running_door_break_when_difficulty_drops_below_hard`, `mob_griefing_false_...` (phase 2: the same zombie's break must start within 30 ticks of re-enabling), `hard_zombie_door_break_continues_through_a_mid_break_mob_griefing_flip` (B-1), `hard_zombie_door_break_aborts_with_stop_stage_when_the_door_is_opened_mid_break` (B-2), `iron_door_...` (control phase: the swapped-in oak scene must start a fresh zombie's break) | A HARD zombie with `CanBreakDoors` breaks a closed wooden door in exactly 240 ticks: `BreakDoorGoal` (stages S+24k−1, removal S+239 with the 2001@lower/2001@upper/1021/drop cascade, stop −1 at S+242); griefing-off suppresses it and re-enabling resumes it; a mid-break griefing flip does NOT abort it; an opened door aborts it with −1; an iron door is never broken | No BlockDestruction/1019/1021/2001 ever — door intact after 1200/1320/30/1320/1320/120 ticks of post-trigger waiting: `replication/mobs.rs` zombie AI has no door interaction, and `/summon` ignores mob NBT (`commands/handlers.rs` SpawnMob without nbt) so CanBreakDoors never reaches the mob. (smol6: the trigger state itself IS reached now — reached-doorway evidence passes — the break simply never starts.) |
| ENT-edge_ai_goals2-02 | MISSING (masked behind -01) | latent for `hard_zombie_breaks_...`, `hard_zombie_aborts_...`, `mob_griefing_false_...`, `hard_zombie_door_break_continues_through_a_mid_break_mob_griefing_flip` (B-1), `hard_zombie_door_break_aborts_with_stop_stage_when_the_door_is_opened_mid_break` (B-2), `iron_door_...` (control) | A `canOpenDoors` mob's A* converts the closed wooden door cell to `WALKABLE_DOOR` (malus 0, `world/level/pathfinder/WalkNodeEvaluator.java:425` + `PathType.java:11`) and routes THROUGH it, ending `horizontalCollision`-pressed at the slab with a live path — the state `BreakDoorGoal.canUse` requires (`DoorInteractGoal.java:56-81`) | SmolMC's pathfinder has no door-conversion concept: `path_to` treats the closed door cell as impassable and returns a best-effort path to the nearest reachable cell (the zombie stops around the −0.9 band, not pressed at the slab −0.3; the accepted `navigation_routes_around_a_closed_door` test contract, `mobs.rs:1386`). Masked behind ENT-01: with no door breaking at all, the break rows fail at stage 0 regardless. (The open-door walk-through and the EASY/NORMAL reached-doorway evidence PASS on smol3 — the earlier "trigger unreachable" reading was this slice's own scene bug, see Authoring traps §1.) |
| ENT-edge_ai_goals2-03 | MISSING | `zombie_without_the_can_break_doors_nbt_never_reaches_or_breaks_a_closed_door_on_hard` | Acquisition requires eye-to-eye LOS: `TargetingConditions.checkLineOfSight` defaults true (`TargetingConditions.java:16`) and `forCombat()` keeps it (`:24,92-98`) — a closed door blocks the collider raycast, so no target, no attack goal, no aggressive flag | The aggressive flag (data 15 bit 4) IS sent while the player is behind a closed door: SmolMC's target SELECTION filters by squared distance only (`mobs.rs:890-899` — `d2 <= 256.0` + nearest-by-distance); `visible_line` is computed later (`mobs.rs:915`) and used only for movement/attack decisions |

## Not covered

- Spawn-time `canBreakDoors` rolls (`Zombie.java:458`, `:509-516` leader roll): bounded RNG with no deterministic observation; the slice uses the NBT path (finalize=false) instead.
- `RaiderOpenDoorGoal` (raids): raid setup is out of the slice's scope; `OpenDoorGoal` has no zombie consumer.
- `DoorInteractGoal.canUse` FALLBACK branch (`DoorInteractGoal.java:76-78`: node-scan exhausts → `doorPos = mob.blockPosition().above()` + `isWoodenDoor` recheck): neither asserted nor listed by the earlier revision; this slice's trigger always finds the door in the node scan first, so the fallback is never reached.
- `MoveThroughVillageGoal` (`Zombie.java:126`, priority 6, predicate `this::canBreakDoors` — opens village doors): not listed; the flat scene has no village and the goal's MOVE-flag mediation is out of the slice's scope.
- `BreakDoorGoal.java:61-63` `!isSwinging` swing-suppression branch: not deterministically assertable (a swing from any other source suppresses exactly this one swing).
- Villager `InteractWithDoor` brain behavior: separate mechanic.
- Game-event SOUND delivery (`gameEvent` async dispatcher) and `spawnDestroyParticles` visuals: not asserted.
- Husk/drowned `Zombie` variants (same goal wiring; variant conversion trackers out of scope).
- Post-break melee (owned by `combat`), door PLAYER interaction (owned by `blocks::doors_farming`).

## Residual flake classes (derived, bounded)

| Class | Bound | Rows affected |
| --- | --- | --- |
| West-drift interruption: goal-driven movement pulls the zombie past the 2.0 continue-radius (`canContinueToUse`, `BreakDoorGoal.java:47`) → `−1` before R, no removal. **Mechanism corrected after `goals2_stockD1.log`**: `noActionTime` is reset to 0 EVERY tick while the nearest player is within `noDespawnDistance` (= 32, `MobCategory.java:16`; `Mob.java:775-776`) — in this scene (player 2.8 blocks away) the stroll `checkNoActionTime >= 100` gate NEVER fires; after target-memory expiry (~S+56) the MOVE slot frees (ZombieAttackGoal holds MOVE+LOOK — `MeleeAttackGoal.java:31`) and a passing stroll roll (`RandomStrollGoal.canUse`, 1/`reducedTickDelay(120)` per tick) can fire ANYWHERE in S..S+242. D1 live evidence: drift starts S+218 (two westward walks — toward cell −2, then cell −3, with a 12-tick pause), interruption S+226; stages 0-9 exact until then. The earlier ~0.34%/run bound (gated-window model) is NOT supported by observation; sampling complete: 3/5 GREEN (C1, D3, D5), 2/5 drift (D1 interrupted at S+226, D4 at S+110) | observed 40% (2/5) | exact-sequence + B-1 rows |
| Zero-1019: P((19/20)^242) | ~4.07e-6 | exact-sequence row (≥1 assertion) |
| Acquisition miss in the 150-tick window: P((4/5)^75) | ~5.4e-8 | all rows |
| Close-the-door race: close latency >9.5 ticks would let the zombie enter the doorway before the slab exists (collision resolution then pushes it back west — expected to recover, margin thin) | unbounded-but-small | break rows |
| Stock block-state flush stamp: the phase-order derivation predicts R+1 (chunk broadcast precedes the entity phase — `ServerChunkCache.java:344-373`), but the M3 live dump shows the single SectionBlocks stamped at R itself | windowed [R,R+2] covers either, not a flake | exact-sequence + B-1 rows |

### West-drift sampling (exact-sequence stock witness, fresh logs)

| Run | Result | Note |
| --- | --- | --- |
| C1 (`goals2_stockC1.log`) | GREEN | no drift |
| D1 (`goals2_stockD1.log`) | RED — drift | interruption at S+226 (S=114); stages 0-9 exact until then; see flake table |
| D3 / D4 / D5 (`goals2_stockD{3,4,5}.log`) | D3 GREEN (108.76 s); D4 RED — drift (S=116; stages 0-4 exact at S+24k−1, −1 at S+110=t226; a SECOND break attempt started at t316 reached stage 4 before the removal budget expired); D5 GREEN (110.08 s) | sampling complete: **3/5 GREEN, 2/5 drift (D1, D4)** — D1 interrupted at S+226, D4 at S+110; interruption time varies with the first westward stroll roll, consistent with the ungated 1/60-per-tick roll model |
| B-1 row (mutant-control run `goals2_mutM4.log`) | RED — drift | first B-1 drift observation: S=117, stages 0-5 EXACT at S+24k−1 (117/140/164/188/212/236), −1 at S+136=t253, removal never reached — the run was intended as mutant control M4 and is recorded INCONCLUSIVE (drift killed the row before the mutated assert); re-run `goals2_mutM4b.log` |

## Run notes

- **Gate deviation (documented)**: the shared build/memory gate (buildgate
  admission ≤ 48128 MB; swap gate < 2000 MB) was persistently blocked during
  this slice's runs by concurrent agents (machine at 56-61/64 GB with >2 GB
  swap). Fallback used throughout, per the coordinator's instruction: direct
  runs with `CARGO_BUILD_JOBS=2 nice -n 10` + dedicated
  `CARGO_TARGET_DIR=$PWD/target/vl-check`, stock runs with
  `VL_REFERENCE_ROOT=<repo-root>`, `--test-threads=1`
  for the long exact-tick witness and `--test-threads=2` for the short
  witnesses.
- **Ambient noise**: the stock stream carries per-tick `commands.tick.step`
  SystemChats, unknown-id packets (`Other {id:131}`, `Other {id:123}` = the
  swing packet's raw form in some captures), and ambient floor-state changes
  just outside the scene (e.g. `BlockUpdate (±n,63,1) state 10` — floor
  decoration at y=63, outside the walls). Every behavioural assertion is
  id-filtered (destruction/swings by zombie id; drops/items by kind) or
  position-filtered (door cells only), so ambient events cannot satisfy or
  break an assertion.
- **Log naming**: `goals2_smol*.log` = SmolMC slice runs; `goals2_stockA*`
  = pre-fix stock runs (superseded); `goals2_stockB*/C*` = first-delivery
  stock runs; `goals2_stockD*` = re-audit stock runs (fresh, incl. B-1/B-2);
  `goals2_diag*.log` = throwaway diagnostics; `goals2_mut*.log` = mutation
  controls. Nothing overwritten within a delivery round.

## Authoring traps (found by the stock witnesses, kept as regression guards)

1. **`in_wall` damage — the spawn AABB must not overlap a wall.** The first
   scene draft sealed the pocket at x=−3 with the spawn at (−2.5, 64, 0.5):
   the zombie's 0.6-wide AABB (x∈[−2.8,−2.2]) sits entirely inside wall cell
   (−3,64,0). A stock zombie spawned inside a wall takes `minecraft:in_wall`
   damage 1 per 10 ticks (registry id 22 in the 26.3 reference sync —
   resolved via `c.st().registry_index`/`registries` list; evidence
   `goals2_diag3.log`: DamageEvents at t+10k, health 20→19→18…, `MoveEntity`
   delta [0,0,0], no acquisition), and escapes chaotically through open
   ground west of the wall. SmolMC masked the defect (no `in_wall` damage;
   distance-only targeting). Fix: west wall moved to x=−4 (60 walls), and the
   self-check now asserts no wall cell overlaps the spawn or player AABB.
2. **Stock `setblock` tolerates failure.** `Stock::setblock`
   (`harness/stock.rs:756-767`) accepts "Could not set the block" as a
   matching console line — a fixture that fails to place is silently
   accepted. Wall placement was verified directly in `goals2_diag2.log`
   (54/54 cells read back solid via the client chunk view); the AABB guard
   above is the standing regression check for scene validity.
3. **`wait_events` does not advance stock time.** It polls the console/event
   stream without stepping the server — an AI-state witness (like the
   aggressive flag) can never arrive while frozen. `wait_aggressive` uses
   `step_until` (per-tick advancing) instead; any new stock-side wait must
   step explicitly.
4. **Attack swings are wire-identical to break swings** (`SwingAnimation`
   WHACK/6 from both `Mob.swingForAttack` and the break animation): the
   open-door row must NOT assert zero swings (the post-crossing attack
   legitimately swings); the break-specific contract is the absence of
   destruction packets and level events.
5. **Cross-type door swap via `/setblock` settles as the OLD type.** Stock
   `BlockInput.place:77-84` runs the requested state through
   `Block.updateFromNeighbourShapes` before placement (SetBlockCommand
   flags `2|256` lack bit 16): placing `oak_door[open=true]` onto a closed
   iron half returns the mirror of the IRON neighbour, then
   `overwriteWithDefinedProperties:84` overlays the command's `open=true`
   → both halves settle as `iron_door[open=true]` (states 8522/8514,
   stable over 40 ticks — `goals2_diag4.log`). Fresh placement onto
   non-door neighbours is clean (cascade returns air → `place:80-82`
   fallback). Same-type swaps mirror correctly. Fix: `clear_door` (both
   halves to air, upper first) before the cross-type `set_door`; the iron
   row's phase-2 control now asserts the air precondition too.
