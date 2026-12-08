//! Friendly fire for projectiles that are not arrows (snowball, egg,
//! ender pearl, fishing hook, wind charge, crossbow firework), and a
//! crossbow firework against a creative target. Awaiting independent
//! validation.

use super::edge_proj_support::{TARGET, damage_type, last_meta, removed};
use super::edge_proj2_support::*;
use super::pvp_layers::prepare;
use super::pvp_support::{added, equip, living_flags};
use super::pvp_teams::{create_teams, friendly, join_team};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

const STAR_ROCKET: &str = "firework_rocket[fireworks={explosions:[{shape:\"small_ball\"}]}]";

async fn allies(b: &Backend, a: &Client, friendly_fire: bool) {
    create_teams(b, a).await;
    join_team(b, a, "PvpAttacker", "Red").await;
    join_team(b, a, TARGET, "Red").await;
    // A new PlayerTeam allows friendly fire (`allowFriendlyFire = true`);
    // `/team modify ... friendlyFire true` would fail with "nothing changed".
    if !friendly_fire {
        friendly(b, a, "Red", false).await;
    }
}

/// VANILLA: Projectile.canHitEntity (no team check; only
///   AbstractArrow.canHitEntity consults `canHarmPlayer`), so every
///   non-arrow projectile still stops at an ally. Snowball/ThrownEgg
///   `onHit` (event 3, discard; zero damage never reaches the team check:
///   Player.hurtServer returns for 0 before LivingEntity.hurtServer);
///   ThrownEnderpearl `onHit` (owner teleported and hurt 5 by
///   `enderPearl()`, a source without an entity, so no team check);
///   FishingHook `onHitEntity` (hooked, no damage); AbstractWindCharge
///   `onHitEntity` (`hurtServer(windCharge(this, owner), 1.0F)`) →
///   ServerPlayer.hurtServer (`source.getEntity()` is the owner Player:
///   `canHarmPlayer` → Entity.doTeamsAllowDamage → `PlayerTeam.
///   isAllowFriendlyFire`); TeamCommand `friendlyFire`.
/// PATH: thrower and target both on team Red; the item is used along +x at
///   the target at B_POS; 6 stepped ticks.
/// EXPECT: friendly fire off: snowball and egg break on the ally (event 3,
///   removed); the pearl hits the ally and teleports the thrower (health
///   15); the hook attaches to the ally; the wind charge is removed on the
///   ally but deals nothing (no DamageEvent, health 20). Friendly fire on:
///   the wind charge deals exactly 1 with DamageEvent (wind_charge,
///   thrower, charge).
/// DETECTS: the arrow-only team filter applied to every projectile
///   (throwables passing allies), wind charges ignoring friendlyFire.
async fn ally_throw(b: &Backend, item: &str, friendly_fire: bool) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, item, 1)], &[]).await;
    allies(b, &a, friendly_fire).await;
    b.tick_bulk(2).await;
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    for _ in 0..6 {
        b.tick(1).await;
    }
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let kind = if item == "fishing_rod" {
        "fishing_bobber"
    } else {
        item
    };
    let thrown = added(&ae, kind);
    assert_eq!(thrown.len(), 1, "one {kind}:\n{}", quiet(&ae));
    let id = thrown[0].0;
    match kind {
        "snowball" | "egg" => {
            assert!(
                entity_events(&ae, id).contains(&3),
                "{kind} breaks on the ally:\n{}",
                quiet(&ae)
            );
            assert!(removed(&ae, id), "{kind} removed on the ally");
            assert!(
                damage_events(&de, d.entity()).is_empty(),
                "zero damage: no DamageEvent"
            );
            assert_health(&d, 20.0, "zero damage");
        }
        "ender_pearl" => {
            assert!(removed(&ae, id), "pearl removed on the ally");
            let teleports = ae
                .iter()
                .filter(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
                .count();
            assert_eq!(
                teleports,
                1,
                "the pearl hits the ally and teleports its owner:\n{}",
                quiet(&ae)
            );
            assert_health(&a, 15.0, "the owner's own pearl damage ignores teams");
            assert_health(&d, 20.0, "the ally takes nothing");
        }
        "fishing_bobber" => {
            assert_eq!(
                last_meta(&ae, id, 8),
                Some(MetaValue::Int(d.entity() + 1)),
                "hook attached to the ally:\n{}",
                quiet(&ae)
            );
            assert_health(&d, 20.0, "hooking does not damage");
        }
        "wind_charge" => {
            assert!(removed(&ae, id), "the charge stops at the ally");
            if friendly_fire {
                assert_health(&d, 19.0, "friendly fire on: wind charge deals exactly 1");
                let ty = damage_type(&d, "wind_charge");
                assert_eq!(
                    damage_events(&de, d.entity()),
                    vec![(ty, a.entity(), id, None)],
                    "wind charge DamageEvent:\n{}",
                    quiet(&de)
                );
            } else {
                assert_health(
                    &d,
                    20.0,
                    "friendly fire off: no wind charge damage to an ally",
                );
                assert!(
                    damage_events(&de, d.entity()).is_empty(),
                    "no DamageEvent for an ally:\n{}",
                    quiet(&de)
                );
            }
        }
        other => panic!("no expectation for {other}"),
    }
    a.assert_healthy();
    d.assert_healthy();
}

/// `FireworkRocketEntity.dealExplosionDamage` for one explosion at distance
/// `dist` from the target's position: `7 * sqrt((5 - dist) / 5)`.
fn rocket_damage(dist: f64) -> f32 {
    7.0_f32 * ((5.0 - dist) / 5.0).sqrt() as f32
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Rocket {
    AllyNoFriendlyFire,
    AllyFriendlyFire,
    CreativeTarget,
}

/// VANILLA: CrossbowItem (charge with the rocket in the offhand, fire on
///   the next use); FireworkRocketEntity.tick (hit test on the move vector,
///   then move, then `hitTargetOrDeflectSelf`), `canHitEntity` (inherited:
///   no team check, creative players are pickable), `onHitEntity` →
///   `explode` (entity event 17, `dealExplosionDamage`: `5 + 2 *
///   explosions` scaled by `sqrt((5 - dist) / 5)` with `fireworks(this,
///   owner)`), discard; ServerPlayer.hurtServer (owner Player:
///   `canHarmPlayer` → team friendlyFire); Player.hurtServer (creative:
///   invulnerable).
/// PATH: the geometry of pvp_ammo's star rocket (target centred at x 8.7,
///   the explosion 0.06..0.34 in front of it, 1.3..1.7 from its feet).
/// EXPECT: the rocket explodes on the target (event 17, removed) in every
///   case. Ally with friendly fire off: no damage, no DamageEvent. Ally
///   with friendly fire on: fireworks DamageEvent (thrower, rocket) and
///   damage in [7 sqrt(3.3/5), 7 sqrt(3.7/5)]. Creative target: no damage.
/// DETECTS: rockets passing allies, ignoring friendlyFire, damaging
///   creative players.
/// LIMITS: the explosion distance depends on the spread; damage is bounded.
async fn rocket(b: &Backend, case: Rocket) {
    let (a, d) = prepare(b, YAW_NEG_X, &[], &[]).await;
    equip(
        b,
        &a,
        "PvpAttacker",
        &[(HOTBAR0, "crossbow", 1), (OFFHAND, STAR_ROCKET, 1)],
    )
    .await;
    match case {
        Rocket::AllyNoFriendlyFire => allies(b, &a, false).await,
        Rocket::AllyFriendlyFire => allies(b, &a, true).await,
        Rocket::CreativeTarget => game_mode(b, &d, TARGET, "creative", 1).await,
    }
    let target = [8.7, 64.0, 0.5];
    b.move_player(&d, TARGET, target, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(target, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    for y in [64, 65] {
        b.set_block([11, y, 0], "stone", &[]).await;
    }
    b.tick_bulk(2).await;
    a.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(30).await;
    assert_eq!(
        living_flags(&d, a.entity()) & 3,
        1,
        "PRECONDITION crossbow charging"
    );
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(1).await;
    a.send_all(vec![
        out::use_item(0, 2, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(12).await;
    let ae = a.events_since(am);
    let de = d.events_since(dm);
    let launched = added(&ae, "firework_rocket");
    assert_eq!(launched.len(), 1, "one rocket:\n{}", quiet(&ae));
    let rocket = launched[0].0;
    assert!(
        entity_events(&ae, rocket).contains(&17),
        "the rocket explodes on the target:\n{}",
        quiet(&ae)
    );
    assert!(removed(&ae, rocket), "exploded rocket removed");
    if case == Rocket::AllyFriendlyFire {
        let ty = damage_type(&d, "fireworks");
        assert_eq!(
            damage_events(&de, d.entity()),
            vec![(ty, a.entity(), rocket, None)],
            "fireworks DamageEvent:\n{}",
            quiet(&de)
        );
        let hp = health(&d);
        let (low, high) = (20.0 - rocket_damage(1.3), 20.0 - rocket_damage(1.7));
        assert!(
            (low..=high).contains(&hp),
            "rocket damage to an ally with friendly fire leaves {hp}, expected {low}..={high}"
        );
    } else {
        assert!(
            damage_events(&de, d.entity()).is_empty(),
            "no DamageEvent ({case:?}):\n{}",
            quiet(&de)
        );
        assert_health(&d, 20.0, &format!("no rocket damage ({case:?})"));
    }
    assert_health(&a, 20.0, "the shooter is outside the explosion");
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
    (snowball_still_breaks_on_ally_without_friendly_fire, stock_snowball_still_breaks_on_ally_without_friendly_fire, |b| ally_throw(b, "snowball", false)),
    (egg_still_breaks_on_ally_without_friendly_fire, stock_egg_still_breaks_on_ally_without_friendly_fire, |b| ally_throw(b, "egg", false)),
    (ender_pearl_still_hits_ally_without_friendly_fire, stock_ender_pearl_still_hits_ally_without_friendly_fire, |b| ally_throw(b, "ender_pearl", false)),
    (fishing_hook_still_hooks_ally_without_friendly_fire, stock_fishing_hook_still_hooks_ally_without_friendly_fire, |b| ally_throw(b, "fishing_rod", false)),
    (wind_charge_spares_ally_without_friendly_fire, stock_wind_charge_spares_ally_without_friendly_fire, |b| ally_throw(b, "wind_charge", false)),
    (wind_charge_hurts_ally_with_friendly_fire, stock_wind_charge_hurts_ally_with_friendly_fire, |b| ally_throw(b, "wind_charge", true)),
    (crossbow_rocket_spares_ally_without_friendly_fire, stock_crossbow_rocket_spares_ally_without_friendly_fire, |b| rocket(b, Rocket::AllyNoFriendlyFire)),
    (crossbow_rocket_hurts_ally_with_friendly_fire, stock_crossbow_rocket_hurts_ally_with_friendly_fire, |b| rocket(b, Rocket::AllyFriendlyFire)),
    (crossbow_rocket_cannot_hurt_creative_target, stock_crossbow_rocket_cannot_hurt_creative_target, |b| rocket(b, Rocket::CreativeTarget)),
}
