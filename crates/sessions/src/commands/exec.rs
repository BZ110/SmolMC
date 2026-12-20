//! `/execute` and the brigadier execution model around it.
//!
//! VANILLA: `server/commands/ExecuteCommand.java` (modifiers, conditions,
//! stores, `createNumericConditionalHandler`, `checkRegions`);
//! `commands/execution/tasks/BuildContexts.java` (one cost per modifier
//! stage, `command.forkLimit` when `next + new >= max_command_forks`,
//! forked mode once a stage forks); `commands/execution/tasks/ExecuteCommand.java`
//! and brigadier `ContextChain.runExecutable`/`runModifier` (in forked
//! mode an exception is swallowed: the callback gets `(false, 0)` and no
//! message is sent); `commands/execution/ExecutionContext.java` (the
//! `max_command_sequence_length` quota is checked before every queued
//! entry); `commands/CommandResultCallback.java` (`chain`: earlier stores
//! first); `commands/CommandSourceStack.java` (`withEntity` keeps the
//! feedback source, `facing`, `withAnchor`); `commands/arguments/EntityAnchorArgument.java`.
//!
//! Selectors see players only, so `as`/`at`/`if entity` fork over players;
//! `summon` and `on` relations have no SmolMC entity to return.
use super::args::{Coords, Value};
use super::data::{self, Accessor, Path};
use super::dispatch::Level;
use super::handlers::{bossbar_exists, select, store_bossbar};
use super::reader::CommandError;
use super::score_cmds;
use super::scoreboard::HolderRef;
use super::snbt::Tag;
use super::source::{Origin, Output, Source};
use super::tree::{ROOT, graph};
use super::{Ctx, Deferred, Handler, handler_for, tr};
use crate::gamerules::{self, Rule};
use smolmc_protocol_777::text::{Arg, Component};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

type R<T> = Result<T, CommandError>;

/// Levels SmolMC knows (`DimensionArgument`): the vanilla level keys.
pub const DIMENSIONS: [&str; 3] = [
    "minecraft:overworld",
    "minecraft:the_nether",
    "minecraft:the_end",
];

pub fn dimension_index(id: &str) -> Option<u8> {
    DIMENSIONS.iter().position(|d| *d == id).map(|i| i as u8)
}

/// `Player.getEyeHeight` while standing.
const EYE_HEIGHT: f64 = 1.62;

/// Command storage and the pack selection. The execute limits
/// (`max_block_modifications`, `max_command_forks`,
/// `max_command_sequence_length`) are game rules, read from the source
/// world's [`gamerules::GameRules`] when a command runs, so `/gamerule`
/// changes apply at once.
#[derive(Default)]
pub struct State {
    pub storage: data::Storage,
    pub packs: super::packs::Packs,
}

/// `EntityAnchorArgument.Anchor.apply(source)`: eye height is added only
/// when the source has an entity.
pub fn anchor(src: &Source) -> [f64; 3] {
    if src.anchor_eyes && src.entity().is_some() {
        [src.pos[0], src.pos[1] + EYE_HEIGHT, src.pos[2]]
    } else {
        src.pos
    }
}

/// One `execute store` callback.
enum Store {
    Score {
        holders: Vec<HolderRef>,
        objective: Box<str>,
        result: bool,
    },
    BossBar {
        id: String,
        value: bool,
        result: bool,
    },
    Data {
        accessor: Accessor,
        path: Path,
        kind: &'static str,
        scale: f64,
        result: bool,
    },
}

/// A source stack and its result callbacks.
#[derive(Clone)]
struct Exec {
    src: Source,
    stores: Rc<Vec<Rc<Store>>>,
}

/// The path of a stage below its root, without the leading `execute`.
fn stage_names(level: &Level) -> Vec<&'static str> {
    let g = graph();
    let mut names: Vec<&'static str> = level
        .entries
        .iter()
        .map(|e| &*g.node(e.node).name)
        .collect();
    if level.root == ROOT && names.first() == Some(&"execute") {
        names.remove(0);
    }
    names
}

/// True for a stage that only redirects (`run`, aliases such as `tp`):
/// brigadier gives it no `RedirectModifier`.
fn passthrough(level: &Level, names: &[&str]) -> bool {
    let g = graph();
    let starts_execute = level.root != ROOT
        || level
            .entries
            .first()
            .is_some_and(|e| &*g.node(e.node).name == "execute");
    !starts_execute || names.first().is_none_or(|n| *n == "run")
}

/// Nodes with `fork` in `ExecuteCommand.register`.
fn forks(names: &[&str]) -> bool {
    match names.first().copied() {
        Some("as" | "at" | "on" | "if" | "unless") => true,
        Some("positioned" | "rotated") => names.get(1) == Some(&"as"),
        Some("facing") => names.get(1) == Some(&"entity"),
        _ => false,
    }
}

/// Runs a parsed chain: `BuildContexts.execute` over the modifier stages,
/// then the executed command once per remaining source.
pub fn run_chain(
    svc: &crate::Service,
    src: &Source,
    input: &str,
    modifiers: &[&Level],
    last: &Level,
    out: &mut Output,
    deferred: &mut Vec<Deferred>,
) -> Option<i32> {
    let rules = gamerules::of(src.world.id);
    let fork_limit = rules.get(Rule::MaxCommandForks).max(0) as usize;
    let mut quota = rules.get(Rule::MaxCommandSequenceLength).max(1);
    let mut sources = vec![Exec {
        src: src.clone(),
        stores: Rc::new(Vec::new()),
    }];
    let mut forked = false;
    for stage in modifiers {
        let names = stage_names(stage);
        if passthrough(stage, &names) {
            continue;
        }
        if forks(&names) {
            forked = true;
        }
        quota -= 1;
        let mut next: Vec<Exec> = Vec::new();
        for s in &sources {
            let mut ctx = Ctx {
                svc,
                src: &s.src,
                input,
                level: stage,
                out: &mut *out,
                deferred: &mut *deferred,
            };
            match modify(&mut ctx, &names, s) {
                Ok(new) => {
                    if next.len() + new.len() >= fork_limit {
                        if !forked {
                            let e = CommandError::with_args(
                                "command.forkLimit",
                                vec![(fork_limit as i32).into()],
                            );
                            out.failure(src, *e.message);
                        }
                        return None;
                    }
                    next.extend(new);
                }
                Err(e) => {
                    if !forked {
                        ctx.failure(*e.message);
                        return None;
                    }
                }
            }
        }
        sources = next;
    }
    let h: Handler = handler_for(last);
    let mut total = 0i32;
    for s in sources {
        if quota <= 0 {
            break;
        }
        quota -= 1;
        let mut ctx = Ctx {
            svc,
            src: &s.src,
            input,
            level: last,
            out: &mut *out,
            deferred: &mut *deferred,
        };
        match h(&mut ctx) {
            Ok(v) => {
                fire(&mut ctx, &s.stores, true, v);
                total = total.wrapping_add(if forked { 1 } else { v });
            }
            Err(e) => {
                fire(&mut ctx, &s.stores, false, 0);
                if !forked {
                    ctx.failure(*e.message);
                }
            }
        }
    }
    Some(total)
}

/// Calls the store callbacks of a finished command.
fn fire(ctx: &mut Ctx<'_>, stores: &[Rc<Store>], success: bool, result: i32) {
    for s in stores {
        let pick = |r: bool| if r { result } else { i32::from(success) };
        match &**s {
            Store::Score {
                holders,
                objective,
                result: r,
            } => store_scores(ctx, holders, objective, pick(*r)),
            Store::BossBar {
                id,
                value,
                result: r,
            } => store_bossbar(ctx, id, *value, pick(*r)),
            Store::Data {
                accessor,
                path,
                kind,
                scale,
                result: r,
            } => {
                let v = f64::from(pick(*r)) * scale;
                let tag = match *kind {
                    "int" => Tag::Int(v as i32),
                    "float" => Tag::Float(v as f32),
                    "short" => Tag::Short(v as i32 as i16),
                    "long" => Tag::Long(v as i64),
                    "double" => Tag::Double(v),
                    _ => Tag::Byte(v as i32 as i8),
                };
                // `storeData` swallows a `CommandSyntaxException`.
                let mut data = accessor.get_data(ctx);
                if path.set(&mut data, &tag).is_ok() {
                    let _ = accessor.set_data(ctx, data);
                }
            }
        }
    }
}

fn with(s: &Exec, src: Source) -> Exec {
    Exec {
        src,
        stores: Rc::clone(&s.stores),
    }
}

/// `CommandSourceStack.withEntity`: the executor changes, the feedback
/// source stays.
fn with_entity(src: &Source, t: &super::ops::Target) -> Source {
    let mut n = src.clone();
    n.caller = Some(src.feedback().clone());
    n.origin = Origin::Player {
        entity: t.entity,
        uuid: t.uuid,
        name: t.name.clone(),
    };
    n
}

fn targets(ctx: &Ctx<'_>, name: &str) -> Vec<super::ops::Target> {
    match ctx.arg(name) {
        Some(Value::Selector(sel)) => select(ctx, sel),
        _ => Vec::new(),
    }
}

/// `CommandSourceStack.facing(Vec3)` from the anchored position.
fn facing(src: &Source, to: [f64; 3]) -> [f32; 2] {
    let from = anchor(src);
    let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let h = (d[0] * d[0] + d[2] * d[2]).sqrt();
    let pitch = wrap(-(d[1].atan2(h).to_degrees()) as f32);
    let yaw = wrap((d[2].atan2(d[0]).to_degrees()) as f32 - 90.0);
    [yaw, pitch]
}

/// `Mth.wrapDegrees(float)`.
fn wrap(v: f32) -> f32 {
    let mut w = v % 360.0;
    if w >= 180.0 {
        w -= 360.0;
    }
    if w < -180.0 {
        w += 360.0;
    }
    w
}

/// Applies one modifier stage to one source.
fn modify(ctx: &mut Ctx<'_>, names: &[&str], s: &Exec) -> R<Vec<Exec>> {
    let src = ctx.src;
    match names.first().copied().unwrap_or("") {
        "as" => Ok(targets(ctx, "targets")
            .iter()
            .map(|t| with(s, with_entity(src, t)))
            .collect()),
        "at" => Ok(targets(ctx, "targets")
            .iter()
            .map(|t| {
                let mut n = src.clone();
                n.pos = t.cell.pos();
                n.rot = t.cell.rot();
                if let Ok(h) = ctx
                    .svc
                    .worlds
                    .handle(smolmc_world::WorldId(t.cell.world.load(Relaxed)))
                {
                    n.world = h;
                }
                n.dimension = 0;
                with(s, n)
            })
            .collect()),
        "positioned" => match names.get(1).copied() {
            Some("as") => Ok(targets(ctx, "targets")
                .iter()
                .map(|t| {
                    let mut n = src.clone();
                    n.pos = t.cell.pos();
                    with(s, n)
                })
                .collect()),
            Some("over") => {
                let level = super::blocks::chunks(ctx)?;
                let (x, z) = (src.pos[0].floor() as i32, src.pos[2].floor() as i32);
                if !level.has([x, 0, z]) {
                    return Err(CommandError::new("argument.pos.unloaded"));
                }
                let kind = ctx.str("heightmap").unwrap_or("world_surface");
                let y = super::blocks::surface(ctx, x, z, kind)?;
                let mut n = src.clone();
                n.pos[1] = f64::from(y);
                Ok(vec![with(s, n)])
            }
            _ => {
                let mut n = src.clone();
                n.pos = ctx.position("pos").unwrap_or(src.pos);
                n.anchor_eyes = false;
                Ok(vec![with(s, n)])
            }
        },
        "rotated" => match names.get(1).copied() {
            Some("as") => Ok(targets(ctx, "targets")
                .iter()
                .map(|t| {
                    let mut n = src.clone();
                    n.rot = t.cell.rot();
                    with(s, n)
                })
                .collect()),
            _ => {
                let mut n = src.clone();
                if let Some(Value::Coords(Coords::World(c))) = ctx.arg("rot") {
                    // `WorldCoordinates.getRotation`: x = pitch, y = yaw.
                    let get = |v: super::args::Coord, base: f32| {
                        if v.relative {
                            f64::from(base) + v.value
                        } else {
                            v.value
                        }
                    };
                    n.rot = [get(c[1], src.rot[0]) as f32, get(c[0], src.rot[1]) as f32];
                }
                Ok(vec![with(s, n)])
            }
        },
        "facing" => match names.get(1).copied() {
            Some("entity") => {
                let eyes = ctx.str("anchor") == Some("eyes");
                Ok(targets(ctx, "targets")
                    .iter()
                    .map(|t| {
                        let mut p = t.cell.pos();
                        if eyes {
                            p[1] += EYE_HEIGHT;
                        }
                        let mut n = src.clone();
                        n.rot = facing(src, p);
                        with(s, n)
                    })
                    .collect())
            }
            _ => {
                let to = ctx.position("pos").unwrap_or(src.pos);
                let mut n = src.clone();
                n.rot = facing(src, to);
                Ok(vec![with(s, n)])
            }
        },
        "align" => {
            let axes = ctx.raw("axes").unwrap_or("");
            let mut n = src.clone();
            for (i, a) in ['x', 'y', 'z'].into_iter().enumerate() {
                if axes.contains(a) {
                    n.pos[i] = n.pos[i].floor();
                }
            }
            Ok(vec![with(s, n)])
        }
        "anchored" => {
            let mut n = src.clone();
            n.anchor_eyes = ctx.str("anchor") == Some("eyes");
            Ok(vec![with(s, n)])
        }
        "in" => {
            let id = ctx.str("dimension").unwrap_or("");
            let Some(d) = dimension_index(id) else {
                return Err(CommandError::with_args(
                    "argument.dimension.invalid",
                    vec![Arg::Str(id.to_owned().into())],
                ));
            };
            let mut n = src.clone();
            n.dimension = d;
            // `ExecuteCommand.java` `in` → `source.withLevel(dim)`: the
            // command source's level becomes the target dimension's world,
            // so block/env/tp handlers below act on it. LIMIT: the vanilla
            // position teleport-scale (`coordinate_scale`) is not applied.
            if let Some(world) = ctx.svc.dimension_world(d) {
                n.world = world;
            }
            Ok(vec![with(s, n)])
        }
        "store" => {
            let store = store(ctx, names)?;
            let mut stores = (*s.stores).clone();
            stores.push(Rc::new(store));
            Ok(vec![Exec {
                src: src.clone(),
                stores: Rc::new(stores),
            }])
        }
        "if" | "unless" => {
            let expected = names[0] == "if";
            let pass = match condition(ctx, names)? {
                Cond::Bool(b) => b,
                Cond::Count(n) => n > 0,
                Cond::Region(r) => r.is_some(),
            };
            Ok(if pass == expected {
                vec![s.clone()]
            } else {
                Vec::new()
            })
        }
        // `on <relation>`: players have no owner, leasher, vehicle,
        // controller, origin or passengers SmolMC tracks.
        "on" => Ok(Vec::new()),
        // `summon` needs an entity handle SmolMC's world task does not
        // return to commands.
        _ => Err(CommandError::new("command.failed")),
    }
}

/// `ScoreHolderArgument.getNamesWithDefaultWildcard` (`wildcard`: `*`
/// is every tracked holder) or `getName` (`*` is empty), resolved as
/// `/scoreboard` resolves holders.
fn score_holders(ctx: &Ctx<'_>, name: &str, wildcard: bool) -> R<Vec<HolderRef>> {
    let spec = score_cmds::holders(ctx, name)?;
    ctx.svc
        .commands
        .scores
        .read(|st| score_cmds::resolve(spec, st, wildcard))
}

/// `ScoreHolderArgument.getName`.
fn holder_name(ctx: &Ctx<'_>, name: &str) -> R<Arc<str>> {
    score_holders(ctx, name, false)?
        .into_iter()
        .next()
        .map(|h| h.name)
        .ok_or_else(|| CommandError::new("argument.scoreHolder.empty"))
}

/// `ObjectiveArgument.getObjective`.
fn objective(ctx: &Ctx<'_>, name: &str) -> R<Box<str>> {
    let o = ctx.str(name).unwrap_or("");
    if ctx
        .svc
        .commands
        .scores
        .read(|st| st.objective_id(o).is_some())
    {
        Ok(o.into())
    } else {
        Err(CommandError::with_args(
            "arguments.objective.notFound",
            vec![Arg::Str(o.to_owned().into())],
        ))
    }
}

/// `scoreboard.getPlayerScoreInfo(holder, objective)?.value()`.
fn score_value(ctx: &Ctx<'_>, holder: &str, objective: &str) -> Option<i32> {
    ctx.svc.commands.scores.read(|st| {
        st.objective_id(objective)
            .and_then(|o| st.score(holder, o))
            .map(|(v, _)| v)
    })
}

/// `ExecuteCommand.storeValue` for scores:
/// `getOrCreatePlayerScore(holder, objective).set(value)` per holder,
/// through the scoreboard's packet queue like `/scoreboard players set`.
/// A read-only objective's `set` fails (vanilla throws); the score
/// created by `getOrCreatePlayerScore` stays.
fn store_scores(ctx: &mut Ctx<'_>, holders: &[HolderRef], objective: &str, value: i32) {
    let board = Arc::clone(&ctx.svc.commands.scores);
    let mut inline = Vec::new();
    board.edit(ctx.src.uuid(), &mut inline, |st| {
        let Some(o) = st.objective_id(objective) else {
            return;
        };
        for h in holders {
            let display = score_cmds::holder_display(st, o, h);
            let mut a = st.access(&h.name, o, false);
            if !st.set(&mut a, value, display.as_deref()) {
                break;
            }
        }
    });
    ctx.out.to_source.append(&mut inline);
}

/// `ExecuteCommand.wrapStores`.
fn store(ctx: &Ctx<'_>, names: &[&str]) -> R<Store> {
    let result = names.get(1) == Some(&"result");
    match names.get(2).copied().unwrap_or("") {
        "score" => Ok(Store::Score {
            holders: score_holders(ctx, "targets", true)?,
            objective: objective(ctx, "objective")?,
            result,
        }),
        "bossbar" => {
            let id = ctx.str("id").unwrap_or("").to_owned();
            if !bossbar_exists(ctx, &id) {
                return Err(CommandError::with_args(
                    "commands.bossbar.unknown",
                    vec![Arg::Str(id.into())],
                ));
            }
            Ok(Store::BossBar {
                id,
                value: names.contains(&"value"),
                result,
            })
        }
        kind @ ("block" | "entity" | "storage") => {
            let accessor = data::access(ctx, kind, "target")?;
            let path = Path::parse(ctx.raw("path").unwrap_or(""))?;
            let ty = ["int", "float", "short", "long", "double", "byte"]
                .into_iter()
                .find(|t| names.contains(t))
                .unwrap_or("int");
            let scale = match ctx.arg("scale") {
                Some(Value::Double(v)) => *v,
                _ => 1.0,
            };
            Ok(Store::Data {
                accessor,
                path,
                kind: ty,
                scale,
                result,
            })
        }
        _ => Err(CommandError::new("command.failed")),
    }
}

/// A condition's value.
enum Cond {
    Bool(bool),
    /// `if entity` / `if data`: matches.
    Count(i32),
    /// `if blocks`: compared blocks when every one matched.
    Region(Option<i32>),
}

/// The selected player or console as a loot `this` entity type.
fn source_entity_type(src: &Source) -> Option<&'static str> {
    src.entity().map(|_| "minecraft:player")
}

/// A minimal `LootItemCondition` evaluator for `if predicate` over the
/// command loot context (`LootContextParamSets.COMMAND`: origin and the
/// optional `this` entity).
fn loot_condition(src: &Source, tag: &Tag) -> R<bool> {
    let ty = tag.get("type").and_then(Tag::as_str);
    let ty = ty.map(|t| super::args::normalize_identifier(t).unwrap_or_default());
    match ty.as_deref() {
        Some("minecraft:inverted") => {
            let term = tag
                .get("term")
                .ok_or_else(|| CommandError::new("command.failed"))?;
            Ok(!loot_condition(src, term)?)
        }
        Some(t @ ("minecraft:all_of" | "minecraft:any_of")) => {
            let Some(Tag::List(terms)) = tag.get("terms") else {
                return Err(CommandError::new("command.failed"));
            };
            let mut all = true;
            let mut any = false;
            for term in terms {
                let v = loot_condition(src, term)?;
                all &= v;
                any |= v;
            }
            Ok(if t == "minecraft:all_of" { all } else { any })
        }
        Some("minecraft:entity_properties") => {
            if tag.get("entity").and_then(Tag::as_str) != Some("this") {
                return Err(CommandError::new("command.failed"));
            }
            let Some(entity) = source_entity_type(src) else {
                return Ok(false);
            };
            let Some(Tag::Compound(pred)) = tag.get("predicate") else {
                return Ok(true);
            };
            for (k, v) in pred {
                match super::args::normalize_identifier(k).as_deref() {
                    Some("minecraft:type" | "minecraft:entity_type") => {
                        let want = v.as_str().unwrap_or("");
                        let ok = match want.strip_prefix('#') {
                            // `#minecraft:...` entity type tags: players are
                            // in none SmolMC models.
                            Some(_) => false,
                            None => {
                                super::args::normalize_identifier(want).as_deref() == Some(entity)
                            }
                        };
                        if !ok {
                            return Ok(false);
                        }
                    }
                    _ => return Err(CommandError::new("command.failed")),
                }
            }
            Ok(true)
        }
        _ => Err(CommandError::new("command.failed")),
    }
}

/// Evaluates the condition of an `if`/`unless` stage.
fn condition(ctx: &mut Ctx<'_>, names: &[&str]) -> R<Cond> {
    match names.get(1).copied().unwrap_or("") {
        "block" => {
            let pos = super::blocks::loaded_pos(ctx, "pos")?;
            let p = super::blocks::Predicate::parse(ctx.str("block").unwrap_or(""))?;
            Ok(Cond::Bool(p.test(super::blocks::read_one(ctx, pos)?)))
        }
        "blocks" => Ok(Cond::Region(super::blocks::compare_regions(
            ctx,
            names.contains(&"masked"),
        )?)),
        "entity" => Ok(Cond::Count(targets(ctx, "entities").len() as i32)),
        "loaded" => {
            let pos = super::blocks::block_pos(ctx, "pos")
                .ok_or_else(|| CommandError::new("command.failed"))?;
            Ok(Cond::Bool(super::blocks::chunks(ctx)?.has(pos)))
        }
        "dimension" => {
            let id = ctx.str("dimension").unwrap_or("");
            match dimension_index(id) {
                Some(d) => Ok(Cond::Bool(d == ctx.src.dimension)),
                None => Err(CommandError::with_args(
                    "argument.dimension.invalid",
                    vec![Arg::Str(id.to_owned().into())],
                )),
            }
        }
        "score" => {
            let target = holder_name(ctx, "target")?;
            let tobj = objective(ctx, "targetObjective")?;
            if names.contains(&"matches") {
                let Some(Value::IntRange(lo, hi)) = ctx.arg("range") else {
                    return Err(CommandError::new("command.failed"));
                };
                let (lo, hi) = (*lo, *hi);
                return Ok(Cond::Bool(score_value(ctx, &target, &tobj).is_some_and(
                    |v| {
                        let v = i64::from(v);
                        lo.is_none_or(|l| v >= l) && hi.is_none_or(|h| v <= h)
                    },
                )));
            }
            let source = holder_name(ctx, "source")?;
            let sobj = objective(ctx, "sourceObjective")?;
            let (a, b) = (
                score_value(ctx, &target, &tobj),
                score_value(ctx, &source, &sobj),
            );
            let op = ["<=", ">=", "=", "<", ">"]
                .into_iter()
                .find(|o| names.contains(o))
                .unwrap_or("=");
            Ok(Cond::Bool(match (a, b) {
                (Some(a), Some(b)) => match op {
                    "<" => a < b,
                    "<=" => a <= b,
                    ">" => a > b,
                    ">=" => a >= b,
                    _ => a == b,
                },
                _ => false,
            }))
        }
        "predicate" => match ctx.arg("predicate") {
            Some(Value::Nbt(tag)) => Ok(Cond::Bool(loot_condition(ctx.src, tag)?)),
            Some(Value::Id(id)) => Err(CommandError::with_args(
                "argument.resource_or_id.no_such_element",
                vec![
                    Arg::Str(id.clone().into()),
                    Arg::Str("minecraft:predicate".into()),
                ],
            )),
            _ => Err(CommandError::new("command.failed")),
        },
        "function" => Err(super::packs::missing_function(ctx, "name")),
        "data" => {
            let kind = names.get(2).copied().unwrap_or("storage");
            let accessor = data::access(ctx, kind, "source")?;
            let path = Path::parse(ctx.raw("path").unwrap_or(""))?;
            let tag = accessor.get_data(ctx);
            Ok(Cond::Count(path.count(&tag) as i32))
        }
        // `biome`, `items`, `slots`, `stopwatch`: state SmolMC does not
        // expose to commands.
        _ => Err(CommandError::new("command.failed")),
    }
}

/// The executed `execute if|unless ...` command
/// (`addConditional`, `createNumericConditionalHandler`,
/// `checkIfRegions`/`checkUnlessRegions`).
pub fn conditional(ctx: &mut Ctx<'_>) -> R<i32> {
    let names = stage_names(ctx.level);
    let expected = match names.first().copied() {
        Some("if") => true,
        Some("unless") => false,
        _ => return super::handlers::unsupported(ctx),
    };
    let pass = || Component::key("commands.execute.conditional.pass");
    let fail = || CommandError::new("commands.execute.conditional.fail");
    match condition(ctx, &names)? {
        Cond::Bool(b) => {
            if b == expected {
                ctx.success(pass(), false);
                Ok(1)
            } else {
                Err(fail())
            }
        }
        Cond::Count(n) | Cond::Region(Some(n)) if expected => {
            if n > 0 || matches!(names.get(1), Some(&"blocks")) {
                ctx.success(
                    tr("commands.execute.conditional.pass_count", vec![n.into()]),
                    false,
                );
                Ok(n)
            } else {
                Err(fail())
            }
        }
        Cond::Region(None) if expected => Err(fail()),
        Cond::Count(n) | Cond::Region(Some(n)) => {
            if n == 0 && !matches!(names.get(1), Some(&"blocks")) {
                ctx.success(pass(), false);
                Ok(1)
            } else {
                Err(CommandError::with_args(
                    "commands.execute.conditional.fail_count",
                    vec![n.into()],
                ))
            }
        }
        Cond::Region(None) => {
            ctx.success(pass(), false);
            Ok(1)
        }
    }
}
