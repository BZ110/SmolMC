//! Damage enchantments (Sharpness, Smite, Bane of Arthropods, Impaling) at
//! every level against players and every mob SmolMC can spawn, plus the
//! spider for Bane's positive path. Awaiting validation.
//!
//! VANILLA: `data/minecraft/enchantment/{sharpness,smite,bane_of_arthropods,
//!   impaling}.json` (`minecraft:damage` add: sharpness linear(1.0, 0.5);
//!   smite / bane / impaling linear(2.5, 2.5) with an `entity_properties`
//!   requirement on `this` (the victim) matching `#sensitive_to_smite`
//!   (= `#undead`: skeletons, zombies, wither, phantom),
//!   `#sensitive_to_bane_of_arthropods` (= `#arthropod`: bee, endermite,
//!   silverfish, spider, cave_spider) or `#sensitive_to_impaling`
//!   (= `#aquatic`)). Bane also has a `post_attack` effect on the victim:
//!   `apply_mob_effect` slowness, amplifier randomBetween(3, 3) = 3,
//!   duration `round(randomBetween(1.5, linear(1.5, 0.5)) * 20)` ticks,
//!   requiring the arthropod tag and `is_direct`.
//! PATH: `ServerGamePacketListenerImpl.handleAttack` → `Player.attack` →
//!   `ServerPlayer.getEnchantedDamage` → `EnchantmentHelper.modifyDamage` →
//!   `Enchantment.modifyDamageFilteredValue` (`damageContext`: THIS_ENTITY =
//!   victim) → `AddValue.process`; then `hurtOrSimulate` →
//!   `LivingEntity.getDamageAfterArmorAbsorb` (`CombatRules`) on the total;
//!   `attackVisualEffects` → `ServerPlayer.magicCrit` → Animate(target, 2)
//!   iff `magicBoost > 0`; `itemAttackInteraction` →
//!   `EnchantmentHelper.doPostAttackEffectsWithItemSource` (Bane slowness).
//! WHY (values): every bonus is a multiple of 0.5 and every attack is at full
//!   strength (scale 1.0, `CHARGE` = 40 ticks), so the expected totals are
//!   exact in binary32. Mob health is `max - CombatRules.getDamageAfterAbsorb
//!   (total, armor, 0)` (`formulas::after_armor`, bit-faithful).
//! WEAPONS: chosen so no row is lethal unless stated: player / zombie /
//!   skeleton / creeper diamond sword (7), cow / pig iron sword (6, at most
//!   9 with Sharpness V), sheep / spider wooden sword (4).
use super::edge_enchant_support::*;
use super::formulas::*;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// One full-strength hit with `item` carrying `ench` on a fresh target.
/// EXPECT: target health `max - after_armor(attr + bonus)` exactly (or death:
///   EntityEvent 3 and health 0 when the hit is lethal); one `player_attack`
///   DamageEvent; Animate(target, 2) exactly once iff the bonus is positive
///   and never Animate(target, 1) (no crit); a non-matching Bane leaves no
///   slowness on the target.
pub(super) async fn damage_row(
    b: &Backend,
    ar: &Arena,
    item: &'static str,
    ench: &'static [(&'static str, i32)],
    t: Tgt,
    offhand: Option<Kit>,
) {
    let extra: Vec<(usize, Kit)> = offhand.map(|k| vec![(OFFHAND, k)]).unwrap_or_default();
    arm(b, ar, kit(item, ench), &extra).await;
    let id = target_id(b, ar, t).await;
    let attr = attr_of(item);
    let add = damage_bonus(attr, ench, t);
    let total = melee_ench(attr, add, 1.0, false);
    let want = (t.max_health() - after_armor(total, t.armor(), 0.0)).max(0.0);
    let ev = strike(b, &ar.a, id).await;
    let what = format!("{item} {ench:?} vs {t:?}: attr {attr} + bonus {add} = {total}");
    let got = target_health(ar, t, id);
    assert!(
        got == want,
        "{what}: vanilla health {want}, got {got}\n{}",
        quiet(&ev)
    );
    if want == 0.0 {
        assert!(
            entity_events(&ev, id).contains(&3),
            "{what}: lethal hit must broadcast EntityEvent 3\n{}",
            quiet(&ev)
        );
    }
    let attack =
        ar.a.st()
            .registry_index("minecraft:damage_type", "minecraft:player_attack")
            .expect("player_attack");
    let dmg: Vec<i32> = damage_events(&ev, id).iter().map(|e| e.0).collect();
    assert_eq!(
        dmg,
        vec![attack],
        "{what}: exactly one player_attack DamageEvent\n{}",
        quiet(&ev)
    );
    assert_eq!(
        animations(&ev, id, 2),
        usize::from(add > 0.0),
        "{what}: Animate(target, 2) iff magicBoost > 0\n{}",
        quiet(&ev)
    );
    assert_eq!(
        animations(&ev, id, 1),
        0,
        "{what}: no crit animation on a grounded hit"
    );
    if ench.iter().any(|(n, _)| *n == "bane_of_arthropods") && !t.arthropod() {
        match t {
            Tgt::Player => {
                b.tick_bulk(2).await;
                let slow = vanilla::mob_effect("slowness");
                assert!(
                    !ar.d().st().effects.contains_key(&slow),
                    "{what}: Bane must not slow a non-arthropod player"
                );
            }
            Tgt::Mob(_) => {
                assert!(
                    !slowed(&ev, id),
                    "{what}: Bane must not slow a non-arthropod mob\n{}",
                    quiet(&ev)
                );
            }
        }
    }
    ar.a.assert_healthy();
    if let Some(d) = &ar.d {
        d.assert_healthy();
    }
}

/// True if any `UpdateAttributes` for `id` carries the slowness modifier.
fn slowed(ev: &[Event], id: i32) -> bool {
    !slowness_modifiers(ev, id).is_empty()
}

/// (tick, amount, operation) of every `minecraft:effect.slowness` modifier
/// on `movement_speed` in `UpdateAttributes` packets for `id`, plus ticks of
/// snapshots without it (amount NaN).
fn slowness_modifiers(ev: &[Event], id: i32) -> Vec<(u64, f64, i32)> {
    let speed = vanilla::attribute("movement_speed");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id: i, values } if *i == id => {
                values.iter().find(|v| v.attribute == speed).and_then(|v| {
                    v.modifiers
                        .iter()
                        .find(|m| m.0 == "minecraft:effect.slowness")
                        .map(|m| (e.tick, m.1, m.2))
                })
            }
            _ => None,
        })
        .collect()
}
fn speed_snapshots(ev: &[Event], id: i32) -> Vec<(u64, bool)> {
    let speed = vanilla::attribute("movement_speed");
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id: i, values } if *i == id => {
                values.iter().find(|v| v.attribute == speed).map(|v| {
                    (
                        e.tick,
                        v.modifiers
                            .iter()
                            .any(|m| m.0 == "minecraft:effect.slowness"),
                    )
                })
            }
            _ => None,
        })
        .collect()
}

macro_rules! rows {
    ($($name:ident: $tgt:expr, $item:literal, $ench:literal, $lvl:literal;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let ar = arena(&b, matches!($tgt, Tgt::Player), false).await;
            damage_row(&b, &ar, $item, &[($ench, $lvl)], $tgt, None).await;
        }
    )*};
}

// Player victims (not undead, not arthropod). Sharpness V on a diamond
// sword is already asserted by `enchantments_totem::sharpness_v_adds_exact_three_damage`.
rows! {
    player_sharpness_1: Tgt::Player, "diamond_sword", "sharpness", 1;
    player_sharpness_2: Tgt::Player, "diamond_sword", "sharpness", 2;
    player_sharpness_3: Tgt::Player, "diamond_sword", "sharpness", 3;
    player_sharpness_4: Tgt::Player, "diamond_sword", "sharpness", 4;
    player_smite_1: Tgt::Player, "diamond_sword", "smite", 1;
    player_smite_2: Tgt::Player, "diamond_sword", "smite", 2;
    player_smite_3: Tgt::Player, "diamond_sword", "smite", 3;
    player_smite_4: Tgt::Player, "diamond_sword", "smite", 4;
    player_smite_5: Tgt::Player, "diamond_sword", "smite", 5;
    player_bane_1: Tgt::Player, "diamond_sword", "bane_of_arthropods", 1;
    player_bane_2: Tgt::Player, "diamond_sword", "bane_of_arthropods", 2;
    player_bane_3: Tgt::Player, "diamond_sword", "bane_of_arthropods", 3;
    player_bane_4: Tgt::Player, "diamond_sword", "bane_of_arthropods", 4;
    player_bane_5: Tgt::Player, "diamond_sword", "bane_of_arthropods", 5;
}
// Zombie: undead, 2 armor.
rows! {
    zombie_sharpness_1: Tgt::Mob(ZOMBIE), "diamond_sword", "sharpness", 1;
    zombie_sharpness_2: Tgt::Mob(ZOMBIE), "diamond_sword", "sharpness", 2;
    zombie_sharpness_3: Tgt::Mob(ZOMBIE), "diamond_sword", "sharpness", 3;
    zombie_sharpness_4: Tgt::Mob(ZOMBIE), "diamond_sword", "sharpness", 4;
    zombie_sharpness_5: Tgt::Mob(ZOMBIE), "diamond_sword", "sharpness", 5;
    zombie_smite_1: Tgt::Mob(ZOMBIE), "diamond_sword", "smite", 1;
    zombie_smite_2: Tgt::Mob(ZOMBIE), "diamond_sword", "smite", 2;
    zombie_smite_3: Tgt::Mob(ZOMBIE), "diamond_sword", "smite", 3;
    zombie_smite_4: Tgt::Mob(ZOMBIE), "diamond_sword", "smite", 4;
    zombie_smite_5: Tgt::Mob(ZOMBIE), "diamond_sword", "smite", 5;
    zombie_bane_1: Tgt::Mob(ZOMBIE), "diamond_sword", "bane_of_arthropods", 1;
    zombie_bane_2: Tgt::Mob(ZOMBIE), "diamond_sword", "bane_of_arthropods", 2;
    zombie_bane_3: Tgt::Mob(ZOMBIE), "diamond_sword", "bane_of_arthropods", 3;
    zombie_bane_4: Tgt::Mob(ZOMBIE), "diamond_sword", "bane_of_arthropods", 4;
    zombie_bane_5: Tgt::Mob(ZOMBIE), "diamond_sword", "bane_of_arthropods", 5;
}
// Skeleton: undead, no armor.
rows! {
    skeleton_sharpness_1: Tgt::Mob(SKELETON), "diamond_sword", "sharpness", 1;
    skeleton_sharpness_2: Tgt::Mob(SKELETON), "diamond_sword", "sharpness", 2;
    skeleton_sharpness_3: Tgt::Mob(SKELETON), "diamond_sword", "sharpness", 3;
    skeleton_sharpness_4: Tgt::Mob(SKELETON), "diamond_sword", "sharpness", 4;
    skeleton_sharpness_5: Tgt::Mob(SKELETON), "diamond_sword", "sharpness", 5;
    skeleton_smite_1: Tgt::Mob(SKELETON), "diamond_sword", "smite", 1;
    skeleton_smite_2: Tgt::Mob(SKELETON), "diamond_sword", "smite", 2;
    skeleton_smite_3: Tgt::Mob(SKELETON), "diamond_sword", "smite", 3;
    skeleton_smite_4: Tgt::Mob(SKELETON), "diamond_sword", "smite", 4;
    skeleton_smite_5: Tgt::Mob(SKELETON), "diamond_sword", "smite", 5;
    skeleton_bane_1: Tgt::Mob(SKELETON), "diamond_sword", "bane_of_arthropods", 1;
    skeleton_bane_2: Tgt::Mob(SKELETON), "diamond_sword", "bane_of_arthropods", 2;
    skeleton_bane_3: Tgt::Mob(SKELETON), "diamond_sword", "bane_of_arthropods", 3;
    skeleton_bane_4: Tgt::Mob(SKELETON), "diamond_sword", "bane_of_arthropods", 4;
    skeleton_bane_5: Tgt::Mob(SKELETON), "diamond_sword", "bane_of_arthropods", 5;
}
// Creeper: neither undead nor arthropod.
rows! {
    creeper_sharpness_1: Tgt::Mob(CREEPER), "diamond_sword", "sharpness", 1;
    creeper_sharpness_2: Tgt::Mob(CREEPER), "diamond_sword", "sharpness", 2;
    creeper_sharpness_3: Tgt::Mob(CREEPER), "diamond_sword", "sharpness", 3;
    creeper_sharpness_4: Tgt::Mob(CREEPER), "diamond_sword", "sharpness", 4;
    creeper_sharpness_5: Tgt::Mob(CREEPER), "diamond_sword", "sharpness", 5;
    creeper_smite_1: Tgt::Mob(CREEPER), "diamond_sword", "smite", 1;
    creeper_smite_2: Tgt::Mob(CREEPER), "diamond_sword", "smite", 2;
    creeper_smite_3: Tgt::Mob(CREEPER), "diamond_sword", "smite", 3;
    creeper_smite_4: Tgt::Mob(CREEPER), "diamond_sword", "smite", 4;
    creeper_smite_5: Tgt::Mob(CREEPER), "diamond_sword", "smite", 5;
    creeper_bane_1: Tgt::Mob(CREEPER), "diamond_sword", "bane_of_arthropods", 1;
    creeper_bane_2: Tgt::Mob(CREEPER), "diamond_sword", "bane_of_arthropods", 2;
    creeper_bane_3: Tgt::Mob(CREEPER), "diamond_sword", "bane_of_arthropods", 3;
    creeper_bane_4: Tgt::Mob(CREEPER), "diamond_sword", "bane_of_arthropods", 4;
    creeper_bane_5: Tgt::Mob(CREEPER), "diamond_sword", "bane_of_arthropods", 5;
}
// Cow and pig: 10 health; iron sword (6).
rows! {
    cow_sharpness_1: Tgt::Mob(COW), "iron_sword", "sharpness", 1;
    cow_sharpness_2: Tgt::Mob(COW), "iron_sword", "sharpness", 2;
    cow_sharpness_3: Tgt::Mob(COW), "iron_sword", "sharpness", 3;
    cow_sharpness_4: Tgt::Mob(COW), "iron_sword", "sharpness", 4;
    cow_sharpness_5: Tgt::Mob(COW), "iron_sword", "sharpness", 5;
    cow_smite_1: Tgt::Mob(COW), "iron_sword", "smite", 1;
    cow_smite_2: Tgt::Mob(COW), "iron_sword", "smite", 2;
    cow_smite_3: Tgt::Mob(COW), "iron_sword", "smite", 3;
    cow_smite_4: Tgt::Mob(COW), "iron_sword", "smite", 4;
    cow_smite_5: Tgt::Mob(COW), "iron_sword", "smite", 5;
    cow_bane_1: Tgt::Mob(COW), "iron_sword", "bane_of_arthropods", 1;
    cow_bane_2: Tgt::Mob(COW), "iron_sword", "bane_of_arthropods", 2;
    cow_bane_3: Tgt::Mob(COW), "iron_sword", "bane_of_arthropods", 3;
    cow_bane_4: Tgt::Mob(COW), "iron_sword", "bane_of_arthropods", 4;
    cow_bane_5: Tgt::Mob(COW), "iron_sword", "bane_of_arthropods", 5;
    pig_sharpness_1: Tgt::Mob(PIG), "iron_sword", "sharpness", 1;
    pig_sharpness_2: Tgt::Mob(PIG), "iron_sword", "sharpness", 2;
    pig_sharpness_3: Tgt::Mob(PIG), "iron_sword", "sharpness", 3;
    pig_sharpness_4: Tgt::Mob(PIG), "iron_sword", "sharpness", 4;
    pig_sharpness_5: Tgt::Mob(PIG), "iron_sword", "sharpness", 5;
    pig_smite_1: Tgt::Mob(PIG), "iron_sword", "smite", 1;
    pig_smite_2: Tgt::Mob(PIG), "iron_sword", "smite", 2;
    pig_smite_3: Tgt::Mob(PIG), "iron_sword", "smite", 3;
    pig_smite_4: Tgt::Mob(PIG), "iron_sword", "smite", 4;
    pig_smite_5: Tgt::Mob(PIG), "iron_sword", "smite", 5;
    pig_bane_1: Tgt::Mob(PIG), "iron_sword", "bane_of_arthropods", 1;
    pig_bane_2: Tgt::Mob(PIG), "iron_sword", "bane_of_arthropods", 2;
    pig_bane_3: Tgt::Mob(PIG), "iron_sword", "bane_of_arthropods", 3;
    pig_bane_4: Tgt::Mob(PIG), "iron_sword", "bane_of_arthropods", 4;
    pig_bane_5: Tgt::Mob(PIG), "iron_sword", "bane_of_arthropods", 5;
}
// Sheep: 8 health; wooden sword (4).
rows! {
    sheep_sharpness_1: Tgt::Mob(SHEEP), "wooden_sword", "sharpness", 1;
    sheep_sharpness_2: Tgt::Mob(SHEEP), "wooden_sword", "sharpness", 2;
    sheep_sharpness_3: Tgt::Mob(SHEEP), "wooden_sword", "sharpness", 3;
    sheep_sharpness_4: Tgt::Mob(SHEEP), "wooden_sword", "sharpness", 4;
    sheep_sharpness_5: Tgt::Mob(SHEEP), "wooden_sword", "sharpness", 5;
    sheep_smite_1: Tgt::Mob(SHEEP), "wooden_sword", "smite", 1;
    sheep_smite_2: Tgt::Mob(SHEEP), "wooden_sword", "smite", 2;
    sheep_smite_3: Tgt::Mob(SHEEP), "wooden_sword", "smite", 3;
    sheep_smite_4: Tgt::Mob(SHEEP), "wooden_sword", "smite", 4;
    sheep_smite_5: Tgt::Mob(SHEEP), "wooden_sword", "smite", 5;
    sheep_bane_1: Tgt::Mob(SHEEP), "wooden_sword", "bane_of_arthropods", 1;
    sheep_bane_2: Tgt::Mob(SHEEP), "wooden_sword", "bane_of_arthropods", 2;
    sheep_bane_3: Tgt::Mob(SHEEP), "wooden_sword", "bane_of_arthropods", 3;
    sheep_bane_4: Tgt::Mob(SHEEP), "wooden_sword", "bane_of_arthropods", 4;
    sheep_bane_5: Tgt::Mob(SHEEP), "wooden_sword", "bane_of_arthropods", 5;
}
// Spider (arthropod, 16 health), wooden sword: Sharpness and Smite give
// their plain values; Bane V (4 + 12.5 = 16.5) is lethal.
rows! {
    spider_sharpness_5: Tgt::Mob(SPIDER), "wooden_sword", "sharpness", 5;
    spider_smite_5: Tgt::Mob(SPIDER), "wooden_sword", "smite", 5;
    spider_bane_5_is_lethal: Tgt::Mob(SPIDER), "wooden_sword", "bane_of_arthropods", 5;
}
// Other weapon classes and item placements.
rows! {
    // `#enchantable/sharp_weapon` includes axes: diamond axe 9 + 3.
    axe_sharpness_5_vs_player: Tgt::Player, "diamond_axe", "sharpness", 5;
    // 9 + 2.5 = 11.5 against 2 armor.
    axe_smite_1_vs_zombie: Tgt::Mob(ZOMBIE), "diamond_axe", "smite", 1;
    // A stick is not in any `#enchantable` tag, but `modifyDamage` reads the
    // component without a supported-item check: 1 + 3 = 4.
    stick_sharpness_5_still_applies: Tgt::Player, "stick", "sharpness", 5;
    // Trident 9; no SmolMC mob or player is `#aquatic`: Impaling adds 0.
    trident_impaling_5_vs_player: Tgt::Player, "trident", "impaling", 5;
    trident_impaling_5_vs_zombie: Tgt::Mob(ZOMBIE), "trident", "impaling", 5;
    trident_impaling_5_vs_cow: Tgt::Mob(COW), "trident", "impaling", 5;
}

/// VANILLA: `EnchantmentHelper.modifyDamage(level, getWeaponItem(), ...)`
///   (`ServerPlayer.getEnchantedDamage`) reads only the main-hand stack
///   (`LivingEntity.getWeaponItem` = main hand); the sharpness effect's slot
///   group is `mainhand`.
/// EXPECT: plain diamond sword in the main hand, Sharpness V sword in the
///   off hand: exactly 7 damage and no magic-crit animation.
/// DETECTS: off-hand enchantments contributing to melee damage.
#[tokio::test(start_paused = true)]
async fn offhand_sharpness_5_does_not_apply() {
    let b = Backend::smolmc(Spec::survival()).await;
    let ar = arena(&b, true, false).await;
    offhand_case(&b, &ar).await;
}
async fn offhand_case(b: &Backend, ar: &Arena) {
    damage_row(
        b,
        ar,
        "diamond_sword",
        &[],
        Tgt::Player,
        Some(kit("diamond_sword", &[("sharpness", 5)])),
    )
    .await;
}

/// VANILLA: `bane_of_arthropods.json` post_attack: slowness amplifier 3,
///   duration `Math.round(Mth.randomBetween(r, 1.5, linear(1.5, 0.5)) *
///   20)` ticks (`ApplyMobEffect.apply`; `randomBetween = nextFloat() *
///   (max - min) + min`), so level I is exactly 30 ticks and level L lies in
///   [30, 30 + 10 (L - 1)]. The effect adds the `minecraft:effect.slowness`
///   MOVEMENT_SPEED modifier `-0.15000000596046448 * (3 + 1)` with operation
///   ADD_MULTIPLIED_TOTAL (2) (`MobEffects.SLOWNESS`, `MobEffect
///   .AttributeTemplate.create`), synced to trackers by
///   `ServerEntity.sendDirtyEntityData` (movement_speed is syncable).
/// PATH: hit in the packet gap → `addEffect` (attributes dirty) → next
///   `ChunkMap.tick` (runs before entity ticks in `ServerLevel.tick`) sends
///   the modifier; the effect is removed in the mob's tick when the duration
///   reaches 0 and that removal is sent by the following `ChunkMap.tick`.
///   The two packets are therefore exactly `duration` ticks apart.
/// EXPECT: spider health `16 - (4 + bonus)`; one modifier snapshot with
///   amount -0.6000000238418579 and operation 2; the removal snapshot
///   `duration` ticks later with duration in the bound above.
/// DETECTS: Bane without slowness, wrong amplifier, wrong or level-blind
///   duration.
/// LIMITS: needs a spider (`#arthropod`), which SmolMC cannot spawn
///   (fixture panic = MISSING).
async fn bane_spider(b: &Backend, ar: &Arena, level: i32) {
    static LEVELS: [&[(&str, i32)]; 4] = [
        &[("bane_of_arthropods", 1)],
        &[("bane_of_arthropods", 2)],
        &[("bane_of_arthropods", 3)],
        &[("bane_of_arthropods", 4)],
    ];
    arm(b, ar, kit("wooden_sword", LEVELS[level as usize - 1]), &[]).await;
    let id = target_id(b, ar, Tgt::Mob(SPIDER)).await;
    let m = ar.a.mark();
    ar.a.send_all(vec![out::attack(id), out::client_tick_end()]);
    b.quiet().await;
    let max_d = 30 + 10 * (level as u64 - 1);
    for _ in 0..max_d + 4 {
        b.tick(1).await;
    }
    let ev = ar.a.events_since(m);
    let want = 16.0 - (4.0 + linear(2.5, 2.5, level));
    assert_eq!(
        tracked_health(&ar.a, id),
        Some(want),
        "Bane {level} spider health"
    );
    let mods = slowness_modifiers(&ev, id);
    let snaps = speed_snapshots(&ev, id);
    assert!(
        !mods.is_empty(),
        "Bane {level} must slow the spider; snapshots {snaps:?}\n{}",
        quiet(&ev)
    );
    assert!(
        mods.iter()
            .all(|m| m.1 == -0.15000000596046448 * 4.0 && m.2 == 2),
        "slowness amplifier 3 modifier: {mods:?}"
    );
    let added = snaps.iter().find(|s| s.1).map(|s| s.0).unwrap();
    let removed = snaps.iter().find(|s| s.0 > added && !s.1).map(|s| s.0);
    let Some(removed) = removed else {
        panic!(
            "slowness never removed within {} ticks: {snaps:?}",
            max_d + 4
        )
    };
    let duration = removed - added;
    if level == 1 {
        assert_eq!(
            duration, 30,
            "Bane I slowness lasts exactly round(1.5 * 20) ticks: {snaps:?}"
        );
    } else {
        assert!(
            (30..=max_d).contains(&duration),
            "Bane {level} slowness duration {duration} outside [30, {max_d}]: {snaps:?}"
        );
    }
    ar.a.assert_healthy();
}

macro_rules! bane {
    ($($name:ident: $lvl:literal;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            let ar = arena(&b, false, false).await;
            bane_spider(&b, &ar, $lvl).await;
        }
    )*};
}
bane! {
    spider_bane_1_slowness_exactly_30_ticks: 1;
    spider_bane_2_slowness_bounded: 2;
    spider_bane_3_slowness_bounded: 3;
    spider_bane_4_slowness_bounded: 4;
}

// ---- stock witnesses: every row above on unmodified vanilla 26.3 ----------

static MATRIX: [&[(&str, i32)]; 15] = [
    &[("sharpness", 1)],
    &[("sharpness", 2)],
    &[("sharpness", 3)],
    &[("sharpness", 4)],
    &[("sharpness", 5)],
    &[("smite", 1)],
    &[("smite", 2)],
    &[("smite", 3)],
    &[("smite", 4)],
    &[("smite", 5)],
    &[("bane_of_arthropods", 1)],
    &[("bane_of_arthropods", 2)],
    &[("bane_of_arthropods", 3)],
    &[("bane_of_arthropods", 4)],
    &[("bane_of_arthropods", 5)],
];

async fn stock_matrix(t: Tgt, item: &'static str) {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, matches!(t, Tgt::Player), false).await;
    for ench in MATRIX {
        damage_row(&b, &ar, item, ench, t, None).await;
        match t {
            Tgt::Player => heal(&b, ar.d(), DEF).await,
            Tgt::Mob(_) => clear_mobs(&b).await,
        }
    }
}

macro_rules! stock {
    ($($name:ident: $body:expr;)*) => {$(
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $name() {
            $body.await;
        }
    )*};
}
stock! {
    stock_player_matrix: stock_matrix(Tgt::Player, "diamond_sword");
    stock_zombie_matrix: stock_matrix(Tgt::Mob(ZOMBIE), "diamond_sword");
    stock_skeleton_matrix: stock_matrix(Tgt::Mob(SKELETON), "diamond_sword");
    stock_creeper_matrix: stock_matrix(Tgt::Mob(CREEPER), "diamond_sword");
    stock_cow_matrix: stock_matrix(Tgt::Mob(COW), "iron_sword");
    stock_pig_matrix: stock_matrix(Tgt::Mob(PIG), "iron_sword");
    stock_sheep_matrix: stock_matrix(Tgt::Mob(SHEEP), "wooden_sword");
    stock_weapon_classes: run_stock_weapon_classes();
    stock_weapon_classes_mobs: run_stock_weapon_classes_mobs();
    stock_spider_bane: run_stock_spider_bane();
}

async fn run_stock_weapon_classes() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, true, false).await;
    let rows: [(&'static str, &'static [(&'static str, i32)]); 3] = [
        ("diamond_axe", &[("sharpness", 5)]),
        ("stick", &[("sharpness", 5)]),
        ("trident", &[("impaling", 5)]),
    ];
    for (item, ench) in rows {
        damage_row(&b, &ar, item, ench, Tgt::Player, None).await;
        heal(&b, ar.d(), DEF).await;
    }
    offhand_case(&b, &ar).await;
}

async fn run_stock_weapon_classes_mobs() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, false, false).await;
    let rows: [(&'static str, &'static [(&'static str, i32)], Mob); 6] = [
        ("diamond_axe", &[("smite", 1)], ZOMBIE),
        ("trident", &[("impaling", 5)], ZOMBIE),
        ("trident", &[("impaling", 5)], COW),
        ("wooden_sword", &[("sharpness", 5)], SPIDER),
        ("wooden_sword", &[("smite", 5)], SPIDER),
        ("wooden_sword", &[("bane_of_arthropods", 5)], SPIDER),
    ];
    for (item, ench, m) in rows {
        damage_row(&b, &ar, item, ench, Tgt::Mob(m), None).await;
        clear_mobs(&b).await;
    }
}

async fn run_stock_spider_bane() {
    let b = Backend::stock("smolmc-flat").await;
    let ar = arena(&b, false, false).await;
    for level in 1..=4 {
        bane_spider(&b, &ar, level).await;
        clear_mobs(&b).await;
    }
}
