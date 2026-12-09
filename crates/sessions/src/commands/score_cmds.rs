//! `/scoreboard`, `/trigger`, `/team` and `/tag` over the server
//! scoreboard ([`super::scoreboard`]).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! `server/commands/ScoreboardCommand.java`, `TriggerCommand.java`,
//! `TeamCommand.java`, `TagCommand.java`, and
//! `server/commands/CommandResponseTracker.java` for the single/multiple
//! feedback choice (`track(element, value)`; `NON_ZERO` by default, `ANY`
//! for add/remove/operation), `commands/arguments/ScoreHolderArgument.java`
//! (holder resolution, `*` wildcard), `ObjectiveArgument.java`
//! (`arguments.objective.notFound`/`readonly`), `TeamArgument.java`
//! (`team.notFound`), `OperationArgument.java`, `util/Mth.java`
//! (`floorDiv`, `positiveModulo` = `Math.floorMod`),
//! `network/chat/ComponentUtils.java` (`formatList`).
use super::args::{ScoreHolder, Value};
use super::handlers::select;
use super::scoreboard::{
    COLORS, Criteria, HolderRef, NumFormat, SLOTS, State, literal_nbt, normalize_component,
    team_color_id,
};
use super::tree::{Kind, ROOT, graph};
use super::{CommandError, Ctx, tr};
use smolmc_protocol_777::text::{Arg, Color, Component};
use std::sync::Arc;

type R = Result<i32, CommandError>;

/// Literal names on the executed path below the root literal.
fn lits(ctx: &Ctx<'_>) -> Vec<&'static str> {
    let g = graph();
    let skip = usize::from(ctx.level.root == ROOT);
    ctx.level
        .entries
        .iter()
        .skip(skip)
        .filter(|e| g.node(e.node).kind == Kind::Literal)
        .map(|e| &*g.node(e.node).name)
        .collect()
}

/// Runs `f` under the scoreboard lock; packets for the source go into its
/// reply ahead of the feedback, everyone else's into their queues.
fn edit<T>(
    ctx: &mut Ctx<'_>,
    f: impl FnOnce(&mut State) -> Result<T, CommandError>,
) -> Result<T, CommandError> {
    let board = Arc::clone(&ctx.svc.commands.scores);
    let mut inline = Vec::new();
    let r = board.edit(ctx.src.uuid(), &mut inline, f);
    ctx.out.to_source.append(&mut inline);
    r
}

/// `CommandResponseTracker`.
#[derive(Default)]
struct Tracker {
    total: i32,
    count: i32,
    only: Option<usize>,
    nonzero: i32,
    only_nonzero: Option<usize>,
}

impl Tracker {
    fn track(&mut self, i: usize, value: i32) {
        self.total = self.total.wrapping_add(value);
        self.count += 1;
        self.only = (self.count == 1).then_some(i);
        if value != 0 {
            self.nonzero += 1;
            self.only_nonzero = (self.nonzero == 1).then_some(i);
        }
    }
    /// (single element, element count) for `ANY` or `NON_ZERO`.
    fn pick(&self, any: bool) -> (Option<usize>, i32) {
        if any {
            (self.only, self.count)
        } else {
            (self.only_nonzero, self.nonzero)
        }
    }
}

/// `ComponentUtils.formatList` with the gray ", " separator.
fn format_list(items: Vec<Component>) -> Component {
    let n = items.len();
    let mut it = items.into_iter();
    match n {
        0 => Component::empty(),
        1 => it.next().unwrap(),
        _ => {
            let mut c = Component::empty();
            for (i, item) in it.enumerate() {
                if i > 0 {
                    c.push(Component::literal(", ").color(Color::Gray));
                }
                c.push(item);
            }
            c
        }
    }
}

/// `ComponentUtils.formatList(Collection<String>)`: sorted, green.
fn format_names(mut names: Vec<String>) -> Component {
    names.sort();
    format_list(
        names
            .into_iter()
            .map(|n| Component::literal(n).color(Color::Green))
            .collect(),
    )
}

fn not_found(name: &str) -> CommandError {
    CommandError::with_args("arguments.objective.notFound", vec![name.to_owned().into()])
}

/// A score holder argument resolved outside the scoreboard lock
/// (selectors read the operator directory and the scoreboard).
pub(super) enum Holders {
    List(Vec<HolderRef>),
    Wildcard,
}

/// `ScoreHolderArgument.parse` results: selectors, `*`, `#name`, a UUID
/// of an online player, an online player's name (case-insensitive,
/// `PlayerList.getPlayerByName`), else the name itself.
pub(super) fn holders(ctx: &Ctx<'_>, arg: &str) -> Result<Holders, CommandError> {
    let ops = &ctx.svc.commands.ops;
    Ok(match ctx.arg(arg) {
        Some(Value::ScoreHolder(ScoreHolder::Selector(sel))) => {
            let found = select(ctx, sel);
            if found.is_empty() {
                return Err(CommandError::new("argument.entity.notfound.entity"));
            }
            Holders::List(
                found
                    .into_iter()
                    .map(|t| HolderRef {
                        name: t.name,
                        player: Some(t.uuid),
                    })
                    .collect(),
            )
        }
        Some(Value::ScoreHolder(ScoreHolder::Star)) => Holders::Wildcard,
        Some(Value::ScoreHolder(ScoreHolder::Name(text))) => {
            let player = if text.starts_with('#') {
                None
            } else if let Some(uuid) = super::selector::parse_uuid(text) {
                ops.online().into_iter().find(|t| t.uuid == uuid)
            } else {
                ops.online_by_name(text)
            };
            Holders::List(vec![match player {
                Some(t) => HolderRef {
                    name: t.name,
                    player: Some(t.uuid),
                },
                None => HolderRef::name_only(text),
            }])
        }
        _ => return Err(CommandError::new("argument.scoreHolder.empty")),
    })
}

/// `getNamesWithDefaultWildcard` (`wildcard`) or `getName(s)` (no
/// wildcard holders: `*` is empty).
pub(super) fn resolve(
    h: Holders,
    st: &State,
    wildcard: bool,
) -> Result<Vec<HolderRef>, CommandError> {
    match h {
        Holders::List(v) => Ok(v),
        Holders::Wildcard => {
            let all = if wildcard {
                st.tracked_holders()
            } else {
                Vec::new()
            };
            if all.is_empty() {
                return Err(CommandError::new("argument.scoreHolder.empty"));
            }
            Ok(all
                .into_iter()
                .map(|name| HolderRef { name, player: None })
                .collect())
        }
    }
}

fn component_arg(ctx: &Ctx<'_>, arg: &str) -> Option<Box<[u8]>> {
    match ctx.arg(arg) {
        Some(Value::Component(raw)) => Some(normalize_component(raw)),
        _ => None,
    }
}

/// `addNumberFormats`: `blank`, `fixed <contents>`, `styled <style>`, or
/// none (null).
fn number_format(ctx: &Ctx<'_>, path: &[&str]) -> Result<Option<NumFormat>, CommandError> {
    let last = path.last().copied().unwrap_or("");
    Ok(match last {
        "blank" => Some(NumFormat::Blank),
        "fixed" => Some(NumFormat::Fixed(
            component_arg(ctx, "contents").unwrap_or_else(|| literal_nbt("")),
        )),
        "styled" => match ctx.arg("style") {
            Some(Value::Nbt(tag @ super::snbt::Tag::Compound(_))) => {
                Some(NumFormat::Styled(tag.encode().into()))
            }
            _ => {
                return Err(CommandError::with_args(
                    "argument.style.invalid",
                    vec!["Not a compound".into()],
                ));
            }
        },
        _ => None,
    })
}

pub(super) fn holder_display(st: &State, o: u32, h: &HolderRef) -> Option<Box<[u8]>> {
    if st.objective(o).auto_update {
        st.holder_display(h)
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// /scoreboard
// ---------------------------------------------------------------------------

/// `ScoreboardCommand`.
pub fn scoreboard(ctx: &mut Ctx<'_>) -> R {
    let path = lits(ctx);
    match (path.first().copied(), path.get(1).copied()) {
        (Some("objectives"), Some("list")) => list_objectives(ctx),
        (Some("objectives"), Some("add")) => add_objective(ctx),
        (Some("objectives"), Some("modify")) => modify_objective(ctx, &path),
        (Some("objectives"), Some("remove")) => remove_objective(ctx),
        (Some("objectives"), Some("setdisplay")) => set_display(ctx),
        (Some("players"), Some("list")) => list_players(ctx),
        (Some("players"), Some("get")) => get_score(ctx),
        (Some("players"), Some(op @ ("set" | "add" | "remove"))) => change_scores(ctx, op),
        (Some("players"), Some("reset")) => reset_scores(ctx),
        (Some("players"), Some("enable")) => enable_trigger(ctx),
        (Some("players"), Some("display")) => score_display(ctx, &path),
        (Some("players"), Some("operation")) => operation(ctx),
        _ => super::handlers::unsupported(ctx),
    }
}

/// `listObjectives`.
fn list_objectives(ctx: &mut Ctx<'_>) -> R {
    let (n, names) = ctx.svc.commands.scores.read(|st| {
        let ids = st.objective_ids();
        (
            ids.len() as i32,
            ids.iter()
                .map(|&o| st.objective_formatted(o))
                .collect::<Vec<_>>(),
        )
    });
    let msg = if n == 0 {
        tr("commands.scoreboard.objectives.list.empty", vec![])
    } else {
        tr(
            "commands.scoreboard.objectives.list.success",
            vec![n.into(), format_list(names).into()],
        )
    };
    ctx.success(msg, false);
    Ok(n)
}

/// `addObjective`.
fn add_objective(ctx: &mut Ctx<'_>) -> R {
    let name = ctx.str("objective").unwrap_or("").to_owned();
    let criteria = ctx
        .str("criteria")
        .and_then(Criteria::parse)
        .unwrap_or(Criteria::Dummy);
    let display = component_arg(ctx, "displayName").unwrap_or_else(|| literal_nbt(&name));
    let (n, msg) = edit(ctx, |st| {
        if st.objective_id(&name).is_some() {
            return Err(CommandError::new(
                "commands.scoreboard.objectives.add.duplicate",
            ));
        }
        let o = st.add_objective(&name, criteria, display, criteria.default_render());
        Ok((
            st.objective_count() as i32,
            tr(
                "commands.scoreboard.objectives.add.success",
                vec![st.objective_formatted(o).into()],
            ),
        ))
    })?;
    ctx.success(msg, true);
    Ok(n)
}

/// `setDisplayName`, `setRenderType`, `setDisplayAutoUpdate`,
/// `setObjectiveFormat`.
fn modify_objective(ctx: &mut Ctx<'_>, path: &[&'static str]) -> R {
    let what = path.get(2).copied().unwrap_or("");
    let display = component_arg(ctx, "displayName");
    let auto = ctx.bool("value");
    let format = if what == "numberformat" {
        number_format(ctx, path)?
    } else {
        None
    };
    let render = match path.get(3).copied() {
        Some("hearts") => 1u8,
        _ => 0,
    };
    let name_of = |st: &State, o: u32| -> Arg { st.objective(o).name.to_string().into() };
    let msg = {
        let obj_name = ctx.str("objective").unwrap_or("").to_owned();
        edit(ctx, |st| {
            let o = st
                .objective_id(&obj_name)
                .ok_or_else(|| not_found(&obj_name))?;
            Ok(match what {
                "displayname" => {
                    let d = display.unwrap_or_else(|| literal_nbt(""));
                    if st.objective(o).display == d {
                        None
                    } else {
                        st.set_objective_display(o, d);
                        Some(tr(
                            "commands.scoreboard.objectives.modify.displayname",
                            vec![name_of(st, o), st.objective_formatted(o).into()],
                        ))
                    }
                }
                "rendertype" => {
                    if st.objective(o).render == render {
                        None
                    } else {
                        st.set_render(o, render);
                        Some(tr(
                            "commands.scoreboard.objectives.modify.rendertype",
                            vec![st.objective_formatted(o).into()],
                        ))
                    }
                }
                "displayautoupdate" => {
                    let v = auto.unwrap_or(false);
                    if st.objective(o).auto_update == v {
                        None
                    } else {
                        st.set_auto_update(o, v);
                        Some(tr(
                            if v {
                                "commands.scoreboard.objectives.modify.displayAutoUpdate.enable"
                            } else {
                                "commands.scoreboard.objectives.modify.displayAutoUpdate.disable"
                            },
                            vec![name_of(st, o), st.objective_formatted(o).into()],
                        ))
                    }
                }
                _ => {
                    let set = format.is_some();
                    st.set_objective_format(o, format);
                    Some(tr(
                        if set {
                            "commands.scoreboard.objectives.modify.objectiveFormat.set"
                        } else {
                            "commands.scoreboard.objectives.modify.objectiveFormat.clear"
                        },
                        vec![name_of(st, o)],
                    ))
                }
            })
        })?
    };
    if let Some(msg) = msg {
        ctx.success(msg, true);
    }
    Ok(0)
}

/// `removeObjective`.
fn remove_objective(ctx: &mut Ctx<'_>) -> R {
    let name = ctx.str("objective").unwrap_or("").to_owned();
    let (n, msg) = edit(ctx, |st| {
        let o = st.objective_id(&name).ok_or_else(|| not_found(&name))?;
        let shown = st.objective_formatted(o);
        st.remove_objective(o);
        Ok((
            st.objective_count() as i32,
            tr(
                "commands.scoreboard.objectives.remove.success",
                vec![shown.into()],
            ),
        ))
    })?;
    ctx.success(msg, true);
    Ok(n)
}

/// `setDisplaySlot` / `clearDisplaySlot`.
fn set_display(ctx: &mut Ctx<'_>) -> R {
    let slot_name = ctx.str("slot").unwrap_or("");
    let Some(slot) = SLOTS.iter().position(|s| *s == slot_name) else {
        return Err(CommandError::with_args(
            "argument.scoreboardDisplaySlot.invalid",
            vec![slot_name.to_owned().into()],
        ));
    };
    let obj_name = ctx.str("objective").map(str::to_owned);
    let msg = edit(ctx, |st| match &obj_name {
        Some(name) => {
            let o = st.objective_id(name).ok_or_else(|| not_found(name))?;
            if st.display_slot(slot) == Some(o) {
                return Err(CommandError::new(
                    "commands.scoreboard.objectives.display.alreadySet",
                ));
            }
            st.set_display(slot, Some(o));
            Ok(tr(
                "commands.scoreboard.objectives.display.set",
                vec![SLOTS[slot].into(), st.objective_display(o).into()],
            ))
        }
        None => {
            if st.display_slot(slot).is_none() {
                return Err(CommandError::new(
                    "commands.scoreboard.objectives.display.alreadyEmpty",
                ));
            }
            st.set_display(slot, None);
            Ok(tr(
                "commands.scoreboard.objectives.display.cleared",
                vec![SLOTS[slot].into()],
            ))
        }
    })?;
    ctx.success(msg, true);
    Ok(0)
}

/// `listTrackedPlayers` / `listTrackedPlayerScores`.
fn list_players(ctx: &mut Ctx<'_>) -> R {
    if ctx.arg("target").is_none() {
        let names = ctx.svc.commands.scores.read(|st| st.tracked_holders());
        let n = names.len() as i32;
        let msg = if n == 0 {
            tr("commands.scoreboard.players.list.empty", vec![])
        } else {
            let list = format_list(
                names
                    .iter()
                    .map(|n| Component::literal(n.to_string()))
                    .collect(),
            );
            tr(
                "commands.scoreboard.players.list.success",
                vec![n.into(), list.into()],
            )
        };
        ctx.success(msg, false);
        return Ok(n);
    }
    let spec = holders(ctx, "target")?;
    let lines = ctx.svc.commands.scores.read(|st| {
        let h = resolve(spec, st, false)?.swap_remove(0);
        let who = st.feedback_name(&h);
        let scores = st.holder_scores(&h.name);
        let mut lines = Vec::with_capacity(scores.len() + 1);
        if scores.is_empty() {
            lines.push(tr(
                "commands.scoreboard.players.list.entity.empty",
                vec![who.into()],
            ));
        } else {
            lines.push(tr(
                "commands.scoreboard.players.list.entity.success",
                vec![who.into(), (scores.len() as i32).into()],
            ));
            for (o, v) in &scores {
                lines.push(tr(
                    "commands.scoreboard.players.list.entity.entry",
                    vec![st.objective_formatted(*o).into(), (*v).into()],
                ));
            }
        }
        Ok::<_, CommandError>((scores.len() as i32, lines))
    })?;
    let (n, lines) = lines;
    for l in lines {
        ctx.success(l, false);
    }
    Ok(n)
}

/// `getScore`.
fn get_score(ctx: &mut Ctx<'_>) -> R {
    let spec = holders(ctx, "target")?;
    let name = ctx.str("objective").unwrap_or("").to_owned();
    let (v, msg) = ctx.svc.commands.scores.read(|st| {
        let h = resolve(spec, st, false)?.swap_remove(0);
        let o = st.objective_id(&name).ok_or_else(|| not_found(&name))?;
        match st.score(&h.name, o) {
            None => Err(CommandError::with_args(
                "commands.scoreboard.players.get.null",
                vec![name.clone().into(), st.feedback_name(&h).into()],
            )),
            Some((v, _)) => Ok((
                v,
                tr(
                    "commands.scoreboard.players.get.success",
                    vec![
                        st.feedback_name(&h).into(),
                        v.into(),
                        st.objective_formatted(o).into(),
                    ],
                ),
            )),
        }
    })?;
    ctx.success(msg, false);
    Ok(v)
}

/// `setScore` / `addScore` / `removeScore`.
fn change_scores(ctx: &mut Ctx<'_>, op: &'static str) -> R {
    let spec = holders(ctx, "targets")?;
    let value = ctx.int("score").unwrap_or(0);
    let obj = ctx.str("objective").unwrap_or("").to_owned();
    let (total, msg) = edit(ctx, |st| {
        let targets = resolve(spec, st, true)?;
        let o = st.objective_id(&obj).ok_or_else(|| not_found(&obj))?;
        if st.objective(o).criteria.read_only() {
            return Err(CommandError::with_args(
                "arguments.objective.readonly",
                vec![obj.clone().into()],
            ));
        }
        let mut t = Tracker::default();
        for (i, h) in targets.iter().enumerate() {
            let display = holder_display(st, o, h);
            let mut a = st.access(&h.name, o, false);
            let v = match op {
                "set" => value,
                "add" => st.get(&a).wrapping_add(value),
                _ => st.get(&a).wrapping_sub(value),
            };
            st.set(&mut a, v, display.as_deref());
            t.track(i, if op == "set" { value } else { st.get(&a) });
        }
        let shown = st.objective_formatted(o);
        let (single, n) = t.pick(op != "set");
        let msg = match (op, single) {
            ("set", Some(i)) => tr(
                "commands.scoreboard.players.set.success.single",
                vec![
                    shown.into(),
                    st.feedback_name(&targets[i]).into(),
                    value.into(),
                ],
            ),
            ("set", None) => tr(
                "commands.scoreboard.players.set.success.multiple",
                vec![shown.into(), n.into(), value.into()],
            ),
            (_, Some(i)) => tr(
                if op == "add" {
                    "commands.scoreboard.players.add.success.single"
                } else {
                    "commands.scoreboard.players.remove.success.single"
                },
                vec![
                    value.into(),
                    shown.into(),
                    st.feedback_name(&targets[i]).into(),
                    t.total.into(),
                ],
            ),
            (_, None) => tr(
                if op == "add" {
                    "commands.scoreboard.players.add.success.multiple"
                } else {
                    "commands.scoreboard.players.remove.success.multiple"
                },
                vec![value.into(), shown.into(), n.into()],
            ),
        };
        Ok((t.total, msg))
    })?;
    ctx.success(msg, true);
    Ok(total)
}

/// `resetScores` / `resetScore`.
fn reset_scores(ctx: &mut Ctx<'_>) -> R {
    let spec = holders(ctx, "targets")?;
    let obj = ctx.str("objective").map(str::to_owned);
    let (total, msg) = edit(ctx, |st| {
        let targets = resolve(spec, st, true)?;
        let o = match &obj {
            Some(name) => Some(st.objective_id(name).ok_or_else(|| not_found(name))?),
            None => None,
        };
        let mut t = Tracker::default();
        for (i, h) in targets.iter().enumerate() {
            match o {
                Some(o) => st.reset_one(&h.name, o),
                None => st.reset_all(&h.name),
            }
            t.track(i, 1);
        }
        let (single, n) = t.pick(false);
        let msg = match (o, single) {
            (None, Some(i)) => tr(
                "commands.scoreboard.players.reset.all.single",
                vec![st.feedback_name(&targets[i]).into()],
            ),
            (None, None) => tr(
                "commands.scoreboard.players.reset.all.multiple",
                vec![n.into()],
            ),
            (Some(o), Some(i)) => tr(
                "commands.scoreboard.players.reset.specific.single",
                vec![
                    st.objective_formatted(o).into(),
                    st.feedback_name(&targets[i]).into(),
                ],
            ),
            (Some(o), None) => tr(
                "commands.scoreboard.players.reset.specific.multiple",
                vec![st.objective_formatted(o).into(), n.into()],
            ),
        };
        Ok((t.total, msg))
    })?;
    ctx.success(msg, true);
    Ok(total)
}

/// `enableTrigger`.
fn enable_trigger(ctx: &mut Ctx<'_>) -> R {
    let spec = holders(ctx, "targets")?;
    let obj = ctx.str("objective").unwrap_or("").to_owned();
    let (total, msg) = edit(ctx, |st| {
        let targets = resolve(spec, st, true)?;
        let o = st.objective_id(&obj).ok_or_else(|| not_found(&obj))?;
        if st.objective(o).criteria != Criteria::Trigger {
            return Err(CommandError::new(
                "commands.scoreboard.players.enable.invalid",
            ));
        }
        let mut t = Tracker::default();
        for (i, h) in targets.iter().enumerate() {
            let mut a = st.access(&h.name, o, false);
            if st.locked(&a) {
                st.set_locked(&mut a, false);
                t.track(i, 1);
            }
        }
        let (single, n) = t.pick(false);
        if n == 0 {
            return Err(CommandError::new(
                "commands.scoreboard.players.enable.failed",
            ));
        }
        let shown = st.objective_formatted(o);
        let msg = match single {
            Some(i) => tr(
                "commands.scoreboard.players.enable.success.single",
                vec![shown.into(), st.feedback_name(&targets[i]).into()],
            ),
            None => tr(
                "commands.scoreboard.players.enable.success.multiple",
                vec![shown.into(), n.into()],
            ),
        };
        Ok((t.total, msg))
    })?;
    ctx.success(msg, true);
    Ok(total)
}

/// `setScoreDisplay` / `setScoreNumberFormat`.
fn score_display(ctx: &mut Ctx<'_>, path: &[&'static str]) -> R {
    let numberformat = path.get(2).copied() == Some("numberformat");
    let spec = holders(ctx, "targets")?;
    let obj = ctx.str("objective").unwrap_or("").to_owned();
    let name = component_arg(ctx, "name");
    let format = if numberformat {
        number_format(ctx, path)?
    } else {
        None
    };
    let (total, msg) = edit(ctx, |st| {
        let targets = resolve(spec, st, true)?;
        let o = st.objective_id(&obj).ok_or_else(|| not_found(&obj))?;
        let mut t = Tracker::default();
        for (i, h) in targets.iter().enumerate() {
            let mut a = st.access(&h.name, o, false);
            if numberformat {
                st.set_score_format(&mut a, format.clone());
            } else {
                st.set_score_display(&mut a, name.clone());
            }
            t.track(i, 1);
        }
        let shown = st.objective_formatted(o);
        let (single, n) = t.pick(false);
        let who = single.map(|i| st.feedback_name(&targets[i]));
        let set = if numberformat {
            format.is_some()
        } else {
            name.is_some()
        };
        let msg = match (numberformat, set, who) {
            (false, true, Some(w)) => tr(
                "commands.scoreboard.players.display.name.set.success.single",
                vec![
                    Component::raw(name.clone().unwrap()).into(),
                    w.into(),
                    shown.into(),
                ],
            ),
            (false, true, None) => tr(
                "commands.scoreboard.players.display.name.set.success.multiple",
                vec![
                    Component::raw(name.clone().unwrap()).into(),
                    n.into(),
                    shown.into(),
                ],
            ),
            (nf, set, Some(w)) => tr(
                match (nf, set) {
                    (false, _) => "commands.scoreboard.players.display.name.clear.success.single",
                    (true, true) => {
                        "commands.scoreboard.players.display.numberFormat.set.success.single"
                    }
                    (true, false) => {
                        "commands.scoreboard.players.display.numberFormat.clear.success.single"
                    }
                },
                vec![w.into(), shown.into()],
            ),
            (nf, set, None) => tr(
                match (nf, set) {
                    (false, _) => "commands.scoreboard.players.display.name.clear.success.multiple",
                    (true, true) => {
                        "commands.scoreboard.players.display.numberFormat.set.success.multiple"
                    }
                    (true, false) => {
                        "commands.scoreboard.players.display.numberFormat.clear.success.multiple"
                    }
                },
                vec![n.into(), shown.into()],
            ),
        };
        Ok((t.total, msg))
    })?;
    ctx.success(msg, true);
    Ok(total)
}

/// `Mth.floorDiv` with Java's `Integer.MIN_VALUE / -1` overflow.
fn floor_div(a: i32, b: i32) -> i32 {
    let q = a.wrapping_div(b);
    if a.wrapping_rem(b) != 0 && ((a < 0) != (b < 0)) {
        q - 1
    } else {
        q
    }
}

/// `Math.floorMod`.
fn floor_mod(a: i32, b: i32) -> i32 {
    let m = a.wrapping_rem(b);
    if m != 0 && ((m < 0) != (b < 0)) {
        m + b
    } else {
        m
    }
}

/// `performOperation`.
fn operation(ctx: &mut Ctx<'_>) -> R {
    let targets = holders(ctx, "targets")?;
    let target_obj = ctx.str("targetObjective").unwrap_or("").to_owned();
    let op = ctx.str("operation").unwrap_or("").to_owned();
    let sources = holders(ctx, "source")?;
    let source_obj = ctx.str("sourceObjective").unwrap_or("").to_owned();
    let (total, msg) = edit(ctx, |st| {
        let targets = resolve(targets, st, true)?;
        let to = st
            .objective_id(&target_obj)
            .ok_or_else(|| not_found(&target_obj))?;
        if st.objective(to).criteria.read_only() {
            return Err(CommandError::with_args(
                "arguments.objective.readonly",
                vec![target_obj.clone().into()],
            ));
        }
        let sources = resolve(sources, st, true)?;
        let so = st
            .objective_id(&source_obj)
            .ok_or_else(|| not_found(&source_obj))?;
        let mut t = Tracker::default();
        for (i, h) in targets.iter().enumerate() {
            let display = holder_display(st, to, h);
            let mut a = st.access(&h.name, to, false);
            for s in &sources {
                let source_display = holder_display(st, so, s);
                let mut b = st.access(&s.name, so, false);
                let (x, y) = (st.get(&a), st.get(&b));
                if op == "><" {
                    st.set(&mut a, y, display.as_deref());
                    if !st.set(&mut b, x, source_display.as_deref()) {
                        // `IllegalStateException("Cannot modify read-only score")`.
                        return Err(CommandError::new("command.failed"));
                    }
                    continue;
                }
                let v = match op.as_str() {
                    "=" => y,
                    "+=" => x.wrapping_add(y),
                    "-=" => x.wrapping_sub(y),
                    "*=" => x.wrapping_mul(y),
                    "/=" | "%=" if y == 0 => {
                        return Err(CommandError::new("arguments.operation.div0"));
                    }
                    "/=" => floor_div(x, y),
                    "%=" => floor_mod(x, y),
                    "<" => x.min(y),
                    ">" => x.max(y),
                    _ => return Err(CommandError::new("arguments.operation.invalid")),
                };
                st.set(&mut a, v, display.as_deref());
            }
            t.track(i, st.get(&a));
        }
        let shown = st.objective_formatted(to);
        let (single, n) = t.pick(true);
        let msg = match single {
            Some(i) => tr(
                "commands.scoreboard.players.operation.success.single",
                vec![
                    shown.into(),
                    st.feedback_name(&targets[i]).into(),
                    t.total.into(),
                ],
            ),
            None => tr(
                "commands.scoreboard.players.operation.success.multiple",
                vec![shown.into(), n.into()],
            ),
        };
        Ok((t.total, msg))
    })?;
    ctx.success(msg, true);
    Ok(total)
}

// ---------------------------------------------------------------------------
// /trigger
// ---------------------------------------------------------------------------

/// `TriggerCommand`: `simpleTrigger` (+1), `addValue`, `setValue`. The
/// score must exist unlocked (`scoreboard players enable`) and is locked
/// again before it changes.
pub fn trigger(ctx: &mut Ctx<'_>) -> R {
    let player = ctx.source_player()?;
    let obj = ctx.str("objective").unwrap_or("").to_owned();
    let path = lits(ctx);
    let mode = path.first().copied().unwrap_or("");
    let amount = ctx.int("value").unwrap_or(1);
    let holder = HolderRef {
        name: Arc::clone(&player.name),
        player: Some(player.uuid),
    };
    let (v, msg) = edit(ctx, |st| {
        let o = st.objective_id(&obj).ok_or_else(|| not_found(&obj))?;
        if st.objective(o).criteria != Criteria::Trigger {
            return Err(CommandError::new("commands.trigger.failed.invalid"));
        }
        match st.score(&holder.name, o) {
            Some((_, false)) => {}
            _ => return Err(CommandError::new("commands.trigger.failed.unprimed")),
        }
        let display = holder_display(st, o, &holder);
        let mut a = st.access(&holder.name, o, false);
        st.set_locked(&mut a, true);
        let v = if mode == "set" {
            amount
        } else {
            st.get(&a)
                .wrapping_add(if mode == "add" { amount } else { 1 })
        };
        st.set(&mut a, v, display.as_deref());
        let shown = st.objective_formatted(o);
        let msg = match mode {
            "set" => tr(
                "commands.trigger.set.success",
                vec![shown.into(), amount.into()],
            ),
            "add" => tr(
                "commands.trigger.add.success",
                vec![shown.into(), amount.into()],
            ),
            _ => tr("commands.trigger.simple.success", vec![shown.into()]),
        };
        Ok((v, msg))
    })?;
    ctx.success(msg, true);
    Ok(v)
}

// ---------------------------------------------------------------------------
// /team
// ---------------------------------------------------------------------------

fn team_not_found(name: &str) -> CommandError {
    CommandError::with_args("team.notFound", vec![name.to_owned().into()])
}

/// `Team.Visibility` / `Team.CollisionRule` (id, serialized name).
fn rule(lit: &str) -> (u8, &'static str) {
    match lit {
        "never" => (1, "never"),
        "hideForOtherTeams" => (2, "hideForOtherTeams"),
        "hideForOwnTeam" => (3, "hideForOwnTeam"),
        "pushOtherTeams" => (2, "pushOtherTeams"),
        "pushOwnTeam" => (3, "pushOwnTeam"),
        _ => (0, "always"),
    }
}

/// `TeamCommand`.
pub fn team(ctx: &mut Ctx<'_>) -> R {
    let path = lits(ctx);
    let name = ctx.str("team").unwrap_or("").to_owned();
    match path.first().copied() {
        Some("list") if ctx.arg("team").is_none() => {
            let (n, names) = ctx.svc.commands.scores.read(|st| {
                (
                    st.team_count() as i32,
                    st.team_ids()
                        .iter()
                        .map(|&t| st.team(t).formatted())
                        .collect::<Vec<_>>(),
                )
            });
            let msg = if n == 0 {
                tr("commands.team.list.teams.empty", vec![])
            } else {
                tr(
                    "commands.team.list.teams.success",
                    vec![n.into(), format_list(names).into()],
                )
            };
            ctx.success(msg, false);
            Ok(n)
        }
        Some("list") => {
            let (n, msg) = ctx.svc.commands.scores.read(|st| {
                let t = st.team_id(&name).ok_or_else(|| team_not_found(&name))?;
                let team = st.team(t);
                let n = team.members.len() as i32;
                Ok::<_, CommandError>((
                    n,
                    if n == 0 {
                        tr(
                            "commands.team.list.members.empty",
                            vec![team.formatted().into()],
                        )
                    } else {
                        tr(
                            "commands.team.list.members.success",
                            vec![
                                team.formatted().into(),
                                n.into(),
                                format_names(team.members.iter().map(|m| m.to_string()).collect())
                                    .into(),
                            ],
                        )
                    },
                ))
            })?;
            ctx.success(msg, false);
            Ok(n)
        }
        Some("add") => {
            let display = component_arg(ctx, "displayName").unwrap_or_else(|| literal_nbt(&name));
            let (n, msg) = edit(ctx, |st| {
                if st.team_id(&name).is_some() {
                    return Err(CommandError::new("commands.team.add.duplicate"));
                }
                let t = st.add_team(&name);
                st.team_mut(t).display = display;
                st.team_changed(t);
                Ok((
                    st.team_count() as i32,
                    tr(
                        "commands.team.add.success",
                        vec![st.team(t).formatted().into()],
                    ),
                ))
            })?;
            ctx.success(msg, true);
            Ok(n)
        }
        Some("remove") => {
            let (n, msg) = edit(ctx, |st| {
                let t = st.team_id(&name).ok_or_else(|| team_not_found(&name))?;
                let shown = st.team(t).formatted();
                st.remove_team(t);
                Ok((
                    st.team_count() as i32,
                    tr("commands.team.remove.success", vec![shown.into()]),
                ))
            })?;
            ctx.success(msg, true);
            Ok(n)
        }
        Some("empty") => {
            let (n, msg) = edit(ctx, |st| {
                let t = st.team_id(&name).ok_or_else(|| team_not_found(&name))?;
                let members = st.team(t).members.clone();
                if members.is_empty() {
                    return Err(CommandError::new("commands.team.empty.unchanged"));
                }
                for m in &members {
                    st.leave_team(m);
                }
                let n = members.len() as i32;
                Ok((
                    n,
                    tr(
                        "commands.team.empty.success",
                        vec![n.into(), st.team(t).formatted().into()],
                    ),
                ))
            })?;
            ctx.success(msg, true);
            Ok(n)
        }
        Some("join") => {
            let exists = ctx
                .svc
                .commands
                .scores
                .read(|st| st.team_id(&name).is_some());
            if !exists {
                return Err(team_not_found(&name));
            }
            let members = if ctx.arg("members").is_some() {
                holders(ctx, "members")?
            } else {
                let p = ctx
                    .source_player()
                    .map_err(|_| CommandError::new("permissions.requires.entity"))?;
                Holders::List(vec![HolderRef {
                    name: p.name,
                    player: Some(p.uuid),
                }])
            };
            let (total, msg) = edit(ctx, |st| {
                let t = st.team_id(&name).ok_or_else(|| team_not_found(&name))?;
                let members = resolve(members, st, true)?;
                let mut tr_ = Tracker::default();
                for (i, h) in members.iter().enumerate() {
                    let added = st.join_team(&h.name, t);
                    tr_.track(i, i32::from(added));
                }
                let shown = st.team(t).formatted();
                let (single, n) = tr_.pick(false);
                let msg = match single {
                    Some(i) => tr(
                        "commands.team.join.success.single",
                        vec![st.feedback_name(&members[i]).into(), shown.into()],
                    ),
                    None => tr(
                        "commands.team.join.success.multiple",
                        vec![n.into(), shown.into()],
                    ),
                };
                Ok((tr_.total, msg))
            })?;
            ctx.success(msg, true);
            Ok(total)
        }
        Some("leave") => {
            let members = holders(ctx, "members")?;
            let (total, msg) = edit(ctx, |st| {
                let members = resolve(members, st, true)?;
                let mut t = Tracker::default();
                // Feedback names are taken before leaving (the team prefix
                // is gone after).
                let names: Vec<Component> = members.iter().map(|h| st.feedback_name(h)).collect();
                for (i, h) in members.iter().enumerate() {
                    let removed = st.leave_team(&h.name);
                    t.track(i, i32::from(removed));
                }
                let (single, n) = t.pick(false);
                let msg = match single {
                    Some(i) => tr(
                        "commands.team.leave.success.single",
                        vec![names[i].clone().into()],
                    ),
                    None => tr("commands.team.leave.success.multiple", vec![n.into()]),
                };
                Ok((t.total, msg))
            })?;
            ctx.success(msg, true);
            Ok(total)
        }
        Some("modify") => modify_team(ctx, &path, &name),
        _ => super::handlers::unsupported(ctx),
    }
}

/// `TeamCommand.set*` / `clearColor`.
fn modify_team(ctx: &mut Ctx<'_>, path: &[&'static str], name: &str) -> R {
    let option = path.get(1).copied().unwrap_or("");
    let value = path.get(2).copied();
    let component = match option {
        "displayName" => component_arg(ctx, "displayName"),
        "prefix" => component_arg(ctx, "prefix"),
        "suffix" => component_arg(ctx, "suffix"),
        _ => None,
    };
    let allowed = ctx.bool("allowed").unwrap_or(false);
    let color = match ctx.arg("value") {
        Some(Value::Color(c)) => team_color_id(*c),
        _ => None,
    };
    let name = name.to_owned();
    let (r, msg, broadcast) = edit(ctx, |st| {
        let t = st.team_id(&name).ok_or_else(|| team_not_found(&name))?;
        let unchanged = |key: &'static str| Err(CommandError::new(key));
        let (r, msg, broadcast) = match option {
            "displayName" => {
                let d = component.clone().unwrap_or_else(|| literal_nbt(""));
                if st.team(t).display == d {
                    return unchanged("commands.team.option.name.unchanged");
                }
                st.team_mut(t).display = d;
                st.team_changed(t);
                (
                    0,
                    tr(
                        "commands.team.option.name.success",
                        vec![st.team(t).formatted().into()],
                    ),
                    true,
                )
            }
            "color" if value == Some("reset") => {
                if st.team(t).color.is_none() {
                    return unchanged("commands.team.option.color.unchanged");
                }
                st.team_mut(t).color = None;
                st.team_changed(t);
                (
                    0,
                    tr(
                        "commands.team.option.color.clear.success",
                        vec![st.team(t).formatted().into()],
                    ),
                    true,
                )
            }
            "color" => {
                let Some(c) = color else {
                    return Err(CommandError::new("command.failed"));
                };
                if st.team(t).color == Some(c) {
                    return unchanged("commands.team.option.color.unchanged");
                }
                st.team_mut(t).color = Some(c);
                st.team_changed(t);
                (
                    0,
                    tr(
                        "commands.team.option.color.success",
                        vec![st.team(t).formatted().into(), COLORS[usize::from(c)].into()],
                    ),
                    true,
                )
            }
            "friendlyFire" | "seeFriendlyInvisibles" => {
                let ff = option == "friendlyFire";
                let current = if ff {
                    st.team(t).friendly_fire
                } else {
                    st.team(t).see_invisibles
                };
                if current == allowed {
                    return unchanged(match (ff, allowed) {
                        (true, true) => "commands.team.option.friendlyfire.alreadyEnabled",
                        (true, false) => "commands.team.option.friendlyfire.alreadyDisabled",
                        (false, true) => {
                            "commands.team.option.seeFriendlyInvisibles.alreadyEnabled"
                        }
                        (false, false) => {
                            "commands.team.option.seeFriendlyInvisibles.alreadyDisabled"
                        }
                    });
                }
                if ff {
                    st.team_mut(t).friendly_fire = allowed;
                } else {
                    st.team_mut(t).see_invisibles = allowed;
                }
                st.team_changed(t);
                (
                    0,
                    tr(
                        match (ff, allowed) {
                            (true, true) => "commands.team.option.friendlyfire.enabled",
                            (true, false) => "commands.team.option.friendlyfire.disabled",
                            (false, true) => "commands.team.option.seeFriendlyInvisibles.enabled",
                            (false, false) => "commands.team.option.seeFriendlyInvisibles.disabled",
                        },
                        vec![st.team(t).formatted().into()],
                    ),
                    true,
                )
            }
            "nametagVisibility" | "deathMessageVisibility" | "collisionRule" => {
                let (id, rule_name) = rule(value.unwrap_or("always"));
                let team = st.team(t);
                let (current, unchanged_key, success, prefix) = match option {
                    "nametagVisibility" => (
                        team.nametag,
                        "commands.team.option.nametagVisibility.unchanged",
                        "commands.team.option.nametagVisibility.success",
                        "team.visibility.",
                    ),
                    "deathMessageVisibility" => (
                        team.death_message,
                        "commands.team.option.deathMessageVisibility.unchanged",
                        "commands.team.option.deathMessageVisibility.success",
                        "team.visibility.",
                    ),
                    _ => (
                        team.collision,
                        "commands.team.option.collisionRule.unchanged",
                        "commands.team.option.collisionRule.success",
                        "team.collision.",
                    ),
                };
                if current == id {
                    return unchanged(unchanged_key);
                }
                let team = st.team_mut(t);
                match option {
                    "nametagVisibility" => team.nametag = id,
                    "deathMessageVisibility" => team.death_message = id,
                    _ => team.collision = id,
                }
                st.team_changed(t);
                (
                    0,
                    tr(
                        success,
                        vec![
                            st.team(t).formatted().into(),
                            Component::translatable(format!("{prefix}{rule_name}"), vec![]).into(),
                        ],
                    ),
                    true,
                )
            }
            "prefix" | "suffix" => {
                let c = component.clone().unwrap_or_else(|| literal_nbt(""));
                if option == "prefix" {
                    st.team_mut(t).prefix = c.clone();
                } else {
                    st.team_mut(t).suffix = c.clone();
                }
                st.team_changed(t);
                (
                    1,
                    tr(
                        if option == "prefix" {
                            "commands.team.option.prefix.success"
                        } else {
                            "commands.team.option.suffix.success"
                        },
                        vec![Component::raw(c).into()],
                    ),
                    false,
                )
            }
            _ => return Err(CommandError::new("command.failed")),
        };
        Ok((r, msg, broadcast))
    })?;
    ctx.success(msg, broadcast);
    Ok(r)
}

// ---------------------------------------------------------------------------
// /tag
// ---------------------------------------------------------------------------

/// `TagCommand` (players are SmolMC's only command-visible entities).
pub fn tag(ctx: &mut Ctx<'_>) -> R {
    let targets = ctx.entities("targets")?;
    let path = lits(ctx);
    let name = ctx.str("name").unwrap_or("").to_owned();
    let mode = path.first().copied().unwrap_or("");
    let board = Arc::clone(&ctx.svc.commands.scores);
    let mut inline = Vec::new();
    let res = board.edit(ctx.src.uuid(), &mut inline, |st| {
        let mut t = Tracker::default();
        let display =
            |st: &State, i: usize| st.player_name(&targets[i].name, targets[i].uuid, false);
        match mode {
            "add" | "remove" => {
                for (i, e) in targets.iter().enumerate() {
                    let ok = if mode == "add" {
                        st.add_tag(e.uuid, &name)
                    } else {
                        st.remove_tag(e.uuid, &name)
                    };
                    t.track(i, i32::from(ok));
                }
                let (single, n) = t.pick(false);
                if n == 0 {
                    return Err(CommandError::new(if mode == "add" {
                        "commands.tag.add.failed"
                    } else {
                        "commands.tag.remove.failed"
                    }));
                }
                let add = mode == "add";
                let msg = match single {
                    Some(i) => tr(
                        if add {
                            "commands.tag.add.success.single"
                        } else {
                            "commands.tag.remove.success.single"
                        },
                        vec![name.clone().into(), display(st, i).into()],
                    ),
                    None => tr(
                        if add {
                            "commands.tag.add.success.multiple"
                        } else {
                            "commands.tag.remove.success.multiple"
                        },
                        vec![name.clone().into(), n.into()],
                    ),
                };
                Ok((t.total, msg))
            }
            _ => {
                let mut all: Vec<String> = Vec::new();
                for (i, e) in targets.iter().enumerate() {
                    let tags = st.tags(e.uuid);
                    for tag in tags {
                        if !all.iter().any(|a| a == &**tag) {
                            all.push(tag.to_string());
                        }
                    }
                    t.track(i, tags.len() as i32);
                }
                let (single, n) = t.pick(false);
                let size = all.len() as i32;
                let msg = match (all.is_empty(), single) {
                    (true, Some(i)) => tr(
                        "commands.tag.list.single.empty",
                        vec![display(st, i).into()],
                    ),
                    (true, None) => tr("commands.tag.list.multiple.empty", vec![n.into()]),
                    (false, Some(i)) => tr(
                        "commands.tag.list.single.success",
                        vec![display(st, i).into(), size.into(), format_names(all).into()],
                    ),
                    (false, None) => tr(
                        "commands.tag.list.multiple.success",
                        vec![n.into(), size.into(), format_names(all).into()],
                    ),
                };
                Ok((size, msg))
            }
        }
    });
    ctx.out.to_source.append(&mut inline);
    let (r, msg) = res?;
    ctx.success(msg, mode != "list");
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floor_arithmetic_matches_java() {
        assert_eq!(floor_div(7, 3), 2);
        assert_eq!(floor_div(-7, 3), -3);
        assert_eq!(floor_div(7, -3), -3);
        assert_eq!(floor_div(-7, -3), 2);
        assert_eq!(floor_div(i32::MIN, -1), i32::MIN);
        assert_eq!(floor_mod(7, 3), 1);
        assert_eq!(floor_mod(-7, 3), 2);
        assert_eq!(floor_mod(7, -3), -2);
        assert_eq!(floor_mod(-7, -3), -1);
        assert_eq!(floor_mod(i32::MIN, -1), 0);
    }

    #[test]
    fn tracker_single_and_multiple() {
        let mut t = Tracker::default();
        t.track(0, 0);
        assert_eq!(t.pick(false), (None, 0), "NON_ZERO with one zero value");
        assert_eq!(t.pick(true), (Some(0), 1));
        t.track(1, 5);
        assert_eq!(t.pick(false), (Some(1), 1));
        assert_eq!(t.pick(true), (None, 2));
        assert_eq!(t.total, 5);
    }
}
