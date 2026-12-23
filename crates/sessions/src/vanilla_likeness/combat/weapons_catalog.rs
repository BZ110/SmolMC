//! Generated vanilla 26.3 melee weapon & tool attribute + combat damage catalog (`Awaiting validation`).
//! Derived from official 26.3 datagen `components/item/*.json` (`DataComponents.ATTRIBUTE_MODIFIERS`).
//! VANILLA: `world/entity/player/Player.java` (`attack`), `Attributes.ATTACK_DAMAGE` (base 1.0),
//!   `Attributes.ATTACK_SPEED` (base 4.0).
//! EXPECT: holding each tool/weapon in hotbar 0 syncs its exact `attack_damage` and
//!   `attack_speed` attribute modifiers and deals exact full-charge melee damage `1.0 + mod`.
//! SPEARS: `ServerGamePacketListenerImpl.handleAttack` (`server/network/ServerGamePacketListenerImpl.java:2092`)
//!   skips `PIERCING_WEAPON` items, so an attack packet never damages a spear; the STAB
//!   player action (`ServerGamePacketListenerImpl.java:1468-1480`) runs `PiercingWeapon.attack`
//!   (`world/item/component/PiercingWeapon.java`), which reads the `ATTACK_DAMAGE` attribute
//!   (player base 1.0 `Player.java:210` + `0.0 + material.attackDamageBonus()`
//!   `Item.java:543`, `ToolMaterial.java:22-28`) and scales it by `baseDamageScaleFactor`
//!   (`Player.java:1168-1172`: 0.2 + s^2*0.8; full charge s=1 -> x1.0). The ray starts at
//!   eye + look*minReach with `AttackRange(2.0, 4.5, 2.0, 6.5, 0.125, 0.5)` (`Item.java:543`,
//!   `AttackRange.java:29`), so the target must stand beyond 2.0 blocks and be aimed at;
//!   `MINIMUM_ATTACK_CHARGE` 1.0 (`Item.java:543`) requires full charge
//!   (`Player.cannotAttackWithItem`, `Player.java:1794-1799`).
//! DETECTS: missing weapon/tool registrations (e.g. copper tools, spears, mace, trident),
//!   wrong damage/speed tables, or missing `UpdateAttributes`.

use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

async fn check_weapon_attributes(item: &str, dmg_mod: f64, spd_mod: f64) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Wielder").await;
    let m = a.mark();
    s.fixture_inventory(&a, &[(36, item, 1)]).await;
    s.tick(2).await;
    let ev = a.events_since(m);
    let atk_attr = vanilla::attribute("attack_damage");
    let spd_attr = vanilla::attribute("attack_speed");
    let mut got_dmg = None;
    let mut got_spd = None;
    for e in &ev {
        if let Cb::UpdateAttributes { id, values } = &e.pkt
            && *id == a.entity()
        {
            for v in values {
                if v.attribute == atk_attr {
                    got_dmg = Some(
                        v.base
                            + v.modifiers
                                .iter()
                                .filter(|m| m.2 == 0)
                                .map(|m| m.1)
                                .sum::<f64>(),
                    );
                }
                if v.attribute == spd_attr {
                    got_spd = Some(
                        v.base
                            + v.modifiers
                                .iter()
                                .filter(|m| m.2 == 0)
                                .map(|m| m.1)
                                .sum::<f64>(),
                    );
                }
            }
        }
    }
    let want_dmg = 1.0 + dmg_mod;
    let want_spd = 4.0 + spd_mod;
    assert!(
        got_dmg.is_some_and(|g| (g - want_dmg).abs() < 1e-3),
        "{item}: expected attack_damage={want_dmg}, got {got_dmg:?}; events:
{}",
        fmt_events(&ev)
    );
    assert!(
        got_spd.is_some_and(|g| (g - want_spd).abs() < 1e-3),
        "{item}: expected attack_speed={want_spd}, got {got_spd:?}; events:
{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

async fn check_weapon_melee_damage(item: &str, dmg_mod: f64, spd_mod: f64) {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Attacker").await;
    let b = s.join("Target").await;
    let bid = b.entity();
    s.until(&a, 10, "target paired", |st| st.entities.contains_key(&bid))
        .await;
    // Spears are `PIERCING_WEAPON` items: `handleAttack` skips attack packets
    // for them (ServerGamePacketListenerImpl.java:2092), and damage comes only
    // from the STAB player action (ServerGamePacketListenerImpl.java:1468-1480),
    // whose ray starts at eye + look*minReach with `AttackRange(2.0, 4.5, ...)`
    // (Item.java:543, AttackRange.java:29). Aim the attacker at +x, stand the
    // target beyond the 2.0 minimum reach, and send a STAB action.
    let spear = matches!(
        item,
        "wooden_spear"
            | "stone_spear"
            | "copper_spear"
            | "iron_spear"
            | "golden_spear"
            | "diamond_spear"
            | "netherite_spear"
    );
    let target_pos = if spear {
        [3.5, 64.0, 0.5]
    } else {
        [2.0, 64.0, 0.5]
    };
    a.move_to([0.5, 64.0, 0.5], true);
    if spear {
        a.send_all(vec![
            out::move_pos_rot([0.5, 64.0, 0.5], -90.0, 0.0, true),
            out::client_tick_end(),
        ]);
    }
    b.move_to(target_pos, true);
    s.fixture_inventory(&a, &[(36, item, 1)]).await;
    let atk_speed = (4.0 + spd_mod).max(0.1);
    let charge_ticks = if spear {
        // `MINIMUM_ATTACK_CHARGE` 1.0 (Item.java:543) requires a full charge
        // (`Player.cannotAttackWithItem`, Player.java:1794-1799); CHARGE ticks
        // is the proven full-charge wait (largest spear delay is 23 ticks).
        super::CHARGE
    } else {
        (20.0 / atk_speed).ceil() as u64 + 3
    };
    s.tick(charge_ticks).await;
    let m = b.mark();
    if spear {
        a.send_all(vec![
            out::player_action(out::STAB, [0; 3], 0, 1),
            out::client_tick_end(),
        ]);
    } else {
        a.send(out::attack(bid));
    }
    s.tick(2).await;
    let want_hp = (20.0 - (1.0 + dmg_mod) as f32).max(0.0);
    let got_hp = b.st().health.map(|h| h.0);
    assert!(
        got_hp.is_some_and(|hp| (hp - want_hp).abs() < 1e-3),
        "{item}: full-charge hit expected target hp={want_hp}, got {got_hp:?};
{}",
        fmt_events(&b.events_since(m))
    );
    a.assert_healthy();
    b.assert_healthy();
}

macro_rules! weapon_cases {
    ($($mod_name:ident: ($item:literal, $dmg:expr, $spd:expr, $_md:expr),)*) => {$(
        mod $mod_name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn mainhand_attributes_sync() {
                check_weapon_attributes($item, $dmg, $spd).await;
            }
            #[tokio::test(start_paused = true)]
            async fn full_charge_melee_damage() {
                check_weapon_melee_damage($item, $dmg, $spd).await;
            }
        }
    )*};
}

weapon_cases! {
    copper_axe: ("copper_axe", 8.0_f64, -3.200000047683716_f64, 190i32),
    copper_hoe: ("copper_hoe", 0.0_f64, -2.0_f64, 190i32),
    copper_pickaxe: ("copper_pickaxe", 2.0_f64, -2.799999952316284_f64, 190i32),
    copper_shovel: ("copper_shovel", 2.5_f64, -3.0_f64, 190i32),
    copper_spear: ("copper_spear", 1.0_f64, -2.8235294818878174_f64, 190i32),
    copper_sword: ("copper_sword", 4.0_f64, -2.4000000953674316_f64, 190i32),
    diamond_axe: ("diamond_axe", 8.0_f64, -3.0_f64, 1561i32),
    diamond_hoe: ("diamond_hoe", 0.0_f64, 0.0_f64, 1561i32),
    diamond_pickaxe: ("diamond_pickaxe", 4.0_f64, -2.799999952316284_f64, 1561i32),
    diamond_shovel: ("diamond_shovel", 4.5_f64, -3.0_f64, 1561i32),
    diamond_spear: ("diamond_spear", 3.0_f64, -3.0476189851760864_f64, 1561i32),
    diamond_sword: ("diamond_sword", 6.0_f64, -2.4000000953674316_f64, 1561i32),
    golden_axe: ("golden_axe", 6.0_f64, -3.0_f64, 32i32),
    golden_hoe: ("golden_hoe", 0.0_f64, -3.0_f64, 32i32),
    golden_pickaxe: ("golden_pickaxe", 1.0_f64, -2.799999952316284_f64, 32i32),
    golden_shovel: ("golden_shovel", 1.5_f64, -3.0_f64, 32i32),
    golden_spear: ("golden_spear", 0.0_f64, -2.9473683834075928_f64, 32i32),
    golden_sword: ("golden_sword", 3.0_f64, -2.4000000953674316_f64, 32i32),
    iron_axe: ("iron_axe", 8.0_f64, -3.0999999046325684_f64, 250i32),
    iron_hoe: ("iron_hoe", 0.0_f64, -1.0_f64, 250i32),
    iron_pickaxe: ("iron_pickaxe", 3.0_f64, -2.799999952316284_f64, 250i32),
    iron_shovel: ("iron_shovel", 3.5_f64, -3.0_f64, 250i32),
    iron_spear: ("iron_spear", 2.0_f64, -2.9473683834075928_f64, 250i32),
    iron_sword: ("iron_sword", 5.0_f64, -2.4000000953674316_f64, 250i32),
    mace: ("mace", 5.0_f64, -3.4000000953674316_f64, 500i32),
    netherite_axe: ("netherite_axe", 9.0_f64, -3.0_f64, 2031i32),
    netherite_hoe: ("netherite_hoe", 0.0_f64, 0.0_f64, 2031i32),
    netherite_pickaxe: ("netherite_pickaxe", 5.0_f64, -2.799999952316284_f64, 2031i32),
    netherite_shovel: ("netherite_shovel", 5.5_f64, -3.0_f64, 2031i32),
    netherite_spear: ("netherite_spear", 4.0_f64, -3.13043475151062_f64, 2031i32),
    netherite_sword: ("netherite_sword", 7.0_f64, -2.4000000953674316_f64, 2031i32),
    stone_axe: ("stone_axe", 8.0_f64, -3.200000047683716_f64, 131i32),
    stone_hoe: ("stone_hoe", 0.0_f64, -2.0_f64, 131i32),
    stone_pickaxe: ("stone_pickaxe", 2.0_f64, -2.799999952316284_f64, 131i32),
    stone_shovel: ("stone_shovel", 2.5_f64, -3.0_f64, 131i32),
    stone_spear: ("stone_spear", 1.0_f64, -2.666666626930237_f64, 131i32),
    stone_sword: ("stone_sword", 4.0_f64, -2.4000000953674316_f64, 131i32),
    trident: ("trident", 8.0_f64, -2.9000000953674316_f64, 250i32),
    wooden_axe: ("wooden_axe", 6.0_f64, -3.200000047683716_f64, 59i32),
    wooden_hoe: ("wooden_hoe", 0.0_f64, -3.0_f64, 59i32),
    wooden_pickaxe: ("wooden_pickaxe", 1.0_f64, -2.799999952316284_f64, 59i32),
    wooden_shovel: ("wooden_shovel", 1.5_f64, -3.0_f64, 59i32),
    wooden_spear: ("wooden_spear", 0.0_f64, -2.4615384340286255_f64, 59i32),
    wooden_sword: ("wooden_sword", 3.0_f64, -2.4000000953674316_f64, 59i32),
}
