//! `ItemParser` (`commands/arguments/item/ItemParser.java`): an item id and
//! an optional `[type=value, !type, ...]` component list, each value read
//! as SNBT and converted by the component's codec into its network form
//! (`smolmc_protocol_777::components`).
//!
//! LIMITS: SmolMC converts the component types listed in [`encode`]. Any
//! other registered type is parsed as SNBT and then dropped from the stack
//! (`potion_contents` still selects SmolMC's potion kind). Codec error
//! messages are SmolMC's own text inside the vanilla
//! `arguments.item.component.malformed` key.
use super::args::read_identifier;
use super::reader::{CommandError, Reader, Result};
use super::snbt::{self, Tag};
use smolmc_protocol_777::components::{self as comp, Builder, ty};
use smolmc_protocol_777::encode_varint;
use smolmc_protocol_777::pvp::Item;
use smolmc_protocol_777::text::Arg;

/// A parsed item argument.
#[derive(Debug)]
pub struct ItemInput {
    /// Namespaced id.
    pub id: String,
    pub item_id: i32,
    /// `minecraft:damage`.
    pub damage: u16,
    pub patch: Builder,
}

impl ItemInput {
    /// `ItemInput.createItemStack(count)`: interns the patch and bounds the
    /// count by the (possibly overridden) maximum stack size.
    pub fn create(self, count: i32) -> std::result::Result<Item, CommandError> {
        let handle =
            comp::intern(self.patch.build()).ok_or_else(|| CommandError::new("command.failed"))?;
        let proto = Item::with_components(self.item_id, 1, 0, handle)
            .ok_or_else(|| CommandError::new("command.failed"))?;
        let max = i32::from(proto.max_count());
        if count > max {
            return Err(CommandError::with_args(
                "arguments.item.overstacked",
                vec![Arg::Str(self.id.into()), max.into()],
            ));
        }
        let damage = self.damage.min(proto.max_damage().saturating_sub(1));
        Item::with_components(self.item_id, count.max(1) as u8, damage, handle)
            .ok_or_else(|| CommandError::new("command.failed"))
    }
}

/// Parses `[...]` at the reader (after the item id).
pub fn read_components(r: &mut Reader<'_>, out: &mut ItemInput) -> Result<()> {
    r.expect(b'[')?;
    let mut seen: u128 = 0;
    while r.can_read() && r.peek() != b']' {
        r.skip_whitespace();
        let removed = r.can_read() && r.peek() == b'!';
        if removed {
            r.skip();
        }
        let start = r.cursor;
        if !r.can_read() {
            return Err(CommandError::new("arguments.item.component.expected").at(r.cursor));
        }
        let name = read_identifier(r)?;
        let Some(t) = comp::type_id(&name).filter(|_| name.starts_with("minecraft:")) else {
            r.cursor = start;
            return Err(CommandError::with_args(
                "arguments.item.component.unknown",
                vec![Arg::Str(name.into())],
            )
            .at(start));
        };
        if seen & (1 << t) != 0 {
            return Err(CommandError::with_args(
                "arguments.item.component.repeated",
                vec![Arg::Str(name.into())],
            ));
        }
        seen |= 1 << t;
        if removed {
            if t != ty::DAMAGE {
                let _ = out.patch.remove(t);
            } else {
                out.damage = 0;
            }
            r.skip_whitespace();
        } else {
            r.skip_whitespace();
            r.expect(b'=')?;
            r.skip_whitespace();
            let at = r.cursor;
            let value = snbt::parse_value(r)?;
            if let Err(msg) = apply(t, &value, out) {
                r.cursor = at;
                return Err(CommandError::with_args(
                    "arguments.item.component.malformed",
                    vec![Arg::Str(name.into()), Arg::Str(msg.into())],
                )
                .at(at));
            }
            r.skip_whitespace();
        }
        if !r.can_read() || r.peek() != b',' {
            break;
        }
        r.skip();
        r.skip_whitespace();
        if !r.can_read() {
            return Err(CommandError::new("arguments.item.component.expected").at(r.cursor));
        }
    }
    r.expect(b']')
}

/// Parses a whole `item_stack` argument as typed (`id[components]`).
pub fn parse(raw: &str) -> Result<ItemInput> {
    let mut r = Reader::new(raw);
    let id = read_identifier(&mut r)?;
    let item_id = smolmc_protocol_777::items::item_id(&id)
        .filter(|&i| i != 0)
        .ok_or_else(|| {
            CommandError::with_args(
                "argument.item.id.invalid",
                vec![Arg::Str(id.clone().into())],
            )
        })?;
    let mut out = ItemInput {
        id,
        item_id,
        damage: 0,
        patch: Builder::new(),
    };
    if r.can_read() && r.peek() == b'[' {
        read_components(&mut r, &mut out)?;
    }
    Ok(out)
}

type Conv<T> = std::result::Result<T, String>;

fn num(t: &Tag) -> Conv<f64> {
    match t {
        Tag::Byte(v) => Ok(f64::from(*v)),
        Tag::Short(v) => Ok(f64::from(*v)),
        Tag::Int(v) => Ok(f64::from(*v)),
        Tag::Long(v) => Ok(*v as f64),
        Tag::Float(v) => Ok(f64::from(*v)),
        Tag::Double(v) => Ok(*v),
        _ => Err("Not a number".into()),
    }
}

fn int_in(t: &Tag, min: i32, max: i32) -> Conv<i32> {
    let v = num(t)? as i32;
    if (min..=max).contains(&v) {
        Ok(v)
    } else {
        Err(format!("Value {v} outside of range [{min}:{max}]"))
    }
}

fn float_min(t: &Tag, min: f32) -> Conv<f32> {
    let v = num(t)? as f32;
    if v >= min {
        Ok(v)
    } else {
        Err(format!("Value must be non-negative: {v}"))
    }
}

fn field<'a>(t: &'a Tag, key: &str) -> Option<&'a Tag> {
    t.get(key)
}

fn compound(t: &Tag) -> Conv<&[(String, Tag)]> {
    match t {
        Tag::Compound(kv) => Ok(kv),
        _ => Err("Not a map".into()),
    }
}

fn varint(v: i32) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    encode_varint(v, &mut out);
    out
}

fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    encode_varint(s.len() as i32, out);
    out.extend_from_slice(s.as_bytes());
}

/// A text component value (`ComponentSerialization.CODEC`): a string, a
/// list, or a compound with a content key.
fn text(t: &Tag) -> Conv<Vec<u8>> {
    fn ok(t: &Tag) -> bool {
        match t {
            Tag::String(_) => true,
            Tag::List(items) => !items.is_empty() && items.iter().all(ok),
            Tag::Compound(kv) => kv.iter().any(|(k, _)| {
                matches!(
                    k.as_str(),
                    "text" | "translate" | "keybind" | "score" | "selector" | "nbt" | "object"
                )
            }),
            _ => false,
        }
    }
    if ok(t) {
        Ok(t.encode())
    } else {
        Err("Not a text component".into())
    }
}

/// `RegistryCodecs.holderSet(DAMAGE_TYPE)` → `ByteBufCodecs.holderSet`.
fn damage_types(t: &Tag) -> Conv<Vec<u8>> {
    let id = |s: &str| -> Conv<i32> {
        crate::damage::id(s).ok_or_else(|| format!("Unknown registry key: {s}"))
    };
    let mut out = Vec::new();
    match t {
        Tag::String(s) if s.starts_with('#') => {
            let tag = super::args::normalize_identifier(&s[1..]).ok_or("Bad tag id")?;
            encode_varint(0, &mut out);
            put_str(&mut out, &tag);
        }
        Tag::String(s) => {
            encode_varint(2, &mut out);
            encode_varint(id(s)?, &mut out);
        }
        Tag::List(items) => {
            encode_varint(items.len() as i32 + 1, &mut out);
            for it in items {
                let s = it.as_str().ok_or("Not a string")?;
                encode_varint(id(s)?, &mut out);
            }
        }
        _ => return Err("Not a holder set".into()),
    }
    Ok(out)
}

/// `SoundEvent.CODEC` (a sound id) as a direct `SoundEvent.STREAM_CODEC`
/// value: 0, the location, no fixed range.
fn sound(t: &Tag) -> Conv<Vec<u8>> {
    let s = t.as_str().ok_or("Not a string")?;
    let id = super::args::normalize_identifier(s).ok_or("Bad sound id")?;
    let mut out = vec![0];
    put_str(&mut out, &id);
    out.push(0);
    Ok(out)
}

/// `FireworkExplosion.Shape` ids (`FireworkExplosion.java:92`).
fn firework_shape(t: &Tag) -> Conv<i32> {
    let name = t.as_str().unwrap_or("");
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    Ok(match path {
        "small_ball" => 0,
        "large_ball" => 1,
        "star" => 2,
        "creeper" => 3,
        "burst" => 4,
        _ => return Err("Unknown firework shape".into()),
    })
}

/// `FireworkExplosion.COLOR_LIST_STREAM_CODEC`: a VarInt count then fixed
/// 4-byte ints.
fn int_list(t: Option<&Tag>) -> Conv<Vec<u8>> {
    match t {
        None => Ok(varint(0)),
        Some(Tag::List(items)) => {
            let mut out = varint(items.len() as i32);
            for it in items {
                let v = num(it)? as i32;
                out.extend_from_slice(&v.to_be_bytes());
            }
            Ok(out)
        }
        Some(_) => Err("Not a list".into()),
    }
}

/// `Fireworks.STREAM_CODEC` (`world/item/component/Fireworks.java:25`):
/// VarInt flight_duration, List<FireworkExplosion> (shape id, colors,
/// fade_colors, has_trail, has_twinkle).
fn fireworks(t: &Tag) -> Conv<Vec<u8>> {
    compound(t)?;
    let flight = field(t, "flight_duration").map_or(Ok(0u8), |v| {
        let f = num(v)? as i32;
        if !(0..=255).contains(&f) {
            return Err(format!("Value {f} outside of range [0:255]"));
        }
        Ok(f as u8)
    })?;
    let explosions = match field(t, "explosions") {
        None => Vec::new(),
        Some(Tag::List(items)) => {
            if items.len() > 256 {
                return Err("List too long".into());
            }
            let mut out: Vec<u8> = Vec::new();
            for it in items {
                compound(it)?;
                out.extend(varint(firework_shape(
                    field(it, "shape").ok_or("No key shape")?,
                )?));
                out.extend(int_list(field(it, "colors"))?);
                out.extend(int_list(field(it, "fade_colors"))?);
                out.push(match field(it, "has_trail") {
                    Some(Tag::Byte(b)) => *b as u8,
                    _ => 0,
                });
                out.push(match field(it, "has_twinkle") {
                    Some(Tag::Byte(b)) => *b as u8,
                    _ => 0,
                });
            }
            let mut head = varint(items.len() as i32);
            head.extend(out);
            head
        }
        Some(_) => return Err("Not a list".into()),
    };
    let mut out = vec![flight];
    out.extend(explosions);
    Ok(out)
}

fn enchantments(t: &Tag) -> Conv<Vec<u8>> {
    let kv = compound(t)?;
    let mut out = Vec::new();
    encode_varint(kv.len() as i32, &mut out);
    for (k, v) in kv {
        let id = comp::enchantment_id(k)
            .filter(|_| k.starts_with("minecraft:") || !k.contains(':'))
            .ok_or_else(|| format!("Unknown registry key in ResourceKey[minecraft:root / minecraft:enchantment]: {k}"))?;
        let level = int_in(v, 1, comp::MAX_ENCHANTMENT_LEVEL)?;
        encode_varint(i32::from(id), &mut out);
        encode_varint(level, &mut out);
    }
    Ok(out)
}

fn blocks_attacks(t: &Tag) -> Conv<Vec<u8>> {
    compound(t)?;
    let mut out = Vec::new();
    let f = |k: &str, d: f32| field(t, k).map_or(Ok(d), |v| float_min(v, 0.));
    put_f32(&mut out, f("block_delay_seconds", 0.)?);
    put_f32(&mut out, f("disable_cooldown_scale", 1.)?);
    match field(t, "damage_reductions") {
        None => {
            encode_varint(1, &mut out);
            put_f32(&mut out, 90.);
            out.push(0);
            put_f32(&mut out, 0.);
            put_f32(&mut out, 1.);
        }
        Some(Tag::List(items)) => {
            encode_varint(items.len() as i32, &mut out);
            for it in items {
                compound(it)?;
                let angle = field(it, "horizontal_blocking_angle").map_or(Ok(90.), |v| {
                    let a = num(v)? as f32;
                    if a > 0. {
                        Ok(a)
                    } else {
                        Err(format!("Value must be positive: {a}"))
                    }
                })?;
                put_f32(&mut out, angle);
                match field(it, "type") {
                    Some(set) => {
                        out.push(1);
                        out.extend(damage_types(set)?);
                    }
                    None => out.push(0),
                }
                put_f32(
                    &mut out,
                    num(field(it, "base").ok_or("No key base")?)? as f32,
                );
                put_f32(
                    &mut out,
                    num(field(it, "factor").ok_or("No key factor")?)? as f32,
                );
            }
        }
        Some(_) => return Err("Not a list".into()),
    }
    match field(t, "item_damage") {
        None => {
            for v in [1., 0., 1.] {
                put_f32(&mut out, v);
            }
        }
        Some(d) => {
            compound(d)?;
            put_f32(
                &mut out,
                float_min(field(d, "threshold").ok_or("No key threshold")?, 0.)?,
            );
            put_f32(
                &mut out,
                num(field(d, "base").ok_or("No key base")?)? as f32,
            );
            put_f32(
                &mut out,
                num(field(d, "factor").ok_or("No key factor")?)? as f32,
            );
        }
    }
    match field(t, "bypassed_by") {
        Some(set) => {
            out.push(1);
            out.extend(damage_types(set)?);
        }
        None => out.push(0),
    }
    for key in ["block_sound", "disabled_sound"] {
        match field(t, key) {
            Some(s) => {
                out.push(1);
                out.extend(sound(s)?);
            }
            None => out.push(0),
        }
    }
    Ok(out)
}

/// An SNBT boolean (`true`/`false` parse to `Tag::Byte(1/0)`).
fn bool_tag(t: &Tag) -> Conv<bool> {
    match t {
        Tag::Byte(0) => Ok(false),
        Tag::Byte(1) => Ok(true),
        _ => Err("Not a boolean".into()),
    }
}

/// `MobEffectInstance.Details.MAP_CODEC`
/// (`world/effect/MobEffectInstance.java:393-413`): amplifier (unsigned
/// byte, default 0), duration (default 0), ambient (default false),
/// show_particles (default true), show_icon (optional, defaults to
/// show_particles), hidden_effect (optional nested). Encoded as
/// `Details.STREAM_CODEC`: VarInt amplifier, VarInt duration, BOOLEAN
/// ambient, BOOLEAN showParticles, BOOLEAN showIcon, optional nested
/// details (BOOL presence + recursion).
fn effect_details(t: &Tag) -> Conv<Vec<u8>> {
    compound(t)?;
    let amp = field(t, "amplifier").map_or(Ok(0i32), |v| int_in(v, 0, 255))?;
    let dur = field(t, "duration").map_or(Ok::<i32, String>(0), |v| Ok(num(v)? as i32))?;
    let amb = field(t, "ambient").map_or(Ok(false), bool_tag)?;
    let sp = field(t, "show_particles").map_or(Ok(true), bool_tag)?;
    let si = field(t, "show_icon").map_or(Ok(sp), bool_tag)?;
    let mut out = Vec::new();
    out.extend(varint(amp));
    out.extend(varint(dur));
    out.push(u8::from(amb));
    out.push(u8::from(sp));
    out.push(u8::from(si));
    match field(t, "hidden_effect") {
        Some(h) => {
            out.push(1);
            out.extend(effect_details(h)?);
        }
        None => out.push(0),
    }
    Ok(out)
}

/// `MobEffectInstance.STREAM_CODEC` (`MobEffectInstance.java:34`): MobEffect
/// registry id (`id` key, `MobEffect.CODEC`) then [`effect_details`].
fn effect_instance(t: &Tag) -> Conv<Vec<u8>> {
    compound(t)?;
    let name = field(t, "id").and_then(Tag::as_str).ok_or("No key id")?;
    let id = crate::effects::EffectKind::from_name(name)
        .map(|k| k.id())
        .ok_or_else(|| format!("Unknown registry key: {name}"))?;
    let mut out = varint(id);
    out.extend(effect_details(t)?);
    Ok(out)
}

/// `RegistryCodecs.holderSet(MOB_EFFECT)` (`RemoveStatusEffectsConsumeEffect
/// .java:8`) → `ByteBufCodecs.holderSet`: same wire form as
/// [`damage_types`] (VarInt count+1; count 0 carries the tag id).
fn effect_holder_set(t: &Tag) -> Conv<Vec<u8>> {
    let id = |s: &str| -> Conv<i32> {
        crate::effects::EffectKind::from_name(s)
            .map(|k| k.id())
            .ok_or_else(|| format!("Unknown registry key: {s}"))
    };
    let mut out = Vec::new();
    match t {
        Tag::String(s) if s.starts_with('#') => {
            let tag = super::args::normalize_identifier(&s[1..]).ok_or("Bad tag id")?;
            encode_varint(0, &mut out);
            put_str(&mut out, &tag);
        }
        Tag::String(s) => {
            encode_varint(2, &mut out);
            encode_varint(id(s)?, &mut out);
        }
        Tag::List(items) => {
            encode_varint(items.len() as i32 + 1, &mut out);
            for it in items {
                let s = it.as_str().ok_or("Not a string")?;
                encode_varint(id(s)?, &mut out);
            }
        }
        _ => return Err("Not a holder set".into()),
    }
    Ok(out)
}

/// One `ConsumeEffect` (`world/item/consume_effects/ConsumeEffect.java:18-30`):
/// VarInt registry id in `ConsumeEffect.Type` registration order, then the
/// type's `STREAM_CODEC` payload.
fn consume_effect(t: &Tag) -> Conv<Vec<u8>> {
    compound(t)?;
    let ty = field(t, "type")
        .and_then(Tag::as_str)
        .ok_or("No key type")?;
    let mut out = Vec::new();
    match ty.strip_prefix("minecraft:").unwrap_or(ty) {
        "apply_effects" => {
            // `ApplyStatusEffectsConsumeEffect.STREAM_CODEC`
            // (`ApplyStatusEffectsConsumeEffect.java:20`): effects list,
            // FLOAT probability (CODEC default 1.0, range [0, 1]).
            out.extend(varint(0));
            let items = match field(t, "effects") {
                Some(Tag::List(items)) => items,
                _ => return Err("Not a list".into()),
            };
            if items.len() > 256 {
                return Err("List too long".into());
            }
            out.extend(varint(items.len() as i32));
            for it in items {
                out.extend(effect_instance(it)?);
            }
            let p = field(t, "probability").map_or(Ok(1.0f32), |v| {
                let f = num(v)? as f32;
                if !(0.0..=1.0).contains(&f) {
                    return Err(format!("Value {f} outside of range [0.0:1.0]"));
                }
                Ok(f)
            })?;
            put_f32(&mut out, p);
        }
        "remove_effects" => {
            out.extend(varint(1));
            out.extend(effect_holder_set(
                field(t, "effects").ok_or("No key effects")?,
            )?);
        }
        "clear_all_effects" => out.extend(varint(2)),
        "teleport_randomly" => {
            // `TeleportRandomlyConsumeEffect.STREAM_CODEC`
            // (`TeleportRandomlyConsumeEffect.java:9-14`): FLOAT diameter
            // (CODEC: positive, default 16.0), BOOL directional_particles
            // (default true).
            out.extend(varint(3));
            let d = field(t, "diameter").map_or(Ok(16.0f32), |v| {
                let f = num(v)? as f32;
                if f.is_nan() || f <= 0.0 {
                    return Err(format!("Value must be positive: {f}"));
                }
                Ok(f)
            })?;
            put_f32(&mut out, d);
            let dp = field(t, "directional_particles").map_or(Ok(true), bool_tag)?;
            out.push(u8::from(dp));
        }
        "play_sound" => {
            out.extend(varint(4));
            out.extend(sound(field(t, "sound").ok_or("No key sound")?)?);
        }
        other => return Err(format!("Unknown consume_effect_type: {other}")),
    }
    Ok(out)
}

/// `DeathProtection.STREAM_CODEC` (`world/item/component/
/// DeathProtection.java:21-23`): `ByteBufCodecs.list()` of `ConsumeEffect` —
/// VarInt count then each effect. CODEC: optional `death_effects` list
/// (default empty).
fn death_protection(t: &Tag) -> Conv<Vec<u8>> {
    compound(t)?;
    let items = match field(t, "death_effects") {
        None => &[][..],
        Some(Tag::List(items)) => items.as_slice(),
        Some(_) => return Err("Not a list".into()),
    };
    if items.len() > 256 {
        return Err("List too long".into());
    }
    let mut out = varint(items.len() as i32);
    for it in items {
        out.extend(consume_effect(it)?);
    }
    Ok(out)
}

/// Converts one component value. `Ok` without a patch entry means SmolMC
/// drops the component (see the module LIMITS).
fn encode(t: u16, v: &Tag) -> Conv<Option<Vec<u8>>> {
    Ok(Some(match t {
        ty::CUSTOM_DATA => {
            compound(v)?;
            v.encode()
        }
        ty::MAX_STACK_SIZE => varint(int_in(v, 1, 99)?),
        ty::MAX_DAMAGE => varint(int_in(v, 1, i32::from(u16::MAX))?),
        ty::UNBREAKABLE => {
            compound(v)?;
            Vec::new()
        }
        // `fromCodecWithRegistries` network form: an anonymous NBT
        // compound — tag kind 10 terminated by END 0.
        ty::INTANGIBLE_PROJECTILE => {
            compound(v)?;
            vec![10, 0]
        }
        ty::CUSTOM_NAME | ty::ITEM_NAME => text(v)?,
        ty::MINIMUM_ATTACK_CHARGE => {
            let c = num(v)? as f32;
            if !(0.0..=1.0).contains(&c) {
                return Err(format!("Value {c} outside of range [0.0:1.0]"));
            }
            c.to_be_bytes().to_vec()
        }
        ty::LORE => {
            let Tag::List(items) = v else {
                return Err("Not a list".into());
            };
            if items.len() > 256 {
                return Err("List too long".into());
            }
            let mut out = varint(items.len() as i32);
            for it in items {
                out.extend(text(it)?);
            }
            out
        }
        ty::RARITY => varint(match v.as_str() {
            Some("common") => 0,
            Some("uncommon") => 1,
            Some("rare") => 2,
            Some("epic") => 3,
            _ => return Err("Unknown rarity".into()),
        }),
        ty::ENCHANTMENTS | ty::STORED_ENCHANTMENTS => enchantments(v)?,
        ty::FIREWORKS => fireworks(v)?,
        ty::REPAIR_COST => varint(int_in(v, 0, i32::MAX)?),
        ty::ENCHANTMENT_GLINT_OVERRIDE => match v {
            Tag::Byte(b @ (0 | 1)) => vec![*b as u8],
            _ => return Err("Not a boolean".into()),
        },
        ty::DAMAGE_RESISTANT => {
            compound(v)?;
            damage_types(field(v, "types").ok_or("No key types")?)?
        }
        ty::WEAPON => {
            compound(v)?;
            let mut out = varint(
                field(v, "item_damage_per_attack").map_or(Ok(1), |d| int_in(d, 0, i32::MAX))?,
            );
            put_f32(
                &mut out,
                field(v, "disable_blocking_for_seconds").map_or(Ok(0.), |d| float_min(d, 0.))?,
            );
            out
        }
        ty::BLOCKS_ATTACKS => blocks_attacks(v)?,
        ty::DEATH_PROTECTION => death_protection(v)?,
        ty::ATTRIBUTE_MODIFIERS => attribute_modifiers(v)?,
        _ => return Ok(None),
    }))
}

/// The `minecraft:attribute` registry ids item modifiers can carry (the
/// compute phase compares them; parse validates membership).
fn attribute_id(name: &str) -> Conv<i32> {
    let id = match name.strip_prefix("minecraft:").unwrap_or(name) {
        "armor" => 1,
        "armor_toughness" => 2,
        "attack_damage" => 3,
        "attack_knockback" => 4,
        "attack_speed" => 5,
        "block_interaction_range" => 8,
        "entity_interaction_range" => 13,
        "knockback_resistance" => 20,
        "sweeping_damage_ratio" => 35,
        other => return Err(format!("Unknown attribute minecraft:{other}")),
    };
    Ok(id)
}

/// `ItemAttributeModifiers.STREAM_CODEC` (`world/item/component/
/// ItemAttributeModifiers.java:41,161,177,283`): a list of entries —
/// attribute holder id, UUID identifier, amount, operation id,
/// `EquipmentSlotGroup` id and the display type (default: no text).
fn attribute_modifiers(t: &Tag) -> Conv<Vec<u8>> {
    let Tag::List(items) = t else {
        return Err("Not a list".into());
    };
    if items.len() > 256 {
        return Err("List too long".into());
    }
    let mut out = varint(items.len() as i32);
    for it in items {
        let attr = field(it, "type")
            .and_then(Tag::as_str)
            .ok_or("No key type")?;
        let id = field(it, "id").and_then(Tag::as_str).unwrap_or("");
        let amount = num(field(it, "amount").ok_or("No key amount")?)?;
        // `AttributeModifier.Operation`: ADD_VALUE 0, ADD_MULTIPLIED_BASE
        // 1, ADD_MULTIPLIED_TOTAL 2.
        let operation = match field(it, "operation").and_then(Tag::as_str) {
            Some("add_value") => 0,
            Some("add_multiplied_base") => 1,
            Some("add_multiplied_total") => 2,
            _ => return Err("Unknown operation".into()),
        };
        // `EquipmentSlotGroup.BY_ID`: ANY 0 … SADDLE 10.
        let slot = match field(it, "slot").and_then(Tag::as_str) {
            Some("any") => 0,
            Some("mainhand") => 1,
            Some("offhand") => 2,
            Some("hand") => 3,
            Some("feet") => 4,
            Some("legs") => 5,
            Some("chest") => 6,
            Some("head") => 7,
            Some("armor") => 8,
            Some("body") => 9,
            Some("saddle") => 10,
            _ => return Err("Unknown slot group".into()),
        };
        out.extend(varint(attribute_id(attr)?));
        out.extend(varint(id.len() as i32));
        out.extend(id.as_bytes());
        out.extend(amount.to_be_bytes());
        out.extend(varint(operation));
        out.extend(varint(slot));
        out.extend(varint(0));
    }
    Ok(out)
}

fn apply(t: u16, v: &Tag, out: &mut ItemInput) -> Conv<()> {
    if t == ty::DAMAGE {
        out.damage = int_in(v, 0, i32::from(u16::MAX))? as u16;
        return Ok(());
    }
    if let Some(bytes) = encode(t, v)? {
        out.patch
            .set(t, bytes)
            .map_err(|_| "Invalid value".to_owned())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_components() {
        let i = parse("diamond_sword[enchantments={\"minecraft:sharpness\":5},damage=3,custom_name=\"Blade\"]")
            .unwrap();
        assert_eq!(i.damage, 3);
        let item = i.create(1).unwrap();
        assert_eq!(item.enchantments(), &[(33, 5)]);
        assert_eq!(item.damage(), 3);
        assert_eq!(
            item.custom_name(),
            Some(&[8, 0, 5, b'B', b'l', b'a', b'd', b'e'][..])
        );
        let s = parse("stick[blocks_attacks={damage_reductions:[{horizontal_blocking_angle:45,base:0,factor:1}]}]")
            .unwrap()
            .create(1)
            .unwrap();
        assert!(s.patch().unwrap().has(ty::BLOCKS_ATTACKS));
        let e = parse("diamond_sword[foo=1]").unwrap_err();
        assert_eq!(
            e.message.plain(),
            "arguments.item.component.unknown[minecraft:foo]"
        );
        let e = parse("diamond_sword[enchantments={\"minecraft:sharpness\":0}]").unwrap_err();
        assert!(
            e.message
                .plain()
                .starts_with("arguments.item.component.malformed")
        );
        let e = parse("diamond_sword[damage=1,damage=2]").unwrap_err();
        assert!(
            e.message
                .plain()
                .starts_with("arguments.item.component.repeated")
        );
        assert!(parse("stone").unwrap().create(65).is_err());
        assert_eq!(
            parse("stone[max_stack_size=99]")
                .unwrap()
                .create(99)
                .unwrap()
                .count(),
            99
        );
    }
}
