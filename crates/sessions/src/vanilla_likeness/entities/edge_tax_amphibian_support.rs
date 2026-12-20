//! `edge_tax_amphibian` support — the TYPE-AXIS AMPHIBIAN family (axolotl
//! air / rehydrate / play-dead / bucket; frog tongue / fall-damage override /
//! food-and-size gates; tadpole metamorphosis / feeding arithmetic /
//! age-lock / bucket / death-XP). Status: AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/`. This module holds
//! ONLY helpers + constants + the wire-shape inventory + the two pure
//! arithmetic self-checks; every scenario lives in
//! `edge_tax_amphibian_axolotl.rs` / `edge_tax_amphibian_frog.rs` /
//! `edge_tax_amphibian_tadpole.rs` with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice pattern)
//!
//! - `dual!` (one SmolMC test + one `#[ignore]`d stock witness per
//!   scenario), `op_player`, `place`, `cmd`, `summon`, `step(s)`, `wait`,
//!   `added`, `removed_at`, `inventory`, `clear`, `slot`, `data_get`,
//!   `meta*`, `event_codes`, `has_event`, `sounds_named`,
//!   `count_particles`, `level_events`, `steps`, `await_event`,
//!   `await_event_bulk`, `bulk_steps`, `poke`, `set_difficulty`, `pen1`,
//!   `pen2`, `summon_wait`, `summon_wait_trim`, `frac_coord`, `rig`, `feed`,
//!   `set_passengers_events` — all via `super::edge_tame2_support::*`
//!   (the tame2 → breed → drops chain, exactly the `edge_tax_equine`
//!   pattern).
//! - `living_fall` / `living_fall_damage` (the bit-faithful vanilla fall
//!   ports), `setblock`, `fill`, `hit_ticks`, `meta_values`, `meta_ints`,
//!   `healths`, `gamerule`, `META_AIR`, `META_HEALTH`, `GROUND` —
//!   explicitly imported from `super::edge_phys_support` (named imports
//!   only: both chains export `cmd`/`summon`/`dual` with different
//!   signatures, so no glob here — same disambiguation `edge_tax_equine`
//!   used for `data_pos3`; the list is trimmed to the used names because
//!   unused `pub(super)` re-exports warn).
//!
//! # Wire-index inventory (declaration order of `SynchedEntityData.defineId`
//!   assigns the ids — `ClassTreeIdRegistry.define` walks the superclass
//!   chain; the DEFINE order in `defineSynchedData` is irrelevant to ids)
//!
//! - Entity 0-7 (`Entity.java:257-271`): 0 SHARED_FLAGS, **1 AIR_SUPPLY
//!   (INT)**, 2 CUSTOM_NAME, 3 CUSTOM_NAME_VISIBLE, 4 SILENT, 5 NO_GRAVITY,
//!   **6 POSE**, 7 TICKS_FROZEN. Defaults are defined in the `Entity`
//!   CONSTRUCTOR (`Entity.java:338-345`): air default =
//!   `this.getMaxAirSupply()` — a VIRTUAL call, so an Axolotl's initial air
//!   is **6000** (`Axolotl.getMaxAirSupply` Axolotl.java:300-303), while
//!   every other mob starts at 300 (`Entity.getMaxAirSupply` :3078-3080).
//! - LivingEntity 8-14 (`LivingEntity.java:184-190`): 8 FLAGS, **9 HEALTH
//!   (FLOAT, initial 1.0F)**, 10 EFFECT_PARTICLES, 11 EFFECT_AMBIENCE,
//!   12 ARROW_COUNT, 13 STINGER_COUNT, 14 SLEEPING_POS. (The
//!   `attributes_matrix` index-9 health contract.)
//! - Mob 15 MOB_FLAGS (`Mob.java:103`); AgeableMob 16 BABY / 17
//!   AGE_LOCKED (`AgeableMob.java:30-31`); Animal defines NONE;
//!   PathfinderMob/Monster/WaterAnimal define NONE. Cube-mob chain
//!   (`AbstractCubeMob extends AgeableMob`, `AbstractCubeMob.java:42`):
//!   **18 ID_SIZE** (`AbstractCubeMob.java:44`, INT, defined default 1 →
//!   OMITTED from pairing when 1 — the `ai_deep.rs` slime-size read pattern).
//! - **Axolotl** (`Axolotl.java:87-89`): 18 VARIANT (INT), **19
//!   PLAYING_DEAD (BOOL)**, **20 FROM_BUCKET (BOOL)** — the 18 index is the
//!   `edge_spawn_nbt::int_variant_tags` contract (CITED).
//! - **Frog** (`Frog.java:77-78`): 18 VARIANT_ID (FROG_VARIANT holder — the
//!   `edge_spawn_nbt::registry_variant_tags` contract, CITED), **19
//!   TONGUE_TARGET_ID (OPTIONAL_UNSIGNED_INT)**.
//! - **Tadpole** chain `Tadpole → AbstractFish → WaterAnimal →
//!   PathfinderMob → Mob` (WaterAnimal/PathfinderMob define no accessors):
//!   **16 FROM_BUCKET (AbstractFish.FROM_BUCKET, `AbstractFish.java:37`)**,
//!   **17 AGE_LOCKED (`Tadpole.java:49`)**. Quirk: `Tadpole.fromBucket()`
//!   is a hardcoded `true` (`Tadpole.java:180-182`) and `setFromBucket` is
//!   a NO-OP (`:184-185`) — the wire value at 16 stays the defined default
//!   `false` forever (omitted from pairing); the BEHAVIOR gate
//!   (`removeWhenFarAway` via `AbstractFish.java:55-58`) is permanently
//!   closed. Wire-vs-behavior divergence — pinned by T4.
//! - Pairing packets carry ONLY non-default values
//!   (`SynchedEntityData.getNonDefaultValues` :103-116, `isSetToDefault` =
//!   `initialValue.equals(value)` :179-181); `set` marks dirty only on an
//!   actual change (`ObjectUtils.notEqual`, :68-74), so re-setting the same
//!   value sends nothing.
//! - `OPTIONAL_UNSIGNED_INT` wire encoding (`EntityDataSerializers.java:100-110`):
//!   `encode = value.orElse(-1) + 1` → **empty = 0, present = id + 1**. The
//!   harness decodes the raw varint (`MetaValue::OptUnsignedInt`).
//! - Pose ordinals (`Pose.java:13`): STANDING 0, **USING_TONGUE 9**.
//! - SoundSource ordinals (`SoundSource.java:5`): NEUTRAL 6, PLAYERS 7.
//!
//! # Air-supply contract (axolotl)
//!
//! - `handleAirSupply` (`Axolotl.java:281-292`): alive && !
//!   `isInWaterOrRain()` → air = pre − 1; when `shouldTakeDrowningDamage()`
//!   (air ≤ −20, `LivingEntity.java:506-508`) → air reset 0 +
//!   `hurtServer(dryOut(), 2.0F)`. Else → air = `getMaxAirSupply()` = 6000.
//!   `isInWaterOrRain` = water OR rain at the block/eye
//!   (`Entity.java:1727-1735` + `Level.isRainingAt`).
//! - NBT: write `putShort("Air", (short) air)` (`Entity.java:2253`), read
//!   `getIntOr("Air", getMaxAirSupply())` (`:2343`) — the summon key is
//!   `Air` (the `edge_residual_mobs` dry-out rows used `{Air:-15}`; the
//!   DAMAGE side of that contract is CITED there, this slice pins the WIRE
//!   side: index 1).
//! - `rehydrate()` (`Axolotl.java:294-298`): air + 1800 clamped to 6000
//!   (`REHYDRATE_AIR_SUPPLY = 1800` :94). The ONLY caller is
//!   `AbstractThrownPotion.affectEntitiesAround` (:138-148) for potions in
//!   the `minecraft:rehydrates_axolotls` tag — which is exactly
//!   `minecraft:water` (`data/minecraft/tags/potion/rehydrates_axolotls.json`);
//!   `Potions.WATER` has no effects (`Potions.java:12`). The AABB is the
//!   projectile's bbox inflated (4, 2, 4) (:113); `onHit` runs
//!   `affectEntitiesAround` on EVERY hit, block or entity (:82-90).
//!
//! # Play-dead contract (axolotl)
//!
//! - Trigger (`Axolotl.hurtServer` :429-437): `!isNoAi &&
//!   random.nextInt(3) == 0 && ((float) random.nextInt(3) < damage ||
//!   health/maxHealth < 0.5) && damage < health && isInWater() &&
//!   (source.getEntity() != null || source.getDirectEntity() != null) &&
//!   !isPlayingDead()` → `PLAY_DEAD_TICKS = 200` (`TOTAL_PLAYDEAD_TIME`
//!   :82). NO damage immunity exists: `super.hurtServer` runs unconditionally
//!   after the trigger block — the scout row's "invulnerability" premise is
//!   REFUTED by this build's source; the real protections are the halted
//!   move/look controls (`AxolotlMoveControl.tick` :612-618,
//!   `AxolotlLookControl.tick` :628-634), `canBeSeenAsEnemy` false (:493-495)
//!   and the ambient-sound suppression (:159-163).
//! - Mirror to the wire: `customServerAiStep` (:397-412) — brain.tick, then
//!   `AxolotlAi.updateActivity` (PLAY_DEAD activity first-valid,
//!   `AxolotlAi.java:87-98` + :58-60), then
//!   `setPlayingDead(memory present && > 0)` → index 19.
//! - `ValidatePlayDead` is registered in CORE (`AxolotlAi.java:67`,
//!   `ValidatePlayDead.java:12-30`): every brain tick `ticks > 0` →
//!   `set(ticks − 1)`, `ticks <= 0` → erase PLAY_DEAD_TICKS +
//!   HURT_BY_ENTITY + `useDefaultActivity`.
//! - `PlayDead.start` (`PlayDead.java:26-32`): erase WALK_TARGET +
//!   LOOK_TARGET, `addEffect(REGENERATION, 200, 0)`. The effect packet is
//!   NOT observable to a tracking observer in 26.3 (`LivingEntity.
//!   onEffectAdded` → passengers only, :1119-1138; `ServerEntity` has no
//!   effect path) — the OBSERVABLE consequence is the healing below.
//! - Duration derivation (anchored at the first TRUE wire tick T): hit sets
//!   200 between ticks; tick T: ValidatePlayDead 200→199, mirror TRUE;
//!   tick T+j: after the decrement the stored value is 200−(j+1) and the
//!   mirror reads `> 0` → TRUE for j = 0..198, and at T+199 the decrement
//!   stores 0 → mirror FALSE. So the FALSE update lands exactly at
//!   **T + 199** (199 ticks of true). Activity changes after brain.tick.
//!   PlayDead.java:14-32 also requires HURT_BY_ENTITY. HurtBySensor.java:
//!   19-39 runs every 20 ticks (Sensor.java:26-44). T+1 is the earliest
//!   start. Regeneration first ticks the following baseTick, then every
//!   50 ticks while injured (MobEffectInstance.java:203-220,
//!   RegenerationMobEffect.java:13-25). Measure from onset, not activation.
//! - Player.java:924-928,1168-1171 resets attack strength after each hit.
//!   Every eligible 0 < damage <= 1 punch has trigger probability at
//!   least 1/9, regardless of whether the low-health branch is reached.
//!   See play_dead_trigger_lattice for the conditional all-miss bound.
//!
//! # Bucket contract (axolotl + tadpole)
//!
//! - Capture (`Bucketable.bucketMobPickup` :93-127): held item must be
//!   `WATER_BUCKET` (`canBePickedUpWithBucket` :129-131) → pickup sound
//!   `getPickupSound()` at 1.0/1.0 (`Entity.playSound` :1604-1609 →
//!   NEUTRAL source), `saveToBucketTag`, `createFilledResult` into the hand,
//!   FILLED_BUCKET trigger, leash drop, **`discard()`** (RemoveEntities).
//!   Axolotl: `item.bucket.fill_axolotl` (`SoundEvents.java:256`); tadpole:
//!   `item.bucket.fill_tadpole` (:261).
//! - Axolotl `saveToBucketTag` (`Axolotl.java:455-468`): default data
//!   (NoAI/Silent/NoGravity/Glowing/Invulnerable/PersistenceRequired/Health,
//!   `Bucketable.java:31-62`) + the `AXOLOTL_VARIANT` item COMPONENT
//!   (`bucket.copyFrom(DataComponents.AXOLOTL_VARIANT, this)`) + Age +
//!   AgeLocked + HuntingCooldown in BUCKET_ENTITY_DATA.
//! - Release (`MobBucketItem.java:36-66`): use on the content fluid →
//!   `checkExtraContent` → `spawn`: `EntityType.create(..., BUCKET, ...)`
//!   with the stack config, then `loadFromBucketTag(tag)` +
//!   **`setFromBucket(true)`** → index 20 true for the axolotl (the tadpole's
//!   setter is a no-op — wire stays default false), `addFreshEntityWithPassengers`
//!   (AddEntity) + `playAmbientSound`. The empty sound is the item's
//!   `emptySound`: `item.bucket.empty_axolotl` / `item.bucket.empty_tadpole`
//!   (`Items.java:1481-1491`, `SoundEvents.java:249/254`), NEUTRAL 1.0/1.0
//!   (`MobBucketItem.playEmptySound` :44-47).
//! - The axolotl variant survives the round trip through the ITEM COMPONENT
//!   (`Axolotl.applyImplicitComponents` :319-332) — index 18 on release.
//!
//! # Frog tongue contract (NOT an entity in 26.3)
//!
//! - Physics/scout ledger confirmed: "Frog tongue is NOT an entity (AI
//!   behavior ShootTongue.java)" (`COVERAGE_ENTITIES.md` wave-1 physics
//!   synthesis; `unz` has no FrogTongue class) — `edge_proj3` (J-family
//!   projectile rows) does NOT own it; this slice owns it.
//! - Sensor (`FrogAttackablesSensor.java`): detection 10.0 (`closerThan`),
//!   scan rate 20 ticks with a `random.nextInt(20)` start delay
//!   (`Sensor.java:19,26-36,38-44` — DEFAULT_SCAN_RATE 20), requires
//!   `Frog.canEat(mob)` + not in UNREACHABLE_TONGUE_TARGETS →
//!   NEAREST_ATTACKABLE. `Frog.canEat` (`Frog.java:317-325`): an
//!   `AbstractCubeMob` target must have `getSize() == 1`; then the
//!   `minecraft:frog_food` ENTITY tag = slime + magma_cube
//!   (`data/minecraft/tags/entity_type/frog_food.json`).
//! - Explicit NBT selects finalize=false (SummonCommand.java:45-46,70-74).
//!   AbstractCubeMob.readAdditionalSaveData reads Size + 1 (:110-112).
//!   Pairing omits the default size 1 and transmits size 2 (index 18).
//! - **Croak tolerance (fixture law)**: the frog IDLE carries a `Croak`
//!   behavior (`FrogAi.java:80-86` RunOne priority 3; `Croak.java`): up to
//!   60 ticks of `Pose.CROAKING` (8) while idle on land. `Brain.
//!   getRunningBehaviors` (Brain.java:302-328) does NOT filter by active
//!   activity, so a croak in flight keeps ticking across the TONGUE switch
//!   and can DELAY `ShootTongue.checkExtraStartConditions` (`pose !=
//!   CROAKING`) by up to ~61 ticks → the tongue await window is 130 ticks.
//!   Negative rows therefore assert "NO pose update to 9 / no tongue-target
//!   set / no tongue-eat sounds / no damage" — NOT "zero pose updates"
//!   (a legitimate CROAKING 8 / STANDING 0 wobble is idle behavior, not the
//!   tongue contract).
//! - Activity (`FrogAi.java:113-115, 143-145`): TONGUE activity (priority
//!   0, requires ATTACK_TARGET) runs `StopAttackingIfTargetInvalid` +
//!   `ShootTongue(FROG_TONGUE, FROG_EAT)`; `updateActivity` order
//!   [TONGUE, LAY_SPAWN, LONG_JUMP, SWIM, IDLE]. StartAttacking (idle/swim
//!   priority 2) fills ATTACK_TARGET from NEAREST_ATTACKABLE when
//!   `canAttack` = `!isBreeding` (`FrogAi.java:139-141`).
//! - State machine (`ShootTongue.java:92-126`), anchored at the tongue tick
//!   T (MOVE_TO_TARGET case 0 fires when `target.distanceTo(body) < 1.75`):
//!   T: `entity.frog.tongue` sound (NEUTRAL, volume **2.0**, pitch **1.0**
//!   exact — `level.playSound(null, body, …)` :99), pose USING_TONGUE
//!   (`body.setPose` :100 → index 6), target PULLED toward the frog
//!   (`setDeltaMovement(vectorTo(body).normalize().scale(0.75))` :101),
//!   `eatAnimationTimer = 0`, state CATCH_ANIMATION. T+1..T+6:
//!   `eatAnimationTimer++ >= 6` false. T+7: the post-increment reads 6 →
//!   EAT_ANIMATION + `eatEntity` (:75-90): `entity.frog.eat` (NEUTRAL 2.0/1.0
//!   :76), `doHurtTarget` → `Mob.doHurtTarget` (`Mob.java:1494-1514`):
//!   damage = ATTACK_DAMAGE = **10.0** (`Frog.createAttributes` :276-278),
//!   empty hand → `createDamageSource()` → `mob_attack`
//!   (`LivingEntity.java:4394-4396` + `ItemStack.getDamageSource` :1227-1236
//!   with the default `getItemDamageSource` null, `Item.java:292-294`);
//!   `playAttackSound` is a NO-OP for frogs (`LivingEntity.java:2909`, no
//!   Frog override). A size-1 slime has 1 HP (`size²`,
//!   `AbstractCubeMob.java:95`) → dies → `remove(KILLED)` the SAME tick.
//!   T+8..T+10: `eatAnimationTimer` 7→10 (EAT_ANIMATION). The prey DIED at
//!   T+7, so the DONE branch is never reached in this slice: on T+8 the
//!   TONGUE activity's FIRST behavior `StopAttackingIfTargetInvalid`
//!   (`FrogAi.java:143-145` — the behavior list is ordered
//!   `[StopAttackingIfTargetInvalid, ShootTongue]`) runs BEFORE
//!   ShootTongue's `canStillUse` is consulted: `target.isAlive()` false →
//!   `attackTarget.erase()` (`StopAttackingIfTargetInvalid.java`) →
//!   `hasMemoryValue(ATTACK_TARGET)` false (`ShootTongue.java:55-57`) →
//!   `stop()` runs on the SAME tick T+8 (:69-73): erase ATTACK_TARGET,
//!   `eraseTongueTarget` (index 19 → wire 0), pose STANDING. The
//!   alternative DONE path — prey SURVIVES the bite: T+11 `>= 10` → DONE,
//!   `canStillUse` false at T+12 → stop at T+12 — is UNREACHABLE in these
//!   witnesses: the size-1 prey (1.0 HP) always dies to the single 10.0
//!   hit, so the asserted stop law is T+8 (= eat + 1). `tick()` re-sets
//!   the tongue target EVERY tick (:95) but the value is unchanged after
//!   the `start()` set → exactly one wire set (id+1) at start() tick
//!   T0 ≤ T (EQUAL when the prey is in range at start — F1/F2; EARLIER
//!   when MOVE_TO_TARGET approaches first — F3 phase 2) and one clear
//!   (0) at T+8. The pull (:101) is
//!   asserted only as "damage + kill land"; the exact pull displacement is
//!   NOT wire-separable against the slime's own jump AI (documented
//!   exclusion in the area doc). NOTE: wire metadata is sent only on
//!   CHANGE — after the T+8 stop a quiet frog emits NO further pose
//!   packets, so a stop predicate pinned at "≥ T+12" can time out even
//!   when stop() ran correctly at T+8 (round-2 frog reds, area doc).
//! - Timeout/limits: `TIME_OUT_DURATION = 100`, `CATCH_ANIMATION_DURATION =
//!   6`, `TONGUE_ANIMATION_DURATION = 10`, `EATING_DISTANCE = 1.75F`,
//!   `EATING_MOVEMENT_FACTOR = 0.75F`, unreachable-target cooldown 100 /
//!   max 5 (`ShootTongue.java:23-29`).
//!
//! # Frog fall damage (the −5 override)
//!
//! - `Frog.calculateFallDamage` (`Frog.java:306-308`) = super − 5
//!   (`FROG_FALL_DAMAGE_REDUCTION = 5` :79). Super
//!   (`LivingEntity.java:1962-1974`): `floor((fall + 1e-6 − SAFE_FALL) ×
//!   modifier × FALL_DAMAGE_MULTIPLIER)`; landing path
//!   `Block.fallOn` (`Block.java:468-471`): modifier 1.0, `fall()` source,
//!   reduced by the block's `fallDistanceReduction` (grass = 0 — only
//!   beds/mushroom-shelf blocks override it, `Blocks.java:289/823`);
//!   `causeFallDamage` (`LivingEntity.java:1898-1929`) hurts only when
//!   dmg > 0. The base formula + the cow 3.9/4/12 rows + the immune tag are
//!   the `edge_phys` contracts (CITED: `motion::cow_falling_*`); this slice
//!   pins the SUBCLASS OVERRIDE delta (frog vs cow at equal heights) and
//!   the below-threshold zero leg. Frog is NOT in `fall_damage_immune`
//!   (18-entry tag, grep-verified). SAFE_FALL 3.0 / multiplier 1.0 are the
//!   attribute defaults the `edge_phys` port uses.
//!
//! # Tadpole contract
//!
//! - `ticksToBeFrog = 24000` (`Tadpole.java:51`); plain `age` field
//!   (`:54`, NO wire surface) incremented +1 per `aiStep` while not
//!   age-locked (`:104-111` — runs even under NoAI: the increment is in
//!   `Tadpole.aiStep` itself, not the brain-gated path); NBT `Age` /
//!   `AgeLocked` (`:114-125`).
//! - Metamorphosis (`setAge` :235-241 → `ageUp()` :243-255): at
//!   `age >= 24000` → `convertTo(FROG, ConversionParams.single(this, false,
//!   false), …)`: create → copy position/motion (`ConversionType.SINGLE`) →
//!   finalizeConversion (the lambda: `finalizeSpawn(CONVERSION)` +
//!   `setPersistenceRequired` + `fudgePositionAfterSizeChange` +
//!   `entity.tadpole.grow_up` sound 0.15/1.0) → `addFreshEntity(newMob)` →
//!   `discard()` old (`Mob.java:1338-1367`) — AddEntity(frog) BEFORE
//!   RemoveEntities(tadpole), same tick.
//! - Variant of the converted frog: `Frog.finalizeSpawn`
//!   (`Frog.java:270-274`) → `VariantUtils.selectVariantToSpawn`
//!   (`VariantUtils.java:50-55`): cold/warm are biome-tag gated
//!   (`data/minecraft/frog_variant/{cold,warm}.json`, priority 1),
//!   temperate is the unconditional priority-0 fallback. The smolmc-flat
//!   biome is PLAINS (`FlatLevelGeneratorSettings.CODEC`
//!   `RegistryOps.retrieveElement(Biomes.PLAINS)`,
//!   `flat/FlatLevelGeneratorSettings.java:48` — the reference server uses
//!   the default flat preset, no biome override), and plains is in NEITHER
//!   tag → **temperate, deterministic**. (The NBT variant READ path is the
//!   `edge_spawn_nbt::registry_variant_tags` contract — CITED; the
//!   biome-SELECTION path is new here.)
//! - Feeding (`mobInteract` :157-171): `minecraft:frog_food` ITEM tag =
//!   `slime_ball` (`data/minecraft/tags/item/frog_food.json`) → `feed`
//!   (:217-221): consume 1, `ageUp(getSpeedUpSecondsWhenFeeding(ticksLeft))`,
//!   HAPPY_VILLAGER particle. Arithmetic
//!   (`AgeableMob.java:277-279` + `Tadpole.java:231-241`):
//!   `seconds = (int)((float)(ticksLeft / 20) * 0.1F)` (INTEGER division),
//!   `age += seconds * 20`. Feeding alone approaches 24000 but NEVER
//!   reaches it (`20·floor(floor(r/20)·0.1) == r` only for r = 0) — the
//!   `tadpole_feed_increment_matches_source_arithmetic` unit test pins the
//!   hand-computed sequence.
//! - Age lock (`mobInteract` :163-167 + `AgeableMob.java:79-101`):
//!   GOLDEN_DANDELION while `cooldown == 0` (tadpole passes `isBaby = true`
//!   always — :163; NOT in `cannot_be_age_locked` — that tag is
//!   zombie_horse/skeleton_horse/villager only) → `setAgeLockedData`
//!   (Tadpole's own :173-177): toggle index 17, **age reset to 0**,
//!   `ageLockParticleTimer = 40`; then `AgeableMob.setAgeLocked` consumes
//!   1, `setPersistenceRequired` when locking, and plays
//!   `item.golden_dandelion.use` / `.unuse` (PLAYERS source 7, 1.0/1.0, at
//!   `mob.blockPosition()`). The 40-tick timer blocks re-use
//!   (`canUseGoldenDandelion` cooldown gate) and decrements per aiStep with
//!   PAUSE_MOB_GROWTH / RESET_MOB_GROWTH particles every 2 ticks
//!   (`AgeableMob.java:229-243`) — the `edge_breed_growth` particle shapes
//!   (CITED), extended to the tadpole here.
//! - Bucket: `TADPOLE_BUCKET` + Age/AgeLocked in the bucket tag
//!   (`Tadpole.java:188-201`); release restores BOTH (`loadFromBucketTag`
//!   :197-201 — `setAge` may even convert at ≥ 24000, unreachable in
//!   practice) and leaves index 16 at the default false (no-op setter).
//! - Death: `shouldDropExperience() = false` (`:262-264`) → the XP gate at
//!   `LivingEntity.java:1664` (`lastHurtByPlayerMemoryTime > 0 &&
//!   shouldDropExperience() && MOB_DROPS`) yields NO orb on a player kill;
//!   the loot table `entities/tadpole` is EMPTY (`pools: &[]` — the
//!   `edge_loot2_rows` contract, CITED). `loot_xp_matrix` covers 9 species
//!   (cow/pig/sheep/chicken/zombie/skeleton/creeper/spider/enderman —
//!   amphibians NOT among them, grep-verified).
//! - Water: `WaterAnimal.handleAirSupply` (:38-50) — fish drown with the
//!   `drown` source (NOT dry_out) at air ≤ −20 from 300; the fixtures keep
//!   tadpoles/axolotls in water so the window never reaches that leg
//!   (300 → −20 is 320 ticks; every T-row window is bounded below that for
//!   the air-sensitive legs, and T2/T3 keep age-locked/stationary subjects
//!   in water regardless).
//!
//! # SmolMC surface (investigated 2026-12-13 at main `58a946a`;
//! RE-VERIFIED + PARTIALLY UNMASKED 2026-12-20 at main `1f246bd` — U6 wave)
//!
//! - `/summon` roster: `MobKind` = 39 kinds (`replication/mobs.rs` enum
//!   :44-172, `from_name` :175-219); the special-summon roster
//!   (`commands/handlers.rs summoned()` :1284+) covers 15+ projectiles
//!   (tnt/lightning_bolt/snowball/egg/ender_pearl/arrow/small_fireball/
//!   wither_skull/evoker_fangs/fireball/dragon_fireball/wind_charge/...);
//!   mob-roster MISS → `commands.summon.failed` (`handlers.rs:1506`);
//!   peaceful + hostile → `commands.summon.failed.peaceful`
//!   (`handlers.rs:1510`). `/summon` NOW CARRIES mob NBT
//!   (`WorldOp::SpawnMob` field list `handlers.rs:1514-1531`):
//!   equipment/body/stand/hang/veh/creeper/owner/NoAI(:1524)/no_gravity/
//!   uuid/health/anger/**Air**(:1529)/**Moistness**(:1530). Still dropped
//!   (field-list grep — the parser keys are explicit): Fire,
//!   home_radius, home_pos, Silent, Variant, Age, FromBucket. The old
//!   "carries NO mob NBT" claim is STALE.
//! - **Axolotl IS rostered** (U6 at `1f246bd`): enum `mobs.rs:109`,
//!   `from_name` :199 `"axolotl"`, NOT hostile (`is_hostile` :445-464
//!   omits it — no peaceful refusal); max_health 14.0 (:356-357),
//!   attack 2.0 (:550-551), dims (0.75, 0.42) (:412). The 2026-12-13
//!   "no axolotl MobKind" claim is STALE for the axolotl leg.
//! - **FROG/TADPOLE remain ABSENT** (Ruling C stands at `1f246bd`: no
//!   Frog/Tadpole arm in `from_name` :175-219 — grep) → their rows STAY
//!   MASKED (uniform setup-mask shape, `edge_tax_equine` precedent).
//! - Air/breath: the PLAYER air_supply remains (combat.rs:3012-3033,
//!   initial 300). NEW vs 2026-12-13: a MOB air field exists
//!   (`mobs.rs:802-804` `pub(super) air: Option<i32>`, default None
//!   :1196) and axolotl dry-out DAMAGE is implemented (`mobs.rs:2266-
//!   2300`: out of water `air -= 1`; at `<= -20` → reset 0 + 2.0
//!   `dry_out`) — but the air value is NEVER wire-synced: the mob
//!   pairing (`mobs.rs spawn_packets` :1002-1058) carries
//!   health/flags/equipment only (no index 1), grep finds no other
//!   mob-air packet path, and there is NO in-water reset
//!   (`mobs.rs:2269` comment "LIMIT: no water/rain recovery"). The old
//!   "NO mob air system, no dry_out applier" claim is STALE for the
//!   damage leg, TRUE for the WIRE leg.
//! - No play-dead / tongue / metamorphosis / convertTo / age-lock concept
//!   anywhere in production (grep RE-verified at `1f246bd`: `play_dead|
//!   tongue|metamorph|convert_to|ageUp` → zero hits outside
//!   vanilla_likeness).
//! - Buckets: NO Bucketable/mob-capture concept (grep RE-verified at
//!   `1f246bd`: only cow-milk buckets — `mobs/husbandry.rs:185+`,
//!   combat.rs MilkBucket).
//! - Splash potions ARE thrown (`combat.rs:7821-7900`
//!   `ThrowableKind::SplashPotion` + throw sound :7899-7900);
//!   `rehydrate` ABSENT (grep at `1f246bd`).
//! - Fall damage: PLAYER-only; mob fall damage absent (ENT-edge_phys-06).
//! => U6 OUTCOME (2026-12-20, `1f246bd`): the axolotl rows UNMASK (the
//!    summons succeed at the 39-kind roster) and run real assertions —
//!    A1-A3 defect reds (mob air never wire-synced), A4/A5 defect reds
//!    (no play-dead), A6 defect red (no Bucketable) — all MISSING per
//!    the per-row evidence notes. A7 RE-MASKED (setup requires
//!    `FromBucket:1b`, which the SpawnMob field list drops — U2 ruling)
//!    and A8 RE-MASKED (setup requires a tadpole summon, refused at
//!    `handlers.rs:1506` — Ruling C). The frog/tadpole legs STAY MASKED
//!    (kinds absent). Mask ID ENT-edge_tax_amphibian-01 UNCHANGED;
//!    masks are never omission grounds. Stock witnesses carry the
//!    contracts (axolotl 8/8 stock-first, threads=1, rc=0 at `1f246bd`).
//!
//! # Weather (air-row fixtures)
//!
//! A fresh world cannot start rain before `RAIN_DELAY` = 12000-180000 ticks
//! (`ServerLevel.java:195` + `tickWeather` :741-789), far beyond every
//! window here; the dry-land air rows still pin `weather clear`
//! (`WeatherCommand.java:20-43`, reply key `commands.weather.set.clear`) so
//! a reused world can never contaminate them.

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
pub(super) use crate::vanilla_likeness::harness::{Client, Event};

pub(super) use super::edge_tame2_support::*;

/// Scan `Cb::DamageEvent`s for `victim`: (tick, source_type, cause, direct)
/// — shared by the F-rows (tongue damage attribution) and T5 (player-attack
/// kill evidence).
pub(super) fn damage_events_of(ev: &[Event], victim: i32) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if id == victim => Some((e.tick, source_type, cause, direct)),
            _ => None,
        })
        .collect()
}

/// The phys fall ports + helpers, by explicit name (no glob: both chains
/// export `cmd`/`summon`/`dual` with different signatures — the same
/// disambiguation `edge_tax_equine` used for `data_pos3`).
pub(super) use super::edge_phys_support::{
    GROUND, META_AIR, META_HEALTH, fill, gamerule, healths, hit_ticks, living_fall,
    living_fall_damage, meta_ints, meta_values, setblock,
};

// ---------------------------------------------------------------------------
// Wire indices (inventory above; every value source-verified)
// ---------------------------------------------------------------------------

/// `Entity.DATA_AIR_SUPPLY_ID` — index 1, INT (`Entity.java:265`).
pub(super) const IDX_AIR: u8 = META_AIR;
/// `Entity.DATA_POSE` — index 6 (`Entity.java:270`).
pub(super) const IDX_POSE: u8 = 6;
/// `LivingEntity.DATA_HEALTH_ID` — index 9 (`LivingEntity.java:185`).
pub(super) const IDX_HEALTH: u8 = META_HEALTH;
/// `Axolotl.DATA_VARIANT` — index 18 (`Axolotl.java:87`).
pub(super) const AXO_IDX_VARIANT: u8 = 18;
/// `Axolotl.DATA_PLAYING_DEAD` — index 19 (`Axolotl.java:88`).
pub(super) const AXO_IDX_PLAYING_DEAD: u8 = 19;
/// `Axolotl.FROM_BUCKET` — index 20 (`Axolotl.java:89`).
pub(super) const AXO_IDX_FROM_BUCKET: u8 = 20;
/// `Frog.DATA_TONGUE_TARGET_ID` — index 19 (`Frog.java:78`).
pub(super) const FROG_IDX_TONGUE_TARGET: u8 = 19;
/// `AbstractFish.FROM_BUCKET` on the tadpole chain — index 16
/// (`AbstractFish.java:37`).
pub(super) const TAD_IDX_FISH_FROM_BUCKET: u8 = 16;
/// `Tadpole.AGE_LOCKED` — index 17 (`Tadpole.java:49`).
pub(super) const TAD_IDX_AGE_LOCKED: u8 = 17;
/// `AgeableMob.DATA_BABY_ID` — index 16 (`AgeableMob.java:30`).
pub(super) const AGEABLE_IDX_BABY: u8 = 16;

/// `Pose.STANDING` = 0, `Pose.USING_TONGUE` = 9 (`Pose.java:13`).
pub(super) const POSE_STANDING: i32 = 0;
pub(super) const POSE_USING_TONGUE: i32 = 9;

/// `Axolotl.getMaxAirSupply` = 6000 (`Axolotl.java:300-303`).
pub(super) const AXOLOTL_MAX_AIR: i32 = 6000;
/// `Axolotl.REHYDRATE_AIR_SUPPLY` = 1800 (`Axolotl.java:94`).
pub(super) const AXOLOTL_REHYDRATE: i32 = 1800;
/// `Axolotl.TOTAL_PLAYDEAD_TIME` = 200 (`Axolotl.java:82`).
pub(super) const AXOLOTL_PLAY_DEAD_TICKS: i32 = 200;
/// The wire duration of one play-dead episode: TRUE at T, FALSE at T+199
/// (derivation in the module doc).
pub(super) const PLAY_DEAD_WIRE_TRUE_TICKS: u64 = 199;
/// `Tadpole.ticksToBeFrog` = 24000 (`Tadpole.java:51`).
pub(super) const TAD_TICKS_TO_FROG: i32 = 24000;
/// `Frog.calculateFallDamage` reduction (`Frog.java:79,306-308`).
pub(super) const FROG_FALL_REDUCTION: i32 = 5;
/// `ShootTongue` tongue-tick → eat tick offset (`ShootTongue.java:112`:
/// `eatAnimationTimer++ >= 6` from 0).
pub(super) const TONGUE_TO_EAT_TICKS: u64 = 7;
/// tongue-tick → stop() tick offset for a prey that DIES from the bite
/// (every witness in this slice): the eat at T+7 kills the prey, so on
/// T+8 the TONGUE activity's FIRST behavior `StopAttackingIfTargetInvalid`
/// erases ATTACK_TARGET (`target.isAlive()` false) before
/// `ShootTongue.canStillUse` (`hasMemoryValue(ATTACK_TARGET)`) is
/// consulted → `stop()` runs on the SAME tick (derivation in the module
/// doc). The alternative DONE path (prey SURVIVES: T+11 → stop T+12) is
/// unreachable here — a size-1 prey has 1.0 HP and one 10.0 hit always
/// kills it.
pub(super) const TONGUE_TO_STOP_AFTER_EAT_TICKS: u64 = 8;
/// `Mob.getAmbientSoundInterval` for `Animal` = 120 (`Animal.java:127-129`).
pub(super) const AMBIENT_INTERVAL_ANIMAL: i32 = 120;
/// Minimum gap between two observed ambients of one entity. The reset
/// (`Mob.resetAmbientSoundTime` :341-343) sets the counter to −120; the
/// cadence roll (`Mob.baseTick` :327) compares `random.nextInt(1000) <
/// ambientSoundTime++` — at tick R+k after a reset at R the OLD counter
/// value is k−121, and a sound needs old ≥ 1 (nextInt ≥ 0) → the next
/// sound lands at R+122 at the EARLIEST → gaps ≥ 122, exact.
pub(super) const AMBIENT_MIN_GAP: u64 = 122;
/// `AbstractCubeMob.ID_SIZE` — index 18 on the cube-mob chain
/// (`AbstractCubeMob extends AgeableMob`: 16 BABY / 17 AGE_LOCKED /
/// 18 ID_SIZE; `AbstractCubeMob.java:44`, default 1 → OMITTED from
/// pairing when 1 — the `ai_deep.rs` slime-size observation pattern).
pub(super) const CUBE_IDX_SIZE: u8 = 18;
/// `Frog.DATA_VARIANT_ID` — index 18 (FROG_VARIANT holder;
/// `Frog.java:77`, the `edge_spawn_nbt::registry_variant_tags` contract).
pub(super) const FROG_IDX_VARIANT: u8 = 18;
/// Punch cadence: `LivingEntity.hurtServer` rejects a hit while
/// `invulnerableTime > 10` (20 after a hit, −1/tick) → ≥ 10 ticks; 12 keeps
/// a 2-tick margin against pump alignment.
pub(super) const PUNCH_INTERVAL: u64 = 12;
/// Bare-hand player attack damage = 1.0 (`Player.createAttributes`
/// ATTACK_DAMAGE base).
pub(super) const PUNCH_DAMAGE: f32 = 1.0;

// ---------------------------------------------------------------------------
// Fixture helpers (preconditions only — never the behavior under test)
// ---------------------------------------------------------------------------

/// A walled 5×5 water pen: water replaces the grass at y 63 over
/// (x0..x0+4, z0..z0+4); a stone ring at y 64-65 around it keeps AI mobs
/// inside (the pen walls are 2 high — mob pathing cannot cross). Interior
/// floor = water (1 deep); entities summoned at y 63.5 sit INSIDE the water
/// block (bbox intersect → `isInWater` true).
///
/// Fixture only: builds terrain via the backend-appropriate path (stock:
/// console `fill`/`setblock`; SmolMC: operator commands).
pub(super) async fn water_pen(
    b: &crate::vanilla_likeness::harness::backend::Backend,
    w: &Client,
    x0: i32,
    z0: i32,
) {
    fill(b, w, [x0, 63, z0], [x0 + 4, 63, z0 + 4], "water").await;
    for dx in -1..=5 {
        for dz in -1..=5 {
            let ring = dx == -1 || dx == 5 || dz == -1 || dz == 5;
            if !ring {
                continue;
            }
            for y in 64..=65 {
                setblock(b, w, [x0 + dx, y, z0 + dz], "stone").await;
            }
        }
    }
}

/// A SEALED 1×1 cell: stone walls on the full ring around (cx, cz) at
/// y 64-65 (interior keeps its grass floor). An AI mob inside can neither
/// path out nor see sky-adjacent walk targets — used to freeze the
/// water/land state of a sound-variant subject.
pub(super) async fn sealed_cell(
    b: &crate::vanilla_likeness::harness::backend::Backend,
    w: &Client,
    cx: i32,
    cz: i32,
) {
    for dx in -1..=1 {
        for dz in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            for y in 64..=65 {
                setblock(b, w, [cx + dx, y, cz + dz], "stone").await;
            }
        }
    }
}

/// One water block replacing the grass at (x, 63, z) — the bucket-release
/// target (a 1-deep puddle; `MobBucketItem.emptyContents` requires the
/// content fluid at the clicked position).
pub(super) async fn water_cell(
    b: &crate::vanilla_likeness::harness::backend::Backend,
    w: &Client,
    x: i32,
    z: i32,
) {
    setblock(b, w, [x, 63, z], "water").await;
}

/// `weather clear` (the dry-land air rows' contamination guard;
/// `WeatherCommand.java:20-43` replies `commands.weather.set.clear`).
pub(super) async fn weather_clear(
    b: &crate::vanilla_likeness::harness::backend::Backend,
    w: &Client,
) {
    cmd(b, w, "weather clear", "commands.weather.set.clear").await;
}

/// Give the op player one splash water bottle:
/// `minecraft:splash_potion[minecraft:potion_contents={potion:"minecraft:water"}]`.
/// The water potion exists (`Potions.java:12`, no effects) and is the ONLY
/// member of `minecraft:rehydrates_axolotls`. Stock runs the raw
/// `/item replace`; SmolMC has no component syntax for `/item` (the leg is
/// summon-masked earlier anyway — callers summon FIRST).
pub(super) async fn give_splash_water(
    b: &crate::vanilla_likeness::harness::backend::Backend,
    c: &Client,
    name: &str,
) {
    cmd(
        b,
        c,
        &format!(
            "item replace entity {name} hotbar.0 with minecraft:splash_potion[minecraft:potion_contents={{potion:\"minecraft:water\"}}] 1"
        ),
        "commands.item.entity.replace.success.single.known_item",
    )
    .await;
    b.refresh_inventory(c).await;
}

/// One bare-hand punch: `ServerboundAttackPacket` + ClientTickEnd
/// (the `edge_mobcombat_ignite` strike pattern).
pub(super) async fn punch(
    b: &crate::vanilla_likeness::harness::backend::Backend,
    c: &Client,
    id: i32,
) {
    c.send_all(vec![out::attack(id), out::client_tick_end()]);
    b.quiet().await;
}

/// The AddEntity UUID of `id` (for `/data get entity`).
pub(super) fn uuid_of(ev: &[Event], id: i32) -> [u8; 16] {
    ev.iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id: e_id, uuid, .. } if e_id == id => Some(uuid),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no AddEntity for #{id} in the observed window"))
}

/// Read a plain-field integer (`Age`, …) through `/data get entity <uuid>
/// <path>` — the `edge_drops_support::data_get` reader (stock + SmolMC
/// command paths; the SmolMC leg is summon-masked earlier in every row).
pub(super) async fn data_age(
    b: &crate::vanilla_likeness::harness::backend::Backend,
    c: &Client,
    uuid: [u8; 16],
    path: &str,
) -> i32 {
    let s = data_get(b, c, uuid, path).await;
    s.parse::<i32>()
        .unwrap_or_else(|_| panic!("`/data get entity … {path}` returned non-integer `{s}`"))
}

// ---------------------------------------------------------------------------
// Typed entity-data extractors (the harness decodes each serializer to a
// DISTINCT MetaValue variant — packets.rs read_meta :885-923 — so the
// INT-only `meta_ints` PANICS on the others; these are the typed views)
// ---------------------------------------------------------------------------

/// BOOLEAN stream (`MetaValue::Bool`): PLAYING_DEAD (axolotl 19),
/// FROM_BUCKET (axolotl 20 / tadpole-chain 16), BABY (16), AGE_LOCKED (17).
pub(super) fn bools(ev: &[Event], id: i32, index: u8) -> Vec<(u64, bool)> {
    meta_values(ev, id, index)
        .into_iter()
        .map(|(t, v)| match v {
            MetaValue::Bool(x) => (t, x),
            other => panic!("entity data {index} of #{id} is not a BOOLEAN: {other:?}"),
        })
        .collect()
}

/// POSE stream (`MetaValue::Pose` ordinal — `Pose.java:13`: STANDING 0,
/// CROAKING 8, USING_TONGUE 9).
pub(super) fn poses(ev: &[Event], id: i32) -> Vec<(u64, i32)> {
    meta_values(ev, id, IDX_POSE)
        .into_iter()
        .map(|(t, v)| match v {
            MetaValue::Pose(x) => (t, x),
            other => panic!("pose of #{id} is not a POSE: {other:?}"),
        })
        .collect()
}

/// OPTIONAL_UNSIGNED_INT stream (`MetaValue::OptUnsignedInt`, raw varint —
/// `EntityDataSerializers.java:100-110`: empty = 0, present = id + 1). The
/// frog tongue-target (index 19) contract.
pub(super) fn opt_uints(ev: &[Event], id: i32, index: u8) -> Vec<(u64, i32)> {
    meta_values(ev, id, index)
        .into_iter()
        .map(|(t, v)| match v {
            MetaValue::OptUnsignedInt(x) => (t, x),
            other => panic!("entity data {index} of #{id} is not OPTIONAL_UNSIGNED_INT: {other:?}"),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Pure arithmetic (transcriptions of the vanilla integer/float semantics —
// self-checked against hand-computed values; NOT an oracle import)
// ---------------------------------------------------------------------------

/// `AgeableMob.getSpeedUpSecondsWhenFeeding` (`AgeableMob.java:277-279`):
/// `(int) ((float) (ticksUntilAdult / 20) * 0.1F)` — INTEGER division,
/// then a float multiply, then truncation.
pub(super) fn feed_seconds(ticks_left: i32) -> i32 {
    ((ticks_left / 20) as f32 * 0.1f32) as i32
}

/// One feed's age increment: `Tadpole.ageUp(seconds)` → `seconds * 20`
/// (`Tadpole.java:231-233`).
pub(super) fn feed_increment(age: i32) -> i32 {
    feed_seconds(TAD_TICKS_TO_FROG - age) * 20
}

/// VANILLA: `AgeableMob.getSpeedUpSecondsWhenFeeding` (AgeableMob.java:277-279)
/// + `Tadpole.setAge/ageUp` (Tadpole.java:231-241): the feed increment is
/// `20 · (int)((float)((24000 − age)/20) · 0.1F)` with INTEGER division.
/// EXPECT: the hand-computed opening of the feed sequence from age 0:
/// 2400, then 4560, 6500, 8240, 9800, 11220, 12480, 13620, 14640, 15560 —
/// and feeding alone NEVER reaches 24000 (the increment of a positive
/// remainder r is `20·floor(floor(r/20)·0.1) < r` unless r = 0).
/// WHY: Java `(int)` truncates toward zero; the sequence is strictly
/// increasing and converges to 24000 from below without attaining it.
/// DETECTS: an off-by-one in the 20-tick grouping, a ceiling instead of a
/// truncation, or a wrong final multiplier. NOTE: float division is NOT a
/// discriminator for this formula — an exhaustive check over the whole
/// reachable range (0..=24000, true f32 semantics via rustc) shows
/// `(n/20) as f32 · 0.1F` and `(n as f32/20.0) · 0.1F` truncate
/// identically at EVERY input (the remainder only shifts the product by
/// < 0.1 s, and the integer-division argument is always a multiple of
/// 0.1 s, so no truncation boundary is ever crossed). The integer
/// division is pinned by the sequence values themselves.
/// LIMITS: pure arithmetic; the wire-level consequences are pinned by T2.
#[test]
fn tadpole_feed_increment_matches_source_arithmetic() {
    // Per-step verification against the hand-computed cumulative ages.
    let mut a = 0i32;
    for want in expected_opening() {
        a += feed_increment(a);
        assert_eq!(a, want, "the feed sequence from age 0 diverges at {want}");
    }
    // Never attain 24000 by feeding alone: 200 more feeds keep it below.
    for _ in 0..200 {
        a += feed_increment(a);
        assert!(
            a < TAD_TICKS_TO_FROG,
            "feeding alone must NEVER reach 24000 (got {a})"
        );
    }
    // The ±1-alignment invariance the T2 rows rely on: when
    // `age % 20 != 0`, increment(age) == increment(age + 1) (the integer
    // division loses the 1-tick difference).
    for probe in [2i32, 3, 12345] {
        assert_ne!(probe % 20, 0, "probe {probe} must not be a multiple of 20");
        assert_eq!(
            feed_increment(probe),
            feed_increment(probe + 1),
            "probe {probe}: the ±1 feed-increment invariance must hold"
        );
    }
}

/// The hand-computed opening of the feed sequence from age 0 (module doc):
/// each entry is the CUMULATIVE age after that many feeds.
fn expected_opening() -> [i32; 10] {
    [
        2400, 4560, 6500, 8240, 9800, 11220, 12480, 13620, 14640, 15560,
    ]
}

/// VANILLA: Axolotl.hurtServer:429-437 tests nextInt(3)==0 and
/// nextInt(3)<damage OR health/max<0.5. Player.java:924-928,1168-1171,
/// 1801-1821 resets the ticker: a same-tick follower deals 0.208, not 1.
/// EXPECT: even if every eligible punch stays in the 1/9 branch, the
/// conditional independent-roll miss probability stays below 0.0005.
/// DETECTS: drift of the schedule budget. Does not establish hit delivery.
#[test]
fn play_dead_trigger_lattice() {
    let miss = (8.0f64 / 9.0).powi(PUNCH_ROUNDS * PUNCH_TARGETS as i32);
    assert!(
        miss < 0.0005,
        "65 eligible attempts, worst-case miss rate {miss}"
    );
}
pub(super) const PUNCH_ROUNDS: i32 = 13;
pub(super) const PUNCH_TARGETS: usize = 5;
