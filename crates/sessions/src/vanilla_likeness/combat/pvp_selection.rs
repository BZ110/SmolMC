//! Candidate charge preservation and invalid selection boundaries. Awaiting independent validation.
use super::pvp_breaks::damaged;
use super::pvp_layers::{expect_slot, hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: Player.tick increments charge then resets it only when !ItemStack.isSameItem
/// (not on differing components/count). ServerGamePacketListenerImpl.handleSetCarriedItem
/// accepts 0..8, warns and ignores other signed shorts. Weapon.itemDamagePerAttack.
/// EXPECT: switching to same item ID preserves full charge even with different damage
/// component; an invalid slot retains the previous selection and charge. Verify actual
/// selected weapon via its wear and unchanged nonselected stack, not local slot state.
/// LIMIT: full charge before selection, single target, grounded. Stock tick freeze does
/// not stop player ticks, so the stock representative has a wall-time precondition
/// below the axe recharge duration, and the main exact-tick cases are SmolMC only.
async fn selection(
    b: &Backend,
    item: &str,
    raw: f32,
    cost: i32,
    different_damage: bool,
    requested: i16,
) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, item, 1), (37, item, 1)], &[]).await;
    if different_damage {
        damaged(b, &a, "PvpAttacker", 37, item, 3).await;
    }
    b.tick_bulk(CHARGE).await;
    let t = std::time::Instant::now();
    a.send_all(vec![
        out::set_carried_item(requested),
        out::client_tick_end(),
    ]);
    b.tick(1).await;
    if b.is_stock() {
        assert!(
            t.elapsed() < std::time::Duration::from_millis(600),
            "PRECONDITION: stock selection observation within 600ms of request"
        );
    }
    let (ae, de) = hit(b, &a, &d).await;
    assert_health(
        &d,
        20.0 - raw,
        &format!(
            "{item}: selection {requested}, differing damage {different_damage}, full charge preserved"
        ),
    );
    assert!(
        damage_events(&de, d.entity())
            .iter()
            .any(|(t, _, _, _)| *t == player_attack_type(&d)),
        "positive attack event: {}",
        quiet(&ae)
    );
    b.refresh_inventory(&a).await;
    expect_slot(
        &a,
        36,
        item,
        if requested == 1 { 0 } else { cost },
        "hotbar zero wear",
    );
    expect_slot(
        &a,
        37,
        item,
        (if different_damage { 3 } else { 0 }) + if requested == 1 { cost } else { 0 },
        "hotbar one wear",
    );
    a.assert_healthy();
    d.assert_healthy();
}
macro_rules! selection_rows{($(($id:ident,$item:literal,$raw:expr,$cost:expr,$different:expr,$requested:expr)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;selection(&b,$item,$raw,$cost,$different,$requested).await;}
)*};}
include!("pvp_selection_rows.rs");
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_damaged_same_axe() {
    let b = Backend::stock("smolmc-flat").await;
    selection(&b, "diamond_axe", 9.0, 2, true, 1).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_invalid_negative() {
    let b = Backend::stock("smolmc-flat").await;
    selection(&b, "diamond_axe", 9.0, 2, true, -1).await;
}
