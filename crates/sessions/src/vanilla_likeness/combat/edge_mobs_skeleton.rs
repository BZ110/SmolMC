//! Skeleton bow attacks against players, per difficulty (awaiting
//! independent validation).
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `world/entity/monster/skeleton/AbstractSkeleton.java`
//!   `reassessWeaponGoal`: with a bow, `bowGoal.setMinAttackInterval(
//!   getHardAttackInterval() = 20)` on HARD and `getAttackInterval() = 40`
//!   otherwise. It runs only from the constructor, `finalizeSpawn`,
//!   `readAdditionalSaveData`, `setItemSlot`/`onEquipItem`; a later
//!   `/difficulty` change does not re-run it.
//!   `performRangedAttack`: `ProjectileUtil.getMobArrow` →
//!   `AbstractArrow.setBaseDamageFromMob(power)` =
//!   `power·2 + triangle(difficultyId·0.11, 0.57425)`;
//!   `Projectile.spawnProjectileUsingShoot(..., 1.6F, rangedAttackUncertainty)`;
//!   plays entity.skeleton.shoot.
//! - `world/entity/monster/RangedAttackMob.java` `rangedAttackUncertainty`:
//!   `14 - difficultyId·4` (EASY 10, NORMAL 6, HARD 2).
//! - `world/entity/projectile/Projectile.java` `getMovementToShoot`:
//!   `normalize(d) + (triangle(0, 0.0172275·U) ×3)` scaled by 1.6F; each
//!   triangle sample lies in (−0.0172275·U, 0.0172275·U).
//! - `world/entity/ai/goal/RangedBowAttackGoal.java` `tick`: while not using
//!   the bow, `--attackTime <= 0` starts using it; once
//!   `getTicksUsingItem() >= 20` it shoots with `BowItem.getPowerForTime(20)`
//!   = 1.0 and sets `attackTime = attackIntervalMin`. The next draw starts
//!   `attackIntervalMin` ticks later and fires 20 ticks after that, so shots
//!   are `20 + interval` apart: 60 (EASY/NORMAL), 40 (HARD).
//! - `world/entity/projectile/arrow/AbstractArrow.java` `onHitEntity`:
//!   `damageSources().arrow(this, owner)` (type `arrow`, cause = skeleton,
//!   direct = arrow), damage `ceil(speed·baseDamage)` (an integer r ≥ 1; mob
//!   arrows are never critical), then `Player.hurtServer` scaling
//!   (`arrow` is `when_caused_by_living_non_player`).
//! - `network/protocol/game/ClientboundAddEntityPacket.java`: the arrow's
//!   `getDeltaMovement()` as LpVec3. The arrow is added during the shooter's
//!   tick and first tracked by `ChunkMap.tick` at the start of the next
//!   tick, before it moves, so the AddEntity velocity is the launch velocity
//!   and every shot is offset by the same one tick.
use super::edge_mobs_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const SKELETON_POS: [f64; 3] = [6.5, 64.0, 0.5];
const BOW_SKELETON: &str =
    "{PersistenceRequired:1b,equipment:{mainhand:{id:\"minecraft:bow\",count:1}}}";

/// Summons a bow skeleton and waits until it has shot `n` arrows.
async fn skeleton_shots(
    b: &Backend,
    diff: Diff,
    items: &[(usize, &str, i32)],
    n: usize,
) -> (Client, i32, usize) {
    let v = arena(b, diff, items).await;
    let m = v.mark();
    let s = summon(b, &v, "skeleton", SKELETON_POS, BOW_SKELETON).await;
    assert_eq!(
        mainhand(&v, s),
        "bow",
        "PRECONDITION: the skeleton holds a bow"
    );
    b.until(&v, 150 + 70 * n as u64, "skeleton arrows", move |st| {
        adds(&st.events[m..], "arrow").len() >= n
    })
    .await;
    (v, s, m)
}

fn shot_interval(diff: Diff) -> u64 {
    20 + if diff == Diff::Hard { 20 } else { 40 }
}

/// VANILLA: see module doc (`RangedBowAttackGoal`, `reassessWeaponGoal`).
/// EXPECT: the second arrow is added exactly 60 (EASY, NORMAL) or 40 (HARD)
///   ticks after the first.
/// DETECTS: a single interval for every difficulty, the minimum interval
///   without the 20-tick draw, random intervals.
/// LIMITS: open flat ground at night, stationary victim, so the skeleton
///   keeps line of sight and its target.
async fn skeleton_interval(b: &Backend, diff: Diff) {
    let (v, _, m) = skeleton_shots(b, diff, &[], 2).await;
    let ev = v.events_since(m);
    let a = adds(&ev, "arrow");
    assert_eq!(
        a[1].0 - a[0].0,
        shot_interval(diff),
        "ticks between skeleton arrows on {}:\n{}",
        diff.name(),
        quiet(&ev)
    );
    v.assert_healthy();
}

/// VANILLA: launch velocity = 1.6F·|normalize(d) + n| with every component of
///   n in (−0.0172275·U, 0.0172275·U), U = 14 − 4·difficultyId.
/// EXPECT: each of the first two arrows' AddEntity speed lies in
///   [1.6F·(1 − √3·0.0172275·U), 1.6F·(1 + √3·0.0172275·U)]:
///   EASY [1.12258, 2.07742], NORMAL [1.31355, 1.88645], HARD [1.50452, 1.69548].
/// WHY: |n| < √3·0.0172275·U bounds |u + n| for a unit u (triangle inequality);
///   2e-4 is added for LpVec3 quantisation (scale/32766 per component, scale ≤ 3).
/// DETECTS: player-bow speeds (3.0), uncertainty not tied to difficulty,
///   speed not scaled by 1.6.
async fn skeleton_launch_speed(b: &Backend, diff: Diff) {
    let (v, _, m) = skeleton_shots(b, diff, &[], 2).await;
    let u = f64::from(14 - 4 * i32::from(diff.id()));
    let spread = 3.0_f64.sqrt() * 0.0172275 * u;
    let pow = f64::from(1.6_f32);
    let (lo, hi) = (pow * (1.0 - spread) - 2e-4, pow * (1.0 + spread) + 2e-4);
    for (tick, id, vel) in adds(&v.events_since(m), "arrow").into_iter().take(2) {
        let speed = (vel[0] * vel[0] + vel[1] * vel[1] + vel[2] * vel[2]).sqrt();
        assert!(
            speed >= lo && speed <= hi,
            "arrow {id} at tick {tick} on {}: speed {speed} outside [{lo}, {hi}] (vel {vel:?})",
            diff.name()
        );
    }
    v.assert_healthy();
}

/// VANILLA: see module doc (`AbstractArrow.onHitEntity`, `Player.hurtServer`).
/// EXPECT: the first arrow hit is DamageEvent(arrow, cause skeleton, direct
///   one of its arrows), and the health lost L is a value the scaling can
///   produce from an integer r ≥ 1: EASY L = min(r/2 + 1, r), NORMAL L = r,
///   HARD L = 1.5·r.
/// WHY: `ceil` makes the raw damage an integer for every RNG outcome; all
///   listed values are exact in float.
/// DETECTS: arrows attributed to nobody or to the arrow alone, arrow damage
///   not scaled by difficulty (e.g. a whole number on HARD that is not a
///   multiple of 1.5), fractional raw arrow damage.
/// LIMITS: r itself is random (speed and base damage), so only the lattice
///   is asserted.
async fn skeleton_arrow_hit(b: &Backend, diff: Diff) {
    let v = arena(b, diff, &[]).await;
    let m = v.mark();
    let s = summon(b, &v, "skeleton", SKELETON_POS, BOW_SKELETON).await;
    assert_eq!(
        mainhand(&v, s),
        "bow",
        "PRECONDITION: the skeleton holds a bow"
    );
    let me = v.entity();
    b.until(&v, 400, "first arrow hit on the victim", move |st| {
        !hits(&st.events[m..], me).is_empty()
    })
    .await;
    b.tick(1).await;
    let ev = v.events_since(m);
    let h = hits(&ev, me);
    let arrows: Vec<i32> = adds(&ev, "arrow").iter().map(|a| a.1).collect();
    assert_eq!(
        (h[0].1, h[0].2),
        (dmg_type(&v, "arrow"), s),
        "arrow DamageEvent (type, cause):\n{}",
        quiet(&ev)
    );
    assert!(
        arrows.contains(&h[0].3),
        "direct entity {} must be one of the skeleton's arrows {arrows:?}",
        h[0].3
    );
    let lost = 20.0 - health(&v);
    let possible: Vec<f32> = (1..=40).map(|r| scaled(r as f32, diff)).collect();
    assert!(
        possible.contains(&lost),
        "health lost {lost} on {} is not min/identity/1.5·r of an integer arrow damage r; possible {:?}",
        diff.name(),
        &possible[..8]
    );
    v.assert_healthy();
}

/// VANILLA: `reassessWeaponGoal` is not called on a difficulty change, so a
///   skeleton spawned on EASY keeps `attackIntervalMin = 40` after
///   `/difficulty hard`.
/// EXPECT: the third arrow (shot after the change) comes exactly 60 ticks
///   after the second.
/// DETECTS: implementations that read the difficulty at every shot.
async fn skeleton_interval_fixed_at_spawn(b: &Backend) {
    let (v, _, m) = skeleton_shots(b, Diff::Easy, &[], 1).await;
    set_difficulty(b, &v, Diff::Hard).await;
    b.until(&v, 300, "two more skeleton arrows", move |st| {
        adds(&st.events[m..], "arrow").len() >= 3
    })
    .await;
    let ev = v.events_since(m);
    let a = adds(&ev, "arrow");
    assert_eq!(
        a[2].0 - a[1].0,
        60,
        "interval after switching EASY → HARD:\n{}",
        quiet(&ev)
    );
    v.assert_healthy();
}

/// VANILLA: an arrow is not in `#bypasses_shield` and has pierce level 0, so
///   `applyItemBlocking` blocks it (angle from the arrow's position within
///   90° of the victim's facing): `onBlocked` plays item.shield.block, no
///   DamageEvent, `hurtServer` returns false (the arrow deflects).
/// EXPECT: an item.shield.block sound, no DamageEvent, health 20.
/// DETECTS: arrows passing through raised shields, mob projectiles treated
///   as unblockable.
async fn shield_blocks_arrow(b: &Backend) {
    let v = arena(b, Diff::Easy, &[(OFFHAND, "shield", 1)]).await;
    raise_shield(b, &v).await;
    let m = v.mark();
    let s = summon(b, &v, "skeleton", SKELETON_POS, BOW_SKELETON).await;
    assert_eq!(
        mainhand(&v, s),
        "bow",
        "PRECONDITION: the skeleton holds a bow"
    );
    let me = v.entity();
    b.until(&v, 400, "arrow blocked or landed", move |st| {
        let ev = &st.events[m..];
        !hits(ev, me).is_empty() || !sound_ticks(ev, "item.shield.block").is_empty()
    })
    .await;
    b.tick(1).await;
    let ev = v.events_since(m);
    assert!(
        hits(&ev, me).is_empty(),
        "arrow went through the raised shield:\n{}",
        quiet(&ev)
    );
    assert_health(&v, 20.0, "shield-blocked arrow");
    // `LivingEntity.actuallyHurt`: `fullyBlocked` skips
    // `dealDefaultKnockback` (LivingEntity.java:1324-1328).
    assert!(
        !ev.iter()
            .any(|e| matches!(&e.pkt, Cb::EntityMotion { id, .. } if *id == me)),
        "a fully blocked arrow must not knock the victim back:\n{}",
        quiet(&ev)
    );
    v.assert_healthy();
}

dual! {
    /// 60 ticks on EASY.
    skeleton_shot_interval_easy_60 / stock_skeleton_shot_interval_easy_60 => skeleton_interval(Diff::Easy);
    /// 60 ticks on NORMAL.
    skeleton_shot_interval_normal_60 / stock_skeleton_shot_interval_normal_60 => skeleton_interval(Diff::Normal);
    /// 40 ticks on HARD.
    skeleton_shot_interval_hard_40 / stock_skeleton_shot_interval_hard_40 => skeleton_interval(Diff::Hard);
    /// Interval fixed when the skeleton spawned.
    skeleton_interval_not_updated_by_difficulty_change / stock_skeleton_interval_not_updated_by_difficulty_change => skeleton_interval_fixed_at_spawn();
    /// Launch speed bounds, uncertainty 10.
    skeleton_arrow_launch_speed_easy / stock_skeleton_arrow_launch_speed_easy => skeleton_launch_speed(Diff::Easy);
    /// Launch speed bounds, uncertainty 6.
    skeleton_arrow_launch_speed_normal / stock_skeleton_arrow_launch_speed_normal => skeleton_launch_speed(Diff::Normal);
    /// Launch speed bounds, uncertainty 2.
    skeleton_arrow_launch_speed_hard / stock_skeleton_arrow_launch_speed_hard => skeleton_launch_speed(Diff::Hard);
    /// EASY arrow hit lattice.
    skeleton_arrow_hit_easy / stock_skeleton_arrow_hit_easy => skeleton_arrow_hit(Diff::Easy);
    /// NORMAL arrow hit lattice.
    skeleton_arrow_hit_normal / stock_skeleton_arrow_hit_normal => skeleton_arrow_hit(Diff::Normal);
    /// HARD arrow hit lattice.
    skeleton_arrow_hit_hard / stock_skeleton_arrow_hit_hard => skeleton_arrow_hit(Diff::Hard);
    /// Shield blocks a skeleton arrow.
    shield_blocks_skeleton_arrow / stock_shield_blocks_skeleton_arrow => shield_blocks_arrow();
}
