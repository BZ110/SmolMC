# entities-ent_stock_witness3 — stock witnesses for the committed ENT-batch tier-2 residuals

Slice: `ent-witness3` (vl-author, EXPAND only — test files in the authoring
copy; integration is the parent's). Files:

- `crates/sessions/src/vanilla_likeness/entities/ent_stock_witness3.rs`
  (new; module doc + 13 stock-only witnesses)
- registration: one added line `mod ent_stock_witness3;` after
  `mod ent_stock_witness2;` in the copy's `entities/mod.rs` (copy only).

No ENT source, existing witness file, production file, shared harness, or
main index was edited (byte-identity re-verified with `cmp` against main at
delivery: `loot_xp_matrix.rs`, `lifecycle_deep.rs`, `projectile_matrix.rs`,
`fishing_deep.rs`, `ent_stock_witness.rs`, `ent_stock_witness2.rs`,
`ent_stock_witness_arrows.rs` all IDENTICAL).

Cross-reference: [entities-ent_stock_witness.md](entities-ent_stock_witness.md)
(sibling slice format + traps list), [entities.md](entities.md) (ENT batch
background). This batch pins the tier-2 residuals of the committed ENT slice
(`entities/loot_xp_matrix.rs` + `entities/lifecycle_deep.rs`) left uncovered
by `ent_stock_witness.rs` / `ent_stock_witness2.rs` /
`ent_stock_witness_arrows.rs`.

## Status

**AWAITING VALIDATION** (all 13 witnesses; author self-review only — no
independent audit performed in this slice). Every witness is STOCK-ONLY
(`#[ignore = "requires stock vanilla 26.3"]`); the module's SmolMC-side run
shows **0 passed / 0 failed / 13 ignored** (`gate2_smolmc_round1.log`) — the
module is stock-only by design and the zero-test filter match is NOT a pass
(the `--ignored` shard below is the evidence).

Expectations come only from `unz/` (read-only source archive symlinked into
the authoring copy) and `unz/data/minecraft/**` loot tables; no expectation
was weakened, skipped, or given a new tolerance relative to the committed
SmolMC test each witness pins (`PINNED:` doc line per witness).

## Stock run evidence

Runs use the pinned toolchain env (`isolated_copy.sh --env`),
`VL_REFERENCE_ROOT` set to the repository root (env var name; the stock
harness resolves it at `harness/stock.rs:79-92`),
`CARGO_BUILD_JOBS=2 nice -n 10`, and `--test-threads=1` for the whole shard
(the two long-window witnesses — orb 6000t and penned 5000t — make
threads=1 mandatory for the shard). All logs under the copy's
`scratchpad/entities/logs/` (round-N naming).

| Run | Filter | Result | Log |
|---|---|---|---|
| Compile | `cargo test -p smolmc-sessions --features vanilla-likeness --no-run` | rc=0, 0 warnings in the new file | `compile1.log`..`compile9.log` |
| SmolMC side | `…ent_stock_witness3` (no `--ignored`) | 0 passed / 0 failed / 13 ignored | `gate2_smolmc_round1.log` |
| Probe 1 (pig loot row) | `…::stock_pig_…` | 1/1 ok, 43.01 s | `probe1_pig_round1.log` |
| Probe 2 (cod despawn) | `…::stock_unnamed_cod_…` | round1 FAILED (over-assertion, see Traps #1) → round2 1/1 ok, 17.26 s | `probe2_cod_round1.log`, `probe2_cod_round2.log` |
| Probe 3 (cooldown) | `…::stock_zombie_damage_cooldown_…` | rounds1-3 FAILED (reader bugs, see Traps #2-3) → round4 1/1 ok, 28.20 s | `probe3_cooldown_round1.log`..`probe3_cooldown_round4.log` |
| Probe 4 (fire NBT) | `…::stock_cow_summoned_with_fire_nbt_…` | 1/1 ok, 90.34 s | `probe4_fire_round1.log` |
| Full shard round-1 | `…ent_stock_witness3 -- --ignored --test-threads=1` | 13/13 ok, 1107.05 s, rc=0 | `gate3_stock_full_round1.log` |
| Full shard round-2 | `…ent_stock_witness3 -- --ignored --test-threads=1` | 12/13 ok, **W2 FAILED** (gray_wool — random spawn color, Traps #7) → fixture fixed ({Color:0} + negative white gate) | `gate3_stock_full_round2.log` |
| Probe 6 (W2 targeted, fix) | `…::stock_sheep_…` | round1 FAILED (gate inverted: white = defined default, never broadcast) → round2 1/1 ok, 42.29 s | `probe6_w2_sheep_round1.log`, `probe6_w2_sheep_round2.log` |
| **Full shard round-3 (final bytes)** | `…ent_stock_witness3 -- --ignored --test-threads=1` | **13/13 ok, 0 failed, 1099.17 s, rc=0** | `gate3_stock_full_round3.log` |

## Coverage table

Each witness pins ONE committed ENT-batch test (verified present in the
committed sources at delivery); the witness asserts the SAME contract shape
against unmodified stock 26.3.

| # | Committed ENT row pinned | Witness | Key `unz/` citations |
|---|---|---|---|
| W1 | `loot_xp_matrix::loot_matrix_pig_player_kill_drops_porkchop_1_to_3` | `stock_pig_killed_by_a_player_drops_porkchop_1_to_3` | `loot_table/entities/pig.json` (porkchop uniform [1..3], rolls=1); `Pig.java:97-99` (10 HP) |
| W2 | `…loot_matrix_sheep_player_kill_drops_mutton_1_to_2_and_one_white_wool` | `stock_sheep_killed_by_a_player_drops_mutton_1_to_2_and_one_white_wool` | `loot_table/entities/sheep.json` (mutton [1..2]; alternatives pool), `sheep/white.json` (white_wool x1), `Sheep.java:110-112` (8 HP), `Sheep.java:305-307`+`:269-273` (finalizeSpawn color randomization), `SummonCommand.java:45-47,70-76` (NBT summon skips finalizeSpawn), `Sheep.java:193-200,65,117` (`{Color:0}` NBT load, WHITE default), `DyeColor.java:33` (WHITE=0, GRAY=7) |
| W3 | `…loot_matrix_chicken_player_kill_drops_one_raw_chicken_and_feathers_0_to_2` | `stock_chicken_killed_by_a_player_drops_one_raw_chicken_and_feathers_0_to_2` | `loot_table/entities/chicken.json` (feather [0..2]; chicken pool with NO count modifier → exactly 1), `Chicken.java:112-114` (4 HP) |
| W4 | `…loot_matrix_zombie_player_kill_drops_rotten_flesh_0_to_2` | `stock_zombie_killed_by_a_player_drops_rotten_flesh_0_to_2` | `loot_table/entities/zombie.json` (rotten_flesh [0..2]; rare pool gated killed_by_player + 2.5%), `Zombie.java:135-137` (ARMOR 2.0), `Attributes.java:34` (20 HP default) |
| W5 | `…loot_matrix_skeleton_player_kill_drops_arrow_and_bone_0_to_2` | `stock_skeleton_killed_by_a_player_drops_arrow_and_bone_0_to_2` | `loot_table/entities/skeleton.json` (arrow [0..2], bone [0..2]) |
| W6 | `…loot_matrix_creeper_player_kill_drops_gunpowder_0_to_2` | `stock_creeper_killed_by_a_player_drops_gunpowder_0_to_2` | `loot_table/entities/creeper.json` (gunpowder [0..2]; disc pool conditioned on `#minecraft:skeletons` attacker — deterministic-false for a player) |
| W7 | `…loot_matrix_spider_player_kill_drops_string_0_to_2_and_maybe_eye` | `stock_spider_killed_by_a_player_drops_string_0_to_2_and_maybe_eye` | `loot_table/entities/spider.json` (string [0..2]; spider_eye gated, count uniform [-1..1] via `util/Mth.java:140-142`), `Spider.java:93-95` (16 HP) |
| W8 | `lifecycle_deep::unnamed_cod_despawns_beyond_64_blocks_but_named_persists` | `stock_unnamed_cod_despawns_beyond_64_blocks_but_named_persists` | `MobCategory.java:8` (WATER_AMBIENT despawnDistance 64 / noDespawnDistance 32), `Mob.java:754-780` (checkDespawn), `AbstractFish.java:55-57` (`removeWhenFarAway = !fromBucket && !hasCustomName`), `Entity.java:2356` (CustomName load), `EntityTypes.java:194` (cod clientTrackingRange(4)), `ServerEntity.java:319` (removePairing tracking remove) |
| W9 | `…experience_orb_discards_after_6000_ticks_when_not_approached` | `stock_experience_orb_discards_6000_ticks_after_summon_when_not_approached` | `ExperienceOrb.java:34,153-156` (LIFETIME 6000, `++age; age>=6000` discard), `:37,166-176` (magnet 8.0), `EntityTypes.java:221` (tracking range 6 chunks) |
| W10 | `…zombie_damage_cooldown_suppresses_identical_hits_within_10_ticks` | `stock_zombie_damage_cooldown_suppresses_identical_hits_within_10_ticks` | `LivingEntity.java:1291-1310` (cooldown suppress branch), `:1311-1330` (tookFullDamage broadcast), `:472-474` (per-tick decrement), `tags/damage_type/bypasses_cooldown.json` (empty), `CombatRules.java:20-46` (armor math), `Items.java:1322` + `ToolMaterial.java:26,50-52` (sword 7.0 raw), `Player.java:210,1801-1803` (base 1.0 + charge) |
| W11 | `…cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage` | `stock_cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage` | `Entity.java:582-591` (`%20==0` burn tick), `:2342` (`Fire` NBT load), `:182` (TAG_FIRE), `AbstractCow.java:59-61` (10 HP), `tags/damage_type/bypasses_armor.json` (on_fire listed) |
| W12 | `…golden_dandelion_on_baby_cow_locks_age_and_emits_20_pause_particles` | `stock_golden_dandelion_on_baby_cow_locks_age_and_emits_20_pause_particles` | `AgeableMob.java:66-99` (mobInteract gate), `:91-95` (setAgeLockedData: AGE_LOCKED toggle + age reset + timer 40), `:97-108` (consume 1 + persistence), `:229-243` (particles at `%2==0`), `:32` (BABY_START_AGE -24000), `tags/entity_type/cannot_be_age_locked.json` (cows qualify) |
| W13 | `…zombie_penned_near_player_never_despawns_over_5000_ticks` | `stock_zombie_penned_near_player_never_despawns_over_5000_ticks` | `Mob.java:754-780` (both discard branches distance-gated), `MobCategory.java:8,16` (MONSTER 128/32), `ServerLevel.java:413-417` (per-tick call) |

## Per-test details

The authoritative per-test VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS/PINNED doc
blocks live in `ent_stock_witness3.rs` (one block per witness); the summary
below records the assertion cores and the stock-side observation facts each
depends on.

- **W1-W7 (loot rows)**: shared `loot_row` body mirrors the committed
  `loot_matrix_row` contract shape and the stock-proven `ent_stock_witness2`
  cow-row mechanics (mark BEFORE summon — the console `summon` can flush the
  spawn-sync AddEntity before the command feedback returns; creative killer —
  a player is never a mob target so retaliation/fuse confounds are absent and
  the loot gates are unaffected; night `time_set 18000` for the undead rows —
  burning would smelt drops; 14-tick charge + 14-tick cadence
  (step(1) re-approach + step(13) recharge; 14 ≥ 12.5 delay, full charge
  holds) for full-damage swings; W2's fixture forces the sheep white via
  `{Color:0}` — vanilla randomizes spawn color in `finalizeSpawn`
  (`Sheep.java:305-307`), the NBT summon skips it (`SummonCommand.java:45-47,
  70-76`) — and gates the precondition negatively (no non-zero index-18
  color broadcast; white = defined default `Sheep.java:117`). Drops are read from the event stream (`AddEntity(item)` +
  `EntityData` index 8 `MetaValue::Stack` — the same wire position the
  committed `item_drops` reader uses: `Entity.java:257-271` eight base
  accessors, then `ItemEntity.java:109-111` stack accessor), so no move-away
  fixture is needed. Death is evidenced (`EntityEvent(3)` or removal) before
  any drop assertion. Every dropped item is checked against the loot-table
  range and every min>0 entry is required. W6 additionally asserts NO
  `Cb::Explode` (creative killer is untargetable → the fuse cannot start).
- **W8 (cod)**: unnamed cod discarded beyond 64 blocks and never re-syncs on
  return; named cod (CustomName NBT at summon — `Entity.java:2356` reads it
  via `ComponentSerialization.CODEC`, a plain SNBT string decodes to
  `Component.literal`) still tracked after the identical trip, with positive
  name evidence (synched index 2 `OptText(Some)` — `DATA_CUSTOM_NAME` define
  order `Entity.java:257-271`) and a re-sync strengthening when a tracking
  remove occurs (Traps #1).
- **W9 (orb)**: untouched orb tracked at every 330-tick bulk boundary up to
  ~t0+5940, removed by `RemoveEntities` in the committed window
  [t0+5995, t0+6010] (per-tick tail for exact stamps). Player stationary at
  [0.5, 64, 0.5], orb at [12.5, 64, 0.5] — 12 blocks > the 8-block magnet
  radius, so the only possible end is the lifetime discard.
- **W10 (cooldown)**: hit 1 at T fully charged → health change to 13.112
  (±0.01 f32 wire rounding of 7×(1−0.4/25)=6.888; zombie ARMOR 2.0,
  toughness 0; spawn-health 20.0 gated as precondition) + exactly 1
  DamageEvent(player_attack); hits 2/3 sent ~T+5/~T+6 (cooldown 14/13 > 10)
  → zero index-9 packets and zero DamageEvents in their windows, each
  suppressed attack gated by the tracked-position range precondition
  (d2 < 9.0 — a conservative subset of the true eye-to-AABB 6.0-block /
  d2 <= 36 gate: `Player.java:1990-1992` → `AttackRange.java:96-107`
  defaultFor, maxReach 3.0 + 3.0 buffer; `ServerGamePacketListenerImpl.java:2091`
  silently drops
  out-of-range attacks with the same observable; W13 distance pattern); hit 4 at
  ≥T+23 (ticker recharged ≥13 after the last attempt's `onAttack` reset,
  cooldown expired at T+20) → 6.224 (±0.01) + 1 DamageEvent. Whole-window
  trajectory exactly [13.112, 6.224] (spawn baselines excluded —
  `health_changes_from` against the gated baseline; Traps #2-3).
- **W11 (fire)**: `{Fire:160}` at summon → exactly 8 `minecraft:on_fire`
  DamageEvents (remaining 160,140,…,20), consecutive gaps 18..=22 (committed
  ±2 window), a health value within 0.001 of 2.0 (10 HP − 8×1.0; on_fire
  bypasses armor, cow has none), and no on_fire damage after first+145
  (fire ended). 170 per-tick steps keep the stamps exact.
  **Follow-up (deferred, RECORD ONLY)**: the source gives exactly 20 ticks
  between burn hits (`Entity.java:586-590`: damage at `remainingFireTicks %
  20 == 0`, counter −1/tick); the 18..=22 tolerance is inherited from the
  committed contract, not a regression. Tightening to exact gaps is an
  assertion change requiring a re-run — deferred to a future round.
- **W12 (dandelion)**: `{Age:-24000}` calf (baby flag index 16 gated true at
  summon) + adjacent interact with golden_dandelion in hotbar.0 → inventory
  count −1 (consume), index 17 (AGE_LOCKED) latest-true, exactly 20
  `pause_mob_growth` particles within 45 ticks (timers 40,38,…,2 at `%2==0`),
  index 16 still true (age reset to BABY_START_AGE).
- **W13 (penned)**: stone pen (ring |x|==2 ∨ |z|==2, y 64..=66), player
  [4.5, 64, 0.5] (~4 blocks from the zombie), night, creative → 5000 stepped
  ticks (15×330 bulk + 50 tail) with tracked re-observation at every chunk
  boundary → no `RemoveEntities`, no `EntityEvent(3)`, still tracked at the
  end; distance precondition (distSqr < 32²) re-verified in-scenario.

## Pinned vanilla constants (this pass, all from `unz/`)

- Loot ranges: pig porkchop [1..3]; sheep mutton [1..2] + white_wool exactly
  1 (alternatives pool, summoned sheep is white + unsheared); chicken
  feather [0..2] + chicken exactly 1 (no count modifier in the pool);
  zombie rotten_flesh [0..2] + rare iron_ingot/carrot/potato each [0..1]
  (2.5% gate); skeleton arrow [0..2] + bone [0..2]; creeper gunpowder [0..2]
  (music-disc pool deterministic-false for a player attacker); spider
  string [0..2] + spider_eye [0..1] (count uniform [-1..1], `Mth.java:140-142`).
- HP: pig 10, sheep 8, chicken 4, spider 16, cow 10 (`AbstractCow.java:59-61`);
  zombie/skeleton/creeper 20 (default `Attributes.MAX_HEALTH`, `Attributes.java:34`).
- Sword damage: player base ATTACK_DAMAGE 1.0 (`Player.java:210`) + 3.0
  baseline + 3.0 DIAMOND (`Items.java:1322`, `ToolMaterial.java:26,50-52`) =
  7.0 raw; delay 12.5 ticks (attack speed 4.0 − 2.4); charge scale
  `0.2 + s²·0.8`, `s = (ticker+0.5)/12.5` (`Player.java:1167-1171,1801-1803`).
- Armor: zombie ARMOR 2.0, toughness 0 → `7×(1−0.4/25) = 6.888`
  (`CombatRules.java:20-46`, `Zombie.java:135-137`); `on_fire` in
  `bypasses_armor.json`; `bypasses_cooldown.json` empty.
- Despawn: WATER_AMBIENT despawnDistance 64 / noDespawnDistance 32
  (`MobCategory.java:8`); MONSTER 128/32 (`:16`); cod tracking range 4 chunks
  = 64 blocks (`EntityTypes.java:194`); orb LIFETIME 6000, magnet 8.0
  (`ExperienceOrb.java:34,37`).
- Fire: burn at `remainingFireTicks % 20 == 0` (`Entity.java:582-591`),
  `Fire` NBT via `getShortOr("Fire", 0)` (`:2342`, `:182`).
- Age lock: BABY_START_AGE −24000 (`AgeableMob.java:32`), particle timer 40
  → 20 particles (`:229-243`), AGE_LOCKED index 17 (declaration order via
  `ClassTreeIdRegistry.define`, `util/ClassTreeIdRegistry.java:41-47` — ids
  come from static declaration order per class in the hierarchy, NOT
  `defineSynchedData` order: Entity 8 + LivingEntity 7 + Mob 1 +
  AgeableMob 2).
- Sheep wool color: `DyeColor.WHITE(0)` … `GRAY(7)` … `BLACK(15)`
  (`DyeColor.java:33`); synched index 18 (`Sheep.DATA_WOOL_ID`), defined
  default `(byte)0` (`Sheep.java:117`); spawn randomization
  (`Sheep.java:305-307`); NBT `"Color"` via LEGACY_ID_CODEC with WHITE
  fallback (`Sheep.java:193-200`).
- Attack range gate: `isWithinAttackRange(mainHandItem, targetBounds, 3.0D)`
  silently drops out-of-range attacks
  (`ServerGamePacketListenerImpl.java:2091`) — same observable as cooldown
  suppression; the true gate is eye-to-AABB ≤ 6.0 blocks (d2 ≤ 36:
  `Player.java:1990-1992` → `AttackRange.java:96-107` defaultFor,
  maxReach = ENTITY_INTERACTION_RANGE 3.0 + 3.0 buffer); W10 re-verifies
  the tracked distance (d2 < 9.0, conservative subset) before each
  suppressed attack.

## Traps (learned this pass — reuse before re-deriving)

1. **Tracking remove ≠ despawn for the cod witness**: the 73-block teleport
   exceeds the cod's `clientTrackingRange(4)` (64 blocks), so
   `ServerEntity.removePairing` (`ServerEntity.java:319`) sends a
   `RemoveEntities` for the still-alive cod; it re-syncs with the same UUID
   when the player returns. Asserting "no RemoveEntities ever" over-asserts
   beyond the committed contract (lifecycle_deep.rs:581-585 asserts only the
   final tracked state). The witness pins the committed contract PLUS a
   source-backed strengthening: IF a tracking remove occurs, a same-id
   `AddEntity` must follow the return (a discarded entity never re-syncs —
   contrast the unnamed cod, which does not).
2. **Spawn-sync baselines pollute health readers**: the summon sync broadcasts
   index 9 (health 20.0) and may re-broadcast the same value once more. A
   raw "all index-9 Float packets" reader counts baselines as updates. The
   cooldown witness gates the baseline (first observation == 20.0 ±0.001,
   `Attributes.java:34`) and reads changes against it (`health_changes_from`).
3. **Baseline-seeding is window-relative and breaks mid-life windows**: a
   helper that seeds its baseline from the first observation IN the window
   swallows the first real change when the window starts after the spawn sync
   (hit 4). Baselines must be explicit, not inferred per window.
4. **Suppressed-hit windows use the STRICT no-packet check**: synched data is
   only re-sent on value change, so a fully suppressed hit window must contain
   zero index-9 packets AND zero DamageEvents (broadcast/knockback run only
   under `tookFullDamage`, `LivingEntity.java:1311-1330`). No re-broadcast
   noise was observed in the stock probe.
5. **Mark before summon**: the console `summon` can flush the spawn-sync
   `AddEntity` before the command feedback returns (ent_stock_witness2 cow-row
   note) — the mark must precede the summon command.
6. **Stock time model**: `step(n)` = n console `tick step 1` commands (exact
   per-tick stamps); `step_bulk(n)` = one command (all packets stamped t+n).
   Per-tick stepping whenever a stamp-relative bound matters; bulk chunks
   ≤ 330 for long persistence windows (largest bulk used by existing stock
   tests).
7. **Vanilla sheep spawn color is RANDOM, and an NBT summon skips
   finalizeSpawn**: `Sheep.finalizeSpawn` sets a random color
   (`Sheep.java:305-307` via `getRandomSheepColor`), and `/summon` WITH NBT
   passes `finalize=false` so finalizeSpawn never runs
   (`SummonCommand.java:45-47,70-76`). A no-NBT sheep summon is therefore a
   1/16 color roll per run (round-1 white PASS / round-2 gray FAIL was
   exactly this). Fixtures that need white must summon `{Color:0}`; note
   white (0) is the DEFINED default (`Sheep.java:117`), so only non-zero
   colors ever broadcast — the precondition gate is the ABSENCE of a
   non-zero index-18 packet (a white sheep's spawn sync carries no index-18
   entry at all; the gray one carried `(18, Byte(7))`).

## Exclusions (source-backed)

- **Row 14 — `loot_xp_matrix.rs` flow-path helpers** (`item_drops`:90,
  `orb_values`:113, `saw_death`:134, `kill_with_sword`:152): excluded as
  needing no dedicated witness because the stock-passing
  `ent_stock_witness2.rs` witnesses already exercise the SAME shapes
  indirectly (verified line-by-line at delivery): `saw_death` shape = the
  `died` closure (EntityEvent(3) + RemoveEntities fallback) in the cow loot
  row (witness2:685-703) and the zombie XP row (witness2:840-866);
  `orb_values` = the index-8 `MetaValue::Int` reader (witness2:582, 868-880);
  `item_drops` = the index-8 `MetaValue::Stack` reader (witness2:722);
  `kill_with_sword` = the tp-re-approach + attack + step(13) loop
  (witness2:690-700, 846-856). This batch's local helpers re-exercise the
  same shapes for the new rows.
- **Cow loot row** (W0 predecessor): already pinned by
  `ent_stock_witness2::stock_cow_killed_by_a_player_drops_leather_0_to_2_and_beef_1_to_3`
  (stock-proven); this batch covers the remaining seven mobs.
- **XP-side contracts**: zombie XP split (`loot_xp_matrix::
  zombie_death_experience_orbs_follow_the_vanilla_greedy_split`) is pinned by
  witness2 (verified above); W9 covers the orb LIFETIME discard, not XP math.
- **Environmental-death loot negatives** (fall-killed zombie/spider gated
  drops): pinned by witness2 (stock-proven); the player-kill rows here assert
  the positive path only.

## Uncovered branches / open questions

- Loot RNG distributions are bounded per run (single roll per row), not
  distribution-tested; the zombie rare pool (2.5%) and spider eye pool
  (p = 1/3 per seed branch) are usually absent in one run — their absence is
  not asserted, only the upper bounds are.
- The creeper music-disc negative is deterministic (attacker predicate), not
  chance-observed; a skeleton-attacker kill is out of scope (no committed row
  pins it).
- Cooldown boundary tick exactly 10 (decrement ordering inside one tick) is
  NOT probed — the committed test's ≥2-tick margin argument is mirrored
  instead (hits processed at cooldown 14/13).
- The dandelion interact path uses the same interact-packet shape the
  committed test uses; no alternative feed path (dispenser) is pinned.
