//! Brigadier `StringReader` and `CommandSyntaxException` equivalents.
//!
//! Semantics follow `com.mojang.brigadier.StringReader` (the library is not
//! part of `unz/`; vanilla's translatable messages for its built-in
//! exceptions are in `unz/net/minecraft/commands/BrigadierExceptions.java`).
//! The cursor is a byte offset into the UTF-8 command; it only differs from
//! Java's UTF-16 index for non-ASCII input, and [`CommandError`] converts
//! when it renders the error context.
use smolmc_protocol_777::text::{Arg, Component};

/// A `CommandSyntaxException`: the raw (translatable) message, and the
/// cursor when the exception was created with context.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandError {
    /// Boxed: keeps `Result<T, CommandError>` small on the parse path.
    pub message: Box<Component>,
    pub cursor: Option<usize>,
}

impl CommandError {
    /// `SimpleCommandExceptionType.create()` (no context).
    pub fn new(key: &'static str) -> Self {
        Self {
            message: Box::new(Component::key(key)),
            cursor: None,
        }
    }
    pub fn with_args(key: &'static str, args: Vec<Arg>) -> Self {
        Self {
            message: Box::new(Component::translatable(key, args)),
            cursor: None,
        }
    }
    pub fn from_component(message: Component) -> Self {
        Self {
            message: Box::new(message),
            cursor: None,
        }
    }
    /// `createWithContext(reader)`.
    pub fn at(mut self, cursor: usize) -> Self {
        self.cursor = Some(cursor);
        self
    }
}

pub type Result<T> = std::result::Result<T, CommandError>;

/// `Component.translatableEscape(key, String)`.
pub(crate) fn err_str(key: &'static str, value: &str) -> CommandError {
    CommandError::with_args(key, vec![Arg::Str(value.to_owned().into())])
}

#[derive(Clone, Copy, Debug)]
pub struct Reader<'a> {
    pub input: &'a str,
    pub cursor: usize,
}

pub fn is_allowed_number(c: u8) -> bool {
    c.is_ascii_digit() || c == b'.' || c == b'-'
}

pub fn is_allowed_unquoted(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.' | b'+')
}

fn is_quote(c: u8) -> bool {
    c == b'"' || c == b'\''
}

impl<'a> Reader<'a> {
    pub fn new(input: &'a str) -> Self {
        Self { input, cursor: 0 }
    }
    pub fn at(input: &'a str, cursor: usize) -> Self {
        Self { input, cursor }
    }
    pub fn bytes(&self) -> &'a [u8] {
        self.input.as_bytes()
    }
    pub fn remaining(&self) -> &'a str {
        &self.input[self.cursor..]
    }
    pub fn can_read_n(&self, n: usize) -> bool {
        self.cursor + n <= self.input.len()
    }
    pub fn can_read(&self) -> bool {
        self.cursor < self.input.len()
    }
    /// Byte at the cursor (ASCII decisions only; multi-byte characters are
    /// never syntax characters).
    pub fn peek(&self) -> u8 {
        self.bytes()[self.cursor]
    }
    pub fn peek_at(&self, offset: usize) -> Option<u8> {
        self.bytes().get(self.cursor + offset).copied()
    }
    /// Reads one character (advances over a whole UTF-8 sequence).
    pub fn read_char(&mut self) -> char {
        let c = self.input[self.cursor..].chars().next().unwrap();
        self.cursor += c.len_utf8();
        c
    }
    pub fn skip(&mut self) {
        let c = self.input[self.cursor..].chars().next().unwrap();
        self.cursor += c.len_utf8();
    }
    /// `Character.isWhitespace` over the next character.
    fn next_is_whitespace(&self) -> bool {
        self.input[self.cursor..]
            .chars()
            .next()
            .is_some_and(java_whitespace)
    }
    pub fn skip_whitespace(&mut self) {
        while self.can_read() && self.next_is_whitespace() {
            self.skip();
        }
    }
    fn take_while(&mut self, f: impl Fn(u8) -> bool) -> &'a str {
        let start = self.cursor;
        while self.can_read() && f(self.peek()) {
            self.cursor += 1;
        }
        &self.input[start..self.cursor]
    }
    fn number<T: std::str::FromStr>(
        &mut self,
        expected: &'static str,
        invalid: &'static str,
    ) -> Result<T> {
        let start = self.cursor;
        let number = self.take_while(is_allowed_number);
        if number.is_empty() {
            return Err(CommandError::new(expected).at(self.cursor));
        }
        java_number(number).ok_or_else(|| {
            self.cursor = start;
            err_str(invalid, number).at(self.cursor)
        })
    }
    pub fn read_int(&mut self) -> Result<i32> {
        self.number("parsing.int.expected", "parsing.int.invalid")
    }
    pub fn read_long(&mut self) -> Result<i64> {
        self.number("parsing.long.expected", "parsing.long.invalid")
    }
    pub fn read_double(&mut self) -> Result<f64> {
        self.number("parsing.double.expected", "parsing.double.invalid")
    }
    pub fn read_float(&mut self) -> Result<f32> {
        self.number("parsing.float.expected", "parsing.float.invalid")
    }
    pub fn read_unquoted(&mut self) -> &'a str {
        self.take_while(is_allowed_unquoted)
    }
    /// `readStringUntil(terminator)` after the opening quote was skipped.
    pub fn read_until(&mut self, terminator: u8) -> Result<String> {
        let mut out = String::new();
        let mut escaped = false;
        while self.can_read() {
            let c = self.read_char();
            if escaped {
                if c as u32 == u32::from(terminator) || c == '\\' {
                    out.push(c);
                    escaped = false;
                } else {
                    self.cursor -= c.len_utf8();
                    return Err(err_str("parsing.quote.escape", &c.to_string()).at(self.cursor));
                }
            } else if c == '\\' {
                escaped = true;
            } else if c as u32 == u32::from(terminator) {
                return Ok(out);
            } else {
                out.push(c);
            }
        }
        Err(CommandError::new("parsing.quote.expected.end").at(self.cursor))
    }
    pub fn read_quoted(&mut self) -> Result<String> {
        if !self.can_read() {
            return Ok(String::new());
        }
        let next = self.peek();
        if !is_quote(next) {
            return Err(CommandError::new("parsing.quote.expected.start").at(self.cursor));
        }
        self.skip();
        self.read_until(next)
    }
    /// `readString`: quoted (with escapes) or unquoted.
    pub fn read_string(&mut self) -> Result<std::borrow::Cow<'a, str>> {
        if !self.can_read() {
            return Ok("".into());
        }
        let next = self.peek();
        if is_quote(next) {
            self.skip();
            return self.read_until(next).map(Into::into);
        }
        Ok(self.read_unquoted().into())
    }
    pub fn read_bool(&mut self) -> Result<bool> {
        let start = self.cursor;
        let value = self.read_string()?;
        if value.is_empty() {
            return Err(CommandError::new("parsing.bool.expected").at(self.cursor));
        }
        match &*value {
            "true" => Ok(true),
            "false" => Ok(false),
            _ => {
                self.cursor = start;
                Err(err_str("parsing.bool.invalid", &value).at(self.cursor))
            }
        }
    }
    pub fn expect(&mut self, c: u8) -> Result<()> {
        if !self.can_read() || self.peek() != c {
            return Err(err_str("parsing.expected", &(c as char).to_string()).at(self.cursor));
        }
        self.cursor += 1;
        Ok(())
    }
}

/// `Character.isWhitespace`.
pub fn java_whitespace(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{1c}'..='\u{1f}'
    ) || (c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}'))
}

/// Java `Integer.parseInt` / `Long.parseLong` / `Double.parseDouble` /
/// `Float.parseFloat` over the restricted `[0-9.-]` alphabet.
fn java_number<T: std::str::FromStr>(s: &str) -> Option<T> {
    // Rust accepts the same forms for this alphabet: optional leading '-',
    // digits, and for floats an optional '.' fraction (".5", "5.", "-.5").
    // Both reject "-", ".", "-." and repeated signs or points.
    if s == "-." || s == "." {
        return None;
    }
    s.parse().ok()
}

/// Number of UTF-16 code units in `s` (Java `String.length`).
pub fn utf16_len(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}
