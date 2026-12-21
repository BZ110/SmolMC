//! Arrow hits on a MOB victim: `PLAYER_HURT_ENTITY` fires for ANY victim, so
//! a player shooter earns Take Aim (`adventure/shoot_arrow`) on a mob too.
//! Awaiting independent validation.

use super::pvp_layers::prepare;
use super::pvp_support::{chat_with_key, equip};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// The announcement translate key (`AdvancementType.TASK.createAnnouncement`).
const TASK: &str = "chat.type.advancement.task";
/// `Advancement.decorateName` renders the TASK title inside
/// `chat.square_brackets`; the harness `plain()` form (as in
/// pvp_scoreboard.rs, proven on both backends).
const TAKE_AIM: &str = "chat.type.advancement.task[PvpAttacker,chat.square_brackets[advancements.adventure.shoot_arrow.title]]";

/// Bystander position: 3 blocks north of A, OFF the +x firing line (a player
/// on the line would intercept the arrow — `sim_find_arrow_target` runs
/// before the mob search).
const BYSTANDER_POS: [f64; 3] = [0.5, 64.0, 3.0];

/// One fully-drawn arrow at the NoAI zombie standing at `B_POS`: hold, 30
/// ticks of charge (bow full charge is 20 ticks), release, 12 ticks of flight
/// (2 blocks at bow speed). Returns the zombie's tracked health afterwards.
async fn shoot_zombie(b: &Backend, a: &Client, z: i32, hold_seq: i32) -> Option<f32> {
    a.send_all(vec![
        out::use_item(0, hold_seq, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(30).await;
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, hold_seq + 1),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(12).await;
    tracked_health(a, z)
}

/// VANILLA: `world/entity/LivingEntity.java` `hurtServer` end-of-hurt block:
/// `source.getEntity() instanceof ServerPlayer` fires
/// `CriteriaTriggers.PLAYER_HURT_ENTITY.trigger` for ANY victim — there is no
/// victim-type gate. `data/minecraft/advancement/adventure/shoot_arrow.json`
/// (criterion `shot_arrow`) has ONLY a damage condition: damage type in
/// `#minecraft:is_projectile` (`data/minecraft/tags/damage_type/is_projectile.json`
/// includes `minecraft:arrow`) and direct entity in the `#minecraft:arrows`
/// ENTITY_TYPE tag (`data/minecraft/tags/entity_type/arrows.json`: `arrow`,
/// `spectral_arrow`) — NO victim condition
/// (`advancements/triggers/PlayerHurtEntityTrigger.java` `TriggerInstance.matches`:
/// the optional `entity` condition is absent). `server/PlayerAdvancements.java`
/// `award`: announces a first completion once, to ALL players, while
/// `show_advancement_messages` is on.
/// PATH: A (PvpAttacker) shoots a fully-drawn arrow at a NoAI zombie at
/// B_POS; D (PvpDefender) watches from off the firing line. Two shots.
/// EXPECT: shot 1: the zombie's tracked health drops below 20 (the hit
/// landed), and BOTH players receive exactly one Take Aim task announcement
/// and no deflect announcement (the victim is a mob: `ENTITY_HURT_PLAYER`
/// needs a player victim and a mob cannot block). Shot 2 (after the 20-tick
/// damage cooldown has expired): the health drops again (the hit landed) and
/// NOTHING is announced — once per criterion.
/// WHY: `PlayerAdvancements.award` announces only `!wasDone && isDone`; the
/// second completed hit finds the criterion already done. Health drops are
/// asserted only as strict decreases: exact arrow damage against armor is a
/// separate slice (the zombie's 2 armor points and the velocity-scaled arrow
/// damage make the exact value a damage-matrix concern, not this witness's).
/// DETECTS: an award wired only into the player-victim path (mob hits silent),
/// a victim-type condition that does not exist in vanilla, a deflect
/// announcement for a mob victim, and re-announcing an earned criterion.
/// LIMITS: default `show_advancement_messages`; the zombie is NoAI at B_POS;
/// the exact damage is not asserted; an armor-stand victim is a different
/// branch (not covered here).
async fn arrow_on_mob(b: &Backend) {
    let (a, d) = prepare(b, YAW_POS_X, &[], &[]).await;
    // Move the bystander OFF the firing line so the arrow cannot hit it.
    b.move_player(&d, "PvpDefender", BYSTANDER_POS, Some((YAW_POS_X, 0.0)))
        .await;
    b.until(&a, 10, "PRECONDITION defender tracked after move", |st| {
        st.entities.contains_key(&d.entity())
    })
    .await;
    equip(
        b,
        &a,
        "PvpAttacker",
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 4)],
    )
    .await;
    let z = b.summon_mob(&a, "zombie", B_POS).await;
    assert_eq!(
        tracked_health(&a, z),
        Some(20.0),
        "PRECONDITION zombie at full health (20 = Monster.createMonsterAttributes): {}",
        tail(&a, 20)
    );

    // Round 0: the hit lands and announces Take Aim once, to every player.
    let am = a.mark();
    let dm = d.mark();
    let health0 = shoot_zombie(b, &a, z, 2).await;
    assert!(
        health0.is_some_and(|h| h < 20.0),
        "PRECONDITION shot 1 landed: tracked health {health0:?}:\n{}",
        tail(&a, 30)
    );
    let mut want = vec![TAKE_AIM.to_owned()];
    let mut seen_a = chat_with_key(&a.events_since(am), TASK);
    let mut seen_d = chat_with_key(&d.events_since(dm), TASK);
    seen_a.sort();
    seen_d.sort();
    want.sort();
    assert_eq!(seen_a, want, "shooter sees the mob-victim announcement");
    assert_eq!(
        seen_d, want,
        "bystander sees the broadcast and NO deflect (the victim is a mob: \
         `ENTITY_HURT_PLAYER` needs a player victim)"
    );

    // Round 1: past the damage cooldown; the hit lands, announces nothing.
    b.tick_bulk(20).await;
    let health1 = shoot_zombie(b, &a, z, 4).await;
    assert!(
        health1.is_some_and(|h| h < health0.expect("round 0 health")),
        "PRECONDITION shot 2 landed: tracked health {health1:?} < {health0:?}"
    );
    let seen_a = chat_with_key(&a.events_since(a.mark()), TASK);
    let seen_d = chat_with_key(&d.events_since(d.mark()), TASK);
    assert_eq!(
        seen_a,
        Vec::<String>::new(),
        "second hit is silent (shooter)"
    );
    assert_eq!(
        seen_d,
        Vec::<String>::new(),
        "second hit is silent (bystander)"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: as above, plus `PlayerAdvancements` state is per PLAYER, not per
/// victim kind: the `shot_arrow` criterion completes once for the shooter
/// whichever victim type landed the first hit.
/// PATH: A first hits the PLAYER victim D (the implemented player path), then
/// hits the zombie at B_POS.
/// EXPECT: the player hit announces Take Aim once to both players; the
/// subsequent mob hit announces NOTHING (the criterion is already done).
/// WHY: `award` grants `progress.grantProgress` idempotently and announces
/// only on the `!wasDone && isDone` transition — victim type is irrelevant.
/// DETECTS: a mob-path award that keeps a SEPARATE per-victim progress state
/// (the mob hit would re-announce), and an award wired only into the
/// player-victim path (the first hit would be silent).
/// LIMITS: as `arrow_on_mob`; D takes one unblocked arrow hit (its health is
/// not asserted — exact player-arrow damage is a separate slice).
async fn take_aim_shared_across_victims(b: &Backend) {
    let (a, d) = prepare(b, YAW_POS_X, &[], &[]).await;
    equip(
        b,
        &a,
        "PvpAttacker",
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 4)],
    )
    .await;
    // Hit 1: the PLAYER victim D at B_POS (on the firing line).
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::use_item(0, 2, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(30).await;
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 3),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(12).await;
    let mut seen_a = chat_with_key(&a.events_since(am), TASK);
    let mut seen_d = chat_with_key(&d.events_since(dm), TASK);
    let mut want = vec![TAKE_AIM.to_owned()];
    seen_a.sort();
    seen_d.sort();
    want.sort();
    assert_eq!(seen_a, want, "the PLAYER hit announces Take Aim");
    assert_eq!(seen_d, want, "the broadcast reaches the victim too");

    // Hit 2: the mob victim — the shared criterion is already done.
    b.move_player(&d, "PvpDefender", BYSTANDER_POS, Some((YAW_POS_X, 0.0)))
        .await;
    b.until(&a, 10, "PRECONDITION defender tracked after move", |st| {
        st.entities.contains_key(&d.entity())
    })
    .await;
    b.tick_bulk(20).await;
    let z = b.summon_mob(&a, "zombie", B_POS).await;
    assert_eq!(
        tracked_health(&a, z),
        Some(20.0),
        "PRECONDITION zombie at full health"
    );
    let am = a.mark();
    let dm = d.mark();
    let health = shoot_zombie(b, &a, z, 4).await;
    assert!(
        health.is_some_and(|h| h < 20.0),
        "PRECONDITION the mob hit landed: tracked health {health:?}:\n{}",
        tail(&a, 30)
    );
    let seen_a = chat_with_key(&a.events_since(am), TASK);
    let seen_d = chat_with_key(&d.events_since(dm), TASK);
    assert_eq!(
        seen_a,
        Vec::<String>::new(),
        "the mob hit must NOT re-announce the shared criterion"
    );
    assert_eq!(seen_d, Vec::<String>::new(), "nor to the bystander");
    a.assert_healthy();
    d.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn arrow_hit_on_mob_announces_take_aim_once() {
    arrow_on_mob(&Backend::smolmc(Spec::survival()).await).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_arrow_hit_on_mob_announces_take_aim_once() {
    arrow_on_mob(&Backend::stock("smolmc-flat").await).await;
}
#[tokio::test(start_paused = true)]
async fn take_aim_criterion_is_shared_across_victim_kinds() {
    take_aim_shared_across_victims(&Backend::smolmc(Spec::survival()).await).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_take_aim_criterion_is_shared_across_victim_kinds() {
    take_aim_shared_across_victims(&Backend::stock("smolmc-flat").await).await;
}
