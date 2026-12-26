//! The command core: vanilla 26.3 command trees, a brigadier-equivalent
//! dispatcher, command sources, operators and the handler table.
//!
//! Flow for one `ServerboundChatCommandPacket`
//! (`ServerGamePacketListenerImpl.performUnsignedChatCommand` →
//! `Commands.performCommand`): [`dispatch::Parser::parse`] over the
//! level-4 graph filtered by the source's level, `finishParsing` errors
//! (raw message, then the gray context line), else the handler registered
//! for the final context's root literal runs with typed arguments and
//! reports through [`source::Output`]. See `docs/COMMAND_CORE.md`.
pub mod admin;
pub mod args;
#[cfg(test)]
mod bench;
mod block_tags;
pub mod blocks;
#[cfg(all(test, unix, feature = "vanilla-likeness"))]
mod capture;
mod chat;
mod combat;
mod data;
pub mod dispatch;
mod env;
pub mod exec;
pub(crate) mod gamerule;
pub(crate) mod handlers;
pub mod item_arg;
pub mod misc;
pub mod ops;
mod packs;
pub mod player;
pub mod reader;
pub(crate) mod recipe;
pub mod registries;
mod score_cmds;
pub mod scoreboard;
pub mod selector;
pub mod snbt;
pub mod source;
pub mod suggest;
pub mod tree;

use args::{Coords, Value};
pub use combat::finish_attribute;
pub use combat::finish_damage;
pub use data::{finish_data_item, finish_data_query};
use dispatch::{Level, parse_error_messages};
pub(crate) use handlers::stack_display;
pub use handlers::{
    ClockOp, finish_clock, finish_dismount, finish_kill, finish_ride, finish_summon,
    finish_teleport_mob, finish_teleport_orbs,
    finish_world_info,
};
use ops::{Operators, Target};
pub use reader::CommandError;
use smolmc_protocol_777::text::{Arg, Component};
use source::{FeedbackRules, Output, Source};
use std::sync::Arc;
use tree::{Kind, ROOT, graph};

/// Command-core state owned by the `Service`.
pub struct Core {
    pub ops: Arc<Operators>,
    pub rules: FeedbackRules,
    pub bossbars: handlers::BossBars,
    /// The server scoreboard: objectives, scores, teams and tags.
    pub scores: Arc<scoreboard::Board>,
    /// Command storage and the built-in pack selection.
    pub exec: exec::State,
    /// Bans, whitelist, autosave and idle-timeout state.
    pub admin: admin::Admin,
    /// Player-state family: world spawn (`commands/player.rs`).
    pub player: player::Family,
    /// Weather, world border, forced chunks and the tick manager.
    pub env: Arc<crate::env::Registry>,
    /// `spawn-protection` with the operator list and the world spawn.
    pub protection: Arc<crate::properties::SpawnProtection>,
    /// Random sequences, stopwatches and the `/stop` request.
    pub misc: misc::Misc,
}

impl Default for Core {
    fn default() -> Self {
        let ops = Arc::new(Operators::default());
        Self {
            scores: Arc::new(scoreboard::Board::new(Arc::clone(&ops))),
            protection: Arc::new(crate::properties::SpawnProtection::new(Arc::clone(&ops))),
            ops,
            rules: FeedbackRules::default(),
            bossbars: handlers::BossBars::default(),
            exec: exec::State::default(),
            admin: admin::Admin::default(),
            player: player::Family::default(),
            env: Arc::default(),
            misc: misc::Misc::default(),
        }
    }
}

impl Core {
    /// Decodes the embedded trees now, so the first command or join does
    /// not pay for it.
    pub fn warm() {
        let _ = graph();
    }
}

/// A continuation that needs a reply from the world's replication task.
pub enum Deferred {
    Clock {
        rx: tokio::sync::oneshot::Receiver<crate::replication::ClockState>,
        op: handlers::ClockOp,
    },
    WorldInfo {
        rx: tokio::sync::oneshot::Receiver<(usize, usize, i64)>,
        world: smolmc_world::WorldHandle,
    },
    /// A `/setblock`, `/fill` or `/clone` terrain transaction; its
    /// feedback is sent once the edit is committed.
    Blocks(Box<blocks::Job>),
    /// `/summon` of a world-simulated entity: whether it was created.
    Summon {
        rx: tokio::sync::oneshot::Receiver<bool>,
        name: Component,
    },
    /// `/kill @e[...]`: the mob kills counted by the world replies, summed
    /// with the already-killed player count for the `KillCommand` message.
    Kill {
        rxs: Vec<tokio::sync::oneshot::Receiver<usize>>,
        players: usize,
        name: Option<Component>,
    },
    /// `/ride <target> mount <vehicle>`: whether the forced mount landed.
    Ride {
        rx: tokio::sync::oneshot::Receiver<bool>,
        target: Component,
        vehicle: Component,
    },
    /// `/ride <target> dismount`: whether the target was riding.
    Dismount {
        rx: tokio::sync::oneshot::Receiver<bool>,
        target: Component,
    },
    /// `/damage`: the world's `hurtServer` result.
    Damage {
        rx: tokio::sync::oneshot::Receiver<bool>,
        amount: f32,
        target: Component,
    },
    /// `/attribute ... base set`: the base-value replacement result.
    Attribute {
        rx: tokio::sync::oneshot::Receiver<bool>,
        attr: Component,
        target: Component,
        value: f64,
    },
    /// `/tp @e[type=<mob>,limit=1] <player>`: whether the mob existed.
    TeleportMob {
        rx: tokio::sync::oneshot::Receiver<bool>,
        target: Component,
        dest: Component,
    },
    /// `/data get entity <sim selector>`: the world's world-simulated
    /// (`sim.specials`) entity states, finished by
    /// [`finish_data_query`] once the world task replies.
    DataQuery {
        rx: tokio::sync::oneshot::Receiver<Vec<crate::replication::SimEntityInfo>>,
        sim_kind: String,
        path: Option<data::Path>,
        scale: Option<f64>,
    },
    /// `/data get entity <uuid>` of a world-simulated entity: the item or
    /// orb snapshot the world replied with.
    DataQueryItem {
        rx: tokio::sync::oneshot::Receiver<Option<crate::replication::EntitySnap>>,
        path: Option<data::Path>,
        scale: Option<f64>,
    },
    /// `/tp @e[type=experience_orb] <pos>` reply: the moved orb count and
    /// the formatted destination coordinates for the success message.
    TeleportOrbs {
        rx: tokio::sync::oneshot::Receiver<usize>,
        coords: Vec<Arg>,
    },
}

/// Everything a handler sees.
pub struct Ctx<'a> {
    pub svc: &'a crate::Service,
    pub src: &'a Source,
    pub input: &'a str,
    pub level: &'a Level,
    pub out: &'a mut Output,
    pub deferred: &'a mut Vec<Deferred>,
}

/// A command implementation. Returns the brigadier result (`int`).
pub type Handler = fn(&mut Ctx<'_>) -> Result<i32, CommandError>;

/// How [`execute`] ended.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The command ran (or failed with vanilla feedback already queued).
    Done(Option<i32>),
    /// The first word is no command the source can use. The caller may
    /// offer it to bridge commands, then call [`report_unknown`].
    Unknown,
}

impl Ctx<'_> {
    fn entry(&self, name: &str) -> Option<&dispatch::Entry> {
        let g = graph();
        self.level
            .entries
            .iter()
            .find(|e| &*g.node(e.node).name == name && g.node(e.node).kind == Kind::Argument)
    }
    pub fn arg(&self, name: &str) -> Option<&Value> {
        self.entry(name).and_then(|e| e.value.as_ref())
    }
    /// True when the literal `name` was part of the executed path below
    /// the command's own root literal (`/title @s title ...` matches
    /// `title` only for the subcommand).
    pub fn literal(&self, name: &str) -> bool {
        let g = graph();
        let skip = usize::from(self.level.root == ROOT);
        self.level
            .entries
            .iter()
            .skip(skip)
            .any(|e| g.node(e.node).kind == Kind::Literal && &*g.node(e.node).name == name)
    }
    pub fn int(&self, name: &str) -> Option<i32> {
        match self.arg(name)? {
            Value::Int(v) | Value::Time(v) => Some(*v),
            _ => None,
        }
    }
    pub fn float(&self, name: &str) -> Option<f32> {
        match self.arg(name)? {
            Value::Float(v) => Some(*v),
            _ => None,
        }
    }
    pub fn double(&self, name: &str) -> Option<f64> {
        match self.arg(name)? {
            Value::Double(v) => Some(*v),
            Value::Float(v) => Some(f64::from(*v)),
            Value::Int(v) => Some(f64::from(*v)),
            _ => None,
        }
    }
    pub fn bool(&self, name: &str) -> Option<bool> {
        match self.arg(name)? {
            Value::Bool(v) => Some(*v),
            _ => None,
        }
    }
    pub fn str(&self, name: &str) -> Option<&str> {
        match self.arg(name)? {
            Value::Str(s) | Value::Id(s) | Value::Item(s) | Value::Raw(s) => Some(s),
            _ => None,
        }
    }
    /// Input text of argument `name` as typed.
    pub fn raw(&self, name: &str) -> Option<&str> {
        self.entry(name).map(|e| &self.input[e.start..e.end])
    }
    /// Feedback rules of the source's world: `send_command_feedback` and
    /// `log_admin_commands` come from its game rules.
    pub fn rules(&self) -> FeedbackRules {
        let rules = crate::gamerules::of(self.src.world.id);
        FeedbackRules {
            send_command_feedback: rules.bool(crate::gamerules::Rule::SendCommandFeedback),
            log_admin_commands: rules.bool(crate::gamerules::Rule::LogAdminCommands),
            ..self.svc.commands.rules
        }
    }
    /// `CommandSourceStack.sendSuccess`.
    pub fn success(&mut self, message: Component, broadcast: bool) {
        let ops = Arc::clone(&self.svc.commands.ops);
        self.out
            .success(&ops, self.rules(), self.src, message, broadcast);
    }
    /// `CommandSourceStack.sendFailure`.
    pub fn failure(&mut self, message: Component) {
        self.out.failure(self.src, message);
    }
    /// `CommandSourceStack.sendSystemMessage`.
    pub fn system(&mut self, message: Component) {
        self.out.system(self.src, message);
    }
    /// Sends a packet to `target`: in-line for the source player, through
    /// its connection's notice queue otherwise.
    pub fn send_to(&mut self, target: &Target, packet: Vec<u8>) {
        if Some(target.uuid) == self.src.feedback_uuid() {
            self.out.to_source.push(packet);
        } else {
            self.svc
                .commands
                .ops
                .send_to(target.uuid, Arc::from(packet));
        }
    }
    /// `sendSystemMessage` to another player (or the source).
    pub fn tell(&mut self, target: &Target, message: &Component) {
        if let Ok(p) = smolmc_protocol_777::text::system_chat(message, false) {
            self.send_to(target, p);
        }
    }
    /// `CommandSourceStack.getPlayerOrException`.
    pub fn source_player(&self) -> Result<Target, CommandError> {
        let uuid = self
            .src
            .uuid()
            .ok_or_else(|| CommandError::new("permissions.requires.player"))?;
        self.svc
            .commands
            .ops
            .online()
            .into_iter()
            .find(|t| t.uuid == uuid)
            .ok_or_else(|| CommandError::new("permissions.requires.player"))
    }
    fn selector(&self, name: &str) -> Option<&selector::Selector> {
        match self.arg(name)? {
            Value::Selector(s) | Value::Profile(Ok(s)) => Some(s),
            _ => None,
        }
    }
    /// `EntityArgument.getEntities` (players only in SmolMC).
    pub fn entities(&self, name: &str) -> Result<Vec<Target>, CommandError> {
        let found = self.resolve(name);
        if found.is_empty() {
            return Err(CommandError::new("argument.entity.notfound.entity"));
        }
        Ok(found)
    }
    /// `EntityArgument.getPlayers`.
    pub fn players(&self, name: &str) -> Result<Vec<Target>, CommandError> {
        let found = self.resolve(name);
        if found.is_empty() {
            return Err(CommandError::new("argument.entity.notfound.player"));
        }
        Ok(found)
    }
    /// `EntityArgument.getPlayer`.
    pub fn player(&self, name: &str) -> Result<Target, CommandError> {
        let mut found = self.resolve(name);
        match found.len() {
            0 => Err(CommandError::new("argument.entity.notfound.player")),
            1 => Ok(found.remove(0)),
            _ => Err(CommandError::new("argument.player.toomany")),
        }
    }
    /// `EntityArgument.getEntity`.
    pub fn entity(&self, name: &str) -> Result<Target, CommandError> {
        let mut found = self.resolve(name);
        match found.len() {
            0 => Err(CommandError::new("argument.entity.notfound.entity")),
            1 => Ok(found.remove(0)),
            _ => Err(CommandError::new("argument.entity.toomany")),
        }
    }
    fn resolve(&self, name: &str) -> Vec<Target> {
        match self.selector(name) {
            Some(sel) => handlers::select(self, sel),
            None => Vec::new(),
        }
    }
    /// Absolute position of a `vec3`/`block_pos` argument from the source
    /// position and rotation (`WorldCoordinates.getPosition`,
    /// `LocalCoordinates.getPosition`).
    pub fn position(&self, name: &str) -> Option<[f64; 3]> {
        match self.arg(name)? {
            Value::Coords(c @ Coords::Local(_)) => {
                Some(resolve_coords(c, exec::anchor(self.src), self.src.rot))
            }
            Value::Coords(c) => Some(resolve_coords(c, self.src.pos, self.src.rot)),
            _ => None,
        }
    }
}

/// `Coordinates.getPosition`.
pub fn resolve_coords(c: &Coords, origin: [f64; 3], rot: [f32; 2]) -> [f64; 3] {
    match c {
        Coords::World(w) => std::array::from_fn(|i| {
            if w[i].relative {
                origin[i] + w[i].value
            } else {
                w[i].value
            }
        }),
        Coords::Local([left, up, forwards]) => {
            // `LocalCoordinates.getPosition` with the source's rotation.
            let (yaw, pitch) = (f64::from(rot[0]), f64::from(rot[1]));
            let r = std::f64::consts::PI / 180.0;
            let f0 = ((yaw + 90.0) * r).cos();
            let f1 = ((yaw + 90.0) * r).sin();
            let f2 = (-pitch * r).cos();
            let f3 = (-pitch * r).sin();
            let f4 = ((-pitch + 90.0) * r).cos();
            let f5 = ((-pitch + 90.0) * r).sin();
            let fwd = [f0 * f2, f3, f1 * f2];
            let up_v = [f0 * f4, f5, f1 * f4];
            let left_v = [
                fwd[1] * up_v[2] - fwd[2] * up_v[1],
                fwd[2] * up_v[0] - fwd[0] * up_v[2],
                fwd[0] * up_v[1] - fwd[1] * up_v[0],
            ]
            .map(|v| -v);
            std::array::from_fn(|i| origin[i] + fwd[i] * forwards + up_v[i] * up + left_v[i] * left)
        }
    }
}

/// Handlers by root literal, sorted for binary search. Every vanilla root
/// without an entry still parses exactly; running it reports
/// `command.failed` (see `docs/COMMAND_CORE.md`).
static HANDLERS: &[(&str, Handler)] = &[
    ("attribute", combat::attribute),
    ("ban", admin::ban),
    ("ban-ip", admin::ban_ip),
    ("banlist", admin::banlist),
    ("bossbar", handlers::bossbar),
    ("clear", handlers::clear),
    ("clone", blocks::clone),
    ("damage", combat::damage),
    ("data", data::data),
    ("datapack", packs::datapack),
    ("defaultgamemode", gamerule::defaultgamemode),
    ("deop", handlers::deop),
    ("difficulty", gamerule::difficulty),
    ("effect", handlers::effect),
    ("enchant", combat::enchant),
    ("execute", exec::conditional),
    ("experience", player::experience),
    ("fill", blocks::fill),
    ("forceload", env::forceload),
    ("function", packs::function),
    ("gamemode", handlers::gamemode),
    ("gamerule", gamerule::gamerule),
    ("give", handlers::give),
    ("help", handlers::help),
    ("item", combat::item),
    ("kick", admin::kick),
    ("kill", handlers::kill),
    ("list", handlers::list),
    ("me", chat::me),
    ("msg", chat::msg),
    ("op", handlers::op),
    ("pardon", admin::pardon),
    ("pardon-ip", admin::pardon_ip),
    ("playsound", misc::playsound),
    ("random", misc::random),
    ("recipe", recipe::recipe),
    ("reload", packs::reload),
    ("ride", handlers::ride),
    ("save-all", admin::save_all),
    ("save-off", admin::save_off),
    ("save-on", admin::save_on),
    ("say", chat::say),
    ("scoreboard", score_cmds::scoreboard),
    ("seed", env::seed),
    ("setblock", blocks::setblock),
    ("setidletimeout", admin::setidletimeout),
    ("setworldspawn", player::setworldspawn),
    ("spawnpoint", player::spawnpoint),
    ("stop", misc::stop),
    ("stopsound", misc::stopsound),
    ("stopwatch", misc::stopwatch),
    ("summon", handlers::summon),
    ("tag", score_cmds::tag),
    ("team", score_cmds::team),
    ("teammsg", chat::teammsg),
    ("teleport", handlers::teleport),
    ("tellraw", chat::tellraw),
    ("tick", env::tick),
    ("time", handlers::time),
    ("title", handlers::title),
    ("transfer", misc::transfer),
    ("trigger", score_cmds::trigger),
    ("version", misc::version),
    ("weather", env::weather),
    ("whitelist", admin::whitelist),
    ("worldborder", env::worldborder),
];

pub fn handler(root: &str) -> Option<Handler> {
    HANDLERS
        .binary_search_by(|(n, _)| (*n).cmp(root))
        .ok()
        .map(|i| HANDLERS[i].1)
}

/// SmolMC commands outside the vanilla tree: never advertised (the
/// vanilla trees are sent byte for byte), dispatched before reporting an
/// unknown command, and only to sources at or above the given level.
static EXTRAS: &[(&str, u8, Handler)] = &[("world", 2, handlers::world)];

/// Runs `input` (no leading slash) for `src`: `Commands.performCommand`.
pub fn execute(
    svc: &crate::Service,
    src: &Source,
    input: &str,
    out: &mut Output,
    deferred: &mut Vec<Deferred>,
) -> Outcome {
    let parser = dispatch::Parser { level: src.level };
    let parsed = parser.parse(input);
    if let Err(e) = parsed.finish(input) {
        let at_root = parsed.context.entries.is_empty() && parsed.errors.is_empty();
        if at_root {
            let word = input.split(' ').next().unwrap_or("");
            if let Some(&(_, level, h)) = EXTRAS.iter().find(|(n, _, _)| *n == word)
                && src.level >= level
            {
                let empty = Level {
                    root: ROOT,
                    start: 0,
                    entries: Vec::new(),
                    command: None,
                    child: None,
                };
                let mut ctx = Ctx {
                    svc,
                    src,
                    input,
                    level: &empty,
                    out,
                    deferred,
                };
                return Outcome::Done(run(h, &mut ctx));
            }
            return Outcome::Unknown;
        }
        report(out, src, &e, input);
        return Outcome::Done(None);
    }
    let (modifiers, last) = parsed.chain();
    if !modifiers.is_empty() {
        // `BuildContexts`: modifier stages, forks and result callbacks.
        return Outcome::Done(exec::run_chain(
            svc, src, input, &modifiers, last, out, deferred,
        ));
    }
    let h = handler_for(last);
    let mut ctx = Ctx {
        svc,
        src,
        input,
        level: last,
        out,
        deferred,
    };
    Outcome::Done(run(h, &mut ctx))
}

/// The handler for an executed context: the root literal that starts it,
/// or the redirect target it continued from (`tp` -> `teleport`).
fn handler_for(last: &Level) -> Handler {
    let g = graph();
    let start = if last.root == ROOT {
        last.entries.first().map(|e| e.node)
    } else {
        Some(last.root)
    };
    let name = start
        .filter(|&n| g.node(ROOT).literals.contains(&n))
        .map_or("", |n| &*g.node(n).name);
    handler(name).unwrap_or(handlers::unsupported)
}

fn run(h: Handler, ctx: &mut Ctx<'_>) -> Option<i32> {
    match h(ctx) {
        Ok(v) => Some(v),
        Err(e) => {
            // `CommandSourceStack.handleError`: the raw message only.
            ctx.failure(*e.message);
            None
        }
    }
}

/// `finishParsing` output for a parse error.
pub fn report(out: &mut Output, src: &Source, e: &CommandError, input: &str) {
    let (message, context) = parse_error_messages(e, input);
    out.failure(src, message);
    if let Some(context) = context {
        out.failure(src, context);
    }
}

/// Reports `command.unknown.command` for an [`Outcome::Unknown`] input the
/// caller could not route elsewhere.
pub fn report_unknown(out: &mut Output, src: &Source, input: &str) {
    report(
        out,
        src,
        &CommandError::new("command.unknown.command").at(0),
        input,
    );
}

/// `ClientboundEntityEventPacket(player, 24 + level)`
/// (`PlayerList.sendPlayerPermissionLevel`).
pub fn permission_event(entity: i32, level: u8) -> Vec<u8> {
    smolmc_protocol_777::pvp::entity_event(entity, 24 + level.min(4))
}

/// The `Commands` packet for `level`: the captured vanilla bytes, borrowed
/// (no per-join encoding), unless bridge `extras` must be spliced in.
pub fn tree_packet(level: u8, extras: &[String]) -> std::borrow::Cow<'static, [u8]> {
    if extras.is_empty() {
        std::borrow::Cow::Borrowed(tree::packet(level))
    } else {
        std::borrow::Cow::Owned(tree::packet_with_extras(level, extras))
    }
}

/// Translatable helper for handlers.
pub fn tr(key: &'static str, args: Vec<Arg>) -> Component {
    Component::translatable(key, args)
}

#[cfg(test)]
mod tests;
