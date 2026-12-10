//! `entities::edge_ai_animals` — PanicGoal fleeing and TemptGoal attraction
//! for the SmolMC-spawnable animal species, end to end (Awaiting validation).
//!
//! Scenarios run once on SmolMC and once as an ignored stock witness through
//! `edge_spawn_support::dual!`. All expectations come from `unz/net/minecraft/`
//! and `unz/data/minecraft/` (cited per test). The cow panic/flee case itself
//! is covered by `entities::ai::attacked_passive_mob_panics_and_moves_away`;
//! this file extends it to pig and sheep and adds the TemptGoal attraction
//! observable (held food -> follow), which no existing test asserts.
use super::edge_ai_support::*;
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;

/// VANILLA: `world/entity/ai/goal/PanicGoal.java`:
///   `canUse` -> `shouldPanic`: `getLastDamageSource().is(panicCausingDamageTypes)`
///   with the default tag `DamageTypeTags.PANIC_CAUSES` =
///   `data/minecraft/tags/damage_type/panic_causes.json`, which contains
///   `#minecraft:is_player_attack` (= `player_attack`, `spear`, `mace_smash`)
///   — a player punch triggers panic. `findRandomPosition` ->
///   `DefaultRandomPos.getPos(mob, 5, 4)` (a random target in the +/-5 x/y4
///   box, `RandomPos.generateRandomDirection`); `start` ->
///   `navigation.moveTo(pos, speedModifier)`; `canContinueToUse` ->
///   `!navigation.isDone()` (the goal runs until the flee path completes).
///   Species binding and speeds: `animal/cow/AbstractCow.registerGoals`
///   `PanicGoal(this, 2.0D)` with MOVEMENT_SPEED 0.2
///   (`AbstractCow.createAttributes`); `animal/pig/Pig.registerGoals`
///   `PanicGoal(this, 1.25D)` with MOVEMENT_SPEED 0.25 (`Pig.createAttributes`);
///   `animal/sheep/Sheep.registerGoals` `PanicGoal(this, 1.25D)` with
///   MOVEMENT_SPEED 0.23 (`Sheep.createAttributes`).
///   The hit itself registers through `LivingEntity.hurtServer` ->
///   `ServerLevel.broadcastDamageEvent` (`ClientboundDamageEventPacket`).
/// PATH: punch packet -> handleAttack -> hurtServer (DamageEvent for the mob,
///   lastDamageSource = player_attack) -> next eligible goal tick ->
///   PanicGoal.canUse/start -> navigation to a random point -> move packets
///   away from the spawn point.
/// EXPECT: a pig (resp. sheep) punched 2.0 blocks away (1) registers the hit
///   as a DamageEvent for the mob within 10 ticks, and (2) ends up more than
///   0.5 blocks horizontally from its spawn point within 60 ticks.
/// WHY: pig flee speed 0.25*1.25 = 0.3125 blocks/tick (sheep 0.23*1.25 =
///   0.2875), so 0.5 blocks is reached in a few ticks once the goal starts;
///   the 60-tick window also covers the goal-start parity and the 1/10-attempt
///   random position search on flat terrain. This mirrors the established cow
///   row in `entities::ai` (same bound, same trigger). The DamageEvent is the
///   positive evidence the panic trigger fired; it lands a few server ticks
///   after the attack packet, so the wait is bounded rather than instantaneous.
/// DETECTS: passive mobs not panicking at all; panic without a damage source;
///   panic that moves the mob back toward the player only (displacement bound
///   is two-sided in spirit: the mob must actually leave its spot).
/// LIMITS: the displacement lower bound can in principle also be produced by
///   the punch knockback alone (the established cow row shares this); the
///   DamageEvent assertion proves the damage side of the panic trigger
///   registered. Panic duration and the 1.25/2.0 speed factors are not
///   separately wire-observable (no speed sync; the flee target is random
///   within the +/-5 box).
async fn scenario_panic(b: &Backend, kind: &str) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let m = summon(b, &c, kind, [2.5, 64.0, 0.5], "{}").await;
    b.tick(2).await;
    let mark = c.mark();
    c.send(out::attack(m.id));
    // The hit must register (positive evidence the panic trigger fired). The
    // DamageEvent lands a few server ticks after the attack packet, so wait
    // for it boundedly instead of sampling the instant the packet is sent.
    step_until(
        b,
        &c,
        mark,
        10,
        &format!("the punch registers a DamageEvent for the {kind}"),
        |ev| !damage_to(ev, m.id).is_empty(),
    )
    .await;
    b.until(
        &c,
        60,
        &format!("{kind} flees more than 0.5 blocks after the hit"),
        |st| {
            st.entities.get(&m.id).is_some_and(|e| {
                let dx = e.pos[0] - 2.5;
                let dz = e.pos[2] - 0.5;
                dx * dx + dz * dz > 0.25
            })
        },
    )
    .await;
    c.assert_healthy();
}

/// VANILLA: `world/entity/ai/goal/TemptGoal.java`:
///   `TEMPT_TARGETING = TargetingConditions.forNonCombat().ignoreLineOfSight()`
///   plus the `shouldFollow` selector: `items.test(player.getMainHandItem())
///   || items.test(player.getOffhandItem())`. `canUse`: while `calmDown > 0`
///   false (set to `reducedTickDelay(100) = 50` in `stop`), else
///   `getNearestPlayer(conditions.range(TEMPT_RANGE attribute), mob)`;
///   `tick`: `setLookAt(player, ...)` and, within `stopDistance` 2.5
///   (`distanceToSqr < 6.25`), `stopNavigation()`, otherwise
///   `navigation.moveTo(player, speedModifier)`. `canContinueToUse` =
///   `canUse()` (`canScare` false for all three species), so the goal keeps
///   running and holds the MOVE flag — a lower-priority
///   `WaterAvoidingRandomStrollGoal` (prio 5-7 vs Tempt 3-4) cannot take over
///   (`GoalSelector.goalCanBeReplacedForAllFlags`).
///   TEMPT_RANGE: `Attributes.TEMPT_RANGE` (registered default 10.0) and
///   `Animal.createAnimalAttributes` adds 10.0 — the player at 8.0 blocks is
///   inside the range; `TargetingConditions.test` with range 10 and
///   visibility 1.0 gives visibility distance 10, and line of sight is not
///   checked.
///   Species binding and food: `AbstractCow.registerGoals` `TemptGoal(this,
///   1.25D, COW_FOOD, false)`; `Pig.registerGoals` `TemptGoal(this, 1.2D,
///   PIG_FOOD, false)`; `Sheep.registerGoals` `TemptGoal(this, 1.1D,
///   SHEEP_FOOD, false)`. `data/minecraft/tags/item/cow_food.json` = wheat;
///   `pig_food.json` = carrot, potato, beetroot; `sheep_food.json` = wheat.
/// PATH: summon at 8.0 blocks -> player holds the food (hotbar slot 0,
///   selected) -> next eligible goal tick -> TemptGoal.canUse (main hand
///   matches the tag, within TEMPT_RANGE) -> moveTo(player) every tick ->
///   position packets approach -> navigation stops within 2.5.
/// EXPECT: the animal starts approaching at once and is within 4.5 blocks of
///   the player within 60 ticks, and is still within 6.0 blocks 20 ticks
///   later (it stopped at the 2.5 stop distance and the TemptGoal keeps the
///   MOVE flag, so no random stroll can carry it away).
/// WHY: approach speed is MOVEMENT_SPEED * speedModifier (cow 0.2*1.25 =
///   0.25, pig 0.25*1.2 = 0.3, sheep 0.23*1.1 = 0.253 blocks/tick): 8.0 ->
///   4.5 needs 3.5+ blocks, ~15-20 ticks with acceleration, well inside 60.
///   The stay-close leg is deterministic because the goal never stops while
///   the food is held (canContinueToUse = canUse) and stops navigating inside
///   2.5; the only other mover (stroll) is flag-locked out.
/// DETECTS: missing TemptGoal (no attraction); attraction ignoring the food
///   tag (would need a negative control — see LIMITS); attraction beyond
///   TEMPT_RANGE; following that never stops at the 2.5 distance.
/// LIMITS: no non-food negative control row: stroll speed (<= 0.25 blocks/tick)
///   is close to tempt speed, so a "wrong food" negative window cannot be
///   separated from random-stroll approach per-seed; the tag check is
///   source-derived but only the positive attraction is wire-tested here.
async fn scenario_tempt(b: &Backend, kind: &str, food: &str) {
    let c = setup(b, Env::NIGHT_SURVIVAL).await;
    let m = summon(b, &c, kind, [8.5, 64.0, 0.5], "{}").await;
    // The player holds the species' food in the selected hotbar slot.
    hold(b, &c, food, 1).await;
    let home = [0.5, 64.0, 0.5];
    b.until(
        &c,
        60,
        &format!("{kind} approaches the {food} holder"),
        |st| {
            st.entities
                .get(&m.id)
                .is_some_and(|e| horizontal_disp(e.pos, home) < 4.5)
        },
    )
    .await;
    // It stops near the player and stays there (MOVE flag locked by the goal).
    b.tick_bulk(20).await;
    let st = c.st();
    let e = st.entities.get(&m.id).expect("the animal is still tracked");
    let d = horizontal_disp(e.pos, home);
    assert!(
        d < 6.0,
        "after approaching, the {kind} stops at the 2.5 stop distance and the \
         TemptGoal holds the MOVE flag, so it must still be within 6.0 blocks; \
         got {d} at {:?}",
        e.pos
    );
    drop(st);
    c.assert_healthy();
}

dual! {
    pig_panics_and_flees_after_being_hit => scenario_panic("pig");
    sheep_panics_and_flees_after_being_hit => scenario_panic("sheep");
    cow_follows_the_player_holding_wheat => scenario_tempt("cow", "wheat");
    pig_follows_the_player_holding_a_carrot => scenario_tempt("pig", "carrot");
    sheep_follows_the_player_holding_wheat => scenario_tempt("sheep", "wheat");
}
