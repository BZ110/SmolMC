//! Item data component patches (`core/component/DataComponentPatch.java`)
//! beyond `damage`, which [`crate::items::Item`] keeps inline.
//!
//! An item stack stays an 8-byte `Copy` value: its patch is a `u16`
//! handle into a process-wide, append-only interner. Equal patches share
//! one handle, so stacking compares handles. Patches are created only by
//! commands and creative-mode slot packets, never per tick; reading one is
//! two atomic loads (`OnceLock::get`) and takes no lock. The interner is a
//! fixed-size open-addressing table allocated on first use; its capacity is
//! set once at startup ([`set_capacity`], `smolmc-item-patch-capacity`).
//! When it is full, a new distinct patch is refused (the command fails or
//! the creative slot is rejected), so memory stays bounded.
//!
//! Wire values follow each type's `STREAM_CODEC`; component type ids are the
//! `DataComponents` registration order.
use crate::{ProtocolError as E, Reader};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// `DataComponents` registry ids SmolMC reads or validates.
pub mod ty {
    pub const CUSTOM_DATA: u16 = 0;
    pub const MAX_STACK_SIZE: u16 = 1;
    pub const MAX_DAMAGE: u16 = 2;
    pub const DAMAGE: u16 = 3;
    pub const UNBREAKABLE: u16 = 4;
    pub const CUSTOM_NAME: u16 = 6;
    pub const MINIMUM_ATTACK_CHARGE: u16 = 7;
    pub const ITEM_NAME: u16 = 9;
    /// `DataComponents` registration index 16 (between `can_break` 15 and
    /// `custom_model_data` 17): `ItemAttributeModifiers`.
    pub const ATTRIBUTE_MODIFIERS: u16 = 16;
    pub const LORE: u16 = 11;
    pub const RARITY: u16 = 12;
    pub const ENCHANTMENTS: u16 = 13;
    pub const REPAIR_COST: u16 = 19;
    pub const ENCHANTMENT_GLINT_OVERRIDE: u16 = 21;
    pub const INTANGIBLE_PROJECTILE: u16 = 22;
    pub const DAMAGE_RESISTANT: u16 = 27;
    /// `DataComponents` registration index 36 (between `tooltip_style` 35
    /// and `blocks_attacks` 37): `DeathProtection`
    /// (`DataComponents.java:225`).
    pub const DEATH_PROTECTION: u16 = 36;
    pub const WEAPON: u16 = 29;
    pub const BLOCKS_ATTACKS: u16 = 37;
    pub const STORED_ENCHANTMENTS: u16 = 45;
    /// `DataComponents.POTION_CONTENTS` (`TYPE_NAMES` index 53).
    /// `DataComponents` registration index 46: the `DyeColor` ordinal a
    /// dye item carries (`DyeRecipe` requires `has(DataComponents.DYE)`).
    pub const DYE: u16 = 46;
    /// `DataComponents` registration index 47 (`DyedItemColor`): VarInt
    /// RGB (`0xRRGGBB`).
    pub const DYED_COLOR: u16 = 47;
    pub const POTION_CONTENTS: u16 = 53;
    /// `DataComponents.SUSPICIOUS_STEW_EFFECTS` (`TYPE_NAMES` index 55,
    /// between `potion_duration_scale` 54 and `writable_book_content` 56;
    /// `DataComponents.java:282`).
    pub const SUSPICIOUS_STEW_EFFECTS: u16 = 55;
    /// `DataComponents.WRITABLE_BOOK_CONTENT` (`TYPE_NAMES` index 56).
    pub const WRITABLE_BOOK_CONTENT: u16 = 56;
    /// `DataComponents.WRITTEN_BOOK_CONTENT` (`TYPE_NAMES` index 57).
    pub const WRITTEN_BOOK_CONTENT: u16 = 57;
    /// `DataComponents.CHARGED_PROJECTILES` (`TYPE_NAMES` index 51).
    pub const CHARGED_PROJECTILES: u16 = 51;
    /// `DataComponents.BUNDLE_CONTENTS` (`TYPE_NAMES` index 52, between
    /// `charged_projectiles` 51 and `potion_contents` 53).
    pub const BUNDLE_CONTENTS: u16 = 52;
    /// `DataComponents.MAP_ID` (`TYPE_NAMES` index 48, between
    /// `stored_enchantments` 45 and `charged_projectiles` 51;
    /// `DataComponents.java` registry order).
    pub const MAP_ID: u16 = 48;
    /// `DataComponents.FIREWORKS` (`TYPE_NAMES` index 71).
    pub const FIREWORKS: u16 = 71;
    /// `DataComponents.BANNER_PATTERNS` (`TYPE_NAMES` index 74).
    pub const BANNER_PATTERNS: u16 = 74;
    /// Number of registered component types.
    pub const COUNT: u16 = 122;
}

/// `DataComponents` registration order (registry id = index).
pub static TYPE_NAMES: [&str; ty::COUNT as usize] = [
    "custom_data",
    "max_stack_size",
    "max_damage",
    "damage",
    "unbreakable",
    "use_effects",
    "custom_name",
    "minimum_attack_charge",
    "damage_type",
    "item_name",
    "item_model",
    "lore",
    "rarity",
    "enchantments",
    "can_place_on",
    "can_break",
    "attribute_modifiers",
    "custom_model_data",
    "tooltip_display",
    "repair_cost",
    "creative_slot_lock",
    "enchantment_glint_override",
    "intangible_projectile",
    "food",
    "consumable",
    "use_remainder",
    "use_cooldown",
    "damage_resistant",
    "tool",
    "weapon",
    "attack_range",
    "enchantable",
    "equippable",
    "repairable",
    "glider",
    "tooltip_style",
    "death_protection",
    "blocks_attacks",
    "piercing_weapon",
    "kinetic_weapon",
    "attack_animation",
    "interact_animation",
    "additional_trade_cost",
    "block_transformer",
    "villager_food",
    "stored_enchantments",
    "dye",
    "dyed_color",
    "map_id",
    "map_decorations",
    "map_post_processing",
    "charged_projectiles",
    "bundle_contents",
    "potion_contents",
    "potion_duration_scale",
    "suspicious_stew_effects",
    "writable_book_content",
    "written_book_content",
    "trim",
    "debug_stick_state",
    "entity_data",
    "bucket_entity_data",
    "block_entity_data",
    "instrument",
    "provides_trim_material",
    "ominous_bottle_amplifier",
    "jukebox_playable",
    "provides_banner_patterns",
    "recipes",
    "lodestone_tracker",
    "firework_explosion",
    "fireworks",
    "profile",
    "note_block_sound",
    "banner_patterns",
    "base_color",
    "pot_decorations",
    "container",
    "block_state",
    "bees",
    "sulfur_cube_content",
    "lock",
    "container_loot",
    "break_sound",
    "compostable",
    "cooking_fuel",
    "brewing_fuel",
    "mob_visibility",
    "villager/variant",
    "wolf/variant",
    "wolf/sound_variant",
    "wolf/collar",
    "fox/variant",
    "salmon/size",
    "parrot/variant",
    "tropical_fish/pattern",
    "tropical_fish/base_color",
    "tropical_fish/pattern_color",
    "mooshroom/variant",
    "rabbit/variant",
    "pig/variant",
    "pig/sound_variant",
    "cow/variant",
    "cow/sound_variant",
    "chicken/variant",
    "chicken/sound_variant",
    "zombie_nautilus/variant",
    "frog/variant",
    "horse/variant",
    "painting/variant",
    "llama/variant",
    "axolotl/variant",
    "cat/variant",
    "cat/sound_variant",
    "cat/collar",
    "sheep/color",
    "shulker/color",
    "provides_pottery_pattern",
    "sign_text_front",
    "sign_text_back",
    "waxed",
    "cushion/color",
];

/// Component type id of `name` (`minecraft:` prefix optional).
pub fn type_id(name: &str) -> Option<u16> {
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    TYPE_NAMES.iter().position(|n| *n == path).map(|i| i as u16)
}

/// The synced `minecraft:enchantment` registry (alphabetical, as
/// `crates/sessions/data/registry_names.json`).
pub static ENCHANTMENTS: [&str; 43] = [
    "aqua_affinity",
    "bane_of_arthropods",
    "binding_curse",
    "blast_protection",
    "breach",
    "channeling",
    "density",
    "depth_strider",
    "efficiency",
    "feather_falling",
    "fire_aspect",
    "fire_protection",
    "flame",
    "fortune",
    "frost_walker",
    "impaling",
    "infinity",
    "knockback",
    "looting",
    "loyalty",
    "luck_of_the_sea",
    "lunge",
    "lure",
    "mending",
    "multishot",
    "piercing",
    "power",
    "projectile_protection",
    "protection",
    "punch",
    "quick_charge",
    "respiration",
    "riptide",
    "sharpness",
    "silk_touch",
    "smite",
    "soul_speed",
    "sweeping_edge",
    "swift_sneak",
    "thorns",
    "unbreaking",
    "vanishing_curse",
    "wind_burst",
];

/// Registry id of an enchantment (`minecraft:` prefix optional).
pub fn enchantment_id(name: &str) -> Option<u8> {
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    ENCHANTMENTS.binary_search(&path).ok().map(|i| i as u8)
}

/// A decoded `ByteBufCodecs.holderSet` (`network/codec/ByteBufCodecs.java:754`):
/// VarInt count+1, where 0 means a named tag (Identifier) follows and
/// otherwise `count` registry ids follow. Membership against a damage type
/// is resolved by the sessions crate (tag tables live there).
#[derive(Debug, PartialEq, Eq, Clone)]
pub enum HolderSetIds {
    /// The named tag (`#minecraft:is_explosion` etc.), namespace-qualified.
    Tag(Box<str>),
    /// Direct holder registry ids (synced registry order).
    Ids(Box<[i32]>),
}

/// Largest wire value SmolMC accepts for one component.
pub const MAX_VALUE_BYTES: usize = 4096;
/// `ItemEnchantments` levels are 1..=255 (`Enchantment.MAX_LEVEL`).
pub const MAX_ENCHANTMENT_LEVEL: i32 = 255;
const MAX_NBT_DEPTH: usize = 16;

/// One interned patch: the added components (except `damage`) in wire
/// form ordered by type id, the removed types, and the values gameplay
/// reads, decoded once when the patch is built.
#[derive(Debug, PartialEq, Eq)]
pub struct Patch {
    added: Box<[(u16, Box<[u8]>)]>,
    removed: Box<[u16]>,
    enchantments: Box<[(u8, u8)]>,
    stored_enchantments: Box<[(u8, u8)]>,
    max_damage: Option<u16>,
    max_stack_size: Option<u8>,
    rarity: Option<u8>,
    unbreakable: bool,
    /// `minecraft:damage_resistant`: the decoded `HolderSet<DamageType>`
    /// (`DamageResistant.STREAM_CODEC`), `None` without the component.
    damage_resistant: Option<HolderSetIds>,
    /// `minecraft:fireworks`: the explosion count (`Fireworks.explosions`).
    firework_explosions: Option<i32>,
    /// `minecraft:suspicious_stew_effects`: `(effect registry id, duration)`
    /// pairs in wire order (`SuspiciousStewEffects.Entry.STREAM_CODEC`).
    suspicious_stew_effects: Option<Box<[(i32, i32)]>>,
}

impl Patch {
    pub fn added(&self) -> impl Iterator<Item = (u16, &[u8])> {
        self.added.iter().map(|(t, v)| (*t, &v[..]))
    }
    pub fn removed(&self) -> &[u16] {
        &self.removed
    }
    pub fn get(&self, ty: u16) -> Option<&[u8]> {
        self.added
            .binary_search_by_key(&ty, |(t, _)| *t)
            .ok()
            .map(|i| &self.added[i].1[..])
    }
    pub fn has(&self, ty: u16) -> bool {
        self.get(ty).is_some()
    }
    pub fn is_removed(&self, ty: u16) -> bool {
        self.removed.binary_search(&ty).is_ok()
    }
    /// `minecraft:enchantments`: (registry id, level), in wire order.
    pub fn enchantments(&self) -> &[(u8, u8)] {
        &self.enchantments
    }
    pub fn stored_enchantments(&self) -> &[(u8, u8)] {
        &self.stored_enchantments
    }
    pub fn max_damage(&self) -> Option<u16> {
        self.max_damage
    }
    pub fn max_stack_size(&self) -> Option<u8> {
        self.max_stack_size
    }
    pub fn rarity(&self) -> Option<u8> {
        self.rarity
    }
    /// `minecraft:fireworks` explosion count, when the patch carries one.
    pub fn firework_explosions(&self) -> Option<i32> {
        self.firework_explosions
    }
    /// `minecraft:suspicious_stew_effects`: `(effect registry id, duration)`
    /// pairs in wire order; `None` without the component.
    pub fn suspicious_stew_effects(&self) -> Option<&[(i32, i32)]> {
        self.suspicious_stew_effects.as_deref()
    }
    pub fn unbreakable(&self) -> bool {
        self.unbreakable
    }
    /// `minecraft:damage_resistant`: the decoded `HolderSet<DamageType>`.
    pub fn damage_resistant(&self) -> Option<&HolderSetIds> {
        self.damage_resistant.as_ref()
    }
    /// `minecraft:custom_name` as network NBT (an anonymous tag).
    pub fn custom_name(&self) -> Option<&[u8]> {
        self.get(ty::CUSTOM_NAME)
    }
    pub fn item_name(&self) -> Option<&[u8]> {
        self.get(ty::ITEM_NAME)
    }
    pub fn added_len(&self) -> usize {
        self.added.len()
    }
}

/// Builds a patch from validated wire values.
#[derive(Clone, Debug, Default)]
pub struct Builder {
    added: Vec<(u16, Vec<u8>)>,
    removed: Vec<u16>,
}

impl Builder {
    pub fn new() -> Self {
        Self::default()
    }
    /// Starts from an existing patch (`ItemStack.applyComponents`).
    pub fn from_patch(patch: Option<&Patch>) -> Self {
        let mut b = Self::default();
        if let Some(p) = patch {
            b.added = p.added.iter().map(|(t, v)| (*t, v.to_vec())).collect();
            b.removed = p.removed.to_vec();
        }
        b
    }
    /// Sets component `ty` to the wire `value` after validating it against
    /// the type's codec. `damage` is not stored here.
    pub fn set(&mut self, ty: u16, value: Vec<u8>) -> Result<(), E> {
        if ty == ty::DAMAGE || value.len() > MAX_VALUE_BYTES {
            return Err(E::UnexpectedPacket);
        }
        let mut r = Reader::new(&value);
        validate(ty, &mut r)?;
        r.finish()?;
        self.removed.retain(|&t| t != ty);
        match self.added.iter_mut().find(|(t, _)| *t == ty) {
            Some(slot) => slot.1 = value,
            None => self.added.push((ty, value)),
        }
        Ok(())
    }
    /// `!type`: removes the component (and any value set for it).
    pub fn remove(&mut self, ty: u16) -> Result<(), E> {
        if ty >= ty::COUNT || ty == ty::DAMAGE {
            return Err(E::UnexpectedPacket);
        }
        self.added.retain(|(t, _)| *t != ty);
        if !self.removed.contains(&ty) {
            self.removed.push(ty);
        }
        Ok(())
    }
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }
    pub fn get(&self, ty: u16) -> Option<&[u8]> {
        self.added
            .iter()
            .find(|(t, _)| *t == ty)
            .map(|(_, v)| &v[..])
    }
    pub fn build(mut self) -> Patch {
        self.added.sort_unstable_by_key(|(t, _)| *t);
        self.removed.sort_unstable();
        let read = |ty: u16| {
            self.added
                .iter()
                .find(|(t, _)| *t == ty)
                .map(|(_, v)| &v[..])
        };
        let enchants = |ty: u16| -> Box<[(u8, u8)]> {
            read(ty).map_or_else(Default::default, |v| {
                let mut r = Reader::new(v);
                let n = r.varint().unwrap_or(0);
                (0..n)
                    .filter_map(|_| Some((r.varint().ok()? as u8, r.varint().ok()? as u8)))
                    .collect()
            })
        };
        let varint = |ty: u16| read(ty).and_then(|v| Reader::new(v).varint().ok());
        // `DamageResistant.STREAM_CODEC`: `ByteBufCodecs.holderSet` —
        // VarInt count+1; 0 means a named tag (Identifier) follows,
        // otherwise `count - 1` registry ids follow. `validate` already
        // accepted the shape; malformed bytes degrade to `None`.
        let damage_resistant = read(ty::DAMAGE_RESISTANT).and_then(|v| {
            let mut r = Reader::new(v);
            match r.varint().ok()? {
                0 => Some(HolderSetIds::Tag(r.string(32767).ok()?.into())),
                n if n > 0 => {
                    let mut ids = Vec::with_capacity(usize::try_from(n - 1).ok()?);
                    for _ in 0..n - 1 {
                        ids.push(r.varint().ok()?);
                    }
                    Some(HolderSetIds::Ids(ids.into_boxed_slice()))
                }
                _ => None,
            }
        });
        // `Fireworks.STREAM_CODEC`: VarInt flight_duration, List<explosion>
        // — gameplay reads the count only.
        let fireworks = read(ty::FIREWORKS).and_then(|v| {
            let mut r = Reader::new(v);
            let _flight = r.varint().ok()?;
            let n = r.varint().ok()?;
            Some(n)
        });
        // `SuspiciousStewEffects.STREAM_CODEC`
        // (`SuspiciousStewEffects.java:30`): List<Entry>, each entry an
        // effect registry id VarInt + duration VAR_INT (`:70`). `validate`
        // already accepted the shape; malformed bytes degrade to `None`.
        let stew_effects = read(ty::SUSPICIOUS_STEW_EFFECTS).and_then(|v| {
            let mut r = Reader::new(v);
            let n = r.varint().ok()?;
            if !(0..=256).contains(&n) {
                return None;
            }
            let mut entries = Vec::with_capacity(usize::try_from(n).ok()?);
            for _ in 0..n {
                entries.push((r.varint().ok()?, r.varint().ok()?));
            }
            Some(entries.into_boxed_slice())
        });
        Patch {
            enchantments: enchants(ty::ENCHANTMENTS),
            stored_enchantments: enchants(ty::STORED_ENCHANTMENTS),
            max_damage: varint(ty::MAX_DAMAGE).map(|v| v as u16),
            max_stack_size: varint(ty::MAX_STACK_SIZE).map(|v| v as u8),
            rarity: varint(ty::RARITY).map(|v| v as u8),
            unbreakable: read(ty::UNBREAKABLE).is_some(),
            damage_resistant,
            firework_explosions: fireworks,
            suspicious_stew_effects: stew_effects,
            added: self
                .added
                .into_iter()
                .map(|(t, v)| (t, v.into_boxed_slice()))
                .collect(),
            removed: self.removed.into_boxed_slice(),
        }
    }
}

fn bounded(r: &mut Reader<'_>, min: i32, max: i32) -> Result<i32, E> {
    let v = r.varint()?;
    if (min..=max).contains(&v) {
        Ok(v)
    } else {
        Err(E::InvalidLength)
    }
}

fn float(r: &mut Reader<'_>) -> Result<f32, E> {
    let v = f32::from_be_bytes(r.take(4)?.try_into().unwrap());
    if v.is_finite() {
        Ok(v)
    } else {
        Err(E::UnexpectedPacket)
    }
}

fn boolean(r: &mut Reader<'_>) -> Result<bool, E> {
    match r.take(1)?[0] {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(E::UnexpectedPacket),
    }
}

/// `ByteBufCodecs.holderSet`: 0 then a tag id, or `n + 1` then n holder ids.
fn holder_set(r: &mut Reader<'_>, registry_len: i32) -> Result<(), E> {
    match bounded(r, 0, 4097)? {
        0 => {
            r.string(32767)?;
        }
        n => {
            for _ in 1..n {
                bounded(r, 0, registry_len - 1)?;
            }
        }
    }
    Ok(())
}

/// `SoundEvent.STREAM_CODEC`: registry id + 1, or 0 then a direct event
/// (location, optional fixed range).
fn sound_event(r: &mut Reader<'_>) -> Result<(), E> {
    if r.varint()? == 0 {
        r.string(32767)?;
        if boolean(r)? {
            float(r)?;
        }
    }
    Ok(())
}

/// `MobEffectInstance.Details.STREAM_CODEC` (`MobEffectInstance.java:399-405`):
/// VarInt amplifier, VarInt duration, BOOLEAN ambient, BOOLEAN
/// showParticles, BOOLEAN showIcon, optional nested hidden details (BOOL
/// presence + recursion; `MAX_VALUE_BYTES` bounds the depth).
fn effect_details(r: &mut Reader<'_>) -> Result<(), E> {
    bounded(r, 0, 255)?;
    r.varint()?;
    boolean(r)?;
    boolean(r)?;
    boolean(r)?;
    if boolean(r)? {
        effect_details(r)?;
    }
    Ok(())
}

/// Network NBT: an anonymous tag (`NbtIo`), bounded in depth.
pub fn skip_nbt(r: &mut Reader<'_>) -> Result<u8, E> {
    let id = r.take(1)?[0];
    skip_payload(r, id, 0)?;
    Ok(id)
}

fn skip_payload(r: &mut Reader<'_>, id: u8, depth: usize) -> Result<(), E> {
    if depth > MAX_NBT_DEPTH {
        return Err(E::InvalidLength);
    }
    let len = |r: &mut Reader<'_>| -> Result<usize, E> {
        let n = i32::from_be_bytes(r.take(4)?.try_into().unwrap());
        usize::try_from(n).map_err(|_| E::InvalidLength)
    };
    match id {
        1 => {
            r.take(1)?;
        }
        2 => {
            r.take(2)?;
        }
        3 | 5 => {
            r.take(4)?;
        }
        4 | 6 => {
            r.take(8)?;
        }
        7 => {
            let n = len(r)?;
            r.take(n)?;
        }
        8 => {
            let n = u16::from_be_bytes(r.take(2)?.try_into().unwrap()) as usize;
            r.take(n)?;
        }
        9 => {
            let inner = r.take(1)?[0];
            let n = len(r)?;
            if inner == 0 && n > 0 || inner > 12 {
                return Err(E::UnexpectedPacket);
            }
            for _ in 0..n {
                skip_payload(r, inner, depth + 1)?;
            }
        }
        10 => loop {
            let inner = r.take(1)?[0];
            if inner == 0 {
                break;
            }
            let n = u16::from_be_bytes(r.take(2)?.try_into().unwrap()) as usize;
            r.take(n)?;
            skip_payload(r, inner, depth + 1)?;
        },
        11 => {
            let n = len(r)?;
            r.take(n.checked_mul(4).ok_or(E::InvalidLength)?)?;
        }
        12 => {
            let n = len(r)?;
            r.take(n.checked_mul(8).ok_or(E::InvalidLength)?)?;
        }
        _ => return Err(E::UnexpectedPacket),
    }
    Ok(())
}

/// A text component as network NBT: a string, list or compound.
fn component(r: &mut Reader<'_>) -> Result<(), E> {
    match skip_nbt(r)? {
        8..=10 => Ok(()),
        _ => Err(E::UnexpectedPacket),
    }
}

/// `Filterable<T>`: the raw value plus an `Optional` filtered variant.
fn filterable_component(r: &mut Reader<'_>) -> Result<(), E> {
    component(r)?;
    if boolean(r)? {
        component(r)?;
    }
    Ok(())
}

/// Validates one wire value of a component type SmolMC understands.
/// Every other type is refused, so a client is never sent bytes SmolMC
/// could not check.
fn validate(t: u16, r: &mut Reader<'_>) -> Result<(), E> {
    match t {
        ty::CUSTOM_DATA => {
            if skip_nbt(r)? != 10 {
                return Err(E::UnexpectedPacket);
            }
        }
        ty::MAX_STACK_SIZE => {
            bounded(r, 1, 99)?;
        }
        ty::MAX_DAMAGE => {
            bounded(r, 1, i32::from(u16::MAX))?;
        }
        ty::UNBREAKABLE | ty::INTANGIBLE_PROJECTILE => {}
        ty::CUSTOM_NAME | ty::ITEM_NAME => component(r)?,
        ty::MINIMUM_ATTACK_CHARGE => {
            float(r)?;
        }
        ty::ATTRIBUTE_MODIFIERS => {
            // `ItemAttributeModifiers.STREAM_CODEC`: a count, then per
            // entry — attribute id, identifier, f64 amount, operation,
            // slot group and the display type (+ text when it overrides).
            for _ in 0..bounded(r, 0, 256)? {
                r.varint()?;
                let n = r.varint()?;
                if !(0..=512).contains(&n) {
                    return Err(E::UnexpectedPacket);
                }
                r.take(n as usize)?;
                r.take(8)?;
                bounded(r, 0, 2)?;
                bounded(r, 0, 10)?;
                let display = bounded(r, 0, 2)?;
                if display == 2 {
                    component(r)?;
                }
            }
        }
        ty::LORE => {
            for _ in 0..bounded(r, 0, 256)? {
                component(r)?;
            }
        }
        ty::RARITY => {
            bounded(r, 0, 3)?;
        }
        ty::ENCHANTMENTS | ty::STORED_ENCHANTMENTS => {
            let n = bounded(r, 0, ENCHANTMENTS.len() as i32)?;
            let mut seen = 0u64;
            for _ in 0..n {
                let id = bounded(r, 0, ENCHANTMENTS.len() as i32 - 1)?;
                bounded(r, 1, MAX_ENCHANTMENT_LEVEL)?;
                if seen & (1 << id) != 0 {
                    return Err(E::UnexpectedPacket);
                }
                seen |= 1 << id;
            }
        }
        ty::FIREWORKS => {
            // `Fireworks.STREAM_CODEC`: VarInt flight_duration, then the
            // explosion list (shape id, two fixed-int color lists, two
            // booleans).
            bounded(r, 0, 255)?;
            for _ in 0..bounded(r, 0, 256)? {
                bounded(r, 0, 4)?;
                let n = bounded(r, 0, 1024)?;
                r.take(n as usize * 4)?;
                let n = bounded(r, 0, 1024)?;
                r.take(n as usize * 4)?;
                r.byte()?;
                r.byte()?;
            }
        }
        ty::REPAIR_COST => {
            bounded(r, 0, i32::MAX)?;
        }
        ty::ENCHANTMENT_GLINT_OVERRIDE => {
            boolean(r)?;
        }
        ty::DAMAGE_RESISTANT => holder_set(r, DAMAGE_TYPE_COUNT)?,
        ty::DEATH_PROTECTION => {
            // `DeathProtection.STREAM_CODEC` (`DeathProtection.java:23`):
            // `ByteBufCodecs.list()` of `ConsumeEffect`
            // (`ConsumeEffect.java:22-36`: VarInt registry id in
            // registration order, then the type's payload).
            for _ in 0..bounded(r, 0, 256)? {
                match bounded(r, 0, 4)? {
                    0 => {
                        // `ApplyStatusEffectsConsumeEffect.STREAM_CODEC`
                        // (`ApplyStatusEffectsConsumeEffect.java:20`):
                        // List<MobEffectInstance>, FLOAT probability.
                        for _ in 0..bounded(r, 0, 256)? {
                            bounded(r, 0, MOB_EFFECT_COUNT - 1)?;
                            effect_details(r)?;
                        }
                        float(r)?;
                    }
                    1 => holder_set(r, MOB_EFFECT_COUNT)?,
                    2 => {}
                    3 => {
                        // `TeleportRandomlyConsumeEffect.STREAM_CODEC`
                        // (`TeleportRandomlyConsumeEffect.java:11-13`).
                        float(r)?;
                        boolean(r)?;
                    }
                    4 => sound_event(r)?,
                    _ => return Err(E::UnexpectedPacket),
                }
            }
        }
        ty::WEAPON => {
            bounded(r, 0, i32::MAX)?;
            if float(r)? < 0. {
                return Err(E::UnexpectedPacket);
            }
        }
        ty::BLOCKS_ATTACKS => {
            float(r)?;
            float(r)?;
            for _ in 0..bounded(r, 0, 64)? {
                float(r)?;
                if boolean(r)? {
                    holder_set(r, DAMAGE_TYPE_COUNT)?;
                }
                float(r)?;
                float(r)?;
            }
            float(r)?;
            float(r)?;
            float(r)?;
            if boolean(r)? {
                holder_set(r, DAMAGE_TYPE_COUNT)?;
            }
            for _ in 0..2 {
                if boolean(r)? {
                    sound_event(r)?;
                }
            }
        }
        ty::POTION_CONTENTS => {
            // `PotionContents.STREAM_CODEC`: Optional<Holder<Potion>>,
            // Optional<Integer> custom_color, List<MobEffectInstance>
            // custom_effects, Optional<String> custom_name. LIMIT: the
            // potion holder is a bounded registry index (SmolMC does not
            // sync `minecraft:potion`); a non-empty custom_effects list is
            // rejected (codec not modelled) so the stack resyncs.
            if boolean(r)? {
                bounded(r, 0, 4095)?;
            }
            if boolean(r)? {
                r.varint()?;
            }
            if bounded(r, 0, 64)? != 0 {
                return Err(E::UnexpectedPacket);
            }
            if boolean(r)? {
                component(r)?;
            }
        }
        ty::CHARGED_PROJECTILES => {
            // `ChargedProjectiles.STREAM_CODEC`: List<StackTemplate> —
            // item id, count, then the added/removed component lists.
            // LIMIT: removed entries and non-Unit added components are
            // refused (SmolMC writes bare and intangible-copy templates
            // only).
            let count = bounded(r, 0, 1024)?;
            for _ in 0..count {
                bounded(r, 0, i32::from(u16::MAX))?;
                bounded(r, 1, i32::from(u16::MAX))?;
                let added = bounded(r, 0, 8)?;
                if bounded(r, 0, 0)? != 0 {
                    return Err(E::UnexpectedPacket);
                }
                for _ in 0..added {
                    let ty = r.varint()?;
                    match ty {
                        // Unit component (no wire bytes).
                        t if t == i32::from(ty::UNBREAKABLE) => {}
                        // `intangible_projectile`: `fromCodecWithRegistries`
                        // network form — an anonymous NBT compound; only
                        // the empty map is accepted.
                        t if t == i32::from(ty::INTANGIBLE_PROJECTILE) => {
                            // Anonymous NBT compound: tag kind 10 + END 0.
                            if r.take(1)?[0] != 10 || r.take(1)?[0] != 0 {
                                return Err(E::UnexpectedPacket);
                            }
                        }
                        _ => return Err(E::UnexpectedPacket),
                    }
                }
            }
        }
        ty::SUSPICIOUS_STEW_EFFECTS => {
            // `SuspiciousStewEffects.STREAM_CODEC`
            // (`SuspiciousStewEffects.java:30`): a list of `Entry`; each
            // entry is the effect registry id VarInt — bounded like the
            // `ApplyStatusEffectsConsumeEffect` ids above, because
            // `MobEffect.STREAM_CODEC` is
            // `ByteBufCodecs.holderRegistry(MOB_EFFECT)`
            // (`MobEffect.java:43`) — then a plain VAR_INT duration
            // (`Entry.STREAM_CODEC`, `:70`). The 160 default lives in
            // `Entry.CODEC`'s `lenientOptionalFieldOf("duration", 160)`
            // (`:68`, `DEFAULT_DURATION` `:28`); the wire always carries
            // an explicit duration.
            for _ in 0..bounded(r, 0, 256)? {
                bounded(r, 0, MOB_EFFECT_COUNT - 1)?;
                r.varint()?;
            }
        }
        ty::BUNDLE_CONTENTS => {
            // `BundleContents.STREAM_CODEC` (`BundleContents.java:39-44`):
            // a list of `ItemStackTemplate` — per template VarInt item id,
            // VarInt count, VarInt added, VarInt removed
            // (`ItemStackTemplate.java:24-27`).
            for _ in 0..bounded(r, 0, 64)? {
                bounded(r, 0, i32::MAX)?;
                bounded(r, 0, 99)?;
                bounded(r, 0, 99)?;
                bounded(r, 0, 99)?;
            }
        }
        ty::MAP_ID => {
            // `DataComponents.MAP_ID` is a `VarIntComponent`
            // (`MapId.java:21` VAR_INT): one non-negative VarInt.
            bounded(r, 0, i32::MAX)?;
        }
        ty::DYE => {
            // `DyeColor` ordinal (`DyeColor.getId`): 0..=15.
            bounded(r, 0, 15)?;
        }
        ty::DYED_COLOR => {
            // `DyedItemColor.STREAM_CODEC` = `ByteBufCodecs.INT`
            // (`DyedItemColor.java`): one fixed 4-byte big-endian RGB.
            r.take(4)?;
        }
        ty::BANNER_PATTERNS => {
            // `BannerPatternLayers.STREAM_CODEC`: VarInt count, then per
            // layer `(Holder<BannerPattern>, DyeColor)`; holder id 0 is
            // inline (Identifier assetId + translationKey strings), the
            // DyeColor is its ordinal 0..=15.
            for _ in 0..bounded(r, 0, 64)? {
                if r.varint()? == 0 {
                    r.string(32767)?;
                    r.string(32767)?;
                }
                bounded(r, 0, 15)?;
            }
        }
        ty::WRITABLE_BOOK_CONTENT => {
            // `WritableBookContent.STREAM_CODEC`: List<Filterable<Component>>
            // pages only.
            for _ in 0..bounded(r, 0, 100)? {
                filterable_component(r)?;
            }
        }
        ty::WRITTEN_BOOK_CONTENT => {
            // `WrittenBookContent.STREAM_CODEC`: Filterable<String> title
            // (raw + optional filtered), String author, VarInt generation,
            // List<Filterable<Component>> pages, bool resolved.
            r.string(32767)?;
            if boolean(r)? {
                r.string(32767)?;
            }
            r.string(32767)?;
            bounded(r, 0, i32::from(u16::MAX))?;
            for _ in 0..bounded(r, 0, 100)? {
                filterable_component(r)?;
            }
            boolean(r)?;
        }
        _ => return Err(E::UnexpectedPacket),
    }
    Ok(())
}

/// Entries of the synced `minecraft:damage_type` registry.
pub const DAMAGE_TYPE_COUNT: i32 = 51;

/// Entries of the `minecraft:effect` registry (`MobEffects.java` registers
/// 40 effects, `register("...")` calls).
pub const MOB_EFFECT_COUNT: i32 = 40;

/// Default interner capacity (`smolmc-item-patch-capacity`).
pub const DEFAULT_CAPACITY: usize = 4096;
const MAX_CAPACITY: usize = u16::MAX as usize;
const MAX_PROBE: usize = 64;
static CAPACITY: AtomicUsize = AtomicUsize::new(DEFAULT_CAPACITY);
static INTERNED: AtomicUsize = AtomicUsize::new(0);
static TABLE: OnceLock<Box<[OnceLock<Box<Patch>>]>> = OnceLock::new();

/// Sets the interner capacity (distinct patches, 16..=65535). Only the
/// first call before any patch exists takes effect; returns whether it
/// did.
pub fn set_capacity(capacity: usize) -> bool {
    if TABLE.get().is_some() {
        return false;
    }
    CAPACITY.store(capacity.clamp(16, MAX_CAPACITY), Relaxed);
    true
}

/// Distinct patches interned so far.
pub fn interned() -> usize {
    INTERNED.load(Relaxed)
}

fn table() -> &'static [OnceLock<Box<Patch>>] {
    TABLE.get_or_init(|| {
        (0..CAPACITY.load(Relaxed))
            .map(|_| OnceLock::new())
            .collect()
    })
}

fn hash(p: &Patch) -> usize {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |b: u8| h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    for (t, v) in p.added.iter() {
        t.to_le_bytes().into_iter().for_each(&mut mix);
        v.iter().copied().for_each(&mut mix);
        mix(0xff);
    }
    for t in p.removed.iter() {
        t.to_le_bytes().into_iter().for_each(&mut mix);
    }
    h as usize
}

/// Interns `patch` and returns its handle (0 for an empty patch), or
/// `None` when the table has no room for a new distinct patch.
pub fn intern(patch: Patch) -> Option<u16> {
    if patch.added.is_empty() && patch.removed.is_empty() {
        return Some(0);
    }
    let t = table();
    let n = t.len();
    let start = hash(&patch) % n;
    let mut patch = Box::new(patch);
    for i in 0..n.min(MAX_PROBE) {
        let at = (start + i) % n;
        let slot = &t[at];
        loop {
            if let Some(existing) = slot.get() {
                if **existing == *patch {
                    return Some(at as u16 + 1);
                }
                break;
            }
            match slot.set(patch) {
                Ok(()) => {
                    INTERNED.fetch_add(1, Relaxed);
                    return Some(at as u16 + 1);
                }
                // Another thread filled the slot first: compare again.
                Err(back) => patch = back,
            }
        }
    }
    None
}

/// The patch behind a handle (`None` for 0).
#[inline]
pub fn get(handle: u16) -> Option<&'static Patch> {
    if handle == 0 {
        return None;
    }
    TABLE
        .get()?
        .get(usize::from(handle) - 1)?
        .get()
        .map(|b| &**b)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode_varint;

    fn ench(list: &[(u8, u8)]) -> Vec<u8> {
        let mut v = Vec::new();
        encode_varint(list.len() as i32, &mut v);
        for &(id, lvl) in list {
            encode_varint(i32::from(id), &mut v);
            encode_varint(i32::from(lvl), &mut v);
        }
        v
    }

    #[test]
    fn names_and_ids() {
        assert_eq!(type_id("minecraft:enchantments"), Some(ty::ENCHANTMENTS));
        assert_eq!(type_id("blocks_attacks"), Some(ty::BLOCKS_ATTACKS));
        assert_eq!(type_id("cushion/color"), Some(121));
        assert_eq!(enchantment_id("minecraft:sharpness"), Some(33));
        assert_eq!(enchantment_id("aqua_affinity"), Some(0));
        assert!(ENCHANTMENTS.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn interning_dedups_and_validates() {
        let mut a = Builder::new();
        a.set(ty::ENCHANTMENTS, ench(&[(33, 5)])).unwrap();
        a.set(ty::UNBREAKABLE, Vec::new()).unwrap();
        let mut b = Builder::new();
        b.set(ty::UNBREAKABLE, Vec::new()).unwrap();
        b.set(ty::ENCHANTMENTS, ench(&[(33, 5)])).unwrap();
        let ha = intern(a.build()).unwrap();
        let hb = intern(b.build()).unwrap();
        assert_eq!(ha, hb);
        assert_ne!(ha, 0);
        let p = get(ha).unwrap();
        assert_eq!(p.enchantments(), &[(33, 5)]);
        assert!(p.unbreakable());
        assert_eq!(intern(Builder::new().build()), Some(0));
        let mut bad = Builder::new();
        assert!(bad.set(ty::ENCHANTMENTS, ench(&[(43, 1)])).is_err());
        assert!(bad.set(ty::ENCHANTMENTS, ench(&[(1, 0)])).is_err());
        assert!(bad.set(ty::ENCHANTMENTS, ench(&[(1, 1), (1, 2)])).is_err());
        assert!(bad.set(ty::DAMAGE, vec![1]).is_err());
        assert!(bad.set(ty::CUSTOM_NAME, vec![3, 0, 0, 0, 1]).is_err());
        assert!(bad.set(ty::CUSTOM_NAME, vec![8, 0, 1, b'x']).is_ok());
        assert!(bad.set(ty::CUSTOM_NAME, vec![10, 9, 0, 0, 0]).is_err());
        assert!(bad.set(5, Vec::new()).is_err());
    }

    #[test]
    fn suspicious_stew_effects_effect_id_bound() {
        // `Entry.STREAM_CODEC` (`SuspiciousStewEffects.java:70`): the
        // effect registry id is bounded `0..=MOB_EFFECT_COUNT - 1`
        // (`MobEffect.STREAM_CODEC` = `ByteBufCodecs.holderRegistry`,
        // `MobEffect.java:43`).
        let mut b = Builder::new();
        // 40 > MOB_EFFECT_COUNT - 1 = 39 (160 = VarInt 0xA0 0x01).
        assert!(
            b.set(ty::SUSPICIOUS_STEW_EFFECTS, vec![1, 40, 0xA0, 0x01])
                .is_err()
        );
        // The boundary id 39 is accepted.
        assert!(
            b.set(ty::SUSPICIOUS_STEW_EFFECTS, vec![1, 39, 0xA0, 0x01])
                .is_ok()
        );
    }

    #[test]
    fn suspicious_stew_effects_list_bound_and_truncation() {
        let mut b = Builder::new();
        // List bound: VarInt 257 > 256 (257 encodes as 0x81 0x02).
        assert!(
            b.set(ty::SUSPICIOUS_STEW_EFFECTS, vec![0x81, 0x02])
                .is_err()
        );
        // Truncated entry (duration missing) is rejected at validate — so
        // build()'s decode fallback to None is defensive-only for interned
        // patches (no public API can store a truncated payload).
        assert!(b.set(ty::SUSPICIOUS_STEW_EFFECTS, vec![1, 0]).is_err());
    }

    #[test]
    fn suspicious_stew_effects_decode_roundtrip() {
        // `SuspiciousStewEffects.STREAM_CODEC`
        // (`SuspiciousStewEffects.java:30`): VarInt count, then per entry
        // effect id VarInt + duration VAR_INT; build() decodes to
        // `(effect id, duration)` pairs in wire order.
        let mut b = Builder::new();
        // Valid single entry (speed, 160 = VarInt 0xA0 0x01).
        assert!(
            b.set(ty::SUSPICIOUS_STEW_EFFECTS, vec![1, 0, 0xA0, 0x01])
                .is_ok()
        );
        let h = intern(b.build()).unwrap();
        assert_ne!(h, 0);
        assert_eq!(
            get(h).unwrap().suspicious_stew_effects(),
            Some(&[(0i32, 160i32)][..])
        );
        // Two entries keep wire order through the decode.
        let enc = |v: i32| {
            let mut out = Vec::new();
            encode_varint(v, &mut out);
            out
        };
        let mut payload = enc(2);
        payload.extend(enc(0));
        payload.extend(enc(160));
        payload.extend(enc(1));
        payload.extend(enc(200));
        let mut b2 = Builder::new();
        assert!(b2.set(ty::SUSPICIOUS_STEW_EFFECTS, payload).is_ok());
        let h2 = intern(b2.build()).unwrap();
        assert_eq!(
            get(h2).unwrap().suspicious_stew_effects(),
            Some(&[(0i32, 160i32), (1i32, 200i32)][..])
        );
    }
}
