//! Argument parsers for every parser id used by the vanilla 26.3 tree
//! (`commands/synchronization/ArgumentTypeInfos.java`).
//!
//! Exact vanilla parsing and error keys: brigadier bool/integer/long/
//! float/double/string, `entity`, `game_profile`, `score_holder`,
//! `block_pos`, `column_pos`, `vec3`, `vec2`, `rotation`, `angle`, `time`,
//! `gamemode`, `resource_location`, `resource*`, `dimension`, `function`,
//! `message`, `int_range`, `float_range`, `team_color`, `hex_color`,
//! `swizzle`, `uuid`, `objective`, `team`, `entity_anchor`, `heightmap`,
//! `template_*`, `scoreboard_slot`, `operation`, `item_slot(s)`,
//! `swing_animation`, `item_stack`/`block_state` identifiers. The SNBT
//! based types (`nbt_*`, `component`, `style`, inline loot/provider/dialog
//! values) go through [`super::snbt`]. The remaining structured types
//! (`nbt_path`, `objective_criteria`, `slot_source`, item/block component
//! and property lists) are consumed with a bracket-balanced generic skip.
use super::reader::{CommandError, Reader, Result, err_str, utf16_len};
use super::registries;
use super::selector::{self, Selector};
use super::snbt::{self, Tag};
use super::tree::{Parser, StrKind};
use smolmc_protocol_777::text::{Arg, Color};

/// One coordinate (`WorldCoordinate`, or a `^` local component).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Coord {
    pub value: f64,
    pub relative: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Coords {
    World([Coord; 3]),
    /// `LocalCoordinates` (left, up, forwards).
    Local([f64; 3]),
}

#[derive(Clone, Debug, PartialEq)]
pub enum ScoreHolder {
    Selector(Selector),
    Name(String),
    Star,
}

/// `MessageArgument.Message`: raw text and the selector parts in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub text: String,
    pub parts: Vec<(usize, usize, Selector)>,
}

/// A parsed argument value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Bool(bool),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Str(String),
    Selector(Selector),
    /// `game_profile`: a selector or a single name.
    Profile(std::result::Result<Selector, String>),
    ScoreHolder(ScoreHolder),
    Coords(Coords),
    /// Namespaced identifier, normalised (`minecraft:` added).
    Id(String),
    /// `#tag` for resource_or_tag / function.
    Tag(String),
    Time(i32),
    GameMode(u8),
    Message(Message),
    Nbt(Tag),
    /// A text component in network NBT (tag id included).
    Component(Box<[u8]>),
    IntRange(Option<i64>, Option<i64>),
    FloatRange(Option<f64>, Option<f64>),
    Color(Color),
    Uuid([u8; 16]),
    /// Item / block identifier with its unparsed property/component text.
    Item(String),
    /// Anything SmolMC only validates syntactically.
    Raw(String),
}

/// `Identifier.read`: greedy `[0-9a-z_:/.-]`, then `Identifier.parse`.
pub fn read_identifier(r: &mut Reader<'_>) -> Result<String> {
    let start = r.cursor;
    while r.can_read() && is_identifier_char(r.peek()) {
        r.cursor += 1;
    }
    let raw = &r.input[start..r.cursor];
    normalize_identifier(raw).ok_or_else(|| {
        r.cursor = start;
        CommandError::new("argument.id.invalid").at(start)
    })
}

pub fn is_identifier_char(c: u8) -> bool {
    c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, b'_' | b':' | b'/' | b'.' | b'-')
}

/// `Identifier.parse`: namespace `[a-z0-9_.-]`, path `[a-z0-9_.-/]`.
pub fn normalize_identifier(raw: &str) -> Option<String> {
    let (ns, path) = match raw.split_once(':') {
        Some((ns, path)) => (if ns.is_empty() { "minecraft" } else { ns }, path),
        None => ("minecraft", raw),
    };
    let ns_ok = ns
        .bytes()
        .all(|c| c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, b'_' | b'.' | b'-'));
    let path_ok = path.bytes().all(|c| {
        c.is_ascii_digit() || c.is_ascii_lowercase() || matches!(c, b'_' | b'.' | b'-' | b'/')
    });
    (ns_ok && path_ok).then(|| format!("{ns}:{path}"))
}

fn world_coord(r: &mut Reader<'_>, int: bool, center: bool) -> Result<Coord> {
    if r.can_read() && r.peek() == b'^' {
        return Err(CommandError::new("argument.pos.mixed").at(r.cursor));
    }
    if !r.can_read() {
        let key = if int {
            "argument.pos.missing.int"
        } else {
            "argument.pos.missing.double"
        };
        return Err(CommandError::new(key).at(r.cursor));
    }
    let relative = r.peek() == b'~';
    if relative {
        r.skip();
    }
    let start = r.cursor;
    let has_value = r.can_read() && r.peek() != b' ';
    let mut value = if !has_value {
        0.0
    } else if int && !relative {
        f64::from(r.read_int()?)
    } else {
        r.read_double()?
    };
    if !int && !relative && center && !r.input[start..r.cursor].contains('.') && has_value {
        value += 0.5;
    }
    Ok(Coord { value, relative })
}

fn local_coord(r: &mut Reader<'_>, start: usize) -> Result<f64> {
    if !r.can_read() {
        return Err(CommandError::new("argument.pos.missing.double").at(r.cursor));
    }
    if r.peek() != b'^' {
        r.cursor = start;
        return Err(CommandError::new("argument.pos.mixed").at(start));
    }
    r.skip();
    if r.can_read() && r.peek() != b' ' {
        r.read_double()
    } else {
        Ok(0.0)
    }
}

fn space(r: &mut Reader<'_>) -> bool {
    if r.can_read() && r.peek() == b' ' {
        r.skip();
        true
    } else {
        false
    }
}

/// `Vec3Argument` / `BlockPosArgument`.
fn coords3(r: &mut Reader<'_>, int: bool, center: bool) -> Result<Coords> {
    let start = r.cursor;
    let incomplete = |r: &mut Reader<'_>| {
        r.cursor = start;
        CommandError::new("argument.pos3d.incomplete").at(start)
    };
    if r.can_read() && r.peek() == b'^' {
        let a = local_coord(r, start)?;
        if !space(r) {
            return Err(incomplete(r));
        }
        let b = local_coord(r, start)?;
        if !space(r) {
            return Err(incomplete(r));
        }
        let c = local_coord(r, start)?;
        return Ok(Coords::Local([a, b, c]));
    }
    let x = world_coord(r, int, center)?;
    if !space(r) {
        return Err(incomplete(r));
    }
    let y = world_coord(r, int, false)?;
    if !space(r) {
        return Err(incomplete(r));
    }
    let z = world_coord(r, int, center)?;
    Ok(Coords::World([x, y, z]))
}

/// `Vec2Argument` / `ColumnPosArgument` / `RotationArgument` (two world
/// coordinates; the missing axis is relative 0).
fn coords2(
    r: &mut Reader<'_>,
    int: bool,
    center: bool,
    key: &'static str,
    rotation: bool,
) -> Result<Coords> {
    let start = r.cursor;
    if !r.can_read() {
        return Err(CommandError::new(key).at(r.cursor));
    }
    let a = world_coord(r, int, center)?;
    if !space(r) {
        r.cursor = start;
        return Err(CommandError::new(key).at(start));
    }
    let b = world_coord(r, int, center)?;
    let zero = Coord {
        value: 0.0,
        relative: true,
    };
    // Rotation: (y_rot, x_rot) stored as x = x_rot, y = y_rot.
    Ok(Coords::World(if rotation {
        [b, a, zero]
    } else {
        [a, zero, b]
    }))
}

fn enum_arg(r: &mut Reader<'_>, values: &[&str]) -> Result<String> {
    let start = r.cursor;
    let s = r.read_unquoted().to_owned();
    if values.contains(&s.as_str()) {
        Ok(s)
    } else {
        r.cursor = start;
        Err(err_str("argument.enum.invalid", &s).at(start))
    }
}

/// Skips one whitespace-free token, balancing `[]`, `{}` and quotes, for
/// structured arguments SmolMC does not interpret.
fn skip_structured(r: &mut Reader<'_>) -> Result<String> {
    let start = r.cursor;
    let mut depth = 0i32;
    while r.can_read() {
        let c = r.peek();
        match c {
            b'"' | b'\'' => {
                r.skip();
                r.read_until(c)?;
                continue;
            }
            b'[' | b'{' | b'(' => depth += 1,
            b']' | b'}' | b')' => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            b' ' if depth == 0 => break,
            _ => {}
        }
        r.skip();
    }
    if depth != 0 {
        return Err(err_str("parsing.expected", "]").at(r.cursor));
    }
    Ok(r.input[start..r.cursor].to_owned())
}

/// Item / block reference: identifier (or `#tag` when allowed), optional
/// `[...]` properties or components and `{...}` NBT.
fn item_or_block(
    r: &mut Reader<'_>,
    table: &[&str],
    key: &'static str,
    tags: bool,
) -> Result<String> {
    let start = r.cursor;
    let tag = tags && r.can_read() && r.peek() == b'#';
    if tag {
        r.skip();
    }
    let id = read_identifier(r)?;
    if !tag {
        let path = id.strip_prefix("minecraft:");
        if path.is_none_or(|p| !table.contains(&p)) {
            r.cursor = start;
            return Err(err_str(key, &id).at(start));
        }
    }
    if r.can_read() && r.peek() == b'[' {
        skip_structured(r)?;
    }
    if r.can_read() && r.peek() == b'{' {
        snbt::parse_compound(r)?;
    }
    Ok(r.input[start..r.cursor].to_owned())
}

/// `ResourceOrIdArgument`: an identifier, or an inline SNBT value.
fn resource_or_inline(r: &mut Reader<'_>) -> Result<Value> {
    if r.can_read() && matches!(r.peek(), b'{' | b'[' | b'"' | b'\'') {
        return Ok(Value::Nbt(snbt::parse_value(r)?));
    }
    if r.can_read() && (r.peek().is_ascii_digit() || r.peek() == b'-') {
        return Ok(Value::Nbt(snbt::parse_value(r)?));
    }
    read_identifier(r).map(Value::Id)
}

/// A component argument: SNBT, re-encoded as the network component NBT.
fn component(r: &mut Reader<'_>) -> Result<Box<[u8]>> {
    let start = r.cursor;
    let tag = snbt::parse_value(r)?;
    match tag {
        Tag::String(_) | Tag::Compound(_) | Tag::List(_) => Ok(tag.encode().into()),
        _ => {
            r.cursor = start;
            Err(CommandError::with_args(
                "argument.component.invalid",
                vec![Arg::Str("Not a string".into())],
            )
            .at(start))
        }
    }
}

/// `ArgumentType.parse(reader, source)` for `p`. `selectors` is
/// `EntitySelectorParser.allowSelectors(source)`; `path_hint` is the node
/// name (for the one `vec3(false)` registration, `particle ... delta`).
pub fn parse(p: &Parser, r: &mut Reader<'_>, selectors: bool, path_hint: &str) -> Result<Value> {
    Ok(match p {
        Parser::Bool => Value::Bool(r.read_bool()?),
        Parser::Integer(min, max) => {
            let start = r.cursor;
            let v = r.read_int()?;
            if v < *min {
                r.cursor = start;
                return Err(CommandError::with_args(
                    "argument.integer.low",
                    vec![(*min).into(), v.into()],
                )
                .at(start));
            }
            if v > *max {
                r.cursor = start;
                return Err(CommandError::with_args(
                    "argument.integer.big",
                    vec![(*max).into(), v.into()],
                )
                .at(start));
            }
            Value::Int(v)
        }
        Parser::Long(min, max) => {
            let start = r.cursor;
            let v = r.read_long()?;
            if v < *min {
                r.cursor = start;
                return Err(CommandError::with_args(
                    "argument.long.low",
                    vec![(*min).into(), v.into()],
                )
                .at(start));
            }
            if v > *max {
                r.cursor = start;
                return Err(CommandError::with_args(
                    "argument.long.big",
                    vec![(*max).into(), v.into()],
                )
                .at(start));
            }
            Value::Long(v)
        }
        Parser::Float(min, max) => {
            let start = r.cursor;
            let v = r.read_float()?;
            if v < *min {
                r.cursor = start;
                return Err(CommandError::with_args(
                    "argument.float.low",
                    vec![(*min).into(), v.into()],
                )
                .at(start));
            }
            if v > *max {
                r.cursor = start;
                return Err(CommandError::with_args(
                    "argument.float.big",
                    vec![(*max).into(), v.into()],
                )
                .at(start));
            }
            Value::Float(v)
        }
        Parser::Double(min, max) => {
            let start = r.cursor;
            let v = r.read_double()?;
            if v < *min {
                r.cursor = start;
                return Err(CommandError::with_args(
                    "argument.double.low",
                    vec![(*min).into(), v.into()],
                )
                .at(start));
            }
            if v > *max {
                r.cursor = start;
                return Err(CommandError::with_args(
                    "argument.double.big",
                    vec![(*max).into(), v.into()],
                )
                .at(start));
            }
            Value::Double(v)
        }
        Parser::String(StrKind::Word) => Value::Str(r.read_unquoted().to_owned()),
        Parser::String(StrKind::Phrase) => Value::Str(r.read_string()?.into_owned()),
        Parser::String(StrKind::Greedy) => {
            let s = r.remaining().to_owned();
            r.cursor = r.input.len();
            Value::Str(s)
        }
        Parser::Entity { single, players } => {
            let sel = selector::parse(r, selectors)?;
            if sel.max > 1 && *single {
                let key = if *players {
                    "argument.player.toomany"
                } else {
                    "argument.entity.toomany"
                };
                r.cursor = 0;
                return Err(CommandError::new(key).at(0));
            }
            if sel.includes_entities && *players && !sel.is_self() {
                r.cursor = 0;
                return Err(CommandError::new("argument.player.entities").at(0));
            }
            Value::Selector(sel)
        }
        Parser::GameProfile => {
            if r.can_read() && r.peek() == b'@' {
                let sel = selector::parse(r, selectors)?;
                if sel.includes_entities {
                    return Err(CommandError::new("argument.player.entities").at(r.cursor));
                }
                Value::Profile(Ok(sel))
            } else {
                let start = r.cursor;
                while r.can_read() && r.peek() != b' ' {
                    r.skip();
                }
                Value::Profile(Err(r.input[start..r.cursor].to_owned()))
            }
        }
        Parser::ScoreHolder { multiple } => {
            if r.can_read() && r.peek() == b'@' {
                let sel = selector::parse(r, selectors)?;
                if !multiple && sel.max > 1 {
                    return Err(CommandError::new("argument.entity.toomany").at(r.cursor));
                }
                Value::ScoreHolder(ScoreHolder::Selector(sel))
            } else {
                let start = r.cursor;
                while r.can_read() && r.peek() != b' ' {
                    r.skip();
                }
                let text = &r.input[start..r.cursor];
                Value::ScoreHolder(if text == "*" {
                    ScoreHolder::Star
                } else {
                    ScoreHolder::Name(text.to_owned())
                })
            }
        }
        Parser::BlockPos => Value::Coords(coords3(r, true, false)?),
        Parser::Vec3 => Value::Coords(coords3(r, false, path_hint != "delta")?),
        Parser::ColumnPos => {
            Value::Coords(coords2(r, true, false, "argument.pos2d.incomplete", false)?)
        }
        Parser::Vec2 => Value::Coords(coords2(r, false, true, "argument.pos2d.incomplete", false)?),
        Parser::Rotation => Value::Coords(coords2(
            r,
            false,
            false,
            "argument.rotation.incomplete",
            true,
        )?),
        Parser::Angle => {
            if !r.can_read() {
                return Err(CommandError::new("argument.angle.incomplete").at(r.cursor));
            }
            let c = world_coord(r, false, false)?;
            if c.value.is_nan() || c.value.is_infinite() {
                return Err(CommandError::new("argument.angle.invalid").at(r.cursor));
            }
            Value::Coords(Coords::World([c, c, c]))
        }
        Parser::Time(min) => {
            let v = r.read_float()?;
            let unit = r.read_unquoted();
            let factor = match unit {
                "" | "t" => 1.0f32,
                "s" => 20.0,
                "d" => 24000.0,
                _ => return Err(CommandError::new("argument.time.invalid_unit").at(r.cursor)),
            };
            let ticks = java_round(v * factor);
            if ticks < *min {
                return Err(CommandError::with_args(
                    "argument.time.tick_count_too_low",
                    vec![(*min).into(), ticks.into()],
                )
                .at(r.cursor));
            }
            Value::Time(ticks)
        }
        Parser::GameMode => {
            let s = r.read_unquoted();
            match selector::game_mode(s) {
                Some(m) => Value::GameMode(m),
                None => return Err(err_str("argument.gamemode.invalid", s).at(r.cursor)),
            }
        }
        Parser::ResourceLocation | Parser::Dimension | Parser::ResourceKey(_) => {
            Value::Id(read_identifier(r)?)
        }
        Parser::Resource(registry) => {
            // `ResourceArgument.parse` looks the id up while parsing.
            let id = read_identifier(r)?;
            if !resource_exists(registry, &id) {
                return Err(CommandError::with_args(
                    "argument.resource.not_found",
                    vec![Arg::Str(id.into()), Arg::Str(registry.to_string().into())],
                )
                .at(r.cursor));
            }
            Value::Id(id)
        }
        Parser::ResourceOrTag(_) | Parser::ResourceOrTagKey(_) | Parser::Function => {
            if r.can_read() && r.peek() == b'#' {
                r.skip();
                Value::Tag(read_identifier(r)?)
            } else {
                Value::Id(read_identifier(r)?)
            }
        }
        Parser::ResourceSelector(_) => {
            let start = r.cursor;
            while r.can_read() && r.peek() != b' ' {
                r.skip();
            }
            Value::Raw(r.input[start..r.cursor].to_owned())
        }
        Parser::Message => {
            let remaining = r.remaining();
            let len = utf16_len(remaining);
            if len > 256 {
                return Err(CommandError::with_args(
                    "argument.message.too_long",
                    vec![(len as i32).into(), 256i32.into()],
                ));
            }
            let offset = r.cursor;
            let text = remaining.to_owned();
            let mut parts = Vec::new();
            if !selectors {
                r.cursor = r.input.len();
            } else {
                while r.can_read() {
                    if r.peek() == b'@' {
                        let start = r.cursor;
                        match selector::parse(r, true) {
                            Ok(sel) => parts.push((start - offset, r.cursor - offset, sel)),
                            Err(e) => {
                                let key = match &e.message.content {
                                    smolmc_protocol_777::text::Content::Translatable {
                                        key,
                                        ..
                                    } => &**key,
                                    _ => "",
                                };
                                if key != "argument.entity.selector.missing"
                                    && key != "argument.entity.selector.unknown"
                                {
                                    return Err(e);
                                }
                                r.cursor = start + 1;
                            }
                        }
                    } else {
                        r.skip();
                    }
                }
            }
            Value::Message(Message { text, parts })
        }
        Parser::Component => Value::Component(component(r)?),
        Parser::Style | Parser::NbtTag => Value::Nbt(snbt::parse_value(r)?),
        Parser::NbtCompound => Value::Nbt(snbt::parse_compound(r)?),
        Parser::IntRange => {
            let (a, b) = selector::range_i64(r)?;
            Value::IntRange(a, b)
        }
        Parser::FloatRange => {
            let (a, b) = selector::range_f64(r)?;
            Value::FloatRange(a, b)
        }
        Parser::TeamColor => {
            let start = r.cursor;
            let s = r.read_unquoted();
            match s {
                "reset" => Value::Raw("reset".into()),
                _ => match Color::from_name(s) {
                    Some(c) => Value::Color(c),
                    None => {
                        r.cursor = start;
                        return Err(err_str("argument.color.invalid", s).at(start));
                    }
                },
            }
        }
        Parser::HexColor => {
            let start = r.cursor;
            let s = r.read_unquoted();
            if s.len() == 6
                && let Ok(v) = u32::from_str_radix(s, 16)
            {
                Value::Color(Color::Rgb(v))
            } else {
                r.cursor = start;
                return Err(err_str("argument.hexcolor.invalid", s).at(start));
            }
        }
        Parser::Swizzle => {
            let start = r.cursor;
            let mut seen = [false; 3];
            while r.can_read() && r.peek() != b' ' {
                let c = r.peek();
                let i = match c {
                    b'x' => 0,
                    b'y' => 1,
                    b'z' => 2,
                    _ => usize::MAX,
                };
                if i == usize::MAX || seen[i] {
                    return Err(CommandError::new("arguments.swizzle.invalid").at(r.cursor));
                }
                seen[i] = true;
                r.skip();
            }
            Value::Raw(r.input[start..r.cursor].to_owned())
        }
        Parser::Uuid => {
            let start = r.cursor;
            while r.can_read() && (r.peek().is_ascii_hexdigit() || r.peek() == b'-') {
                r.skip();
            }
            match selector::parse_uuid(&r.input[start..r.cursor]) {
                Some(u) => Value::Uuid(u),
                None => return Err(CommandError::new("argument.uuid.invalid").at(start)),
            }
        }
        Parser::Objective | Parser::Team => Value::Str(r.read_unquoted().to_owned()),
        Parser::EntityAnchor => {
            let start = r.cursor;
            let s = r.read_unquoted();
            if s != "eyes" && s != "feet" {
                r.cursor = start;
                return Err(err_str("argument.anchor.invalid", s).at(start));
            }
            Value::Str(s.to_owned())
        }
        Parser::Heightmap => Value::Str(enum_arg(
            r,
            &[
                "world_surface_wg",
                "world_surface",
                "ocean_floor_wg",
                "ocean_floor",
                "motion_blocking",
                "motion_blocking_no_leaves",
            ],
        )?),
        Parser::TemplateMirror => Value::Str(enum_arg(r, &["none", "left_right", "front_back"])?),
        Parser::TemplateRotation => Value::Str(enum_arg(
            r,
            &["none", "clockwise_90", "180", "counterclockwise_90"],
        )?),
        Parser::SwingAnimation => Value::Str(enum_arg(r, &["mainhand", "offhand"])?),
        Parser::ScoreboardSlot => {
            // `ScoreboardSlotArgument.parse`: `DisplaySlot.CODEC.byName`.
            let name = r.read_unquoted();
            if !super::scoreboard::SLOTS.contains(&name) {
                return Err(err_str("argument.scoreboardDisplaySlot.invalid", name).at(r.cursor));
            }
            Value::Str(name.to_owned())
        }
        Parser::ObjectiveCriteria => {
            // `ObjectiveCriteriaArgument.parse`: up to the next space, then
            // `ObjectiveCriteria.byName`.
            let start = r.cursor;
            while r.can_read() && r.peek() != b' ' {
                r.skip();
            }
            let id = &r.input[start..r.cursor];
            if super::scoreboard::Criteria::parse(id).is_none() {
                r.cursor = start;
                return Err(err_str("argument.criteria.invalid", id).at(start));
            }
            Value::Str(id.to_owned())
        }
        Parser::Operation => {
            let start = r.cursor;
            while r.can_read() && r.peek() != b' ' {
                r.skip();
            }
            let op = &r.input[start..r.cursor];
            if !matches!(
                op,
                "=" | "+=" | "-=" | "*=" | "/=" | "%=" | "<" | ">" | "><"
            ) {
                return Err(CommandError::new("arguments.operation.invalid").at(r.cursor));
            }
            Value::Str(op.to_owned())
        }
        Parser::ItemSlot | Parser::ItemSlots => Value::Str(r.read_unquoted().to_owned()),
        Parser::ItemStack => {
            // `ItemParser`: the id, then the component list converted by
            // each component's codec (errors at their cursor).
            let start = r.cursor;
            let id = read_identifier(r)?;
            let path = id.strip_prefix("minecraft:");
            if path.is_none_or(|p| !registries::ITEMS.contains(&p)) {
                r.cursor = start;
                return Err(err_str("argument.item.id.invalid", &id).at(start));
            }
            if r.can_read() && r.peek() == b'[' {
                let mut scratch = super::item_arg::ItemInput {
                    id,
                    item_id: 0,
                    damage: 0,
                    patch: Default::default(),
                };
                super::item_arg::read_components(r, &mut scratch)?;
            }
            if r.can_read() && r.peek() == b'{' {
                snbt::parse_compound(r)?;
            }
            Value::Item(r.input[start..r.cursor].to_owned())
        }
        Parser::ItemPredicate => {
            if r.can_read() && r.peek() == b'*' {
                r.skip();
                if r.can_read() && r.peek() == b'[' {
                    skip_structured(r)?;
                }
                Value::Item("*".into())
            } else {
                Value::Item(item_or_block(
                    r,
                    registries::ITEMS,
                    "argument.item.id.invalid",
                    true,
                )?)
            }
        }
        Parser::BlockState => Value::Item(item_or_block(
            r,
            registries::BLOCKS,
            "argument.block.id.invalid",
            false,
        )?),
        Parser::BlockPredicate => Value::Item(item_or_block(
            r,
            registries::BLOCKS,
            "argument.block.id.invalid",
            true,
        )?),
        Parser::Particle => {
            let start = r.cursor;
            let id = read_identifier(r)?;
            if id
                .strip_prefix("minecraft:")
                .is_none_or(|p| !registries::PARTICLE_TYPES.contains(&p))
            {
                r.cursor = start;
                return Err(err_str("particle.notFound", &id).at(start));
            }
            if r.can_read() && r.peek() == b'{' {
                snbt::parse_compound(r)?;
            }
            Value::Id(id)
        }
        Parser::LootTable
        | Parser::LootPredicate
        | Parser::LootModifier
        | Parser::ContextFloatProvider
        | Parser::ContextIntProvider
        | Parser::Dialog
        | Parser::Feature => resource_or_inline(r)?,
        Parser::NbtPath | Parser::SlotSource => Value::Raw(skip_structured(r)?),
    })
}

/// Registry membership for the `resource` arguments SmolMC can check;
/// other registries accept any identifier (resolved by the handler).
fn resource_exists(registry: &str, id: &str) -> bool {
    let Some(path) = id.strip_prefix("minecraft:") else {
        return !matches!(
            registry,
            "minecraft:entity_type"
                | "minecraft:mob_effect"
                | "minecraft:timeline"
                | "minecraft:world_clock"
                | "minecraft:damage_type"
        );
    };
    match registry {
        "minecraft:damage_type" => crate::damage::id(path).is_some(),
        "minecraft:entity_type" => registries::ENTITY_TYPES.contains(&path),
        "minecraft:mob_effect" => registries::MOB_EFFECTS.contains(&path),
        // `data/minecraft/timeline/*.json`, `data/minecraft/world_clock/*.json`.
        "minecraft:timeline" => matches!(path, "day" | "early_game" | "moon" | "villager_schedule"),
        "minecraft:world_clock" => matches!(path, "overworld" | "the_end"),
        _ => true,
    }
}

/// Java `Math.round(float)`.
fn java_round(v: f32) -> i32 {
    if v.is_nan() {
        return 0;
    }
    (f64::from(v) + 0.5)
        .floor()
        .clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}
