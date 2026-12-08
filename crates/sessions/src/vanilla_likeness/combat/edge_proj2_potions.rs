//! Splash and lingering potions on players: distance scaling, the query
//! box edge, instant harming, and the lingering cloud's timeline.
//! Awaiting independent validation.

use super::edge_proj_support::{damage_type, removed};
use super::edge_proj2_support::*;
use super::pvp_layers::prepare;
use super::pvp_support::{added, effect_updates, equip};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const SPLASH_POISON: &str = "splash_potion[potion_contents={potion:\"minecraft:poison\"}]";
const SPLASH_HARMING: &str = "splash_potion[potion_contents={potion:\"minecraft:harming\"}]";
const LINGERING_POISON: &str = "lingering_potion[potion_contents={potion:\"minecraft:poison\"}]";
const LINGERING_HARMING: &str = "lingering_potion[potion_contents={potion:\"minecraft:harming\"}]";
/// Behind the target on the throw line: x gap 1.875 to the potion box.
const NEAR: [f64; 3] = [4.5, 64.0, 0.5];
/// Just inside the `inflate(4, 2, 4)` query box (body min x 6.22 < 6.225).
const EDGE_IN: [f64; 3] = [6.52, 64.0, 0.5];
/// Just outside it (body min x 6.23), although `distSqr < 16` with the
/// margin-inflated box.
const EDGE_OUT: [f64; 3] = [6.53, 64.0, 0.5];

/// Uses the main-hand potion along +x with pitch 20 (`xRot + yOffset = 0`:
/// a level throw) and steps `ticks` ticks.
async fn throw_potion(b: &Backend, a: &Client, ticks: u64) {
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 20.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    for _ in 0..ticks {
        b.tick(1).await;
    }
}

fn poison_of(events: &[Event], id: i32) -> Vec<(i32, i32)> {
    let poison = vanilla::mob_effect("poison");
    effect_updates(events, id)
        .into_iter()
        .filter(|(e, _, _)| *e == poison)
        .map(|(_, amp, dur)| (amp, dur))
        .collect()
}

/// VANILLA: ThrowablePotionItem.use (`spawnProjectileFromRotation(...,
///   -20.0F, 0.5F, 1.0F)`); ThrowableProjectile.tick (gravity 0.05, inertia
///   0.99F, hit test on the move vector with `computeMargin`);
///   AbstractThrownPotion.onHit → ThrownSplashPotion.onHitAsPotion
///   (`potionAabb` = the potion box moved to the hit point; candidates
///   from `getEntitiesOfClass(LivingEntity, potionAabb.inflate(4, 2,
///   4))`; `dist = potionAabb.distanceToSqr(entity box inflated by the
///   margin)`; if `dist < 16`: `scale = 1 - sqrt(dist) / 4`; duration
///   `(int)(scale * d * durationScale + 0.5)` (splash scale 1.0F); kept
///   only if `!endsWithin(20)`); Potions.POISON (900 ticks, amplifier 0);
///   ServerPlayer.onEffectAdded (UpdateMobEffect to the player).
/// PATH: thrower at A_POS, target at B_POS, players at x 4.5 and 6.52 on
///   the throw line behind the target; the potion hits the target's -x
///   face on its 4th tick (margin 0.1).
/// EXPECT (ported per player, `splash_outcome`): direct hit 900; thrower
///   (x gap 1.075) 658; x 4.5 (gap 1.875) 478; x 6.52 (gap 3.895) 24.
/// WHY: the hit point's x is the inflated face for every spread outcome,
///   and the margin cancels in every x gap; y and z overlap.
/// DETECTS: unscaled splash durations, distance measured between centres,
///   a direct hit not at full strength, the thrower excluded.
async fn splash_poison(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(b, &a, "PvpAttacker", &[(HOTBAR0, SPLASH_POISON, 1)]).await;
    let near = extra(b, "PotionNear", NEAR, YAW_NEG_X, &[]).await;
    let edge = extra(b, "PotionEdge", EDGE_IN, YAW_NEG_X, &[]).await;
    let players = [
        (&a, A_POS, "thrower"),
        (&d, B_POS, "target"),
        (&near, NEAR, "x 4.5"),
        (&edge, EDGE_IN, "x 6.52"),
    ];
    let marks: Vec<usize> = players.iter().map(|(c, _, _)| c.mark()).collect();
    throw_potion(b, &a, 8).await;
    let ae = a.events_since(marks[0]);
    let potion = added(&ae, "splash_potion");
    assert_eq!(potion.len(), 1, "one splash potion:\n{}", quiet(&ae));
    assert!(removed(&ae, potion[0].0), "the potion breaks");
    for ((c, feet, what), m) in players.iter().zip(marks) {
        let (dur, _) = splash_outcome(B_POS, *feet);
        let want = if dur > 0 { vec![(0, dur)] } else { vec![] };
        assert_eq!(
            poison_of(&c.events_since(m), c.entity()),
            want,
            "splash poison on the {what}"
        );
    }
    for (c, _, _) in players {
        c.assert_healthy();
    }
}

/// VANILLA: as `splash_poison`; Level.getEntitiesOfClass (entities whose
///   own box intersects `potionAabb.inflate(4, 2, 4)`).
/// PATH: one player at x 6.53 (body min x 6.23, beyond the query edge
///   6.225) behind the target.
/// EXPECT: that player gets no poison although its margin-inflated
///   distance (3.905) is below 4; the target still gets 900.
/// DETECTS: a pure `distSqr < 16` radius check without the query box.
async fn splash_outside_query(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(b, &a, "PvpAttacker", &[(HOTBAR0, SPLASH_POISON, 1)]).await;
    let far = extra(b, "PotionEdge", EDGE_OUT, YAW_NEG_X, &[]).await;
    assert_eq!(
        splash_outcome(B_POS, EDGE_OUT),
        (0, 0),
        "test design: outside the query box"
    );
    let (dm, fm) = (d.mark(), far.mark());
    throw_potion(b, &a, 8).await;
    assert_eq!(
        poison_of(&d.events_since(dm), d.entity()),
        vec![(0, 900)],
        "direct hit at full strength"
    );
    assert_eq!(
        poison_of(&far.events_since(fm), far.entity()),
        vec![],
        "no poison beyond the query box"
    );
    a.assert_healthy();
    d.assert_healthy();
    far.assert_healthy();
}

/// VANILLA: ThrownSplashPotion.onHitAsPotion (instant effects:
///   `applyInstantaneousEffect(level, this, owner, entity, amp, scale)`);
///   HealOrHarmMobEffect (harm: `(int)(scale * (6 << amp) + 0.5)` as
///   `indirectMagic(potion, owner)`); ServerPlayer.hurtServer (owner
///   Player: PvP and team checks pass; the thrower may hurt itself).
/// PATH: geometry of `splash_poison` with a harming potion; one player at
///   x 4.5.
/// EXPECT: target 6 (health 14), thrower 4 (16), x 4.5 3 (17), each with a
///   DamageEvent (indirect_magic, thrower, potion).
/// DETECTS: unscaled harming, rounding down instead of `+ 0.5`, wrong
///   damage source attribution.
async fn splash_harming(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(b, &a, "PvpAttacker", &[(HOTBAR0, SPLASH_HARMING, 1)]).await;
    let near = extra(b, "PotionNear", NEAR, YAW_NEG_X, &[]).await;
    let players = [
        (&a, A_POS, "thrower"),
        (&d, B_POS, "target"),
        (&near, NEAR, "x 4.5"),
    ];
    let marks: Vec<usize> = players.iter().map(|(c, _, _)| c.mark()).collect();
    throw_potion(b, &a, 8).await;
    let ae = a.events_since(marks[0]);
    let potion = added(&ae, "splash_potion");
    assert_eq!(potion.len(), 1, "one splash potion:\n{}", quiet(&ae));
    let ty = damage_type(&a, "indirect_magic");
    for ((c, feet, what), m) in players.iter().zip(marks) {
        let (_, harm) = splash_outcome(B_POS, *feet);
        assert!(harm > 0, "test design: {what} is harmed");
        assert_health(
            c,
            20.0 - harm as f32,
            &format!("splash harming on the {what}"),
        );
        assert_eq!(
            damage_events(&c.events_since(m), c.entity()),
            vec![(ty, a.entity(), potion[0].0, None)],
            "indirect magic DamageEvent on the {what}"
        );
    }
    for (c, _, _) in players {
        c.assert_healthy();
    }
}

/// Ported lingering cloud (`AreaEffectCloud.serverTick` with the values of
/// `ThrownLingeringPotion.onHitAsPotion`: radius 3.0F, radiusOnUse -0.5F,
/// waitTime 10, duration 600, radiusPerTick `-3.0F / 600`): cloud ticks at
/// which the target (distance 0) and the thrower (distance 2) are
/// affected, the tick the cloud is discarded, and the radius after the
/// first applications. Checked for both iteration orders.
fn cloud_timeline() -> (Vec<u32>, Vec<u32>, u32, f32) {
    let mut result = None;
    for target_first in [true, false] {
        let mut r = 3.0f32;
        let per = -(3.0f32 / 600.0f32);
        let mut until = [None::<u32>; 2];
        let mut applied: [Vec<u32>; 2] = [vec![], vec![]];
        let mut first_radius = None;
        let mut removed_at = None;
        'outer: for t in 1..=600u32 {
            if t < 10 {
                continue;
            }
            r += per;
            if r < 0.5 {
                removed_at = Some(t);
                break;
            }
            if t % 5 == 0 {
                for u in until.iter_mut() {
                    if u.is_some_and(|x| t >= x) {
                        *u = None;
                    }
                }
                let order = if target_first { [0usize, 1] } else { [1, 0] };
                for i in order {
                    let dist2 = if i == 0 { 0.0 } else { 4.0 };
                    if until[i].is_none() && dist2 <= f64::from(r * r) {
                        until[i] = Some(t + 20);
                        applied[i].push(t);
                        r += -0.5f32;
                        if r < 0.5 {
                            removed_at = Some(t);
                            break 'outer;
                        }
                    }
                }
                if t == 10 {
                    first_radius = Some(r);
                }
            }
        }
        let out = (
            applied[0].clone(),
            applied[1].clone(),
            removed_at.expect("cloud discarded"),
            first_radius.unwrap(),
        );
        match &result {
            None => result = Some(out),
            Some(o) => assert_eq!(
                o, &out,
                "test design: cloud outcome depends on the iteration order"
            ),
        }
    }
    result.unwrap()
}

/// Server ticks (relative to the potion's hit tick) of events selected by `f`.
fn rel_ticks(events: &[Event], hit: u64, f: impl Fn(&Cb) -> bool) -> Vec<u64> {
    events
        .iter()
        .filter(|e| f(&e.pkt))
        .map(|e| e.tick - hit)
        .collect()
}

/// VANILLA: ThrownLingeringPotion.onHitAsPotion (direct hit: cloud at the
///   hit entity's position; owner = thrower; radius 3, radiusOnUse -0.5,
///   duration 600, waitTime 10, radiusPerTick -radius/duration;
///   `applyComponentsFromItemStack`: lingering_potion has
///   POTION_DURATION_SCALE 0.25F, Items.LINGERING_POTION);
///   AreaEffectCloud.serverTick (waiting while `tickCount < waitTime`;
///   then radius += radiusPerTick each tick; every 5th tick expire victims
///   whose `tickCount + reapplicationDelay (20)` has come, apply to living
///   entities in the box with horizontal `dist² <= radius²`, radius +=
///   radiusOnUse per application, discard below 0.5);
///   PotionContents.forEachEffect → MobEffectInstance.withScaledDuration
///   (`max(floor(900 * 0.25F), 1)` = 225); ServerLevel entity ticking
///   (an entity added during a tick first ticks in the next one, with
///   `tickCount` 1); ServerEntity.sendChanges (DATA_RADIUS index 8 synced
///   at the start of the following tick).
/// PATH: lingering poison thrown at the target at B_POS (direct hit),
///   stepped tick by tick.
/// EXPECT (ported by `cloud_timeline`): one area_effect_cloud at (2.5,
///   64, 0.5); the target gets UpdateMobEffect(poison, 0, 225) 10, 30, 50
///   and 70 ticks after the hit; the thrower (distance 2) once, at 10; the
///   cloud is removed 70 ticks after the hit; its first radius update is
///   3 - 0.005 - 0.5 - 0.5 (float).
/// DETECTS: no wait time, reapplication every pulse instead of after 20
///   ticks, a fixed radius, unscaled lingering durations, a cloud that
///   outlives its shrinking radius.
async fn lingering_poison(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(b, &a, "PvpAttacker", &[(HOTBAR0, LINGERING_POISON, 1)]).await;
    let (target_ticks, thrower_ticks, gone, first_radius) = cloud_timeline();
    let (am, dm) = (a.mark(), d.mark());
    throw_potion(b, &a, u64::from(gone) + 12).await;
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let potion = added(&ae, "lingering_potion");
    assert_eq!(potion.len(), 1, "one lingering potion:\n{}", quiet(&ae));
    let hit = ae
        .iter()
        .find(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&potion[0].0)))
        .map(|e| e.tick)
        .expect("the potion breaks");
    let clouds = added_at(&ae, "area_effect_cloud");
    assert_eq!(clouds.len(), 1, "one cloud:\n{}", quiet(&ae));
    let (cloud, pos) = clouds[0];
    assert_eq!(pos, B_POS, "cloud at the hit player's position");
    let poison = vanilla::mob_effect("poison");
    let target_applied = rel_ticks(
        &de,
        hit,
        |p| matches!(p, Cb::UpdateMobEffect { id, effect, amplifier: 0, duration: 225, .. } if *id == d.entity() && *effect == poison),
    );
    let thrower_applied = rel_ticks(
        &ae,
        hit,
        |p| matches!(p, Cb::UpdateMobEffect { id, effect, amplifier: 0, duration: 225, .. } if *id == a.entity() && *effect == poison),
    );
    assert_eq!(
        target_applied,
        target_ticks
            .iter()
            .map(|t| u64::from(*t))
            .collect::<Vec<_>>(),
        "poison 225 on the target at these ticks after the hit:\n{}",
        quiet(&de)
    );
    assert_eq!(
        thrower_applied,
        thrower_ticks
            .iter()
            .map(|t| u64::from(*t))
            .collect::<Vec<_>>(),
        "poison 225 on the thrower at these ticks after the hit"
    );
    assert_eq!(
        rel_ticks(
            &ae,
            hit,
            |p| matches!(p, Cb::RemoveEntities { ids } if ids.contains(&cloud))
        ),
        vec![u64::from(gone)],
        "cloud removed when its radius drops below 0.5"
    );
    let radius = ae.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == cloud => {
            values.iter().find(|(i, _)| *i == 8).map(|(_, v)| v.clone())
        }
        _ => None,
    });
    assert_eq!(
        radius,
        Some(MetaValue::Float(first_radius)),
        "first radius update after the first two applications"
    );
    a.assert_healthy();
    d.assert_healthy();
}

/// VANILLA: as `lingering_poison`; AreaEffectCloud.serverTick (instant
///   effects: `applyInstantaneousEffect(level, this, owner, entity, amp,
///   0.5)`); HealOrHarmMobEffect (`(int)(0.5 * 6 + 0.5)` = 3 as
///   `indirectMagic(cloud, owner)`); LivingEntity.hurtServer (20 ticks
///   later the damage window has passed: full hits).
/// PATH: lingering harming thrown at the target at B_POS.
/// EXPECT: the target takes 3 at 10, 30, 50 and 70 ticks after the hit
///   (health 17, 14, 11, 8), each with DamageEvent (indirect_magic,
///   thrower, cloud); the thrower takes 3 once (health 17).
/// DETECTS: full-strength instant effects in clouds, instant effects
///   reapplied every pulse, cloud damage attributed to the potion.
async fn lingering_harming(b: &Backend) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(b, &a, "PvpAttacker", &[(HOTBAR0, LINGERING_HARMING, 1)]).await;
    let (target_ticks, thrower_ticks, gone, _) = cloud_timeline();
    let (am, dm) = (a.mark(), d.mark());
    throw_potion(b, &a, u64::from(gone) + 12).await;
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let potion = added(&ae, "lingering_potion");
    assert_eq!(potion.len(), 1, "one lingering potion:\n{}", quiet(&ae));
    let hit = ae
        .iter()
        .find(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&potion[0].0)))
        .map(|e| e.tick)
        .expect("the potion breaks");
    let clouds = added_at(&ae, "area_effect_cloud");
    assert_eq!(clouds.len(), 1, "one cloud:\n{}", quiet(&ae));
    let cloud = clouds[0].0;
    let ty = damage_type(&d, "indirect_magic");
    let dmg = |events: &[Event], victim: i32| -> Vec<u64> {
        rel_ticks(
            events,
            hit,
            |p| matches!(p, Cb::DamageEvent { id, source_type, cause, direct, .. } if *id == victim && *source_type == ty && *cause == a.entity() && *direct == cloud),
        )
    };
    assert_eq!(
        dmg(&de, d.entity()),
        target_ticks
            .iter()
            .map(|t| u64::from(*t))
            .collect::<Vec<_>>(),
        "cloud harming on the target:\n{}",
        quiet(&de)
    );
    assert_eq!(
        dmg(&ae, a.entity()),
        thrower_ticks
            .iter()
            .map(|t| u64::from(*t))
            .collect::<Vec<_>>(),
        "cloud harming on the thrower"
    );
    assert_health(
        &d,
        20.0 - 3.0 * target_ticks.len() as f32,
        "3 per application on the target",
    );
    assert_health(
        &a,
        20.0 - 3.0 * thrower_ticks.len() as f32,
        "3 once on the thrower",
    );
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $call:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            let b = Backend::smolmc(Spec::survival()).await;
            ($call)(&b).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            ($call)(&b).await;
        }
    )*};
}

cases! {
    (splash_poison_duration_scales_with_box_distance, stock_splash_poison_duration_scales_with_box_distance, splash_poison),
    (splash_poison_skips_player_outside_query_box, stock_splash_poison_skips_player_outside_query_box, splash_outside_query),
    (splash_harming_scales_damage_per_player, stock_splash_harming_scales_damage_per_player, splash_harming),
    (lingering_poison_cloud_timeline, stock_lingering_poison_cloud_timeline, lingering_poison),
    (lingering_harming_cloud_half_strength_every_twenty_ticks, stock_lingering_harming_cloud_half_strength_every_twenty_ticks, lingering_harming),
}

#[test]
fn edge_proj2_potion_ports() {
    // Splash geometry (see `splash_poison`).
    assert_eq!(splash_outcome(B_POS, B_POS), (900, 6));
    assert_eq!(splash_outcome(B_POS, A_POS), (658, 4));
    assert_eq!(splash_outcome(B_POS, NEAR), (478, 3));
    assert_eq!(splash_outcome(B_POS, EDGE_IN), (24, 0));
    assert_eq!(splash_outcome(B_POS, EDGE_OUT), (0, 0));
    let (t, a, gone, r) = cloud_timeline();
    assert_eq!((t, a, gone), (vec![10, 30, 50, 70], vec![10], 70));
    assert_eq!(r, 3.0f32 - 3.0f32 / 600.0 - 0.5 - 0.5);
}
