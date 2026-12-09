//! Brigadier `CommandDispatcher.parse` / `parseNodes` over the vanilla
//! graph, and `Commands.finishParsing` / `getParseException` output.
use super::args::{self, Value};
use super::reader::{CommandError, Reader, utf16_len};
use super::tree::{Graph, Kind, ROOT, graph};
use smolmc_protocol_777::text::{Click, Color, Component};

/// A parsed node with its input range.
#[derive(Clone, Debug)]
pub struct Entry {
    pub node: u16,
    pub start: usize,
    pub end: usize,
    pub value: Option<Value>,
}

/// One `CommandContextBuilder` level; `child` is the context a redirect
/// continued in.
#[derive(Clone, Debug, Default)]
pub struct Level {
    pub root: u16,
    pub start: usize,
    pub entries: Vec<Entry>,
    pub command: Option<u16>,
    pub child: Option<Box<Level>>,
}

impl Level {
    fn new(root: u16, start: usize) -> Self {
        Self {
            root,
            start,
            entries: Vec::new(),
            command: None,
            child: None,
        }
    }
    /// `StringRange.isEmpty` of the level's range.
    fn range_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// `ParseResults`.
#[derive(Debug)]
pub struct ParseResults {
    pub context: Level,
    pub cursor: usize,
    pub errors: Vec<(u16, CommandError)>,
}

/// Nested nodes one parse may descend through (one per parsed node and
/// redirect). Real commands stay far below it (a 30-stage `execute` chain
/// is about 100); without it a crafted 32767-character command overflows
/// an 8 MiB stack (measured: about 7,000 levels in release builds).
pub const MAX_PARSE_DEPTH: usize = 512;

/// Who parses: permission level and whether entity selectors are allowed
/// (`Permissions.COMMANDS_ENTITY_SELECTORS`: GAMEMASTERS and above).
#[derive(Clone, Copy, Debug)]
pub struct Parser {
    pub level: u8,
}

impl Parser {
    pub fn selectors(self) -> bool {
        self.level >= 2
    }

    /// `CommandDispatcher.parse(command, source)`.
    pub fn parse(self, input: &str) -> ParseResults {
        self.parse_nodes(graph(), ROOT, input, 0, Level::new(ROOT, 0), 0)
    }

    fn parse_nodes(
        self,
        g: &'static Graph,
        node: u16,
        input: &str,
        cursor: usize,
        ctx: Level,
        depth: usize,
    ) -> ParseResults {
        // Brigadier recurses once per parsed node; a 32767-character
        // `execute align x align x ...` would overflow the thread's stack
        // and abort the whole process (every world). Stop at a depth no
        // real command reaches and report the rest as unparsed input.
        if depth >= MAX_PARSE_DEPTH {
            return ParseResults {
                context: ctx,
                cursor,
                errors: vec![(
                    node,
                    CommandError::new("command.unknown.argument").at(cursor),
                )],
            };
        }
        let n = g.node(node);
        // `CommandNode.getRelevantNodes`: an exact literal match hides the
        // arguments; otherwise only the arguments are tried.
        let mut literal = None;
        if !n.literals.is_empty() {
            let rest = &input[cursor..];
            let word = &rest[..rest.find(' ').unwrap_or(rest.len())];
            literal = n
                .literals
                .iter()
                .copied()
                .find(|&c| *g.node(c).name == *word);
        }
        let candidates: &[u16] = match &literal {
            Some(l) => std::slice::from_ref(l),
            None => &n.arguments,
        };
        let usable = candidates
            .iter()
            .filter(|&&c| g.node(c).level <= self.level)
            .count();
        let mut seen = 0;
        let mut errors: Vec<(u16, CommandError)> = Vec::new();
        let mut potentials: Vec<ParseResults> = Vec::new();
        let mut ctx = Some(ctx);
        for &child in candidates {
            let c = g.node(child);
            if c.level > self.level {
                continue;
            }
            seen += 1;
            let mut r = Reader::at(input, cursor);
            let value = match c.kind {
                Kind::Literal => {
                    r.cursor += c.name.len();
                    None
                }
                _ => {
                    let parser = c.parser.as_ref().expect("argument parser");
                    match args::parse(parser, &mut r, self.selectors(), &c.name) {
                        Ok(v) => Some(v),
                        Err(e) => {
                            errors.push((child, e));
                            continue;
                        }
                    }
                }
            };
            if r.can_read() && r.peek() != b' ' {
                errors.push((
                    child,
                    CommandError::new("command.expected.separator").at(r.cursor),
                ));
                continue;
            }
            // `contextSoFar.copy()`: only copied when a later candidate may
            // still need the original.
            let mut level = if seen == usable {
                ctx.take().unwrap()
            } else {
                ctx.clone().unwrap()
            };
            level.entries.push(Entry {
                node: child,
                start: cursor,
                end: r.cursor,
                value,
            });
            level.command = c.executable.then_some(child);
            let need = if c.redirect.is_none() { 2 } else { 1 };
            if r.can_read_n(need) {
                r.skip();
                if let Some(target) = c.redirect {
                    let sub = self.parse_nodes(
                        g,
                        target,
                        input,
                        r.cursor,
                        Level::new(target, r.cursor),
                        depth + 1,
                    );
                    level.child = Some(Box::new(sub.context));
                    potentials.push(ParseResults {
                        context: level,
                        cursor: sub.cursor,
                        errors: sub.errors,
                    });
                } else {
                    potentials.push(self.parse_nodes(g, child, input, r.cursor, level, depth + 1));
                }
            } else {
                potentials.push(ParseResults {
                    context: level,
                    cursor: r.cursor,
                    errors: Vec::new(),
                });
            }
        }
        if !potentials.is_empty() {
            if potentials.len() > 1 {
                let len = input.len();
                potentials.sort_by_key(|p| (p.cursor < len, !p.errors.is_empty()));
            }
            return potentials.swap_remove(0);
        }
        ParseResults {
            context: ctx.unwrap(),
            cursor,
            errors,
        }
    }
}

impl ParseResults {
    /// `Commands.getParseException`.
    pub fn exception(&self, input: &str) -> Option<CommandError> {
        if self.cursor >= input.len() {
            return None;
        }
        if self.errors.len() == 1 {
            return Some(self.errors[0].1.clone());
        }
        let key = if self.context.range_empty() {
            "command.unknown.command"
        } else {
            "command.unknown.argument"
        };
        Some(CommandError::new(key).at(self.cursor))
    }

    /// `ContextChain.tryFlatten`: the executed (deepest) level, and the
    /// modifier levels before it.
    pub fn chain(&self) -> (Vec<&Level>, &Level) {
        let mut modifiers = Vec::new();
        let mut at = &self.context;
        while let Some(child) = &at.child {
            modifiers.push(at);
            at = child;
        }
        (modifiers, at)
    }

    /// `finishParsing` up to flattening: the parse error, or `None` when
    /// the final context has a command.
    pub fn finish(&self, input: &str) -> Result<(), CommandError> {
        if let Some(e) = self.exception(input) {
            return Err(e);
        }
        let (_, last) = self.chain();
        if last.command.is_none() {
            return Err(CommandError::new("command.unknown.command").at(self.cursor));
        }
        Ok(())
    }
}

/// The messages `Commands.finishParsing` sends for a parse error: the raw
/// message, then (with a cursor) the gray context line. Both still go
/// through `sendFailure` (red wrapper) at the caller.
pub fn parse_error_messages(e: &CommandError, input: &str) -> (Component, Option<Component>) {
    let Some(cursor) = e.cursor else {
        return ((*e.message).clone(), None);
    };
    let cursor = cursor.min(input.len());
    let mut context = Component::empty()
        .color(Color::Gray)
        .click(Click::SuggestCommand(format!("/{input}").into()));
    let before = &input[..cursor];
    // Java indices are UTF-16: show the last 10 code units before the
    // cursor, with ELLIPSIS when more precede them.
    let units = utf16_len(before);
    if units > 10 {
        context.push(Component::literal("..."));
    }
    let mut start = cursor;
    let mut taken = 0;
    for c in before.chars().rev() {
        if taken + c.len_utf16() > 10 {
            break;
        }
        taken += c.len_utf16();
        start -= c.len_utf8();
    }
    // `MutableComponent.append(String)` skips an empty string.
    if start < cursor {
        context.push(Component::literal(input[start..cursor].to_owned()));
    }
    if cursor < input.len() {
        context.push(
            Component::literal(input[cursor..].to_owned())
                .color(Color::Red)
                .underlined(),
        );
    }
    context.push(
        Component::key("command.context.here")
            .color(Color::Red)
            .italic(),
    );
    ((*e.message).clone(), Some(context))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(level: u8, input: &str) -> Option<(String, usize)> {
        let p = Parser { level }.parse(input);
        p.finish(input).err().map(|e| {
            let key = match &e.message.content {
                smolmc_protocol_777::text::Content::Translatable { key, .. } => key.to_string(),
                _ => String::new(),
            };
            (key, e.cursor.unwrap_or(usize::MAX))
        })
    }

    #[test]
    fn brigadier_rules_match_stock_captures() {
        assert_eq!(err(4, "xyzzy"), Some(("command.unknown.command".into(), 0)));
        assert_eq!(
            err(4, "gamemode"),
            Some(("command.unknown.command".into(), 8))
        );
        assert_eq!(
            err(4, "time set"),
            Some(("command.unknown.command".into(), 8))
        );
        assert_eq!(
            err(4, "time set 1 extra"),
            Some(("command.unknown.argument".into(), 11))
        );
        assert_eq!(
            err(4, "gamemode creative @a[limit=0]"),
            Some(("argument.entity.options.limit.toosmall".into(), 27))
        );
        assert_eq!(
            err(0, "gamemode creative"),
            Some(("command.unknown.command".into(), 0))
        );
        assert_eq!(err(0, "seed"), Some(("command.unknown.command".into(), 0)));
        assert_eq!(
            err(0, "msg @a hi"),
            Some(("argument.entity.selector.not_allowed".into(), 4))
        );
        assert_eq!(
            err(0, "random reset *"),
            Some(("command.unknown.argument".into(), 7))
        );
        assert_eq!(err(4, "gamemode creative"), None);
        assert_eq!(err(4, "tp @s 0 100 0"), None);
        assert_eq!(err(4, "time set noon"), None);
        assert_eq!(err(0, "list"), None);
        assert_eq!(
            err(4, "gamemode creativ"),
            Some(("argument.gamemode.invalid".into(), 16))
        );
    }

    #[test]
    fn context_line_follows_finish_parsing() {
        let e = CommandError::new("command.unknown.argument").at(11);
        let (_, ctx) = parse_error_messages(&e, "time set 1 extra");
        let ctx = ctx.unwrap();
        let lits: Vec<_> = ctx.extra.iter().map(|c| c.plain()).collect();
        assert_eq!(lits, ["...", "ime set 1 ", "extra", "command.context.here"]);
    }

    /// A maximal-length (32767-character) command packet nests far past
    /// [`MAX_PARSE_DEPTH`]; the parse must fail cleanly instead of
    /// overflowing the stack (an abort of the whole server). 8 MiB is the
    /// main-thread stack the server's single-threaded runtime polls on.
    #[test]
    fn deeply_redirected_commands_fail_without_overflowing_the_stack() {
        std::thread::Builder::new()
            .stack_size(8 << 20)
            .spawn(|| {
                for input in [
                    format!("execute {}run help", "align x ".repeat(4000)),
                    format!("{}help", "execute run ".repeat(2730)),
                ] {
                    assert!(input.len() <= 32767);
                    let (key, at) = err(4, &input).expect("too deep to execute");
                    assert_eq!(key, "command.unknown.argument");
                    assert!(at < input.len());
                }
                // Real chains stay well inside the bound.
                let chain = format!("execute {}run help", "align x ".repeat(100));
                assert_eq!(err(4, &chain), None);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
