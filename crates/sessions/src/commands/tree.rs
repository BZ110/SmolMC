//! The vanilla 26.3 command graph, decoded once from the captured
//! `ClientboundCommandsPacket` payloads.
//!
//! `data/commands/level<N>.bin` is the payload stock vanilla sends a
//! permission-level-N player (see `capture.rs`). Level 4 (OWNERS) holds
//! every node a dedicated server's dispatcher registers. A node's required
//! level is the lowest level whose tree contains the same path from the
//! root, which is exactly what `Commands.fillUsableCommands` filtered with
//! `child.canUse(source)` for that level. Dispatch walks the level-4 graph
//! and skips nodes above the source's level, like brigadier's
//! `parseNodes` (`if (!child.canUse(source)) continue;`).
//!
//! Join and permission changes send the captured bytes for the level
//! unchanged ([`packet`]); bridge-registered commands are spliced in as
//! extra root literals only when there are any ([`packet_with_extras`]).
use super::registries;
use smolmc_protocol_777::encode_varint;
use std::sync::OnceLock;

static LEVEL_BYTES: [&[u8]; 5] = [
    include_bytes!("../../data/commands/level0.bin"),
    include_bytes!("../../data/commands/level1.bin"),
    include_bytes!("../../data/commands/level2.bin"),
    include_bytes!("../../data/commands/level3.bin"),
    include_bytes!("../../data/commands/level4.bin"),
];

pub const ROOT: u16 = 0;
const FLAG_EXECUTABLE: u8 = 4;
const FLAG_REDIRECT: u8 = 8;
const FLAG_SUGGESTIONS: u8 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrKind {
    Word,
    Phrase,
    Greedy,
}

/// An argument parser and its network properties
/// (`ArgumentTypeInfos` registration order is the protocol id).
#[derive(Clone, Debug, PartialEq)]
pub enum Parser {
    Bool,
    Float(f32, f32),
    Double(f64, f64),
    Integer(i32, i32),
    Long(i64, i64),
    String(StrKind),
    Entity { single: bool, players: bool },
    GameProfile,
    BlockPos,
    ColumnPos,
    Vec3,
    Vec2,
    BlockState,
    BlockPredicate,
    ItemStack,
    ItemPredicate,
    TeamColor,
    HexColor,
    Component,
    Style,
    Message,
    NbtCompound,
    NbtTag,
    NbtPath,
    Objective,
    ObjectiveCriteria,
    Operation,
    Particle,
    Angle,
    Rotation,
    ScoreboardSlot,
    ScoreHolder { multiple: bool },
    Swizzle,
    Team,
    ItemSlot,
    ItemSlots,
    ResourceLocation,
    Function,
    EntityAnchor,
    IntRange,
    FloatRange,
    Dimension,
    GameMode,
    Time(i32),
    ResourceOrTag(Box<str>),
    ResourceOrTagKey(Box<str>),
    Resource(Box<str>),
    ResourceKey(Box<str>),
    ResourceSelector(Box<str>),
    TemplateMirror,
    TemplateRotation,
    Heightmap,
    LootTable,
    LootPredicate,
    LootModifier,
    ContextFloatProvider,
    ContextIntProvider,
    SlotSource,
    Dialog,
    Feature,
    SwingAnimation,
    Uuid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Root,
    Literal,
    Argument,
}

#[derive(Debug)]
pub struct Node {
    pub kind: Kind,
    pub name: Box<str>,
    /// All children in insertion order (`CommandNode.getChildren`).
    pub children: Vec<u16>,
    /// Literal children in insertion order.
    pub literals: Vec<u16>,
    /// Argument children in insertion order (brigadier tries them in this
    /// order: `CommandNode.arguments` is a `LinkedHashMap`).
    pub arguments: Vec<u16>,
    pub redirect: Option<u16>,
    pub executable: bool,
    pub parser: Option<Parser>,
    pub suggestions: Option<Box<str>>,
    /// Lowest permission level that can use this node.
    pub level: u8,
}

pub struct Graph {
    pub nodes: Vec<Node>,
    /// Root literal names, sorted, with node index (for handler lookup and
    /// bridge-name collision checks).
    pub roots: Vec<(Box<str>, u16)>,
    packets: [Vec<u8>; 5],
    layouts: [Layout; 5],
}

/// Byte layout of one captured payload, for splicing extra root literals.
struct Layout {
    count: usize,
    /// Byte offset of the first node entry and of the root entry.
    nodes_at: usize,
    root_at: usize,
    root_end: usize,
    nodes_end: usize,
    root_index: usize,
    root_flags: u8,
    root_children: Vec<i32>,
}

struct Raw<'a> {
    flags: u8,
    children: Vec<usize>,
    redirect: Option<usize>,
    name: Option<&'a str>,
    parser: Option<Parser>,
    suggestions: Option<&'a str>,
    start: usize,
    end: usize,
}

struct Cursor<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    fn byte(&mut self) -> u8 {
        let v = self.b[self.at];
        self.at += 1;
        v
    }
    fn varint(&mut self) -> i32 {
        let (v, n) = smolmc_protocol_777::decode_varint(&self.b[self.at..]).expect("varint");
        self.at += n;
        v
    }
    fn take(&mut self, n: usize) -> &'a [u8] {
        let v = &self.b[self.at..self.at + n];
        self.at += n;
        v
    }
    fn string(&mut self) -> &'a str {
        let n = self.varint() as usize;
        std::str::from_utf8(self.take(n)).expect("utf8")
    }
    fn i32(&mut self) -> i32 {
        i32::from_be_bytes(self.take(4).try_into().unwrap())
    }
    fn i64(&mut self) -> i64 {
        i64::from_be_bytes(self.take(8).try_into().unwrap())
    }
    fn f32(&mut self) -> f32 {
        f32::from_be_bytes(self.take(4).try_into().unwrap())
    }
    fn f64(&mut self) -> f64 {
        f64::from_be_bytes(self.take(8).try_into().unwrap())
    }
}

fn parser(c: &mut Cursor<'_>, id: i32) -> Parser {
    let name = registries::COMMAND_ARGUMENT_TYPES[id as usize];
    let reg = |c: &mut Cursor<'_>| -> Box<str> { c.string().into() };
    match name {
        "bool" => Parser::Bool,
        "float" => {
            let f = c.byte();
            let min = if f & 1 != 0 { c.f32() } else { -f32::MAX };
            let max = if f & 2 != 0 { c.f32() } else { f32::MAX };
            Parser::Float(min, max)
        }
        "double" => {
            let f = c.byte();
            let min = if f & 1 != 0 { c.f64() } else { -f64::MAX };
            let max = if f & 2 != 0 { c.f64() } else { f64::MAX };
            Parser::Double(min, max)
        }
        "integer" => {
            let f = c.byte();
            let min = if f & 1 != 0 { c.i32() } else { i32::MIN };
            let max = if f & 2 != 0 { c.i32() } else { i32::MAX };
            Parser::Integer(min, max)
        }
        "long" => {
            let f = c.byte();
            let min = if f & 1 != 0 { c.i64() } else { i64::MIN };
            let max = if f & 2 != 0 { c.i64() } else { i64::MAX };
            Parser::Long(min, max)
        }
        "string" => Parser::String(match c.varint() {
            0 => StrKind::Word,
            1 => StrKind::Phrase,
            _ => StrKind::Greedy,
        }),
        "entity" => {
            let f = c.byte();
            Parser::Entity {
                single: f & 1 != 0,
                players: f & 2 != 0,
            }
        }
        "game_profile" => Parser::GameProfile,
        "block_pos" => Parser::BlockPos,
        "column_pos" => Parser::ColumnPos,
        "vec3" => Parser::Vec3,
        "vec2" => Parser::Vec2,
        "block_state" => Parser::BlockState,
        "block_predicate" => Parser::BlockPredicate,
        "item_stack" => Parser::ItemStack,
        "item_predicate" => Parser::ItemPredicate,
        "team_color" => Parser::TeamColor,
        "hex_color" => Parser::HexColor,
        "component" => Parser::Component,
        "style" => Parser::Style,
        "message" => Parser::Message,
        "nbt_compound_tag" => Parser::NbtCompound,
        "nbt_tag" => Parser::NbtTag,
        "nbt_path" => Parser::NbtPath,
        "objective" => Parser::Objective,
        "objective_criteria" => Parser::ObjectiveCriteria,
        "operation" => Parser::Operation,
        "particle" => Parser::Particle,
        "angle" => Parser::Angle,
        "rotation" => Parser::Rotation,
        "scoreboard_slot" => Parser::ScoreboardSlot,
        "score_holder" => Parser::ScoreHolder {
            multiple: c.byte() & 1 != 0,
        },
        "swizzle" => Parser::Swizzle,
        "team" => Parser::Team,
        "item_slot" => Parser::ItemSlot,
        "item_slots" => Parser::ItemSlots,
        "resource_location" => Parser::ResourceLocation,
        "function" => Parser::Function,
        "entity_anchor" => Parser::EntityAnchor,
        "int_range" => Parser::IntRange,
        "float_range" => Parser::FloatRange,
        "dimension" => Parser::Dimension,
        "gamemode" => Parser::GameMode,
        "time" => Parser::Time(c.i32()),
        "resource_or_tag" => Parser::ResourceOrTag(reg(c)),
        "resource_or_tag_key" => Parser::ResourceOrTagKey(reg(c)),
        "resource" => Parser::Resource(reg(c)),
        "resource_key" => Parser::ResourceKey(reg(c)),
        "resource_selector" => Parser::ResourceSelector(reg(c)),
        "template_mirror" => Parser::TemplateMirror,
        "template_rotation" => Parser::TemplateRotation,
        "heightmap" => Parser::Heightmap,
        "loot_table" => Parser::LootTable,
        "loot_predicate" => Parser::LootPredicate,
        "loot_modifier" => Parser::LootModifier,
        "context_float_provider" => Parser::ContextFloatProvider,
        "context_int_provider" => Parser::ContextIntProvider,
        "slot_source" => Parser::SlotSource,
        "dialog" => Parser::Dialog,
        "feature" => Parser::Feature,
        "swing_animation" => Parser::SwingAnimation,
        "uuid" => Parser::Uuid,
        other => panic!("argument type {other} has no SmolMC parser"),
    }
}

fn decode(bytes: &[u8]) -> (Vec<Raw<'_>>, usize, Layout) {
    let mut c = Cursor { b: bytes, at: 0 };
    let count = c.varint() as usize;
    let nodes_at = c.at;
    let mut raw = Vec::with_capacity(count);
    for _ in 0..count {
        let start = c.at;
        let flags = c.byte();
        let n = c.varint() as usize;
        let children = (0..n).map(|_| c.varint() as usize).collect();
        let redirect = (flags & FLAG_REDIRECT != 0).then(|| c.varint() as usize);
        let (mut name, mut p, mut sug) = (None, None, None);
        match flags & 3 {
            0 => {}
            1 => name = Some(c.string()),
            2 => {
                name = Some(c.string());
                let id = c.varint();
                p = Some(parser(&mut c, id));
                if flags & FLAG_SUGGESTIONS != 0 {
                    sug = Some(c.string());
                }
            }
            t => panic!("invalid command node type {t}"),
        }
        raw.push(Raw {
            flags,
            children,
            redirect,
            name,
            parser: p,
            suggestions: sug,
            start,
            end: c.at,
        });
    }
    let nodes_end = c.at;
    let root = c.varint() as usize;
    assert_eq!(c.at, bytes.len(), "trailing bytes in command tree");
    let layout = Layout {
        count,
        nodes_at,
        root_at: raw[root].start,
        root_end: raw[root].end,
        nodes_end,
        root_index: root,
        root_flags: raw[root].flags,
        root_children: raw[root].children.iter().map(|&i| i as i32).collect(),
    };
    (raw, root, layout)
}

fn build() -> Graph {
    let decoded: Vec<_> = LEVEL_BYTES.iter().map(|b| decode(b)).collect();
    let (full, full_root, _) = &decoded[4];
    assert_eq!(
        *full_root, ROOT as usize,
        "vanilla enumerates the root first"
    );
    // One graph node per packet entry: brigadier shares some node objects
    // between parents (`execute run` / `return run`, data paths), so the
    // graph is a DAG, exactly like the packet.
    let mut nodes: Vec<Node> = full
        .iter()
        .map(|r| {
            let to16 = |i: &usize| *i as u16;
            Node {
                kind: match r.flags & 3 {
                    0 => Kind::Root,
                    1 => Kind::Literal,
                    _ => Kind::Argument,
                },
                name: r.name.unwrap_or("").into(),
                children: r.children.iter().map(to16).collect(),
                literals: r
                    .children
                    .iter()
                    .filter(|&&c| full[c].flags & 3 == 1)
                    .map(to16)
                    .collect(),
                arguments: r
                    .children
                    .iter()
                    .filter(|&&c| full[c].flags & 3 == 2)
                    .map(to16)
                    .collect(),
                redirect: r.redirect.map(|t| t as u16),
                executable: r.flags & FLAG_EXECUTABLE != 0,
                parser: r.parser.clone(),
                suggestions: r.suggestions.map(Into::into),
                level: 4,
            }
        })
        .collect();
    // Walk every path, matching it in the lower-level trees; a node's level
    // is the lowest tree that contains it on any path.
    let mut stack: Vec<(usize, [Option<usize>; 4])> =
        vec![(ROOT as usize, std::array::from_fn(|l| Some(decoded[l].1)))];
    while let Some((at, lower)) = stack.pop() {
        let level = (0..4u8).find(|&l| lower[l as usize].is_some()).unwrap_or(4);
        let node = &mut nodes[at];
        node.level = node.level.min(level);
        for &child in &full[at].children {
            let (name, kind) = (full[child].name, full[child].flags & 3);
            let sub = std::array::from_fn(|l| {
                lower[l].and_then(|p| {
                    let tree = &decoded[l].0;
                    tree[p]
                        .children
                        .iter()
                        .copied()
                        .find(|&c| tree[c].name == name && tree[c].flags & 3 == kind)
                })
            });
            stack.push((child, sub));
        }
    }
    let mut roots: Vec<(Box<str>, u16)> = nodes[ROOT as usize]
        .literals
        .iter()
        .map(|&i| (nodes[i as usize].name.clone(), i))
        .collect();
    roots.sort();
    let packets = std::array::from_fn(|l| {
        let mut p = Vec::with_capacity(LEVEL_BYTES[l].len() + 3);
        encode_varint(0x10, &mut p);
        p.extend_from_slice(LEVEL_BYTES[l]);
        p
    });
    let layouts = decoded
        .into_iter()
        .map(|(_, _, layout)| layout)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap_or_else(|_| unreachable!());
    Graph {
        nodes,
        roots,
        packets,
        layouts,
    }
}

static GRAPH: OnceLock<Graph> = OnceLock::new();

/// A fresh decode of the embedded trees (benchmark of the one-time cost).
#[cfg(test)]
pub(crate) fn decode_fresh() -> usize {
    build().nodes.len()
}

/// The decoded graph; the first call decodes the embedded trees.
pub fn graph() -> &'static Graph {
    GRAPH.get_or_init(build)
}

impl Graph {
    pub fn node(&self, i: u16) -> &Node {
        &self.nodes[i as usize]
    }
    pub fn root_literal(&self, name: &str) -> Option<u16> {
        self.roots
            .binary_search_by(|(n, _)| (**n).cmp(name))
            .ok()
            .map(|i| self.roots[i].1)
    }
    /// Literal child `name` of `parent` (any level).
    pub fn literal_child(&self, parent: u16, name: &str) -> Option<u16> {
        self.node(parent)
            .literals
            .iter()
            .copied()
            .find(|&c| &*self.node(c).name == name)
    }
    /// Space-separated path of literal/argument names from the root.
    pub fn path(&self, names: &[&str]) -> Option<u16> {
        let mut at = ROOT;
        for n in names {
            let node = self.node(at);
            at = node
                .literals
                .iter()
                .chain(&node.arguments)
                .copied()
                .find(|&c| &*self.node(c).name == *n)?;
        }
        Some(at)
    }
}

/// The complete `ClientboundCommandsPacket` (packet id included) vanilla
/// sends a player at permission `level` (0..=4).
pub fn packet(level: u8) -> &'static [u8] {
    &graph().packets[level.min(4) as usize]
}

/// [`packet`] with `extras` appended as root literals, each executable and
/// followed by an executable greedy-string `args` argument (the SmolMC
/// bridge command shape, `docs/M2C_BRIDGE_CONTRACT.md`). Names that are
/// vanilla root literals are skipped: vanilla commands keep precedence.
pub fn packet_with_extras(level: u8, extras: &[String]) -> Vec<u8> {
    let g = graph();
    let extras: Vec<&String> = extras
        .iter()
        .filter(|n| g.root_literal(n).is_none())
        .collect();
    if extras.is_empty() {
        return packet(level).to_vec();
    }
    let l = &g.layouts[level.min(4) as usize];
    let bytes = LEVEL_BYTES[level.min(4) as usize];
    let mut out = Vec::with_capacity(bytes.len() + 16 * extras.len() + 8);
    encode_varint(0x10, &mut out);
    encode_varint((l.count + 2 * extras.len()) as i32, &mut out);
    out.extend_from_slice(&bytes[l.nodes_at..l.root_at]);
    out.push(l.root_flags);
    encode_varint((l.root_children.len() + extras.len()) as i32, &mut out);
    for &c in &l.root_children {
        encode_varint(c, &mut out);
    }
    for i in 0..extras.len() {
        encode_varint((l.count + 2 * i) as i32, &mut out);
    }
    // The root entry is flags + children only (no redirect/name).
    out.extend_from_slice(&bytes[l.root_end..l.nodes_end]);
    for (i, name) in extras.iter().enumerate() {
        out.push(1 | FLAG_EXECUTABLE);
        encode_varint(1, &mut out);
        encode_varint((l.count + 2 * i + 1) as i32, &mut out);
        encode_varint(name.len() as i32, &mut out);
        out.extend_from_slice(name.as_bytes());
        out.push(2 | FLAG_EXECUTABLE);
        encode_varint(0, &mut out);
        encode_varint(4, &mut out);
        out.extend_from_slice(b"args");
        encode_varint(5, &mut out); // brigadier:string
        encode_varint(2, &mut out); // GREEDY_PHRASE
    }
    encode_varint(l.root_index as i32, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_derived_from_the_captured_trees() {
        let g = graph();
        assert_eq!(g.nodes.len(), 2399);
        let run = g.path(&["execute", "run"]).unwrap();
        assert_eq!(g.path(&["return", "run"]), Some(run));
        let lvl = |p: &[&str]| g.node(g.path(p).unwrap()).level;
        assert_eq!(lvl(&["help"]), 0);
        assert_eq!(lvl(&["random", "reset"]), 2);
        assert_eq!(lvl(&["random", "value", "range", "sequence"]), 2);
        assert_eq!(lvl(&["gamemode"]), 2);
        assert_eq!(lvl(&["ban"]), 3);
        assert_eq!(lvl(&["op"]), 3);
        assert_eq!(lvl(&["stop"]), 4);
        assert_eq!(lvl(&["debug", "function"]), 3);
        let tp = g.path(&["tp"]).unwrap();
        assert_eq!(g.node(tp).redirect, g.path(&["teleport"]));
        assert_eq!(g.node(run).redirect, Some(ROOT));
    }

    #[test]
    fn packets_are_the_captured_bytes_and_extras_splice() {
        for l in 0..5u8 {
            assert_eq!(&packet(l)[1..], LEVEL_BYTES[l as usize]);
        }
        assert_eq!(packet_with_extras(0, &["help".into()]), packet(0));
        let p = packet_with_extras(0, &["arena".into(), "hub".into()]);
        let (raw, root, _) = decode(&p[1..]);
        let names: Vec<_> = raw[root]
            .children
            .iter()
            .filter_map(|&c| raw[c].name)
            .collect();
        assert_eq!(names.len(), 12);
        assert_eq!(&names[10..], ["arena", "hub"]);
        let arena = raw[root].children[10];
        assert_eq!(raw[arena].flags, 5);
        assert_eq!(
            raw[raw[arena].children[0]].parser,
            Some(Parser::String(StrKind::Greedy))
        );
    }
}
