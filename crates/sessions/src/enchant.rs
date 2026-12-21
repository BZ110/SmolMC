//! Enchantment definitions SmolMC's commands read
//! (`world/item/enchantment/Enchantment.java`, `data/minecraft/enchantment/`,
//! `data/minecraft/tags/{item/enchantable,enchantment}/`). The table is
//! generated into `enchant_catalog.rs` by `scripts/generate_enchant_catalog.py`;
//! the index is the synced registry id
//! (`smolmc_protocol_777::components::ENCHANTMENTS`).
//!
//! What enchantments do in combat is not here; this module answers
//! `getMaxLevel`, `canEnchant`, `areCompatible`, `#minecraft:curse` and
//! `getFullname`.
use smolmc_protocol_777::pvp::Item;
use smolmc_protocol_777::text::{Color, Component};

#[derive(Debug)]
pub struct EnchantmentInfo {
    pub name: &'static str,
    pub max_level: u8,
    /// `supported_items`, sorted item names.
    pub supported: &'static [&'static str],
    /// `exclusive_set` membership bits (by registry id).
    pub exclusive: u64,
    /// `#minecraft:curse`.
    pub curse: bool,
}

include!("enchant_catalog.rs");

pub fn info(id: u8) -> Option<&'static EnchantmentInfo> {
    ENCHANTMENTS.get(usize::from(id))
}

/// `Enchantment.canEnchant`: `supported_items` contains the item.
pub fn can_enchant(id: u8, item: Item) -> bool {
    let (Some(e), Some(i)) = (info(id), item.info()) else {
        return false;
    };
    e.supported.binary_search(&i.name).is_ok()
}

/// `Enchantment.areCompatible`.
pub fn compatible(a: u8, b: u8) -> bool {
    let (Some(ea), Some(eb)) = (info(a), info(b)) else {
        return false;
    };
    a != b && ea.exclusive & (1 << b) == 0 && eb.exclusive & (1 << a) == 0
}

/// `Enchantment.getFullname`: the description, red for curses and gray
/// otherwise, then " " and `enchantment.level.<n>` unless both the level
/// and the maximum are 1.
pub fn full_name(id: u8, level: i32) -> Component {
    let Some(e) = info(id) else {
        return Component::empty();
    };
    let mut name = Component::translatable(format!("enchantment.minecraft.{}", e.name), Vec::new())
        .color(if e.curse { Color::Red } else { Color::Gray });
    if level != 1 || e.max_level != 1 {
        name = name
            .append(Component::literal(" "))
            .append(Component::translatable(
                format!("enchantment.level.{level}"),
                Vec::new(),
            ));
    }
    name
}

// Combat effects (`data/minecraft/enchantment/*.json` `effects`), read
// from the stacks' `minecraft:enchantments` per hit; nothing is cached.
pub const BANE_OF_ARTHROPODS: u8 = 1;
pub const BLAST_PROTECTION: u8 = 3;
pub const FEATHER_FALLING: u8 = 9;
pub const FIRE_ASPECT: u8 = 10;
pub const FIRE_PROTECTION: u8 = 11;
pub const KNOCKBACK: u8 = 17;
/// `enchantment/efficiency.json` — registry index 8 (alphabetical order).
pub const EFFICIENCY: u8 = 8;
/// `enchantment/respiration.json` — registry index 31 (alphabetical order).
pub const RESPIRATION: u8 = 31;
/// `enchantment/unbreaking.json` — registry index 40 (alphabetical order).
pub const UNBREAKING: u8 = 40;
/// `enchantment/riptide.json` — registry index 32 (alphabetical order).
pub const RIPTIDE: u8 = 32;
/// `enchantment/channeling.json` — registry index 5 (alphabetical order).
pub const CHANNELING: u8 = 5;
/// `enchantment/loyalty.json` — registry index 19 (alphabetical order).
/// `ThrownTrident.ID_LOYALTY` (entity data index 11) carries the level;
/// `ThrownTrident.tick` returns the trident to its owner once dealt.
pub const LOYALTY: u8 = 19;
/// `enchantment/vanishing_curse.json` — registry index 41 (alphabetical
/// order). `Player.destroyVanishingCursedItems` removes PREVENT_EQUIPMENT_DROP
/// stacks on death (unless KEEP_INVENTORY).
pub const VANISHING_CURSE: u8 = 41;
pub const PROJECTILE_PROTECTION: u8 = 27;
pub const PROTECTION: u8 = 28;
pub const SHARPNESS: u8 = 33;
pub const SMITE: u8 = 35;
pub const SWEEPING_EDGE: u8 = 37;
pub const DENSITY: u8 = 6;
pub const WIND_BURST: u8 = 42;
/// `enchantment/breach.json` — registry index 4 (alphabetical order).
pub const BREACH: u8 = 4;
/// `enchantment/mending.json` — registry index 23 (alphabetical order).
/// `slots: any`, `repair_with_xp` `multiply` factor 2.0.
pub const MENDING: u8 = 23;

/// `minecraft:mace_smash_extra_damage` (Density): +0.5 per level per block
/// of fall, added to the smash bonus.
pub fn density_per_block(item: Item) -> f32 {
    0.5 * f32::from(item.enchantment_level(DENSITY))
}

/// Wind Burst launch multiplier for levels I-III (`wind_burst.json`);
/// 0 when absent. f32 like the JSON values — the burst packets must carry
/// the f32-rounded numbers exactly.
pub fn wind_burst_multiplier(item: Item) -> f32 {
    match item.enchantment_level(WIND_BURST) {
        1 => 1.2,
        2 => 1.75,
        3 => 2.2,
        _ => 0.0,
    }
}

/// `EnchantmentEffectComponents.ARMOR_EFFECTIVENESS` for Breach
/// (`Enchantments.java:186` + `data/minecraft/enchantment/breach.json`:
/// add linear base −0.15, per_level_above_first −0.15 → −0.15 per level).
/// The delta joins the armor fraction in `CombatRules.getDamageAfterAbsorb`
/// (CombatRules.java:29-36) when the hit has a weapon item.
pub fn armor_effectiveness(item: Item) -> f32 {
    -0.15 * f32::from(item.enchantment_level(BREACH))
}

/// `LevelBasedValue.Linear`: `base + per_level_above_first * (level - 1)`.
fn linear(base: f32, per: f32, level: u8) -> f32 {
    base + per * f32::from(level.saturating_sub(1))
}

/// What a victim is for `entity_properties` requirements.
#[derive(Clone, Copy, Debug, Default)]
pub struct Victim {
    /// `#minecraft:sensitive_to_smite` (`#undead`).
    pub undead: bool,
    /// `#minecraft:sensitive_to_bane_of_arthropods` (`#arthropod`).
    pub arthropod: bool,
}

/// `EnchantmentHelper.modifyDamage` (`minecraft:damage`, `add`) on `damage`
/// in the stack's enchantment order.
pub fn modify_damage(item: Item, victim: Victim, damage: f32) -> f32 {
    let mut value = damage;
    for &(id, level) in item.enchantments() {
        value += match id {
            SHARPNESS => linear(1.0, 0.5, level),
            SMITE if victim.undead => linear(2.5, 2.5, level),
            BANE_OF_ARTHROPODS if victim.arthropod => linear(2.5, 2.5, level),
            _ => continue,
        };
    }
    value
}

/// `LivingEntity.getKnockback`: `(attack_knockback + modifyKnockback) / 2`
/// with a player's `attack_knockback` of 0.
pub fn knockback(item: Item) -> f32 {
    let level = item.enchantment_level(KNOCKBACK);
    if level == 0 {
        return 0.;
    }
    linear(1.0, 1.0, level) / 2.
}

/// Fire Aspect `post_attack` `ignite`: `linear(4, 4)` seconds, in ticks.
pub fn fire_aspect_ticks(item: Item) -> i32 {
    match item.enchantment_level(FIRE_ASPECT) {
        0 => 0,
        level => (linear(4.0, 4.0, level) * 20.) as i32,
    }
}

/// `minecraft:sweeping_damage_ratio` from Sweeping Edge
/// (`fraction(linear(1, 1), linear(2, 1))`, `add_value` on base 0).
pub fn sweeping_ratio(item: Item) -> f32 {
    match item.enchantment_level(SWEEPING_EDGE) {
        0 => 0.,
        level => linear(1.0, 1.0, level) / linear(2.0, 1.0, level),
    }
}

/// `EnchantmentHelper.getDamageProtection` over the armor slots for a hit of
/// damage type `type_id` (`damage_protection`, `add`).
pub fn damage_protection(armor: &[Item], type_id: i32) -> f32 {
    use crate::damage as dmg;
    let Some(t) = dmg::info(type_id) else {
        return 0.;
    };
    if t.is(dmg::TAG_BYPASSES_INVULNERABILITY) {
        return 0.;
    }
    let mut value = 0.;
    for item in armor {
        for &(id, level) in item.enchantments() {
            value += match id {
                PROTECTION => linear(1.0, 1.0, level),
                FIRE_PROTECTION if t.is(dmg::TAG_IS_FIRE) => linear(2.0, 2.0, level),
                BLAST_PROTECTION if t.is(dmg::TAG_IS_EXPLOSION) => linear(2.0, 2.0, level),
                PROJECTILE_PROTECTION if t.is(dmg::TAG_IS_PROJECTILE) => linear(2.0, 2.0, level),
                FEATHER_FALLING if t.is(dmg::TAG_IS_FALL) => linear(3.0, 3.0, level),
                _ => continue,
            };
        }
    }
    value
}

/// `Attributes.MINING_EFFICIENCY` from Efficiency
/// (`efficiency.json` `add_value` `levels_squared(added: 1.0)`,
/// `LevelBasedValue.LevelsSquared.calculate` = `level² + added`,
/// `LevelBasedValue.java:113`): V = `25 + 1` = `26`. 0 without it.
/// `Player.getDestroySpeed` (`Player.java:591-596`) adds it only when the
/// held stack's item speed is above `1.0F`.
pub fn mining_efficiency(item: Item) -> f32 {
    match item.enchantment_level(EFFICIENCY) {
        0 => 0.,
        level => (level * level) as f32 + 1.0,
    }
}

/// `Attributes.BURNING_TIME` value of the worn armor: Fire Protection's
/// `add_multiplied_base` `linear(-0.15, -0.15)` per piece
/// (`fire_protection.json`), over the base `1.0`
/// (`Attributes.java:21`); `AttributeInstance` folds `ADD_MULTIPLIED_BASE`
/// as `base * (1 + Σ amounts)` (`AttributeInstance.java:179`). IV alone →
/// `1.0 * (1 - 0.60)` = `0.4`, so `LivingEntity.igniteForTicks`
/// (`LivingEntity.java:4342-4344`, `ceil(ticks * value)`) shortens a 160t
/// Fire Aspect burn to 64t. Clamped at 0 (the exclusive armor set makes a
/// negative sum unreachable in practice).
pub fn burning_time_multiplier(armor: &[Item]) -> f32 {
    let mut amount = 0.;
    for item in armor {
        for &(id, level) in item.enchantments() {
            if id == FIRE_PROTECTION {
                amount += linear(-0.15, -0.15, level);
            }
        }
    }
    (1. + amount).max(0.)
}

/// `Attributes.OXYGEN_BONUS` from Respiration on the head slot
/// (`respiration.json` `add_value` `linear(1.0, 1.0)`; base `0.0`,
/// `Attributes.java:39`): III = `+3.0`.
pub fn oxygen_bonus(head: &Item) -> f32 {
    match head.enchantment_level(RESPIRATION) {
        0 => 0.,
        level => linear(1.0, 1.0, level),
    }
}

/// One uniform `[0, 1)` draw like `RandomSource.nextDouble` (the port's
/// `openssl::rand` pattern, `combat.rs::sound_with`); `1.0` — never below
/// any probability — when the OS entropy is unavailable, degrading to the
/// un-enchanted outcome.
pub(crate) fn rand_unit() -> f32 {
    let mut bytes = [0u8; 4];
    if openssl::rand::rand_bytes(&mut bytes).is_ok() {
        (u32::from_be_bytes(bytes) >> 8) as f32 / (1u32 << 24) as f32
    } else {
        1.0
    }
}

/// `EnchantmentHelper.modifyDurabilityToRepairFromXp` for a Mending stack:
/// the only `REPAIR_WITH_XP` effect in 26.3 is `mending.json`'s `multiply`
/// factor 2.0 (`MutableFloat(amount) * 2.0f`, `Math.max(0, intValue())` —
/// exact for int amounts), so the capacity is `amount * 2`; 0 without the
/// enchantment (`runIterationOnItem` finds nothing).
pub fn mending_repair_capacity(item: Item, amount: i32) -> i32 {
    if item.enchantment_level(MENDING) == 0 {
        return 0;
    }
    amount.saturating_mul(2)
}

/// `EnchantmentHelper.processDurabilityChange` (`EnchantmentHelper.java:98-105`)
/// → `RemoveBinomial.process` (`effects/RemoveBinomial.java:15-34`), the
/// Unbreaking `item_damage` effect (`unbreaking.json`): each unit of wear
/// is skipped with probability `p` — the armor branch
/// `fraction(linear(2,2), linear(10,5))` when the item matches
/// `#minecraft:enchantable/armor` (the port's armor-slot items), else the
/// tool branch `fraction(linear(1,1), linear(2,1))` — so III tools skip
/// `3/4`. LIMITS: only the `n <= 128` per-unit binomial branch is modelled
/// (the port's wear amounts are ≤ 5); `stored_enchantments` (books only)
/// are not iterated.
pub fn process_durability(item: Item, amount: u16) -> u16 {
    let level = item.enchantment_level(UNBREAKING);
    if level == 0 || amount == 0 {
        return amount;
    }
    let armor = item.info().is_some_and(|i| i.armor_slot != 0);
    let p = if armor {
        linear(2.0, 2.0, level) / linear(10.0, 5.0, level)
    } else {
        linear(1.0, 1.0, level) / linear(2.0, 1.0, level)
    };
    let mut drop = 0u16;
    for _ in 0..amount {
        if rand_unit() < p {
            drop += 1;
        }
    }
    amount - drop
}

#[cfg(test)]
mod tests {
    use super::*;
    use smolmc_protocol_777::components::{ENCHANTMENTS as NAMES, enchantment_id};

    #[test]
    fn combat_effect_ids() {
        for (id, name) in [
            (BANE_OF_ARTHROPODS, "bane_of_arthropods"),
            (BLAST_PROTECTION, "blast_protection"),
            (FEATHER_FALLING, "feather_falling"),
            (FIRE_ASPECT, "fire_aspect"),
            (FIRE_PROTECTION, "fire_protection"),
            (KNOCKBACK, "knockback"),
            (PROJECTILE_PROTECTION, "projectile_protection"),
            (PROTECTION, "protection"),
            (SHARPNESS, "sharpness"),
            (SMITE, "smite"),
            (SWEEPING_EDGE, "sweeping_edge"),
        ] {
            assert_eq!(enchantment_id(name), Some(id), "{name}");
        }
        assert_eq!(linear(1.0, 0.5, 5), 3.0);
        assert_eq!(linear(2.5, 2.5, 3), 7.5);
        assert_eq!(linear(1.0, 1.0, 3) / linear(2.0, 1.0, 3), 0.75);
    }

    #[test]
    fn mending_id_and_repair_capacity() {
        assert_eq!(enchantment_id("mending"), Some(MENDING));
        let sword = Item::DiamondSword;
        // A plain stack has no capacity.
        assert_eq!(mending_repair_capacity(sword, 10), 0);
        // `mending.json` multiply 2.0: capacity = 2 * amount.
        let mut patch = smolmc_protocol_777::components::Builder::from_patch(sword.patch());
        let mut value = Vec::new();
        smolmc_protocol_777::encode_varint(1, &mut value);
        smolmc_protocol_777::encode_varint(i32::from(MENDING), &mut value);
        smolmc_protocol_777::encode_varint(1, &mut value);
        patch
            .set(smolmc_protocol_777::components::ty::ENCHANTMENTS, value)
            .unwrap();
        let handle = smolmc_protocol_777::components::intern(patch.build()).unwrap();
        let mending = Item::with_components(sword.id(), 1, 0, handle).unwrap();
        assert_eq!(mending.enchantment_level(MENDING), 1);
        assert_eq!(mending_repair_capacity(mending, 10), 20);
        assert_eq!(mending_repair_capacity(mending, 0), 0);
    }

    #[test]
    fn table_matches_registry_and_tags() {
        assert_eq!(ENCHANTMENTS.len(), NAMES.len());
        for (e, n) in ENCHANTMENTS.iter().zip(NAMES) {
            assert_eq!(e.name, n);
            assert!(e.supported.windows(2).all(|w| w[0] < w[1]));
        }
        let id = |n| enchantment_id(n).unwrap();
        let sword = Item::DiamondSword;
        let axe = Item::DiamondAxe;
        assert!(can_enchant(id("sharpness"), sword) && can_enchant(id("sharpness"), axe));
        assert!(!can_enchant(id("knockback"), axe));
        assert!(!can_enchant(id("sweeping_edge"), axe));
        assert!(!compatible(id("sharpness"), id("smite")));
        assert!(!compatible(id("sharpness"), id("sharpness")));
        assert!(compatible(id("sharpness"), id("knockback")));
        assert!(info(id("vanishing_curse")).unwrap().curse);
        assert_eq!(info(id("protection")).unwrap().max_level, 4);
    }
}
