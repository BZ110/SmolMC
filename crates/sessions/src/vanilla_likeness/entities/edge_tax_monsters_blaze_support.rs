//! `edge_tax_monsters_blaze` support — the BLAZE slice
//! (`entities::edge_tax_monsters_blaze_*`).
//! Status: AWAITING VALIDATION (every case; the stock witnesses carry the
//! contract). UNMASKED 2026-12-20 (U5 wave): the blaze IS summonable on
//! SmolMC (39-kind roster — see the retired-mask note below); the former
//! emergent summon mask is gone and every row executes its real assertions.
//!
//! All paths are relative to `unz/net/minecraft/` (and `unz/data/` for tags,
//! damage types and loot tables) unless marked `unz/data`. This module holds
//! ONLY helpers, constants and the wire/mask/RNG inventories; every scenario
//! lives in `edge_tax_monsters_blaze_core.rs` with its own
//! VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reuse (established cross-slice chain)
//!
//! This module chains `edge_tax_monsters_ranged_shulker_guardian_support::*`,
//! which chains `edge_tax_golem_support::*`, which chains
//! `edge_tax_equine_support::*` → `edge_tame2_support::*` →
//! `edge_breed_support::*` → `edge_drops_support::*` (the same chain the
//! other tax families use). Available from the chain: `dual!` (one SmolMC
//! test + one `#[ignore]`d stock witness per scenario), `op_player`, `cmd`,
//! `steps`, `await_event`, `await_event_bulk`, `bulk_steps`, `meta`,
//! `meta_reports`, `meta_bool`, `meta_byte`, `meta_int`, `meta_float`,
//! `byte_reports`, `int_reports`, `direction_reports`, `sounds_named`,
//! `level_events`, `event_codes`, `has_event`, `added`, `removed_at`,
//! `track`, `view_pos`, `pos_of`, `set_creative`, `damage_type_id`,
//! `AMBIENT_FIRST_MAX_TICKS` (1001 — NOT used by this slice; the blaze rows
//! use the derived `AMBIENT_BLAZE_WINDOW` instead), `IDX_HEALTH` (9),
//! `DATA_8`, `DELTA`, `LP`. Scenario files import `edge_spawn_support::summon`
//! directly (the `{id, uuid, tick, feedback, events}` form the tax files use).
//!
//! # Wire-index inventory (BLAZE)
//!
//! `SynchedEntityData.defineId` (`network/syncher/SynchedEntityData.java
//! :31,41-53`) assigns the wire id through `ClassTreeIdRegistry.define`
//! (`util/ClassTreeIdRegistry.java:37-43`): `id = lastId(class chain) + 1`,
//! cached per DEFINING class; the order inside one class is the STATIC FIELD
//! DECLARATION order (JLS class-initialization order), not the order of the
//! `defineSynchedData` method body. The chain inventory (re-verified from
//! source 2026-12-16, matching the `edge_tax_monsters_ranged_shulker_guardian`
//! / `edge_tax_golem_support` / `edge_tax_monsters_ranged_enderman_support`
//! inventories): Entity 0-7 (`Entity.java:257,265-271` — SHARED_FLAGS 0,
//! AIR_SUPPLY 1, CUSTOM_NAME 2, CUSTOM_NAME_VISIBLE 3, SILENT **4**,
//! NO_GRAVITY 5, POSE 6, TICKS_FROZEN 7), LivingEntity 8-14 (flags 8, HEALTH
//! **9**, particles 10, ambience 11, arrow 12, stinger 13, sleeping 14 —
//! `LivingEntity.java:184-190`), Mob 15 (`Mob.java:103,308-310`, the single
//! `DATA_MOB_FLAGS_ID`). `PathfinderMob` and `Monster` define NO synched data
//! (whole-file greps: `defineId` count 0 in `world/entity/PathfinderMob.java`
//! and `world/entity/monster/Monster.java`).
//!
//! BLAZE — `Blaze.defineSynchedData` (`world/entity/monster/Blaze.java
//! :61-64`) defines exactly one accessor after the Mob chain, declared at
//! `:34`:
//!
//! - `DATA_FLAGS_ID` **16** — BYTE (`Blaze.java:34`,
//!   `EntityDataSerializers.BYTE`; the harness decodes it as
//!   `MetaValue::Byte(i8)`). Charged is bit 0: `isCharged` `:135-137`
//!   `(flags & 1) != 0`; `setCharged` `:139-149` sets/clears bit 0 only
//!   (`flags | 1` / `flags &= -2`). Default `(byte) 0` (`:63`) → a fresh
//!   summon syncs NOTHING at 16 (pairing syncs non-default values only,
//!   `ServerEntity.java:97,340-341`); the charged=true/false wire rows come
//!   only from the attack goal (`Blaze.java:222,228`) or goal stop (`:177`).
//!
//! The stock witnesses of this slice observe 16 directly (charged 1 and 0),
//! so each run doubles as the live index probe (the shulker-slice pattern);
//! a mismatch fails the stock witness, never this inventory.
//!
//! # SmolMC mask inventory — RETIRED (U5 unmask, 2026-12-20 @ 1f246bd)
//!
//! The former uniform D1 mask ("SmolMC cannot create a blaze at all") is
//! STALE and RETIRED. Current facts (re-verified at pin 1f246bd):
//!
//! - Roster = **39 kinds**: `replication/mobs.rs` enum `:44-172`,
//!   `from_name` `:175-219`; `"blaze" => Some(Self::Blaze)` `:208` and the
//!   `Blaze` variant `:148-149` ARE present. `is_hostile` includes Blaze
//!   `:459`, `fire_immune` includes Blaze `:478`.
//! - `/summon minecraft:blaze ...` → `commands/handlers.rs` `summon()`
//!   `:1482`: `summoned()` `:1284` covers bare projectiles (small_fireball
//!   `:1306`, wither_skull `:1313` — combat-lane s16; NOT used by any blaze
//!   row setup), then `MobKind::from_name` resolves `blaze` → the summon
//!   SUCCEEDS with `commands.summon.success` `:1535`. (Unknown-kind refusal
//!   is now `:1506`; peaceful `:1510` — n/a, difficulty is normal here.)
//! - Control API: `lib.rs` `spawn_mob` `:1471` / `spawn_mob_configured`
//!   `:1495` / `spawn_mob_inner` `:1546` resolve via `MobKind::from_name`.
//! - Summon NBT: `mob_nbt_from_snbt` `handlers.rs:1026-1050` parses
//!   Owner/UUID/NoAI/NoGravity/health/CreeperFlags; `Silent`/
//!   `PersistenceRequired` are DROPPED (relevant to S1's silent control).
//!
//! Consequence: the emergent mask was the shared `summon` helper's
//! `commands.summon.success` precondition (`edge_spawn_support.rs:455` →
//! `ok()` `:353`). With the blaze rostered, the precondition PASSES and every
//! row executes its real assertions. The rows are NO LONGER masked-red; any
//! SmolMC red is now a GENUINE defect red (the blaze goal/mechanics —
//! attack goal, fireball volley, hover, slow-fall damping, water
//! sensitivity, loot/XP, ambient — are absent from production at this pin),
//! and the stock witnesses carry the contract. Zero assertion was weakened.
//!
//! ## S5 re-mask (ENT-edge_blaze-01, U5 setup-blocked ruling)
//!
//! S5 (slow-fall damping) is the ONE row that stays setup-blocked on SmolMC
//! after the unmask. Its pure-fall design parks the observer at `OP_FALL` 60
//! blocks out (outside FOLLOW_RANGE 48 → the blaze has NO target: no hover,
//! no volley — the control S4 needs). The harness fixture pins
//! `view_distance = 3` (`harness/mod.rs:517-523`), so the entity tracker
//! (`replication.rs` `tracks_entity` = `min(MOB_TRACKING_CHUNKS*16,
//! view*16)` = 48) never replicates a blaze 60 blocks away — the `summon`
//! AddEntity never pairs and the row never executes a behavioral assertion.
//! This is a harness-fixture limit (INFRA), NOT a production tracking defect
//! (at `view_distance >= 4` SmolMC's `MOB_TRACKING_CHUNKS = 10` covers 60).
//! Stock runs the vanilla default `view-distance=10` (replicates at 60), so
//! the stock witness carries the contract. Per the U2 ruling (setup-blocked
//! rows are mask territory) the SmolMC side is re-masked via
//! [`require_blaze_fall_tracking_window`]; the S5 assertions are untouched.
//! The other 7 rows are genuine defect reds (no mask — see the area doc).
//!
//! # RNG surfaces and the asserted invariants
//!
//! - `BlazeAttackGoal` fireball direction (`Blaze.java:239`:
//!   `triangle(xd, 2.297·sqd)` per x/z component, `sqd = sqrt(sqrt(d²))·0.5`
//!   `:232`; `RandomSource.triangle` `util/RandomSource.java:62-64`:
//!   `mean + spread·(nextDouble() - nextDouble())` → component offset in
//!   `(-2.297·sqd, +2.297·sqd)`) — NO direction assertion anywhere in this
//!   slice; the fireball rows assert COUNT, spawn position, tick cadence and
//!   the level-event pairing only (the aim-noise non-determinism note of
//!   `entities/edge_proj_smolmc.rs:366-371` applies: blaze aim noise cannot
//!   deterministically hit a player).
//! - `customServerAiStep` hover offset (`Blaze.java:113-116`: every 100
//!   ticks `allowedHeightOffset = random.triangle(0.5D, 6.891D)` — open
//!   interval `(-6.391, 7.391)` from the `triangle` bound above). The S4
//!   geometry keeps the observer's eye line ABOVE `blazeEyeY + 7.391` for the
//!   whole window for ANY draw (derivation in the row doc), so the hover
//!   branch fires every tick deterministically GIVEN the target; the asserted
//!   vy band is the deterministic fixed point of the hover+gravity recursion.
//! - `Mob.baseTick` ambient sound (`Mob.java:322-331`:
//!   `random.nextInt(1000) < ambientSoundTime++`, `ambientSoundTime` starts 0
//!   (`:128`), reset to `-getAmbientSoundInterval()` = -80 (`:341-343`,
//!   interval `:313-315`) on play AND on hurt (`:336-338`)`: the first ambient
//!   of a fresh entity is guaranteed by tick 1001 (at value 1000,
//!   `nextInt(1000) < 1000` always true — the `AMBIENT_FIRST_MAX_TICKS`
//!   derivation). The blaze ambient row uses the derived
//!   `AMBIENT_BLAZE_WINDOW` = 300: from tick 1 the miss probability is
//!   `Π (1 - t/1000)` for t = 1..300 ≈ `exp(-45.15)` ≈ 2.7e-20 — disclosed
//!   as a probabilistic guarantee, not an exact-tick bound (the shulker slice
//!   used the 1001/1010 form; 300 is strictly stronger per tick and cheaper).
//! - Loot (`unz/data/minecraft/loot_table/entities/blaze.json`): one pool,
//!   condition `minecraft:killed_by_player`, rolls 1, single entry
//!   `minecraft:blaze_rod` with `set_count uniform(0,1)` +
//!   `enchanted_count_increase` (looting 0 here → +0) → rod stack is
//!   EXACTLY 1 when the uniform draw is 1 and NOTHING when it is 0 (a count
//!   0 stack drops no item entity) — p = 1/2 each; the row constrains every
//!   OBSERVED stack to 1 and asserts the `killed_by_player` gate negatively
//!   via `/kill`, never claiming the sampled outcome. The static table
//!   inventory already lives in `entities/edge_loot2_rows.rs` ("entities/
//!   blaze" row) — this slice adds the RUNTIME drop behavior only.
//! - XP (`Blaze.java:42` `xpReward = 10`, overriding `Monster.java:34`'s 5;
//!   `Monster.shouldDropExperience` `:121-123` true): player kill →
//!   `LivingEntity.dropExperience` (`:1663-1667`: `lastHurtByPlayerMemoryTime
//!   > 0` + `shouldDropExperience` + MOB_DROPS) → `ExperienceOrb.award(level,
//!   pos, 10)` → `awardWithDirection` (`ExperienceOrb.java:210-220`) splits
//!   DETERMINISTICALLY via `getExperienceValue` (`:357-359`):
//!   `getExperienceValue(10) = 7` (10 ≥ 7, < 17), then
//!   `getExperienceValue(3) = 3` (3 ≥ 3, < 7) → EXACTLY two orbs, values 7
//!   then 3 (no merge target exists at the kill position — fresh orbs are the
//!   only entities there; `tryMergeToExisting` `:222-235` needs a pre-existing
//!   orb inside a 1×1×1 box). Orb motion is RNG (`ExperienceOrb.java:56-63`)
//!   — positions never asserted. `/kill` has no killer → the
//!   `dropExperience` gate fails (`lastHurtByPlayerMemoryTime == 0`) AND the
//!   `killed_by_player` pool condition fails → no rod, no orbs.
//! - Fireball impact on the op (S2/S4): the volley aims at the op with the
//!   triangle spread above; a hit deals 5.0 fireball damage + 4 fire ticks
//!   (`SmallFireball.onHitEntity` — pinned by
//!   `combat/edge_mobcfg_hostiles.rs::blaze_small_fireball_easy`, dedup).
//!   Those rows put the op in CREATIVE (`set_creative`) so impact cannot
//!   perturb asserted state (creative ≠ the `invulnerable` ABILITY, so
//!   targeting/canBeSeenAsEnemy still hold — `Player.isInvulnerable` reads
//!   the ability flag, not the game mode).
//!
//! # Exclusions (traced, with reasons)
//!
//! - Blaze attributes 6.0 attack / 0.23 speed / 48 follow range / 10 xp:
//!   existing coverage `entities/attr_base_rows.rs` (blaze row `:1238-1365`)
//!   + `entities/attributes_matrix.rs` (`pairing_blaze`,
//!   `fire_immune_blaze_takes_no_lava_damage`) — deduplicated.
//! - Blaze synched-metadata SPEC row (tracking range 8, update interval 3,
//!   MONSTER): `entities/edge_sync2_rows.rs:207-218` — deduplicated.
//! - Blaze-owned small-fireball DAMAGE contract (16.5 EASY + 4 fire ticks):
//!   `combat/edge_mobcfg_hostiles.rs::blaze_small_fireball_easy` (stock-
//!   verified) — deduplicated; this slice asserts only the volley's
//!   AddEntity/level-event/wire-flag surfaces, never the impact.
//! - Snowball-vs-blaze 3 damage (`entity instanceof Blaze ? 3 : 0`):
//!   `entities/projectiles_deep.rs:391-430` (SmolMC fixture-masked twin) —
//!   deduplicated.
//! - `BLAZE_BURN` sound (`Blaze.java:93-95`), LARGE_SMOKE particles
//!   (`:97-99`), `getLightLevelDependentMagicValue` (`:82-84`) and the
//!   `isOnFire()` visual mapping (`:131-133`): ALL client-side-gated
//!   (`isClientSide()` branch `:92` / rendering) — `unz/` has no client
//!   package; not assertable by rule (AGENT_BRIEF ground rules).
//! - `BLAZE_SHOOT` (`SoundEvents.java:203`): NO server-side caller in the
//!   blaze path — the ranged branch uses `levelEvent(1018)`
//!   (`Blaze.java:235` = `LevelEvent.SOUND_BLAZE_FIREBALL`,
//!   `world/level/block/LevelEvent.java:20`), not the sound; the sound's
//!   callers are the ghast/fire-charge item paths (out of slice).
//! - `HurtByTargetGoal.setAlertOthers` (`Blaze.java:52`): needs ≥2 blazes to
//!   observe alert propagation — no blaze row in this slice asserts
//!   inter-mob alerting (the single-blaze rows would only prove the negative
//!   vacuously).
//! - `MoveTowardsRestrictionGoal` (`Blaze.java:48`): needs a restriction
//!   point set by spawn mechanics (patrol/home) — no deterministic command
//!   surface in this slice.
//! - Pathfinding maluses (`Blaze.java:38-41`: WATER -1.0, LAVA 8.0,
//!   FIRE_IN_NEIGHBOR/FIRE 0.0): navigation-internal costs with no wire
//!   surface (attribute modifiers have no on-change sync — shulker-slice
//!   trap 4 applies).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::MetaValue;

pub(super) use super::edge_tax_monsters_ranged_shulker_guardian_support::*;

/// S5 setup mask (ENT-edge_blaze-01, U5 re-mask ruling). The slow-fall row
/// parks the observer at `OP_FALL` 60 blocks out — REQUIRED by the pure-fall
/// design (outside FOLLOW_RANGE 48 the blaze has NO target: no hover, no
/// volley — the control S4 needs). The harness fixture pins
/// `service.settings.view_distance = 3` (`harness/mod.rs:517-523` — the
/// join cannot stream the 10-chunk volume in its fixture window), so the
/// entity tracker (`replication.rs` `tracks_entity` =
/// `min(MOB_TRACKING_CHUNKS*16, view*16)` = `min(160, 48)` = 48) never
/// replicates a blaze 60 blocks away: the `summon` AddEntity pairing never
/// arrives and the row is BLOCKED AT SETUP — never a behavioral verdict.
/// Stock runs the vanilla default `view-distance=10` (replicates at 60), so
/// the stock witness carries the contract. This is a harness-fixture limit
/// (INFRA), NOT a production tracking defect — at `view_distance >= 4`
/// SmolMC's `MOB_TRACKING_CHUNKS = 10` covers 60 blocks. Per the U2 ruling
/// (setup-blocked rows are mask territory) the SmolMC side is re-masked
/// here; the assertions below are untouched and stock-witnessed.
pub(super) fn require_blaze_fall_tracking_window(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_blaze-01, fall-geometry tracking window): \
             edge_tax_monsters_blaze {what} — the 60-block OP_FALL pure-fall \
             geometry exceeds the harness entity-tracking window (view_distance \
             = 3 -> 48 blocks, harness/mod.rs:517-523; replication.rs \
             tracks_entity min(160,48)=48 < 60), so the summon AddEntity never \
             pairs and the row never executes; stock witnesses carry the \
             contract (vanilla default view-distance=10 replicates at 60)"
        );
    }
}

// ---------------------------------------------------------------------------
// Wire indices (derivation in the module header)
// ---------------------------------------------------------------------------

/// `Blaze.DATA_FLAGS_ID` — BYTE (`Blaze.java:34,63`); charged = bit 0
/// (`:135-149`). Wire 16 after the Mob chain (header derivation).
pub(super) const IDX_BLAZE_FLAGS: u8 = 16;
/// The charged bit of `DATA_FLAGS_ID` (`Blaze.java:136,143,145`).
pub(super) const FLAG_CHARGED: i8 = 1;
/// `Entity.DATA_SILENT_ID` — wire 4 (declaration order `Entity.java:268`;
/// read from summon NBT at `Entity.java:2358`) — the S1 positive control.
pub(super) const IDX_SILENT: u8 = 4;
/// `Attributes.MAX_HEALTH` default 20.0 (`Attributes.java:34`); NO override
/// anywhere in the Blaze/Monster/PathfinderMob/Mob/LivingEntity chain
/// (`Blaze.createAttributes` `Blaze.java:56-58` adds only ATTACK_DAMAGE 6.0,
/// MOVEMENT_SPEED 0.23, FOLLOW_RANGE 48).
pub(super) const BLAZE_MAX_HEALTH: f32 = 20.0;
/// `Blaze` constructor `xpReward = 10` (`Blaze.java:42`, overriding
/// `Monster.java:34`'s 5).
pub(super) const BLAZE_XP_REWARD: i32 = 10;
/// `Blaze.createAttributes` ATTACK_DAMAGE 6.0 (`Blaze.java:57`) — the
/// melee damage through `Mob.doHurtTarget` (`Mob.java:1494-1502`).
pub(super) const BLAZE_ATTACK_DAMAGE: f64 = 6.0;
/// FOLLOW_RANGE 48 squared (`Blaze.java:57` + `Blaze.java:213`
/// `distance < followDistance²` + `:257-259`).
pub(super) const FOLLOW_RANGE_SQR: f64 = 2304.0;
/// `levelEvent(1018)` = `LevelEvent.SOUND_BLAZE_FIREBALL`
/// (`world/level/block/LevelEvent.java:20`; emitted at
/// `Blaze.java:235`).
pub(super) const LEVEL_EVENT_BLAZE_FIREBALL: i32 = 1018;
/// Hover vy fixed point (`Blaze.java:123` impulse `(0.3 - vy)·0.3` →
/// `v_h = 0.7v + 0.09`; `travelInAir` gravity 0.08 (`Attributes.GRAVITY`
/// default, `Attributes.java:29`) then verticalFriction 0.98
/// (`LivingEntity.java:2629-2633`, non-omnidirectional air mover) →
/// `v' = (0.7v + 0.01)·0.98 = 0.686v + 0.0098` → `v* = 0.0098/0.314`).
pub(super) const HOVER_FIXED_POINT_VY: f64 = 0.0098 / (1.0 - 0.686);
/// Damped-fall terminal vy: blaze slow-fall damping `vy *= 0.6`
/// (`Blaze.java:88-90`) then gravity+friction → `v' = (0.6v - 0.08)·0.98 =
/// 0.588v - 0.0784` → `v* = -0.0784/0.412` (an UNDAMPED mob converges to
/// `-0.0784/0.02 = -3.92` — the band below excludes it).
pub(super) const DAMPED_TERMINAL_VY: f64 = -0.0784 / (1.0 - 0.588);
/// Ambient window: derived in the header (`exp(-45.15)` miss probability);
/// strictly stronger than the 1001/1010 first-ambient form at a third of the
/// cost.
pub(super) const AMBIENT_BLAZE_WINDOW: u64 = 300;

// ---------------------------------------------------------------------------
// Cells and observer geometry (SOUND GEOMETRY IS THE BINDING CONSTRAINT)
// ---------------------------------------------------------------------------
//
// Entity sounds are POSITIONAL (`Entity.playSound` `Entity.java:1604-1607`
// passes the entity position; `makeSound` `LivingEntity.java:1561-1566` →
// `playSound(sound, volume, pitch)`), broadcast only within
// `SoundEvent.getRange` = 16.0 for vol-1 sounds (`sounds/SoundEvent.java
// :40-42`; `ServerLevel.playSound` gates the broadcast on it — shulker-slice
// trap 11). The wire ints are `floor(pos·8)`
// (`ClientboundSoundPacket.java:14,27-28` — shulker-slice trap 8), so
// attribution is by (sound id, truncated position); every cell below is an
// exact 1/8 multiple and the blazes are stationary (NoAI rows) or pinned by
// the goal-flag analysis (AI rows).

/// The shared blaze cell (floor level y = 64 on smolmc-flat, grass at y = 63
/// — the `Spec::survival`/`smolmc-flat` fixture geometry every tax slice
/// uses).
pub(super) const BLAZE_CELL: [f64; 3] = [10.5, 64.0, 10.5];
/// S2/S4 volley cell — the op stands on the ground 14 blocks east of the
/// blaze pillar.
pub(super) const OP_VOLLEY: [f64; 3] = [24.5, 64.0, 10.5];
/// S2/S4 blaze pillar top: `fill 10 64 10 10 70 10` (top block y = 70) →
/// the blaze stands at y = 71, eyeY 72.53. The 7-block height difference
/// pins the hover condition `opEyeY > blazeEyeY + offset` FALSE for EVERY
/// offset draw (offset ≥ −6.391 worst case — `RandomSource.java:62-64`):
/// 65.53 > 72.53 − 6.391 = 66.14 is false → the blaze stays at y = 71 and
/// the fireball spawn cell is exact.
pub(super) const BLAZE_PILLAR_TOP: [f64; 3] = [10.5, 71.0, 10.5];
/// S3 melee cell — 1.5 blocks east of BLAZE_CELL: d² = 2.25 < 4
/// (`Blaze.java:202`).
pub(super) const OP_MELEE: [f64; 3] = [12.0, 64.0, 10.5];
/// S4 platform observer: stands on `fill 23 83 9 25 83 11` (3×3 at y = 83,
/// top surface 84) at (24.5, 84, 10.5) → eyeY 85.53 (both eye heights
/// 1.8·0.85 = 1.53 — `EntityDimensions.java:12-14`, `Entity.java:350`).
/// Hover hold for ANY offset draw: opEyeY 85.53 > blazeEyeY + 7.391 while
/// blaze y < 76.61 — a 5.61-block rise margin ≥ the 5.03-block rise of the
/// 45-tick analysis window AT THE WIRE DISPLACEMENT RATE (0.111847·45; the
/// velocity-fixed-point rate 0.031210 would have been 3.5× too small —
/// round-4 lesson). The LOS ray from the blaze eye (10.5, 72.53, 10.5) to
/// the op eye (24.5, 85.53, 10.5) passes y ≥ 84.14 at x ≥ 23 — above the
/// platform blocks (top surface 84) — clear (margin 0.14, deterministic).
pub(super) const OP_HOVER: [f64; 3] = [24.5, 84.0, 10.5];
/// S5 far observer — 60 blocks from the fall cell: OUTSIDE the 48-block
/// acquisition range (`NearestAttackableTargetGoal.java:80-81` range =
/// FOLLOW_RANGE) so the falling blaze has NO target (no hover, no volley).
pub(super) const OP_FALL: [f64; 3] = [70.5, 64.0, 10.5];
/// S6 water cell + observer 5 blocks east (inside the 16-block range; no
/// sound asserted here — the surface is health rows + DamageEvent).
pub(super) const BLAZE_WATER_CELL: [f64; 3] = [10.5, 64.0, 20.5];
pub(super) const OP_WATER: [f64; 3] = [15.5, 64.0, 20.5];
/// S7 kill cell + observer 5 blocks east (death sound vol 1, range 16).
pub(super) const BLAZE_KILL_CELL: [f64; 3] = [10.5, 64.0, 30.5];
pub(super) const OP_KILL: [f64; 3] = [15.5, 64.0, 30.5];
/// S8 two cells 5 blocks from the shared observer.
pub(super) const BLAZE_SOUND_CELL_A: [f64; 3] = [10.5, 64.0, 10.5];
pub(super) const BLAZE_SOUND_CELL_B: [f64; 3] = [20.5, 64.0, 10.5];
pub(super) const OP_SOUND: [f64; 3] = [15.5, 64.0, 10.5];

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Test-local identity control for the loot row: the rod item id must differ
/// from the ids the same window could otherwise produce (the enderman-slice
/// R4 pattern), and the wire indices used by the rows must be pairwise
/// distinct (a vacuous index assertion would be undetectable).
#[test]
fn edge_tax_monsters_blaze_support_self_check() {
    let rod = crate::vanilla_likeness::vanilla::item_id("minecraft:blaze_rod");
    let stick = crate::vanilla_likeness::vanilla::item_id("minecraft:stick");
    assert_ne!(rod, stick, "blaze_rod != stick (numeric item identity)");
    // The charged bit must differ from the default flags value, or the
    // charged wire assertion would be vacuous (Blaze.java:136,143,145).
    assert_ne!(FLAG_CHARGED, 0, "charged bit 1 != default byte 0");
    // The three asserted wire indices must be distinct accessors.
    assert_ne!(IDX_BLAZE_FLAGS, IDX_HEALTH, "blaze flags(16) != health(9)");
    assert_ne!(IDX_BLAZE_FLAGS, IDX_SILENT, "blaze flags(16) != silent(4)");
    assert_ne!(IDX_HEALTH, IDX_SILENT, "health(9) != silent(4)");
    // The level event id must differ from the shulker teleport id the chain
    // also defines (no cross-slice constant collision in one window).
    assert_ne!(
        LEVEL_EVENT_BLAZE_FIREBALL,
        crate::vanilla_likeness::entities::edge_tax_monsters_ranged_shulker_guardian_support::LEVEL_EVENT_SHULKER_TELEPORT,
        "1018 != 2016"
    );
    // The hover and damped-fall fixed points must differ from the undamped
    // values they are meant to exclude (derivation guards).
    assert!(
        (HOVER_FIXED_POINT_VY - 0.0312).abs() < 1e-4,
        "hover fixed point ≈ 0.03121, got {HOVER_FIXED_POINT_VY}"
    );
    assert!(
        (DAMPED_TERMINAL_VY - -0.19029).abs() < 1e-4,
        "damped terminal ≈ -0.19029, got {DAMPED_TERMINAL_VY}"
    );
    assert!(
        DAMPED_TERMINAL_VY > -1.0 && DAMPED_TERMINAL_VY < -0.1,
        "damped terminal band excludes the undamped -3.92"
    );
    // The orb split of 10 must be the deterministic 7 + 3 (two orbs), not a
    // single 10-orb (ExperienceOrb.java:357-359 thresholds).
    let split_first = if BLAZE_XP_REWARD >= 7 { 7 } else { 1 };
    assert_eq!(split_first, 7, "getExperienceValue(10) = 7");
    assert_eq!(BLAZE_XP_REWARD - split_first, 3, "remainder 3");
    // MetaValue shape guard: the flags row decodes as Byte.
    let _ = MetaValue::Byte(0);
}
