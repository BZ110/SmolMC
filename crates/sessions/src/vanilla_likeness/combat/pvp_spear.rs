//! Source-derived spear packet dispatch, reach and occlusion; awaiting independent validation.
use super::pvp_layers::{expect_slot, hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
#[derive(Clone, Copy, Debug)]
enum Gate {
    AttackPacket,
    Wall,
    Near,
    Far,
    Positive,
}
async fn place_target(b: &Backend, a: &Client, d: &Client, x: f64) {
    let pos = [x, 64.0, 0.5];
    b.move_player(d, "PvpDefender", pos, Some((YAW_NEG_X, 0.0)))
        .await;
    d.send_all(vec![
        out::move_pos_rot(pos, YAW_NEG_X, 0.0, true),
        out::client_tick_end(),
    ]);
    b.tick_bulk(2).await;
    let got = a
        .st()
        .entities
        .get(&d.entity())
        .expect("PRECONDITION target tracked")
        .pos;
    assert!(
        (got[0] - x).abs() < 0.1 && (got[1] - 64.0).abs() < 0.1 && (got[2] - 0.5).abs() < 0.1,
        "PRECONDITION target pose {got:?}"
    );
}
async fn stab(b: &Backend, a: &Client, d: &Client, seq: i32) -> (Vec<Event>, Vec<Event>) {
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![
        out::player_action(out::STAB, [0; 3], 0, seq),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
    a.assert_healthy();
    d.assert_healthy();
    (a.events_since(am), d.events_since(dm))
}
/// VANILLA: Items.*_SPEAR / Item.Properties.spear (2..4.5 range, 0.125 margin),
/// ServerGamePacketListenerImpl.handleAttack (PIERCING_WEAPON ignored), case STAB,
/// PiercingWeapon.attack/canHitEntity, ProjectileUtil.getHitEntitiesAlong (block clip
/// before minimum range), Player.stabAttack (override, not LivingEntity.stabAttack), Player.itemAttackInteraction,
/// ItemStack.hurtEnemy returns true for WEAPON then postHurtEnemy charges Weapon(1).
/// Rejected jab does not wear; a successful jab on a player wears once.
/// EXPECT: invalid dispatch/blocked/out-of-range jab cannot damage; exact same
/// item and target then positive control inside range deals base spear damage
/// with correct cause/direct and one durability point; wood-specific hit sound.
/// LIMITS: cardinal horizontal aim, stationary unarmored players, safely away
/// from hitbox edges; exact ray boundary/kinetic timing addressed separately.
async fn scenario(b: &Backend, item: &str, raw: f32, gate: Gate) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, item, 1)], &[]).await;
    let x = match gate {
        Gate::Near => 1.5,
        Gate::Far => 6.0,
        _ => 3.5,
    };
    place_target(b, &a, &d, x).await;
    if matches!(gate, Gate::Wall) {
        b.set_block([1, 65, 0], "stone", &[]).await;
        b.tick_bulk(2).await;
        assert_eq!(
            a.st().block([1, 65, 0]),
            Some(vanilla::default_state("stone")),
            "PRECONDITION wall before minimum reach"
        );
    }
    if !matches!(gate, Gate::Positive) {
        let (ae, de) = if matches!(gate, Gate::AttackPacket) {
            hit(b, &a, &d).await
        } else {
            stab(b, &a, &d, 1).await
        };
        assert_health(&d, 20.0, &format!("{item} rejected {gate:?}"));
        assert!(
            damage_events(&de, d.entity()).is_empty(),
            "rejected stab has no damage event"
        );
        assert!(
            !has_sound(
                &ae,
                if item == "wooden_spear" {
                    "item.spear_wood.hit"
                } else {
                    "item.spear.hit"
                }
            ),
            "no hit sound on rejected stab"
        );
        b.refresh_inventory(&a).await;
        expect_slot(&a, 36, item, 0, "rejected stab wears nothing");
        if matches!(gate, Gate::Wall) {
            b.set_block([1, 65, 0], "air", &[]).await;
            b.tick_bulk(2).await;
            assert_eq!(
                a.st().block([1, 65, 0]),
                Some(vanilla::default_state("air")),
                "PRECONDITION positive control unobstructed"
            );
        }
        if matches!(gate, Gate::Near | Gate::Far) {
            place_target(b, &a, &d, 3.5).await;
        }
        b.tick_bulk(CHARGE).await;
    }
    let (ae, de) = stab(b, &a, &d, 2).await;
    assert_health(
        &d,
        20.0 - raw,
        &format!("{item}: charged jab positive control"),
    );
    let ty = d
        .st()
        .registry_index("minecraft:damage_type", "minecraft:spear")
        .expect("PRECONDITION spear damage registry");
    assert_eq!(
        damage_events(&de, d.entity()),
        vec![(ty, a.entity(), a.entity(), None)],
        "typed spear damage"
    );
    assert!(
        has_sound(
            &ae,
            if item == "wooden_spear" {
                "item.spear_wood.hit"
            } else {
                "item.spear.hit"
            }
        ),
        "positive jab sound"
    );
    b.refresh_inventory(&a).await;
    expect_slot(
        &a,
        36,
        item,
        1,
        "Player.stabAttack charges Weapon(1) via itemAttackInteraction",
    );
    a.assert_healthy();
    d.assert_healthy();
}
macro_rules! rows{($(($id:ident,$item:literal,$raw:expr,$gate:ident)),*$(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;scenario(&b,$item,$raw,Gate::$gate).await;}
)*};}
include!("pvp_spear_rows.rs");
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_diamond_attack_packet() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "diamond_spear", 4.0, Gate::AttackPacket).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_wooden_wall() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "wooden_spear", 1.0, Gate::Wall).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_netherite_far() {
    let b = Backend::stock("smolmc-flat").await;
    scenario(&b, "netherite_spear", 5.0, Gate::Far).await;
}
