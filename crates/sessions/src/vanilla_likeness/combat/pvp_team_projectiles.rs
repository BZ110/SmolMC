//! Allied collision filtering precedes shield resolution for arrows.

use super::pvp_layers::{expect_slot, prepare};
use super::pvp_teams::{create_teams, friendly, join_team};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: AbstractArrow.canHitEntity, ServerPlayer.canHarmPlayer,
/// Entity.doTeamsAllowDamage, AbstractArrow.onHitEntity, and
/// LivingEntity.applyItemBlocking.
/// EXPECT: with friendly fire off, a shot travels through the raised
/// allied shield and hits the enemy behind it. With friendly fire on,
/// the first player's shield deflects that shot and takes wear.
/// DETECTS: handling team protection as damage rejection after impact,
/// deflecting an ally's shot when they should be excluded from collision,
/// or applying a victim's team filter to all subsequent targets.
async fn team_shot(b: &Backend, friendly_fire: bool) {
    let (shooter, ally) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "bow", 1), (OFFHAND, "arrow", 1)],
        &[(OFFHAND, "shield", 1)],
    )
    .await;
    let enemy = b.join("ArrowEnemy").await;
    for (target, name, x) in [(&ally, "PvpDefender", 4.5), (&enemy, "ArrowEnemy", 7.5)] {
        let pos = [x, 64.0, 0.5];
        b.move_player(target, name, pos, Some((YAW_NEG_X, 0.0)))
            .await;
        target.send_all(vec![
            out::move_pos_rot(pos, YAW_NEG_X, 0.0, true),
            out::client_tick_end(),
        ]);
        b.quiet().await;
    }
    create_teams(b, &shooter).await;
    join_team(b, &shooter, "PvpAttacker", "Red").await;
    join_team(b, &shooter, "PvpDefender", "Red").await;
    join_team(b, &shooter, "ArrowEnemy", "Blue").await;
    if !friendly_fire {
        friendly(b, &shooter, "Red", false).await;
    }
    let ally_id = ally.entity();
    let enemy_id = enemy.entity();
    assert_eq!(
        shooter
            .st()
            .entities
            .get(&ally_id)
            .expect("tracked ally")
            .pos,
        [4.5, 64.0, 0.5]
    );
    assert_eq!(
        shooter
            .st()
            .entities
            .get(&enemy_id)
            .expect("tracked enemy")
            .pos,
        [7.5, 64.0, 0.5]
    );

    ally.send_all(vec![
        out::use_item(1, 1, YAW_NEG_X, 0.0),
        out::client_tick_end(),
    ]);
    shooter.send_all(vec![
        out::use_item(0, 1, YAW_POS_X, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(25).await;
    assert!(
        matches!(shooter.st().entities.get(&ally_id).and_then(|e| e.meta.get(&8)),
        Some(MetaValue::Byte(flags)) if flags & 3 == 3),
        "PRECONDITION raised offhand shield"
    );

    let marks = [shooter.mark(), ally.mark(), enemy.mark()];
    shooter.send_all(vec![
        out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    let shots = shooter.events_since(marks[0]);
    let projectiles: Vec<_> = shots
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::AddEntity { id, kind, data, .. } if kind == vanilla::entity_type("arrow") => {
                Some((id, data))
            }
            _ => None,
        })
        .collect();
    assert_eq!(projectiles.len(), 1, "actual single arrow launch");
    assert_eq!(
        projectiles[0].1,
        shooter.entity(),
        "owner for team membership"
    );
    assert_health(&ally, 20.0, "allied defender health");
    assert!(damage_events(&ally.events_since(marks[1]), ally_id).is_empty());
    assert_eq!(has_sound(&shots, "item.shield.block"), friendly_fire);
    b.refresh_inventory(&ally).await;
    let wear = slot_damage(&ally, OFFHAND).expect("shield in offhand");
    let damage = enemy.events_since(marks[2]);
    if friendly_fire {
        assert_health(&enemy, 20.0, "arrow deflects before reaching the enemy");
        assert!(damage_events(&damage, enemy_id).is_empty());
        assert!(
            (7..=12).contains(&wear),
            "active shield's arrow wear: {wear}"
        );
    } else {
        assert_eq!(wear, 0, "protected ally's shield does not interact");
        let hp = health(&enemy);
        assert!(
            (9.0..=14.0).contains(&hp) && hp.fract() == 0.0,
            "enemy arrow damage, health {hp}"
        );
        let arrow = enemy
            .st()
            .registry_index("minecraft:damage_type", "minecraft:arrow")
            .unwrap();
        let expected = [(arrow, shooter.entity(), projectiles[0].0, None)];
        assert_eq!(damage_events(&damage, enemy_id), expected);
        assert_eq!(damage_events(&shots, enemy_id), expected);
    }
    let markers = shots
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
    assert_eq!(markers, usize::from(!friendly_fire));
    b.refresh_inventory(&shooter).await;
    expect_slot(&shooter, HOTBAR0, "bow", 1, "released bow wears once");
    assert!(
        shooter.st().inventory[OFFHAND].is_empty(),
        "one arrow consumed"
    );
    shooter.assert_healthy();
    ally.assert_healthy();
    enemy.assert_healthy();
}

macro_rules! case {
    ($test:ident, $stock:ident, $friendly:literal) => {
        #[tokio::test(start_paused = true)]
        async fn $test() {
            team_shot(&Backend::smolmc(Spec::survival()).await, $friendly).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            team_shot(&Backend::stock("smolmc-flat").await, $friendly).await;
        }
    };
}
case!(
    ally_shield_deflects_with_friendly_fire,
    stock_ally_shield_deflects_with_friendly_fire,
    true
);
case!(
    protected_ally_shield_is_skipped,
    stock_protected_ally_shield_is_skipped,
    false
);
