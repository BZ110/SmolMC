# Entities edge slice `edge_tax_monsters_breeze` — BREEZE (summon wire pairing health 30.0 + silent control + chain-ends-at-Mob-15 negative + pose-default negative + Shoot cycle inhale→fire@+16→stop@+21 with the wind-charge spawn cell/velocity bound + impact 1.0 wind_charge / exactly one DamageEvent / Cb::Explode radius 3.0 LARGE particle + LongJump charge+11 pose/sound sequence + fall land sound over 3.0 / no damage (FALL_DAMAGE_IMMUNE) + snowball deflection BREEZE_DEFLECT SoundEntity + exact REVERSE motion law + player-kill deterministic 7+3 XP split with the /kill negative)

Slice: **edge_tax_monsters_breeze** (entities E-family; entity-type-taxonomy
scout row "breeze: monster/breeze/Breeze.java, fully readable — the only
monster outside the SmolMC MobKind roster with a full brain surface").
Mode: EXPAND/TESTS-ONLY (no production, no shared-harness application, no
existing-test edits). Copy: isolated copy `ent-breeze` under the vl-work dir
(fresh rsync of main HEAD `04fd57c`; `unz` read-only; NOT refreshed over
unrecovered work). Staging: `staging/entities/` in the copy (manifest
`staging/entities/MANIFEST.txt`, sha256; `mutate.sh`; build lock
`scratchpad/entities/build.lock`). All tests are **Awaiting validation**.
The SmolMC reds are the uniform `commands.summon.failed` D1 setup mask —
breeze is absent from BOTH summon rosters (`replication/mobs.rs:53-64`
MobKind = 6 mobs cow/pig/sheep/zombie/skeleton/creeper; `commands/handlers.rs`
`summoned()` = tnt/lightning_bolt/snowball/egg/ender_pearl/arrow), verified
2026-12-16 — not weakened; stock carries the contract.

Files (all new; registered by inserting an alphabetical block in the copy's
`entities/mod.rs` between the `edge_tax_monsters_blaze_support` block and the
`edge_tax_monsters_melee_creaking` line — `blaze` < `breeze` < `melee`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_breeze_support.rs`
  (constants + wire-index derivation / SmolMC mask inventory / sound-routing
  inventory / RNG-surface inventory / exclusions; self-check)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_breeze_core.rs`
  (7 dual scenarios + the area-local `entity_sounds`/`sound_entity_for`/
  `pose_reports`/`meta_index_reports`/`synced_indices`/`damage_events_for`/
  `last_health`/`damage_by`/`set_difficulty_normal` helpers)

`mod.rs` lines inserted (exact):

```rust
mod edge_tax_monsters_breeze_core;
mod edge_tax_monsters_breeze_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 7 scenarios →
**14 registered tests** (+1 support self-check = 15 total registrations).

## Feasibility trace (re-verified from unz/, 2026-12-16)

**SmolMC summonability — NEGATIVE (verified, not assumed).**
`MobKind::from_name` (`replication/mobs.rs:53-64`): only cow/pig/sheep/
zombie/skeleton/creeper → `breeze` = `InvalidRequest`; `/summon
minecraft:breeze` → `commands/handlers.rs` `summoned()` None (`:854-877`) →
`Err(CommandError::new("commands.summon.failed"))`. Live-verified in this
slice: all 7 SmolMC-side tests panic at the summon precondition with
`commands.summon.failed` (gate-2 log, round-2).

**Stock reachability — POSITIVE.** `/summon minecraft:breeze <pos> <nbt>`
pairs with the op; NBT `Silent:1b` (`Entity.java:2358`), `NoAI:1b`
(`Mob.java`), `PersistenceRequired:1b` apply; `/difficulty normal`
(dedicated default EASY — blaze-slice live-verification), `/damage ... by
<op>`, `/kill`, `/summon minecraft:snowball` (snowball IS in the SmolMC
`summoned()` roster, stock-trivial) all stock-reachable.

**Sound routing (the binding constraint).** `Entity.playSound` →
`Cb::Sound` positional (`Entity.java:1604-1608`); `level.playSound(null,
sourceEntity, …)` → `Cb::SoundEntity` entity-anchored
(`ServerLevel.java:1131-1143`); `Level.playLocalSound` is EMPTY
server-side (`Level.java:400-402`; suite precedent
`edge_breed_transform.rs:94,837-841`, `edge_targets_stands.rs:22`) →
BREEZE_WHIRL / BREEZE_IDLE_GROUND / BREEZE_IDLE_AIR produce NO server packet
(exclusion X1).

**Cadence arithmetic.** `MemorySlot` ttl N set at T clears at T+N+1
(`ai/memory/MemorySlot.java:17-25` + `Brain.tick :455-460` forget-before-
behaviors): Shoot CHARGING ttl 15 → fire at start+16 (`Shoot.java:54`);
behavior timeout 20, strict `>` (`Behavior.java:47-53,81-83`) → stop at
start+21 (`Shoot.java:25-27,60`). LongJump INHALING ttl 10 → jump at
charge+11 (`LongJump.java:105,122,137`). Landing cooldown ttl 10 → 10-tick
re-charge floor (`LongJump.java` cooldown memory).

**Velocity laws.** Shoot power 0.7; NORMAL id 2 (`Difficulty.java:14`) →
uncertainty `5 − 2·4 = −3` → σ = 0.0172275·3 = 0.0517/component
(`RandomSource.triangle:62-64` + `Projectile.getMovementToShoot:170`) →
|v| ≈ 0.7·(1±0.0895) ≈ (0.637, 0.763) ⊂ asserted band (0.62, 0.78) with
±LP·√3 quantisation slack. Deflect REVERSE (`ProjectileDeflection.java:13-19`): motion·(−0.5)
exact — post ≈ −0.5·apply^k(prev), k ∈ {0..3} (sync-skip absorption), ±3e-4
(±1e-4 LpVec3 step).

**XP split.** `xpReward = 10` (`Breeze.java:73`) → `getExperienceValue`
deterministic 7+3 (`ExperienceOrb.java:357-359`) → EXACTLY two orbs;
`/kill` has no killer → `dropExperience` gate fails (`LivingEntity.java
:1663-1667`) → zero orbs.

## Coverage

| # | Scenario | Surface | Exact? | RNG handling |
|---|----------|---------|--------|--------------|
| B1 | `breeze_summon_wire_pairing_health_silent_pose_default` | wire 9 = 30.0, wire 4 = true, no index ≥ 16, pose-default negative | exact set {4,9} | none |
| B2 | `breeze_shoot_cycle_inhale_fire16_stop21_charge_cell_vel` | INHALE@t_s, charge AddEntity y=65.185 @t_s+16, \|v\| ∈ (0.62,0.78), SHOOT 1.5/1.0, pose 16→0@t_s+21 | cadence exact; vel BAND | x/z cell + bearing chase-dependent (round-3: diagonal fire) — never asserted |
| B3 | `breeze_wind_charge_impact_one_damage_event_explode_no_explosion_dmg` | 1 DamageEvent (wire id 48) at first impact, op health 19.0, op-anchored Explode radius 3.0/knockback Some/`gust_emitter_large` | exact counts+fields | a miss can precede the hit (·3 noise bound) — existence-anchored, window-absorbed |
| B4 | `breeze_long_jump_charge11_pose_sound_sequence_land` | CHARGE SoundEntity HOSTILE 1.0/1.0, pose 17@t_c → 6@t_c+11 → 0, JUMP/LAND sounds, 10-tick cooldown floor | jump delay exact | jump vector/landing distance never asserted (physics invariant only) |
| B5 | `breeze_fall_land_sound_over_3_no_damage_fall_damage_immune` | ground: no land + 30.0; fall 3.5: land + 30.0; fall 7.5: land + 30.0 (FALL_DAMAGE_IMMUNE) | sound gate + immunity tag exact | ±0.1 fall wobble absorbed by 0.5 margin around the 3.0 sound gate |
| B6 | `breeze_deflect_snowball_reverse_motion_and_deflect_sound` | DEFLECT SoundEntity{id=breeze,HOSTILE,1.0/1.0}, snowball survives, stream-position pair post ≈ −0.5·apply^k(prev), k∈{0..3}, ± 3e-4 | pair law exact per k | yRot RNG never asserted; hit tick absorbs the accumulated pre-deflect state |
| B7 | `breeze_player_kill_two_xp_orbs_7_3_death_sound_kill_no_orbs` | 2 orbs, death sound, removal; /kill → 0 orbs | exact counts | orb motion RNG (positions never asserted) |

## Traps found while tracing

1. **`playLocalSound` is empty server-side** (`Level.java:400-402`) — the
   task brief listed whirl/idle as candidates; they are client-synthesised
   (exclusion X1, with the suite precedent).
2. **`inhale` not `in_shoot`** — `SoundEvents.BREEZE_INHALE =
   "entity.breeze.inhale"` (`SoundEvents.java:225`).
3. **Firing height** — `getFiringYPosition` = y + 1.77/2 + 0.3 = +1.185
   (`Breeze.java:258-260`); the charge spawns INSIDE the owner box → the
   `leftOwner` pass-through (`Projectile.canHitEntity` owner branch) is the
   precondition for the op hit.
4. **Owner self-hit exclusion** — `isPassengerOfSameVehicle(root==self)` is
   true for the owner until `leftOwner`; B3's "breeze stays 30.0" row pins
   it.
5. **Explosion damage contrast** — `shouldDamageEntity` false
   (`SimpleExplosionDamageCalculator(true, false, …)`) → count == 1 IS the
   no-explosion-damage proof; a second event would be the defect.
6. **Fall-height boundary** — the sound gate is strict `> 3.0` (ONE-SIDED:
   a fall of exactly 3.0 is silent; not asserted); heights 3.5/7.5 keep a
   0.5 margin; NO damage at either height (FALL_DAMAGE_IMMUNE tag,
   `fall_damage_immune.json:20` — `Breeze.causeFallDamage:273-279` plays
   the sound BEFORE the immunity check).
7. **`damage_type_id` takes `(c, entry)`** (breed-support signature) — first
   compile caught it.
8. **Voice-pitch jitter** — death/hurt sounds take [0.8,1.2) pitch
   (shulker trap 8); B7 asserts existence only.
9. **Inside-box projectile spawns never hit (round-1 stock evidence)** — a
   snowball summoned INSIDE the breeze box (z 10.5, box edge 10.8) showed
   normal flight motion rows with NO deflection within 10 ticks; the
   `hitTargetOrDeflectSelf` raycast (`Projectile.java:277-286`) never
   registered the inside spawn. B6 therefore approaches from OUTSIDE
   (z 12.5, Motion (0,0,−0.3), boundary crossing ≈ tick 6).
10. **Chase-dependent fire cell** — the breeze closes on its target before
    firing (round-1 stock: fire from x≈32.8, z≈8.96, y exactly 65.185);
    B2 asserts the EXACT firing height only, never x/z.
11. **Bare numeric `/kill <id>` is not a valid selector** — round-1 stock
    gave `argument.entity.notfound.entity`; B7 uses the blaze-proven
    `kill @e[type=…,limit=1]` form.
12. **Sound broadcast range** — `Cb::SoundEntity` is delivered only inside
    the sound range (~16 blocks); round-3 stock: the B6 deflection motion
    pair was observed at 60 blocks but the sound was not. The B6 observer
    sits at OP_VOLLEY (14 blocks; B4 proves delivery there).
13. **Fall-damage chain + IMMUNITY tag** — `causeFallDamage` fires via
    `Entity.checkFallDamage :1673-1691` → `Block.fallOn :468-472` for ANY
    `fallDistance > 0`; the `power > 0` block at `LivingEntity.java:348-350`
    gates only landing PARTICLES. `minecraft:breeze` IS a member of
    `unz/data/minecraft/tags/entity_type/fall_damage_immune.json` → the
    override's BREEZE_LAND sound (`> 3.0`, BEFORE the immunity check) fires
    but `calculateFallDamage :1962-1965` returns 0 → NO fall damage at any
    height (round-6 stock: 7.5-fall sound + health 30.0). The round-3
    "3.5-fall silence" was the trap-12 sound-range artifact (op at 60
    blocks), not a gate. B5 pins both surfaces: the sound gate and the
    immunity-tag membership.
14. **Re-fire window** — the breeze re-fires ~50t after the first impact;
    B3 asserts the DamageEvent count at FIRST-impact observation (before the
    next cycle), not over a fixed window.
15. **Preceding-cycle pose rows** — an earlier LongJump cycle can leave
    pose rows BEFORE the Shoot anchor (round-5: INHALING at t32 before the
    INHALE anchor at t70); B2 asserts pose existence within the cycle
    window, never first-row equality.
16. **Health metadata lag** — the health metadata sync lags the sound
    packet by a few ticks (round-5: the 7.5-fall land sound arrived while
    health still read 30.0); B5 steps 5 ticks after the awaited sound
    before reading health.
17. **Missed-charge explosions** — with the corrected ·3 noise bound
    (|noise| < 0.0895, deviation up to ≈ 5.7°) a charge can MISS the op and
    explode on the ground; the round-8 stock showed a miss's Explode sharing
    the window with the hit's. B3's explosion row is op-anchored
    EXISTENCE (center < 2.0 of the op), never a stream count.
18. **Sync-row skips in the deflection law** — motion sync rows can skip
    ticks (round-6: k=1, round-7: k=2 gravity/drag applications ahead of
    the last synced row); B6 checks post ≈ −0.5·apply^k(prev) for
    k ∈ {0..3} — exact per k, k absorbs the sync lag.

## Defects

(none found in this slice — no production claim is made; all rows are
awaiting stock validation.)

## Oracle gaps (investigated, NOT asserted — with mechanism)

- **Q1 — wind-charge explosion BLOCK interaction**: `TRIGGER_BLOCK` →
  `interactsWithBlocks` true (`ServerExplosion.java:305-307`) but the
  default `Block.onExplosionHit` body is ABSENT from this unz (Block.java
  truncated at 642 lines) → the destroyed-block outcome is not derivable.
  B3 asserts the packet surface only; no block-state assertion anywhere in
  the slice.
- **Q2 — whirl/idle ambient dichotomy**: the target/onGround suppression
  logic (`Breeze.playAmbientSound :184-188`, `getAmbientSound :213-215`) is
  real source, but routes through the empty `playLocalSound` → no server
  observable (X1). The suppression branch is therefore untestable by rule,
  not missing by choice.

## Not yet covered (investigated or known, no test)

- Breeze attributes (30.0/3.0/24/0.63, `Breeze.java:65-67`):
  `attr_base_rows.rs:1592+` + `attributes_matrix.rs` — deduplicated.
- Breeze + breeze_wind_charge synched-metadata spec rows:
  `edge_sync2_rows.rs:243,255` — deduplicated.
- Player-punch deflection of a resting wind charge + the 5-tick grace:
  `combat/edge_targets_special.rs:485,154-200` — deduplicated (B6 adds only
  the breeze-MOB `deflection()` override path).
- Wind-charge motion rows: `edge_proj3_smolmc.rs:1343` — deduplicated.
- Rod runtime (gate pair + looting floor): `edge_loot2_scenarios.rs
  ::sc_breeze_gate` + `edge_loot2_rows.rs:244` — deduplicated (B7 asserts
  only orbs/death/kill-negative).
- `ShootWhenStuck` (needs passenger/water/levitation state),
  `Slide`/`SlideToTargetSink` walk targets (Gaussian RNG),
  `BreezeAttackEntitySensor` (brain-internal), `canAttack` iron-golem gate,
  `isInvulnerableTo` breeze immunity, pathfinding maluses — no deterministic
  command surface in this slice; no row.

## Negative / mutation validation evidence

- **Form**: EXPECTATION-CONSTANT FLIP (assertion-level kill). The B1 stock
  witness's fresh-health expectation `Some(BREEZE_MAX_HEALTH)` (30.0) was
  flipped to `Some(29.0)` in the throwaway copy `/tmp/vl-work/ent-breeze-mut`
  (root-anchored rsync of the pristine bytes).
- **Result**: KILLED on the round-5 bytes (rc=101, `left: Some(30.0),
  right: Some(29.0)` at core.rs:229, log
  `round-5-gate4-mutation.log`), the round-8 bytes (`round-8-gate4-mutation.log`),
  the round-10 bytes (`round-10-gate4-mutation.log`, rc=101) and the
  bounded-fix-round FINAL bytes (`round-11-gate4-mutation.log`, KILLED,
  `left: Some(30.0), right: Some(29.0)`).
- **Revert**: rsync-back verified; the round-11 throwaway core.rs sha256
  `22ba6806cc594e866ff044d1fec74d431e279d83adfec48d095891d66a8df6bd` matches
  the pristine pre-mutation hash (`scratchpad/entities/logs/
  pre-mutation-hash-r11.txt`).
- Automation: `staging/entities/mutate.sh`.

## Gate evidence

- Gate-2 (SmolMC self-check + uniform masks): `scratchpad/entities/logs/
  round-2-gate2-smolmc.log` — self-check ok; 7 sc_ FAILED uniformly at the
  summon precondition (`commands.summon.failed`,
  `edge_spawn_support.rs:356`); 7 stock ignored; rc=101. Round-3 re-run on
  the fixed bytes recorded in `round-3-gate2-smolmc.log` (same expected
  uniform-D1 shape).
- Gate-3 (stock witnesses, `--ignored --test-threads=1`,
  `VL_REFERENCE_ROOT` set): round 1 `round-2-gate3-stock.log` — B1 PASS,
  B2-B7 FAILED with six diagnoses (chase-dependent fire cell; difficulty
  reply leak into the summon mark; chase-position land sounds; fall-start
  drift; inside-box raycast miss; numeric `/kill` selector) — all fixed in
  bytes (traps 9-11). Round 3 `round-3-gate3-stock.log` — B1+B4 PASS,
  B2/B3/B5/B6/B7 FAILED with five diagnoses (fire bearing RNG; re-fire
  window; the power-0 fall gate; the 60-block sound-range miss; the
  `.single` kill key) — all fixed in bytes (traps 12-14). Round 4 `round-4-gate3-stock.log` — B1/B4/B7 PASS,
  B2/B3/B5/B6 FAILED (fire-tick sound attribution; the damage_type registry
  gap; the fallOn-chain re-trace; the one-tick deflection physics) — fixed
  in bytes. Round 5 `round-5-gate3-stock.log` — 5/7 PASS, B2/B5 FAILED
  (preceding-cycle pose rows; the health-sync lag) — traps 15-16, fixed.
  Round 6 `round-6-gate3-stock.log` — 6/7 PASS, B5 FAILED (the 7.5-fall
  damage expectation: breeze is FALL_DAMAGE_IMMUNE — trap 13 re-trace) —
  fixed. Targeted B5 re-probe: ok (39.66 s). Round 7 `round-7-gate3-stock.log` —
  6/7 (B5 ok; B6 FAILED — the k=2 sync-skip case, trap 18 — fixed).
  Round 8 `round-8-gate3-stock.log` — 6/7 (B6 ok; B3 FAILED — the
  missed-charge ground explosion, trap 17 — restructured to op-anchored
  existence). Round 9 `round-9-gate3-stock.log` — 6/7 (B3 ok; B6 FAILED —
  the same-tick pre/post pair, trap 18 extension — stream-position pairing
   fix). Round 10 `round-10-gate3-stock.log` — **7/7 PASS,
   rc=0** (209.63 s, `--ignored --test-threads=1`). Gate-2:
   `round-10-gate2-smolmc.log` — self-check ok, 7 uniform
   `commands.summon.failed`, rc=101. Round 11 (bounded-fix-round FINAL
   bytes — D-1 rename + stale-text sweep, D-2 velocity-band derivation,
   D-3 gamerule-claim removal, R-2 unused binding, record-only LIMITS):
   targeted B5 re-run `round-11-b5-targeted-stock.log` — ok (41.07 s,
   renamed witness); `round-11-gate3-stock.log` — **7/7 PASS, rc=0**
   (212.92 s); `round-11-gate2-smolmc.log` — self-check ok, 7 uniform
   `commands.summon.failed`, rc=101. rustfmt 1.99.1 clean; zero warnings
   from slice files (the one crate warning is the pre-existing
   `edge_raid_bottle.rs:362` unused binding — not this slice).

## Harness issues and requests

1. **`damage_type_id` registry gap** — the synced `minecraft:damage_type`
   registry carried by the harness does NOT include `wind_charge`:
   `damage_type_id(c, "wind_charge")` panics `synced minecraft:damage_type
   registry missing wind_charge` (`edge_breed_support.rs:347`, round-4). B3
   pins the live wire id 48 (observed in rounds 3-4 on every wind-charge
   DamageEvent) with the evidence cited inline. Request: add `wind_charge`
   (and audit the damage-type registry sync coverage) to the harness.
2. `damage_type_id(c, entry)` signature (trap 7) — first-compile catch, no
   action needed.