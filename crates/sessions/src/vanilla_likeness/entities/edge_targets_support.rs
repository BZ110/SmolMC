//! Shared support for the `entities::edge_targets_*` slice: the quantitative
//! range/distance boundary matrix of mob targeting (Awaiting validation).
//!
//! This module holds ONLY derived constants (each with its `unz/` citation and
//! arithmetic), the stepped-player helper (edge_ai trap 9), the owned-wolf NBT
//! builder and a plain `#[test]` self-check of the arithmetic. Scenario
//! bodies live in `edge_targets_zombie.rs`, `edge_targets_creeper.rs`,
//! `edge_targets_skeleton.rs` and `edge_targets_wolf.rs`; the setup/summon/
//! wait helpers come from `edge_spawn_support`, the packet decoders and
//! geometry from `edge_ai_support`. No shared file is edited.
//!
//! Scope note: target SELECTION between two candidates, the invisible-player
//! retaliation TRIGGER, head-yaw tracking, the creeper swell LOS gate and
//! TemptGoal attraction are already asserted by the `edge_ai` slice
//! (`entities::edge_ai_targeting`, `edge_ai_swell`, `edge_ai_animals`) and are
//! NOT re-asserted here. This slice owns the RANGE/DISTANCE dimension:
//! acquisition bounds, attack/melee-reach bounds, target-loss bounds and the
//! owner/hurt-by retaliation range.
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;

// ---------------------------------------------------------------------------
// Derived range constants (unz/ only; every value recalculated independently)
// ---------------------------------------------------------------------------

/// `world/entity/Mob.java:117`:
/// `DEFAULT_ATTACK_REACH = Math.sqrt(2.0399999618530273D) - 0.6000000238418579D`.
/// The two literals are the f32-widened 2.04 and 0.6; the subtraction is f64.
/// `Mob.isWithinMeleeAttackRange` (`Mob.java:1459-1475`) uses this as the
/// horizontal expansion of the mob's attack bounding box when its held item
/// has no `ATTACK_RANGE` component (every bare zombie/creeper/wolf hit), and
/// `Mob.getAttackBoundingBox` (`Mob.java:1477-1491`) inflates the box by
/// `(R, 0.0, R)` — NO vertical expansion.
/// The literal is the correctly-rounded f64 of that Java expression
/// (sqrt(2.0399999618530273) = 1.4282856723544584, whose square reproduces
/// the literal exactly; minus 0.6000000238418579); the self-check below
/// re-derives it with `f64::sqrt` and asserts equality.
pub(super) const DEFAULT_ATTACK_REACH: f64 = 0.8282856485126004;

/// Half-widths of the boxes the melee reach is measured between:
/// zombie `sized(0.6F, 1.95F)` (`world/entity/EntityTypes.java:349`) and the
/// standing player `EntityDimensions.scalable(0.6F, 1.8F)`
/// (`world/entity/Avatar.java:22`), so 0.3 each. `AABB.intersects`
/// (`world/phys/AABB.java`) needs an overlap on EVERY axis, so a zombie
/// standing on the same ground plane melee-hits a player while (and only
/// while) the per-axis centre gap stays below
/// `0.3 + DEFAULT_ATTACK_REACH + 0.3 = 0.6 + R` (strict inequality).
pub(super) const MELEE_AXIS_THRESHOLD_ZV: f64 = 0.3 + DEFAULT_ATTACK_REACH + 0.3;

/// Zombie height 1.95 (`EntityTypes.java:349`): its attack box (vertical
/// expansion 0, `Mob.java:1490`) tops out at `feet + 1.95`. A player standing
/// on a 2-block pedestal has feet at `zombieFeet + 2` and box
/// `[feet+2, feet+3.8]` (`Avatar.java:22` height 1.8) — a 0.05 gap below the
/// zombie box top: the attack boxes NEVER intersect, so the zombie can never
/// melee that player however close it stands horizontally.
pub(super) const ZOMBIE_HEIGHT: f64 = 1.95;
pub(super) const PLAYER_HEIGHT: f64 = 1.8;
pub(super) const PEDESTAL_TOP_GAP: f64 = 2.0 - ZOMBIE_HEIGHT; // 0.05 > 0

/// Base `FOLLOW_RANGE` per spawnable hostile (acquisition AND target-loss
/// bound; `TargetGoal.canContinueToUse` uses the raw attribute value,
/// `world/entity/ai/goal/target/TargetGoal.java:60-66`, and
/// `NearestAttackableTargetGoal` builds `forCombat().range(followDistance)`,
/// `world/entity/ai/goal/target/NearestAttackableTargetGoal.java:40`):
/// - zombie 35.0 — `world/entity/monster/zombie/Zombie.java:136`
///   (`createAttributes` adds `FOLLOW_RANGE 35.0`);
/// - creeper 16.0 — `world/entity/monster/Creeper.java:79-81` adds only
///   `MOVEMENT_SPEED 0.25` to `Monster.createMonsterAttributes()`
///   (`world/entity/monster/Monster.java:116-118` =
///   `Mob.createMobAttributes().add(ATTACK_DAMAGE)`);
/// - skeleton 16.0 — `world/entity/monster/skeleton/AbstractSkeleton.java:96-97`
///   adds only `MOVEMENT_SPEED 0.25`;
/// - the 16.0 base is `Mob.createMobAttributes`'
///   `FOLLOW_RANGE 16.0D` (`world/entity/Mob.java:174-175`).
pub(super) const FOLLOW_RANGE_ZOMBIE: f64 = 35.0;
pub(super) const FOLLOW_RANGE_CREEPER: f64 = 16.0;
pub(super) const FOLLOW_RANGE_SKELETON: f64 = 16.0;
pub(super) const FOLLOW_RANGE_MOB_DEFAULT: f64 = 16.0;

/// `/summon <kind> <pos> <nbt>` passes `finalize=false`
/// (`server/commands/SummonCommand.java:46`), so `finalizeSpawn` never
/// runs and the `RANDOM_SPAWN_BONUS` modifier
/// (`Mob.finalizeSpawn`, `world/entity/Mob.java:1184-1193`:
/// `triangle(0.0, 0.11485)` `ADD_MULTIPLIED_BASE`) is NOT applied: a NBT-
/// summoned zombie's acquisition/target-loss bound is EXACTLY 35.0 (creeper/
/// skeleton exactly 16.0). Without an NBT argument (the `true` overloads,
/// `SummonCommand.java:42-44`) `finalizeSpawn` runs. `RandomSource.triangle`
/// is `(mean, spread)`, NOT `(min, max)`: `mean + spread*(nextDouble() -
/// nextDouble())` (`util/RandomSource.java:62-64`) is symmetric about zero
/// and OPEN, so the modifier is `m in (-0.11485, +0.11485)` and the no-NBT
/// zombie bound is the OPEN interval `35*(1+m) in (30.98025, 39.01975)` —
/// NOT `[35, 39.01975)`. All scenarios here summon with `"{}"` (an NBT
/// argument), so the exact base values apply.
pub(super) const SPAWN_BONUS_MAX: f64 = 0.11485000000000001;
pub(super) const ZOMBIE_SPAWN_BONUS_FLOOR: f64 = 30.98025;
pub(super) const ZOMBIE_SPAWN_BONUS_CEILING: f64 = 39.01975;

/// Creeper swell bands (`world/entity/ai/goal/SwellGoal.java`): `canUse`
/// needs a live target within `distanceToSqr < 9.0` (3 blocks, lines 20-24)
/// or an already-primed creeper (`swellDir > 0`); `tick` un-primes above
/// `distanceToSqr > 49.0` (7 blocks) or without LOS (lines 42-55). The 7-block
/// abort is already covered SmolMC-only by `entities::ai_deep` (see the
/// `edge_ai` area doc); this slice uses the 3-block start band only as the
/// approach corridor of the acquisition test (the explosion signal), not as a
/// separate boundary row.
pub(super) const SWELL_START_SQR: f64 = 9.0;
pub(super) const SWELL_ABORT_SQR: f64 = 49.0;

/// Skeleton bow goal (`world/entity/ai/goal/RangedBowAttackGoal.java`):
/// constructed as `RangedBowAttackGoal<>(this, 1.0D, 20, 15.0F)`
/// (`AbstractSkeleton.java:58`) — attackRadius 15 (strafe band, `tick` lines
/// 90-96) and minAttackInterval 20 (re-set to `getAttackInterval()` = 40 off
/// HARD, `AbstractSkeleton.java:141-160`). Firing needs a target
/// (`canUse`, lines 37-40) and starts the bow draw as soon as
/// `--attackTime <= 0 && seeTime >= -60` (lines 143-145); the arrow lands
/// after the >= 20-tick draw (lines 131-141). Arrow spread on EASY:
/// `rangedAttackUncertainty = 14 - difficulty*4` = 10
/// (`world/entity/monster/RangedAttackMob.java:10-12`,
/// `AbstractSkeleton.performRangedAttack:175-187`), so a hit on the player is
/// NOT a per-seed invariant — the observable "committed to attack" signal is
/// the arrow's AddEntity. Arrows track from `clientTrackingRange(4)`
/// (`EntityTypes.java:161`), so a fired arrow is paired once its flight path
/// brings it within 4 blocks of the client.
pub(super) const SKELETON_ATTACK_RADIUS: f64 = 15.0;

/// Acquisition roll: `NearestAttackableTargetGoal.canUse` rolls
/// `random.nextInt(randomInterval) != 0 -> skip` with
/// `randomInterval = reducedTickDelay(10) = 5`
/// (`NearestAttackableTargetGoal.java:43-51`; `Goal.reducedTickDelay` =
/// `ceil(ticks/2)`), i.e. 1/5 per eligible tick — a bounded geometric wait,
/// the only RNG in this slice's positive paths (P(no roll in n attempts) =
/// 0.8^n).
pub(super) const ACQ_ROLL_INTERVAL: usize = 5;

/// Owner retaliation (`world/entity/ai/goal/target/OwnerHurtByTargetGoal.java`):
/// `canUse` needs a tame, standing wolf, an owner whose
/// `getLastDamageSource(100)` is fresh (age <= 100 game ticks,
/// `LivingEntity.java:1553-1555`) and
/// `canAttack(ownerLastHurtBy, TargetingConditions.DEFAULT)`. `DEFAULT` is
/// `forCombat()` (`TargetingConditions.java:12`): range stays -1 (NO range
/// check, lines 79-87) but `checkLineOfSight` is TRUE — the wolf must see the
/// attacker (`Mob.getSensing().hasLineOfSight`, eye-to-eye COLLIDER raycast
/// MISS = clear, `LivingEntity.java:3556-3569`). That LOS gate is the
/// boundary this slice tests; the trigger itself is already covered by
/// `combat::edge_mobcfg_hostiles::wolf_defends_owner` (not re-asserted).
pub(super) const OWNER_DAMAGE_SOURCE_TIMEOUT: i64 = 100;

/// Hurt-by retaliation (`world/entity/ai/goal/target/HurtByTargetGoal.java`):
/// `HURT_BY_TARGETING = forCombat().ignoreLineOfSight().ignoreInvisibilityTesting()`
/// with NO range (`HurtByTargetGoal.java:21` — `forCombat()` leaves the
/// range at -1) — acquisition is unbounded, but the trigger
/// itself needs the player's punch reach (<= 6.0, edge_ai ENT-edge_ai-01 doc);
/// `start` sets `unseenMemoryTicks = 300` (line 72) so retention keeps the
/// target for `reducedTickDelay(300) = 150` ticks without LOS and within
/// `FOLLOW_RANGE` (`TargetGoal.canContinueToUse`, lines 40-76). For the
/// spawnable six, this range dimension is only wire-separable through the
/// pursuit band (the punch distance <= 6.0 is already inside every natural
/// acquisition bound), which `edge_targets_zombie`'s pursuit test covers.
pub(super) const HURT_BY_UNSEEN_MEMORY: usize = 300;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Moves `c` to `target` in <= 8-block steps (edge_ai trap 9: SmolMC's faithful
/// movement check rubber-bands a move packet whose squared 3D distance from
/// the last accepted position exceeds `limit` = 100, while stock's
/// `move_player` is a `tp` that bypasses it; stepping keeps the placement
/// backend-independent). Each step advances exactly ONE world tick on both
/// backends (`harness/backend.rs` move_player: SmolMC `s.tick(1)`, stock
/// `s.tp(...)` + `s.step(1)`; area-doc trap 3), so mobs CAN react between
/// steps — the scenario windows account for that (T3's phase-d re-reads the
/// zombie's position AFTER its step). Bounded at 32 steps (256 blocks).
pub(super) async fn step_player(b: &Backend, c: &Client, name: &str, target: [f64; 3]) {
    let mut cur = c.position();
    for _ in 0..32 {
        let d = [target[0] - cur[0], target[1] - cur[1], target[2] - cur[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len < 0.25 {
            break;
        }
        let k = len.min(8.0) / len;
        let np = [cur[0] + d[0] * k, cur[1] + d[1] * k, cur[2] + d[2] * k];
        b.move_player(c, name, np, Some((0.0, 0.0))).await;
        cur = np;
    }
    // Final exact placement (the remainder is < 0.25 blocks).
    b.move_player(c, name, target, Some((0.0, 0.0))).await;
}

/// `{PersistenceRequired:1b,Owner:[I; a, b, c, d]}` — the NBT that makes a
/// summoned wolf tame and owned
/// (`world/entity/TamableAnimal.java` `readAdditionalSaveData`: an `Owner`
/// reference tames; `PersistenceRequired` blocks despawn), formatted from the
/// owner's UUID via `uuid_ints` (`UUIDUtil.uuidToIntArray`, four big-endian
/// ints).
pub(super) fn owned_wolf_nbt(owner: [u8; 16]) -> String {
    let u = super::edge_spawn_support::uuid_ints(owner);
    format!(
        "{{PersistenceRequired:1b,Owner:[I; {}, {}, {}, {}]}}",
        u[0], u[1], u[2], u[3]
    )
}

#[test]
fn edge_targets_support_self_check() {
    // Mob.java:117 arithmetic, recomputed independently (f64, f32-widened
    // literals): the correctly-rounded sqrt(2.0399999618530273) is
    // 1.4282856723544584 (its square reproduces the literal exactly), minus
    // 0.6000000238418579 (the f64 widening of 0.6f) = 0.8282856485126004 —
    // exactly the const literal above.
    let s = 2.0399999618530273f64.sqrt();
    assert!(s * s == 2.0399999618530273); // correctly rounded
    assert!((s - 1.4282856723544584).abs() < 1e-15);
    assert_eq!(DEFAULT_ATTACK_REACH, s - 0.6000000238418579);
    // Melee axis threshold for zombie-vs-player: 0.6 + R.
    assert_eq!(MELEE_AXIS_THRESHOLD_ZV, 1.4282856485126005);
    assert!(MELEE_AXIS_THRESHOLD_ZV > 1.42 && MELEE_AXIS_THRESHOLD_ZV < 1.43);
    // The 2-block pedestal gap: zombie attack-box top (feet+1.95) vs player
    // box bottom (feet+2.0) leaves 0.05 — strictly positive, so the boxes
    // never intersect (AABB.intersects needs an overlap on every axis).
    assert!(PEDESTAL_TOP_GAP > 0.0 && PEDESTAL_TOP_GAP < 0.1);
    // Spawn bonus for a no-NBT summon: `triangle(0, 0.11485)` is symmetric
    // about zero and OPEN (RandomSource.java:62-64), so the modifier
    // m in (-0.11485, +0.11485) and the bound is the OPEN interval
    // 35*(1+m) in (30.98025, 39.01975) — pin BOTH ends.
    assert!(
        (FOLLOW_RANGE_ZOMBIE * (1.0 - SPAWN_BONUS_MAX) - ZOMBIE_SPAWN_BONUS_FLOOR).abs() < 1e-9
    );
    assert!(
        (FOLLOW_RANGE_ZOMBIE * (1.0 + SPAWN_BONUS_MAX) - ZOMBIE_SPAWN_BONUS_CEILING).abs() < 1e-9
    );
    assert!(ZOMBIE_SPAWN_BONUS_FLOOR > 30.9 && ZOMBIE_SPAWN_BONUS_FLOOR < 31.0);
    assert!(ZOMBIE_SPAWN_BONUS_CEILING > 39.0 && ZOMBIE_SPAWN_BONUS_CEILING < 39.1);
    // The scenario bands used below, each strictly between the two bounds it
    // probes (so no row sits on a knife edge): the near row (gap 24.0 =
    // coordinate 24.5 - HOME 0.5) is inside the exact bound 35 AND below the
    // spawn-bonus FLOOR 30.98025; the far row (gap 48.0) is above the
    // CEILING 39.01975 — both rows are robust to any spawn-bonus variance.
    assert!(16.0 < 24.0 && 24.0 < FOLLOW_RANGE_ZOMBIE); // T1 band row (gap 24.0)
    assert!(24.0 < ZOMBIE_SPAWN_BONUS_FLOOR); // T1 gap below the open-interval floor
    assert!(48.0 > ZOMBIE_SPAWN_BONUS_CEILING); // T2 far row (gap 48 from the west-edge player)
    assert!(FOLLOW_RANGE_CREEPER < 27.5 && 8.0 < FOLLOW_RANGE_CREEPER); // C/S rows
    // reducedTickDelay(10) = ceil(10/2) = 5 and reducedTickDelay(300) = 150.
    assert_eq!(ACQ_ROLL_INTERVAL, 5);
    assert_eq!(HURT_BY_UNSEEN_MEMORY / 2, 150);
    // owned_wolf_nbt formatting (big-endian int array).
    let nbt = owned_wolf_nbt([
        0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0, 1, 2, 3, 4, 5, 6, 7,
    ]);
    assert_eq!(
        nbt,
        "{PersistenceRequired:1b,Owner:[I; 305419896, -1698898192, 66051, 67438087]}"
    );
}
