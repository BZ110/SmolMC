//! Shield disabling gated by the attacker's active item, and `CombatRules`
//! bounds that only an armor attribute above the vanilla sets can reach (the
//! 20 cap) or a fractional armor value (the floor in `getArmorValue`).
//! Awaiting independent validation.
//!
//! `/attribute` needs operator permission; on SmolMC that gate currently
//! fails (`PRM-01`). The axe-while-blocking case uses plain items only.
//! Custom `weapon` / `blocks_attacks` component rows are not included: the
//! shared harness item decoder (`harness/packets.rs` `read_component`) does
//! not decode those components, so a client holding or seeing such an item
//! records a decode error (see the area document).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/player/Player.java` `blockUsingItem`:
//!   `attacker.getSecondsToDisableBlocking()` > 0 → `BlocksAttacks.disable`.
//! - `world/entity/LivingEntity.java` `getSecondsToDisableBlocking`
//!   (`Weapon.disableBlockingForSeconds` only when `weaponItem ==
//!   getActiveItem()`; `getActiveItem` is the use item while using one),
//!   `getArmorValue` (`Mth.floor(ARMOR)`).
//! - `world/item/component/Weapon.java` (`disable_blocking_for_seconds`,
//!   default 0; axes 5 via `ToolMaterial.applyToolProperties`),
//!   `world/item/component/BlocksAttacks.java` (`disable_cooldown_scale`
//!   default 1, `disableBlockingForTicks = round(seconds * scale * 20)`, 0 →
//!   no disable; omitted fields: delay 0, default reduction, item damage
//!   `(1, 0, 1)`, no sounds).
//! - `world/damagesource/CombatRules.java` `getDamageAfterAbsorb`
//!   (`clamp(armor - damage / toughness, armor * 0.2, 20)`, fraction clamped
//!   to [0, 1] when a weapon item exists).
//! - `server/commands/AttributeCommand.java` (base value set).
use super::edge_defense_support::*;
use super::formulas::after_armor;
use super::pvp_layers::{hit, prepare};
use super::pvp_support::{living_flags, op_command};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn cooldowns(ev: &[Event]) -> Vec<(String, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Cooldown { group, ticks } => Some((group.clone(), *ticks)),
            _ => None,
        })
        .collect()
}

/// VANILLA: `getSecondsToDisableBlocking` returns the axe's 5 seconds only
///   when the main-hand weapon is the attacker's active item. An attacker
///   that is itself using (raising) its off-hand shield has the shield as
///   active item, so the defender's shield is not disabled. Nothing in
///   `handleAttack` / `Player.attack` forbids attacking while using an item.
///   The blocked 9.0 hit still wears the defender's shield `floor(1 + 9)`.
/// EXPECT: defender health 20, block sound, no Cooldown packet for the
///   defender, defender still using the shield, shield damage 10.
/// DETECTS: axe disable applied regardless of the attacker's active item.
async fn axe_while_using_item(b: &Backend) {
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "diamond_axe", 1), (OFFHAND, "shield", 1)],
        &[(OFFHAND, "shield", 1)],
    )
    .await;
    raise_shield(b, &d, &a, OFFHAND, YAW_POS_X).await;
    raise_shield(b, &a, &d, OFFHAND, YAW_NEG_X).await;
    let (ae, de) = hit(b, &a, &d).await;
    assert_eq!(
        cooldowns(&de),
        vec![],
        "no shield cooldown while the attacker's active item is its own shield"
    );
    assert_health(&d, 20.0, "axe hit blocked");
    assert!(
        has_sound(&ae, "item.shield.block"),
        "the axe hit is blocked: {}",
        quiet(&ae)
    );
    assert!(!has_sound(&ae, "item.shield.break"), "no disable sound");
    b.tick(1).await;
    assert_eq!(
        living_flags(&a, d.entity()) & 1,
        1,
        "defender keeps blocking"
    );
    assert_eq!(
        wear(b, &d, &[OFFHAND]).await,
        vec![Some(10)],
        "blocked 9.0 wears floor(1 + 9)"
    );
    a.assert_healthy();
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn axe_does_not_disable_shield_while_attacker_uses_its_own_shield() {
    let b = Backend::smolmc(Spec::survival()).await;
    axe_while_using_item(&b).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_axe_does_not_disable_shield_while_attacker_uses_its_own_shield() {
    let b = Backend::stock("smolmc-flat").await;
    axe_while_using_item(&b).await;
}

/// VANILLA: `getArmorValue` is `Mth.floor(ARMOR)`; `CombatRules` clamps the
///   effective armor to at most 20. With the base ARMOR set by `/attribute`
///   (range 0..30, toughness 0) and a 7.0 diamond sword hit:
///   30 → `clamp(26.5, 6, 20) = 20` → `7 * (1 - 0.8)` (without the cap the
///   fraction would clamp to 1 and deal 0); 7.9 → floor 7 → after_armor(7, 7, 0).
/// EXPECT: health `20 - after_armor(7, floor(base), 0)`.
/// DETECTS: a missing 20 cap, fractional armor used unfloored.
async fn armor_attribute(b: &Backend, base: f32) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "diamond_sword", 1)], &[]).await;
    op_command(
        b,
        &d,
        &format!("attribute {DEFENDER} minecraft:armor base set {base}"),
        "base value for attribute",
        "commands.attribute.base_value.set.success[",
    )
    .await;
    b.tick_bulk(2).await;
    hit(b, &a, &d).await;
    assert_health(
        &d,
        20.0f32 - after_armor(7.0, base.floor(), 0.0),
        &format!("sword vs base armor {base}"),
    );
    d.assert_healthy();
}
#[tokio::test(start_paused = true)]
async fn armor_thirty_is_capped_at_twenty() {
    let b = Backend::smolmc(Spec::survival()).await;
    armor_attribute(&b, 30.0).await;
}
#[tokio::test(start_paused = true)]
async fn fractional_armor_is_floored() {
    let b = Backend::smolmc(Spec::survival()).await;
    armor_attribute(&b, 7.9).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_armor_thirty_is_capped_at_twenty() {
    let b = Backend::stock("smolmc-flat").await;
    armor_attribute(&b, 30.0).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fractional_armor_is_floored() {
    let b = Backend::stock("smolmc-flat").await;
    armor_attribute(&b, 7.9).await;
}
