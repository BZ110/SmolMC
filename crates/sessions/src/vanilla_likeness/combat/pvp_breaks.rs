//! Last-durability melee boundary matrix. Candidate, awaiting independent validation.
use super::pvp_layers::{expect_slot, hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

// Only sets initial durability; actual wear/break is executed by the attack packet.
pub(super) async fn damaged(
    b: &Backend,
    c: &Client,
    name: &str,
    slot: usize,
    item: &str,
    value: i32,
) {
    match b {
        Backend::SmolMc(s) => {
            let stack = smolmc_protocol_777::pvp::Item::new(
                vanilla::item_id(item),
                1,
                value as u16,
            )
            .unwrap_or_else(|| {
                panic!(
                    "PRECONDITION: MISSING FUNCTIONALITY: cannot construct {item} damage={value}"
                )
            });
            s.with_game(c, |g| {
                g.inventory.slots[slot] = stack;
                g.inventory.changed();
            })
            .await;
            s.push_inventory(c).await;
        }
        Backend::Stock(s) => {
            let target = match slot {
                5 => "armor.head",
                6 => "armor.chest",
                7 => "armor.legs",
                8 => "armor.feet",
                36 => "hotbar.0",
                37 => "hotbar.1",
                45 => "weapon.offhand",
                _ => panic!("fixture slot {slot}"),
            };
            s.run(&format!("item replace entity {name} {target} with minecraft:{item}[minecraft:damage={value}]"),"Replaced ").await;
        }
    }
    b.tick_bulk(2).await;
    b.refresh_inventory(c).await;
    expect_slot(
        c,
        slot,
        item,
        value,
        "PRECONDITION: exact damaged component",
    );
}
fn check_break(
    c: &Client,
    observer: &Client,
    slot: usize,
    item: &str,
    max: i32,
    initial: i32,
    cost: i32,
    code: i8,
    own: &[Event],
    other: &[Event],
) {
    let broken = initial + cost >= max;
    if broken {
        assert!(
            c.st().inventory[slot].is_empty(),
            "{item}: slot {slot} must be empty at damage {} >= {max}",
            initial + cost
        );
    } else {
        expect_slot(
            c,
            slot,
            item,
            initial + cost,
            "remaining durability after hit",
        );
    }
    for (who, ev) in [(c, own), (observer, other)] {
        let count = entity_events(ev, c.entity())
            .iter()
            .filter(|&&x| x == code)
            .count();
        assert_eq!(
            count,
            usize::from(broken),
            "{item}: equipment break event {code}, receiver {}: {}",
            who.st().name,
            quiet(ev)
        );
    }
}
/// VANILLA: ArmorType.getDurability, ArmorMaterials, Items.humanoidArmor;
/// LivingEntity.doHurtEquipment -> ItemStack.hurtAndBreak/applyDamage ->
/// onEquippedItemBroken -> stopLocationBasedEffects; getDamageAfterArmorAbsorb
/// reads armor AFTER this operation. ServerLevel.broadcastEntityEvent includes
/// tracking players and self. EXPECT: 9 raw axe damage costs 2 durability,
/// exact/over threshold empties slot and emits slot-specific event; the broken
/// armor no longer mitigates the breaking hit. With one durability remaining,
/// the piece still mitigates the hit. DETECTS: off-by-one break, stale armor
/// modifiers, wrong event routing, durability based on post-mitigation damage.
/// LIMITS: one unenchanted armor piece, no other damage or effects.
async fn armor_break(
    b: &Backend,
    item: &str,
    slot: usize,
    max: i32,
    armor: f32,
    tough: f32,
    remaining: i32,
    code: i8,
) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, "diamond_axe", 1)], &[(slot, item, 1)]).await;
    damaged(b, &d, "PvpDefender", slot, item, max - remaining).await;
    b.tick_bulk(CHARGE).await;
    let (ae, de) = hit(b, &a, &d).await;
    let ty = player_attack_type(&d);
    assert!(
        damage_events(&de, d.entity())
            .iter()
            .any(|(t, _, _, _)| *t == ty),
        "positive melee event"
    );
    let raw = 9.0;
    let expected = if remaining <= 2 {
        raw
    } else {
        super::formulas::after_armor(raw, armor, tough)
    };
    assert_health(
        &d,
        20.0 - expected,
        &format!("{item} with remaining durability {remaining}, breaking hit reduction"),
    );
    b.refresh_inventory(&d).await;
    check_break(&d, &a, slot, item, max, max - remaining, 2, code, &de, &ae);
    a.assert_healthy();
    d.assert_healthy();
}
/// VANILLA: ToolMaterial.applyToolProperties / applySwordProperties sets
/// Weapon.itemDamagePerAttack 2 or 1; Items and ToolMaterial specify base damage
/// and durability. Player.attack computes damage before itemAttackInteraction,
/// then ItemStack.postHurtEnemy -> hurtAndBreak. EXPECT: last hit still uses the
/// equipped weapon's full damage, then exact/over threshold empties mainhand and
/// sends event 47 to wearer and observer. Remaining cost+1 survives with one point.
/// DETECTS: pre-attack break, wrong weapon cost, silent break, stale hotbar stack.
/// LIMITS: full charge, no effects, unarmored victim; no Unbreaking.
async fn weapon_break(b: &Backend, item: &str, max: i32, raw: f32, cost: i32, remaining: i32) {
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, item, 1)], &[]).await;
    damaged(b, &a, "PvpAttacker", 36, item, max - remaining).await;
    b.tick_bulk(CHARGE).await;
    let (ae, de) = hit(b, &a, &d).await;
    assert_health(
        &d,
        20.0 - raw,
        &format!("{item}: final hit with {remaining} durability"),
    );
    let ty = player_attack_type(&d);
    assert!(
        damage_events(&de, d.entity())
            .iter()
            .any(|(t, _, _, _)| *t == ty),
        "positive melee event"
    );
    b.refresh_inventory(&a).await;
    check_break(&a, &d, 36, item, max, max - remaining, cost, 47, &ae, &de);
    a.assert_healthy();
    d.assert_healthy();
}
macro_rules! armor_rows {($(($id:ident,$item:literal,$slot:expr,$max:expr,$a:expr,$t:expr,$remaining:expr,$code:expr)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;armor_break(&b,$item,$slot,$max,$a,$t,$remaining,$code).await;})*};}
macro_rules! weapon_rows {($(($id:ident,$item:literal,$max:expr,$raw:expr,$cost:expr,$remaining:expr)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;weapon_break(&b,$item,$max,$raw,$cost,$remaining).await;})*};}
include!("pvp_break_rows.rs");
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_break_diamond_helmet() {
    let b = Backend::stock("smolmc-flat").await;
    armor_break(&b, "diamond_helmet", 5, 363, 3.0, 2.0, 2, 49).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_survive_netherite_chest() {
    let b = Backend::stock("smolmc-flat").await;
    armor_break(&b, "netherite_chestplate", 6, 592, 8.0, 3.0, 3, 50).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_overrun_iron_boots() {
    let b = Backend::stock("smolmc-flat").await;
    armor_break(&b, "iron_boots", 8, 195, 2.0, 0.0, 1, 52).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_break_sword() {
    let b = Backend::stock("smolmc-flat").await;
    weapon_break(&b, "diamond_sword", 1561, 7.0, 1, 1).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_overrun_axe() {
    let b = Backend::stock("smolmc-flat").await;
    weapon_break(&b, "wooden_axe", 59, 7.0, 2, 1).await;
}
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_survive_pickaxe() {
    let b = Backend::stock("smolmc-flat").await;
    weapon_break(&b, "iron_pickaxe", 250, 4.0, 2, 3).await;
}
