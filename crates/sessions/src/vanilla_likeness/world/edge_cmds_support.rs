//! Shared support for the `world::edge_cmds_*` command-system slice
//! (Awaiting validation).
//!
//! Every expectation lives in the scenario modules and is derived from
//! `unz/net/minecraft/**`; this module only drives commands, waits boundedly
//! and decodes packets the harness does not type.
//!
//! Waiting: stock scenarios here never rely on `tick freeze` (several of
//! them exercise `/tick` itself), so [`wait_events`] polls the stock client
//! with `Stock::quiet` (each poll >= 150 ms real time, bounded) and uses the
//! virtual clock on SmolMC.

use crate::vanilla_likeness::harness::codec::{Nbt, Rd, Text};
use crate::vanilla_likeness::harness::operator_gate_reached;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, backend::Backend, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::collections::BTreeSet;

// ---------------------------------------------------------------------------
// Waiting and command dispatch
// ---------------------------------------------------------------------------

/// Waits until `pred(events since mark)` holds, at most `max_ticks` virtual
/// ticks on SmolMC or `(4 * max_ticks).max(40)` stock quiet periods.
pub(super) async fn wait_events(
    b: &Backend,
    c: &Client,
    mark: usize,
    max_ticks: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    match b {
        Backend::SmolMc(s) => {
            s.settle().await;
            s.until(c, max_ticks, what, |st| pred(&st.events[mark..]))
                .await;
        }
        Backend::Stock(s) => {
            // Each quiet period is >= 150 ms; leave room for a loaded host
            // (several stock servers run concurrently).
            let polls = (max_ticks * 4).max(40);
            let mut ok = false;
            for _ in 0..polls {
                s.quiet().await;
                if pred(&c.events_since(mark)) {
                    ok = true;
                    break;
                }
            }
            assert!(
                ok,
                "stock: `{what}` not observed within {polls} quiet periods\n{}",
                fmt_events(&c.events_since(mark))
            );
        }
    }
    c.events_since(mark)
}

/// Lets `n` ticks (SmolMC) or ~`n` server ticks of real time (stock, three
/// quiet periods minimum) pass, for "nothing must arrive" assertions.
pub(super) async fn idle(b: &Backend, n: u64) {
    match b {
        Backend::SmolMc(s) => s.tick(n).await,
        Backend::Stock(s) => {
            for _ in 0..(n / 3).max(3) {
                s.quiet().await;
            }
        }
    }
}

/// Grants operator status (vanilla `/op`, `PlayerList.op`) and waits for the
/// own `EntityEvent 28` followed by a `Commands` packet. SmolMC has no
/// operator list: `grant_operator` panics with MISSING FUNCTIONALITY.
pub(super) async fn op(b: &Backend, c: &Client) {
    match b {
        Backend::SmolMc(s) => s.grant_operator(c).await,
        Backend::Stock(s) => {
            let (name, entity) = {
                let st = c.st();
                (st.name.clone(), st.entity)
            };
            let mark = c.mark();
            s.op(&name).await;
            wait_events(
                b,
                c,
                mark,
                10,
                "operator gate (EntityEvent 28, Commands)",
                |ev| operator_gate_reached(ev, entity),
            )
            .await;
        }
    }
}

/// Runs a console command on stock (setup only); on SmolMC uses the harness
/// console (MISSING FUNCTIONALITY there).
pub(super) async fn console(b: &Backend, cmd: &str, expect: &str) {
    match b {
        Backend::SmolMc(s) => s.console(cmd).await,
        Backend::Stock(s) => {
            s.run(cmd, expect).await;
        }
    }
}

/// Sends `/cmd` and waits until a SystemChat satisfying `pred` arrives.
pub(super) async fn send_until(
    b: &Backend,
    c: &Client,
    cmd: &str,
    what: &str,
    pred: impl Fn(&Text) -> bool,
) -> Vec<Event> {
    let mark = c.mark();
    c.send(out::chat_command(cmd));
    wait_events(b, c, mark, 10, &format!("/{cmd}: {what}"), |ev| {
        msgs(ev).iter().any(|t| pred(t))
    })
    .await
}

/// Sends `/cmd`, waits for the first SystemChat whose key is `key`, then
/// lets the server idle briefly so trailing messages of the same command
/// arrive. Returns every event since the command.
pub(super) async fn run_key(b: &Backend, c: &Client, cmd: &str, key: &str) -> Vec<Event> {
    let mark = c.mark();
    send_until(b, c, cmd, key, |t| key_of(t).as_deref() == Some(key)).await;
    idle(b, 3).await;
    c.events_since(mark)
}

/// Like [`run_key`] but returns the matching message.
pub(super) async fn expect_key(b: &Backend, c: &Client, cmd: &str, key: &str) -> Text {
    let ev = run_key(b, c, cmd, key).await;
    msgs(&ev)
        .into_iter()
        .find(|t| key_of(t).as_deref() == Some(key))
        .unwrap()
}

/// Sends `/cmd` and idles `n` ticks without waiting for a reply.
pub(super) async fn run_idle(b: &Backend, c: &Client, cmd: &str, n: u64) -> Vec<Event> {
    let mark = c.mark();
    c.send(out::chat_command(cmd));
    idle(b, n).await;
    c.events_since(mark)
}

// ---------------------------------------------------------------------------
// Text components (network NBT form, `ComponentSerialization`)
// ---------------------------------------------------------------------------

/// All SystemChat texts (non-overlay and overlay) in `ev`.
pub(super) fn msgs(ev: &[Event]) -> Vec<Text> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Unwraps the heterogeneous-list wrapper `{"": value}` used by NBT lists
/// that mix tag types (`NbtOps` list encoding).
pub(super) fn unwrap(n: &Nbt) -> &Nbt {
    match n {
        Nbt::Compound(kv) if kv.len() == 1 && kv[0].0.is_empty() => &kv[0].1,
        _ => n,
    }
}

/// Translation key of a message: the root `translate`, or for a
/// `CommandSourceStack.sendFailure` wrapper (`Component.empty().append(m)`
/// red) the key of its single sibling.
pub(super) fn key_of(t: &Text) -> Option<String> {
    if let Some(k) = t.translate_key() {
        return Some(k.to_string());
    }
    inner(t).and_then(|n| n.get("translate").and_then(Nbt::as_str).map(String::from))
}

/// The single sibling of an empty-text wrapper (`extra[0]`), unwrapped.
pub(super) fn inner(t: &Text) -> Option<&Nbt> {
    match t.0.get("extra") {
        Some(Nbt::List(v)) if v.len() == 1 => Some(unwrap(&v[0])),
        _ => None,
    }
}

/// True for `CommandSourceStack.sendFailure` output: empty literal root,
/// `color: red`, exactly one sibling.
pub(super) fn is_failure(t: &Text) -> bool {
    let root_text_empty = matches!(t.0.get("text"), Some(Nbt::String(s)) if s.is_empty());
    root_text_empty && t.0.get("color").and_then(Nbt::as_str) == Some("red") && inner(t).is_some()
}

/// The translatable node carrying `key_of(t)` (root or failure sibling).
pub(super) fn keyed(t: &Text) -> Nbt {
    if t.translate_key().is_some() {
        t.0.clone()
    } else {
        inner(t).cloned().unwrap_or(Nbt::End)
    }
}

/// Translation arguments (`with`) of the keyed node, unwrapped.
pub(super) fn args_of(t: &Text) -> Vec<Nbt> {
    match keyed(t).get("with") {
        Some(Nbt::List(v)) => v.iter().map(|a| unwrap(a).clone()).collect(),
        _ => Vec::new(),
    }
}

/// Flattened visible text of a component node, including primitive
/// translation arguments of every numeric type.
pub(super) fn flat(n: &Nbt) -> String {
    fn walk(n: &Nbt, out: &mut String) {
        match unwrap(n) {
            Nbt::String(s) => out.push_str(s),
            Nbt::Byte(v) => out.push_str(&v.to_string()),
            Nbt::Short(v) => out.push_str(&v.to_string()),
            Nbt::Int(v) => out.push_str(&v.to_string()),
            Nbt::Long(v) => out.push_str(&v.to_string()),
            Nbt::Float(v) => out.push_str(&format!("{v:?}")),
            Nbt::Double(v) => out.push_str(&format!("{v:?}")),
            Nbt::List(v) => v.iter().for_each(|c| walk(c, out)),
            c @ Nbt::Compound(_) => {
                if let Some(Nbt::String(t)) = c.get("text") {
                    out.push_str(t);
                }
                if let Some(k) = c.get("translate").and_then(Nbt::as_str) {
                    out.push_str(k);
                    if let Some(Nbt::List(args)) = c.get("with") {
                        out.push('[');
                        for (i, a) in args.iter().enumerate() {
                            if i > 0 {
                                out.push(',');
                            }
                            walk(a, out);
                        }
                        out.push(']');
                    }
                }
                if let Some(Nbt::List(extra)) = c.get("extra") {
                    extra.iter().for_each(|x| walk(x, out));
                }
            }
            _ => {}
        }
    }
    let mut s = String::new();
    walk(n, &mut s);
    s
}

/// Integer value of a primitive translation argument.
pub(super) fn int_arg(n: &Nbt) -> Option<i64> {
    match unwrap(n) {
        Nbt::Byte(v) => Some(*v as i64),
        Nbt::Short(v) => Some(*v as i64),
        Nbt::Int(v) => Some(*v as i64),
        Nbt::Long(v) => Some(*v),
        _ => None,
    }
}

/// Float value of a primitive translation argument.
pub(super) fn float_arg(n: &Nbt) -> Option<f64> {
    match unwrap(n) {
        Nbt::Float(v) => Some(*v as f64),
        Nbt::Double(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn str_field<'a>(n: &'a Nbt, k: &str) -> Option<&'a str> {
    n.get(k).and_then(Nbt::as_str)
}

pub(super) fn bool_field(n: &Nbt, k: &str) -> Option<bool> {
    match n.get(k) {
        Some(Nbt::Byte(b)) => Some(*b != 0),
        _ => None,
    }
}

/// Describes all messages for failure output.
pub(super) fn show(texts: &[Text]) -> String {
    texts
        .iter()
        .map(|t| format!("  {} {:?}", flat(&t.0), t.0))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Asserts a parse error as produced by `Commands.finishParsing`
/// (`unz/net/minecraft/commands/Commands.java` 344-373): exactly two
/// messages, (1) `sendFailure(rawMessage)` = red wrapper around the
/// exception key, (2) a GRAY empty component with click event
/// `suggest_command "/<command>"`, holding up to 10 input characters before
/// the cursor (preceded by the literal `...` ELLIPSIS iff cursor > 10), then
/// the rest of the input RED + UNDERLINED (omitted when the cursor is at the
/// end), then `command.context.here` RED + ITALIC. Returns the error
/// message and the cursor reconstructed from the context.
pub(super) fn assert_parse_error(cmd: &str, ev: &[Event], key: &str) -> (Text, usize) {
    let texts = msgs(ev);
    assert_eq!(
        texts.len(),
        2,
        "/{cmd}: parse error must produce exactly 2 messages (error + context), got:\n{}",
        show(&texts)
    );
    let err = &texts[0];
    assert!(
        is_failure(err),
        "/{cmd}: first message must be a sendFailure red wrapper: {:?}",
        err.0
    );
    assert_eq!(
        key_of(err).as_deref(),
        Some(key),
        "/{cmd}: error key; got {}",
        flat(&err.0)
    );
    let ctx = &texts[1];
    assert!(
        is_failure(ctx),
        "/{cmd}: context line is also sent through sendFailure (red wrapper): {:?}",
        ctx.0
    );
    let c = inner(ctx).unwrap();
    assert_eq!(
        str_field(c, "color"),
        Some("gray"),
        "/{cmd}: context component must be GRAY: {c:?}"
    );
    let click = c.get("click_event").expect("context click_event");
    assert_eq!(
        str_field(click, "action"),
        Some("suggest_command"),
        "/{cmd}"
    );
    assert_eq!(
        str_field(click, "command"),
        Some(format!("/{cmd}").as_str()),
        "/{cmd}: suggest_command must carry `/` + the full command string"
    );
    let parts: Vec<Nbt> = match c.get("extra") {
        Some(Nbt::List(v)) => v.iter().map(|x| unwrap(x).clone()).collect(),
        _ => Vec::new(),
    };
    let here = parts.last().expect("context parts");
    assert_eq!(
        str_field(here, "translate"),
        Some("command.context.here"),
        "/{cmd}: last context part must be command.context.here: {parts:?}"
    );
    assert_eq!(str_field(here, "color"), Some("red"), "/{cmd}: HERE colour");
    assert_eq!(
        bool_field(here, "italic"),
        Some(true),
        "/{cmd}: HERE italic"
    );
    let mut idx = 0;
    let mut ellipsis = false;
    let lit = |n: &Nbt| match n {
        Nbt::String(s) => Some(s.clone()),
        n => str_field(n, "text").map(String::from),
    };
    if parts.len() > 1 && lit(&parts[0]).as_deref() == Some("...") {
        ellipsis = true;
        idx = 1;
    }
    let mut before = String::new();
    let mut remaining = String::new();
    for p in &parts[idx..parts.len() - 1] {
        let s = lit(p).unwrap_or_else(|| panic!("/{cmd}: non-literal context part {p:?}"));
        if str_field(p, "color") == Some("red") {
            assert_eq!(
                bool_field(p, "underlined"),
                Some(true),
                "/{cmd}: remaining input must be RED + UNDERLINED: {p:?}"
            );
            remaining.push_str(&s);
        } else {
            assert!(
                remaining.is_empty(),
                "/{cmd}: plain prefix after the red remainder: {parts:?}"
            );
            before.push_str(&s);
        }
    }
    let shown = format!("{before}{remaining}");
    assert!(
        cmd.ends_with(&shown),
        "/{cmd}: context `{before}|{remaining}` must be a suffix of the input"
    );
    let cursor = cmd.len() - remaining.len();
    assert!(
        before.chars().count() <= 10,
        "/{cmd}: at most 10 chars before the cursor"
    );
    assert_eq!(
        ellipsis,
        cursor > 10,
        "/{cmd}: ELLIPSIS iff cursor > 10 (cursor {cursor})"
    );
    if !ellipsis {
        assert_eq!(
            shown, cmd,
            "/{cmd}: without ellipsis the whole input is shown"
        );
    } else {
        assert_eq!(
            before.chars().count(),
            10,
            "/{cmd}: ellipsis implies 10 chars"
        );
    }
    (err.clone(), cursor)
}

/// Asserts an execution error (`CommandSourceStack.handleError` →
/// `sendFailure`): exactly one red wrapper message with `key`, no context.
pub(super) fn assert_exec_error(cmd: &str, ev: &[Event], key: &str) -> Text {
    let texts = msgs(ev);
    assert_eq!(
        texts.len(),
        1,
        "/{cmd}: execution error must produce exactly one message (no context line), got:\n{}",
        show(&texts)
    );
    assert!(
        is_failure(&texts[0]),
        "/{cmd}: red failure wrapper: {:?}",
        texts[0].0
    );
    assert_eq!(
        key_of(&texts[0]).as_deref(),
        Some(key),
        "/{cmd}: error key; got {}",
        flat(&texts[0].0)
    );
    texts[0].clone()
}

/// Sends `/cmd` expecting a parse error with `key` (two messages).
pub(super) async fn parse_error(b: &Backend, c: &Client, cmd: &str, key: &str) -> (Text, usize) {
    let mark = c.mark();
    c.send(out::chat_command(cmd));
    let ev = wait_events(b, c, mark, 10, &format!("/{cmd} parse error {key}"), |ev| {
        msgs(ev).len() >= 2
    })
    .await;
    idle(b, 3).await;
    let ev2 = c.events_since(mark);
    let _ = ev;
    assert_parse_error(cmd, &ev2, key)
}

/// Sends `/cmd` expecting an execution error with `key` (one message).
pub(super) async fn exec_error(b: &Backend, c: &Client, cmd: &str, key: &str) -> Text {
    let mark = c.mark();
    c.send(out::chat_command(cmd));
    wait_events(b, c, mark, 10, &format!("/{cmd} error {key}"), |ev| {
        !msgs(ev).is_empty()
    })
    .await;
    idle(b, 3).await;
    assert_exec_error(cmd, &c.events_since(mark), key)
}

// ---------------------------------------------------------------------------
// ClientboundCommandsPacket (full node decoder)
// ---------------------------------------------------------------------------

pub(super) const FLAG_EXECUTABLE: u8 = 4;
pub(super) const FLAG_REDIRECT: u8 = 8;
pub(super) const FLAG_CUSTOM_SUGGESTIONS: u8 = 16;
pub(super) const FLAG_RESTRICTED: u8 = 32;

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Props {
    None,
    /// brigadier:float/double/integer/long: flags byte, then min if bit 1,
    /// max if bit 2 (`ArgumentUtils.createNumberFlags`).
    Num {
        min: Option<f64>,
        max: Option<f64>,
    },
    /// brigadier:string: `StringType` ordinal (0 word, 1 phrase, 2 greedy).
    Str(i32),
    /// entity: bit 1 single, bit 2 players only.
    Entity(u8),
    /// score_holder: bit 1 multiple.
    ScoreHolder(u8),
    /// time: minimum tick count.
    Time(i32),
    /// resource*: registry key.
    Registry(String),
}

#[derive(Clone, Debug)]
pub(super) struct Node {
    pub flags: u8,
    pub children: Vec<usize>,
    pub redirect: Option<usize>,
    pub name: Option<String>,
    pub arg_type: Option<String>,
    pub props: Props,
    pub suggestions: Option<String>,
}

impl Node {
    pub fn kind(&self) -> u8 {
        self.flags & 3
    }
    pub fn executable(&self) -> bool {
        self.flags & FLAG_EXECUTABLE != 0
    }
    pub fn restricted(&self) -> bool {
        self.flags & FLAG_RESTRICTED != 0
    }
}

#[derive(Clone, Debug)]
pub(super) struct Tree {
    pub nodes: Vec<Node>,
    pub root: usize,
}

impl Tree {
    /// `ClientboundCommandsPacket.STREAM_CODEC`: list of `Entry` (byte
    /// flags, VarInt array children, VarInt redirect iff flag 8, stub), then
    /// VarInt root index. Argument stubs: name, VarInt
    /// `COMMAND_ARGUMENT_TYPE` id, the type's `serializeToNetwork`
    /// properties, Identifier suggestion id iff flag 16.
    pub fn decode(raw: &[u8]) -> Result<Tree, String> {
        let e = |x: crate::vanilla_likeness::harness::codec::DecodeError| x.0;
        let mut r = Rd::new(raw);
        let n = r.varint().map_err(e)?;
        let mut nodes = Vec::new();
        for idx in 0..n {
            let flags = r.u8().map_err(e)?;
            let cc = r.varint().map_err(e)?;
            let mut children = Vec::new();
            for _ in 0..cc {
                children.push(r.varint().map_err(e)? as usize);
            }
            let redirect = if flags & FLAG_REDIRECT != 0 {
                Some(r.varint().map_err(e)? as usize)
            } else {
                None
            };
            let (mut name, mut arg_type, mut props, mut sugg) = (None, None, Props::None, None);
            match flags & 3 {
                0 => {}
                1 => name = Some(r.string().map_err(e)?),
                2 => {
                    name = Some(r.string().map_err(e)?);
                    let id = r.varint().map_err(e)?;
                    let ty = vanilla::COMMAND_ARGUMENT_TYPES
                        .get(id as usize)
                        .ok_or_else(|| format!("node {idx}: unknown argument type id {id}"))?;
                    props = match *ty {
                        "float" | "double" | "integer" | "long" => {
                            let f = r.u8().map_err(e)?;
                            let rd = |r: &mut Rd<'_>| -> Result<f64, String> {
                                Ok(match *ty {
                                    "float" => r.f32().map_err(e)? as f64,
                                    "double" => r.f64().map_err(e)?,
                                    "integer" => r.i32().map_err(e)? as f64,
                                    _ => r.i64().map_err(e)? as f64,
                                })
                            };
                            let min = if f & 1 != 0 { Some(rd(&mut r)?) } else { None };
                            let max = if f & 2 != 0 { Some(rd(&mut r)?) } else { None };
                            Props::Num { min, max }
                        }
                        "string" => Props::Str(r.varint().map_err(e)?),
                        "entity" => Props::Entity(r.u8().map_err(e)?),
                        "score_holder" => Props::ScoreHolder(r.u8().map_err(e)?),
                        "time" => Props::Time(r.i32().map_err(e)?),
                        "resource_or_tag"
                        | "resource_or_tag_key"
                        | "resource"
                        | "resource_key"
                        | "resource_selector" => Props::Registry(r.identifier().map_err(e)?),
                        _ => Props::None,
                    };
                    arg_type = Some(ty.to_string());
                    if flags & FLAG_CUSTOM_SUGGESTIONS != 0 {
                        sugg = Some(r.identifier().map_err(e)?);
                    }
                }
                other => return Err(format!("node {idx}: invalid node type {other}")),
            }
            nodes.push(Node {
                flags,
                children,
                redirect,
                name,
                arg_type,
                props,
                suggestions: sugg,
            });
        }
        let root = r.varint().map_err(e)? as usize;
        r.finish().map_err(e)?;
        if root >= nodes.len() {
            return Err(format!("root index {root} out of {}", nodes.len()));
        }
        for (i, nd) in nodes.iter().enumerate() {
            if nd
                .children
                .iter()
                .chain(nd.redirect.iter())
                .any(|&c| c >= nodes.len())
            {
                return Err(format!("node {i} references a missing node"));
            }
        }
        Ok(Tree { nodes, root })
    }

    pub fn child(&self, parent: usize, name: &str) -> Option<usize> {
        self.nodes[parent]
            .children
            .iter()
            .copied()
            .find(|&c| self.nodes[c].name.as_deref() == Some(name))
    }

    /// Follows literal/argument names from the root.
    pub fn path(&self, names: &[&str]) -> Option<usize> {
        let mut at = self.root;
        for n in names {
            at = self.child(at, n)?;
        }
        Some(at)
    }

    pub fn child_names(&self, at: usize) -> BTreeSet<String> {
        self.nodes[at]
            .children
            .iter()
            .filter_map(|&c| self.nodes[c].name.clone())
            .collect()
    }

    pub fn root_literals(&self) -> BTreeSet<String> {
        self.nodes[self.root]
            .children
            .iter()
            .filter(|&&c| self.nodes[c].kind() == 1)
            .filter_map(|&c| self.nodes[c].name.clone())
            .collect()
    }
}

/// The last `ClientboundCommandsPacket` in `ev`, decoded.
pub(super) fn last_tree(ev: &[Event]) -> Option<Result<Tree, String>> {
    ev.iter()
        .rev()
        .find(|e| e.id == vanilla::play_cb::COMMANDS)
        .map(|e| Tree::decode(&e.raw))
}

/// Root literals that `Commands.sendCommands` → `fillUsableCommands` keeps
/// for a permission-level-0 player: exactly the dispatcher roots whose
/// `requires` is absent (`LEVEL_ALL`): `HelpCommand` help,
/// `ListPlayersCommand` list, `EmoteCommands` me, `MsgCommand` msg/tell/w,
/// `RandomCommand` random (only `reset` and `sequence` are gated),
/// `TeamMsgCommand` teammsg/tm, `TriggerCommand` trigger. `seed` and
/// `version` require GAMEMASTERS on a dedicated server
/// (`Commands` constructor passes `commandSelection != INTEGRATED`).
pub(super) const LEVEL0_ROOTS: &[&str] = &[
    "help", "list", "me", "msg", "random", "teammsg", "tell", "tm", "trigger", "w",
];

/// Root literals registered by `new Commands(DEDICATED, ...)` with
/// `SharedConstants` debug flags off (no chase, raid, debugpath,
/// debugmobspawning, warden_spawn_tracker, spawn_armor_trims, serverpack,
/// debugconfig) and without integrated-only publish/unpublish. `jfr` depends
/// on `JvmProfiler.INSTANCE.isAvailable()` and is deliberately not listed.
pub(super) const OWNER_ROOTS: &[&str] = &[
    "advancement",
    "attribute",
    "ban",
    "ban-ip",
    "banlist",
    "bossbar",
    "clear",
    "clone",
    "compute",
    "damage",
    "data",
    "datapack",
    "debug",
    "defaultgamemode",
    "deop",
    "dialog",
    "difficulty",
    "effect",
    "enchant",
    "execute",
    "experience",
    "fetchprofile",
    "fill",
    "fillbiome",
    "forceload",
    "function",
    "gamemode",
    "gamerule",
    "give",
    "help",
    "item",
    "kick",
    "kill",
    "list",
    "locate",
    "loot",
    "me",
    "msg",
    "op",
    "pardon",
    "pardon-ip",
    "particle",
    "perf",
    "place",
    "playsound",
    "posteffect",
    "random",
    "recipe",
    "reload",
    "return",
    "ride",
    "rotate",
    "save-all",
    "save-off",
    "save-on",
    "say",
    "schedule",
    "scoreboard",
    "seed",
    "setblock",
    "setidletimeout",
    "setworldspawn",
    "spawnpoint",
    "spectate",
    "spreadplayers",
    "stop",
    "stopsound",
    "stopwatch",
    "summon",
    "swing",
    "tag",
    "team",
    "teammsg",
    "teleport",
    "tell",
    "tellraw",
    "test",
    "tick",
    "time",
    "title",
    "tm",
    "tp",
    "transfer",
    "trigger",
    "version",
    "w",
    "waypoint",
    "weather",
    "whitelist",
    "worldborder",
    "xp",
];

/// Dual-backend test pairs: `$name` on SmolMC, `stock::$name` (ignored)
/// against unmodified vanilla 26.3 with the identical scenario.
macro_rules! dual {
    ($($(#[$m:meta])* $name:ident => $scenario:ident ( $($arg:expr),* );)*) => {
        $(
            $(#[$m])*
            #[tokio::test(start_paused = true)]
            async fn $name() {
                let b = crate::vanilla_likeness::harness::backend::Backend::smolmc(
                    crate::vanilla_likeness::harness::Spec::survival(),
                )
                .await;
                $scenario(&b $(, $arg)*).await;
            }
        )*
        mod stock {
            #[allow(unused_imports)]
            use super::*;
            $(
                #[tokio::test]
                #[ignore = "requires stock vanilla 26.3"]
                async fn $name() {
                    let b = crate::vanilla_likeness::harness::backend::Backend::stock("smolmc-flat").await;
                    super::$scenario(&b $(, $arg)*).await;
                }
            )*
        }
    };
}
pub(super) use dual;

/// Formats a UUID (`java.util.UUID.toString`, 8-4-4-4-12 lower hex).
pub(super) fn uuid_string(u: [u8; 16]) -> String {
    let h: String = u.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

/// `ClientboundGameEventPacket` CHANGE_GAME_MODE (3) params in `ev`.
pub(super) fn game_mode_events(ev: &[Event]) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event: 3, param } => Some(param),
            _ => None,
        })
        .collect()
}

/// Teleports `c` with an operator command and waits for its PlayerPosition.
pub(super) async fn tp_self(b: &Backend, c: &Client, x: f64, y: f64, z: f64) {
    let cmd = format!("tp @s {x:?} {y:?} {z:?} 0 0");
    let mark = c.mark();
    c.send(out::chat_command(&cmd));
    wait_events(b, c, mark, 10, &format!("/{cmd} PlayerPosition"), |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    idle(b, 3).await;
}

#[test]
fn edge_cmds_support_self_check() {
    assert_eq!(
        uuid_string([
            0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0, 1, 2, 3, 4, 5, 6, 7
        ]),
        "12345678-9abc-def0-0001-020304050607"
    );
    let mut s = LEVEL0_ROOTS.to_vec();
    s.sort();
    assert_eq!(s, LEVEL0_ROOTS, "sorted");
    let mut o = OWNER_ROOTS.to_vec();
    o.sort();
    o.dedup();
    assert_eq!(o, OWNER_ROOTS, "sorted, unique");
    for r in LEVEL0_ROOTS {
        assert!(OWNER_ROOTS.contains(r), "{r} must be in the owner set");
    }
}
