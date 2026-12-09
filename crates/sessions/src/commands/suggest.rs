//! Server-side command completion: `ServerboundCommandSuggestionPacket` →
//! `ClientboundCommandSuggestionsPacket`.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/network/ServerCommandSuggestionsProvider.java`: one leading
//!   `/` is skipped before parsing with the player's own source (ranges stay
//!   in the full string), only the newest request is answered (one per
//!   tick; the connection keeps it in `social::Link`), and results are cut to
//!   the first 1000 (`limitSuggestionCount`).
//! - brigadier `CommandDispatcher.getCompletionSuggestions`:
//!   `CommandContextBuilder.findSuggestionContext` picks the parent node and
//!   start, then every child of the parent lists suggestions (no `canUse`
//!   check); `Suggestions.create` merges them case-insensitively sorted
//!   and an empty result has range `0..0`.
//! - `LiteralCommandNode.listSuggestions` (prefix of the lower-cased
//!   remainder), `EntityArgument` / `GameProfileArgument` via
//!   `EntitySelectorParser.fillSuggestions` (`suggestNameOrSelector` for an
//!   empty remainder, `suggestName` otherwise; selectors only with
//!   `COMMANDS_ENTITY_SELECTORS`), `ItemArgument` via
//!   `SharedSuggestionProvider.suggestResource` and
//!   `SharedSuggestionProvider.matchesSubStr` (splitters `._/`).
//!
//! The work is bounded by the request length cap (256, or 32500 for a
//! creative gamemaster) and the registry sizes; nothing is allocated
//! between requests.
use super::dispatch::{Level, Parser as Dispatch};
use super::source::Source;
use super::tree::{Kind, Parser, graph};
use smolmc_protocol_777::login::Encoder;

/// `MAX_COMMAND_SUGGESTIONS`.
const LIMIT: usize = 1000;

/// One suggestion and its optional translated tooltip.
type Suggestion = (String, Option<&'static str>);

/// `CommandContextBuilder.findSuggestionContext`: the parent node and the
/// start of the completed text.
fn find(level: &Level, cursor: usize) -> (u16, usize) {
    let end = level.entries.last().map_or(level.start, |e| e.end);
    if level.start <= cursor {
        if end < cursor {
            if let Some(child) = &level.child {
                return find(child, cursor);
            }
            return match level.entries.last() {
                Some(last) => (last.node, last.end + 1),
                None => (level.root, level.start),
            };
        }
        let mut prev = level.root;
        for e in &level.entries {
            if e.start <= cursor && cursor <= e.end {
                return (prev, e.start);
            }
            prev = e.node;
        }
        return (prev, level.start);
    }
    (level.root, level.start)
}

/// `SharedSuggestionProvider.matchesSubStr`.
pub fn matches_sub_str(pattern: &str, input: &str) -> bool {
    let mut index = 0;
    loop {
        if input[index..].starts_with(pattern) {
            return true;
        }
        match input[index..].find(['.', '_', '/']) {
            Some(i) => index += i + 1,
            None => return false,
        }
    }
}

const SELECTORS: [(&str, &str); 6] = [
    ("@p", "argument.entity.selector.nearestPlayer"),
    ("@a", "argument.entity.selector.allPlayers"),
    ("@r", "argument.entity.selector.randomPlayer"),
    ("@s", "argument.entity.selector.self"),
    ("@e", "argument.entity.selector.allEntities"),
    ("@n", "argument.entity.selector.nearestEntity"),
];

/// `EntitySelectorParser.fillSuggestions` with online player names.
fn entity(svc: &crate::Service, remaining: &str, selectors: bool, out: &mut Vec<Suggestion>) {
    if remaining.starts_with('@') {
        if selectors {
            out.extend(
                SELECTORS
                    .iter()
                    .filter(|(s, _)| s.starts_with(remaining))
                    .map(|(s, t)| ((*s).to_owned(), Some(*t))),
            );
        }
        return;
    }
    let lower = remaining.to_lowercase();
    for t in svc.commands.ops.online() {
        if matches_sub_str(&lower, &t.name.to_lowercase()) {
            out.push((t.name.to_string(), None));
        }
    }
    if remaining.is_empty() && selectors {
        out.extend(SELECTORS.iter().map(|(s, t)| ((*s).to_owned(), Some(*t))));
    }
}

/// `SharedSuggestionProvider.suggestResource` over `ids` (paths in the
/// `minecraft` namespace).
fn resources(ids: &[&str], remaining: &str, out: &mut Vec<Suggestion>) {
    let lower = remaining.to_lowercase();
    let namespaced = lower.contains(':');
    for id in ids {
        let ok = if namespaced {
            matches_sub_str(&lower, &format!("minecraft:{id}"))
        } else {
            matches_sub_str(&lower, "minecraft") || matches_sub_str(&lower, id)
        };
        if ok {
            out.push((format!("minecraft:{id}"), None));
        }
    }
}

/// The suggestions for `input` (no leading slash): start, length and
/// texts, before the 1000 cap.
pub fn complete(svc: &crate::Service, src: &Source, input: &str) -> (usize, Vec<Suggestion>) {
    let parser = Dispatch { level: src.level };
    let parsed = parser.parse(input);
    let cursor = input.len();
    let (parent, start) = find(&parsed.context, cursor);
    let start = start.min(cursor);
    let remaining = &input[start..];
    let lower = remaining.to_lowercase();
    let g = graph();
    let mut out = Vec::new();
    for &child in &g.node(parent).children {
        let node = g.node(child);
        match node.kind {
            Kind::Literal => {
                if node.name.to_lowercase().starts_with(&lower) {
                    out.push((node.name.to_string(), None));
                }
            }
            Kind::Argument => match node.parser.as_ref() {
                Some(Parser::Entity { .. } | Parser::GameProfile) => {
                    entity(svc, remaining, parser.selectors(), &mut out)
                }
                Some(Parser::ItemStack | Parser::ItemPredicate) => {
                    resources(super::registries::ITEMS, remaining, &mut out)
                }
                Some(Parser::Bool) => out.extend(
                    ["true", "false"]
                        .iter()
                        .filter(|v| v.starts_with(&lower))
                        .map(|v| ((*v).to_owned(), None)),
                ),
                Some(Parser::GameMode) => out.extend(
                    ["survival", "creative", "adventure", "spectator"]
                        .iter()
                        .filter(|v| v.starts_with(&lower))
                        .map(|v| ((*v).to_owned(), None)),
                ),
                _ => {}
            },
            Kind::Root => {}
        }
    }
    // `Suggestions.create`: distinct, sorted ignoring case.
    out.sort_by(|a, b| {
        a.0.to_lowercase()
            .cmp(&b.0.to_lowercase())
            .then_with(|| a.0.cmp(&b.0))
    });
    out.dedup_by(|a, b| a.0 == b.0);
    (start, out)
}

/// `handleCustomCommandSuggestions` for request `id` with `text` as sent.
pub fn answer(svc: &crate::Service, src: &Source, id: i32, text: &str) -> Vec<u8> {
    let skip = usize::from(text.starts_with('/'));
    let (start, mut list) = complete(svc, src, &text[skip..]);
    list.truncate(LIMIT);
    // `Suggestions.EMPTY` has range 0..0.
    let (start, length) = if list.is_empty() {
        (0, 0)
    } else {
        let start = start + skip;
        (start, utf16(&text[start..]))
    };
    let mut e = Encoder::with_capacity(0x0f, 16 + list.len() * 24);
    e.varint(id);
    e.varint(utf16(&text[..start.min(text.len())]) as i32);
    e.varint(length as i32);
    e.varint(list.len() as i32);
    for (text, tooltip) in &list {
        e.string(text);
        e.boolean(tooltip.is_some());
        if let Some(key) = tooltip {
            e.raw(&super::tr(key, Vec::new()).to_nbt());
        }
    }
    e.finish()
}

fn utf16(s: &str) -> usize {
    s.encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_string_matching_follows_splitters() {
        assert!(matches_sub_str("st", "stone"));
        assert!(matches_sub_str("sl", "stone_slab"));
        assert!(matches_sub_str("", "x"));
        assert!(!matches_sub_str("one", "stone"));
        assert!(matches_sub_str("b", "a.b/c"));
    }

    #[test]
    fn suggestion_context_picks_parent_and_start() {
        let p = Dispatch { level: 0 };
        let g = graph();
        let r = p.parse("msg Sug");
        let (parent, start) = find(&r.context, 7);
        assert_eq!((&*g.node(parent).name, start), ("msg", 4));
        let r = p.parse("msg ");
        let (parent, start) = find(&r.context, 4);
        assert_eq!((&*g.node(parent).name, start), ("msg", 4));
        let r = p.parse("tell Sug");
        let (parent, start) = find(&r.context, 8);
        assert_eq!((&*g.node(parent).name, start), ("msg", 5));
        let r = p.parse("gamemode ");
        let (parent, start) = find(&r.context, 9);
        assert_eq!((g.node(parent).kind, start), (Kind::Root, 0));
    }
}
