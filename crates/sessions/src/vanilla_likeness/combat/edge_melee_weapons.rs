//! Melee-core edges per weapon class against mobs, and non-weapon items in
//! PvP (Awaiting independent validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - Damage: `Player.attack` with ATTACK_DAMAGE = 1.0 + `(baseline +
//!   ToolMaterial.attackDamageBonus)` (`world/item/Items.java`,
//!   `ToolMaterial.java`; see `weapons.rs` for the full table); full strength
//!   after `CHARGE` ticks.
//! - Wear: `Player.itemAttackInteraction` → `ItemStack.hurtEnemy` returns true
//!   only with a `DataComponents.WEAPON` component, and then
//!   `postHurtEnemy` → `hurtAndBreak(Weapon.itemDamagePerAttack)`: swords 1
//!   (`new Weapon(1)`), axes/pickaxes/shovels/hoes 2
//!   (`ToolMaterial.applyToolProperties`: `new Weapon(2, …)`). Items without
//!   the component (stick, shears, bow, fishing rod, flint and steel, shield,
//!   armor, blocks) are never worn by attacking, even when damageable.
//! - Mob health: `AbstractCow.createAttributes` MAX_HEALTH 10, observed as
//!   entity data index 9 (`LivingEntity.DATA_HEALTH_ID`); no armor.
//! - Armor and other items in the main hand add no attack modifiers (their
//!   modifiers are for armor slots, `ArmorMaterial.createAttributes`).
use super::edge_melee_support::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

fn slot_is(c: &Client, slot: usize, name: &str, count: i32, damage: i32, what: &str) {
    let st = c.st();
    let s = &st.inventory[slot];
    assert_eq!(
        (s.name(), s.count, s.damage().unwrap_or(0)),
        (name, count, damage),
        "{what}: slot {slot} holds {}",
        s.show()
    );
}

/// VANILLA: one full-strength hit on a cow (10 health) with `item`.
/// EXPECT: the cow's health metadata is `10 − attr`; the weapon's
///   `minecraft:damage` is `wear` (2 for tools, 1 for swords, 0 for
///   non-weapons).
/// DETECTS: wrong damage for this weapon class against mobs, tool wear of 1,
///   non-weapon items worn by attacking.
async fn cow_hit(b: &Backend, item: &str, attr: f32, wear: i32) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, item, 1)]),
        p([-4.5, 64.0, 0.5], YAW_POS_X, &[]),
        None,
    )
    .await;
    let cow = b.summon_mob(&f.a, "cow", [2.5, 64.0, 0.5]).await;
    b.tick_bulk(1).await;
    f.a.send_all(atk(cow));
    b.quiet().await;
    b.tick_bulk(2).await;
    assert_eq!(
        tracked_health(&f.a, cow),
        Some(10.0 - attr),
        "cow after one {item} hit:\n{}",
        tail(&f.a, 20)
    );
    b.refresh_inventory(&f.a).await;
    slot_is(
        &f.a,
        HOTBAR0,
        item,
        1,
        wear,
        &format!("{item} after hitting a cow"),
    );
    f.a.assert_healthy();
}

/// VANILLA: a non-weapon item in the main hand: base ATTACK_DAMAGE 1.0, no
///   sweep (not a sword) → strong sound, and no wear (no WEAPON component).
/// EXPECT: D at 19, sounds `[strong]`, the stack unchanged (count, damage 0).
/// DETECTS: durability loss for damageable non-weapons, bonus damage from
///   armor or other items held in hand, stack count consumed.
async fn non_weapon(b: &Backend, item: &str, count: i32) {
    let f = arena(
        b,
        p(A_POS, YAW_POS_X, &[(HOTBAR0, item, count)]),
        p(B_POS, YAW_NEG_X, &[]),
        None,
    )
    .await;
    let m = f.a.mark();
    f.a.send_all(atk(f.d.entity()));
    b.quiet().await;
    b.tick_bulk(2).await;
    assert_health(&f.d, 19.0, &format!("hit with {item}"));
    assert_eq!(
        attack_sounds(&f.a.events_since(m)),
        vec!["entity.player.attack.strong".to_string()],
        "{item}"
    );
    b.refresh_inventory(&f.a).await;
    slot_is(
        &f.a,
        HOTBAR0,
        item,
        count,
        0,
        &format!("{item} after a hit"),
    );
    f.a.assert_healthy();
}

dual_cases! {
    cow_wooden_sword: cow_hit("wooden_sword", 4.0, 1);
    cow_stone_sword: cow_hit("stone_sword", 5.0, 1);
    cow_iron_sword: cow_hit("iron_sword", 6.0, 1);
    cow_golden_sword: cow_hit("golden_sword", 4.0, 1);
    cow_wooden_axe: cow_hit("wooden_axe", 7.0, 2);
    cow_golden_axe: cow_hit("golden_axe", 7.0, 2);
    cow_stone_pickaxe: cow_hit("stone_pickaxe", 3.0, 2);
    cow_diamond_pickaxe: cow_hit("diamond_pickaxe", 5.0, 2);
    cow_wooden_shovel: cow_hit("wooden_shovel", 2.5, 2);
    cow_iron_shovel: cow_hit("iron_shovel", 4.5, 2);
    cow_golden_hoe: cow_hit("golden_hoe", 1.0, 2);
    cow_iron_hoe: cow_hit("iron_hoe", 1.0, 2);
    cow_stick: cow_hit("stick", 1.0, 0);
    cow_shears: cow_hit("shears", 1.0, 0);
    cow_bow: cow_hit("bow", 1.0, 0);
    cow_fishing_rod: cow_hit("fishing_rod", 1.0, 0);
    pvp_stick: non_weapon("stick", 1);
    pvp_dirt_stack: non_weapon("dirt", 64);
    pvp_shears: non_weapon("shears", 1);
    pvp_bow: non_weapon("bow", 1);
    pvp_fishing_rod: non_weapon("fishing_rod", 1);
    pvp_flint_and_steel: non_weapon("flint_and_steel", 1);
    pvp_shield_in_main_hand: non_weapon("shield", 1);
    pvp_netherite_chestplate_in_hand: non_weapon("netherite_chestplate", 1);
}
