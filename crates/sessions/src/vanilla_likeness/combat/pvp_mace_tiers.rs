//! Mace fall tiers, Density, Breach against Protection, Wind Burst launch
//! and smash knockback on bystanders. Awaiting independent validation.

use super::formulas::{after_armor, clampf, lp_vec3_roundtrip};
use super::pvp_layers::{equip_enchantment, expect_slot, hit, prepare};
use super::pvp_support::equip;
use super::pvp_teams::{create_teams, join_team};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::read_particle;

const ATTACK_Y: f64 = 66.0;
const BYSTANDER: [f64; 3] = [4.5, 64.0, 0.5];
/// Diamond set: 20 armor points, 8 toughness (ArmorMaterials.DIAMOND).
const DIAMOND: [(usize, &str, i32); 4] = [
    (HEAD, "diamond_helmet", 1),
    (CHEST, "diamond_chestplate", 1),
    (LEGS, "diamond_leggings", 1),
    (FEET, "diamond_boots", 1),
];
const PROTECTED: [(usize, &str, i32); 4] = [
    (
        HEAD,
        "diamond_helmet[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        CHEST,
        "diamond_chestplate[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        LEGS,
        "diamond_leggings[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
    (
        FEET,
        "diamond_boots[enchantments={\"minecraft:protection\":4}]",
        1,
    ),
];
const NETHERITE: [(usize, &str, i32); 4] = [
    (HEAD, "netherite_helmet", 1),
    (CHEST, "netherite_chestplate", 1),
    (LEGS, "netherite_leggings", 1),
    (FEET, "netherite_boots", 1),
];

/// `MaceItem.getAttackDamageBonus` with Density's
/// `smash_damage_per_fallen_block` (0.5 per level), or 0 without a smash.
fn smash_bonus(fall: f64, density: i32) -> f32 {
    if fall <= 1.5 {
        return 0.0;
    }
    let base = if fall <= 3.0 {
        4.0 * fall
    } else if fall <= 8.0 {
        12.0 + 2.0 * (fall - 3.0)
    } else {
        22.0 + fall - 8.0
    };
    let per_block = if density == 0 {
        0.0f32
    } else {
        0.5f32 + 0.5f32 * (density - 1) as f32
    };
    (base + f64::from(per_block) * fall) as f32
}

/// `MaceItem.getKnockbackPower` along +x for a bystander two blocks from
/// the victim, then `push(x, 0.699999988079071, z)` onto the resting motion
/// of a grounded server player.
fn bystander_motion(heavy: bool, resistance: f64) -> [f64; 3] {
    let power =
        (3.5 - 2.0) * 0.699999988079071 * if heavy { 2.0 } else { 1.0 } * (1.0 - resistance);
    lp_vec3_roundtrip([power, -0.08 * f64::from(0.98f32) + 0.699999988079071, 0.0])
}

/// `ServerExplosion.hurtEntities` knockback for a player at `pos`, from an
/// explosion of radius 3.5 at the attacker's feet, with full exposure.
fn burst_knockback(center: [f64; 3], pos: [f64; 3], multiplier: f32) -> [f64; 3] {
    let dx = pos[0] - center[0];
    let dy = pos[1] - center[1];
    let dz = pos[2] - center[2];
    let dist = (dx * dx + dy * dy + dz * dz).sqrt() / f64::from(3.5f32 * 2.0f32);
    let eye = [
        pos[0] - center[0],
        pos[1] + f64::from(1.62f32) - center[1],
        pos[2] - center[2],
    ];
    let len = (eye[0] * eye[0] + eye[1] * eye[1] + eye[2] * eye[2]).sqrt();
    let power = (1.0 - dist) * 1.0 * f64::from(multiplier);
    [
        eye[0] / len * power,
        eye[1] / len * power,
        eye[2] / len * power,
    ]
}

/// ClientboundExplodePacket: (center, radius, player knockback).
fn explosion(event: &Event) -> ([f64; 3], f32, Option<[f64; 3]>) {
    let mut r = Rd::new(&event.raw);
    let center = [r.f64().unwrap(), r.f64().unwrap(), r.f64().unwrap()];
    let radius = r.f32().unwrap();
    let _blocks = r.i32().unwrap();
    let knockback = r.optional(|r| Ok([r.f64()?, r.f64()?, r.f64()?])).unwrap();
    assert_eq!(read_particle(&mut r).unwrap().name(), "gust_emitter_large");
    (center, radius, knockback)
}

/// Rises one or more packets to `ATTACK_Y + fall` (each rise resets the
/// fall distance), falls to `ATTACK_Y` in one packet, then sprints so the
/// hit is not a critical.
async fn fall(b: &Backend, a: &Client, d: &Client, distance: f64) {
    let mut ys = vec![ATTACK_Y];
    let top = ATTACK_Y + distance;
    while *ys.last().unwrap() < top {
        ys.push((ys.last().unwrap() + 4.0).min(top));
    }
    ys.push(ATTACK_Y);
    for y in ys {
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
    let st = d.st();
    let attacker = st
        .entities
        .get(&a.entity())
        .expect("tracked falling attacker");
    assert_eq!(
        attacker.pos,
        [0.5, ATTACK_Y, 0.5],
        "PRECONDITION observed attack pose"
    );
    assert!(
        matches!(attacker.meta.get(&0), Some(MetaValue::Byte(flags)) if flags & 0x08 != 0),
        "PRECONDITION sprint disables the airborne crit multiplier"
    );
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Case {
    /// Fall distance (blocks), Density level, Wind Burst level (0 = none),
    /// and whether the victim wears diamond armor.
    Smash {
        fall: f64,
        density: i32,
        wind: i32,
        armored: bool,
    },
    /// Grounded hit with Breach level against Protection IV diamond armor.
    BreachProtection(i32),
    /// Smash at `fall` with a third player two blocks beyond the victim.
    Bystander {
        fall: f64,
        allied: bool,
        netherite: bool,
    },
}

/// VANILLA: MaceItem.canSmashAttack/getAttackDamageBonus/hurtEnemy/
/// postHurtEnemy/knockback/knockbackPredicate/getKnockbackPower,
/// Player.attack and itemAttackInteraction (hurtEnemy, post-attack effects,
/// then postHurtEnemy), CombatRules.getDamageAfterAbsorb/
/// getDamageAfterMagicAbsorb, LivingEntity.getDamageAfterMagicAbsorb,
/// ExplodeEffect.apply, ServerExplosion.hurtEntities, ServerLevel.explode,
/// ServerGamePacketListenerImpl.handleMovePlayer (rises reset the fall
/// distance), LivingEntity.travelInAir, Entity.isAlliedTo, and
/// data/minecraft/enchantment/{density,breach,wind_burst,protection}.json,
/// ArmorMaterials.NETHERITE (knockback resistance 0.1 per piece).
/// EXPECT: a 1.5-block fall is no smash (6 player_attack damage) but still
/// meets Wind Burst's inclusive `fall_distance >= 1.5`; 1.5 + 1/1024 is a
/// smash. Smash bonus is 4/block to 3, 2/block to 8, then 1/block, plus
/// Density 0.5 per level per block, reduced by diamond armor. Breach
/// subtracts 0.15 per level from the armor fraction, then Protection IV on
/// four pieces removes 16/25 of the rest. Wind Burst I–III sends the
/// attacker knockback (0, 1.2|1.75|2.2, 0) and the victim knockback along
/// its eye direction scaled by (1 - distance/7). A bystander two blocks
/// past the victim receives (1.05, 0.7) pushed onto its resting motion,
/// doubled above five blocks of fall, scaled by 0.6 in netherite, and none
/// when allied to the attacker.
/// WHY: the attacker sprints so the airborne hit is not a critical. The
/// Wind Burst center is the attacker's feet, so its own direction is
/// straight up. All players stand in open air, so explosion exposure is 1.
/// DETECTS: exclusive smash threshold applied to Wind Burst, wrong tier
/// slopes, Density applied as a flat bonus, Protection applied before
/// Breach or ignored, a fixed Wind Burst launch, and mace knockback that
/// ignores teams, armor resistance or the heavy doubling.
/// LIMITS: sprinting full-charge hits, no Elytra, no mobs or tamed animals.
async fn mace(b: &Backend, case: Case) {
    let victim_armor: &[(usize, &str, i32)] = match case {
        Case::Smash { armored: false, .. } => &[],
        Case::BreachProtection(_) => &[],
        _ => &DIAMOND,
    };
    let (a, d) = prepare(b, YAW_NEG_X, &[(HOTBAR0, "mace", 1)], victim_armor).await;
    if let Case::BreachProtection(_) = case {
        equip(b, &d, "PvpDefender", &PROTECTED).await;
    }
    match case {
        Case::Smash { density, wind, .. } => {
            assert!(
                density == 0 || wind == 0,
                "Density and Wind Burst are separate cases"
            );
            if density > 0 {
                equip_enchantment(b, &a, "density", density).await;
            }
            if wind > 0 {
                equip_enchantment(b, &a, "wind_burst", wind).await;
            }
        }
        Case::BreachProtection(level) if level > 0 => {
            equip_enchantment(b, &a, "breach", level).await
        }
        _ => {}
    }
    let bystander = if let Case::Bystander {
        allied, netherite, ..
    } = case
    {
        let c = b.join("PvpBystander").await;
        b.move_player(&c, "PvpBystander", BYSTANDER, Some((YAW_NEG_X, 0.0)))
            .await;
        c.send_all(vec![
            out::move_pos_rot(BYSTANDER, YAW_NEG_X, 0.0, true),
            out::client_tick_end(),
        ]);
        b.quiet().await;
        b.tick_bulk(2).await;
        if netherite {
            equip(b, &c, "PvpBystander", &NETHERITE).await;
        }
        if allied {
            create_teams(b, &a).await;
            join_team(b, &a, "PvpAttacker", "Red").await;
            join_team(b, &a, "PvpBystander", "Red").await;
        }
        b.until(&a, 10, "PRECONDITION bystander tracked", |st| {
            st.entities.contains_key(&c.entity())
        })
        .await;
        assert_eq!(
            a.st().entities.get(&c.entity()).unwrap().pos,
            BYSTANDER,
            "PRECONDITION bystander position"
        );
        Some(c)
    } else {
        None
    };
    let fall_distance = match case {
        Case::Smash { fall, .. } | Case::Bystander { fall, .. } => fall,
        Case::BreachProtection(_) => 0.0,
    };
    if fall_distance > 0.0 {
        fall(b, &a, &d, fall_distance).await;
    }
    let cm = bystander.as_ref().map(|c| c.mark());

    let (ae, de) = hit(b, &a, &d).await;
    let smash = fall_distance > 1.5;
    let raw = 6.0f32
        + smash_bonus(
            fall_distance,
            if let Case::Smash { density, .. } = case {
                density
            } else {
                0
            },
        );
    let damage = match case {
        Case::BreachProtection(level) => {
            let t = 2.0f32 + 8.0f32 / 4.0f32;
            let fraction = clampf(20.0f32 - raw / t, 20.0f32 * 0.2f32, 20.0f32) / 25.0f32;
            let breach = if level == 0 {
                0.0f32
            } else {
                -0.15f32 + (level - 1) as f32 * -0.15f32
            };
            let armored = raw * (1.0f32 - clampf(fraction + breach, 0.0, 1.0));
            armored * (1.0f32 - clampf(16.0f32, 0.0, 20.0) / 25.0f32)
        }
        _ if victim_armor.is_empty() => raw,
        _ => after_armor(raw, 20.0, 8.0),
    };
    assert_health(&d, 20.0 - damage, "mace damage");
    let source = if smash {
        "minecraft:mace_smash"
    } else {
        "minecraft:player_attack"
    };
    let ty = d
        .st()
        .registry_index("minecraft:damage_type", source)
        .expect("damage type");
    let expected = vec![(ty, a.entity(), a.entity(), None)];
    assert_eq!(
        damage_events(&de, d.entity()),
        expected,
        "victim damage source"
    );
    assert_eq!(
        damage_events(&ae, d.entity()),
        expected,
        "attacker sees the damage source"
    );

    let wind = if let Case::Smash { wind, .. } = case {
        wind
    } else {
        0
    };
    let bursts: Vec<_> = ae
        .iter()
        .filter(|e| e.id == vanilla::play_cb::EXPLODE)
        .collect();
    let victim_bursts: Vec<_> = de
        .iter()
        .filter(|e| e.id == vanilla::play_cb::EXPLODE)
        .collect();
    assert_eq!(
        (bursts.len(), victim_bursts.len()),
        if wind > 0 { (1, 1) } else { (0, 0) },
        "Wind Burst explosions:\n{}",
        quiet(&ae)
    );
    if wind > 0 {
        let multiplier = [1.2f32, 1.75, 2.2][wind as usize - 1];
        let center = [0.5, ATTACK_Y, 0.5];
        let (at, radius, own) = explosion(bursts[0]);
        assert_eq!((at, radius), (center, 3.5), "Wind Burst center and radius");
        assert_eq!(
            own,
            Some([0.0, f64::from(multiplier), 0.0]),
            "attacker launch"
        );
        let (_, _, victim) = explosion(victim_bursts[0]);
        assert_eq!(
            victim,
            Some(burst_knockback(center, B_POS, multiplier)),
            "victim Wind Burst knockback"
        );
    }

    if let (
        Some(c),
        Some(cm),
        Case::Bystander {
            fall,
            allied,
            netherite,
        },
    ) = (&bystander, cm, case)
    {
        let own = motions(&c.events_since(cm), c.entity());
        if allied {
            assert_eq!(
                own,
                Vec::<[f64; 3]>::new(),
                "allied bystander is not knocked back"
            );
        } else {
            let resistance = if netherite {
                4.0 * f64::from(0.1f32)
            } else {
                0.0
            };
            assert_eq!(
                own.first().copied(),
                Some(bystander_motion(fall > 5.0, resistance)),
                "bystander smash knockback"
            );
        }
        assert_health(c, 20.0, "bystander takes no damage");
        c.assert_healthy();
    }
    b.refresh_inventory(&a).await;
    expect_slot(&a, HOTBAR0, "mace", 1, "one successful melee strike");
    a.assert_healthy();
    d.assert_healthy();
}

#[test]
fn smash_bonus_tiers() {
    assert_eq!(smash_bonus(1.5, 0), 0.0);
    assert_eq!(smash_bonus(3.0, 0), 12.0);
    assert_eq!(smash_bonus(5.0, 0), 16.0);
    assert_eq!(smash_bonus(8.0, 0), 22.0);
    assert_eq!(smash_bonus(10.0, 0), 24.0);
    assert_eq!(smash_bonus(5.0, 2), 21.0);
    assert_eq!(smash_bonus(3.0, 5), 19.5);
}

macro_rules! cases {
    ($(($test:ident, $stock:ident, $case:expr)),* $(,)?) => {$(
        #[tokio::test(start_paused = true)]
        async fn $test() {
            mace(&Backend::smolmc(Spec::survival()).await, $case).await;
        }
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            mace(&Backend::stock("smolmc-flat").await, $case).await;
        }
    )*};
}

cases! {
    (fall_one_and_a_half_is_no_smash_but_bursts, stock_fall_one_and_a_half_is_no_smash_but_bursts,
        Case::Smash { fall: 1.5, density: 0, wind: 1, armored: false }),
    (fall_just_above_threshold_smashes, stock_fall_just_above_threshold_smashes,
        Case::Smash { fall: 1.5 + 1.0 / 1024.0, density: 0, wind: 0, armored: false }),
    (smash_tier_three_blocks, stock_smash_tier_three_blocks, Case::Smash { fall: 3.0, density: 0, wind: 0, armored: true }),
    (smash_tier_five_blocks, stock_smash_tier_five_blocks, Case::Smash { fall: 5.0, density: 0, wind: 0, armored: true }),
    (smash_tier_eight_blocks, stock_smash_tier_eight_blocks, Case::Smash { fall: 8.0, density: 0, wind: 0, armored: true }),
    (smash_tier_ten_blocks, stock_smash_tier_ten_blocks, Case::Smash { fall: 10.0, density: 0, wind: 0, armored: true }),
    (density_three_at_three_blocks, stock_density_three_at_three_blocks, Case::Smash { fall: 3.0, density: 3, wind: 0, armored: true }),
    (density_two_at_five_blocks, stock_density_two_at_five_blocks, Case::Smash { fall: 5.0, density: 2, wind: 0, armored: true }),
    (wind_burst_one_launch, stock_wind_burst_one_launch, Case::Smash { fall: 2.0, density: 0, wind: 1, armored: false }),
    (wind_burst_two_launch, stock_wind_burst_two_launch, Case::Smash { fall: 2.0, density: 0, wind: 2, armored: false }),
    (wind_burst_three_launch, stock_wind_burst_three_launch, Case::Smash { fall: 2.0, density: 0, wind: 3, armored: false }),
    (protection_four_without_breach, stock_protection_four_without_breach, Case::BreachProtection(0)),
    (breach_two_then_protection_four, stock_breach_two_then_protection_four, Case::BreachProtection(2)),
    (breach_four_then_protection_four, stock_breach_four_then_protection_four, Case::BreachProtection(4)),
    (smash_knocks_back_bystander, stock_smash_knocks_back_bystander, Case::Bystander { fall: 2.0, allied: false, netherite: false }),
    (heavy_smash_doubles_bystander_knockback, stock_heavy_smash_doubles_bystander_knockback, Case::Bystander { fall: 6.0, allied: false, netherite: false }),
    (netherite_bystander_resists_smash_knockback, stock_netherite_bystander_resists_smash_knockback, Case::Bystander { fall: 2.0, allied: false, netherite: true }),
    (allied_bystander_is_not_knocked_back, stock_allied_bystander_is_not_knocked_back, Case::Bystander { fall: 2.0, allied: true, netherite: false }),
}
