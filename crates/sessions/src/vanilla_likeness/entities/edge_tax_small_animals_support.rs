//! `edge_tax_small_animals` support — the TYPE-AXIS SMALL-ANIMALS family
//! (cat collar/lying/beg-for-food; ocelot trusting flag; fox trusted list /
//! flags / spawn-egg + breeding trust; bee anger / nectar / sting; rabbit
//! killer-rabbit contract). Status: AWAITING VALIDATION.
//!
//! U3 2026-12-20 (unmask wave): the BEE leg is UNMASKED — Bee IS rostered
//! (39 kinds; `"bee"` arm mobs.rs:198) and the bee rows' mask was EMERGENT
//! (the shared `summon` helper's success assert), so the 3 bee rows now
//! execute real assertions (defect reds carried where the wire surface is
//! missing — never re-masked). The cat/ocelot/fox/rabbit legs KEEP their
//! setup mask (those kinds are verified ABSENT from the roster — mechanism
//! wording in the SmolMC-surface section below).
//!
//! All paths below are relative to `unz/net/minecraft/` (and `unz/data/` for
//! tags/loot). This module holds ONLY helpers + constants + the wire-shape
//! inventory; every scenario lives in `edge_tax_small_animals_cat.rs` /
//! `edge_tax_small_animals_fox.rs` / `edge_tax_small_animals_bee.rs` /
//! `edge_tax_small_animals_rabbit.rs` with its own VANILLA/PATH/EXPECT/WHY/
//! DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! `edge_tax_small_animals_support` chains `edge_tax_equine_support::*`,
//! which chains `edge_tame2_support::*` → `edge_breed_support::*` →
//! `edge_drops_support::*` (the same chain equine used). Available from the
//! chain: `dual!` (one SmolMC test + one `#[ignore]`d stock witness per
//! scenario), `op_player`, `cmd`, `poke`, `steps`, `await_event`,
//! `await_event_bulk`, `bulk_steps`, `sounds_named`, `added`, `removed_at`,
//! `inventory`, `clear`, `slot`, `meta_bool/byte/int/float`,
//! `summon_wait_frac`, `summon_wait_trim`, `frac_coord`, `pen3`,
//! `set_passengers_events`, `event_codes`, `has_event`, `set_difficulty`,
//! `sound_reports`, `assert_one_sound_exact`,
//! `assert_one_sound_volume_range`, `uuid_nbt_ints`, `data_pos3`.
//! `gamerule` (edge_phys_support) and `combat::{health, assert_health}` are
//! imported directly (both already cross-area-imported by edge_phys/edge_ride).
//!
//! # Wire-index inventory (declaration order — `SynchedEntityData.defineId`
//! assigns ids through the class tree; the layout is VERIFIED against the
//! committed `edge_spawn_nbt`/`edge_tame2`/`edge_breed_tame` layouts)
//!
//! - Entity 0-7 (SHARED_FLAGS 0, AIR_SUPPLY 1, CUSTOM_NAME 2,
//!   CUSTOM_NAME_VISIBLE 3, SILENT 4, NO_GRAVITY 5, POSE 6, TICKS_FROZEN 7 —
//!   `Entity.java:257-271`).
//! - LivingEntity 8-14, static-field declaration order
//!   (`LivingEntity.java:184-190`): LIVING_ENTITY_FLAGS 8, HEALTH **9**,
//!   EFFECT_PARTICLES 10, EFFECT_AMBIENCE_ID 11, ARROW_COUNT 12,
//!   **STINGER_COUNT 13**, SLEEPING_POS 14. (`defineSynchedData`
//!   `LivingEntity.java:325-333` orders the VALUES, the static order the
//!   INDICES; health 9 is the layout `edge_spawn_nbt`/equine established.)
//! - Mob 15 (flags); AgeableMob 16 (baby) / 17 (age-locked);
//!   TamableAnimal 18 (flags: SITTING 0x01, TAMED 0x04 —
//!   `TamableAnimal.java:42`, `edge_breed_tame` layout) / 19 (OWNERUUID,
//!   OPTIONAL_LIVING_ENTITY_REFERENCE → harness `MetaValue::OptUuid`).
//! - Subclass accessors (each subclass calls `super.defineSynchedData` first;
//!   the INDICES follow each subclass's own static-field order):
//!   - `Cat` (`Cat.java:84-88`): the declaration order is VARIANT (84) /
//!     IS_LYING (85) / RELAX_STATE_ONE (86) / COLLAR (87) / SOUND_VARIANT
//!     (88), so DATA_VARIANT_ID **20** (cited —
//!     `edge_spawn_nbt::registry_variant_tags` pins all 11 `cat_variant`
//!     registry values at index 20), IS_LYING **21**, RELAX_STATE_ONE
//!     **22**, DATA_COLLAR_COLOR **23** (INT = `DyeColor.getId()`; default
//!     RED 14 omitted — `Cat.java:90,215`), DATA_SOUND_VARIANT_ID **24**.
//!     STOCK-VERIFIED 2026-12-13: the first stock run paired a blue-dye
//!     collar at index 23 (`(23, Int(11))` — smallanimals_stock1.log); an
//!     earlier draft of this doc assumed the sound-variant-before-lying
//!     order and was REFUTED by that run.
//!   - `Ocelot` (`Ocelot.java:65`): DATA_TRUSTING **18** (BOOLEAN; default
//!     false omitted — `edge_breed_tame` asserted 18 via the FEED path; the
//!     NBT-load path is new here).
//!   - `Fox` (`Fox.java:114-125`): DATA_TYPE_ID **18** (cited —
//!     `edge_spawn_nbt::int_variant_tags` pins `Type:"red"` default-omitted /
//!     `Type:"snow"` = 1), DATA_FLAGS_ID **19** (BIT layout
//!     `Fox.java:118-121,464-495`: SITTING 0x01, CROUCHING 0x04, INTERESTED
//!     0x08, POUNCING 0x10, SLEEPING 0x20, FACEPLANTED 0x40, DEFENDING
//!     0x80), DATA_TRUSTED_ID_0 **20** / DATA_TRUSTED_ID_1 **21**
//!     (OPTIONAL_LIVING_ENTITY_REFERENCE → OptUuid; up to TWO trusted
//!     entities — `Fox.java:425-432`).
//!   - `Bee` (`Bee.java:105-106`): DATA_FLAGS_ID **18** (BITS
//!     `Bee.java:502-528`: ROLLING 0x02, HAS_STUNG 0x04, HAS_NECTAR 0x08),
//!     DATA_ANGER_END_TIME **19** (LONG; default -1 =
//!     `NeutralMob.NO_ANGER_END_TIME` — `NeutralMob.java:18,172` defines it
//!     via `Bee.java:172`).
//!   - `Rabbit` (`Rabbit.java:98`): DATA_TYPE_ID **18** ONLY (INT =
//!     `Rabbit.Variant.id`; BROWN 0 default omitted — cited
//!     `edge_spawn_nbt::int_variant_tags` rows 0-5/99/7). The EVIL (99)
//!     contract is BEHAVIORAL (attributes/goals/name — `Rabbit.setVariant`
//!     `Rabbit.java:400-416`), not a new wire row.
//!
//! # NBT-load contracts (the deterministic summon surfaces)
//!
//! - **Cat owner/tame**: `TamableAnimal.readAdditionalSaveData`
//!   (`TamableAnimal.java:67-85`): `EntityReference.readWithOldOwnerConversion
//!   (input, "Owner", level)` — a UUID int array `[I;a,b,c,d]`
//!   (`UUIDUtil.CODEC`, `EntityReference.java:134-140`) — if present:
//!   owner set + `setTame(true, false)` (flag 0x04). No owner → untamed.
//!   `Sitting` boolean → orderedToSit. So `{Owner:[I;...]}` summons a TAMED,
//!   OWNED cat with NO RNG (the `edge_breed_tame` feed path stays cited).
//! - **Cat collar**: `Cat.readAdditionalSaveData` (`Cat.java:229-236`):
//!   `CollarColor` via `DyeColor.LEGACY_ID_CODEC` = `Codec.BYTE.xmap(DyeColor::byId,
//!   ...)` (`DyeColor.java:48-50`); `DyeColor.BY_ID` = `ByIdMap.continuous(...,
//!   OutOfBoundsStrategy.ZERO)` (`DyeColor.java:36-38`, `ByIdMap.java:83-95`
//!   case 0) → OUT-OF-RANGE ids map to `sortedValues[0]` = **WHITE (0)**, NOT
//!   the default RED and NOT a clamp to BLACK. `.orElse(DEFAULT)`
//!   (`Cat.java:235`) only fires when the codec yields EMPTY — impossible for
//!   any byte through the ZERO strategy (byId never returns null), so
//!   `{CollarColor:99}`/`{CollarColor:-1}` load WHITE. Default 14 omitted
//!   from pairing (non-default values only — `ServerEntity.java:97`).
//! - **Fox trusted**: `Fox.readAdditionalSaveData` (`Fox.java:444-457`):
//!   `Trusted` = `TRUSTED_LIST_CODEC` (`Fox.java:144`:
//!   `EntityReference.codec().listOf()`) → SNBT list of UUID int arrays
//!   `[[I;a,b,c,d],...]`, filled into slot 0 then slot 1 IN ORDER
//!   (`Fox.addTrustedEntity` 425-432). `Sleeping`/`Sitting`/`Crouching`
//!   booleans → flag bits 0x20/0x01/0x04 (`Fox.java:449-452`).
//! - **Bee anger**: `NeutralMob.readPersistentAngerSaveData`
//!   (`NeutralMob.java:42-61`): `anger_end_time` LONG absolute →
//!   setPersistentAngerEndTime; else legacy `AngerTime` INT →
//!   `setTimeToRemainAngry(v)` = `gameTime + v` (22-24); `angry_at` =
//!   EntityReference int array → persistentAngerTarget + **`setTarget`
//!   resolved at load** (57-60, server-side). `isAngry()` = endTime > 0 &&
//!   endTime − gameTime > 0 (131-141).
//! - **Bee state**: `Bee.readAdditionalSaveData` (`Bee.java:219-230`):
//!   `HasNectar`/`HasStung` booleans → flags 0x08/0x04 (502-520);
//!   `TicksSincePollination`/`CannotEnterHiveTicks`/`CropsGrownSincePollination`
//!   ints are PLAIN fields (NO wire surface — recorded, not asserted).
//! - **Ocelot trusting**: `Ocelot.readAdditionalSaveData`
//!   (`Ocelot.java:88-94`): `Trusting` boolean → DATA_TRUSTING 18.
//! - **Rabbit type**: `Rabbit.readAdditionalSaveData` (`Rabbit.java:323-328`):
//!   `RabbitType` via `Variant.LEGACY_CODEC` (`Rabbit.java:703-707`:
//!   `Codec.INT.xmap(ByIdMap.sparse(...)::apply, ...)` — sparse map, unknown
//!   → DEFAULT BROWN; cited `edge_spawn_nbt` rows). `setVariant`
//!   (`Rabbit.java:400-416`) is the EVIL behavior switch (below).
//!
//! # Killer rabbit (EVIL 99 — `Rabbit.setVariant` 400-416)
//!
//! - EVIL branch: `ARMOR.setBaseValue(8.0)` (402 — ARMOR is SYNCABLE
//!   `Attributes.java:12`, so the instance materializes BEFORE pairing and
//!   the pairing bundle carries it — the equine H6 lazy-instance pattern:
//!   `AttributeMap.getInstance` computeIfAbsent, `ServerEntity.java:345-352`
//!   sends only INSTANTIATED syncable attributes, non-empty);
//!   `MeleeAttackGoal(this, 1.4, true)` goal 4 (403);
//!   `HurtByTargetGoal.setAlertOthers` target 1 (404);
//!   `NearestAttackableTargetGoal<Player>` + `<Wolf>` target 2 (405-406 —
//!   ctor `(mob, type, mustSee)` → randomInterval 10 → `reducedTickDelay(10)`
//!   = 5, range = follow_range 32 default `Attributes.java:27`; canUse
//!   re-rolls `nextInt(5) != 0` on each canUse evaluation — canUse runs on the EVEN id-based ticks only (`Mob.java:791-805`; `NearestAttackableTargetGoal.java:44-45`);
//!   ATTACK_DAMAGE transient modifier `"evil"` +5.0 ADD_VALUE (407 —
//!   TRANSIENT modifiers do NOT touch the BASE: console `base get` still
//!   reports 3.0; the final 8.0 = 3 + 5 is observable only through real
//!   damage); custom name `entity.minecraft.killer_bunny` when unnamed
//!   (408-410 — `KILLER_BUNNY` 104; the name is ENTITY DATA index 2,
//!   non-default at pairing → in the pairing bundle).
//! - Non-EVIL branch: `removeModifier("evil")` only (412) — a brown rabbit
//!   materializes NO syncable instance at load → EMPTY pairing bundle (no
//!   UpdateAttributes at pairing; the later 1-packet movement_speed dirty
//!   sync is the `attr_base` 1-packet class — cited).
//! - Attack path: `MeleeAttackGoal` (`MeleeAttackGoal.java`): canUse throttled
//!   20 game-ticks (35-53); `ticksUntilNextAttack = 0` at start (85) → first
//!   attack as soon as `isWithinMeleeAttackRange` (Mob.java:1459-1473:
//!   DEFAULT_ATTACK_REACH = sqrt(2.04) − 0.6 ≈ 0.82829 over the attack
//!   bbox) + LOS; cooldown `adjustedTickDelay(20)` = 20 (MeleeAttackGoal.java:146-148; `requiresUpdateEveryTick()` true :101-103 → Goal.java:48-49, no halving).
//!   `Mob.doHurtTarget` (1493-1519): dmg = `getAttributeValue(ATTACK_DAMAGE)`
//!   = 8.0 for EVIL; `weaponItem.getDamageSource` (empty → `mob_attack`);
//!   `playAttackSound` (1514) → EVIL-only `RABBIT_ATTACK` 1.0/(0.8,1.2)
//!   (`Rabbit.java:350-355`). Player-side difficulty scaling
//!   (`Player.java:689-700`, `sting.json`/`mob_attack.json` scaling
//!   `when_caused_by_living_non_player`): EASY min(d/2+1, d), HARD d·1.5 →
//!   EVIL 8.0: EASY 5.0 / NORMAL 8.0 / HARD 12.0.
//! - EVIL jump-attack: `customServerAiStep` (`Rabbit.java:240-249`): onGround
//!   && EVIL && jumpDelayTicks == 0 && target && distSqr < 16 → face +
//!   moveControl toward target + `startJumping()` (209-213: setJumping(true)
//!   → `RABBIT_JUMP` 1.0/((rand−rand)·0.2+1)·0.8 ∈ (0.64, 0.96) open
//!   (200-207); jumpDuration 15) + wasOnGround = true. Landing →
//!   `checkLandingDelay` (294-297) → delay 10 (speed 1.4 < 2.2 — 290-292).
//!   `jumpFromGround` (173-189): moveRelative(0.1, (0, 1.5 adult, 1)) +
//!   broadcast **EntityEvent 1** server-side (185-187).
//! - EVIL never flees: `RabbitAvoidEntityGoal.canUse` requires
//!   `variant != EVIL` (`Rabbit.java:608-611`) — the player/wolf/monster
//!   avoid goals (134-136) are dead for EVIL.
//!
//! # Bee sting (the B-file contract)
//!
//! - Anger source: `startPersistentAngerTimer` (`Bee.java:432-434`) samples
//!   `PERSISTENT_ANGER_TIME` = `TimeUtil.rangeOfSeconds(20, 39)` (135) →
//!   400-780 ticks (RNG — the NBT `AngerTime` form bypasses it with a
//!   caller-chosen value). `stopBeingAngry` (`NeutralMob.java:158-163`):
//!   lastHurtBy null + target null + anger end −1.
//! - Targeting: `BeeBecomeAngryTargetGoal` (`Bee.java:1401-1427`):
//!   `NearestAttackableTargetGoal<Player>(bee, 10→5, mustSee, false,
//!   bee::isAngryAt)`; `canUse` needs `isAngry && !hasStung` (1420-1427);
//!   `isAngryAt` (`NeutralMob.java:115-125`) = persistentAngerTarget
//!   matches (or UNIVERSAL_ANGER + angry + no target — gamerule default
//!   false, `GameRules.java` cited equine).
//! - Attack: `BeeAttackGoal` (`Bee.java:722-738`): MeleeAttackGoal +
//!   `isAngry && !hasStung` gates (731,736).
//! - `Bee.doHurtTarget` (`Bee.java:232-262`): dmg = `(int)
//!   getAttributeValue(ATTACK_DAMAGE)` = 2 (2.0 base — `Bee.java:548`);
//!   `damageSources().sting(this)` (234 — `DamageTypes.STING`,
//!   `DamageSources.java:192-194`; `sting.json` scaling
//!   `when_caused_by_living_non_player`); on wasHurt: stinger count +1 on
//!   the target (242 — `LivingEntity.setStingerCount`, index 13 SYNCABLE
//!   INT); POISON `poisonTime·20` ticks amp 0: NORMAL 10s→200, HARD 18s→360,
//!   EASY 0 (243-253); `setHasStung(true)` (256 — flag 0x04);
//!   `stopBeingAngry()` (257 — anger end −1); `BEE_STING` 1.0/1.0 (258 —
//!   `SoundEvents.java:185`). ONE sting per bee (the !hasStung gates).
//! - Rolling flag: `Bee.aiStep` (`Bee.java:468-492`): AFTER
//!   `super.aiStep()` (which ends in `serverAiStep()` — goals,
//!   `LivingEntity.java:3255-3264`), `shouldRoll = isAngry && !hasStung &&
//!   target != null && target.distanceToSqr(this) < 4.0` (484) →
//!   `setRolling` (flag 0x02). Geometry: bee half-width 0.275
//!   (`EntityTypes.java:170` sized 0.55×0.5) + player 0.3 + reach 0.82829 →
//!   melee starts ≈1.404 center distance; rolling starts < 2.0 → an
//!   approaching bee (from ≥ 2) is rolling for several ticks before the
//!   first sting (flight speed 0.6·... `BeeAttackGoal` speed 1.0 mod ×
//!   FLYING_SPEED 0.6 — `Bee.java:548`), so the 0x02 row is observed
//!   BEFORE the 0x04 row.
//! - Stinger decay: `LivingEntity` tick (2930-2941): count > 0 →
//!   `removeStingerTime = 20·(30 − count)` then decrement per expiry
//!   (count 1 → 580 ticks — beyond every window here; cited in docs).
//!
//! # Cat lying / purr (the cat-file bed row)
//!
//! - `CatLieOnBlockGoal` (goal 5 — `Cat.java:117`;
//!   `CatLieOnBlockGoal.java`): canUse = tame && !orderedToSit && !lying &&
//!   `MoveToBlockGoal.canUse` (searchRange 8, verticalSearchStart −2,
//!   `CatLieOnBlockGoal.java:13-26`); valid target = empty above + block in
//!   `BlockTags.CATS_CAN_LIE_ON` = `#minecraft:beds`
//!   (`data/minecraft/tags/block/cats_can_lie_on.json`); tick: reached →
//!   `setLying(true)` (IS_LYING 21). `CatSitOnBlockGoal` (goal 7) targets
//!   beds too but its MOVE flag conflicts with the lying goal's MOVE flag
//!   (`MoveToBlockGoal` flags MOVE+JUMP — `MoveToBlockGoal.java:35`; the
//!   selector evaluates priority 5 first) — the lying goal owns the bed.
//! - **SCAN REFUTATION (stock, 2026-12-13 — TWO runs)**: the positive
//!   same-level-bed lying is UNREACHABLE in 26.3 — `findNearestBlock`
//!   (`MoveToBlockGoal.java:113`) alternates `y = y > 0 ? -y : 1 - y` from
//!   `verticalSearchStart = -2` (`CatLieOnBlockGoal.java:17`) while
//!   `y <= 6`; the simulated y-offsets are **{-3, 2, -4, 3, -5, 4, -6, 5,
//!   -7}** — 0 and +1 are SKIPPED, so a bed at the cat's own level is
//!   never a target. Stock kept the tamed cat stationary (MoveEntity
//!   [0,0,0]) for 200+ ticks with ZERO index-21 rows (bed placement
//!   confirmed server-side). Every scannable offset (+2..+5 / -3..-7) is
//!   unreachable by cat pathfinding on a flat world — the positive path
//!   needs a staircase/pillar fixture (out of budget; recorded). The
//!   cat-file bed row therefore pins the NEGATIVE contract.
//! - Purr: `Cat.handleLieDown` (`Cat.java:308-311`): while
//!   `isLying() || isRelaxStateOne()` and `tickCount % 5 == 0` →
//!   `purrSound` volume `0.6 + 0.4·(rand − rand)` ∈ (0.2, 1.0) OPEN,
//!   pitch 1.0 EXACT. The lying goal runs ≥ 1200 ticks
//!   (`MoveToBlockGoal.canContinueToUse` 54-56 + `maxStayTicks ≥ 1200`
//!   59-63), so a 25-tick post-lying window covers ≥ 4 purr opportunities.
//! - Sound variant: NBT summon SKIPS finalizeSpawn (tame2 trap 5 —
//!   `SummonCommand.java:41-46` gates on NBT absence) → the sound-variant
//!   default CLASSIC stands (`Cat.java:208-212`) → ids `entity.cat.*`
//!   (`CatSoundVariants.java` CLASSIC("classic","cat") +
//!   `SoundEvents.java:2014-2017` beg_for_food/purr fields).
//!
//! # Cat beg-for-food cadence (the cat-file tempt row)
//!
//! - `Cat.tick` (`Cat.java:299-306`): `temptGoal.isRunning() && !isTame &&
//!   tickCount % 100 == 0` → `begForFoodSound` 1.0/1.0 EXACT.
//! - `CatTemptGoal.canUse` (`Cat.java:541-544`): `TemptGoal.canUse &&
//!   !isTame`; `TemptGoal.canUse` (`TemptGoal.java:56-64`): nearest player
//!   within `TEMPT_RANGE` (cat 10.0 — attr_base row) whose main/off hand
//!   passes the CAT_FOOD predicate (targeting selector 50-52,
//!   `shouldFollow` 66-68; `cat_food.json` = cod+salmon). calmDown after
//!   stop = `reducedTickDelay(100)` = 50 (106-112). `isRunning` = started
//!   and not stopped (99-112, 133-135).
//! - tickCount arithmetic: `commonTick` increments tickCount FIRST
//!   (`Entity.java:542-553`); the entity's first tick is the server tick
//!   AFTER the summon (edge_drops_support comment) → the k-th beg-for-food
//!   of a cat summoned at server tick T lands at T + 100k EXACTLY (goal
//!   runs continuously: the player is idle, `canScare` stop conditions
//!   `TemptGoal.java:71-92` need player movement/rotation > 0.01/5°).
//!
//! # Fox trust (the fox-file rows)
//!
//! - Effects of trusting: `AvoidEntityGoal<Player>` predicate
//!   (`Fox.java:190-193`: AVOID_PLAYERS && !trusts && !defending) — a
//!   trusted player is NOT fled from; `DefendTrustedTargetGoal`
//!   (`Fox.java:212-216`) attacks whatever attacks a trusted entity;
//!   `StalkPreyGoal`/targeting exclusion (`Fox.java:1618`). Position-based
//!   "doesn't flee" proofs are churn-fragile — NOT asserted (recorded).
//! - Spawn-egg trust: `Mob.mobInteract` spawn-egg branch
//!   (`Mob.java:1262-1276`): `SpawnEggItem.spawnOffspringFromSpawnEgg`
//!   (`SpawnEggItem.java:168-194`): parent instanceof AgeableMob →
//!   `parent.getBreedOffspring(level, PARENT_ITSELF)` → `Fox.getBreedOffspring`
//!   (`Fox.java:322-331`): baby variant = `nextBoolean ? this : partner` —
//!   partner == parent → **the offspring variant EQUALS the parent's**
//!   (deterministic); setBaby(true) + snapTo + consume the egg; then
//!   `onOffspringSpawnedFromEgg(player, offspring)` (`Mob.java:1270-1272`)
//!   → `Fox.onOffspringSpawnedFromEgg` (`Fox.java:607-610`) → the offspring
//!   trusts the spawner (trusted slot 0).
//! - Breeding trust: `FoxBreedGoal.breed` (`Fox.java:909-935`): offspring
//!   trusts `animalLoveCause`, and `partnerLoveCause` ONLY when the two
//!   differ (919-927) — ONE player feeding BOTH parents → animalLoveCause
//!   == partnerLoveCause → EXACTLY ONE trusted entry (slot 0). Parents
//!   `setAge(6000)` + resetLove (933-935). Love entry: `Animal.mobInteract`
//!   (`Animal.java:144-174`): isFood + age == 0 + `canFallInLove`
//!   (inLove ≤ 0 — 178-180) → `setInLove(player)` (inLove 600 + loveCause
//!   reference + EntityEvent 18 — 182-188) + `playEatingSound` → FOX_EAT
//!   1.0/1.0 (`Fox.java:378-381`). `fox_food.json` = sweet_berries +
//!   glow_berries.
//!
//! # SmolMC surface (the mask class — evidence-based; U3 refresh 2026-12-20)
//!
//! - **BEE leg UNMASKED (U3)**: `MobKind` is 39 kinds at HEAD
//!   `8eb336b` (`crates/sessions/src/replication/mobs.rs:44-172`,
//!   `from_name` :175-219) and includes BEE (:102-105; `"bee"` arm :198)
//!   — the bee leg's unresummonable premise is STALE. `/summon
//!   minecraft:bee` SUCCEEDS (handlers.rs `summon()` :1482-1537; the bee
//!   is NOT in `is_hostile` :445-464 → no peaceful refusal :1509-1510;
//!   success reply :1536). The mask was EMERGENT (the shared `summon`
//!   helper's `commands.summon.success` assert — U1 precedent): ZERO
//!   test-body change; the 3 bee rows execute real assertions.
//! - **Bee production mechanics PARTIALLY exist** at this HEAD: anger NBT
//!   (`AngerTime` + `angry_at` BOTH required — handlers.rs `anger_nbt`
//!   :968-981; spawn wiring replication/ui.rs :539-554 resolves the UUID
//!   to `anger_target` at ticks·50 ms); angry targeting + sting melee
//!   (mobs.rs :2439-2440 gate, :2696-2711 `minecraft:sting`); the sting
//!   tail (mobs.rs :2931-2967: victim stinger count idx 13 = 1 HARDCODED,
//!   poison {NORMAL 200, HARD 360, EASY none} via `scale_damage`
//!   gamerules.rs:249-256, bee flag idx 18 = 4, `entity.bee.sting`
//!   pitch 1.0, `stopBeingAngry`, death clock :2239-2254). WIRE GAPS
//!   (defect-red territory, NOT masks): index 19 (anger end) is NEVER
//!   synced (no SetEntityData path for it); no rolling (0x02) / nectar
//!   (0x08) flag sync; `anger_end_time`/`HasNectar`/`HasStung` summon NBT
//!   tags are NOT parsed; the stinger count does not accumulate.
//! - **Cat/ocelot/fox/rabbit legs KEEP their mask** (kinds verified
//!   ABSENT from the 39-kind roster — no `from_name` arms, grep 2026-12-20):
//!   `/summon` falls to `MobKind::from_name` → None →
//!   `CommandError::new("commands.summon.failed")` (handlers.rs
//!   :1505-1506) → the shared `summon` helper panics with the vanilla key
//!   (the documented MISSING FUNCTIONALITY setup-mask class,
//!   ENT-edge_tame2-01 family). No trust/collar/lying/killer-rabbit
//!   concept exists in production (re-grep 2026-12-20: zero matches
//!   outside `vanilla_likeness/` beyond the bee paths above + the wolf
//!   anger; `registries.rs:749` `falling_nectar` is a PARTICLE name).
//! - `commands/registries.rs:388+` ENTITY_TYPES (161 entries) lists
//!   cat/fox/bee/rabbit for COMMAND-ARGUMENT parsing only — no spawn path.
//! - `red_bed` IS representable (`crates/world/src/block_catalog.rs`) — the
//!   bed fixture may succeed on SmolMC; the mask still lands on the cat
//!   summon (the first unsupported step) for every cat row.
//! - Classification: the 3 BEE legs are UNMASKED (defect reds carried —
//!   the stock witnesses keep the full contract); the 12 cat/ocelot/fox/
//!   rabbit legs remain SETUP MASKS (uniform `commands.summon.failed`).

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Client, Event};

pub(super) use super::edge_phys_support::gamerule;
pub(super) use super::edge_tax_equine_support::*;

// ---------------------------------------------------------------------------
// Wire indices (the inventory above — one constant per accessed index)
// ---------------------------------------------------------------------------

/// `Entity.DATA_CUSTOM_NAME_ID` (Entity.java:266) — OPTIONAL_COMPONENT;
/// the killer rabbit's name rides here at pairing.
pub(super) const IDX_CUSTOM_NAME: u8 = 2;
/// `LivingEntity.DATA_STINGER_COUNT_ID` (LivingEntity.java:189) — the
/// stinger counter of a stung living entity (player included).
pub(super) const IDX_STINGER_COUNT: u8 = 13;
/// `TamableAnimal.DATA_FLAGS_ID` (TamableAnimal.java:42) — SITTING 0x01,
/// TAMED 0x04.
pub(super) const IDX_TAMABLE_FLAGS: u8 = 18;
/// `TamableAnimal.DATA_OWNERUUID_ID` (TamableAnimal.java:43).
pub(super) const IDX_TAMABLE_OWNER: u8 = 19;
/// TAMED flag bit (TamableAnimal — `edge_breed_tame` layout).
pub(super) const TAMABLE_FLAG_TAMED: i8 = 0x04;
/// SITTING flag bit (TamableAnimal — the cat sit-toggle row).
pub(super) const TAMABLE_FLAG_SITTING: i8 = 0x01;
/// `Cat.DATA_COLLAR_COLOR` (Cat.java:87 — the FOURTH Cat define: the
/// declaration order is VARIANT 84 / IS_LYING 85 / RELAX 86 / COLLAR 87 /
/// SOUND_VARIANT 88, so COLLAR = 20 + 3) — INT = DyeColor id. Stock-verified:
/// the 2026-12-13 first stock run paired a blue dye collar at index 23
/// (`(23, Int(11))` — smallanimals_stock1.log, S-C1 dump).
pub(super) const IDX_CAT_COLLAR: u8 = 23;
/// `Cat.IS_LYING` (Cat.java:85 — the SECOND Cat define → 21).
pub(super) const IDX_CAT_LYING: u8 = 21;
/// `Ocelot.DATA_TRUSTING` (Ocelot.java:65).
pub(super) const IDX_OCELOT_TRUSTING: u8 = 18;
/// `Fox.DATA_FLAGS_ID` (Fox.java:115) — bit layout in the module doc.
pub(super) const IDX_FOX_FLAGS: u8 = 19;
/// `Fox.DATA_TRUSTED_ID_0` (Fox.java:124).
pub(super) const IDX_FOX_TRUSTED_0: u8 = 20;
/// `Fox.DATA_TRUSTED_ID_1` (Fox.java:125).
pub(super) const IDX_FOX_TRUSTED_1: u8 = 21;
/// Fox flag bits (Fox.java:118-121, 464-495).
pub(super) const FOX_FLAG_SITTING: i8 = 0x01;
pub(super) const FOX_FLAG_CROUCHING: i8 = 0x04;
pub(super) const FOX_FLAG_SLEEPING: i8 = 0x20;
/// `Bee.DATA_FLAGS_ID` (Bee.java:105) — bit layout in the module doc.
pub(super) const IDX_BEE_FLAGS: u8 = 18;
/// `Bee.DATA_ANGER_END_TIME` (Bee.java:106) — LONG, default -1.
pub(super) const IDX_BEE_ANGER_END: u8 = 19;
/// Bee flag bits (Bee.java:502-528).
pub(super) const BEE_FLAG_ROLLING: i8 = 0x02;
pub(super) const BEE_FLAG_STUNG: i8 = 0x04;
pub(super) const BEE_FLAG_NECTAR: i8 = 0x08;
/// `NeutralMob.NO_ANGER_END_TIME` (NeutralMob.java:18).
pub(super) const ANGER_END_NONE: i64 = -1;
/// `AgeableMob.DATA_BABY_ID` (AgeableMob.java:30) — the spawn-egg offspring
/// baby bit.
pub(super) const IDX_BABY: u8 = 16;

/// `DyeColor` ids (DyeColor.java:33 — WHITE 0 ... RED 14, BLACK 15).
pub(super) const DYE_WHITE: i32 = 0;
pub(super) const DYE_BLUE: i32 = 11;
pub(super) const DYE_GREEN: i32 = 13;
pub(super) const DYE_RED: i32 = 14;
pub(super) const DYE_BLACK: i32 = 15;

/// The wild-tick settle after a summon (the equine/tame2 pattern).
pub(super) const SETTLE: u64 = 2;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// The `Trusted` NBT list body for [`uuid_nbt_ints`] elements
/// (`Fox.TRUSTED_LIST_CODEC` — `Fox.java:144`: a LIST of raw UUID int arrays;
/// SNBT list elements are comma-separated compounds-of-nothing here:
/// `[[I;a,b,c,d],[I;e,f,g,h]]`).
pub(super) fn trusted_nbt(uuids: &[[u8; 16]]) -> String {
    let parts: Vec<String> = uuids.iter().map(|u| uuid_nbt_ints(u)).collect();
    format!("[{}]", parts.join(","))
}

/// All `UpdateAttributes` pairing-bundle snapshots of ONE entity in `ev`:
/// (tick, [(attribute, base, modifiers)]). The tracking-start bundle
/// (`ServerEntity.java:331-352`) carries only INSTANTIATED syncable
/// attributes and only when non-empty — an empty bundle sends NO packet.
pub(super) fn attr_bundles(
    ev: &[Event],
    id: i32,
) -> Vec<(u64, Vec<(i32, f64, Vec<(String, f64, i32)>)>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id: i, values } if *i == id => Some((
                e.tick,
                values
                    .iter()
                    .map(|s| (s.attribute, s.base, s.modifiers.clone()))
                    .collect(),
            )),
            _ => None,
        })
        .collect()
}

/// All `SetEntityData` rows of ONE index for one entity, in arrival order:
/// (tick, value). Delegates to the equine `meta_reports` reader.
pub(super) fn meta_rows(ev: &[Event], id: i32, index: u8) -> Vec<(u64, MetaValue)> {
    meta_reports(ev, id, index)
}

/// The player's health rows (`Cb::Health` — the dedicated vitals packet the
/// harness tracks; `combat::health` reads the last one): (tick, health).
pub(super) fn health_rows(ev: &[Event]) -> Vec<(u64, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Health { health, .. } => Some((e.tick, *health)),
            _ => None,
        })
        .collect()
}

/// The client's CURRENT health (guard-safe local read — never hold `st()`
/// across a helper).
pub(super) fn health_now(c: &Client) -> Option<f32> {
    let st = c.st();
    st.health.map(|h| h.0)
}

/// All `UpdateMobEffect` rows for one effect on one entity: (tick,
/// amplifier, duration, flags).
pub(super) fn effect_rows(ev: &[Event], id: i32, effect: i32) -> Vec<(u64, i32, i32, u8)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateMobEffect {
                id: i,
                effect: ef,
                amplifier,
                duration,
                flags,
            } if *i == id && *ef == effect => Some((e.tick, *amplifier, *duration, *flags)),
            _ => None,
        })
        .collect()
}

/// Asserts the entity's flags byte (index) fresh-read equals `want` exactly
/// (`None` = the default 0 never synced — `SynchedEntityData.set` dirties
/// only on change).
pub(super) fn assert_flag_byte(c: &Client, id: i32, idx: u8, want: i8, ctx: &str) {
    let got = meta_byte(c, id, idx);
    assert_eq!(
        got,
        Some(want),
        "vanilla: {ctx} — index {idx} must read {want:#010b} (fresh); got {got:?}"
    );
}

/// VANILLA self-check for [`trusted_nbt`]: the list form must be a
/// comma-joined sequence of the SAME `[I;a,b,c,d]` elements
/// `uuid_nbt_ints` produces (SnbtGrammar.java:638 comma-separated list
/// entries; `EntityReference.codec()` = `UUIDUtil.CODEC` int array).
#[test]
fn edge_tax_small_animals_trusted_nbt_shape() {
    let a: [u8; 16] = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE,
        0xFF,
    ];
    let b: [u8; 16] = [0; 16];
    assert_eq!(
        trusted_nbt(&[a, b]),
        format!("[{},{}]", uuid_nbt_ints(&a), uuid_nbt_ints(&b))
    );
    assert_eq!(trusted_nbt(&[a]), format!("[{}]", uuid_nbt_ints(&a)));
    // The single-element form is the same element `Owner`/`angry_at` use.
    assert!(trusted_nbt(&[a]).starts_with("[[I;"));
}
