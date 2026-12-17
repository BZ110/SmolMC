//! `edge_tax_monsters_hoglin` support — HOGlin/ZOGLIN slice (PIGLIN FAMILY
//! WAVE 2 of 2), `entities::edge_tax_monsters_hoglin_*`.
//!
//! # Wave split (cite, do not duplicate)
//!
//! WAVE 1 (piglin + piglin_brute) is INTEGRATED at `7b13ef6` with gate-1
//! ACCEPT recorded in `docs/vanilla-likeness/areas/entities-edge_tax_monsters_piglin.md`
//! (main `c63bda1`). This wave covers ONLY `hoglin` + `zoglin`
//! (`.agent-state/SCOUT_PIGLIN_MAP.md` §1 "Secondary" + §6 candidate rows
//! 6/7/8-hoglin/3-hoglin); every wave-1 surface (barter, admire, piglin
//! anger, guarded blocks, piglin zombification, brute) is OUT of scope here.
//!
//! # Status
//!
//! AWAITING VALIDATION (every case). Hoglin/zoglin are NOT in SmolMC's
//! `MobKind` roster (below) → every SmolMC-side test fails at the summon
//! precondition with the uniform D1 `MISSING FUNCTIONALITY` mask; the stock
//! witnesses carry the contract (the accepted wave-1 pattern — piglin
//! support header "SmolMC mask inventory").
//!
//! All paths are relative to `unz/net/minecraft/` (and `unz/data/` for tags,
//! loot tables and dimension types) unless marked `unz/data`. This module
//! holds ONLY helpers, constants and the wire/mask/derivation inventories;
//! every scenario lives in `edge_tax_monsters_hoglin_core.rs` with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! Chains `edge_tax_monsters_blaze_support::*` (the SAME chain the wave-1
//! piglin support uses: blaze → shulker-guardian → golem → equine →
//! tame2 → breed → drops). Available: `dual!`, `op_player`, `cmd`, `steps`,
//! `await_event`, `bulk_steps`, `meta`, `meta_reports`, `has_event`,
//! `sounds_named`, `level_events`, `event_codes`, `added`, `removed_at`,
//! `track`, `view_pos`, `pos_of`, `set_creative`, `damage_type_id`,
//! `IDX_HEALTH` (9), `DATA_8`, `DELTA`, `LP`,
//! `assert_one_sound_volume_range`; plus `edge_spawn_support::summon`
//! (the `{id, uuid, tick, feedback, events}` form).
//!
//! # Wire-index inventory (HOGlin / ZOGLIN)
//!
//! Same `ClassTreeIdRegistry.define` chain as wave 1 (support header
//! "Wire-index inventory", re-verified there 2026-12-17): Entity 0-7
//! (`Entity.java:257,265-271`), LivingEntity 8-14 (flags 8, HEALTH **9**,
//! … sleeping 14 — `LivingEntity.java:184-190`), Mob 15
//! (`Mob.java:103`). `PathfinderMob`/`Monster`/`Animal` define NOTHING
//! between 15 and the family accessors (whole-file `defineId` greps —
//! `Animal.java` grep 2026-12-17: 0 hits). Then:
//!
//! - HOGlin extends `Animal` → `AgeableMob`: `AgeableMob.DATA_BABY_ID`
//!   **16** (`AgeableMob.java:30`, declared `:100-103`) and
//!   `AgeableMob.AGE_LOCKED` **17** (`:31`, declared `:102-103`), then
//!   `Hoglin.DATA_IMMUNE_TO_ZOMBIFICATION` **18** (`Hoglin.java:58`,
//!   declared `:266-269`; NBT pairing `IsImmuneToZombification` — written
//!   `:274`, read `:282`). AgeableMob NBT pairing: `Age` int + `ForcedAge`
//!   + `AgeLocked` (`:161-167` write, `:176-182` read) — NOTE: hoglin does
//!   NOT read an `IsBaby` tag; the baby fixture is `{Age:-24000}`
//!   (`BABY_START_AGE` `:32`; `lifecycle_deep.rs:232-260` cow precedent).
//! - ZOGLIN extends `Monster` (defines nothing): `Zoglin.DATA_BABY_ID`
//!   **16** (`Zoglin.java:63`, declared `:119-122`; NBT pairing `IsBaby` —
//!   written `:300`, read `:306`). The ZOGLIN accessor space ENDS at 16:
//!   indices ≥17 must NEVER appear on a zoglin.
//!
//! Mob flags bit layout (wire 15, `Mob.java:1422-1447`): NoAI = bit 0,
//! **Aggressive = bit 2** (`setAggressive`; `HoglinAi.updateActivity :99`
//! and `Zoglin.updateActivity :216` both set it from the ATTACK_TARGET
//! memory — the wire-deterministic FIGHT observable, the wave-1 P5 pattern).
//!
//! PAIRING SEMANTICS (round-1 probe correction): the spawn pairing bundle
//! syncs ONLY NON-DEFAULT values — `ServerEntity.java:97,415` →
//! `SynchedEntityData.getNonDefaultValues :103-115` (`!isSetToDefault()`);
//! false defaults (baby/age-locked/immune) NEVER appear and health is
//! always non-default (40.0 ≠ FLOAT default). The H5 TRUE fixtures
//! (`Age:-24000` / `AgeLocked:1b` / `IsImmuneToZombification:1b` /
//! `IsBaby:1b`) make each accessor observable — the wave-1 P8/P9 precedent.
//!
//! Non-synched hoglin fields: `timeInOverworld` (`Hoglin.java:71`, NBT
//! `TimeInOverworld` — read `:283`), `attackAnimationRemainingTicks`
//! (`:70`, transient), `cannotBeHunted` (`:72`, NBT `CannotBeHunted` `:276/:284`).
//!
//! # Summon-NBT semantics (the determinism fixture)
//!
//! `/summon <type> <pos> <nbt>` runs `SummonCommand.createEntity(...,
//! finalize = false)` (`SummonCommand.java:39-47`) → `finalizeSpawn` NEVER
//! runs: the 20% baby roll (`Hoglin.java:195-201`, `Zoglin.java:134-140`)
//! is SKIPPED. `loadEntityRecursive` DOES read the NBT: `Age`
//! (`AgeableMob.readAdditionalSaveData :176-182` → `setAge` crosses the 0
//! boundary → `ageBoundaryReached :145-151` → `Hoglin.ageBoundaryReached
//! :179-188` sets xpReward 3 + ATTACK_DAMAGE base 0.5 for a baby), `Age`/
//! `AgeLocked` (`:176-182`), `IsBaby` (`Zoglin.java:306` → `setBaby :230-236`
//! → server-side ATTACK_DAMAGE base 0.5), `IsImmuneToZombification` +
//! `TimeInOverworld` (`Hoglin.java:282-283`), `NoAI` (`Mob.java:459`),
//! `PersistenceRequired` (`Mob.java:448`), `CustomName` (`Entity.java` —
//! the `/damage @e[name=...,limit=1]` disambiguation fixture, wave-1
//! trap #9).
//!
//! # Peaceful / fire / despawn gates (EntityTypes.java)
//!
//! - `EntityTypes.HOGLIN :236` — `MobCategory.MONSTER`, sized
//!   1.3964844×1.4, `.notInPeaceful()`, NO `fireImmune()`.
//! - `EntityTypes.ZOGLIN :348` — same category/size, `.fireImmune()`,
//!   `.notInPeaceful()`.
//! - Peaceful: `/summon` of a `notInPeaceful` type FAILS with
//!   `commands.summon.failed.peaceful` (`SummonCommand.java:34,55-56` —
//!   `isAllowedInPeaceful()`), and `Mob.checkDespawn :753-756` discards
//!   such a type on peaceful EVERY tick. Peaceful summon refusal is
//!   DEDUPED (`edge_spawn_summon.rs:195` + `edge_spawn_support.rs`
//!   `NOT_IN_PEACEFUL` contains both hoglin and zoglin — verified in this
//!   copy) → no peaceful row in this wave; the peaceful CONVERT-create
//!   gate (wave-1 P4) is UNREACHABLE for hoglin (the hoglin itself cannot
//!   exist on peaceful — both gates above), recorded in the area doc.
//! - Fire: zoglin `.fireImmune()` (`EntityTypes.java:348`) vs hoglin not —
//!   the fire-immunity BEHAVIOR rows (lava/fire contact) are deduped
//!   (`attributes_matrix.rs:380` zombified_piglin lava row is the same
//!   `fireImmune()` registry path) → excluded here, cited.
//!
//! # Melee surface (HoglinBase + both doHurtTarget overrides)
//!
//! - `HoglinBase.hurtAndThrowTarget :18-39`: adult (AND `(int) attackDamage
//!   > 0`) → `actualDamage = attackDamage/2 + rand.nextInt((int)
//!   attackDamage)` (`:22-23`) — hoglin/zoglin adult ATTACK_DAMAGE base
//!   6.0 (`Hoglin.java:64,93`; `Zoglin.java:68,143`) → float 6.0/2.0 = 3.0
//!   + nextInt(6) ∈ [0,5] → **3.0..8.0 inclusive** (integer-valued floats).
//!   Baby → `actualDamage = attackDamage` (`:24-26`) = **0.5**
//!   (`Hoglin.java:65,182`; `Zoglin.java:69,233` — set at load via the
//!   baby fixture above). Damage source `mobAttack(body)` (`:28` — cause =
//!   direct = attacker). Throw ONLY when `wasHurt && !isBaby` (`:31-36`).
//! - `HoglinBase.throwTarget :41-57`: `effectiveKnockbackPower =
//!   ATTACK_KNOCKBACK(body) − KNOCKBACK_RESISTANCE(TARGET)` (`:42-44` —
//!   NOTE: the resistance is read from the TARGET, NOT the attacker; the
//!   scout map's "1.0 − 0.6 = 0.4" describes a hoglin-target case; a
//!   zombie target (resistance 0) gives **1.0**) → `> 0` gate (`:46`) →
//!   horizontal push angle `(rand.nextInt(21) − 10)` degrees yRot (`:50-52`),
//!   `horizontalScale = eff × (rand×0.5 + 0.2)` ∈ [0.2, 0.7) for eff 1.0
//!   (`:51`), `verticalScale = eff × rand × 0.5` ∈ [0, 0.5) (`:53`) →
//!   `target.push(x, vY, z)` + `target.syncVelocity = true` (`:55-56`) →
//!   `ServerEntity.java:258-260` `ClientboundSetEntityMotionPacket` to
//!   tracking players (LpVec3 — error ≤ LP = 1/32766 for |v| ≤ 1).
//!   `markHurt` ALSO sets syncVelocity (`Entity.java:2066-2068`) → a
//!   hit-without-throw still emits a SetEntityMotion row carrying the
//!   target's CURRENT delta movement (≈0 for a stationary NoAI target) —
//!   the throw signature is the MAGNITUDE band, not the row's existence.
//! - `Hoglin.doHurtTarget :97-107` / `Zoglin.doHurtTarget :151-160`:
//!   LivingEntity target only → `attackAnimationRemainingTicks = 10`
//!   (transient) + `broadcastEntityEvent(4)` (`Hoglin.java:100` /
//!   `Zoglin.java:154` — ALL tracking players) + `makeSound(HOGLIN_ATTACK
//!   :101 / ZOGLIN_ATTACK :155)` + (hoglin) `HoglinAi.onHitTarget` +
//!   `hurtAndThrowTarget`.
//! - Attack intervals: `HoglinAi.java:49-50` ATTACK_INTERVAL 40 /
//!   BABY 15, wired via `BehaviorBuilder.triggerIf(isAdult/isBaby,
//!   MeleeAttack.create(40/15))` (`HoglinAi.java:74`); zoglin identical
//!   (`Zoglin.java:70-71,109`). `MeleeAttack.create(n)`
//!   (`MeleeAttack.java:20-38`): requires LOOK_TARGET + ATTACK_TARGET +
//!   ABSENT ATTACK_COOLING_DOWN + target in NEAREST_VISIBLE_LIVING_ENTITIES
//!   + `isWithinMeleeAttackRange` (`Mob.java:1459-1475` — max range
//!   `DEFAULT_ATTACK_REACH = sqrt(2.04) − 0.6 ≈ 0.8283`, `Mob.java:117`) →
//!   swing + `doHurtTarget` + ATTACK_COOLING_DOWN ttl n (`:34`).
//!   MemorySlot arithmetic (wave-1 derivation, `Brain.tick :455-460`
//!   forgets BEFORE behaviors): ttl n set at T0 → forgotten at T0+n+1 →
//!   the behavior fires that SAME tick → consecutive hits Δ = **41**
//!   (adult) / **16** (baby) EXACTLY.
//! - `Hoglin.blockedByItem :110-115` / `Zoglin.blockedByItem :168-173`:
//!   adult blocked hits STILL throw — needs a real shield-block fixture
//!   pair (client block-state ack) → excluded, cited in the area doc.
//!
//! # Targeting surfaces
//!
//! - Hoglin: `findNearestValidAttackTarget` (`HoglinAi.java:133-135`) =
//!   `!isPacified && !isBreeding → NEAREST_VISIBLE_ATTACKABLE_PLAYER`;
//!   `PlayerSensor.doTick` range = FOLLOW_RANGE attr (hoglin: the attribute
//!   DEFAULT 32 — `Hoglin.createAttributes :92-94` does NOT override
//!   FOLLOW_RANGE; `PlayerSensor.getFollowDistance`) + LOS via
//!   `isEntityTargetable`/`isEntityAttackable` (`Sensor.java:62-70`).
//!   `wasHurtBy :158-168`: erases PACIFIED + BREED_TARGET; baby →
//!   `retreatFromNearestTarget` (AVOID_TARGET, RETREAT_DURATION =
//!   `TimeUtil.rangeOfSeconds(5,20)` = UniformInt 100..400 — `HoglinAi.java:45`
//!   + `TimeUtil.java:16-18`); adult → `maybeRetaliate :170-181`
//!   (`!AVOID || attacker not PIGLIN` → attacker not HOGLIN →
//!   `!isOtherTargetMuchFurtherAwayThanCurrentAttackTarget(4.0)` →
//!   `Sensor.isEntityAttackable` (LOS + range) → `setAttackTarget :183-189`
//!   ATTACK_TARGET ttl 200 + `broadcastAttackTarget :191-195` to other
//!   visible adult hoglins). `setAvoidTarget :127-131` ERASES ATTACK_TARGET
//!   (the baby-retreat ON→OFF wire transition).
//! - Zoglin: `findNearestValidAttackTarget :112-116` EXCLUDES
//!   `EntityTypes.ZOGLIN` and `EntityTypes.CREEPER` (the `:114` predicate)
//!   + `Sensor.isEntityAttackable`. `hurtServer :176-194`: on a LivingEntity
//!   attacker → `canAttack` (`LivingEntity.java:989-991` — non-peaceful:
//!   `canBeSeenAsEnemy`) + `!isOtherTargetMuchFurtherAwayThanCurrentAttackTarget(4.0)`
//!   → `setAttackTarget :196-199` (ATTACK_TARGET ttl 200) and returns
//!   **true unconditionally in that branch** (`:189`) — the return-true leg
//!   has no direct wire row (memory/return internals), cited.
//!   `updateActivity :206-217`: FIGHT-entry → `playAngrySound` =
//!   `entity.zoglin.angry` (`:288-290`) + `setAggressive(ATTACK_TARGET)`.
//!
//! # Repellent / pacify surface (hoglin only)
//!
//! - Sensor: `HoglinSpecificSensor.doTick` → `NEAREST_REPELLENT =
//!   findBlocksInBoxByManhattanDistance(body.blockPosition(), 8, 4)`
//!   filtered by `BlockTags.HOGLIN_REPELLENTS`
//!   (`unz/data/minecraft/tags/block/hoglin_repellents.json` — EXACTLY
//!   warped_fungus, potted_warped_fungus, nether_portal, respawn_anchor;
//!   the sensor predicate is pure tag membership → any member triggers).
//!   `Brain.tick :455-468`: forget → SENSORS → behaviors (the sensor runs
//!   before the behaviors in the SAME tick).
//! - `BecomePassiveIfMemoryPresent.create(NEAREST_REPELLENT, 200)`
//!   (`HoglinAi.java:51,70,74` — IDLE AND FIGHT lists): group =
//!   ATTACK_TARGET PRESENT + PACIFIED ABSENT + NEAREST_REPELLENT PRESENT →
//!   `PACIFIED = true` ttl 200 + ATTACK_TARGET ERASED
//!   (`BecomePassiveIfMemoryPresent.java:12-22`). PACIFIED is brain-
//!   internal (no wire row) — the observables are the wire-15 aggressive
//!   bit transitions + the activity-change sounds
//!   (`HoglinAi.getSoundForActivity :212-214`: FIGHT → HOGLIN_ANGRY;
//!   AVOID or isConverting → HOGLIN_RETREAT; else near-repellent →
//!   HOGLIN_RETREAT, else HOGLIN_AMBIENT) and
//!   `findNearestValidAttackTarget :133-135` (!isPacified gate).
//!   The SetWalkTargetAwayFrom walk-away consequence is brain-internal
//!   (wave-1 trap #7 pattern) → excluded.
//!
//! # Zombification surface (hoglin → zoglin)
//!
//! - `Hoglin.customServerAiStep :145-162`: brain tick + `updateActivity` +
//!   `isConverting()` (`:295-297`: !immune && !NoAI &&
//!   EnvironmentAttributes.PIGLINS_ZOMBIFY — default TRUE overworld,
//!   `attribute/EnvironmentAttributes.java:59`; only
//!   `unz/data/minecraft/dimension_type/the_nether.json:11` sets false) →
//!   `++timeInOverworld`, else RESET 0 (`:158-160` — the NoAI/immune
//!   negative is a reset, never a skip; wave-1 trap #8). At STRICTLY
//!   `> 300` (`:154`, `CONVERSION_TIME = 300` `:69` — counter 301 converts)
//!   → `makeSound(entity.hoglin.converted_to_zombified)` (`:155` —
//!   UNGATED by difficulty, unlike `AbstractPiglin.playConvertedSound`
//!   wave-1 P3) → `finishConversion :250-254`: `convertTo(ZOGLIN,
//!   ConversionParams.single(this, true, false), zoglin → NAUSEA 200 amp 0)`.
//!   `Mob.convertTo :1338-1364`: create FIRST (null → return, no discard),
//!   `params.convert`, afterConversion, `addFreshEntity(newMob)`, then
//!   SINGLE discards the original → AddEntity(zoglin) BEFORE
//!   RemoveEntity(hoglin). NAUSEA leg: UpdateMobEffect is never
//!   tracker-broadcast to mobs — wave-1 P3 oracle gap (cited, not
//!   re-derived).
//!
//! # XP / loot / sound surfaces
//!
//! - XP: hoglin `xpReward = 5` adult (`Hoglin.java:79`) / 3 baby
//!   (`ageBoundaryReached :179-188` — the `{Age:-24000}` load path);
//!   `shouldDropExperience` OVERRIDDEN true (`:241-243` — babies DO drop).
//!   zoglin `xpReward = 5` (`Zoglin.java:83`) via `Mob.getBaseExperienceReward
//!   :346-365` (xpReward + 1+rand(3) per non-empty equipment slot — empty
//!   hands → exactly 5); `shouldDropExperience` NOT overridden →
//!   `LivingEntity :588-590` `!isBaby()` → a BABY ZOGLIN DROPS NO XP
//!   (the boundary row). Gate: `dropExperience :1663-1667`
//!   (`lastHurtByPlayerMemoryTime > 0` + shouldDropExperience + MOB_DROPS).
//!   Orb split: `getExperienceValue` FIBONACCI ladder
//!   (`ExperienceOrb.java:357-359` — ≥3→3 else 1; 5 → [3,1,1] mergeable
//!   tail 1/40 → count ∈ {2,3} sum 5; 3 → [3] EXACTLY one orb). `/kill`
//!   has no killer → gate fails → zero orbs (wave-1 P10 pattern).
//! - Loot (`unz/data/minecraft/loot_table/entities/hoglin.json` — re-read
//!   2026-12-17): pool 1 porkchop count uniform **2-4** + `furnace_smelt`
//!   (condition: this is_on_fire OR direct_attacker mainhand #smelts_loot —
//!   a bare `/damage` kill is NEITHER → raw) + looting +0-1 (+0 unenchanted);
//!   pool 2 leather uniform **0-1** (+looting). `zoglin.json`: single pool
//!   rotten_flesh uniform **1-3** (+looting). Membership + ranges only —
//!   never a fixed draw. DEDUP: `edge_loot2_rows.rs:1483` (hoglin table) /
//!   `:4329` (zoglin table) cover the TABLE INVENTORY rows, not kill drops.
//! - Sounds (`SoundEvents.java` — re-read 2026-12-17): hoglin `:825-832`
//!   `entity.hoglin.{ambient,angry,attack,converted_to_zombified,death,
//!   hurt,retreat,step}`; zoglin `:1805-1810`
//!   `entity.zoglin.{ambient,angry,attack,death,hurt,step}`. Routing:
//!   `makeSound`/`playHurtSound` → `Entity.playSound` positional
//!   `Cb::Sound` (`floor(pos·8)` wire ints — attribution by truncated
//!   position, wave-1 pattern). Pitch: `getVoicePitch`
//!   (`LivingEntity.java:2457-2459`) adult (0.8, 1.2), baby (1.3, 1.7);
//!   volume 1.0 (no chain override). Lethal branch: `hurtServer :1331-1334`
//!   `makeSound(getDeathSound)`; NON-lethal `playHurtSound :1341`
//!   (`:1557`). Ambient: RNG `Mob.baseTick :322-331` cadence → NOT
//!   assertable (wave-1 exclusion). Step: `Hoglin.java:354-356` /
//!   `Zoglin.java:284-286` vol 0.15 pitch 1.0 — movement-cadence, not
//!   assertable as an exact row.
//! - `removeWhenFarAway`: hoglin ALWAYS true (`Hoglin.java:204-206`);
//!   zoglin inherits the Mob default (also true — `Mob.java:745-747`).
//!   The instant-despawn path (`Mob.checkDespawn :753-780`, MONSTER
//!   despawnDistance 128 — `MobCategory.java:8`) is wire-CONFOUNDED with
//!   untrack/chunk-unload removal (both emit RemoveEntities) → excluded
//!   with citation, not asserted.
//!
//! # Exclusions (traced, with reasons — full list in the area doc)
//!
//! - Celebrate/hunt tail (piglin-side: hoglin death → CELEBRATE_LOCATION
//!   300, dance ⊆ hoglin-kill invariant, StartHuntingHoglin re-arm):
//!   OPTIONAL wave-2 tail — SKIPPED for step budget; recorded.
//! - Shield-blocked throw (`blockedByItem`): needs a shield-block fixture
//!   pair — not cheap; the adult throw branch is covered positively.
//! - `removeWhenFarAway` despawn (confounded — above).
//! - Fire-immunity behavior rows (dedup `attributes_matrix.rs:380` path).
//! - Peaceful rows (summon refusal dedup `edge_spawn_summon.rs:195`;
//!   convert-create gate unreachable — hoglin cannot exist on peaceful).
//! - NAUSEA 200 conversion leg (wave-1 oracle gap).
//! - Ambient/step sounds (RNG cadence).
//! - PACIFIED/ATTACK_TARGET/AVOID_TARGET memory expiries as such (no wire
//!   row at expiry; the transitions ARE asserted).
//! - `Zoglin.hurtServer` return-true leg (memory/return internals).

use crate::vanilla_likeness::harness::codec::Rd;

pub(super) use super::edge_tax_monsters_blaze_support::*;

// ---------------------------------------------------------------------------
// Wire indices and derived constants (derivations in the module header)
// ---------------------------------------------------------------------------

/// `AgeableMob.DATA_BABY_ID` — wire 16 for HOGlin (`AgeableMob.java:30`,
/// declared `:100-103`; NBT `Age` int — `Hoglin` has NO IsBaby tag).
pub(super) const IDX_HOGLIN_BABY: u8 = 16;
/// `AgeableMob.AGE_LOCKED` — wire 17 (`AgeableMob.java:31`; NBT `AgeLocked`).
pub(super) const IDX_HOGLIN_AGE_LOCKED: u8 = 17;
/// `Hoglin.DATA_IMMUNE_TO_ZOMBIFICATION` — wire 18 (`Hoglin.java:58`;
/// NBT `IsImmuneToZombification` `:274/:282`).
pub(super) const IDX_HOGLIN_IMMUNE: u8 = 18;
/// `Zoglin.DATA_BABY_ID` — wire 16 (`Zoglin.java:63`; NBT `IsBaby`
/// `:300/:306`). The ZOGLIN accessor space ENDS at 16.
pub(super) const IDX_ZOGLIN_BABY: u8 = 16;
/// Mob-flags bit 2 = aggressive (`Mob.java:1436-1438`; `HoglinAi.updateActivity
/// :99` / `Zoglin.updateActivity :216` set it from ATTACK_TARGET).
pub(super) const FLAG_AGGRESSIVE: i8 = 4;
/// `Hoglin`/`Zoglin` MAX_HEALTH 40.0 (`Hoglin.java:60,93`; `Zoglin.java:65,143`)
/// — the fresh-health wire value (constructor health = max). Attribute
/// VALUES are deduped (`attr_base_rows.rs:6383` hoglin / `:15245` zoglin);
/// 40.0 is used here ONLY as the pairing wire value (wave-1 P8 pattern).
pub(super) const HOG_MAX_HEALTH: f32 = 40.0;
/// `Hoglin` constructor `xpReward = 5` (`Hoglin.java:79`); baby 3
/// (`ageBoundaryReached :181`). `Zoglin` constructor `xpReward = 5`
/// (`Zoglin.java:83`).
pub(super) const HOGLIN_XP: i32 = 5;
pub(super) const HOGLIN_BABY_XP: i32 = 3;
pub(super) const ZOGLIN_XP: i32 = 5;
/// `Hoglin.CONVERSION_TIME = 300` (`Hoglin.java:69`); the counter converts
/// at STRICTLY `> 300` (`:154`) — counter 301.
pub(super) const CONVERSION_TIME: i32 = 300;
/// MeleeAttack intervals: adult 40 / baby 15 (`HoglinAi.java:49-50,74`;
/// `Zoglin.java:70-71,109`) → consecutive-hit Δ = interval + 1 EXACTLY
/// (MemorySlot ttl arithmetic — header derivation).
pub(super) const ADULT_INTERVAL_GAP: u64 = 41;
pub(super) const BABY_INTERVAL_GAP: u64 = 16;
/// `MeleeAttack` ATTACK_COOLING_DOWN ttl = the interval
/// (`MeleeAttack.java:34`) — the forget+refire tick is T+interval+1.
pub(super) const ADULT_COOLDOWN: u64 = 40;
pub(super) const BABY_COOLDOWN: u64 = 15;
/// `HoglinBase.throwTarget :42-44`: effective knockback = attacker
/// ATTACK_KNOCKBACK 1.0 (`Hoglin.java:62,93`; `Zoglin.java:66,143`) −
/// TARGET KNOCKBACK_RESISTANCE (a zombie has 0 — `edge_phys_motion.rs:465`
/// cow/kb family; the hoglin's OWN 0.6 resistance is irrelevant here).
pub(super) const THROW_EFFECTIVE_KB: f64 = 1.0;
/// `throwTarget :51`: horizontalScale = eff × (rand×0.5 + 0.2) — for
/// eff 1.0 the band is [0.2, 0.7) (rand ∈ [0,1) half-open).
pub(super) const THROW_H_MIN: f64 = 0.2;
pub(super) const THROW_H_MAX: f64 = 0.7;
/// `dealDefaultKnockback` (`LivingEntity.java:1380-1394`): EVERY hit adds
/// `knockback(0.4, xd, zd)` — `knockback :1748-1763` sets
/// `delta = current/2 − normalize(source−this)×0.4` (kbres 0 → power 0.4;
/// the vy pop-up branch `min(0.4, vy/2+power)` applies ONLY when onGround —
/// the NoAI blaze rows show on_ground false, vy stays 0). The throw `push`
/// is ADDITIVE on the same tick and in the SAME horizontal direction
/// (±10° yRot — magnitude-preserving): the combined adult row is
/// [0.4 + 0.2·cos10°, 0.4 + 0.7) ≈ [0.597, 1.1); a baby row is the
/// knockback ALONE = 0.4 (round-4: the old [0.2,0.7) band ignored the
/// knockback — round-3 H1's t38 row measured 1.207 = 0.4 + throw + the
/// approach-walk collision, now eliminated by the bbox-overlap cell).
pub(super) const KNOCKBACK_H: f64 = 0.4;
/// Combined adult throw-row horizontal band (knockback + throw, cos10°
/// worst case at the low end, +LP slack at both ends).
pub(super) const THROW_ROW_H_MIN: f64 = KNOCKBACK_H + THROW_H_MIN * 0.98 - 0.02;
pub(super) const THROW_ROW_H_MAX: f64 = KNOCKBACK_H + THROW_H_MAX + 0.02;
/// ROUND-8 (trap #29): the round-7 H8 seed's hit-tick row satisfied ONLY
/// the pure push law (horizontal 0.465 ∈ [0.2,0.7), vy 0.372 ∈ [0,0.5)) —
/// the composite [0.597,1.1) band (D9/trap #20) was calibrated on kb-
/// +residual runs and rejected it. The union band [0.18, 1.12] covers
/// pure ∪ composite; the kb-only signature (horizontal ≈ 0.4 with vy = 0 —
/// the NoAI victim's on_ground-false rows never pop) is excluded
/// EXPLICITLY so a no-throw regression stays red.
pub(super) const THROW_ROW_H_UNION_MIN: f64 = THROW_H_MIN - 0.02;
pub(super) const KB_ONLY_H_LO: f64 = KNOCKBACK_H - 0.04;
pub(super) const KB_ONLY_H_HI: f64 = KNOCKBACK_H + 0.04;
pub(super) const KB_ONLY_VY_MAX: f64 = 0.02;
/// Baby negative bound: the knockback-only row (0.4 + noise) stays under
/// it while any throw row (≥ 0.597) is caught.
pub(super) const NO_THROW_ROW_MAX: f64 = 0.55;
/// `throwTarget :53`: verticalScale = eff × rand × 0.5 — [0, 0.5) for
/// eff 1.0; the SIGN is exact (≥ 0, minus LpVec3 error LP).
pub(super) const THROW_VY_MIN: f64 = 0.0;
pub(super) const THROW_VY_MAX: f64 = 0.5;
/// `Mob.DEFAULT_ATTACK_REACH = sqrt(2.04) − 0.6 ≈ 0.8283477`
/// (`Mob.java:117`, `isWithinMeleeAttackRange :1459-1475`) — the reach
/// that pins the adjacent-target fixture (gap 0 + slide ≤ 0.7 < 0.8283).
/// Precomputed literal (f64::sqrt is not a const fn).
pub(super) const MELEE_REACH: f64 = 0.8283477249444732;
/// `BecomePassiveIfMemoryPresent(NEAREST_REPELLENT, 200)`
/// (`HoglinAi.java:51,70,74`) — PACIFIED ttl 200; ATTACK_TARGET ttl 200
/// (`HoglinAi.setAttackTarget :188`; `Zoglin.setAttackTarget :198`).
pub(super) const PACIFY_TTL: u64 = 200;
pub(super) const ATTACK_TARGET_TTL: u64 = 200;
/// `HoglinAi.RETREAT_DURATION = TimeUtil.rangeOfSeconds(5, 20)` =
/// UniformInt 100..400 (`HoglinAi.java:45`; `TimeUtil.java:16-18`).
pub(super) const RETREAT_MIN: u64 = 100;
pub(super) const RETREAT_MAX: u64 = 400;
/// HoglinSpecificSensor Manhattan box 8 horizontal / 4 vertical
/// (`HoglinSpecificSensor.findNearestRepellent`; constants
/// `HoglinAi.java:43-44`).
pub(super) const REPELLENT_H: i32 = 8;
pub(super) const REPELLENT_V: i32 = 4;
/// `PlayerSensor.getFollowDistance` = FOLLOW_RANGE attr — hoglin does NOT
/// override it (`Hoglin.createAttributes :92-94`) → the attribute default
/// 32.0 (the auto-target range that shapes the H4/H6 geometry).
pub(super) const FOLLOW_RANGE: f64 = 32.0;

// ---------------------------------------------------------------------------
// Cells (floor level y = 64 on smolmc-flat, grass at y = 63)
//
// BOUNDS: SmolMC's builtin `flat` generator spans [-32..32] horizontally
// (`world/src/generator.rs:170-173` ImportBounds; `set_block` outside the
// terrain bounds → `WorldError::InvalidPosition`) — EVERY cell below is
// inside ±31 on both backends, so the SmolMC-side reds are the uniform D1
// roster mask ONLY (a summon out of bounds would fail for two reasons and
// confound the mask). Each test gets a FRESH world/server → scenarios may
// share regions; the intra-scenario spacings below (≥5 blocks where sound
// attribution matters, op ≤16 blocks of every asserted sound, LOS geometry)
// are what must hold.
// ---------------------------------------------------------------------------

/// H1/H2 melee cells: hoglin + adjacent NoAI zombie + observer.
pub(super) const HOGLIN_M_CELL: [f64; 3] = [10.5, 64.0, 10.5];
/// H8/H9 melee cells: zoglin + adjacent NoAI zombie + observer.
pub(super) const ZOGLIN_M_CELL: [f64; 3] = [10.5, 64.0, 30.5];
/// The NoAI melee targets — 1.5 blocks east of their monster: hoglin/
/// zoglin half-width ≥ 0.45 + blaze half-width 0.3 → surface gap 0.75:
/// the idle-wander drift (round-4 H1: the hoglin's pre-FIGHT wander
/// contaminated v0 — the hit row landed at 0.44 with a diagonal
/// v̂) can no longer reach the victim bboxes over the ≤20-tick sensor
/// window, while the 0.8283-expanded attack reach still contains the 0.75
/// gap (margin ≥ 0.078 at half-width 0.45 — the monster is in range at
/// spawn, no approach walk). At the hit tick the victim is stationary
/// (friction kills any prior knockback within ~3 ticks ≪ the 41/16-tick
/// intervals): the row = knockback(0.4, away) + additive throw ∈
/// [0.59, 1.1] horizontal. The victim is a BLAZE, not a zombie:
/// (a) `Zombie.java:136` gives the zombie species `Attributes.ARMOR 2.0`
/// — every hit lands at `raw × (1 − clamp(2 − d/2, 0.4, 20)/25)`
/// (0.984/0.93 — the round-2 fractional rows; wave-1 documented it at
/// `edge_mobcombat_reinforce.rs:91`), hiding the exact 3..8 / 0.5 law; a
/// blaze has ARMOR 0 → raw values; (b) the blaze is `.fireImmune()`
/// (`EntityTypes.java:177`) — a sunlight-burning NoAI zombie interleaved
/// Δ1.0 rows into the hit rows (round-2 H1 d2 failure). Blaze
/// MAX_HEALTH 20 (`Mob.createMobAttributes` →
/// `LivingEntity.createLivingAttributes`) keeps the 20−d arithmetic.
pub(super) const BLAZE_M_CELL: [f64; 3] = [12.0, 64.0, 10.5];
pub(super) const BLAZE_M2_CELL: [f64; 3] = [12.0, 64.0, 30.5];
/// H2's op-as-victim cell — 1 block WEST of HOGLIN_M_CELL: the baby
/// hoglin auto-aggros the visible op (NEAREST_VISIBLE_ATTACKABLE_PLAYER —
/// the random 0..19 sensor first fire, `Sensor.java:35`) and the
/// MeleeAttack.create(15) hits the op at the 1-block centre distance
/// (surface gap 0.25 < the 0.8283-expanded reach). The re-arm hit CANNOT
/// arm a baby (`wasHurtBy` → retreatFromNearestTarget — round-5).
pub(super) const OP_M_BABY: [f64; 3] = [9.5, 64.0, 10.5];
/// Melee observers — ROUND-6: the op sits EAST of the victim (x 16.5 vs
/// the mob at 10.5, the victim blaze at 12.0), 6 blocks of the mob (the
/// 16-block auto-aggro sensor range). The pre-rearm auto-aggro drift (the
/// monster walks toward the op for the ~20 stock ticks until the re-arm
/// command lands) now passes THROUGH the victim's cell: the gentle
/// (0.25/t) collision push leaves the victim ~0.3-0.5 east and stationary
/// (friction), and the monster ends the drift ~1.1 centre away — INSIDE
/// the 1.5783 attack-range boundary (the attacker bbox inflated 0.8283
/// intersects the victim bbox — `Mob.isWithinMeleeAttackRange :1474`) →
/// NO approach walk at re-arm → the hit row is the clean kb+push law.
/// The WEST cell (rounds 3-5) left the victim 2.7+ away → a FAST approach
/// walk (0.7/t on arrival — round-6 H8 dumps) whose overshoot
/// contaminated the hit rows (0.10-0.19 vs the [0.59,1.1] law — three
/// seeds). Round-2's east-side failure was a DIFFERENT mechanism (the
/// chase ran past the event-4 window before the re-arm form existed) —
/// the re-arm now switches the target at the pass-through, so the chase
/// never leaves the cell.
pub(super) const OP_M: [f64; 3] = [16.5, 64.0, 10.5];
/// EAST of the victim — the round-6 approach-walk fix (see OP_M).
pub(super) const OP_M2: [f64; 3] = [16.5, 64.0, 30.5];
/// H3 zombification cells: A(299)/B(300) convert; the NoAI + immune
/// negatives sit 10 blocks south; the observer is central (≤10.7 of every
/// cell — the converted sounds are sounds_named, but they must still REACH
/// the observer inside 16 blocks).
pub(super) const HOGLIN_Z_A: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const HOGLIN_Z_B: [f64; 3] = [20.5, 64.0, 10.5];
pub(super) const HOGLIN_Z_NOAI: [f64; 3] = [10.5, 64.0, 20.5];
pub(super) const HOGLIN_Z_IMMUNE: [f64; 3] = [20.5, 64.0, 20.5];
pub(super) const OP_Z: [f64; 3] = [15.5, 64.0, 15.5];
/// H4 retaliation cells: adult + baby hoglin 10 blocks apart (the nearest-
/// cell sound attribution needs the walk drift toward the op to stay
/// unambiguous); observer 8 blocks east of the adult (≥10.6 of the baby —
/// inside 16).
pub(super) const HOGLIN_R_A: [f64; 3] = [8.5, 64.0, 10.5];
pub(super) const HOGLIN_R_B: [f64; 3] = [8.5, 64.0, 20.5];
pub(super) const OP_R: [f64; 3] = [16.5, 64.0, 10.5];
/// H5/H5b wire-pairing cells (pairing bundles need no LOS/sound range —
/// tracking only; all four ≤11 from the observer).
pub(super) const PAIR_H_ADULT: [f64; 3] = [8.5, 64.0, 10.5];
pub(super) const PAIR_H_BABY: [f64; 3] = [8.5, 64.0, 15.5];
/// The AgeLocked+immune pairing fixture — 15.2 from the observer (tracking
/// only; inside the ±31 SmolMC flat bound).
pub(super) const PAIR_H_LOCK: [f64; 3] = [28.5, 64.0, 10.5];
pub(super) const PAIR_Z_ADULT: [f64; 3] = [18.5, 64.0, 10.5];
pub(super) const PAIR_Z_BABY: [f64; 3] = [18.5, 64.0, 15.5];
pub(super) const OP_PAIR: [f64; 3] = [13.5, 64.0, 13.0];
/// H6 pacify cells: P + the respawn_anchor 2 blocks east (NO hoglin-bbox
/// overlap: hoglin x spans 9.8..11.2, the block spans 12..13; Manhattan
/// sensor distance 2 ≤ 8); control C 10 blocks south (Manhattan to the
/// anchor 12 > 8 — C NEVER sees the repellent); observer 6 blocks east
/// (LOS to P clear over the 1-tall anchor: the ray runs at y ≈ 65.3 above
/// the block top 65.0).
pub(super) const HOGLIN_P: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const ANCHOR_POS: [i32; 3] = [12, 64, 10];
pub(super) const HOGLIN_P_CTRL: [f64; 3] = [10.5, 64.0, 20.5];
pub(super) const OP_P: [f64; 3] = [16.5, 64.0, 10.5];
/// H7 kill cells: adult / baby / /kill-negative 5 blocks apart + observer
/// 5 blocks east of the adult (≤10.6 of the others — inside 16 for the
/// death sounds; nearest-cell attribution over the three cells).
pub(super) const HOGLIN_K_ADULT: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const HOGLIN_K_BABY: [f64; 3] = [10.5, 64.0, 15.5];
pub(super) const HOGLIN_K_NEG: [f64; 3] = [10.5, 64.0, 20.5];
pub(super) const OP_K: [f64; 3] = [15.5, 64.0, 10.5];
/// H10 exclusion cells: wall column x = 13 (z 7..12, y 64..66); test
/// zoglin A west of the wall with a NoAI creeper + NoAI zoglin B as its
/// only neighbors; control C 10 blocks along +z (the op's ray crosses
/// x = 13 at z ≈ 16.3 — OUTSIDE the wall span → LOS CLEAR).
pub(super) const ZOGLIN_X_A: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const CREEPER_X: [f64; 3] = [12.5, 64.0, 10.5];
pub(super) const ZOGLIN_X_B: [f64; 3] = [8.5, 64.0, 10.5];
pub(super) const ZOGLIN_X_C: [f64; 3] = [10.5, 64.0, 20.5];
pub(super) const OP_X: [f64; 3] = [16.5, 64.0, 10.5];
pub(super) const WALL_A: [i32; 3] = [13, 64, 7];
pub(super) const WALL_Z: [i32; 3] = [13, 66, 12];
/// H11 cells: zoglin + NoAI zombie attacker 3 blocks east (in the sensor
/// range, OUT of the 0.8283 melee reach) + observer.
pub(super) const ZOGLIN_H_CELL: [f64; 3] = [10.5, 64.0, 30.5];
pub(super) const ZOMBIE_H_CELL: [f64; 3] = [13.5, 64.0, 30.5];
pub(super) const OP_H: [f64; 3] = [16.5, 64.0, 30.5];
/// H12 kill cells: adult / baby zoglin 5 blocks apart + observer.
pub(super) const ZOGLIN_K_ADULT: [f64; 3] = [10.5, 64.0, 30.5];
pub(super) const ZOGLIN_K_BABY: [f64; 3] = [10.5, 64.0, 25.5];
pub(super) const OP_ZK: [f64; 3] = [15.5, 64.0, 30.5];

/// `/damage @e[name=<name>,limit=1] ... by @s` — the CustomName disambiguation
/// form (wave-1 trap #9) for multi-victim scenarios. The `by` leg is `@s`
/// (the executor): the round-2 probe showed a bare player name (`by TaxHg`)
/// fails with `argument.entity.notfound.entity` — wave-1's proven form is
/// `by @s` (`edge_tax_monsters_melee_creaking.rs:632`).
pub(super) fn damage_by_name(op: &str, name: &str, amount: f64) -> String {
    let _ = op;
    format!("damage @e[name={name},limit=1] {amount} minecraft:generic by @s")
}

/// Decode the latest wire-15 (mob-flags) row for entity `id`:
/// (tick, flags) of the LAST `Cb::EntityData` row carrying index 15.
pub(super) fn latest_flags(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
) -> Option<(u64, i8)> {
    use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
    let mut last = None;
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, v) in values {
                if let (15, MetaValue::Byte(b)) = (*idx, v) {
                    last = Some((e.tick, *b));
                }
            }
        }
    }
    last
}

/// Every wire index ever synced for entity `id` (the H5 no-out-of-chain
/// control — wave-1 `synced_indices`).
pub(super) fn synced_indices(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> Vec<u8> {
    use crate::vanilla_likeness::harness::packets::Cb;
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, _) in values {
                out.push(*idx);
            }
        }
    }
    out
}

/// The converted entity paired near `pos`: (AddEntity tick, entity id) for
/// a `zoglin` AddEntity within 2.0 blocks of `pos` — the hoglin may walk a
/// few cm toward its auto-target before the counter fires, so the anchor is
/// a band, not an exact position (the tick-diff assertion is offset-free).
pub(super) fn conv_of(
    ev: &[crate::vanilla_likeness::harness::Event],
    pos: [f64; 3],
) -> Option<(u64, i32)> {
    use crate::vanilla_likeness::harness::packets::Cb;
    use crate::vanilla_likeness::vanilla;
    let want = vanilla::entity_type("zoglin");
    ev.iter().find_map(|e| match &e.pkt {
        Cb::AddEntity {
            id: i,
            kind: k,
            pos: p,
            ..
        } if *k == want && (0..3).all(|d| (p[d] - pos[d]).abs() <= 2.0) => Some((e.tick, *i)),
        _ => None,
    })
}

/// XP orbs added in `ev`: (tick, id, value) — `ExperienceOrb.DATA_VALUE`
/// syncs at wire index 8 (Entity 0-7 chain — wave-1 `orbs`).
pub(super) fn orbs(ev: &[crate::vanilla_likeness::harness::Event]) -> Vec<(u64, i32, i32)> {
    use crate::vanilla_likeness::harness::packets::MetaValue;
    use crate::vanilla_likeness::vanilla;
    let kind = vanilla::entity_type("experience_orb");
    added(ev, kind)
        .into_iter()
        .map(|(t, id, _pos, _vel)| {
            let v = match paired_meta(ev, id, 8) {
                Some(MetaValue::Int(n)) => n,
                other => panic!("orb {id}: no DATA_VALUE (wire 8) in its pairing data: {other:?}"),
            };
            (t, id, v)
        })
        .collect()
}

/// The SetEntityMotion rows for `id`: (tick, vel) — the throw signature
/// carrier (`ServerEntity.java:258-260`).
pub(super) fn motion_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
) -> Vec<(u64, [f64; 3])> {
    use crate::vanilla_likeness::harness::packets::Cb;
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id: i, vel } if *i == id => Some((e.tick, *vel)),
            _ => None,
        })
        .collect()
}

/// Horizontal push magnitude sqrt(vx²+vz²) of a motion row.
pub(super) fn horiz(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[2] * v[2]).sqrt()
}

/// Full velocity magnitude.
pub(super) fn norm3(v: [f64; 3]) -> f64 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The item-entity kind.
pub(super) fn item_kind() -> i32 {
    use crate::vanilla_likeness::vanilla;
    vanilla::entity_type("item")
}

/// Block-state rows at `pos` (the fill anti-vacuity reader — COPIED from
/// `edge_tax_monsters_melee_support::state_ticks`, `blocks/util.rs` form).
pub(super) fn state_ticks(
    ev: &[crate::vanilla_likeness::harness::Event],
    pos: [i32; 3],
) -> Vec<(u64, i32)> {
    use crate::vanilla_likeness::harness::packets::Cb;
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::BlockUpdate { pos: p, state } if *p == pos => out.push((e.tick, *state)),
            Cb::SectionBlocks { updates } => {
                out.extend(
                    updates
                        .iter()
                        .filter(|(p, _)| *p == pos)
                        .map(|(_, s)| (e.tick, *s)),
                );
            }
            _ => {}
        }
    }
    out
}

/// Fill the box `a..=b` with `block` (stock `/fill` + the r5 admin-chat
/// drain; SmolMC per-cell `set_block`) — COPIED VERBATIM (renamed) from
/// `edge_tax_monsters_melee_support::fill`.
pub(super) async fn fill(
    b: &crate::vanilla_likeness::harness::backend::Backend,
    a: [i32; 3],
    z: [i32; 3],
    block: &str,
) {
    match b {
        crate::vanilla_likeness::harness::backend::Backend::Stock(s) => {
            s.fill(a, z, &format!("minecraft:{block}")).await;
            s.quiet().await;
        }
        crate::vanilla_likeness::harness::backend::Backend::SmolMc(_) => {
            for x in a[0].min(z[0])..=a[0].max(z[0]) {
                for y in a[1].min(z[1])..=a[1].max(z[1]) {
                    for zz in a[2].min(z[2])..=a[2].max(z[2]) {
                        b.set_block([x, y, zz], block, &[]).await;
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Self-check
// ---------------------------------------------------------------------------

/// Test-local identity control for the slice: the constants the rows rely
/// on must be pairwise distinct and match the derivations (the wave-1
/// self-check pattern).
#[test]
fn edge_tax_monsters_hoglin_support_self_check() {
    // Fresh health 40.0 must differ from the 20.0 class default the
    // pairing compares against (Hoglin.java:60 / Zoglin.java:65).
    assert!((HOG_MAX_HEALTH - 40.0).abs() < 1e-6);
    assert_ne!(HOG_MAX_HEALTH, 20.0, "40.0 != the 20.0 class default");
    // The hoglin chain: Entity 0-7, LivingEntity 8-14, Mob 15,
    // AgeableMob 16/17, Hoglin 18. The zoglin chain ends at 16.
    let idx = [
        IDX_HEALTH,
        IDX_HOGLIN_BABY,
        IDX_HOGLIN_AGE_LOCKED,
        IDX_HOGLIN_IMMUNE,
    ];
    for (i, a) in idx.iter().enumerate() {
        for (j, b) in idx.iter().enumerate() {
            if i < j {
                assert_ne!(a, b, "wire indices pairwise distinct");
            }
        }
    }
    assert_eq!(IDX_HOGLIN_BABY, 16, "AgeableMob.DATA_BABY_ID first");
    assert_eq!(IDX_HOGLIN_AGE_LOCKED, 17);
    assert_eq!(IDX_HOGLIN_IMMUNE, 18, "Hoglin.java:58 after AgeableMob");
    assert_eq!(
        IDX_ZOGLIN_BABY, 16,
        "Zoglin extends Monster (defines nothing)"
    );
    assert_eq!(FLAG_AGGRESSIVE, 4, "Mob flags bit 2");
    // The interval arithmetic: consecutive hits Δ = cooldown + 1.
    assert_eq!(ADULT_INTERVAL_GAP, ADULT_COOLDOWN + 1);
    assert_eq!(BABY_INTERVAL_GAP, BABY_COOLDOWN + 1);
    // The counter threshold is STRICTLY > 300 (counter 301 converts).
    assert_eq!(CONVERSION_TIME, 300);
    assert!(CONVERSION_TIME + 1 == 301);
    // The throw bands: [0.2, 0.7) horizontal for eff 1.0 (half-open —
    // rand ∈ [0,1)); vertical [0, 0.5) with an exact non-negative sign
    // (minus LpVec3 error LP).
    assert!(THROW_H_MIN > 0.0 && THROW_H_MAX > THROW_H_MIN);
    assert!(THROW_VY_MIN == 0.0 && THROW_VY_MAX > THROW_VY_MIN);
    let h_at = |r: f64| THROW_EFFECTIVE_KB * (r * 0.5 + 0.2);
    assert!((h_at(0.0) - 0.2).abs() < 1e-12);
    assert!(h_at(1.0) >= THROW_H_MAX, "rand → 1 reaches the 0.7 bound");
    // The round-4 combined row law: knockback 0.4 + additive throw in the
    // same direction → the adult row spans [0.4+0.2, 0.4+0.7) and MUST fit
    // the row band; the baby row (knockback alone, 0.4) stays under the
    // negative bound while any throw row (≥ 0.597) is caught above it.
    assert_eq!(KNOCKBACK_H, 0.4, "dealDefaultKnockback power (kbres 0)");
    assert!(THROW_ROW_H_MIN > KNOCKBACK_H && THROW_ROW_H_MAX > THROW_ROW_H_MIN);
    // ROUND-8 (trap #29): the union band brackets the composite band, and
    // the kb-only exclusion signature sits strictly inside it (a kb-only
    // row — horizontal 0.4, vy 0 — is rejected, so a no-throw regression
    // stays red while the round-7 pure-push row is accepted).
    assert!(THROW_ROW_H_UNION_MIN < THROW_ROW_H_MIN && THROW_ROW_H_MAX > THROW_ROW_H_MIN);
    assert!(
        KB_ONLY_H_LO > THROW_ROW_H_UNION_MIN
            && KB_ONLY_H_HI < THROW_ROW_H_MAX
            && KB_ONLY_VY_MAX < THROW_VY_MAX
    );
    assert!(
        NO_THROW_ROW_MAX > KNOCKBACK_H && NO_THROW_ROW_MAX < THROW_ROW_H_MIN,
        "the baby bound separates 0.4 from the throw rows"
    );
    assert!(KNOCKBACK_H + h_at(0.0) >= THROW_ROW_H_MIN);
    assert!(KNOCKBACK_H + h_at(1.0) <= THROW_ROW_H_MAX + 1e-9);
    // The melee reach: sqrt(2.04) − 0.6 ≈ 0.8283 > the 0.7 max throw
    // slide (the adjacent fixture survives both hits).
    assert!(MELEE_REACH > THROW_H_MAX && MELEE_REACH < 0.83);
    // The XP splits must be the derived orb sequences (getExperienceValue
    // Fibonacci ladder — wave-1 trap #1): 5 → 3+1+1 (mergeable tail),
    // 3 → 3 (one orb).
    let split = |amount: i32| -> Vec<i32> {
        let mut rest = amount;
        let mut out = Vec::new();
        while rest > 0 {
            let v = [2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3]
                .iter()
                .copied()
                .find(|t| rest >= *t)
                .unwrap_or(1);
            rest -= v;
            out.push(v);
        }
        out
    };
    assert_eq!(split(HOGLIN_XP), vec![3, 1, 1]);
    assert_eq!(split(HOGLIN_BABY_XP), vec![3]);
    assert_eq!(split(ZOGLIN_XP), vec![3, 1, 1]);
    // The retreat duration: rangeOfSeconds(5, 20) × 20.
    assert_eq!(RETREAT_MIN, 100);
    assert_eq!(RETREAT_MAX, 400);
    // The voice-pitch bands contain 1.0 (adult) / 1.5 (baby) and exclude
    // each other's floor (LivingEntity.java:2457-2459).
    assert!(1.0_f64 > 0.8 && 1.0_f64 < 1.2);
    assert!(1.5_f64 > 1.3 && 1.5_f64 < 1.7);
    // MetaValue shape guard: the motion/flags readers see real variants.
    let _ = crate::vanilla_likeness::harness::packets::MetaValue::Byte(0);
    let _: fn([f64; 3]) -> f64 = horiz;
    let _: fn([f64; 3]) -> f64 = norm3;
    let _: fn(&[_], i32) -> Vec<(u64, [f64; 3])> = motion_rows;
    let _: Rd = Rd::new(&[]);
}
