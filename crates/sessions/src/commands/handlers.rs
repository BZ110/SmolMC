//! Command implementations. Each handler mirrors the vanilla command class
//! named in its doc comment (`unz/net/minecraft/server/commands/`), using
//! SmolMC's world/player control paths for the effect.
use super::args::{ScoreHolder, Value};
use super::ops::Target;
use super::selector::{Filter, Order, Selector};
use super::tree::{Kind, ROOT, graph};
use super::{CommandError, Ctx, Deferred, registries, tr};
use crate::replication::{PlayerOp, WorldOp};
use smolmc_protocol_777::pvp::Item;
use smolmc_protocol_777::text::{Arg, Color, Component, Hover};
use smolmc_protocol_777::ui as wire;
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;

type R = Result<i32, CommandError>;

fn hub<'a>(ctx: &Ctx<'a>) -> Option<&'a crate::replication::Hub> {
    ctx.svc.replication.get()
}

fn player_op(ctx: &Ctx<'_>, t: &Target, op: PlayerOp) -> Result<(), CommandError> {
    let world = smolmc_world::WorldId(t.cell.world.load(Relaxed));
    hub(ctx)
        .ok_or_else(|| CommandError::new("command.failed"))?
        .control_player(t.entity, world, op)
        .map_err(|_| CommandError::new("command.failed"))
}

fn world_op(ctx: &Ctx<'_>, op: WorldOp) -> Result<(), CommandError> {
    hub(ctx)
        .ok_or_else(|| CommandError::new("command.failed"))?
        .control_world(ctx.src.world.id, op)
        .map_err(|_| CommandError::new("command.failed"))
}

/// A vanilla command SmolMC parses but does not implement. Entity
/// arguments are resolved first, in order, as every vanilla command does
/// before acting (`EntityArgument.getEntities` / `getPlayers` errors);
/// otherwise it is reported like an exception escaping execution
/// (`Commands.performCommand`: `command.failed`).
pub fn unsupported(ctx: &mut Ctx<'_>) -> R {
    let g = graph();
    for e in &ctx.level.entries {
        let node = g.node(e.node);
        if let (Some(super::tree::Parser::Entity { players, .. }), Some(Value::Selector(sel))) =
            (&node.parser, &e.value)
            && select(ctx, sel).is_empty()
        {
            return Err(CommandError::new(if *players {
                "argument.entity.notfound.player"
            } else {
                "argument.entity.notfound.entity"
            }));
        }
    }
    Err(CommandError::new("command.failed"))
}

// ---------------------------------------------------------------------------
// Selector resolution (`EntitySelector.findEntities` / `findPlayers`).
// ---------------------------------------------------------------------------

pub fn select(ctx: &Ctx<'_>, sel: &Selector) -> Vec<Target> {
    let online = ctx.svc.commands.ops.online();
    if let Some(name) = &sel.player_name {
        return online
            .into_iter()
            .filter(|t| t.name.eq_ignore_ascii_case(name))
            .take(1)
            .collect();
    }
    if let Some(uuid) = sel.uuid {
        return online
            .into_iter()
            .filter(|t| t.uuid == uuid)
            .take(1)
            .collect();
    }
    let origin: [f64; 3] = std::array::from_fn(|i| sel.pos[i].unwrap_or(ctx.src.pos[i]));
    let matches = |t: &Target| -> bool {
        if sel.world_limited && t.cell.world.load(Relaxed) != ctx.src.world.id.0 {
            return false;
        }
        let p = t.cell.pos();
        let d2: f64 = (0..3).map(|i| (p[i] - origin[i]).powi(2)).sum();
        if let Some((min, max)) = sel.distance
            && (min.is_some_and(|m| d2 < m * m) || max.is_some_and(|m| d2 > m * m))
        {
            return false;
        }
        if sel.delta.iter().any(Option::is_some) {
            let d = sel.delta.map(|v| v.unwrap_or(0.0));
            let lo: [f64; 3] = std::array::from_fn(|i| origin[i] + d[i].min(0.0));
            let hi: [f64; 3] = std::array::from_fn(|i| origin[i] + d[i].max(0.0) + 1.0);
            let half = [0.3, 0.0, 0.3];
            let size = [0.3, 1.8, 0.3];
            let inside = (0..3).all(|i| p[i] - half[i] < hi[i] && p[i] + size[i] > lo[i]);
            if !inside {
                return false;
            }
        }
        sel.filters.iter().all(|f| match f {
            Filter::Name(n, inv) => (*t.name == **n) != *inv,
            Filter::GameMode(m, inv) => (t.cell.mode.load(Relaxed) == *m) != *inv,
            Filter::Team(n, inv) => n.is_empty() != *inv,
            Filter::Type(ty, inv) => (ty == "player") != *inv,
            Filter::TypeTag(_, inv) | Filter::Unmodelled(inv) => *inv,
            Filter::Tag(tag, inv) => tag.is_empty() != *inv,
            Filter::Level(min, max) => min.is_none_or(|m| m <= 0) && max.is_none_or(|m| m >= 0),
            Filter::XRot(min, max) | Filter::YRot(min, max) => {
                let r = t.cell.rot();
                let v = f64::from(if matches!(f, Filter::XRot(..)) {
                    r[1]
                } else {
                    r[0]
                });
                min.is_none_or(|m| v >= m) && max.is_none_or(|m| v <= m)
            }
        })
    };
    let mut found: Vec<Target> = if sel.current {
        ctx.src
            .uuid()
            .and_then(|u| online.into_iter().find(|t| t.uuid == u))
            .filter(|t| matches(t))
            .into_iter()
            .collect()
    } else {
        online.into_iter().filter(|t| matches(t)).collect()
    };
    let dist = |t: &Target| -> f64 {
        let p = t.cell.pos();
        (0..3).map(|i| (p[i] - origin[i]).powi(2)).sum()
    };
    match sel.order {
        Order::Arbitrary => {}
        Order::Nearest => found.sort_by(|a, b| dist(a).total_cmp(&dist(b))),
        Order::Furthest => found.sort_by(|a, b| dist(b).total_cmp(&dist(a))),
        Order::Random => {
            let mut seed = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(7, |d| d.as_nanos() as u64);
            for i in (1..found.len()).rev() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                found.swap(i, (seed % (i as u64 + 1)) as usize);
            }
        }
    }
    found.truncate(sel.max.max(0) as usize);
    found
}

// ---------------------------------------------------------------------------
// Operators: OpCommand / DeOpCommand.
// ---------------------------------------------------------------------------

fn profiles(ctx: &Ctx<'_>, name: &str) -> Result<Vec<([u8; 16], String)>, CommandError> {
    match ctx.arg(name) {
        Some(Value::Profile(Ok(sel))) => {
            let found = select(ctx, sel);
            Ok(found
                .into_iter()
                .map(|t| (t.uuid, t.name.to_string()))
                .collect())
        }
        Some(Value::Profile(Err(raw))) => ctx
            .svc
            .commands
            .ops
            .profile_by_name(raw)
            .map(|p| vec![p])
            .ok_or_else(|| CommandError::new("argument.player.unknown")),
        _ => Err(CommandError::new("argument.player.unknown")),
    }
}

/// `OpCommand.opPlayers`.
pub fn op(ctx: &mut Ctx<'_>) -> R {
    let ops = std::sync::Arc::clone(&ctx.svc.commands.ops);
    let mut count = 0;
    for (uuid, name) in profiles(ctx, "targets")? {
        if !ops.is_op(uuid) {
            ops.op(uuid, &name, None);
            count += 1;
            ctx.success(tr("commands.op.success", vec![name.into()]), true);
        }
    }
    if count == 0 {
        return Err(CommandError::new("commands.op.failed"));
    }
    Ok(count)
}

/// `DeOpCommands.deopPlayers`.
pub fn deop(ctx: &mut Ctx<'_>) -> R {
    let ops = std::sync::Arc::clone(&ctx.svc.commands.ops);
    let mut count = 0;
    for (uuid, name) in profiles(ctx, "targets")? {
        if ops.deop(uuid) {
            count += 1;
            ctx.success(tr("commands.deop.success", vec![name.into()]), true);
        }
    }
    if count == 0 {
        return Err(CommandError::new("commands.deop.failed"));
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// ListPlayersCommand / HelpCommand.
// ---------------------------------------------------------------------------

/// `ListPlayersCommand.listPlayers` / `listPlayersWithUuids`.
pub fn list(ctx: &mut Ctx<'_>) -> R {
    let players = ctx.svc.commands.ops.online();
    let uuids = ctx.literal("uuids");
    // `ComponentUtils.formatList` with the gray ", " separator.
    let names = match players.len() {
        0 => Component::empty(),
        1 => item_for_list(&players[0], uuids),
        _ => {
            let mut c = Component::empty();
            for (i, p) in players.iter().enumerate() {
                if i > 0 {
                    c.push(Component::literal(", ").color(Color::Gray));
                }
                c.push(item_for_list(p, uuids));
            }
            c
        }
    };
    let n = players.len() as i32;
    ctx.success(
        tr(
            "commands.list.players",
            vec![n.into(), (crate::MAX_PLAYERS as i32).into(), names.into()],
        ),
        false,
    );
    Ok(n)
}

fn item_for_list(t: &Target, uuids: bool) -> Component {
    if uuids {
        tr(
            "commands.list.nameAndId",
            vec![
                Component::literal(t.name.to_string()).into(),
                Component::literal(super::ops::uuid_string(t.uuid)).into(),
            ],
        )
    } else {
        t.display_name()
    }
}

fn usage_text(n: u16) -> String {
    let node = graph().node(n);
    match node.kind {
        Kind::Argument => format!("<{}>", node.name),
        _ => node.name.to_string(),
    }
}

/// brigadier `CommandDispatcher.getSmartUsage(node, source, optional, deep)`.
fn smart_usage(n: u16, level: u8, optional: bool, deep: bool) -> Option<String> {
    let g = graph();
    let node = g.node(n);
    if node.level > level {
        return None;
    }
    let me = if optional {
        format!("[{}]", usage_text(n))
    } else {
        usage_text(n)
    };
    let child_optional = node.executable;
    let (open, close) = if child_optional {
        ("[", "]")
    } else {
        ("(", ")")
    };
    if !deep {
        if let Some(r) = node.redirect {
            let redirect = if r == ROOT {
                "...".to_owned()
            } else {
                format!("-> {}", usage_text(r))
            };
            return Some(format!("{me} {redirect}"));
        }
        let children: Vec<u16> = node
            .children
            .iter()
            .copied()
            .filter(|&c| g.node(c).level <= level)
            .collect();
        if children.len() == 1 {
            if let Some(u) = smart_usage(children[0], level, child_optional, child_optional) {
                return Some(format!("{me} {u}"));
            }
        } else if children.len() > 1 {
            let mut set: Vec<String> = Vec::new();
            for &c in &children {
                if let Some(u) = smart_usage(c, level, child_optional, true)
                    && !set.contains(&u)
                {
                    set.push(u);
                }
            }
            if set.len() == 1 {
                let u = &set[0];
                return Some(if child_optional {
                    format!("{me} [{u}]")
                } else {
                    format!("{me} {u}")
                });
            } else if set.len() > 1 {
                let body: Vec<String> = children.iter().map(|&c| usage_text(c)).collect();
                return Some(format!("{me} {open}{}{close}", body.join("|")));
            }
        }
    }
    Some(me)
}

/// `HelpCommand`.
pub fn help(ctx: &mut Ctx<'_>) -> R {
    let g = graph();
    let level = ctx.src.level;
    let (node, prefix) = match ctx.str("command") {
        None => (ROOT, String::new()),
        Some(cmd) => {
            let cmd = cmd.to_owned();
            let parsed = super::dispatch::Parser { level }.parse(&cmd);
            let Some(last) = parsed.context.entries.last() else {
                return Err(CommandError::new("commands.help.failed"));
            };
            // `command.getReader().getString()`: the whole argument.
            (last.node, format!("{cmd} "))
        }
    };
    let mut lines = Vec::new();
    let optional = node != ROOT && g.node(node).executable;
    for &c in &g.node(node).children {
        if let Some(u) = smart_usage(c, level, optional, false) {
            lines.push(u);
        }
    }
    let n = lines.len() as i32;
    for l in lines {
        let prefix = if node == ROOT {
            String::new()
        } else {
            prefix.clone()
        };
        ctx.success(Component::literal(format!("/{prefix}{l}")), false);
    }
    Ok(n)
}

// ---------------------------------------------------------------------------
// GameModeCommand.
// ---------------------------------------------------------------------------

pub(super) const GAME_MODE_KEYS: [&str; 4] = [
    "gameMode.survival",
    "gameMode.creative",
    "gameMode.adventure",
    "gameMode.spectator",
];

pub fn gamemode(ctx: &mut Ctx<'_>) -> R {
    let Some(Value::GameMode(mode)) = ctx.arg("gamemode").cloned() else {
        return unsupported(ctx);
    };
    if mode > 2 {
        // SmolMC has no spectator mode.
        return unsupported(ctx);
    }
    let targets = if ctx.arg("target").is_some() {
        ctx.players("target")?
    } else {
        vec![ctx.source_player()?]
    };
    let mut count = 0;
    for t in &targets {
        if t.cell.mode.load(Relaxed) == mode {
            continue;
        }
        player_op(ctx, t, PlayerOp::SetGameMode(mode))?;
        t.cell.mode.store(mode, Relaxed);
        count += 1;
        let name = Component::key(GAME_MODE_KEYS[mode as usize]);
        if ctx.src.uuid() == Some(t.uuid) {
            ctx.success(
                tr("commands.gamemode.success.self", vec![name.into()]),
                true,
            );
        } else {
            if ctx.rules().send_command_feedback {
                let msg = tr("gameMode.changed", vec![name.clone().into()]);
                ctx.tell(t, &msg);
            }
            ctx.success(
                tr(
                    "commands.gamemode.success.other",
                    vec![t.display_name().into(), name.into()],
                ),
                true,
            );
        }
    }
    Ok(count)
}

// ---------------------------------------------------------------------------
// GiveCommand / ClearInventoryCommands.
// ---------------------------------------------------------------------------

/// `ItemStack.getDisplayName` for a plain stack of `id`.
fn item_display(id: &str) -> Component {
    let path = id.strip_prefix("minecraft:").unwrap_or(id);
    let key = if registries::BLOCKS.contains(&path) {
        format!("block.minecraft.{path}")
    } else {
        format!("item.minecraft.{path}")
    };
    tr(
        "chat.square_brackets",
        vec![
            Component::empty()
                .append(Component::translatable(key, Vec::new()))
                .into(),
        ],
    )
    .color(Color::White)
    .hover(Hover::ShowItem {
        id: id.to_owned().into(),
        count: 1,
    })
}

/// Item id and SmolMC potion kind from an `item_stack` argument
/// (`potion[potion_contents={potion:"minecraft:x"}]` or the short form).
fn item_spec(raw: &str) -> (String, u8) {
    let end = raw.find(['[', '{']).unwrap_or(raw.len());
    let id = super::args::normalize_identifier(&raw[..end]).unwrap_or_default();
    let mut potion = 0;
    if let Some(at) = raw.find("potion_contents") {
        let rest = &raw[at..];
        let name: String = rest
            .split(|c| {
                c == '"' || c == '\'' || c == ':' || c == '=' || c == '{' || c == '}' || c == ']'
            })
            .filter(|s| {
                !s.is_empty() && *s != "potion_contents" && *s != "potion" && *s != "minecraft"
            })
            .take(1)
            .collect();
        potion = crate::effects::potion_kind_from_name(&name).unwrap_or(0);
    }
    (id, potion)
}

pub fn give(ctx: &mut Ctx<'_>) -> R {
    let raw = ctx.str("item").unwrap_or("").to_owned();
    let (id, potion_kind) = item_spec(&raw);
    let count = ctx.int("count").unwrap_or(1);
    let targets = ctx.players("targets")?;
    let Some(proto) = Item::named(&id, 1) else {
        // An item SmolMC's inventory model cannot hold.
        return unsupported(ctx);
    };
    let max = i32::from(proto.max_count().max(1));
    if count > max * 100 {
        return Err(CommandError::with_args(
            "commands.give.failed.toomanyitems",
            vec![(max * 100).into(), item_display(&id).into()],
        ));
    }
    for t in &targets {
        let mut left = count;
        while left > 0 {
            let n = left.min(max);
            left -= n;
            let item = proto.with_count(n as u8);
            player_op(ctx, t, PlayerOp::GiveItem { item, potion_kind })?;
        }
    }
    let msg = if targets.len() == 1 {
        tr(
            "commands.give.success.single",
            vec![
                count.into(),
                item_display(&id).into(),
                targets[0].display_name().into(),
            ],
        )
    } else {
        tr(
            "commands.give.success.multiple",
            vec![
                count.into(),
                item_display(&id).into(),
                (targets.len() as i32).into(),
            ],
        )
    };
    ctx.success(msg, true);
    Ok(targets.len() as i32)
}

fn game_of(ctx: &Ctx<'_>, t: &Target) -> Option<crate::gameplay::Shared> {
    ctx.svc.worlds.player_game(t.entity)
}

pub fn clear(ctx: &mut Ctx<'_>) -> R {
    let targets = if ctx.arg("targets").is_some() {
        ctx.players("targets")?
    } else {
        vec![ctx.source_player()?]
    };
    let filter = ctx.str("item").map(|f| {
        if f.starts_with('*') {
            "*".to_owned()
        } else {
            let end = f.find(['[', '{']).unwrap_or(f.len());
            super::args::normalize_identifier(&f[..end]).unwrap_or_default()
        }
    });
    let max = ctx.int("maxCount").unwrap_or(-1);
    let matches = |item: Item| -> bool {
        if item == Item::Empty {
            return false;
        }
        match &filter {
            None => true,
            Some(f) if f == "*" => true,
            Some(f) => item.info().is_some_and(|i| f == i.name),
        }
    };
    let mut total = 0i32;
    for t in &targets {
        if let Some(game) = game_of(ctx, t) {
            let g = game.lock().unwrap();
            let n: i32 = g
                .inventory
                .slots
                .iter()
                .chain(std::iter::once(&g.inventory.cursor))
                .filter(|i| matches(**i))
                .map(|i| i32::from(i.count()))
                .sum();
            total += if max >= 0 { n.min(max) } else { n };
        }
        if max != 0 {
            match filter.as_deref() {
                None | Some("*") if max < 0 => player_op(ctx, t, PlayerOp::ClearInventory)?,
                Some(id) if id != "*" => {
                    let item = Item::named(id, 1).map_or(-1, Item::id);
                    player_op(ctx, t, PlayerOp::ClearMatching { id: item, max })?;
                }
                _ => {
                    // `*` with a limit: SmolMC only clears by item id.
                }
            }
        }
    }
    if total == 0 {
        return Err(if targets.len() == 1 {
            CommandError::with_args(
                "clear.failed.single",
                vec![targets[0].name.to_string().into()],
            )
        } else {
            CommandError::with_args("clear.failed.multiple", vec![(targets.len() as i32).into()])
        });
    }
    let (single, multiple) = if max == 0 {
        ("commands.clear.test.single", "commands.clear.test.multiple")
    } else {
        (
            "commands.clear.success.single",
            "commands.clear.success.multiple",
        )
    };
    let msg = if targets.len() == 1 {
        tr(single, vec![total.into(), targets[0].display_name().into()])
    } else {
        tr(multiple, vec![total.into(), (targets.len() as i32).into()])
    };
    ctx.success(msg, true);
    Ok(total)
}

// ---------------------------------------------------------------------------
// KillCommand / EffectCommands / SummonCommand.
// ---------------------------------------------------------------------------

pub fn kill(ctx: &mut Ctx<'_>) -> R {
    let targets = if ctx.arg("targets").is_some() {
        ctx.entities("targets")?
    } else {
        vec![ctx.source_player()?]
    };
    for t in &targets {
        player_op(ctx, t, PlayerOp::Kill)?;
    }
    let msg = if targets.len() == 1 {
        tr(
            "commands.kill.success.single",
            vec![targets[0].display_name().into()],
        )
    } else {
        tr(
            "commands.kill.success.multiple",
            vec![(targets.len() as i32).into()],
        )
    };
    ctx.success(msg, true);
    Ok(targets.len() as i32)
}

fn effect_name(id: &str) -> Component {
    let path = id.strip_prefix("minecraft:").unwrap_or(id);
    Component::translatable(format!("effect.minecraft.{path}"), Vec::new())
}

pub fn effect(ctx: &mut Ctx<'_>) -> R {
    let targets = if ctx.arg("targets").is_some() {
        ctx.entities("targets")?
    } else {
        vec![ctx.source_player()?]
    };
    let effect = ctx.str("effect").map(str::to_owned);
    if ctx.literal("give") {
        let id = effect.unwrap_or_default();
        let Some(kind) = crate::effects::EffectKind::from_name(&id) else {
            return unsupported(ctx);
        };
        let seconds = if ctx.literal("infinite") {
            -1
        } else {
            ctx.int("seconds").unwrap_or(30)
        };
        let amplifier = ctx.int("amplifier").unwrap_or(0).clamp(0, 255) as u8;
        // Infinite durations use SmolMC's longest supported duration.
        let ticks = if seconds < 0 {
            20 * 1_000_000
        } else {
            seconds * 20
        };
        let mut count = 0;
        for t in &targets {
            // `MobEffectInstance.update`: a stronger amplifier, or the same
            // amplifier with a longer duration, replaces the active effect.
            let changed = game_of(ctx, t).is_none_or(|g| {
                let g = g.lock().unwrap();
                let now = tokio::time::Instant::now();
                g.effects
                    .entries
                    .iter()
                    .find(|e| e.kind == kind)
                    .is_none_or(|e| {
                        let left =
                            e.expires_at.saturating_duration_since(now).as_millis() as i64 / 50;
                        amplifier > e.amplifier
                            || (amplifier == e.amplifier && i64::from(ticks) > left)
                    })
            });
            if !changed {
                continue;
            }
            player_op(
                ctx,
                t,
                PlayerOp::GiveEffect {
                    kind,
                    amplifier,
                    duration_ticks: ticks,
                },
            )?;
            count += 1;
        }
        if count == 0 {
            return Err(CommandError::new("commands.effect.give.failed"));
        }
        // `duration / 20` with an infinite duration of -1 prints 0.
        let shown = if seconds < 0 { 0 } else { seconds };
        let msg = if targets.len() == 1 {
            tr(
                "commands.effect.give.success.single",
                vec![
                    effect_name(&id).into(),
                    targets[0].display_name().into(),
                    shown.into(),
                ],
            )
        } else {
            tr(
                "commands.effect.give.success.multiple",
                vec![
                    effect_name(&id).into(),
                    (targets.len() as i32).into(),
                    shown.into(),
                ],
            )
        };
        ctx.success(msg, true);
        return Ok(count);
    }
    // clear [targets] [effect]
    let mut count = 0;
    for t in &targets {
        let has = game_of(ctx, t).is_some_and(|g| {
            let g = g.lock().unwrap();
            match &effect {
                None => !g.effects.entries.is_empty(),
                Some(id) => crate::effects::EffectKind::from_name(id)
                    .is_some_and(|k| g.effects.entries.iter().any(|e| e.kind == k)),
            }
        });
        if has {
            player_op(ctx, t, PlayerOp::ClearEffects)?;
            count += 1;
        }
    }
    match &effect {
        None => {
            if count == 0 {
                return Err(CommandError::new("commands.effect.clear.everything.failed"));
            }
            let msg = if targets.len() == 1 {
                tr(
                    "commands.effect.clear.everything.success.single",
                    vec![targets[0].display_name().into()],
                )
            } else {
                tr(
                    "commands.effect.clear.everything.success.multiple",
                    vec![(targets.len() as i32).into()],
                )
            };
            ctx.success(msg, true);
        }
        Some(id) => {
            if count == 0 {
                return Err(CommandError::new("commands.effect.clear.specific.failed"));
            }
            let msg = if targets.len() == 1 {
                tr(
                    "commands.effect.clear.specific.success.single",
                    vec![effect_name(id).into(), targets[0].display_name().into()],
                )
            } else {
                tr(
                    "commands.effect.clear.specific.success.multiple",
                    vec![effect_name(id).into(), (targets.len() as i32).into()],
                )
            };
            ctx.success(msg, true);
        }
    }
    Ok(count)
}

pub fn summon(ctx: &mut Ctx<'_>) -> R {
    let id = ctx.str("entity").unwrap_or("").to_owned();
    let path = id.strip_prefix("minecraft:").unwrap_or(&id).to_owned();
    let pos = ctx.position("pos").unwrap_or(ctx.src.pos);
    if pos[0].abs() >= 3.0e7 || pos[2].abs() >= 3.0e7 || pos[1].abs() >= 2.0e7 {
        return Err(CommandError::new("commands.summon.invalidPosition"));
    }
    let Some(kind) = crate::replication::mobs::MobKind::from_name(&path) else {
        return Err(CommandError::new("commands.summon.failed"));
    };
    // `SummonCommand.createEntity`: Peaceful refuses types not allowed in it.
    if kind.is_hostile() && crate::gamerules::of(ctx.src.world.id).difficulty() == 0 {
        return Err(CommandError::new("commands.summon.failed.peaceful"));
    }
    world_op(
        ctx,
        WorldOp::SpawnMob {
            kind,
            pos,
            reply: None,
        },
    )?;
    let name = Component::translatable(format!("entity.minecraft.{path}"), Vec::new());
    ctx.success(tr("commands.summon.success", vec![name.into()]), true);
    Ok(1)
}

// ---------------------------------------------------------------------------
// TeleportCommand.
// ---------------------------------------------------------------------------

/// `String.format(Locale.ROOT, "%f", v)`.
fn fmt_f(v: f64) -> String {
    format!("{v:.6}")
}

pub fn teleport(ctx: &mut Ctx<'_>) -> R {
    let targets = if ctx.arg("targets").is_some() {
        ctx.entities("targets")?
    } else {
        vec![ctx.source_player()?]
    };
    if ctx.arg("destination").is_some() {
        let dest = ctx.entity("destination")?;
        for t in &targets {
            player_op(ctx, t, PlayerOp::TeleportToPlayer(dest.entity))?;
        }
        let msg = if targets.len() == 1 {
            tr(
                "commands.teleport.success.entity.single",
                vec![targets[0].display_name().into(), dest.display_name().into()],
            )
        } else {
            tr(
                "commands.teleport.success.entity.multiple",
                vec![(targets.len() as i32).into(), dest.display_name().into()],
            )
        };
        ctx.success(msg, true);
        return Ok(targets.len() as i32);
    }
    let Some(pos) = ctx.position("location") else {
        return unsupported(ctx);
    };
    if pos[0].abs() >= 3.0e7 || pos[2].abs() >= 3.0e7 || pos[1].abs() >= 2.0e7 {
        return Err(CommandError::new("commands.teleport.invalidPosition"));
    }
    for t in &targets {
        player_op(ctx, t, PlayerOp::TeleportPos(pos))?;
        t.cell.set_pos(pos);
    }
    let coords = || -> Vec<Arg> { pos.iter().map(|v| Arg::Str(fmt_f(*v).into())).collect() };
    let msg = if targets.len() == 1 {
        let mut args = vec![targets[0].display_name().into()];
        args.extend(coords());
        tr("commands.teleport.success.location.single", args)
    } else {
        let mut args = vec![(targets.len() as i32).into()];
        args.extend(coords());
        tr("commands.teleport.success.location.multiple", args)
    };
    ctx.success(msg, true);
    Ok(targets.len() as i32)
}

// ---------------------------------------------------------------------------
// TimeCommand (26.3 world clocks).
// ---------------------------------------------------------------------------

/// What a `/time` invocation does once the clock state arrives.
#[derive(Clone, Debug)]
pub enum ClockOp {
    Set(i32),
    Marker(String),
    Add(i32),
    Pause(bool),
    QueryTime,
    QueryGameTime,
    QueryTimeline(String, bool),
}

/// `ClockTimeMarkers` of the overworld clock (`data/minecraft/timeline/
/// day.json` `time_markers`, period 24000).
fn marker_ticks(id: &str) -> Option<i64> {
    Some(match id {
        "minecraft:day" => 1000,
        "minecraft:noon" => 6000,
        "minecraft:night" => 13000,
        "minecraft:midnight" => 18000,
        "minecraft:roll_village_siege" => 18000,
        "minecraft:wake_up_from_sleep" => 0,
        _ => return None,
    })
}

const CLOCK: &str = "minecraft:overworld";

pub fn time(ctx: &mut Ctx<'_>) -> R {
    if ctx
        .arg("clock")
        .is_some_and(|c| *c != Value::Id(CLOCK.into()))
    {
        // Only the overworld clock exists in SmolMC worlds.
        return unsupported(ctx);
    }
    let op = if ctx.literal("set") {
        match ctx.int("time") {
            Some(t) => ClockOp::Set(t),
            None => ClockOp::Marker(ctx.str("timemarker").unwrap_or("").to_owned()),
        }
    } else if ctx.literal("add") {
        ClockOp::Add(ctx.int("time").unwrap_or(0))
    } else if ctx.literal("pause") {
        ClockOp::Pause(true)
    } else if ctx.literal("resume") {
        ClockOp::Pause(false)
    } else if ctx.literal("gametime") {
        ClockOp::QueryGameTime
    } else if ctx.literal("query") && ctx.arg("timeline").is_some() {
        ClockOp::QueryTimeline(
            ctx.str("timeline").unwrap_or("").to_owned(),
            ctx.literal("repetition"),
        )
    } else if ctx.literal("query") {
        ClockOp::QueryTime
    } else {
        return unsupported(ctx);
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    world_op(ctx, WorldOp::QueryClock { reply: tx })?;
    ctx.deferred.push(Deferred::Clock { rx, op });
    Ok(0)
}

/// Completes a `/time` command with the world's clock state.
pub fn finish_clock(ctx: &mut Ctx<'_>, state: crate::replication::ClockState, op: ClockOp) -> R {
    let clock = || -> Arg { CLOCK.into() };
    let set = |ctx: &Ctx<'_>, ticks: Option<i64>, paused: Option<bool>| {
        world_op(
            ctx,
            WorldOp::SetTimeFull {
                clock_id: ctx.svc.registries.clock_id,
                ticks,
                add: None,
                paused,
            },
        )
    };
    let wrap = |v: i64| (v % i64::from(i32::MAX)) as i32;
    match op {
        ClockOp::Set(t) => {
            if state.day_time == i64::from(t) {
                return Err(CommandError::with_args(
                    "commands.time.set.already_at_time",
                    vec![clock(), t.into()],
                ));
            }
            set(ctx, Some(i64::from(t)), None)?;
            ctx.success(
                tr("commands.time.set.absolute", vec![clock(), t.into()]),
                true,
            );
            Ok(t)
        }
        ClockOp::Marker(id) => {
            let Some(at) = marker_ticks(&id) else {
                return Err(CommandError::with_args(
                    "commands.time.no_time_marker_found",
                    vec![id.into(), clock()],
                ));
            };
            let cur = state.day_time;
            if cur.rem_euclid(24000) == at {
                return Err(CommandError::with_args(
                    "commands.time.set.already_at_time_marker",
                    vec![clock(), id.into()],
                ));
            }
            let d = at - cur.rem_euclid(24000);
            let next = cur + if d > 0 { d } else { 24000 + d };
            set(ctx, Some(next), None)?;
            ctx.success(
                tr("commands.time.set.time_marker", vec![clock(), id.into()]),
                true,
            );
            Ok(wrap(next))
        }
        ClockOp::Add(t) => {
            let next = (state.day_time + i64::from(t)).max(0);
            set(ctx, Some(next), None)?;
            ctx.success(
                tr("commands.time.set.absolute", vec![clock(), next.into()]),
                true,
            );
            Ok(wrap(next))
        }
        ClockOp::Pause(p) => {
            if state.paused == p {
                let key = if p {
                    "commands.time.pause.already_paused"
                } else {
                    "commands.time.pause.already_running"
                };
                return Err(CommandError::with_args(key, vec![clock()]));
            }
            set(ctx, None, Some(p))?;
            let key = if p {
                "commands.time.pause"
            } else {
                "commands.time.resume"
            };
            ctx.success(tr(key, vec![clock()]), true);
            Ok(1)
        }
        ClockOp::QueryTime => {
            ctx.success(
                tr(
                    "commands.time.query.absolute",
                    vec![clock(), state.day_time.into()],
                ),
                false,
            );
            Ok(wrap(state.day_time))
        }
        ClockOp::QueryGameTime => {
            ctx.success(
                tr("commands.time.query.gametime", vec![state.game_time.into()]),
                false,
            );
            Ok(wrap(state.game_time))
        }
        ClockOp::QueryTimeline(id, repetitions) => {
            if id != "minecraft:day" {
                return Err(CommandError::with_args(
                    "commands.time.wrong_timeline_for_clock",
                    vec![id.into(), clock()],
                ));
            }
            let (key, v) = if repetitions {
                (
                    "commands.time.query.timeline.repetitions",
                    state.day_time / 24000,
                )
            } else {
                (
                    "commands.time.query.timeline",
                    state.day_time.rem_euclid(24000),
                )
            };
            ctx.success(tr(key, vec![id.into(), v.into()]), false);
            Ok(wrap(v))
        }
    }
}

// ---------------------------------------------------------------------------
// TitleCommand.
// ---------------------------------------------------------------------------

fn component_packet(id: i32, nbt: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(nbt.len() + 2);
    smolmc_protocol_777::encode_varint(id, &mut p);
    p.extend_from_slice(nbt);
    p
}

pub fn title(ctx: &mut Ctx<'_>) -> R {
    let targets = ctx.players("targets")?;
    let n = targets.len() as i32;
    let (packet, single, multiple) = if ctx.literal("clear") {
        (
            wire::clear_titles(false),
            "commands.title.cleared.single",
            "commands.title.cleared.multiple",
        )
    } else if ctx.literal("reset") {
        (
            wire::clear_titles(true),
            "commands.title.reset.single",
            "commands.title.reset.multiple",
        )
    } else if ctx.literal("times") {
        (
            wire::set_titles_animation(
                ctx.int("fadeIn").unwrap_or(10),
                ctx.int("stay").unwrap_or(70),
                ctx.int("fadeOut").unwrap_or(20),
            ),
            "commands.title.times.single",
            "commands.title.times.multiple",
        )
    } else {
        let Some(Value::Component(nbt)) = ctx.arg("title").cloned() else {
            return unsupported(ctx);
        };
        // ClientboundSetTitleTextPacket 0x74, SetSubtitleText 0x72,
        // SetActionBarText 0x59.
        if ctx.literal("title") {
            (
                component_packet(0x74, &nbt),
                "commands.title.show.title.single",
                "commands.title.show.title.multiple",
            )
        } else if ctx.literal("subtitle") {
            (
                component_packet(0x72, &nbt),
                "commands.title.show.subtitle.single",
                "commands.title.show.subtitle.multiple",
            )
        } else {
            (
                component_packet(0x59, &nbt),
                "commands.title.show.actionbar.single",
                "commands.title.show.actionbar.multiple",
            )
        }
    };
    for t in &targets {
        ctx.send_to(t, packet.clone());
    }
    let msg = if n == 1 {
        tr(single, vec![targets[0].display_name().into()])
    } else {
        tr(multiple, vec![n.into()])
    };
    ctx.success(msg, true);
    Ok(n)
}

// ---------------------------------------------------------------------------
// BossBarCommands (server-wide custom boss bars).
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Bar {
    uuid: [u8; 16],
    name: Box<[u8]>,
    value: i32,
    max: i32,
    color: i32,
    style: i32,
    visible: bool,
    players: Vec<Target>,
}

#[derive(Default)]
pub struct BossBars {
    bars: Mutex<BTreeMap<String, Bar>>,
}

const BAR_COLORS: [&str; 7] = ["pink", "blue", "red", "green", "yellow", "purple", "white"];
const BAR_STYLES: [&str; 5] = [
    "progress",
    "notched_6",
    "notched_10",
    "notched_12",
    "notched_20",
];
const BAR_TEXT_COLORS: [Color; 7] = [
    Color::LightPurple,
    Color::Blue,
    Color::Red,
    Color::Green,
    Color::Yellow,
    Color::DarkPurple,
    Color::White,
];

impl Bar {
    /// `CustomBossEvent.getDisplayName`.
    fn display(&self, id: &str) -> Component {
        tr(
            "chat.square_brackets",
            vec![Component::raw(self.name.clone()).into()],
        )
        .color(BAR_TEXT_COLORS[self.color as usize])
        .hover(Hover::ShowText(Box::new(Component::literal(id.to_owned()))))
        .insertion(id.to_owned())
    }
    fn progress(&self) -> f32 {
        if self.max <= 0 {
            0.0
        } else {
            (self.value as f32 / self.max as f32).clamp(0.0, 1.0)
        }
    }
    fn add_packet(&self) -> Vec<u8> {
        let mut e = smolmc_protocol_777::login::Encoder::new(0x09);
        e.raw(&self.uuid);
        e.varint(0);
        e.raw(&self.name);
        e.raw(&self.progress().to_be_bytes());
        e.varint(self.color);
        e.varint(self.style);
        e.byte(0);
        e.finish()
    }
}

/// `ClientboundBossEventPacket` operations other than ADD/REMOVE.
fn bar_update_name(bar: &Bar) -> Vec<u8> {
    let mut e = smolmc_protocol_777::login::Encoder::new(0x09);
    e.raw(&bar.uuid);
    e.varint(3);
    e.raw(&bar.name);
    e.finish()
}
fn bar_update_style(bar: &Bar) -> Vec<u8> {
    let mut e = smolmc_protocol_777::login::Encoder::new(0x09);
    e.raw(&bar.uuid);
    e.varint(4);
    e.varint(bar.color);
    e.varint(bar.style);
    e.finish()
}

fn bar_uuid(id: &str) -> [u8; 16] {
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x9e37_79b9_7f4a_7c15;
    for &b in id.as_bytes() {
        h1 = (h1 ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        h2 = (h2 ^ u64::from(b)).wrapping_mul(0xff51_afd7_ed55_8ccd);
    }
    let mut u = [0u8; 16];
    u[..8].copy_from_slice(&h1.to_be_bytes());
    u[8..].copy_from_slice(&h2.to_be_bytes());
    u[6] = (u[6] & 0x0f) | 0x40;
    u[8] = (u[8] & 0x3f) | 0x80;
    u
}

impl BossBars {
    /// Packets that show `uuid`'s bars after a (re)join
    /// (`CustomBossEvent.onPlayerConnect`).
    pub fn on_join(&self, uuid: [u8; 16]) -> Vec<Vec<u8>> {
        let bars = self.bars.lock().unwrap();
        bars.values()
            .filter(|b| b.visible && b.players.iter().any(|p| p.uuid == uuid))
            .map(Bar::add_packet)
            .collect()
    }
}

pub fn bossbar(ctx: &mut Ctx<'_>) -> R {
    let id = ctx.str("id").map(str::to_owned).unwrap_or_default();
    let svc = ctx.svc;
    if ctx.literal("list") {
        let bars = svc.commands.bossbars.bars.lock().unwrap();
        if bars.is_empty() {
            drop(bars);
            ctx.success(Component::key("commands.bossbar.list.bars.none"), false);
            return Ok(0);
        }
        let mut list = Component::empty();
        for (i, (k, b)) in bars.iter().enumerate() {
            if i > 0 {
                list.push(Component::literal(", ").color(Color::Gray));
            }
            list.push(b.display(k));
        }
        let n = bars.len() as i32;
        drop(bars);
        ctx.success(
            tr(
                "commands.bossbar.list.bars.some",
                vec![n.into(), list.into()],
            ),
            false,
        );
        return Ok(n);
    }
    if ctx.literal("add") {
        let Some(Value::Component(name)) = ctx.arg("name").cloned() else {
            return unsupported(ctx);
        };
        let mut bars = svc.commands.bossbars.bars.lock().unwrap();
        if bars.contains_key(&id) {
            return Err(CommandError::with_args(
                "commands.bossbar.create.failed",
                vec![id.into()],
            ));
        }
        let bar = Bar {
            uuid: bar_uuid(&id),
            name,
            value: 0,
            max: 100,
            color: 6,
            style: 0,
            visible: true,
            players: Vec::new(),
        };
        let display = bar.display(&id);
        bars.insert(id, bar);
        let n = bars.len() as i32;
        drop(bars);
        ctx.success(
            tr("commands.bossbar.create.success", vec![display.into()]),
            true,
        );
        return Ok(n);
    }
    let mut bars = svc.commands.bossbars.bars.lock().unwrap();
    let Some(bar) = bars.get_mut(&id) else {
        return Err(CommandError::with_args(
            "commands.bossbar.unknown",
            vec![id.into()],
        ));
    };
    let display = bar.display(&id);
    let mut notify: Vec<(Target, Vec<u8>)> = Vec::new();
    let result = if ctx.literal("remove") {
        for p in &bar.players {
            notify.push((p.clone(), wire::boss_event_remove(&bar.uuid)));
        }
        bars.remove(&id);
        let n = bars.len() as i32;
        drop(bars);
        for (t, p) in notify {
            ctx.send_to(&t, p);
        }
        ctx.success(
            tr("commands.bossbar.remove.success", vec![display.into()]),
            true,
        );
        return Ok(n);
    } else if ctx.literal("get") {
        let (key, v): (&str, Arg) = if ctx.literal("value") {
            ("commands.bossbar.get.value", bar.value.into())
        } else if ctx.literal("max") {
            ("commands.bossbar.get.max", bar.max.into())
        } else if ctx.literal("visible") {
            let key = if bar.visible {
                "commands.bossbar.get.visible.visible"
            } else {
                "commands.bossbar.get.visible.hidden"
            };
            drop(bars);
            ctx.success(tr(key, vec![display.into()]), false);
            return Ok(1);
        } else {
            let n = bar.players.len() as i32;
            drop(bars);
            if n == 0 {
                ctx.success(
                    tr("commands.bossbar.get.players.none", vec![display.into()]),
                    false,
                );
            } else {
                ctx.success(
                    tr(
                        "commands.bossbar.get.players.some",
                        vec![display.into(), n.into(), Component::empty().into()],
                    ),
                    false,
                );
            }
            return Ok(n);
        };
        let r = match &v {
            Arg::Int(i) => *i,
            _ => 0,
        };
        drop(bars);
        ctx.success(tr(key, vec![display.into(), v]), false);
        return Ok(r);
    } else if ctx.literal("value") {
        let v = ctx.int("value").unwrap_or(0);
        if bar.value == v {
            return Err(CommandError::new("commands.bossbar.set.value.unchanged"));
        }
        bar.value = v;
        for p in &bar.players {
            notify.push((
                p.clone(),
                wire::boss_event_progress(&bar.uuid, bar.progress()),
            ));
        }
        (
            tr(
                "commands.bossbar.set.value.success",
                vec![display.into(), v.into()],
            ),
            v,
        )
    } else if ctx.literal("max") {
        let v = ctx.int("max").unwrap_or(1);
        if bar.max == v {
            return Err(CommandError::new("commands.bossbar.set.max.unchanged"));
        }
        bar.max = v;
        for p in &bar.players {
            notify.push((
                p.clone(),
                wire::boss_event_progress(&bar.uuid, bar.progress()),
            ));
        }
        (
            tr(
                "commands.bossbar.set.max.success",
                vec![display.into(), v.into()],
            ),
            v,
        )
    } else if ctx.literal("color") {
        let c = BAR_COLORS.iter().position(|c| ctx.literal(c)).unwrap_or(6) as i32;
        if bar.color == c {
            return Err(CommandError::new("commands.bossbar.set.color.unchanged"));
        }
        bar.color = c;
        for p in &bar.players {
            notify.push((p.clone(), bar_update_style(bar)));
        }
        (
            tr(
                "commands.bossbar.set.color.success",
                vec![bar.display(&id).into()],
            ),
            0,
        )
    } else if ctx.literal("style") {
        let s = BAR_STYLES.iter().position(|s| ctx.literal(s)).unwrap_or(0) as i32;
        if bar.style == s {
            return Err(CommandError::new("commands.bossbar.set.style.unchanged"));
        }
        bar.style = s;
        for p in &bar.players {
            notify.push((p.clone(), bar_update_style(bar)));
        }
        (
            tr("commands.bossbar.set.style.success", vec![display.into()]),
            0,
        )
    } else if ctx.literal("name") {
        let Some(Value::Component(name)) = ctx.arg("name").cloned() else {
            return unsupported(ctx);
        };
        if bar.name == name {
            return Err(CommandError::new("commands.bossbar.set.name.unchanged"));
        }
        bar.name = name;
        for p in &bar.players {
            notify.push((p.clone(), bar_update_name(bar)));
        }
        (
            tr(
                "commands.bossbar.set.name.success",
                vec![bar.display(&id).into()],
            ),
            0,
        )
    } else if ctx.literal("visible") {
        let v = ctx.bool("visible").unwrap_or(true);
        if bar.visible == v {
            let key = if v {
                "commands.bossbar.set.visibility.unchanged.visible"
            } else {
                "commands.bossbar.set.visibility.unchanged.hidden"
            };
            return Err(CommandError::new(key));
        }
        bar.visible = v;
        for p in &bar.players {
            let pkt = if v {
                bar.add_packet()
            } else {
                wire::boss_event_remove(&bar.uuid)
            };
            notify.push((p.clone(), pkt));
        }
        let key = if v {
            "commands.bossbar.set.visible.success.visible"
        } else {
            "commands.bossbar.set.visible.success.hidden"
        };
        (tr(key, vec![display.into()]), 0)
    } else if ctx.literal("players") {
        drop(bars);
        let targets = if ctx.arg("targets").is_some() {
            ctx.players("targets")?
        } else {
            Vec::new()
        };
        let mut bars = svc.commands.bossbars.bars.lock().unwrap();
        let Some(bar) = bars.get_mut(&id) else {
            return Err(CommandError::with_args(
                "commands.bossbar.unknown",
                vec![id.into()],
            ));
        };
        let same = bar.players.len() == targets.len()
            && targets
                .iter()
                .all(|t| bar.players.iter().any(|p| p.uuid == t.uuid));
        if same {
            return Err(CommandError::new("commands.bossbar.set.players.unchanged"));
        }
        for p in &bar.players {
            if !targets.iter().any(|t| t.uuid == p.uuid) {
                notify.push((p.clone(), wire::boss_event_remove(&bar.uuid)));
            }
        }
        for t in &targets {
            if !bar.players.iter().any(|p| p.uuid == t.uuid) && bar.visible {
                notify.push((t.clone(), bar.add_packet()));
            }
        }
        bar.players = targets.clone();
        let n = targets.len() as i32;
        let display = bar.display(&id);
        drop(bars);
        for (t, p) in notify {
            ctx.send_to(&t, p);
        }
        let msg = if n == 0 {
            tr(
                "commands.bossbar.set.players.success.none",
                vec![display.into()],
            )
        } else {
            let mut list = Component::empty();
            for (i, t) in targets.iter().enumerate() {
                if i > 0 {
                    list.push(Component::literal(", ").color(Color::Gray));
                }
                list.push(t.display_name());
            }
            tr(
                "commands.bossbar.set.players.success.some",
                vec![display.into(), n.into(), list.into()],
            )
        };
        ctx.success(msg, true);
        return Ok(n);
    } else {
        return unsupported(ctx);
    };
    drop(bars);
    for (t, p) in notify {
        ctx.send_to(&t, p);
    }
    let (msg, r) = result;
    ctx.success(msg, true);
    Ok(r)
}

// ---------------------------------------------------------------------------
// ScoreboardCommand (dummy objectives, sidebar display, player scores).
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Objective {
    display: String,
    scores: BTreeMap<String, i32>,
}

#[derive(Default)]
pub struct Scoreboard {
    state: Mutex<(BTreeMap<String, Objective>, Option<String>)>,
}

impl Scoreboard {
    fn sidebar(&self) -> Option<(String, Vec<(String, i32)>)> {
        let s = self.state.lock().unwrap();
        let name = s.1.as_ref()?;
        let o = s.0.get(name)?;
        let mut lines: Vec<(String, i32)> = o.scores.iter().map(|(k, v)| (k.clone(), *v)).collect();
        lines.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        lines.truncate(15);
        Some((o.display.clone(), lines))
    }
}

fn holders(ctx: &Ctx<'_>, name: &str) -> Result<Vec<String>, CommandError> {
    match ctx.arg(name) {
        Some(Value::ScoreHolder(ScoreHolder::Name(n))) => Ok(vec![n.clone()]),
        Some(Value::ScoreHolder(ScoreHolder::Selector(sel))) => {
            let found = select(ctx, sel);
            if found.is_empty() {
                return Err(CommandError::new("argument.entity.notfound.entity"));
            }
            Ok(found.into_iter().map(|t| t.name.to_string()).collect())
        }
        Some(Value::ScoreHolder(ScoreHolder::Star)) => {
            let s = ctx.svc.commands.scoreboard.state.lock().unwrap();
            let mut all: Vec<String> =
                s.0.values()
                    .flat_map(|o| o.scores.keys().cloned())
                    .collect();
            all.sort();
            all.dedup();
            if all.is_empty() {
                return Err(CommandError::new("argument.scoreHolder.empty"));
            }
            Ok(all)
        }
        _ => Err(CommandError::new("argument.scoreHolder.empty")),
    }
}

fn push_sidebar(ctx: &Ctx<'_>) {
    let (title, lines) = ctx.svc.commands.scoreboard.sidebar().unwrap_or_default();
    let _ = world_op(ctx, WorldOp::SetScoreboard { title, lines });
}

pub fn scoreboard(ctx: &mut Ctx<'_>) -> R {
    let obj = ctx.str("objective").map(str::to_owned);
    let sb = &ctx.svc.commands.scoreboard;
    if ctx.literal("objectives") {
        if ctx.literal("add") {
            let name = obj.unwrap_or_default();
            let criteria = ctx.str("criteria").unwrap_or("dummy");
            if criteria != "dummy" {
                return unsupported(ctx);
            }
            let display = match ctx.arg("displayName") {
                Some(Value::Component(_)) => ctx
                    .raw("displayName")
                    .unwrap_or(&name)
                    .trim_matches('"')
                    .to_owned(),
                _ => name.clone(),
            };
            let mut s = sb.state.lock().unwrap();
            if s.0.contains_key(&name) {
                return Err(CommandError::new(
                    "commands.scoreboard.objectives.add.duplicate",
                ));
            }
            s.0.insert(
                name.clone(),
                Objective {
                    display,
                    scores: BTreeMap::new(),
                },
            );
            let n = s.0.len() as i32;
            drop(s);
            let shown = tr("chat.square_brackets", vec![Arg::Str(name.into())]);
            ctx.success(
                tr(
                    "commands.scoreboard.objectives.add.success",
                    vec![shown.into()],
                ),
                true,
            );
            return Ok(n);
        }
        if ctx.literal("remove") {
            let name = obj.unwrap_or_default();
            let mut s = sb.state.lock().unwrap();
            if s.0.remove(&name).is_none() {
                return Err(CommandError::with_args(
                    "arguments.objective.notFound",
                    vec![name.into()],
                ));
            }
            let was_shown = s.1.as_deref() == Some(&name);
            if was_shown {
                s.1 = None;
            }
            let n = s.0.len() as i32;
            drop(s);
            if was_shown {
                push_sidebar(ctx);
            }
            let shown = tr("chat.square_brackets", vec![Arg::Str(name.into())]);
            ctx.success(
                tr(
                    "commands.scoreboard.objectives.remove.success",
                    vec![shown.into()],
                ),
                true,
            );
            return Ok(n);
        }
        if ctx.literal("setdisplay") {
            let slot = ctx.str("slot").unwrap_or("");
            if slot != "sidebar" {
                return unsupported(ctx);
            }
            let mut s = sb.state.lock().unwrap();
            match obj {
                None => {
                    if s.1.is_none() {
                        return Err(CommandError::new(
                            "commands.scoreboard.objectives.display.alreadyEmpty",
                        ));
                    }
                    s.1 = None;
                    drop(s);
                    push_sidebar(ctx);
                    ctx.success(
                        tr(
                            "commands.scoreboard.objectives.display.cleared",
                            vec!["sidebar".into()],
                        ),
                        true,
                    );
                }
                Some(name) => {
                    if !s.0.contains_key(&name) {
                        return Err(CommandError::with_args(
                            "arguments.objective.notFound",
                            vec![name.into()],
                        ));
                    }
                    if s.1.as_deref() == Some(&name) {
                        return Err(CommandError::new(
                            "commands.scoreboard.objectives.display.alreadySet",
                        ));
                    }
                    s.1 = Some(name.clone());
                    drop(s);
                    push_sidebar(ctx);
                    let shown = tr("chat.square_brackets", vec![Arg::Str(name.into())]);
                    ctx.success(
                        tr(
                            "commands.scoreboard.objectives.display.set",
                            vec!["sidebar".into(), shown.into()],
                        ),
                        true,
                    );
                }
            }
            return Ok(0);
        }
        return unsupported(ctx);
    }
    if !ctx.literal("players") {
        return unsupported(ctx);
    }
    let name = obj.unwrap_or_default();
    let op = if ctx.literal("set") {
        1
    } else if ctx.literal("add") {
        2
    } else if ctx.literal("remove") {
        3
    } else if ctx.literal("get") {
        4
    } else if ctx.literal("reset") {
        5
    } else {
        return unsupported(ctx);
    };
    let targets = holders(ctx, "targets").or_else(|_| holders(ctx, "target"))?;
    let score = ctx.int("score").unwrap_or(0);
    let mut s = sb.state.lock().unwrap();
    if op == 5 && ctx.arg("objective").is_none() {
        for o in s.0.values_mut() {
            for t in &targets {
                o.scores.remove(t);
            }
        }
        drop(s);
        push_sidebar(ctx);
        let msg = if targets.len() == 1 {
            tr(
                "commands.scoreboard.players.reset.all.single",
                vec![targets[0].clone().into()],
            )
        } else {
            tr(
                "commands.scoreboard.players.reset.all.multiple",
                vec![(targets.len() as i32).into()],
            )
        };
        ctx.success(msg, true);
        return Ok(targets.len() as i32);
    }
    let Some(o) = s.0.get_mut(&name) else {
        return Err(CommandError::with_args(
            "arguments.objective.notFound",
            vec![name.into()],
        ));
    };
    let shown = || tr("chat.square_brackets", vec![Arg::Str(name.clone().into())]);
    if op == 4 {
        let t = &targets[0];
        let Some(v) = o.scores.get(t).copied() else {
            return Err(CommandError::with_args(
                "commands.scoreboard.players.get.null",
                vec![name.clone().into(), t.clone().into()],
            ));
        };
        drop(s);
        ctx.success(
            tr(
                "commands.scoreboard.players.get.success",
                vec![t.clone().into(), v.into(), shown().into()],
            ),
            false,
        );
        return Ok(v);
    }
    let mut total = 0;
    for t in &targets {
        match op {
            1 => {
                o.scores.insert(t.clone(), score);
                total += score;
            }
            2 | 3 => {
                let delta = if op == 2 { score } else { -score };
                let v = o.scores.entry(t.clone()).or_insert(0);
                *v = v.wrapping_add(delta);
                total += *v;
            }
            _ => {
                o.scores.remove(t);
            }
        }
    }
    drop(s);
    push_sidebar(ctx);
    let n = targets.len();
    let (single, multiple) = match op {
        1 => (
            "commands.scoreboard.players.set.success.single",
            "commands.scoreboard.players.set.success.multiple",
        ),
        2 => (
            "commands.scoreboard.players.add.success.single",
            "commands.scoreboard.players.add.success.multiple",
        ),
        3 => (
            "commands.scoreboard.players.remove.success.single",
            "commands.scoreboard.players.remove.success.multiple",
        ),
        _ => (
            "commands.scoreboard.players.reset.specific.single",
            "commands.scoreboard.players.reset.specific.multiple",
        ),
    };
    let msg = match (op, n) {
        (5, 1) => tr(single, vec![shown().into(), targets[0].clone().into()]),
        (5, _) => tr(multiple, vec![shown().into(), (n as i32).into()]),
        (_, 1) => tr(
            single,
            vec![shown().into(), targets[0].clone().into(), total.into()],
        ),
        _ => tr(
            multiple,
            vec![shown().into(), (n as i32).into(), score.into()],
        ),
    };
    ctx.success(msg, true);
    Ok(total)
}

// ---------------------------------------------------------------------------
// SmolMC `/world` (not a vanilla command).
// ---------------------------------------------------------------------------

/// `/world info|list|reset` for the source's world instance. Replies keep
/// SmolMC's `[System]` prefix: there is no vanilla key for them.
pub fn world(ctx: &mut Ctx<'_>) -> R {
    let mut words = ctx.input.split(' ').skip(1);
    match (words.next(), words.next()) {
        (Some("info"), None) => {
            let (tx, rx) = tokio::sync::oneshot::channel();
            world_op(ctx, WorldOp::WorldInfo { reply: tx })?;
            ctx.deferred.push(Deferred::WorldInfo {
                rx,
                world: ctx.src.world,
            });
            Ok(1)
        }
        (Some("list"), None) => {
            let list = ctx.svc.worlds.list();
            let desc: Vec<String> = list
                .iter()
                .map(|w| format!("#{}:g{}", w.id.0, w.generation))
                .collect();
            ctx.system(Component::literal(format!(
                "[System] Worlds: {}",
                desc.join(", ")
            )));
            Ok(list.len() as i32)
        }
        (Some("reset"), None) => {
            let _ = ctx.svc.worlds.reset(ctx.src.world);
            ctx.success(Component::literal("[System] Requested world reset."), true);
            Ok(1)
        }
        _ => Err(CommandError::new("command.unknown.argument")),
    }
}

/// Completes `/world info`.
pub fn finish_world_info(
    ctx: &mut Ctx<'_>,
    world: smolmc_world::WorldHandle,
    (players, mobs, ticks): (usize, usize, i64),
) {
    ctx.system(Component::literal(format!(
        "[System] World #{} (gen {}): {players} players, {mobs} mobs, time={ticks}",
        world.id.0, world.generation
    )));
}
