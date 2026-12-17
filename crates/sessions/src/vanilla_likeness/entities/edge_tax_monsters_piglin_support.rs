//! `edge_tax_monsters_piglin` support — the PIGLIN slice
//! (`entities::edge_tax_monsters_piglin_*`), WAVE 1 of the piglin family:
//! piglin + piglin_brute core contracts ONLY (barter, admire, zombification
//! boundary, anger, guarded blocks, repellent item exclusion, wire 16/17,
//! XP/sounds). Hoglin/zoglin scenarios are WAVE 2 and are excluded here
//! (area doc `entities-edge_tax_monsters_piglin.md` §Wave split).
//! Status: AWAITING VALIDATION (every case; the stock witnesses carry the
//! contract — SmolMC cannot create a piglin at all, see the mask inventory
//! below).
//!
//! All paths are relative to `unz/net/minecraft/` (and `unz/data/` for tags,
//! dimension types and loot tables) unless marked `unz/data`. This module
//! holds ONLY helpers, constants and the wire/mask/RNG inventories; every
//! scenario lives in `edge_tax_monsters_piglin_core.rs` with its own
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
//! `damage_type_id`, `IDX_HEALTH` (9), `DATA_8`, `DELTA`, `LP`, and
//! `edge_spawn_support::summon` (the `{id, uuid, tick, feedback, events}`
//! form) + `edge_spawn_support::equipment` (the `Cb::Equipment` slot-state
//! reader: an empty stack REMOVES the slot).
//!
//! # Wire-index inventory (PIGLIN / PIGLIN_BRUTE)
//!
//! `SynchedEntityData.defineId` (`network/syncher/SynchedEntityData.java
//! :31,41-53`) assigns the wire id through `ClassTreeIdRegistry.define`
//! (`util/ClassTreeIdRegistry.java:37-43`): `id = lastId(class chain) + 1`,
//! cached per DEFINING class; the order inside one class is the STATIC FIELD
//! DECLARATION order. The chain inventory (re-verified from source
//! 2026-12-17, matching the blaze/breeze/shulker-guardian/golem inventories):
//! Entity 0-7 (`Entity.java:257,265-271` — SHARED_FLAGS 0, AIR_SUPPLY 1,
//! CUSTOM_NAME 2, CUSTOM_NAME_VISIBLE 3, SILENT 4, NO_GRAVITY 5, POSE 6,
//! TICKS_FROZEN 7), LivingEntity 8-14 (flags 8, HEALTH **9**, particles 10,
//! ambience 11, arrow 12, stinger 13, sleeping 14 — `LivingEntity.java
//! :184-190`), Mob 15 (`Mob.java:103`, the single `DATA_MOB_FLAGS_ID`).
//! `PathfinderMob`, `Monster` and `AbstractPiglin`'s superclass chain define
//! NO further accessors between 15 and the piglin family (whole-file greps:
//! `defineId` count 0 in `PathfinderMob.java`/`Monster.java`, re-verified
//! 2026-12-17). The piglin family then extends the chain:
//!
//! - `AbstractPiglin.DATA_IMMUNE_TO_ZOMBIFICATION` **16**
//!   (`AbstractPiglin.java:27`, declared in `defineSynchedData :60-63`;
//!   NBT pairing `IsImmuneToZombification` — written `:68`, read `:76`).
//! - `Piglin.DATA_BABY_ID` **17** (`Piglin.java:66`, declared `:138-143`;
//!   NBT pairing `IsBaby` — written `:95`, read `:103`).
//! - `Piglin.DATA_IS_CHARGING_CROSSBOW` **18** (`Piglin.java:67`) —
//!   TRANSIENT: no NBT pairing; set only by `setChargingCrossbow`
//!   (`:300-303`, the CrossbowAttack behavior).
//! - `Piglin.DATA_IS_DANCING` **19** (`Piglin.java:68`) — TRANSIENT: no NBT
//!   pairing; set by `updateActivity` (`PiglinAi.java:219`) from the
//!   brain's DANCING memory (the celebrate path).
//! - `PiglinBrute` defines NOTHING beyond 16 (no `defineSynchedData` —
//!   whole-file grep 2026-12-17), so the BRUTE accessor space ENDS at 16:
//!   indices 17+ must NEVER appear on a brute.
//!
//! Mob flags bit layout (wire 15, `Mob.java:1422-1447`): NoAI = bit 0
//! (`setNoAi :1422`), LeftHanded = bit 1, **Aggressive = bit 2**
//! (`setAggressive :1436-1438` — `updateActivity` sets it from the
//! ATTACK_TARGET memory, `PiglinAi.java:210`, so a FIGHT piglin syncs
//! wire 15 with bit 2 set: the wire-deterministic anger/FIGHT observable).
//!
//! Non-synched piglin fields: `AbstractPiglin.timeInOverworld`
//! (`:32`, NBT `TimeInOverworld` — read `:77`), `Piglin.cannotHunt`
//! (`:84`, NBT `CannotHunt` — read `:104`), the `SimpleContainer(8)`
//! inventory (`:83`) reachable at wire slots 300-307 (`getSlot :131-135`,
//! `INVENTORY_SLOT_OFFSET = 300` `:81`).
//!
//! # Summon-NBT semantics (the determinism fixture)
//!
//! `/summon <type> <pos> <nbt>` runs `SummonCommand.createEntity(...,
//! finalize = false)` (`SummonCommand.java:39-47` — the NBT overload passes
//! `false`), so `finalizeSpawn` is NEVER called for an NBT summon: the
//! 20% baby roll / 50% crossbow / 10% armor rolls (`Piglin.java:163-178`)
//! and `initMemories` (HUNTED_RECENTLY, `PiglinAi.java:128-132`) do NOT
//! run. `loadEntityRecursive` DOES read the NBT: `IsBaby`
//! (`Piglin.java:103`), `IsImmuneToZombification` + `TimeInOverworld`
//! (`AbstractPiglin.java:76-77`), `NoAI` (`Mob.java:459`),
//! `PersistenceRequired` (`Mob.java:448`). An NBT-summoned piglin is
//! therefore an ADULT with an EMPTY main hand and a controlled
//! zombification counter — the barter/anger/zombification fixtures rely on
//! exactly this.
//!
//! # SmolMC mask inventory (why every row is red on SmolMC by design)
//!
//! - `Service::spawn_mob` (`crates/sessions/src/lib.rs`) resolves the kind
//!   through `replication::mobs::MobKind::from_name`
//!   (`replication/mobs.rs:43-64`, re-verified 2026-12-17): ONLY `cow`,
//!   `pig`, `sheep`, `zombie`, `skeleton`, `creeper`. `piglin`/`piglin_brute`
//!   → `ControlError::InvalidRequest` → `fixture_mob` panics
//!   `MISSING FUNCTIONALITY`.
//! - `/summon minecraft:piglin ...` → `commands/handlers.rs` `summon`:
//!   `summoned()` returns None for the path (only tnt, lightning_bolt,
//!   snowball, egg, ender_pearl, arrow), then `MobKind::from_name` is None
//!   → `Err(CommandError::new("commands.summon.failed"))`. The support
//!   `cmd()`/`summon()` helpers require the vanilla `commands.summon.success`
//!   reply, so the SmolMC side of every scenario fails at the summon
//!   precondition with the MISSING FUNCTIONALITY message (the accepted D1
//!   pattern; stock carries the contract).
//!
//! # Memory/counter arithmetic (the exact-tick surfaces)
//!
//! - `MemorySlot` ttl semantics (breeze-slice derivation,
//!   `ai/memory/MemorySlot.java:17-25` + `Brain.tick :455-460` forgets
//!   BEFORE behaviors): a memory with ttl N set at brain tick T is
//!   forgotten at the first tick with ttl ≤ 0 = T+N+1, and a behavior
//!   gated on the memory's absence runs in that SAME tick. Consequences:
//!   - ADMIRING_ITEM ttl 119 (`PiglinAi.admireGoldItem :756-758`;
//!     `StartAdmiringItemIfSeen.create(119)` `:135`): the CORE behavior
//!     `StopHoldingItemIfNoLongerAdmiring` (`:135`;
//!     `StopHoldingItemIfNoLongerAdmiring.java` — ADMIRING_ITEM absent +
//!     offhand non-empty + no BLOCKS_ATTACKS) fires at T+**120** →
//!     `stopHoldingOffHandItem(level, body, true)` (`PiglinAi.java:305-337`:
//!     adult + barter currency → `throwItems`) → OFF_HAND swing + ItemEntity
//!     in the same tick.
//!   - ANGRY_AT ttl 600 (`setAngerTarget :638`), ADMIRING_DISABLED ttl 400
//!     (`wasHurtBy :521`): expiry at T+601 / T+401 (not directly
//!     observable — see the area doc's Not-yet-covered).
//! - Zombification counter (`AbstractPiglin.customServerAiStep :81-97`):
//!     `isConverting()` (`:104-106`: !immune && !NoAI &&
//!     EnvironmentAttributes.PIGLINS_ZOMBIFY) → `++timeInOverworld` once
//!     per `customServerAiStep` (runs once per server tick via
//!     `Mob.serverAiStep :813` ← `LivingEntity.aiStep :3261`
//!     `isEffectiveAi()` gate — `Mob.isEffectiveAi :1417-1419` excludes
//!     NoAI); else reset 0. At `timeInOverworld > 300` (STRICT — the
//!     constant `CONVERSION_TIME = 300` `:28`; counter 301 converts) →
//!     `playConvertedSound` iff difficulty != PEACEFUL (`:90-92`) →
//!     `finishConversion` (`:94`). `Piglin.finishConversion :279-285`:
//!     `cancelAdmiring` (drops the offhand ONLY while admiring,
//!     `:339-345`) + inventory drop → `convertTo(ZOMBIFIED_PIGLIN,
//!     ConversionParams.single(this, true, true))` + NAUSEA 200 amp 0
//!     (`AbstractPiglin.java:108-112`). `Mob.convertTo :1338-1361`:
//!     `addFreshEntity(newMob)` FIRST, then `SINGLE` discards the original
//!     (`ConversionType.java:19,107-109`) → AddEntity(zombified_piglin)
//!     BEFORE RemoveEntity(piglin). `ConversionParams.single` keeps
//!     equipment + team and copies position/velocity/effects/baby
//!     (`ConversionType.SINGLE.convert :22-70`, `convertCommon :113-125`).
//! - `EnvironmentAttributes.PIGLINS_ZOMBIFY` default TRUE
//!   (`attribute/EnvironmentAttributes.java:59`); ONLY
//!   `unz/data/minecraft/dimension_type/the_nether.json:11` sets it false
//!   (the_end/overworld do not) → an AI piglin in the overworld counts
//!   toward zombification immediately.
//!
//! # Sound routing inventory
//!
//! - Activity/hurt/death/converted sounds route through
//!   `LivingEntity.makeSound` (`:1561-1566`) or the `hurtServer`
//!   sound branches (`:1331-1343`; method at `:1254`: lethal →
//!   `makeSound(getDeathSound)` `:1334`; non-lethal → `playHurtSound`
//!   `:1341`) →
//!   `Entity.playSound(sound, volume, pitch)`
//!   (`Entity.java:1604-1608`) → positional `Cb::Sound` with
//!   `floor(pos·8)` wire ints. Volume: `getSoundVolume()` = 1.0 (no
//!   override in the chain). Pitch: `getVoicePitch()`
//!   (`LivingEntity.java:2457-2459`) = `(r−r)·0.2 + 1.0` for ADULTS ∈
//!   (0.8, 1.2) (babies +1.5 ∈ (1.3, 1.7) — no baby scenario in this
//!   slice). Only existence + band asserted, never a draw.
//! - Activity-change sound (`PiglinAi.updateActivity :196-220`: on a
//!   non-core activity change → `makeSound(getSoundForCurrentActivity)`;
//!   `getSoundForActivity :568-570`): FIGHT → PIGLIN_ANGRY; isConverting →
//!   PIGLIN_RETREAT; AVOID+near-target → PIGLIN_RETREAT; ADMIRE_ITEM →
//!   PIGLIN_ADMIRING_ITEM; CELEBRATE → PIGLIN_CELEBRATE; sees-loved-item →
//!   PIGLIN_JEALOUS; near-repellent → PIGLIN_RETREAT; else PIGLIN_AMBIENT.
//! - `Mob.baseTick` ambient cadence (`Mob.java:322-331`:
//!   `random.nextInt(1000) < ambientSoundTime++`) ALSO plays
//!   `entity.piglin.ambient` (IDLE only — `AbstractPiglin.playAmbientSound
//!   :129-135`) — RNG-cadence and event-identical to the activity-change
//!   ambient → the AMBIENT sound is NOT assertable as an exact-tick row
//!   (exclusion; the slice asserts the non-ambiguous angry/admiring/hurt/
//!   death/converted events instead).
//! - Piglin sound ids (`SoundEvents.java:1263-1278`):
//!   `entity.piglin.{admiring_item,ambient,angry,celebrate,death,jealous,
//!   hurt,retreat,step,converted_to_zombified}` +
//!   `entity.piglin_brute.{ambient,angry,death,hurt,step,
//!   converted_to_zombified}`.
//!
//! # Barter surface
//!
//! - Interaction: clientbound `out::interact` (sb INTERACT) →
//!   `ServerGamePacketListenerImpl.handleInteract :2126-2158` (range
//!   `isWithinEntityInteractionRange(bbox, 3.0)`) → `Player.interactOn
//!   :800-812` → `Mob.interact :1224-1248` (name-tag/etc. checks first —
//!   a gold ingot reaches `mobInteract`) → `Piglin.mobInteract :209-227` →
//!   `PiglinAi.mobInteract :490-503`: `canAdmire` (`:505-507`:
//!   !ADMIRING_DISABLED && !ADMIRING_ITEM && adult &&
//!   BARTERING_ITEM = GOLD_INGOT `:86`) → `consumeAndReturn(1)` →
//!   `holdInOffhand` (`Piglin.java:355-361`:
//!   `setItemSlotAndDropWhenKilled(OFFHAND)`; persistence ONLY for
//!   non-currency) + `admireGoldItem` (ADMIRING_ITEM 119) + `stopWalking`
//!   + SUCCESS.
//! - Wire slot 1 = OFFHAND (`EquipmentSlot.java:14` VALUES order MAINHAND 0,
//!   OFFHAND 1, FEET 2, LEGS 3, CHEST 4, HEAD 5, BODY 6, SADDLE 7 —
//!   `ClientboundSetEquipmentPacket.java:33` decodes
//!   `VALUES.get(slotId & 127)`). Equipment DIFF sync:
//!   `LivingEntity.detectEquipmentUpdates` (per tick) →
//!   `collectEquipmentChanges :3105-3160` → `handleEquipmentChanges
//!   :3181-3194` → `ClientboundSetEquipmentPacket` with the changed slots
//!   INCLUDING slots that became EMPTY (`equipmentHasChanged :3162-3164` =
//!   `!ItemStack.matches`) → the offhand-dropped state IS wire-observable
//!   (the harness `equipment()` reader removes empty-stack slots).
//! - Drop: `throwItems :353-362` (NEAREST_VISIBLE_PLAYER memory → toward
//!   the player) → `throwItemsTowardPos :372-384`:
//!   `swing(OFF_HAND, SwingAnimation.DEFAULT)` → `ClientboundSwingAnimationPacket`
//!   (play_cb id 0x7b — undecoded by the harness → `Cb::Other` +
//!   `Event.raw`; DEFAULT = WHACK type 1, duration 6 —
//!   `SwingAnimation.java:13`, `SwingAnimationType` NONE 0/WHACK 1/STAB 2)
//!   + `BehaviorUtils.throwItem :86-103`: ItemEntity at
//!   `(x, eyeY−0.3, z)`, velocity `normalize(targetPos+(0,1,0) − pos)·
//!   (0.3,0.3,0.3)` → the velocity NORM is EXACTLY 0.3 (unit vector ·
//!   componentwise 0.3), `setDefaultPickUpDelay`, `addFreshEntity`.
//! - Loot: `getBarterResponseItems :386-391` →
//!   `unz/data/minecraft/loot_table/gameplay/piglin_bartering.json`:
//!   type `minecraft:barter`, ONE pool, rolls 1, 19 weighted entries,
//!   total weight **469** (re-counted from the JSON 2026-12-17 — the
//!   `BARTER_TABLE` constant below mirrors it). NEVER assert a fixed draw:
//!   membership + per-entry count ranges only.
//!
//! # Anger/retaliation surface
//!
//! - `Piglin.hurtServer :324-338` → `PiglinAi.wasHurtBy :509-543`
//!   (non-Piglin attacker): offhand → `stopHoldingOffHandItem(false)`
//!   (adult + currency → the ingot VANISHES — neither branch `:313-321`
//!   runs; NO barter drop), erase CELEBRATE_LOCATION/DANCING/ADMIRING_ITEM,
//!   Player attacker → ADMIRING_DISABLED 400 (`:521`), baby → AVOID_TARGET
//!   attacker 100 + broadcast (`:530-534`), adult hoglin-attacked when
//!   hoglins outnumber → retreat (`:536-538`), else `maybeRetaliate
//!   :545-560` (!AVOID activity && `isEntityAttackableIgnoringLineOfSight`
//!   — `Sensor.java:76-78`, range = FOLLOW_RANGE attr 16 piglin / 12 brute
//!   (`Sensor.updateTargetingConditionRanges :49-56` +
//!   `Mob.createMobAttributes :174-176`, `PiglinBrute.java:47`) →
//!   `setAngerTarget :635-648` (ANGRY_AT 600; UNIVERSAL_ANGER gamerule
//!   default FALSE — `GameRules.java:82` → also UNIVERSAL_ANGER memory 600)
//!   + `broadcastAngerTarget`.
//! - FIGHT observables: wire-15 aggressive bit + PIGLIN_ANGRY (activity
//!   change) + pursuit. Target selection
//!   (`findNearestValidAttackTarget :443-473`): near-zombified blocks all;
//!   ANGRY_AT (LOS-IGNORING, range 16/12); UNIVERSAL_ANGER → nearest
//!   attackable player; nemesis WitherSkeleton/Wither
//!   (`PiglinSpecificSensor.java:85-86`); fallback player NOT wearing
//!   PIGLIN_SAFE_ARMOR (ALL FOUR armor slots — `isWearingSafeArmor
//!   :586-600`; tag = the 4 golden armors,
//!   `unz/data/minecraft/tags/item/piglin_safe_armor.json`) with LOS.
//! - `guarded_by_piglins`: `Block.playerWillDestroy :504-512` — destroying
//!   a `unz/data/minecraft/tags/block/guarded_by_piglins.json` member
//!   (gold_block, chest, barrel, ender_chest, gilded_blackstone,
//!   trapped_chest, raw_gold_block, #copper_chests, #shulker_boxes,
//!   #gold_ores) → `angerNearbyPiglins(level, player, false)`
//!   (`PiglinAi.java:475-488`: piglins in the player bbox INFLATE 16,
//!   `isIdle` filter, LOS OPTIONAL when false; UNIVERSAL_ANGER gamerule →
//!   nearest-targetable-player variant). Creative op breaks the block in
//!   one tick (creative mining speed — the suite's `mine_full` pattern).
//!
//! # Repellent surface (wave-1 scope: the ITEM exclusion only)
//!
//! - Item pickup: `wantsToPickup :397-411` — `ItemTags.PIGLIN_REPELLENTS`
//!   (ITEM tag — `unz/data/minecraft/tags/item/piglin_repellents.json`:
//!   soul_torch, soul_lantern, soul_campfire) → NEVER picked up; food
//!   (porkchop/cooked_porkchop — `piglin_food.json`) when not
//!   ATE_RECENTLY (200, `eat :734-736`) → eaten; loved → offhand (the
//!   `edge_drops2_griefing.rs:480-577` golden-sword row already covers the
//!   loved branch — this slice uses the FOOD branch as the positive
//!   control instead).
//! - Block sensor: `PiglinSpecificSensor.findNearestRepellent :106-114` —
//!   `findBlocksInBoxByManhattanDistance(blockPosition, 8, 4)` (constants
//!   `:84-85`) filtered by the BLOCK tag PIGLIN_REPELLENTS (soul_fire,
//!   soul_torch, soul_lantern, soul_wall_torch, soul_campfire —
//!   `unz/data/minecraft/tags/block/piglin_repellents.json`) where a
//!   soul_campfire must be LIT (`CampfireBlock.isLitCampfire`). The
//!   consequence is `avoidRepellent` = `SetWalkTargetAwayFrom.pos
//!   (NEAREST_REPELLENT, 1.0, 8, false)` (`PiglinAi.java:184-186`) → a
//!   WALK_TARGET (brain-internal; the walk-away is pathfinding-stochastic
//!   and produces no exact wire row — exclusion with mechanism).
//!
//! # XP surface
//!
//! - `xpReward`: piglin 5 (`Piglin.java:89` +
//!   `getBaseExperienceReward :273-276`), brute 20 (`PiglinBrute.java:42`).
//! - Gate: `LivingEntity.dropExperience :1663-1667`
//!   (`lastHurtByPlayerMemoryTime > 0` + `shouldDropExperience` +
//!   MOB_DROPS) → `ExperienceOrb.award` → `awardWithDirection
//!   :206-218`: while amount > 0 → `getExperienceValue :357-359` — the
//!   FIBONACCI LADDER `≥2477→2477, ≥1237→1237, ≥617→617, ≥307→307,
//!   ≥149→149, ≥73→73, ≥37→37, ≥17→17, ≥7→7, ≥3→3, else 1` (re-read
//!   2026-12-17; NOT a plain ≥7/≥3 split) → `tryMergeToExisting
//!   :222-235` (merge into an equal-value orb in a 1×1×1 box — requires
//!   `(orbId − nextInt(40)) % 40 == 0`, a 1/40 coin flip) → else fresh orb.
//!   - 5 → 3 + 1 + 1 (5 ≥ 3 → 3; 2 < 3 → 1; 1 → 1): the two value-1 orbs
//!     MAY merge (1/40) → AddEntity count ∈ {2, 3}, value multiset
//!     {3,1,1} or {3,1}, sum 5 (bounded RNG invariant — both branches
//!     source-justified).
//!   - 20 → 17 + 3 (20 ≥ 17 → 17; 3 ≥ 3 → 3): distinct values → merge
//!     impossible → EXACTLY two orbs, values {17, 3}, sum 20.
//!   Orb motion is RNG — positions never asserted. `/kill` has no killer →
//!   the gate fails → zero orbs (the blaze-slice negative pattern).
//!
//! # Exclusions (traced, with reasons)
//!
//! - NETHER zombification gate: `the_nether.json:11` sets
//!   `piglins_zombify: false` — the harness joins the overworld flat world
//!   and has no dimension-switch fixture → EXCLUDED with this citation
//!   (the overworld positive + NoAI/immune/peaceful negatives are covered).
//! - `getArmPose`/`PiglinArmPose` (`Piglin.java:311-313`,
//!   `PiglinBrute.java:94-96`): client-render pose enum, NOT synched
//!   (no `defineId`); the client admire preview (`Piglin.java:222-224`
//!   `isClientSide`) and the client ambient branch (`:410-412`) are
//!   client-only by rule (no client package in unz).
//! - Ambient sound (`entity.piglin.ambient`): RNG baseTick cadence
//!   (`Mob.java:322-331`) + event-identical to the activity-change ambient
//!   → no exact-tick row (see the sound routing inventory).
//! - Repellent WALK-AWAY movement + the lit/unlit soul-campfire block
//!   distinction: the sensor consequence is a brain-internal WALK_TARGET
//!   (pathfinding-stochastic; `SetWalkTargetAwayFrom` never sets
//!   AVOID_TARGET, so no AVOID activity and no activity-change sound fires
//!   from the repellent itself — `PiglinAi.java:568-570` reaches
//!   PIGLIN_RETREAT via isNearRepellent ONLY on an activity CHANGE) → no
//!   deterministic wire observable in this slice; the ITEM-tag exclusion
//!   (deterministic) is asserted instead.
//! - Chest-open anger (`onlyIfTheySeeThePlayer = true` LOS variant,
//!   `ChestBlock.useWithoutItem` etc.): needs a chest-open interaction
//!   fixture + a controlled visible/invisible pair — not cheap; the
//!   LOS-agnostic `playerWillDestroy` variant (false) IS asserted.
//! - Crossbow charge/firing (wire 18 transient + `CrossbowAttack`):
//!   summon-NBT equipment with ChargedProjectiles encoding UNVERIFIED
//!   (scout open question (a)); wave-1 excludes it.
//! - Celebrate/hunt (CELEBRATE_LOCATION 300, dance ⊆ hoglin-kill,
//!   TIME_BETWEEN_HUNTS 600-2400), hoglin/zoglin melee/retreat, the
//!   RIDE activity, baby AVOID_TARGET 100, the HURT_BY sensor: wave 2 /
//!   hoglin-family scope or brain-internal without a clean wire row.
//! - Attributes (HP/speed/dmg/follow): `attr_base_rows.rs:9251` (piglin),
//!   `:9428` (brute) — deduplicated; this slice uses 16.0/50.0 only as the
//!   fresh-health wire values.
//! - Empty piglin/brute death loot tables: `edge_loot2_rows.rs:2302`
//!   (`entities/piglin`) / `:2306` (`entities/piglin_brute`) — deduped.
//!   (:1483 hoglin, :4329 zoglin, :4711 zombified_piglin — out of scope.)
//! - Piglin LOVED item-entity pickup → offhand slot 1:
//!   `edge_drops2_griefing.rs:480-577` (the item-entity path) — deduped;
//!   P2 asserts the INTERACTION (right-click) path, P7 the food/repellent
//!   pickup branches.
//! - Peaceful summon refusal: `edge_spawn_summon.rs:195` — deduped (the
//!   peaceful row here is the zombification SOUND gate, a different path).
//! - pig→zombified_piglin lightning conversion:
//!   `edge_conv_scenarios.rs` — deduped (NOT the overworld counter path).

use crate::vanilla_likeness::harness::codec::Rd;

pub(super) use super::edge_tax_monsters_blaze_support::*;

// ---------------------------------------------------------------------------
// Wire indices and derived constants (derivations in the module header)
// ---------------------------------------------------------------------------

/// `AbstractPiglin.DATA_IMMUNE_TO_ZOMBIFICATION` — wire 16
/// (`AbstractPiglin.java:27,60-63`; NBT `IsImmuneToZombification` `:68/:76`).
pub(super) const IDX_IMMUNE_ZOMBIFICATION: u8 = 16;
/// `Piglin.DATA_BABY_ID` — wire 17 (`Piglin.java:66,138-143`; NBT `IsBaby`
/// `:95/:103`).
pub(super) const IDX_BABY: u8 = 17;
/// `Piglin.DATA_IS_CHARGING_CROSSBOW` — wire 18 (`Piglin.java:67`;
/// TRANSIENT — no NBT pairing).
pub(super) const IDX_CHARGING_CROSSBOW: u8 = 18;
/// `Piglin.DATA_IS_DANCING` — wire 19 (`Piglin.java:68`; TRANSIENT — no
/// NBT pairing).
pub(super) const IDX_DANCING: u8 = 19;
/// Mob-flags bit 2 = aggressive (`Mob.java:1436-1438`; set by
/// `PiglinAi.updateActivity :210` from the ATTACK_TARGET memory) — the
/// wire-deterministic FIGHT observable.
pub(super) const FLAG_AGGRESSIVE: i8 = 4;
/// `Piglin.createAttributes` MAX_HEALTH 16.0 (`Piglin.java:71,155`) — the
/// fresh-health wire value (constructor health = max).
pub(super) const PIGLIN_MAX_HEALTH: f32 = 16.0;
/// `PiglinBrute.createAttributes` MAX_HEALTH 50.0 (`PiglinBrute.java:34,45-46`).
pub(super) const BRUTE_MAX_HEALTH: f32 = 50.0;
/// `Piglin` constructor `xpReward = 5` (`Piglin.java:89`,
/// `getBaseExperienceReward :273-276`).
pub(super) const PIGLIN_XP: i32 = 5;
/// `PiglinBrute` constructor `xpReward = 20` (`PiglinBrute.java:42`).
pub(super) const BRUTE_XP: i32 = 20;
/// ADMIRING_ITEM ttl 119 (`PiglinAi.java:89,756-758`;
/// `StartAdmiringItemIfSeen.create(119)` `:135`) → the forget-outdated +
/// barter-drop tick is T+120 (MemorySlot arithmetic — header derivation).
pub(super) const ADMIRE_TTL: u64 = 119;
pub(super) const ADMIRE_DROP_DELAY: u64 = 120;
/// ANGRY_AT ttl 600 (`PiglinAi.setAngerTarget :638`) / ADMIRING_DISABLED
/// ttl 400 (`wasHurtBy :521`).
pub(super) const ANGER_TTL: u64 = 600;
pub(super) const ADMIRING_DISABLED_TTL: u64 = 400;
/// `AbstractPiglin.CONVERSION_TIME = 300` (`:28`); the counter converts at
/// STRICTLY `> 300` (`:89`) — counter 301.
pub(super) const CONVERSION_TIME: i32 = 300;
// The converted entity's NAUSEA 200/0 (`AbstractPiglin.finishConversion
// :108-112`) is deliberately NOT mirrored here: UpdateMobEffect is never
// tracker-broadcast to a spectator connection (oracle gap —
// `ServerPlayer.java:1850-1853`), so no witness can assert it.
/// Repellent Manhattan box 8 horizontal / 4 vertical
/// (`PiglinAi.java:84-85`; `PiglinSpecificSensor.findNearestRepellent
/// :106-108`).
pub(super) const REPELLENT_H: i32 = 8;
pub(super) const REPELLENT_V: i32 = 4;
/// `BehaviorUtils.throwItem :87` per-component throw speed 0.3 → the
/// ItemEntity velocity NORM is exactly 0.3 (unit direction · 0.3 each
/// component).
pub(super) const THROW_SPEED: f64 = 0.3;
/// `piglin_bartering.json` total weight (re-counted 2026-12-17).
pub(super) const BARTER_WEIGHT_TOTAL: i32 = 469;
/// The 19 barter entries: (item name, weight, min count, max count) —
/// `unz/data/minecraft/loot_table/gameplay/piglin_bartering.json` (one
/// pool, rolls 1). Mirrored from the JSON, never asserted as a fixed draw.
pub(super) const BARTER_TABLE: &[(&str, i32, i32, i32)] = &[
    ("book", 5, 1, 1),
    ("iron_boots", 8, 1, 1),
    ("potion", 8, 1, 1),
    ("splash_potion", 8, 1, 1),
    ("potion", 10, 1, 1),
    ("iron_nugget", 10, 10, 36),
    ("ender_pearl", 10, 2, 4),
    ("dried_ghast", 10, 1, 1),
    ("string", 20, 3, 9),
    ("quartz", 20, 5, 12),
    ("obsidian", 40, 1, 1),
    ("crying_obsidian", 40, 1, 3),
    ("fire_charge", 40, 1, 1),
    ("leather", 40, 2, 4),
    ("soul_sand", 40, 2, 8),
    ("nether_brick", 40, 2, 8),
    ("spectral_arrow", 40, 6, 12),
    ("gravel", 40, 8, 16),
    ("blackstone", 40, 8, 16),
];

// ---------------------------------------------------------------------------
// Cells (floor level y = 64 on smolmc-flat, grass at y = 63)
// ---------------------------------------------------------------------------

/// The shared piglin cell (P1/P2/P3/P4/P5-phase-1/P6/P7).
pub(super) const PIGLIN_CELL: [f64; 3] = [10.5, 64.0, 10.5];
/// P1 far observer — 60 blocks east (no AI rows expected; pairing only).
pub(super) const OP_FAR: [f64; 3] = [70.5, 64.0, 10.5];
/// P2/P3 observer — 3 blocks east of PIGLIN_CELL: inside the 3.0-block
/// entity-interaction range (`ServerGamePacketListenerImpl.java:2137`) and
/// inside the 16-block sound broadcast range.
pub(super) const OP_EAST_3: [f64; 3] = [13.5, 64.0, 10.5];
/// P5 observer — 6 blocks east (inside FOLLOW_RANGE 16, LOS blocked by the
/// wall column at x = 13).
pub(super) const OP_EAST_6: [f64; 3] = [16.5, 64.0, 10.5];
/// P5 phase-2 second piglin — 3 blocks NORTH of PIGLIN_CELL (within the
/// hit piglin's NEARBY_ADULT_PIGLINS sensor range for the broadcast).
pub(super) const PIGLIN_NORTH: [f64; 3] = [10.5, 64.0, 7.5];
/// P4 zombification cells (two counter variants + two negative controls).
pub(super) const PIGLIN_Z_A: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const PIGLIN_Z_B: [f64; 3] = [20.5, 64.0, 10.5];
pub(super) const PIGLIN_Z_NOAI: [f64; 3] = [30.5, 64.0, 10.5];
pub(super) const PIGLIN_Z_IMMUNE: [f64; 3] = [40.5, 64.0, 10.5];
pub(super) const PIGLIN_Z_PEACEFUL: [f64; 3] = [50.5, 64.0, 10.5];
/// P4 observer — 6 blocks east of PIGLIN_Z_A (sound range for the
/// converted sound; the zombified_piglin pairs at the same cell).
pub(super) const OP_Z: [f64; 3] = [16.5, 64.0, 10.5];
/// P6 guarded-block cells: gold block at G, breaking op adjacent; the
/// angry piglin 5 blocks west; the far (non-angered) piglin 25 blocks east
/// (outside the bbox-inflate-16 anger range); the stone control block +
/// its piglin 5 blocks north-west.
pub(super) const GOLD_BLOCK_POS: [i32; 3] = [30, 64, 20];
pub(super) const OP_GUARD: [f64; 3] = [31.5, 64.0, 20.5];
pub(super) const PIGLIN_GUARDED: [f64; 3] = [25.5, 64.0, 20.5];
pub(super) const PIGLIN_GUARD_FAR: [f64; 3] = [55.5, 64.0, 20.5];
pub(super) const STONE_BLOCK_POS: [i32; 3] = [30, 64, 15];
/// P7 cells: piglin center; the soul-lantern item 1 block east; the
/// porkchop control item 1 block west — BOTH inside the pickup scan box
/// (piglin bbox inflate by `ITEM_PICKUP_REACH = (1,0,1)`, Mob.java:108 +
/// scan `Mob.aiStep :519-520` → x ∈ [9.2, 11.8]); the 2-block layout was
/// OUTSIDE the scan and never attempted (round-2 failure). The player sits
/// 25 blocks away — OUTSIDE the 16-block sight range (an idle adult piglin
/// targets any player it can see, the P6 sight-hostility confound).
pub(super) const PIGLIN_REP: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const OP_REP: [f64; 3] = [35.5, 64.0, 10.5];
pub(super) const LANTERN_ITEM_CELL: [f64; 3] = [11.5, 64.0, 10.5];
pub(super) const PORKCHOP_ITEM_CELL: [f64; 3] = [9.5, 64.0, 10.5];
/// P8 kill cells + observers (death sounds: 5 blocks ≤ 16).
pub(super) const PIGLIN_KILL: [f64; 3] = [10.5, 64.0, 30.5];
pub(super) const OP_KILL_P: [f64; 3] = [15.5, 64.0, 30.5];
/// The /kill-negative piglin — a DISTINCT cell so its summon never
/// collides with the first (still-DYING, removal-pending) kill piglin.
pub(super) const PIGLIN_KILL2: [f64; 3] = [10.5, 64.0, 35.5];
pub(super) const BRUTE_KILL: [f64; 3] = [10.5, 64.0, 40.5];
pub(super) const OP_KILL_B: [f64; 3] = [15.5, 64.0, 40.5];
/// P5 anger window control cell (the fresh AI piglin that must NOT become
/// aggressive while the op hides behind the wall — 3 blocks north of
/// PIGLIN_CELL, outside the wall's z span 7..12? YES: the wall spans
/// z 7..12 (core P5 loop) and the ray from the control at z 7.5 to the op
/// crosses x=13 within the span, so its LOS stays blocked; the
/// stroll-absorbed LIMITS apply).
pub(super) const PIGLIN_CTRL: [f64; 3] = [10.5, 64.0, 7.5];

/// `/damage @e[type=minecraft:<kind>,limit=1] <amount> minecraft:generic
/// by <op>` — the blaze-slice `damage_by` form (op attribution is what
/// gates `wasHurtBy`'s Player branch and the `dropExperience` gate).
pub(super) fn damage_by(op: &str, kind: &str, amount: f64) -> String {
    format!("damage @e[type=minecraft:{kind},limit=1] {amount} minecraft:generic by {op}")
}

/// Decode one `Cb::Other { id: play_cb::SWING_ANIMATION }` row
/// (`ClientboundSwingAnimationPacket.java:14,22`: VAR_INT entity,
/// InteractionHand byte, SwingAnimation.STREAM_CODEC = VAR_INT type +
/// VAR_INT duration — `SwingAnimation.java:17`). Returns
/// (tick, entity, hand, type, duration).
pub(super) fn swing_events(
    ev: &[crate::vanilla_likeness::harness::Event],
) -> Vec<(u64, i32, i32, i32, i32)> {
    use crate::vanilla_likeness::harness::packets::Cb;
    use crate::vanilla_likeness::vanilla;
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Other { id, .. } if *id == vanilla::play_cb::SWING_ANIMATION => {
                let mut r = Rd::new(&e.raw);
                let entity = r.varint().expect("swing entity varint");
                let hand = r.u8().expect("swing hand byte") as i32;
                let ty = r.varint().expect("swing animation type");
                let duration = r.varint().expect("swing animation duration");
                r.finish().expect("swing trailing bytes");
                Some((e.tick, entity, hand, ty, duration))
            }
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Self-check
// ---------------------------------------------------------------------------

/// Test-local identity control for the slice: the constants the rows rely
/// on must be pairwise distinct and match the derivations (the
/// blaze/breeze-slice self-check pattern).
#[test]
fn edge_tax_monsters_piglin_support_self_check() {
    // The fresh health values must differ from the 20.0 class default the
    // pairing compares against (Piglin.java:71 / PiglinBrute.java:34).
    assert!(
        (PIGLIN_MAX_HEALTH - 16.0).abs() < 1e-6 && (BRUTE_MAX_HEALTH - 50.0).abs() < 1e-6,
        "piglin 16.0 / brute 50.0"
    );
    assert_ne!(PIGLIN_MAX_HEALTH, 20.0, "16.0 != the 20.0 class default");
    assert_ne!(BRUTE_MAX_HEALTH, 20.0, "50.0 != the 20.0 class default");
    // The asserted wire indices must be distinct accessors (the chain
    // derivation: Entity 0-7, LivingEntity 8-14, Mob 15, AbstractPiglin
    // 16, Piglin 17-19).
    let idx = [
        IDX_HEALTH,
        IDX_IMMUNE_ZOMBIFICATION,
        IDX_BABY,
        IDX_CHARGING_CROSSBOW,
        IDX_DANCING,
    ];
    for (i, a) in idx.iter().enumerate() {
        for (j, b) in idx.iter().enumerate() {
            if i < j {
                assert_ne!(a, b, "wire indices pairwise distinct");
            }
        }
    }
    assert_eq!(
        IDX_IMMUNE_ZOMBIFICATION, 16,
        "AbstractPiglin extends Mob 15"
    );
    assert_eq!(
        IDX_BABY, 17,
        "Piglin.DATA_BABY_ID first in Piglin.java:66-68"
    );
    assert_eq!(IDX_CHARGING_CROSSBOW, 18);
    assert_eq!(IDX_DANCING, 19);
    // The barter table must mirror the JSON: 19 entries, total weight 469,
    // every count range min <= max, and the two `potion` rows are
    // distinguished ONLY by weight in this mirror (fire_resistance 8 vs
    // water 10 — the set_potion modifier is not part of the membership
    // assertion; the harness observes the item NAME).
    assert_eq!(BARTER_TABLE.len(), 19, "19 weighted entries");
    let total: i32 = BARTER_TABLE.iter().map(|(_, w, _, _)| w).sum();
    assert_eq!(total, BARTER_WEIGHT_TOTAL, "total weight 469");
    for (name, _, min, max) in BARTER_TABLE {
        assert!(min <= max, "{name}: count range {min}..{max}");
        assert!(!name.is_empty());
    }
    // The cadence/counter arithmetic: admire forget+drop at ttl+1 = 120;
    // the zombification threshold is STRICTLY > 300 (counter 301).
    assert_eq!(ADMIRE_DROP_DELAY, ADMIRE_TTL + 1);
    assert_eq!(CONVERSION_TIME, 300);
    assert!(
        CONVERSION_TIME + 1 == 301,
        "the 301st counter value converts"
    );
    // The throw law: componentwise 0.3 on a UNIT vector → norm exactly
    // 0.3 (BehaviorUtils.java:87,99).
    let v = [0.6_f64, 0.8_f64, 0.0];
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let scaled = [
        v[0] / n * THROW_SPEED,
        v[1] / n * THROW_SPEED,
        v[2] / n * THROW_SPEED,
    ];
    let norm = (scaled[0] * scaled[0] + scaled[1] * scaled[1] + scaled[2] * scaled[2]).sqrt();
    assert!((norm - 0.3).abs() < 1e-12, "throw norm {norm}");
    // The XP splits must be the derived orb sequences (getExperienceValue
    // ExperienceOrb.java:357-359 — the FIBONACCI ladder, re-read
    // 2026-12-17): 5 → 3+1+1 (mergeable tail), 20 → 17+3.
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
    assert_eq!(split(PIGLIN_XP), vec![3, 1, 1]);
    assert_eq!(split(BRUTE_XP), vec![17, 3]);
    // The voice-pitch band: adult makeSound pitch (0.8, 1.2)
    // (LivingEntity.java:2457-2459) contains 1.0 and excludes the baby
    // band floor.
    assert!(1.0_f64 > 0.8 && 1.0_f64 < 1.2);
    // MetaValue shape guard: the barter item row decodes as a Stack.
    let _ = crate::vanilla_likeness::harness::packets::MetaValue::Stack(
        crate::vanilla_likeness::harness::packets::Stack::empty(),
    );
}
