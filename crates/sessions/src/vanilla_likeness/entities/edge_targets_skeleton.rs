//! `entities::edge_targets_skeleton` — the skeleton acquisition-range
//! boundary (FOLLOW_RANGE 16, the `Mob.createMobAttributes` default the
//! skeleton does not override) with the bow as the observable "committed"
//! signal, end to end (Awaiting validation).
//!
//! Scope note: bow cadence (60/60/40), arrow speed/uncertainty bounds, arrow
//! attribution and shield interactions are owned by `combat::edge_mobs_skeleton`
//! and are NOT re-asserted here; neither is the creative-switch stop
//! (`ai_deep`). This file owns the RANGE dimension: below/above the
//! acquisition bound.
use super::edge_spawn_support::*;
use super::edge_targets_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

/// VANILLA: `world/entity/monster/skeleton/AbstractSkeleton.java:96-97`
///   `createAttributes` adds only `MOVEMENT_SPEED 0.25` to
///   `Monster.createMonsterAttributes()`, so the skeleton's FOLLOW_RANGE is
///   the base 16.0 (`world/entity/Mob.java:174-175`); the `"{}"`/equipment
///   summon passes `finalize=false` (`SummonCommand.java:46`): no
///   RANDOM_SPAWN_BONUS, bound EXACTLY 16. Acquisition:
///   `AbstractSkeleton.java:91` `NearestAttackableTargetGoal<>(this,
///   Player.class, true)` -> `forCombat().range(16)`, roll 1/5 per eligible
///   tick. Attack: the summoned skeleton carries a bow
///   (`equipment:{mainhand:{id:"minecraft:bow"}}` — loaded through
///   `onEquipItem` -> `reassessWeaponGoal`, `AbstractSkeleton.java:206-213`,
///   which swaps the melee goal for `RangedBowAttackGoal`, prio 4, built with
///   attackRadius 15 / minAttackInterval 20 at `AbstractSkeleton.java:58`,
///   re-set to `getAttackInterval()` = 40 off HARD,
///   `AbstractSkeleton.java:141-160`).
///   `RangedBowAttackGoal.tick` (`ai/goal/RangedBowAttackGoal.java:143-145`):
///   with a target and LOS, `--attackTime <= 0 && seeTime >= -60` starts the
///   bow draw immediately (attackTime begins at -1) and the arrow is fired
///   after a >= 20-tick draw (`performRangedAttack`,
///   `AbstractSkeleton.java:175-187`). The arrow's AddEntity is the
///   observable commitment (a HIT is not a per-seed invariant: EASY
///   `rangedAttackUncertainty` = 14 - 1*4 = 10,
///   `RangedAttackMob.java:10-12`). Arrows track from
///   `clientTrackingRange(4)` x 16 = 64 blocks (`EntityTypes.java:161`,
///   `ChunkMap.java:1281`).
/// PATH: phase 1 — bow skeleton at coordinate 27.5 (gap 27.0; bound 16 +
///   margin 11.0), player at HOME: 40 ticks; a targetless skeleton never
///   starts the bow goal
///   (`canUse` needs a target), so no arrow can exist. Phase 2 — the player
///   steps to the skeleton's OBSERVED position - 8 (west side, keeping the
///   player inside the finite SmolMC world x ∈ [-32, 31]; gap 8, strictly
///   inside 16 for every seed): acquisition -> first bow goal tick starts the
///   draw -> arrow AddEntity within ~21 ticks of acquisition.
/// EXPECT: (1) no arrow AddEntity in the 40-tick phase-1 window and the
///   skeleton still tracked; (2) an arrow AddEntity within 200 ticks of
///   phase 2.
/// WHY: phase 1's worst-case innocent arrow needs two stroll bursts (burst 1
///   moves <= 10 blocks — `DefaultRandomPos.getPos(mob, 10, 7)` — so the
///   27.0 gap stays > 16 after it; burst 2 then carries the skeleton inside
///   the bound): even with both bursts triggering at the earliest possible
///   ticks, the arrow cannot spawn before ~tick 62-90 (arrive ~41 + 6 to
///   cross the bound + 1/5-per-tick roll + >= 20 draw; the burst duration is
///   not precisely bounded from unz), so window 40 keeps a ~22-50-tick
///   margin below the earliest innocent arrow — safe for every realistic
///   seed; the residual is the disclosed bounded-RNG flake class (a
///   pathological earliest-rolls alignment), not an "every seed" guarantee —
///   and an inflated-bound backend (which acquires at 27.0 within ~5 ticks)
///   would fire its first arrow at ~tick 25-30, still inside 40. Phase
///   2's budget: acquisition ~5 expected (1/5 roll per tick —
///   `GoalSelector.tick` evaluates `canUse` every tick) + >= 20 draw + flight
///   into the 64-block arrow tracking range <= ~200. A mid-step acquisition
///   only produces an extra (uncounted, pre-mark) arrow; the 60-tick EASY
///   cadence guarantees further arrows inside the window.
/// DETECTS: a backend that acquires beyond FOLLOW_RANGE 16 and shoots in
///   phase 1 (an inflated bound would acquire within ~5 ticks and fire its
///   first arrow within ~25-30 ticks of the window start — inside 40); a
///   backend that never acquires or never shoots.
/// LIMITS: pre-acquisition stroll is bounded-RNG — the phase-1 window (40) is
///   deliberately below the earliest innocent arrow (~62-90, itself an
///   earliest-rolls alignment with the burst duration not precisely bounded
///   from unz): every realistic seed is safe, and the residual is the
///   disclosed bounded-RNG flake class; the 15-block strafe band is NOT
///   probed — it
///   sits 1 block inside the 16 acquisition bound, so no wire-stable
///   separation exists (a skeleton acquired at 15-16 strafes at once, one
///   acquired below 15 closes <= 1 block first); arrow HIT is not asserted
///   (uncertainty 10 on EASY).
async fn scenario_acquisition_band(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    // Phase 1: beyond the bound — no acquisition, no arrow. The equipment NBT
    // gives the stock skeleton its bow (SmolMC skeletons carry one intrinsically;
    // summon NBT is ignored there, LXM-05 — the arrow signal is the assertion).
    let sk = summon(
        b,
        &c,
        "skeleton",
        [27.5, 64.0, 0.5],
        "{PersistenceRequired:1b,equipment:{mainhand:{id:\"minecraft:bow\",count:1}}}",
    )
    .await;
    let m1 = c.mark();
    b.tick_bulk(40).await;
    let ev1 = c.events_since(m1);
    assert!(
        adds_of(&ev1, "arrow").is_empty(),
        "a skeleton 27.0 blocks away (coordinate 27.5) is beyond the skeleton \
         FOLLOW_RANGE 16: \
         it must not acquire and shoot:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        c.st().entities.contains_key(&sk.id),
        "the skeleton must still be tracked (it has not been removed):\n{}",
        fmt_events(&ev1)
    );
    // Phase 2: inside the bound — acquisition, draw, arrow. Positive evidence
    // for phase 1's negative lives in this same scenario. Step to the
    // OBSERVED skeleton position - 8 (west side: the finite SmolMC world ends
    // at x = 31 and the skeleton sits at ~27.5, so +8 would leave the world —
    // the player would float and be kicked with multiplayer.disconnect.flying)
    // so the final gap is 8 regardless of phase-1 drift.
    let spos = {
        let st = c.st();
        st.entities.get(&sk.id).map(|e| e.pos)
    }
    .expect("the skeleton must be tracked by the player");
    step_player(b, &c, OP, [spos[0] - 8.0, 64.0, spos[2]]).await;
    let m2 = c.mark();
    step_until(
        b,
        &c,
        m2,
        200,
        "the skeleton shoots an arrow once the player is inside its 16-block follow range",
        |ev| !adds_of(ev, "arrow").is_empty(),
    )
    .await;
    c.assert_healthy();
}

dual! {
    skeleton_acquires_only_within_its_sixteen_block_follow_range => scenario_acquisition_band();
}
