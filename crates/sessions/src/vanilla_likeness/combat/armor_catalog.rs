//! Generated vanilla 26.3 armor catalog (`Awaiting validation`).
//! Derived from official 26.3 datagen `components/item/*.json` (`EQUIPPABLE`, `ATTRIBUTE_MODIFIERS`).
//! VANILLA: `world/damagesource/CombatRules.java` (`getDamageAfterAbsorb`),
//!   `world/inventory/ArmorSlot.java` (`mayPlace`), `Attributes.{ARMOR,ARMOR_TOUGHNESS,KNOCKBACK_RESISTANCE}`.
//! EXPECT: each armor piece syncs exact armor/toughness/knockback_resistance attributes when worn,
//!   is rejected from mismatched armor slots, and reduces a 7.0 `diamond_sword` melee hit by the
//!   exact vanilla `CombatRules.getDamageAfterAbsorb` formula.
//! DETECTS: missing armor sets (copper, netherite, turtle), wrong defense/toughness/KB values,
//!   or broken armor slot validation.

use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

fn vanilla_after_armor(damage: f32, armor: f32, toughness: f32) -> f32 {
    let f = 2.0 + toughness / 4.0;
    let g = (armor - damage / f).clamp(armor * 0.2, 20.0);
    damage * (1.0 - g / 25.0)
}

async fn check_armor_attributes(item: &str, slot: usize, arm: f64, tough: f64, kb: f64) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Armored").await;
    let m = a.mark();
    s.fixture_inventory(&a, &[(slot, item, 1)]).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let arm_id = vanilla::attribute("armor");
    let tough_id = vanilla::attribute("armor_toughness");
    let kb_id = vanilla::attribute("knockback_resistance");
    let mut got_arm = None;
    let mut got_tough = None;
    let mut got_kb = None;
    for e in &ev {
        if let Cb::UpdateAttributes { id, values } = &e.pkt
            && *id == a.entity()
        {
            for v in values {
                let total = v.base
                    + v.modifiers
                        .iter()
                        .filter(|m| m.2 == 0)
                        .map(|m| m.1)
                        .sum::<f64>();
                if v.attribute == arm_id {
                    got_arm = Some(total);
                }
                if v.attribute == tough_id {
                    got_tough = Some(total);
                }
                if v.attribute == kb_id {
                    got_kb = Some(total);
                }
            }
        }
    }
    assert!(
        got_arm.is_some_and(|g| (g - arm).abs() < 1e-3),
        "{item}: armor want {arm}, got {got_arm:?}"
    );
    if tough > 0.0 {
        assert!(
            got_tough.is_some_and(|g| (g - tough).abs() < 1e-3),
            "{item}: toughness want {tough}, got {got_tough:?}"
        );
    }
    if kb > 0.0 {
        assert!(
            got_kb.is_some_and(|g| (g - kb).abs() < 1e-3),
            "{item}: knockback_resistance want {kb}, got {got_kb:?}"
        );
    }
    a.assert_healthy();
}

async fn check_armor_wrong_slot_rejected(item: &str, bad_slot: i16) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("SlotCheck").await;
    s.fixture_inventory(&a, &[(36, item, 1)]).await;
    s.tick(1).await;
    // Pick up from slot 36 onto cursor, then click mismatched armor slot.
    let st1 = a.st().inventory_state;
    a.send(out::container_click(0, st1, 36, 0, out::PICKUP, &[], None));
    s.tick(1).await;
    let st2 = a.st().inventory_state;
    a.send(out::container_click(
        0,
        st2,
        bad_slot,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    s.tick(1).await;
    // Force authoritative resync.
    let stale = a.st().inventory_state.wrapping_add(1);
    a.send(out::container_click(
        0,
        stale,
        -1,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    s.tick(1).await;
    assert!(
        a.st().inventory[bad_slot as usize].is_empty(),
        "{item} must be rejected from slot {bad_slot}"
    );
    assert_eq!(
        a.st().cursor.name(),
        item,
        "{item} must stay on cursor after wrong-slot click"
    );
    a.assert_healthy();
}

async fn check_armor_reduction(item: &str, slot: usize, arm: f64, tough: f64) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Attacker").await;
    let b = s.join("Defender").await;
    let bid = b.entity();
    s.until(&a, 10, "defender paired", |st| {
        st.entities.contains_key(&bid)
    })
    .await;
    a.move_to([0.5, 64.0, 0.5], true);
    b.move_to([2.0, 64.0, 0.5], true);
    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    s.fixture_inventory(&b, &[(slot, item, 1)]).await;
    s.tick(15).await;
    let m = b.mark();
    a.send(out::attack(bid));
    s.tick(2).await;
    let want_hp = 20.0 - vanilla_after_armor(7.0, arm as f32, tough as f32);
    let got_hp = b.st().health.map(|h| h.0);
    assert!(
        got_hp.is_some_and(|hp| (hp - want_hp).abs() < 1e-3),
        "{item} (arm={arm}, tough={tough}): expected hp={want_hp}, got {got_hp:?};
{}",
        fmt_events(&b.events_since(m))
    );
    a.assert_healthy();
    b.assert_healthy();
}

macro_rules! armor_cases {
    ($($mod_name:ident: ($item:literal, $slot:expr, $bad:expr, $arm:expr, $tough:expr, $kb:expr),)*) => {$(
        mod $mod_name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn equip_syncs_armor_attributes() {
                check_armor_attributes($item, $slot, $arm, $tough, $kb).await;
            }
            #[tokio::test(start_paused = true)]
            async fn wrong_armor_slot_rejected() {
                check_armor_wrong_slot_rejected($item, $bad).await;
            }
            #[tokio::test(start_paused = true)]
            async fn reduces_diamond_sword_damage_by_vanilla_formula() {
                check_armor_reduction($item, $slot, $arm, $tough).await;
            }
        }
    )*};
}

armor_cases! {
    chainmail_boots: ("chainmail_boots", 8usize, 5i16, 1.0_f64, 0.0_f64, 0_f64),
    chainmail_chestplate: ("chainmail_chestplate", 6usize, 7i16, 5.0_f64, 0.0_f64, 0_f64),
    chainmail_helmet: ("chainmail_helmet", 5usize, 6i16, 2.0_f64, 0.0_f64, 0_f64),
    chainmail_leggings: ("chainmail_leggings", 7usize, 8i16, 4.0_f64, 0.0_f64, 0_f64),
    copper_boots: ("copper_boots", 8usize, 5i16, 1.0_f64, 0.0_f64, 0_f64),
    copper_chestplate: ("copper_chestplate", 6usize, 7i16, 4.0_f64, 0.0_f64, 0_f64),
    copper_helmet: ("copper_helmet", 5usize, 6i16, 2.0_f64, 0.0_f64, 0_f64),
    copper_leggings: ("copper_leggings", 7usize, 8i16, 3.0_f64, 0.0_f64, 0_f64),
    diamond_boots: ("diamond_boots", 8usize, 5i16, 3.0_f64, 2.0_f64, 0_f64),
    diamond_chestplate: ("diamond_chestplate", 6usize, 7i16, 8.0_f64, 2.0_f64, 0_f64),
    diamond_helmet: ("diamond_helmet", 5usize, 6i16, 3.0_f64, 2.0_f64, 0_f64),
    diamond_leggings: ("diamond_leggings", 7usize, 8i16, 6.0_f64, 2.0_f64, 0_f64),
    golden_boots: ("golden_boots", 8usize, 5i16, 1.0_f64, 0.0_f64, 0_f64),
    golden_chestplate: ("golden_chestplate", 6usize, 7i16, 5.0_f64, 0.0_f64, 0_f64),
    golden_helmet: ("golden_helmet", 5usize, 6i16, 2.0_f64, 0.0_f64, 0_f64),
    golden_leggings: ("golden_leggings", 7usize, 8i16, 3.0_f64, 0.0_f64, 0_f64),
    iron_boots: ("iron_boots", 8usize, 5i16, 2.0_f64, 0.0_f64, 0_f64),
    iron_chestplate: ("iron_chestplate", 6usize, 7i16, 6.0_f64, 0.0_f64, 0_f64),
    iron_helmet: ("iron_helmet", 5usize, 6i16, 2.0_f64, 0.0_f64, 0_f64),
    iron_leggings: ("iron_leggings", 7usize, 8i16, 5.0_f64, 0.0_f64, 0_f64),
    leather_boots: ("leather_boots", 8usize, 5i16, 1.0_f64, 0.0_f64, 0_f64),
    leather_chestplate: ("leather_chestplate", 6usize, 7i16, 3.0_f64, 0.0_f64, 0_f64),
    leather_helmet: ("leather_helmet", 5usize, 6i16, 1.0_f64, 0.0_f64, 0_f64),
    leather_leggings: ("leather_leggings", 7usize, 8i16, 2.0_f64, 0.0_f64, 0_f64),
    netherite_boots: ("netherite_boots", 8usize, 5i16, 3.0_f64, 3.0_f64, 0.10000000149011612_f64),
    netherite_chestplate: ("netherite_chestplate", 6usize, 7i16, 8.0_f64, 3.0_f64, 0.10000000149011612_f64),
    netherite_helmet: ("netherite_helmet", 5usize, 6i16, 3.0_f64, 3.0_f64, 0.10000000149011612_f64),
    netherite_leggings: ("netherite_leggings", 7usize, 8i16, 6.0_f64, 3.0_f64, 0.10000000149011612_f64),
    turtle_helmet: ("turtle_helmet", 5usize, 6i16, 2.0_f64, 0.0_f64, 0_f64),
}
