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

#[cfg(test)]
mod tests {
    use super::*;
    use smolmc_protocol_777::components::{ENCHANTMENTS as NAMES, enchantment_id};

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
