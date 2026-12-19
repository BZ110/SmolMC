//! `edge_tax_cubes` support — the CUBE-MOB family (slime + magma_cube):
//! the Size-NBT boundary ladder + load-time health materialisation (C1),
//! the split gate negative/positive pair (C2), the split CHAIN with child
//! full-health (C3), touch damage + species contrast (C4), the fall /
//! fire-immunity contrast (C7), the landing-squish sound pair (C6), the
//! loot size-gates (C10), the XP-orb law + non-player negative (C9), the
//! jump-cadence sound bands (C5) and the peaceful refusal + magma
//! despawn row (C8). Status: AWAITING VALIDATION.
//!
//! All paths below are relative to `unz/net/minecraft/` unless marked
//! `data/` or `assets/`. This module holds ONLY helpers + constants +
//! self-checks; every scenario lives in `edge_tax_cubes_size_core.rs` /
//! `edge_tax_cubes_combat.rs` / `edge_tax_cubes_loot_sound.rs` with its
//! own VANILLA/PATH/EXPECT/WHY/DETECTS/LIMITS block.
//!
//! # Reachability (the uniform setup mask)
//!
//! Neither cube is reachable on SmolMC: `/summon` refuses `slime` /
//! `magma_cube` (`commands/handlers.rs:1199-1201` — `MobKind::from_name`
//! None → `commands.summon.failed`), the control API refuses
//! (`lib.rs:1488-1490` — `spawn_mob_inner` → `InvalidRequest` →
//! `harness::Server::fixture_mob` panics MISSING,
//! `harness/mod.rs:882-891`), and the CURRENT roster
//! (`replication/mobs.rs:44-99`, 21 kinds cow/pig/sheep/wolf/zombie/husk/
//! guardian/iron_golem/drowned/vindicator/skeleton/creeper/blaze/
//! wither_skeleton/armor_stand/item_frame/glow_item_frame/painting/
//! leash_knot/oak_boat/minecart; `from_name` :102) has NO cube entry.
//! Every row of this family is therefore a stock-only witness + the
//! uniform mask [`require_cubes_surface`] (ENT-edge_cubes-01). Q1 ruling
//! re-verified 2026-12-19 on base `416ed93`: the 8 SmolMC-side cube rows
//! (ai_deep/mobs_deep/attributes_matrix) are STILL RED/missing at the
//! roster gate — latent contracts only (runs/cubes-gates/Q1_REVERIFY.txt).
//!
//! # Wire-index inventory (declaration order of `SynchedEntityData.defineId`)
//!
//! - Entity 0-7 (`Entity.java`): SHARED_FLAGS, AIR, CUSTOM_NAME(2),
//!   CUSTOM_NAME_VISIBLE(3), SILENT(4), NO_GRAVITY(5), POSE(6),
//!   TICKS_FROZEN(7).
//! - LivingEntity 8-14 — static defineId order (`LivingEntity.java:184-190`,
//!   NOT the `defineSynchedData` order): 8 FLAGS, **9 HEALTH (FLOAT,
//!   default 1.0F)**, 10 EFFECT_PARTICLES, 11 EFFECT_AMBIENCE, 12
//!   ARROW_COUNT, 13 STINGER_COUNT, 14 SLEEPING_POS.
//! - Mob 15 MOB_FLAGS (`Mob.java:103`) — NoAI = bit 0.
//! - AgeableMob 16 BABY / 17 AGE_LOCKED (`AgeableMob.java:30-31`).
//! - **AbstractCubeMob 18 ID_SIZE** (`AbstractCubeMob.java:44`, INT,
//!   defined default 1 → OMITTED from the pairing when 1 — absent-18
//!   sentinel, the `edge_tax_amphibian_frog.rs:23-26` pattern). Chain
//!   `AbstractCubeMob extends AgeableMob` (`:42`) under Mob → 8+7+1+2 = 18.
//!   Corroborated: `ai_deep.rs:600` / `mobs_deep.rs:1174` /
//!   `edge_tax_amphibian_support` header. PROBE-GATED per the bat-scout
//!   Q1 ruling: the C1/C3 child meta-18 reads were stock-probed before
//!   shipping (evidence under .agent-state/agent/runs/: shard-tn5mtict
//!   stock 10/10 + probe-jma37ofg 3/3; re-audit F7 pointer fix).
//! - Pairing packets carry ONLY non-default values
//!   (`SynchedEntityData.getNonDefaultValues`); `set` dirties on
//!   `notEqual` only.
//!
//! # Re-derived laws [V] (full reads; file:line)
//!
//! **Size / NBT**
//! - V1 `Size` NBT = INT tag, value = size−1 (write `AbstractCubeMob.java:105`
//!   `putInt("Size", getSize()-1)`; read `:111` `setSize(getIntOr("Size",0)+1,
//!   false)`).
//! - V2 `/summon <e> <pos> <nbt>` runs `finalize=false`
//!   (`SummonCommand.java:45-46` vs `:42/:44`) → the pre-state is exactly
//!   the NBT (no `finalizeSpawn`/`setSpawnSize` random roll).
//! - V3 `setSize(s,upd)` (`AbstractCubeMob.java:80-92`):
//!   `actual = Mth.clamp(s, 1, 127)` (:81); ID_SIZE = actual (:83);
//!   MAX_HEALTH base = actual² (:94-96 `setCubeMobHealth`);
//!   MOVEMENT_SPEED base = 0.2F + 0.1F·actual as FLOAT then widen (:87);
//!   upd → `setHealth(getMaxHealth())` (:88-90).
//! - V4 Load-time health: `LivingEntity.readAdditionalSaveData:837`
//!   `setHealth(getFloatOr("Health", getMaxHealth()))` runs AFTER the cube
//!   setSize (`AbstractCubeMob.java:111-112` order) and `setHealth` clamps
//!   to [0,max] (`LivingEntity.java:1241-1242`) → a no-Health NBT summon
//!   lands at health = clamp((N+1)², 1, 1024). THE SPLIT (stock-observed,
//!   probe-i03rttaa; `AttributeInstance.java`): `setBaseValue` (:47-49)
//!   stores the RAW actual² (Size:32 → base 1089, `base get` reports it,
//!   :44); the 1..1024 range (`Attributes.java:34`) sanitizes only the
//!   resolved VALUE (`getValue` :156/:187 `sanitizeValue`,
//!   `RangedAttribute.java:31-34`) — `getMaxHealth()` = 1024 → health 1024.
//! - V5 Magma ARMOR base = 3·RAW setSize ARG = 3·(NBT+1) (`MagmaCube.java:65`
//!   — the `size` parameter, NOT the clamped actual); stored RAW like V4
//!   (Size:126 → base 381 despite the 0..30 range, `Attributes.java:12`).
//!   Slime/magma ATTACK_DAMAGE base = actual (`Slime.java:124` /
//!   `MagmaCube.java:64`); magma touch damage = attr + 2
//!   (`MagmaCube.java:121-124`).
//! - V6 attribute suppliers: slime = `Monster.createMonsterAttributes`
//!   (`DefaultAttributes.java:100` SLIME row; `Monster.java:116-118` =
//!   Mob attrs + ATTACK_DAMAGE; Mob = LivingEntity + FOLLOW_RANGE 16,
//!   `Mob.java:174-176`); magma = same + MOVEMENT_SPEED 0.2
//!   (`MagmaCube.java:51-53`, `createAttributes`). JUMP_STRENGTH default
//!   0.42 (`Attributes.java:30`).
//! - V7 natural size RNG (`finalizeSpawn` path only — NOT exercised: the
//!   NBT summon skips finalize): `setSpawnSize` `:330-341` size ∈ {1,2,4}.
//!
//! **Split**
//! - V8 `remove` splits iff `!isClientSide ∧ size > 1 ∧ isDeadOrDying`
//!   (`AbstractCubeMob.java:194`); `halfSize = size / 2` INTEGER floor
//!   (:197); count = `2 + random.nextInt(3)` ∈ 2..=4 (:219-221
//!   `getSplitCount`); children `setSize(half, true)` → FULL health (:215)
//!   + `snapTo(x+xd, y+0.5, z+zd, rand·360)` (:216); offsets
//!   `xd = ((i%2)−0.5)·width/2`, `zd = ((i/2)−0.5)·width/2` (:202-203,
//!   width = 0.52·size base dims `EntityTypes.java:256/:311` scaled by
//!   `getDefaultDimensions` :270-272); death itself: `tickDeath`
//!   deathTime ≥ 20 → EntityEvent 60 + `remove(KILLED)`
//!   (`LivingEntity.java:579-586`). `convertTo(SPLIT_ON_DEATH, false, false,
//!   team)` (:205) → `ConversionType.java:81-98` (stops root passenger,
//!   drops leash, `convertCommon` — name/effects copy owned by
//!   `edge_conv` S4, CITED).
//! - V9 `canBeABaby = false` both (`Slime.java:105-108`,
//!   `MagmaCube.java:146-149`); `getBreedOffspring = null`
//!   (`AbstractCubeMob.java:317-320`).
//!
//! **Combat / touch**
//! - V10 `playerTouch` → `dealDamage` (`AbstractCubeMob.java:232-238`);
//!   IronGolem push too (:224-230); gates `isAlive ∧ doTeamsAllowDamage ∧
//!   isWithinMeleeAttackRange ∧ hasLineOfSight` (:244); damage =
//!   `getAttackDamage()` via `mobAttack` source (:245-247); success →
//!   SLIME_ATTACK sound (`SoundEvents.java:1476` `entity.slime.attack`,
//!   BOTH species — :248) pitch `(r−r)·0.2+1` ∈ (0.8,1.2) + post-attack
//!   effects (:249). `canDealDamage`: slime `!isTiny ∧ isEffectiveAi`
//!   (:261-263) vs magma `isEffectiveAi` only (`MagmaCube.java:116-119`)
//!   → size-1 slime deals ZERO, size-1 magma deals 3 (1+2). `isTiny` =
//!   size ≤ 1 (:116-118). Successful hit sets `damageCooldownTime = 20`
//!   (`LivingEntity.java:1301-1307` hurtServer) → the invulnerable window
//!   between touches.
//! - V11 [H] goal-driven melee damage application (`doHurtTarget`) is
//!   UNTRACED — do-not-author (the touch path above IS traced).
//!
//! **Fire / fall**
//! - V12 magma fire immunity: `EntityTypes.java:256 .fireImmune()` →
//!   `Entity.fireImmune():1691-1692`; `isInvulnerableToBase:3292`
//!   IS_FIRE ⇒ invulnerable; `MagmaCube.isOnFire() = false` (:79-82).
//!   Slime NOT fire-immune (`EntityTypes.java:311` no flag).
//! - V13 fall: magma_cube IS in `data/minecraft/tags/entity_type/
//!   fall_damage_immune.json` (18-entry tag, `minecraft:magma_cube` entry;
//!   slime ABSENT) ⇒ `calculateFallDamage` returns 0
//!   (`LivingEntity.java:1962-1964`) → no `causeFallDamage` hurt
//!   (:1914-1922). Slime: normal `floor((fd + 1e-6 − SAFE_FALL 3)·1·1)`
//!   (:1966-1973, defaults `Attributes.java` SAFE_FALL_DISTANCE 3.0 /
//!   FALL_DAMAGE_MULTIPLIER 1.0) — the BASE formula + port are the
//!   `edge_phys` contracts (CITED; C7 asserts the membership delta only).
//! - V14 magma extra freeze damage (`data/minecraft/tags/entity_type/
//!   freeze_hurts_extra_types.json`) — freeze family, deferred.
//!
//! **Sounds (server-broadcast)**
//! - V15 source HOSTILE (:282-285; SoundSource ordinal 5,
//!   `SoundSource.java`); volume 0.4·size (:287-290 `getSoundVolume`);
//!   pitch = `((r−r)·0.2+1)·adj`, adj 1.4 tiny / 0.8 else (:301-305
//!   `getSoundPitch`) → jump bands tiny (1.12,1.68) / normal (0.64,0.96);
//!   the ATTACK sound (:248) uses the RAW jitter (no adjuster) → (0.8,1.2).
//!   Variants: slime tiny/big hurt/death/squish/jump (`Slime.java:50-73`);
//!   magma big/tiny hurt/death/squish, single jump (`MagmaCube.java:126-144`).
//!   Ids (`SoundEvents.java:959-961/:1476-1480/:1531-1532`):
//!   `entity.magma_cube.jump/.squish/.squish_small`,
//!   `entity.slime.attack/.jump/.jump_small/.squish/.squish_small`.
//! - V16 landing squish: `onGround ∧ ¬wasOnGround` → squish sound
//!   (`AbstractCubeMob.java:127-144`, pitch `((r−r)·0.2+1)/0.8` ∈ (1.0,1.5)
//!   for ALL sizes — the /0.8 at :143, NOT `getSoundPitch`) +
//!   `targetSquish = −0.5` (:144); takeoff → +1.0 (:145-147); decay
//!   slime ×0.6 (:153-155) / magma ×0.9 (`MagmaCube.java:89-92`).
//!   Jump delay: slime `nextInt(20)+10` (:157-159); magma ×4 → 40..116
//!   (`MagmaCube.java:84-87`); aggressive ÷3 (:377-379 — needs a target;
//!   deferred with V11). Jump-sound gate `size > 0` always true
//!   (:297-299 `doPlayJumpSound`). Cadence trace (`CubeMobMoveControl.tick`
//!   :364-395): after a jump with new delay d ∈ [10,29], the value
//!   decrements each on-ground MOVE_TO tick; the next jump fires on the
//!   tick evaluating 0 → interval = d+1 ∈ [11,30] slime, [41,117] magma
//!   (re-audit F1: MagmaCube:84-87 ×4 → [40,116], +1 post-decrement).
//! - V17 [H] landing particles (`addParticle` :131-141) — server-broadcast
//!   but presentation-level; do-not-author (module §Exclusions).
//!
//! **Loot / XP**
//! - V18 `data/minecraft/loot_table/entities/slime.json`: ONE pool, rolls 1,
//!   pool condition `entity_properties this type_specific/cube_mob {size:1}`
//!   gates EVERYTHING (incl. the frog branch). Non-frog entry: slime_ball,
//!   count uniform 0..2 + looting `enchanted_count_increase` uniform 0..1
//!   per level. Frog-kill entry: slime_ball exactly 1 (frog setup deferred —
//!   `edge_tax_amphibian` owns that vehicle). Consequence: size ≠ 1 slime
//!   drops NOTHING.
//! - V19 `data/minecraft/loot_table/entities/magma_cube.json`: one pool
//!   rolls 1, NO pool condition. magma_cream entry gated
//!   `all_of(inverted frog-kill, cube_mob size ≥ 2)`, count uniform −2..1
//!   (effective 0..1 after the drop clamp) + looting 0..1/level. Frog-kill
//!   variants (warm/cold/temperate → pearl/verdant/ochre froglight ×1)
//!   deferred. Size-1 magma → nothing except frog variants.
//! - V20 XP: `xpReward = size` (`Slime.java:125`, `MagmaCube.java:66`);
//!   `Mob.getBaseExperienceReward` (`Mob.java:345-367`) = xpReward +
//!   equipment 1..3 per increase-slot (cubes never hold equipment →
//!   xpReward only); drop gate `LivingEntity.java:1663-1666`
//!   (`lastHurtByPlayerMemoryTime > 0 ∧ shouldDropExperience ∧ MOB_DROPS`;
//!   `Monster.java:120-123` shouldDropExperience = true); orb split
//!   thresholds `ExperienceOrb.java:357-359` (2477/1237/617/307/149/73/37/
//!   17/7/3 else 1) → size 5 ⇒ {3,1,1}; merge-into-existing rule
//!   (:222-246, clean-scenario assumption). Player memory:
//!   `resolvePlayerResponsibleForDamage` (`LivingEntity.java:1480-1490`)
//!   sets memory 100 when the damage source entity is a Player.
//!
//! **Peaceful**
//! - V21 `/summon` on peaceful refuses types `!isAllowedInPeaceful`
//!   (`SummonCommand.java:55-56` — `ERROR_FAILED_PEACEFUL`, BEFORE entity
//!   load, so it also covers the NBT path); both cubes `.notInPeaceful()`
//!   (`EntityTypes.java:256/:311`). Lang
//!   `commands.summon.failed.peaceful` = "Monsters cannot be summoned in
//!   Peaceful difficulty" (`assets/minecraft/lang/en_us.json`).
//! - V22 peaceful despawn: `Mob.checkDespawn` discards `!isAllowedInPeaceful`
//!   mobs — the timing law (exactly 1 tick after ChangeDifficulty(0), no
//!   EntityEvent 3) is the `edge_spawn_despawn` contract (CITED; the magma
//!   row is NEW there — its slime row exists at :363-379).
//! - V23 NoAI HOVER (stock-observed probe-ju9qfw98; probe-derived law
//!   correction): gravity rides `travel()` (`LivingEntity.java:2563/:2619`
//!   `movementY -= getEffectiveGravity()`), which runs ONLY under
//!   `canSimulateMovement() ∧ isEffectiveAi()` (:3317-3318) — a NoAI cube
//!   summoned in mid-air HOVERS (MoveEntity delta [0,0,0] at y 69) and
//!   never lands. Fall/squish scenarios MUST summon AI-on; the per-landing
//!   squish uniqueness is then untestable (re-jumps re-land — C6 LIMITS).
//! - V24 attribute BASE-vs-VALUE split (stock-observed probe-i03rttaa;
//!   `AttributeInstance.java`): `setBaseValue` (:47-49) stores the RAW
//!   value; `base get` reports it (:44); the RangedAttribute range
//!   sanitizes only the RESOLVED value (`getValue` :156/:187 →
//!   `RangedAttribute.sanitizeValue` :31-34). Cube consequence: Size:32
//!   lands load health 1024.0f (getMaxHealth VALUE clamped) while
//!   `max_health base get` = 1089.0 (raw 33²); magma armor base = raw
//!   3·(NBT+1) (Size:126 → 381). See V4/V5.
//!
//! # Dedup ledger (CITED — not re-derived here)
//!
//! - Split count/name/effects/evt-60/removal/child ≤1.5: stock
//!   `sc_slime_split_copies_name_and_effects`
//!   (`edge_conv_scenarios.rs:752-859`, dual :1246, mask ENT-edge_conv-04).
//!   C2/C3 add the size-1 NEGATIVE with in-scenario positive control and
//!   the CHAIN with child FULL health — not covered there.
//! - Latent RED/missing SmolMC rows (Q1 re-verified 2026-12-19, base
//!   `416ed93`, all still setup-blocked at the roster gate —
//!   runs/cubes-gates/Q1_REVERIFY.txt): `ai_deep.rs:607` slime split;
//!   `mobs_deep.rs:1014/:1070/:1112` slime×2 + magma; `attributes_matrix`
//!   pairing_slime/pairing_magma_cube/fire_immune_magma_cube +
//!   initial-health-matrix. Source-correct contracts; NOT live coverage.
//! - Attr size-1/size-2 load-time: `attr_base_matrix.rs:1210-1299`
//!   `stock_witness_cube_size1_attributes` (stock-only) + pairing chunks
//!   (`entities-attr_base.md:218`). C1's boundary ladder (clamp rows,
//!   1024 saturation, magma armor saturation) is NEW.
//! - Peaceful despawn slime row: `edge_spawn_despawn.rs:363-379`.
//! - XP-orb law port: `edge_drops_support.rs:522-542`
//!   (`experience_value`/`split`) + `loot_xp_matrix` — CITED.
//! - Base fall formula + port: `edge_phys` (`living_fall`/
//!   `living_fall_damage`) — CITED.
//! - Frog food/size gate: `edge_tax_amphibian_frog.rs` F2/F3 — CITED
//!   (the cube SIZE side of `Frog.canEat`).
//! - Registry/pairing data rows: `edge_sync2_rows.rs:1034-1045/:1490-1501`,
//!   `generated_mobs.rs:813-834/:1346-1362` (PRE-setSize defaults, setup
//!   only). Loot structure rows: `edge_loot2_rows.rs:1828-1859`,
//!   `edge_loot2_matrix.rs:1160-1168`.
//! - Leash size-1 block: `edge_leash_matrix.rs:53-65`. Oozing spawns:
//!   combat suite (excluded family).
//!
//! # Exclusions (mechanism wording — NOT weakenings)
//!
//! - **sulfur_cube**: own family (own `getSplitCount`/`setSize`,
//!   `setCubeMobHealth` = 4·size, MAX_SIZE 2) — AbstractCubeMob laws must
//!   never be cited for it; attr rows already diverge
//!   (`attr_base_matrix.rs:414-415/:883-887`).
//! - **egg-use**: spawn eggs are item-allowlisted
//!   (`commands/registries.rs:304/:307`) but the egg-use handler is
//!   UNTRACED [H] — Q2 ruling: do-not-author with mechanism wording.
//! - **client-only echoes**: squish interpolation state (oSquish/squish/
//!   targetSquish), `getLightLevelDependentMagicValue`
//!   (`MagmaCube.java:69-72`), water-splash echo (:177-179), landing
//!   particles (V17) — presentation-level, no `net/minecraft/client` in
//!   unz (AGENT_DEBRIEF §2).
//! - **goal-driven melee damage** (V11 `doHurtTarget` application) —
//!   untraced; the touch path (V10) is authored instead.
//! - **natural-spawn worldgen** (`Slime.java:75-103` slime-chunk/surface
//!   branches, `MagmaCube.java:55-57`) — RNG + worldgen, natspawn family.
//! - **frog-kill loot branches** (V18/V19) — frog setup complexity;
//!   `edge_tax_amphibian` owns that vehicle (coordinator Q4: the
//!   `cube_mob` predicate is pinned empirically by the C10 behavior rows).
//! - **targeting rows** (|Δy| ≤ 4 player gate `Slime.java:44-46`,
//!   IronGolem goal 3) — AI-timing hazards; deferred.
//! - **aggressive jump ÷3 variant** (V16) — requires an active target
//!   (AI-timing hazard); the non-aggressive bands are authored (C5).
//! - **rider/breeze/freeze/oozing tag rows** — other families.
//! - **breeding negative** (`getBreedOffspring` null) — available, not
//!   proposed (no breeding vehicle for cubes in this slice).
//! - **velocity/position integration of jumps** — sound bands only
//!   (C5); position claims would need the move-stack trace.
//!
//! # Reuse (established cross-slice pattern)
//!
//! - `dual!`, `rig`, `summon_wait_trim`, `await_event`, `steps`,
//!   `sounds_named`, `event_codes`, `has_event`, `added`, `removed_at`,
//!   `item_data`, `orb_value`, `op_player`, `place`, `inventory`,
//!   `damage_type_id`, `last_difficulty` — via
//!   `super::edge_tame2_support::*` (the tame2 → breed → drops chain,
//!   exactly the `edge_tax_amphibian` pattern).
//! - `GROUND`, `META_HEALTH`, `gamerule`, `healths`, `hit_ticks`,
//!   `living_fall`, `living_fall_damage`, `meta_ints`, `meta_values`,
//!   `setblock`, `fill` — explicit named imports from
//!   `super::edge_phys_support` (no glob: both chains export
//!   `cmd`/`summon`/`dual` with different signatures — the same
//!   disambiguation `edge_tax_amphibian` used).
//! - `base_get_line` + `ATTR_DISPLAY` — `super::attr_base_support`
//!   (the `/attribute ... base get` console line builder).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
pub(super) use crate::vanilla_likeness::harness::{Client, Event};

pub(super) use super::edge_tame2_support::*;

/// The phys fall ports + helpers, by explicit name (see module doc).
pub(super) use super::edge_phys_support::{
    GROUND, META_HEALTH, fill, healths, hit_ticks, living_fall, living_fall_damage, setblock,
};

// ---------------------------------------------------------------------------
// Wire indices (inventory above; every value source-verified)
// ---------------------------------------------------------------------------

/// `AbstractCubeMob.ID_SIZE` — index 18, INT, defined default 1 →
/// OMITTED from the pairing when 1 (absent-18 sentinel).
pub(super) const CUBE_IDX_SIZE: u8 = 18;
/// `LivingEntity.DATA_HEALTH_ID` — index 9 (static defineId order,
/// `LivingEntity.java:185`), FLOAT, default 1.0F.
pub(super) const CUBE_IDX_HEALTH: u8 = META_HEALTH;
/// `Mob.DATA_MOB_FLAGS_ID` — index 15 (`Mob.java:103`); NoAI = bit 0.
pub(super) const CUBE_IDX_NOAI: u8 = 15;
/// The NoAI byte when `NoAI:1b` is set (bit 0 only).
pub(super) const NOAI_BYTE: i8 = 1;

// ---------------------------------------------------------------------------
// Sound ids (SoundEvents.java — cited in the module doc V15)
// ---------------------------------------------------------------------------

pub(super) const SN_SLIME_JUMP_SMALL: &str = "entity.slime.jump_small";
pub(super) const SN_SLIME_JUMP: &str = "entity.slime.jump";
pub(super) const SN_SLIME_SQUISH_SMALL: &str = "entity.slime.squish_small";
pub(super) const SN_SLIME_SQUISH: &str = "entity.slime.squish";
pub(super) const SN_MAGMA_CUBE_JUMP: &str = "entity.magma_cube.jump";
pub(super) const SN_MAGMA_CUBE_SQUISH_SMALL: &str = "entity.magma_cube.squish_small";
pub(super) const SN_MAGMA_CUBE_SQUISH: &str = "entity.magma_cube.squish";
pub(super) const SN_SLIME_ATTACK: &str = "entity.slime.attack";

/// `SoundSource.HOSTILE` ordinal (`SoundSource.java`: MASTER 0, MUSIC 1,
/// RECORDS 2, WEATHER 3, BLOCKS 4, HOSTILE 5). `AbstractCubeMob.
/// getSoundSource` (:282-285) returns HOSTILE for every cube sound.
pub(super) const SRC_HOSTILE: i32 = 5;

// ---------------------------------------------------------------------------
// The uniform setup mask
// ---------------------------------------------------------------------------

/// The uniform SETUP mask of the whole cube family (ENT-edge_cubes-01).
/// Every scenario calls this FIRST: on SmolMC it panics with the mask (the
/// documented roster/NBT surface limit — see the module header), on stock
/// it is a no-op and the scenario runs the vanilla contract.
pub(super) fn require_cubes_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_cubes-01): edge_tax_cubes {what} — SmolMC \
             has no cube surface: /summon has no slime/magma_cube MobKind \
             (replication/mobs.rs:44-99 — the CURRENT 21-kind roster \
             cow/pig/sheep/wolf/zombie/husk/guardian/iron_golem/drowned/\
             vindicator/skeleton/creeper/blaze/wither_skeleton/armor_stand/\
             item_frame/glow_item_frame/painting/leash_knot/oak_boat/\
             minecart; commands/handlers.rs:1199-1201 — other kinds reply \
             commands.summon.failed), the control API refuses too \
             (lib.rs:1488-1490 — spawn_mob_inner InvalidRequest → \
             fixture_mob MISSING panic), and peaceful /summon refuses \
             both cubes before load (server/commands/SummonCommand.java:\
             55-56, EntityTypes.java:256/:311 notInPeaceful); the vanilla \
             contract asserted below is stock-witnessed only"
        );
    }
}

// ---------------------------------------------------------------------------
// Summon helpers
// ---------------------------------------------------------------------------

/// The summon NBT for a cube: `Size` = size−1 (V1, `AbstractCubeMob.java:105`),
/// `NoAI:1b` when `ai_off` (the NoAI bit 0 at index 15 then GUARANTEES a
/// non-default pairing value even when size/health are both default),
/// `PersistenceRequired:1b` always (no despawn interference), plus `extra`
/// (e.g. `CustomName`). The NBT path runs `finalize=false` (V2) — the
/// pre-state is exactly these tags.
pub(super) fn cube_nbt(size: i32, ai_off: bool, extra: &str) -> String {
    let mut parts: Vec<String> = vec![format!("Size:{}", size - 1)];
    if ai_off {
        parts.push("NoAI:1b".to_string());
    }
    parts.push("PersistenceRequired:1b".to_string());
    if !extra.is_empty() {
        parts.push(extra.to_string());
    }
    format!("{{{}}}", parts.join(","))
}

/// Summon a cube with the explicit-size NBT and verify the pairing:
/// NoAI bit 0 (index 15), the size meta (index 18) present iff the CLAMPED
/// actual size ≠ 1, and the load-time health (index 9) == actual² present
/// iff actual ≠ 1 (V1/V3/V4 — the pairing carries ONLY non-default values).
/// `nbt` is the RAW Size NBT value (size−1); the server-side actual is
/// `clamp(nbt+1, 1, 127)` (`AbstractCubeMob.java:81/:111`). Returns the
/// entity id. (The `edge_tax_amphibian_frog::prepare_slime` pattern,
/// generalised to both species.)
pub(super) async fn summon_cube_verified(
    b: &Backend,
    c: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: i32,
    extra: &str,
) -> i32 {
    let mark = c.mark();
    let nbt_str = cube_nbt(nbt + 1, true, extra);
    let (_, id, _, _) = summon_wait_trim(b, c, kind, pos, &nbt_str).await;
    let actual = (nbt + 1).clamp(1, 127);
    let ev = await_event(b, c, mark, 6, &format!("the {kind} pairing"), |ev| {
        super::edge_spawn_support::pairing_value(ev, id, CUBE_IDX_NOAI).is_some()
    })
    .await;
    let field = |index: u8| super::edge_spawn_support::pairing_value(&ev, id, index);
    assert_eq!(
        field(CUBE_IDX_NOAI),
        Some(MetaValue::Byte(NOAI_BYTE)),
        "PRECONDITION: {kind} #{id} NoAI bit (Mob flags index 15)"
    );
    assert_eq!(
        field(CUBE_IDX_SIZE),
        (actual != 1).then_some(MetaValue::Int(actual)),
        "PRECONDITION: {kind} #{id} pairing size (index 18; absent = default 1)"
    );
    assert_eq!(
        field(CUBE_IDX_HEALTH),
        (actual != 1).then_some(MetaValue::Float(
            ((actual * actual) as f32).clamp(1.0, 1024.0)
        )),
        "PRECONDITION: {kind} #{id} pairing health (index 9; absent = default 1.0; \
         the resolved VALUE clamps to the 1..1024 range — Attributes.java:34)"
    );
    id
}

/// Summon a cube with AI ON (touch/cadence scenarios): explicit size,
/// `PersistenceRequired`, no NoAI. Returns the id (AddEntity-verified by
/// `summon_wait_trim`; no pairing claim — an AI-on size-1 cube has no
/// non-default sync value, the AddEntity IS the spawn proof).
pub(super) async fn summon_cube(
    b: &Backend,
    c: &Client,
    kind: &str,
    pos: [f64; 3],
    size: i32,
    extra: &str,
) -> i32 {
    let nbt = cube_nbt(size, false, extra);
    let (_, id, _, _) = summon_wait_trim(b, c, kind, pos, &nbt).await;
    id
}

/// Pairing-window int/float readers (None = the key was absent = the
/// defined default: 1 for index 18, 1.0 for index 9).
pub(super) fn pair_int(ev: &[Event], id: i32, index: u8) -> Option<i32> {
    match super::edge_spawn_support::pairing_value(ev, id, index) {
        Some(MetaValue::Int(v)) => Some(v),
        _ => None,
    }
}

pub(super) fn pair_float(ev: &[Event], id: i32, index: u8) -> Option<f32> {
    match super::edge_spawn_support::pairing_value(ev, id, index) {
        Some(MetaValue::Float(v)) => Some(v),
        _ => None,
    }
}

/// Scan `Cb::DamageEvent`s for `victim`: (tick, source_type, cause, direct)
/// — the same reader shape as the amphibian/illager support families.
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

// ---------------------------------------------------------------------------
// Kill helpers
// ---------------------------------------------------------------------------

/// Console kill: `/damage @e[name=<name>,limit=1] 1000.0` — the generic
/// source (`DamageCommand.java:27-28`), console sender → NO player memory
/// (`resolvePlayerResponsibleForDamage` sets it only for a Player source
/// entity) → no XP orbs; loot/split still run (MOB_DROPS + `remove` split
/// gate). Returns after the success feedback.
pub(super) async fn console_kill(b: &Backend, c: &Client, name: &str) {
    super::edge_drops_support::cmd(
        b,
        c,
        &format!("damage @e[name={name},limit=1] 1000.0"),
        "commands.damage.success",
    )
    .await;
}

/// The bounded player-kill loop: attack `id` with the held sword every
/// 8 ticks until the entity leaves the observer's entity map (death
/// animation 20 ticks + removal) or 24 iterations expire. The victim's
/// 20-tick hurt cooldown (`LivingEntity.java:1301-1307`) gates the hit
/// rate; a diamond sword (7 damage) kills a size-5 slime (health 25) in
/// 4 landed hits. Returns true when the entity is gone.
pub(super) async fn sword_kill_until_gone(b: &Backend, c: &Client, id: i32) -> bool {
    for _ in 0..24 {
        if !c.st().entities.contains_key(&id) {
            return true;
        }
        c.send(out::attack(id));
        b.tick(8).await;
    }
    !c.st().entities.contains_key(&id)
}

// ---------------------------------------------------------------------------
// Sound-band helpers
// ---------------------------------------------------------------------------

/// Arrival ticks of `name` sounds in `ev` (matches BOTH `Cb::Sound` and
/// `Cb::SoundEntity` — `edge_breed_support::sounds_named`).
pub(super) fn sound_ticks(ev: &[Event], name: &str) -> Vec<u64> {
    sounds_named(ev, name).into_iter().map(|(t, _)| t).collect()
}

/// (tick, volume, pitch, source) of every `name` sound in `ev`.
pub(super) fn sound_full(ev: &[Event], name: &str) -> Vec<(u64, f32, f32, i32)> {
    sounds_named(ev, name)
        .into_iter()
        .map(|(t, pkt)| match pkt {
            Cb::Sound {
                volume,
                pitch,
                source,
                ..
            }
            | Cb::SoundEntity {
                volume,
                pitch,
                source,
                ..
            } => (t, volume, pitch, source),
            other => panic!("vanilla: `{name}` is not a sound packet: {other:?}"),
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Self-checks (pure arithmetic — no server)
// ---------------------------------------------------------------------------

#[test]
fn edge_tax_cubes_support_self_check() {
    // V3/V4: the size ladder — clamp(N+1, 1, 127), health clamp((N+1)²,1,1024)
    // and the FLOAT movement_speed base 0.2F + 0.1F·actual widened (Java
    // float semantics = Rust f32 then as f64).
    let ladder: &[(i32, i32, f64, f64)] = &[
        // (Size NBT, actual, speed base, health) — the speed column is
        // `(0.2F + 0.1F * actual) as f64` (float32 arithmetic then widen,
        // f32-exact values computed for the cited Java expression).
        (-1, 1, 0.30000001192092896, 1.0),
        (0, 1, 0.30000001192092896, 1.0),
        (1, 2, 0.4000000059604645, 4.0),
        (31, 32, 3.4000000953674316, 1024.0),
        (32, 33, 3.5, 1024.0),
        (126, 127, 12.899999618530273, 1024.0),
        (127, 127, 12.899999618530273, 1024.0),
        (200, 127, 12.899999618530273, 1024.0),
    ];
    for &(nbt, actual, speed, health) in ladder {
        let s = nbt + 1;
        let clamped = s.clamp(1, 127);
        assert_eq!(clamped, actual, "clamp({nbt}+1)");
        let f32_speed = (0.2f32 + 0.1f32 * clamped as f32) as f64;
        assert!(
            (f32_speed - speed).abs() < 1e-12,
            "speed base for Size:{nbt}: {f32_speed} vs {speed}"
        );
        let mh = ((clamped * clamped) as f64).clamp(1.0, 1024.0);
        assert_eq!(mh, health, "load health (VALUE law) for Size:{nbt}");
        // The stored BASE is the RAW actual² (base get reports it; the
        // 1..1024 range sanitizes only the resolved VALUE — AttributeInstance
        // .java:44/:47-49/:156/:187, stock-observed Size:32 → 1089).
        let raw_base = (clamped * clamped) as f64;
        assert!(raw_base >= 1.0 && raw_base == (clamped * clamped) as f64);
    }
    // V5: magma armor base = RAW 3·(NBT+1) — the `size` ARG (MagmaCube.java:
    // 65), stored unclamped (AttributeInstance base law; Size:126 → 381).
    for &(nbt, expected) in &[
        (-1i32, 0.0),
        (1, 6.0),
        (9, 30.0),
        (126, 381.0),
        (200, 603.0),
    ] {
        let armor = ((nbt + 1) * 3) as f64;
        assert_eq!(armor, expected, "magma armor base for Size:{nbt}");
    }
    // V20: the orb-split port for xpReward = 5 → {3,1,1}.
    assert_eq!(super::edge_drops_support::split(5), vec![3, 1, 1]);
    // V16: jump-interval bands (delay d ∈ [10,29] slime / [40,116] magma;
    // interval = d+1 per the move-control trace).
    for d in 10..=29 {
        assert!((11..=30).contains(&(d + 1)), "slime interval {d}");
    }
    for d in (10..=29).map(|d| d * 4) {
        assert!((41..=117).contains(&(d + 1)), "magma interval {d}");
    }
    // V15/V16 pitch bands: jitter (r−r)·0.2+1 ∈ (0.8,1.2) open, scaled by
    // the adjuster (tiny ×1.4 / else ×0.8 — :301-305). Tolerance compare:
    // f32 products need not equal the decimal literals bit-exactly.
    for &(adj, lo, hi) in &[
        (1.4f32, 1.12f32, 1.68f32), // tiny jump (size 1 — C5 rows)
        (0.8f32, 0.64f32, 0.96f32), // normal jump (size >= 2 — not asserted)
    ] {
        assert!(
            (lo - 0.8f32 * adj).abs() < 1e-6 && (hi - 1.2f32 * adj).abs() < 1e-6,
            "band {adj}"
        );
    }
    assert!((1.0f32 / 0.8) == 1.25 && (0.8f32 / 0.8) == 1.0 && (1.2f32 / 0.8) == 1.5);
    // The cube_nbt builder: Size = size−1, NoAI placement, extras.
    assert_eq!(
        cube_nbt(4, true, "CustomName:\"X\""),
        "{Size:3,NoAI:1b,PersistenceRequired:1b,CustomName:\"X\"}"
    );
    assert_eq!(cube_nbt(1, false, ""), "{Size:0,PersistenceRequired:1b}");
}
