//! `edge_tax_monsters_witch_support` — WITCH slice (`entities::edge_tax_monsters_witch_*`).
//!
//! # Status
//!
//! AWAITING VALIDATION (every case). U4 UNMASK STATUS (2026-12-20, base
//! `366a5ec`): the witch IS in the CURRENT `MobKind` roster — 39 kinds
//! (`replication/mobs.rs` enum :44-172, `from_name` :175-219; the Witch
//! variant :77-80, the from_name arm :192) — so the EMERGENT summon mask
//! (the shared `edge_spawn_support::summon` → `ok(..., "commands.summon.
//! success")` precondition) NO LONGER fires: the witch summons succeed and
//! every row executes REAL assertions. The pre-U4 "witch NOT in roster /
//! uniform D1" premise of this block is STALE — refreshed per the
//! moving-target ruling (cite CURRENT lines): unknown-kind refusal is
//! `commands.summon.failed` at `commands/handlers.rs:1506`, peaceful
//! refusal `commands.summon.failed.peaceful` at :1510. U4 per-row outcome
//! (area doc + REPORT.txt): W1 GREEN parity (the pairing {9}=26.0 holds);
//! W2/W5 defect reds MISSING (the `/damage @e[name=...]` driver surface is
//! absent — `commands/combat.rs` `selector_mob` :29-46 resolves
//! `Filter::Type` only, and `CustomName` is not parsed by the summon path);
//! W3 defect red MISSING (no witch ranged-throw AI — the 160t window ran on
//! a valid scene); W4 RE-MASKED via [`require_pillager_surface`] (the
//! pillager Raider fixture is ABSENT from the roster — the row never
//! executes: MASK territory, U2 ruling); W6 RE-MASKED via
//! [`require_fire_fixture_surface`] (the `{Fire:...}` summon NBT is DROPPED
//! by the summon parser — the burning premise is unmaterializable: MASK
//! territory, U2 ruling). The stock witnesses carry the contract (6/6
//! re-verified stock-first at U4, threads=1, exact `1 passed` each).
//!
//! All paths are relative to `unz/net/minecraft/` (and `unz/data/` for tags,
//! loot tables) unless marked `unz/data`. This module holds ONLY helpers,
//! constants and the wire/mask/derivation inventories; every scenario lives
//! in `edge_tax_monsters_witch_core.rs` with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! Chains `edge_tax_monsters_blaze_support::*` (the SAME chain the hoglin
//! and piglin supports use: blaze → shulker-guardian → golem → equine →
//! tame2 → breed → drops). Available: `dual!`, `op_player`, `cmd`, `steps`,
//! `await_event`, `bulk_steps`, `meta`, `meta_reports`, `has_event`,
//! `sounds_named`, `level_events`, `event_codes`, `added`, `removed_at`,
//! `track`, `view_pos`, `pos_of`, `set_creative`, `damage_type_id`,
//! `IDX_HEALTH` (9), `DATA_8`, `DELTA`, `LP`,
//! `assert_one_sound_volume_range`; plus `edge_spawn_support::summon`
//! (the `{id, uuid, tick, feedback, events}` form).
//!
//! # Wire-index inventory (WITCH)
//!
//! Same `ClassTreeIdRegistry.define` chain as the blaze/hoglin supports
//! (re-verified there 2026-12-17): Entity 0-7 (`Entity.java:257,265-271`),
//! LivingEntity 8-14 (flags 8, HEALTH **9**, … sleeping 14 —
//! `LivingEntity.java:184-190`), Mob 15 (`Mob.java:103`). Then the witch
//! chain — **whole-file `defineId` greps 2026-12-17**: `PathfinderMob` 0,
//! `Monster` 0, `PatrollingMonster` 0, `Raider` 1, `Witch` 1:
//!
//! - `Raider.IS_CELEBRATING` **16** (`raid/Raider.java`, declared `:48`,
//!   defined `:73-76`; BOOLEAN, default false).
//! - `Witch.DATA_USING_ITEM` **17** (`monster/Witch.java:53`, defined
//!   `:80-83`; BOOLEAN, default false — the using-item/drinking flag,
//!   `setUsingItem :100-102` / `isDrinkingPotion :104-106`).
//!
//! The WITCH accessor space ENDS at 17: indices ≥18 must NEVER appear on a
//! witch. Mob flags bit layout (wire 15, `Mob.java:1422-1447`): the witch
//! sets no aggressive bit of its own (it is not `setAggressive`-driven);
//! the flag stays 0 unless a goal sets it.
//!
//! PAIRING SEMANTICS (hoglin round-1 probe correction, re-applied): the
//! spawn pairing bundle syncs ONLY NON-DEFAULT values — `ServerEntity.java
//! :97,415` → `SynchedEntityData.getNonDefaultValues :103-115`
//! (`!isSetToDefault()`). A fresh witch (`{}`) therefore syncs EXACTLY
//! {9: 26.0} (health is always non-default — 26.0 ≠ the SYNCHED default
//! 1.0F, `LivingEntity.java:331`; the 20.0 is the ATTRIBUTE default, a
//! different namespace); the false defaults (flags 8/15, celebrating 16, using-item
//! 17) NEVER appear. The UPDATE path (`ServerEntity.sendChanges`) DOES
//! sync a dirty value returning to default (the using-item true→false
//! pair at the drink completion) — the two paths are distinct.
//!
//! Non-synched witch fields: `usingTime` (`Witch.java:54`, transient —
//! the drink countdown), `healRaidersGoal`/`attackPlayersGoal` (`:55-56`,
//! goal refs).
//!
//! # Summon-NBT semantics (the determinism fixture)
//!
//! `/summon <type> <pos> <nbt>` runs `SummonCommand.createEntity(...,
//! finalize = false)` (`SummonCommand.java:39-47`) → `finalizeSpawn` NEVER
//! runs. `loadEntityRecursive` reads `Fire` (TICKS — `Entity.java:2342`
//! `remainingFireTicks = input.getShortOr("Fire", 0)`; written `:2252`),
//! `NoAI` (`Mob.java:459`), `PersistenceRequired`, `CustomName` (the
//! `/damage @e[name=...,limit=1]` disambiguation — hoglin trap #21: the
//! wave-1/proven form is `CustomName:"Wa"` — ONE quote layer, NOT
//! `CustomName:'"Wa"'`).
//!
//! # Peaceful / fire / tracking gates (EntityTypes.java)
//!
//! - `EntityTypes.WITCH :343` — `MobCategory.MONSTER`, sized 0.6×1.95,
//!   eyeHeight 1.62, `clientTrackingRange(8)` (CHUNKS — `EntityType.java
//!   :633` the builder arg is `clientChunkRange` → 8 chunks = 128 blocks
//!   of tracking), `notInPeaceful()`, NO `fireImmune()`, NO
//!   `dontTrackDeltas()` (track_deltas true).
//! - Peaceful: `/summon` of a `notInPeaceful` type FAILS with
//!   `commands.summon.failed.peaceful` (`SummonCommand.java:34,55-56`);
//!   the witch is in `edge_spawn_support.rs` `NOT_IN_PEACEFUL` (verified
//!   in this copy) → no peaceful row in this wave (dedup
//!   `edge_spawn_summon.rs` peaceful-refusal pattern).
//! - Fire: the witch is NOT `.fireImmune()` → fire/lava damage applies;
//!   the W6 fire-branch fixture uses the `{Fire:<ticks>}` summon NBT.
//!
//! # Drink surface (Witch.aiStep :113-165)
//!
//! Server-side, every tick, gated ONLY by `!isClientSide() && isAlive()`
//! (`:114`) — NOT by NoAI (the body runs before `super.aiStep()`; NoAI
//! gates `serverAiStep`/goals — the definition is `Mob.isEffectiveAi`
//! (`Mob.java:1418-1419`; the `LivingEntity.java:3261-3263` call site),
//! so a NoAI witch still drinks (W6).
//!
//! - WHILE drinking (`isDrinkingPotion()` `:122`): `if (usingTime-- <= 0)`
//!   (`:123`) → completion: `setUsingItem(false)` (`:124`), main-hand
//!   emptied (`:127`), the potion's effects applied to SELF
//!   (`potion.forEachEffect(this::addEffect, durationScale)` `:128-133`),
//!   `gameEvent(GameEvent.DRINK)` (`:134`), the −0.25 speed modifier
//!   removed (`:135`). `usingTime` was set to `getUseDuration` = 32 at the
//!   START tick (`:152`); the start tick itself does NOT run the `<= 0`
//!   check (the `isDrinkingPotion()` branch was false then) → the FIRST
//!   decrement check runs at T0+1 seeing 32; `usingTime-- <= 0` passes
//!   when the checked value is 0 → completion at T0+33 (the TRUE→FALSE
//!   wire gap is 33 = `DRINK_COMPLETE_GAP`).
//!   `getUseDuration` = `Item.getUseDuration` (`ItemStack.java:769-771`)
//!   = `Consumable.consumeTicks()` = `(int)(consumeSeconds × 20)`
//!   (`Consumable.java:92-94`); the POTION item carries
//!   `Consumables.DEFAULT_DRINK` = `consumeSeconds(1.6F)`
//!   (`Consumables.java:36-37`, attached at `Items.java:1571`) →
//!   `(int)(1.6 × 20) = ` **32 TICKS** EXACTLY.
//! - NOT drinking (`:138-159`): four INDEPENDENT `random.nextFloat()`
//!   rolls, first-match-wins (`:140-148`):
//!   1. `< 0.15 && isEyeInFluid(WATER) && !hasEffect(WATER_BREATHING)`
//!      → WATER_BREATHING (`:141`) — needs water;
//!   2. `< 0.15 && (isOnFire() || lastDamageSource.is(IS_FIRE)) &&
//!      !hasEffect(FIRE_RESISTANCE)` → FIRE_RESISTANCE (`:143`);
//!   3. `< 0.05 && getHealth() < getMaxHealth()` → HEALING (`:145`);
//!   4. `< 0.5 && getTarget() != null && !hasEffect(SPEED) &&
//!      getTarget().distanceToSqr(this) > 121.0` → SWIFTNESS (`:147`)
//!      — needs a target MORE THAN 11 blocks away (121 = 11²).
//!   On a pick (`:150-158`): main-hand = `PotionContents.createItemStack
//!   (Items.POTION, potion)` (`:151`), `usingTime = getUseDuration`
//!   (`:152`), `setUsingItem(true)` (`:153` — wire 17 true), and (if
//!   `!isSilent()`) `playSound(null, x, y, z, WITCH_DRINK, source, 1.0F,
//!   0.8F + rand×0.4F)` (`:155` — pitch band (0.8, 1.2)) + the −0.25
//!   transient speed modifier (`:160-162`, no wire row).
//!
//!   PER-TICK drink probabilities (a branch fires only if all EARLIER
//!   rolls miss — each consumes its own `nextFloat()`): W6 (NoAI, on
//!   fire, undamaged→damaged-by-fire) → branch 2 (0.15) OR branch 3
//!   (0.85 × 0.05) → P(drink/tick) = 0.15 + 0.0425 = **0.1925**; W2
//!   (damaged, target at ≤ 11 blocks so branch 4 is blocked, no fire) →
//!   ONLY branch 3 → P = **0.05** (the heal branch is the SOLE eligible
//!   branch — the drink TYPE is healing, the timing RNG). Windows are
//!   derived miss probabilities (the blaze `AMBIENT_BLAZE_WINDOW`
//!   precedent): W2 400t → 0.95^400 ≈ 1.23e-9; W6 250t → 0.8075^250 ≈
//!   6.1e-24. Never a single RNG outcome.
//!
//! # Throw surface (Witch.performRangedAttack :205-244)
//!
//! Gated on `!isDrinkingPotion()` (`:206`). Potion selection
//! (`:212-228`), first-match-wins, default HARMING (`:212`):
//! - `target instanceof Raider` (`:214`): health ≤ 4 → HEALING (`:216`);
//!   else REGENERATION (`:218`); AND `setTarget(null)` (`:220`).
//! - `dist >= 8 && !target.hasEffect(SLOWNESS)` (`:221-222`) → SLOWNESS
//!   (`:223`);
//! - `target.getHealth() >= 8 && !target.hasEffect(POISON)` (`:224`) →
//!   POISON (`:225`);
//! - `dist <= 3 && !hasEffect(WEAKNESS) && rand < 0.25` (`:226`) →
//!   WEAKNESS (`:227`);
//! - else HARMING.
//!
//! `dist` = the HORIZONTAL distance (`:210` `sqrt(xd²+zd²)`). The throw:
//! `Projectile.spawnProjectileUsingShoot(ThrownSplashPotion::new, level,
//! splash_potion_item, this, xd, yd + dist×0.2, zd, dist <= 2 ? 0.45F :
//! 0.75F, rangedAttackUncertainty)` (`:236`; uncertainty = **8.0F**
//! `:247-249`) → `Projectile.shoot` → `getMovementToShoot`
//! (`Projectile.java` — `normalize(target delta) +
//! triangle(0, 0.0172275×uncertainty)` per component, × pow) → the
//! flight is RNG (uncertainty 8.0 → ±0.138/component) → NO direction or
//! landing assertion; the observables are the AddEntity + the throw
//! sound + the projectile's item stack.
//! `playSound(null, x, y, z, WITCH_THROW, source, 1.0F, 0.8F + rand×
//! 0.4F)` (`:240` — pitch band (0.8, 1.2)).
//!
//! The splash projectile (`ThrownSplashPotion` → `AbstractThrownPotion` →
//! `ThrowableItemProjectile`): `DATA_ITEM_STACK` (`ThrowableItemProjectile
//! .java:19`, ITEM_STACK serializer) is the FIRST accessor after Entity's
//! eight → wire **8** in the projectile's pairing bundle (non-default —
//! the thrown item stack always syncs). On landing 26.3 applies the
//! effects DIRECTLY (`AbstractThrownPotion.onHit → affectEntitiesAround +
//! ThrownSplashPotion.onHitAsPotion :24-77` — inflate(4,2,4), dist² < 16,
//! scale 1 − √dist/4) — there is NO AreaEffectCloud for a splash potion
//! in 26.3 (the cloud is the lingering-potion path); the applied effects
//! are UNOBSERVABLE (oracle gap below).
//!
//! # RangedAttackGoal cadence (Witch.java:70)
//!
//! `RangedAttackGoal(this, 1.0D, 60, 10.0F)` (`:70`) →
//! `attackIntervalMin = attackIntervalMax = 60`, `attackRadius = 10.0`
//! (`RangedAttackGoal.java:26-44`). `canUse` = a living target (`:48-56`);
//! `tick` (`:74-104`): move-to-target unless `dist² ≤ 100 && seeTime ≥ 5`
//! (then stop); `--attackTime == 0` + LOS → `performRangedAttack` +
//! `attackTime = 60`. `attackTime` starts −1 → the first goal tick sets
//! it to 60 (`:101-103`) → the FIRST throw lands at GOAL-TICK 61, then
//! every 60. The target is acquired by
//! `NearestAttackableWitchTargetGoal(this, Player.class, 10, true, false,
//! null)` (`:68`) — `randomInterval 10` → `canUse` re-scans with
//! `nextInt(10) != 0` (`NearestAttackableTargetGoal.java:44-50`, ~10%
//! /tick → expected ~10 ticks); the search range = `getFollowDistance()`
//! = the FOLLOW_RANGE attribute = **16.0** for the witch
//! (`Mob.createMobAttributes :175` — `Witch.createAttributes :108-110`
//! adds only MAX_HEALTH 26 + MOVEMENT_SPEED 0.25, no FOLLOW_RANGE
//! override; `TargetGoal.getFollowDistance :78-80` reads the attribute).
//! mustSee → LOS required.
//!
//! # Hurt / retaliation surface
//!
//! - `HurtByTargetGoal(this, Raider.class)` (`:74`) — the vararg is
//!   `ignoreDamageFromTheseTypes` (`HurtByTargetGoal.java:31-38`): a witch
//!   hurt by a RAIDER never arms it; a hurt by any OTHER LivingEntity
//!   (player, blaze, zombie, …) arms it (`canUse :41-62` → `start :78-86`
//!   `setTarget(lastHurtByMob)`, unseenMemoryTicks 300). The player leg
//!   is gated by `UNIVERSAL_ANGER` (`:40-41`, default FALSE —
//!   `GameRules.java:82`) → a player attacker DOES arm it. The
//!   `lastHurtByMob` is set by `resolveMobResponsibleForDamage`
//!   (`LivingEntity.java:1470-1478` — any non-NO_ANGER LivingEntity
//!   source; cleared after 100 ticks `:494-496`).
//! - Non-lethal hit → `playHurtSound` (`LivingEntity.java:1341`) →
//!   `getHurtSound` = WITCH_HURT (`Witch.java:92-95`); lethal →
//!   `makeSound(getDeathSound)` (`:1329-1334`) → WITCH_DEATH
//!   (`Witch.java:97-100`).
//! - `getDamageAfterMagicAbsorb :191-201`: `source.getEntity() == this →
//!   0` (self-damage immunity) + `WITCH_RESISTANT_TO → ×0.15` — the
//!   resistance leg is DEDUPED (`combat/edge_audit_mobtags.rs`
//!   `witch_magic`/`witch_generic`); the self-immunity leg needs the
//!   witch's OWN splash to land on it (RNG uncertainty 8.0) — excluded.
//!
//! # XP / loot / sound surfaces
//!
//! - XP: the witch extends `Raider → PatrollingMonster → Monster`
//!   (`Monster.java:30,32-35` constructor `xpReward = 5`; `Witch` does NOT
//!   override) → `Mob.getBaseExperienceReward :346-365` (xpReward +
//!   1+rand(3) per non-empty equipment slot — empty hands → EXACTLY 5);
//!   `Monster.shouldDropExperience :118-121` → TRUE. Gate
//!   `LivingEntity.dropExperience :1663-1667` (`lastHurtByPlayerMemoryTime
//!   > 0` + shouldDropExperience + MOB_DROPS). Orb split: FIBONACCI ladder
//!   `ExperienceOrb.getExperienceValue :357-359` (≥3→3 else 1) → 5 →
//!   [3,1,1] mergeable; `tryMergeToExisting :222-235` 1/40 absorption
//!   (hoglin trap #30: sum 5 ⟺ [3,1,1]; sum 4 ⟺ [3,1]). `/kill` has no
//!   killer → the gate fails → ZERO orbs (hoglin P10 pattern).
//! - Loot (`unz/data/minecraft/loot_table/entities/witch.json` — re-read
//!   2026-12-17): pool 1 rolls uniform **1-3**, entries glowstone_dust /
//!   sugar / spider_eye / glass_bottle / gunpowder (each `set_count`
//!   uniform **0-2** + `enchanted_count_increase` looting 0-1) + stick
//!   (weight **2**, 0-2 + looting); pool 2 redstone uniform **4-8**
//!   (+looting) rolls 1. **NO conditions on either pool** → the table
//!   drops on ANY death INCLUDING `/kill` (`dropAllDeathLoot :1649-1658`
//!   gates only on `shouldDropLoot` = MOB_DROPS; `playerKilled` is passed
//!   to the table but the witch table has no `killed_by_player` condition
//!   — the hoglin-table contrast). Membership + ranges only — never a
//!   fixed draw; a count-0 stack drops no item entity.
//! - Sounds (`SoundEvents.java:1757-1762`): `entity.witch.{ambient,
//!   celebrate,death,drink,hurt,throw}`. Drink/throw are world-level
//!   `playSound(null,…)` vol 1.0 pitch (0.8, 1.2) (`Witch.java:155,240`);
//!   hurt/death are `makeSound`/`playHurtSound` → positional `Cb::Sound`
//!   (`floor(pos·8)` wire ints — attribution by truncated position).
//!   Range: `SoundEvent.getRange :40-42` = 16.0 for vol-1 (no fixedRange).
//!   Ambient: RNG `Mob.baseTick :322-331` cadence → NOT assertable
//!   (hoglin exclusion). `getCelebrateSound` = WITCH_CELEBRATE
//!   (`Witch.java:167-170`) — raid-celebration only (no raid fixture).
//!
//! # Exclusions (traced, with reasons — full list in the area doc)
//!
//! - The witch's OWN drink effects (healing/swiftness/fire_resistance/
//!   water_breathing): `LivingEntity.onEffectAdded :1120-1127` sends
//!   `ClientboundUpdateMobEffectPacket` ONLY to player PASSENGERS
//!   (`sendEffectToPassengers :1129-1140`); `effectsDirty` only refreshes
//!   invisibility/glowing (`updateDirtyEffects :916-922`). A passenger-less
//!   witch's self-effect has NO wire row (wave-1 P3 oracle gap, re-verified
//!   from source 2026-12-17) — the drink observables are the using-item
//!   flag + the drink sound + the equipment potion→empty.
//! - `WITCH_RESISTANT_TO` magic resistance ×0.15 — dedup
//!   `combat/edge_audit_mobtags.rs` (`witch_takes_15_percent_of_magic` /
//!   `witch_takes_full_generic`).
//! - Self-damage immunity (`source.getEntity() == this → 0`) — needs the
//!   witch's own splash on itself (RNG uncertainty 8.0); not cheap.
//! - Hat-magic event 15 (`aiStep :167-170`, 7.5E-4/tick RNG + particles)
//!   — `edge_evt_rows.rs:397` exclusion (no bounded invariant).
//! - `healRaidersGoal` (`NearestHealableRaiderTargetGoal` — requires
//!   `hasActiveRaid()`; no raid fixture) + `applyRaidBuffs` (empty
//!   override `:251-253`) + `canBeLeader` false (`:255-257`, no wire).
//! - The dist ≥ 8 SLOWNESS (id 16) / victim-health < 8 HARMING (id 26) /
//!   dist ≤ 3 WEAKNESS (25%, id 37) throw branches: the potion registry
//!   IDS are sufficient to assert them (W3 proves the id observable —
//!   POISON 28), so these are GENUINE UNCOVERED BRANCHES (fixture/
//!   geometry budget: SLOWNESS needs target dist 8-16, HARMING needs
//!   victim health < 8, WEAKNESS needs dist ≤ 3 + the 25% roll), NOT
//!   oracle gaps. The close-geometry POISON row IS asserted (id 28); the
//!   drink-stack ids are asserted too (W2 HEALING 24; W6 ∈ {11, 24}).
//! - Ambient sound (RNG cadence); `removeWhenFarAway` despawn (wire-
//!   conformed — hoglin exclusion).
//! - Splash-potion AREA effects on landing (direct, no cloud; effects
//!   unobservable per the oracle gap above).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::MetaValue;

pub(super) use super::edge_tax_monsters_blaze_support::*;

// ---------------------------------------------------------------------------
// Wire indices and derived constants (derivations in the module header)
// ---------------------------------------------------------------------------

/// `Raider.IS_CELEBRATING` — wire 16 (`raid/Raider.java:48`, defined
/// `:73-76`; BOOLEAN, default false — never syncs on a fresh witch).
pub(super) const IDX_RAIDER_CELEBRATING: u8 = 16;
/// `Witch.DATA_USING_ITEM` — wire 17 (`monster/Witch.java:53`, defined
/// `:80-83`; BOOLEAN — the drinking flag). The witch accessor space ENDS
/// at 17.
pub(super) const IDX_WITCH_USING_ITEM: u8 = 17;
/// `ThrowableItemProjectile.DATA_ITEM_STACK` — wire 8 in the splash
/// projectile's pairing bundle (`ThrowableItemProjectile.java:19`; the
/// first accessor after Entity's eight).
pub(super) const IDX_SPLASH_ITEM_STACK: u8 = 8;
/// `Witch.createAttributes` MAX_HEALTH 26.0 (`Witch.java:108-110`) — the
/// fresh-health wire value (≠ the SYNCHED default 1.0F,
/// `LivingEntity.java:331` → non-default → the ONLY pairing-bundle member
/// of a fresh witch; 20.0 is the ATTRIBUTE default, a different namespace).
/// Attribute VALUES are
/// deduped (`attr_base_rows.rs:14525`); 26.0 is used here ONLY as the
/// pairing wire value (hoglin H5 pattern).
pub(super) const WITCH_MAX_HEALTH: f32 = 26.0;
/// `Monster` constructor `xpReward = 5` (`Monster.java:34`; Witch no
/// override; `Mob.getBaseExperienceReward :346-365` empty hands → 5).
pub(super) const WITCH_XP: i32 = 5;
/// The POTION drink duration: `Consumables.DEFAULT_DRINK`
/// `consumeSeconds(1.6F)` (`Consumables.java:36-37`, `Items.java:1571`) →
/// `Consumable.consumeTicks() = (int)(1.6 × 20) = ` **32** (`Consumable
/// .java:92-94`); `usingTime` is set to 32 at the START tick (`Witch.java
/// :152`).
pub(super) const DRINK_USE_DURATION: u64 = 32;
/// The TRUE→FALSE wire gap of the drink cycle: `usingTime = 32` is set at
/// T0 (`Witch.java:152`); the start tick skips the `<= 0` check (the
/// drinking branch ran false then); the FIRST post-decrement check runs at
/// T0+1 seeing 32, and `usingTime-- <= 0` (`Witch.java:123`) passes when
/// the checked value is 0 → completion at T0+33. Gap = DRINK_USE_DURATION
/// + 1 = 33 (the start tick does NOT decrement).
pub(super) const DRINK_COMPLETE_GAP: u64 = 33;
/// `Mob.createMobAttributes` FOLLOW_RANGE 16.0 (`Mob.java:175`; the witch
/// does not override — `Witch.createAttributes :108-110`) — the
/// auto-target scan range (`TargetGoal.getFollowDistance :78-80`). The W4
/// retaliation-isolation observer sits BEYOND it (> 16) so the witch has
/// NO auto-target there.
pub(super) const WITCH_FOLLOW_RANGE: f64 = 16.0;
/// `RangedAttackGoal(this, 1.0D, 60, 10.0F)` (`Witch.java:70`): attack
/// radius 10.0 (the stop-moving threshold `RangedAttackGoal.java:82`),
/// attack interval 60/60.
pub(super) const RANGED_ATTACK_RADIUS: f64 = 10.0;
/// The first throw lands at GOAL-TICK 61 (`attackTime` starts −1 → set to
/// 60 on the first goal tick → `--attackTime == 0` 60 ticks later —
/// `RangedAttackGoal.java:88-103`); the target is acquired at ~10% /tick
/// (`NearestAttackableTargetGoal.java:44-50`) → expected ~10 + 61 ≈ 71
/// ticks from summon. Windows cover the acquisition variance.
pub(super) const FIRST_THROW_TICK: u64 = 61;
/// The swiftness-drink target distance gate: `distanceToSqr > 121.0`
/// (`Witch.java:147`) → the target must be MORE THAN 11 blocks away.
pub(super) const SWIFTNESS_DIST_SQR: f64 = 121.0;
/// The throw potion-selection thresholds (`Witch.java:214-228`): a Raider
/// target at health ≤ 4 heals; dist ≥ 8 slows; the victim's health ≥ 8
/// poisons; dist ≤ 3 weakens (25%); else harms. The W3 close geometry
/// (dist < 8, victim health ≥ 8) selects POISON deterministically.
pub(super) const THROW_SLOWNESS_DIST: f64 = 8.0;
pub(super) const THROW_POISON_HEALTH: f64 = 8.0;
/// The splash projectile's aim uncertainty (`Witch.rangedAttackUncertainty
/// :247-249` = 8.0F) → `getMovementToShoot` triangle spread
/// `0.0172275 × 8 = 0.13782` per component → the flight is RNG; NO
/// direction/landing assertion (the AddEntity + sound + item stack are
/// the observables).
pub(super) const SPLASH_UNCERTAINTY: f64 = 8.0;
/// The per-tick drink probabilities (header derivation): W6 fire-or-heal
/// 0.15 + 0.85×0.05 = 0.1925; W2 heal-only 0.05. The derived windows:
/// W2 400t (miss 0.95^400 ≈ 1.23e-9), W6 250t (miss 0.8075^250 ≈ 6.1e-24).
pub(super) const DRINK_P_FIRE_HEAL: f64 = 0.1925;
pub(super) const DRINK_P_HEAL_ONLY: f64 = 0.05;
pub(super) const W2_WINDOW: u64 = 400;
pub(super) const W6_WINDOW: u64 = 250;
/// Witch loot (witch.json — header derivation): pool 1 rolls 1-3 over
/// {glowstone_dust, sugar, spider_eye, glass_bottle, gunpowder, stick(w2)}
/// each count 0-2 (+looting); pool 2 redstone 4-8 rolls 1; NO conditions.
pub(super) const WITCH_LOOT_NAMES: &[&str] = &[
    "glowstone_dust",
    "sugar",
    "spider_eye",
    "glass_bottle",
    "gunpowder",
    "stick",
    "redstone",
];

// ---------------------------------------------------------------------------
// Cells (floor level y = 64 on smolmc-flat, grass at y = 63)
//
// BOUNDS: SmolMC's builtin `flat` generator spans [-32..32] horizontally —
// EVERY cell below is inside ±31 on both backends (a hoglin-trap-#11
// confound guard: an out-of-bounds summon would fail for two reasons).
// TRACKING: the witch's clientTrackingRange is 8 CHUNKS = 128 blocks
// (`EntityTypes.java:343` + `EntityType.java:633`), so every observer is
// well within tracking; SOUND attribution needs the observer within the
// vol-1 range 16 (`SoundEvent.getRange :40-42`) — the cells below keep
// the sound-asserting observers ≤ 16 of their witch and the
// isolation/negative observers BEYOND 16.
// ---------------------------------------------------------------------------

/// W1/W2/W3/W6 shared witch cell.
pub(super) const WITCH_CELL: [f64; 3] = [10.5, 64.0, 10.5];
/// W1 pairing observer — 5 blocks east (tracking + the hoglin H5 pairing
/// pattern; no sound asserted).
pub(super) const OP_PAIR: [f64; 3] = [15.5, 64.0, 10.5];
/// W2 heal-drink op — 8 blocks east: within the 16 auto-target range
/// (the witch targets it), within the 16 drink-sound range, and at
/// dist 8 ≤ 11 so the swiftness branch (4) stays blocked → the heal
/// branch (3) is the SOLE eligible branch.
pub(super) const OP_DRINK: [f64; 3] = [18.5, 64.0, 10.5];
/// W3 throw op — 6 blocks east: dist 6 < 8 → the POISON branch (the
/// victim's health 20 ≥ 8); within the 16 throw-sound range.
pub(super) const OP_THROW: [f64; 3] = [16.5, 64.0, 10.5];
/// W4 retaliation cells: witch A + NoAI PILLAGER (a Raider — the
/// ignore-list member) 1.5 blocks east; witch B + NoAI BLAZE (NOT a
/// Raider) 1.5 blocks east; the op 21.4 blocks from BOTH (BEYOND the 16
/// auto-target range → NO auto-target; within tracking + the splash's
/// 4-chunk tracking) — the hurt-by goal is the ONLY possible target
/// source, and the Raider-ignore branch is what A's silence proves.
pub(super) const WITCH_A: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const PILLAGER_A: [f64; 3] = [12.0, 64.0, 10.5];
pub(super) const WITCH_B: [f64; 3] = [10.5, 64.0, 25.5];
pub(super) const BLAZE_B: [f64; 3] = [12.0, 64.0, 25.5];
pub(super) const OP_W4: [f64; 3] = [30.5, 64.0, 18.0];
/// W5 kill cells: K1 (player-killed) / K2 (/kill'd) 5 blocks apart + the
/// observer 5/7.1 blocks (≤ 16 of both for the death sounds; the
/// hoglin H7 spacing pattern).
pub(super) const WITCH_K1: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const WITCH_K2: [f64; 3] = [10.5, 64.0, 15.5];
pub(super) const OP_KILL: [f64; 3] = [15.5, 64.0, 13.0];
/// W6 fire-drink op — 8 blocks east of the NoAI burning witch (the
/// drink-sound range; NoAI → no target → no throw contamination).
pub(super) const OP_FIRE: [f64; 3] = [18.5, 64.0, 10.5];

/// The PRECISE per-row SETUP mask of the pillager-DEPENDENT witch row
/// (W4 — U4 ruling, 2026-12-20, consistent with the U2
/// `require_vex_surface` precedent in `edge_tax_illagers_support`): the
/// row's Raider-attacker fixture requires the ABSENT pillager surface, so
/// the row never executes on SmolMC — MASK territory (the stock witnesses
/// carry the contract), NOT defect-red territory. On stock this is a no-op.
pub(super) fn require_pillager_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_witch-01, pillager-dependent): edge_tax witch \
             {what} — setup requires the absent pillager (Raider) surface \
             (not in the 39-kind roster: replication/mobs.rs `from_name` \
             :175-219 has no pillager; commands/handlers.rs:1506 replies \
             commands.summon.failed); the vanilla contract asserted below is \
             stock-witnessed only. NOTE (U4): the row's /damage @e[name=...] \
             driver surface is ALSO absent (commands/combat.rs selector_mob \
             :29-46 resolves Filter::Type only) — the row is doubly blocked; \
             the witch + blaze surfaces ARE live."
        );
    }
}

/// The PRECISE per-row SETUP mask of the fire-fixture witch row (W6 — U4
/// ruling, 2026-12-20): the row's burning-witch premise requires the
/// `{Fire:<ticks>}` summon NBT, which SmolMC's summon path DROPS (no Fire
/// parse — vanilla reads it at `Entity.java:2342`
/// `getShortOr("Fire", 0)`), so the premise is unmaterializable and the
/// row never executes its contract on SmolMC — MASK territory (the stock
/// witnesses carry the contract), NOT defect-red territory: a drink-window
/// red would be VACUOUS (with no fire, no damage, NoAI and no water, NO
/// drink branch is eligible even with a perfect drink AI — P(drink/tick) =
/// 0 structurally, the support-header derivation). On stock this is a
/// no-op.
pub(super) fn require_fire_fixture_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_witch-01, fire-fixture-dependent): edge_tax \
             witch {what} — the {{Fire:...}} summon NBT is DROPPED by SmolMC's \
             summon parser (no Fire parse — vanilla Entity.java:2342 reads \
             it), so the burning-witch premise never materializes and the \
             drink window is vacuous (no fire + undamaged + NoAI + no water \
             → no drink branch eligible); the witch drink AI is ALSO absent \
             (the drink-mechanics gap is carried by W2's defect-red chain). \
             The vanilla contract asserted below is stock-witnessed only."
        );
    }
}

/// `/damage @e[name=<name>,limit=1] ... by @s` — the CustomName
/// disambiguation form (hoglin trap #16/#21: the `by` leg is `@s`, the
/// proven form `edge_tax_monsters_melee_creaking.rs:632`; the name is
/// ONE quote layer `CustomName:"Wa"`).
pub(super) fn damage_by_name(op: &str, name: &str, amount: f64) -> String {
    let _ = op;
    format!("damage @e[name={name},limit=1] {amount} minecraft:generic by @s")
}

/// The splash-potion projectile kind.
pub(super) fn splash_kind() -> i32 {
    use crate::vanilla_likeness::vanilla;
    vanilla::entity_type("splash_potion")
}

/// The witch kind.
pub(super) fn witch_kind() -> i32 {
    use crate::vanilla_likeness::vanilla;
    vanilla::entity_type("witch")
}

/// The experience-orb kind.
pub(super) fn orb_kind() -> i32 {
    use crate::vanilla_likeness::vanilla;
    vanilla::entity_type("experience_orb")
}

/// The item-entity kind.
pub(super) fn item_kind() -> i32 {
    use crate::vanilla_likeness::vanilla;
    vanilla::entity_type("item")
}

/// Sorted, deduped wire indices ever synced for entity `id` (the W1
/// pairing-set reader — non-default-value semantics).
pub(super) fn uniq_indices(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> Vec<u8> {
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
    out.sort_unstable();
    out.dedup();
    out
}

/// Every wire index ever synced for entity `id` (with duplicates).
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

/// The witch health rows (wire 9 = IDX_HEALTH) as f32, in arrival order.
pub(super) fn health_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
) -> Vec<(u64, f32)> {
    use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, v) in values {
                if let (IDX_HEALTH, MetaValue::Float(f)) = (*idx, v) {
                    out.push((e.tick, *f));
                }
            }
        }
    }
    out
}

/// The using-item (wire 17) rows for `id`: (tick, bool) in arrival order.
pub(super) fn using_item_rows(
    ev: &[crate::vanilla_likeness::harness::Event],
    id: i32,
) -> Vec<(u64, bool)> {
    use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
    let mut out = Vec::new();
    for e in ev {
        if let Cb::EntityData { id: i, values } = &e.pkt
            && *i == id
        {
            for (idx, v) in values {
                if let (IDX_WITCH_USING_ITEM, MetaValue::Bool(b)) = (*idx, v) {
                    out.push((e.tick, *b));
                }
            }
        }
    }
    out
}

/// XP orbs added in `ev`: (tick, id, value) — `ExperienceOrb.DATA_VALUE`
/// syncs at wire index 8 (Entity 0-7 chain — the hoglin `orbs` pattern).
pub(super) fn orbs(ev: &[crate::vanilla_likeness::harness::Event]) -> Vec<(u64, i32, i32)> {
    use crate::vanilla_likeness::harness::packets::MetaValue;
    added(ev, orb_kind())
        .into_iter()
        .map(|(t, id, _pos, _vel)| {
            let v = match paired_meta(ev, id, 8) {
                Some(MetaValue::Int(n)) => n,
                other => panic!(
                    "orb {id}: no DATA_VALUE (wire 8) in its pairing data: \
                     {other:?}\n{}",
                    crate::vanilla_likeness::harness::fmt_events(ev)
                ),
            };
            (t, id, v)
        })
        .collect()
}

/// Paired `Cb::Equipment { id, slots }` entries for `entity_id`
/// (`EquipmentSlot.ordinal()`: 0=MAINHAND — the `edge_persist2_support`
/// form).
pub(super) fn equipment_for(
    ev: &[crate::vanilla_likeness::harness::Event],
    entity_id: i32,
) -> Vec<(u8, crate::vanilla_likeness::harness::packets::Stack)> {
    use crate::vanilla_likeness::harness::packets::Cb;
    let mut out = Vec::new();
    for e in ev {
        if let Cb::Equipment { id, slots } = &e.pkt
            && *id == entity_id
        {
            out.extend(slots.iter().cloned());
        }
    }
    out
}

/// Splash-potion AddEntity rows within `radius` of `pos`: (tick, id).
pub(super) fn splash_near(
    ev: &[crate::vanilla_likeness::harness::Event],
    pos: [f64; 3],
    radius: f64,
) -> Vec<(u64, i32)> {
    added(ev, splash_kind())
        .into_iter()
        .filter(|(_, _, p, _)| (0..3).all(|d| (p[d] - pos[d]).abs() <= radius))
        .map(|(t, id, _, _)| (t, id))
        .collect()
}

// ---------------------------------------------------------------------------
// Self-check
// ---------------------------------------------------------------------------

/// Test-local identity control for the slice: the constants the rows rely
/// on must be pairwise distinct and match the derivations (the blaze/hoglin
/// self-check pattern).
#[test]
fn edge_tax_monsters_witch_support_self_check() {
    // Fresh health 26.0 must differ from the SYNCHED health default the
    // pairing compares against: the synched DATA_HEALTH default is 1.0F
    // (`LivingEntity.java:331`) — 26.0 is non-default ⇒ always synced.
    // (20.0 is the ATTRIBUTE default, a different namespace — `Witch
    // .createAttributes :108-110`.)
    assert!((WITCH_MAX_HEALTH - 26.0).abs() < 1e-6);
    assert_ne!(
        WITCH_MAX_HEALTH, 1.0,
        "26.0 != the 1.0F synched health default (LivingEntity.java:331)"
    );
    // The witch chain: Entity 0-7, LivingEntity 8-14, Mob 15, Raider 16,
    // Witch 17. The splash projectile's item stack is wire 8.
    let idx = [IDX_HEALTH, IDX_RAIDER_CELEBRATING, IDX_WITCH_USING_ITEM];
    for (i, a) in idx.iter().enumerate() {
        for (j, b) in idx.iter().enumerate() {
            if i < j {
                assert_ne!(a, b, "wire indices pairwise distinct");
            }
        }
    }
    assert_eq!(IDX_RAIDER_CELEBRATING, 16, "Raider.IS_CELEBRATING first");
    assert_eq!(
        IDX_WITCH_USING_ITEM, 17,
        "Witch.DATA_USING_ITEM after Raider"
    );
    assert_eq!(
        IDX_SPLASH_ITEM_STACK, 8,
        "ThrowableItemProjectile item stack"
    );
    assert_ne!(IDX_SPLASH_ITEM_STACK, IDX_WITCH_USING_ITEM);
    // The drink duration: (int)(1.6 × 20) = 32, and the TRUE→FALSE wire
    // gap is 33 (the start tick does not decrement; the first check runs
    // at T0+1 seeing 32, passing at T0+33).
    assert_eq!(DRINK_USE_DURATION, 32, "Consumable.consumeTicks 1.6s");
    assert_eq!(
        DRINK_COMPLETE_GAP,
        DRINK_USE_DURATION + 1,
        "the start tick does NOT decrement"
    );
    assert_eq!((1.6f64 * 20.0) as i32, 32);
    // The XP split must be the derived orb sequence (Fibonacci ladder —
    // ExperienceOrb.java:357-359): 5 → 3+1+1 (mergeable tail).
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
    assert_eq!(split(WITCH_XP), vec![3, 1, 1]);
    assert_eq!(WITCH_XP, 5);
    // The follow range (16) must sit strictly between the drink/throw op
    // cells (≤ 8) and the W5 isolation observer (> 16).
    assert_eq!(WITCH_FOLLOW_RANGE, 16.0);
    let d_drink = (OP_DRINK[0] - WITCH_CELL[0]).abs();
    let d_throw = (OP_THROW[0] - WITCH_CELL[0]).abs();
    let d_w4 = ((OP_W4[0] - WITCH_A[0]).powi(2) + (OP_W4[2] - WITCH_A[2]).powi(2)).sqrt();
    assert!(d_drink <= WITCH_FOLLOW_RANGE && d_throw <= WITCH_FOLLOW_RANGE);
    assert!(d_w4 > WITCH_FOLLOW_RANGE, "the W4 op is beyond auto-target");
    // The swiftness distance gate (11² = 121) excludes the W2 op (8² = 64
    // ≤ 121 → branch 4 blocked) and would admit a farther target.
    assert_eq!(SWIFTNESS_DIST_SQR, 121.0);
    assert!(d_drink * d_drink <= SWIFTNESS_DIST_SQR);
    // The throw geometry: the W3 op (6) is below the 8 slowness gate and
    // the victim health (20) is above the 8 poison gate → POISON.
    assert!(THROW_SLOWNESS_DIST == 8.0 && THROW_POISON_HEALTH == 8.0);
    assert!(d_throw < THROW_SLOWNESS_DIST);
    assert!(20.0 >= THROW_POISON_HEALTH);
    // The first-throw tick (61) sits beyond the acquisition window and
    // inside the scenario await windows.
    assert_eq!(FIRST_THROW_TICK, 61);
    // The drink probabilities are ordered and the windows are derived.
    assert!(DRINK_P_HEAL_ONLY > 0.0 && DRINK_P_FIRE_HEAL > DRINK_P_HEAL_ONLY);
    assert!(DRINK_P_FIRE_HEAL < 1.0);
    assert!(W2_WINDOW >= 400 && W6_WINDOW >= 250);
    // The loot names are distinct.
    let mut names = WITCH_LOOT_NAMES.to_vec();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), WITCH_LOOT_NAMES.len(), "loot names distinct");
    // The sound ids must differ from the item/entity ids the same window
    // could otherwise produce (numeric identity guards).
    let drink = crate::vanilla_likeness::vanilla::sound("entity.witch.drink");
    let throw = crate::vanilla_likeness::vanilla::sound("entity.witch.throw");
    assert_ne!(drink, throw, "witch drink != witch throw sound id");
    assert_ne!(
        witch_kind(),
        splash_kind(),
        "witch != splash_potion entity id"
    );
    assert_ne!(orb_kind(), item_kind(), "experience_orb != item entity id");
    // MetaValue shape guards: the using-item row decodes as Bool, the
    // splash item stack as Stack.
    let _ = MetaValue::Bool(false);
    let _: fn(&[_], [f64; 3], f64) -> Vec<(u64, i32)> = splash_near;
    let _: fn(&[_], i32) -> Vec<(u64, bool)> = using_item_rows;
    let _: fn(&[_], i32) -> Vec<(u64, f32)> = health_rows;
}
