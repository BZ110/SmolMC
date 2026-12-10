//! `entities::edge_ai_swell` — Creeper swell/detonation gated on line of
//! sight to the player, end to end (Awaiting validation).
//!
//! Scenarios run once on SmolMC and once as an ignored stock witness through
//! `edge_spawn_support::dual!`. All expectations come from `unz/net/minecraft/`
//! (cited per test).
//!
//! NOTE: the strict 7-block abort band (`SwellGoal.tick` `distanceToSqr > 49.0`)
//! is deliberately NOT re-tested here. It is already covered SmolMC-only by
//! `entities::ai_deep::creeper_swell_aborts_when_player_retreats_beyond_seven_blocks`,
//! and a dual/wire version is not isolatable: `Goal.canContinueToUse` defaults to
//! `canUse` (`world/entity/ai/goal/Goal.java:17-19`), so once the target is past
//! 3 blocks the aborted `SwellGoal` stops and `MeleeAttackGoal`
//! (`Creeper.registerGoals` priority 4) re-approaches and re-swells; the abort
//! itself is only wire-visible through `DATA_SWELL_DIR` (index 16), which SmolMC
//! does not emit reliably (ENT-edge_sync-09). See the area doc.
use super::edge_ai_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;

/// VANILLA: `world/entity/ai/targeting/TargetingConditions.java` `test`
///   (lines 89-95): when `checkLineOfSight` is set (its `forCombat()` default,
///   line 16/24-26) and the targeter is a `Mob`, acquisition fails unless
///   `mob.getSensing().hasLineOfSight(target)` — an eye-to-eye raycast
///   (`LivingEntity.hasLineOfSight` 3556-3568, `ClipContext.Block.COLLIDER`,
///   clear == `HitResult.Type.MISS`) clipped against the collider block shape,
///   so a full-cube `minecraft:glass` in the ray blocks it. `world/entity/ai/goal/target/NearestAttackableTargetGoal.java`
///   builds its conditions as `TargetingConditions.forCombat().range(
///   getFollowDistance())` (line 40); the creeper's follow range is the
///   `FOLLOW_RANGE` attribute 16.0 (`world/entity/Mob.java:175`).
///   `world/entity/monster/Creeper.java` `registerGoals` line 75 adds
///   `NearestAttackableTargetGoal<>(this, Player.class, true)`, and
///   `world/entity/ai/goal/SwellGoal.java` `canUse` (lines 20-24) is false while
///   the creeper has no target, so `Creeper.tick` (lines 130-156) never runs
///   `swell` up to `maxSwell` and never calls `explodeCreeper` (radius
///   `DEFAULT_EXPLOSION_RADIUS` = 3, `Creeper.java:122`).
/// PATH: seal the player inside a full 3-high glass ring (the 3x3 perimeter minus
///   the centre column, so there are no diagonal corner gaps); summon a creeper
///   2.0 blocks east, outside the ring; advance 60 ticks; then remove the ring
///   and wait for the detonation.
/// EXPECT: (1) during the 60 sealed ticks no `Cb::Explode` arrives and the creeper
///   is still tracked; (2) after the ring is removed a `Cb::Explode` with radius
///   3.0 arrives within 90 ticks and the creeper is removed.
/// WHY: every outside position sees the centre only through a ring perimeter cell
///   (corners included), so the acquisition raycast always hits glass and the
///   creeper can never target, swell, or explode while sealed; the ring is 3 high
///   so the 1.7-block creeper cannot climb it and the centre column stays air so
///   the sealed player does not suffocate. Sealing before summoning also removes
///   the race where the creeper — spawned inside the 3.0-block swell-start range
///   — could complete a 30-tick swell while the 24 ring blocks are still being
///   placed. The explosion is the one detonation
///   signal both backends emit reliably — SmolMC drops the per-creeper
///   `entity.creeper.primed` sound and the `DATA_SWELL_DIR` metadata (observed:
///   a sealed-run creeper emitted neither yet still detonated; ENT-edge_sync-09),
///   so gating on those would mask the LOS branch instead of testing it.
/// DETECTS: a creeper that acquires, swells or explodes without line of sight to
///   the player; glass failing to block the acquisition raycast.
/// LIMITS: the in-window stroll is a random walk, but the sealed ring blocks
///   LOS from every cell the creeper can reach outside it, so the 60-tick window
///   is not position-sensitive; phase 2's approach is bounded by the 16-block
///   follow range and the 90-tick window. The explosion centre is not asserted
///   (SmolMC reports y 64.49 vs vanilla 64.0, CMB-edge_mobs-05). The player is
///   inside the 6-block double radius when it detonates and takes blast damage
///   (survival difficulty) but survives, so the test ends with `assert_healthy`.
async fn scenario_swell_los(b: &Backend) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;

    // Phase 1: seal the player in a full glass ring FIRST, then summon the
    // creeper 2.0 blocks east, outside it. Sealing first removes the race
    // where the creeper — spawned inside the 3.0-block swell-start range —
    // could complete a 30-tick swell while the 24 ring blocks are still being
    // placed. With the ring up from the start, the acquisition LOS test fails
    // on every tick, so the creeper must not swell or explode.
    let ring = pen(&[[0, 0]], 64);
    blocks(b, &ring, "glass").await;
    let cr = summon(b, &c, "creeper", [2.5, 64.0, 0.5], "{}").await;
    let m1 = c.mark();
    b.tick_bulk(60).await;
    b.quiet().await;
    let ev1 = c.events_since(m1);
    assert!(
        !ev1.iter().any(|e| matches!(e.pkt, Cb::Explode { .. })),
        "a creeper that cannot see the player must not swell or explode \
         behind the sealed glass ring:\n{}",
        fmt_events(&ev1)
    );
    assert!(
        c.st().entities.contains_key(&cr.id),
        "the creeper must still be tracked (it has not detonated):\n{}",
        fmt_events(&ev1)
    );

    // Phase 2: unseal the ring. Line of sight returns, so the creeper acquires,
    // swells and detonates. Gate on the explosion — the reliable signal.
    blocks(b, &ring, "air").await;
    let m2 = c.mark();
    step_until(
        b,
        &c,
        m2,
        90,
        "creeper explodes once it can see the player",
        |ev| {
            ev.iter().any(
                |e| matches!(&e.pkt, Cb::Explode { radius, .. } if (*radius - 3.0).abs() < 0.01),
            )
        },
    )
    .await;
    b.quiet().await;
    assert!(
        !c.st().entities.contains_key(&cr.id),
        "the exploded creeper must be removed"
    );
    c.assert_healthy();
}

dual! {
    creeper_swell_requires_line_of_sight_to_the_player => scenario_swell_los();
}
