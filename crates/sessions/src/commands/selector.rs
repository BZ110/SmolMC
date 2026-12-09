//! Entity selectors (`commands/arguments/selector/EntitySelectorParser.java`,
//! `selector/options/EntitySelectorOptions.java`, `EntitySelector.java`).
//!
//! Parsing is complete for the vanilla syntax and error keys, including
//! every option. Resolution covers online players (SmolMC keeps no
//! selectable non-player entity directory for commands yet): `@e`, `@n`
//! and `type=` resolve against players only, and options that need data
//! SmolMC does not model (scores, advancements, nbt, predicate, tag, team,
//! level) match nothing unless inverted.
use super::reader::{CommandError, Reader, Result, err_str};
use super::{registries, snbt};
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Arbitrary,
    Nearest,
    Furthest,
    Random,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    Name(String, bool),
    GameMode(u8, bool),
    Team(String, bool),
    Type(String, bool),
    TypeTag(String, bool),
    Tag(String, bool),
    /// Data SmolMC does not model: matches nothing (or everything when
    /// inverted).
    Unmodelled(bool),
    /// `scores={objective=range,...}`: every objective must exist and the
    /// entity's score in it must lie in the range.
    Scores(Vec<(String, Option<i64>, Option<i64>)>),
    Level(Option<i64>, Option<i64>),
    XRot(Option<f64>, Option<f64>),
    YRot(Option<f64>, Option<f64>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    pub max: i32,
    pub includes_entities: bool,
    pub current: bool,
    pub world_limited: bool,
    pub order: Order,
    pub player_name: Option<String>,
    pub uuid: Option<[u8; 16]>,
    pub uses_selector: bool,
    pub players_only_type: bool,
    pub distance: Option<(Option<f64>, Option<f64>)>,
    pub pos: [Option<f64>; 3],
    pub delta: [Option<f64>; 3],
    pub filters: Vec<Filter>,
}

impl Selector {
    /// `EntitySelector.isSelfSelector`.
    pub fn is_self(&self) -> bool {
        self.current && self.player_name.is_none() && self.uuid.is_none()
    }
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Limitation {
    #[default]
    None,
    Single,
    Multiple,
}

#[derive(Default)]
struct Invertable {
    state: Limitation,
    tags: Vec<String>,
}

impl Invertable {
    fn can_element(&self, inverted: bool) -> bool {
        if inverted {
            self.state != Limitation::Single
        } else {
            self.state == Limitation::None
        }
    }
    fn can_any(&self) -> bool {
        self.state != Limitation::Single
    }
    fn mark(&mut self, inverted: bool) {
        self.state = if inverted {
            Limitation::Multiple
        } else {
            Limitation::Single
        };
    }
}

struct Parser<'r, 'a> {
    r: &'r mut Reader<'a>,
    allow: bool,
    sel: Selector,
    limited: bool,
    sorted: bool,
    scores: bool,
    advancements: bool,
    name: Invertable,
    gamemode: Invertable,
    team: Invertable,
    ty: Invertable,
    level: bool,
    rot: [bool; 2],
}

/// `EntitySelectorParser.parse` with `allowSelectors`.
pub fn parse(r: &mut Reader<'_>, allow: bool) -> Result<Selector> {
    let mut p = Parser {
        r,
        allow,
        sel: Selector {
            max: 0,
            includes_entities: false,
            current: false,
            world_limited: false,
            order: Order::Arbitrary,
            player_name: None,
            uuid: None,
            uses_selector: false,
            players_only_type: false,
            distance: None,
            pos: [None; 3],
            delta: [None; 3],
            filters: Vec::new(),
        },
        limited: false,
        sorted: false,
        scores: false,
        advancements: false,
        name: Invertable::default(),
        gamemode: Invertable::default(),
        team: Invertable::default(),
        ty: Invertable::default(),
        level: false,
        rot: [false; 2],
    };
    if p.r.can_read() && p.r.peek() == b'@' {
        if !p.allow {
            return Err(CommandError::new("argument.entity.selector.not_allowed").at(p.r.cursor));
        }
        p.r.skip();
        p.parse_selector()?;
    } else {
        p.parse_name_or_uuid()?;
    }
    Ok(p.sel)
}

/// `UUID.fromString` (lenient Java form: five hex groups).
pub fn parse_uuid(s: &str) -> Option<[u8; 16]> {
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 5 || s.len() > 36 {
        return None;
    }
    let mut v = [0u64; 5];
    for (i, p) in parts.iter().enumerate() {
        if p.is_empty() || p.len() > 16 {
            return None;
        }
        v[i] = u64::from_str_radix(p, 16).ok()?;
    }
    let msb = (v[0] << 32) | ((v[1] & 0xffff) << 16) | (v[2] & 0xffff);
    let lsb = ((v[3] & 0xffff) << 48) | (v[4] & 0xffff_ffff_ffff);
    let mut out = [0u8; 16];
    out[..8].copy_from_slice(&msb.to_be_bytes());
    out[8..].copy_from_slice(&lsb.to_be_bytes());
    Some(out)
}

impl Parser<'_, '_> {
    fn parse_name_or_uuid(&mut self) -> Result<()> {
        let start = self.r.cursor;
        let name = self.r.read_string()?;
        if let Some(uuid) = parse_uuid(&name) {
            self.sel.uuid = Some(uuid);
            self.sel.includes_entities = true;
        } else {
            if name.is_empty() || super::reader::utf16_len(&name) > 16 {
                self.r.cursor = start;
                return Err(CommandError::new("argument.entity.invalid").at(start));
            }
            self.sel.includes_entities = false;
            self.sel.player_name = Some(name.into_owned());
        }
        self.sel.max = 1;
        Ok(())
    }

    fn limit_to_player(&mut self) {
        self.sel.players_only_type = true;
    }

    fn parse_selector(&mut self) -> Result<()> {
        self.sel.uses_selector = true;
        if !self.r.can_read() {
            return Err(CommandError::new("argument.entity.selector.missing").at(self.r.cursor));
        }
        let start = self.r.cursor;
        let c = self.r.read_char();
        match c {
            'a' => {
                self.sel.max = i32::MAX;
                self.limit_to_player();
            }
            'e' => {
                self.sel.max = i32::MAX;
                self.sel.includes_entities = true;
            }
            'n' => {
                self.sel.max = 1;
                self.sel.includes_entities = true;
                self.sel.order = Order::Nearest;
            }
            'p' => {
                self.sel.max = 1;
                self.sel.order = Order::Nearest;
                self.limit_to_player();
            }
            'r' => {
                self.sel.max = 1;
                self.sel.order = Order::Random;
                self.limit_to_player();
            }
            's' => {
                self.sel.max = 1;
                self.sel.includes_entities = true;
                self.sel.current = true;
            }
            other => {
                self.r.cursor = start;
                return Err(
                    err_str("argument.entity.selector.unknown", &format!("@{other}")).at(start),
                );
            }
        }
        if self.r.can_read() && self.r.peek() == b'[' {
            self.r.skip();
            self.parse_options()?;
        }
        Ok(())
    }

    fn parse_options(&mut self) -> Result<()> {
        self.r.skip_whitespace();
        loop {
            if self.r.can_read() && self.r.peek() != b']' {
                self.r.skip_whitespace();
                let start = self.r.cursor;
                let key = self.r.read_string()?.into_owned();
                self.check_option(&key, start)?;
                self.r.skip_whitespace();
                if !self.r.can_read() || self.r.peek() != b'=' {
                    self.r.cursor = start;
                    return Err(err_str("argument.entity.options.valueless", &key).at(start));
                }
                self.r.skip();
                self.r.skip_whitespace();
                self.option(&key)?;
                self.r.skip_whitespace();
                if !self.r.can_read() {
                    continue;
                }
                if self.r.peek() == b',' {
                    self.r.skip();
                    continue;
                }
                if self.r.peek() != b']' {
                    return Err(
                        CommandError::new("argument.entity.options.unterminated").at(self.r.cursor)
                    );
                }
            }
            if self.r.can_read() {
                self.r.skip();
                return Ok(());
            }
            return Err(CommandError::new("argument.entity.options.unterminated").at(self.r.cursor));
        }
    }

    fn rollback(&mut self, start: usize, e: CommandError) -> CommandError {
        self.r.cursor = start;
        e.at(start)
    }

    /// `EntitySelectorOptions.get`: unknown / inapplicable keys.
    fn check_option(&mut self, key: &str, start: usize) -> Result<()> {
        let usable = match key {
            "name" => self.name.can_any(),
            "distance" => self.sel.distance.is_none(),
            "level" => !self.level,
            "x" => self.sel.pos[0].is_none(),
            "y" => self.sel.pos[1].is_none(),
            "z" => self.sel.pos[2].is_none(),
            "dx" => self.sel.delta[0].is_none(),
            "dy" => self.sel.delta[1].is_none(),
            "dz" => self.sel.delta[2].is_none(),
            "x_rotation" => !self.rot[0],
            "y_rotation" => !self.rot[1],
            "limit" => !self.sel.current && !self.limited,
            "sort" => !self.sel.current && !self.sorted,
            "gamemode" => self.gamemode.can_any(),
            "team" => self.team.can_any(),
            "type" => self.ty.can_any(),
            "tag" | "nbt" | "predicate" => true,
            "scores" => !self.scores,
            "advancements" => !self.advancements,
            _ => {
                return Err(self.rollback(start, err_str("argument.entity.options.unknown", key)));
            }
        };
        if !usable {
            return Err(self.rollback(start, err_str("argument.entity.options.inapplicable", key)));
        }
        Ok(())
    }

    fn invert(&mut self) -> bool {
        self.r.skip_whitespace();
        if self.r.can_read() && self.r.peek() == b'!' {
            self.r.skip();
            self.r.skip_whitespace();
            return true;
        }
        false
    }

    fn option(&mut self, key: &str) -> Result<()> {
        match key {
            "name" => {
                let start = self.r.cursor;
                let inv = self.invert();
                let name = self.r.read_string()?.into_owned();
                if !self.name.can_element(inv) {
                    return Err(self.rollback(
                        start,
                        err_str("argument.entity.options.inapplicable", "name"),
                    ));
                }
                self.name.mark(inv);
                self.sel.filters.push(Filter::Name(name, inv));
            }
            "distance" => {
                let start = self.r.cursor;
                let (min, max) = range_f64(self.r)?;
                if min.is_some_and(|v| v < 0.0) || max.is_some_and(|v| v < 0.0) {
                    return Err(self.rollback(
                        start,
                        CommandError::new("argument.entity.options.distance.negative"),
                    ));
                }
                self.sel.distance = Some((min, max));
                self.sel.world_limited = true;
            }
            "level" => {
                let start = self.r.cursor;
                let (min, max) = range_i64(self.r)?;
                if min.is_some_and(|v| v < 0) || max.is_some_and(|v| v < 0) {
                    return Err(self.rollback(
                        start,
                        CommandError::new("argument.entity.options.level.negative"),
                    ));
                }
                self.level = true;
                self.sel.includes_entities = false;
                self.sel.filters.push(Filter::Level(min, max));
            }
            "x" | "y" | "z" => {
                self.sel.world_limited = true;
                let i = (key.as_bytes()[0] - b'x') as usize;
                self.sel.pos[i] = Some(self.r.read_double()?);
            }
            "dx" | "dy" | "dz" => {
                self.sel.world_limited = true;
                let i = (key.as_bytes()[1] - b'x') as usize;
                self.sel.delta[i] = Some(self.r.read_double()?);
            }
            "x_rotation" | "y_rotation" => {
                let (min, max) = range_degrees(self.r)?;
                let i = usize::from(key.starts_with('y'));
                self.rot[i] = true;
                self.sel.filters.push(if i == 0 {
                    Filter::XRot(min, max)
                } else {
                    Filter::YRot(min, max)
                });
            }
            "limit" => {
                let start = self.r.cursor;
                let n = self.r.read_int()?;
                if n < 1 {
                    return Err(self.rollback(
                        start,
                        CommandError::new("argument.entity.options.limit.toosmall"),
                    ));
                }
                self.sel.max = n;
                self.limited = true;
            }
            "sort" => {
                let start = self.r.cursor;
                let name = self.r.read_unquoted();
                self.sel.order = match name {
                    "nearest" => Order::Nearest,
                    "furthest" => Order::Furthest,
                    "random" => Order::Random,
                    "arbitrary" => Order::Arbitrary,
                    _ => {
                        return Err(self.rollback(
                            start,
                            err_str("argument.entity.options.sort.irreversible", name),
                        ));
                    }
                };
                self.sorted = true;
            }
            "gamemode" => {
                let start = self.r.cursor;
                let inv = self.invert();
                if !self.gamemode.can_element(inv) {
                    return Err(self.rollback(
                        start,
                        err_str("argument.entity.options.inapplicable", "gamemode"),
                    ));
                }
                let name = self.r.read_unquoted();
                let Some(mode) = game_mode(name) else {
                    return Err(
                        self.rollback(start, err_str("argument.entity.options.mode.invalid", name))
                    );
                };
                self.sel.includes_entities = false;
                self.sel.filters.push(Filter::GameMode(mode, inv));
                self.gamemode.mark(inv);
            }
            "team" => {
                let start = self.r.cursor;
                let inv = self.invert();
                let name = self.r.read_unquoted().to_owned();
                if !self.team.can_element(inv) {
                    return Err(self.rollback(
                        start,
                        err_str("argument.entity.options.inapplicable", "team"),
                    ));
                }
                self.sel.filters.push(Filter::Team(name, inv));
                self.team.mark(inv);
            }
            "type" => {
                let start = self.r.cursor;
                let inv = self.invert();
                self.r.skip_whitespace();
                if self.r.can_read() && self.r.peek() == b'#' {
                    self.r.skip();
                    self.r.skip_whitespace();
                    if !self.ty.can_any() {
                        return Err(self.rollback(
                            start,
                            err_str("argument.entity.options.inapplicable", "type"),
                        ));
                    }
                    let id = super::args::read_identifier(self.r)?;
                    if self.ty.tags.contains(&id) {
                        return Err(self.rollback(
                            start,
                            err_str("argument.entity.options.inapplicable", "type"),
                        ));
                    }
                    self.ty.tags.push(id.clone());
                    self.ty.state = Limitation::Multiple;
                    self.sel.filters.push(Filter::TypeTag(id, inv));
                } else {
                    if !self.ty.can_element(inv) {
                        return Err(self.rollback(
                            start,
                            err_str("argument.entity.options.inapplicable", "type"),
                        ));
                    }
                    let id = super::args::read_identifier(self.r)?;
                    let path = id.strip_prefix("minecraft:").unwrap_or("\u{0}");
                    if !registries::ENTITY_TYPES.contains(&path) {
                        return Err(self.rollback(
                            start,
                            err_str("argument.entity.options.type.invalid", &id),
                        ));
                    }
                    if path == "player" && !inv {
                        self.sel.includes_entities = false;
                    }
                    if !inv {
                        self.sel.players_only_type = path == "player";
                    }
                    self.ty.mark(inv);
                    self.sel.filters.push(Filter::Type(path.to_owned(), inv));
                }
            }
            "tag" => {
                let inv = self.invert();
                let tag = self.r.read_unquoted().to_owned();
                self.sel.filters.push(Filter::Tag(tag, inv));
            }
            "nbt" => {
                let inv = self.invert();
                snbt::parse_compound(self.r)?;
                self.sel.filters.push(Filter::Unmodelled(inv));
            }
            "scores" => {
                self.r.expect(b'{')?;
                self.r.skip_whitespace();
                let mut expected: Vec<(String, Option<i64>, Option<i64>)> = Vec::new();
                while self.r.can_read() && self.r.peek() != b'}' {
                    self.r.skip_whitespace();
                    let name = self.r.read_unquoted().to_owned();
                    self.r.skip_whitespace();
                    self.r.expect(b'=')?;
                    self.r.skip_whitespace();
                    let (min, max) = range_i64(self.r)?;
                    // `HashMap.put`: a repeated objective keeps the last range.
                    expected.retain(|(n, _, _)| *n != name);
                    expected.push((name, min, max));
                    self.r.skip_whitespace();
                    if self.r.can_read() && self.r.peek() == b',' {
                        self.r.skip();
                    }
                }
                self.r.expect(b'}')?;
                if !expected.is_empty() {
                    self.sel.filters.push(Filter::Scores(expected));
                }
                self.scores = true;
            }
            "advancements" => {
                self.r.expect(b'{')?;
                self.r.skip_whitespace();
                let mut any = false;
                while self.r.can_read() && self.r.peek() != b'}' {
                    self.r.skip_whitespace();
                    super::args::read_identifier(self.r)?;
                    self.r.skip_whitespace();
                    self.r.expect(b'=')?;
                    self.r.skip_whitespace();
                    if self.r.can_read() && self.r.peek() == b'{' {
                        self.r.skip_whitespace();
                        self.r.expect(b'{')?;
                        self.r.skip_whitespace();
                        while self.r.can_read() && self.r.peek() != b'}' {
                            self.r.skip_whitespace();
                            self.r.read_unquoted();
                            self.r.skip_whitespace();
                            self.r.expect(b'=')?;
                            self.r.skip_whitespace();
                            self.r.read_bool()?;
                            self.r.skip_whitespace();
                            if self.r.can_read() && self.r.peek() == b',' {
                                self.r.skip();
                            }
                        }
                        self.r.skip_whitespace();
                        self.r.expect(b'}')?;
                        self.r.skip_whitespace();
                    } else {
                        self.r.read_bool()?;
                    }
                    any = true;
                    self.r.skip_whitespace();
                    if self.r.can_read() && self.r.peek() == b',' {
                        self.r.skip();
                    }
                }
                self.r.expect(b'}')?;
                if any {
                    self.sel.filters.push(Filter::Unmodelled(false));
                    self.sel.includes_entities = false;
                }
                self.advancements = true;
            }
            "predicate" => {
                let inv = self.invert();
                super::args::read_identifier(self.r)?;
                self.sel.filters.push(Filter::Unmodelled(inv));
            }
            _ => unreachable!(),
        }
        Ok(())
    }
}

/// `GameType.byName` (lower-case names only).
pub fn game_mode(name: &str) -> Option<u8> {
    match name {
        "survival" => Some(0),
        "creative" => Some(1),
        "adventure" => Some(2),
        "spectator" => Some(3),
        _ => None,
    }
}

/// `MinMaxBounds.Ints.fromReader`.
pub fn range_i64(r: &mut Reader<'_>) -> Result<(Option<i64>, Option<i64>)> {
    bounds(
        r,
        |s| s.parse::<i32>().ok().map(i64::from),
        "parsing.int.invalid",
        true,
    )
}

/// `MinMaxBounds.Doubles.fromReader`.
pub fn range_f64(r: &mut Reader<'_>) -> Result<(Option<f64>, Option<f64>)> {
    bounds(r, |s| s.parse::<f64>().ok(), "parsing.double.invalid", true)
}

/// `MinMaxBounds.FloatDegrees.fromReader` (no swapped-bounds check).
pub fn range_degrees(r: &mut Reader<'_>) -> Result<(Option<f64>, Option<f64>)> {
    bounds(
        r,
        |s| s.parse::<f32>().ok().map(f64::from),
        "parsing.float.invalid",
        false,
    )
}

/// `MinMaxBounds.Bounds.fromReader`: every failure is re-thrown at the
/// start of the range.
fn bounds<T: PartialOrd + Copy>(
    r: &mut Reader<'_>,
    conv: impl Fn(&str) -> Option<T>,
    invalid: &'static str,
    check_swap: bool,
) -> Result<(Option<T>, Option<T>)> {
    if !r.can_read() {
        return Err(CommandError::new("argument.range.empty").at(r.cursor));
    }
    let start = r.cursor;
    let read = |r: &mut Reader<'_>| -> std::result::Result<Option<T>, CommandError> {
        let s = r.cursor;
        while r.can_read() && is_bounds_char(r) {
            r.cursor += 1;
        }
        let text = &r.input[s..r.cursor];
        if text.is_empty() {
            return Ok(None);
        }
        conv(text).map(Some).ok_or_else(|| err_str(invalid, text))
    };
    let result = (|| {
        let min = read(r)?;
        let max = if r.can_read_n(2) && r.peek() == b'.' && r.peek_at(1) == Some(b'.') {
            r.cursor += 2;
            read(r)?
        } else {
            min
        };
        if min.is_none() && max.is_none() {
            return Err(CommandError::new("argument.range.empty"));
        }
        Ok((min, max))
    })();
    match result {
        Ok((min, max)) => {
            if check_swap
                && let (Some(a), Some(b)) = (min, max)
                && a > b
            {
                r.cursor = start;
                return Err(CommandError::new("argument.range.swapped").at(start));
            }
            Ok((min, max))
        }
        Err(e) => {
            r.cursor = start;
            Err(e.at(start))
        }
    }
}

/// `MinMaxBounds.isAllowedInputChar`: digits, '-', and '.' unless it starts
/// the `..` separator.
fn is_bounds_char(r: &Reader<'_>) -> bool {
    let c = r.peek();
    if c == b'.' {
        return r.peek_at(1) != Some(b'.');
    }
    c.is_ascii_digit() || c == b'-'
}

/// Unused-name guard for `Cow` imports in some builds.
#[allow(dead_code)]
fn _cow(_: Cow<'_, str>) {}
