//! Player crossbow loading, shielding, piercing caps, and the PvP rule.

use super::pvp_layers::{equip_enchantment, expect_slot, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Component, Stack};

fn charged_projectiles(stack: &Stack) -> &[Stack] {
    let component = vanilla::component_id("charged_projectiles");
    match stack.components.iter().find(|(id, _)| *id == component) {
        Some((_, Component::ChargedProjectiles(items))) => items,
        Some((_, value)) => panic!("unexpected charged projectiles component {value:?}"),
        None => {
            // Crossbow's item prototype contains ChargedProjectiles.EMPTY.
            assert!(
                !stack.removed.contains(&component),
                "charged projectiles prototype was removed"
            );
            &[]
        }
    }
}

fn arrows(events: &[Event]) -> Vec<(i32, i32, [f64; 3])> {
    events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::AddEntity {
                id,
                kind,
                data,
                vel,
                ..
            } if kind == vanilla::entity_type("arrow") => Some((id, data, vel)),
            _ => None,
        })
        .collect()
}

fn arrow_template() -> Stack {
    Stack {
        count: 1,
        item: vanilla::item_id("arrow"),
        ..Stack::default()
    }
}

async fn load(b: &Backend, shooter: &Client, witness: &Client, expected: &[Stack]) {
    let mark = shooter.mark();
    shooter.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(30).await;
    assert!(
        matches!(witness.st().entities.get(&shooter.entity()).and_then(|e| e.meta.get(&8)),
            Some(MetaValue::Byte(flags)) if flags & 3 == 1),
        "PRECONDITION main-hand crossbow in use"
    );
    shooter.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.refresh_inventory(shooter).await;
    shooter.assert_healthy();
    {
        let state = shooter.st();
        let loaded = charged_projectiles(&state.inventory[HOTBAR0]);
        assert_eq!(loaded, expected, "exact loaded projectile templates");
        assert!(
            state.inventory[OFFHAND].is_empty(),
            "one offhand arrow consumed during load"
        );
    }
    expect_slot(
        shooter,
        HOTBAR0,
        "crossbow",
        0,
        "loading alone costs no durability",
    );
    assert!(
        arrows(&shooter.events_since(mark)).is_empty(),
        "loading and release do not launch an arrow"
    );
}

fn lodged_arrows(target: &Client) -> i32 {
    match target.st().self_meta.get(&12) {
        Some(MetaValue::Int(count)) => *count,
        None => 0, // LivingEntity declares zero as the default.
        value => panic!("unexpected arrow count metadata {value:?}"),
    }
}

/// VANILLA: CrossbowItem.use/onUseTick/performShooting, ItemStackTemplate,
/// AbstractArrow.canHitEntity/onHitEntity, LivingEntity.applyItemBlocking,
/// ServerPlayer.canHarmPlayer, and data/minecraft/enchantment/piercing.json.
/// PATH: load and release, verify the charged template, raise the defender's
/// real shield, then shoot along a line of tracked, stationary players.
/// EXPECT: a normal arrow deflects off the shield and wears it. Without a
/// shield it lodges in the first player. Piercing N bypasses the shield,
/// damages N+1 distinct targets without lodging, and discards on the next.
/// With PvP disabled the shot reaches the catch wall without a player hit.
/// WHY: CrossbowItem launches at 3.15F with uncertainty 1. Triangle spread is
/// 0.0172275 per axis with LpVec3 scale 4 (error <= 4/32766). In this short
/// air lane, drag is 0.99F, so ceil(speed*2) is 6 or 7, plus crit RNG.
/// DETECTS: firing on release, missing charge or ammo sync, wrong cause or
/// direct entity, wrong piercing cap, shield wear, and false hit feedback.
/// LIMITS: plain arrows, no effects or armor, and one fully charged shot.
/// Stock tick freeze still ticks players, so charge onset is tested separately.
async fn shot(b: &Backend, level: i32, shielding: bool, pvp: bool) {
    let shield = [(OFFHAND, "shield", 1)];
    let (shooter, first) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "crossbow", 1), (OFFHAND, "arrow", 1)],
        if shielding { &shield } else { &[] },
    )
    .await;
    if !pvp && let Backend::Stock(s) = b {
        s.run("gamerule pvp false", "pvp").await;
    }
    if level > 0 {
        equip_enchantment(b, &shooter, "piercing", level).await;
    }
    let total_targets = level as usize + 2;
    let mut defenders = vec![first];
    for n in 1..total_targets {
        let name = format!("CrossbowTarget{n}");
        defenders.push(b.join(&name).await);
    }
    for (n, defender) in defenders.iter().enumerate() {
        let name = defender.st().name.clone();
        let pos = [4.5 + 3.0 * n as f64, 64.0, 0.5];
        b.move_player(defender, &name, pos, Some((YAW_NEG_X, 0.0)))
            .await;
        defender.send_all(vec![
            out::move_pos_rot(pos, YAW_NEG_X, 0.0, true),
            out::client_tick_end(),
        ]);
        b.quiet().await;
    }
    let wall = 5 + 3 * total_targets as i32;
    for y in [64, 65] {
        b.set_block([wall, y, 0], "stone", &[]).await;
    }
    b.tick_bulk(2).await;
    for (n, defender) in defenders.iter().enumerate() {
        let id = defender.entity();
        let want_x = 4.5 + 3.0 * n as f64;
        let seen = shooter
            .st()
            .entities
            .get(&id)
            .expect("PRECONDITION tracked target")
            .pos;
        assert!(
            (seen[0] - want_x).abs() <= 1.0 / 4096.0 && (seen[2] - 0.5).abs() <= 1.0 / 4096.0,
            "PRECONDITION position of target {n}: {seen:?}"
        );
        assert_health(defender, 20.0, "PRECONDITION healthy target");
    }
    assert_eq!(
        shooter.st().block([wall, 65, 0]),
        Some(vanilla::default_state("stone")),
        "PRECONDITION catch wall"
    );

    load(b, &shooter, &defenders[0], &[arrow_template()]).await;
    if shielding {
        defenders[0].send_all(vec![
            out::use_item(1, 1, YAW_NEG_X, 0.0),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(6).await;
        assert!(
            matches!(shooter.st().entities.get(&defenders[0].entity()).and_then(|e| e.meta.get(&8)),
                Some(MetaValue::Byte(flags)) if flags & 3 == 3),
            "PRECONDITION shield held in use through its five-tick delay"
        );
    }

    let marks: Vec<_> = defenders.iter().map(Client::mark).collect();
    let shooter_mark = shooter.mark();
    shooter.send_all(vec![
        out::use_item(0, 3, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(12).await;
    let events = shooter.events_since(shooter_mark);
    let launched = arrows(&events);
    assert_eq!(
        launched.len(),
        1,
        "one loaded arrow launches on use:
{}",
        quiet(&events)
    );
    let (id, owner, velocity) = launched[0];
    assert_eq!(owner, shooter.entity(), "projectile owner's entity ID");
    let radius = 3.15_f64 * 0.0172275 + 4.0 / 32766.0;
    for (actual, expected) in velocity.into_iter().zip([f64::from(3.15_f32), 0.0, 0.0]) {
        assert!(
            (actual - expected).abs() <= radius,
            "crossbow launch velocity {velocity:?}"
        );
    }
    b.refresh_inventory(&shooter).await;
    expect_slot(
        &shooter,
        HOTBAR0,
        "crossbow",
        1,
        "firing one arrow wears the crossbow once",
    );
    assert!(
        charged_projectiles(&shooter.st().inventory[HOTBAR0]).is_empty(),
        "firing clears the charge"
    );

    let expected_hits = if !pvp || (shielding && level == 0) {
        0
    } else {
        level as usize + 1
    };
    let arrow_type = shooter
        .st()
        .registry_index("minecraft:damage_type", "minecraft:arrow")
        .expect("PRECONDITION arrow damage registry");
    for (n, (defender, mark)) in defenders.iter().zip(marks).enumerate() {
        let defender_id = defender.entity();
        let incoming = defender.events_since(mark);
        let expected = if n < expected_hits {
            let hp = health(defender);
            assert!(
                (9.0..=14.0).contains(&hp) && hp.fract() == 0.0,
                "target {n} arrow damage should be an integer 6..11, health {hp}"
            );
            vec![(arrow_type, shooter.entity(), id, None)]
        } else {
            assert_health(defender, 20.0, "untouched player along projectile path");
            vec![]
        };
        assert_eq!(
            damage_events(&incoming, defender_id),
            expected,
            "victim view for target {n}:
{}",
            quiet(&incoming)
        );
        assert_eq!(
            damage_events(&events, defender_id),
            expected,
            "shooter view for target {n}:
{}",
            quiet(&events)
        );
        assert_eq!(
            lodged_arrows(defender),
            i32::from(level == 0 && n < expected_hits)
        );
        assert!(
            !incoming
                .iter()
                .any(|e| matches!(e.pkt, Cb::GameEvent { event: 6, .. })),
            "hit marker is shooter-only"
        );
        defender.assert_healthy();
    }
    let hits = events
        .iter()
        .filter(|e| {
            matches!(
                e.pkt,
                Cb::GameEvent {
                    event: 6,
                    param: 0.0
                }
            )
        })
        .count();
    assert_eq!(
        hits, expected_hits,
        "one shooter hit marker per successful player hit"
    );
    if shielding {
        b.refresh_inventory(&defenders[0]).await;
        let wear = slot_damage(&defenders[0], OFFHAND).expect("shield remains equipped");
        if pvp && level == 0 {
            assert!(
                (8..=12).contains(&wear),
                "shield takes 1 + blocked arrow damage, got {wear}"
            );
            assert!(
                has_sound(&events, "item.shield.block"),
                "shield block sound"
            );
        } else {
            assert_eq!(wear, 0, "bypassed shield is pristine");
            assert!(
                !has_sound(&events, "item.shield.block"),
                "bypassed shield plays no block sound"
            );
        }
    }
    if expected_hits > 0 {
        assert!(
            events
                .iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id))),
            "arrow must be removed when its hit capacity is exhausted"
        );
    } else if !pvp {
        let position = shooter
            .st()
            .entities
            .get(&id)
            .expect("arrow stays at the catch wall")
            .pos;
        assert!(
            (f64::from(wall) - 0.2..=f64::from(wall) + 0.1).contains(&position[0]),
            "arrow crosses the protected players, ending at the wall: {position:?}"
        );
    } else {
        assert!(events.iter().any(|e| matches!(&e.pkt, Cb::EntityMotion { id: arrow, vel } if *arrow == id && vel[0] < 0.0)),
            "blocked arrow deflects backwards:
{}", quiet(&events));
    }
    shooter.assert_healthy();
}

macro_rules! case {
    ($name:ident, $stock:ident, $level:literal, $shield:literal, $pvp:literal) => {
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let backend = Backend::smolmc(Spec {
                pvp: $pvp,
                ..Spec::survival()
            })
            .await;
            shot(&backend, $level, $shield, $pvp).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let backend = Backend::stock("smolmc-flat").await;
            shot(&backend, $level, $shield, $pvp).await;
        }
    };
}

case!(plain_hits_once, stock_plain_hits_once, 0, false, true);
case!(
    plain_shield_deflects,
    stock_plain_shield_deflects,
    0,
    true,
    true
);
case!(piercing_one, stock_piercing_one, 1, true, true);
case!(piercing_two, stock_piercing_two, 2, true, true);
case!(piercing_three, stock_piercing_three, 3, true, true);
case!(piercing_four, stock_piercing_four, 4, true, true);
case!(pvp_disabled, stock_pvp_disabled, 0, true, false);

/// VANILLA: CrossbowItem.getChargeDuration is 25 ticks without Quick Charge.
/// onUseTick loads only at full progress. An early release leaves the weapon
/// unloaded with the original arrow still in the offhand.
/// EXPECT: release after ten virtual ticks consumes no arrow and emits none.
/// DETECTS: loading early, or treating a partial crossbow draw like a bow shot.
#[tokio::test(start_paused = true)]
async fn early_release_leaves_charge_and_ammo_untouched() {
    let b = Backend::smolmc(Spec::survival()).await;
    let (shooter, witness) = prepare(
        &b,
        YAW_NEG_X,
        &[(HOTBAR0, "crossbow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    let mark = shooter.mark();
    shooter.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(10).await;
    assert!(
        matches!(witness.st().entities.get(&shooter.entity()).and_then(|e| e.meta.get(&8)),
        Some(MetaValue::Byte(flags)) if flags & 3 == 1),
        "PRECONDITION used crossbow"
    );
    shooter.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.refresh_inventory(&shooter).await;
    expect_slot(&shooter, OFFHAND, "arrow", 0, "early release retains ammo");
    expect_slot(
        &shooter,
        HOTBAR0,
        "crossbow",
        0,
        "early release causes no wear",
    );
    assert!(charged_projectiles(&shooter.st().inventory[HOTBAR0]).is_empty());
    assert!(arrows(&shooter.events_since(mark)).is_empty());
    shooter.assert_healthy();
    witness.assert_healthy();
}

/// VANILLA: ProjectileWeaponItem.draw/useAmmo/shoot, CrossbowItem.shootProjectile
/// and data/minecraft/enchantment/multishot.json.
/// EXPECT: one consumed arrow yields three charged templates. The side
/// copies carry INTANGIBLE_PROJECTILE. One shot launches a center ray and
/// two side rays at ±10 degrees. Three players aligned along those rays
/// receive one typed hit each, and the crossbow takes three wear.
/// DETECTS: paying for the side arrows, incorrect component patches, wrong
/// aim spread, sharing a single damage source among three arrows, or
/// undercharging durability for the extra shots.
async fn multishot(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "crossbow", 1), (OFFHAND, "arrow", 1)],
        &[],
    )
    .await;
    equip_enchantment(b, &a, "multishot", 1).await;
    let south = b.join("MultishotSouth").await;
    let north = b.join("MultishotNorth").await;
    let z = 6.0 * 10.0_f64.to_radians().tan();
    let targets = [(d, 0.5), (south, 0.5 + z), (north, 0.5 - z)];
    for (target, z) in &targets {
        let name = target.st().name.clone();
        let pos = [6.5, 64.0, *z];
        b.move_player(target, &name, pos, Some((YAW_NEG_X, 0.0)))
            .await;
        target.send_all(vec![
            out::move_pos_rot(pos, YAW_NEG_X, 0.0, true),
            out::client_tick_end(),
        ]);
        b.quiet().await;
    }
    b.tick_bulk(2).await;
    for (target, z) in &targets {
        let id = target.entity();
        let seen = a
            .st()
            .entities
            .get(&id)
            .expect("tracked Multishot target")
            .pos;
        assert!(
            (seen[0] - 6.5).abs() <= 1.0 / 4096.0 && (seen[2] - z).abs() <= 1.0 / 4096.0,
            "PRECONDITION Multishot target: {seen:?}"
        );
    }
    let real = arrow_template();
    let copy = Stack {
        components: vec![(
            vanilla::component_id("intangible_projectile"),
            Component::Unit,
        )],
        ..arrow_template()
    };
    load(b, &a, &targets[0].0, &[real, copy.clone(), copy]).await;
    let marks = targets.each_ref().map(|(target, _)| target.mark());
    let am = a.mark();
    a.send_all(vec![
        out::use_item(0, 3, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    let events = a.events_since(am);
    let launched = arrows(&events);
    assert_eq!(
        launched.len(),
        3,
        "three distinct launched projectiles:\n{}",
        quiet(&events)
    );
    let arrow_type = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:arrow")
        .unwrap();
    for ((((target, _), mark), &(arrow, owner, velocity)), degrees) in targets
        .iter()
        .zip(marks)
        .zip(&launched)
        .zip([0.0_f64, 10.0, -10.0])
    {
        assert_eq!(owner, a.entity(), "Multishot arrow owner");
        let aim = degrees.to_radians();
        let power = f64::from(3.15_f32);
        let error = power * 0.0172275 + 4.0 / 32766.0;
        for (actual, expected) in
            velocity
                .into_iter()
                .zip([power * aim.cos(), 0.0, power * aim.sin()])
        {
            assert!(
                (actual - expected).abs() <= error,
                "arrow at {degrees} degrees, velocity {velocity:?}"
            );
        }
        let hp = health(target);
        assert!(
            (9.0..=14.0).contains(&hp) && hp.fract() == 0.0,
            "Multishot target HP {hp}"
        );
        let expected = [(arrow_type, a.entity(), arrow, None)];
        assert_eq!(
            damage_events(&target.events_since(mark), target.entity()),
            expected
        );
        assert_eq!(damage_events(&events, target.entity()), expected);
        assert_eq!(lodged_arrows(target), 1);
        target.assert_healthy();
    }
    let hits = events
        .iter()
        .filter(|e| {
            matches!(
                e.pkt,
                Cb::GameEvent {
                    event: 6,
                    param: 0.0
                }
            )
        })
        .count();
    assert_eq!(hits, 3, "one hit marker per Multishot target");
    b.refresh_inventory(&a).await;
    expect_slot(
        &a,
        HOTBAR0,
        "crossbow",
        3,
        "Multishot wears once per launched arrow",
    );
    assert!(charged_projectiles(&a.st().inventory[HOTBAR0]).is_empty());
    a.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn multishot_hits_three_players_with_one_ammo() {
    multishot(&Backend::smolmc(Spec::survival()).await).await;
}

#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_multishot_hits_three_players_with_one_ammo() {
    multishot(&Backend::stock("smolmc-flat").await).await;
}
