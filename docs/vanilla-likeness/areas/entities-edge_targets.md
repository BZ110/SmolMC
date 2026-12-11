# Entities edge slice: targeting RANGE/DISTANCE boundary matrix (`edge_targets`)

Module: `crates/sessions/src/vanilla_likeness/entities/edge_targets_*.rs`
(`edge_targets_support.rs`, `edge_targets_zombie.rs`, `edge_targets_creeper.rs`,
`edge_targets_skeleton.rs`, `edge_targets_wolf.rs`)
Run (SmolMC): `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_targets -- --test-threads=4`
Stock witnesses: `VL_REFERENCE_ROOT=$REPO_ROOT CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh vanilla_likeness::entities::edge_targets -- --ignored --test-threads=2`
Status of every behavioural test: **gate-1 validated — ACCEPT (2026-12-10)**;
the fresh non-author validator's re-audit re-derived every correction from
`unz/` independently. Gates 2/3/4 coordinator-verified: gate-2 SmolMC 6/3/8 on
main (`edge_targets_integ_rework.log`), gate-3 stock 8/8
(`edge_targets_stock_fix2.log`), gate-4 mutation killed-by T2 + T5/T4 companion
confirmed (`edge_targets_mut1.log`, post-rework).

This slice owns the QUANTITATIVE range/distance dimension of mob targeting on
the spawnable set (scout row C6): acquisition bounds, pursuit/target-loss
bounds, the melee attack-box bounds, the sight (mustSee) acquisition gate and
the owner/hurt-by retaliation range. It explicitly does NOT re-assert what the
`edge_ai` slice already covers (see "Not duplicated" below): nearest-target
SELECTION between candidates, the invisible-player retaliation TRIGGER
(ENT-edge_ai-01), head-yaw tracking, the creeper swell LOS gate, panic/flee
and TemptGoal attraction (ENT-edge_ai-02), ambient sounds (ENT-edge_ai-03).
Melee damage/cadence are owned by `combat` (`edge_mobs_zombie`,
`edge_mobs_skeleton`, `edge_mobs_explosions`) — only RANGE is asserted here.

## Derived boundary values (unz/ only; `edge_targets_support.rs` self-check)

| Mob | Acquisition / target-loss bound | Source | Notes |
| --- | --- | --- | --- |
| zombie | **35.0** (exact for an `"{}"` summon) | `world/entity/monster/zombie/Zombie.java:136` (`createAttributes` adds `FOLLOW_RANGE 35.0`) | retention: `TargetGoal.canContinueToUse` `distanceToSqr <= followDistance^2` (raw attribute, `ai/goal/target/TargetGoal.java:40-76`) + mustSee LOS memory `reducedTickDelay(60)=30` |
| creeper | **16.0** | `world/entity/monster/Creeper.java:79-81` (adds only `MOVEMENT_SPEED 0.25` to `Monster.createMonsterAttributes()` = `Mob.createMobAttributes().add(ATTACK_DAMAGE)`, `monster/Monster.java:116-118`); base 16.0 = `world/entity/Mob.java:174-175` | swell start band `distanceToSqr < 9.0` (`ai/goal/SwellGoal.java:20-24`); abort `> 49.0` (lines 42-55, covered SmolMC-only by `ai_deep`) |
| skeleton | **16.0** | `monster/skeleton/AbstractSkeleton.java:96-97` (adds only `MOVEMENT_SPEED 0.25`) | bow goal attackRadius 15 strafe band (`AbstractSkeleton.java:58`, `ai/goal/RangedBowAttackGoal.java`) — 1 block inside the acquisition bound, NOT wire-probed (see Not covered) |
| cow/pig/sheep | n/a — no hostile target goals | their goal lists (`animal/cow/AbstractCow.java`, `animal/pig/Pig.java`, `animal/sheep/Sheep.java`) contain no `NearestAttackableTargetGoal`/`HurtByTargetGoal`; the only range-gated AI is `TemptGoal` (TEMPT_RANGE 10) and `PanicGoal` — both covered by `edge_ai` (ENT-edge_ai-02, panic rows) | |
| wolf (stock-first) | owner retaliation: **unbounded range, LOS required** | `ai/goal/target/OwnerHurtByTargetGoal.java:23-45` uses `TargetingConditions.DEFAULT` = `forCombat()` (`ai/targeting/TargetingConditions.java:12`): range stays -1 (check skipped, lines 79-87), `checkLineOfSight` stays true (lines 89-95); owner damage-source freshness 100 ticks (`LivingEntity.java:1553-1555`) | not spawnable on SmolMC (`replication/mobs.rs:43-64` — `MobKind` has no wolf): setup-masked |

Shared mechanics:

- **Acquisition roll**: `NearestAttackableTargetGoal.canUse` rolls
  `random.nextInt(reducedTickDelay(10)=5) != 0 -> skip`
  (`ai/goal/target/NearestAttackableTargetGoal.java:43-51`) and
  `GoalSelector.tick` (`ai/goal/GoalSelector.java:114`) evaluates `canUse`
  for every not-running goal EVERY tick — acquisition probability 1/5 per
  tick (~5 ticks expected): a bounded geometric wait, the only RNG in the
  positive paths.
- **Range metric**: `TargetingConditions.test`
  (`ai/targeting/TargetingConditions.java:79-87`):
  `visibilityDistance = max(range * getVisibilityPercent (=1.0 for a visible
  survival player), 2.0)`; fails when
  `targeter.distanceToSqr(target.getX/Y/Z) > visibilityDistance^2`.
  Selection point: `getNearestPlayer(conditions, mob, mob.getX(), mob.getEyeY(),
  mob.getZ())` (`NearestAttackableTargetGoal.findTarget`,
  `server/level/ServerEntityGetter.java:79-98`).
- **Summon exactness**: `/summon <kind> <pos> <nbt>` passes `finalize=false`
  (`server/commands/SummonCommand.java:46`) → `finalizeSpawn` never runs →
  no `RANDOM_SPAWN_BONUS` (`Mob.java:1184-1193`, `triangle(0, 0.11485)`
  `ADD_MULTIPLIED_BASE`): bounds are EXACTLY the base values. Without an NBT
  argument the bound is `base * (1 + m)` with `m = triangle(0, 0.11485)` —
  symmetric about zero and OPEN (`RandomSource.java:62-64`), so `m ∈
  (-0.11485, +0.11485)` and the zombie bound is the OPEN interval
  **(30.98025, 39.01975)** — NOT `[35, 39.01975)`.
- **Melee reach**: `Mob.isWithinMeleeAttackRange`
  (`world/entity/Mob.java:1459-1475`): no `ATTACK_RANGE` component →
  `maxRange = DEFAULT_ATTACK_REACH = sqrt(2.0399999618530273) -
  0.6000000238418579 ≈ 0.8282856485` (`Mob.java:117`); the attack box is the
  mob AABB inflated by `(R, 0, R)` — **no vertical expansion**
  (`Mob.java:1477-1491`) — and `AABB.intersects` needs an overlap on EVERY
  axis. Zombie-vs-player axis threshold: `0.3 + R + 0.3 ≈ 1.4282856485`
  (zombie `sized(0.6, 1.95)` `EntityTypes.java:349`; player 0.6x1.8
  `world/entity/Avatar.java:22`).
- **Pre-acquisition stroll** (bounds the far-window negatives):
  `RandomStrollGoal` interval 120 → 1/60 per tick, target
  `DefaultRandomPos.getPos(mob, 10, 7)` (≤ 10 blocks per burst,
  `ai/goal/RandomStrollGoal.java`); creeper stroll modifier 0.8
  (`Creeper.java:72`), zombie/skeleton 1.0.

## Coverage

| Boundary | Row geometry | Tests (SmolMC name; stock witness `stock::<name>`) | Status |
| --- | --- | --- | --- |
| Zombie acquisition, 16-35 band | zombie coordinate 24.5 = gap 24.0 (inside vanilla 35, outside SmolMC 16), window 300 | `zombie_acquires_player_in_the_sixteen_to_thirty_five_band_and_melee_attackes` | red on SmolMC — defect report ENT-edge_targets-01 |
| Zombie acquisition, beyond bound | control 8.5 (hits ≤ 150) + far 48.0 (player steps -30.5, far zombie +17.5; > 39.01975 ceiling), far window 60, phase-3 re-approach persistence guard | `zombie_does_not_acquire_player_beyond_its_follow_range` | green on SmolMC |
| Zombie pursuit/target-loss | first hit at gap 8.0 (coordinate 8.5) → player steps to coordinate 20.5 (gap 20.0) → second hit ≤ 220 (inside 35) → run west to zombie_x-38 → no third hit ≤ 80 | `zombie_keeps_its_target_within_thirty_five_and_drops_it_beyond` | red on SmolMC — defect report ENT-edge_targets-02 |
| Sight (mustSee) acquisition gate | player sealed in the 3-high glass pen at gap 8.0 from the zombie (coordinate 8.5): no damage ≤ 100; unseal → damage ≤ 200 | `zombie_does_not_acquire_a_player_it_cannot_see_until_los_returns` | green on SmolMC |
| Melee attack-box vertical bound | player on a 2-block pedestal (feet +2.0) vs zombie at the base (attack box top +1.95, 0.05 gap); same-plane control pair 2.0 apart AND a mirror one-block control pair (zombie C ON a 1-block pedestal, player 3 at its base — C's attack box y [feet, feet+1.95] overlaps player 3's y [feet-1, feet+0.8] by 0.8; mirror because the player-on-top form needs a floating-player window between step and block placement; player 3 steps FIRST while the eastward lane is clear — see T5 LIMITS) | `zombie_cannot_melee_a_player_two_blocks_above_its_attack_box` | green on SmolMC |
| Creeper acquisition | phase 1: creeper coordinate 27.5 (gap 27.0), no radius-3 `Explode` ≤ 120; phase 2: player steps to observed creeper_x-8 → `Explode` ≤ 250 + removal | `creeper_acquires_only_within_its_sixteen_block_follow_range` | green on SmolMC |
| Skeleton acquisition | phase 1: bow skeleton coordinate 27.5 (gap 27.0), no arrow AddEntity ≤ 40; phase 2: player steps to observed skeleton_x-8 → arrow AddEntity ≤ 200 | `skeleton_acquires_only_within_its_sixteen_block_follow_range` | green on SmolMC |
| Owner retaliation LOS gate | wall between wolf (-2.5) and striker (3.5), owner at 0.5: punch registers, no bite ≤ 60 (blocked); wall removed (damage source ~60-68 old ≤ 100) → bite ≤ 150 | `wolf_owner_retaliation_requires_line_of_sight_to_the_attacker` | red (setup mask) on SmolMC — ENT-edge_targets-03 |
| Support arithmetic | reach constant, band margins, UUID NBT | `edge_targets_support::edge_targets_support_self_check` (plain test) | green on SmolMC |

The 16-35 acquisition-band finding (scout §6 open question): the band test
expects the vanilla behaviour (a zombie 24.0 blocks away — coordinate 24.5 — acquires and attacks,
FOLLOW_RANGE 35 exact for an `"{}"` summon). SmolMC's flat acquisition bound
`d2 <= 256.0` (`replication/mobs.rs:898`, the `Mob.createMobAttributes`
default) under-acquires every valid vanilla target in (16, 35] — the test is
the defect report for that band. The pursuit test extends the same finding to
target RETENTION: SmolMC evaluates acquisition per sim tick with no retention
state, so its zombie drops the target at 16 instead of 35.

## Defects

Repro: `CARGO_TARGET_DIR=$PWD/target scripts/vanilla_likeness/test.sh <test path>`.
The class is the first failure class; later assertions of a test are reached
only once that is fixed.

| ID | Class | Tests | Vanilla expectation (source) | Observed on SmolMC |
| --- | --- | --- | --- | --- |
| ENT-edge_targets-01 | DISCREPANCY | `edge_targets_zombie::zombie_acquires_player_in_the_sixteen_to_thirty_five_band_and_melee_attackes` | A zombie 24.0 blocks away (coordinate 24.5) acquires and melee-attacks: FOLLOW_RANGE 35.0 for an `"{}"` summon (`world/entity/monster/zombie/Zombie.java:136`; `SummonCommand.java:46` finalize=false — no spawn bonus), acquisition roll 1/5 per tick (`ai/goal/target/NearestAttackableTargetGoal.java:43-51` + `ai/goal/GoalSelector.java:114`), range test `distanceToSqr <= 35^2` (`ai/targeting/TargetingConditions.java:79-87`); 24.0^2 = 576.0 <= 1225 | No acquisition within 300 ticks: the flat acquisition bound `d2 <= 256.0` (16 blocks, `replication/mobs.rs:898` — the `Mob.createMobAttributes` default) rejects 576.0 > 256. The per-mob FOLLOW_RANGE override (zombie 35) is not modeled. The machinery is live (the attack-box test's control at 2.0 hits), only the bound is wrong |
| ENT-edge_targets-02 | DISCREPANCY | `edge_targets_zombie::zombie_keeps_its_target_within_thirty_five_and_drops_it_beyond` | A held target is kept while `distanceToSqr <= followDistance^2` = 35^2 and (mustSee) LOS memory lasts 30 ticks (`ai/goal/target/TargetGoal.java:40-76` `canContinueToUse`; `stop` clears the target, :89-93): a player at gap 20.0 (coordinate 20.5; 400.0 <= 1225) keeps the target and takes a second hit within 220 ticks | No second hit within 220 ticks at gap 20.0: SmolMC re-evaluates acquisition per sim tick with no retention state (the same flat `d2 <= 256.0`, `replication/mobs.rs:898`), so the zombie drops the target at 16 and never re-engages |
| ENT-edge_targets-03 | MISSING | `edge_targets_wolf::wolf_owner_retaliation_requires_line_of_sight_to_the_attacker` (setup mask) | Owner retaliation with the LOS gate: `OwnerHurtByTargetGoal.canUse` (`world/entity/ai/goal/target/OwnerHurtByTargetGoal.java:23-45`) — owner damage source fresh (<= 100 ticks, `LivingEntity.java:1553-1555`), `TargetingConditions.DEFAULT` range -1 (unbounded) but `checkLineOfSight` required (`ai/targeting/TargetingConditions.java:89-95`) | Setup mask: `/summon minecraft:wolf` replies `commands.summon.failed` — `MobKind` (`replication/mobs.rs:43-64`) has no wolf (same root cause as CMB-edge_mobs-07 (extended) in the combat slice); the LOS gate is untestable on SmolMC until wolf spawning exists. The stock witness validates the full scenario |

## Traps found while tracing

1. **`/summon` with an NBT argument skips `finalizeSpawn`.**
   `SummonCommand.register` passes `finalize=false` for the pos+nbt overload
   (`SummonCommand.java:46`) — so an `"{}"`-summoned zombie's FOLLOW_RANGE
   is EXACTLY 35 (no RANDOM_SPAWN_BONUS), while a pos-only summon gets
   `35 * (1 + triangle(0, 0.11485))` ∈ (30.98025, 39.01975) OPEN
   (`RandomSource.java:62-64` — symmetric about zero)
   (`Mob.finalizeSpawn:1184-1193`). Every row in this slice summons with an
   NBT argument and the far rows keep a margin over BOTH the base and the
   bonus ceiling.
2. **The SmolMC flat test world is a FINITE 64x64 box: x,z ∈ [-32, 31],
   y 60-63** (`crates/world/src/generator.rs:182-186`, `BuiltinPreset::Flat`).
   Beyond it there is no terrain: a player moved there floats and is kicked
   with `multiplayer.disconnect.flying` after ~80 ticks (the first run of this
   slice stepped the phase-2 player to x=35.5 and the creeper test died on
   exactly that kick), a mob summoned beyond the edge does not pair (no
   AddEntity — the far-zombie row at 40.5 timed out in `summon()`), and a mob
   that wanders off the edge falls into the void and despawns. Every placement
   in this slice stays inside the box with drift margin; the zombie far row
   summons at coordinate +17.5 (13.5 blocks of east drift margin to the last
   block column x=31; world edge x=32) and steps the player to
   -30.5 (gap 48 > 39.01975); the phase-2 approaches step to the observed mob
   position - 8 (west side). Stock worlds are infinite, so the same geometry
   is backend-independent.
3. **`move_player` advances one world tick per step** (both backends:
   `backend.rs` `move_player` → `s.tick(1)`/`s.step(1)`). The phase designs
   therefore cannot assume a tick-free placement; the creeper/skeleton phase-2
   fuse argument (the player is inside the 3-block band for ≤ 1-2 ticks per
   step) covers it, and a mid-step acquisition only produces an extra
   pre-mark arrow/accelerated detonation.
4. **Pre-acquisition stroll bounds every far-window negative.**
   `RandomStrollGoal` can carry a mob a full 10 blocks per burst
   (`DefaultRandomPos.getPos(mob, 10, 7)`), 1/60 per tick. The far rows keep
   margins (zombie far: 48, 8.98 over the 39.01975 bonus ceiling;
   creeper/skeleton gap 27.0 (coordinates 27.5): 11.0 over the bound) and the
   windows are set BELOW
   the worst-case innocent signal: creeper ≥ ~161 ticks to detonate (close
   27→3 ≈ 96 at 0.25 + 30 fuse) vs window 120 — a hard bound; skeleton's
   earliest innocent arrow is ~62-90 (burst duration not precisely bounded
   from unz) vs window 40 — safe for every realistic seed, residual is the
   disclosed bounded-RNG flake class; zombie far: a drifted-into-range
   acquisition plus pathing needs ≥ ~200 ticks vs the 60-tick negative
   window ending ~123 ticks after the summon. The windows cannot false-fail
   on a realistic seed; the residual flake class is disclosed, never a
   masked defect.
5. **The phase-2 step target is the OBSERVED mob position - 8** (west side,
   in-world — trap 2), not a fixed coordinate, so phase 2's
   inside-the-bound gap is 8 ± sync staleness regardless of phase-1 drift
   (same trick as the pursuit test's run-away).
6. **Arrow HIT is not a per-seed invariant**: EASY
   `rangedAttackUncertainty = 14 - 1*4 = 10` (`RangedAttackMob.java:10-12`)
   spreads the arrow wildly; the observable commitment signal is the arrow's
   AddEntity (arrows track from `clientTrackingRange(4)` x 16 = 64 blocks,
   `ChunkMap.java:1281`).
7. **`Client::entity()` locks the client state** — never call it inside a wait
   predicate (edge_ai trap 6); the control-player id is hoisted in the
   attack-box test.
8. **SmolMC mob AI runs on a real-time `Instant` with tick-unit durations**
   (`replication/mobs.rs` `sim_tick_mobs`: 1000 ms attack cooldown = 20
   virtual ticks, 1 s bow draw = 20 ticks, `swell_ticks >= 30`): the bounded
   tick windows of this slice map 1:1 onto virtual ticks on both backends.
9. **The SmolMC harness backend tracks mobs only within a 32-block Chebyshev
   chunk window intersected with a 32-block horizontal distance cap** (the
   intersection is neither a pure chunk square nor a pure circle).
   The library (embedded + test-harness) default is `LIBRARY_VIEW_DISTANCE = 2`
   (`crates/sessions/src/properties.rs:754` — "the library keeps SmolMC's
   accepted M1-M4B arena radius"; only the server binary reads
   `server.properties`, default 10). The client's viewDistance 8 request is
   clamped to the server value (vanilla `ChunkMap.getPlayerViewDistance`
   `[2, serverViewDistance]`, applied at `lib.rs` `play()` →
   `player.set_view_distance`). SmolMC's mob-tracking gate is
   `Replica::tracks_entity` (`crates/sessions/src/replication.rs:81-93`):
   the per-axis CHUNK test `view.tracks(chunk)` (`crates/world/src/lib.rs:222-229`:
   |dx| and |dz| chunk distances each <= viewDistance chunks — a Chebyshev
   5x5-chunk square at view distance 2) INTERSECTED with a horizontal
   distance cap `min(MOB_TRACKING_CHUNKS*16, viewDistance*16)`.
   `MOB_TRACKING_CHUNKS = 10` (`replication.rs:71`, uniform for all mobs —
   the constant's doc comment notes vanilla monsters are 8), so 160 IS a
   real SmolMC term — but at view distance 2 the `viewDistance*16 = 32`
   term dominates (min(160, 32) = 32). Vanilla's per-type comparison:
   `clientTrackingRange(8)*16 = 128` for these mobs (`EntityTypes.java:349`
   zombie, `:199` creeper, `:309` skeleton; `ChunkMap.java:1609`
   `visibleRange = min(getEffectiveRange, playerViewDistance*16)`);
   vanilla's 160 is WOLF (`EntityTypes.java:347`, unspawnable). Conclusion
   unchanged: `viewDistance*16 = 32` dominates.
   Measured directly (throwaway probe): mobs at 12-30 blocks
   pair and stay paired; at 43-61 they get `RemoveEntities` one tick after the
   player steps out to 38+; re-approaching to ≤ 32 re-pairs them (a fresh
   AddEntity). Two consequences keep far-window negatives honest: (a) an
   untracked mob keeps ticking its AI — `sim_tick_mobs` iterates every mob with
   no simulation-distance filter — and (b) its attacks still deliver the
   victim's DamageEvent (`apply_damage` targets the player, not gated on the
   mob's viewer set), so an over-acquiring far mob is still observable. The
   zombie far row therefore asserts persistence through a phase-3 re-approach
   instead of continuous tracking (stock: server view-distance 10, client
   request 8 → visibleRange = min(128, 128) = 128, `ChunkMap.java:1609` —
   tracks the same mob throughout; one identical assertion for both
   backends).
   Note the sibling `attributes_matrix.rs`
   `client_tracking_range_boundary_pairs_inside_and_untracks_outside` test is
   red on SmolMC for an unrelated reason (`bat` is not a spawnable `MobKind` —
   MISSING FUNCTIONALITY at `Service::spawn_mob`); its 84-block cow expectation
   assumes a view-distance-8 server, which the arena config does not provide.

## Open questions

- **The strict 15-block strafe band** of `RangedBowAttackGoal` (attackRadius
  15, `AbstractSkeleton.java:58`) sits 1 block inside the 16 acquisition
  bound: a skeleton acquired at 15-16 strafes immediately, one acquired below
  15 closes at most 1 block first — no wire-stable separation exists, so no
  row probes it (see Not covered).
- **HurtByTargetGoal retention memory**: `start` sets `unseenMemoryTicks =
  300` → 150 ticks without LOS (`HurtByTargetGoal.java:72`), versus 30 for
  the natural goal — but for the spawnable six the punch distance (≤ 6.0) is
  already inside every natural acquisition bound, so the natural goal holds
  the target first and the 150-vs-30 memory is not wire-separable within a
  bounded window (goal-ownership semantics over the wire). Not authored.
- Whether SmolMC's flat 16 was ever intended to model the per-species
  FOLLOW_RANGE at all (`mobs.rs:898` uses the `Mob.createMobAttributes`
  default) — a production decision, out of scope for EXPAND.

## Not covered (with reasons)

- **Cow/pig/sheep range rows**: passive mobs have no hostile target goals;
  their only range-gated AI (`TemptGoal` TEMPT_RANGE 10, `PanicGoal`) is
  covered by `edge_ai` (ENT-edge_ai-02 and the panic rows) — not re-asserted.
- **Creative/spectator acquisition gate** (`canBeSeenAsEnemy` =
  `!isInvulnerable && !isSpectator && isAlive`, `LivingEntity.java:990-999`):
  a creative player is invulnerable, so even a wrongly-acquired target cannot
  produce a DamageEvent — the negative is not wire-separable from "damage
  blocked". The creative switch-over branch is already covered by
  `combat::edge_mobcfg_targets` (`zombie_stops_attacking_after_target_turns_creative`,
  stock witness) and `ai_deep::skeleton_stops_shooting_when_target_switches_to_creative`.
- **Skeleton strafe band (15)**: see Open questions (1-block-wide separation
  from the acquisition bound).
- **Zombie LOS-memory window** (`TargetGoal` 30 ticks / HurtBy 150): already
  listed as not-covered by `edge_ai` (no per-seed wire separation from the
  randomInterval=5 acquisition roll within a bounded window).
- **Creeper 7-block swell-abort band**: covered SmolMC-only by
  `ai_deep::creeper_swell_aborts_when_player_retreats_beyond_seven_blocks`
  (edge_ai area doc: not isolatable over the wire, `DATA_SWELL_DIR` unreliable
  on SmolMC — ENT-edge_sync-09).
- **Melee-reach horizontal exactness** (first-hit distance ≈ 1.4283 axis
  threshold): not wire-separable — the first hit lands within one tick of
  movement past the threshold (~0.23 stock — window-sizing assumption, not
  unz-derived displacement / 0.13 SmolMC) and position sync
  granularity blurs it; the vertical bound (attack-box y) IS asserted (the
   attack-box test). Combat covers damage/cadence at close range.
- **`OwnerHurtTargetGoal`** (wolf targets whoever hurt its OWNER): the same
  `TargetingConditions.DEFAULT` conditions as `OwnerHurtByTargetGoal` (no
  range, LOS required) — the LOS-gate row covers the shared condition set;
  the second goal adds no distinct range branch.
- **Non-spawnable species** (husk, drowned, stray,bogged, vindicator, ...):
  per-species FOLLOW_RANGE overrides beyond the six would need summon support
  (setup mask class, budget decision).

## Not duplicated (cross-reference)

- `edge_ai_targeting::hurt_by_target_anger_at_an_invisible_player` — the
  invisible-retaliation TRIGGER (ENT-edge_ai-01).
- `edge_ai_targeting::nearest_attackable_target_goal_selects_the_nearest_player`
  — selection between two valid targets (both inside both bounds).
- `edge_ai_targeting::chasing_zombie_head_yaw_tracks_the_target` — head-yaw.
- `edge_ai_swell::creeper_swell_requires_line_of_sight_to_the_player` — the
  swell LOS gate (creeper + Explode signal at 2.0 blocks); this slice's LOS
  row is the zombie ACQUISITION gate (mustSee) at gap 8.0 (coordinate 8.5)
  with the damage
  signal.
- `edge_ai_animals` — Tempt/Panic range behaviour.
- `combat::edge_mobs_*` — melee damage, cadence, arrow lattice, blast damage.
- `combat::edge_mobcfg_hostiles::wolf_defends_owner` — the owner-retaliation
  TRIGGER (this slice adds only the LOS gate).

## Stock witness results

8 stock witnesses, all passing (`edge_targets_stock_fix2.log`, 273.30 s,
`--test-threads=2`, EXIT=0 — the post-rework re-run; the first
post-correction run `edge_targets_stock_fix1.log` was 7/8, T5's stock
witness failing under the mirror construction — root cause and rework are
recorded in STATUS). Each SmolMC scenario runs identically against vanilla
26.3 and passes, confirming every expectation and setup is vanilla-correct —
in particular the two defect reports (band acquisition ENT-edge_targets-01,
pursuit retention ENT-edge_targets-02) and the wolf LOS-gate mask
(ENT-edge_targets-03), the redesigned far row (48-block gap + phase-3
re-approach guard), which on stock keeps the far zombie tracked throughout
(stock server view-distance 10 -> tracking range 128 >= 48), and the
reworked T5 one-block-up control pair (zombie C at the base of a 1-block
pedestal, player 3 on top) — confirmed by this run; the nearest-target
metric is backend-symmetric for it (see T5 LIMITS).

## Negative / mutation validation evidence

**GATE-4 CONFIRMED (post-rework re-run)**: `edge_targets_mut1.log` is now the
post-rework run (the pre-rework original is preserved as
`edge_targets_mut1_prework.log`). The T5 Companion PASS below is now EMPIRICAL
(no longer analytic): under the mutant `d2 <= 64.0`, the same-plane control
pair (d²=4.0) AND the reworked one-block-up pair (zombie C at the base, player
3 on the pedestal, d²=2.0) are both <= 64, so zombies B and C still acquire +
land their positives; pedestal zombie A still never hits the operator (the
vertical attack-box bound is untouched by the mutation). The KILLED-by (T2) +
non-discriminator (T4) evidence below is re-confirmed by this run.

Mutation control (throwaway copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-edge_targets-mut`; the
working copy and main are unmutated — verified): SmolMC's flat acquisition
bound `d2 <= 256.0` -> `d2 <= 64.0` (16 -> 8 blocks,
`crates/sessions/src/replication/mobs.rs`), zombie tests re-run
(`edge_targets_mut1.log`, 4.76 s):

- **KILLED by** `zombie_does_not_acquire_player_beyond_its_follow_range`
  (baseline-pass -> mutant-FAIL: "the control zombie melee-attacks the player
  8.5 blocks away" not reached within 150 ticks — 8.5^2 = 72.25 > 64 removes
  the positive control). Valid kill evidence: a baseline-passing test fails on
  the mutant.
- **Companion PASS** (pre-rewrite run; analytic under the staleness note):
  `zombie_cannot_melee_a_player_two_blocks_above_its_attack_box`
  (control pairs d² = 4.0 same-plane and d² = 2.0 one-block-up, both <= 64,
  still acquire and hit; the vertical attack-box bound is untouched by the
  mutation) — no collateral damage.
- **Not a discriminator**: the LOS-gate test still passes on the mutant —
  its zombie summons at coordinate 8.5 (HOME x=0.5 ⇒ gap 8.0, d²=64.0
  EXACTLY) and the mutant filter `d2 <= 64.0` is INCLUSIVE, so 64.0 ≤ 64.0
  holds from tick 0 (no wander drift needed; the sealed phase blocks
  acquisition by LOS regardless, and the unseal phase re-acquires inside the
  mutated bound). Knife edge: a STRICT `d2 < 64.0` mutant would flip this row
  red. T4's windows are `tick_bulk(100)` + `step_until(…, 200)`, not a single
  300-tick window. The test pins the LOS gate, not the distance bound.
- T1 band / T3 pursuit are baseline-red and excluded as mutant evidence (a
  baseline red cannot establish a kill by merely failing again).

## STATUS

SmolMC: 9 registered tests (8 scenarios + 1 self-check) — **6 passed,
3 failed** (`edge_targets_smol_fix5.log`, 4.96 s, EXIT=101 — the 3 designed
reds; the reworked T5 is green).
Passed: `edge_targets_support_self_check`,
`zombie_does_not_acquire_player_beyond_its_follow_range`,
`zombie_does_not_acquire_a_player_it_cannot_see_until_los_returns`,
`zombie_cannot_melee_a_player_two_blocks_above_its_attack_box`,
`creeper_acquires_only_within_its_sixteen_block_follow_range`,
`skeleton_acquires_only_within_its_sixteen_block_follow_range`.
Failed (defect reports; every expectation stock-confirmed vanilla-correct —
see the stock line below):
`zombie_acquires_player_in_the_sixteen_to_thirty_five_band_and_melee_attackes`
(ENT-edge_targets-01; first-failure class: acquisition timeout at 300 ticks),
`zombie_keeps_its_target_within_thirty_five_and_drops_it_beyond`
(ENT-edge_targets-02; first-failure class: second-hit timeout at 220 ticks),
`wolf_owner_retaliation_requires_line_of_sight_to_the_attacker`
(ENT-edge_targets-03; MISSING FUNCTIONALITY fixture panic — setup mask).
Stock: 8 witnesses — **8 passed** (`edge_targets_stock_fix2.log`, 273.30 s,
`--test-threads=2`, EXIT=0 — the post-rework re-run). Gate-3 history: the
first post-correction stock run (`edge_targets_stock_fix1.log`) was 7/8 —
T5's stock witness failed because the F-7 MIRROR construction (zombie C on
the pedestal) was backend-asymmetric: stock's nearest-player search ranks by
`distanceToSqr` from the attacker's EYE (`getEyeY`,
`NearestAttackableTargetGoal.findTarget`; `ServerEntityGetter.java:79-92`)
to the target's FEET, so C-on-pedestal (eyes y=66.66) ranked the elevated
operator's feet (d² = 4.43) ahead of the ground player's feet (d² = 8.06)
and targeted the unreachable operator; SmolMC's acquisition is feet→feet
(`replication/mobs.rs:892-898`), which masked the flaw. The rework restores
the gate-1 validator's original player-UP construction (C at the base,
player 3 on a 1-block pedestal — the intended target is nearest under BOTH
metrics: stock d² = 1.43 vs 4.12; SmolMC d² = 2 vs 8) with a three-leg
collision-clean route (see T5 LIMITS); the re-run is 8/8. Gate-4 (mutation
re-run against the rewritten T5): **confirmed** — the post-rework mutation run
(`edge_targets_mut1.log`) killed T2 (killed-by, d²=72.25 > 64), confirmed the
T5 companion PASS empirically (both control pairs ≤ 64), and left T4 as a
non-discriminator (d²=64.0 exactly, inclusive `<=`); main `mobs.rs` clean.
All behavioural tests are **gate-1 validated — ACCEPT (2026-12-10)** with all
four gates carrying empirical evidence.
