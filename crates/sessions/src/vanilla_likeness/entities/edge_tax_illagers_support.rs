//! `edge_tax_illagers_support` — ILLAGER FAMILY WAVE 1 (spellcasters cluster:
//! EVOKER / ILLUSIONER / VEX / EVOKER_FANGS; `entities::edge_tax_monsters_*`).
//!
//! # Status
//!
//! AWAITING VALIDATION (every case). U2 STATUS (2026-12-20): the CURRENT
//! `MobKind` roster is 39 kinds (`replication/mobs.rs` enum :44-172,
//! `from_name` :175-219) and it INCLUDES Evoker (:75-76/:188);
//! `evoker_fangs` is a summonable surface with full simulation
//! (`commands/handlers.rs:1306-1321`; `replication/entities.rs:414/:735/
//! :3117`, `combat.rs:2345`, `ui.rs:391/467`); NBT parsing is broad
//! (`handlers.rs` summon() :1488-1508). ILLUSIONER and VEX remain ABSENT
//! from the roster — [`require_illager_surface`] (ENT-edge_illager-01) now
//! masks ONLY the still-absent kinds (illusioner/vex/ravager/pillager);
//! refusal of unknown kinds is `commands.summon.failed` at
//! `commands/handlers.rs:1496`. U2 (2026-12-20): EV2b/EV3a/EV5/EV6, R8 and
//! R9a were unmasked (the evoker/vindicator ARE rostered — their rows ran
//! real assertions and found genuine MISSING defect reds); EV1/EV2/EV4 were
//! RE-MASKED via the precise [`require_vex_surface`] (their gate-blocker
//! setup needs the ABSENT vex surface — they never execute, MASK territory);
//! every other SmolMC-side test of the family fails at
//! [`require_illager_surface`] (or, without it, at the first `/summon`
//! via `edge_spawn_support::ok` — the uniform D1 red at
//! `edge_spawn_support.rs:356`); the stock witnesses carry the contract.
//! NOTE (2026-12-19 bookkeeping): the roster citations across the WHOLE
//! entities suite were re-verified against the THEN-CURRENT sources; the
//! combat lane keeps adding MobKinds — mask-count citations are a
//! MOVING TARGET, refreshed at integration only (ledger ruling). Two
//! mask-premise follow-ups were recorded in the ledger and DISCHARGED at
//! U1 (iron_golem and armor_stand unmasked).
//!
//! All paths are relative to `unz/net/minecraft/` unless marked
//! `unz/data`. This module holds ONLY helpers, constants and the
//! wire/mask/derivation inventories; every scenario lives in
//! `edge_tax_monsters_evoker_core.rs` / `edge_tax_monsters_illusioner_core.rs`
//! with its own VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! Chains `edge_tax_monsters_witch_support::*` (the SAME chain the
//! hoglin/piglin supports use: blaze → shulker-guardian → golem → equine →
//! tame2 → breed → drops). Available: `dual!`, `op_player`, `cmd`, `steps`,
//! `await_event`, `bulk_steps`, `meta`, `meta_reports`, `has_event`,
//! `sounds_named`, `level_events`, `event_codes`, `added`, `removed_at`,
//! `track`, `view_pos`, `pos_of`, `set_creative`, `damage_type_id`,
//! `IDX_HEALTH` (9), `DATA_8`, `DELTA`, `LP`,
//! `assert_one_sound_volume_range`, `paired_meta`, `equipment`
//! (`edge_spawn_support`), `summon` (`edge_spawn_support::summon` — the
//! `{id, uuid, tick, feedback, events}` form; bare `/summon <kind> <pos>`
//! WITHOUT the NBT argument runs `finalizeSpawn` — `SummonCommand.register
//! :39-47` + `createEntity :70-75`).
//!
//! # Wire-index inventory (re-derived 2026-12-17 from the whole-file
//! `defineId` greps below)
//!
//! `ClassTreeIdRegistry.define` chain (util/ClassTreeIdRegistry.java:41-46):
//! Entity 0-7 (Entity.java:257,265-271), LivingEntity 8-14 (flags 8,
//! HEALTH **9**, EFFECT_PARTICLES 10, EFFECT_AMBIENCE 11, ARROW_COUNT 12,
//! STINGER_COUNT 13, SLEEPING_POS 14 — LivingEntity.java:184-190), Mob 15
//! (Mob.java:103). Then per class:
//!
//! - `Raider.IS_CELEBRATING` **16** (raid/Raider.java:48, defined :73-76;
//!   BOOLEAN, default false).
//! - `SpellcasterIllager.DATA_SPELL_CASTING_ID` **17**
//!   (illager/SpellcasterIllager.java:25, defined :36-39; BYTE, default 0)
//!   — the EVOKER and ILLUSIONER spell-casting byte (both extend
//!   SpellcasterIllager; AbstractIllager/Evoker/Illusioner define NOTHING —
//!   whole-file greps 2026-12-17). Their accessor space ENDS at 17.
//! - `Vex.DATA_FLAGS_ID` **16** (monster/Vex.java:53, defined :107-110;
//!   BYTE, default 0; FLAG_IS_CHARGING = 1 = bit 0 — Vex.java:54,
//!   `isCharging/setIsCharging :178-184`). Vex extends Monster (NO Raider
//!   chain) → its first accessor is 16.
//! - `Sheep.DATA_WOOL_ID` **18** (animal/sheep/Sheep.java:64; BYTE —
//!   `getColor :223-225` = `DyeColor.byId(byte & 15)`; `setColor :227-231`
//!   = `byte & 240 | color.getId() & 15`; DyeColor ids: BLUE **11**,
//!   RED **14** — DyeColor.java:33 constructor ordinals, `getId :69-71`).
//!   Sheep → Animal → AgeableMob: AgeableMob defines 2 accessors (16-17 —
//!   AgeableMob.java:30-31); Animal defines NOTHING (greps 2026-12-17) →
//!   the sheep wool accessor is 18 (re-audit R1 — the former "ENDS at 16"
//!   predated the AgeableMob-chain derivation; self-check pins 18).
//! - `EvokerFangs.defineSynchedData` is EMPTY
//!   (projectile/EvokerFangs.java:51) ⇒ a fang's AddEntity carries NO data
//!   values beyond the Entity 0-7 defaults (none non-default on a fresh
//!   fang); owner is NBT-only, never synced (:34, :53-60).
//!
//! Non-default-sync semantics (the pairing law — re-verified from
//! SynchedEntityData.java:65-75 `set` dirties only on `notEqual`;
//! `getNonDefaultValues :103-121` used by the NEW-tracker path
//! ServerEntity.java:97): a fresh evoker/illusioner syncs EXACTLY {9:
//! max-health} (24.0 Evoker.java:77 / 32.0 Illusioner.java:85 — ≠ the 1.0F
//! SYNCHED default LivingEntity.java:331); the byte-17/16-0/false defaults
//! NEVER appear at spawn. A MID-CAST AddEntity carries byte 17 = the spell
//! id (§2 of the scout map, re-derived). The UPDATE path DOES sync a dirty
//! value returning to default (byte 17 id→0 at cast end).
//!
//! # IllagerSpell ids + the casting byte timeline (SpellcasterIllager.java)
//!
//! `IllagerSpell` (:106-124): NONE **0**, SUMMON_VEX **1**, FANGS **2**,
//! WOLOLO **3**, DISAPPEAR **4**, BLINDNESS **5**.
//!
//! `SpellcasterUseSpellGoal` (:126-187): `canUse :137-141` = target alive
//! && `!isCastingSpell()` && `tickCount >= nextAttackTickCount`;
//! `canContinueToUse :144-148` = target alive && `attackWarmupDelay > 0`;
//! `start :151-162` = `attackWarmupDelay = adjustedTickDelay(getCastWarmupTime())`,
//! `spellCastingTickCount = getCastingTime()`, `nextAttackTickCount =
//! tickCount + getCastingInterval()`, prepare sound `playSound(prepare,
//! 1.0F, 1.0F)`, `setIsCastingSpell(spell)` (byte = spell.id, :62-65);
//! `tick :165-172` = `--attackWarmupDelay`, at `== 0` →
//! `performSpellCasting()` + casting sound (`getCastingSoundEvent`, 1.0/1.0).
//! Default warmup 20 (:176-178).
//!
//! `adjustedTickDelay` (Goal.java:48-54) = `reducedTickDelay` =
//! `Mth.positiveCeilDiv(ticks, 2)` (requiresUpdateEveryTick false — no
//! spell goal overrides it) ⇒ warmups: fangs/summon/mirror/blindness
//! 20→**10**, wololo 40→**20** (Evoker.java:374-376).
//!
//! Tick ordering (Mob.serverAiStep :784-826, re-read 2026-12-17):
//! sensing → targetSelector.tick() → goalSelector.tick() (cleanup stops
//! running goals failing canContinueToUse; update starts eligible goals —
//! insertion order; then `tickRunningGoals(true)` ticks goals STARTED this
//! same tick) → navigation → **customServerAiStep** (SpellcasterIllager
//! :71-78 decrements `spellCastingTickCount` ONCE per server tick —
//! INCLUDING the start tick) → move/look/jump control.
//!
//! Derived byte timeline per cast (start tick T_s, casting time CT):
//! - byte = spell id AT T_s (start :161);
//! - cast fires at T_s + 2·(w_adj−1) (parity-gated law, LOCKED
//!   round-6/7): w_adj = ceil(w/2) → fangs/summon/mirror/blindness
//!   (w=20→10) land at +18 (CAST_WARMUP10); wololo (w=40→20) at +38
//!   (CAST_WARMUP20). Goal ticks on even (tickCount+id) parity INCLUDING
//!   the start tick (Mob.java:792-813; customServerAiStep decrements
//!   EVERY tick — SpellcasterIllager.java:72-78);
//! - byte → 0 at T_s + CT EXACTLY: ticks after the start-tick decrement
//!   are CT−j at T_s+j; the CastingSpellGoal cleanup (goalSelector phase,
//!   BEFORE customServerAiStep) stops it when ticks == 0 at T_s+CT →
//!   `setIsCastingSpell(NONE)` (:209-212). (NOT CT+1 — the start tick's
//!   own decrement is already counted.)
//! - next cast of the SAME goal gated to `tickCount >= T_s + interval`
//!   (fangs 100 Evoker.java:235-237, summon 340 :181-183, wololo 140
//!   :384-386, mirror 340 Illusioner.java:220-222, blindness 180
//!   :271-273).
//!
//! # Evoker spell geometry (Evoker.java, re-read fully 2026-12-17)
//!
//! - FANGS (:222-312): CT 40, interval 100. `performSpellCasting :240-268`:
//!   `distanceToSqr(target) < 9.0` → CLOSE pattern: 5 fangs r=1.5, angles
//!   `θ0 + i·π·0.4` (i 0..4), delay 0 (:250-253) PLUS 8 fangs r=2.5,
//!   angles `θ0 + i·2π/8 + 1.2566371`, delay 3 (:255-258) — **13 total**;
//!   else (≥ 3 blocks) LINE pattern: 16 fangs along the target bearing,
//!   reach `1.25·(i+1)`, delay `1·i` (i 0..15) (:260-265).
//!   `createSpellEntity :270-301` scans DOWN from `maxY = max(target.y,
//!   evoker.y)+1` until `below.isFaceSturdy(UP)` or `pos.y < floor(minY)-1`;
//!   spawns `new EvokerFangs(level, x, pos.y+topOffset, z, angle, delay,
//!   evoker)` + `gameEvent(ENTITY_PLACE)` (:296-299). Prepare sound
//!   EVOKER_PREPARE_ATTACK (:304-306).
//! - SUMMON_VEX (:154-220): CT 100, interval 340. `canUse :165-173` =
//!   super.canUse && `random.nextInt(8) + 1 > nearbyVexCount` where the
//!   count = Vex within `getBoundingBox().inflate(16.0)` under
//!   `forNonCombat().range(16).ignoreLineOfSight().ignoreInvisibilityTesting()`
//!   (:161, :169). **Invariant: with ≥ 8 vexes in range the gate is
//!   `nextInt(8)+1 ∈ [1,8] > 8` = FALSE for EVERY seed → never fires.**
//!   `performSpellCasting :186-209`: 3 VEX at `blockPosition().offset(-2 +
//!   rand(5), 1, -2 + rand(5))`; `finalizeSpawn(MOB_SUMMONED)` (:196 —
//!   IRON_SWORD mainhand with `setDropChance(MAINHAND, 0.0F)` —
//!   Vex.java:225-228, so the sword NEVER drops); `setOwner(evoker)`,
//!   `setBoundOrigin(pos)`, `setLimitedLife(20·(30 + rand(90)))` →
//!   **600..2380 ticks** (:199); team copied if the evoker has one
//!   (:200-202). Prepare sound EVOKER_PREPARE_SUMMON (:212-214).
//! - WOLOLO (:314-397): CT 60, interval 140, warmup 40→20. `canUse
//!   :327-350` = NO target (:328-330) && !isCastingSpell && tickCount ≥
//!   nextAttackTickCount && gamerule `MOB_GRIEFING` (:337-339 —
//!   GameRules.java:56 `mob_griefing`, default TRUE) && a **BLUE** sheep
//!   within `bbox.inflate(16, 4, 16)` under `forNonCombat().range(16)` +
//!   selector `getColor() == DyeColor.BLUE` (:321-323, :340); picks a
//!   random sheep (:345). `performSpellCasting :364-371` =
//!   `wololoTarget.setColor(DyeColor.RED)` → sheep wool WIRE IDX 18
//!   (round-14 F3: the header said "byte 16" — stale; Sheep.DATA_WOOL_ID
//!   = 18 per the probe-proven inventory below): 11 → 14.
//!   `canContinueToUse :353-355` = wololoTarget != null && warmup > 0;
//!   `stop :358-361` clears the target. Prepare EVOKER_PREPARE_WOLOLO
//!   (:389-391).
//!
//! SUPERSEDED (round-14 F3 — the old "co-firing quirk" model was WRONG
//! and is kept only as a tombstone): the three USE goals (summon prio 4,
//! fangs prio 5, wololo prio 6 — Evoker.java:64-66) share ONE spell slot
//! — `SpellcasterUseSpellGoal.canUse` requires `!isCastingSpell`
//! (SpellcasterIllager.java:137-141) → casts SERIALIZE, they never
//! co-fire. EV2b PROVES the law: 0 vexes → byte 1 (summon) @T_s with
//! the vexes + fangs at T_s+100/T_s+118 (the second cast only, the
//! summon's interval 340 outlasting the window). Scenes must therefore
//! control the vex count (≥ 8 NoAI vexes = deterministic summon block)
//! and design so exactly the intended spell family can fire — see
//! evoker_summon_serializes_ahead_of_fangs_at_zero_vexes (EV2b).
//!
//! # EvokerFangs lifecycle (projectile/EvokerFangs.java, re-read fully)
//!
//! ctor: `lifeTicks = 22` (:39); param ctor sets warmupDelayTicks/owner/
//! yRot/pos (:42-48). Server tick (:75-115): gated by `--warmupDelayTicks
//! < 0`; inside: damage when `warmupDelayTicks == -8` (:94-103,
//! `dealDamageTo :117-141` — owner-allied skip :124-126, else
//! `indirectMagic(fangs, owner)` 6.0 via `hurtServer` +
//! doPostAttackEffects); **EntityEvent 4 once on the FIRST inner tick**
//! (`sentSpikeEvent` :105-108, `broadcastEntityEvent`); then `--lifeTicks`,
//! `< 0` → `discard()` (:110-112). For warmup arg w, inner tick k =
//! absolute tick (fang created at cast tick T, first fang tick T+1):
//! - Event 4 at T + w + 1 (k = w+1, the first inner tick);
//! - damage at T + w + 8 (warmupDelayTicks == −8) — the damage NUMBERS and
//!   the 7-tick event-4→damage gap are DEDUPED
//!   (combat/edge_mobcfg_hostiles.rs:330-400 + rows :923-932); this wave
//!   asserts LIFECYCLE only (AddEntity/no-data/Event-4/discard/
//!   invulnerability);
//! - discard at T + w + 23 (lifeTicks 22 → −1 after 23 inner ticks).
//!   **NOTE: the scout map's w+31 discard is a derivation error —
//!   lifeTicks decrements only on INNER ticks (k = 1..23), so discard is
//!   at w+23. Re-derived from :39/:110-112 directly.**
//! `hurtServer` returns false ALWAYS (:166-168) ⇒ fangs are
//! invulnerable (no DamageEvent from any source). Registration
//! EntityTypes.java:219: MISC, noLootTable, 0.5×0.8, tracking 6,
//! updateInterval(2), dontTrackDeltas (metadata DEDUPED —
//! edge_sync2_rows.rs:615).
//!
//! # Vex contract (monster/Vex.java, re-read fully)
//!
//! - Limited life (`tick :77-87`): `setNoGravity(true)`; `hasLimitedLife
//!   && --limitedLifeTicks <= 0` → reset to 20 + `hurt(starve, 1.0F)`.
//!   Starve is difficulty-independent 1.0; MAX_HEALTH 14.0 (:103) → after
//!   expiry the vex dies **exactly 280 ticks** later (14 hits × 20-tick
//!   cadence; the first hit is the expiry tick itself, the 14th at
//!   expiry+260 → health 0 → death). Evoker-summoned life = 600..2380
//!   (Evoker.java:199) → death within [T+610, T+2670] of the cast tick T
//!   (first vex tick T+1).
//! - Sword: `populateDefaultEquipmentSlots :225-228` IRON_SWORD +
//!   `setDropChance(MAINHAND, 0.0F)` → NO sword ItemEntity on ANY death
//!   (the finalizeSpawn-equipment row itself is DEDUPED —
//!   edge_spawn_summon.rs:266-269; this wave asserts the never-drop
//!   contract for EVOKER-SUMMONED vexes).
//! - Copy-owner target (`VexCopyOwnerTargetGoal :373-414`): copies the
//!   owner's target while `canAttack` (forNonCombat, ignore-LOS/
//!   invisibility).
//! - Charge (`VexChargeAttackGoal :266-330`): canUse = target alive &&
//!   `!moveControl.hasWanted` && `random.nextInt(reducedTickDelay(7) = 4)
//!   == 0` && `distSqr > 4` (:275-279); start → wanted = target eye,
//!   `setIsCharging(true)` (byte 16 bit 0 → wire value 1) + VEX_CHARGE
//!   sound (:287-298); tick: bbox intersects → `doHurtTarget` +
//!   setIsCharging(false); else distSqr < 9 → re-aim (:311-329).
//! - Registration EntityTypes.java:337: MONSTER, fireImmune, 0.4×0.8,
//!   tracking 8, notInPeaceful (metadata DEDUPED edge_sync2_rows.rs:1767).
//!
//! # Illusioner spells (illager/Illusioner.java, re-read fully)
//!
//! - MIRROR/DISAPPEAR (:202-238): canUse = super.canUse &&
//!   `!hasEffect(INVISIBILITY)` (:210-212) — NO difficulty gate; CT 20,
//!   interval 340; effect `addEffect(new MobEffectInstance(INVISIBILITY,
//!   1200))` on SELF (:226); prepare ILLUSIONER_PREPARE_MIRROR (:231).
//!   Observability: `LivingEntity.onEffectAdded :1120-1127` (server) sends
//!   UpdateMobEffect ONLY to player PASSENGERS → a passenger-less
//!   illusioner's SELF effect has NO effect packet (the wave-1 oracle gap,
//!   re-verified 2026-12-17). The wire-visible consequence:
//!   `effectsDirty` → `updateDataBeforeSync` (LivingEntity.java:863-866 —
//!   called by ServerEntity.sendChanges :101/:332 BEFORE the data sync of
//!   the SAME tick) → `updateInvisibilityStatus :925-933` →
//!   `setInvisible(hasEffect(INVISIBILITY))` → `Entity.setInvisible
//!   :3059-3061` = **shared flag bit 5 of wire idx 0** (DATA_SHARED_FLAGS_ID,
//!   Entity.java:257; flag 5 = 0x20). So R11 asserts the idx-0 bit 5
//!   0→1 flip at the cast tick (and 1→0 at expiry — expiry: the effect
//!   ticks down in `tickEffects`; the 1200-tick duration makes the expiry
//!   row out of budget → LIMITS).
//! - BLINDNESS (:240-289): canUse = super.canUse && target != null &&
//!   `target.getId() != lastTargetId` &&
//!   `getCurrentDifficultyAt(pos).isHarderThan(Difficulty.NORMAL.ordinal())`
//!   ⇒ **HARD only** (:249-252); start records `lastTargetId` (:254-263);
//!   CT 20, interval 180; effect = target `addEffect(new
//!   MobEffectInstance(BLINDNESS, 400), illusioner)` (:277); prepare
//!   ILLUSIONER_PREPARE_BLINDNESS (:282). Observability: the target is
//!   the PLAYER op → `ServerPlayer.onEffectAdded :1851-1860` sends
//!   `ClientboundUpdateMobEffectPacket(playerId, effect, true)` to the
//!   player ITSELF (harness `Cb::UpdateMobEffect { id, effect, amplifier,
//!   duration, flags }` — packets.rs:1401-1407, :1979-1985) → assert
//!   effect = `vanilla::mob_effect("blindness")`, duration 400.
//! - Bow (:74, :180-195): `RangedBowAttackGoal(this, 0.5, 20, 15.0F)`;
//!   `finalizeSpawn` MAINHAND BOW (:89-92); shot =
//!   `ProjectileUtil.getMobArrow` + `spawnProjectileUsingShoot(..., 1.6F,
//!   uncertainty)` + SKELETON_SHOOT sound pitch `1/(rand·0.4+0.8)` ∈
//!   (1/1.2, 1/0.8] = (0.8333…, 1.25] (:194). `Monster.getProjectile
//!   :135-144` supplies an ARROW when nothing is held. Minimal row:
//!   bow-holding precondition + first arrow AddEntity + sound band.
//!
//! # Target acquisition + avoidance (geometry design)
//!
//! - `NearestAttackableTargetGoal(mob, Player, mustSee=true)`
//!   (Evoker.java:71 / Illusioner.java:79) → `randomInterval =
//!   reducedTickDelay(10) = 5` (NearestAttackableTargetGoal.java:35-38) →
//!   re-scan at `nextInt(5) == 0` = **20%/tick** (expected ~5 ticks;
//!   P(no acquisition in n) = 0.8^n); scan range = FOLLOW_RANGE attribute
//!   (evoker **12.0** Evoker.java:77, illusioner **18.0**
//!   Illusioner.java:85 — `TargetGoal.getFollowDistance :78-80`); LOS
//!   required (mustSee).
//! - `AvoidEntityGoal(Player, 8.0, 0.6, 1.0)` (Evoker.java:62): flees
//!   while the player is within 8 — BUT `SpellcasterCastingSpellGoal`
//!   (prio 1) locks MOVE+LOOK from T_s+1 and its `start` calls
//!   `navigation.stop()` (SpellcasterIllager.java:203-206) → the evoker
//!   moves ≤ ~1 tick-worth (~0.3 blocks) before freezing. Close-pattern
//!   scenes therefore place the op at ≤ 2.2 blocks (distSqr ≤ 4.84 +
//!   flee drift stays < 9) — verified by the EV1 geometry assertions.
//! - Creative ops are NEVER targeted (`Player.canBeSeenAsEnemy` —
//!   edge_phys_support note) → all targeting scenes use SURVIVAL ops.
//!
//! # Despawn / interference guards
//!
//! - `Mob.removeWhenFarAway` despawn (Mob.java:766-777): the far branch
//!   needs distSqr > 64² from the player — all scenes ≤ 18 blocks; the
//!   600-tick noActionTime branch resets while the player is within the
//!   128-block no-despawn distance (:773-777). No despawn inside any
//!   window.
//! - Natural spawning: the flat world starts at day (time 0); every
//!   window ≤ 400 ticks stays in daylight → no natural spawns interfere
//!   (the witch/hoglin precedent — no gamerule surgery needed).
//!
//! # Exclusions (traced, with reasons — full list in the area doc)
//!
//! - Evoker casting particles (SpellcasterIllager.java:81-98 client
//!   branch), fangs CRIT particles + EVOKER_FANGS_ATTACK local sound
//!   (EvokerFangs.java:78-92, :144-153 — `handleEntityEvent` runs
//!   client-side on the received event), illusioner illusion offsets /
//!   CLOUD particles / ILLUSIONER_MIRROR_MOVE (Illusioner.java:95-154
//!   client branch), vex flapping (Vex.java:66-69) — all client-only.
//! - Fang DAMAGE numbers / owner attribution / 7-tick gap — DEDUPED
//!   (combat/edge_mobcfg_hostiles.rs:330-400, rows :923-932).
//! - Registry metadata (category/tracking/peaceful/loot) — DEDUPED
//!   (edge_sync2_rows.rs:603/615/879/1767). Attributes — DEDUPED
//!   (attr_base_rows.rs evoker :4772-4899, illusioner :6920-7047, vex
//!   :13652-13767). Spawn-equipment contract — DEDUPED
//!   (edge_spawn_summon.rs:245-294).
//! - XP values / orb split (map R10 DEFERRED — [H2] untraced).
//! - GameEvent ENTITY_PLACE per fang / per vex (Evoker.java:205, :298):
//!   the harness decodes `Cb::GameEvent { event: u8 }` (packets.rs:1199-1202)
//!   but no generated table maps the GameEvent registry name to the wire
//!   byte → unverified encoding → NOT asserted (INVESTIGATE, recorded in
//!   the area doc).
//! - Mirror expiry (1200 ticks) and the blindness effect's own expiry
//!   (400 ticks) — out of budget for the exact-tick windows; the
//!   application rows are asserted, the expiry rows are LIMITS.
//! - Vex limited-life RNG distribution (600..2380 per vex) — bounded
//!   window rows only (never a single draw); the ≥8-vex invariant is
//!   seed-independent.

use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};

pub(super) use super::edge_tax_monsters_witch_support::*;

// ---------------------------------------------------------------------------
// Wire indices and spell constants (derivations in the module header)
// ---------------------------------------------------------------------------

/// `SpellcasterIllager.DATA_SPELL_CASTING_ID` — wire 17 (BYTE) for
/// evoker/illusioner (Raider 16 → Spellcaster 17). Values: IllagerSpell
/// ids (SpellcasterIllager.java:108).
pub(super) const IDX_SPELL_CASTING: u8 = 17;
/// `Vex.DATA_FLAGS_ID` — wire 16 (BYTE). PROBE-PROVEN (round-8b stock
/// probe): a plain vex's EntityData rows carry the flags byte at idx 16
/// (toggling 1/0 with the charge state, e.g. `[(5, Bool(true)),
/// (16, Byte(1))]` — idx 5 = Entity NO_GRAVITY) — the defineId chain count
/// (Mob 15 + Raider 16 → Vex 17) does NOT match the wire; the empirical
/// anchor wins. Vex.java:53, :166-176.
pub(super) const IDX_VEX_FLAGS: u8 = 16;
/// `FLAG_IS_CHARGING` — bit 0 of the vex flags byte (Vex.java:54).
pub(super) const FLAG_VEX_CHARGING: i8 = 1;
/// `Sheep.DATA_WOOL_ID` — wire 18 (BYTE), low nibble = DyeColor id
/// (Sheep.java:64, :223-231). Chain: Entity 0-7, LivingEntity 8-14,
/// Mob DATA_MOB_FLAGS 15, AgeableMob DATA_BABY 16 + AGE_LOCKED 17
/// (AgeableMob.java:30-31), Animal 0 defines → Sheep wool = 18.
pub(super) const IDX_SHEEP_WOOL: u8 = 18;
/// `Entity.DATA_SHARED_FLAGS_ID` — wire 0 (BYTE); invisibility = bit 5
/// (Entity.setInvisible :3059-3061 → flag 5 → 0x20).
pub(super) const IDX_SHARED_FLAGS: u8 = 0;
/// Invisibility bit of the shared flags byte.
pub(super) const FLAG_INVISIBLE: i8 = 0x20;

/// IllagerSpell ids (SpellcasterIllager.java:108).
pub(super) const SPELL_NONE: i8 = 0;
pub(super) const SPELL_SUMMON_VEX: i8 = 1;
pub(super) const SPELL_FANGS: i8 = 2;
pub(super) const SPELL_WOLOLO: i8 = 3;
pub(super) const SPELL_DISAPPEAR: i8 = 4;
pub(super) const SPELL_BLINDNESS: i8 = 5;

/// DyeColor ids (DyeColor.java:33 — constructor ordinals).
pub(super) const DYE_BLUE: i8 = 11;
pub(super) const DYE_RED: i8 = 14;

/// Warmups after halving (Goal.java:48-54 `positiveCeilDiv(·, 2)`):
/// fangs/summon/mirror/blindness 20→10; wololo 40→20 (Evoker.java:374-376).
pub(super) const WARMUP_FANGS: u64 = 10;
pub(super) const WARMUP_SUMMON: u64 = 10;
pub(super) const WARMUP_WOLOLO: u64 = 20;
pub(super) const WARMUP_MIRROR: u64 = 10;
pub(super) const WARMUP_BLINDNESS: u64 = 10;
/// The PARITY-GATED cast offset: `performSpellCasting` runs when the USE
/// goal's warmup hits 0 (`SpellcasterIllager.java:166-168`), and the USE
/// goal ticks ONLY on full-parity serverAiStep ticks (`Mob.java:792-807`:
/// odd `(tickCount+id)%2` ticks run `tickRunningGoals(false)`, which skips
/// goals without `requiresUpdateEveryTick` — `Goal.java:29-31` returns
/// false; the full tick ends with `tickRunningGoals(true)` —
/// `GoalSelector.java:130-131` — so the START tick itself counts). With
/// halved warmup w, the decrements run at T_s, T_s+2, …, T_s+2(w−1) →
/// CAST at T_s + 2w − 2. Round-5 empirical confirmation: summon vexes at
/// T_s+18 in BOTH EV2b (t_s 23 → vexes 41) and EV7 (t_s 24 → vexes 42);
/// illusioner flag rows at T_s+18 (IL1 t_s 29 → 47; IL2a t_s 28 → 46).
pub(super) const CAST_WARMUP10: u64 = 18; // 2*10-2 (fangs/summon/mirror/blindness)
pub(super) const CAST_WARMUP20: u64 = 38; // 2*20-2 (wololo)

/// Casting times (byte→0 gap = CT exactly — header derivation).
pub(super) const CT_FANGS: u64 = 40;
pub(super) const CT_SUMMON: u64 = 100;
pub(super) const CT_WOLOLO: u64 = 60;
pub(super) const CT_MIRROR: u64 = 20;
pub(super) const CT_BLINDNESS: u64 = 20;

/// Casting intervals (the per-goal re-cast gate `tickCount ≥ T_s +
/// interval` — SpellcasterIllager.java:154).
pub(super) const INTERVAL_FANGS: u64 = 100;
pub(super) const INTERVAL_SUMMON: u64 = 340;
pub(super) const INTERVAL_WOLOLO: u64 = 140;
pub(super) const INTERVAL_MIRROR: u64 = 340;
pub(super) const INTERVAL_BLINDNESS: u64 = 180;

/// Fang lifecycle offsets from the cast tick T for warmup arg w (header
/// derivation — EvokerFangs.java:39, :93-112): Event 4 at T+w+1, damage
/// at T+w+8 (numbers DEDUPED), discard at T+w+23.
pub(super) const FANG_EVENT_OFFSET: u64 = 1;
pub(super) const FANG_DISCARD_OFFSET: u64 = 23;

/// Vex limited life: `20·(30 + rand(90))` = 600..2380 (Evoker.java:199);
/// starve 1.0 per 20 ticks (Vex.java:82-85); MAX_HEALTH 14.0 → death
/// exactly 280 ticks after the first starve hit's expiry tick.
pub(super) const VEX_LIFE_MIN: u64 = 600;
pub(super) const VEX_LIFE_MAX: u64 = 2380;
pub(super) const STARVE_CADENCE: u64 = 20;
pub(super) const VEX_STARVE_DEATH_SPAN: u64 = 280;
pub(super) const VEX_MAX_HEALTH: f32 = 14.0;

/// Evoker follow range 12.0 (Evoker.java:77) / illusioner 18.0
/// (Illusioner.java:85) — the auto-target scan radius.
pub(super) const EVOKER_FOLLOW_RANGE: f64 = 12.0;
pub(super) const ILLUSIONER_FOLLOW_RANGE: f64 = 18.0;
/// The fang pattern switch: `distanceToSqr(target) < 9.0` (Evoker.java:247).
pub(super) const FANG_PATTERN_DIST_SQR: f64 = 9.0;
/// The summon-gate vex count threshold: `nextInt(8)+1 > vexes` fails for
/// EVERY seed at vexes ≥ 8 (Evoker.java:169-172).
pub(super) const VEX_GATE_BLOCK: i32 = 8;

// ---------------------------------------------------------------------------
// Cells (floor level y = 64 on smolmc-flat; inside the SmolMC builtin flat
// span [-32..32] — the hoglin trap #11 confound guard)
// ---------------------------------------------------------------------------

/// Shared spellcaster cell (the witch W1 cell — proven tracking/geometry).
pub(super) const ILLAGER_CELL: [f64; 3] = [10.5, 64.0, 10.5];
/// EV1/EV2 close-geometry op: 2.2 east (distSqr 4.84 < 9; the ≤ ~0.3
/// one-tick avoid drift keeps the cast below the 9.0 switch — the EV1
/// self-check asserts the margin).
pub(super) const OP_CLOSE: [f64; 3] = [12.7, 64.0, 10.5];
/// The fang-pattern witness target (EV1/EV2/EV2b): a VILLAGER 2.5 west of
/// ILLAGER_CELL — distSqr 6.25 < 9 → the CLOSE fang pattern, and a
/// villager is NEVER an AvoidEntityGoal target (player/Creaking only —
/// Evoker.java:62-63), so the evoker stays put and the pattern is
/// deterministic (round-6: the op-as-target scene FLED — AvoidEntity
/// prio 2 — and the cast-time distSqr flipped across 9 → 16 LINE fangs).
pub(super) const VILLAGER_FANGS: [f64; 3] = [13.0, 64.0, 10.5];
/// The fang witness op: 14.0 east of ILLAGER_CELL — beyond the evoker's
/// 12.0 FOLLOW_RANGE + triangle bonus (< 13.38, Evoker.java:77 +
/// Mob.java:1186-1189) → the op is NOT in the player scan; 14.0 is past
/// the measured sound cutoff (10 ✓ / 20 ✗ — round-5b/6), so the fang
/// scenes assert on the chunk-tracked rows (EntityData/AddEntity/
/// EntityEvent), not sounds.
pub(super) const OP_FANGS: [f64; 3] = [24.5, 64.0, 10.5];
/// EV2b's target op: 10.0 east — INSIDE the 12.0 + bonus player scan
/// (< 13.38 → targeted) but OUTSIDE the AvoidEntity 8.0 radius (the
/// evoker never flees: the round-9b flee-drift class). The fang pattern
/// at 10.0 is LINE-16 for EVERY plausible drift (distSqr ≥ 25 > 9 —
/// Evoker.java:247) → deterministic, and the LINE ray origin is the
/// observable evoker position for the vex ±2 box.
pub(super) const OP_SCAN: [f64; 3] = [20.5, 64.0, 10.5];
/// The wololo scenes' op: 20.0 blocks EAST of the evoker — BEYOND the
/// default FOLLOW_RANGE 16.0 (Mob.java:175) plus its random spawn bonus
/// triangle(0, 0.115) ADD_MULTIPLIED_BASE (Mob.java:1186-1189 → effective
/// range < 17.85), so the evoker NEVER acquires a target and the wololo
/// goal's `getTarget() != null → false` gate (Evoker.java:328-330) passes
/// deterministically (round-2 defect D6: an op inside 16 gives a 10%-per-
/// tick target acquisition that serializes a summon cast ahead of wololo).
pub(super) const OP_WOLOLO: [f64; 3] = [30.5, 64.0, 10.5];
/// EV1/EV2/EV4 summon-gate blockers: 8 NoAI vexes 4..7.5 blocks NORTH
/// (inside the 16 summon-target range; OUT of the op's flee axis — the
/// evoker drifts WEST while fleeing the 2.2-east op before the cast lock,
/// which drops east-side blockers past the 16 range and leaks the summon
/// spell — round-1 defect D4; the NORTH strip is flee-immune and outside
/// every fang ring/line around the op).
pub(super) const VEX_GATE_CELLS: [[f64; 3]; 8] = [
    [10.5, 64.0, 14.5],
    [10.5, 64.0, 15.0],
    [10.5, 64.0, 15.5],
    [10.5, 64.0, 16.0],
    [10.5, 64.0, 16.5],
    [10.5, 64.0, 17.0],
    [10.5, 64.0, 17.5],
    [10.5, 64.0, 18.0],
];
/// EV3a/EV5 blue-sheep cells: 14.0 / 14.06 blocks from the evoker
/// (INSIDE the 16/4/16 wololo bbox — Evoker.java:340-345 — and inside the
/// forNonCombat range(16) targeting from the evoker) and 6.0 / 6.08 from
/// the wololo op (WITHIN the 10 sheep clientTrackingRange —
/// EntityTypes.java:305; round-1 defect D5: the old 15.2-block cell left
/// the sheep outside the tracking range at cast time, so the wool flip was
/// never synced to the witness player).
pub(super) const SHEEP_BLUE: [[f64; 3]; 2] = [[24.5, 64.0, 10.5], [24.5, 64.0, 12.5]];
/// EV6 white control sheep (same family — NOT blue → the wololo selector
/// Evoker.java:319-321 refuses; 14.1 from the evoker, 6.1 from the op).
pub(super) const SHEEP_WHITE: [f64; 3] = [24.5, 64.0, 8.5];
/// EV5's wololo sheep cell: 6.0 EAST (inside the 16/4/16 wololo bbox with
/// margin ≥ 10 against the evoker's pre-flip stroll — RandomStrollGoal
/// re-arms 1/60/tick, round-9b: the 14.0-east sheep escaped the bbox
/// during the 100-tick OFF window on an unlucky seed). The sheep is
/// NoAI (stationary witness — same class as the NoAI villager).
pub(super) const SHEEP_WOLOLO: [f64; 3] = [16.5, 64.0, 10.5];
/// EV6 vex-contract op: 2.0 east (close pattern; the first fang batch is
/// the only one — the op is teleported away after it).
pub(super) const OP_VEX_CONTRACT: [f64; 3] = [12.5, 64.0, 10.5];
/// EV6 post-cast teleport cell (beyond the 12 auto-target range AND
/// beyond LOS-relevant geometry; still within the 128-block tracking).
pub(super) const OP_FAR: [f64; 3] = [30.5, 64.0, 28.5];
/// EV7 invariant op: 10.0 east (within the 12 target range; ≥ 3 → the
/// LINE pattern — far from the 10 gate vexes at 4..8 east).
pub(super) const OP_INVARIANT: [f64; 3] = [20.5, 64.0, 10.5];
/// EV7 gate vex cells: 10 NoAI vexes 4..8.5 blocks east.
pub(super) const VEX_INVARIANT_CELLS: [[f64; 3]; 10] = [
    [14.5, 64.0, 10.5],
    [15.0, 64.0, 10.5],
    [15.5, 64.0, 10.5],
    [16.0, 64.0, 10.5],
    [16.5, 64.0, 10.5],
    [17.0, 64.0, 10.5],
    [17.5, 64.0, 10.5],
    [18.0, 64.0, 10.5],
    [18.5, 64.0, 10.5],
    [19.0, 64.0, 10.5],
];
/// IL1/IL2/IL3 illusioner op cells: IL1 2.0 east (close — mirror scene
/// needs no bow); IL2 10.0 east (the blindness target); IL3 8.0 east
/// (the bow scene — inside the 15 attack radius).
pub(super) const OP_MIRROR: [f64; 3] = [12.5, 64.0, 10.5];
pub(super) const OP_BLINDNESS: [f64; 3] = [20.5, 64.0, 10.5];
pub(super) const OP_BOW: [f64; 3] = [18.5, 64.0, 10.5];

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// The uniform SETUP mask of the STILL-MASKED illager rows
/// (ENT-edge_illager-01). Every remaining masked scenario calls this
/// FIRST: on SmolMC it panics with the mask, on stock it is a no-op and
/// the scenario runs the vanilla contract.
///
/// U2 correction (2026-12-20): the former premise — "no evoker /
/// illusioner / vex / evoker_fangs surface, 21-kind roster, refusal at
/// handlers.rs:1199-1200, mob NBT beyond equipment.mainhand never
/// applied" — is STALE. The CURRENT roster is 39 kinds (replication/
/// mobs.rs enum :44-172, `from_name` :175-219): Evoker IS rostered
/// (:75-76/:188) and `evoker_fangs` IS summonable with full simulation
/// (commands/handlers.rs:1306-1321; replication/entities.rs:414/:735/
/// :3117, combat.rs:2345, ui.rs:391/467); NBT parsing is broad
/// (handlers.rs summon() :1488-1508 — equipment/body/stand/hang/veh/
/// creeper flags, owner, NoAI, UUID, health, anger, Air, Moistness;
/// Fire/home_radius/home_pos still dropped); unknown-kind refusal is
/// handlers.rs:1496 (`commands.summon.failed`). This mask now applies
/// ONLY to the kinds still ABSENT from the roster — illusioner, vex,
/// ravager, pillager. U2 (2026-12-20): EV2b/EV3a/EV5/EV6, R8 and R9a
/// were unmasked (the evoker/vindicator ARE rostered — their rows ran
/// real assertions and found genuine MISSING reds); EV1/EV2/EV4 were
/// RE-MASKED via the precise [`require_vex_surface`] below (their
/// gate-blocker setup needs the ABSENT vex surface — they never
/// execute, which is MASK territory); EV7/EV8, IL*, VX*, R5*/R6*, R7*
/// stay masked.
pub(super) fn require_illager_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_illager-01): edge_tax illager {what} — SmolMC \
             has no spellcaster surface for the STILL-ABSENT kinds: \
             /summon has no illusioner/vex/ravager/pillager MobKind \
             (replication/mobs.rs `from_name` — the CURRENT 39-kind roster; \
             commands/handlers.rs:1496 — other kinds reply \
             commands.summon.failed). NOTE (U2): evoker + evoker_fangs ARE \
             LIVE (mobs.rs Evoker :75-76/:188; handlers.rs:1306-1321 + full \
             simulation) — this mask covers ONLY the absent kinds above; the \
             vanilla contract asserted below is stock-witnessed only"
        );
    }
}

/// The PRECISE per-row SETUP mask of the vex-DEPENDENT evoker rows
/// (EV1/EV2/EV4 — coordinator ruling U2 fix-round, 2026-12-20): their
/// gate-blocker / witness setup requires the ABSENT vex surface, so they
/// never execute on SmolMC — MASK territory (the stock witnesses carry
/// the contract), NOT defect-red territory. On stock this is a no-op.
/// Consistent with [`require_illager_surface`] (vex is one of the
/// still-absent kinds; these rows get the precise wording because the
/// blocking surface is vex specifically, not the whole spellcaster
/// family).
pub(super) fn require_vex_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_illager-01, vex-dependent): edge_tax illager \
             {what} — setup requires the absent vex surface (not in the \
             39-kind roster: replication/mobs.rs `from_name` :175-219 has no \
             vex; commands/handlers.rs:1496 replies commands.summon.failed); \
             the vanilla contract asserted below is stock-witnessed only"
        );
    }
}

/// The evoker kind id.
pub(super) fn evoker_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("evoker")
}
/// The illusioner kind id.
pub(super) fn illusioner_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("illusioner")
}
/// The vex kind id.
pub(super) fn vex_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("vex")
}
/// The evoker_fangs kind id.
pub(super) fn fangs_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("evoker_fangs")
}
/// The sheep kind id.
pub(super) fn sheep_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("sheep")
}
/// The arrow kind id.
pub(super) fn arrow_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("arrow")
}
/// The iron_sword item id (for the never-drop assertion).
pub(super) fn iron_sword_id() -> i32 {
    crate::vanilla_likeness::vanilla::item_id("iron_sword")
}

/// Spell-casting byte (wire 17) rows for `id`: (tick, byte) in arrival
/// order.
pub(super) fn spell_byte_rows(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, v) in values {
                if let (IDX_SPELL_CASTING, MetaValue::Byte(b)) = (*idx, v) {
                    out.push((e.tick, *b));
                }
            }
        }
    }
    out
}

/// Vex flags byte (wire 16) rows for `id`: (tick, byte) in arrival order.
pub(super) fn vex_flag_rows(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, v) in values {
                if let (IDX_VEX_FLAGS, MetaValue::Byte(b)) = (*idx, v) {
                    out.push((e.tick, *b));
                }
            }
        }
    }
    out
}

/// Sheep wool byte (wire 18 — round-14 F3) rows for `id`: (tick, byte)
/// in arrival order.
pub(super) fn sheep_wool_rows(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, v) in values {
                if let (IDX_SHEEP_WOOL, MetaValue::Byte(b)) = (*idx, v) {
                    out.push((e.tick, *b));
                }
            }
        }
    }
    out
}

/// Shared-flags byte (wire 0) rows for `id`: (tick, byte) in arrival order.
pub(super) fn shared_flag_rows(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, v) in values {
                if let (IDX_SHARED_FLAGS, MetaValue::Byte(b)) = (*idx, v) {
                    out.push((e.tick, *b));
                }
            }
        }
    }
    out
}

/// The first (tick, byte) row with `byte != SPELL_NONE` for `id`, if any.
pub(super) fn first_spell_true(ev: &[Event], id: i32) -> Option<(u64, i8)> {
    spell_byte_rows(ev, id)
        .into_iter()
        .find(|(_, b)| *b != SPELL_NONE)
}

/// Fang AddEntity rows: (tick, id, pos) — the `added` 4-tuple minus vel.
pub(super) fn fangs_added(ev: &[Event]) -> Vec<(u64, i32, [f64; 3])> {
    added(ev, fangs_kind())
        .into_iter()
        .map(|(t, i, p, _)| (t, i, p))
        .collect()
}

/// The fang pattern law (Evoker.java:247-266), PATTERN-TOLERANT: the cast
/// pattern is `distanceToSqr(target) < 9.0` — CLOSE (13: 5 ring r=1.5
/// delay 0 + 8 ring r=2.5 delay 3) when the target is inside 3 blocks,
/// LINE (16: reach 1.25·(i+1), delay i, along the target angle) otherwise.
/// The scenes keep the target at 2.5 (CLOSE), but the evoker's pre-cast
/// stroll window (RandomStrollGoal re-arms 1/60/tick — round-9b: the
/// villager-wander and flee-drift classes) can move the cast-time
/// distance across the switch, so this accepts EXACTLY ONE vanilla
/// pattern and checks its exact law: CLOSE classifies the delay ring by
/// the spike-event count (w+1 EntityEvent-4 rows per fang — EV1a's
/// round-1 law); LINE recovers the delays from the collinear 1.25-spaced
/// ray and returns the ray origin (= the evoker position at the cast —
/// the evoker is stationary from spell start). Panics on any other
/// count or a geometry violation. Returns (per-fang delay w, LINE ray
/// origin).
pub(super) fn assert_vanilla_fang_pattern(
    fangs: &[(u64, i32, [f64; 3])],
    ev: &[Event],
    what: &str,
) -> (Vec<(i32, u64)>, Option<[f64; 3]>) {
    match fangs.len() {
        13 => {
            // CLOSE: EXACTLY one Event-4 per fang at AddEntity + w + 1
            // (sentSpikeEvent — EvokerFangs.java:93-108), w ∈ {0, 3}.
            let mut ws: Vec<(i32, u64)> = Vec::new();
            for (t_add, fid, _pos) in fangs {
                let e4: Vec<u64> = ev
                    .iter()
                    .filter(|e| matches!(&e.pkt, Cb::EntityEvent { id: i, event: 4 } if *i == *fid))
                    .map(|e| e.tick)
                    .collect();
                assert_eq!(
                    e4.len(),
                    1,
                    "vanilla: {what}: EntityEvent 4 sent EXACTLY once per fang (sentSpikeEvent — EvokerFangs.java:105-108): fang {fid} {e4:?}"
                );
                let off = e4[0] - t_add;
                let w = match off {
                    1 => 0u64,
                    4 => 3,
                    _ => panic!(
                        "vanilla: {what}: the Event-4 offset must be w+1 (w=0 → +1, w=3 → +4 — EvokerFangs.java:93-108): fang {fid} add {t_add} event4 {} off {off}",
                        e4[0]
                    ),
                };
                ws.push((*fid, w));
            }
            let n0 = ws.iter().filter(|(_, w)| *w == 0).count();
            let n3 = ws.iter().filter(|(_, w)| *w == 3).count();
            assert_eq!(
                (n0, n3),
                (5, 8),
                "vanilla: {what}: the CLOSE pattern is 5 ring r=1.5 delay 0 + 8 ring r=2.5 delay 3 (Evoker.java:250-258): {ws:?}"
            );
            (ws, None)
        }
        16 => {
            // The diameter pair: the two farthest fangs (reach 1.25 and
            // 20.0 → 18.75 apart along the ray).
            let mut best: Option<(usize, usize, f64)> = None;
            for i in 0..fangs.len() {
                for j in i + 1..fangs.len() {
                    let dx = fangs[i].2[0] - fangs[j].2[0];
                    let dz = fangs[i].2[2] - fangs[j].2[2];
                    let d2 = dx * dx + dz * dz;
                    if best.map(|b| d2 > b.2).unwrap_or(true) {
                        best = Some((i, j, d2));
                    }
                }
            }
            let (ia, ib, d2) = best.expect("16 fangs");
            let d = d2.sqrt();
            // dir from ia → ib (any order: the rank below is order-free).
            let dir = [
                (fangs[ib].2[0] - fangs[ia].2[0]) / d,
                (fangs[ib].2[2] - fangs[ia].2[2]) / d,
            ];
            // Projections onto the ray from ia; sort ascending → the rank
            // IS the delay w (reach 1.25·(w+1), spacing 1.25).
            let mut proj: Vec<(f64, i32, [f64; 3])> = fangs
                .iter()
                .map(|(_t, fid, pos)| {
                    (
                        (pos[0] - fangs[ia].2[0]) * dir[0] + (pos[2] - fangs[ia].2[2]) * dir[1],
                        *fid,
                        *pos,
                    )
                })
                .collect();
            proj.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
            let s0 = proj[0].0;
            for (i, (sp, fid, _)) in proj.iter().enumerate() {
                assert!(
                    (*sp - (s0 + 1.25 * i as f64)).abs() < 1e-2,
                    "vanilla: {what}: LINE fang {fid} projection {sp} off the 1.25-spaced ray (rank {i} expects {}): reach = 1.25·(w+1) — Evoker.java:260-264",
                    s0 + 1.25 * i as f64
                );
            }
            // The ray origin = the w=0 fang minus one spacing = the
            // evoker position at the cast (stationary from spell start).
            let origin = [
                proj[0].2[0] - 1.25 * dir[0],
                proj[0].2[1],
                proj[0].2[2] - 1.25 * dir[1],
            ];
            (
                proj.iter()
                    .enumerate()
                    .map(|(i, (_, fid, _))| (*fid, i as u64))
                    .collect(),
                Some(origin),
            )
        }
        n => panic!(
            "vanilla: {what}: the fang stream is neither pattern (13 CLOSE / 16 LINE — Evoker.java:247-266): {n} fangs {fangs:?}"
        ),
    }
}

/// Vex AddEntity rows: (tick, id, pos) — the `added` 4-tuple minus vel.
pub(super) fn vexes_added(ev: &[Event]) -> Vec<(u64, i32, [f64; 3])> {
    added(ev, vex_kind())
        .into_iter()
        .map(|(t, i, p, _)| (t, i, p))
        .collect()
}

/// `Cb::UpdateMobEffect` rows addressed to `id`: (tick, effect,
/// amplifier, duration, flags).
pub(super) fn effect_rows(ev: &[Event], id: i32) -> Vec<(u64, i32, i32, i32, u8)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::UpdateMobEffect {
            id: i,
            effect,
            amplifier,
            duration,
            flags,
        } = &e.pkt
            && *i == id
        {
            out.push((e.tick, *effect, *amplifier, *duration, *flags));
        }
    }
    out
}

/// `/damage @e[name=<name>,limit=1] <amt> <type> by @s` — the CustomName
/// disambiguation form (the hoglin-proven `by @s` leg; ONE quote layer).
pub(super) fn damage_by_name(op: &str, name: &str, amount: f64) -> String {
    let _ = op;
    format!("damage @e[name={name},limit=1] {amount} minecraft:generic by @s")
}

// ---------------------------------------------------------------------------
// Self-check
// ---------------------------------------------------------------------------

/// Test-local identity control for the slice: the constants the rows rely
/// on must be pairwise distinct and match the derivations (the
/// blaze/hoglin/witch self-check pattern).
#[test]
fn edge_tax_illagers_support_self_check() {
    // The wire indices are pairwise distinct WITHIN each entity family
    // (cross-family identity is legal — the indices are per-class chains:
    // the evoker spell byte and the vex flags are BOTH 17).
    for fam in [
        [IDX_SPELL_CASTING, IDX_SHARED_FLAGS, IDX_HEALTH],
        [IDX_VEX_FLAGS, IDX_SHARED_FLAGS, IDX_HEALTH],
        [IDX_SHEEP_WOOL, IDX_SHARED_FLAGS, IDX_HEALTH],
    ] {
        for (i, a) in fam.iter().enumerate() {
            for (j, b) in fam.iter().enumerate() {
                if i < j {
                    assert_ne!(a, b, "wire indices pairwise distinct per family");
                }
            }
        }
    }
    assert_eq!(
        IDX_SPELL_CASTING, 17,
        "SpellcasterIllager byte after Mob 15 + Raider 16"
    );
    assert_eq!(
        IDX_VEX_FLAGS, 16,
        "Vex flags — round-8b stock probe (wire anchor, not chain count)"
    );
    assert_eq!(
        IDX_SHEEP_WOOL, 18,
        "Sheep wool after Mob 15 + AgeableMob 16-17"
    );
    assert_eq!(IDX_SHARED_FLAGS, 0, "Entity shared flags");
    // Spell ids are the contiguous enum order (SpellcasterIllager.java:108).
    assert_eq!(
        [
            SPELL_NONE,
            SPELL_SUMMON_VEX,
            SPELL_FANGS,
            SPELL_WOLOLO,
            SPELL_DISAPPEAR,
            SPELL_BLINDNESS
        ],
        [0, 1, 2, 3, 4, 5]
    );
    // DyeColor ids.
    assert_eq!((DYE_BLUE, DYE_RED), (11, 14));
    // Warmups = ceil(·/2) of the declared warmup times (20→10, 40→20).
    assert_eq!(WARMUP_FANGS, 10);
    assert_eq!(WARMUP_WOLOLO, 20, "wololo warmup 40 → 20");
    assert_eq!(WARMUP_MIRROR, 10);
    assert_eq!(WARMUP_BLINDNESS, 10);
    assert_eq!(WARMUP_SUMMON, 10);
    // The byte→0 gap equals the casting time EXACTLY (header derivation:
    // the start tick's customServerAiStep decrement is counted; the
    // CastingSpellGoal cleanup stops at ticks == 0).
    assert_eq!(CT_FANGS, 40);
    assert_eq!(CT_SUMMON, 100);
    assert_eq!(CT_WOLOLO, 60);
    assert_eq!(CT_MIRROR, 20);
    assert_eq!(CT_BLINDNESS, 20);
    // Intervals are strictly greater than their casting times (the
    // re-cast gate can never overlap an active cast).
    assert!(INTERVAL_FANGS > CT_FANGS);
    assert!(INTERVAL_SUMMON > CT_SUMMON);
    assert!(INTERVAL_WOLOLO > CT_WOLOLO);
    assert!(INTERVAL_MIRROR > CT_MIRROR);
    assert!(INTERVAL_BLINDNESS > CT_BLINDNESS);
    // Fang lifecycle offsets: event 4 on the first inner tick (w+1),
    // damage at w+8 (DEDUPED numbers), discard at w+23 (lifeTicks 22 —
    // the scout's w+31 is a derivation error; inner ticks k=1..23).
    assert_eq!(FANG_EVENT_OFFSET, 1);
    assert_eq!(FANG_DISCARD_OFFSET, 23);
    assert_eq!((CAST_WARMUP10, CAST_WARMUP20), (18, 38));
    assert!(FANG_DISCARD_OFFSET > 8);
    // The vex life bounds and the starve arithmetic: 600..2380 =
    // 20·(30+rand(90)); death span 280 = 14 hits × 20 ticks.
    assert_eq!(VEX_LIFE_MIN, 20 * 30);
    assert_eq!(VEX_LIFE_MAX, 20 * (30 + 89));
    assert_eq!(VEX_STARVE_DEATH_SPAN, 14 * STARVE_CADENCE);
    assert_eq!(VEX_MAX_HEALTH, 14.0);
    // The ≥8-vex gate invariant: nextInt(8)+1 ∈ [1,8] can never exceed 8.
    assert_eq!(VEX_GATE_BLOCK, 8);
    // The fang pattern switch distance (3² = 9) vs the close-geometry op
    // (2.2² = 4.84; + the ≤ 0.3 one-tick avoid drift stays < 9).
    assert_eq!(FANG_PATTERN_DIST_SQR, 9.0);
    let d_close = (OP_CLOSE[0] - ILLAGER_CELL[0]).powi(2) + (OP_CLOSE[2] - ILLAGER_CELL[2]).powi(2);
    let d_vf = (VILLAGER_FANGS[0] - ILLAGER_CELL[0]).powi(2)
        + (VILLAGER_FANGS[2] - ILLAGER_CELL[2]).powi(2);
    assert!(
        d_vf < 9.0,
        "the fang witness villager is inside the CLOSE distSqr"
    );
    let d_of = (OP_FANGS[0] - ILLAGER_CELL[0]).abs();
    assert!(
        d_of > 13.38,
        "the fang witness op is beyond the 12.0 + bonus scan"
    );
    // The EV2b scan op: inside the 13.38 scan, outside the 8.0 avoid
    // radius → targeted, never fled (round-9b flee class); the fang
    // pattern at 10.0 is LINE for every drift ≤ 7 (distSqr ≥ 9).
    let d_scan = (OP_SCAN[0] - ILLAGER_CELL[0]).abs();
    assert!(
        d_scan > 8.0 && d_scan < 13.38,
        "the EV2b op is targetable but flee-immune"
    );
    // The EV5 wololo sheep: inside the 16/4/16 bbox with margin ≥ 10
    // against the pre-flip stroll drift.
    let d_sw = (SHEEP_WOLOLO[0] - ILLAGER_CELL[0]).abs();
    assert!(d_sw < 16.0 - 2.0, "the EV5 sheep keeps the bbox margin");
    assert!(
        d_close < FANG_PATTERN_DIST_SQR,
        "the close op is inside the 3-block switch"
    );
    // Worst case: the one-tick avoid drift (≤ 0.3 blocks, directly away)
    // still keeps the cast distance below the 9.0 switch.
    assert!(
        (d_close.sqrt() + 0.3).powi(2) < FANG_PATTERN_DIST_SQR,
        "the flee-drift margin keeps the close pattern"
    );
    // The follow ranges order the scene radii: the EV7 op (10) is inside
    // the evoker's 12; the IL3 op (8) is inside the illusioner's 18 and
    // the 15 bow radius.
    assert_eq!(EVOKER_FOLLOW_RANGE, 12.0);
    assert_eq!(ILLUSIONER_FOLLOW_RANGE, 18.0);
    let d_inv = (OP_INVARIANT[0] - ILLAGER_CELL[0]).abs();
    assert!(d_inv < EVOKER_FOLLOW_RANGE);
    let d_bow = (OP_BOW[0] - ILLAGER_CELL[0]).abs();
    assert!(d_bow < ILLUSIONER_FOLLOW_RANGE && d_bow < 15.0);
    // The gate-vex cells sit inside the 16 summon-target range, ≥ 4 from
    // the evoker (charge-gate family), and OFF the op axis (flee-immune).
    for c in VEX_GATE_CELLS {
        let d = ((c[0] - ILLAGER_CELL[0]).powi(2) + (c[2] - ILLAGER_CELL[2]).powi(2)).sqrt();
        assert!(
            d >= 4.0 && d <= 8.5,
            "gate vex {c:?} in [4, 8.5] of the evoker"
        );
        assert!(
            (c[0] - OP_CLOSE[0]).abs() > 1.0,
            "gate vex {c:?} off the flee axis"
        );
    }
    for c in VEX_INVARIANT_CELLS {
        let d = (c[0] - ILLAGER_CELL[0]).abs();
        assert!(d >= 4.0 && d <= 16.0, "invariant vex {c:?} in [4, 16]");
    }
    // The sheep cells are inside the 16/4/16 wololo bbox (margin ≥ 2 —
    // the cast locks movement from T_s+1) AND within [4, 8] of the wololo
    // op (the 10 sheep tracking range — D5). The op itself is ≥ 18.5 from
    // the evoker (beyond FOLLOW_RANGE 16 + bonus < 17.85 — D6: no target
    // acquisition, so wololo is deterministic).
    for c in SHEEP_BLUE {
        let d_ev = ((c[0] - ILLAGER_CELL[0]).powi(2) + (c[2] - ILLAGER_CELL[2]).powi(2)).sqrt();
        assert!(
            d_ev >= 12.0 && d_ev <= 16.0,
            "blue sheep {c:?} in [12, 16] of the evoker"
        );
        let d_op = ((c[0] - OP_WOLOLO[0]).powi(2) + (c[2] - OP_WOLOLO[2]).powi(2)).sqrt();
        assert!(
            d_op >= 4.0 && d_op <= 8.0,
            "blue sheep {c:?} in [4, 8] of the wololo op"
        );
    }
    let d_op_ev = ((OP_WOLOLO[0] - ILLAGER_CELL[0]).powi(2)
        + (OP_WOLOLO[2] - ILLAGER_CELL[2]).powi(2))
    .sqrt();
    assert!(
        d_op_ev >= 18.5,
        "the wololo op is beyond the FOLLOW_RANGE bonus (< 17.85)"
    );
    let d_white = ((SHEEP_WHITE[0] - ILLAGER_CELL[0]).powi(2)
        + (SHEEP_WHITE[2] - ILLAGER_CELL[2]).powi(2))
    .sqrt();
    assert!(
        d_white >= 12.0 && d_white <= 16.0,
        "the white control sheep is in the wololo bbox"
    );
    // Kind ids are pairwise distinct (numeric identity guards).
    let kinds = [
        evoker_kind(),
        illusioner_kind(),
        vex_kind(),
        fangs_kind(),
        sheep_kind(),
        arrow_kind(),
    ];
    for (i, a) in kinds.iter().enumerate() {
        for (j, b) in kinds.iter().enumerate() {
            if i < j {
                assert_ne!(a, b, "kinds pairwise distinct");
            }
        }
    }
    // The sound ids the rows use must differ from each other.
    let prepare_attack = crate::vanilla_likeness::vanilla::sound("entity.evoker.prepare_attack");
    let prepare_summon = crate::vanilla_likeness::vanilla::sound("entity.evoker.prepare_summon");
    let prepare_wololo = crate::vanilla_likeness::vanilla::sound("entity.evoker.prepare_wololo");
    let cast_spell = crate::vanilla_likeness::vanilla::sound("entity.evoker.cast_spell");
    let vex_charge = crate::vanilla_likeness::vanilla::sound("entity.vex.charge");
    let sk_shoot = crate::vanilla_likeness::vanilla::sound("entity.skeleton.shoot");
    for pair in [
        (prepare_attack, prepare_summon),
        (prepare_attack, prepare_wololo),
        (prepare_summon, prepare_wololo),
        (prepare_attack, cast_spell),
        (vex_charge, sk_shoot),
    ] {
        assert_ne!(pair.0, pair.1, "sound ids distinct");
    }
    // The effect ids resolve.
    assert_ne!(
        crate::vanilla_likeness::vanilla::mob_effect("blindness"),
        crate::vanilla_likeness::vanilla::mob_effect("invisibility")
    );
    // Reader shape guards.
    let _: fn(&[_], i32) -> Vec<(u64, i8)> = spell_byte_rows;
    let _: fn(&[_], i32) -> Vec<(u64, i8)> = vex_flag_rows;
    let _: fn(&[_], i32) -> Vec<(u64, i8)> = sheep_wool_rows;
    let _: fn(&[_], i32) -> Vec<(u64, i8)> = shared_flag_rows;
    let _: fn(&[_], i32) -> Vec<(u64, i32, i32, i32, u8)> = effect_rows;
    let _ = MetaValue::Byte(0);
}

// ---------------------------------------------------------------------------
// WAVE 2 — RAVAGER CLUSTER (R5–R6). ADDITIVE-ONLY section: every byte above
// is the wave-1 family artifact (its gate evidence cites those bytes); the
// wave-2 constants/readers/self-check are appended below and the wave-2
// scenarios live in `edge_tax_monsters_ravager_core.rs`. The uniform mask
// [`require_illager_surface`] (ENT-edge_illager-01) is REUSED UNCHANGED —
// family-level decision (coordinator 2026-12-18): the ravager belongs to the
// illager family; the ravager/pillager kinds are STILL absent from the
// CURRENT 39-kind roster (U2 refresh 2026-12-20: replication/mobs.rs
// `from_name` :175-219 + commands/handlers.rs:1496 refusal — the mask text
// carries the corrected mechanism; evoker/evoker_fangs are LIVE and their
// rows were unmasked at U2, the ravager rows stay masked).
//
// # Ravager derivation (unz/net/minecraft/world/entity/monster/
// Ravager.java — read fully 2026-12-18, base fb4ee7e)
//
// Chain: Ravager (:50) → raid/Raider (Raider.java:46) → PatrollingMonster →
// Monster → PathfinderMob → Mob → LivingEntity → Entity. NO defineSynchedData
// override (whole-file read) → the wire surface is the base chain only:
// Entity 0-7, LivingEntity 8-14 (flags 8, HEALTH 9), Mob 15 (MOB_FLAGS),
// Raider 16 (IS_CELEBRATING) — idx 8/15/16 all stay at their defaults in the
// wave-2 scenes (celebration is raid-scoped), so any EntityData row at those
// indices is a CHANGE (±1 sync-lag sentinel per the wave-1 D11a/D16b class).
// Registration EntityTypes.java:303: MONSTER, sized(1.95, 2.2),
// passengerAttachments(0, 2.2625, −0.0625), clientTrackingRange 10,
// notInPeaceful. Attributes (:109-111): MAX_HEALTH 100.0, MOVEMENT_SPEED
// 0.3, KNOCKBACK_RESISTANCE 0.75, ATTACK_DAMAGE 12.0, ATTACK_KNOCKBACK 1.5,
// FOLLOW_RANGE 32.0, STEP_HEIGHT 1.0.
//
// # Melee hit law (MeleeAttackGoal.java, read fully)
//
// Ravager registers `MeleeAttackGoal(this, 1.0, true)` (:86). canUse (:35-53)
// has a 20-tick recheck gate (`gameTime − lastCanUseCheck < 20 → false`);
// start (:81-86) sets `ticksUntilNextAttack = 0` → the FIRST attack lands on
// the first tick() where canPerformAttack (:154-156: cooldown ≤ 0 &&
// isWithinMeleeAttackRange && sensing LOS) holds. After each attack:
// resetAttackCooldown (:146-148) = adjustedTickDelay(20); requiresUpdateEvery
// Tick() = true (:100-103) → UNHALVED (Goal.java:48-50) → cooldown 20.
// Ravager.doHurtTarget (:328-334): attackTick = 10 (ATTACK_DURATION :67),
// broadcastEntityEvent(4), RAVAGER_ATTACK 1.0/1.0, then super (Mob.doHurtTarget
// :1494-1510: ATTACK_DAMAGE 12.0 mob_attack + causeExtraKnockback 1.5; the
// attack bbox is deflated (0.05, 0, 0.05) (:369-374)).
//
// # attackTick immobility + the 29-tick cadence — FALSIFIED as an exact law
// (order-derived derivation below; the 50% stun coin makes the cadence a
// random walk — see the FALSIFIED marker at the end of this section, the
// contraiction at :1232-1239, and area-doc D2)
//
// LivingEntity.aiStep (:3213) calls serverAiStep (:3263 — the goal tick)
// BEFORE Ravager.aiStep's own block runs (super.aiStep() is the first statement
// of Ravager.aiStep :140-141): on the hit tick T_h the goal sets attackTick=10
// during serverAiStep, then the Ravager block decrements it 10→9 (:185-187).
// isImmobile (:212-215) = attackTick/stunnedTick/roarTick > 0 → LivingEntity
// .aiStep (:3257-3262) SKIPS serverAiStep entirely while immobile → the goal
// (and its cooldown) FREEZE for the 9 ticks T_h+1..T_h+9 (attackTick 9..1);
// at T_h+10 the goal ticks again (cooldown 20→19) → the next attack lands at
// T_h+29: cadence 29 = 20 (unhalved) + 9 (freeze). (Probe-verified before the
// exact assertion ships — Q2/Q4.)
//
// **FALSIFIED — DO NOT SHIP AS A LAW:** the cadence is NOT 29. Every
// shield-blocked hit flips a 50% stun coin (:1232-1239 + area-doc D2), so the
// observed EntityEvent-4 spacings are a random walk (probe rows 29/79/90
// across runs). R5c asserts ONLY the unhalved floor ≥20 + per-hit immobility.
//
// # Stun trigger (shield block) + the T/T+39/T+49/T+60 chain
//
// LivingEntity.hurtServer (:1254-1290) → applyItemBlocking (:1402+) →
// getItemBlockingWith (:3888-3902: elapsed ≥ blockDelayTicks = 5 — Items.java
// :1759-1761 shield BlocksAttacks(0.25F, …, DamageReduction(90°, …, 0, 1),
// …)) → resolveBlockedDamage (BlocksAttacks.java:86-96: angle ≤ 90° →
// blocked = dealt = 12.0) → the gate (:1439-1450: damageBlocked > 0 &&
// !IS_PROJECTILE && direct instanceof LivingEntity) → blockUsingItem
// (:1499-1501) → Ravager.blockedByItem (:222-237) — the OVERRIDE REPLACES the
// base (:1503-1508 knockback branch never runs for ravagers): roarTick == 0
// gate; coin `random.nextDouble() < 0.5` → stunnedTick = 40 (STUN_DURATION
// :68) + RAVAGER_STUNNED 1.0/1.0 + EntityEvent 39 + defender.push(this)
// (Entity.java:2013-2045 mutual separation); else strongKnockback(defender)
// (:280-286: push(xd/dd·4, 0.2, zd/dd·4), dd = max(xd²+zd², 0.001)). Then
// defender.syncVelocity = true (:234) → ServerEntity.java:258-261
// ClientboundSetEntityMotionPacket. When roarTick > 0: NOTHING (early-out).
//
// Countdown order (aiStep :178-196 — roar block BEFORE attack block BEFORE
// stun block; all AFTER the goal tick, every entity tick): stun set at T
// (during the goal tick) → stunnedTick 40→39 at T itself → 1→0 at T+39 →
// RAVAGER_ROAR 1.0/1.0 + roarTick = 20 at T+39 (:192-195) → roar block
// decrements 20→…→10 at T+49 → roar() (:178-183, :239-266) → motion resumes
// at T+60 (all counters 0 → the lerp block :146-149 runs again). Immobile
// window T..T+59 (60 ticks). No parity gating on any offset (aiStep-driven;
// only the GOAL ticks are parity-gated — Mob.serverAiStep:784-807 — and the
// goals are frozen while immobile anyway).
//
// # Roar law (:239-266)
//
// ServerLevel-only. Predicate per GameRules.MOB_GRIEFING (GameRules.java:56
// default TRUE): WITH griefing (:52-54: !Ravager && alive); WITHOUT (:55-57:
// also !EntityTypes.ARMOR_STAND). Scan: getEntitiesOfClass(LivingEntity.class,
// bbox.inflate(4.0), predicate) (:246). Per entity (:249-259): NOT
// AbstractIllager → hurtServer(mobAttack(this), 6.0F) (:252-254;
// DamageSources.java:196-198 → DamageTypes.MOB_ATTACK, DamageType.java:29-33
// scaling WHEN_CAUSED_BY_LIVING_NON_PLAYER → Player.java:689-700: EASY
// min(d/2+1, d), NORMAL d, HARD 1.5d — 6.0 → 4.0/6.0/9.0); NOT Player →
// strongKnockback (:256-258 — the knockback is NOT gated by the illager
// check: illager bystanders take knockback but no damage). Immune set:
// AbstractIllager subclasses only (Evoker/Illusioner/Pillager/Vindicator via
// illager/AbstractIllager.java:13); Witch extends Raider → NOT immune; other
// ravagers excluded by the predicate; armor stands take NO mob_attack damage
// in EITHER phase (tag gate — ArmorStand.hurtServer :324-329: mob_attack is
// in neither CAN_BREAK_ARMOR_STAND nor ALWAYS_KILLS_ARMOR_STANDS,
// DamageTypeTagsProvider.java:46-47), so the gamerule difference is
// observable ONLY via the predicate-gated push/slide (R5b, D7). Then
// gameEvent(GameEvent.ENTITY_ACTION) (:261) + broadcastEntityEvent(69)
// (:262; ServerLevel.java:1263-1265 → tracking + self).
// ENTITY_ACTION has NO client wire row: ServerLevel.gameEvent (:1191-1193) →
// GameEventDispatcher.post → :61 broadcasts ONLY to DebugSubscriptions
// (the ClientboundGameEventPacket.Type ids 0-13 do not include it) → the
// roar is anchored by Event 69 + RAVAGER_ROAR + the damage rows (exclusion
// recorded in the area doc).
//
// # Leaf griefing (:154-176)
//
// ServerLevel && horizontalCollision (set during move collision — Entity.java
// :732/:777/:829) && MOB_GRIEFING → scan bbox.inflate(0.2) (:159-160); every
// LeavesBlock pos → serverLevel.destroyBlock(pos, true, this) (:167-169,
// drops=true); if NOTHING destroyed && onGround → jumpFromGround() (:172-174;
// LivingEntity.java:2518 — vertical impulse only; EXCLUDED: no packet
// distinguishes it from goal-driven jumps — INVESTIGATE, area doc).
// Loot: data/minecraft/loot_table/blocks/oak_leaves.json — sapling pool
// (table_bonus 0.05) + stick pool (0.02, count 1-2) + apple pool (0.005),
// all RNG → drops asserted RNG-bounded (drop SET + position region only).
//
// # Targeting / retention (F1 band arithmetic)
//
// NearestAttackableTargetGoal(Player, mustSee) (:91) — randomInterval
// reducedTickDelay(10) = 5 → 20%/tick on goal ticks (NearestAttackableTarget
// Goal.java:35-50). The wave-2 scenes summon WITH NBT → finalizeSpawn is
// SKIPPED (SummonCommand.java:39-47 — the wave-1 D11d contract) → NO triangle
// bonus (Mob.java:1186-1189 applies only in finalizeSpawn) → FOLLOW_RANGE is
// EXACTLY 32.0. Retention band (TargetGoal.canContinueToUse :40-70: drops
// past follow range; unseen memory 30): op cells sit at ≤ 2.0 (block scenes)
// / 10.0 (grief scenes) — INSIDE (0, 32.0] by wide margins (non-vacuous).
// Melee reach: DEFAULT_ATTACK_REACH = sqrt(2.04) − 0.6 ≈ 0.8283 (Mob.java
// :117); attack bbox = ravager bbox inflate 0.8283, deflate 0.05 (Ravager
// :369-374) → max center distance to the op hitbox (0.3) =
// 0.975 + 0.7783 + 0.3 ≈ 2.0533 → the block op at 2.0 east is in reach.
// ---------------------------------------------------------------------------

/// Ravager MAX_HEALTH (Ravager.java:110).
pub(super) const RAVAGER_MAX_HEALTH: f32 = 100.0;
/// Ravager ATTACK_DAMAGE (Ravager.java:110) — the melee number.
pub(super) const RAVAGER_ATTACK_DAMAGE: f32 = 12.0;
/// Ravager ATTACK_KNOCKBACK (Ravager.java:110).
pub(super) const RAVAGER_ATTACK_KNOCKBACK: f64 = 1.5;
/// Ravager FOLLOW_RANGE (Ravager.java:110) — exact in the NBT-summon scenes
/// (finalizeSpawn skipped → no triangle bonus).
pub(super) const RAVAGER_FOLLOW_RANGE: f64 = 32.0;
/// `ATTACK_DURATION` (Ravager.java:67) — the per-hit immobility counter.
pub(super) const ATTACK_DURATION: u64 = 10;
/// `STUN_DURATION` (Ravager.java:68) — the stun counter.
pub(super) const STUN_DURATION: u64 = 40;
/// The roar countdown (Ravager.java:194: `roarTick = 20`).
pub(super) const ROAR_COUNTDOWN: u64 = 20;
/// Stun tick T → RAVAGER_ROAR sound at T+39 (STUN_DURATION − 1; the countdown
/// block runs the SAME tick the goal set the counter, aiStep :189-196).
pub(super) const STUN_ROAR_SOUND_OFFSET: u64 = 39;
/// Stun tick T → roar() damage + Event 69 at T+49 (= 39 + ROAR_COUNTDOWN − 10
/// — the roar block fires when roarTick decrements to 10, :178-183).
pub(super) const ROAR_FIRE_OFFSET: u64 = 49;
/// Stun tick T → motion/lerp resumes at T+60 (= 40 + 20; all counters 0).
pub(super) const MOTION_RESUME_OFFSET: u64 = 60;
/// The full immobile window T..T+59 (60 ticks).
pub(super) const IMMOBILE_WINDOW: u64 = 60;
/// The melee cooldown, UNHALVED (MeleeAttackGoal.java:146-148 + Goal.java
/// :48-50 — requiresUpdateEveryTick true).
pub(super) const MELEE_COOLDOWN: u64 = 20;
/// The goal-freeze ticks after the hit tick (attackTick 9..1 — the countdown
/// runs after the goal tick; isImmobile skips serverAiStep). This is the
/// MINIMUM post-hit freeze; a stun branch extends it to IMMOBILE_WINDOW.
pub(super) const MELEE_FREEZE: u64 = 9;
// NOTE — the exact attack cadence is NOT a stable law and is deliberately NOT
// a constant. Every melee hit in the block scene is fully shield-blocked, so
// `blockedByItem` (Ravager.java:222-236) runs and flips a 50% coin: stun →
// `stunnedTick = 40` (+ the 60-tick LOS-gated immobile window, :217-219) or
// `strongKnockback`. The observed EntityEvent-4 spacings are therefore a
// random walk (probe rows 29 / 79 / 90 across runs) — never a single exact
// value. Only the UNHALVED-cooldown floor (MELEE_COOLDOWN) and the per-hit
// immobility are assertable; R5c asserts exactly those (see the area doc).
/// Roar damage (Ravager.java:253: `6.0F`, mob_attack).
pub(super) const ROAR_DAMAGE: f32 = 6.0;
/// Roar scan bbox inflate (Ravager.java:246).
pub(super) const ROAR_BBOX_INFLATE: f64 = 4.0;
/// Leaf-griefing scan bbox inflate (Ravager.java:159).
pub(super) const GRIEF_BBOX_INFLATE: f64 = 0.2;
/// Shield block delay: round(0.25·20) = 5 ticks (Items.java:1759-1761 +
/// LivingEntity.java:3896-3902).
pub(super) const SHIELD_BLOCK_DELAY_TICKS: u64 = 5;
/// The stun coin threshold (Ravager.java:225: `nextDouble() < 0.5`).
pub(super) const STUN_COIN_THRESHOLD: f64 = 0.5;
/// Bounded retry cap for the 50% coin: P(no stun in 12) = 0.5^12 ≈ 2.4e-4.
pub(super) const STUN_RETRY_CAP: u32 = 12;
/// EntityEvent ids: melee broadcast 4 (Ravager.java:331), stun 39 (:228),
/// roar 69 (:262).
pub(super) const ENTITY_EVENT_ATTACK: i8 = 4;
pub(super) const ENTITY_EVENT_STUN: i8 = 39;
pub(super) const ENTITY_EVENT_ROAR: i8 = 69;

/// The ravager scene cell (the wave-1 ILLAGER_CELL family position).
pub(super) const RAVAGER_CELL: [f64; 3] = [10.5, 64.0, 10.5];
/// The blocking op cell: 2.0 east of RAVAGER_CELL — INSIDE the melee reach
/// (≤ 2.0533, header derivation) and the retention band (≤ 32.0); the wall at
/// x = 14 absorbs the knockback-branch impulse (op stays in the roar bbox).
pub(super) const OP_BLOCK: [f64; 3] = [12.5, 64.0, 10.5];
/// The cadence op cell (R5c — resistance fixture, no knockback, no wall).
pub(super) const OP_CADENCE: [f64; 3] = [12.5, 64.0, 10.5];
/// The griefing-scene op cell: 10.0 east — inside FOLLOW_RANGE 32.0, outside
/// the melee reach (the damage-driven target walks the ravager into the wall).
pub(super) const OP_GRIEF: [f64; 3] = [20.5, 64.0, 10.5];
/// NoAI pillager witness (roar: knockback-only — AbstractIllager).
pub(super) const PILLAGER_SOUTH: [f64; 3] = [10.5, 64.0, 13.0];
/// Cow positive control (roar: 6.0 damage + knockback; MAX_HEALTH 10.0 —
/// AbstractCow.java:60 → survives 6.0/9.0).
pub(super) const COW_WEST: [f64; 3] = [7.5, 64.0, 10.5];
/// Armor stand witness (roar predicate matrix — in the predicate when
/// griefing ON → slides north (−z) from the push; excluded when OFF → static;
/// takes NO mob_attack damage either way — tag gate, D7).
pub(super) const STAND_NORTH: [f64; 3] = [10.5, 64.0, 7.5];
/// The knockback-absorbing wall column east of OP_BLOCK (block x = 14,
/// z 9..11, y 64..66 — stone; setblock/fill precondition).
pub(super) const WALL_X: i32 = 14;
/// The leaf-grief rows at x = LEAF_X: **z = 9 AND z = 11** (y 64..66, six
/// blocks — T-W2-15): the chase path drifts (probe: east at z≈10.99 — the
/// bbox z 10.005..11.965 missed the one-sided z=9 band [9,10) by 0.005),
/// and ANY eastbound route through the x = LEAF_X plane overlaps one band
/// (the z=11 band when the route drifts ≥ +0.525 south (+z), the z=9 band
/// when it stays ≤ +0.475 north (−z); a route outside both is a detour >1.5
/// blocks longer and the pathfinder takes the direct one). The scan law is
/// route-independent: the inflate-0.2 box destroys EVERY LeavesBlock in it.
pub(super) const LEAF_X: i32 = 15;

/// The ravager kind id.
pub(super) fn ravager_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("ravager")
}
/// The cow kind id (roar positive control).
pub(super) fn cow_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("cow")
}
/// The armor_stand kind id (roar predicate matrix).
pub(super) fn armor_stand_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("armor_stand")
}
/// The pillager kind id (roar knockback-only witness — AbstractIllager).
pub(super) fn pillager_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("pillager")
}

/// `Cb::EntityEvent` rows for (`id`, `event`): the arrival ticks, in order.
pub(super) fn entity_event_rows(ev: &[Event], id: i32, event: i8) -> Vec<u64> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityEvent { id: i, event: v } if *i == id && *v == event => Some(e.tick),
            _ => None,
        })
        .collect()
}

/// `Cb::DamageEvent` rows for `victim`: (tick, source_type, cause, direct).
pub(super) fn damage_rows(ev: &[Event], victim: i32) -> Vec<(u64, i32, i32, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if *id == victim => Some((e.tick, *source_type, *cause, *direct)),
            _ => None,
        })
        .collect()
}

/// `Cb::UpdateAttributes` rows for (`id`, attribute name): (tick, base).
pub(super) fn attribute_rows(ev: &[Event], id: i32, attr: &str) -> Vec<(u64, f64)> {
    let want = crate::vanilla_likeness::vanilla::attribute(attr);
    let mut out = Vec::new();
    for e in ev {
        if let Cb::UpdateAttributes { id: i, values } = &e.pkt
            && *i == id
        {
            for snap in values {
                if snap.attribute == want {
                    out.push((e.tick, snap.base));
                }
            }
        }
    }
    out
}

/// Block-change rows at `pos`: (tick, state) in arrival order. Covers BOTH
/// `Cb::BlockUpdate` AND `Cb::SectionBlocks` — in the frozen-time harness a
/// block change becomes client-visible only via the stepped tick's
/// SECTION_BLOCKS_UPDATE broadcast (wave-1 reader pattern,
/// edge_ai_goals2_support.rs:422-439; natspawn doc discovery 5).
pub(super) fn block_updates_at(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, i32)> {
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

/// ItemEntity AddEntity rows: (tick, id, pos) — the drop surface.
pub(super) fn items_added(ev: &[Event]) -> Vec<(u64, i32, [f64; 3])> {
    added(ev, crate::vanilla_likeness::vanilla::entity_type("item"))
        .into_iter()
        .map(|(t, i, p, _)| (t, i, p))
        .collect()
}

/// Test-local identity control for the wave-2 constants (the wave-1 self-check
/// above is untouched — its gate evidence cites those bytes).
#[test]
fn edge_tax_illagers_ravager_self_check() {
    // The chain arithmetic (Ravager.java:67-68, :178-196 + the aiStep order):
    // stun T → ROAR sound T+39 (40−1) → roar() T+49 (39 + 20−10) → motion
    // resumes T+60 (40+20); the immobile window is exactly 60 ticks.
    assert_eq!(STUN_ROAR_SOUND_OFFSET, STUN_DURATION - 1);
    assert_eq!(
        ROAR_FIRE_OFFSET,
        STUN_ROAR_SOUND_OFFSET + ROAR_COUNTDOWN - 10
    );
    assert_eq!(MOTION_RESUME_OFFSET, STUN_DURATION + ROAR_COUNTDOWN);
    assert_eq!(IMMOBILE_WINDOW, STUN_DURATION + ROAR_COUNTDOWN);
    assert_eq!(ATTACK_DURATION, 10);
    // The cadence FLOOR law: the cooldown is UNHALVED (Goal.java:48-50 —
    // requiresUpdateEveryTick true), so consecutive hits are >= 20 apart; the
    // 9-tick goal freeze (attackTick 9..1) is the minimum post-hit freeze.
    // (The exact cadence is RNG-gated by the blockedByItem stun coin — see the
    // MELEE_FREEZE note — so only the floor + per-hit immobility are laws.)
    assert!(MELEE_COOLDOWN >= 20);
    assert_eq!(MELEE_COOLDOWN, 20, "the cooldown is UNHALVED");
    assert!(
        MELEE_FREEZE < MELEE_COOLDOWN,
        "the freeze is within the cooldown"
    );
    // The shield block delay: round(0.25·20) = 5 (Items.java:1759-1761).
    assert_eq!(SHIELD_BLOCK_DELAY_TICKS, 5);
    // The coin retry tail: P(no stun in 12) = 0.5^12 < 3e-4 (the bounded
    // retry design invariant — never a single-coin assertion).
    assert!((STUN_COIN_THRESHOLD as f64).powi(STUN_RETRY_CAP as i32) < 3e-4);
    assert_eq!(STUN_COIN_THRESHOLD, 0.5);
    // The entity-event ids are distinct (Ravager.java:331/:228/:262).
    assert_ne!(ENTITY_EVENT_ATTACK, ENTITY_EVENT_STUN);
    assert_ne!(ENTITY_EVENT_STUN, ENTITY_EVENT_ROAR);
    assert_ne!(ENTITY_EVENT_ATTACK, ENTITY_EVENT_ROAR);
    // The mob numbers (Ravager.java:109-111 + AbstractCow.java:60).
    assert_eq!(RAVAGER_MAX_HEALTH, 100.0);
    assert_eq!(RAVAGER_ATTACK_DAMAGE, 12.0);
    assert_eq!(RAVAGER_ATTACK_KNOCKBACK, 1.5);
    assert_eq!(RAVAGER_FOLLOW_RANGE, 32.0);
    assert_eq!(ROAR_DAMAGE, 6.0);
    // The difficulty scaling arithmetic (Player.java:689-700: EASY
    // min(d/2+1, d), NORMAL d, HARD 1.5d) for the roar 6.0 and the melee 12.0.
    assert_eq!((ROAR_DAMAGE / 2.0 + 1.0).min(ROAR_DAMAGE), 4.0f32);
    assert_eq!(ROAR_DAMAGE * 3.0 / 2.0, 9.0f32);
    assert_eq!(
        (RAVAGER_ATTACK_DAMAGE / 2.0 + 1.0).min(RAVAGER_ATTACK_DAMAGE),
        7.0f32
    );
    assert_eq!(RAVAGER_ATTACK_DAMAGE * 3.0 / 2.0, 18.0f32);
    // The melee-reach geometry (Mob.java:117 DEFAULT_ATTACK_REACH =
    // sqrt(2.04) − 0.6; Ravager.java:369-374 deflate 0.05; the op hitbox 0.3):
    // max center distance = 0.975 + (reach − 0.05) + 0.3 ≈ 2.0533 → the block
    // op at 2.0 east is IN reach (margin 0.053 — the ravager pathes in).
    let reach = 2.04f64.sqrt() - 0.6;
    let max_center = 0.975 + (reach - 0.05) + 0.3;
    assert!(max_center > 2.0, "the block op at 2.0 is inside the reach");
    // The retention band (F1, non-vacuous): every op cell is INSIDE
    // (0, FOLLOW_RANGE 32.0] — no triangle bonus in the NBT-summon scenes
    // (SummonCommand.java:39-47 skips finalizeSpawn; Mob.java:1186-1189
    // would only widen the band to < 35.68).
    for op in [OP_BLOCK, OP_CADENCE, OP_GRIEF] {
        let d = (op[0] - RAVAGER_CELL[0]).abs();
        assert!(d > 0.0 && d <= RAVAGER_FOLLOW_RANGE, "op {op:?} in band");
    }
    // The roar bbox (inflate 4.0 over the 0.975 half-extent → 4.975): every
    // bystander and the block op sit INSIDE it (the roar reaches them).
    for c in [PILLAGER_SOUTH, COW_WEST, STAND_NORTH, OP_BLOCK] {
        let d = ((c[0] - RAVAGER_CELL[0]).powi(2) + (c[2] - RAVAGER_CELL[2]).powi(2)).sqrt();
        assert!(
            d <= 0.975 + ROAR_BBOX_INFLATE,
            "bystander {c:?} inside the roar bbox"
        );
    }
    // The bystanders are OUTSIDE the ravager's own bbox (no spawn overlap).
    for c in [PILLAGER_SOUTH, COW_WEST, STAND_NORTH] {
        let d = ((c[0] - RAVAGER_CELL[0]).powi(2) + (c[2] - RAVAGER_CELL[2]).powi(2)).sqrt();
        assert!(d >= 2.5, "bystander {c:?} clear of the ravager bbox");
    }
    // The kind ids are pairwise distinct.
    let kinds = [
        ravager_kind(),
        cow_kind(),
        armor_stand_kind(),
        pillager_kind(),
    ];
    for (i, a) in kinds.iter().enumerate() {
        for (j, b) in kinds.iter().enumerate() {
            if i < j {
                assert_ne!(a, b, "kinds pairwise distinct");
            }
        }
    }
    // The sound ids the wave-2 rows use resolve and differ from each other
    // (SoundEvents.java:1338-1345).
    let stunned = crate::vanilla_likeness::vanilla::sound("entity.ravager.stunned");
    let roar = crate::vanilla_likeness::vanilla::sound("entity.ravager.roar");
    let attack = crate::vanilla_likeness::vanilla::sound("entity.ravager.attack");
    assert_ne!(stunned, roar);
    assert_ne!(stunned, attack);
    assert_ne!(roar, attack);
    // The attribute the immobility windows read resolves.
    let _ = crate::vanilla_likeness::vanilla::attribute("minecraft:movement_speed");
    // The griefing leaf rows reach the scan bbox: the walking ravager's
    // bbox grazes a z = 9 / z = 11 row at x ≈ 14.025 →
    // floor(14.025 + 0.975 + 0.2) = 15 = LEAF_X (T-W2-15 geometry).
    assert_eq!(
        ((14.025f64 + 0.975 + GRIEF_BBOX_INFLATE) as usize) as i32,
        LEAF_X
    );
    // Reader shape guards.
    let _: fn(&[_], i32, i8) -> Vec<u64> = entity_event_rows;
    let _: fn(&[_], i32) -> Vec<(u64, i32, i32, i32)> = damage_rows;
    let _: fn(&[_], i32, &str) -> Vec<(u64, f64)> = attribute_rows;
    let _: fn(&[_], [i32; 3]) -> Vec<(u64, i32)> = block_updates_at;
    let _: fn(&[_]) -> Vec<(u64, i32, [f64; 3])> = items_added;
}

// WAVE 3 — VINDICATOR / PILLAGER + LOOT CLUSTER (R7–R9, R14–R16). ADDITIVE-ONLY
// section: every byte above is the wave-1/wave-2 family artifact (its gate
// evidence cites those bytes); the wave-3 constants/readers/self-check are
// appended below and the wave-3 scenarios live in
// `edge_tax_monsters_pillager_core.rs` / `edge_tax_monsters_vindicator_core.rs`
// / `edge_tax_illager_loot_core.rs`. The uniform mask
// [`require_illager_surface`] (ENT-edge_illager-01) is REUSED UNCHANGED —
// family-level decision (coordinator wave-3 memo header): the pillager
// rows stay masked (pillager STILL absent from the CURRENT 39-kind roster);
// U2 unmasked ONLY R8/R9a (the vindicator IS rostered — mobs.rs :72/:187),
// the pillager twins' SmolMC side still fails at the mask; the vindicator
// twins' roster/health-deviation facts
// (SmolMC health 20.0 replication/mobs.rs vs vanilla 24.0
// Vindicator.java:94 — a DISCREPANCY CANDIDATE recorded in the area doc,
// NEVER a vanilla expectation asserted here) are unchanged.
//
// # Pillager crossbow charge meta (R7) — derivation summary
//
// Chain: Pillager (world/entity/monster/illager/Pillager.java:58) →
// AbstractIllager → raid/Raider → monster/PatrollingMonster → Monster.
// Goals (Pillager.java:70-83): FloatGoal 0; AvoidEntity(Creaking) 1;
// Raider.HoldGroundAttackGoal(10.0F) 2 (:74); RangedCrossbowAttackGoal(1.0,
// 8.0F) 3 (:75). Registration EntityTypes.java:291 (MONSTER,
// canSpawnFarFromPlayer, tracking 8, notInPeaceful). Attributes (:85-87):
// MOVEMENT_SPEED 0.35, MAX_HEALTH 24.0, ATTACK_DAMAGE 5.0, FOLLOW_RANGE 32.0.
// finalizeSpawn (:147-159): MAINHAND CROSSBOW UNCONDITIONAL on a BARE summon
// (no NBT argument → SummonCommand.java:39-47 runs finalizeSpawn); an NBT
// summon SKIPS it (wave-1 D11d) → the R7 scenes MUST summon bare. The 1/300
// spawn enchant (PILLAGER_SPAWN_CROSSBOW provider, :161-172) grants PIERCING 1
// (VanillaEnchantmentProviders.java:27) — it does NOT shorten the charge
// (QUICK_CHARGE is raid-provider-only; re-audit F2) → the interval==25 law's
// bounded re-summon retry is dead-code insurance.
//
// Wire surface: IS_CHARGING_CROSSBOW is the Pillager's first define
// (Raider IS_CELEBRATING 16 is the last of the base chain — Raider.java:72-76;
// AbstractIllager/Pillager chain) → **idx 17**, BOOLEAN, default false
// (Pillager.java:60, :90-93; accessor space continues the ClassTreeIdRegistry
// chain per the wave-1 header). startUsingItem ALSO sets LIVING_ENTITY_FLAGS
// **idx 8** bit 0 (LivingEntity.java:3749; isUsingItem reads bit 1
// :3656-3658) — a second wire observable for the charge window. The
// EntityData ±1 sync-lag sentinel applies to BOTH indices (wave-1 D11a/D16b
// class); sounds are exact (non-EntityData rows).
//
// Charge arithmetic [V, re-verified against unz 2026-12-19]:
// getChargeDuration = floor(modifyCrossbowChargingTime(xbow, user, 1.25F)·20)
// (CrossbowItem.java:240-244); the modifier passes 1.25 through unchanged for
// an unenchanted stack (EnchantmentHelper.java:480-487, clamped ≥ 0) →
// PLAIN crossbow = floor(1.25·20) = **25 ticks**.
// Charge sounds (onUseTick, CrossbowItem.java:202-233): tickPercent =
// elapsed/25; START at ≥ 0.2 → elapsed **5** (:212-217); MIDDLE at ≥ 0.5 →
// elapsed **13** (12/25 = 0.48 < 0.5; 13/25 = 0.52) (:219-224); END on the
// release tick (elapsed **25**, :226-230).
// PROBE CORRECTION (wave-3, 2026-12-19, run-stable): the onUseTick elapsed
// counter LAGS the idx-17 rise row by 1 (percent = (k−1)/25 at T0+k) → the
// OBSERVED offsets from the rise are START T0+6, MIDDLE T0+14, END+fall
// T0+25 (the END rides the release tick — goal pullTime reaches 25 at T0+25;
// the END packet carries source 5 = the mob sound source, pitch
// 1/(r·0.5+1)+0.2 ∈ (0.867, 1.2] — the memo's "(1.2, 2.2]" range was an
// arithmetic slip). The exact micro-ordering of the elapsed lag is [H];
// the offsets are the asserted law.
// Goal state machine (RangedCrossbowAttackGoal.java:107-135): UNCHARGED &&
// !needsToMove → startUsingItem + CHARGING + setChargingCrossbow(true) ⇒ idx
// 17 TRUE at T0; pullTime ≥ 25 at T0+25 → releaseUsingItem (release-path load:
// useOnRelease TRUE CrossbowItem.java:266-268 → onUseTick elapsed 25 →
// tryLoadProjectiles :93-102 → Monster.getProjectile Monster.java:135-144
// draws a fresh ARROW — H7 mechanism resolved, residual empirical probe only)
// + attackDelay = 20 + random.nextInt(20) ∈ [20,39] (:124) + idx 17 FALSE;
// CHARGED decrements every ENTITY tick (requiresUpdateEveryTick TRUE :69-72);
// READY_TO_ATTACK && LOS → performRangedAttack (:132-135) → arrow AddEntity +
// CROSSBOW_SHOOT (index 0 → pitch exactly 1.0, CrossbowItem.java:191-193).
// **LAW: charge-start→shot = 26+d ∈ [46,65]; re-charge cycle = 27+d ∈
// [47,66]** (after the shot the goal is UNCHARGED with attackDelay 0 → the
// next startUsingItem lands the very next tick when LOS && seeTime ≥ 5 &&
// dist ≤ 8 hold). First-charge absolute tick is [H] (acquisition 1/5 roll +
// parity + seeTime ramp + pathing) — windowed, never exact (Q2).
//
// # Vindicator Johnny (R8)
//
// isJohnny is a plain field (Vindicator.java:57, NOT synched); setCustomName
// override (:142-149): a name equal to "Johnny" flips it. VindicatorJohnnyAttackGoal
// (:209-227) is a NearestAttackableTargetGoal<LivingEntity> with the
// `attackable()` predicate, priority 4, canUse = isJohnny && super — a cow is
// targeted ONLY via the Johnny goal (base targets :72-75 = player/villager/
// iron_golem + HurtByTarget). FOLLOW_RANGE 12.0 (:94). NBT summon skips
// finalizeSpawn → no iron axe (irrelevant — the Johnny goal needs none).
// Q1 [H]: the CustomName→isJohnny application path is stock-probed by the
// scenario itself (the cow DamageEvent is the only positive evidence).
//
// # Loot contracts (R9)
//
// unz/data/minecraft/loot_table/entities/vindicator.json: ONE pool, condition
// killed_by_player (:5-7) → minecraft:emerald, set_count uniform(0..1)
// (:13-19) + enchanted_count_increase looting uniform(0..1) (:20-28); NO oak
// log, NO unconditional pool. pillager.json: ONE pool, condition entity_properties
// this type_specific/raider {is_captain: true} (:5-13) → ominous_bottle ×1
// (:16-31, set_ominous_bottle_amplifier uniform 0-4). Captain law: Raider.isCaptain
// = HEAD banner instance && isPatrolLeader (Raider.java:161-167); raid leaders
// satisfy both (Raid.java:574-577 setPatrolLeader + :775-779 setLeader).
// SmolMC vindicator death loot = vec![] (replication/mobs.rs:293-295) — the
// twin must NOT assert emerald; DISCREPANCY candidate alongside health 20.0
// (mobs.rs:157 vs Vindicator.java:94).
// WAVE-3 PROBE CORRECTION (2026-12-19, probes djza082l/8jw27q2j/g5tqorcq):
// the wave-1 VINDICATOR count is an RNG BONUS on top of the base table
// (getPotentialBonusSpawns, Raid.java:797-830 — case 0/2: EASY nextInt(2)
// then nextInt(bonus+1) ⇒ P(0)=3/4; NORMAL fixed 1 ⇒ nextInt(2) ⇒ P(0)=1/2;
// HARD nextInt(3) ⇒ P(0)=1/3; the base table :887 gives VINDICATOR 0 /
// PILLAGER 4 at wav=0), so the raid captain's KIND is drawn per raid (the
// banner rides the vindicator iff one spawned — the edge_raid_waves leader
// test). The BOTTLE law is PILLAGER-CAPTAIN-ONLY: vindicator.json has NO
// bottle pool (probe g5tqorcq: the vindicator captain died + was removed
// with ZERO item rows). The R9b assertion branches on the OBSERVED leader
// kind — vindicator captain ⇒ ZERO bottles either way. RE-AUDIT F7
// RECONCILIATION (the pre-exclusion plan line "pillager captain ⇒ exactly
// one ominous_bottle" was SOURCE-WRONG and is superseded): the shipped
// pool condition is CAPTAIN_WITHOUT_RAID (pillager.json omits has_raid →
// Codec default false, RaiderPredicate.java:14/:16; datagen
// VanillaEntityLoot.java:110) and hasRaid() consults getRaidAt(pos)
// (Raider.java:175) → a raid-scene captain kill yields ZERO bottles —
// exactly vanilla behavior (R9b EXCLUDED; a behavior row remains
// authorable only in a patrol-captain no-raid fixture — future work).
//
// # Vindicator door break (R14)
//
// VindicatorBreakDoorGoal (Vindicator.java:181-207): canUse = hasActiveRaid &&
// random.nextInt(reducedTickDelay(10)=5)==0 && super (:195-200). Base gates:
// BreakDoorGoal.canUse (:34-37) = DoorInteractGoal.canUse && MOB_GRIEFING &&
// valid difficulty && !isOpen. **MAP GAPS (scout): break time clamped to 240**
// (BreakDoorGoal.java:30-32 — the `seconds=6` arg is inert; DEFAULT
// :12) and requiresUpdateEveryTick inherited TRUE from DoorInteractGoal
// (:97-100) → breakTime++ EVERY ENTITY tick → **240 entity ticks**, not 480.
// At breakTime == 240: removeBlock(doorPos, **false**) — NO item drop by law
// (:74-78) + levelEvent 1021 + levelEvent 2001. Observables: destroyBlockProgress
// + levelEvent 1019 (RNG — bound, never count) + BlockUpdate/SectionBlocks
// door→air (wave-2 SectionBlocks reader for frozen-world block changes).
//
// # Celebration meta (R15)
//
// RaiderCelebration (Raider.java:497-539): NO requiresUpdateEveryTick override
// (Goal.java:29-31 default false) → adjustedTickDelay halves: sound
// nextInt(50)==0 (:529-531), jump nextInt(25)==0 (:533-535) PER EXECUTED tick;
// tick() runs only on FULL-PARITY entity ticks (GoalSelector.tick:130;
// Mob.serverAiStep:793-807) → expected intervals ≈ 100/50 ENTITY ticks.
// canUse (:508-513): alive && target == null && raid != null && raid.isLoss().
// start/stop flip IS_CELEBRATING **idx 16** (:515-525). LOSS trigger: Raid.java
// :309-315 (village-center loss + groupsSpawned > 0); arrival precedent
// edge_raid_bossbar.rs:459-478 (deferred-POI window). Per-class sounds:
// VINDICATOR_CELEBRATE (SoundEvents.java:1699) / PILLAGER_CELEBRATE (:1280).
// Geometry: the op must sit OUTSIDE raider FOLLOW_RANGE (vindicator 12.0 /
// pillager 32.0) so target == null holds through LOSS.
//
// # HoldGround shout (R16)
//
// Raider.HoldGroundAttackGoal (Raider.java:541-618): radius 10.0F at both
// registrations (Vindicator.java:70, Pillager.java:74) → hostileRadiusSqr
// 100.0 (:547-550); requiresUpdateEveryTick TRUE (:596-599). canUse (:553-558):
// raid == null && isPatrolling && target != null && !isAggressive &&
// (lastHurtByMob == null || !lastHurtByMob.is(PLAYER)). isPatrolling needs
// NBT {Patrolling:1b} (PatrollingMonster.readAdditionalSaveData :54-60 —
// stock-proven pattern edge_patrol_group.rs:114-119, incl. the OnGround:1b
// settle fix :101-114). start (:560-573): broadcast setTarget to Raiders in
// bbox inflate(8,8,8) (:564, forNonCombat range 8); stop (:575-594): broadcast
// + setAggressive(true) on all nearby AND self (:588/:591). tick (:601-617):
// distSqr > 100 → lookAt + 1/50 ambient (:606-610, RNG — not asserted);
// within → setAggressive(true) self (:611-613). **setAggressive writes MOB_FLAGS
// idx 15 bit 2 (0x04)** (Mob.java:106/:1434-1437, SYNCHED :1448-1449) → the
// companion's flip after the shout is a DIRECT EntityData observable (the map's
// "indirect/weak" verdict superseded — scout §4.3). The damage-driven trigger
// (`by` a NON-player) sidesteps the pillager villager-goal mustSee question
// (Q4) and the lastHurtByMob-is-PLAYER gate (:557).
// ---------------------------------------------------------------------------

/// Plain-crossbow charge duration: floor(1.25·20) = 25 ticks
/// (CrossbowItem.java:240-244 + EnchantmentHelper.java:480-487).
pub(super) const PILLAGER_CHARGE_TICKS: u64 = 25;
/// LOADING_START at T0+6 — the 0.2 threshold on the LAGGED elapsed counter
/// (CrossbowItem.java:212-217 + probe evidence: percent = (k−1)/25 at T0+k,
/// so the first k with percent ≥ 0.2 is k=6; the exact micro-ordering of the
/// elapsed lag is [H] — the wave-3 probe pinned the offsets, run-stable).
pub(super) const CHARGE_SOUND_START_OFFSET: u64 = 6;
/// LOADING_MIDDLE at T0+14 — the 0.5 threshold on the same lagged counter
/// ((14−1)/25 = 0.52 ≥ 0.5; (13−1)/25 = 0.48 < 0.5 — CrossbowItem.java:
/// 219-224 + probe evidence).
pub(super) const CHARGE_SOUND_MIDDLE_OFFSET: u64 = 14;
/// LOADING_END on the release tick (elapsed 25 — CrossbowItem.java:226-230).
pub(super) const CHARGE_SOUND_END_OFFSET: u64 = 25;
/// attackDelay = 20 + random.nextInt(20) ∈ [20,39]
/// (RangedCrossbowAttackGoal.java:124) — window-bounded, never exact.
pub(super) const ATTACK_DELAY_MIN: u64 = 20;
pub(super) const ATTACK_DELAY_MAX: u64 = 39;
/// charge-start→shot window: 26+d ∈ [46,65] ticks (the release tick T0+25 +
/// the CHARGED decrement phase + the READY_TO_ATTACK fire).
pub(super) const SHOT_WINDOW_MIN: u64 = 46;
pub(super) const SHOT_WINDOW_MAX: u64 = 65;
/// re-charge cycle window: 27+d ∈ [47,66] ticks (after the shot the goal is
/// UNCHARGED with attackDelay 0 → the next startUsingItem is the very next
/// tick while LOS && seeTime ≥ 5 && dist ≤ 8 hold).
pub(super) const RECHARGE_CYCLE_MIN: u64 = 47;
pub(super) const RECHARGE_CYCLE_MAX: u64 = 66;
/// The RangedCrossbowAttackGoal attack radius squared: 8.0² = 64.0
/// (RangedCrossbowAttackGoal.java:33; Pillager.java:75 radius 8.0F).
pub(super) const CROSSBOW_ATTACK_RADIUS_SQR: f64 = 64.0;
/// Pillager FOLLOW_RANGE (Pillager.java:86).
pub(super) const PILLAGER_FOLLOW_RANGE: f64 = 32.0;
/// Vindicator FOLLOW_RANGE (Vindicator.java:94).
pub(super) const VINDICATOR_FOLLOW_RANGE: f64 = 12.0;
/// HoldGround hostile radius squared: 10.0² = 100.0 (Raider.java:547-550;
/// both registrations 10.0F — Vindicator.java:70, Pillager.java:74).
pub(super) const HOLD_GROUND_RADIUS_SQR: f64 = 100.0;
/// HoldGround start/stop broadcast bbox inflate (Raider.java:564).
pub(super) const SHOUT_BBOX_INFLATE: f64 = 8.0;
/// Pillager IS_CHARGING_CROSSBOW wire index (first Pillager define; Raider
/// IS_CELEBRATING 16 is the base-chain last — Raider.java:72-76;
/// Pillager.java:60/:90-93 BOOLEAN default false).
pub(super) const IDX_CHARGING_CROSSBOW: u8 = 17;
/// Raider IS_CELEBRATING wire index (Raider.java:48, defined :72-76; BOOLEAN
/// default false; the celebration flip start/stop — Raider.java:515-525).
pub(super) const IDX_CELEBRATING: u8 = 16;
/// LivingEntity LIVING_ENTITY_FLAGS index (bit 0 = using-item —
/// LivingEntity.java:3749/:3656-3658).
pub(super) const IDX_LIVING_FLAGS: u8 = 8;
/// Mob MOB_FLAGS index (bit 2 = aggressive — Mob.java:106/:1434-1437,
/// SYNCHED :1448-1449).
pub(super) const IDX_MOB_FLAGS: u8 = 15;
/// MOB_FLAGS aggressive bit (bit 2 — Mob.java:106).
pub(super) const MOB_FLAG_AGGRESSIVE: u8 = 0x04;
/// LIVING_ENTITY_FLAGS using-item bit (bit 0 — LivingEntity.java:3749).
pub(super) const LIVING_FLAG_USING_ITEM: u8 = 0x01;
/// The clamped door break time: max(240, doorBreakTime) — the `seconds=6`
/// constructor arg is inert (BreakDoorGoal.java:30-32, DEFAULT :12).
pub(super) const DOOR_BREAK_TIME: u64 = 240;
/// EntityData ±1 sync-lag sentinel allowance (wave-1 D11a/D16b class).
pub(super) const SYNC_SENTINEL: u64 = 1;

/// The vindicator kind id.
pub(super) fn vindicator_kind() -> i32 {
    crate::vanilla_likeness::vanilla::entity_type("vindicator")
}

/// `Cb::EntityData` rows for (`id`, `idx`): (tick, value) in arrival order.
pub(super) fn entity_data_rows(ev: &[Event], id: i32, idx: u8) -> Vec<(u64, MetaValue)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id: i, values } if *i == id => values
                .iter()
                .find(|(k, _)| *k == idx)
                .map(|(_, v)| (e.tick, v.clone())),
            _ => None,
        })
        .collect()
}

/// Test-local identity control for the wave-3 constants (the wave-1 and
/// wave-2 self-checks above are untouched — their gate evidence cites those
/// bytes).
#[test]
fn edge_tax_illagers_wave3_self_check() {
    // The charge arithmetic: floor(1.25·20) = 25 (CrossbowItem.java:240-244
    // + EnchantmentHelper.java:480-487 pass-through for an unenchanted stack).
    assert_eq!((1.25f32 * 20.0f32).floor() as u64, PILLAGER_CHARGE_TICKS);
    assert_eq!(PILLAGER_CHARGE_TICKS, 25);
    // The sound offsets: the onUseTick elapsed counter LAGS the idx-17 rise
    // row by 1 (probe-pinned, run-stable: percent = (k−1)/25 at T0+k) →
    // START at the first k with (k−1)/25 ≥ 0.2 → k=6; MIDDLE at the first
    // k with (k−1)/25 ≥ 0.5 → k=14; END at the release tick (25 — the goal
    // pullTime reaches 25 at T0+25; the END rides the release path).
    assert_eq!(CHARGE_SOUND_START_OFFSET, 6);
    assert!(((CHARGE_SOUND_START_OFFSET - 1) as f32 / PILLAGER_CHARGE_TICKS as f32) >= 0.2);
    assert!(((CHARGE_SOUND_START_OFFSET - 2) as f32 / PILLAGER_CHARGE_TICKS as f32) < 0.2);
    assert_eq!(CHARGE_SOUND_MIDDLE_OFFSET, 14);
    assert!(
        ((CHARGE_SOUND_MIDDLE_OFFSET - 1) as f32 / PILLAGER_CHARGE_TICKS as f32) >= 0.5
            && ((CHARGE_SOUND_MIDDLE_OFFSET - 2) as f32 / PILLAGER_CHARGE_TICKS as f32) < 0.5
    );
    assert_eq!(CHARGE_SOUND_END_OFFSET, PILLAGER_CHARGE_TICKS);
    // The window arithmetic: shot = 26+d ∈ [46,65]; re-charge = 27+d ∈ [47,66].
    assert_eq!(
        SHOT_WINDOW_MIN,
        PILLAGER_CHARGE_TICKS + 1 + ATTACK_DELAY_MIN
    );
    assert_eq!(
        SHOT_WINDOW_MAX,
        PILLAGER_CHARGE_TICKS + 1 + ATTACK_DELAY_MAX
    );
    assert_eq!(RECHARGE_CYCLE_MIN, SHOT_WINDOW_MIN + 1);
    assert_eq!(RECHARGE_CYCLE_MAX, SHOT_WINDOW_MAX + 1);
    assert_eq!(ATTACK_DELAY_MIN, 20);
    assert_eq!(ATTACK_DELAY_MAX, 39);
    // The geometry constants (Raider.java:547-550/:564; Pillager.java:75).
    assert_eq!(HOLD_GROUND_RADIUS_SQR, 100.0);
    assert_eq!(CROSSBOW_ATTACK_RADIUS_SQR, 64.0);
    assert_eq!(SHOUT_BBOX_INFLATE, 8.0);
    // The follow ranges (Pillager.java:86 = 32.0; Vindicator.java:94 = 12.0).
    assert_eq!(PILLAGER_FOLLOW_RANGE, 32.0);
    assert_eq!(VINDICATOR_FOLLOW_RANGE, 12.0);
    // The wire indices are pairwise distinct and the flag bits are distinct
    // within their bytes (Raider.java:72-76; Pillager.java:60; Mob.java:106;
    // LivingEntity.java:3749).
    assert_ne!(IDX_CHARGING_CROSSBOW, IDX_CELEBRATING);
    assert_ne!(IDX_CHARGING_CROSSBOW, IDX_MOB_FLAGS);
    assert_ne!(IDX_CELEBRATING, IDX_MOB_FLAGS);
    assert_ne!(IDX_CHARGING_CROSSBOW, IDX_LIVING_FLAGS);
    assert_eq!(MOB_FLAG_AGGRESSIVE, 1 << 2);
    assert_eq!(LIVING_FLAG_USING_ITEM, 1 << 0);
    // The door break clamp (BreakDoorGoal.java:12/:30-32): the constructor
    // `seconds=6` arg is inert — max(240, 6·20) = 240.
    assert_eq!(DOOR_BREAK_TIME, 240);
    assert_eq!(DOOR_BREAK_TIME.max(6 * 20), 240);
    // The sync sentinel (wave-1 D11a/D16b class).
    assert_eq!(SYNC_SENTINEL, 1);
    // The kind ids resolve and are distinct from the wave-2 ones.
    assert_ne!(vindicator_kind(), pillager_kind());
    assert_ne!(vindicator_kind(), ravager_kind());
    // The sound ids the wave-3 rows use resolve and are pairwise distinct
    // (SoundEvents.java:1699 vindicator celebrate, :1280 pillager celebrate,
    // :480-487 crossbow loading/shoot).
    let vc = crate::vanilla_likeness::vanilla::sound("entity.vindicator.celebrate");
    let pc = crate::vanilla_likeness::vanilla::sound("entity.pillager.celebrate");
    let ls = crate::vanilla_likeness::vanilla::sound("item.crossbow.loading_start");
    let lm = crate::vanilla_likeness::vanilla::sound("item.crossbow.loading_middle");
    let le = crate::vanilla_likeness::vanilla::sound("item.crossbow.loading_end");
    let sh = crate::vanilla_likeness::vanilla::sound("item.crossbow.shoot");
    let all = [vc, pc, ls, lm, le, sh];
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate() {
            if i < j {
                assert_ne!(a, b, "wave-3 sound ids pairwise distinct");
            }
        }
    }
    // Reader shape guard.
    let _: fn(&[_], i32, u8) -> Vec<(u64, MetaValue)> = entity_data_rows;
}
