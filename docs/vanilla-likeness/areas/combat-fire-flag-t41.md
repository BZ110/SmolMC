# Combat fire-flag phase leak (t41_fire) — production fix record

Status: **fix authored + gated in isolated copy `t41_fire`** (base = main HEAD
`8cf3124` + foreign WIP in `replication/combat.rs` air-supply region, preserved
untouched). Parent integrates; nothing here is integrated.

## Defect record

| ID | Class | Test(s) | Vanilla expectation + source | Observed | Repro |
|---|---|---|---|---|---|
| CMB-FIREFLAG-01 | DISCREPANCY (timing/phase) | `vanilla_likeness::combat::enchantments_totem::fire_protection_iv_reduces_fire_damage_and_burn_time` (latent for every `ignite_player` consumer whose ignition lands after the tick's hazard pass: Fire Aspect attack/sweep) | The on-fire shared-flags DataValue (index 0, bit 0) reaches the victim's own connection **and** every tracker **one-to-two ticks after the ignition tick — never later**: `Entity.igniteForTicks` (`Entity.java:689`) only sets `remainingFireTicks`; the flag bit is set on the victim's NEXT `baseTick` (`Entity.java:603` `setSharedFlagOnFire` → `DATA_SHARED_FLAGS_ID` :3067-3076) and flushed via `ServerLevel.tick:387` → `ServerChunkCache.tick:335` → `ChunkMap.tick():1332/1366-1367` → `ServerEntity.sendDirtyEntityData:410-417` → `sendToTrackingPlayersAndSelf` (`ChunkMap:1560-1568`) (validator R1: `ServerLevel.java:443` is `entityManager` = `PersistentEntitySectionManager` storage, NOT the flush; that pass runs BEFORE the entity tick loop (`ServerLevel.tick:413-436`), so a flag set during tick S's entity phase flushes at S+1's pass); `MinecraftServer.tickChildren` (:1185) runs `level.tick` (:1221) BEFORE `tickConnection` (:1234), so an attack packet ignites after tick T's level phase: ignites landing before the victim's `baseTick` observe T+1, later ones T+2 — vanilla's range is {T+1, T+2}, and the fix's uniform T+1 sits at the fast end, inside every pinned observable (the target window `hit+2` ⊇ {T+1, T+2}). Pinned by the established exact-tick row `edge_mobcfg_weapons::fire_aspect_1_zombie_fire_ticks_exact` (set at T+1, clear at T+80 — green at s95 baseline and @63282f5). | The hazard pass's apply-then-mark transition (`replication/combat.rs`, working-tree ~4404-4416) needs **two** hazard passes to publish: pass N marks `fire_flag_pending`, pass N+1 applies + `broadcast_critical(id, pkts, true)`. Attack `Command::Action` (attack → `ignite_player`, `replication.rs:1428-1435`) runs independently of the `run_item_pass` hazard cadence (`item_next`, `replication.rs:1182/1212`); when the attack lands *after* the tick's pass, publish falls at T+2 — outside the row's `a_hits` = attack + `tick(2)` window → `own_flags` = `None` (`left: None right: Some(1)` at `enchantments_totem.rs:677`). Phase depends on setup length and machine load. | family run `enchantments_totem::` `--test-threads=2`: base 4/4 red (+ 2/3 standalone red on loaded box, load avg 13-17). |

## Root-cause archaeology (task step 1)

- `git diff 5bd52bf..cbcee4e` production surface is **beds-only**:
  `replication.rs` +22 (`sleep_join_pending` deferral + `sleep_due` pull-forward
  in `add_member`) and `replication/combat.rs` 1 line (`announce_advancement`
  visibility). Scout point 1 holds: provably neutral for this fixture (both
  joins at virtual T0, paused clock; no sleepers; no `bed_use`).
- The phase-leak content is **pre-amendment**: `pending_pop` deferral
  (`combat.rs:1803-1804`) + resolution (`7286-7289`) and the apply-then-mark
  `fire_flag_pending` block (`5bd52bf` offsets 4290-4299) are byte-identical in
  `5bd52bf` (pre-cbcee4e) — verified with `git show 5bd52bf:...`. There is no
  cbcee4e hunk to revert; design (a) is vacuous.

## Fix (design c — same-pass publish for just-processed-attack marks)

Owned files: `crates/sessions/src/replication/combat.rs` +
`crates/sessions/src/replication.rs` (`.pre` snapshots = base incl. foreign
WIP; `lib.rs` untouched).

- `Member` (+2 fields, `replication.rs`): `fire_ignite_between_passes: bool`
  (consumed by `sim_tick_hazards`) and `hazard_pass_tick: Option<i64>` (world
  tick of the member's latest hazard pass; same per-pass pattern as
  `lava_prev_pass`).
- `ignite_player` (now `&mut self`; all 5 call sites are `&mut self` contexts):
  on the `fire_ticks == 0 → ticks` transition only, if
  `hazard_pass_tick == Some(current_game_time(Instant::now()))` — i.e. the
  member's latest hazard pass already ran in the SAME world tick as the
  ignition (`current_game_time` = `game_time + floor(elapsed·20)`,
  `combat.rs:3845-3852`) — set `fire_ignite_between_passes`. An in-pass ignition
  (mob weapon hit / projectile inside `sim_tick_mobs`, attack before the
  tick's pass: latest completed pass belongs to the PREVIOUS tick) is NOT
  marked.
- `sim_tick_hazards`: per member, record `hazard_pass_tick` and consume the
  mark (same `get_mut` pattern as `lava_prev_pass`).
- Flag-transition block: when the pass marks `burning != on_fire_flag` AND the
  consumed mark says the transition came from a just-processed out-of-pass
  ignite, publish in the SAME pass (`on_fire_flag = burning` +
  `entity_shared_flags` into `bcast_pkts`, `fire_flag_pending = None`) instead
  of deferring to the next pass.

### Phase-independence argument

Ignition at tick T; `P_T` = tick T's hazard pass.

| sub-phase | latest pass at ignite | mark | publish | vanilla |
|---|---|---|---|---|
| attack before `P_T` (in-pass) | tick T−1 | pass T (existing mark step) | T+1 | T+1 ✓ |
| attack after `P_T` (out-of-pass; the leak) | tick T (== ignite tick) → member mark | pass T+1 | **T+1 (same-pass publish)** | T+1 ✓ |
| mob/projectile ignite inside a pass | previous tick (pass in flight, hazard sub-pass later) | current pass mark step | next pass = T+1 | T+1 ✓ |

Delivery is T+1 in every sub-phase: the target row's `hit+2` window contains
it, and the zombie row's exact T+1/T+80 pins are untouched (in-pass path
unchanged; clear path — `fire_ticks` reaching 0 inside a pass — keeps the
existing mark/apply split → T+80).

### Rejected design (b) — immediate self-send (evidence)

First implementation published `entity_shared_flags` immediately inside
`ignite_player` (s92 `PlayerCommand` 1/2 precedent, `lib.rs:4985-4998`).
Family ×10 loaded green, but the 14-family gate went red:
`edge_mobcfg_weapons::fire_aspect_1_zombie_fire_ticks_exact`
`(Some(0), Some(80))` vs `(Some(1), Some(80))` — the set bit arrived at T+0,
breaking the pinned T+1 ChunkMap-pass cadence (parent-confirmed real
regression; row green on clean bytes @63282f5). The s92 precedent covers
pose/sprint flags via `presence::pose_with_flags`, NOT the fire shared-flags
DataValue. Removed; design (c) conforms to the pinned contract.

## Evidence

Logs in `/tmp/vl-work/t41_fire_logs/`:

- Base repro: `base_family_run1..4.log` (threads=2, 4/4 red, 13P/1F each),
  `base_standalone_run1..3.log` (threads=1: green/red/red — loaded box).
- Design (b) interim (superseded): `fix_family_run1..11.log` (14/14 ×11),
  `fix_standalone_run1..10.log` (10/10), `gate_d_14family.log` (zombie NEW
  RED — the rejection evidence).
- Design (c) final: `fixc_family_run1.log` (verification) +
  `fixc_family_run2..11.log` (loaded battery) = **11/11 runs 14/14 green**;
  `fixc_standalone_run1..10.log`
  **10/10 green**; `gate_c_*.log` (knockback_fire 22P/0F/7ign,
  defense_support 0 tests — support module, defense_totem 7P/0F/2ign);
  `gate_d_14family_c.log` + `gate_d_fails_c.txt` — corrected family list
  (`edge_mobs_zombie::`; the earlier `edge_mobcfg_zombie::` typo silently
  dropped that family: 413 vs 448 selected): **448 sel / 257P / 0F /
  191 ignored**, `fire_aspect_1_zombie_fire_ticks_exact ... ok`, diff vs
  `/tmp/s95_gate_fails.txt` = the 2 s95 rows fixed, **no new reds**;
  `gate_e_mobcfg_weapons.log` **17P/0F/16ign**;
  `gate_f_full_combat.log` **FULL combat: 2670 passed / 0 failed / 960
  ignored** (exit 0).

### Mutation table (throwaway `t41_mut`, fix reverted to `.pre` bytes; MD5-verified identical to base tree)

| Side | Bytes | Target row | Sibling control (`fire_aspect_ii`) | Result |
|---|---|---|---|---|
| baseline (fixed) | `t41_fire` | green ×11 loaded (14/14 family each) + ×10 standalone | green | PASS |
| mutant (reverted) | `t41_mut` (`mut_family_run1..3.log`, threads=2) | **FAILED ×3/3** — `left: None right: Some(1)` at `enchantments_totem.rs:677`, 13P/1F each | green (phase-good under the 2-pass model) | **KILLED** |

The mutant failure is the mutant-specific behavioral assertion (not compile/
timeout/setup); the sibling row is green on both sides, so it is a control,
not a kill witness.

## LIMITs

- Only out-of-pass `ignite_player` transitions publish in the marking pass;
  in-pass transitions (mob weapon, projectiles, lava/in-fire direct
  `fire_ticks` mutations, water/rain clears) keep the existing mark/apply
  split — no test pins tighter timing there.
- Re-ignition between an extinguish mark and its publish can compress the
  clear+set into one pass (client end-state identical; intermediate clear
  arrives one pass late relative to vanilla).
- Observers receive the flag together with self (`broadcast_critical(...,
  true)` = `sendToTrackingPlayersAndSelf` recipient set); byte content
  unchanged.
- No stock 26.3 mirror exists for the target row (task statement); contract
  is source-derived + the pinned exact-tick SmolMC row.
- Mutation covers the revert (target red under load); the zombie exact row is
  the companion control (green both ways under (c)).
