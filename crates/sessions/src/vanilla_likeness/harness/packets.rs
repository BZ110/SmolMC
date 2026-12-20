//! Typed decoders for clientbound Play packets and encoders for serverbound
//! Play packets, written from the vanilla 26.3 `STREAM_CODEC` definitions in
//! `net/minecraft/network/protocol/game/*`. Every typed decoder must consume
//! the packet exactly (vanilla `PacketDecoder` rejects trailing bytes); a
//! mismatch is recorded as a decode failure and fails the owning test.
use super::codec::{DecodeError, Nbt, R, Rd, Text, Wr};
use crate::vanilla_likeness::generated::ids::{play_cb as cb, play_sb as sb};
use crate::vanilla_likeness::vanilla;

/// `ItemStack.OPTIONAL_STREAM_CODEC`: count VarInt; if > 0, item VarInt and a
/// `DataComponentPatch` (added count, removed count, then typed values).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stack {
    pub count: i32,
    pub item: i32,
    pub components: Vec<(i32, Component)>,
    pub removed: Vec<i32>,
}
impl Stack {
    pub fn empty() -> Self {
        Self::default()
    }
    pub fn is_empty(&self) -> bool {
        self.count <= 0
    }
    pub fn name(&self) -> &'static str {
        if self.is_empty() {
            "air"
        } else {
            vanilla::item_name(self.item)
        }
    }
    pub fn damage(&self) -> Option<i32> {
        let id = vanilla::component_id("damage");
        self.components.iter().find_map(|(c, v)| match v {
            Component::VarInt(d) if *c == id => Some(*d),
            _ => None,
        })
    }
    /// Short human-readable form used in failure diagnostics.
    pub fn show(&self) -> String {
        if self.is_empty() {
            "empty".into()
        } else if self.components.is_empty() && self.removed.is_empty() {
            format!("{}x{}", self.count, self.name())
        } else {
            format!(
                "{}x{}{:?}-{:?}",
                self.count,
                self.name(),
                self.components,
                self.removed
            )
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct FireworkExplosionData {
    pub shape: i32,
    pub colors: Vec<i32>,
    pub fade_colors: Vec<i32>,
    pub has_trail: bool,
    pub has_twinkle: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Component {
    VarInt(i32),
    DyedColor(i32),
    Unit,
    Bool(bool),
    Text(Text),
    Nbt(Nbt),
    Potion {
        potion: Option<i32>,
        color: Option<i32>,
        effects: usize,
        name: Option<String>,
    },
    /// `WrittenBookContent` (filtered variants dropped; `filtered_*` record
    /// whether one was present).
    WrittenBook {
        title: String,
        filtered_title: bool,
        author: String,
        generation: i32,
        pages: Vec<Text>,
        resolved: bool,
    },
    /// `WritableBookContent.STREAM_CODEC`: list of `Filterable<String>`.
    WritableBook(Vec<String>),
    /// `ItemEnchantments.STREAM_CODEC`: `(enchantment_registry_id, level)` pairs.
    Enchantments(Vec<(i32, i32)>),
    /// `FireworkExplosion.STREAM_CODEC`.
    FireworkExplosion(FireworkExplosionData),
    /// `Fireworks.STREAM_CODEC`: `(flight_duration, explosions)`.
    Fireworks {
        flight_duration: i32,
        explosions: Vec<FireworkExplosionData>,
    },
    /// `BannerPatternLayers.STREAM_CODEC`: `(holder_id_or_inline_asset, dye_color)` pairs.
    BannerPatterns(Vec<(String, i32)>),
    /// `ArmorTrim.STREAM_CODEC`: `(material_id_or_inline, pattern_id_or_inline)`.
    Trim {
        material: String,
        pattern: String,
    },
    /// `ItemContainerContents.STREAM_CODEC`: optional nested `ItemStackTemplate` slots.
    Container(Vec<Option<Stack>>),
    /// `BundleContents.STREAM_CODEC`: nested `ItemStackTemplate` list.
    Bundle(Vec<Stack>),
    /// `ChargedProjectiles.STREAM_CODEC`: up to 1024 nested `ItemStackTemplate`s.
    ChargedProjectiles(Vec<Stack>),
    /// `Weapon.STREAM_CODEC`: VarInt item_damage_per_attack, float disable_blocking_for_seconds.
    Weapon {
        damage_per_attack: i32,
        disable_blocking_seconds: f32,
    },
    /// `BlocksAttacks.STREAM_CODEC`.
    BlocksAttacks(BlocksAttacksData),
    /// `DamageResistant.STREAM_CODEC`: `HolderSet<DamageType>`.
    DamageResistant(HolderSetRef),
    /// `DeathProtection.STREAM_CODEC`: list of `ConsumeEffect` (decoded shape only).
    DeathProtection(Vec<ConsumeEffectData>),
    /// `ItemAttributeModifiers.STREAM_CODEC`: list of entries.
    AttributeModifiers(Vec<AttributeModifierEntry>),
    /// A plain `ByteBufCodecs.FLOAT` component (`minimum_attack_charge`).
    Float(f32),
    /// `TooltipDisplay.STREAM_CODEC` (`world/item/component/
    /// TooltipDisplay.java:20`): BOOL `hide_tooltip` + a collection of
    /// hidden `DataComponentType` ids (VarInt count + VarInt ids —
    /// `ByteBufCodecs.registry(DATA_COMPONENT_TYPE)`,
    /// `core/component/DataComponentType.java:20-22`).
    TooltipDisplay {
        hide_tooltip: bool,
        hidden_components: Vec<i32>,
    },
    /// `Rarity.STREAM_CODEC` (`world/item/Rarity.java:14,20-22`): VAR_INT
    /// id (0 COMMON, 1 UNCOMMON, 2 RARE, 3 EPIC).
    Rarity(i32),
    /// `ItemLore.STREAM_CODEC` (`world/item/component/ItemLore.java:26`):
    /// `ByteBufCodecs.list(256)` of ComponentSerialization.
    Lore(Vec<Text>),
    /// `UseEffects.STREAM_CODEC` (`world/item/component/UseEffects.java:15`):
    /// BOOL canSprint + BOOL interactVibrations + FLOAT speedMultiplier.
    UseEffects {
        can_sprint: bool,
        interact_vibrations: bool,
        speed_multiplier: f32,
    },
    /// `SoundEvent.STREAM_CODEC` (`break_sound`,
    /// `core/component/DataComponents.java:366-368`).
    BreakSound(SoundRef),
    /// `SwingAnimation.STREAM_CODEC` (`world/item/component/
    /// SwingAnimation.java:17`): VAR_INT type id (NONE 0, WHACK 1, STAB 2 —
    /// `world/item/SwingAnimationType.java:14,18`) + VAR_INT duration.
    SwingAnimation {
        animation_type: i32,
        duration: i32,
    },
    /// `SuspiciousStewEffects.STREAM_CODEC` (`world/item/component/
    /// SuspiciousStewEffects.java:30,70`): list of `(mob_effect_id, duration)`.
    SuspiciousStewEffects(Vec<(i32, i32)>),
    /// `InstrumentComponent.STREAM_CODEC` (`world/item/component/
    /// InstrumentComponent.java:20`, `world/item/Instrument.java:21-23`).
    Instrument(InstrumentRef),
}

/// `Instrument.STREAM_CODEC` (`world/item/Instrument.java:21-23`):
/// `ByteBufCodecs.holder(Registries.INSTRUMENT, DIRECT_STREAM_CODEC)`.
#[derive(Clone, Debug, PartialEq)]
pub enum InstrumentRef {
    Registry(i32),
    Inline {
        sound: SoundRef,
        use_duration: f32,
        range: f32,
        durability_damage: i32,
        description: Text,
    },
}

/// `ItemAttributeModifiers.Entry.STREAM_CODEC`
/// (`world/item/component/ItemAttributeModifiers.java:161`): attribute
/// holder (`ByteBufCodecs.holderRegistry`, plain VarInt registry id),
/// `AttributeModifier.STREAM_CODEC` (Identifier id, double amount, VarInt
/// operation id), `EquipmentSlotGroup.STREAM_CODEC` (VarInt id) and the
/// `Display` dispatch (VarInt type: 0 default, 1 hidden, 2 override text).
#[derive(Clone, Debug, PartialEq)]
pub struct AttributeModifierEntry {
    pub attribute: i32,
    pub id: String,
    pub amount: f64,
    pub operation: i32,
    pub slot: i32,
    pub display: i32,
}

/// `ByteBufCodecs.holderSet` (`network/codec/ByteBufCodecs.java:754`):
/// VarInt count+1; 0 means a named tag (Identifier) follows, otherwise
/// `count` registry ids (`holderRegistry`, plain VarInt).
#[derive(Clone, Debug, PartialEq)]
pub enum HolderSetRef {
    Tag(String),
    Direct(Vec<i32>),
}

/// `ByteBufCodecs.holder(registry, direct)` for `SoundEvent.STREAM_CODEC`
/// (`sounds/SoundEvent.java:21-22`): VarInt id+1, 0 = inline
/// `(Identifier location, Optional<float> fixed_range)`.
#[derive(Clone, Debug, PartialEq)]
pub enum SoundRef {
    Registry(i32),
    Inline {
        location: String,
        fixed_range: Option<f32>,
    },
}

/// `BlocksAttacks.DamageReduction.STREAM_CODEC` (`world/item/component/BlocksAttacks.java:116`).
#[derive(Clone, Debug, PartialEq)]
pub struct DamageReductionData {
    pub horizontal_blocking_angle: f32,
    pub types: Option<HolderSetRef>,
    pub base: f32,
    pub factor: f32,
}

/// `BlocksAttacks.STREAM_CODEC` (`world/item/component/BlocksAttacks.java:35`).
#[derive(Clone, Debug, PartialEq)]
pub struct BlocksAttacksData {
    pub block_delay_seconds: f32,
    pub disable_cooldown_scale: f32,
    pub damage_reductions: Vec<DamageReductionData>,
    /// `ItemDamageFunction(threshold, base, factor)` (line 103).
    pub item_damage: (f32, f32, f32),
    pub bypassed_by: Option<HolderSetRef>,
    pub block_sound: Option<SoundRef>,
    pub disable_sound: Option<SoundRef>,
}

/// One `ConsumeEffect` (`world/item/consume_effects/ConsumeEffect.java:18-30`),
/// dispatched on its `consume_effect_type` registry id in registration order.
#[derive(Clone, Debug, PartialEq)]
pub enum ConsumeEffectData {
    /// `ApplyStatusEffectsConsumeEffect`: (effect id, amplifier, duration) list, probability.
    ApplyEffects {
        effects: Vec<(i32, i32, i32)>,
        probability: f32,
    },
    RemoveEffects(HolderSetRef),
    ClearAllEffects,
    TeleportRandomly {
        diameter: f32,
        directional_particles: bool,
    },
    PlaySound(SoundRef),
}

fn read_holder_set(r: &mut Rd<'_>) -> R<HolderSetRef> {
    let n = r.varint()? - 1;
    if n == -1 {
        return Ok(HolderSetRef::Tag(r.identifier()?));
    }
    if !(0..=65536).contains(&n) {
        return Err(DecodeError(format!("holder set count {n}")));
    }
    (0..n)
        .map(|_| r.varint())
        .collect::<R<Vec<_>>>()
        .map(HolderSetRef::Direct)
}

fn read_sound_ref(r: &mut Rd<'_>) -> R<SoundRef> {
    let id = r.varint()?;
    if id == 0 {
        let location = r.identifier()?;
        let fixed_range = r.optional(|r| r.f32())?;
        Ok(SoundRef::Inline {
            location,
            fixed_range,
        })
    } else {
        Ok(SoundRef::Registry(id - 1))
    }
}

/// `MobEffectInstance.STREAM_CODEC` (`world/effect/MobEffectInstance.java:34`):
/// MobEffect holder (registry id), then `Details` (amplifier, duration, ...).
fn read_effect_instance(r: &mut Rd<'_>) -> R<(i32, i32, i32)> {
    let id = r.varint()?;
    let amplifier = r.varint()?;
    let duration = r.varint()?;
    r.bool()?;
    r.bool()?;
    r.bool()?;
    if r.bool()? {
        read_effect_details(r, 1)?;
    }
    Ok((id, amplifier, duration))
}

fn read_consume_effect(r: &mut Rd<'_>) -> R<ConsumeEffectData> {
    Ok(match r.varint()? {
        0 => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("apply_effects count {n}")));
            }
            let effects = (0..n)
                .map(|_| read_effect_instance(r))
                .collect::<R<Vec<_>>>()?;
            ConsumeEffectData::ApplyEffects {
                effects,
                probability: r.f32()?,
            }
        }
        1 => ConsumeEffectData::RemoveEffects(read_holder_set(r)?),
        2 => ConsumeEffectData::ClearAllEffects,
        3 => ConsumeEffectData::TeleportRandomly {
            diameter: r.f32()?,
            directional_particles: r.bool()?,
        },
        4 => ConsumeEffectData::PlaySound(read_sound_ref(r)?),
        other => return Err(DecodeError(format!("unknown consume_effect_type {other}"))),
    })
}

fn read_firework_explosion(r: &mut Rd<'_>) -> R<FireworkExplosionData> {
    let shape = r.varint()?;
    let cn = r.varint()?;
    if !(0..=1024).contains(&cn) {
        return Err(DecodeError(format!("firework colors count {cn}")));
    }
    let mut colors = Vec::with_capacity(cn as usize);
    for _ in 0..cn {
        colors.push(r.i32()?);
    }
    let fn_ = r.varint()?;
    if !(0..=1024).contains(&fn_) {
        return Err(DecodeError(format!("firework fade_colors count {fn_}")));
    }
    let mut fade_colors = Vec::with_capacity(fn_ as usize);
    for _ in 0..fn_ {
        fade_colors.push(r.i32()?);
    }
    let has_trail = r.bool()?;
    let has_twinkle = r.bool()?;
    Ok(FireworkExplosionData {
        shape,
        colors,
        fade_colors,
        has_trail,
        has_twinkle,
    })
}

/// `ItemStackTemplate.STREAM_CODEC` (`world/item/ItemStackTemplate.java:28`):
/// `Item.STREAM_CODEC` (VarInt), `count` (VarInt), `DataComponentPatch`.
fn read_stack_template(r: &mut Rd<'_>, depth: usize) -> R<Stack> {
    if depth > 8 {
        return Err(DecodeError("nested stack template too deep".into()));
    }
    let item = r.varint()?;
    let count = r.varint()?;
    let added = r.varint()?;
    let removed = r.varint()?;
    let mut s = Stack {
        count,
        item,
        ..Default::default()
    };
    for _ in 0..added {
        let ty = r.varint()?;
        let v = read_component(r, ty, depth + 1)?;
        s.components.push((ty, v));
    }
    for _ in 0..removed {
        s.removed.push(r.varint()?);
    }
    Ok(s)
}

fn read_component(r: &mut Rd<'_>, ty: i32, depth: usize) -> R<Component> {
    if depth > 8 {
        return Err(DecodeError("nested data component too deep".into()));
    }
    let name = vanilla::DATA_COMPONENT_TYPES
        .get(ty as usize)
        .copied()
        .unwrap_or("?");
    // Codecs from `core/component/DataComponents.java` for the subset a
    // gameplay server plausibly sends. Anything else fails loudly.
    Ok(match name {
        "max_stack_size"
        | "max_damage"
        | "damage"
        | "repair_cost"
        | "map_id"
        | "ominous_bottle_amplifier" => Component::VarInt(r.varint()?),
        "unbreakable" | "creative_slot_lock" | "glider" => Component::Unit,
        // INTANGIBLE_PROJECTILE only sets persistent(Unit.CODEC). The
        // DataComponentType builder uses fromCodecWithRegistries for the
        // network form, so the unit map is an anonymous NBT compound.
        "intangible_projectile" => match r.nbt()? {
            Nbt::Compound(fields) if fields.is_empty() => Component::Unit,
            _ => {
                return Err(DecodeError(
                    "expected empty NBT map for intangible projectile".into(),
                ));
            }
        },
        "enchantment_glint_override" => Component::Bool(r.bool()?),
        "custom_name" | "item_name" => Component::Text(r.text()?),
        // `CUSTOM_DATA` (DataComponents.java:117-119) falls back to
        // `ByteBufCodecs.fromCodecWithRegistries(CustomData.CODEC)` (`tagCodec`,
        // permitting general NBT/SNBT); `BUCKET_ENTITY_DATA` (:300-302) calls
        // `.networkSynchronized(CustomData.STREAM_CODEC)` (`CustomData.java:23`:
        // `ByteBufCodecs.COMPOUND_TAG`, strictly compound root).
        "custom_data" => Component::Nbt(r.nbt()?),
        "bucket_entity_data" => match r.nbt()? {
            tag @ Nbt::Compound(_) => Component::Nbt(tag),
            _ => return Err(DecodeError("expected bucket entity compound".into())),
        },
        // `axolotl/variant` (DataComponents.java:450-452, id 111) via
        // Axolotl.Variant.STREAM_CODEC = ByteBufCodecs.idMapper (VarInt.read,
        // ByteBufCodecs.java:670-676). Present on axolotl_bucket.
        // Salmon.Variant, TropicalFish.Pattern and DyeColor also use idMapper
        // (animal/fish/{Salmon:164,TropicalFish:245}, item/DyeColor:45).
        // A tropical pattern uses its packed id, not its enum ordinal.
        "axolotl/variant"
        | "salmon/size"
        | "tropical_fish/pattern"
        | "tropical_fish/base_color"
        | "tropical_fish/pattern_color"
        // remn slice (disclosed): `CUSHION_COLOR` (DataComponents.java:480-482)
        // networkSynchronized(DyeColor.STREAM_CODEC) = idMapper VarInt
        // (DyeColor.java:45). Needed to decode the colored cushion item a
        // broken cushion drops (Cushion.java:304-309).
        | "cushion/color" => Component::VarInt(r.varint()?),
        // DyedItemColor.STREAM_CODEC wraps a single ByteBufCodecs.INT.
        "dyed_color" => Component::DyedColor(r.i32()?),
        // `world/item/enchantment/ItemEnchantments.java:39` + `Enchantment.java:67`
        // (`ByteBufCodecs.holderRegistry(Registries.ENCHANTMENT)` -> VarInt id).
        "enchantments" | "stored_enchantments" => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("enchantments count {n}")));
            }
            let mut entries = Vec::with_capacity(n as usize);
            for _ in 0..n {
                entries.push((r.varint()?, r.varint()?));
            }
            Component::Enchantments(entries)
        }
        "potion_contents" => {
            let potion = r.optional(|r| r.varint())?;
            let color = r.optional(|r| r.i32())?;
            let n = r.varint()?;
            for _ in 0..n {
                r.varint()?; // MobEffect holder
                read_effect_details(r, 0)?;
            }
            let name = r.optional(|r| r.string())?;
            Component::Potion {
                potion,
                color,
                effects: n as usize,
                name,
            }
        }
        // `world/item/component/WritableBookContent.java:22`:
        // List<Filterable<String>> (max 100).
        "writable_book_content" => {
            let n = r.varint()?;
            if !(0..=100).contains(&n) {
                return Err(DecodeError(format!("writable_book_content page count {n}")));
            }
            let mut pages = Vec::with_capacity(n as usize);
            for _ in 0..n {
                pages.push(r.string()?);
                r.optional(|r| r.string())?;
            }
            Component::WritableBook(pages)
        }
        // `world/item/component/WrittenBookContent.java:48`: Filterable<String
        // (max 32)> title, STRING_UTF8 author, VAR_INT generation,
        // list of Filterable<Component> pages, BOOL resolved.
        // `server/network/Filterable.java:22-24`: raw value, then Optional.
        "written_book_content" => {
            let title = r.string()?;
            let filtered_title = r.optional(|r| r.string())?.is_some();
            let author = r.string()?;
            let generation = r.varint()?;
            let n = r.varint()?;
            if !(0..=1024).contains(&n) {
                return Err(DecodeError(format!("written_book_content page count {n}")));
            }
            let mut pages = Vec::with_capacity(n as usize);
            for _ in 0..n {
                pages.push(r.text()?);
                r.optional(|r| r.text())?;
            }
            let resolved = r.bool()?;
            Component::WrittenBook {
                title,
                filtered_title,
                author,
                generation,
                pages,
                resolved,
            }
        }
        // `world/item/component/FireworkExplosion.java:32`.
        "firework_explosion" => Component::FireworkExplosion(read_firework_explosion(r)?),
        // `world/item/component/Fireworks.java:25`: VarInt flight_duration, List<FireworkExplosion>.
        "fireworks" => {
            let flight_duration = r.varint()?;
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("fireworks explosion count {n}")));
            }
            let mut explosions = Vec::with_capacity(n as usize);
            for _ in 0..n {
                explosions.push(read_firework_explosion(r)?);
            }
            Component::Fireworks {
                flight_duration,
                explosions,
            }
        }
        // `world/level/block/entity/BannerPatternLayers.java:31,50` + `BannerPattern.java:18,20`.
        "banner_patterns" => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("banner_patterns count {n}")));
            }
            let mut layers = Vec::with_capacity(n as usize);
            for _ in 0..n {
                let holder = r.varint()?;
                let pat = if holder == 0 {
                    let asset = r.identifier()?;
                    let _translation = r.string()?;
                    asset
                } else {
                    format!("#{}", holder - 1)
                };
                let color = r.varint()?;
                layers.push((pat, color));
            }
            Component::BannerPatterns(layers)
        }
        // `world/item/equipment/trim/ArmorTrim.java:24`, `TrimMaterial.java:20,22`, `TrimPattern.java:21,23`.
        "trim" => {
            let mat_h = r.varint()?;
            let material = if mat_h == 0 {
                let palette = r.identifier()?;
                let _desc = r.text()?;
                palette
            } else {
                format!("#{}", mat_h - 1)
            };
            let pat_h = r.varint()?;
            let pattern = if pat_h == 0 {
                let asset = r.identifier()?;
                let _desc = r.text()?;
                let _decal = r.bool()?;
                asset
            } else {
                format!("#{}", pat_h - 1)
            };
            Component::Trim { material, pattern }
        }
        // `world/item/component/ItemContainerContents.java:31`: List<Optional<ItemStackTemplate>> (max 256).
        "container" => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("container items count {n}")));
            }
            let mut items = Vec::with_capacity(n as usize);
            for _ in 0..n {
                items.push(r.optional(|r| read_stack_template(r, depth + 1))?);
            }
            Component::Container(items)
        }
        // `world/item/component/BundleContents.java:38`: List<ItemStackTemplate>.
        "bundle_contents" => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("bundle_contents items count {n}")));
            }
            let mut items = Vec::with_capacity(n as usize);
            for _ in 0..n {
                items.push(read_stack_template(r, depth + 1)?);
            }
            Component::Bundle(items)
        }
        "charged_projectiles" => {
            let count = r.varint()?;
            if !(0..=1024).contains(&count) {
                return Err(DecodeError(format!("charged projectiles count {count}")));
            }
            let items = (0..count)
                .map(|_| read_stack_template(r, depth + 1))
                .collect::<R<Vec<_>>>()?;
            Component::ChargedProjectiles(items)
        }
        // `world/item/component/Weapon.java:16`.
        "weapon" => Component::Weapon {
            damage_per_attack: r.varint()?,
            disable_blocking_seconds: r.f32()?,
        },
        // `world/item/component/BlocksAttacks.java:35,103,116`.
        "blocks_attacks" => {
            let block_delay_seconds = r.f32()?;
            let disable_cooldown_scale = r.f32()?;
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!(
                    "blocks_attacks damage_reductions count {n}"
                )));
            }
            let mut damage_reductions = Vec::with_capacity(n as usize);
            for _ in 0..n {
                damage_reductions.push(DamageReductionData {
                    horizontal_blocking_angle: r.f32()?,
                    types: r.optional(read_holder_set)?,
                    base: r.f32()?,
                    factor: r.f32()?,
                });
            }
            let item_damage = (r.f32()?, r.f32()?, r.f32()?);
            let bypassed_by = r.optional(read_holder_set)?;
            let block_sound = r.optional(read_sound_ref)?;
            let disable_sound = r.optional(read_sound_ref)?;
            Component::BlocksAttacks(BlocksAttacksData {
                block_delay_seconds,
                disable_cooldown_scale,
                damage_reductions,
                item_damage,
                bypassed_by,
                block_sound,
                disable_sound,
            })
        }
        // `core/component/DataComponents.java` MINIMUM_ATTACK_CHARGE: `ByteBufCodecs.FLOAT`.
        "minimum_attack_charge" => Component::Float(r.f32()?),
        // `world/item/component/ItemAttributeModifiers.java:41,161,177,283`.
        "attribute_modifiers" => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("attribute_modifiers count {n}")));
            }
            let mut entries = Vec::with_capacity(n as usize);
            for _ in 0..n {
                let attribute = r.varint()?;
                let id = r.identifier()?;
                let amount = r.f64()?;
                let operation = r.varint()?;
                let slot = r.varint()?;
                let display = r.varint()?;
                if display == 2 {
                    r.text()?;
                } else if !(0..=1).contains(&display) {
                    return Err(DecodeError(format!(
                        "attribute_modifiers display type {display}"
                    )));
                }
                entries.push(AttributeModifierEntry {
                    attribute,
                    id,
                    amount,
                    operation,
                    slot,
                    display,
                });
            }
            Component::AttributeModifiers(entries)
        }
        // `world/item/component/DamageResistant.java:19`.
        "damage_resistant" => Component::DamageResistant(read_holder_set(r)?),
        // `world/item/component/DeathProtection.java:23`.
        "death_protection" => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("death_protection effects count {n}")));
            }
            Component::DeathProtection(
                (0..n)
                    .map(|_| read_consume_effect(r))
                    .collect::<R<Vec<_>>>()?,
            )
        }
        // `world/item/component/TooltipDisplay.java:20`: BOOL hide_tooltip
        // + `ByteBufCodecs.collection` of `DataComponentType.STREAM_CODEC`
        // ids (VarInt count + VarInt ids each).
        "tooltip_display" => {
            let hide = r.bool()?;
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!(
                    "tooltip_display hidden_components count {n}"
                )));
            }
            let mut hidden = Vec::with_capacity(n as usize);
            for _ in 0..n {
                hidden.push(r.varint()?);
            }
            Component::TooltipDisplay {
                hide_tooltip: hide,
                hidden_components: hidden,
            }
        }
        // `world/item/Rarity.java:20-22`: VAR_INT id.
        "rarity" => Component::Rarity(r.varint()?),
        // `world/item/component/ItemLore.java:26`: list(256) of
        // ComponentSerialization (the harness models it as NBT — `r.text()`).
        "lore" => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("lore line count {n}")));
            }
            let mut lines = Vec::with_capacity(n as usize);
            for _ in 0..n {
                lines.push(r.text()?);
            }
            Component::Lore(lines)
        }
        // `world/item/component/UseEffects.java:15`: BOOL, BOOL, FLOAT.
        "use_effects" => Component::UseEffects {
            can_sprint: r.bool()?,
            interact_vibrations: r.bool()?,
            speed_multiplier: r.f32()?,
        },
        // `core/component/DataComponents.java:366-368`: SoundEvent holder.
        "break_sound" => Component::BreakSound(read_sound_ref(r)?),
        // `world/item/component/SwingAnimation.java:17` (attack_animation,
        // interact_animation — DataComponents.java:237-242).
        "attack_animation" | "interact_animation" => {
            let animation_type = r.varint()?;
            let duration = r.varint()?;
            Component::SwingAnimation {
                animation_type,
                duration,
            }
        }
        // `world/item/component/SuspiciousStewEffects.java:30,70`:
        // `ByteBufCodecs.list()` of `(MobEffect.STREAM_CODEC, VAR_INT)`.
        "suspicious_stew_effects" => {
            let n = r.varint()?;
            if !(0..=256).contains(&n) {
                return Err(DecodeError(format!("suspicious_stew_effects count {n}")));
            }
            let mut effects = Vec::with_capacity(n as usize);
            for _ in 0..n {
                effects.push((r.varint()?, r.varint()?));
            }
            Component::SuspiciousStewEffects(effects)
        }
        // `world/item/component/InstrumentComponent.java:20`,
        // `world/item/Instrument.java:21-23`: `ByteBufCodecs.holder`.
        "instrument" => {
            let id_plus_1 = r.varint()?;
            if id_plus_1 < 0 {
                return Err(DecodeError(format!("negative instrument id {id_plus_1}")));
            }
            if id_plus_1 == 0 {
                Component::Instrument(InstrumentRef::Inline {
                    sound: read_sound_ref(r)?,
                    use_duration: r.f32()?,
                    range: r.f32()?,
                    durability_damage: r.varint()?,
                    description: r.text()?,
                })
            } else {
                Component::Instrument(InstrumentRef::Registry(id_plus_1 - 1))
            }
        }
        other => {
            return Err(DecodeError(format!(
                "harness has no codec for data component {other} ({ty})"
            )));
        }
    })
}
/// `MobEffectInstance.Details.STREAM_CODEC` (recursive hidden effect).
fn read_effect_details(r: &mut Rd<'_>, depth: usize) -> R<()> {
    if depth > 16 {
        return Err(DecodeError("effect details too deep".into()));
    }
    r.varint()?;
    r.varint()?;
    r.bool()?;
    r.bool()?;
    r.bool()?;
    if r.bool()? {
        read_effect_details(r, depth + 1)?;
    }
    Ok(())
}
pub fn read_stack(r: &mut Rd<'_>) -> R<Stack> {
    let count = r.varint()?;
    if count <= 0 {
        return Ok(Stack::empty());
    }
    let item = r.varint()?;
    let added = r.varint()?;
    let removed = r.varint()?;
    let mut s = Stack {
        count,
        item,
        ..Default::default()
    };
    for _ in 0..added {
        let ty = r.varint()?;
        let v = read_component(r, ty, 0)?;
        s.components.push((ty, v));
    }
    for _ in 0..removed {
        s.removed.push(r.varint()?);
    }
    Ok(s)
}

/// Particle options per `core/particles/ParticleTypes.java` registration.
#[derive(Debug, Clone, PartialEq)]
pub struct Particle {
    pub kind: i32,
    pub block_state: Option<i32>,
    pub item: Option<Stack>,
    pub data: Vec<u8>,
}
impl Particle {
    pub fn name(&self) -> &'static str {
        vanilla::PARTICLE_TYPES
            .get(self.kind as usize)
            .copied()
            .unwrap_or("?")
    }
    /// Typed options of a `minecraft:vibration` particle (`None` for any
    /// other particle type).
    pub fn vibration(&self) -> Option<Vibration> {
        if self.name() != "vibration" {
            return None;
        }
        let mut r = Rd::new(&self.data);
        let v = read_vibration(&mut r).ok()?;
        r.finish().ok()?;
        Some(v)
    }
}

/// `world/level/gameevent/PositionSource.java` `STREAM_CODEC`:
/// `ByteBufCodecs.registry(POSITION_SOURCE_TYPE)` (VarInt built-in registry
/// id) dispatching to the type's stream codec.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PositionSource {
    /// `BlockPositionSource.STREAM_CODEC`: `BlockPos.STREAM_CODEC` (packed long).
    Block([i32; 3]),
    /// `EntityPositionSource.STREAM_CODEC`: VarInt entity id, FLOAT yOffset.
    Entity { id: i32, y_offset: f32 },
}
/// Registry ids of `BuiltInRegistries.POSITION_SOURCE_TYPE`: registration
/// order in `world/level/gameevent/PositionSourceType.java` (`BLOCK` is
/// registered before `ENTITY`).
pub const POSITION_SOURCE_BLOCK: i32 = 0;
pub const POSITION_SOURCE_ENTITY: i32 = 1;

/// `core/particles/VibrationParticleOption.java` `STREAM_CODEC`:
/// `PositionSource.STREAM_CODEC` destination, then VarInt `arrivalInTicks`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Vibration {
    pub destination: PositionSource,
    pub arrival_ticks: i32,
}
pub fn read_position_source(r: &mut Rd<'_>) -> R<PositionSource> {
    Ok(match r.varint()? {
        POSITION_SOURCE_BLOCK => PositionSource::Block(r.block_pos()?),
        POSITION_SOURCE_ENTITY => PositionSource::Entity {
            id: r.varint()?,
            y_offset: r.f32()?,
        },
        other => return Err(DecodeError(format!("unknown position source type {other}"))),
    })
}
pub fn read_vibration(r: &mut Rd<'_>) -> R<Vibration> {
    Ok(Vibration {
        destination: read_position_source(r)?,
        arrival_ticks: r.varint()?,
    })
}
/// core/particles/TrailParticleOption.java:16. Vec3.STREAM_CODEC
/// (world/phys/Vec3.java:27-37) uses three doubles, not LpVec3.
pub fn read_trail(r: &mut Rd<'_>) -> R<([f64; 3], i32, i32)> {
    Ok((r.vec3()?, r.i32()?, r.varint()?))
}

pub fn read_particle(r: &mut Rd<'_>) -> R<Particle> {
    let kind = r.varint()?;
    let name = vanilla::PARTICLE_TYPES
        .get(kind as usize)
        .copied()
        .unwrap_or("?");
    let mut p = Particle {
        kind,
        block_state: None,
        item: None,
        data: Vec::new(),
    };
    match name {
        "block" | "block_marker" | "falling_dust" | "dust_pillar" | "block_crumble" => {
            p.block_state = Some(r.varint()?)
        }
        "item" => p.item = Some(read_stack(r)?),
        "dust" => p.data = r.take(8)?.to_vec(), // INT color, FLOAT scale
        "dust_color_transition" => p.data = r.take(12)?.to_vec(), // INT, INT, FLOAT
        "entity_effect" | "tinted_leaves" | "flash" => p.data = r.take(4)?.to_vec(), // INT argb
        "effect" | "instant_effect" => p.data = r.take(8)?.to_vec(), // INT color, FLOAT power
        "dragon_breath" | "sculk_charge" => p.data = r.take(4)?.to_vec(), // FLOAT
        "shriek" => {
            r.varint()?;
        }
        "vibration" => {
            // Raw option bytes are kept in `data`; `Particle::vibration` types them.
            let start = r.peek_rest();
            read_vibration(r)?;
            p.data = start[..start.len() - r.remaining()].to_vec();
        }
        "trail" => {
            let start = r.peek_rest();
            read_trail(r)?;
            p.data = start[..start.len() - r.remaining()].to_vec();
        }
        "geyser" | "geyser_base" | "geyser_poof" | "geyser_plume" => {
            return Err(DecodeError(format!(
                "harness has no codec for particle options {name}"
            )));
        }
        _ => {} // SimpleParticleType: unit codec
    }
    Ok(p)
}

#[derive(Debug, Clone, PartialEq)]
pub enum MetaValue {
    Byte(i8),
    Int(i32),
    Long(i64),
    Float(f32),
    String(String),
    Text(Text),
    OptText(Option<Text>),
    Stack(Stack),
    Bool(bool),
    Particle(Particle),
    Particles(Vec<Particle>),
    Rotations([f32; 3]),
    Pos([i32; 3]),
    OptPos(Option<[i32; 3]>),
    Direction(i32),
    OptUuid(Option<[u8; 16]>),
    BlockState(i32),
    OptBlockState(i32),
    Pose(i32),
    OptUnsignedInt(i32),
    Holder(i32),
    Vec3f([f32; 3]),
    Quat([f32; 4]),
}
fn read_meta(r: &mut Rd<'_>, serializer: i32) -> R<MetaValue> {
    let name = vanilla::ENTITY_DATA_SERIALIZERS
        .get(serializer as usize)
        .copied()
        .unwrap_or("?");
    Ok(match name {
        "BYTE" => MetaValue::Byte(r.i8()?),
        "INT" => MetaValue::Int(r.varint()?),
        "LONG" => MetaValue::Long(r.varlong()?),
        "FLOAT" => MetaValue::Float(r.f32()?),
        "STRING" => MetaValue::String(r.string()?),
        "COMPONENT" => MetaValue::Text(r.text()?),
        "OPTIONAL_COMPONENT" => MetaValue::OptText(r.optional(|r| r.text())?),
        "ITEM_STACK" => MetaValue::Stack(read_stack(r)?),
        "BOOLEAN" => MetaValue::Bool(r.bool()?),
        "PARTICLE" => MetaValue::Particle(read_particle(r)?),
        // EntityDataSerializers.PARTICLES uses ParticleTypes.STREAM_CODEC with ByteBufCodecs.list.
        "PARTICLES" => {
            let count = r.varint()?;
            if count < 0 {
                return Err(DecodeError(format!(
                    "negative metadata particle count {count}"
                )));
            }
            MetaValue::Particles((0..count).map(|_| read_particle(r)).collect::<R<_>>()?)
        }
        "ROTATIONS" => MetaValue::Rotations([r.f32()?, r.f32()?, r.f32()?]),
        "BLOCK_POS" => MetaValue::Pos(r.block_pos()?),
        "OPTIONAL_BLOCK_POS" => MetaValue::OptPos(r.optional(|r| r.block_pos())?),
        "DIRECTION" => MetaValue::Direction(r.varint()?),
        "OPTIONAL_LIVING_ENTITY_REFERENCE" => MetaValue::OptUuid(r.optional(|r| r.uuid())?),
        "BLOCK_STATE" => MetaValue::BlockState(r.varint()?),
        "OPTIONAL_BLOCK_STATE" => MetaValue::OptBlockState(r.varint()?),
        "POSE" => MetaValue::Pose(r.varint()?),
        "OPTIONAL_UNSIGNED_INT" => MetaValue::OptUnsignedInt(r.varint()?),
        // `Sniffer.State.STREAM_CODEC` (`Sniffer.java:481`),
        // `Armadillo.ArmadilloState.STREAM_CODEC` (`Armadillo.java:433`),
        // `DyeColor.STREAM_CODEC` (`DyeColor.java:45`): `ByteBufCodecs.idMapper` VarInt.
        "SNIFFER_STATE" | "ARMADILLO_STATE" | "DYE_COLOR" => MetaValue::Int(r.varint()?),
        // remn slice (edge_tax_remn; disclosed harness patch — parent
        // adjudicates at integration): `HumanoidArm.STREAM_CODEC`
        // (`world/entity/HumanoidArm.java:18`: `ByteBufCodecs.idMapper` on the
        // enum id, LEFT=0/RIGHT=1) — VarInt. Needed by the mannequin
        // MAIN_HAND idx-15 rows (`Avatar.java:24`).
        "HUMANOID_ARM" => MetaValue::Int(r.varint()?),
        // remn slice: `ResolvableProfile.STREAM_CODEC`
        // (`world/item/component/ResolvableProfile.java:33`):
        // `either(GAME_PROFILE, Partial.STREAM_CODEC)` (`ByteBufCodecs.java:601-609`:
        // bool true = left/full profile) then `PlayerSkin.Patch.STREAM_CODEC`
        // (`world/entity/player/PlayerSkin.java:28`: four optionals — body/
        // elytra/cape ResourceTexture = Identifier strings, model varint).
        // GAME_PROFILE (`ByteBufCodecs.java:265`): UUID + PLAYER_NAME +
        // property map (count + name/value/nullable-signature); Partial
        // (`ResolvableProfile.java:223`): optional name/id/properties. The
        // profile CONTENT is not asserted by any remn row — only that a
        // non-default idx-17 paired — so this arm consumes the exact layout
        // and exposes a canonical marker string.
        "RESOLVABLE_PROFILE" => {
            let full = r.bool()?;
            let mut marker = String::new();
            if full {
                let _uuid = r.uuid()?;
                let name = r.string()?;
                marker = format!("full:{name}");
                let count = r.varint()?;
                for _ in 0..count.max(0) {
                    let _n = r.string()?;
                    let _v = r.string()?;
                    if r.bool()? {
                        let _sig = r.string()?;
                    }
                }
            } else {
                let name = if r.bool()? { Some(r.string()?) } else { None };
                let has_id = r.bool()?;
                if has_id {
                    let _id = r.uuid()?;
                }
                if r.bool()? {
                    let count = r.varint()?;
                    for _ in 0..count.max(0) {
                        let _n = r.string()?;
                        let _v = r.string()?;
                        if r.bool()? {
                            let _sig = r.string()?;
                        }
                    }
                }
                marker = match name {
                    Some(n) => format!("partial:{n}"),
                    None if has_id => "partial-id".to_string(),
                    None => "partial-empty".to_string(),
                };
            }
            // PlayerSkin.Patch: body/cape/elytra ResourceTexture optionals +
            // model optional (varint).
            for _ in 0..3 {
                if r.bool()? {
                    let _tex = r.string()?;
                }
            }
            if r.bool()? {
                let _model = r.varint()?;
            }
            MetaValue::String(marker)
        }
        // `EntityDataSerializers.java:130-131`, `ByteBufCodecs.java:202-219`,
        // `FriendlyByteBuf.java:370,388`: 3x f32 / 4x f32 BE.
        "VECTOR3" => MetaValue::Vec3f([r.f32()?, r.f32()?, r.f32()?]),
        "QUATERNION" => MetaValue::Quat([r.f32()?, r.f32()?, r.f32()?, r.f32()?]),
        n if n.ends_with("_VARIANT") => MetaValue::Holder(r.varint()?),
        // `VillagerData.STREAM_CODEC` (`world/entity/npc/villager/
        // VillagerData.java:34`): `ByteBufCodecs.holderRegistry(VILLAGER_TYPE)`
        // + `holderRegistry(VILLAGER_PROFESSION)` (each one VarInt registry id,
        // `network/codec/ByteBufCodecs.java:720-722`; same single-VarInt shape
        // as the `*_VARIANT` holders above) + VAR_INT level. Exposes the level
        // as Int; the type/profession ids are consumed only. Needed by
        // `entities::edge_npc_villager_trade_*` (villagers summoned with
        // explicit `VillagerData` NBT pair a non-default VILLAGER_DATA value).
        "VILLAGER_DATA" => {
            let _type = r.varint()?;
            let _profession = r.varint()?;
            MetaValue::Int(r.varint()?)
        }
        other => {
            return Err(DecodeError(format!(
                "harness has no codec for entity data {other}"
            )));
        }
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct AttributeSnapshot {
    pub attribute: i32,
    pub base: f64,
    pub modifiers: Vec<(String, f64, i32)>,
}

/// Decoded chunk sections (one 4096-entry vector of global block-state IDs
/// per section of the level: 24 in the overworld, 16 in the nether / end). Debug output
/// is summarised (distinct states per non-air section), because printing
/// the raw data made every failure diagnostic about 1 MB.
#[derive(Clone, PartialEq)]
pub struct Sections(pub Vec<Vec<u32>>);
impl std::fmt::Debug for Sections {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = Vec::new();
        for (i, sec) in self.0.iter().enumerate() {
            let mut states: Vec<u32> = sec.iter().copied().filter(|&v| v != 0).collect();
            if states.is_empty() {
                continue;
            }
            states.sort_unstable();
            states.dedup();
            let shown: Vec<String> = states
                .iter()
                .take(6)
                .map(|&v| vanilla::describe_state(v as i32))
                .collect();
            parts.push(format!(
                "s{i}:{}{}",
                shown.join("|"),
                if states.len() > 6 {
                    format!("|+{}", states.len() - 6)
                } else {
                    String::new()
                }
            ));
        }
        write!(
            f,
            "Sections[{} sections; {}]",
            self.0.len(),
            parts.join(" ")
        )
    }
}

/// Decoded clientbound Play packets. Unlisted IDs are kept as `Other`.
#[derive(Debug, Clone, PartialEq)]
pub enum Cb {
    Login {
        entity: i32,
        hardcore: bool,
        dimensions: Vec<String>,
        max_players: i32,
        view: i32,
        sim: i32,
        reduced_debug: bool,
        death_screen: bool,
        limited_crafting: bool,
        dim_type: i32,
        dimension: String,
        seed: i64,
        game_mode: i8,
        prev_game_mode: i8,
        debug: bool,
        flat: bool,
        death_loc: bool,
        portal_cooldown: i32,
        sea_level: i32,
        enforces_secure_chat: bool,
    },
    AddEntity {
        id: i32,
        uuid: [u8; 16],
        kind: i32,
        pos: [f64; 3],
        vel: [f64; 3],
        pitch: i8,
        yaw: i8,
        head_yaw: i8,
        data: i32,
    },
    Animate {
        id: i32,
        action: u8,
    },
    BlockChangedAck {
        sequence: i32,
    },
    BlockDestruction {
        id: i32,
        pos: [i32; 3],
        progress: i8,
    },
    BlockEvent {
        pos: [i32; 3],
        b0: u8,
        b1: u8,
        block: i32,
    },
    BlockUpdate {
        pos: [i32; 3],
        state: i32,
    },
    ChunkBatchFinished {
        size: i32,
    },
    ChunkBatchStart,
    Chunk {
        x: i32,
        z: i32,
        sections: Sections,
    },
    ContainerClose {
        window: i32,
    },
    ContainerContent {
        window: i32,
        state: i32,
        items: Vec<Stack>,
        carried: Stack,
    },
    ContainerData {
        window: i32,
        prop: i16,
        value: i16,
    },
    ContainerSlot {
        window: i32,
        state: i32,
        slot: i16,
        item: Stack,
    },
    Cooldown {
        group: String,
        ticks: i32,
    },
    DamageEvent {
        id: i32,
        source_type: i32,
        cause: i32,
        direct: i32,
        pos: Option<[f64; 3]>,
    },
    Disconnect {
        reason: Text,
    },
    EntityEvent {
        id: i32,
        event: i8,
    },
    EntityPositionSync {
        id: i32,
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    Explode {
        center: [f64; 3],
        radius: f32,
        blocks: i32,
        knockback: Option<[f64; 3]>,
        particle: Particle,
    },
    ForgetChunk {
        x: i32,
        z: i32,
    },
    GameEvent {
        event: u8,
        param: f32,
    },
    HurtAnimation {
        id: i32,
        yaw: f32,
    },
    KeepAlive {
        id: i64,
    },
    LevelEvent {
        kind: i32,
        pos: [i32; 3],
        data: i32,
        global: bool,
    },
    Particles {
        particle: Particle,
        long_distance: bool,
        always: bool,
        pos: [f64; 3],
        dist: [f32; 3],
        speed: [f32; 3],
        count: i32,
        randomization: i32,
    },
    MoveEntity {
        id: i32,
        delta: Option<[i16; 3]>,
        rot: Option<(i8, i8)>,
        on_ground: bool,
    },
    OpenScreen {
        window: i32,
        menu: i32,
        title: Text,
    },
    PlayerAbilities {
        flags: u8,
        fly_speed: f32,
        walk_speed: f32,
    },
    PlayerCombatKill {
        id: i32,
        message: Text,
    },
    PlayerPosition {
        teleport: i32,
        pos: [f64; 3],
        vel: [f64; 3],
        yaw: f32,
        pitch: f32,
        relatives: i32,
    },
    RemoveEntities {
        ids: Vec<i32>,
    },
    RemoveMobEffect {
        id: i32,
        effect: i32,
    },
    Respawn {
        dim_type: i32,
        dimension: String,
        game_mode: i8,
        prev_game_mode: i8,
        keep: i8,
    },
    RotateHead {
        id: i32,
        yaw: i8,
    },
    CursorItem {
        item: Stack,
    },
    DefaultSpawn {
        raw: Vec<u8>,
    },
    EntityData {
        id: i32,
        values: Vec<(u8, MetaValue)>,
    },
    EntityMotion {
        id: i32,
        vel: [f64; 3],
    },
    Equipment {
        id: i32,
        slots: Vec<(u8, Stack)>,
    },
    Experience {
        progress: f32,
        level: i32,
        total: i32,
    },
    Health {
        health: f32,
        food: i32,
        saturation: f32,
    },
    HeldSlot {
        slot: i32,
    },
    PlayerInventory {
        slot: i32,
        item: Stack,
    },
    ResetScore {
        owner: String,
        objective: Option<String>,
    },
    SetActionBarText {
        text: Text,
    },
    MountScreenOpen {
        container_id: i32,
        columns: i32,
        entity_id: i32,
    },
    SetDisplayObjective {
        slot: i32,
        name: String,
    },
    SetObjective {
        name: String,
        method: i8,
        display: Option<Text>,
        render_type: Option<i32>,
    },
    SetScore {
        owner: String,
        objective: String,
        score: i32,
    },
    SetSubtitleText {
        text: Text,
    },
    SetTime {
        game_time: i64,
        clocks: Vec<(i32, i64, f32, f32)>,
    },
    SetTitleText {
        text: Text,
    },
    SetTitlesAnimation {
        fade_in: i32,
        stay: i32,
        fade_out: i32,
    },
    ClearTitles {
        reset_times: bool,
    },
    BossEvent {
        id: [u8; 16],
        op: i32,
        name: Option<Text>,
        progress: Option<f32>,
        color: Option<i32>,
        overlay: Option<i32>,
        flags: Option<u8>,
    },
    Sound {
        sound: i32,
        inline: Option<String>,
        source: i32,
        pos: [i32; 3],
        volume: f32,
        pitch: f32,
        seed: i64,
    },
    SoundEntity {
        sound: i32,
        inline: Option<String>,
        source: i32,
        id: i32,
        volume: f32,
        pitch: f32,
        seed: i64,
    },
    SystemChat {
        text: Text,
        overlay: bool,
    },
    TakeItem {
        item: i32,
        collector: i32,
        amount: i32,
    },
    TeleportEntity {
        id: i32,
        pos: [f64; 3],
        vel: [f64; 3],
        yaw: f32,
        pitch: f32,
        relatives: i32,
        on_ground: bool,
    },
    UpdateAttributes {
        id: i32,
        values: Vec<AttributeSnapshot>,
    },
    UpdateMobEffect {
        id: i32,
        effect: i32,
        amplifier: i32,
        duration: i32,
        flags: u8,
    },
    ChunkCacheCenter {
        x: i32,
        z: i32,
    },
    /// Expanded to absolute (pos, state) pairs.
    SectionBlocks {
        updates: Vec<([i32; 3], i32)>,
    },
    Other {
        id: i32,
        len: usize,
    },
}

fn read_number_format(r: &mut Rd<'_>) -> R<()> {
    // `NumberFormatTypes.OPTIONAL_STREAM_CODEC`: bool; if true, VarInt type
    // (0 blank, 1 styled(Style NBT), 2 fixed(Component)).
    if r.bool()? {
        match r.varint()? {
            0 => {}
            1 => {
                r.nbt()?;
            }
            2 => {
                r.text()?;
            }
            other => return Err(DecodeError(format!("unknown number format type {other}"))),
        }
    }
    Ok(())
}

fn holder_sound(r: &mut Rd<'_>) -> R<(i32, Option<String>)> {
    // `ByteBufCodecs.holder(SOUND_EVENT, DIRECT)`: VarInt id+1, or 0 then
    // inline identifier + optional fixed range.
    let v = r.varint()?;
    if v == 0 {
        let name = r.identifier()?;
        r.optional(|r| r.f32())?;
        Ok((-1, Some(name)))
    } else {
        Ok((v - 1, None))
    }
}

/// Decodes a Play packet for a client in the overworld. Use
/// [`decode_with`] when the client's dimension is known.
pub fn decode(id: i32, r: &mut Rd<'_>) -> R<Cb> {
    decode_with(id, r, ChunkLayout::OVERWORLD)
}

/// Vertical layout of the client's current level, which
/// `ClientboundLevelChunkWithLightPacket` depends on: the section buffer
/// holds one `LevelChunkSection` per section of the level
/// (`ClientboundLevelChunkPacketData.extractChunkData` over
/// `ChunkAccess.sections`, sized `LevelHeightAccessor.getSectionsCount`).
/// Values come from the `dimension_type` registry entry (`min_y`, `height`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkLayout {
    pub min_y: i32,
    pub height: i32,
}
impl Default for ChunkLayout {
    fn default() -> Self {
        Self::OVERWORLD
    }
}
impl ChunkLayout {
    /// `data/minecraft/dimension_type/overworld.json` (also `overworld_caves.json`).
    pub const OVERWORLD: Self = Self {
        min_y: vanilla::OVERWORLD_MIN_Y,
        height: vanilla::OVERWORLD_HEIGHT,
    };
    /// `data/minecraft/dimension_type/the_nether.json`: min_y 0, height 256.
    pub const THE_NETHER: Self = Self {
        min_y: 0,
        height: 256,
    };
    /// `data/minecraft/dimension_type/the_end.json`: min_y 0, height 256.
    pub const THE_END: Self = Self {
        min_y: 0,
        height: 256,
    };

    /// Built-in vanilla 26.3 dimension types (`unz/data/minecraft/dimension_type/*.json`),
    /// which a client that shares the `minecraft:core` pack uses when the
    /// server omits the entry's data (`RegistrySynchronization`, known packs).
    pub fn vanilla(dimension_type: &str) -> Option<Self> {
        match dimension_type {
            "minecraft:overworld" | "minecraft:overworld_caves" => Some(Self::OVERWORLD),
            "minecraft:the_nether" => Some(Self::THE_NETHER),
            "minecraft:the_end" => Some(Self::THE_END),
            _ => None,
        }
    }
    /// `min_y` / `height` of a synchronised `dimension_type` entry
    /// (`DimensionType.DIRECT_CODEC` field names).
    pub fn from_nbt(entry: &Nbt) -> Option<Self> {
        let int = |k: &str| match entry.get(k)? {
            Nbt::Int(v) => Some(*v),
            _ => None,
        };
        Some(Self {
            min_y: int("min_y")?,
            height: int("height")?,
        })
    }
    /// `SectionPos.blockToSectionCoord` (`y >> 4`).
    fn section_coord(y: i32) -> i32 {
        y >> 4
    }
    /// `LevelHeightAccessor.getSectionsCount`: `getMaxSectionY - getMinSectionY + 1`
    /// with `getMaxY = minY + height - 1`.
    pub fn sections(self) -> usize {
        (Self::section_coord(self.min_y + self.height - 1) - Self::section_coord(self.min_y) + 1)
            .max(0) as usize
    }
    /// `LevelHeightAccessor.getSectionIndex`, or `None` outside the level.
    pub fn section_index(self, y: i32) -> Option<usize> {
        let i = Self::section_coord(y) - Self::section_coord(self.min_y);
        (0..self.sections() as i32)
            .contains(&i)
            .then_some(i as usize)
    }
}

/// Decodes a Play packet for a client whose current level has `layout`.
pub fn decode_with(id: i32, r: &mut Rd<'_>, layout: ChunkLayout) -> R<Cb> {
    let p = match id {
        cb::LOGIN => Cb::Login {
            entity: r.i32()?,
            hardcore: r.bool()?,
            dimensions: {
                let n = r.varint()?;
                (0..n).map(|_| r.identifier()).collect::<R<_>>()?
            },
            max_players: r.varint()?,
            view: r.varint()?,
            sim: r.varint()?,
            reduced_debug: r.bool()?,
            death_screen: r.bool()?,
            limited_crafting: r.bool()?,
            dim_type: r.varint()?,
            dimension: r.identifier()?,
            seed: r.i64()?,
            // GameType.STREAM_CODEC is an idMapper (VarInt); the previous mode
            // is OPTIONAL_VAR_INT (0 = none, else id + 1), decoded to -1/none.
            game_mode: r.varint()? as i8,
            prev_game_mode: (r.varint()? - 1) as i8,
            debug: r.bool()?,
            flat: r.bool()?,
            death_loc: {
                let has = r.bool()?;
                if has {
                    r.identifier()?;
                    r.block_pos()?;
                }
                has
            },
            portal_cooldown: r.varint()?,
            sea_level: r.varint()?,
            enforces_secure_chat: {
                r.bool()?; // onlineMode
                r.bool()?
            },
        },
        cb::ADD_ENTITY => Cb::AddEntity {
            id: r.varint()?,
            uuid: r.uuid()?,
            kind: r.varint()?,
            pos: r.vec3()?,
            vel: r.lp_vec3()?,
            pitch: r.i8()?,
            yaw: r.i8()?,
            head_yaw: r.i8()?,
            data: r.varint()?,
        },
        cb::ANIMATE => Cb::Animate {
            id: r.varint()?,
            action: r.u8()?,
        },
        cb::BLOCK_CHANGED_ACK => Cb::BlockChangedAck {
            sequence: r.varint()?,
        },
        cb::BLOCK_DESTRUCTION => Cb::BlockDestruction {
            id: r.varint()?,
            pos: r.block_pos()?,
            progress: r.i8()?,
        },
        cb::BLOCK_EVENT => Cb::BlockEvent {
            pos: r.block_pos()?,
            b0: r.u8()?,
            b1: r.u8()?,
            block: r.varint()?,
        },
        cb::BLOCK_UPDATE => Cb::BlockUpdate {
            pos: r.block_pos()?,
            state: r.varint()?,
        },
        cb::CHUNK_BATCH_FINISHED => Cb::ChunkBatchFinished { size: r.varint()? },
        cb::CHUNK_BATCH_START => Cb::ChunkBatchStart,
        cb::LEVEL_CHUNK_WITH_LIGHT => {
            let x = r.i32()?;
            let z = r.i32()?;
            // Heightmaps: map<Heightmap.Types VarInt, long[]>.
            let n = r.varint()?;
            for _ in 0..n {
                r.varint()?;
                let len = r.varint()?;
                r.take(len.max(0) as usize * 8)?;
            }
            let len = r.varint()?;
            let data = r.take(len.max(0) as usize)?;
            let mut d = Rd::new(data);
            let mut sections = Vec::new();
            // One section per section of the current level (overworld 24,
            // nether and end 16).
            for _ in 0..layout.sections() {
                d.i16()?; // nonEmptyBlockCount
                d.i16()?; // fluidCount
                sections.push(d.paletted(false)?);
                d.paletted(true)?;
            }
            d.finish()
                .map_err(|e| DecodeError(format!("chunk section buffer: {e}")))?;
            // Block entities and light data are not modelled; consume.
            r.rest();
            Cb::Chunk {
                x,
                z,
                sections: Sections(sections),
            }
        }
        cb::CONTAINER_CLOSE => Cb::ContainerClose {
            window: r.varint()?,
        },
        cb::CONTAINER_SET_CONTENT => {
            let window = r.varint()?;
            let state = r.varint()?;
            let n = r.varint()?;
            let items = (0..n).map(|_| read_stack(r)).collect::<R<_>>()?;
            Cb::ContainerContent {
                window,
                state,
                items,
                carried: read_stack(r)?,
            }
        }
        cb::CONTAINER_SET_DATA => Cb::ContainerData {
            window: r.varint()?,
            prop: r.i16()?,
            value: r.i16()?,
        },
        cb::CONTAINER_SET_SLOT => Cb::ContainerSlot {
            window: r.varint()?,
            state: r.varint()?,
            slot: r.i16()?,
            item: read_stack(r)?,
        },
        cb::COOLDOWN => Cb::Cooldown {
            group: r.identifier()?,
            ticks: r.varint()?,
        },
        cb::DAMAGE_EVENT => Cb::DamageEvent {
            id: r.varint()?,
            source_type: r.varint()?,
            cause: r.varint()? - 1,
            direct: r.varint()? - 1,
            pos: r.optional(|r| r.vec3())?,
        },
        cb::DISCONNECT => Cb::Disconnect { reason: r.text()? },
        cb::ENTITY_EVENT => Cb::EntityEvent {
            id: r.i32()?,
            event: r.i8()?,
        },
        cb::ENTITY_POSITION_SYNC => {
            let id = r.varint()?;
            let kind = r.varint()?;
            let pos = match kind {
                0 => r.vec3()?,
                1 => {
                    let n = r.varint()?;
                    let mut last = [0.0; 3];
                    for _ in 0..n {
                        last = r.vec3()?;
                        r.varint()?;
                    }
                    last
                }
                k => return Err(DecodeError(format!("PositionPath type {k}"))),
            };
            Cb::EntityPositionSync {
                id,
                pos,
                yaw: r.f32()?,
                pitch: r.f32()?,
                on_ground: r.bool()?,
            }
        }
        cb::EXPLODE => {
            let center = r.vec3()?;
            let radius = r.f32()?;
            let blocks = r.i32()?;
            let knockback = r.optional(|r| r.vec3())?;
            let particle = read_particle(r)?;
            r.rest(); // sound holder, weighted block particles, playSound
            Cb::Explode {
                center,
                radius,
                blocks,
                knockback,
                particle,
            }
        }
        cb::FORGET_LEVEL_CHUNK => {
            // `writeChunkPos`: long (x low 32, z high 32).
            let v = r.i64()?;
            Cb::ForgetChunk {
                x: v as i32,
                z: (v >> 32) as i32,
            }
        }
        cb::GAME_EVENT => Cb::GameEvent {
            event: r.u8()?,
            param: r.f32()?,
        },
        cb::HURT_ANIMATION => Cb::HurtAnimation {
            id: r.varint()?,
            yaw: r.f32()?,
        },
        cb::KEEP_ALIVE => Cb::KeepAlive { id: r.i64()? },
        cb::LEVEL_EVENT => Cb::LevelEvent {
            kind: r.i32()?,
            pos: r.block_pos()?,
            data: r.i32()?,
            global: r.bool()?,
        },
        cb::LEVEL_PARTICLES => Cb::Particles {
            particle: read_particle(r)?,
            long_distance: r.bool()?,
            always: r.bool()?,
            pos: r.vec3()?,
            dist: [r.f32()?, r.f32()?, r.f32()?],
            speed: [r.f32()?, r.f32()?, r.f32()?],
            count: r.varint()?,
            randomization: r.varint()?,
        },
        cb::MOVE_ENTITY_POS | cb::MOVE_ENTITY_POS_ROT => {
            let id_ = r.varint()?;
            let props = r.varint()?;
            let steps = (props as u32 >> 1) as i32;
            let delta = if steps <= 0 {
                Some([r.i16()?, r.i16()?, r.i16()?])
            } else {
                let mut sum = [0i16; 3];
                for _ in 0..steps {
                    r.varint()?;
                    for s in &mut sum {
                        *s = s.wrapping_add(r.i16()?);
                    }
                }
                Some(sum)
            };
            let rot = if id == cb::MOVE_ENTITY_POS_ROT {
                Some((r.i8()?, r.i8()?))
            } else {
                None
            };
            Cb::MoveEntity {
                id: id_,
                delta,
                rot,
                on_ground: props & 1 != 0,
            }
        }
        cb::MOVE_ENTITY_ROT => {
            let id_ = r.varint()?;
            let on_ground = r.bool()?;
            Cb::MoveEntity {
                id: id_,
                delta: None,
                rot: Some((r.i8()?, r.i8()?)),
                on_ground,
            }
        }
        cb::OPEN_SCREEN => Cb::OpenScreen {
            window: r.varint()?,
            menu: r.varint()?,
            title: r.text()?,
        },
        cb::MOUNT_SCREEN_OPEN => Cb::MountScreenOpen {
            container_id: r.varint()?,
            columns: r.varint()?,
            entity_id: r.i32()?,
        },
        cb::PLAYER_ABILITIES => Cb::PlayerAbilities {
            flags: r.u8()?,
            fly_speed: r.f32()?,
            walk_speed: r.f32()?,
        },
        cb::PLAYER_COMBAT_KILL => Cb::PlayerCombatKill {
            id: r.varint()?,
            message: r.text()?,
        },
        cb::PLAYER_POSITION => Cb::PlayerPosition {
            teleport: r.varint()?,
            pos: r.vec3()?,
            vel: r.vec3()?,
            yaw: r.f32()?,
            pitch: r.f32()?,
            relatives: r.i32()?,
        },
        cb::REMOVE_ENTITIES => {
            let n = r.varint()?;
            Cb::RemoveEntities {
                ids: (0..n).map(|_| r.varint()).collect::<R<_>>()?,
            }
        }
        cb::REMOVE_MOB_EFFECT => Cb::RemoveMobEffect {
            id: r.varint()?,
            effect: r.varint()?,
        },
        cb::RESPAWN => {
            let dim_type = r.varint()?;
            let dimension = r.identifier()?;
            r.i64()?;
            let game_mode = r.varint()? as i8;
            let prev_game_mode = (r.varint()? - 1) as i8;
            r.bool()?;
            r.bool()?;
            if r.bool()? {
                r.identifier()?;
                r.block_pos()?;
            }
            r.varint()?;
            r.varint()?;
            Cb::Respawn {
                dim_type,
                dimension,
                game_mode,
                prev_game_mode,
                keep: r.i8()?,
            }
        }
        cb::ROTATE_HEAD => Cb::RotateHead {
            id: r.varint()?,
            yaw: r.i8()?,
        },
        cb::SET_CURSOR_ITEM => Cb::CursorItem {
            item: read_stack(r)?,
        },
        cb::SET_DEFAULT_SPAWN_POSITION => Cb::DefaultSpawn {
            raw: r.rest().to_vec(),
        },
        cb::SET_ENTITY_DATA => {
            let id_ = r.varint()?;
            let mut values = Vec::new();
            loop {
                let index = r.u8()?;
                if index == 255 {
                    break;
                }
                let ser = r.varint()?;
                values.push((index, read_meta(r, ser)?));
            }
            Cb::EntityData { id: id_, values }
        }
        cb::SET_ENTITY_MOTION => Cb::EntityMotion {
            id: r.varint()?,
            vel: r.lp_vec3()?,
        },
        cb::SET_EQUIPMENT => {
            let id_ = r.varint()?;
            let mut slots = Vec::new();
            loop {
                let b = r.u8()?;
                slots.push((b & 0x7f, read_stack(r)?));
                if b & 0x80 == 0 {
                    break;
                }
            }
            Cb::Equipment { id: id_, slots }
        }
        cb::SET_EXPERIENCE => Cb::Experience {
            progress: r.f32()?,
            level: r.varint()?,
            total: r.varint()?,
        },
        cb::SET_HEALTH => Cb::Health {
            health: r.f32()?,
            food: r.varint()?,
            saturation: r.f32()?,
        },
        cb::SET_HELD_SLOT => Cb::HeldSlot { slot: r.varint()? },
        cb::SET_PLAYER_INVENTORY => Cb::PlayerInventory {
            slot: r.varint()?,
            item: read_stack(r)?,
        },
        cb::SET_TIME => {
            let game_time = r.i64()?;
            let n = r.varint()?;
            let mut clocks = Vec::new();
            for _ in 0..n {
                // WorldClock holder VarInt; ClockNetworkState: VarLong ticks,
                // FLOAT partial tick, FLOAT rate (see ClockNetworkState).
                clocks.push((r.varint()?, r.varlong()?, r.f32()?, r.f32()?));
            }
            Cb::SetTime { game_time, clocks }
        }
        cb::SOUND => {
            let (sound, inline) = holder_sound(r)?;
            Cb::Sound {
                sound,
                inline,
                source: r.varint()?,
                pos: [r.i32()?, r.i32()?, r.i32()?],
                volume: r.f32()?,
                pitch: r.f32()?,
                seed: r.i64()?,
            }
        }
        cb::SOUND_ENTITY => {
            let (sound, inline) = holder_sound(r)?;
            Cb::SoundEntity {
                sound,
                inline,
                source: r.varint()?,
                id: r.varint()?,
                volume: r.f32()?,
                pitch: r.f32()?,
                seed: r.i64()?,
            }
        }
        cb::SYSTEM_CHAT => Cb::SystemChat {
            text: r.text()?,
            overlay: r.bool()?,
        },
        cb::TAKE_ITEM_ENTITY => Cb::TakeItem {
            item: r.varint()?,
            collector: r.varint()?,
            amount: r.varint()?,
        },
        cb::TELEPORT_ENTITY => Cb::TeleportEntity {
            id: r.varint()?,
            pos: r.vec3()?,
            vel: r.vec3()?,
            yaw: r.f32()?,
            pitch: r.f32()?,
            relatives: r.i32()?,
            on_ground: r.bool()?,
        },
        cb::UPDATE_ATTRIBUTES => {
            let id_ = r.varint()?;
            let n = r.varint()?;
            let mut values = Vec::new();
            for _ in 0..n {
                let attribute = r.varint()?;
                let base = r.f64()?;
                let m = r.varint()?;
                let mut modifiers = Vec::new();
                for _ in 0..m {
                    modifiers.push((r.identifier()?, r.f64()?, r.varint()?));
                }
                values.push(AttributeSnapshot {
                    attribute,
                    base,
                    modifiers,
                });
            }
            Cb::UpdateAttributes { id: id_, values }
        }
        cb::UPDATE_MOB_EFFECT => Cb::UpdateMobEffect {
            id: r.varint()?,
            effect: r.varint()?,
            amplifier: r.varint()?,
            duration: r.varint()?,
            flags: r.u8()?,
        },
        cb::SECTION_BLOCKS_UPDATE => {
            // SectionPos.asLong: x 22 bits @42, z 22 bits @20, y 20 bits @0;
            // entries VarLong(state << 12 | x << 8 | z << 4 | y).
            let v = r.i64()?;
            let (sx, sy, sz) = (
                (v >> 42) as i32,
                ((v << 44) >> 44) as i32,
                ((v << 22) >> 42) as i32,
            );
            let n = r.varint()?;
            let mut updates = Vec::new();
            for _ in 0..n {
                let e = r.varlong()?;
                let local = (e & 0xfff) as i32;
                let pos = [
                    sx * 16 + ((local >> 8) & 15),
                    sy * 16 + (local & 15),
                    sz * 16 + ((local >> 4) & 15),
                ];
                updates.push((pos, (e >> 12) as i32));
            }
            Cb::SectionBlocks { updates }
        }
        cb::SET_CHUNK_CACHE_CENTER => Cb::ChunkCacheCenter {
            x: r.varint()?,
            z: r.varint()?,
        },
        cb::CLEAR_TITLES => Cb::ClearTitles {
            reset_times: r.bool()?,
        },
        cb::SET_TITLE_TEXT => Cb::SetTitleText { text: r.text()? },
        cb::SET_SUBTITLE_TEXT => Cb::SetSubtitleText { text: r.text()? },
        cb::SET_ACTION_BAR_TEXT => Cb::SetActionBarText { text: r.text()? },
        cb::SET_TITLES_ANIMATION => Cb::SetTitlesAnimation {
            fade_in: r.i32()?,
            stay: r.i32()?,
            fade_out: r.i32()?,
        },
        cb::SET_OBJECTIVE => {
            let name = r.string()?;
            let method = r.i8()?;
            let (display, render_type) = if method == 0 || method == 2 {
                let d = r.text()?;
                let rt = r.varint()?;
                read_number_format(r)?;
                (Some(d), Some(rt))
            } else {
                (None, None)
            };
            Cb::SetObjective {
                name,
                method,
                display,
                render_type,
            }
        }
        cb::SET_DISPLAY_OBJECTIVE => Cb::SetDisplayObjective {
            slot: r.varint()?,
            name: r.string()?,
        },
        cb::SET_SCORE => {
            let owner = r.string()?;
            let objective = r.string()?;
            let score = r.varint()?;
            r.optional(|r| r.text())?;
            read_number_format(r)?;
            Cb::SetScore {
                owner,
                objective,
                score,
            }
        }
        cb::RESET_SCORE => Cb::ResetScore {
            owner: r.string()?,
            objective: r.optional(|r| r.string())?,
        },
        cb::BOSS_EVENT => {
            let id = r.uuid()?;
            let op = r.varint()?;
            let (mut name, mut progress, mut color, mut overlay, mut flags) =
                (None, None, None, None, None);
            match op {
                0 => {
                    name = Some(r.text()?);
                    progress = Some(r.f32()?);
                    color = Some(r.varint()?);
                    overlay = Some(r.varint()?);
                    flags = Some(r.u8()?);
                }
                1 => {}
                2 => progress = Some(r.f32()?),
                3 => name = Some(r.text()?),
                4 => {
                    color = Some(r.varint()?);
                    overlay = Some(r.varint()?);
                }
                5 => flags = Some(r.u8()?),
                other => return Err(DecodeError(format!("unknown boss event op {other}"))),
            }
            Cb::BossEvent {
                id,
                op,
                name,
                progress,
                color,
                overlay,
                flags,
            }
        }
        other => {
            let len = r.rest().len();
            return Ok(Cb::Other { id: other, len });
        }
    };
    r.finish()?;
    Ok(p)
}

// ---------------------------------------------------------------------------
// Serverbound encoders (vanilla `Serverbound*Packet` codecs).
// ---------------------------------------------------------------------------
pub mod out {
    use super::*;
    /// `ServerboundAcceptTeleportationPacket`: VarInt id, DOUBLE x/y/z, FLOAT yRot/xRot.
    pub fn accept_teleport(id: i32, pos: [f64; 3], yaw: f32, pitch: f32) -> Vec<u8> {
        let mut w = Wr::packet(sb::ACCEPT_TELEPORTATION);
        w.varint(id)
            .f64(pos[0])
            .f64(pos[1])
            .f64(pos[2])
            .f32(yaw)
            .f32(pitch);
        w.finish()
    }
    pub fn keep_alive(id: i64) -> Vec<u8> {
        Wr::packet(sb::KEEP_ALIVE).i64(id).finish()
    }
    pub fn chunk_batch_received(per_tick: f32) -> Vec<u8> {
        Wr::packet(sb::CHUNK_BATCH_RECEIVED).f32(per_tick).finish()
    }
    pub fn player_loaded() -> Vec<u8> {
        Wr::packet(sb::PLAYER_LOADED).finish()
    }
    pub fn client_tick_end() -> Vec<u8> {
        Wr::packet(sb::CLIENT_TICK_END).finish()
    }
    /// `ServerboundMovePlayerPacket.packFlags`: bit0 onGround, bit1 horizontalCollision.
    fn flags(on_ground: bool, horizontal: bool) -> u8 {
        u8::from(on_ground) | (u8::from(horizontal) << 1)
    }
    pub fn move_pos(pos: [f64; 3], on_ground: bool) -> Vec<u8> {
        move_pos_flags(pos, on_ground, false)
    }
    pub fn move_pos_flags(pos: [f64; 3], on_ground: bool, horizontal: bool) -> Vec<u8> {
        let mut w = Wr::packet(sb::MOVE_PLAYER_POS);
        w.f64(pos[0])
            .f64(pos[1])
            .f64(pos[2])
            .u8(flags(on_ground, horizontal));
        w.finish()
    }
    pub fn move_pos_rot(pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) -> Vec<u8> {
        let mut w = Wr::packet(sb::MOVE_PLAYER_POS_ROT);
        w.f64(pos[0])
            .f64(pos[1])
            .f64(pos[2])
            .f32(yaw)
            .f32(pitch)
            .u8(flags(on_ground, false));
        w.finish()
    }
    pub fn move_rot(yaw: f32, pitch: f32, on_ground: bool) -> Vec<u8> {
        let mut w = Wr::packet(sb::MOVE_PLAYER_ROT);
        w.f32(yaw).f32(pitch).u8(flags(on_ground, false));
        w.finish()
    }
    pub fn move_status(on_ground: bool) -> Vec<u8> {
        Wr::packet(sb::MOVE_PLAYER_STATUS_ONLY)
            .u8(flags(on_ground, false))
            .finish()
    }
    /// `network/protocol/game/ServerboundPlayerActionPacket.java` `Action`.
    /// `FriendlyByteBuf.writeEnum` writes the ordinal as a VarInt.
    pub const START_DESTROY_BLOCK: i32 = 0;
    pub const CHANGE_DESTROY_DIRECTION: i32 = 1;
    pub const ABORT_DESTROY_BLOCK: i32 = 2;
    pub const STOP_DESTROY_BLOCK: i32 = 3;
    pub const DROP_ALL_ITEMS: i32 = 4;
    pub const DROP_ITEM: i32 = 5;
    pub const RELEASE_USE_ITEM: i32 = 6;
    pub const SWAP_ITEM_WITH_OFFHAND: i32 = 7;
    pub const STAB: i32 = 8;
    pub fn player_action(action: i32, pos: [i32; 3], face: u8, sequence: i32) -> Vec<u8> {
        let mut w = Wr::packet(sb::PLAYER_ACTION);
        w.varint(action).block_pos(pos).u8(face).varint(sequence);
        w.finish()
    }
    /// `ServerboundUseItemOnPacket`: hand VarInt, `BlockHitResult.STREAM_CODEC`
    /// (BlockPos, Direction VarInt, FLOAT cursor x/y/z, BOOL inside, BOOL
    /// worldBorderHit), VarInt sequence.
    pub fn use_item_on(
        hand: i32,
        pos: [i32; 3],
        face: i32,
        cursor: [f32; 3],
        inside: bool,
        sequence: i32,
    ) -> Vec<u8> {
        let mut w = Wr::packet(sb::USE_ITEM_ON);
        w.varint(hand)
            .block_pos(pos)
            .varint(face)
            .f32(cursor[0])
            .f32(cursor[1])
            .f32(cursor[2])
            .bool(inside)
            .bool(false)
            .varint(sequence);
        w.finish()
    }
    pub fn use_item(hand: i32, sequence: i32, yaw: f32, pitch: f32) -> Vec<u8> {
        let mut w = Wr::packet(sb::USE_ITEM);
        w.varint(hand).varint(sequence).f32(yaw).f32(pitch);
        w.finish()
    }
    pub fn attack(entity: i32) -> Vec<u8> {
        Wr::packet(sb::ATTACK).varint(entity).finish()
    }
    pub fn interact(entity: i32, hand: i32, at: [f64; 3], sneaking: bool) -> Vec<u8> {
        let mut w = Wr::packet(sb::INTERACT);
        w.varint(entity).varint(hand).lp_vec3(at).bool(sneaking);
        w.finish()
    }
    pub fn punch() -> Vec<u8> {
        Wr::packet(sb::PUNCH).finish()
    }
    /// `ServerboundPlayerCommandPacket.Action` ordinals.
    pub const STOP_SLEEPING: i32 = 0;
    pub const START_SPRINTING: i32 = 1;
    pub const STOP_SPRINTING: i32 = 2;
    pub fn player_command(entity: i32, action: i32, data: i32) -> Vec<u8> {
        let mut w = Wr::packet(sb::PLAYER_COMMAND);
        w.varint(entity).varint(action).varint(data);
        w.finish()
    }
    /// `Input.STREAM_CODEC` flag byte: forward 1, backward 2, left 4, right 8,
    /// jump 16, shift 32, sprint 64.
    pub fn player_input(flags: u8) -> Vec<u8> {
        Wr::packet(sb::PLAYER_INPUT).u8(flags).finish()
    }
    pub fn set_carried_item(slot: i16) -> Vec<u8> {
        Wr::packet(sb::SET_CARRIED_ITEM).i16(slot).finish()
    }
    /// `ServerboundClientCommandPacket.Action`: 0 PERFORM_RESPAWN, 1 REQUEST_STATS.
    pub fn client_command(action: i32) -> Vec<u8> {
        Wr::packet(sb::CLIENT_COMMAND).varint(action).finish()
    }
    pub fn container_close(window: i32) -> Vec<u8> {
        Wr::packet(sb::CONTAINER_CLOSE).varint(window).finish()
    }
    /// `ContainerInput` ordinals (ServerboundContainerClickPacket).
    pub const PICKUP: i32 = 0;
    pub const QUICK_MOVE: i32 = 1;
    pub const SWAP: i32 = 2;
    pub const CLONE: i32 = 3;
    pub const THROW: i32 = 4;
    pub const QUICK_CRAFT: i32 = 5;
    pub const PICKUP_ALL: i32 = 6;
    /// `HashedStack` predicted contents: Optional(ActualItem{item holder,
    /// VarInt count, HashedPatchMap{map<type,INT>, set<type>}}).
    #[derive(Clone, Debug)]
    pub struct Predicted {
        pub item: i32,
        pub count: i32,
    }
    fn hashed(w: &mut Wr, p: &Option<Predicted>) {
        match p {
            None => {
                w.bool(false);
            }
            Some(p) => {
                w.bool(true)
                    .varint(p.item)
                    .varint(p.count)
                    .varint(0)
                    .varint(0);
            }
        }
    }
    pub fn container_click(
        window: i32,
        state: i32,
        slot: i16,
        button: i8,
        input: i32,
        changed: &[(i16, Option<Predicted>)],
        carried: Option<Predicted>,
    ) -> Vec<u8> {
        let mut w = Wr::packet(sb::CONTAINER_CLICK);
        w.varint(window)
            .varint(state)
            .i16(slot)
            .u8(button as u8)
            .varint(input);
        w.varint(changed.len() as i32);
        for (s, p) in changed {
            w.i16(*s);
            hashed(&mut w, p);
        }
        hashed(&mut w, &carried);
        w.finish()
    }
    pub fn place_recipe(window: i32, recipe: i32, max: bool) -> Vec<u8> {
        let mut w = Wr::packet(sb::PLACE_RECIPE);
        w.varint(window).varint(recipe).bool(max);
        w.finish()
    }
    /// `ServerboundChatCommandPacket`: STRING command (no leading slash).
    pub fn chat_command(cmd: &str) -> Vec<u8> {
        Wr::packet(sb::CHAT_COMMAND).string(cmd).finish()
    }
    /// `ServerboundChatPacket`: utf8(256), `ByteBufCodecs.INSTANT` (i64
    /// epoch millis), i64 salt, optional MessageSignature (false),
    /// `LastSeenMessages.Update` (VarInt offset, fixedBitSet(20) = 3 bytes,
    /// i8 checksum = 0).
    pub fn chat(msg: &str) -> Vec<u8> {
        let mut w = Wr::packet(sb::CHAT);
        w.string(msg)
            .i64(0)
            .i64(0)
            .bool(false)
            .varint(0)
            .raw(&[0, 0, 0])
            .u8(0);
        w.finish()
    }
    /// `ServerboundPlayerAbilitiesPacket`: byte bitfield (bit 1 = 2 = flying).
    pub fn player_abilities(flying: bool) -> Vec<u8> {
        Wr::packet(sb::PLAYER_ABILITIES)
            .u8(if flying { 2 } else { 0 })
            .finish()
    }
    /// `ServerboundSetCreativeModeSlotPacket`: i16 slot, ItemStack.OPTIONAL_UNTRUSTED_STREAM_CODEC.
    pub fn creative_slot(slot: i16, item: Option<(i32, i32)>) -> Vec<u8> {
        let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
        w.i16(slot);
        match item {
            None => {
                w.varint(0);
            }
            Some((id, count)) => {
                w.varint(count).varint(id).varint(0).varint(0);
            }
        }
        w.finish()
    }
    pub fn ping_request(v: i64) -> Vec<u8> {
        Wr::packet(sb::PING_REQUEST).i64(v).finish()
    }
}

/// Raw NBT helper for diagnostics.
pub fn nbt_debug(n: &Nbt) -> String {
    format!("{n:?}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta_ser(name: &str) -> i32 {
        vanilla::ENTITY_DATA_SERIALIZERS
            .iter()
            .position(|&s| s == name)
            .unwrap_or_else(|| panic!("unknown ENTITY_DATA_SERIALIZERS entry `{name}`"))
            as i32
    }

    fn comp_ty(name: &str) -> i32 {
        vanilla::DATA_COMPONENT_TYPES
            .iter()
            .position(|&s| s == name)
            .unwrap_or_else(|| panic!("unknown DATA_COMPONENT_TYPES entry `{name}`")) as i32
    }

    #[test]
    fn component_suspicious_stew_effects_roundtrip_and_limit() {
        let ty = comp_ty("suspicious_stew_effects");
        let mut w = Wr::default();
        w.varint(2).varint(3).varint(160).varint(18).varint(100);
        let bytes = w.finish();
        let mut r = Rd::new(&bytes);
        let c = read_component(&mut r, ty, 0).expect("valid suspicious_stew_effects");
        r.finish().expect("no trailing bytes");
        assert_eq!(
            c,
            Component::SuspiciousStewEffects(vec![(3, 160), (18, 100)])
        );

        let mut w_empty = Wr::default();
        w_empty.varint(0);
        let eb = w_empty.finish();
        let mut er = Rd::new(&eb);
        assert_eq!(
            read_component(&mut er, ty, 0).unwrap(),
            Component::SuspiciousStewEffects(vec![])
        );
        er.finish().unwrap();

        let mut w_too_many = Wr::default();
        w_too_many.varint(257);
        let tb = w_too_many.finish();
        let mut tr = Rd::new(&tb);
        assert!(read_component(&mut tr, ty, 0).is_err());
    }

    #[test]
    fn component_instrument_registry_inline_and_negative_reject() {
        let ty = comp_ty("instrument");

        // Registry entry (id_plus_1 == 4 -> Registry(3)).
        let mut w_reg = Wr::default();
        w_reg.varint(4);
        let rb = w_reg.finish();
        let mut rr = Rd::new(&rb);
        assert_eq!(
            read_component(&mut rr, ty, 0).unwrap(),
            Component::Instrument(InstrumentRef::Registry(3))
        );
        rr.finish().unwrap();

        // Inline Instrument (id_plus_1 == 0): Holder<SoundEvent>(id_plus_1=0, ident, optional range=None),
        // use_duration f32, range f32, durability_damage VarInt, description NBT Text.
        let mut w_in = Wr::default();
        w_in.varint(0)
            .varint(0)
            .string("minecraft:item.goat_horn.sound.0")
            .bool(false)
            .f32(7.0)
            .f32(256.0)
            .varint(1)
            .u8(8) // TAG_String root Text
            .i16(4)
            .raw(b"horn");
        let ib = w_in.finish();
        let mut ir = Rd::new(&ib);
        let parsed = read_component(&mut ir, ty, 0).expect("valid inline instrument");
        ir.finish().unwrap();
        assert_eq!(
            parsed,
            Component::Instrument(InstrumentRef::Inline {
                sound: SoundRef::Inline {
                    location: "minecraft:item.goat_horn.sound.0".to_string(),
                    fixed_range: None,
                },
                use_duration: 7.0,
                range: 256.0,
                durability_damage: 1,
                description: Text(Nbt::String("horn".to_string())),
            })
        );

        let mut w_neg = Wr::default();
        w_neg.varint(-1);
        let nb = w_neg.finish();
        let mut nr = Rd::new(&nb);
        assert!(read_component(&mut nr, ty, 0).is_err());
    }

    #[test]
    fn meta_new_phase2_serializers() {
        let mut w = Wr::default();
        w.varint(4) // SNIFFER_STATE
            .varint(1) // ARMADILLO_STATE
            .varint(14) // DYE_COLOR (red)
            .f32(1.5)
            .f32(-2.25)
            .f32(0.5) // VECTOR3
            .f32(0.0)
            .f32(0.707)
            .f32(0.0)
            .f32(0.707); // QUATERNION
        let b = w.finish();
        let mut r = Rd::new(&b);
        assert_eq!(
            read_meta(&mut r, meta_ser("SNIFFER_STATE")).unwrap(),
            MetaValue::Int(4)
        );
        assert_eq!(
            read_meta(&mut r, meta_ser("ARMADILLO_STATE")).unwrap(),
            MetaValue::Int(1)
        );
        assert_eq!(
            read_meta(&mut r, meta_ser("DYE_COLOR")).unwrap(),
            MetaValue::Int(14)
        );
        assert_eq!(
            read_meta(&mut r, meta_ser("VECTOR3")).unwrap(),
            MetaValue::Vec3f([1.5, -2.25, 0.5])
        );
        assert_eq!(
            read_meta(&mut r, meta_ser("QUATERNION")).unwrap(),
            MetaValue::Quat([0.0, 0.707, 0.0, 0.707])
        );
        r.finish().unwrap();
    }

    #[test]
    fn cb_mount_screen_open_roundtrip() {
        let mut w = Wr::default();
        w.varint(2).varint(5).i32(4242);
        let bytes = w.finish();
        let mut r = Rd::new(&bytes);
        let pkt = decode(cb::MOUNT_SCREEN_OPEN, &mut r).expect("valid mount_screen_open packet");
        r.finish().expect("no trailing bytes");
        assert_eq!(
            pkt,
            Cb::MountScreenOpen {
                container_id: 2,
                columns: 5,
                entity_id: 4242,
            }
        );
    }
}
