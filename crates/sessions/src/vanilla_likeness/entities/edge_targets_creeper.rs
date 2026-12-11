//! `entities::edge_targets_creeper` — the creeper acquisition-range boundary
//! (FOLLOW_RANGE 16, the `Mob.createMobAttributes` default the creeper does
//! not override) probed end to end (Awaiting validation).
//!
//! Scope note: the swell LOS gate is owned by `edge_ai_swell`, the strict
//! 7-block swell-abort band by `entities::ai_deep`, and blast DAMAGE/radius
//! by `combat::edge_mobs_explosions` — none of those are re-asserted here.
//! This file owns the RANGE dimension: below/above the acquisition bound,
//! using the explosion as the observable "committed" signal.
use super::edge_spawn_support::*;
use super::edge_targets_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;

/// VANILLA: `world/entity/monster/Creeper.java:79-81` `createAttributes` adds
///   only `MOVEMENT_SPEED 0.25` to `Monster.createMonsterAttributes()`
///   (`world/entity/monster/Monster.java:116-118` =
///   `Mob.createMobAttributes().add(ATTACK_DAMAGE)`), so the creeper's
///   FOLLOW_RANGE is the base 16.0 (`world/entity/Mob.java:174-175`). The
///   `"{}"` summon passes `finalize=false` (`SummonCommand.java:46`): no
///   RANDOM_SPAWN_BONUS, bound EXACTLY 16. Acquisition:
///   `Creeper.java:75` `NearestAttackableTargetGoal<>(this, Player.class,
///   true)` -> `TargetingConditions.forCombat().range(16)` (mustSee; sight is
///   clear on flat ground); roll 1/5 per tick — `GoalSelector.tick`
///   evaluates `canUse` every tick (`NearestAttackableTargetGoal.java:43-51`).
///   `SwellGoal.canUse` (`ai/goal/SwellGoal.java:20-24`) needs a live target
///   within `distanceToSqr < 9.0`; `Creeper.tick` runs the fuse to
///   `explodeCreeper` (radius = the instance field `explosionRadius`,
///   default 3, `Creeper.java:58`, NBT default `:122`, applied at `:241-244`).
/// PATH: phase 1 — creeper at coordinate 27.5 (gap 27.0; bound 16 + margin
///   11.0), player at HOME:
///   120 ticks; a targetless creeper only strolls
///   (`WaterAvoidingRandomStrollGoal`, `Creeper.java:72`, 1/60 per tick,
///   `RandomStrollGoal.canUse`), so the worst realistic drift stays outside
///   the bound inside the window (see WHY). Phase 2 — the player steps to the
///   creeper's OBSERVED position - 8 (west side, keeping the player inside
///   the finite SmolMC world x ∈ [-32, 31]; gap 8 +- sync staleness, strictly
///   inside 16 for every seed): the creeper acquires, `MeleeAttackGoal`
///   (prio 4, speed 0.25) closes to the 3-block swell band, swells 30 ticks
///   and detonates.
/// EXPECT: (1) no `Cb::Explode` (radius 3.0) in the 120-tick phase-1 window
///   and the creeper still tracked; (2) a `Cb::Explode` with radius 3.0 within
///   250 ticks of phase 2 and the creeper removed.
/// WHY: phase 1's worst-case innocent detonation needs two early stroll
///   bursts, each carrying the creeper a full 10 blocks toward the player
///   (`DefaultRandomPos.getPos(mob, 10, 7)`), to reach 7.0 (27.0 - 20) by
///   ~tick 115, then ~16 to close to 3 and 30 of fuse: >= ~161 ticks > 120,
///   and two aligned
///   full-length strolls are far outside a typical seed (one burst expected
///   per 60 ticks). Phase 2's budget from the mark: acquisition roll <= ~150
///   worst (P(0.8^29) ~ 1.6e-3) + closing 8 -> 3 (20 ticks at 0.25; ~42 at
///   SmolMC's 0.12) + 30-tick fuse <= ~222 < 250. The observed-position step
///   target makes phase 2 independent of phase-1 drift. The player stands
///   ~3 blocks from the detonation and takes blast damage (EASY); the
///   assertions are the Explode packet and the removal, not health.
/// DETECTS: a backend whose swell/blast triggers WITHOUT the 3-block closing
///   (an immediate detonation at gap 27.0 — a broken swell-band
///   implementation; `SwellGoal.canUse` needs `distanceToSqr < 9.0`,
///   `SwellGoal.java:20-24`); a backend that never acquires (no phase-2
///   explosion); a wrong blast radius. NOT DETECTED: a moderately inflated
///   acquisition bound — even after acquiring, the creeper must close
///   27.0 -> 3 (~96 ticks at 0.25) plus the 30-tick fuse (~131 ticks total)
///   versus the 120-tick window, so its detonation lands OUTSIDE phase 1
///   whatever the bound value; the real 16-vs-35 defect is hunted by the
///   zombie band test (T1).
/// LIMITS: pre-acquisition stroll is bounded-RNG — the phase-1 window (120)
///   is deliberately shorter than the worst-case innocent detonation (~161),
///   so a backend with a moderately inflated bound would typically detonate
///   after the window and is NOT caught by this row (the zombie band test
///   covers the real 16-vs-35 defect); the explosion centre y is not asserted
///   (CMB-edge_mobs-05); `move_player` steps one world tick each, so a
///   mid-step acquisition in phase 2 only accelerates the (already expected)
///   detonation — the 30-tick fuse cannot complete mid-step because the
///   player is inside the 3-block band for at most a tick or two per step.
async fn scenario_acquisition_band(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    // Phase 1: beyond the bound — no acquisition, no detonation.
    let cr = summon(b, &c, "creeper", [27.5, 64.0, 0.5], "{}").await;
    let m1 = c.mark();
    b.tick_bulk(120).await;
    let ev1 = c.events_since(m1);
    assert!(
        !ev1.iter()
            .any(|e| matches!(&e.pkt, Cb::Explode { radius, .. } if (*radius - 3.0).abs() < 0.01)),
        "a creeper 27.0 blocks away (coordinate 27.5) is beyond the creeper \
         FOLLOW_RANGE 16: it must not acquire, swell or explode:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        c.st().entities.contains_key(&cr.id),
        "the creeper must still be tracked (it has not detonated):\n{}",
        fmt_events(&ev1)
    );
    // Phase 2: inside the bound — acquisition, approach, swell, detonation.
    // Positive evidence for phase 1's negative lives in this same scenario.
    // Step to the OBSERVED creeper position - 8 (west side: the finite SmolMC
    // world ends at x = 31 and the creeper sits at ~27.5, so +8 would leave
    // the world — the player would float and be kicked with
    // multiplayer.disconnect.flying) so the final gap is 8 regardless of
    // phase-1 drift and the player stays in-world.
    let cpos = {
        let st = c.st();
        st.entities.get(&cr.id).map(|e| e.pos)
    }
    .expect("the creeper must be tracked by the player");
    step_player(b, &c, OP, [cpos[0] - 8.0, 64.0, cpos[2]]).await;
    let m2 = c.mark();
    step_until(
        b,
        &c,
        m2,
        250,
        "the creeper detonates once the player is inside its 16-block follow range",
        |ev| {
            ev.iter().any(
                |e| matches!(&e.pkt, Cb::Explode { radius, .. } if (*radius - 3.0).abs() < 0.01),
            )
        },
    )
    .await;
    let ev2 = c.events_since(m2);
    assert!(
        !c.st().entities.contains_key(&cr.id),
        "the exploded creeper must be removed:\n{}",
        fmt_events(&ev2)
    );
    c.assert_healthy();
}

dual! {
    creeper_acquires_only_within_its_sixteen_block_follow_range => scenario_acquisition_band();
}
