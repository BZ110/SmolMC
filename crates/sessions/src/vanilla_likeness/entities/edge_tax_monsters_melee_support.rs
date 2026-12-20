//! `edge_tax_monsters_melee` support — the TYPE-AXIS MONSTERS-MELEE family,
//! slice 1: WARDEN + CREAKING (the scout-ranked #3/#5 gaps: warden
//! vibration/anger/darkness; creaking heart-binding). Status: AWAITING
//! VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` (and `unz/data/` for
//! tags/damage types). This module holds ONLY helpers + constants + the
//! wire-shape inventory; every scenario lives in
//! `edge_tax_monsters_melee_warden.rs` / `edge_tax_monsters_melee_creaking.rs`
//! with its own VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! `edge_tax_monsters_melee_support` chains `edge_tax_equine_support::*`,
//! which chains `edge_tame2_support::*` → `edge_breed_support::*` →
//! `edge_drops_support::*` (the same chain equine/small_animals used).
//! Available from the chain: `dual!` (one SmolMC test + one `#[ignore]`d
//! stock witness per scenario), `op_player`, `cmd`, `ok`, `exec_fail`,
//! `poke`, `steps`, `await_event`, `await_event_bulk`, `bulk_steps`,
//! `sounds_named`, `added`, `removed_at`, `inventory`, `clear`, `slot`,
//! `meta_bool/byte/int/float`, `summon_wait_frac`, `summon_wait_trim`,
//! `frac_coord`, `pen3`, `set_passengers_events`, `event_codes`, `has_event`,
//! `set_difficulty`, `sound_reports`, `assert_one_sound_exact`,
//! `assert_one_sound_volume_range`, `uuid_nbt_ints`, `data_pos3`,
//! `meta_reports`, `paired_meta`. `gamerule` (edge_phys_support) and
//! `combat::{health, assert_health}` are imported directly by other type-axis
//! slices the same way. `summon`/`summon_batch`/`ok`/`exec_fail` come from
//! `edge_spawn_support` (imported per type file).
//!
//! # Wire-index inventory (declaration order — `SynchedEntityData.defineId`
//! assigns ids through the class tree; the layout is VERIFIED against the
//! committed `edge_spawn_nbt`/`edge_tame2`/`edge_breed_tame`/small_animals
//! layouts and re-derived from `unz/` for this slice)
//!
//! - Entity 0-7 (SHARED_FLAGS 0, AIR_SUPPLY 1, CUSTOM_NAME 2,
//!   CUSTOM_NAME_VISIBLE 3, SILENT 4, NO_GRAVITY 5, POSE **6**, TICKS_FROZEN
//!   7 — `Entity.java:257-271`; POSE uses `EntityDataSerializers.POSE` =
//!   varint ordinal — harness `packets.rs` `"POSE" => MetaValue::Pose`).
//!   Pose ordinals (`Pose.java:13`): STANDING 0, FALL_FLYING 1, SLEEPING 2,
//!   SWIMMING 3, SPIN_ATTACK 4, CROUCHING 5, LONG_JUMPING 6, DYING 7,
//!   CROAKING 8, USING_TONGUE 9, SITTING 10, ROARING **11**, SNIFFING **12**,
//!   EMERGING **13**, DIGGING **14**, SLIDING 15, SHOOTING 16, INHALING 17.
//! - LivingEntity 8-14, static-field declaration order
//!   (`LivingEntity.java:184-190`): LIVING_ENTITY_FLAGS 8, HEALTH **9**,
//!   EFFECT_PARTICLES 10, EFFECT_AMBIENCE_ID 11, ARROW_COUNT 12,
//!   STINGER_COUNT 13, SLEEPING_POS 14.
//! - Mob 15 (`Mob.DATA_MOB_FLAGS_ID` — `Mob.java:103`); Monster and
//!   PathfinderMob define NO synched data (grep-verified: zero
//!   `defineSynchedData`/`defineId` in either file).
//! - **Warden** (`Warden.java:88`): the ONLY Warden define is
//!   CLIENT_ANGER_LEVEL (INT) → **index 16**. Default 0
//!   (`Warden.java:224`) — synced by `syncClientAngerLevel`
//!   (`Warden.java:231-233`) only from `customServerAiStep` at
//!   `tickCount % 20 == 0` (`Warden.java:288-291`), AFTER
//!   `angerManagement.tick` decays (`Warden.java:289` before `:290`), and
//!   once at NBT load (`readAdditionalSaveData` `Warden.java:428`).
//! - **Creaking** (`Creaking.java:61-64`), declaration order: CAN_MOVE
//!   (BOOLEAN, default true — `Creaking.java:125`) → **16**; IS_ACTIVE
//!   (BOOLEAN, default false — `:126`) → **17**; IS_TEARING_DOWN (BOOLEAN,
//!   default false — `:127`) → **18**; HOME_POS (OPTIONAL_BLOCK_POS, default
//!   empty — `:128`) → **19**. Defaults are omitted from the pairing bundle
//!   and only dirty-synced on change (`SynchedEntityData.set`).
//!
//! # Warden anger system (the W-file contract — all bytes from `unz/`)
//!
//! - `AngerLevel` (`AngerLevel.java:10`): CALM(0, WARDEN_AMBIENT,
//!   WARDEN_LISTENING), AGITATED(40, WARDEN_AGITATED,
//!   WARDEN_LISTENING_ANGRY), ANGRY(80, WARDEN_ANGRY,
//!   WARDEN_LISTENING_ANGRY). `byAnger` (`:39-52`) scans DESCENDING
//!   minimums, first `anger >= minimum` wins; `isAngry` == ANGRY (`:54-56`).
//! - `AngerManagement` (`AngerManagement.java`): MAX_ANGER **150**
//!   (`:35` — `increaseAnger` caps `min(150, current+increment)` `:151-155`);
//!   DEFAULT_ANGER_DECREASE 1 (`:36`); `tick` (`:78-123`) decrements every
//!   suspect/uuid entry with `anger > 1` (entries at 1 are REMOVED, `:91-92`
//!   uuid / `:106-110` suspect) — the warden calls it at
//!   `tickCount % 20 == 0` (`Warden.java:288-289`) → decay −1 per 20
//!   warden-ticks. conversionDelay 0..2 random init (`:37`) re-syncs the
//!   UUID-resident anger every 2 ticks (`:79-83`) — only relevant for
//!   NBT-loaded anger (UUID pairs), cited not asserted.
//! - Increments: touch/push `doPush` → `increaseAngerAt(entity)` default
//!   **35** (`Warden.java:451-453,539-547`; TOUCH_COOLDOWN memory 20 ticks
//!   `:540-541`); the projectile branches are keyed on the VIBRATION SOURCE
//!   ENTITY being a Projectile with an owner (`VibrationInfo.getProjectileOwner`
//!   `VibrationInfo.java:33-45`) — r3 CORRECTION: PROJECTILE_SHOOT carries
//!   the OWNER as its source entity (`Projectile.java:137-138` +
//!   `Entity.java:1529-1531` — `getOwner()`), so a shoot vibration NEVER has
//!   a projectileOwner → ELSE branch `increaseAngerAt(sourceEntity)` **35**
//!   (`Warden.java:663-665`, no RECENT_PROJECTILE set); PROJECTILE_LAND
//!   (`Projectile.java:344` — source = the projectile) DOES: FIRST landing
//!   (RECENT_PROJECTILE unset) within 30 of the owner → **+10** with
//!   playSound (`Warden.java:656-659`; memory 100 ticks `:662`); a landing
//!   inside the 100-tick RECENT_PROJECTILE window → **+35**
//!   (`Warden.java:651-656`). `{HasBeenShot:1b}` suppresses the shoot event
//!   entirely (`Projectile.java:122,136-140`).
//!   hurt → `increaseAngerAt(attacker, ANGRY.getMinimumAnger() + 20 = 100,
//!   false)` (`Warden.java:500-517` — 80+20); Roar → +20 (`Roar.java:37`);
//!   sniff completion within 6 XZ/20 Y of NEAREST_ATTACKABLE → +35
//!   (`Sniffing.java:41-44`).
//! - Listening sound: `increaseAngerAt(..., playSound=true)` →
//!   `playListeningSound` (`Warden.java:466-468`) →
//!   `playSound(getAngerLevel().getListeningSound(), 10.0F, getVoicePitch())`
//!   (`Warden.java:432-437`) — volume 10.0 EXACT, pitch
//!   `(rand−rand)·0.2+1.0` OPEN (0.8, 1.2) (`LivingEntity.java:2457-2459`
//!   adult branch). The CALM→AGITATED switch (WARDEN_LISTENING →
//!   WARDEN_LISTENING_ANGRY) is the exact anger-threshold discriminator.
//! - Vibration reception (`Warden.java:642-676` `onReceiveVibration`):
//!   VIBRATION_COOLDOWN memory **40** ticks (`:644` — the gate is in
//!   `canReceiveVibration` `:621`: no reception while the memory is present),
//!   EntityEvent **61** broadcast (`:645`), WARDEN_TENDRIL_CLICKS
//!   `playSound(5.0F, getVoicePitch())` (`:646`), then the anger branches;
//!   `setDisturbanceLocation` when not angry (`:667-673`).
//! - Vibration pipeline (`VibrationSystem.java`): travel time =
//!   `Mth.floor(distance)` (`:133-135` default `calculateTravelTimeInTicks`);
//!   distance = vibration origin → listener position source
//!   (`Listener.scheduleVibration` `:311-313`: `origin.distanceTo(dest)`);
//!   the warden's listener radius **16** (`Warden.java:600-602`), position
//!   source `EntityPositionSource(warden, getEyeHeight())` (`Warden.java:596`
//!   — eye height = 2.9 × 0.85 = **2.465** `EntityDimensions.java:13` +
//!   `EntityTypes.java:341` sized(0.9F, 2.9F)); listenable tag
//!   `GameEventTags.WARDEN_CAN_LISTEN` (`Warden.java:610-612` —
//!   `unz/data/minecraft/tags/game_event/warden_can_listen.json`: includes
//!   step (frequency 1 — `VibrationSystem.java:44`), projectile_land
//!   (frequency 2 — `:48`), entity_damage (7), explode (15), shriek, ...).
//!   Occlusion: ONLY `OCCLUDES_VIBRATION_SIGNALS` (wool) blocks
//!   (`Listener.isOccluded` `:325-345`) — obsidian/air pass.
//!   r3 STEP-accumulator gate (T-13): the STEP game event itself is emitted
//!   only when `moveDist > nextStep` — `nextStep` starts at 1.0
//!   (`Entity.java:310`), each 1-block horizontal step adds
//!   `horizontalDistance × 0.6` (`:951-955`), and after each firing
//!   `nextStep = (int)moveDist + 1` (`:967,1356-1358`) — the FIRST step of a
//!   fresh entity never vibrates (pressure-plate/stepOn fixtures do NOT
//!   transfer: `stepOn` is not accumulator-gated).
//!   r3 SOUND-DELIVERY gates (T-14/T-16): `Entity.playSound`/makeSound
//!   emissions broadcast with range `SoundEvent.getRange(volume)`
//!   (`SoundEvent.java:40-42` — fixedRange orElse `volume > 1 ? 16×volume :
//!   16`) and the recipient gate is `distSq < range²` STRICT
//!   (`PlayerList.broadcast`); particles gate at 32 blocks
//!   (`ServerLevel.sendParticles` — `closerToCenterThan(..., 32)`); the
//!   effect wire flags byte carries FLAG_BLEND 0x08 for SELF-applied effects
//!   (`ServerPlayer.java:1853` — `ClientboundUpdateMobEffectPacket.java:14-17`).
//!   Vibration particle: `VibrationParticleOption(positionSource,
//!   travelTime)` sent at selection (`Ticker.trySelectAndScheduleVibration`
//!   `:196-207`) — harness decodes it (`packets.rs` `Particle::vibration()`
//!   → `Vibration { destination, arrival_ticks }`).
//! - STEP vibration source: `Entity.vibrationAndSoundEffectsFromBlock`
//!   (`Entity.java:1072-1090`) — onGround + shouldVibrate →
//!   `GameEvent.STEP` at `this.position()` with context (entity, blockState).
//!   Player move packets run the full `Entity.move`
//!   (`ServerGamePacketListenerImpl.handlePlayerPositionChange`
//!   `:1319` `player.move(MoverType.PLAYER, ...)`) → STEP fires (the blocks
//!   pressure-plate rows prove the same movement path triggers `stepOn`).
//!   Rotation-only packets are NOT used in the warden rows (a zero-delta
//!   move would still run the block path — excluded by design).
//! - Roar transition at ANGRY: `SetRoarTarget` (IDLE/INVESTIGATE lists —
//!   `WardenAi.java:90,94,102`) takes `getEntityAngryAt`
//!   (`Warden.java:473-475` — only when `isAngry`); `Roar.start`
//!   (`Roar.java:28-38`): ROAR_SOUND_DELAY 25, Pose.ROARING, +20 anger
//!   (playSound=false); `Roar.tick` (`:44-49`): WARDEN_ROAR
//!   `playSound(3.0F, 1.0F)` EXACT after the delay; `Roar.stop` (`:51-61`):
//!   STANDING + `setAttackTarget` (→ `Warden.java:519-524`: erase ROAR_TARGET,
//!   set ATTACK_TARGET, erase CANT_REACH_WALK_TARGET_SINCE,
//!   SonicBoom.setCooldown **200**).
//! - Sonic boom damage/knockback contract: DEDUP — pinned by
//!   `combat/edge_residual_mobs.rs::sonic_boom` (stock green: 10.0F
//!   `sonic_boom` DamageEvent through armour, push vector, 200-tick cooldown
//!   window after `setAttackTarget`). This slice does NOT re-pin it; the
//!   `doHurtTarget`-side cooldown 40 (`Warden.java:217`) is pinned in W-4.
//!
//! # Warden lifecycle constants
//!
//! - `Warden.java:80-102`: VIBRATION_COOLDOWN_TICKS 40,
//!   TIME_TO_USE_MELEE_UNTIL_SONIC_BOOM 200, MAX_HEALTH 500,
//!   MOVEMENT_SPEED_WHEN_FIGHTING 0.3F, KNOCKBACK_RESISTANCE 1.0F,
//!   ATTACK_KNOCKBACK 1.5F, ATTACK_DAMAGE 30, FOLLOW_RANGE 24,
//!   DARKNESS_DISPLAY_LIMIT 200, DARKNESS_DURATION **260**, DARKNESS_RADIUS
//!   **20**, DARKNESS_INTERVAL **120**, ANGERMANAGEMENT_TICK_DELAY 20,
//!   DEFAULT_ANGER 35, PROJECTILE_ANGER 10, ON_HURT_ANGER_BOOST 20,
//!   RECENT_PROJECTILE_TICK_THRESHOLD 100, TOUCH_COOLDOWN_TICKS 20.
//! - Darkness aura: `customServerAiStep` (`Warden.java:284-286`):
//!   `(tickCount + getId()) % 120 == 0` → `applyDarknessAround(level,
//!   position, this, 20)`; `applyDarknessAround` (`Warden.java:409-413`):
//!   `MobEffectInstance(DARKNESS, 260, 0, false, false)` (ambient=false,
//!   visible=false, add sets blend flag, refresh clears it) → `MobEffectUtil.addEffectToPlayers
//!   Around(level, source, position, radius, darkness, 200)`
//!   (`MobEffectUtil.java:56-66`: survival-mode players, not allied with
//!   source, `closerThan(radius)`, and (`!hasEffect || amplifier < new ||
//!   endsWithin(200 − 1 = 199)`). ClientboundAddEntityPacket.java:37 sends getId() as the
//!   network id — the first aura tick is bounded `[summon+1, summon+120]`,
//!   the CADENCE between applications is exactly 120 warden-ticks.
//! - Dig lifecycle: `WardenAi.java:49` DIGGING_DURATION = ceil(100) = **100**;
//!   `Digging.java:27-43`: start onGround → Pose.DIGGING + WARDEN_DIG
//!   `playSound(5.0F, 1.0F)` EXACT; stop → `remove(DISCARDED)` (the warden
//!   sinks away). `Warden.isInvulnerableTo` (`Warden.java:156-162`):
//!   DIGGING/EMERGING → invulnerable unless the source carries
//!   `DamageTypeTags.BYPASSES_INVULNERABILITY` (`unz/data/minecraft/tags/
//!   damage_type/bypasses_invulnerability.json`: out_of_world + generic_kill
//!   ONLY). `/damage` on an invulnerable target throws
//!   `commands.damage.invulnerable` (`DamageCommand.java:22,40-48`).
//!   `SummonCommand.java:41-46`: NBT summons SKIP `finalizeSpawn`
//!   (finalize=false with the nbt argument) → a `{}`-NBT warden has NO
//!   DIG_COOLDOWN and digs immediately; a no-NBT summon runs
//!   `finalizeSpawn(COMMAND)` → `Warden.java:488-489` sets DIG_COOLDOWN 1200
//!   → no dig. The combat fixture NBT
//!   `{PersistenceRequired:1b,Brain:{memories:{"minecraft:dig_cooldown":
//!   {value:{},ttl:2400L}}}}` + `Warden.tick` (`Warden.java:241-243`)
//!   keeps a warden undigging for the full window.
//! - Emergence: TRIGGERED spawns only (`Warden.java:490-494`:
//!   `spawnReason == EntitySpawnReason.TRIGGERED` → Pose.EMERGING +
//!   IS_EMERGING `WardenAi.EMERGE_DURATION` = ceil(133.59999) = **134** +
//!   WARDEN_AGITATED `playSound(5.0F, 1.0F)` EXACT);
//!   `getAddEntityPacket` (`Warden.java:132-134`): AddEntity `data` = 1 when
//!   EMERGING else 0 (harness exposes `Cb::AddEntity.data`). The shrieker is
//!   the TRIGGERED source (`SculkShriekerBlockEntity.java:200-202` —
//!   `SpawnUtil.trySpawnMob(WARDEN, TRIGGERED, level, pos, 20, 5, 6,
//!   ON_TOP_OF_COLLIDER, false)`; `SpawnUtil.java:23-52` →
//!   `EntityType.create(..., spawnReason, ...)` calls `finalizeSpawn`
//!   (`EntityType.java:179`)). `/summon` uses `EntitySpawnReason.COMMAND`
//!   (`SummonCommand.java:60,67`) — emergence is NOT reachable via /summon.
//! - Melee: `Warden.doHurtTarget` (`Warden.java:214-219`): EntityEvent **4**
//!   broadcast + WARDEN_ATTACK_IMPACT `playSound(10.0F, getVoicePitch())`
//!   (10.0 EXACT, pitch OPEN (0.8,1.2)) + `SonicBoom.setCooldown(this, 40)`
//!   + `super.doHurtTarget` → `Mob.doHurtTarget` (`Mob.java:1494-1514`):
//!   dmg = ATTACK_DAMAGE attribute (30 — attr_base CITED, not re-pinned),
//!   weapon empty → `createDamageSource` → `damageSources().mobAttack(this)`
//!   (`LivingEntity.java:4394-4396`) → `minecraft:mob_attack` DamageEvent
//!   (cause = direct = attacker); `playAttackSound` (Warden: no override →
//!   no second sound).
//! - Attribute bases: DEDUP — warden/creaking rows EXIST in the 90-species
//!   `attr_base` matrix (`attr_base_rows.rs:14348+` warden; `:3179+`
//!   creaking — grep-verified 2026-12-13, the equine C-1 lesson applied);
//!   cited not re-pinned.
//!
//! # Shrieker / WardenSpawnTracker (the W-6 contract)
//!
//! - `SculkShriekerBlockEntity.java:45-61`: WARNING_SOUND_RADIUS 10,
//!   WARDEN_SPAWN_ATTEMPTS 20, WARDEN_SPAWN_RANGE_XZ 5, WARDEN_SPAWN_RANGE_Y
//!   6, DARKNESS_RADIUS **40**, SHRIEKING_TICKS **90**; SOUND_BY_LEVEL
//!   (`:51-56`): 1→WARDEN_NEARBY_CLOSE, 2→WARDEN_NEARBY_CLOSER,
//!   3→WARDEN_NEARBY_CLOSEST, 4→WARDEN_LISTENING_ANGRY — reply sound
//!   `playSound(null, x±10,y±10,z±10, sound, HOSTILE, 5.0F, 1.0F)`
//!   (`:185-198`) ONLY when the summon attempt fails (`:176-177`).
//! - `tryShriek` (`:125-136`): player + !SHRIEKING → warningLevel = 0 →
//!   `!canRespond || tryToWarn` → shriek. `canRespond` (`:156-158`):
//!   CAN_SUMMON property (default FALSE — `SculkShriekerBlock.java:44`) +
//!   difficulty != PEACEFUL + `GameRules.SPAWN_WARDENS` ("spawn_wardens",
//!   default true — `GameRules.java:77`). `tryToWarn` →
//!   `WardenSpawnTracker.tryWarn` (`WardenSpawnTracker.java:71-96`): no
//!   warden within a 48³ box (`:98-103`), nearby players (16, non-spectator,
//!   alive — `:105-110`) + trigger player, any-on-cooldown → empty; else the
//!   highest tracker increments (+1, clamp 0..**4**, cooldown **200** —
//!   `:112-127`), copies to all, returns the level.
//! - `shriek` (`:151-158`): SHRIEKING=true + `scheduleTick(90)` +
//!   `levelEvent(3007, pos, 0)` (harness `Cb::LevelEvent { kind, pos, data,
//!   global }`) + `GameEvent.SHRIEK`. Expiry (`SculkShriekerBlock.java:70-78`):
//!   SHRIEKING=false + `tryRespond` (`:174-183`): canRespond && warningLevel
//!   > 0 → `trySummonWarden` (level < 4 → false → reply sound) +
//!   `Warden.applyDarknessAround(level, center, null, 40)` (source null →
//!   alliance gate skipped — `MobEffectUtil.java:59`).
//! - Use natural warning progression. WardenSpawnTrackerCommand is
//!   behind the debug command gate, unavailable on the stock server.
//!
//! # Creaking heart-binding (the C-file contract — all bytes from `unz/`)
//!
//! - `Creaking.java:66-78`: ATTACK_ANIMATION_DURATION 15, MAX_HEALTH **1**,
//!   ATTACK_DAMAGE 3.0F, FOLLOW_RANGE 32.0F, ACTIVATION_RANGE_SQ **144.0F**,
//!   ATTACK_INTERVAL **40**, SPEED_MULTIPLIER_WHEN_IDLING 0.3F,
//!   CREAKING_ORANGE 16545810, CREAKING_GRAY 6250335,
//!   INVULNERABILITY_ANIMATION_DURATION **8**, TWITCH_DEATH_DURATION **45**,
//!   MAX_PLAYER_STUCK_COUNTER **4**. `createAttributes` (`:131-133`):
//!   MAX_HEALTH 1.0, MOVEMENT_SPEED 0.4000000059604645, ATTACK_DAMAGE 3.0,
//!   FOLLOW_RANGE 32.0, STEP_HEIGHT 1.0625 (attr_base CITED).
//! - Heart link: `Creaking.tick` (`Creaking.java:252-288`): homePos != null
//!   → the block entity at homePos must be a `CreakingHeartBlockEntity`
//!   AND `isProtector(this)` — otherwise `setHealth(0.0F)` EVERY tick.
//!   CONSEQUENCE (source-derived, stock-witness-verified design input): a
//!   `{home_pos:...}` NBT summon whose heart does not list it DIES on its
//!   first tick — the only LIVING bound creaking is a heart-spawned
//!   PROTECTOR. `hurtServer` (`:150-187`) additionally gates on
//!   `!isDeadOrDying()` — a dying bound creaking rejects `/damage` with
//!   `commands.damage.invulnerable` like any other.
//! - Invulnerability while protected: `hurtServer` (`:150-187`): homePos !=
//!   null + !BYPASSES_INVULNERABILITY → requires a directEntity that is a
//!   LivingEntity/Projectile OR a responsiblePlayer; then
//!   `invulnerabilityAnimationRemainingTicks = 8` + EntityEvent **66** +
//!   `GameEvent.ENTITY_ACTION` + (protector: responsiblePlayer →
//!   `creakingHurt()`; `playHurtSound` → CREAKING_SWAY via
//!   `getHurtSound` `:445-448` bound branch) and **returns true WITHOUT
//!   applying damage** (`super.hurtServer` is never called on this path —
//!   `/damage` replies `commands.damage.success` yet health never moves).
//!   `fireImmune` = `isHeartBound() || super` (`:354-357` — the EntityType
//!   is NOT fire-immune `EntityTypes.java:198`); `canUsePortal` =
//!   `!isHeartBound() && super` (`:359-362`).
//! - `DamageCommand` `by <entity>` (`DamageCommand.java:33-34`):
//!   `new DamageSource(type, entity)` → `DamageSource.java:49-51`
//!   `this(type, causingEntity, causingEntity)` → directEntity = cause =
//!   the entity — `by @s` satisfies the LivingEntity gate with the player.
//! - Heart block: `CreakingHeartBlock.java` — states AXIS/STATE/NATURAL
//!   (`:39-41`); default UPROOTED + axis Y + natural false (`:45`);
//!   `CreakingHeartState` (`CreakingHeartState.java:7`): UPROOTED("uprooted"),
//!   DORMANT("dormant"), AWAKE("awake"); `hasRequiredLogs` (`:93-108`): BOTH
//!   axis-direction neighbours must be `BlockTags.PALE_OAK_LOGS`
//!   (`unz/data/minecraft/tags/block/pale_oak_logs.json`: pale_oak_log,
//!   pale_oak_wood, stripped_pale_oak_log, stripped_pale_oak_wood) WITH the
//!   SAME AXIS property; block tick `updateState` (`:86-91`): UPROOTED +
//!   logs → AWAKE iff `EnvironmentAttributes.CREAKING_ACTIVE` else DORMANT;
//!   `updateShape` schedules a 1-tick recheck (`:71-74`); the BE ticker
//!   (`getTicker` `:54-56`) runs ONLY when STATE != UPROOTED →
//!   `CreakingHeartBlockEntity.serverTick` (`:74-148`): ticker interval
//!   `random.nextInt(5) + 20` (`:107` — UPDATE_TICKS 20 + VARIANCE 5,
//!   `:53-54`); `updateCreakingState` (`:150-158`): no logs + no creaking →
//!   UPROOTED; else AWAKE/DORMANT by CREAKING_ACTIVE.
//! - CREAKING_ACTIVE: `EnvironmentAttributes.java:61` ("gameplay/
//!   creaking_active", default false, syncable) driven by the OVERWORLD_DAY
//!   timeline keyframes `12600 true / 23401 false` (`Timelines.java:71-72`
//!   = `unz/data/minecraft/timeline/day.json` "minecraft:
//!   gameplay/creaking_active" — period 24000; markers day 1000, noon 6000,
//!   night 13000, midnight 18000 — `day.json:5-24`). Night window
//!   `[12600, 23401)`; `/time set 13000` activates, `/time set 1000`
//!   deactivates (clock-only set — the timeline tracks the overworld clock).
//! - Natural spawn: `serverTick` (`:119-134`): creakingInfo == null +
//!   AWAKE + `isSpawningMonsters()` + difficulty != PEACEFUL + nearest
//!   player within **32** (`:122`) → `spawnProtector` (`:224-238`):
//!   `SpawnUtil.trySpawnMob(CREAKING, SPAWNER, level, heartPos, 5, 16, 8,
//!   ON_TOP_OF_COLLIDER_NO_LEAVES, true)` (`:226` — XZ **16**, Y **8**,
//!   **5** attempts; `SpawnUtil.java:23-52` + Strategy `:100-103`); on
//!   success: `GameEvent.ENTITY_PLACE` + EntityEvent **60** +
//!   `setTransient(heartPos)` (→ HOME_POS = heart pos, `Creaking.java:99-106`)
//!   + CREAKING_SPAWN (`makeSound` → 1.0/(0.8,1.2) OPEN) +
//!   CREAKING_HEART_SPAWN `level.playSound(null, heartPos, ..., 1.0F, 1.0F)`
//!   EXACT (`:128-129`); `SpawnUtil` itself plays `playAmbientSound`
//!   (`SpawnUtil.java:44` → `Mob.java:317-319` makeSound → CREAKING_AMBIENT
//!   inactive branch `Creaking.java:440-443` → 1.0/(0.8,1.2) OPEN).
//! - Despawn gates (`CreakingHeartBlockEntity.java:136-143`):
//!   `!CREAKING_ACTIVE && !isPersistenceRequired()` OR
//!   `distanceToCreaking() > 34` (DISTANCE_CREAKING_TOO_FAR `:49`) OR
//!   `playerIsStuckInYou()` → `removeProtector(null)` → **immediate**
//!   `tearDown` (`:362-379` null branch: no death effects).
//! - Player/explosion break: `playerWillDestroy` (`CreakingHeartBlock.java:
//!   172-181`) / `onExplosionHit` (`:148-169`, requires
//!   `shouldAffectBlocklikeEntities` — TNT interaction →
//!   `getDestroyType(TNT_EXPLOSION_DROP_DECAY)` → DESTROY, `ServerLevel
//!   .java:1291-1292` + `Explosion.java:76-89`) → `removeProtector(source)`
//!   → NON-null branch (`:370-374`): `creakingDeathEffects` (die +
//!   CREAKING_TWITCH `makeSound` 1.0/(0.8,1.2) OPEN — `Creaking.java:334-338`)
//!   + `setTearingDown` (index 18 = true) + `setHealth(0)` → `tickDeath`
//!   (`Creaking.java:290-301`): bound + tearing → deathTime++ → `> 45` →
//!   `tearDown`: BLOCK_CRUMBLE particles (pale oak wood ×100 + heart AWAKE
//!   ×10 — `:316-332`) + CREAKING_DEATH (`makeSound` 1.0/(0.8,1.2)) +
//!   remove(DISCARDED). `preRemoveSideEffects` (`:357-360` — called from
//!   `LevelChunk.java:327-336` on BE-losing block changes, e.g. `/setblock
//!   air destroy`) → removeProtector(null) → immediate path.
//! - Activation/freeze: `checkCanMove` (`Creaking.java:472-510`):
//!   NEAREST_PLAYERS (PlayerSensor range = follow_distance = 32 —
//!   `PlayerSensor.java:28-31`) empty → deactivate + canMove; per player:
//!   `canAttack && !isAlliedTo` → potential target; `(!active ||
//!   PLAYER_NOT_WEARING_DISGUISE_ITEM) && isLookingAtMe(player, 0.5, false,
//!   true, [eyeY, y+0.5·scale, (eyeY+y)/2])` (`LivingEntity.java:1867-1886`
//!   — cone dot > 1 − 0.5 = 0.5, VISUAL LOS) → active: FREEZE (return
//!   false); inactive + `player.distanceToSqr < 144.0` → `activate`
//!   (`:512-517`: ATTACK_TARGET + ENTITY_ACTION + CREAKING_ACTIVATE +
//!   IS_ACTIVE=true) + return false. `aiStep` (`:221-249`): canMove
//!   transition → ENTITY_ACTION + CREAKING_FREEZE (+stopInPlace) /
//!   CREAKING_UNFREEZE (`makeSound` → 1.0/(0.8,1.2) OPEN each).
//!   `isLookingAtMe` gaze heights for a creaking at y=64 (eye height 2.3 —
//!   `EntityTypes.java:198`): [66.3, 64.5, 65.15].
//! - Attack: FIGHT activity `MeleeAttack.create(Creaking::canMove, 40)`
//!   (`CreakingAi.java:51` — the canMove predicate is the freeze gate;
//!   cooldown 40 = ATTACK_INTERVAL; `MeleeAttack.java:22-42`: requires
//!   ATTACK_TARGET + !ATTACK_COOLING_DOWN + NEAREST_VISIBLE_LIVING_ENTITIES
//!   contains target + within melee reach → swing + `doHurtTarget` +
//!   ATTACK_COOLING_DOWN = 40); `Creaking.doHurtTarget` (`:139-148`):
//!   LivingEntity only → attackAnimation 15 + EntityEvent **4** +
//!   `playAttackSound` → CREAKING_ATTACK (`:436-438` makeSound 1.0/(0.8,1.2)).
//!   Damage: `Mob.doHurtTarget` 3.0 `mob_attack` (attr_base CITED).
//! - Stuck gate: `playerIsStuckInYou` (`Creaking.java:369-393`): a player
//!   whose EYE POSITION is inside the creaking's bounding box increments
//!   `playerStuckCounter` per CALL (the BE ticker calls it every 22-26
//!   ticks); `> 4` → remove. The counter resets when no player's eye is
//!   inside. A frozen (looked-at) creaking is `isPushable() == false`
//!   (`:194-197` — `super.isPushable() && canMove()`) → the player is NOT
//!   ejected → the gate accumulates.
//! - Heart analog output (comparator): `computeAnalogOutputSignal`
//!   (`CreakingHeartBlockEntity.java:391-400`): `15 − floor(clamp(d, 0, 32)/
//!   32 · 15)` — RECORDED, not asserted (comparator fixture out of slice
//!   budget; the formula is source-pinned here for a future redstone slice).
//! - Resin: `creakingHurt` (`:250-277`): emitter 100 (`:272`) → serverTick
//!   (`:84-104`): while emitter > 0, every 10th tick a CREAKING_HEART_HURT
//!   at the heart with volume `emitter/2/100 + 0.5` ∈ (0.5, 1.0] (1.0
//!   EXACT at emitter=100); when AWAKE, `spreadResin` places **2-3**
//!   (`nextIntBetweenInclusive(2, 3)` `:262`) RESIN_CLUMP blocks on air/
//!   source-water neighbours of PALE_OAK_LOGS within BFS depth 2 / 64
//!   candidates (`:279-328`) + RESIN_PLACE `level.playSound(..., 1.0F, 1.0F)`
//!   EXACT + BLOCK_PLACE game event (`:266-267`).
//!
//! # SmolMC surface (the mask class — evidence-based, per the slice brief;
//! # WARDEN leg UNMASKED by wave U9, re-verified 2026-12-20 at HEAD ecbdab1)
//!
//! - `MobKind` = 39 kinds (`crates/sessions/src/replication/mobs.rs:44-172`
//!   enum; `from_name` :175, arms :178-216). WARDEN IS ROSTERED: variant
//!   :114-118, `from_name` "warden" :201, `is_hostile` :462, `fire_immune`
//!   :483; MAX_HEALTH 500 :361, ATTACK_DAMAGE 30 :555, size (0.9, 2.9) :416.
//!   CREAKING IS ABSENT (no `Creaking` variant, no `"creaking"` arm — grep
//!   rc=1). `/summon` dispatch (`commands/handlers.rs`): mob-roster miss →
//!   `CommandError::new("commands.summon.failed")` :1505-1507; peaceful +
//!   hostile → `commands.summon.failed.peaceful` :1509-1511 (harness
//!   difficulty = EASY id 1, `gamerules.rs:185` — NOT peaceful, so the
//!   warden summon is ALLOWED). The non-mob special roster `summoned()` is
//!   :1284-1365 (tnt/lightning/snowball/egg/pearl/arrow/small_fireball/
//!   wither_skull/evoker_fangs/fireball/dragon_fireball/wind_charge/
//!   breeze_wind_charge/llama_spit/shulker_bullet/displays/interaction/
//!   end_crystal); `tnt` fuse NBT supported (:1288-1300).
//! - UNMASK U9 (warden): the warden `/summon` legs are NO LONGER a setup
//!   mask — `/summon minecraft:warden` SUCCEEDS at the 39-kind roster, so the
//!   EMERGENT `ok()` precondition (`edge_spawn_support.rs:353-362`) lifts with
//!   ZERO test-body change (U1 precedent). The six
//!   `edge_tax_monsters_melee_warden` rows now execute their real assertions
//!   and land as DEFECT REDS: the warden mechanics they test (vibration
//!   system, anger ladder / CLIENT_ANGER_LEVEL index-16 sync, darkness aura,
//!   FIGHT/melee AI, dig/emerge poses, sculk-shrieker BE + triggered spawn)
//!   are ABSENT from production — classified MISSING per row (the stock
//!   witnesses carry the contract). The ONLY warden behaviour present is the
//!   combat-lane sonic boom on a DIRECT hurt (`replication/combat.rs:1641`
//!   sets anger_target + sonic_boom_at 234t; `replication/mobs.rs:2303-2329`
//!   fires `sonic_boom` 10.0) — deduped by `combat/edge_residual_mobs.rs::
//!   sonic_boom`, not asserted by these rows.
//! - No creaking/sculk-shrieker/heart BE/vibration/anger/darkness-aura
//!   mechanic exists in SmolMC production code (re-verified 2026-12-20:
//!   `damage_catalog.rs:114` carries the sonic_boom damage-type DATA row;
//!   `effects.rs:150` the darkness EFFECT registry row; `gamerules.rs:125`
//!   the spawn_wardens rule; `commands/block_tags.rs` + `commands/registries.rs`
//!   + `commands/data.rs` block/tag/entity NAME catalogs only;
//!   `world/src/block_catalog.rs` data rows for sculk_shrieker/creaking_heart
//!   with their property tables — NO behaviour anywhere: zero shriek/heart/
//!   vibration/anger logic outside `vanilla_likeness/`). The creaking rows
//!   need NO summon (natural heart-spawn) → their SmolMC mask point is the
//!   first missing mechanic observation (state transition / AddEntity),
//!   classified MISSING per row. Creaking STAYS masked (absent from roster).
//! - Classification (U9): warden rows = MISSING defect reds (summon SUCCEEDS;
//!   mechanic absent in-assertion — NOT setup-blocked, U2 ruling); creaking
//!   rows = MISSING (mechanic absent; blocks may place but never
//!   transition/spawn). The stock witnesses carry the contract.
//! - `tnt` IS in the SmolMC special-summon roster (fuse NBT supported —
//!   `commands/handlers.rs:1288-1300`) → the C-4 TNT leg's summon step is NOT
//!   the mask point there (the mask lands on the heart-state/spawn
//!   observations before it).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event};

pub(super) use super::edge_tax_equine_support::*;

// ---------------------------------------------------------------------------
// Wire indices (the inventory above — one constant per accessed index)
// ---------------------------------------------------------------------------

/// `Entity.DATA_POSE` (Entity.java:270) — varint Pose ordinal.
pub(super) const IDX_POSE: u8 = 6;
/// `LivingEntity.DATA_HEALTH_ID` (LivingEntity.java:185).
pub(super) const IDX_HEALTH: u8 = 9;
/// `Warden.CLIENT_ANGER_LEVEL` (Warden.java:88 — the only Warden define).
pub(super) const IDX_WARDEN_CLIENT_ANGER: u8 = 16;
/// `Creaking.CAN_MOVE` (Creaking.java:61 — first of four defines).
pub(super) const IDX_CREAKING_CAN_MOVE: u8 = 16;
/// `Creaking.IS_ACTIVE` (Creaking.java:62).
pub(super) const IDX_CREAKING_IS_ACTIVE: u8 = 17;
/// `Creaking.IS_TEARING_DOWN` (Creaking.java:63).
pub(super) const IDX_CREAKING_IS_TEARING_DOWN: u8 = 18;
/// `Creaking.HOME_POS` (Creaking.java:64 — OPTIONAL_BLOCK_POS).
pub(super) const IDX_CREAKING_HOME_POS: u8 = 19;

// Pose ordinals (Pose.java:13).
pub(super) const POSE_STANDING: i32 = 0;
pub(super) const POSE_ROARING: i32 = 11;
pub(super) const POSE_SNIFFING: i32 = 12;
pub(super) const POSE_EMERGING: i32 = 13;
pub(super) const POSE_DIGGING: i32 = 14;

// Anger constants (Warden.java:80-102, AngerLevel.java:10,
// AngerManagement.java:33-36).
/// `AngerLevel.ANGRY` minimum (AngerLevel.java:10).
pub(super) const ANGRY_MIN: i32 = 80;
/// `AngerLevel.AGITATED` minimum (AngerLevel.java:10).
pub(super) const AGITATED_MIN: i32 = 40;
/// `AngerManagement.MAX_ANGER` cap (AngerManagement.java:35,154).
pub(super) const MAX_ANGER: i32 = 150;
/// Default vibration/touch increment (Warden.java:94,451-453).
pub(super) const DEFAULT_ANGER: i32 = 35;
/// First-projectile-LANDING increment (Warden.java:95,656-659 — r3: keyed on
/// the LAND vibration's projectileOwner, NOT on a shoot event).
pub(super) const PROJECTILE_ANGER: i32 = 10;
/// Vibration cooldown gate (Warden.java:80,644).
pub(super) const VIBRATION_COOLDOWN: u64 = 40;
/// RECENT_PROJECTILE memory window (Warden.java:97,662) — set by a
/// projectile-OWNER landing (PROJECTILE_LAND source; r3: a shoot vibration
/// never carries a projectileOwner — Projectile.java:137-138).
pub(super) const RECENT_PROJECTILE: u64 = 100;
/// Anger-management/sync cadence (Warden.java:93,288-291).
pub(super) const ANGER_TICK_DELAY: u64 = 20;
/// Darkness instance duration/amplifier-free flags (Warden.java:90,410).
pub(super) const DARKNESS_DURATION: i32 = 260;
/// Darkness aura interval (Warden.java:92,284-286).
pub(super) const DARKNESS_INTERVAL: u64 = 120;

// Creaking constants (Creaking.java:66-78).
/// ACTIVATION_RANGE_SQ (Creaking.java:70,496).
pub(super) const ACTIVATION_RANGE_SQ: f64 = 144.0;
/// TWITCH_DEATH_DURATION (Creaking.java:77,294 — strict `> 45`).
pub(super) const TWITCH_DEATH_DURATION: u64 = 45;
/// MAX_PLAYER_STUCK_COUNTER (Creaking.java:78,391 — strict `> 4`).
pub(super) const MAX_PLAYER_STUCK_COUNTER: i32 = 4;
/// Heart BE despawn distance (CreakingHeartBlockEntity.java:49 — strict `>`).
pub(super) const DISTANCE_CREAKING_TOO_FAR: f64 = 34.0;

/// The wild-tick settle after a summon (the equine/tame2/small_animals pattern).
pub(super) const SETTLE: u64 = 2;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// One player step: move packet to `pos` (with rotation) + client tick end.
/// COPIED VERBATIM from `blocks/hoppers_dispensers.rs::send_step` (the
/// pressure-plate rows prove the movement path drives `stepOn` and, through
/// `Entity.vibrationAndSoundEffectsFromBlock` (Entity.java:1072-1090), the
/// `GameEvent.STEP` vibration).
pub(super) fn send_step(a: &Client, pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) {
    {
        a.st().position = Some(pos);
    }
    a.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, on_ground),
        out::client_tick_end(),
    ]);
}

/// Every (tick, state) change for `pos` carried by BlockUpdate or
/// SectionBlocks packets in `ev`, in arrival order.
/// COPIED VERBATIM from `blocks/util.rs::state_ticks`.
pub(super) fn state_ticks(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, i32)> {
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

/// Block state the client currently models at `pos` (panics if unloaded).
/// COPIED VERBATIM from `blocks/util.rs::block_at`.
pub(super) fn block_at(a: &Client, pos: [i32; 3]) -> i32 {
    a.st()
        .block(pos)
        .unwrap_or_else(|| panic!("chunk for {pos:?} not loaded on client"))
}

/// All `UpdateMobEffect` rows for one effect on one entity: (tick,
/// amplifier, duration, flags). Same reader shape as the small_animals
/// `effect_rows` (the darkness aura rows ride `Cb::UpdateMobEffect`).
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

/// All `SetEntityData` rows of ONE index for one entity, in arrival order:
/// (tick, value). Delegates to the equine `meta_reports` reader.
pub(super) fn meta_rows(ev: &[Event], id: i32, index: u8) -> Vec<(u64, MetaValue)> {
    meta_reports(ev, id, index)
}

/// The `minecraft:vibration` particle rows of `ev`: (tick, destination,
/// arrival_ticks). Harness decoder: `packets.rs` `Particle::vibration()`
/// (`VibrationParticleOption.STREAM_CODEC` — PositionSource registry id +
/// arrival varint).
pub(super) fn vibration_particles(
    ev: &[Event],
) -> Vec<(
    u64,
    crate::vanilla_likeness::harness::packets::PositionSource,
    i32,
)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Particles { particle, .. } => particle
                .vibration()
                .map(|v| (e.tick, v.destination, v.arrival_ticks)),
            _ => None,
        })
        .collect()
}

/// The tick of the FIRST `Cb::EntityEvent { id, event: code }` row in `ev`.
/// Panics when absent (call after an await/count gate that proves it).
pub(super) fn event_codes_tick(ev: &[Event], id: i32, code: i8) -> u64 {
    ev.iter()
        .find(|e| matches!(&e.pkt, Cb::EntityEvent { id: i, event } if *i == id && *event == code))
        .map(|e| e.tick)
        .unwrap_or_else(|| panic!("no EntityEvent {code} for entity {id} in the window"))
}

/// The entity ids present in `ev`'s `RemoveEntities` packets (deduped, in
/// first-seen order).
pub(super) fn removed_ids(ev: &[Event]) -> Vec<i32> {
    let mut seen: Vec<i32> = Vec::new();
    for e in ev {
        if let Cb::RemoveEntities { ids } = &e.pkt {
            for id in ids {
                if !seen.contains(id) {
                    seen.push(*id);
                }
            }
        }
    }
    seen
}

/// Position-affecting movement rows for one entity id in `ev`:
/// (tick, delta, rot) of every `Cb::MoveEntity`. A frozen creaking must
/// produce NONE of these with a delta (churn-resistant position-invariance
/// per the equine H3/H4 lesson: compare the ROW SET, not float positions).
pub(super) fn move_rows(ev: &[Event], id: i32) -> Vec<(u64, Option<[i16; 3]>, Option<(i8, i8)>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::MoveEntity {
                id: i, delta, rot, ..
            } if *i == id => Some((e.tick, *delta, *rot)),
            _ => None,
        })
        .collect()
}

/// Fills the box `a..=b` with `block` (stock `/fill`; SmolMC block fixture
/// per cell). A precondition only. COPIED VERBATIM from
/// `combat/edge_residual_support.rs::fill`, PLUS the r5 chat-drain fix.
pub(super) async fn fill(b: &Backend, a: [i32; 3], z: [i32; 3], block: &str) {
    match b {
        Backend::Stock(s) => {
            s.fill(a, z, &format!("minecraft:{block}")).await;
            // r5 FIX (the stock round-3 refutation): the console fill's
            // player-facing success chat — admin form
            // `chat.type.admin[Server,commands.fill.success[N]]` — is
            // delivered to the observer ASYNCHRONOUSLY of the console line
            // `s.fill` waits for; the leaked CELL_AIR fill chat landed in
            // the NEXT command's reply window (the W-3 summon saw it as the
            // first reply instead of `commands.summon.success`). Drain the
            // observer traffic before returning so the next command's window
            // starts clean.
            s.quiet().await;
        }
        Backend::SmolMc(_) => {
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

/// The client's CURRENT health (guard-safe local read — never hold `st()`
/// across a helper). Copied from the small_animals support (same shape).
pub(super) fn health_now(c: &Client) -> Option<f32> {
    let st = c.st();
    st.health.map(|h| h.0)
}

/// DamageEvents for `victim` as (damage type name, cause id, direct id) in
/// arrival order; names from the observer's synced `minecraft:damage_type`
/// registry, ids as decoded (`-1` = none; the packet carries id + 1).
/// Copied VERBATIM (renamed) from `combat/edge_residual_support.rs::typed`.
pub(super) fn damage_hits(ev: &[Event], observer: &Client, victim: i32) -> Vec<(String, i32, i32)> {
    let table = observer
        .st()
        .registries
        .get("minecraft:damage_type")
        .cloned()
        .unwrap_or_default();
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if id == victim => Some((
                table
                    .get(source_type as usize)
                    .cloned()
                    .unwrap_or_else(|| format!("<unknown {source_type}>")),
                cause,
                direct,
            )),
            _ => None,
        })
        .collect()
}

/// EXPECT: 39/40 and 79/80 cross the thresholds, with saturation at 150.
/// DETECTS: accidental changes to the Warden fixture constants.
/// VANILLA: self-check for the anger-level mapping used by the W-1 rows:
/// the listening-sound identity at 35 (CALM) vs 68 (AGITATED) vs 100
/// (ANGRY) — `AngerLevel.byAnger` (AngerLevel.java:39-52) scans DESCENDING
/// minimums (ANGRY 80, AGITATED 40, CALM 0 — SORTED_LEVELS `:12-16`).
#[test]
fn edge_tax_monsters_melee_anger_level_mapping() {
    // byAnger(35): 35 >= 80? no; >= 40? no; >= 0? yes → CALM.
    // byAnger(68): >= 80? no; >= 40? yes → AGITATED.
    // byAnger(100): >= 80? yes → ANGRY.
    // The boundary itself: 40 → AGITATED (>= 40), 39 → CALM, 80 → ANGRY,
    // 79 → AGITATED.
    let lvl = |anger: i32| -> i32 {
        if anger >= ANGRY_MIN {
            2
        } else if anger >= AGITATED_MIN {
            1
        } else {
            0
        }
    };
    assert_eq!(lvl(0), 0);
    assert_eq!(lvl(39), 0);
    assert_eq!(lvl(40), 1);
    assert_eq!(lvl(68), 1);
    assert_eq!(lvl(79), 1);
    assert_eq!(lvl(80), 2);
    assert_eq!(lvl(100), 2);
    assert_eq!(lvl(MAX_ANGER), 2);
    // The cap arithmetic of increaseAnger (AngerManagement.java:151-155):
    // min(150, current + increment) — two 100 increments from 0 cap at 150,
    // and a 35 ladder from 0: 35, 70, 105, 140, 175 → capped 150.
    let cap = |cur: i32, inc: i32| i32::min(MAX_ANGER, cur + inc);
    let mut ladder = 0;
    for _ in 0..4 {
        ladder = cap(ladder, DEFAULT_ANGER);
    }
    assert_eq!(ladder, 140);
    assert_eq!(cap(ladder, DEFAULT_ANGER), MAX_ANGER);
    assert_eq!(cap(100, 100), MAX_ANGER);
    // AngerManagement.java:91-92,106 removes entries at one instead of
    // retaining a zero value. Check the transition on both sides.
    let decay = |v: i32| (v > 1).then_some(v - 1);
    assert_eq!(decay(2), Some(1));
    assert_eq!(decay(1), None);
}

/// EXPECT: unbound hearts with missing logs become uprooted.
/// DETECTS: wrong truth table or timeline boundary in the test model.
/// VANILLA: self-check for the heart-state transition table used by the C-1
/// rows: `CreakingHeartBlock.updateState` (`:86-91`) +
/// `CreakingHeartBlockEntity.updateCreakingState` (`:150-158`).
#[test]
fn edge_tax_monsters_melee_heart_state_table() {
    // updateState (block-tick path): UPROOTED + logs → (CREAKING_ACTIVE ?
    // AWAKE : DORMANT); UPROOTED without logs → unchanged (UPROOTED);
    // DORMANT/AWAKE → unchanged on this path (only the BE path re-evaluates).
    let uprooted_to = |has_logs: bool, active: bool| -> Option<&'static str> {
        if has_logs {
            Some(if active { "awake" } else { "dormant" })
        } else {
            None
        }
    };
    assert_eq!(uprooted_to(true, false), Some("dormant"));
    assert_eq!(uprooted_to(true, true), Some("awake"));
    assert_eq!(uprooted_to(false, true), None);
    // updateCreakingState (BE path, STATE != UPROOTED): no logs + no
    // creaking → UPROOTED; else AWAKE/DORMANT by CREAKING_ACTIVE.
    let be_state = |has_logs: bool, has_creaking: bool, active: bool| -> &'static str {
        if !has_logs && !has_creaking {
            "uprooted"
        } else if active {
            "awake"
        } else {
            "dormant"
        }
    };
    assert_eq!(be_state(false, false, false), "uprooted");
    assert_eq!(be_state(false, true, false), "dormant"); // creaking keeps logs-off heart DORMANT (not uprooted)
    assert_eq!(be_state(true, false, true), "awake");
    assert_eq!(be_state(true, false, false), "dormant");
    // The timeline window (day.json creaking_active keyframes 12600/23401,
    // modifier OR over period 24000): active iff 12600 <= t < 23401.
    let active = |t: u64| (12600..23401).contains(&t);
    assert!(!active(0));
    assert!(!active(1000));
    assert!(!active(12599));
    assert!(active(12600));
    assert!(active(13000));
    assert!(active(23400));
    assert!(!active(23401));
}
