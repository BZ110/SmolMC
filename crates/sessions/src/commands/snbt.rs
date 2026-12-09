//! SNBT for command arguments (`nbt/TagParser.java`, `nbt/SnbtGrammar.java`).
//!
//! Accepts the 26.3 syntax SmolMC's commands need: compounds, lists,
//! typed arrays, quoted strings with escapes, unquoted strings, booleans,
//! and numbers with sign, underscores, hex/binary prefixes, exponents and
//! type suffixes. Values are encoded straight to network NBT with compound
//! keys in `java.util.HashMap` order (`CompoundTag` is a HashMap).
//!
//! LIMITS: malformed input reports `parsing.expected` /
//! `argument.nbt.expected.compound` / `snbt.parser.*` keys at the failing
//! cursor; the packrat grammar's exact multi-alternative messages are not
//! reproduced.
use super::reader::{CommandError, Reader, Result, err_str};
use smolmc_protocol_777::text::{
    TAG_BYTE, TAG_BYTE_ARRAY, TAG_COMPOUND, TAG_DOUBLE, TAG_END, TAG_FLOAT, TAG_INT, TAG_INT_ARRAY,
    TAG_LIST, TAG_LONG, TAG_LONG_ARRAY, TAG_SHORT, TAG_STRING, java_string_hash, named,
    string_payload,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    String(String),
    List(Vec<Tag>),
    Compound(Vec<(String, Tag)>),
    ByteArray(Vec<i8>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl Tag {
    pub fn id(&self) -> u8 {
        match self {
            Tag::Byte(_) => TAG_BYTE,
            Tag::Short(_) => TAG_SHORT,
            Tag::Int(_) => TAG_INT,
            Tag::Long(_) => TAG_LONG,
            Tag::Float(_) => TAG_FLOAT,
            Tag::Double(_) => TAG_DOUBLE,
            Tag::String(_) => TAG_STRING,
            Tag::List(_) => TAG_LIST,
            Tag::Compound(_) => TAG_COMPOUND,
            Tag::ByteArray(_) => TAG_BYTE_ARRAY,
            Tag::IntArray(_) => TAG_INT_ARRAY,
            Tag::LongArray(_) => TAG_LONG_ARRAY,
        }
    }
    /// Anonymous network NBT: tag id, then payload.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(32);
        out.push(self.id());
        self.payload(&mut out);
        out
    }
    pub fn get(&self, key: &str) -> Option<&Tag> {
        match self {
            Tag::Compound(kv) => kv.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Tag::String(s) => Some(s),
            _ => None,
        }
    }
    fn payload(&self, out: &mut Vec<u8>) {
        match self {
            Tag::Byte(v) => out.push(*v as u8),
            Tag::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Float(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::Double(v) => out.extend_from_slice(&v.to_be_bytes()),
            Tag::String(s) => string_payload(out, s),
            Tag::List(items) => {
                let mut ty = TAG_END;
                for it in items {
                    if ty == TAG_END {
                        ty = it.id();
                    } else if ty != it.id() {
                        ty = TAG_COMPOUND;
                        break;
                    }
                }
                out.push(ty);
                out.extend_from_slice(&(items.len() as i32).to_be_bytes());
                for it in items {
                    let wrap = ty == TAG_COMPOUND
                        && match it {
                            Tag::Compound(kv) => kv.len() == 1 && kv[0].0.is_empty(),
                            _ => true,
                        };
                    if wrap {
                        named(out, it.id(), "");
                        it.payload(out);
                        out.push(TAG_END);
                    } else {
                        it.payload(out);
                    }
                }
            }
            Tag::Compound(kv) => {
                for &i in &hashmap_order(kv) {
                    let (k, v) = &kv[i];
                    named(out, v.id(), k);
                    v.payload(out);
                }
                out.push(TAG_END);
            }
            Tag::ByteArray(v) => {
                out.extend_from_slice(&(v.len() as i32).to_be_bytes());
                out.extend(v.iter().map(|b| *b as u8));
            }
            Tag::IntArray(v) => {
                out.extend_from_slice(&(v.len() as i32).to_be_bytes());
                for x in v {
                    out.extend_from_slice(&x.to_be_bytes());
                }
            }
            Tag::LongArray(v) => {
                out.extend_from_slice(&(v.len() as i32).to_be_bytes());
                for x in v {
                    out.extend_from_slice(&x.to_be_bytes());
                }
            }
        }
    }
}

/// `HashMap` iteration order for any number of keys (duplicates already
/// removed by the parser: a later key replaces the earlier value in place).
fn hashmap_order(kv: &[(String, Tag)]) -> Vec<usize> {
    let mut cap = 16usize;
    while kv.len() * 4 > cap * 3 {
        cap *= 2;
    }
    let mut idx: Vec<usize> = (0..kv.len()).collect();
    idx.sort_by_key(|&i| {
        let h = java_string_hash(&kv[i].0) as u32;
        (h ^ (h >> 16)) & (cap as u32 - 1)
    });
    idx
}

/// `TagParser.parseCompoundAsArgument`.
pub fn parse_compound(r: &mut Reader<'_>) -> Result<Tag> {
    let start = r.cursor;
    let tag = parse_value(r)?;
    if !matches!(tag, Tag::Compound(_)) {
        r.cursor = start;
        return Err(CommandError::new("argument.nbt.expected.compound").at(start));
    }
    Ok(tag)
}

/// `Tag.MAX_DEPTH` / `NbtAccounter`'s stack depth: no deeper tag can be
/// stored or sent. The parser recurses once per nested compound or list,
/// so without this bound a 32767-character `[[[...]]]` argument
/// overflows an 8 MiB stack and aborts the process (measured at about
/// 16,000 levels in release builds).
pub const MAX_DEPTH: usize = 512;

/// `TagParser.parseAsArgument` (any tag).
pub fn parse_value(r: &mut Reader<'_>) -> Result<Tag> {
    value_at(r, 0)
}

/// [`parse_value`] inside `depth` enclosing compounds and lists.
fn value_at(r: &mut Reader<'_>, depth: usize) -> Result<Tag> {
    r.skip_whitespace();
    if !r.can_read() {
        return Err(CommandError::new("snbt.parser.expected_unquoted_string").at(r.cursor));
    }
    if depth >= MAX_DEPTH && matches!(r.peek(), b'{' | b'[') {
        return Err(CommandError::new("arguments.nbtpath.too_deep").at(r.cursor));
    }
    match r.peek() {
        b'{' => parse_compound_body(r, depth + 1),
        b'[' => parse_list(r, depth + 1),
        b'"' | b'\'' => {
            let q = r.peek();
            r.skip();
            Ok(Tag::String(read_quoted(r, q)?))
        }
        _ => parse_unquoted(r),
    }
}

fn expect(r: &mut Reader<'_>, c: u8) -> Result<()> {
    r.skip_whitespace();
    r.expect(c)
}

fn parse_compound_body(r: &mut Reader<'_>, depth: usize) -> Result<Tag> {
    r.expect(b'{')?;
    let mut kv: Vec<(String, Tag)> = Vec::new();
    loop {
        r.skip_whitespace();
        if r.can_read() && r.peek() == b'}' {
            r.skip();
            return Ok(Tag::Compound(kv));
        }
        let key_at = r.cursor;
        let key = if r.can_read() && matches!(r.peek(), b'"' | b'\'') {
            let q = r.peek();
            r.skip();
            read_quoted(r, q)?
        } else {
            r.read_unquoted().to_owned()
        };
        if key.is_empty() && r.input[key_at..r.cursor].is_empty() {
            return Err(CommandError::new("snbt.parser.empty_key").at(key_at));
        }
        expect(r, b':')?;
        let value = value_at(r, depth)?;
        if let Some(slot) = kv.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
        } else {
            kv.push((key, value));
        }
        r.skip_whitespace();
        if r.can_read() && r.peek() == b',' {
            r.skip();
            continue;
        }
        expect(r, b'}')?;
        return Ok(Tag::Compound(kv));
    }
}

fn parse_list(r: &mut Reader<'_>, depth: usize) -> Result<Tag> {
    r.expect(b'[')?;
    let array = match (r.peek_at(0), r.peek_at(1)) {
        (Some(t @ (b'B' | b'I' | b'L')), Some(b';')) => {
            r.cursor += 2;
            Some(t)
        }
        _ => None,
    };
    let mut items = Vec::new();
    loop {
        r.skip_whitespace();
        if r.can_read() && r.peek() == b']' {
            r.skip();
            break;
        }
        let at = r.cursor;
        let v = value_at(r, depth)?;
        if array.is_some() && !is_number(&v) {
            return Err(CommandError::new("snbt.parser.invalid_array_element_type").at(at));
        }
        items.push(v);
        r.skip_whitespace();
        if r.can_read() && r.peek() == b',' {
            r.skip();
            continue;
        }
        expect(r, b']')?;
        break;
    }
    Ok(match array {
        Some(b'B') => Tag::ByteArray(items.iter().map(|t| num(t) as i8).collect()),
        Some(b'I') => Tag::IntArray(items.iter().map(|t| num(t) as i32).collect()),
        Some(_) => Tag::LongArray(items.iter().map(num).collect()),
        None => Tag::List(items),
    })
}

fn is_number(t: &Tag) -> bool {
    matches!(t, Tag::Byte(_) | Tag::Short(_) | Tag::Int(_) | Tag::Long(_))
}

fn num(t: &Tag) -> i64 {
    match *t {
        Tag::Byte(v) => v.into(),
        Tag::Short(v) => v.into(),
        Tag::Int(v) => v.into(),
        Tag::Long(v) => v,
        _ => 0,
    }
}

fn read_quoted(r: &mut Reader<'_>, quote: u8) -> Result<String> {
    let mut out = String::new();
    while r.can_read() {
        let at = r.cursor;
        let c = r.read_char();
        if c as u32 == u32::from(quote) {
            return Ok(out);
        }
        if c != '\\' {
            out.push(c);
            continue;
        }
        if !r.can_read() {
            break;
        }
        let e = r.read_char();
        match e {
            '\\' | '"' | '\'' => out.push(e),
            'b' => out.push('\u{8}'),
            's' => out.push(' '),
            't' => out.push('\t'),
            'n' => out.push('\n'),
            'f' => out.push('\u{c}'),
            'r' => out.push('\r'),
            'x' | 'u' | 'U' => {
                let n = match e {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let hex = r.input.get(r.cursor..r.cursor + n).unwrap_or("");
                let cp = u32::from_str_radix(hex, 16).ok().filter(|_| hex.len() == n);
                let Some(ch) = cp.and_then(char::from_u32) else {
                    return Err(
                        err_str("snbt.parser.expected_hex_escape", &n.to_string()).at(r.cursor)
                    );
                };
                r.cursor += n;
                out.push(ch);
            }
            other => {
                r.cursor = at;
                return Err(err_str("parsing.quote.escape", &other.to_string()).at(at));
            }
        }
    }
    Err(CommandError::new("parsing.quote.expected.end").at(r.cursor))
}

fn parse_unquoted(r: &mut Reader<'_>) -> Result<Tag> {
    let start = r.cursor;
    let text = r.read_unquoted();
    if text.is_empty() {
        return Err(CommandError::new("snbt.parser.expected_unquoted_string").at(start));
    }
    match text {
        "true" => return Ok(Tag::Byte(1)),
        "false" => return Ok(Tag::Byte(0)),
        _ => {}
    }
    Ok(number(text).unwrap_or_else(|| Tag::String(text.to_owned())))
}

/// Numeric literal forms of `SnbtGrammar`.
fn number(text: &str) -> Option<Tag> {
    let first = text.as_bytes()[0];
    if !(first.is_ascii_digit() || matches!(first, b'-' | b'+' | b'.')) {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let t = lower.replace('_', "");
    let (neg, body) = match t.as_bytes()[0] {
        b'-' => (true, &t[1..]),
        b'+' => (false, &t[1..]),
        _ => (false, &t[..]),
    };
    // Integers: optional radix prefix, optional signedness + size suffix.
    let (radix, digits) = if let Some(h) = body.strip_prefix("0x") {
        (16, h)
    } else if let Some(b) = body.strip_prefix("0b") {
        (2, b)
    } else {
        (10, body)
    };
    let int_suffix = [
        "ub", "us", "ui", "ul", "sb", "ss", "si", "sl", "b", "s", "i", "l",
    ]
    .iter()
    .find(|s| digits.ends_with(**s) && digits.len() > s.len());
    let (core, suffix) = match int_suffix {
        Some(s) if radix == 16 && !s.starts_with(['u', 's']) && *s != "l" && *s != "i" => {
            (digits, "")
        }
        Some(s) => (&digits[..digits.len() - s.len()], *s),
        None => (digits, ""),
    };
    if !core.is_empty() && core.bytes().all(|b| (b as char).is_digit(radix)) {
        let v = i128::from_str_radix(core, radix).ok()?;
        let v = if neg { -v } else { v };
        // `u`/`s` signedness prefix, then the size (`6s` is a short).
        let kind = if suffix.len() == 2 {
            &suffix[1..]
        } else {
            suffix
        };
        return Some(match kind {
            "b" => Tag::Byte(
                i8::try_from(v)
                    .ok()
                    .or_else(|| u8::try_from(v).ok().map(|u| u as i8))?,
            ),
            "s" => Tag::Short(
                i16::try_from(v)
                    .ok()
                    .or_else(|| u16::try_from(v).ok().map(|u| u as i16))?,
            ),
            "l" => Tag::Long(
                i64::try_from(v)
                    .ok()
                    .or_else(|| u64::try_from(v).ok().map(|u| u as i64))?,
            ),
            _ => Tag::Int(
                i32::try_from(v)
                    .ok()
                    .or_else(|| u32::try_from(v).ok().map(|u| u as i32))?,
            ),
        });
    }
    if radix != 10 {
        return None;
    }
    let (core, float) = if let Some(c) = body.strip_suffix('f') {
        (c, true)
    } else if let Some(c) = body.strip_suffix('d') {
        (c, false)
    } else {
        (body, false)
    };
    let valid = !core.is_empty()
        && core.bytes().any(|b| b.is_ascii_digit())
        && core
            .bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'e' | b'-' | b'+'));
    if !valid {
        return None;
    }
    let v: f64 = core.parse().ok()?;
    let v = if neg { -v } else { v };
    if !v.is_finite() {
        return None;
    }
    Some(if float {
        Tag::Float(v as f32)
    } else {
        Tag::Double(v)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(s: &str) -> Tag {
        parse_value(&mut Reader::new(s)).unwrap()
    }
    #[test]
    fn values() {
        assert_eq!(p("1b"), Tag::Byte(1));
        assert_eq!(p("true"), Tag::Byte(1));
        assert_eq!(p("-5"), Tag::Int(-5));
        assert_eq!(p("3l"), Tag::Long(3));
        assert_eq!(p("1.5f"), Tag::Float(1.5));
        assert_eq!(p("2.0"), Tag::Double(2.0));
        assert_eq!(p("abc"), Tag::String("abc".into()));
        assert_eq!(p("'a\\'b'"), Tag::String("a'b".into()));
        assert_eq!(p("[I;1,2]"), Tag::IntArray(vec![1, 2]));
        assert_eq!(
            p("{text:\"x\",color:red}"),
            Tag::Compound(vec![
                ("text".into(), Tag::String("x".into())),
                ("color".into(), Tag::String("red".into()))
            ])
        );
        // HashMap order: color before text.
        let b = p("{text:\"x\",color:red}").encode();
        assert_eq!(&b[..9], &[10, 8, 0, 5, b'c', b'o', b'l', b'o', b'r']);
        assert!(parse_compound(&mut Reader::new("[1]")).is_err());
    }

    /// `Tag.MAX_DEPTH`: 512 nested compounds and lists parse, deeper input
    /// fails cleanly instead of overflowing the stack (measured: a
    /// 32767-character `[[[...]]]` aborted the process on an 8 MiB stack).
    #[test]
    fn nesting_is_bounded_by_the_nbt_depth_limit() {
        std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(|| {
                let nested = |n: usize| format!("{}1{}", "[".repeat(n), "]".repeat(n));
                assert!(parse_value(&mut Reader::new(&nested(MAX_DEPTH))).is_ok());
                for n in [MAX_DEPTH + 1, 16_383] {
                    let e = parse_value(&mut Reader::new(&nested(n))).unwrap_err();
                    assert_eq!(e.cursor, Some(MAX_DEPTH));
                }
                let compounds = format!("{}1{}", "{a:".repeat(8_000), "}".repeat(8_000));
                assert!(parse_value(&mut Reader::new(&compounds)).is_err());
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
