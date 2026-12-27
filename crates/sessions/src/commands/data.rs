//! `/data` and the NBT machinery `/execute` shares with it.
//!
//! VANILLA: `server/commands/data/DataCommands.java`,
//! `StorageDataAccessor.java`, `BlockDataAccessor.java`,
//! `EntityDataAccessor.java`; `commands/arguments/NbtPathArgument.java`;
//! `nbt/TextComponentTagVisitor.java` (feedback rendering),
//! `nbt/StringTagVisitor.java` (`Tag.toString` in error arguments),
//! `nbt/StringTag.java` `quoteAndEscape`, `nbt/NbtUtils.java`
//! `compareNbt`, `nbt/CompoundTag.java` `merge`;
//! `world/level/storage/CommandStorage.java`.
//!
//! SmolMC keeps command storage in memory (`CommandStorage` is saved with
//! the world in vanilla). Block entities are not exposed as NBT: a block
//! with a vanilla block entity fails with `command.failed`, every other
//! block with `commands.data.block.invalid`. Entities are players only;
//! their compound carries the fields SmolMC tracks.
use super::args::Value;
use super::ops::Target;
use super::reader::{CommandError, Reader};
use super::snbt::{self, Tag};
use super::{Ctx, tr};
use smolmc_protocol_777::text::{Arg, Color, Component};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;

type R<T> = Result<T, CommandError>;

/// `CommandStorage`: compounds by identifier.
#[derive(Default)]
pub struct Storage {
    map: Mutex<BTreeMap<String, Tag>>,
}

impl Storage {
    /// `CommandStorage.get`: a missing id is an empty compound.
    pub fn get(&self, id: &str) -> Tag {
        self.map
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .unwrap_or(Tag::Compound(Vec::new()))
    }
    pub fn set(&self, id: &str, tag: Tag) {
        self.map.lock().unwrap().insert(id.to_owned(), tag);
    }
}

// ---------------------------------------------------------------------------
// Tag helpers.
// ---------------------------------------------------------------------------

/// Java `Tag.equals`: compounds compare as maps, floats by bits (records
/// use `Float.compare`).
pub fn tag_eq(a: &Tag, b: &Tag) -> bool {
    match (a, b) {
        (Tag::Float(x), Tag::Float(y)) => x.to_bits() == y.to_bits(),
        (Tag::Double(x), Tag::Double(y)) => x.to_bits() == y.to_bits(),
        (Tag::List(x), Tag::List(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(a, b)| tag_eq(a, b))
        }
        (Tag::Compound(x), Tag::Compound(y)) => {
            x.len() == y.len()
                && x.iter()
                    .all(|(k, v)| y.iter().any(|(k2, v2)| k == k2 && tag_eq(v, v2)))
        }
        _ => a == b,
    }
}

fn get<'a>(kv: &'a [(String, Tag)], key: &str) -> Option<&'a Tag> {
    kv.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn get_mut<'a>(kv: &'a mut [(String, Tag)], key: &str) -> Option<&'a mut Tag> {
    kv.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// `CompoundTag.put`: returns the previous value.
fn put(kv: &mut Vec<(String, Tag)>, key: &str, value: Tag) -> Option<Tag> {
    match get_mut(kv, key) {
        Some(slot) => Some(std::mem::replace(slot, value)),
        None => {
            kv.push((key.to_owned(), value));
            None
        }
    }
}

/// `CompoundTag.merge`.
pub fn merge(into: &mut Vec<(String, Tag)>, other: &[(String, Tag)]) {
    for (k, v) in other {
        if let Tag::Compound(o) = v
            && let Some(Tag::Compound(s)) = get_mut(into, k)
        {
            merge(s, o);
            continue;
        }
        put(into, k, v.clone());
    }
}

/// `NbtUtils.compareNbt(expected, actual, partialListMatches)`.
pub fn compare(expected: &Tag, actual: Option<&Tag>, partial: bool) -> bool {
    let Some(actual) = actual else {
        return false;
    };
    match (expected, actual) {
        (Tag::Compound(e), Tag::Compound(a)) => {
            a.len() >= e.len() && e.iter().all(|(k, v)| compare(v, get(a, k), partial))
        }
        (Tag::List(e), Tag::List(a)) if partial => {
            if e.is_empty() {
                return a.is_empty();
            }
            a.len() >= e.len()
                && e.iter()
                    .all(|ev| a.iter().any(|av| compare(ev, Some(av), partial)))
        }
        _ => {
            std::mem::discriminant(expected) == std::mem::discriminant(actual)
                && tag_eq(expected, actual)
        }
    }
}

/// `NbtPath.isTooDeep`.
fn too_deep(tag: &Tag, depth: usize) -> bool {
    if depth >= 512 {
        return true;
    }
    match tag {
        Tag::Compound(kv) => kv.iter().any(|(_, v)| too_deep(v, depth + 1)),
        Tag::List(l) => l.iter().any(|v| too_deep(v, depth + 1)),
        _ => false,
    }
}

fn is_numeric(t: &Tag) -> bool {
    matches!(
        t,
        Tag::Byte(_) | Tag::Short(_) | Tag::Int(_) | Tag::Long(_) | Tag::Float(_) | Tag::Double(_)
    )
}

/// `NumericTag.doubleValue`.
pub fn as_f64(t: &Tag) -> Option<f64> {
    Some(match t {
        Tag::Byte(v) => f64::from(*v),
        Tag::Short(v) => f64::from(*v),
        Tag::Int(v) => f64::from(*v),
        Tag::Long(v) => *v as f64,
        Tag::Float(v) => f64::from(*v),
        Tag::Double(v) => *v,
        _ => return None,
    })
}

/// Java `Float.toString`.
pub fn java_float(v: f32) -> String {
    java_number(f64::from(v), format!("{v}"), format!("{v:e}"))
}

/// Java `Double.toString`.
pub fn java_double(v: f64) -> String {
    java_number(v, format!("{v}"), format!("{v:e}"))
}

fn java_number(v: f64, plain: String, sci: String) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    let a = v.abs();
    if a == 0.0 || (1e-3..1e7).contains(&a) {
        if plain.contains('.') {
            plain
        } else {
            format!("{plain}.0")
        }
    } else {
        let (m, e) = sci.split_once('e').unwrap_or((&sci, "0"));
        let m = if m.contains('.') {
            m.to_owned()
        } else {
            format!("{m}.0")
        };
        format!("{m}E{e}")
    }
}

/// `SnbtGrammar.escapeControlCharacters`.
fn escape_control(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{8}' => "b",
        '\t' => "t",
        '\n' => "n",
        '\u{c}' => "f",
        '\r' => "r",
        _ => return None,
    })
}

/// `StringTag.quoteAndEscape`.
pub fn quote(input: &str) -> String {
    let mut body = String::with_capacity(input.len() + 2);
    let mut q = None;
    for c in input.chars() {
        if c == '\\' {
            body.push_str("\\\\");
        } else if c != '"' && c != '\'' {
            match escape_control(c) {
                Some(e) => {
                    body.push('\\');
                    body.push_str(e);
                }
                None if (c as u32) < 0x20 => body.push_str(&format!("\\x{:02x}", c as u32)),
                None => body.push(c),
            }
        } else {
            let quote = *q.get_or_insert(if c == '"' { '\'' } else { '"' });
            if quote == c {
                body.push('\\');
            }
            body.push(c);
        }
    }
    let q = q.unwrap_or('"');
    format!("{q}{body}{q}")
}

/// `Tag.toString` (`StringTagVisitor`, sorted compound keys).
pub fn snbt(tag: &Tag) -> String {
    let mut s = String::new();
    write_snbt(tag, &mut s);
    s
}

fn write_snbt(tag: &Tag, s: &mut String) {
    use std::fmt::Write;
    match tag {
        Tag::Byte(v) => {
            let _ = write!(s, "{v}b");
        }
        Tag::Short(v) => {
            let _ = write!(s, "{v}s");
        }
        Tag::Int(v) => {
            let _ = write!(s, "{v}");
        }
        Tag::Long(v) => {
            let _ = write!(s, "{v}L");
        }
        Tag::Float(v) => {
            let _ = write!(s, "{}f", java_float(*v));
        }
        Tag::Double(v) => {
            let _ = write!(s, "{}d", java_double(*v));
        }
        Tag::String(v) => s.push_str(&quote(v)),
        Tag::ByteArray(v) => {
            s.push_str("[B;");
            for (i, b) in v.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                let _ = write!(s, "{b}B");
            }
            s.push(']');
        }
        Tag::IntArray(v) => {
            s.push_str("[I;");
            for (i, b) in v.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                let _ = write!(s, "{b}");
            }
            s.push(']');
        }
        Tag::LongArray(v) => {
            s.push_str("[L;");
            for (i, b) in v.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                let _ = write!(s, "{b}L");
            }
            s.push(']');
        }
        Tag::List(l) => {
            s.push('[');
            for (i, t) in l.iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                write_snbt(t, s);
            }
            s.push(']');
        }
        Tag::Compound(kv) => {
            let mut keys: Vec<usize> = (0..kv.len()).collect();
            keys.sort_by(|&a, &b| kv[a].0.cmp(&kv[b].0));
            s.push('{');
            for (n, &i) in keys.iter().enumerate() {
                if n > 0 {
                    s.push(',');
                }
                let k = &kv[i].0;
                let simple = !k.eq_ignore_ascii_case("true")
                    && !k.eq_ignore_ascii_case("false")
                    && k.bytes()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic() || c == b'.' || c == b'_')
                    && k.bytes().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'+' | b'-')
                    });
                if simple {
                    s.push_str(k);
                } else {
                    s.push_str(&quote(k));
                }
                s.push(':');
                write_snbt(&kv[i].1, s);
            }
            s.push('}');
        }
    }
}

/// `NbtUtils.toPrettyComponent` (`TextComponentTagVisitor("")`, rich
/// styling, `HashMap` key order).
pub fn pretty(tag: &Tag) -> Component {
    let mut out = Component::empty();
    visit(tag, &mut out, 0);
    out
}

fn lit(s: impl Into<String>) -> Component {
    Component::literal(s.into())
}

fn suffix(out: &mut Component, text: &'static str) {
    out.push(lit(text).color(Color::Red));
}

fn number(out: &mut Component, text: String) {
    out.push(lit(text).color(Color::Gold));
}

fn visit(tag: &Tag, out: &mut Component, depth: usize) {
    match tag {
        Tag::String(v) => {
            let q = quote(v);
            let (open, rest) = q.split_at(1);
            let body = &rest[..rest.len() - 1];
            out.push(lit(open));
            out.push(lit(body).color(Color::Green));
            out.push(lit(open));
        }
        Tag::Byte(v) => {
            number(out, v.to_string());
            suffix(out, "b");
        }
        Tag::Short(v) => {
            number(out, v.to_string());
            suffix(out, "s");
        }
        Tag::Int(v) => number(out, v.to_string()),
        Tag::Long(v) => {
            number(out, v.to_string());
            suffix(out, "L");
        }
        Tag::Float(v) => {
            number(out, java_float(*v));
            suffix(out, "f");
        }
        Tag::Double(v) => {
            number(out, java_double(*v));
            suffix(out, "d");
        }
        Tag::ByteArray(v) => array(out, "B", v.iter().map(|b| (b.to_string(), Some("b")))),
        Tag::IntArray(v) => array(out, "I", v.iter().map(|b| (b.to_string(), None))),
        Tag::LongArray(v) => array(out, "L", v.iter().map(|b| (b.to_string(), Some("L")))),
        Tag::List(l) => {
            if l.is_empty() {
                out.push(lit("["));
                out.push(lit("]"));
            } else if depth >= 64 {
                out.push(lit("["));
                out.push(lit("<...>").color(Color::Gray));
                out.push(lit("]"));
            } else if l.len() >= 8 || l.iter().all(is_numeric) {
                out.push(lit("["));
                for (i, t) in l.iter().enumerate() {
                    if i != 0 {
                        out.push(lit(","));
                        out.push(lit(" "));
                    }
                    visit(t, out, depth + 1);
                }
                out.push(lit("]"));
            } else {
                out.push(lit("["));
                for (i, t) in l.iter().take(128).enumerate() {
                    out.push(lit(""));
                    visit(t, out, depth + 1);
                    if i != l.len() - 1 {
                        out.push(lit(","));
                        out.push(lit(" "));
                    }
                }
                if l.len() > 128 {
                    out.push(lit(""));
                    out.push(lit("<...>").color(Color::Gray));
                }
                out.push(lit("]"));
            }
        }
        Tag::Compound(kv) => {
            if kv.is_empty() {
                out.push(lit("{"));
                out.push(lit("}"));
            } else if depth >= 64 {
                out.push(lit("{"));
                out.push(lit("<...>").color(Color::Gray));
                out.push(lit("}"));
            } else {
                out.push(lit("{"));
                let order = hashmap_order(kv);
                for (n, &i) in order.iter().enumerate() {
                    let (k, v) = &kv[i];
                    out.push(lit(""));
                    let simple = !k.is_empty()
                        && k.bytes().all(|c| {
                            c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'+' | b'-')
                        });
                    if simple {
                        out.push(lit(k.clone()).color(Color::Aqua));
                    } else {
                        let q = quote(k);
                        let (open, rest) = q.split_at(1);
                        let inner = lit(&rest[..rest.len() - 1]).color(Color::Aqua);
                        out.push(lit(open).append(inner).append(lit(open)));
                    }
                    out.push(lit(":"));
                    out.push(lit(" "));
                    visit(v, out, depth + 1);
                    if n + 1 != order.len() {
                        out.push(lit(","));
                        out.push(lit(" "));
                    }
                }
                out.push(lit("}"));
            }
        }
    }
}

fn array(
    out: &mut Component,
    prefix: &'static str,
    items: impl ExactSizeIterator<Item = (String, Option<&'static str>)>,
) {
    let n = items.len();
    out.push(lit("["));
    out.push(lit(prefix).color(Color::Red));
    out.push(lit(";"));
    for (i, (v, s)) in items.take(128).enumerate() {
        out.push(lit(" "));
        number(out, v);
        if let Some(s) = s {
            suffix(out, s);
        }
        if i != n - 1 {
            out.push(lit(","));
        }
    }
    if n > 128 {
        out.push(lit("<...>").color(Color::Gray));
    }
    out.push(lit("]"));
}

/// `CompoundTag` iteration order: `java.util.HashMap` buckets
/// `(h ^ h >>> 16) & (capacity - 1)`, ties in insertion order.
fn hashmap_order(kv: &[(String, Tag)]) -> Vec<usize> {
    let mut cap = 16usize;
    while kv.len() * 4 > cap * 3 {
        cap *= 2;
    }
    let mut idx: Vec<usize> = (0..kv.len()).collect();
    idx.sort_by_key(|&i| {
        let h = smolmc_protocol_777::text::java_string_hash(&kv[i].0) as u32;
        (h ^ (h >> 16)) & (cap as u32 - 1)
    });
    idx
}

// ---------------------------------------------------------------------------
// NBT paths (`NbtPathArgument`).
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Node {
    Child(String),
    MatchObject(String, Tag),
    Index(i32),
    All,
    MatchElement(Tag),
    MatchRoot(Tag),
}

/// A parsed `nbt_path`: the nodes and the input offset after each one.
#[derive(Clone, Debug)]
pub struct Path {
    pub raw: String,
    nodes: Vec<(Node, usize)>,
}

/// An element found by a path: a stored tag, or an array element (a leaf
/// value that has no tag of its own).
enum Found<'a> {
    Ref(&'a Tag),
    Owned(Tag),
}

impl Found<'_> {
    fn tag(&self) -> &Tag {
        match self {
            Found::Ref(t) => t,
            Found::Owned(t) => t,
        }
    }
}

fn invalid_node() -> CommandError {
    CommandError::new("arguments.nbtpath.node.invalid")
}

impl Path {
    /// `NbtPathArgument.parse`.
    pub fn parse(raw: &str) -> R<Self> {
        let mut r = Reader::new(raw);
        let mut nodes = Vec::new();
        let mut first = true;
        while r.can_read() && r.peek() != b' ' {
            let node = match r.peek() {
                b'"' | b'\'' => {
                    let name = r.read_string()?.into_owned();
                    object_node(&mut r, name)?
                }
                b'[' => {
                    r.skip();
                    if !r.can_read() {
                        return Err(invalid_node());
                    }
                    match r.peek() {
                        b'{' => {
                            let pattern = snbt::parse_compound(&mut r)?;
                            r.expect(b']')?;
                            Node::MatchElement(pattern)
                        }
                        b']' => {
                            r.skip();
                            Node::All
                        }
                        _ => {
                            let i = r.read_int()?;
                            r.expect(b']')?;
                            Node::Index(i)
                        }
                    }
                }
                b'{' => {
                    if !first {
                        return Err(invalid_node());
                    }
                    Node::MatchRoot(snbt::parse_compound(&mut r)?)
                }
                _ => {
                    let start = r.cursor;
                    while r.can_read()
                        && !matches!(
                            r.peek(),
                            b' ' | b'"' | b'\'' | b'[' | b']' | b'.' | b'{' | b'}'
                        )
                    {
                        r.skip();
                    }
                    if r.cursor == start {
                        return Err(invalid_node());
                    }
                    let name = raw[start..r.cursor].to_owned();
                    object_node(&mut r, name)?
                }
            };
            nodes.push((node, r.cursor));
            first = false;
            if r.can_read() {
                let next = r.peek();
                if next != b' ' && next != b'[' && next != b'{' {
                    r.expect(b'.')?;
                }
            }
        }
        Ok(Path {
            raw: raw.to_owned(),
            nodes,
        })
    }

    fn not_found(&self, i: usize) -> CommandError {
        CommandError::with_args(
            "arguments.nbtpath.nothing_found",
            vec![Arg::Str(self.raw[..self.nodes[i].1].to_owned().into())],
        )
    }

    fn walk<'a>(&self, root: &'a Tag) -> (Vec<Found<'a>>, Option<usize>) {
        let mut cur = vec![Found::Ref(root)];
        for (i, (node, _)) in self.nodes.iter().enumerate() {
            let mut next = Vec::new();
            for f in &cur {
                if let Found::Ref(t) = f {
                    node_get(node, t, &mut next);
                }
            }
            if next.is_empty() {
                return (next, Some(i));
            }
            cur = next;
        }
        (cur, None)
    }

    /// `NbtPath.get` (cloned results).
    pub fn get(&self, root: &Tag) -> R<Vec<Tag>> {
        match self.walk(root) {
            (_, Some(i)) => Err(self.not_found(i)),
            (found, None) => Ok(found.iter().map(|f| f.tag().clone()).collect()),
        }
    }

    /// `NbtPath.countMatching`.
    pub fn count(&self, root: &Tag) -> usize {
        match self.walk(root) {
            (_, Some(_)) => 0,
            (found, None) => found.len(),
        }
    }

    /// Visits the parents of the last node, creating missing ones
    /// (`getOrCreateParents`), then `f` on each.
    fn with_parents(&self, root: &mut Tag, f: &mut dyn FnMut(&mut Tag) -> R<i32>) -> R<i32> {
        let mut counts = vec![0usize; self.nodes.len()];
        let n = parents_rec(&self.nodes, 0, root, &mut counts, f)?;
        if let Some(i) = counts[..self.nodes.len() - 1].iter().position(|&c| c == 0) {
            return Err(self.not_found(i));
        }
        Ok(n)
    }

    /// `NbtPath.set`.
    pub fn set(&self, root: &mut Tag, value: &Tag) -> R<i32> {
        if too_deep(value, self.nodes.len()) {
            return Err(CommandError::new("arguments.nbtpath.too_deep"));
        }
        let last = &self.nodes[self.nodes.len() - 1].0;
        self.with_parents(root, &mut |p| Ok(set_tag(last, p, value)))
    }

    /// `NbtPath.getOrCreate` followed by `op` on every result.
    fn get_or_create(
        &self,
        root: &mut Tag,
        create: &dyn Fn() -> Tag,
        op: &mut dyn FnMut(&mut Tag) -> R<i32>,
    ) -> R<i32> {
        let last = &self.nodes[self.nodes.len() - 1].0;
        self.with_parents(root, &mut |p| {
            let mut n = 0;
            for t in node_get_or_create(last, p, create) {
                n += op(t)?;
            }
            Ok(n)
        })
    }

    /// `NbtPath.insert`.
    pub fn insert(&self, index: i32, root: &mut Tag, values: &[Tag]) -> R<i32> {
        for v in values {
            if too_deep(v, self.nodes.len()) {
                return Err(CommandError::new("arguments.nbtpath.too_deep"));
            }
        }
        self.get_or_create(root, &|| Tag::List(Vec::new()), &mut |t| {
            let len = match t {
                Tag::List(l) => l.len(),
                Tag::ByteArray(a) => a.len(),
                Tag::IntArray(a) => a.len(),
                Tag::LongArray(a) => a.len(),
                other => {
                    return Err(CommandError::with_args(
                        "commands.data.modify.expected_list",
                        vec![Arg::Str(snbt(other).into())],
                    ));
                }
            } as i64;
            let mut at = if index < 0 {
                len + i64::from(index) + 1
            } else {
                i64::from(index)
            };
            let mut modified = false;
            for v in values {
                let cur = match t {
                    Tag::List(l) => l.len(),
                    Tag::ByteArray(a) => a.len(),
                    Tag::IntArray(a) => a.len(),
                    Tag::LongArray(a) => a.len(),
                    _ => 0,
                } as i64;
                if at < 0 || at > cur {
                    return Err(CommandError::with_args(
                        "commands.data.modify.invalid_index",
                        vec![(at as i32).into()],
                    ));
                }
                let i = at as usize;
                let added = match (&mut *t, v) {
                    (Tag::List(l), v) => {
                        l.insert(i, v.clone());
                        true
                    }
                    (Tag::ByteArray(a), v) if is_numeric(v) => {
                        a.insert(i, as_f64(v).unwrap_or(0.0) as i64 as i8);
                        true
                    }
                    (Tag::IntArray(a), v) if is_numeric(v) => {
                        a.insert(i, as_f64(v).unwrap_or(0.0) as i64 as i32);
                        true
                    }
                    (Tag::LongArray(a), v) if is_numeric(v) => {
                        a.insert(i, as_f64(v).unwrap_or(0.0) as i64);
                        true
                    }
                    _ => false,
                };
                if added {
                    at += 1;
                    modified = true;
                }
            }
            Ok(i32::from(modified))
        })
    }

    /// `DataCommands` `merge` manipulator.
    pub fn merge_into(&self, root: &mut Tag, sources: &[Tag]) -> R<i32> {
        let mut combined = Vec::new();
        for s in sources {
            if too_deep(s, 0) {
                return Err(CommandError::new("arguments.nbtpath.too_deep"));
            }
            match s {
                Tag::Compound(kv) => merge(&mut combined, kv),
                other => {
                    return Err(CommandError::with_args(
                        "commands.data.modify.expected_object",
                        vec![Arg::Str(snbt(other).into())],
                    ));
                }
            }
        }
        self.get_or_create(root, &|| Tag::Compound(Vec::new()), &mut |t| match t {
            Tag::Compound(kv) => {
                let before = Tag::Compound(kv.clone());
                merge(kv, &combined);
                Ok(i32::from(!tag_eq(&before, &Tag::Compound(kv.clone()))))
            }
            other => Err(CommandError::with_args(
                "commands.data.modify.expected_object",
                vec![Arg::Str(snbt(other).into())],
            )),
        })
    }

    /// `NbtPath.remove`.
    pub fn remove(&self, root: &mut Tag) -> i32 {
        remove_rec(&self.nodes, root)
    }
}

fn object_node(r: &mut Reader<'_>, name: String) -> R<Node> {
    if name.is_empty() {
        return Err(invalid_node());
    }
    if r.can_read() && r.peek() == b'{' {
        Ok(Node::MatchObject(name, snbt::parse_compound(r)?))
    } else {
        Ok(Node::Child(name))
    }
}

fn node_get<'a>(node: &Node, t: &'a Tag, out: &mut Vec<Found<'a>>) {
    match (node, t) {
        (Node::Child(name), Tag::Compound(kv)) => {
            if let Some(v) = get(kv, name) {
                out.push(Found::Ref(v));
            }
        }
        (Node::MatchObject(name, p), Tag::Compound(kv)) => {
            let v = get(kv, name);
            if compare(p, v, true)
                && let Some(v) = v
            {
                out.push(Found::Ref(v));
            }
        }
        (Node::Index(i), _) => {
            let len = collection_len(t) as i64;
            let at = if *i < 0 {
                len + i64::from(*i)
            } else {
                i64::from(*i)
            };
            if (0..len).contains(&at) {
                out.push(element(t, at as usize));
            }
        }
        (Node::All, _) => {
            for at in 0..collection_len(t) {
                out.push(element(t, at));
            }
        }
        (Node::MatchElement(p), Tag::List(l)) => {
            out.extend(
                l.iter()
                    .filter(|v| compare(p, Some(v), true))
                    .map(Found::Ref),
            );
        }
        (Node::MatchRoot(p), Tag::Compound(_)) if compare(p, Some(t), true) => {
            out.push(Found::Ref(t));
        }
        _ => {}
    }
}

fn collection_len(t: &Tag) -> usize {
    match t {
        Tag::List(l) => l.len(),
        Tag::ByteArray(a) => a.len(),
        Tag::IntArray(a) => a.len(),
        Tag::LongArray(a) => a.len(),
        _ => 0,
    }
}

fn element(t: &Tag, at: usize) -> Found<'_> {
    match t {
        Tag::List(l) => Found::Ref(&l[at]),
        Tag::ByteArray(a) => Found::Owned(Tag::Byte(a[at])),
        Tag::IntArray(a) => Found::Owned(Tag::Int(a[at])),
        Tag::LongArray(a) => Found::Owned(Tag::Long(a[at])),
        _ => unreachable!("collection_len was zero"),
    }
}

/// `Node.createPreferredParentTag`.
fn preferred_parent(node: &Node) -> Tag {
    match node {
        Node::Child(_) | Node::MatchObject(..) | Node::MatchRoot(_) => Tag::Compound(Vec::new()),
        Node::Index(_) | Node::All | Node::MatchElement(_) => Tag::List(Vec::new()),
    }
}

/// `Node.getOrCreateTag`.
fn node_get_or_create<'a>(
    node: &Node,
    t: &'a mut Tag,
    create: &dyn Fn() -> Tag,
) -> Vec<&'a mut Tag> {
    match (node, t) {
        (Node::Child(name), Tag::Compound(kv)) => {
            if get(kv, name).is_none() {
                kv.push((name.clone(), create()));
            }
            get_mut(kv, name).into_iter().collect()
        }
        (Node::MatchObject(name, p), Tag::Compound(kv)) => match get(kv, name) {
            None => {
                kv.push((name.clone(), p.clone()));
                get_mut(kv, name).into_iter().collect()
            }
            Some(v) if compare(p, Some(v), true) => get_mut(kv, name).into_iter().collect(),
            Some(_) => Vec::new(),
        },
        (Node::Index(i), Tag::List(l)) => {
            let len = l.len() as i64;
            let at = if *i < 0 {
                len + i64::from(*i)
            } else {
                i64::from(*i)
            };
            if (0..len).contains(&at) {
                vec![&mut l[at as usize]]
            } else {
                Vec::new()
            }
        }
        (Node::All, Tag::List(l)) => {
            if l.is_empty() {
                l.push(create());
            }
            l.iter_mut().collect()
        }
        (Node::MatchElement(p), Tag::List(l)) => {
            if !l.iter().any(|v| compare(p, Some(v), true)) {
                l.push(p.clone());
            }
            l.iter_mut().filter(|v| compare(p, Some(v), true)).collect()
        }
        (Node::MatchRoot(p), t @ Tag::Compound(_)) => {
            if compare(p, Some(t), true) {
                vec![t]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    }
}

fn parents_rec(
    nodes: &[(Node, usize)],
    depth: usize,
    t: &mut Tag,
    counts: &mut [usize],
    f: &mut dyn FnMut(&mut Tag) -> R<i32>,
) -> R<i32> {
    if depth + 1 >= nodes.len() {
        return f(t);
    }
    let next = &nodes[depth + 1].0;
    let children = node_get_or_create(&nodes[depth].0, t, &|| preferred_parent(next));
    counts[depth] += children.len();
    let mut n = 0;
    for c in children {
        n += parents_rec(nodes, depth + 1, c, counts, f)?;
    }
    Ok(n)
}

/// `Node.setTag`.
fn set_tag(node: &Node, parent: &mut Tag, value: &Tag) -> i32 {
    match (node, parent) {
        (Node::Child(name), Tag::Compound(kv)) => {
            let prev = put(kv, name, value.clone());
            i32::from(prev.is_none_or(|p| !tag_eq(&p, value)))
        }
        (Node::MatchObject(name, p), Tag::Compound(kv)) => {
            let cur = get(kv, name);
            if compare(p, cur, true) && cur.is_none_or(|c| !tag_eq(c, value)) {
                put(kv, name, value.clone());
                1
            } else {
                0
            }
        }
        (Node::Index(i), Tag::List(l)) => {
            let len = l.len() as i64;
            let at = if *i < 0 {
                len + i64::from(*i)
            } else {
                i64::from(*i)
            };
            if (0..len).contains(&at) && !tag_eq(&l[at as usize], value) {
                l[at as usize] = value.clone();
                1
            } else {
                0
            }
        }
        (Node::All, Tag::List(l)) => {
            if l.is_empty() {
                l.push(value.clone());
                return 1;
            }
            let changed = l.iter().filter(|v| !tag_eq(v, value)).count();
            if changed == 0 {
                return 0;
            }
            let n = l.len();
            l.clear();
            l.extend(std::iter::repeat_n(value.clone(), n));
            changed as i32
        }
        (Node::MatchElement(p), Tag::List(l)) => {
            if l.is_empty() {
                l.push(value.clone());
                return 1;
            }
            let mut n = 0;
            for v in l.iter_mut() {
                if compare(p, Some(v), true) && !tag_eq(v, value) {
                    *v = value.clone();
                    n += 1;
                }
            }
            n
        }
        _ => 0,
    }
}

fn remove_rec(nodes: &[(Node, usize)], t: &mut Tag) -> i32 {
    let node = &nodes[0].0;
    if nodes.len() == 1 {
        return remove_tag(node, t);
    }
    let children: Vec<&mut Tag> = match (node, t) {
        (Node::Child(name), Tag::Compound(kv)) => get_mut(kv, name).into_iter().collect(),
        (Node::MatchObject(name, p), Tag::Compound(kv)) => {
            if compare(p, get(kv, name), true) {
                get_mut(kv, name).into_iter().collect()
            } else {
                Vec::new()
            }
        }
        (Node::Index(i), Tag::List(l)) => {
            let len = l.len() as i64;
            let at = if *i < 0 {
                len + i64::from(*i)
            } else {
                i64::from(*i)
            };
            if (0..len).contains(&at) {
                vec![&mut l[at as usize]]
            } else {
                Vec::new()
            }
        }
        (Node::All, Tag::List(l)) => l.iter_mut().collect(),
        (Node::MatchElement(p), Tag::List(l)) => {
            l.iter_mut().filter(|v| compare(p, Some(v), true)).collect()
        }
        (Node::MatchRoot(p), t @ Tag::Compound(_)) => {
            if compare(p, Some(t), true) {
                vec![t]
            } else {
                Vec::new()
            }
        }
        _ => Vec::new(),
    };
    children
        .into_iter()
        .map(|c| remove_rec(&nodes[1..], c))
        .sum()
}

/// `Node.removeTag`.
fn remove_tag(node: &Node, parent: &mut Tag) -> i32 {
    match (node, parent) {
        (Node::Child(name), Tag::Compound(kv)) => {
            let before = kv.len();
            kv.retain(|(k, _)| k != name);
            i32::from(kv.len() != before)
        }
        (Node::MatchObject(name, p), Tag::Compound(kv)) => {
            if compare(p, get(kv, name), true) {
                kv.retain(|(k, _)| k != name);
                1
            } else {
                0
            }
        }
        (Node::Index(i), t) => {
            let len = collection_len(t) as i64;
            let at = if *i < 0 {
                len + i64::from(*i)
            } else {
                i64::from(*i)
            };
            if !(0..len).contains(&at) {
                return 0;
            }
            let at = at as usize;
            match t {
                Tag::List(l) => drop(l.remove(at)),
                Tag::ByteArray(a) => drop(a.remove(at)),
                Tag::IntArray(a) => drop(a.remove(at)),
                Tag::LongArray(a) => drop(a.remove(at)),
                _ => return 0,
            }
            1
        }
        (Node::All, t) => {
            let n = collection_len(t);
            match t {
                Tag::List(l) => l.clear(),
                Tag::ByteArray(a) => a.clear(),
                Tag::IntArray(a) => a.clear(),
                Tag::LongArray(a) => a.clear(),
                _ => {}
            }
            n as i32
        }
        (Node::MatchElement(p), Tag::List(l)) => {
            let before = l.len();
            l.retain(|v| !compare(p, Some(v), true));
            (before - l.len()) as i32
        }
        _ => 0,
    }
}

// ---------------------------------------------------------------------------
// Data accessors (`DataAccessor`).
// ---------------------------------------------------------------------------

/// A resolved `block`/`entity`/`storage` provider.
pub enum Accessor {
    Storage(String),
    Entity(Target),
}

/// Blocks that have a block entity in vanilla 26.3
/// (`world/level/block/entity/BlockEntityTypes.java`).
fn has_block_entity(name: &str) -> bool {
    const NAMES: &[&str] = &[
        "barrel",
        "beacon",
        "bee_nest",
        "beehive",
        "bell",
        "blast_furnace",
        "brewing_stand",
        "calibrated_sculk_sensor",
        "campfire",
        "chain_command_block",
        "chest",
        "chiseled_bookshelf",
        "command_block",
        "comparator",
        "conduit",
        "crafter",
        "creaking_heart",
        "daylight_detector",
        "decorated_pot",
        "dispenser",
        "dropper",
        "enchanting_table",
        "end_gateway",
        "end_portal",
        "ender_chest",
        "furnace",
        "hopper",
        "jigsaw",
        "jukebox",
        "lectern",
        "moving_piston",
        "potent_sulfur",
        "repeating_command_block",
        "sculk_catalyst",
        "sculk_sensor",
        "sculk_shrieker",
        "smoker",
        "soul_campfire",
        "spawner",
        "structure_block",
        "suspicious_gravel",
        "suspicious_sand",
        "test_block",
        "test_instance_block",
        "trapped_chest",
        "trial_spawner",
        "vault",
    ];
    let n = name.strip_prefix("minecraft:").unwrap_or(name);
    NAMES.contains(&n)
        || [
            "_sign",
            "_shelf",
            "_banner",
            "shulker_box",
            "_head",
            "_skull",
            "copper_chest",
            "copper_golem_statue",
        ]
        .iter()
        .any(|s| n.ends_with(s))
}

/// `ArgProvider.access` for the provider named by the literal at `entries`
/// index `at` (`block`, `entity`, `storage`) with argument `arg`.
pub fn access(ctx: &Ctx<'_>, kind: &str, arg: &str) -> R<Accessor> {
    match kind {
        "storage" => Ok(Accessor::Storage(
            ctx.str(arg).map(str::to_owned).unwrap_or_default(),
        )),
        "entity" => Ok(Accessor::Entity(ctx.entity(arg)?)),
        _ => {
            let pos = super::blocks::loaded_pos(ctx, arg)?;
            let material = super::blocks::read_one(ctx, pos)?;
            if has_block_entity(material.info().name) {
                // SmolMC does not expose block entity NBT.
                Err(CommandError::new("command.failed"))
            } else {
                Err(CommandError::new("commands.data.block.invalid"))
            }
        }
    }
}

/// The compound of a player (`NbtPredicate.getEntityTagToCompare`), limited
/// to the fields SmolMC tracks.
fn player_tag(ctx: &Ctx<'_>, t: &Target) -> Tag {
    let p = t.cell.pos();
    let r = t.cell.rot();
    let u = t.uuid;
    let words: Vec<i32> = (0..4)
        .map(|i| i32::from_be_bytes([u[4 * i], u[4 * i + 1], u[4 * i + 2], u[4 * i + 3]]))
        .collect();
    let mut kv = vec![
        (
            "Pos".to_owned(),
            Tag::List(p.iter().map(|v| Tag::Double(*v)).collect()),
        ),
        (
            "Rotation".to_owned(),
            Tag::List(r.iter().map(|v| Tag::Float(*v)).collect()),
        ),
        ("UUID".to_owned(), Tag::IntArray(words)),
        (
            "Dimension".to_owned(),
            Tag::String("minecraft:overworld".into()),
        ),
        (
            "playerGameType".to_owned(),
            Tag::Int(i32::from(t.cell.mode.load(Relaxed))),
        ),
    ];
    if let Some(game) = ctx.svc.worlds.player_game(t.entity) {
        let g = game.lock().unwrap();
        kv.push(("Health".into(), Tag::Float(g.health)));
        kv.push(("foodLevel".into(), Tag::Int(g.food)));
        kv.push(("foodSaturationLevel".into(), Tag::Float(g.saturation)));
        kv.push(("foodExhaustionLevel".into(), Tag::Float(g.exhaustion)));
        kv.push((
            "Air".into(),
            Tag::Short(g.air_supply.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16),
        ));
        kv.push((
            "Fire".into(),
            Tag::Short(g.fire_ticks.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16),
        ));
        kv.push(("FallDistance".into(), Tag::Double(g.fall_distance)));
    }
    Tag::Compound(kv)
}

impl Accessor {
    pub fn get_data(&self, ctx: &Ctx<'_>) -> Tag {
        match self {
            Accessor::Storage(id) => ctx.svc.commands.exec.storage.get(id),
            Accessor::Entity(t) => player_tag(ctx, t),
        }
    }
    /// `DataAccessor.setData`: players refuse (`EntityDataAccessor`).
    pub fn set_data(&self, ctx: &Ctx<'_>, tag: Tag) -> R<()> {
        match self {
            Accessor::Storage(id) => {
                ctx.svc.commands.exec.storage.set(id, tag);
                Ok(())
            }
            Accessor::Entity(_) => Err(CommandError::new("commands.data.entity.invalid")),
        }
    }
    fn modified(&self) -> Component {
        match self {
            Accessor::Storage(id) => tr(
                "commands.data.storage.modified",
                vec![Component::literal(id.clone()).into()],
            ),
            Accessor::Entity(t) => tr(
                "commands.data.entity.modified",
                vec![t.display_name().into()],
            ),
        }
    }
    fn query(&self, tag: &Tag) -> Component {
        let v = pretty(tag).into();
        match self {
            Accessor::Storage(id) => tr(
                "commands.data.storage.query",
                vec![Component::literal(id.clone()).into(), v],
            ),
            Accessor::Entity(t) => tr(
                "commands.data.entity.query",
                vec![t.display_name().into(), v],
            ),
        }
    }
    fn get_message(&self, path: &Path, scale: f64, value: i32) -> Component {
        let path = Arg::Str(path.raw.clone().into());
        let scale = Arg::Str(format!("{scale:.2}").into());
        match self {
            Accessor::Storage(id) => tr(
                "commands.data.storage.get",
                vec![
                    path,
                    Component::literal(id.clone()).into(),
                    scale,
                    value.into(),
                ],
            ),
            Accessor::Entity(t) => tr(
                "commands.data.entity.get",
                vec![path, t.display_name().into(), scale, value.into()],
            ),
        }
    }
}

/// The provider literal (`block`/`entity`/`storage`) that follows the
/// literal `after` in the executed path.
fn provider_after(ctx: &Ctx<'_>, after: &str) -> Option<&'static str> {
    let g = super::tree::graph();
    let names: Vec<&str> = ctx
        .level
        .entries
        .iter()
        .map(|e| &*g.node(e.node).name)
        .collect();
    let i = names.iter().position(|n| *n == after)?;
    match *names.get(i + 1)? {
        "block" => Some("block"),
        "entity" => Some("entity"),
        "storage" => Some("storage"),
        _ => None,
    }
}

/// The entry name path below the `data` root literal.
fn path_names(ctx: &Ctx<'_>) -> Vec<&'static str> {
    let g = super::tree::graph();
    ctx.level
        .entries
        .iter()
        .map(|e| &*g.node(e.node).name)
        .collect()
}

fn path_arg(ctx: &Ctx<'_>, name: &str) -> R<Path> {
    Path::parse(ctx.raw(name).unwrap_or(""))
}

/// `Mth.floor`.
fn floor(v: f64) -> i32 {
    v.floor().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
}

/// `/data get|merge|modify|remove`.
pub fn data(ctx: &mut Ctx<'_>) -> Result<i32, CommandError> {
    let names = path_names(ctx);
    let sub = names
        .iter()
        .copied()
        .find(|n| matches!(*n, "get" | "merge" | "modify" | "remove"))
        .unwrap_or("");
    let kind = provider_after(ctx, sub).unwrap_or("storage");
    // `/data ... entity <sim selector>`: a world-simulated entity is
    // neither a hub player nor a mob, so `access`'s `ctx.entity` fails.
    // Vanilla `EntityArgument.entity` resolves any entity, so the query
    // goes to the world task and finishes deferred (`finish_data_query`).
    // A bare UUID naming a world-simulated item entity resolves through
    // the drop query (`finish_data_item`). A write (`merge`/`modify`/
    // `remove`) is refused: SmolMC does not model entity NBT writes for
    // sim entities.
    if kind == "entity" && ctx.entity("target").is_err() {
        let sim = super::combat::selector_sim(ctx, "target").ok();
        let uuid = target_uuid(ctx, "target");
        if sim.is_some() || uuid.is_some() {
            if sub != "get" {
                return Err(CommandError::new("command.failed"));
            }
            let path = if ctx.arg("path").is_some() {
                Some(path_arg(ctx, "path")?)
            } else {
                None
            };
            let scale = match ctx.arg("scale") {
                Some(Value::Double(v)) => Some(*v),
                _ => None,
            };
            if let Some(uuid) = uuid {
                let (tx, rx) = tokio::sync::oneshot::channel();
                ctx.svc
                    .replication
                    .get()
                    .ok_or_else(|| CommandError::new("command.failed"))?
                    .control_world(
                        ctx.src.world.id,
                        crate::replication::WorldOp::QueryDrop { uuid, reply: tx },
                    )
                    .map_err(|_| CommandError::new("command.failed"))?;
                ctx.deferred
                    .push(super::Deferred::DataQueryItem { rx, path, scale });
                return Ok(1);
            }
            let (tx, rx) = tokio::sync::oneshot::channel();
            ctx.svc
                .replication
                .get()
                .ok_or_else(|| CommandError::new("command.failed"))?
                .control_world(
                    ctx.src.world.id,
                    crate::replication::WorldOp::QuerySim { reply: tx },
                )
                .map_err(|_| CommandError::new("command.failed"))?;
            ctx.deferred.push(super::Deferred::DataQuery {
                rx,
                sim_kind: sim.unwrap(),
                path,
                scale,
            });
            return Ok(1);
        }
    }
    let target = access(ctx, kind, "target")?;
    match sub {
        "get" => {
            let data = target.get_data(ctx);
            if ctx.arg("path").is_none() {
                ctx.success(target.query(&data), false);
                return Ok(1);
            }
            let path = path_arg(ctx, "path")?;
            let found = path.get(&data)?;
            if found.len() > 1 {
                return Err(CommandError::new("commands.data.get.multiple"));
            }
            let tag = &found[0];
            if let Some(Value::Double(scale)) = ctx.arg("scale") {
                let scale = *scale;
                let Some(v) = as_f64(tag) else {
                    return Err(CommandError::with_args(
                        "commands.data.get.invalid",
                        vec![Arg::Str(path.raw.clone().into())],
                    ));
                };
                let result = floor(v * scale);
                ctx.success(target.get_message(&path, scale, result), false);
                return Ok(result);
            }
            let result = match tag {
                Tag::List(l) => l.len() as i32,
                Tag::ByteArray(a) => a.len() as i32,
                Tag::IntArray(a) => a.len() as i32,
                Tag::LongArray(a) => a.len() as i32,
                Tag::Compound(kv) => kv.len() as i32,
                Tag::String(s) => s.encode_utf16().count() as i32,
                n => floor(as_f64(n).unwrap_or(0.0)),
            };
            ctx.success(target.query(tag), false);
            Ok(result)
        }
        "merge" => {
            let Some(Value::Nbt(Tag::Compound(nbt))) = ctx.arg("nbt").cloned() else {
                return Err(CommandError::new("argument.nbt.expected.compound"));
            };
            let old = target.get_data(ctx);
            if too_deep(&Tag::Compound(nbt.clone()), 0) {
                return Err(CommandError::new("arguments.nbtpath.too_deep"));
            }
            let mut result = old.clone();
            if let Tag::Compound(kv) = &mut result {
                merge(kv, &nbt);
            }
            if tag_eq(&old, &result) {
                return Err(CommandError::new("commands.data.merge.failed"));
            }
            target.set_data(ctx, result)?;
            ctx.success(target.modified(), true);
            Ok(1)
        }
        "remove" => {
            let path = path_arg(ctx, "path")?;
            let mut data = target.get_data(ctx);
            let n = path.remove(&mut data);
            if n == 0 {
                return Err(CommandError::new("commands.data.merge.failed"));
            }
            target.set_data(ctx, data)?;
            ctx.success(target.modified(), true);
            Ok(n)
        }
        "modify" => modify(ctx, &names, target),
        _ => super::handlers::unsupported(ctx),
    }
}

/// Finishes a deferred `/data get entity <sim selector>` once the world
/// task replies with the simulated entities' states.
///
/// VANILLA: `EntityDataAccessor.getPrintSuccess` renders
/// `commands.data.entity.query[displayName, toPrettyComponent(data)]`,
/// where `data` is `NbtPredicate.getEntityTagToCompare` = the entity's
/// `saveWithoutId`. For an interaction whose `attack` PlayerAction was
/// recorded (`Interaction.skipAttackInteraction`, Interaction.java:96-107),
/// `saveWithoutId` stores `attack:{player:<int[4] via
/// UUIDUtil.uuidToIntArray>, timestamp:<long game time>}` (the
/// `PlayerAction.CODEC` fields, Interaction.java:181-186). The path
/// (`attack.player`) selects the int array; `TextComponentTagVisitor`
/// prints it `[I; a, b, c, d]`.
///
/// SmolMC models only the recorded `attack` PlayerAction (an interaction's
/// other saved fields and every other sim kind's full NBT are not
/// serialized), so the compound carries `attack` when present and the path
/// is applied to it. LIMIT: a sim entity with no recorded `attack` yields
/// an empty compound, so `attack.player` reports nothing found.
pub fn finish_data_query(
    ctx: &mut Ctx<'_>,
    infos: Vec<crate::replication::SimEntityInfo>,
    kind: &str,
    path: Option<Path>,
    scale: Option<f64>,
) {
    let Some(info) = infos.iter().find(|i| i.kind == kind) else {
        ctx.failure(Component::key("argument.entity.notfound.entity"));
        return;
    };
    // `UUIDUtil.uuidToIntArray`: big-endian most/least significant words.
    let mut kv: Vec<(String, Tag)> = Vec::new();
    if let Some((uuid, ts)) = info.attack {
        let words: Vec<i32> = (0..4)
            .map(|i| {
                i32::from_be_bytes([
                    uuid[4 * i],
                    uuid[4 * i + 1],
                    uuid[4 * i + 2],
                    uuid[4 * i + 3],
                ])
            })
            .collect();
        kv.push((
            "attack".to_owned(),
            Tag::Compound(vec![
                ("player".to_owned(), Tag::IntArray(words)),
                ("timestamp".to_owned(), Tag::Long(ts)),
            ]),
        ));
    }
    let tag = Tag::Compound(kv);
    // `Entity.getName` → `getTypeName` (`entity.minecraft.<kind>`) for a
    // sim entity without a custom name.
    let name = Component::translatable(format!("entity.minecraft.{kind}"), Vec::new());
    let selected = match &path {
        Some(path) => match path.get(&tag) {
            Ok(tags) if tags.len() > 1 => {
                ctx.failure(Component::key("commands.data.get.multiple"));
                return;
            }
            Ok(tags) => tags.into_iter().next().unwrap_or(Tag::Compound(Vec::new())),
            Err(e) => {
                ctx.failure(*e.message);
                return;
            }
        },
        None => tag,
    };
    if let Some(scale) = scale {
        let Some(v) = as_f64(&selected) else {
            ctx.failure(
                *CommandError::with_args(
                    "commands.data.get.invalid",
                    vec![Arg::Str(
                        path.as_ref()
                            .map(|p| p.raw.clone())
                            .unwrap_or_default()
                            .into(),
                    )],
                )
                .message,
            );
            return;
        };
        let result = floor(v * scale);
        ctx.success(
            tr(
                "commands.data.entity.get",
                vec![
                    Arg::Str(
                        path.as_ref()
                            .map(|p| p.raw.clone())
                            .unwrap_or_default()
                            .into(),
                    ),
                    name.into(),
                    Arg::Str(format!("{scale:.2}").into()),
                    result.into(),
                ],
            ),
            false,
        );
        return;
    }
    ctx.success(
        tr(
            "commands.data.entity.query",
            vec![name.into(), pretty(&selected).into()],
        ),
        false,
    );
}

/// The bare UUID a `/data get entity <uuid>` target names
/// (`EntityArgument` accepts a UUID string); `None` for selectors and
/// player names.
fn target_uuid(ctx: &Ctx<'_>, arg: &str) -> Option<[u8; 16]> {
    match ctx.arg(arg)? {
        Value::Uuid(u) => Some(*u),
        Value::Profile(Err(raw)) => super::selector::parse_uuid(raw),
        Value::Selector(sel) => sel.uuid,
        _ => None,
    }
}

/// `/data get entity <uuid>` of a world-simulated item entity: the drop
/// snapshot the world replied with, formatted like the sim-entity query.
pub fn finish_data_item(
    ctx: &mut Ctx<'_>,
    snapshot: Option<crate::replication::EntitySnap>,
    path: Option<Path>,
    scale: Option<f64>,
) {
    let Some(s) = snapshot else {
        ctx.failure(Component::key("argument.entity.notfound.entity"));
        return;
    };
    // `ItemEntity`/`ExperienceOrb.addAdditionalSaveData`: item drops carry
    // `Age`/`PickupDelay` shorts, the `Item:{id,count}` compound and
    // `NoGravity` byte; orbs carry `Value` (short), `Count` (int) and
    // `Age` (short, only when positive — vanilla omits it at 0).
    let (tag, name) = match s {
        crate::replication::EntitySnap::Item(s) => (
            Tag::Compound(vec![
                (
                    "Age".to_owned(),
                    Tag::Short(s.age.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16),
                ),
                (
                    "PickupDelay".to_owned(),
                    Tag::Short(
                        s.pickup_delay
                            .clamp(i32::from(i16::MIN), i32::from(i16::MAX))
                            as i16,
                    ),
                ),
                (
                    "Item".to_owned(),
                    Tag::Compound(vec![
                        (
                            "id".to_owned(),
                            Tag::String(format!("minecraft:{}", s.item_id)),
                        ),
                        ("count".to_owned(), Tag::Byte(s.count as i8)),
                    ]),
                ),
                (
                    "NoGravity".to_owned(),
                    Tag::Byte(i32::from(s.no_gravity) as i8),
                ),
            ]),
            // `Entity.getName` -> `getTypeName` (`entity.minecraft.item`).
            Component::translatable("entity.minecraft.item", Vec::new()),
        ),
        crate::replication::EntitySnap::Orb(s) => {
            let mut fields = vec![
                (
                    "Value".to_owned(),
                    Tag::Short(s.value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16),
                ),
                ("Count".to_owned(), Tag::Int(s.count)),
            ];
            if s.age > 0 {
                fields.push((
                    "Age".to_owned(),
                    Tag::Short(s.age.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16),
                ));
            }
            (
                Tag::Compound(fields),
                Component::translatable("entity.minecraft.experience_orb", Vec::new()),
            )
        }
    };
    let selected = match &path {
        Some(path) => match path.get(&tag) {
            Ok(tags) if tags.len() > 1 => {
                ctx.failure(Component::key("commands.data.get.multiple"));
                return;
            }
            Ok(tags) => tags.into_iter().next().unwrap_or(Tag::Compound(Vec::new())),
            Err(e) => {
                ctx.failure(*e.message);
                return;
            }
        },
        None => tag,
    };
    if let Some(scale) = scale {
        let Some(v) = as_f64(&selected) else {
            ctx.failure(
                *CommandError::with_args(
                    "commands.data.get.invalid",
                    vec![Arg::Str(
                        path.as_ref()
                            .map(|p| p.raw.clone())
                            .unwrap_or_default()
                            .into(),
                    )],
                )
                .message,
            );
            return;
        };
        let result = floor(v * scale);
        ctx.success(
            tr(
                "commands.data.entity.get",
                vec![
                    Arg::Str(
                        path.as_ref()
                            .map(|p| p.raw.clone())
                            .unwrap_or_default()
                            .into(),
                    ),
                    name.into(),
                    Arg::Str(format!("{scale:.2}").into()),
                    result.into(),
                ],
            ),
            false,
        );
        return;
    }
    ctx.success(
        tr(
            "commands.data.entity.query",
            vec![name.into(), pretty(&selected).into()],
        ),
        false,
    );
}

/// `DataCommands.decorateModification` / `manipulateData`.
fn modify(ctx: &mut Ctx<'_>, names: &[&str], target: Accessor) -> Result<i32, CommandError> {
    let op = names
        .iter()
        .copied()
        .find(|n| matches!(*n, "set" | "merge" | "append" | "prepend" | "insert"))
        .unwrap_or("");
    let op_at = names.iter().rposition(|n| *n == op).unwrap_or(0);
    let source_kind = names.get(op_at + 1).copied().unwrap_or("");
    let sources: Vec<Tag> = match source_kind {
        "value" => match ctx.arg("value") {
            Some(Value::Nbt(t)) => vec![t.clone()],
            _ => return Err(CommandError::new("command.failed")),
        },
        "from" | "string" => {
            let kind = names.get(op_at + 2).copied().unwrap_or("storage");
            let source = access(ctx, kind, "source")?;
            let data = source.get_data(ctx);
            let tags = if ctx.arg("sourcePath").is_some() {
                path_arg(ctx, "sourcePath")?.get(&data)?
            } else {
                vec![data]
            };
            if source_kind == "string" {
                let mut out = Vec::with_capacity(tags.len());
                for t in &tags {
                    let text = match t {
                        Tag::String(s) => s.clone(),
                        Tag::Compound(_)
                        | Tag::List(_)
                        | Tag::ByteArray(_)
                        | Tag::IntArray(_)
                        | Tag::LongArray(_) => {
                            return Err(CommandError::with_args(
                                "commands.data.modify.expected_value",
                                vec![Arg::Str(snbt(t).into())],
                            ));
                        }
                        n => snbt(n),
                    };
                    out.push(Tag::String(substring(
                        &text,
                        ctx.int("start"),
                        ctx.int("end"),
                    )?));
                }
                out
            } else {
                tags
            }
        }
        // `compute` sources need context providers SmolMC does not model.
        _ => return super::handlers::unsupported(ctx),
    };
    let path = path_arg(ctx, "targetPath")?;
    let mut data = target.get_data(ctx);
    let n = match op {
        "set" => match sources.last() {
            Some(v) => path.set(&mut data, v)?,
            None => 0,
        },
        "merge" => path.merge_into(&mut data, &sources)?,
        "append" => path.insert(-1, &mut data, &sources)?,
        "prepend" => path.insert(0, &mut data, &sources)?,
        "insert" => path.insert(ctx.int("index").unwrap_or(0), &mut data, &sources)?,
        _ => 0,
    };
    if n == 0 {
        return Err(CommandError::new("commands.data.merge.failed"));
    }
    target.set_data(ctx, data)?;
    ctx.success(target.modified(), true);
    Ok(n)
}

/// `DataCommands.substring` / `validatedSubstring` over UTF-16 units.
fn substring(text: &str, start: Option<i32>, end: Option<i32>) -> R<String> {
    let Some(start) = start else {
        return Ok(text.to_owned());
    };
    let units: Vec<u16> = text.encode_utf16().collect();
    let len = units.len() as i64;
    let offset = |i: i32| {
        if i >= 0 {
            i64::from(i)
        } else {
            len + i64::from(i)
        }
    };
    let a = offset(start);
    let b = end.map_or(len, offset);
    if a < 0 || b > len || a > b {
        return Err(CommandError::with_args(
            "commands.data.modify.invalid_substring",
            vec![(a as i32).into(), (b as i32).into()],
        ));
    }
    Ok(String::from_utf16_lossy(&units[a as usize..b as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Tag {
        snbt::parse_value(&mut Reader::new(s)).unwrap()
    }

    #[test]
    fn paths_get_set_insert_remove_like_vanilla() {
        let mut t = parse("{a:5,l:[1,2],c:{d:\"x\"}}");
        assert_eq!(
            Path::parse("a").unwrap().get(&t).unwrap(),
            vec![Tag::Int(5)]
        );
        assert_eq!(Path::parse("l[]").unwrap().count(&t), 2);
        assert_eq!(
            Path::parse("l[-1]").unwrap().get(&t).unwrap(),
            vec![Tag::Int(2)]
        );
        assert_eq!(
            Path::parse("c.d").unwrap().get(&t).unwrap()[0],
            Tag::String("x".into())
        );
        let e = Path::parse("c.e.f").unwrap().get(&t).unwrap_err();
        assert_eq!(e.message.plain(), "arguments.nbtpath.nothing_found[c.e]");
        assert_eq!(
            Path::parse("a").unwrap().set(&mut t, &Tag::Int(5)).unwrap(),
            0
        );
        assert_eq!(
            Path::parse("x.y")
                .unwrap()
                .set(&mut t, &Tag::Int(1))
                .unwrap(),
            1
        );
        assert_eq!(
            Path::parse("x.y").unwrap().get(&t).unwrap(),
            vec![Tag::Int(1)]
        );
        assert_eq!(
            Path::parse("l")
                .unwrap()
                .insert(-1, &mut t, &[Tag::Int(3)])
                .unwrap(),
            1
        );
        assert_eq!(Path::parse("l[]").unwrap().count(&t), 3);
        assert_eq!(Path::parse("l[0]").unwrap().remove(&mut t), 1);
        assert_eq!(Path::parse("nope").unwrap().remove(&mut t), 0);
        assert_eq!(
            snbt(&Path::parse("l").unwrap().get(&t).unwrap()[0]),
            "[2,3]"
        );
    }

    #[test]
    fn renders_like_tag_visitors() {
        assert_eq!(java_float(1.5), "1.5");
        assert_eq!(java_float(2.0), "2.0");
        assert_eq!(java_double(1e10), "1.0E10");
        assert_eq!(java_double(-0.5), "-0.5");
        assert_eq!(snbt(&parse("{b:1b,a:\"x\"}")), "{a:\"x\",b:1b}");
        assert_eq!(quote("it's"), "\"it's\"");
        assert_eq!(pretty(&parse("{a:5}")).plain(), "{a: 5}");
        assert_eq!(pretty(&parse("6s")).plain(), "6s");
        assert_eq!(pretty(&parse("\"hello\"")).plain(), "\"hello\"");
        assert_eq!(pretty(&parse("[1,2]")).plain(), "[1, 2]");
    }

    #[test]
    fn substring_bounds() {
        assert_eq!(substring("hello", Some(1), Some(3)).unwrap(), "el");
        assert_eq!(substring("hello", Some(-2), None).unwrap(), "lo");
        assert!(substring("hello", Some(3), Some(1)).is_err());
        assert!(substring("hello", Some(0), Some(6)).is_err());
    }
}
