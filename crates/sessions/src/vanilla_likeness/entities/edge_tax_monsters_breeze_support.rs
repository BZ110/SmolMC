//! `edge_tax_monsters_breeze` support — the BREEZE slice
//! (`entities::edge_tax_monsters_breeze_*`).
//! Status: AWAITING VALIDATION (every case; the stock witnesses carry the
//! contract — SmolMC cannot create a breeze at all, see the mask inventory
//! below).
//!
//! All paths are relative to `unz/net/minecraft/` (and `unz/data/` for tags,
//! damage types and loot tables) unless marked `unz/data`. This module holds
//! ONLY helpers, constants and the wire/mask/RNG inventories; every scenario
//! lives in `edge_tax_monsters_breeze_core.rs` with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! This module chains `edge_tax_monsters_blaze_support::*`, which chains
//! `edge_tax_monsters_ranged_shulker_guardian_support::*`, which chains
//! `edge_tax_golem_support::*`, which chains `edge_tax_equine_support::*` →
//! `edge_tame2_support::*` → `edge_breed_support::*` → `edge_drops_support::*`
//! (the same chain the other tax families use). Available from the chain:
//! `dual!` (one SmolMC test + one `#[ignore]`d stock witness per scenario),
//! `op_player`, `cmd`, `steps`, `await_event`, `await_event_bulk`,
//! `bulk_steps`, `meta`, `meta_reports`, `meta_bool`, `meta_byte`, `meta_int`,
//! `meta_float`, `byte_reports`, `int_reports`, `bools`, `direction_reports`,
//! `sounds_named`, `level_events`, `event_codes`, `has_event`, `added`,
//! `removed_at`, `track`, `view_pos`, `pos_of`, `set_creative`,
//! `damage_type_id`, `IDX_HEALTH` (9), `DATA_8`, `DELTA`, `LP`. Scenario
//! files import `edge_spawn_support::summon` directly (the `{id, uuid, tick,
//! feedback, events}` form the tax files use).
//!
//! # Wire-index inventory (BREEZE)
//!
//! `SynchedEntityData.defineId` (`network/syncher/SynchedEntityData.java
//! :31,41-53`) assigns the wire id through `ClassTreeIdRegistry.define`
//! (`util/ClassTreeIdRegistry.java:37-43`): `id = lastId(class chain) + 1`,
//! cached per DEFINING class; the order inside one class is the STATIC FIELD
//! DECLARATION order. The chain inventory (re-verified from source
//! 2026-12-16, matching the `edge_tax_monsters_blaze` /
//! `edge_tax_monsters_ranged_shulker_guardian` / `edge_tax_golem_support` /
//! `edge_tax_monsters_ranged_enderman_support` inventories): Entity 0-7
//! (`Entity.java:257,265-271` — SHARED_FLAGS 0, AIR_SUPPLY 1, CUSTOM_NAME 2,
//! CUSTOM_NAME_VISIBLE 3, SILENT **4**, NO_GRAVITY 5, POSE **6**,
//! TICKS_FROZEN 7), LivingEntity 8-14 (flags 8, HEALTH **9**, particles 10,
//! ambience 11, arrow 12, stinger 13, sleeping 14 — `LivingEntity.java
//! :184-190`), Mob 15 (`Mob.java:103,308-310`, the single `DATA_MOB_FLAGS_ID`).
//! `PathfinderMob` and `Monster` define NO synched data (whole-file greps:
//! `defineId` count 0 — blaze-slice verification).
//!
//! BREEZE — `Breeze` defines NO `defineSynchedData` override of its own
//! (whole-file grep 2026-12-16: 0 `defineId` hits in
//! `world/entity/monster/breeze/Breeze.java`), so the breeze accessor space
//! ENDS at the Mob chain: indices 0-15, and index 16+ must NEVER appear on a
//! breeze (B1 asserts exactly that negative with the health/silent/pose rows
//! as the positive controls). The live breeze wire surfaces are therefore:
//!
//! - `DATA_POSE` **6** (`Entity.java:270`, `EntityDataSerializers.POSE`; the
//!   harness decodes it as `MetaValue::Pose(i32)` — the Pose enum id,
//!   `world/entity/Pose.java:13`: STANDING 0, LONG_JUMPING 6, SLIDING 15,
//!   SHOOTING 16, INHALING 17). Default STANDING (0) is the synced default
//!   (`Entity.java:344`), so pairing syncs NOTHING at 6 until a behavior sets
//!   another pose (B1's negative control) — `BreezeAi.SlideToTargetSink.start`
//!   (`BreezeAi.java:82-86`), `Shoot.start/stop` (`Shoot.java:52,60`),
//!   `LongJump.start/tick/stop` (`LongJump.java:108,137,143,155`). The
//!   `onSyncedDataUpdated` ANIMATION handler is client-gated
//!   (`Breeze.java:92` `isClientSide()`) — only the accessor value is
//!   server-observable.
//! - `DATA_HEALTH` **9** = 30.0 fresh (`Breeze.createAttributes` MAX_HEALTH
//!   30.0, `Breeze.java:66`; fresh constructor health = max,
//!   `LivingEntity.java:292`).
//! - `DATA_SILENT` **4** (summon-NBT control, `Entity.java:2358`).
//!
//! # SmolMC mask inventory (why every row is red on SmolMC by design)
//!
//! - `Service::spawn_mob` (`crates/sessions/src/lib.rs`) resolves the kind
//!   through `replication::mobs::MobKind::from_name`
//!   (`replication/mobs.rs:53-64`, re-verified 2026-12-16): ONLY `cow`,
//!   `pig`, `sheep`, `zombie`, `skeleton`, `creeper`. `breeze` →
//!   `ControlError::InvalidRequest` → `fixture_mob` panics
//!   `MISSING FUNCTIONALITY`.
//! - `/summon minecraft:breeze ...` → `commands/handlers.rs` `summon`:
//!   `summoned()` returns None for the path (`:854-877` — only tnt,
//!   lightning_bolt, snowball, egg, ender_pearl, arrow), then
//!   `MobKind::from_name` is None → `Err(CommandError::new(
//!   "commands.summon.failed"))`. The support `cmd()` helper requires the
//!   vanilla `commands.summon.success` reply, so the SmolMC side of every
//!   scenario fails at the summon precondition with the MISSING FUNCTIONALITY
//!   message (the accepted D1 pattern; stock carries the contract).
//!
//! # Sound routing inventory (the binding constraint for B6)
//!
//! - `Entity.playSound(sound, vol, pitch)` (`Entity.java:1604-1608`) →
//!   `level().playSound(null, getX/Y/Z, ...)` → `playSeededSound`
//!   (`ServerLevel.java:1117-1129`) → `ClientboundSoundPacket` = `Cb::Sound`
//!   with `floor(pos·8)` wire ints (shulker-slice trap 8). Gated on
//!   `!isSilent()`. Breeze users: BREEZE_INHALE (`Shoot.java:55` 1.0/1.0),
//!   BREEZE_SHOOT (`Shoot.java:80` 1.5/1.0), BREEZE_JUMP
//!   (`LongJump.java:136`), BREEZE_LAND (`LongJump.java:142` +
//!   `Breeze.causeFallDamage :273-279`), BREEZE_SLIDE
//!   (`BreezeAi.java:84` via `playSound(sound)` → 1.0/1.0
//!   `Entity.java:1611-1615`), BREEZE_DEATH (`Breeze.java:203-205` via
//!   `LivingEntity.java:1334` `makeSound`), BREEZE_HURT
//!   (`Breeze.java:208-210` via `LivingEntity.java:1558`) — death/hurt take
//!   `getVoicePitch()` jitter ∈ [0.8, 1.2) (shulker-slice trap 8).
//! - `level().playSound(null, sourceEntity, ...)` (`Level.java:388-394`) →
//!   `ServerLevel.playSeededSound(except, sourceEntity, ...)`
//!   (`ServerLevel.java:1131-1143`) → `ClientboundSoundEntityPacket` =
//!   `Cb::SoundEntity` (entity id anchor, NO x/y/z — the frog-slice
//!   `edge_tax_amphibian_frog.rs:282-303` pattern, live-verified on stock).
//!   Breeze users: BREEZE_CHARGE (`LongJump.java:109` HOSTILE 1.0/1.0),
//!   BREEZE_DEFLECT (`Breeze.java:60-63` deflect lambda, HOSTILE 1.0/1.0 —
//!   `Monster.getSoundSource` = HOSTILE, `Monster.java:37-40`; SoundSource
//!   enum `sounds/SoundSource.java:5` HOSTILE = 5).
//! - `Level.playLocalSound(Entity, ...)` (`Level.java:400-402`) is EMPTY
//!   server-side — the suite's established reading (precedent:
//!   `entities/edge_breed_transform.rs:94,837-841` zombie-villager cure
//!   sound; `combat/edge_targets_stands.rs:22` armor-stand wobble).
//!   CONSEQUENCE: BREEZE_WHIRL (`Breeze.playWhirlSound :190-195`) and the
//!   whole breeze AMBIENT surface — BREEZE_IDLE_GROUND / BREEZE_IDLE_AIR
//!   (`Breeze.getAmbientSound :213-215` + the `playAmbientSound :184-188`
//!   override's target/onGround suppression dichotomy, incl. the
//!   `Mob.baseTick :322-331` `nextInt(1000) < ambientSoundTime++` cadence) —
//!   route through `playLocalSound` and produce NO server packet. They are
//!   EXCLUSIONS with precise mechanism wording, not missing tests.
//!
//! # RNG surfaces and the asserted invariants
//!
//! - `Shoot` aim noise (`Shoot.java:79` → `Projectile.getMovementToShoot
//!   :169-171`: `(dir).normalize().add(triangle(0, 0.0172275·uncertainty))
//!   .scale(pow)`; `RandomSource.triangle` ∈ (−σ, +σ) per component,
//!   σ = 0.0172275·|uncertainty| (`RandomSource.triangle:62-64`)): NORMAL
//!   is id 2 (`Difficulty.java:14`) → uncertainty `5 − 2·4 = −3` →
//!   σ = 0.0517/component → noise norm < σ·√3 = 0.0895 → |v| ≈
//!   0.7·(1±0.0895) ≈ (0.637, 0.763) ⊂ the asserted band (0.62, 0.78)
//!   before LpVec3 quantisation (±LP·√3; round-3 stock: |v| = 0.6782).
//!   B2/B3 assert the
//!   BOUND only, never a direction (the same non-determinism note as the
//!   blaze-slice fireball rows). NO geometric hit guarantee: with the ·3
//!   factor the NORMAL deviation angle reaches ≈ 5.7° → a lateral miss at
//!   14 blocks is possible (round-8 stock: a missed charge's ground
//!   explosion); B3 awaits the first DamageEvent in a bounded window and
//!   anchors the explosion row to the op-anchored one.
//! - `Shoot` cadence is PURE arithmetic (no RNG): `Behavior` timeout
//!   (`Behavior.java:25-27,47-53`: min = max = 20 → endTimestamp = start+20;
//!   `timedOut` strict `>` `:81-83`) + `MemorySlot` ttl semantics
//!   (`ai/memory/MemorySlot.java:17-25`: ttl N set at tick T clears at the
//!   first forget-outdated tick with ttl ≤ 0 = T+N+1, because
//!   `Brain.tick :455-460` runs forget BEFORE behaviors): BREEZE_SHOOT_
//!   CHARGING ttl 15 (`Shoot.java:54`) → fire at start+**16**; behavior
//!   timeout 20 → stop at start+**21**. Exact, asserted.
//! - `LongJump` inhale→jump: BREEZE_JUMP_INHALING ttl 10
//!   (`LongJump.java:105`) → jump at charge+**11** (same MemorySlot
//!   arithmetic + `isFinishedInhaling :163-165` checked in
//!   `LongJump.tick :122`). Exact, asserted (B4). The jump VECTOR is RNG
//!   (shuffled angles {40,55,60,75,80} `:46,216`, `maxJumpVelocity =
//!   0.058333334·FOLLOW_RANGE(24) = 1.4` `:44,227`; `LongJumpUtil` NOT in
//!   unz — only the upward invariant is asserted: every allowed angle is
//!   40-80° → vy > 0 for a same-plane target, a physics invariant).
//! - `REVERSE.deflect` (`ProjectileDeflection.java:13-19`):
//!   `setDeltaMovement(motion·(−power·0.5))` — with power (1,1,1) the
//!   velocity law is EXACT; only the yRot gets `170 + rand·20` (cosmetic,
//!   never asserted). The pre-deflect state accumulates per tick via
//!   `applyGravity` (−0.03, `Entity.java:1642-1648` +
//!   `ThrowableProjectile.getDefaultGravity 0.03`) and `applyInertia` ·0.99
//!   (`ThrowableProjectile.getAirDrag 0.99`), so B6 asserts the
//!   tick-independent pair relation post == prev·(−0.5) over consecutive
//!   `Cb::EntityMotion` rows (a constant post-deflect value would depend on
//!   the hit tick). Round-1 stock: an INSIDE-box snowball spawn's raycast
//!   never registered — B6 approaches from outside (z 12.5 → box edge 10.8).
//! - `Mob.baseTick` ambient cadence (`Mob.java:322-331`:
//!   `random.nextInt(1000) < ambientSoundTime++`, interval 80 `:313-315`) —
//!   IRRELEVANT for breeze: `Breeze.playAmbientSound :184-188` routes to the
//!   EMPTY `playLocalSound` (see the sound routing inventory). No ambient
//!   window constant is used by this slice.
//! - XP (`Breeze.java:73` `xpReward = 10`): player kill →
//!   `LivingEntity.dropExperience` (`:1663-1667`: `lastHurtByPlayerMemoryTime
//!   > 0` + `shouldDropExperience` + MOB_DROPS) → `ExperienceOrb.award(level,
//!   pos, 10)` → `awardWithDirection` (`ExperienceOrb.java:210-220`) splits
//!   DETERMINISTICALLY via `getExperienceValue` (`:357-359`):
//!   `getExperienceValue(10) = 7` (10 ≥ 7, < 17), then
//!   `getExperienceValue(3) = 3` → EXACTLY two orbs, values 7 then 3 (no
//!   merge target exists at a fresh kill position — `tryMergeToExisting
//!   :222-235` needs a pre-existing orb in a 1×1×1 box). Orb motion is RNG
//!   (`ExperienceOrb.java:56-63`) — positions never asserted. `/kill` has no
//!   killer → the gate fails → no orbs.
//! - Loot (`unz/data/minecraft/loot_table/entities/breeze.json`): ONE pool,
//!   condition `minecraft:killed_by_player`, rolls 1, entry `breeze_rod`
//!   `set_count uniform(1,2)` + `enchanted_count_increase` looting
//!   uniform(1,2). RUNTIME drop behavior is ALREADY COVERED by
//!   `entities/edge_loot2_scenarios.rs::sc_breeze_gate` (the /kill gate pair
//!   + the looting floor) and the static row by
//!   `entities/edge_loot2_rows.rs:244` — this slice asserts ONLY the XP/orb
//!   and death-sound surface (B7), never the rod.
//! - Wind-charge impact (B3): `AbstractWindCharge.onHitEntity :70-99` —
//!   `damageSources().windCharge(this, owner)` + `hurtServer(1.0F)` +
//!   `explode(position)`; `wind_charge` ∉ the NO_KNOCKBACK tag
//!   (`unz/data/minecraft/tags/damage_type/no_knockback.json`) →
//!   `LivingEntity.hurtServer :1326-1327` `dealDefaultKnockback` applies
//!   (knockback 0.4 `:1380-1400`); the projectile's OWN `push()` is EMPTY
//!   (`:102`) — no direct projectile push. Explosion
//!   (`BreezeWindCharge.explode :26-28`, RADIUS 3.0):
//!   `SimpleExplosionDamageCalculator(true, false, empty, immuneBlocks)` —
//!   `shouldDamageEntity` FALSE → NO explosion entity damage (exactly ONE
//!   DamageEvent total), `getKnockbackMultiplier` = super default 1.0
//!   (`ExplosionDamageCalculator.java:24-26`) → `pushFromExplosion`
//!   knockback (`ServerExplosion.java:189-211`); `TRIGGER` interaction →
//!   `TRIGGER_BLOCK` (`ServerLevel.java:1294-1296`) → `interactsWithBlocks`
//!   true (`ServerExplosion.java:305-307`) → the wire observable is
//!   `ClientboundExplodePacket` (`ServerLevel.java:1305-1315`: center,
//!   radius, blockCount, playerKnockback, particle, sound holder
//!   `entity.breeze.wind_burst`, sound flag `!source.isSilent()` = true);
//!   radius 3.0 ≥ 2.0 && interacts → LARGE particle `gust_emitter_large`
//!   (`ServerExplosion.isSmall :351` + `ServerLevel.java:1305`). The
//!   BLOCK-DESTRUCTION outcome is UNTRACEABLE (see exclusions).
//!
//! # Exclusions (traced, with reasons)
//!
//! - BREEZE_WHIRL + BREEZE_IDLE_GROUND/IDLE_AIR + the ambient
//!   target/onGround suppression dichotomy: `playLocalSound` is EMPTY
//!   server-side (`Level.java:400-402`; suite precedent
//!   `edge_breed_transform.rs:94,837-841`, `edge_targets_stands.rs:22`) —
//!   no server packet exists; the sounds are client-synthesised. NOT
//!   assertable by rule.
//! - Wind-charge explosion BLOCK interaction: `TRIGGER_BLOCK` →
//!   `interactWithBlocks` runs (`ServerExplosion.java:274-277`) but the
//!   default `Block.onExplosionHit` body is ABSENT from this unz (Block.java
//!   is truncated at 642 lines — no `onExplosionHit`/`wasExploded` caller
//!   chain for the default case) → the destroyed-block outcome cannot be
//!   derived; NO scenario asserts any block-state surface (the
//!   `canTriggerBlocks :338-341` MOB_GRIEFING gate is noted for context
//!   only — no `/gamerule` step exists in this slice). Open
//!   question Q1 (area doc).
//! - `Breeze.onSyncedDataUpdated` animation starts (`Breeze.java:91-109`):
//!   `isClientSide()`-gated — client-only by rule (no client package in
//!   unz). Only the POSE accessor value itself is asserted (B1/B2/B4).
//! - All breeze PARTICLES (`Breeze.java:126-181` ground/jump-trail/idle
//!   particles, `emitGroundParticles` etc.): `level().addParticle` is
//!   client-facing (`Level.java:407-410` empty on the server path — no
//!   particle packet exists for entity-added particles).
//! - Attributes (30.0 max health / 3.0 attack / 24 follow / 0.63 speed,
//!   `Breeze.java:65-67`): existing coverage `entities/attr_base_rows.rs`
//!   (breeze row `:1592+`) + `entities/attributes_matrix.rs` —
//!   deduplicated. This slice uses 30.0 only as the fresh-health wire value.
//! - Breeze + breeze_wind_charge synched-metadata SPEC rows (tracking
//!   range/update interval): `entities/edge_sync2_rows.rs:243,255` —
//!   deduplicated.
//! - Player-punch deflection of a resting breeze_wind_charge along the
//!   attacker's look (AIM_DEFLECT) + the `wind_charge` 5-tick deflection
//!   grace: `combat/edge_targets_special.rs:485`
//!   (`punch_deflects_breeze_wind_charge_along_look`) +
//!   `wind_charge_grace(3/4)` (`:154-200`) — deduplicated. B6 adds ONLY the
//!   breeze-MOB `deflection()` override path (PROJECTILE_DEFLECTION +
//!   REVERSE + BREEZE_DEFLECT sound), which no existing row exercises.
//! - Wind-charge MOTION rows: `entities/edge_proj3_smolmc.rs:1343` —
//!   deduplicated; B2 asserts only the AddEntity spawn cell/velocity bound.
//! - `Breeze.canAttack` player/iron-golem gate (`:244-246`),
//!   `isInvulnerableTo` breeze-source immunity (`:263-265`),
//!   `withinInnerCircleRange` (`:225-229`), `ShootWhenStuck`
//!   (`ShootWhenStuck.java:17-27` — needs passenger/water/levitation state
//!   with no deterministic command surface in this slice), the FIGHT/IDLE
//!   activity transitions themselves (brain-internal, no wire surface
//!   beyond the pose rows), `Slide`/`SlideToTargetSink` walk targets
//!   (RNG `DefaultRandomPos.getPosAway` / `randomPointBehindTarget`
//!   Gaussian — no exact observable without asserting the draw): no row.
//! - `BreezeAttackEntitySensor` (`ai/sensing/BreezeAttackEntitySensor.java
//!   :22-31`): NEAREST_ATTACKABLE memory is brain-internal (no wire
//!   surface); its observable consequence (targeting) is exercised
//!   indirectly by B2-B4's acquisition.
//! - Pathfinding maluses (`Breeze.java:71-72`: ON_TOP_OF_TRAPDOOR/FIRE
//!   −1.0): navigation-internal costs with no wire surface (shulker-slice
//!   trap 4 applies — attribute modifiers have no on-change sync).

use crate::vanilla_likeness::harness::packets::MetaValue;

pub(super) use super::edge_tax_monsters_blaze_support::*;

// ---------------------------------------------------------------------------
// Wire indices and derived constants (derivations in the module header)
// ---------------------------------------------------------------------------

/// `Entity.DATA_POSE` — wire 6 (`Entity.java:270`, declaration order
/// `:257,265-271`); `MetaValue::Pose(i32)` = the Pose enum id.
pub(super) const IDX_POSE: u8 = 6;
/// Pose ids (`world/entity/Pose.java:13`).
pub(super) const POSE_STANDING: i32 = 0;
pub(super) const POSE_LONG_JUMPING: i32 = 6;
pub(super) const POSE_SLIDING: i32 = 15;
pub(super) const POSE_SHOOTING: i32 = 16;
pub(super) const POSE_INHALING: i32 = 17;
/// `Mob.DATA_MOB_FLAGS_ID` — wire 15, the LAST index of the breeze chain
/// (`Mob.java:103,308-310`; Breeze defines no further accessor).
pub(super) const IDX_MOB_FLAGS: u8 = 15;
/// `Entity.DATA_SILENT_ID` — wire 4 (declaration order `Entity.java:268`;
/// read from summon NBT at `Entity.java:2358`) — the B1 positive control.
pub(super) const IDX_SILENT: u8 = 4;
/// `Breeze.createAttributes` MAX_HEALTH 30.0 (`Breeze.java:66`) — the fresh
/// health wire value (constructor sets health to max, `LivingEntity.java:292`).
pub(super) const BREEZE_MAX_HEALTH: f32 = 30.0;
/// `Breeze` constructor `xpReward = 10` (`Breeze.java:73`, overriding
/// `Monster.java:34`'s 5).
pub(super) const BREEZE_XP_REWARD: i32 = 10;
/// FOLLOW_RANGE 24.0 (`Breeze.java:66`) — the LongJump aggro bound
/// (`LongJump.java:189-191`) and the B1 far-op distance control (op 60
/// blocks out).
pub(super) const BREEZE_FOLLOW_RANGE: f64 = 24.0;
/// Breeze bounding-box height 1.77 (`EntityTypes.java:180`
/// `sized(0.6F, 1.77F)`).
pub(super) const BREEZE_HEIGHT: f64 = 1.77;
/// `Breeze.getFiringYPosition` offset (`Breeze.java:258-260`):
/// `bbHeight/2 + 0.30000001192092896` = 1.185000011920929.
pub(super) const FIRING_Y_OFFSET: f64 = 1.77 / 2.0 + 0.30000001192092896;
/// `Shoot` fire delay: BREEZE_SHOOT_CHARGING ttl 15 (`Shoot.java:54`) clears
/// at start+16 (MemorySlot arithmetic — header derivation); exact.
pub(super) const SHOOT_FIRE_DELAY: u64 = 16;
/// `Shoot` stop delay: behavior timeout 20 (`Shoot.java:25-27` →
/// `Behavior.java:47-53` endTimestamp = start+20; `timedOut` strict `>`
/// `:81-83`) → stop at start+21; exact.
pub(super) const SHOOT_STOP_DELAY: u64 = 21;
/// `LongJump` inhale→jump delay: BREEZE_JUMP_INHALING ttl 10
/// (`LongJump.java:105`) → jump at charge+11; exact.
pub(super) const JUMP_DELAY: u64 = 11;
/// `Shoot` range: `distanceSqr < 256.0` (`Shoot.java:21,85-89`).
pub(super) const SHOOT_RANGE_SQ: f64 = 256.0;
/// Wind-charge launch power (`Shoot.java:79` `0.7F`) and the NORMAL-difficulty
/// aim-noise bound (`getMovementToShoot :170` triangle spread
/// σ = 0.0172275·|−3| = 0.0517/component → norm < σ·√3 = 0.0895 → |v| band
/// below; EASY (id 1 → uncertainty 1) ⊂ band, PEACEFUL (id 0 → uncertainty
/// 5) outside it).
pub(super) const WIND_CHARGE_POWER: f64 = 0.7;
pub(super) const WIND_CHARGE_VEL_MIN: f64 = 0.62;
pub(super) const WIND_CHARGE_VEL_MAX: f64 = 0.78;
/// `AbstractWindCharge.onHitEntity` direct damage 1.0
/// (`:93` `hurtServer(serverLevel, source, 1.0F)`); difficulty-invariant at
/// 1.0 on EASY/NORMAL (`Player.java:689-701`: EASY `min(1/2+1, 1) = 1`).
pub(super) const WIND_CHARGE_DAMAGE: f32 = 1.0;
/// `BreezeWindCharge` explosion radius 3.0 (`BreezeWindCharge.java:15,27`).
pub(super) const WIND_CHARGE_EXPLOSION_RADIUS: f32 = 3.0;
/// `SoundSource.HOSTILE` id (`sounds/SoundSource.java:5`).
pub(super) const SOUND_SOURCE_HOSTILE: i32 = 5;
/// `causeFallDamage` land-sound threshold: `fallDistance > 3.0`
/// (`Breeze.java:273-279`); NO fall damage — `minecraft:breeze` is in
/// `fall_damage_immune.json:20` → `calculateFallDamage` 0
/// (`LivingEntity.java:1962-1965`).
pub(super) const FALL_SOUND_THRESHOLD: f64 = 3.0;

// ---------------------------------------------------------------------------
// Cells (floor level y = 64 on smolmc-flat, grass at y = 63)
// ---------------------------------------------------------------------------

/// The shared breeze cell (B1/B2/B3/B4/B5/B6).
pub(super) const BREEZE_CELL: [f64; 3] = [10.5, 64.0, 10.5];
/// B1 far observer — 60 blocks east: OUTSIDE FOLLOW_RANGE 24 (the brain has
/// no target even without NoAI) and outside the 16-block sound range.
pub(super) const OP_FAR: [f64; 3] = [70.5, 64.0, 10.5];
/// B2/B3/B4 observer — 14 blocks east of BREEZE_CELL: d² = 196 < 256
/// (Shoot range) and d = 14 > 4 (LongJump `tooCloseForJump`).
pub(super) const OP_VOLLEY: [f64; 3] = [24.5, 64.0, 10.5];
/// B5 fall cells: summon 3.5 and 7.5 blocks above the floor (falls of 3.5
/// and 7.5 — both > 3.0 so the sound gate fires; NO damage at either
/// height — FALL_DAMAGE_IMMUNE tag; the 0.5 margin keeps the sound-gate
/// boundary safe against the ±0.1 fall-distance accumulation wobble).
pub(super) const BREEZE_FALL_3: [f64; 3] = [10.5, 67.5, 10.5];
pub(super) const BREEZE_FALL_7: [f64; 3] = [10.5, 71.5, 10.5];
/// B6 snowball cell — OUTSIDE the breeze box (z 12.5 vs the box edge 10.8)
/// with Motion (0,0,−0.3): the first-tick raycast crosses the box boundary
/// from OUTSIDE (~tick 6) — the round-1 stock evidence showed an
/// INSIDE-spawned snowball's raycast never registers (no deflection within
/// 10 ticks), so the approach fixture is the hit-guaranteed form.
pub(super) const SNOWBALL_APPROACH: [f64; 3] = [10.5, 65.0, 12.5];
/// B7 kill cell + observer 5 blocks east (death sound vol 1, range 16).
pub(super) const BREEZE_KILL_CELL: [f64; 3] = [10.5, 64.0, 30.5];
pub(super) const OP_KILL: [f64; 3] = [15.5, 64.0, 30.5];

// ---------------------------------------------------------------------------
// Self-check
// ---------------------------------------------------------------------------

/// Test-local identity control for the slice: the constants the rows rely on
/// must be pairwise distinct and match the derivations (the blaze-slice
/// self-check pattern).
#[test]
fn edge_tax_monsters_breeze_support_self_check() {
    // The fresh health value must differ from the LivingEntity default the
    // pairing compares against (Breeze.java:66 MAX_HEALTH 30.0 vs the
    // 20.0-class default the blaze slice live-proved syncs as a row).
    assert!(
        (BREEZE_MAX_HEALTH - 30.0).abs() < 1e-6,
        "breeze max health is 30.0, got {BREEZE_MAX_HEALTH}"
    );
    assert_ne!(BREEZE_MAX_HEALTH, 20.0, "30.0 != the 20.0 default class");
    // The asserted wire indices must be distinct accessors.
    assert_ne!(IDX_POSE, IDX_HEALTH, "pose(6) != health(9)");
    assert_ne!(IDX_POSE, IDX_SILENT, "pose(6) != silent(4)");
    assert_ne!(IDX_HEALTH, IDX_SILENT, "health(9) != silent(4)");
    assert!(IDX_MOB_FLAGS < 16, "the breeze chain ends at Mob 15");
    // The five asserted pose ids must be pairwise distinct (Pose.java:13).
    let poses = [
        POSE_STANDING,
        POSE_LONG_JUMPING,
        POSE_SLIDING,
        POSE_SHOOTING,
        POSE_INHALING,
    ];
    for (i, a) in poses.iter().enumerate() {
        for (j, b) in poses.iter().enumerate() {
            if i < j {
                assert_ne!(a, b, "pose ids pairwise distinct");
            }
        }
    }
    // The firing-y offset must equal bbHeight/2 + 0.3 (Breeze.java:258-260)
    // and sit INSIDE the breeze box (the charge spawns within the owner's
    // collision range — the leftOwner pass-through precondition).
    assert!(
        (FIRING_Y_OFFSET - 1.18500001192092896).abs() < 1e-12,
        "firing offset {FIRING_Y_OFFSET}"
    );
    assert!(
        FIRING_Y_OFFSET < BREEZE_HEIGHT,
        "spawn y inside the 1.77-tall box"
    );
    // The shoot cadence constants must be the derived ones (not the raw
    // memory ttls): fire = ttl+1 = 16, stop = timeout+1 = 21.
    assert_eq!(SHOOT_FIRE_DELAY, 16);
    assert_eq!(SHOOT_STOP_DELAY, 21);
    assert_eq!(JUMP_DELAY, 11);
    // The velocity band must contain 0.7 and the EASY spread (id 1 →
    // uncertainty 1 → |v| ⊂ band); uncertainty 5 is PEACEFUL (id 0), not
    // EASY — B2/B3 pin NORMAL (id 2, uncertainty −3).
    assert!(
        WIND_CHARGE_VEL_MIN < WIND_CHARGE_POWER && WIND_CHARGE_POWER < WIND_CHARGE_VEL_MAX,
        "band contains the power"
    );
    assert!(
        WIND_CHARGE_VEL_MAX < 0.85,
        "band contains 0.7; EASY (uncertainty 1) ⊂ band; PEACEFUL (uncertainty 5) outside"
    );
    // The XP split of 10 must be the deterministic 7 + 3 (two orbs), not a
    // single 10-orb (ExperienceOrb.java:357-359 thresholds).
    let split_first = if BREEZE_XP_REWARD >= 7 { 7 } else { 1 };
    assert_eq!(split_first, 7, "getExperienceValue(10) = 7");
    assert_eq!(BREEZE_XP_REWARD - split_first, 3, "remainder 3");
    // The deflect motion law: (0,0,0.3) → gravity −0.03 → drag ·0.99 →
    // REVERSE ·(−0.5) = (0, +0.01485, −0.1485) — exact Java double semantics.
    let post_z = 0.3_f64 * 0.99 * -0.5;
    let post_y = -0.03_f64 * 0.99 * -0.5;
    assert!(
        (post_z - -0.1485).abs() < 1e-12 && (post_y - 0.01485).abs() < 1e-12,
        "deflect law {post_y}/{post_z}"
    );
    // MetaValue shape guard: the pose row decodes as Pose(i32).
    let _ = MetaValue::Pose(0);
}
