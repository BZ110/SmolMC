//! `entities::edge_targets_wolf` — the owner-retaliation RANGE dimension:
//! `OwnerHurtByTargetGoal` acquires the owner's attacker with
//! `TargetingConditions.DEFAULT` — NO range bound, but line of sight IS
//! required. End to end (Awaiting validation).
//!
//! Scope note: the retaliation TRIGGER itself (tamed wolf bites the owner's
//! attacker) is owned by `combat::edge_mobcfg_hostiles::wolf_defends_owner`
//! and is NOT re-asserted here; taming-chance RNG is out of scope (the wolf
//! is made tame through the `Owner` NBT). This file tests the LOS gate that
//! `TargetingConditions.DEFAULT` imposes on the same trigger.
use super::edge_ai_support::*;
use super::edge_spawn_support::*;
use super::edge_targets_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;

/// VANILLA: `world/entity/ai/goal/target/OwnerHurtByTargetGoal.java:23-45`
///   `canUse`: a tame, non-sitting wolf whose owner has a
///   `getLastDamageSource(100)` (age <= 100 game ticks,
///   `LivingEntity.java:1553-1555`: `gameTime - lastDamageStamp > timeout ->
///   null`) that is not `#minecraft:no_wolf_retaliation`, then
///   `canAttack(owner.getLastHurtByMob(), TargetingConditions.DEFAULT)`.
///   `TargetingConditions.DEFAULT` (`ai/targeting/TargetingConditions.java:12`)
///   is `forCombat()` with range left at -1 — the range check at lines 79-87
///   is SKIPPED (retaliation is unbounded in distance) — but
///   `checkLineOfSight` stays TRUE: lines 89-95 require
///   `mob.getSensing().hasLineOfSight(target)` — an eye-to-eye COLLIDER
///   raycast, clear only on MISS (`LivingEntity.java:3556-3569`). A full-cube
///   block in the ray blocks it. `start` sets the wolf's target to the
///   attacker; `Wolf.registerGoals` (`world/entity/animal/wolf/Wolf.java:133`)
///   gives it `MeleeAttackGoal(this, 1.0D, true)` (speed 1.0 x 0.30 MOVEMENT
///   SPEED, `Wolf.java:206-208`) and the bite lands inside the melee reach
///   (`Mob.isWithinMeleeAttackRange`, `Mob.java:1459-1475`).
///   The `Owner` NBT makes the summoned wolf tame
///   (`TamableAnimal.readAdditionalSaveData`; the same fixture pattern as
///   `combat::edge_mobcfg_hostiles::wolf_defends_owner`); the player's punch
///   is not raycast-checked (`ServerGamePacketListenerImpl.handleAttack` ->
///   `AttackRange.isInRange`, reach <= 6.0), so the wall does not block it.
/// PATH: wall of stone at x=1 between the wolf (-2.5) and the striker (3.5),
///   owner at HOME (0.5) -> the striker punches the owner (registers:
///   DamageEvent for the owner — positive evidence the owner-hurt machinery
///   is live) -> 60 ticks: the wolf sees no attacker (wall), so
///   `OwnerHurtByTargetGoal.canUse` fails every target-goal tick -> no
///   DamageEvent for the striker -> the wall is removed (the punch is only
///   ~60-68 ticks old, inside the 100-tick damage-source window) -> LOS
///   returns -> the wolf targets the striker and bites within 150 ticks.
/// EXPECT: (1) during the 60 blocked ticks no DamageEvent with the striker
///   as victim and the wolf as cause; (2) after the wall is removed, such a
///   DamageEvent within 150 ticks and the striker's health drops.
/// WHY: the wall is 3 high at the only cell between the two players' eye
///   lines, so every wolf->striker ray clips it (MISS never occurs); the
///   punch distance (3.0 blocks centre-to-centre, eye-to-AABB ~2.4) is inside
///   the 6.0 attack reach and needs no sight. Phase 2 fires while the damage
///   source is fresh (60 <= 100); the wolf closes ~4.6 blocks to the 1.4283
///   melee axis threshold at 0.30 blocks/tick (~16 ticks) plus the <= 20-tick
///   goal throttle — far inside 150.
/// DETECTS: a backend whose owner-retaliation ignores the LOS gate (wolf
///   bites through the wall); a backend whose retaliation is range-limited
///   below the (unbounded) vanilla rule in a way that also blocks this
///   short-range case; a backend whose wolves never retaliate.
/// LIMITS: SmolMC cannot summon a wolf at all (exactly 6 mob kinds,
///   `replication/mobs.rs:43-64`): the scenario panics at the top with an
///   explicit MISSING FUNCTIONALITY fixture failure (the combat slice's
///   `summon_configured` pattern; same root cause as CMB-edge_mobs-07
///   (extended)) — a documented setup mask, not a range result; the stock
///   witness validates the whole scenario. The wall
///   blocks only the wolf->striker ray; the striker->owner punch is
///   range-checked, not raycast-checked. EASY: the bite scales to 3 damage
///   (ATTACK_DAMAGE 4.0), the striker survives one bite.
async fn scenario_owner_retaliation_los(b: &Backend) {
    // Documented setup mask (MISSING class, same root cause as
    // CMB-edge_mobs-07 (extended) in the combat slice): SmolMC cannot spawn
    // a wolf at all — `/summon minecraft:wolf` replies
    // `commands.summon.failed` because `MobKind`
    // (`crates/sessions/src/replication/mobs.rs:43-64`) covers only
    // cow/pig/sheep/zombie/skeleton/creeper, and `Service::spawn_mob` takes
    // only kind + position. The full scenario below (the owner-hurt LOS
    // gate) runs unchanged on stock.
    if !b.is_stock() {
        panic!(
            "MISSING FUNCTIONALITY: cannot summon wolf (vanilla `/summon minecraft:wolf ... {{Owner NBT}}`, SummonCommand.createEntity -> EntityType.loadEntityRecursive; SmolMC replies commands.summon.failed — MobKind has no wolf; the owner-retaliation LOS gate is untestable on SmolMC until wolf spawning exists)"
        );
    }
    let owner = setup(b, Env::NIGHT_SURVIVAL).await;
    // F-10: EASY is load-bearing for the bite's damage scale; asserted on the
    // stock side (the SmolMC side is fixture-masked above, so it never
    // reaches here).
    assert_eq!(
        owner.observed_difficulty(),
        Some(1),
        "PRECONDITION: a joining player receives ChangeDifficulty(EASY = 1)"
    );
    let owner_id = owner.entity();
    let striker = b.join("Striker").await;
    let striker_id = striker.entity();
    // Wall between wolf and striker; wolf west, striker east of the owner.
    let wall = [[1, 64, 0], [1, 65, 0], [1, 66, 0]];
    blocks(b, &wall, "stone").await;
    step_player(b, &striker, "Striker", [3.5, 64.0, 0.5]).await;
    let wolf = summon(
        b,
        &owner,
        "wolf",
        [-2.5, 64.0, 0.5],
        &owned_wolf_nbt(owner.uuid()),
    )
    .await;

    // The striker punches the owner: range-checked, not raycast-checked, so
    // the wall does not block it. The DamageEvent for the owner is the
    // positive evidence that the owner-hurt machinery is live.
    let m_hit = striker.mark();
    striker.send(out::attack(owner_id));
    step_until(
        b,
        &striker,
        m_hit,
        10,
        "the striker's punch registers as a DamageEvent for the owner",
        |ev| !damage_to(ev, owner_id).is_empty(),
    )
    .await;

    // Phase 1: blocked — the wolf cannot see the attacker.
    let m1 = striker.mark();
    b.tick_bulk(60).await;
    let ev1 = striker.events_since(m1);
    assert!(
        damage_from(&ev1, striker_id, wolf.id).is_empty(),
        "the tamed wolf must not retaliate against an attacker it cannot \
         see (OwnerHurtByTargetGoal uses TargetingConditions.DEFAULT: \
         checkLineOfSight stays true, range stays -1):\n{}",
        fmt_events(&ev1)
    );
    assert!(
        owner.st().entities.contains_key(&wolf.id),
        "the wolf must still be tracked (it has not bitten):\n{}",
        fmt_events(&ev1)
    );

    // Phase 2: unblocked — LOS returns while the damage source is still
    // fresh (age ~60-68 <= 100), so the wolf targets and bites the striker.
    blocks(b, &wall, "air").await;
    let m2 = striker.mark();
    step_until(
        b,
        &striker,
        m2,
        150,
        "the tamed wolf bites the attacker once it can see it",
        |ev| !damage_from(ev, striker_id, wolf.id).is_empty(),
    )
    .await;
    let ev2 = striker.events_since(m2);
    assert!(
        !health_below(&ev2, 20.0).is_empty(),
        "the wolf's bite must drop the striker's health:\n{}",
        fmt_events(&ev2)
    );
    owner.assert_healthy();
    striker.assert_healthy();
}

dual! {
    wolf_owner_retaliation_requires_line_of_sight_to_the_attacker => scenario_owner_retaliation_los();
}
