//! Candidate PvP damage-pipeline and shield-angle scenarios. Awaiting independent validation.
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

// Player absorption metadata: Entity defines 8 fields, LivingEntity 7,
// Avatar 2, then Player.DATA_PLAYER_ABSORPTION_ID (17).
fn absorption(c: &Client) -> f32 {
    match c.st().self_meta.get(&17) {
        Some(MetaValue::Float(x)) => *x,
        v => panic!("PRECONDITION: player absorption metadata index 17, got {v:?}"),
    }
}
pub(super) fn expect_slot(c: &Client, slot: usize, name: &str, damage: i32, stage: &str) {
    let st = c.st();
    let stack = st.inventory.get(slot).expect("inventory slot");
    assert_eq!(
        (stack.name(), stack.count, stack.damage().unwrap_or(0)),
        (name, 1, damage),
        "{stage}: slot {slot}: {}",
        stack.show()
    );
}
async fn equip(b: &Backend, c: &Client, name: &str, items: &[(usize, &str, i32)]) {
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(c, items).await,
        Backend::Stock(s) => {
            s.clear(name).await;
            for &(slot, item, count) in items {
                let target = match slot {
                    5 => "armor.head",
                    6 => "armor.chest",
                    7 => "armor.legs",
                    8 => "armor.feet",
                    36 => "hotbar.0",
                    37 => "hotbar.1",
                    45 => "weapon.offhand",
                    _ => panic!("unsupported fixture slot {slot}"),
                };
                s.run(
                    &format!("item replace entity {name} {target} with minecraft:{item} {count}"),
                    "Replaced ",
                )
                .await;
            }
        }
    }
    b.tick_bulk(2).await;
    b.refresh_inventory(c).await;
    for &(slot, item, _) in items {
        expect_slot(c, slot, item, 0, "PRECONDITION: equipped pristine item");
    }
}
pub(super) async fn effect(b: &Backend, c: &Client, name: &str, kind: &str, amp: i32) {
    if amp < 0 {
        return;
    }
    match b {
        Backend::SmolMc(s) => s.fixture_effect(c, kind, amp as u8, 1200).await,
        Backend::Stock(s) => {
            s.run(
                &format!("effect give {name} minecraft:{kind} 60 {amp}"),
                "Applied effect",
            )
            .await;
        }
    }
    b.tick_bulk(2).await;
    let id = vanilla::mob_effect(kind);
    assert!(
        c.st()
            .effects
            .get(&id)
            .is_some_and(|(a, t, _)| *a == amp && *t > 0),
        "PRECONDITION: active {kind} amplifier {amp}"
    );
}
pub(super) async fn prepare(
    b: &Backend,
    yaw: f32,
    a_items: &[(usize, &str, i32)],
    d_items: &[(usize, &str, i32)],
) -> (Client, Client) {
    let a = b.join("PvpAttacker").await;
    let d = b.join("PvpDefender").await;
    b.freeze().await;
    if let Backend::Stock(s) = b {
        s.run(
            "gamerule natural_health_regeneration false",
            "natural_health_regeneration",
        )
        .await;
    }
    b.move_player(&a, "PvpAttacker", A_POS, Some((YAW_POS_X, 0.0)))
        .await;
    b.move_player(&d, "PvpDefender", B_POS, Some((yaw, 0.0)))
        .await;
    // Same known position and on-ground state, including a real packet on stock.
    a.send_all(vec![
        out::move_pos_rot(A_POS, YAW_POS_X, 0.0, true),
        out::client_tick_end(),
    ]);
    d.send_all(vec![
        out::move_pos_rot(B_POS, yaw, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
    equip(b, &a, "PvpAttacker", a_items).await;
    equip(b, &d, "PvpDefender", d_items).await;
    if let Backend::SmolMc(s) = b {
        s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
        s.fixture_vitals(&d, 20.0, 17, 0.0, 0.0).await;
    }
    b.tick_bulk(CHARGE).await;
    b.until(&a, 10, "PRECONDITION: defender tracked", |st| {
        st.entities.contains_key(&d.entity())
    })
    .await;
    assert_health(&a, 20.0, "PRECONDITION: healthy attacker");
    assert_health(&d, 20.0, "PRECONDITION: healthy defender");
    a.assert_healthy();
    d.assert_healthy();
    (a, d)
}
pub(super) async fn equip_enchantment(b: &Backend, shooter: &Client, name: &str, level: i32) {
    let command = format!("enchant PvpAttacker minecraft:{name} {level}");
    match b {
        Backend::Stock(s) => {
            s.run(&command, "Applied enchantment").await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(shooter).await;
            s.command_feedback(shooter, &command, "commands.enchant.success.single[", 10)
                .await;
        }
    }
    b.refresh_inventory(shooter).await;
    use crate::vanilla_likeness::harness::packets::Component;
    let state = shooter.st();
    let enchantment_id = state
        .registry_index("minecraft:enchantment", &format!("minecraft:{name}"))
        .expect("PRECONDITION enchantment registry entry");
    let weapon = &state.inventory[HOTBAR0];
    assert!(
        weapon.components.contains(&(
            vanilla::component_id("enchantments"),
            Component::Enchantments(vec![(enchantment_id, level)]),
        )),
        "PRECONDITION exact enchantment on held weapon: {}",
        weapon.show()
    );
}

pub(super) async fn hit(b: &Backend, a: &Client, d: &Client) -> (Vec<Event>, Vec<Event>) {
    let am = a.mark();
    let dm = d.mark();
    a.send_all(vec![out::attack(d.entity()), out::client_tick_end()]);
    b.quiet().await;
    b.tick_bulk(2).await;
    a.assert_healthy();
    d.assert_healthy();
    (a.events_since(am), d.events_since(dm))
}

// Armor values are the four humanoid slots in ArmorMaterials.makeDefense.
fn armor_set(name: &str) -> (Vec<(usize, String, i32)>, f32, f32) {
    let (armor, toughness) = match name {
        "none" => (0., 0.),
        "leather" => (7., 0.),
        "iron" => (15., 0.),
        "diamond" => (20., 8.),
        "netherite" => (20., 12.),
        _ => panic!("unknown armor set"),
    };
    let pieces = if name == "none" {
        vec![]
    } else {
        ["helmet", "chestplate", "leggings", "boots"]
            .iter()
            .enumerate()
            .map(|(i, p)| (5 + i, format!("{name}_{p}"), 1))
            .collect()
    };
    (pieces, armor, toughness)
}
/// VANILLA: Player.attack, actuallyHurt, hurtArmor; LivingEntity.getDamageAfterArmorAbsorb,
/// getDamageAfterMagicAbsorb, doHurtEquipment; CombatRules.getDamageAfterAbsorb;
/// MobEffects STRENGTH/WEAKNESS/RESISTANCE/ABSORPTION; AbsorptionMobEffect.onEffectStarted;
/// ArmorMaterials, Items and ToolMaterial weapon attributes; Attributes.ATTACK_DAMAGE.
/// PATH: Attack -> positive raw melee -> armor durability/raw-damage reduction ->
/// resistance -> absorption -> health. EXPECT: exact float health and absorption,
/// each armor piece wears floor(max(1,raw/4)); positive unblocked hit wears sword once.
/// DETECTS: wrong mitigation ordering, reduction before durability, resistance rounding,
/// absorption charged against raw damage, or full absorption suppressing weapon/armor wear.
/// LIMITS: no enchantments, fully charged grounded non-sprinting attack, no natural regen.
/// Each scenario exercises a real packet; effects and equipment are precondition fixtures.
async fn layers(
    b: &Backend,
    armor: &str,
    strength: i32,
    weakness: i32,
    resistance: i32,
    absorb: i32,
) {
    let (owned, points, tough) = armor_set(armor);
    let slots: Vec<_> = owned.iter().map(|(s, n, k)| (*s, n.as_str(), *k)).collect();
    let (a, d) = prepare(b, YAW_NEG_X, &[(36, "diamond_sword", 1)], &slots).await;
    effect(b, &a, "PvpAttacker", "strength", strength).await;
    effect(b, &a, "PvpAttacker", "weakness", weakness).await;
    effect(b, &d, "PvpDefender", "resistance", resistance).await;
    effect(b, &d, "PvpDefender", "absorption", absorb).await;
    let initial_abs = if absorb < 0 {
        0.0
    } else {
        4.0 * (absorb + 1) as f32
    };
    if absorb >= 0 {
        assert_eq!(
            absorption(&d),
            initial_abs,
            "PRECONDITION: granted absorption amount"
        );
    }
    let raw =
        7.0 + if strength < 0 {
            0.0
        } else {
            3.0 * (strength + 1) as f32
        } - if weakness < 0 {
            0.0
        } else {
            4.0 * (weakness + 1) as f32
        };
    assert!(
        raw > 0.0 && raw <= 19.0,
        "matrix only nonlethal positive raw damage"
    );
    let after_armor = super::formulas::after_armor(raw, points, tough);
    let after_res = if resistance < 0 {
        after_armor
    } else {
        (after_armor * (25 - 5 * (resistance + 1)) as f32 / 25.0).max(0.0)
    };
    let hp_damage = (after_res - initial_abs).max(0.0);
    let expected_abs = initial_abs - (after_res - hp_damage);
    let (ae, de) = hit(b, &a, &d).await;
    // Even a completely mitigated positive unblocked hit returns true (no shield).
    let ty = player_attack_type(&d);
    assert!(
        damage_events(&de, d.entity())
            .iter()
            .any(|(t, _, _, _)| *t == ty),
        "positive player_attack event required even if final health loss is zero: {}",
        quiet(&de)
    );
    assert_health(
        &d,
        20.0 - hp_damage,
        &format!("armor {armor}, raw {raw}, resistance {resistance}, absorption {absorb}"),
    );
    if absorb >= 0 {
        assert_eq!(
            absorption(&d),
            expected_abs,
            "absorption after armor and resistance"
        );
    }
    assert!(
        !has_sound(&ae, "entity.player.attack.nodamage"),
        "positive unblocked hit should not be rejected"
    );
    b.refresh_inventory(&a).await;
    b.refresh_inventory(&d).await;
    expect_slot(
        &a,
        36,
        "diamond_sword",
        1,
        "weapon wear after successful attack",
    );
    for &(s, n, _) in &slots {
        expect_slot(
            &d,
            s,
            n,
            (raw / 4.0).max(1.0) as i32,
            "armor wears from pre-mitigation damage",
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
macro_rules! layer_rows {($(($id:ident,$armor:literal,$str:expr,$weak:expr,$res:expr,$abs:expr)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;layers(&b,$armor,$str,$weak,$res,$abs).await;}
)*};}
include!("pvp_layers_rows.rs");
macro_rules! stock_layer {
    ($id:ident,$armor:literal,$str:expr,$weak:expr,$res:expr,$abs:expr) => {
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $id() {
            let b = Backend::stock("smolmc-flat").await;
            layers(&b, $armor, $str, $weak, $res, $abs).await;
        }
    };
}
stock_layer!(stock_armor_resistance, "iron", 1, -1, 1, -1);
stock_layer!(stock_full_resistance, "diamond", 0, -1, 4, -1);
stock_layer!(stock_absorb_partial, "none", -1, -1, -1, 0);
stock_layer!(stock_absorb_full, "diamond", 0, -1, 1, 1);
stock_layer!(stock_strength_weakness, "leather", 1, 0, 0, -1);

/// VANILLA: Items.SHIELD, BlocksAttacks.DamageReduction.resolve and ItemDamageFunction.apply;
/// LivingEntity.applyItemBlocking uses horizontal source vector vs head yaw, angle <=90°;
/// Player.attack only wears weapon when hurtOrSimulate returned true.
/// EXPECT: shield stops damage on the front hemisphere, wears 8 for a 7-point hit,
/// never wears for 1-point fist damage; rear hits leave shield pristine.
/// DETECTS: incorrect half-angle, wrong hand, incorrect durability threshold or weapon wear.
/// LIMITS: offsets avoid ambiguity at the exact 90 degree floating-point boundary except
/// separately named exact cardinal cases; a fresh shield and no armor/effects each run.
async fn shield_angle(b: &Backend, hand: usize, yaw: f32, sword: bool, blocked: bool) {
    let items = if sword {
        vec![(36, "diamond_sword", 1)]
    } else {
        vec![]
    };
    let (a, d) = prepare(b, yaw, &items, &[(hand, "shield", 1)]).await;
    d.send_all(vec![
        out::use_item(if hand == 45 { 1 } else { 0 }, 1, yaw, 0.0),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(8).await;
    let f = if hand == 45 { 3 } else { 1 };
    assert!(
        matches!(a.st().entities.get(&d.entity()).and_then(|e|e.meta.get(&8)),Some(MetaValue::Byte(v)) if v&3==f),
        "PRECONDITION: defender actively using expected shield hand"
    );
    let (ae, de) = hit(b, &a, &d).await;
    let damage = if sword { 7.0 } else { 1.0 };
    assert_health(
        &d,
        if blocked { 20.0 } else { 20.0 - damage },
        &format!("shield hand {hand}, yaw {yaw}, blocked={blocked}"),
    );
    if blocked {
        assert!(
            has_sound(&ae, "item.shield.block"),
            "positive shield-block sound: {}",
            quiet(&ae)
        );
        assert!(
            damage_events(&de, d.entity()).is_empty(),
            "no damage event on full block"
        );
    } else {
        let ty = player_attack_type(&d);
        assert!(
            damage_events(&de, d.entity())
                .iter()
                .any(|(t, _, _, _)| *t == ty),
            "positive melee damage event behind shield"
        );
        assert!(
            !has_sound(&ae, "item.shield.block"),
            "no block sound on rear hit"
        );
    }
    b.refresh_inventory(&d).await;
    expect_slot(
        &d,
        hand,
        "shield",
        if blocked && sword { 8 } else { 0 },
        "shield wear",
    );
    if sword {
        b.refresh_inventory(&a).await;
        expect_slot(
            &a,
            36,
            "diamond_sword",
            if blocked { 0 } else { 1 },
            "weapon wear",
        );
    }
    a.assert_healthy();
    d.assert_healthy();
}
macro_rules! shield_rows {($(($id:ident,$hand:expr,$yaw:expr,$sword:expr,$blocked:expr)),* $(,)?)=>{$(
#[tokio::test(start_paused=true)]async fn $id(){let b=Backend::smolmc(Spec::survival()).await;shield_angle(&b,$hand,$yaw,$sword,$blocked).await;}
)*};}
include!("pvp_shield_rows.rs");
macro_rules! stock_shield {
    ($id:ident,$hand:expr,$yaw:expr,$sword:expr,$blocked:expr) => {
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $id() {
            let b = Backend::stock("smolmc-flat").await;
            shield_angle(&b, $hand, $yaw, $sword, $blocked).await;
        }
    };
}
stock_shield!(stock_shield_main_89, 36, 179.0, true, true);
stock_shield!(stock_shield_off_91, 45, 181.0, true, false);
stock_shield!(stock_shield_fist, 45, 90.0, false, true);
stock_shield!(stock_shield_cardinal_90, 45, 0.0, true, true);
