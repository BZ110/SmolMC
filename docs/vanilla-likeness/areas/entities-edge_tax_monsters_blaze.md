# Entities edge slice `edge_tax_monsters_blaze` — BLAZE (flags wire 16 charged-bit pairing + BlazeAttackGoal charge cycle 60/6/6/6 with the 3-fireball volley, 1018 level-event pairing and wire 16 true→false rows + d²<4 melee doHurtTarget 6.0 mob_attack + hover impulse fixed point 0.0098/0.314 + slow-fall damping terminal −0.0784/0.412 + water sensitivity 1.0 drown per cooldown hit (~10t) + player-kill rod (p=1/2) and deterministic 7+3 XP split with the /kill negative + ambient/hurt positional sounds)

Slice: **edge_tax_monsters_blaze** (entities E-family; entity-type-taxonomy
scout rank-1 row "blaze: monster/Blaze.java, 261 lines, fully readable").
Mode: EXPAND/TESTS-ONLY (no production, no shared-harness application, no
existing-test edits). Copy: isolated copy `ent-blaze` under the vl-work dir
(fresh rsync of main HEAD `069765c`; `unz` symlinked read-only; NOT refreshed
over unrecovered work). Staging: `staging/entities/` in the copy (manifest
`staging/entities/MANIFEST.txt`, sha256; `mutate.sh`; build lock
local build lock). All tests are **Awaiting validation**.
The SmolMC reds are the uniform `commands.summon.failed` D1 setup mask —
blaze is absent from BOTH summon rosters (`replication/mobs.rs` MobKind = 6
mobs cow/pig/sheep/zombie/skeleton/creeper; `commands/handlers.rs`
`summoned()` = tnt/lightning_bolt/snowball/egg/ender_pearl/arrow), verified
2026-12-16 — not weakened; stock carries the contract.

## UNMASK U5 (2026-12-20, candidate #8 of SCOUT_UNMASK_MEMO)

The D1 premise above is **STALE and RETIRED**. At pin `1f246bd` the blaze IS
in the 39-kind `MobKind` roster (`replication/mobs.rs` Blaze variant
`:148-149`, `from_name` `"blaze" => Some(Self::Blaze)` `:208`, `is_hostile`
`:459`, `fire_immune` `:478`), `/summon minecraft:blaze` SUCCEEDS
(`commands/handlers.rs` `summon()` `:1482` → `commands.summon.success`
`:1535`; refusal for unknown kinds is now `:1506`), and the control API
resolves it (`lib.rs` `spawn_mob_inner` `:1546`). The mask was EMERGENT (the
shared `edge_spawn_support::summon` → `ok(..., "commands.summon.success")`
precondition); with the blaze rostered the precondition PASSES and every row
executes its real assertions with ZERO test-body change. Unmask = stale
mask-text correction + area doc. Copy `ent-unmask-u5` (base = working tree
@ `1f246bd`); evidence `.agent-state/agent/runs/unmask-u5-gates/`.

**Per-row outcome (SmolMC backend, FINAL bytes `shard-dwpxztjb`, rc=101;
stock 8/8 FINAL bytes `shard-wmaufek0`, rc=0, threads=1, rustc 1.99.1):**

| Row | SmolMC outcome | First false observation | Class |
| --- | --- | --- | --- |
| S1 flags/silent/health | defect red @ core.rs:207 | `Silent:1b` not applied — `mob_nbt_from_snbt` (handlers.rs:1026-1050) has NO Silent slot; DATA_SILENT (wire 4) never set | MISSING (parent ruling 2026-12-20, precedent U3-BEE-NBT-TAGS — unparsed NBT tag = surface absent; flagged for validator) |
| S2 charge cycle + volley | defect red @ breed_support:220 | `blaze charged flag (wire 16 = 1)` not observed within 45t — no `BlazeAttackGoal` | MISSING (attack goal absent) |
| S3 melee doHurtTarget | defect red @ breed_support:220 | `melee hit (op health 20.0 → 14.0)` not observed within 45t — no blaze melee arm (mobs.rs:2492-2697) | MISSING (melee absent) |
| S4 hover impulse | defect red @ breed_support:220 | `blaze rising (hover impulse)` not observed within 120t — no `customServerAiStep` hover | MISSING (hover absent) |
| S5 slow-fall damping | **RE-MASKED** @ support.rs:238 (ENT-edge_blaze-01) | setup-blocked: OP_FALL 60-block pure-fall geometry exceeds the harness view_distance=3 tracking window (replication.rs `tracks_entity` = min(MOB_TRACKING_CHUNKS·16, view·16) = min(160, 48) = 48 < 60; harness/mod.rs:517-523) — the summon AddEntity never pairs; stock (vanilla default view-distance=10) carries the contract | INFRA/setup-mask (U2 ruling; suite-level harness note: ALL long-geometry rows hit the 48-block window at view_distance=3) |
| S6 water sensitivity | defect red @ core.rs:890 | NO health row — blaze ignores water (no `isSensitiveToWater`/drown) | MISSING (water sensitivity absent) |
| S7 loot + XP split | defect red @ core.rs:1051 | `orbs ... got 0` — no mob XP award; blaze loot table empty (mobs.rs:695) | MISSING (mob XP + loot absent) |
| S8 ambient + hurt sounds | defect red @ breed_support:220 | `blaze ambient sound ... at cell A` not observed within 300t (phase-1 hurt sound PASSED) — no ambient mechanism | MISSING (ambient absent) |

**Flips by NAME:** 0 pass→fail, 0 fail→pass (all 8 were masked-red before,
all 8 red after). 7 rows changed failure MODE from the summon mask to a
genuine behavioral assertion (the unmask working as intended); S5 remains
setup-blocked (now by the tracking window, formerly by the roster). No row
weakened; the 7 defect reds stay red (contract carried), S5 re-masked per the
U2 ruling.

**No gate-4 mutation round** (pre-existing stock-backed law rows; the stock
witnesses carry the contract). All 8 remain **Awaiting validation**.

Files (all new; registered by inserting an alphabetical block in the copy's
`entities/mod.rs` between the `edge_tax_livestock_support` block and the
`edge_tax_monsters_melee_creaking` line — `blaze` < `melee` < `ranged`):

- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_blaze_support.rs`
  (constants + the wire-index derivation / SmolMC mask inventory / RNG
  surface inventory / exclusions; helper `entity_sounds`-adjacent
  constants; self-check)
- `crates/sessions/src/vanilla_likeness/entities/edge_tax_monsters_blaze_core.rs`
  (8 dual scenarios + the area-local `entity_sounds`/`item_stacks`/
  `damage_by`/`move_delta_rows` helpers)

`mod.rs` lines inserted (exact):

```rust
mod edge_tax_monsters_blaze_core;
mod edge_tax_monsters_blaze_support;
```

Each `dual!` entry generates one SmolMC test and one
`#[ignore = "requires stock vanilla 26.3"]` stock witness: 8 scenarios →
**16 registered tests** (+1 support self-check = 17 total registrations).

## Feasibility trace (re-verified from unz/, 2026-12-16)

> **SUPERSEDED 2026-12-20 (U5 unmask, pin `1f246bd`)** — the SmolMC
> summonability NEGATIVE below held only at the 6-kind era (`069765c`). At
> the 39-kind roster the blaze IS summonable (`replication/mobs.rs` Blaze
> `:148-149`, `from_name` `:208`; `/summon` success `handlers.rs:1535`);
> the stock-reachability paragraph below remains valid. See the UNMASK U5
> section at the top. History preserved, not deleted.

**SmolMC summonability — NEGATIVE (verified, not assumed; SUPERSEDED — see
banner above).**
`MobKind::from_name` (`replication/mobs.rs:52-67`): only `cow`, `pig`,
`sheep`, `zombie`, `skeleton`, `creeper` → `blaze` = `InvalidRequest` →
`fixture_mob` panics `MISSING FUNCTIONALITY` (`harness/mod.rs:853-859`).
`/summon minecraft:blaze` → `commands/handlers.rs` `summon`: `summoned()`
None (`:854-877`) → `MobKind::from_name` None →
`Err(commands.summon.failed)` (`:912-914`). Every SmolMC-side test therefore
fails at the summon precondition with the full vanilla assertion written
after it (accepted D1 pattern; stock carries the contract).

**Stock reachability — POSITIVE (live-verified, probes round 1).**
`/summon minecraft:blaze <pos> <nbt>` pairs with the op (AddEntity at the
command position); NBT `Silent:1b`/`NoAI:1b`/`PersistenceRequired:1b` apply
(`Entity.java:2358`, `Mob.java:459`); `/damage ... by <player>`
(`DamageCommand.java` `by` form), `/kill` (`KillCommand.java`), `/setblock`,
`/fill`, `/difficulty normal` (`DifficultyCommand.java:34-56`; EASY is the
dedicated default — `DedicatedServerProperties.java:125`), `/effect give
... minecraft:fire_resistance` (console; the combat `give` pattern), `tp`,
`gamemode` all stock-reachable. The dedicated server's EASY default scales
`Player.hurtServer` damage for scaling types (`Player.java:689-701`) —
S3 pins NORMAL (trap 9).

**Wire index (derivation, re-run from source).**
`SynchedEntityData.defineId` (`network/syncher/SynchedEntityData.java:31,41-53`)
→ `ClassTreeIdRegistry.define` (`util/ClassTreeIdRegistry.java:37-43`:
`id = lastId(chain) + 1`, cached per DEFINING class; within a class the order
is the STATIC FIELD DECLARATION order). Chain: Entity 0-7 (`Entity.java:257,
265-271` — SILENT = **4**), LivingEntity 8-14 (HEALTH = **9**,
`LivingEntity.java:184-190`), Mob 15 (`Mob.java:103`); `PathfinderMob` and
`Monster` define NO synched data (whole-file `defineId` greps = 0) →
`Blaze.DATA_FLAGS_ID` = **16** (`Blaze.java:34`, BYTE; charged = bit 0,
`:135-149`; default `(byte) 0` `:63`). The stock witnesses observe 16/4/9
directly (each run is the live probe); the S1 probe passed on stock 26.3
(2026-12-16), confirming the derivation.

**Entry points traced.** Blaze.java: `registerGoals` `:46-54` (BlazeAttackGoal
priority 4 MOVE+LOOK `:160`; MoveTowardsRestrictionGoal 5;
WaterAvoidingRandomStrollGoal 7; LookAtPlayerGoal/RandomLookAroundGoal 8;
HurtByTargetGoal+setAlertOthers target-priority 1 `:52`;
NearestAttackableTargetGoal(Player, canSee) target-priority 2 `:53`);
`createAttributes` `:56-58` (ATTACK_DAMAGE 6.0, MOVEMENT_SPEED 0.23,
FOLLOW_RANGE 48 — attribute matrix dedup); `defineSynchedData` `:61-64`;
sounds `:67-79`; `aiStep` `:87-103` (slow-fall damping `:88-90` SERVER-side;
BLAZE_BURN `:93-95` + LARGE_SMOKE `:97-99` CLIENT-gated — excluded);
`isSensitiveToWater` `:106-108` → true (water damage: `LivingEntity.aiStep`
`LivingEntity.java:3357-3361` `hurtServer(drown, 1.0F)` per tick);
`customServerAiStep` `:111-128` (hover — 100-tick offset refresh
`triangle(0.5, 6.891)` `:113-116`; impulse `(0.3 − vy)·0.3` + needsSync
`:120-124`); `isCharged`/`setCharged` `:135-149`; `BlazeAttackGoal.tick`
`:187-255` (melee branch `:202-212`: d²<4 + LOS → attackTime=20 +
doHurtTarget; ranged branch `:213-248`: d² < 48²=2304 + LOS → attackStep
cycle `:218-229` (60/6/6/6/100) + fireball volley `:231-245` (sqd =
sqrt(sqrt(d²))·0.5 `:232`, triangle direction `:239`, spawn pos
`(blaze.x, blaze.getY(0.5)+0.5, blaze.z)` `:242`, levelEvent 1018 `:235`
gated !isSilent); `stop()` `:176-179` uncharges). `Mob.doHurtTarget`
(`Mob.java:1494-1516`: ATTACK_DAMAGE, empty-weapon damage source →
`attacker.createDamageSource()` = mobAttack (`ItemStack.java:1227-1236` +
`LivingEntity.java:4394-4396` + `unz/data/minecraft/damage_type/mob_attack.json`);
knockback gate `:1505` (ATTACK_KNOCKBACK default 0 → none)).
`Mob.serverAiStep` goal-parity (`Mob.java:789-808`: full tick only when
`(tickCount + id) % 2 == 0 || tickCount <= 1` — goal-start parity is
backend-dependent → first-fire rows are window-bounded, inter-cadence
intervals exact). `Mob.baseTick` ambient (`Mob.java:322-331`,
`ambientSoundTime` 0 `:128`, reset −80 `:341-343`; NOT AI-gated).
`LivingEntity.travelInAir` gravity 0.08 + verticalFriction 0.98
(`LivingEntity.java:2621-2633`; GRAVITY default `Attributes.java:29`).
`Fireball`/`SmallFireball`/`AbstractHurtingProjectile` constructors
(`AbstractHurtingProjectile.java:43-47` snapTo the shooter; `Fireball.java
:21-30`; `SmallFireball.java:29-32`; `EntityTypes.java:177` sized(0.6, 1.8)
→ `getY(0.5) = y + 0.9` `Entity.java:4177-4179`). `LevelEvent.SOUND_BLAZE_
FIREBALL = 1018` (`world/level/block/LevelEvent.java:20`); level-event
broadcast 64.0 blocks (`ServerLevel.java:1173-1185`). Loot
(`unz/data/minecraft/loot_table/entities/blaze.json`): one pool,
`killed_by_player`, rolls 1, `blaze_rod` `set_count uniform(0,1)` +
`enchanted_count_increase` (looting 0 → +0). XP: `xpReward = 10`
(`Blaze.java:42`, overriding `Monster.java:34`'s 5; `Monster.
shouldDropExperience` `:121-123`); `LivingEntity.dropExperience`
`:1663-1667` (killer-memory gate); `ExperienceOrb.awardWithDirection`
`:210-220` + `getExperienceValue` `:357-359` → the deterministic 7+3 split
of 10. Death removal `LivingEntity.tickDeath` `:579-586` (deathTime ≥ 20 —
shulker-slice trap 10). Sound range 16 vol-1 (`SoundEvent.java:40-42` —
shulker-slice trap 11); positional wire ints `floor(pos·8)`
(`ClientboundSoundPacket.java:14,27-28` — trap 8); pitch random [0.8, 1.2)
non-baby (`LivingEntity.getVoicePitch` — trap 8). Eye heights 1.8·0.85 =
1.53 (`EntityDimensions.java:12-14` defaultEyeHeight; `Entity.java:350`).
Round-2 additions (after the live diagnosis): `Player.hurtServer`
difficulty scaling (`Player.java:678-703`;
`DamageSource.scalesWithDifficulty`
`world/damagesource/DamageSource.java:100-108` = the type's `scaling()` —
`mob_attack`/`fireball`/`drown` are `when_caused_by_living_non_player`);
`LivingEntity.hurtServer` damage cooldown (`:1293-1306` + `baseTick
:472-474`; empty `bypasses_cooldown` tag); `dealDefaultKnockback`
(`:1380-1395`, 0.4; `no_knockback.json`: `drown` IS in the tag — the S6
blaze takes no knockback; `fireball`/`mob_attack` are NOT — the S3/S4
knockback is real); `GoalSelector.tickRunningGoals` (`:133-148` —
`requiresUpdateEveryTick || forceTickAllRunningGoals`);
`BlazeAttackGoal.requiresUpdateEveryTick` (`Blaze.java:180-183`);
`Mob.serverAiStep` parity gate (`Mob.java:791-808`) + unconditional
`customServerAiStep` (`:812-813`); `DamageSources.fireball`
(`world/damagesource/DamageSources.java:232-234` — causingEntity = the
fireball, NOT the owner); `SmallFireball.onHitEntity` (`:33-50` — 5.0
damage, `igniteForSeconds(5.0)`, fire-tick restore on hurt failure);
`is_fire.json` (∋ `minecraft:fireball`) + the FR gate
(`LivingEntity.hurtServer :1258-1260`); `NearestAttackableTargetGoal`
constructors (`goal/target/NearestAttackableTargetGoal.java:23-40` —
`mustSee=true`, range = follow distance).

**Dedup (existing coverage — cited, NOT duplicated).**
Attributes 6.0/0.23/48 + 10 xp: `entities/attr_base_rows.rs:1238-1365` +
`entities/attributes_matrix.rs` (`pairing_blaze`,
`fire_immune_blaze_takes_no_lava_damage`). Sync-spec row:
`entities/edge_sync2_rows.rs:207-218`. Blaze-owned fireball DAMAGE
(16.5 EASY + 4 fire ticks): `combat/edge_mobcfg_hostiles.rs::
blaze_small_fireball_easy` (stock-verified). Snowball-vs-blaze 3 damage:
`entities/projectiles_deep.rs:391-430` (SmolMC fixture-masked twin).
Fireball aim-noise non-determinism note: `entities/edge_proj_smolmc.rs
:366-371` (±~17° at 6 blocks — Blaze.java:232,239). MoveTowardsRestriction
registration note: `entities/edge_mobcombat_home.rs:39-40`. Loot-table
STATIC inventory: `entities/edge_loot2_rows.rs` ("entities/blaze" row).
This slice adds only the blaze's own goal/cycle/hover/fall/water/loot-runtime/
sound surfaces.

## Coverage

| Mechanic | Vanilla source | Tests (sc_/stock_) | Boundaries / paths covered |
| --- | --- | --- | --- |
| Flags wire 16 pairing (default no-sync) + silent/health controls | `Blaze.java:34,63,135-149`; `ServerEntity.java:97,340-341`; `Entity.java:268,2358`; `LivingEntity.java:292`; `Attributes.java:34` | `blaze_summon_flags_wire_pairing_default_nosync_silent_and_health_controls` | NO row at 16 on a default summon (charged == default 0 — pairing syncs non-defaults only); `Bool(true)` at 4 (Silent:1b positive control); `Float(20.0)` at 9 (constructor health control); NoAI pins the default (no goal can set the bit) |
| Charge cycle + 3-fireball volley + wire flags | `Blaze.java:218-246` (60/6/6/6/100 attackTime; steps 1..5), `:231-245` (volley + 1018), `:235` + `LevelEvent.java:20`; `AbstractHurtingProjectile.java:43-47`; `EntityTypes.java:177`; `Mob.java:791-808` (parity) + `GoalSelector.java:142-144` + `Blaze.java:180-183` (`requiresUpdateEveryTick` → running goal ticks EVERY server tick); `SmallFireball.java:44-47` (FR interaction) | `blaze_charge_cycle_three_fireballs_1018_and_wire_flags` | blaze on `fill 10 64 10 10 70 10` pillar top (y 71 — the 7-block gap pins hover OFF for ANY offset draw: 65.53 > 72.53−6.391 false); op ground 14 blocks east SURVIVAL + fire resistance (`fireball` ∈ IS_FIRE tag → `LivingEntity.hurtServer:1258-1260` FR gate → impact inert, fire ticks restored on failure); wire 16 `Byte(1)` ≤ 45t (parity-bounded START); EXACTLY 3 small_fireball AddEntity at (10.5, 72.4, 10.5) ± 1e-6 (collision-epsilon settle ~2.4e-8 — round-3 live), ticks charge+60/+66/+72 (intervals 60/6/6 EXACT server ticks — decrement-before-check); EXACTLY 3 levelEvent 1018 at the same ticks at block (10,71,10); wire 16 `Byte(0)` at fb3+6; no 4th fireball (next charge ≥ 100t after the uncharge — attackTime 100) |
| Melee d²<4 → doHurtTarget 6.0 | `Blaze.java:202-212`; `Mob.java:1494-1502`; `ItemStack.java:1227-1236`; `LivingEntity.java:4394-4396` + `:1254-1330` (no scaling for non-Player receivers) + `:1380-1395` (`dealDefaultKnockback` 0.4); `Player.java:689-701` (difficulty scaling); `unz/data/minecraft/damage_type/mob_attack.json` (`scaling: when_caused_by_living_non_player`); `DedicatedServerProperties.java:125` (EASY default) | `blaze_melee_within_four_dos_hurt_target_six_damage` | `/difficulty normal` pinned (EASY default scales 6.0 → min(6/2+1,6) = 4.0 — round-1 live: 20.0→16.0) → op health 20.0 → 14.0 (exact Float row) ≤ 45t; EXACTLY ONE DamageEvent(mob_attack) in window and at +15t (re-hit floor +20 — attackTime 20, decrement-before-check; first fireball ≈ hit+80 — charge at hit+20 then +60; the melee hit KNOCKS the op back — `mob_attack` ∉ `no_knockback` — so d² ≥ 4 afterwards → ranged branch); no health-persistence assert (the op regenerates on spawn saturation 5 — round-1 live) |
| Hover impulse (high target) | `Blaze.java:111-128` (`triangle(0.5, 6.891)` offset, `(0.3−vy)·0.3` impulse, needsSync); `RandomSource.java:62-64`; `Attributes.java:29`; `LivingEntity.java:2629-2633`; `Mob.java:812-813` (`customServerAiStep` runs EVERY server tick, outside the parity gate) | `blaze_hover_impulse_moves_up_toward_high_target` | blaze on pillar top (eyeY 72.53) + op on `fill 23 83 9 25 83 11` 3×3 platform (eyeY 85.53 — hold margin: blaze y < 76.61 for ANY offset draw; rise ≤ 5.03 in the 45t window AT THE WIRE RATE 0.1118; LOS ray clears the platform at x ≥ 23, y ≥ 84.14) + FR (volley inert, d² = 365 ranged branch): ≥ 40 rising MoveEntity rows; every non-zero delta_y > 0 in the first 45 ticks; converged WIRE band delta_y ∈ [454, 462] ≥ 12 rows 25..45 (wire displacement 0.7·v*+0.09 = 0.111847 → 458/4096 ± 1/8192 — the velocity fixed point 0.0098/0.314 = 0.031210 was LIVE-VERIFIED round 1 term-for-term; the wire form round 4: row 7 observed 453 = mid-convergence); reconstructed y > 73.5 |
| Slow-fall damping | `Blaze.java:87-90` (vy·0.6, server-side); `LivingEntity.java:2621-2633` (gravity 0.08, friction 0.98) | `blaze_slow_fall_damps_to_derived_terminal_velocity` | air summon y=70, op 60 blocks (NO target — pure-fall control): ≥ 20 NON-ZERO rows (spawn-sync zero row filtered), all delta_y < 0, y strictly decreasing, WIRE terminal band [−0.1150, −0.1132] last 5 rows — the wire displacement converges to 0.6·v* = −0.11411 (−467/4096, round-3 diag; the velocity recursion −0.190292 was live-confirmed via EntityMotion term-for-term, but the damping scales the DISPLACEMENT); still airborne at y ≈ 67 after 45t |
| Water sensitivity | `Blaze.java:106-108`; `LivingEntity.java:3357-3361` (`drown` 1.0F); `:1293-1306` + `:472-474` (damage cooldown); `unz/data/minecraft/tags/damage_type/bypasses_cooldown.json` (EMPTY); `Entity.java:1727-1729` | `blaze_water_sensitivity_deals_one_drown_damage_per_cooldown_hit` | water on the body cell → first hit 19.0 within 3t of setblock (round-1 live: setblock+1), consecutive hits ~10 ticks apart (cooldown 20 → accepted again at ≤ 10; gap band [9,12] covers the baseTick/aiStep ordering slack), each step EXACTLY 1.0 (no scaling gate for non-Player receivers), ≥ 2 DamageEvent(drown) in a 25t window; NoAI blaze (the check is end-of-`aiStep`, AI-independent) |
| Player-kill loot + XP split + /kill negative | `unz/data/minecraft/loot_table/entities/blaze.json`; `Blaze.java:42`; `LivingEntity.java:1663-1667`; `ExperienceOrb.java:210-220,357-359`; `LivingEntity.java:579-586` | `blaze_player_kill_drops_rod_and_splits_ten_xp_kill_drops_none` | rod: ≤ 1 item entity, every observed rod stack == 1 (0-outcome p=1/2 disclosed, never claimed); EXACTLY 2 experience_orb AddEntity (deterministic 7+3); entity.blaze.death ≥ 1 (cell attribution); removal ≤ 30t; /kill: ZERO rods, ZERO orbs (both gates inverted-negative) |
| Ambient + hurt sounds | `Mob.java:322-331,317-319,336-338,341-343`; `Blaze.java:67-79`; `SoundEvents.java:199,202`; `SoundEvent.java:40-42`; `ClientboundSoundPacket.java:14,27-28` | `blaze_ambient_and_hurt_sounds_positional` | hurt: entity.blaze.hurt ≥ 1 at cell B + health 19.0 (1.0 generic) ≤ 5t; ambient: entity.blaze.ambient ≥ 1 at cell A ≤ 300t (derived window, miss ≈ 2.7e-20 — disclosed probabilistic), vol 1.0, pitch ∈ [0.8, 1.2) range-only |

## Traps found while tracing

1. **Goal-start parity is backend-dependent** (`Mob.java:789-808`:
   `(tickCount + id) % 2` gates the FULL goal/target tick) — the first
   charge/melee row is window-bounded (≤ 45t), while the INTER-cadence
   intervals (60/6/6/6) are goal-internal arithmetic and asserted EXACT
   (the `--attackTime` decrement precedes the `<= 0` check — round-2 live: 60).
2. **The attack goal blocks every movement challenger** (priority 4,
   MOVE+LOOK `Blaze.java:160`; `WrappedGoal.canBeReplacedBy`:
   `challenger.priority < holder.priority` false for 5/7/8) — the blaze is
   stationary through the volley, so the fireball spawn positions are exact
   cells (the shulker-slice trap-12 mechanism with INVERTED priority — there
   the LOOK holder was priority 1 and blocked the goal; here the goal itself
   holds the flags).
3. **Hover is RNG-offset-bounded, not RNG-free**: the 100-tick offset refresh
   `triangle(0.5, 6.891)` ∈ (−6.391, 7.391) (`RandomSource.java:62-64` —
   `mean + spread·(nextDouble() − nextDouble())`) — the S4 geometry keeps the
   observer eye line above `blazeEyeY + 7.391` for the WHOLE analysis window
   for ANY draw (rise ≤ 45·0.1118 = 5.03 < margin 5.61 AT THE WIRE
   DISPLACEMENT RATE — trap 14; validator U5 R1 fold supersedes the
   round-1 velocity-rate bound), so the hover
   branch is deterministic GIVEN the draw; the asserted band is the
   fixed point, not the draw.
4. **Ambient is NOT AI-gated** (`Mob.baseTick :322-331` runs regardless of
   NoAI — unlike `customServerAiStep`, shulker-slice trap 6) — the S8
   ambient rows use NoAI blazes (stationary, exact-cell sound attribution)
   and still ambient.
5. **`setCharged(false)` at goal stop vs cycle end are different surfaces**:
   `stop()` (`Blaze.java:176-179`) uncharges on target loss; the cycle's own
   step-5 branch (`:228`) uncharges deterministically — S2 drives the cycle
   (op never leaves range), so the asserted Byte(0) row is the `:228` one.
6. **Sound attribution needs static cells**: `floor(pos·8)` wire ints
   (shulker-slice trap 8) are exact only for stationary emitters at 1/8
   multiples — S8 uses NoAI blazes; the AI rows (S2/S4) assert no sounds.
7. **A CREATIVE op is NOT targetable** (`Player.canBeSeenAsEnemy` =
   `!getAbilities().invulnerable && …` — `Player.java:722-724`;
   `LivingEntity.canAttack` `:989-991`): round-1 live — the creative op
   never drew a charge and the blaze idled (stroll goal walked it: the
   round-1 S2 dump shows large horizontal deltas). The S2/S4 ops are
   SURVIVAL + fire resistance instead (trap 10).
8. **Water-sensitivity drown damage is COOLDOWN-GATED, ~1 hit per 10
   ticks — not per tick** (`LivingEntity.hurtServer :1293-1306`: while
   `damageCooldownTime > 10` and `!BYPASSES_COOLDOWN` (the tag is EMPTY —
   `unz/data/minecraft/tags/damage_type/bypasses_cooldown.json`), equal
   damage returns false; `baseTick :472-474` decrements once per tick →
   accepted hits at t0, t0+10, …). Round-1 live: exactly ONE health row
   (19.0) in a 6-tick window. S6 asserts the 10-tick cadence with a [9, 12]
   gap band (baseTick/aiStep intra-tick ordering slack).
9. **The dedicated default difficulty is EASY**
   (`DedicatedServerProperties.java:125` — harness doc; round-1 live:
   `observed_difficulty = Some(1)`), and `Player.hurtServer` scales
   `scalesWithDifficulty()` sources (`:689-701`: EASY `min(d/2+1, d)`,
   HARD `d·3/2`): `mob_attack` 6.0 → 4.0 on EASY (round-1 live: 20.0 →
   16.0). S3 pins `/difficulty normal` (the combat slices use the same
   pattern — `combat/edge_mobs_support::set_difficulty`). Damage landing
   on a NON-Player (S6's blaze) has NO scaling gate at all
   (`LivingEntity.hurtServer :1254-1330`).
10. **`minecraft:fireball` is IN the IS_FIRE tag**
    (`unz/data/minecraft/tags/damage_type/is_fire.json`) → fire resistance
    blocks the fireball's DIRECT damage, knockback AND DamageEvent at the
    `LivingEntity.hurtServer :1258-1260` gate (`IS_FIRE && FIRE_RESISTANCE`
    → false), and `SmallFireball.onHitEntity :44-47` restores the pre-hit
    fire ticks when the hurt fails. The S2/S4 FR fixture therefore makes
    the volley completely inert against the op — the asserted surfaces
    (AddEntity rows, 1018 events, wire flags, hover rise) are untouched.
11. **The melee hit KNOCKS the op back** (`dealDefaultKnockback
    :1380-1395`, `knockback(0.4, …)`; `mob_attack` ∉ `no_knockback.json`;
    round-1 live: op vel [0.218, 0.275] at the hit tick) — the op lands
    outside the melee gate (d² ≥ 4) → the ranged charge branch takes over;
    S3 asserts no op position and the re-hit floor via DamageEvent COUNTS.
12. **The op REGENERATES on its spawn saturation** (round-1 live: 16.0 →
    19.33 over 10 ticks, saturation 5 → 0) — any health-VALUE persistence
    assertion after damage is fragile; S3 uses DamageEvent counts instead
    and drops `assert_healthy`.
13. **`requiresUpdateEveryTick() = true`** (`Blaze.java:180-183`) keeps the
    running attack goal's `tick()` on EVERY server tick
    (`GoalSelector.java:142-144`) — only the goal START is parity-bounded
    (`Mob.java:791-808`), so the 60/6/6/6 intervals are exact SERVER ticks
    (round-1 S3-diag confirmed the goal machinery runs per-tick).
    `customServerAiStep` (hover) runs every server tick, OUTSIDE the parity
    gate (`Mob.java:812-813`) — the S4 band derivation is per-tick.
14. **Hover geometry needs worst-case offset margins on BOTH sides**: for
    S2 the blaze must sit > 6.391 above the op's eye line (hover OFF for
    ANY draw — pillar top y 71 vs op eyeY 65.53), and for S4 the op must
    sit > 7.391 above the blaze's rise ceiling (hover ON for ANY draw —
    op eyeY 85.53 vs blaze pillar eyeY 72.53 + rise < 76.61 boundary,
    margin 5.61 ≥ 45·0.1118 = 5.03 AT THE WIRE DISPLACEMENT RATE — the
    velocity-fixed-point rate 0.0312 would have under-sized the margin
    3.5×, round-4 lesson). The pillar/platform heights are derived from
    these bounds, not chosen; the LOS ray was checked against the
    platform volume (y ≥ 84.14 at x ≥ 23 — clear of blocks at y ≤ 84).
15. **`--attackTime` decrements BEFORE the `<= 0` check** (`Blaze.java:188`
    is the FIRST statement of `tick()`, the check at `:219` comes after) —
    the attackTime values 60/6/6/6 ARE the exact fireball/uncharge
    intervals from the charge tick (charge+60/+66/+72/+78), NOT +61/+68/
    +75/+82. Round-2 live: `t1 − charge = 60` (the +61 derivation was an
    off-by-one; corrected and re-verified).
16. **The WIRE displacement of a damped fall is `0.6·v*`, NOT `v*`**: the
    blaze's `vy·0.6` damping scales the DISPLACEMENT every tick, so the
    MoveEntity delta converges to `0.6·(−0.0784/0.412) = −0.11411`
    (−467/4096 — round-3 diag), while the stored velocity (EntityMotion)
    converges to `−0.190292`. Deriving the band from the velocity recursion
    alone missed the displacement scaling (round-3 failure: −0.114 vs the
    [−0.1915, −0.1890] band); the velocity recursion itself was confirmed
    term-for-term by the live EntityMotion sequence.
17. **The spawn-sync MoveEntity row is `[0,0,0]`** — every velocity/
    monotonicity assertion (S4 all-positive loop, S5 strict-decrease) must
    filter zero-delta rows first; the shared `track()` helper ALSO folds
    `EntityPositionSync`/`TeleportEntity` re-sends, which can repeat a
    position (round-2 live: two equal tracked rows at t26 in the S5 fall —
    fixed by accumulating from the filtered rows locally).

## Defects

UNMASK U5 (2026-12-20, pin `1f246bd`): the former "none so far" held only
while every row was summon-masked. After the unmask the 7 rows below ran
their real assertions and found genuine defect reds (stock witnesses carry
the contract; all stay red — never weakened). S5 is NOT a defect row — it is
setup-masked (ENT-edge_blaze-01, tracking window; see the UNMASK U5 section).
All classes are parent-ruling EXPAND-lane proposals flagged for validator
confirmation.

| ID | Class | Test(s) | Vanilla expectation (source) | Observed | Repro |
| --- | --- | --- | --- | --- | --- |
| BLZ-U5-1 | MISSING (parent ruling 2026-12-20; precedent U3-BEE-NBT-TAGS — unparsed NBT tag = surface absent; flagged for validator) | sc_blaze_summon_flags_wire_pairing_default_nosync_silent_and_health_controls | `Silent:1b` applied at `Entity.java:2358` → DATA_SILENT (wire 4) = true (`Entity.java:268`) | `mob_nbt_from_snbt` (`commands/handlers.rs:1026-1050`) has NO Silent slot — the tag is simply unparsed; no `Bool(true)` row at wire 4 (core.rs:207) | `shard-dwpxztjb` smolmc run |
| BLZ-U5-2 | MISSING | sc_blaze_charge_cycle_three_fireballs_1018_and_wire_flags | `BlazeAttackGoal` charge cycle 60/6/6/6/100 + 3 `SmallFireball` + levelEvent 1018 (`Blaze.java:187-255`) | no blaze attack-goal arm in the production AI match (`replication/mobs.rs:2492-2697` covers Zombie/Husk/Vindicator/IronGolem/WitherSkeleton/Wolf/Guardians/Skeleton/Creeper/Drowned/Goat/Bee); no charge `Byte(1)` in 45t | `shard-dwpxztjb` smolmc run |
| BLZ-U5-3 | MISSING | sc_blaze_melee_within_four_dos_hurt_target_six_damage | d²<4 melee → `Mob.doHurtTarget` 6.0 `mob_attack` (`Blaze.java:202-212`, `Mob.java:1494-1502`) | no blaze melee arm; no `Float(14.0)` / `DamageEvent` in 45t | `shard-dwpxztjb` smolmc run |
| BLZ-U5-4 | MISSING | sc_blaze_hover_impulse_moves_up_toward_high_target | `customServerAiStep` hover impulse `(0.3−vy)·0.3` toward a high target (`Blaze.java:111-128`) | no hover implementation; no rising MoveEntity rows in 120t | `shard-dwpxztjb` smolmc run |
| BLZ-U5-6 | MISSING | sc_blaze_water_sensitivity_deals_one_drown_damage_per_cooldown_hit | `isSensitiveToWater` (`Blaze.java:106-108`) → drown 1.0 per cooldown hit (`LivingEntity.java:3357-3361`) | blaze ignores water; zero health rows in 25t (core.rs:890) | `shard-dwpxztjb` smolmc run |
| BLZ-U5-7 | MISSING | sc_blaze_player_kill_drops_rod_and_splits_ten_xp_kill_drops_none | player-kill rod (`loot_table/entities/blaze.json`) + xpReward 10 → deterministic 7+3 orbs (`Blaze.java:42`, `ExperienceOrb.java:357-359`) | blaze loot EMPTY (`replication/mobs.rs:695 Self::Blaze => vec![]`) and no mob XP award; 0 orbs (core.rs:1051); rod leg vacuous | `shard-dwpxztjb` smolmc run |
| BLZ-U5-8 | MISSING | sc_blaze_ambient_and_hurt_sounds_positional | ambient `entity.blaze.ambient` via `Mob.baseTick` (`Mob.java:322-331`, `Blaze.java:67-69`) | no ambient-sound mechanism in production; ambient window 300t times out (phase-1 hurt sound PASSED via `sim_mob_sound`) | `shard-dwpxztjb` smolmc run |

History (pre-unmask, preserved): the table read "— none so far —" because
every row was summon-masked (D1) and never reached an assertion.

Round 1 (2026-12-16): 3/8 stock witnesses passed (S1, S7, S8); the 5
failures were ALL author-side fixture/derivation issues, traced live and
fixed (traps 7–14): creative ops are untargetable (S2/S4), EASY default
scaling (S3), damage-cooldown cadence (S6), spawn-sync zero row (S5). No
stock 26.3 behaviour contradicted a traced expectation once the fixtures
were corrected — the S1 wire-index derivation, the S4 hover fixed point
(live vy sequence matches `0.686v + 0.0098` term-for-term), the S7 loot/XP
split and the S8 positional sound attribution all passed on the first
stock run.
Round 2 (2026-12-16): 5/8 passed (S1, S3, S6, S7, S8 — the S3 difficulty
pin and the S6 cooldown-cadence derivation confirmed live); the 3
failures were author-side off-by-one/duplication issues (traps 15–17):
the charge cadence is 60/6/6/6 (decrement-before-check), the S4 all-
positive loop hit the spawn-sync zero row, and the S5 tracked path folded
a position-repeat row. No stock behaviour contradicted a source trace in
either round.
Round 3 (2026-12-16): 5/8 passed again (S1, S3, S6, S7, S8); the 3
failures were author-side (traps 16–17 + one predicate design): the S2
fireball-y needed a 1e-6 tolerance (collision-epsilon settle ~2.4e-8),
the S4 predicate returned its window before the band had rows (≥8 → ≥32),
and the S5 band was derived from the velocity recursion while the WIRE
displacement converges to 0.6·v* (diag-confirmed: EntityMotion sequence
matches the velocity recursion term-for-term; delta converges to −467).

## Oracle gaps (investigated, NOT asserted — with mechanism)

- **`HurtByTargetGoal.setAlertOthers` alert propagation** (`Blaze.java:52`):
  needs ≥ 2 blazes; a single-blaze row would only prove the negative
  vacuously. Follow-up candidate with a two-blaze fixture.
- **`MoveTowardsRestrictionGoal`** (`Blaze.java:48`): needs a restriction
  point set by spawn mechanics (patrol/home) — no deterministic command
  surface in this slice (the `edge_mobcombat_home` zombie rows cover the
  goal's retention semantics on the zombie side).
- **Goal-`stop()` uncharge on target loss** (`Blaze.java:176-179`): driving
  it requires moving the op out of the 48-block acquisition range mid-cycle
  AND out of the volley's 64-block level-event broadcast — the uncharge row
  would be indistinguishable from the cycle's own step-5 uncharge without a
  third observable; left to a follow-up with a dedicated geometry.
- **Rod drop sampled outcome** (p = 1/2, `blaze.json` `set_count uniform(0,1)`):
  the row constrains every OBSERVED stack to 1 and asserts the
  `killed_by_player` gate negatively; it never claims the draw (AUTHORING
  randomness rule).

## Not yet covered (investigated or known, no test)

- Blaze attributes 6.0/0.23/48/10xp — `attr_base_rows`/`attributes_matrix`
  (dedup).
- Blaze-owned fireball impact damage/ignite — `combat/edge_mobcfg_hostiles.rs::
  blaze_small_fireball_easy` (dedup); this slice asserts only the volley's
  AddEntity/1018/wire surfaces.
- Snowball-vs-blaze 3 damage — `projectiles_deep.rs:391-430` (dedup,
  fixture-masked twin).
- BLAZE_BURN sound (`Blaze.java:93-95`), LARGE_SMOKE particles (`:97-99`),
  `getLightLevelDependentMagicValue` (`:82-84`), `isOnFire()` visual
  (`:131-133`) — CLIENT-side-gated; `unz/` has no client package (rule-based
  exclusion, precise mechanism wording above).
- BLAZE_SHOOT (`SoundEvents.java:203`) — no server-side caller in the blaze
  path (the ranged branch uses levelEvent 1018, `Blaze.java:235`).
- Pathfinding maluses WATER/LAVA/FIRE (`Blaze.java:38-41`) — navigation-
  internal, no wire surface (attribute-modifier sync gap, shulker-slice
  trap 4).
- `fireImmune()` (`EntityTypes.java:177`) lava immunity — already covered by
  `attributes_matrix::fire_immune_blaze_takes_no_lava_damage` (dedup).
- Gate-1 review follow-up (automated non-author review, 2026-12-16, recorded
  not changed): S8's pitch band `[0.8, 1.2)` is marginally wider than source
  `(0.8, 1.2)` (`LivingEntity.java:2457-2458`, open interval) — harmless
  (loose ≠ weakened); tightening is an assertion change requiring a re-run,
  deferred.

## Negative / mutation validation evidence

**Form: EXPECTATION-CONSTANT (§8.4).** The stock 26.3 jar is read-only and
blaze cannot be summoned on the SmolMC side (uniform D1 mask), so the
mutation inverts an expected-value constant in the test file of a THROWAWAY
isolated copy (`${VL_WORK_DIR:-/tmp/vl-work}/ent-blaze-mut`, rsync-seeded from the author
copy, removed after the run — the author copy is never mutated).

- **Target mutation**: S1 silent positive control —
  `Some(MetaValue::Bool(true))` → `Some(MetaValue::Bool(false))`
  (core.rs:206; anchor verified unique). Plausible wrong implementation:
  summon NBT `Silent` ignored (DATA_SILENT stays default false).
- **Result (run 2, final bytes)**: target witness FAILED rc=101 at the
  ASSERTION level — `left: Some(Bool(true))` / `right: Some(Bool(false))`
  (exact wire values, core.rs:204) — **KILLED**; companion control
  `stock_blaze_melee_within_four_dos_hurt_target_six_damage` (unaffected
  scenario) PASSED rc=0 — the kill is mutation-specific, not
  environmental. Logs: `mut-control.log`, `mut-target.log`,
  `mut-companion.log`. Pre-mutation core sha256 `5d003f17…f11c0c1`
  (== the author copy's delivered hash), post-mutation `a8d0f9eb…d07b`
  (throwaway only).
- **Run 1 (INCONCLUSIVE, preserved)**: the first run's target AND
  companion both failed at COMPILE time — `staging/entities/mutate.sh`
  used an unanchored `rsync --exclude target/`, which also excluded the
  vendored `cc-1.10.0/src/target/` module directory (E0583). Fixed with
  root-anchored `--exclude /target/`; logs preserved as
  `mut-{control,target,companion}-run1-rsync-bug.log`. This is an
  author-side tooling defect, not a parity signal.

## Gate evidence

All runs from the isolated copy `${VL_WORK_DIR:-/tmp/vl-work}/ent-blaze` (base main @
`069765c`), local build lock held throughout.
Logs preserved under local log directory (every round, never
overwritten).

- **Gate 2 — SmolMC self-check** (no VL_REFERENCE_ROOT, no `--ignored`):
  final round 5 = **1 passed** (the slice self-check test) / **8 failed
  uniformly** with the D1 `commands.summon.failed` mask
  (`edge_spawn_support.rs:356`) / 8 ignored / rc = **101** —
  `gate2-smolmc-round5.log`. Blaze is NOT in `MobKind`, so every smolmc
  variant fails at the summon step BEFORE any expectation is reached
  (the accepted shulker/enderman pattern); the uniform mask is the
  designed red, not a product defect. Rounds 1–5 identical in shape
  (1/8/8 each round — the smolmc side never reaches the changed
  assertions; the round-2..5 changes are stock-side only).
- **Gate 3 — stock 26.3 witnesses** (`--ignored --test-threads=1`,
  `VL_REFERENCE_ROOT=<repo-root>`, world
  `smolmc-flat`): final round 5 = **8 passed / 0 failed** / rc =
  **0** — `gate3-stock-round5.log` (195.82 s). Single-threaded stock
  runs only (≤ 1 stock thread at all times; no external stock activity).
  Progression across rounds (each failure diagnosed live, fixed,
  re-run; no expectation was ever weakened to make a run pass):
  round 1: 3/8 (`gate3-stock-round1.log`), round 2: 5/8
  (`gate3-stock-round2.log`), round 3: 5/8 (`gate3-stock-round3.log`),
  round 4: 7/8 (`gate3-stock-round4.log`), round 5: 8/8. All round 1–4
  failures were author-side fixture/derivation issues (traps 7–17);
  diagnostics used temporary in-copy diag tests
  (`diag-s3-full.log`, `diag-s5-fall.log`), removed before staging.
- **Gate 4 — mutation control**: see the section above (final).

### U5 unmask gate evidence (2026-12-20, pin `1f246bd`, copy `ent-unmask-u5`)

The round-1..5 numbers above are the ORIGINAL slice history (base `069765c`,
masked era) — preserved, not deleted. Current U5 gates (evidence dir
`.agent-state/agent/runs/unmask-u5-gates/`; toolchain rustc 1.99.1 pinned,
rustfmt 1.10.0-stable — ledger ruling: toolchain binary authoritative):

- **gate-1**: `rustfmt --edition 2024 --check` clean on both edited files;
  `cargo check -p smolmc-sessions --tests` 0 errors, 0 blaze-file warnings
  (the mobs.rs:2408 unused-doc warning is pre-existing). Format-only proof:
  non-comment diff = the S5 gate fn/call + `Backend` import ONLY; assert
  parity core 45/45, support 11/11.
- **stock-first** (`shard-git27tft`): 8/8 exact witnesses `1 passed` each,
  rc=0, threads=1, 200.13 s — on BASE bytes (pre-edit).
- **SmolMC FINAL bytes** (`shard-dwpxztjb`): 0 passed / 8 failed / 8
  ignored, rc=101, threads=1 — 7 genuine defect reds (BLZ-U5-1..8 below) +
  S5 re-masked (ENT-edge_blaze-01, clean SETUP MASK panic @ support.rs:238).
  The pre-gate run (`shard-9oyzfz73`, rc=101, same 8/0/8 shape) is preserved
  as lineage (S5 there failed with the raw AddEntity harness panic; the gate
  replaced it with the documented SETUP MASK — no assertion change).
- **stock FINAL bytes** (`shard-wmaufek0`): 8/8, rc=0, threads=1, 221.65 s —
  overlay hashes == final file hashes (core af0b18b7…, support b6625ab1…).
- **gate-4**: NOT PERFORMED by task design (pre-existing stock-backed law
  rows; the stock witnesses carry the contract).

## Harness issues and requests

- No shared-harness patch was applied; the slice reuses the established
  `edge_drops_support` → … → `edge_tax_monsters_ranged_shulker_guardian_
  support` chain (`dual!`, `cmd`, `op_player`, `place`, `summon`,
  `await_event`, `steps`, `meta*`, `byte_reports`, `sounds_named`,
  `level_events`, `added`, `removed_at`, `track`, `damage_type_id`,
  `set_creative`, `IDX_HEALTH`, `DATA_8`, `OP_FAR`) plus area-local
  `entity_sounds` (positional attribution), `item_stacks` (NUMERIC item
  identity), `damage_by` and `move_delta_rows`.
