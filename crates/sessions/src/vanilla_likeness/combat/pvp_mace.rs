//! Mace enchantments in real two-player combat.

use super::pvp_layers::{equip_enchantment, expect_slot, hit, prepare};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::read_particle;

#[derive(Clone, Copy)]
enum Mode {
    Breach(i32),
    Density(i32),
    WindBurst { falling: bool },
}

async fn fall_for_smash(b: &Backend, a: &Client, d: &Client) {
    // Ascend to 68, then fall to 66. Neither the ascent nor a final
    // landing packet contributes to the distance at the attack.
    for y in [66.0, 68.0, 67.0, 66.0] {
        a.send_all(vec![
            out::move_pos_rot([0.5, y, 0.5], YAW_POS_X, 0.0, false),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick(1).await;
    }
    a.send(out::player_command(a.entity(), out::START_SPRINTING, 0));
    b.quiet().await;
    b.tick(1).await;
    let id = a.entity();
    let state = d.st();
    let attacker = state.entities.get(&id).expect("tracked falling attacker");
    assert_eq!(
        attacker.pos,
        [0.5, 66.0, 0.5],
        "PRECONDITION observed attack pose"
    );
    assert!(
        matches!(attacker.meta.get(&0), Some(MetaValue::Byte(flags)) if flags & 0x08 != 0),
        "PRECONDITION sprint disables the airborne crit multiplier"
    );
}

fn wind_packet(event: &Event) {
    // ClientboundExplodePacket.STREAM_CODEC. Wind Burst specifies an empty
    // WeightedList of ExplosionParticleInfo and a gust emitter.
    let mut reader = Rd::new(&event.raw);
    assert_eq!(
        [
            reader.f64().unwrap(),
            reader.f64().unwrap(),
            reader.f64().unwrap()
        ],
        [0.5, 66.0, 0.5]
    );
    assert_eq!(reader.f32().unwrap(), 3.5, "Wind Burst radius");
    let _block_count = reader.i32().unwrap();
    let _motion = reader
        .optional(|r| Ok([r.f64()?, r.f64()?, r.f64()?]))
        .unwrap();
    assert_eq!(
        read_particle(&mut reader).unwrap().name(),
        "gust_emitter_large"
    );
    let sound = reader.varint().unwrap();
    if sound == 0 {
        assert_eq!(
            reader.identifier().unwrap(),
            "minecraft:entity.wind_charge.wind_burst"
        );
        reader.optional(|r| r.f32()).unwrap();
    } else {
        assert_eq!(sound - 1, vanilla::sound("entity.wind_charge.wind_burst"));
    }
    assert_eq!(reader.varint().unwrap(), 0, "empty block-particle list");
    assert!(reader.bool().unwrap(), "Wind Burst is audible");
    reader.finish().unwrap();
}

/// VANILLA: MaceItem.getAttackDamageBonus/canSmashAttack/postHurtEnemy,
/// CombatRules.getDamageAfterAbsorb, ItemStack.hurtEnemy, Player.attack,
/// and data/minecraft/enchantment/{breach,density,wind_burst}.json.
/// EXPECT: Breach subtracts 0.15 per level from the existing armor
/// fraction. At two fallen blocks, Density adds one point per level to
/// a 14-point smash. Wind Burst at the same fall distance emits one
/// non-damaging explosion of radius 3.5, with no burst on a grounded hit.
/// DETECTS: applying Breach to armor points instead of the fraction,
/// treating Density as a fixed attack bonus, and triggering Wind Burst
/// without a qualifying fall.
/// LIMITS: no combination of mutually exclusive enchantments or Elytra,
/// always full attack charge, and sprint disables the smash crit.
async fn enchanted_mace(b: &Backend, mode: Mode) {
    let armor = [
        (HEAD, "diamond_helmet", 1),
        (CHEST, "diamond_chestplate", 1),
        (LEGS, "diamond_leggings", 1),
        (FEET, "diamond_boots", 1),
    ];
    let (name, level, smash) = match mode {
        Mode::Breach(level) => ("breach", level, false),
        Mode::Density(level) => ("density", level, true),
        Mode::WindBurst { falling } => ("wind_burst", 1, falling),
    };
    let (a, d) = prepare(
        b,
        YAW_NEG_X,
        &[(HOTBAR0, "mace", 1)],
        if matches!(mode, Mode::Breach(_)) {
            &armor
        } else {
            &[]
        },
    )
    .await;
    equip_enchantment(b, &a, name, level).await;
    if smash {
        fall_for_smash(b, &a, &d).await;
    }
    let (source, expected_damage) = match mode {
        Mode::Breach(level) => {
            let physical = (20.0_f32 - 6.0 / (2.0 + 8.0 / 4.0)) / 25.0;
            let enchantment = -0.15_f32 + (level - 1) as f32 * -0.15_f32;
            (
                "minecraft:player_attack",
                6.0 * (1.0 - (physical + enchantment).clamp(0.0, 1.0)),
            )
        }
        Mode::Density(level) => ("minecraft:mace_smash", 14.0 + level as f32),
        Mode::WindBurst { falling: true } => ("minecraft:mace_smash", 14.0),
        Mode::WindBurst { falling: false } => ("minecraft:player_attack", 6.0),
    };
    let (ae, de) = hit(b, &a, &d).await;
    assert_health(&d, 20.0 - expected_damage, "enchanted mace damage");
    let source_id = d
        .st()
        .registry_index("minecraft:damage_type", source)
        .expect("damage registry entry");
    let expected = [(source_id, a.entity(), a.entity(), None)];
    assert_eq!(damage_events(&de, d.entity()), expected);
    assert_eq!(damage_events(&ae, d.entity()), expected);
    let bursts: Vec<_> = ae
        .iter()
        .filter(|e| e.id == vanilla::play_cb::EXPLODE)
        .collect();
    let wind = matches!(mode, Mode::WindBurst { falling: true });
    assert_eq!(
        bursts.len(),
        usize::from(wind),
        "Wind Burst explosion packet count:\n{}",
        quiet(&ae)
    );
    if let Some(packet) = bursts.first() {
        wind_packet(packet);
    }

    if matches!(mode, Mode::Density(_)) {
        // Total descent is four blocks. Without the smash's distance reset,
        // landing immediately would cause one point of fall damage.
        a.send_all(vec![
            out::move_pos_rot(A_POS, YAW_POS_X, 0.0, true),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(2).await;
        assert_health(&a, 20.0, "successful smash prevents the landing damage");
    }
    b.refresh_inventory(&a).await;
    expect_slot(&a, HOTBAR0, "mace", 1, "one successful melee strike");
    a.assert_healthy();
    d.assert_healthy();
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $mode:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            enchanted_mace(&Backend::smolmc(Spec::survival()).await, $mode).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            enchanted_mace(&Backend::stock("smolmc-flat").await, $mode).await;
        }
    )*};
}

cases! {
    (breach_one, stock_breach_one, Mode::Breach(1)),
    (breach_two, stock_breach_two, Mode::Breach(2)),
    (breach_three, stock_breach_three, Mode::Breach(3)),
    (breach_four, stock_breach_four, Mode::Breach(4)),
    (density_one, stock_density_one, Mode::Density(1)),
    (density_five, stock_density_five, Mode::Density(5)),
    (wind_burst_grounded, stock_wind_burst_grounded, Mode::WindBurst { falling: false }),
    (wind_burst_smash, stock_wind_burst_smash, Mode::WindBurst { falling: true }),
}
