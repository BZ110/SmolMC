//! `minecraft:attribute_modifiers` and `minecraft:minimum_attack_charge`
//! on item stacks — the compute half of the item-component pipeline
//! (`ItemAttributeModifiers.STREAM_CODEC`, `world/item/component/
//! ItemAttributeModifiers.java:41,161,177,283`; the command-side encoder
//! lives in `commands/item_arg.rs`).
//!
//! A modifier entry carries an attribute registry id, an amount, an
//! operation and an `EquipmentSlotGroup`; it applies only while the item
//! sits in a slot the group matches (`ItemStack.forEachModifier` /
//! `EquipmentSlotGroup.java`). The component REPLACES the item's default
//! modifiers (`Item.java:650`): an item carrying the component ignores
//! the static registry values SmolMC keeps in `items::ItemInfo`.

use smolmc_protocol_777::{components::ty, items::Item};

/// `minecraft:attribute` registry ids (generated `ids.rs` ATTRIBUTES,
/// mirrored by `commands/item_arg.rs::attribute_id`).
pub const ATTR_ARMOR: i32 = 1;
pub const ATTR_ARMOR_TOUGHNESS: i32 = 2;
pub const ATTR_ATTACK_DAMAGE: i32 = 3;
pub const ATTR_ATTACK_KNOCKBACK: i32 = 4;
pub const ATTR_ATTACK_SPEED: i32 = 5;
pub const ATTR_BLOCK_INTERACTION_RANGE: i32 = 8;
pub const ATTR_ENTITY_INTERACTION_RANGE: i32 = 13;
pub const ATTR_KNOCKBACK_RESISTANCE: i32 = 20;
pub const ATTR_SWEEPING_DAMAGE_RATIO: i32 = 35;

/// One decoded `ItemAttributeModifiers.Entry`.
#[derive(Debug, Clone, Copy)]
pub struct Modifier {
    pub attr: i32,
    pub amount: f64,
    /// `AttributeModifier.Operation`: ADD_VALUE 0, ADD_MULTIPLIED_BASE 1,
    /// ADD_MULTIPLIED_TOTAL 2.
    pub operation: u8,
    /// `EquipmentSlotGroup.BY_ID`: ANY 0 … SADDLE 10.
    pub group: u8,
}

/// The entity equipment slots a modifier group can match
/// (`EquipmentSlotGroup.java` + `EquipmentSlot.Type`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slot {
    MainHand,
    OffHand,
    Head,
    Chest,
    Legs,
    Feet,
}

impl Slot {
    /// The inventory slot index, or `None` for the hands (which depend on
    /// the selected hotbar slot and live elsewhere).
    pub fn index(self) -> Option<usize> {
        match self {
            Self::Head => Some(5),
            Self::Chest => Some(6),
            Self::Legs => Some(7),
            Self::Feet => Some(8),
            Self::MainHand | Self::OffHand => None,
        }
    }
}

/// `EquipmentSlotGroup.matches`: does a modifier of `group` apply while the
/// item sits in `slot`?
pub fn matches(group: u8, slot: Slot) -> bool {
    match group {
        0 => true,                                            // any
        1 => slot == Slot::MainHand,                          // mainhand
        2 => slot == Slot::OffHand,                           // offhand
        3 => matches!(slot, Slot::MainHand | Slot::OffHand),  // hand
        8 => !matches!(slot, Slot::MainHand | Slot::OffHand), // armor
        4 => slot == Slot::Feet,
        5 => slot == Slot::Legs,
        6 => slot == Slot::Chest,
        7 => slot == Slot::Head,
        _ => false,
    }
}

fn varint(r: &mut &[u8]) -> Option<i32> {
    let mut result: u32 = 0;
    let mut shift = 0;
    loop {
        let byte = *r.first()?;
        *r = &r[1..];
        result |= u32::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            break;
        }
        shift += 7;
        if shift > 28 {
            return None;
        }
    }
    Some(result as i32)
}

/// Decode one `attribute_modifiers` component value (the encoder's exact
/// inverse: count, then attribute id, identifier, f64 amount, operation,
/// slot group, display type + optional text).
pub fn decode(value: &[u8]) -> Vec<Modifier> {
    let mut r = value;
    let Some(n) = varint(&mut r) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for _ in 0..n.max(0) {
        let Some(attr) = varint(&mut r) else {
            break;
        };
        let Some(id_len) = varint(&mut r) else {
            break;
        };
        if (id_len as usize) > r.len() {
            break;
        }
        r = &r[id_len as usize..];
        let Some(amount) = r.first_chunk::<8>() else {
            break;
        };
        let amount = f64::from_be_bytes(*amount);
        r = &r[8..];
        let Some(operation) = varint(&mut r) else {
            break;
        };
        let Some(group) = varint(&mut r) else {
            break;
        };
        let Some(display) = varint(&mut r) else {
            break;
        };
        if display == 2 {
            // The display text never affects the compute.
            let Some(text_len) = varint(&mut r) else {
                break;
            };
            if (text_len as usize) > r.len() {
                break;
            }
            r = &r[text_len as usize..];
        }
        out.push(Modifier {
            attr,
            amount,
            operation: operation as u8,
            group: group as u8,
        });
    }
    out
}

/// The item's `attribute_modifiers` entries (empty without the component).
pub fn modifiers(item: Item) -> Vec<Modifier> {
    let Some(patch) = item.patch() else {
        return Vec::new();
    };
    patch
        .added()
        .find(|(t, _)| *t == ty::ATTRIBUTE_MODIFIERS)
        .map(|(_, v)| decode(v))
        .unwrap_or_default()
}

/// Whether the item carries the component at all (replacement semantics:
/// the static registry defaults do not apply to it).
pub fn has_component(item: Item) -> bool {
    item.patch()
        .is_some_and(|p| p.added().any(|(t, _)| t == ty::ATTRIBUTE_MODIFIERS))
}

/// `ItemStack` `minecraft:minimum_attack_charge` (0 without the component).
pub fn minimum_attack_charge(item: Item) -> f32 {
    let Some(patch) = item.patch() else {
        return 0.0;
    };
    let Some((_, v)) = patch.added().find(|(t, _)| *t == ty::MINIMUM_ATTACK_CHARGE) else {
        return 0.0;
    };
    let Some(bytes) = v.first_chunk::<4>() else {
        return 0.0;
    };
    f32::from_be_bytes(*bytes)
}

/// Sum of the ADD_VALUE modifiers for `attr` across `(slot, item)` pairs
/// whose group matches their slot. The ADD_MULTIPLIED_* operations are not
/// asserted by any row (LIMIT: they are ignored here).
pub fn bonus(items: &[(Slot, Item)], attr: i32) -> f64 {
    let mut sum = 0.0;
    for (slot, item) in items {
        for m in modifiers(*item) {
            if m.attr == attr && m.operation == 0 && matches(m.group, *slot) {
                sum += m.amount;
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_without_the_component() {
        assert!(modifiers(Item::Empty).is_empty());
        assert!(!has_component(Item::Empty));
        assert_eq!(minimum_attack_charge(Item::Empty), 0.0);
    }
}
