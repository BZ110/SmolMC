//! Custom `minecraft:weapon` components, `max_damage` / `unbreakable` on
//! weapons, and `blocks_attacks.disable_cooldown_scale` against an axe.
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/item/component/Weapon.java`: `item_damage_per_attack`
//!   (default 1, non-negative), `disable_blocking_for_seconds` (default 0).
//! - `world/item/ItemStack.java` `hurtEnemy` (true only with a WEAPON
//!   component), `postHurtEnemy` (`hurtAndBreak(itemDamagePerAttack,
//!   MAINHAND)`), `hurtAndBreak` / `processDurabilityChange`
//!   (`isDamageableItem` = MAX_DAMAGE && !UNBREAKABLE && DAMAGE; otherwise
//!   0), `applyDamage` (`setDamageValue` clamps to `[0, max]`, `isBroken` →
//!   `shrink(1)` and `onEquippedItemBroken`).
//! - `world/entity/player/Player.java` `attack` → `itemAttackInteraction`
//!   (only when `hurtOrSimulate` returned true), `blockUsingItem`
//!   (`attacker.getSecondsToDisableBlocking() > 0` → `BlocksAttacks.disable`).
//! - `world/entity/LivingEntity.java` `getSecondsToDisableBlocking`
//!   (WEAPON of `getWeaponItem()` = main hand, and only when it is the
//!   attacker's `getActiveItem()`), `entityEventForEquipmentBreak`
//!   (MAINHAND 47), `applyItemBlocking`, `hurtServer`.
//! - `world/item/component/BlocksAttacks.java` `disable`
//!   (`round(seconds * disable_cooldown_scale * 20)`, only `> 0` adds the
//!   cooldown, stops using and plays `disabled_sound` at volume 0.8),
//!   `onBlocked` (`block_sound` at volume 1.0), `ItemDamageFunction.DEFAULT`
//!   `(1, 0, 1)`, codec defaults (delay 0, one 90° full reduction, no sounds,
//!   no bypass) when the component is given with omitted fields.
//! - `world/item/Items.java` SHIELD (`ItemDamageFunction(3, 1, 1)`,
//!   `block_sound` / `disabled_sound` shield sounds), `ToolMaterial` (diamond
//!   sword 7.0, diamond axe 9.0 with `Weapon(2, 5.0)`).
use super::edge_components_support::*;
use super::edge_melee_support::{arena, dual_cases, p};
use super::pvp_support::living_flags;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Component;

fn weapon_is(want: (i32, f32)) -> impl Fn(&Component) -> bool {
    move |c| matches!(c, Component::Weapon { damage_per_attack, disable_blocking_seconds } if (*damage_per_attack, *disable_blocking_seconds) == want)
}

/// VANILLA: `postHurtEnemy` wears the main-hand weapon by its WEAPON
///   component's `item_damage_per_attack` after a hit that `hurtOrSimulate`
///   accepted; `hurtAndBreak(0)` changes nothing (`applyDamage` only for a
///   non-zero amount). A 7.0 diamond sword hit on an unarmored player.
/// EXPECT: defender health 13.0; the sword's damage afterwards is `per_hit`
///   (absent/0 for 0).
/// DETECTS: a fixed 1-per-hit sword wear ignoring the component, wear 2
///   (tool rule) applied to swords, zero-wear weapons still worn.
async fn per_attack_wear(b: &Backend, per_hit: i32) {
    let spec = format!("diamond_sword[weapon={{item_damage_per_attack:{per_hit}}}]");
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, spec.as_str(), 1)]),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    expect_component(b, &f.a, HOTBAR0, "weapon", weapon_is((per_hit, 0.0))).await;
    hit(b, &f.a, &f.d).await;
    assert_health(&f.d, 13.0, "diamond sword hit");
    b.refresh_inventory(&f.a).await;
    assert_eq!(
        slot_damage(&f.a, HOTBAR0),
        Some(per_hit),
        "sword wear = item_damage_per_attack: {}",
        slot_show(&f.a, HOTBAR0)
    );
    f.a.assert_healthy();
    f.d.assert_healthy();
}

/// VANILLA: a diamond sword with `max_damage=3` and
///   `item_damage_per_attack` 5: `applyDamage(5)` → `setDamageValue` clamps
///   to 3 = max → `isBroken` → `shrink(1)` and `onEquippedItemBroken` →
///   `broadcastEntityEvent(47)` (MAINHAND). The hit itself still deals 7.0.
/// EXPECT: defender health 13.0; attacker main hand empty; entity event 47
///   for the attacker seen by the attacker and by the defender (tracker).
/// DETECTS: `max_damage` ignored (default 1561), wear clamped without
///   breaking, missing break event.
async fn breaks_at_custom_max(b: &Backend) {
    let f = arena(
        b,
        p(
            A_POS,
            YAW_POS_X,
            &[(
                HOTBAR0,
                "diamond_sword[max_damage=3,weapon={item_damage_per_attack:5}]",
                1,
            )],
        ),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    expect_component(b, &f.a, HOTBAR0, "max_damage", |c| {
        *c == Component::VarInt(3)
    })
    .await;
    let (ae, de) = hit(b, &f.a, &f.d).await;
    assert_health(&f.d, 13.0, "the breaking hit still lands");
    assert!(
        entity_events(&ae, f.a.entity()).contains(&47),
        "attacker sees its own main-hand break (47): {}",
        quiet(&ae)
    );
    assert!(
        entity_events(&de, f.a.entity()).contains(&47),
        "tracker sees the attacker's main-hand break (47): {}",
        quiet(&de)
    );
    b.refresh_inventory(&f.a).await;
    assert!(
        f.a.st().inventory[HOTBAR0].is_empty(),
        "sword broke: {}",
        slot_show(&f.a, HOTBAR0)
    );
    f.a.assert_healthy();
    f.d.assert_healthy();
}

/// VANILLA: `isDamageableItem` is false with UNBREAKABLE, so
///   `processDurabilityChange` returns 0: a diamond sword one point from
///   breaking (damage 1560 of 1561) is neither worn nor broken.
/// EXPECT: defender health 13.0; the sword stays with damage 1560.
/// DETECTS: unbreakable ignored for attack wear (the sword would break).
async fn unbreakable_weapon(b: &Backend) {
    let f = arena(
        b,
        p(
            A_POS,
            YAW_POS_X,
            &[(HOTBAR0, "diamond_sword[unbreakable={},damage=1560]", 1)],
        ),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    expect_component(b, &f.a, HOTBAR0, "unbreakable", |c| *c == Component::Unit).await;
    let (ae, _) = hit(b, &f.a, &f.d).await;
    assert_health(&f.d, 13.0, "hit with an unbreakable sword");
    assert!(
        !entity_events(&ae, f.a.entity()).contains(&47),
        "no break event"
    );
    b.refresh_inventory(&f.a).await;
    let name = f.a.st().inventory[HOTBAR0].name();
    assert_eq!(
        (name, slot_damage(&f.a, HOTBAR0)),
        ("diamond_sword", Some(1560)),
        "unbreakable sword unchanged: {}",
        slot_show(&f.a, HOTBAR0)
    );
    f.a.assert_healthy();
}

/// VANILLA: a stick with `weapon={disable_blocking_for_seconds:3}` is a
///   main-hand weapon and the attacker's active item, so
///   `getSecondsToDisableBlocking` = 3 for the blocked 1.0 punch; the
///   shield's `disable` gives `round(3 * 1 * 20)` = 60 ticks, stops using
///   and plays `item.shield.break`; `onBlocked` still plays
///   `item.shield.block`. Blocked 1.0 < shield threshold 3 → no shield wear.
/// EXPECT: defender health 20; Cooldown `[("minecraft:shield", 60)]` to the
///   defender; block and break sounds; defender no longer using; shield
///   damage 0.
/// DETECTS: disabling tied to the axe item or tag instead of the WEAPON
///   component; the axe's fixed 100 ticks.
async fn non_axe_disables(b: &Backend) {
    let f = arena(
        b,
        p(
            A_POS,
            YAW_POS_X,
            &[(HOTBAR0, "stick[weapon={disable_blocking_for_seconds:3}]", 1)],
        ),
        p(B_POS, YAW_NEG_X, &[(OFFHAND, "shield", 1)]),
        None,
    )
    .await;
    expect_component(b, &f.a, HOTBAR0, "weapon", weapon_is((1, 3.0))).await;
    raise(b, &f.a, &f.d, OFFHAND, YAW_NEG_X).await;
    let (ae, de) = hit(b, &f.a, &f.d).await;
    assert_health(&f.d, 20.0, "punch blocked");
    assert_eq!(
        cooldowns(&de),
        vec![("minecraft:shield".to_string(), 60)],
        "shield disabled for round(3 * 20) ticks"
    );
    assert!(
        has_sound(&ae, "item.shield.block") && has_sound(&ae, "item.shield.break"),
        "block and disable sounds: {}",
        quiet(&ae)
    );
    b.tick(1).await;
    assert_eq!(
        living_flags(&f.a, f.d.entity()) & 1,
        0,
        "shield lowered by the disable"
    );
    assert_eq!(
        wear(b, &f.d, &[OFFHAND]).await,
        vec![Some(0)],
        "1.0 blocked is below the shield's wear threshold 3"
    );
    f.d.assert_healthy();
}

/// VANILLA: `getWeaponItem()` is the main hand. A disabling WEAPON item in
///   the attacker's off hand with an empty main hand gives
///   `getSecondsToDisableBlocking` = 0.
/// EXPECT: punch blocked (health 20, block sound), no Cooldown, no break
///   sound, defender still using the shield.
/// DETECTS: weapon components read from the off hand / any hand.
async fn offhand_disabler_inert(b: &Backend) {
    let f = arena(
        b,
        p(
            A_POS,
            YAW_POS_X,
            &[(OFFHAND, "stick[weapon={disable_blocking_for_seconds:5}]", 1)],
        ),
        p(B_POS, YAW_NEG_X, &[(OFFHAND, "shield", 1)]),
        None,
    )
    .await;
    expect_component(b, &f.a, OFFHAND, "weapon", weapon_is((1, 5.0))).await;
    raise(b, &f.a, &f.d, OFFHAND, YAW_NEG_X).await;
    let (ae, de) = hit(b, &f.a, &f.d).await;
    assert_health(&f.d, 20.0, "punch blocked");
    assert_eq!(cooldowns(&de), vec![], "no disable from an off-hand weapon");
    assert!(
        has_sound(&ae, "item.shield.block"),
        "block sound: {}",
        quiet(&ae)
    );
    assert!(!has_sound(&ae, "item.shield.break"), "no disable sound");
    b.tick(1).await;
    assert_eq!(
        living_flags(&f.a, f.d.entity()) & 1,
        1,
        "defender keeps blocking"
    );
    f.d.assert_healthy();
}

/// VANILLA: a shield whose `blocks_attacks` sets `disable_cooldown_scale`
///   (other fields omitted → delay 0, full 90° reduction, item damage
///   `(1, 0, 1)`, no bypass; the two sounds are given explicitly). A diamond
///   axe (9.0, disable 5 s): `round(5 * scale * 20)` ticks; scale 0 → 0 →
///   `disable` does nothing (no cooldown, no stop, no sound). Wear
///   `floor(0 + 1 * 9)` = 9 either way.
/// EXPECT: scale 0: no Cooldown, block sound only, still using; scale 2:
///   Cooldown 200, block and break sounds, lowered. Health 20, shield
///   damage 9.
/// DETECTS: a scale ignored or applied to the wrong term, the shield's
///   own `(3, 1, 1)` wear kept after replacing the component.
async fn cooldown_scale(b: &Backend, scale: i32) {
    let shield = format!(
        "shield[blocks_attacks={{disable_cooldown_scale:{scale},block_sound:\"minecraft:item.shield.block\",disabled_sound:\"minecraft:item.shield.break\"}}]"
    );
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, "diamond_axe", 1)]),
        p(B_POS, YAW_NEG_X, &[(OFFHAND, shield.as_str(), 1)]),
        None,
    )
    .await;
    expect_component(b, &f.d, OFFHAND, "blocks_attacks", |c| matches!(c, Component::BlocksAttacks(x) if x.disable_cooldown_scale == scale as f32 && x.item_damage == (1.0, 0.0, 1.0))).await;
    raise(b, &f.a, &f.d, OFFHAND, YAW_NEG_X).await;
    let (ae, de) = hit(b, &f.a, &f.d).await;
    assert_health(&f.d, 20.0, "axe blocked");
    let want = if scale == 0 {
        vec![]
    } else {
        vec![("minecraft:shield".to_string(), 100 * scale)]
    };
    assert_eq!(cooldowns(&de), want, "cooldown round(5 * {scale} * 20)");
    assert!(
        has_sound(&ae, "item.shield.block"),
        "block sound: {}",
        quiet(&ae)
    );
    assert_eq!(
        has_sound(&ae, "item.shield.break"),
        scale != 0,
        "disable sound only with a cooldown"
    );
    b.tick(1).await;
    assert_eq!(
        living_flags(&f.a, f.d.entity()) & 1,
        if scale == 0 { 1 } else { 0 },
        "using flag after the hit"
    );
    assert_eq!(
        wear(b, &f.d, &[OFFHAND]).await,
        vec![Some(9)],
        "default item damage floor(9)"
    );
    f.d.assert_healthy();
}
use super::edge_defense_support::wear;

dual_cases! {
    weapon_item_damage_per_attack_zero_keeps_sword_pristine: per_attack_wear(0);
    weapon_item_damage_per_attack_five_wears_five: per_attack_wear(5);
    weapon_wear_breaks_sword_at_custom_max_damage_event_47: breaks_at_custom_max();
    unbreakable_sword_is_not_worn_or_broken: unbreakable_weapon();
    stick_weapon_disable_three_seconds_disables_shield_sixty_ticks: non_axe_disables();
    disabling_weapon_in_offhand_does_not_disable: offhand_disabler_inert();
    shield_disable_cooldown_scale_zero_never_disables: cooldown_scale(0);
    shield_disable_cooldown_scale_two_doubles_axe_cooldown: cooldown_scale(2);
}
