//! Protocol-777 text components in their network NBT form.
//!
//! VANILLA (26.3): `network/chat/ComponentSerialization.java` (`createCodec`:
//! a component whose `tryCollapseToString` succeeds is a bare string tag,
//! otherwise a compound of the contents' map codec, `extra` and the
//! `Style.Serializer.MAP_CODEC` fields), `network/chat/contents/
//! TranslatableContents.java` (`translate`, `fallback`, `with`; primitive
//! arguments stay primitive tags), `nbt/ListTag.java` (`write`: a list of
//! mixed tag types is written as a compound list whose non-compound
//! elements are wrapped as `{"": value}`), and `nbt/CompoundTag.java`
//! (entries live in a `java.util.HashMap`, so the wire order is the
//! HashMap's bucket order; ties keep insertion order, which is the codec
//! field order).
//!
//! The encoder writes directly into the caller's buffer. Compound key
//! order is computed from the Java `String.hashCode` of each key over a
//! fixed field table without allocating.
use crate::{ProtocolError, login::Encoder};
use std::borrow::Cow;

pub type Str = Cow<'static, str>;

/// `ChatFormatting` colours (`TextColor` names), or an RGB colour written
/// as `#RRGGBB`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Black,
    DarkBlue,
    DarkGreen,
    DarkAqua,
    DarkRed,
    DarkPurple,
    Gold,
    Gray,
    DarkGray,
    Blue,
    Green,
    Aqua,
    Red,
    LightPurple,
    Yellow,
    White,
    Rgb(u32),
}

impl Color {
    pub const NAMED: [(&'static str, Color); 16] = [
        ("black", Color::Black),
        ("dark_blue", Color::DarkBlue),
        ("dark_green", Color::DarkGreen),
        ("dark_aqua", Color::DarkAqua),
        ("dark_red", Color::DarkRed),
        ("dark_purple", Color::DarkPurple),
        ("gold", Color::Gold),
        ("gray", Color::Gray),
        ("dark_gray", Color::DarkGray),
        ("blue", Color::Blue),
        ("green", Color::Green),
        ("aqua", Color::Aqua),
        ("red", Color::Red),
        ("light_purple", Color::LightPurple),
        ("yellow", Color::Yellow),
        ("white", Color::White),
    ];
    pub fn from_name(name: &str) -> Option<Self> {
        Self::NAMED
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, c)| *c)
    }
    fn write_value(self, out: &mut Vec<u8>) {
        match self {
            Color::Rgb(rgb) => {
                let mut buf = *b"#000000";
                for (i, slot) in buf[1..].iter_mut().enumerate() {
                    let nibble = (rgb >> (20 - 4 * i)) & 0xf;
                    *slot = b"0123456789ABCDEF"[nibble as usize];
                }
                string_payload(out, std::str::from_utf8(&buf).unwrap());
            }
            named => {
                let name = Self::NAMED.iter().find(|(_, c)| *c == named).unwrap().0;
                string_payload(out, name);
            }
        }
    }
}

/// `ClickEvent` actions SmolMC emits.
#[derive(Clone, Debug, PartialEq)]
pub enum Click {
    SuggestCommand(Str),
    RunCommand(Str),
    CopyToClipboard(Str),
    OpenUrl(Str),
}

/// `HoverEvent` actions SmolMC emits.
#[derive(Clone, Debug, PartialEq)]
pub enum Hover {
    ShowText(Box<Component>),
    /// `HoverEvent.EntityTooltipInfo`: entity type id, UUID (int array) and
    /// optional name.
    ShowEntity {
        id: Str,
        uuid: [u8; 16],
        name: Option<Box<Component>>,
    },
    /// `ItemStackTemplate` without components; `count` 1 is omitted.
    ShowItem {
        id: Str,
        count: i32,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Style {
    pub color: Option<Color>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underlined: Option<bool>,
    pub strikethrough: Option<bool>,
    pub obfuscated: Option<bool>,
    pub click: Option<Click>,
    pub hover: Option<Hover>,
    pub insertion: Option<Str>,
}

impl Style {
    pub fn is_empty(&self) -> bool {
        *self == Style::default()
    }
}

/// A translation argument. Primitives are written as their own tag type
/// (`TranslatableContents.isAllowedPrimitiveArgument`).
#[derive(Clone, Debug, PartialEq)]
pub enum Arg {
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Bool(bool),
    Str(Str),
    Text(Component),
}

impl From<Component> for Arg {
    fn from(c: Component) -> Self {
        Arg::Text(c)
    }
}
impl From<i32> for Arg {
    fn from(v: i32) -> Self {
        Arg::Int(v)
    }
}
impl From<i64> for Arg {
    fn from(v: i64) -> Self {
        Arg::Long(v)
    }
}
impl From<f32> for Arg {
    fn from(v: f32) -> Self {
        Arg::Float(v)
    }
}
impl From<f64> for Arg {
    fn from(v: f64) -> Self {
        Arg::Double(v)
    }
}
impl From<&'static str> for Arg {
    fn from(v: &'static str) -> Self {
        Arg::Str(Cow::Borrowed(v))
    }
}
impl From<String> for Arg {
    fn from(v: String) -> Self {
        Arg::Str(Cow::Owned(v))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Literal(Str),
    Translatable {
        key: Str,
        args: Vec<Arg>,
    },
    /// A complete, already encoded network NBT component (tag id included),
    /// e.g. a parsed `component` command argument. Style and siblings of a
    /// raw component are ignored.
    Raw(Box<[u8]>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub content: Content,
    pub style: Style,
    pub extra: Vec<Component>,
}

impl Component {
    pub fn literal(text: impl Into<Str>) -> Self {
        Self {
            content: Content::Literal(text.into()),
            style: Style::default(),
            extra: Vec::new(),
        }
    }
    /// `Component.empty()`.
    pub fn empty() -> Self {
        Self::literal("")
    }
    pub fn translatable(key: impl Into<Str>, args: Vec<Arg>) -> Self {
        Self {
            content: Content::Translatable {
                key: key.into(),
                args,
            },
            style: Style::default(),
            extra: Vec::new(),
        }
    }
    pub fn key(key: &'static str) -> Self {
        Self::translatable(key, Vec::new())
    }
    pub fn raw(tag: Box<[u8]>) -> Self {
        Self {
            content: Content::Raw(tag),
            style: Style::default(),
            extra: Vec::new(),
        }
    }
    pub fn append(mut self, child: Component) -> Self {
        self.extra.push(child);
        self
    }
    pub fn push(&mut self, child: Component) {
        self.extra.push(child);
    }
    pub fn color(mut self, color: Color) -> Self {
        self.style.color = Some(color);
        self
    }
    pub fn bold(mut self) -> Self {
        self.style.bold = Some(true);
        self
    }
    pub fn italic(mut self) -> Self {
        self.style.italic = Some(true);
        self
    }
    pub fn underlined(mut self) -> Self {
        self.style.underlined = Some(true);
        self
    }
    pub fn click(mut self, click: Click) -> Self {
        self.style.click = Some(click);
        self
    }
    pub fn hover(mut self, hover: Hover) -> Self {
        self.style.hover = Some(hover);
        self
    }
    pub fn insertion(mut self, text: impl Into<Str>) -> Self {
        self.style.insertion = Some(text.into());
        self
    }
    /// `Component.tryCollapseToString`.
    pub fn collapsed(&self) -> Option<&str> {
        match &self.content {
            Content::Literal(t) if self.extra.is_empty() && self.style.is_empty() => Some(t),
            _ => None,
        }
    }
    /// Root tag type of the network form.
    fn tag_type(&self) -> u8 {
        match &self.content {
            Content::Raw(b) => b.first().copied().unwrap_or(0),
            _ if self.collapsed().is_some() => TAG_STRING,
            _ => TAG_COMPOUND,
        }
    }
    /// Writes the anonymous network NBT (tag id, then payload).
    pub fn write_nbt(&self, out: &mut Vec<u8>) {
        if let Content::Raw(b) = &self.content {
            out.extend_from_slice(b);
            return;
        }
        out.push(self.tag_type());
        self.write_payload(out);
    }
    pub fn to_nbt(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(64);
        self.write_nbt(&mut out);
        out
    }
    fn write_payload(&self, out: &mut Vec<u8>) {
        match &self.content {
            Content::Raw(b) => out.extend_from_slice(&b[1..]),
            _ => {
                if let Some(text) = self.collapsed() {
                    string_payload(out, text);
                } else {
                    self.write_compound(out);
                }
            }
        }
    }
    fn write_compound(&self, out: &mut Vec<u8>) {
        // Field table in codec insertion order: contents fields, `extra`,
        // then `Style.Serializer.MAP_CODEC` (shadow_color and font are
        // never emitted by SmolMC).
        let mut present = [Field::Text; 16];
        let mut n = 0;
        let mut add = |f: Field| {
            present[n] = f;
            n += 1;
        };
        match &self.content {
            Content::Literal(_) => add(Field::Text),
            Content::Translatable { args, .. } => {
                add(Field::Translate);
                if !args.is_empty() {
                    add(Field::With);
                }
            }
            Content::Raw(_) => unreachable!(),
        }
        if !self.extra.is_empty() {
            add(Field::Extra);
        }
        let s = &self.style;
        if s.color.is_some() {
            add(Field::Color);
        }
        if s.bold.is_some() {
            add(Field::Bold);
        }
        if s.italic.is_some() {
            add(Field::Italic);
        }
        if s.underlined.is_some() {
            add(Field::Underlined);
        }
        if s.strikethrough.is_some() {
            add(Field::Strikethrough);
        }
        if s.obfuscated.is_some() {
            add(Field::Obfuscated);
        }
        if s.click.is_some() {
            add(Field::ClickEvent);
        }
        if s.hover.is_some() {
            add(Field::HoverEvent);
        }
        if s.insertion.is_some() {
            add(Field::Insertion);
        }
        let order = hashmap_order(&present[..n], |f| f.key());
        for &i in &order.0[..n] {
            self.write_field(present[i as usize], out);
        }
        out.push(TAG_END);
    }
    fn write_field(&self, field: Field, out: &mut Vec<u8>) {
        let s = &self.style;
        let flag = |out: &mut Vec<u8>, key: &str, v: Option<bool>| {
            named(out, TAG_BYTE, key);
            out.push(u8::from(v.unwrap_or(false)));
        };
        match field {
            Field::Text => {
                let Content::Literal(t) = &self.content else {
                    unreachable!()
                };
                named(out, TAG_STRING, "text");
                string_payload(out, t);
            }
            Field::Translate => {
                let Content::Translatable { key, .. } = &self.content else {
                    unreachable!()
                };
                named(out, TAG_STRING, "translate");
                string_payload(out, key);
            }
            Field::With => {
                let Content::Translatable { args, .. } = &self.content else {
                    unreachable!()
                };
                write_list(out, "with", args, arg_tag_type, write_arg_payload);
            }
            Field::Extra => {
                write_list(out, "extra", &self.extra, Component::tag_type, |o, c| {
                    c.write_payload(o)
                });
            }
            Field::Color => {
                named(out, TAG_STRING, "color");
                s.color.unwrap().write_value(out);
            }
            Field::Bold => flag(out, "bold", s.bold),
            Field::Italic => flag(out, "italic", s.italic),
            Field::Underlined => flag(out, "underlined", s.underlined),
            Field::Strikethrough => flag(out, "strikethrough", s.strikethrough),
            Field::Obfuscated => flag(out, "obfuscated", s.obfuscated),
            Field::ClickEvent => {
                named(out, TAG_COMPOUND, "click_event");
                let (action, key, value) = match s.click.as_ref().unwrap() {
                    Click::SuggestCommand(c) => ("suggest_command", "command", c),
                    Click::RunCommand(c) => ("run_command", "command", c),
                    Click::CopyToClipboard(v) => ("copy_to_clipboard", "value", v),
                    Click::OpenUrl(u) => ("open_url", "url", u),
                };
                let keys = ["action", key];
                let order = hashmap_order(&keys, |k| *k);
                for &i in &order.0[..2] {
                    named(out, TAG_STRING, keys[i as usize]);
                    string_payload(out, if i == 0 { action } else { value });
                }
                out.push(TAG_END);
            }
            Field::HoverEvent => {
                named(out, TAG_COMPOUND, "hover_event");
                write_hover(s.hover.as_ref().unwrap(), out);
            }
            Field::Insertion => {
                named(out, TAG_STRING, "insertion");
                string_payload(out, s.insertion.as_deref().unwrap());
            }
        }
    }
    /// Plain, untranslated rendering for logs: literal text, and
    /// `key[arg, ...]` for translations.
    pub fn plain(&self) -> String {
        let mut s = String::new();
        self.plain_into(&mut s);
        s
    }
    fn plain_into(&self, s: &mut String) {
        match &self.content {
            Content::Literal(t) => s.push_str(t),
            Content::Translatable { key, args } => {
                s.push_str(key);
                if !args.is_empty() {
                    s.push('[');
                    for (i, a) in args.iter().enumerate() {
                        if i > 0 {
                            s.push_str(", ");
                        }
                        match a {
                            Arg::Int(v) => s.push_str(&v.to_string()),
                            Arg::Long(v) => s.push_str(&v.to_string()),
                            Arg::Float(v) => s.push_str(&v.to_string()),
                            Arg::Double(v) => s.push_str(&v.to_string()),
                            Arg::Bool(v) => s.push_str(&v.to_string()),
                            Arg::Str(v) => s.push_str(v),
                            Arg::Text(c) => c.plain_into(s),
                        }
                    }
                    s.push(']');
                }
            }
            Content::Raw(_) => s.push_str("<component>"),
        }
        for e in &self.extra {
            e.plain_into(s);
        }
    }
}

fn write_hover(hover: &Hover, out: &mut Vec<u8>) {
    match hover {
        Hover::ShowText(c) => {
            let keys = ["action", "value"];
            for &i in &hashmap_order(&keys, |k| *k).0[..2] {
                if i == 0 {
                    named(out, TAG_STRING, "action");
                    string_payload(out, "show_text");
                } else {
                    named(out, c.tag_type(), "value");
                    c.write_payload(out);
                }
            }
        }
        Hover::ShowEntity { id, uuid, name } => {
            // `HoverEvent.ShowEntity` map codec: the action key, then
            // `EntityTooltipInfo` id, uuid and optional name.
            let keys = ["action", "id", "uuid", "name"];
            let n = if name.is_some() { 4 } else { 3 };
            let order = hashmap_order(&keys[..n], |k| *k);
            for &i in &order.0[..n] {
                match keys[i as usize] {
                    "action" => {
                        named(out, TAG_STRING, "action");
                        string_payload(out, "show_entity");
                    }
                    "id" => {
                        named(out, TAG_STRING, "id");
                        string_payload(out, id);
                    }
                    "uuid" => {
                        named(out, TAG_INT_ARRAY, "uuid");
                        out.extend_from_slice(&4i32.to_be_bytes());
                        out.extend_from_slice(uuid);
                    }
                    _ => {
                        let c = name.as_ref().unwrap();
                        named(out, c.tag_type(), "name");
                        c.write_payload(out);
                    }
                }
            }
        }
        Hover::ShowItem { id, count } => {
            let keys = ["action", "id", "count"];
            let n = if *count != 1 { 3 } else { 2 };
            for &i in &hashmap_order(&keys[..n], |k| *k).0[..n] {
                match i {
                    0 => {
                        named(out, TAG_STRING, "action");
                        string_payload(out, "show_item");
                    }
                    1 => {
                        named(out, TAG_STRING, "id");
                        string_payload(out, id);
                    }
                    _ => {
                        named(out, TAG_INT, "count");
                        out.extend_from_slice(&count.to_be_bytes());
                    }
                }
            }
        }
    }
    out.push(TAG_END);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Text,
    Translate,
    With,
    Extra,
    Color,
    Bold,
    Italic,
    Underlined,
    Strikethrough,
    Obfuscated,
    ClickEvent,
    HoverEvent,
    Insertion,
}

impl Field {
    fn key(self) -> &'static str {
        match self {
            Field::Text => "text",
            Field::Translate => "translate",
            Field::With => "with",
            Field::Extra => "extra",
            Field::Color => "color",
            Field::Bold => "bold",
            Field::Italic => "italic",
            Field::Underlined => "underlined",
            Field::Strikethrough => "strikethrough",
            Field::Obfuscated => "obfuscated",
            Field::ClickEvent => "click_event",
            Field::HoverEvent => "hover_event",
            Field::Insertion => "insertion",
        }
    }
}

pub const TAG_END: u8 = 0;
pub const TAG_BYTE: u8 = 1;
pub const TAG_SHORT: u8 = 2;
pub const TAG_INT: u8 = 3;
pub const TAG_LONG: u8 = 4;
pub const TAG_FLOAT: u8 = 5;
pub const TAG_DOUBLE: u8 = 6;
pub const TAG_BYTE_ARRAY: u8 = 7;
pub const TAG_STRING: u8 = 8;
pub const TAG_LIST: u8 = 9;
pub const TAG_COMPOUND: u8 = 10;
pub const TAG_INT_ARRAY: u8 = 11;
pub const TAG_LONG_ARRAY: u8 = 12;

/// Java `String.hashCode` over UTF-16 code units.
pub fn java_string_hash(s: &str) -> i32 {
    let mut h = 0i32;
    for u in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(i32::from(u));
    }
    h
}

/// Iteration order of a `java.util.HashMap` filled with `keys` in order:
/// bucket `(h ^ h >>> 16) & (capacity - 1)`, ties in insertion order. The
/// capacity starts at 16 and doubles while the size exceeds 3/4 of it.
/// At most 16 keys.
pub fn hashmap_order<T>(keys: &[T], key: impl Fn(&T) -> &str) -> ([u8; 16], usize) {
    let n = keys.len();
    assert!(n <= 16, "hashmap_order supports at most 16 keys");
    let mut cap = 16usize;
    while n * 4 > cap * 3 {
        cap *= 2;
    }
    let mut bucket = [0u32; 16];
    let mut order = [0u8; 16];
    for (i, k) in keys.iter().enumerate() {
        let h = java_string_hash(key(k)) as u32;
        bucket[i] = (h ^ (h >> 16)) & (cap as u32 - 1);
        order[i] = i as u8;
    }
    // Insertion sort: stable, at most 16 entries, no allocation.
    for i in 1..n {
        let mut j = i;
        while j > 0 && bucket[order[j - 1] as usize] > bucket[order[j] as usize] {
            order.swap(j - 1, j);
            j -= 1;
        }
    }
    (order, n)
}

fn arg_tag_type(a: &Arg) -> u8 {
    match a {
        Arg::Int(_) => TAG_INT,
        Arg::Long(_) => TAG_LONG,
        Arg::Float(_) => TAG_FLOAT,
        Arg::Double(_) => TAG_DOUBLE,
        Arg::Bool(_) => TAG_BYTE,
        Arg::Str(_) => TAG_STRING,
        Arg::Text(c) => c.tag_type(),
    }
}

fn write_arg_payload(out: &mut Vec<u8>, a: &Arg) {
    match a {
        Arg::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        Arg::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        Arg::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
        Arg::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
        Arg::Bool(v) => out.push(u8::from(*v)),
        Arg::Str(s) => string_payload(out, s),
        Arg::Text(c) => c.write_payload(out),
    }
}

/// Writes a named list tag; mixed element types become a compound list
/// with non-compound elements wrapped as `{"": value}` (`ListTag.write`).
fn write_list<T>(
    out: &mut Vec<u8>,
    key: &str,
    items: &[T],
    ty: impl Fn(&T) -> u8,
    payload: impl Fn(&mut Vec<u8>, &T),
) {
    named(out, TAG_LIST, key);
    let mut element = 0u8;
    for it in items {
        let t = ty(it);
        if element == 0 {
            element = t;
        } else if element != t {
            element = TAG_COMPOUND;
            break;
        }
    }
    out.push(element);
    out.extend_from_slice(&(items.len() as i32).to_be_bytes());
    for it in items {
        let t = ty(it);
        if element == TAG_COMPOUND && t != TAG_COMPOUND {
            named(out, t, "");
            payload(out, it);
            out.push(TAG_END);
        } else {
            payload(out, it);
        }
    }
}

/// Named tag header inside a compound: type, modified-UTF-8 name.
pub fn named(out: &mut Vec<u8>, ty: u8, name: &str) {
    out.push(ty);
    string_payload(out, name);
}

/// NBT string payload: u16 length and Java modified UTF-8 (UTF-16 code
/// units, NUL as `C0 80`, supplementary characters as surrogate pairs).
pub fn string_payload(out: &mut Vec<u8>, text: &str) {
    if text.bytes().all(|b| (1..0x80).contains(&b)) {
        let len = text.len().min(u16::MAX as usize);
        out.extend_from_slice(&(len as u16).to_be_bytes());
        out.extend_from_slice(&text.as_bytes()[..len]);
        return;
    }
    let at = out.len();
    out.extend_from_slice(&[0, 0]);
    for u in text.encode_utf16() {
        match u {
            1..=0x7f => out.push(u as u8),
            0..=0x7ff => {
                out.push(0xc0 | (u >> 6) as u8);
                out.push(0x80 | (u & 63) as u8);
            }
            _ => {
                out.push(0xe0 | (u >> 12) as u8);
                out.push(0x80 | ((u >> 6) & 63) as u8);
                out.push(0x80 | (u & 63) as u8);
            }
        }
    }
    let len = (out.len() - at - 2).min(u16::MAX as usize) as u16;
    out[at..at + 2].copy_from_slice(&len.to_be_bytes());
}

/// `ClientboundSystemChatPacket` (0x7c): component, overlay flag.
pub fn system_chat(component: &Component, overlay: bool) -> Result<Vec<u8>, ProtocolError> {
    let mut e = Encoder::with_capacity(0x7c, 96);
    let mut body = Vec::with_capacity(96);
    component.write_nbt(&mut body);
    if body.len() > 262_144 {
        return Err(ProtocolError::StringTooLong);
    }
    e.raw(&body);
    e.boolean(overlay);
    Ok(e.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashmap_order_matches_java() {
        // Observed on stock 26.3: color, extra, text.
        let keys = ["text", "extra", "color"];
        let (o, n) = hashmap_order(&keys, |k| *k);
        let got: Vec<_> = o[..n].iter().map(|&i| keys[i as usize]).collect();
        assert_eq!(got, ["color", "extra", "text"]);
        assert_eq!(java_string_hash("hello"), 99162322);
    }

    #[test]
    fn literal_collapses_to_string_and_matches_presence() {
        let c = Component::literal("A\0😀");
        assert_eq!(
            system_chat(&c, false).unwrap(),
            crate::presence::system("A\0😀").unwrap()
        );
    }

    #[test]
    fn heterogeneous_with_list_is_wrapped() {
        let c = Component::translatable(
            "commands.time.set.absolute",
            vec!["minecraft:overworld".into(), 1000i32.into()],
        );
        let b = c.to_nbt();
        // compound { with: list<compound>[{"":"minecraft:overworld"},{"":1000}], translate }
        assert_eq!(b[0], TAG_COMPOUND);
        assert_eq!(&b[1..8], &[TAG_LIST, 0, 4, b'w', b'i', b't', b'h']);
        assert_eq!(b[8], TAG_COMPOUND);
        assert_eq!(&b[9..13], &2i32.to_be_bytes());
        assert_eq!(&b[13..16], &[TAG_STRING, 0, 0]);
    }
}
