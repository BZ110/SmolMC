//! Command implementations. Each handler mirrors the vanilla command class
//! named in its doc comment (`unz/net/minecraft/server/commands/`), using
//! SmolMC's world/player control paths for the effect.
use super::args::Value;
use super::ops::Target;
use super::selector::{Filter, Order, Selector};
use super::tree::{Kind, ROOT, graph};
use super::{CommandError, Ctx, Deferred, registries, tr};
use crate::replication::{PlayerOp, VehicleRef, WorldOp};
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
            // `EntitySelectorOptions` `team`: the team name, "" for none.
            Filter::Team(n, inv) => {
                let team = ctx.svc.commands.scores.team_name(&t.name);
                (team.as_deref().unwrap_or("") == &**n) != *inv
            }
            Filter::Type(ty, inv) => (ty == "player") != *inv,
            Filter::TypeTag(_, inv) | Filter::Unmodelled(inv) => *inv,
            // `EntitySelectorOptions` `tag`: "" matches an entity without tags.
            Filter::Tag(tag, inv) => {
                let has = ctx.svc.commands.scores.has_tag(t.uuid, tag);
                (if tag.is_empty() { !has } else { has }) != *inv
            }
            Filter::Scores(expected) => ctx.svc.commands.scores.read(|st| {
                expected.iter().all(|(objective, min, max)| {
                    st.objective_id(objective)
                        .and_then(|o| st.score(&t.name, o))
                        .is_some_and(|(v, _)| {
                            let v = i64::from(v);
                            min.is_none_or(|m| v >= m) && max.is_none_or(|m| v <= m)
                        })
                })
            }),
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

pub(super) fn profiles(ctx: &Ctx<'_>, name: &str) -> Result<Vec<([u8; 16], String)>, CommandError> {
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
            vec![n.into(), ctx.svc.max_players().into(), names.into()],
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
pub(super) fn item_spec(raw: &str) -> (String, u8) {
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

/// `ItemStack.getDisplayName`: `[name]` (italic for a custom name) in
/// the rarity color with a `show_item` hover.
pub(crate) fn stack_display(id: &str, item: Item) -> Component {
    let Some(name) = item.custom_name() else {
        return item_display(id);
    };
    // `ItemStack.getRarity`: enchanted stacks move up one rarity.
    let rarity = item.patch().and_then(|p| p.rarity()).unwrap_or(0);
    let rarity = if item.enchantments().is_empty() {
        rarity
    } else {
        match rarity {
            0 | 1 => 2,
            _ => 3,
        }
    };
    let color = match rarity {
        1 => Color::Yellow,
        2 => Color::Aqua,
        3 => Color::LightPurple,
        _ => Color::White,
    };
    tr(
        "chat.square_brackets",
        vec![
            Component::empty()
                .append(Component::raw(name.into()))
                .italic()
                .into(),
        ],
    )
    .color(color)
    .hover(Hover::ShowItem {
        id: id.to_owned().into(),
        count: 1,
    })
}

pub fn give(ctx: &mut Ctx<'_>) -> R {
    let raw = ctx.str("item").unwrap_or("").to_owned();
    let (id, potion_kind) = item_spec(&raw);
    let count = ctx.int("count").unwrap_or(1);
    let targets = ctx.players("targets")?;
    // `ItemInput.createItemStack(1)`.
    let Ok(proto) = super::item_arg::parse(&raw).and_then(|i| i.create(1)) else {
        // An item SmolMC's inventory model cannot hold.
        return unsupported(ctx);
    };
    let max = i32::from(proto.max_count().max(1));
    if count > max * 100 {
        return Err(CommandError::with_args(
            "commands.give.failed.toomanyitems",
            vec![(max * 100).into(), stack_display(&id, proto).into()],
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
                stack_display(&id, proto).into(),
                targets[0].display_name().into(),
            ],
        )
    } else {
        tr(
            "commands.give.success.multiple",
            vec![
                count.into(),
                stack_display(&id, proto).into(),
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
            // `Inventory.clearOrCountMatchingItems`: a limit of 0 only
            // counts every match.
            total += if max > 0 { n.min(max) } else { n };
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
    let mut count = 0usize;
    let mut name = None;
    if ctx.arg("targets").is_some() {
        // `EntityArgument`: online players first.
        if let Ok(targets) = ctx.entities("targets") {
            for t in &targets {
                player_op(ctx, t, PlayerOp::Kill)?;
            }
            if targets.len() == 1 {
                name = Some(targets[0].display_name());
            }
            count += targets.len();
        }
        // …then mobs for `@e[type=<mob>]` filters
        // (`EntitySelectorOptions`). `KillCommand` messages on the total:
        // one entity -> `success.single` with its display name, otherwise
        // `success.multiple[size]`. The mob count only exists once the
        // world replies, so the message is deferred.
        let mut rxs = Vec::new();
        if let Some(sel) = ctx.selector("targets") {
            for f in &sel.filters {
                if let Filter::Type(path, false) = f
                    && path.as_str() != "player"
                    && let Some(kind) = crate::replication::mobs::MobKind::from_name(path)
                {
                    let (tx, rx) = tokio::sync::oneshot::channel();
                    world_op(
                        ctx,
                        WorldOp::KillMobs {
                            kind,
                            reply: Some(tx),
                        },
                    )?;
                    rxs.push(rx);
                }
            }
        }
        if !rxs.is_empty() {
            ctx.deferred.push(Deferred::Kill {
                rxs,
                players: count,
                name: name.take(),
            });
            return Ok(count.max(1) as i32);
        }
        if count == 0 {
            return Err(CommandError::new("argument.entity.notfound.entity"));
        }
    } else {
        let t = ctx.source_player()?;
        player_op(ctx, &t, PlayerOp::Kill)?;
        count = 1;
        name = Some(t.display_name());
    }
    let msg = if count == 1
        && let Some(name) = name
    {
        tr("commands.kill.success.single", vec![name.into()])
    } else {
        tr(
            "commands.kill.success.multiple",
            vec![(count.max(1) as i32).into()],
        )
    };
    ctx.success(msg, true);
    Ok(count.max(1) as i32)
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
        // `EffectCommands.giveEffect`: `hideParticles` inverts to the
        // instance's `showsParticles`, and the 5-arg constructor sets
        // `showIcon = visible`.
        let particles = !ctx.bool("hideParticles").unwrap_or(false);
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
                    show_particles: particles,
                    show_icon: particles,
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

/// `Motion` of a summon tag (`Entity.load`: three doubles).
fn motion(nbt: Option<&Value>) -> [f64; 3] {
    let Some(Value::Nbt(tag)) = nbt else {
        return [0.; 3];
    };
    match tag.get("Motion") {
        Some(super::snbt::Tag::List(v)) if v.len() == 3 => {
            let mut out = [0.; 3];
            for (o, t) in out.iter_mut().zip(v) {
                *o = match t {
                    super::snbt::Tag::Double(d) => *d,
                    super::snbt::Tag::Float(f) => f64::from(*f),
                    _ => 0.,
                };
            }
            if out.iter().all(|v| v.is_finite() && v.abs() <= 10.) {
                out
            } else {
                [0.; 3]
            }
        }
        _ => [0.; 3],
    }
}

/// `TamableAnimal` owner UUID from a summon tag: `Owner:[I;...]` holds four
/// big-endian ints, most significant first (`UUIDUtil.uuidToIntArray`).
fn owner_uuid(nbt: Option<&Value>) -> Option<[u8; 16]> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    uuid_from_tag(tag)
}

fn uuid_from_tag(tag: &super::snbt::Tag) -> Option<[u8; 16]> {
    uuid_from_tag_key(tag, "Owner")
}

/// A `UUID:[I;..]` / `Owner:[I;..]` tag: four big-endian ints, most
/// significant first (`UUIDUtil.uuidToIntArray`).
fn uuid_from_tag_key(tag: &super::snbt::Tag, key: &str) -> Option<[u8; 16]> {
    let Some(super::snbt::Tag::IntArray(w)) = tag.get(key) else {
        return None;
    };
    if w.len() != 4 {
        return None;
    }
    let mut u = [0u8; 16];
    for (i, word) in w.iter().enumerate() {
        u[i * 4..][..4].copy_from_slice(&word.to_be_bytes());
    }
    Some(u)
}

/// `Entity.UUID`: a fixed UUID recorded on a mob so a projectile's `Owner`
/// UUID resolves back to it.
fn fixed_uuid(nbt: Option<&Value>) -> Option<[u8; 16]> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    uuid_from_tag_key(tag, "UUID")
}

/// `Entity.noAi`: `NoAI:1b` (any non-zero numeric).
fn no_ai(nbt: Option<&Value>) -> bool {
    match nbt {
        Some(Value::Nbt(tag)) => tag.get("NoAI").is_some_and(snbt_nonzero),
        _ => false,
    }
}

/// `Entity.noGravity`: `NoGravity:1b` (any non-zero numeric).
fn no_gravity(nbt: Option<&Value>) -> bool {
    match nbt {
        Some(Value::Nbt(tag)) => tag.get("NoGravity").is_some_and(snbt_nonzero),
        _ => false,
    }
}

/// `ShulkerBullet.readAdditionalSaveData`: the `Target` UUID (the victim the
/// bullet homes at).
fn target_uuid(nbt: Option<&Value>) -> Option<[u8; 16]> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    uuid_from_tag_key(tag, "Target")
}

/// `ShulkerBullet` `TXD/TYD/TZD` (the homing `targetDelta`, doubles).
fn bullet_target_delta(nbt: Option<&Value>) -> [f64; 3] {
    let Some(Value::Nbt(tag)) = nbt else {
        return [0.0; 3];
    };
    let read = |key: &str| -> f64 {
        match tag.get(key) {
            Some(super::snbt::Tag::Double(d)) if d.is_finite() => *d,
            Some(super::snbt::Tag::Float(f)) => f64::from(*f),
            _ => 0.0,
        }
    };
    [read("TXD"), read("TYD"), read("TZD")]
}

/// `NeutralMob.readPersistentAngerSaveData`: `AngerTime` (int ticks) +
/// `angry_at` (UUID). `None` when either is absent.
fn anger_nbt(nbt: Option<&Value>) -> Option<([u8; 16], i32)> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    let ticks = match tag.get("AngerTime") {
        Some(super::snbt::Tag::Int(v)) => *v,
        Some(super::snbt::Tag::Short(v)) => i32::from(*v),
        Some(super::snbt::Tag::Byte(v)) => i32::from(*v),
        Some(super::snbt::Tag::Long(v)) => *v as i32,
        _ => return None,
    };
    let target = uuid_from_tag_key(tag, "angry_at")?;
    Some((target, ticks))
}

/// Reads an integer NBT tag (`Air`, `Moistness`) across the numeric tag
/// widths. `None` when absent.
fn nbt_int(tag_key: &str, nbt: Option<&Value>) -> Option<i32> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    match tag.get(tag_key) {
        Some(super::snbt::Tag::Int(v)) => Some(*v),
        Some(super::snbt::Tag::Short(v)) => Some(i32::from(*v)),
        Some(super::snbt::Tag::Byte(v)) => Some(i32::from(*v)),
        Some(super::snbt::Tag::Long(v)) => Some(*v as i32),
        _ => None,
    }
}

/// `AbstractHurtingProjectile.accelerationPower` (`acceleration_power`, a
/// double; default 0). Clamped to the finite `±10` range like `motion`.
fn acceleration_power(nbt: Option<&Value>) -> f64 {
    let Some(Value::Nbt(tag)) = nbt else {
        return 0.0;
    };
    match tag.get("acceleration_power") {
        Some(super::snbt::Tag::Double(d)) => {
            if d.is_finite() && d.abs() <= 10.0 {
                *d
            } else {
                0.0
            }
        }
        Some(super::snbt::Tag::Float(f)) => {
            let d = f64::from(*f);
            if d.is_finite() && d.abs() <= 10.0 {
                d
            } else {
                0.0
            }
        }
        _ => 0.0,
    }
}

/// The fields [`mob_nbt_from_snbt`] decodes: `Owner` UUID, fixed `UUID`,
/// `NoAI`, `NoGravity`, `Health`, and creeper flags.
type MobNbtFields = (
    Option<[u8; 16]>,
    Option<[u8; 16]>,
    bool,
    bool,
    Option<f32>,
    crate::replication::CreeperFlags,
    Option<i32>,
);

/// The mob-spawn NBT subset the service/control API honours, from a raw SNBT
/// string: `Owner` UUID, fixed `UUID`, `NoAI` and `NoGravity`.
pub(crate) fn mob_nbt_from_snbt(nbt: Option<&str>) -> MobNbtFields {
    let Some(s) = nbt else {
        return (None, None, false, false, None, Default::default(), None);
    };
    let mut r = super::reader::Reader::new(s);
    let Ok(tag) = super::snbt::parse_compound(&mut r) else {
        return (None, None, false, false, None, Default::default(), None);
    };
    (
        uuid_from_tag_key(&tag, "Owner"),
        uuid_from_tag_key(&tag, "UUID"),
        tag.get("NoAI").is_some_and(snbt_nonzero),
        tag.get("NoGravity").is_some_and(snbt_nonzero),
        health_from_tag(&tag),
        creeper_flags_from_tag(&tag),
        // `Entity.readAdditionalSaveData`: `getShortOr("Fire", 0)`.
        int_from_tag_key(&tag, "Fire"),
    )
}

/// `Creeper.readAdditionalSaveData`: `powered`, `ignited`, `Fuse` →
/// `maxSwell` and `ExplosionRadius` → blast radius.
fn creeper_flags_from_tag(tag: &super::snbt::Tag) -> crate::replication::CreeperFlags {
    let int_of = |t: Option<&super::snbt::Tag>| -> Option<i32> {
        match t {
            Some(super::snbt::Tag::Byte(b)) => Some(i32::from(*b)),
            Some(super::snbt::Tag::Short(s)) => Some(i32::from(*s)),
            Some(super::snbt::Tag::Int(i)) => Some(*i),
            Some(super::snbt::Tag::Long(l)) => Some(*l as i32),
            _ => None,
        }
    };
    crate::replication::CreeperFlags {
        powered: tag.get("powered").is_some_and(snbt_nonzero),
        ignited: tag.get("ignited").is_some_and(snbt_nonzero),
        fuse: int_of(tag.get("Fuse")),
        radius: int_of(tag.get("ExplosionRadius")).map(|r| r as f32),
    }
}

/// `Entity.readAdditionalSaveData`: `Health` (a float; absent keeps the
/// `Attributes` max).
/// An integer-ish NBT tag (`Entity.readAdditionalSaveData` `Fire` style:
/// `getShortOr` accepts byte/short/int/long).
fn int_from_tag_key(tag: &super::snbt::Tag, key: &str) -> Option<i32> {
    match tag.get(key) {
        Some(super::snbt::Tag::Int(i)) => Some(*i),
        Some(super::snbt::Tag::Short(s)) => Some(i32::from(*s)),
        Some(super::snbt::Tag::Byte(b)) => Some(i32::from(*b)),
        Some(super::snbt::Tag::Long(l)) => Some(*l as i32),
        _ => None,
    }
}

fn health_from_tag(tag: &super::snbt::Tag) -> Option<f32> {
    match tag.get("Health") {
        Some(super::snbt::Tag::Float(f)) => Some(*f),
        Some(super::snbt::Tag::Double(d)) => Some(*d as f32),
        Some(super::snbt::Tag::Int(i)) => Some(*i as f32),
        Some(super::snbt::Tag::Short(s)) => Some(f32::from(*s)),
        Some(super::snbt::Tag::Byte(b)) => Some(f32::from(*b)),
        _ => None,
    }
}

/// The console `/summon` `Health` tag.
fn health(nbt: Option<&Value>) -> Option<f32> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    health_from_tag(tag)
}

/// A world-simulated projectile (`/summon small_fireball`/`wither_skull`)
/// from a raw SNBT string, for the service/control API. `None` when `kind`
/// is not a summonable projectile.
pub(crate) fn summoned_from_snbt(
    kind: &str,
    nbt: Option<&str>,
) -> Option<crate::replication::Summoned> {
    let tag = nbt
        .and_then(|s| {
            let mut r = super::reader::Reader::new(s);
            super::snbt::parse_compound(&mut r).ok()
        })
        .unwrap_or(super::snbt::Tag::Compound(Vec::new()));
    summoned(kind, Some(&Value::Nbt(tag)))
}

/// The world-simulated entities `/summon` creates, with their NBT.
/// `Equipment.mainhand` of a summon tag: item id, count and the
/// `minecraft:enchantments` data component (the `/enchant` wire encoding).
/// `None` when the tag carries no usable mainhand stack.
pub(crate) fn equipment_from_nbt(nbt: Option<&Value>) -> Option<Item> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    let main = tag.get("equipment")?.get("mainhand")?;
    let id = main.get("id")?.as_str()?;
    let count = match main.get("count") {
        Some(super::snbt::Tag::Byte(b)) => *b,
        Some(super::snbt::Tag::Short(s)) => *s as i8,
        Some(super::snbt::Tag::Int(i)) => *i as i8,
        _ => 1,
    };
    let item = Item::named(id, count.max(1) as u8)?;
    let comps = main.get("components");
    let ench = comps.and_then(|c| c.get("minecraft:enchantments"));
    let mut list: Vec<(u8, u8)> = Vec::new();
    if let Some(super::snbt::Tag::Compound(kv)) = ench {
        for (k, v) in kv {
            let eid = smolmc_protocol_777::components::enchantment_id(k)
                .filter(|_| k.starts_with("minecraft:") || !k.contains(':'))?;
            let level = match v {
                super::snbt::Tag::Byte(b) => *b as u8,
                super::snbt::Tag::Short(s) => *s as u8,
                super::snbt::Tag::Int(i) => *i as u8,
                _ => 1,
            };
            list.push((eid, level.max(1)));
        }
    }
    let mut patch = smolmc_protocol_777::components::Builder::from_patch(item.patch());
    let mut changed = false;
    if !list.is_empty() {
        let mut value = Vec::with_capacity(1 + list.len() * 3);
        smolmc_protocol_777::encode_varint(list.len() as i32, &mut value);
        for (e, l) in list {
            smolmc_protocol_777::encode_varint(i32::from(e), &mut value);
            smolmc_protocol_777::encode_varint(i32::from(l), &mut value);
        }
        patch
            .set(smolmc_protocol_777::components::ty::ENCHANTMENTS, value)
            .ok()?;
        changed = true;
    }
    // `minecraft:custom_name`: the death message's `.item` reads it from
    // the attacker's main hand (`CombatTracker.getDeathMessage`).
    if let Some(name) = comps.and_then(|c| c.get("minecraft:custom_name")) {
        patch
            .set(
                smolmc_protocol_777::components::ty::CUSTOM_NAME,
                name.encode(),
            )
            .ok()?;
        changed = true;
    }
    if !changed {
        return Some(item);
    }
    let handle = smolmc_protocol_777::components::intern(patch.build())?;
    Item::with_components(item.id(), item.count(), item.damage(), handle)
}

/// `Equipment.mainhand` from a raw SNBT string (service/control API).
pub(crate) fn equipment_from_snbt(nbt: Option<&str>) -> Option<Item> {
    let mut r = super::reader::Reader::new(nbt?);
    let tag = super::snbt::parse_compound(&mut r).ok()?;
    equipment_from_nbt(Some(&Value::Nbt(tag)))
}

/// Body armor, `ArmorStand` flags, `ItemFrame`/`Painting` hang flags
/// (including the `Facing` 3D legacy data value, `ItemFrame.java:378`) and
/// `VehicleEntity` flags from a raw SNBT string (service/control API — the
/// same NBT `/summon` applies; `SummonCommand.createEntity`).
pub(crate) fn spawn_flags_from_snbt(
    nbt: Option<&str>,
) -> (
    Option<Item>,
    crate::replication::StandFlags,
    crate::replication::HangFlags,
    crate::replication::VehFlags,
) {
    let Some(nbt) = nbt else {
        return (
            None,
            crate::replication::StandFlags::default(),
            crate::replication::HangFlags::default(),
            crate::replication::VehFlags::default(),
        );
    };
    let mut r = super::reader::Reader::new(nbt);
    let Some(tag) = super::snbt::parse_compound(&mut r).ok() else {
        return (
            None,
            crate::replication::StandFlags::default(),
            crate::replication::HangFlags::default(),
            crate::replication::VehFlags::default(),
        );
    };
    let value = Value::Nbt(tag);
    let value = Some(&value);
    (
        body_from_nbt(value),
        stand_flags(value),
        hang_flags(value),
        veh_flags(value),
    )
}

/// `Equipment.body` of a summon tag (wolf armor, horse/nautilus armor, a
/// sulfur cube's swallowed block). `None` when the tag carries no body
/// stack. LIMIT: the body slot's enchantment components are not decoded
/// (no registered row asserts a body enchantment).
pub(crate) fn body_from_nbt(nbt: Option<&Value>) -> Option<Item> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    let body = tag.get("equipment")?.get("body")?;
    let id = body.get("id")?.as_str()?;
    let count = match body.get("count") {
        Some(super::snbt::Tag::Byte(b)) => *b,
        Some(super::snbt::Tag::Short(s)) => *s as i8,
        Some(super::snbt::Tag::Int(i)) => *i as i8,
        _ => 1,
    };
    Item::named(id, count.max(1) as u8)
}

/// `Equipment.head` of a summon tag: the head-slot stack a sun-burning
/// undead wears (`Mob.burnUndead` → `sunProtectionSlot` = HEAD), with its
/// `minecraft:damage` component applied. `None` when the tag carries no
/// head stack. LIMIT: only the damage component is decoded.
pub(crate) fn head_from_nbt(nbt: Option<&Value>) -> Option<Item> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    let head = tag.get("equipment")?.get("head")?;
    let id = head.get("id")?.as_str()?;
    let count = match head.get("count") {
        Some(super::snbt::Tag::Byte(b)) => *b,
        Some(super::snbt::Tag::Short(s)) => *s as i8,
        Some(super::snbt::Tag::Int(i)) => *i as i8,
        _ => 1,
    };
    let damage = match head
        .get("components")
        .and_then(|c| c.get("minecraft:damage"))
    {
        Some(super::snbt::Tag::Int(i)) => *i as u16,
        Some(super::snbt::Tag::Byte(b)) => *b as u16,
        Some(super::snbt::Tag::Short(s)) => *s as u16,
        _ => 0,
    };
    let id = smolmc_protocol_777::items::item_id(id)?;
    Item::new(id, count.max(1) as u8, damage)
}

/// `Equipment.head` from a raw SNBT string (service/control API — the
/// same NBT `/summon` applies).
pub(crate) fn head_from_snbt(nbt: Option<&str>) -> Option<Item> {
    let mut r = super::reader::Reader::new(nbt?);
    let tag = super::snbt::parse_compound(&mut r).ok()?;
    head_from_nbt(Some(&Value::Nbt(tag)))
}

/// `Sheep` `Color` summon NBT from a raw SNBT string (byte/short/int dye
/// ordinal).
pub(crate) fn color_from_snbt(nbt: Option<&str>) -> Option<i32> {
    let mut r = super::reader::Reader::new(nbt?);
    let tag = super::snbt::parse_compound(&mut r).ok()?;
    match tag.get("Color") {
        Some(super::snbt::Tag::Byte(b)) => Some(i32::from(*b)),
        Some(super::snbt::Tag::Short(s)) => Some(i32::from(*s)),
        Some(super::snbt::Tag::Int(i)) => Some(*i),
        _ => None,
    }
}

/// `ArmorStand.load` top-level flags: `Invisible`, `Marker`, `Invulnerable`
/// (any numeric tag type, non-zero = true).
fn snbt_nonzero(t: &super::snbt::Tag) -> bool {
    match t {
        super::snbt::Tag::Byte(v) => *v != 0,
        super::snbt::Tag::Short(v) => *v != 0,
        super::snbt::Tag::Int(v) => *v != 0,
        super::snbt::Tag::Long(v) => *v != 0,
        _ => false,
    }
}

fn stand_flags(nbt: Option<&Value>) -> crate::replication::StandFlags {
    let Some(Value::Nbt(tag)) = nbt else {
        return crate::replication::StandFlags::default();
    };
    crate::replication::StandFlags {
        invisible: tag.get("Invisible").is_some_and(snbt_nonzero),
        marker: tag.get("Marker").is_some_and(snbt_nonzero),
        invulnerable: tag.get("Invulnerable").is_some_and(snbt_nonzero),
    }
}

/// `Creeper` `/summon` flags: `powered`, `ignited`, `Fuse`,
/// `ExplosionRadius`.
fn creeper_flags(nbt: Option<&Value>) -> crate::replication::CreeperFlags {
    let Some(Value::Nbt(tag)) = nbt else {
        return crate::replication::CreeperFlags::default();
    };
    creeper_flags_from_tag(tag)
}

/// The `Item:{id,count}` compound of an `/summon item` tag
/// (`ItemEntity` `stack` / `BlockAttachedEntity` frame content):
/// `None` when the tag is absent or the id does not resolve.
fn item_stack(nbt: Option<&Value>) -> Option<smolmc_protocol_777::pvp::Item> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    let super::snbt::Tag::Compound(fields) = tag.get("Item")? else {
        return None;
    };
    let id = fields.iter().find_map(|(k, v)| {
        (k == "id").then(|| match v {
            super::snbt::Tag::String(s) => s.clone(),
            _ => String::new(),
        })
    })?;
    let count = fields.iter().find_map(|(k, v)| {
        (k == "count").then_some(match v {
            super::snbt::Tag::Byte(b) => *b as i32,
            super::snbt::Tag::Short(s) => i32::from(*s),
            super::snbt::Tag::Int(i) => *i,
            _ => 1,
        })
    });
    let id = smolmc_protocol_777::items::item_id(&id)?;
    let item = smolmc_protocol_777::pvp::Item::new(id, count.unwrap_or(1).clamp(1, 255) as u8, 0)?;
    // `ItemStack` data components of the summon tag (`custom_name` keeps
    // the stack out of merges with plain ones — `isSameItemSameComponents`).
    if let Some(super::snbt::Tag::Compound(comps)) = tag.get("Item").and_then(|t| {
        if let super::snbt::Tag::Compound(fs) = t {
            fs.iter()
                .find_map(|(k, v)| (k == "components").then_some(v))
        } else {
            None
        }
    }) && let Some(name) = comps.iter().find_map(|(k, v)| {
        (k == "minecraft:custom_name").then(|| match v {
            super::snbt::Tag::String(_) => v.encode(),
            _ => vec![],
        })
    }) {
        let mut patch = smolmc_protocol_777::components::Builder::from_patch(item.patch());
        patch
            .set(smolmc_protocol_777::components::ty::CUSTOM_NAME, name)
            .ok()?;
        let handle = smolmc_protocol_777::components::intern(patch.build())?;
        return smolmc_protocol_777::pvp::Item::with_components(
            item.id(),
            item.count(),
            item.damage(),
            handle,
        );
    }
    Some(item)
}

/// `BlockAttachedEntity` `/summon` flags: `Fixed`, `Invulnerable` (numeric,
/// non-zero = true) and the frame's `Item:{id,count}` compound.
fn hang_flags(nbt: Option<&Value>) -> crate::replication::HangFlags {
    let Some(Value::Nbt(tag)) = nbt else {
        return crate::replication::HangFlags::default();
    };
    let item = tag.get("Item").and_then(|t| {
        let super::snbt::Tag::Compound(fields) = t else {
            return None;
        };
        let id = fields.iter().find_map(|(k, v)| {
            (k == "id").then(|| match v {
                super::snbt::Tag::String(s) => s.clone(),
                _ => String::new(),
            })
        });
        let count = fields.iter().find_map(|(k, v)| {
            (k == "count").then_some(match v {
                super::snbt::Tag::Byte(b) => *b as u8,
                super::snbt::Tag::Short(s) => *s as u8,
                super::snbt::Tag::Int(i) => *i as u8,
                _ => 1,
            })
        });
        let id = smolmc_protocol_777::items::item_id(&id?)?;
        smolmc_protocol_777::pvp::Item::new(id, count.unwrap_or(1).max(1), 0)
    });
    let facing = tag.get("Facing").and_then(|t| match t {
        // `Direction.LEGACY_ID_CODEC` (`ItemFrame.java:378`): the 3D data
        // value (DOWN=0, UP=1, NORTH=2, SOUTH=3, WEST=4, EAST=5).
        super::snbt::Tag::Byte(b) => Some(i32::from(*b)),
        super::snbt::Tag::Short(s) => Some(i32::from(*s)),
        super::snbt::Tag::Int(i) => Some(*i),
        _ => None,
    });
    crate::replication::HangFlags {
        fixed: tag.get("Fixed").is_some_and(snbt_nonzero),
        invulnerable: tag.get("Invulnerable").is_some_and(snbt_nonzero),
        item,
        facing,
    }
}

/// `VehicleEntity` `/summon` flags: `Motion`, `NoGravity:1b`,
/// `Invulnerable:1b`.
fn veh_flags(nbt: Option<&Value>) -> crate::replication::VehFlags {
    let (no_gravity, invulnerable) = match nbt {
        Some(Value::Nbt(tag)) => (
            tag.get("NoGravity").is_some_and(snbt_nonzero),
            tag.get("Invulnerable").is_some_and(snbt_nonzero),
        ),
        _ => (false, false),
    };
    crate::replication::VehFlags {
        motion: motion(nbt),
        no_gravity,
        invulnerable,
    }
}

fn summoned(path: &str, nbt: Option<&Value>) -> Option<crate::replication::Summoned> {
    use crate::replication::Summoned;
    let motion = motion(nbt);
    Some(match path {
        "tnt" => {
            // `PrimedTnt.readAdditionalSaveData`: `fuse` (short), default 80.
            let fuse = match nbt {
                Some(Value::Nbt(tag)) => match tag.get("fuse") {
                    Some(super::snbt::Tag::Short(v)) => i32::from(*v),
                    Some(super::snbt::Tag::Int(v)) => *v,
                    Some(super::snbt::Tag::Byte(v)) => i32::from(*v),
                    _ => 80,
                },
                _ => 80,
            };
            Summoned::Tnt { fuse, motion }
        }
        "lightning_bolt" => Summoned::Lightning,
        "snowball" => Summoned::Snowball { motion },
        "egg" => Summoned::Egg { motion },
        "ender_pearl" => Summoned::EnderPearl { motion },
        "arrow" => Summoned::Arrow { motion },
        "small_fireball" => Summoned::SmallFireball {
            motion,
            acceleration_power: acceleration_power(nbt),
            owner: owner_uuid(nbt),
        },
        "wither_skull" => Summoned::WitherSkull {
            motion,
            acceleration_power: acceleration_power(nbt),
            owner: owner_uuid(nbt),
        },
        "evoker_fangs" => {
            // `EvokerFangs.readAdditionalSaveData`: `Warmup` (int), default 0.
            let warmup = match nbt {
                Some(Value::Nbt(tag)) => match tag.get("Warmup") {
                    Some(super::snbt::Tag::Int(v)) => *v,
                    Some(super::snbt::Tag::Short(v)) => i32::from(*v),
                    Some(super::snbt::Tag::Byte(v)) => i32::from(*v),
                    _ => 0,
                },
                _ => 0,
            };
            Summoned::EvokerFangs {
                warmup,
                owner: owner_uuid(nbt),
            }
        }
        "fireball" => Summoned::Fireball {
            motion,
            owner: owner_uuid(nbt),
        },
        "dragon_fireball" => Summoned::DragonFireball {
            motion,
            owner: owner_uuid(nbt),
        },
        "wind_charge" => Summoned::WindCharge { motion },
        "breeze_wind_charge" => Summoned::BreezeWindCharge { motion },
        "llama_spit" => Summoned::LlamaSpit {
            motion,
            owner: owner_uuid(nbt),
        },
        "shulker_bullet" => Summoned::ShulkerBullet {
            target_delta: bullet_target_delta(nbt),
            target: target_uuid(nbt),
            owner: owner_uuid(nbt),
        },
        "block_display" => Summoned::BlockDisplay,
        "item_display" => Summoned::ItemDisplay,
        "text_display" => Summoned::TextDisplay,
        "marker" => Summoned::Marker {
            name: custom_name(nbt),
        },
        // `Interaction`: `response` (byte, default true) decides
        // `skipAttackInteraction`; width/height only shape the hitbox.
        "interaction" => Summoned::Interaction {
            response: nbt_flag(nbt, "response", true),
        },
        // `EndCrystal`: `Invulnerable` (numeric, default false).
        "end_crystal" => Summoned::EndCrystal {
            invulnerable: nbt_flag(nbt, "Invulnerable", false),
        },
        // `ExperienceOrb.readAdditionalSaveData`: `Value` (short, default
        // 0), `Count` (positive int, default 1), `Age` (short, default 0),
        // `NoGravity`, `UUID`.
        "experience_orb" => Summoned::ExperienceOrb {
            value: nbt_int("Value", nbt).unwrap_or(0),
            count: nbt_int("Count", nbt).filter(|&c| c > 0).unwrap_or(1),
            age: nbt_int("Age", nbt).unwrap_or(0),
            no_gravity: no_gravity(nbt),
            uuid: fixed_uuid(nbt),
        },
        "item" => {
            // `ItemEntity` type constructor (`ItemEntity.java:61-68`): zero
            // motion without `Motion`; `Item:{id,count}` compound, `Age` and
            // `PickupDelay` shorts (default 0), `Owner`/`UUID` int arrays.
            let stack = item_stack(nbt)?;
            Summoned::Item {
                stack,
                motion,
                no_gravity: no_gravity(nbt),
                age: nbt_int("Age", nbt).unwrap_or(0),
                pickup_delay: nbt_int("PickupDelay", nbt).unwrap_or(0),
                owner: owner_uuid(nbt),
                uuid: fixed_uuid(nbt),
            }
        }
        _ => return None,
    })
}

/// A boolean-ish NBT flag (`0b`/`1b`/numeric), `default` when absent.
fn nbt_flag(nbt: Option<&Value>, key: &str, default: bool) -> bool {
    match nbt {
        Some(Value::Nbt(tag)) => tag.get(key).is_some_and(snbt_nonzero),
        _ => default,
    }
}

/// `Entity.customName` from a summon NBT `CustomName` string
/// (`Entity.TAG_CUSTOM_NAME` = `"CustomName"`, Entity.java:187;
/// `readAdditionalSaveData` Entity.java:2356). Kept for `getName`
/// (Entity.java:3255-3259: `customName != null ? customName : getTypeName`)
/// in death messages. `None` when absent or not a plain string.
fn custom_name(nbt: Option<&Value>) -> Option<String> {
    let Some(Value::Nbt(tag)) = nbt else {
        return None;
    };
    match tag.get("CustomName") {
        Some(super::snbt::Tag::String(s)) => Some(s.clone()),
        _ => None,
    }
}

/// `SummonCommand` after the world created (or refused) the entity.
pub fn finish_summon(ctx: &mut Ctx<'_>, created: bool, name: Component) {
    if created {
        ctx.success(tr("commands.summon.success", vec![name.into()]), true);
    } else {
        ctx.failure(Component::key("commands.summon.failed"));
    }
}

/// `KillCommand` reply: the total entity count decides the message —
/// one -> `success.single` with its display name, otherwise
/// `success.multiple[size]`. LIMIT: a mob-only kill carries no display
/// name here, so `single` is sent without the argument.
pub fn finish_kill(ctx: &mut Ctx<'_>, total: usize, name: Option<Component>) {
    let msg = if total == 1 {
        match name {
            Some(n) => tr("commands.kill.success.single", vec![n.into()]),
            None => Component::key("commands.kill.success.single"),
        }
    } else {
        tr(
            "commands.kill.success.multiple",
            vec![(total.max(1) as i32).into()],
        )
    };
    ctx.success(msg, true);
}

/// `/ride <target> mount <vehicle>` / `/ride <target> dismount`
/// (`RideCommand`): the mount is the forced `startRiding` — unlike the
/// interact mount it does not reset the attack ticker.
pub fn ride(ctx: &mut Ctx<'_>) -> R {
    let target = ctx.entity("target")?;
    if ctx.arg("vehicle").is_some() {
        // `EntityArgument.entity`: online players first, then mobs for an
        // `@e[type=<mob>]` filter (`EntitySelectorOptions`, kill pattern).
        let (vehicle, vehicle_name) = match ctx.entity("vehicle") {
            Ok(t) => (VehicleRef::Entity(t.entity), t.display_name()),
            Err(_) => {
                let mut found = None;
                if let Some(sel) = ctx.selector("vehicle") {
                    for f in &sel.filters {
                        if let Filter::Type(path, false) = f
                            && path.as_str() != "player"
                            && let Some(kind) = crate::replication::mobs::MobKind::from_name(path)
                        {
                            found = Some((
                                VehicleRef::NearestMob {
                                    kind,
                                    from: ctx.src.pos,
                                },
                                Component::translatable(
                                    format!("entity.minecraft.{}", path.as_str()),
                                    Vec::new(),
                                ),
                            ));
                            break;
                        }
                    }
                }
                found.ok_or_else(|| CommandError::new("argument.entity.notfound.entity"))?
            }
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        world_op(
            ctx,
            WorldOp::Ride {
                rider: target.entity,
                vehicle,
                reply: Some(tx),
            },
        )?;
        ctx.deferred.push(Deferred::Ride {
            rx,
            target: target.display_name(),
            vehicle: vehicle_name,
        });
        return Ok(1);
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    world_op(
        ctx,
        WorldOp::Dismount {
            rider: target.entity,
            reply: Some(tx),
        },
    )?;
    ctx.deferred.push(Deferred::Dismount {
        rx,
        target: target.display_name(),
    });
    Ok(1)
}

pub fn finish_ride(ctx: &mut Ctx<'_>, mounted: bool, target: Component, vehicle: Component) {
    if mounted {
        ctx.success(
            tr(
                "commands.ride.mount.success",
                vec![target.into(), vehicle.into()],
            ),
            true,
        );
    } else {
        ctx.failure(Component::translatable(
            "commands.ride.mount.failure.generic",
            vec![target.into(), vehicle.into()],
        ));
    }
}

pub fn finish_dismount(ctx: &mut Ctx<'_>, had: bool, target: Component) {
    if had {
        ctx.success(
            tr("commands.ride.dismount.success", vec![target.into()]),
            true,
        );
    } else {
        ctx.failure(Component::translatable(
            "commands.ride.not_riding",
            vec![target.into()],
        ));
    }
}

pub fn summon(ctx: &mut Ctx<'_>) -> R {
    let id = ctx.str("entity").unwrap_or("").to_owned();
    let path = id.strip_prefix("minecraft:").unwrap_or(&id).to_owned();
    let pos = ctx.position("pos").unwrap_or(ctx.src.pos);
    if pos[0].abs() >= 3.0e7 || pos[2].abs() >= 3.0e7 || pos[1].abs() >= 2.0e7 {
        return Err(CommandError::new("commands.summon.invalidPosition"));
    }
    if let Some(what) = summoned(&path, ctx.arg("nbt")) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        world_op(
            ctx,
            WorldOp::Summon {
                what,
                pos,
                reply: tx,
            },
        )?;
        ctx.deferred.push(Deferred::Summon {
            rx,
            name: Component::translatable(format!("entity.minecraft.{path}"), Vec::new()),
        });
        return Ok(1);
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
            equipment: equipment_from_nbt(ctx.arg("nbt")),
            body: body_from_nbt(ctx.arg("nbt")),
            head: head_from_nbt(ctx.arg("nbt")),
            color: nbt_int("Color", ctx.arg("nbt")),
            stand: stand_flags(ctx.arg("nbt")),
            hang: hang_flags(ctx.arg("nbt")),
            veh: veh_flags(ctx.arg("nbt")),
            creeper: creeper_flags(ctx.arg("nbt")),
            owner: owner_uuid(ctx.arg("nbt")),
            no_ai: no_ai(ctx.arg("nbt")),
            no_gravity: no_gravity(ctx.arg("nbt")),
            uuid: fixed_uuid(ctx.arg("nbt")),
            health: health(ctx.arg("nbt")),
            anger: anger_nbt(ctx.arg("nbt")),
            air: nbt_int("Air", ctx.arg("nbt")),
            fire: nbt_int("Fire", ctx.arg("nbt")),
            moistness: nbt_int("Moistness", ctx.arg("nbt")),
            age: nbt_int("Age", ctx.arg("nbt")),
            age_locked: nbt_flag(ctx.arg("nbt"), "AgeLocked", false),
            size: nbt_int("Size", ctx.arg("nbt")),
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
        match ctx.entities("targets") {
            Ok(targets) => targets,
            // `EntityArgument` selects mobs too (`EntitySelectorOptions`
            // `type=`): SmolMC resolves players only, so the mob path runs
            // when no player matched a non-player `type=` filter.
            Err(notfound) => {
                if orb_type_filter(ctx, "targets") {
                    return teleport_orbs(ctx, notfound);
                }
                return match mob_type_filter(ctx, "targets") {
                    Some((kind, path)) => teleport_mob(ctx, kind, &path),
                    None => Err(notfound),
                };
            }
        }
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
        // `TeleportCommand` on a source whose level differs from the
        // target's: `ServerPlayer.teleport` takes the other-level branch
        // (Respawn + position in the new level), not a same-level move.
        let in_level = smolmc_world::WorldId(t.cell.world.load(Relaxed)) == ctx.src.world.id;
        if in_level {
            player_op(ctx, t, PlayerOp::TeleportPos(pos))?;
            t.cell.set_pos(pos);
        } else {
            ctx.svc
                .switch_player_to(t.entity, ctx.src.world, pos)
                .map_err(|_| CommandError::new("command.failed"))?;
        }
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

/// The `@e[type=<mob>]` kind and registry path a selector carries (the
/// `kill` pattern); `None` when every `type=` filter is `player` or unknown.
fn mob_type_filter(
    ctx: &Ctx<'_>,
    name: &str,
) -> Option<(crate::replication::mobs::MobKind, String)> {
    let sel = ctx.selector(name)?;
    for f in &sel.filters {
        if let Filter::Type(path, false) = f
            && path.as_str() != "player"
            && let Some(kind) = crate::replication::mobs::MobKind::from_name(path)
        {
            return Some((kind, path.as_str().to_owned()));
        }
    }
    None
}

/// A `@e[type=experience_orb]` filter: the selector directory resolves
/// players only, so `/tp` routes the orb kind to the world's orb list.
fn orb_type_filter(ctx: &Ctx<'_>, name: &str) -> bool {
    let Some(sel) = ctx.selector(name) else {
        return false;
    };
    sel.filters.iter().any(|f| {
        matches!(f, Filter::Type(path, false) if path.as_str() == "experience_orb"
            || path.as_str() == "minecraft:experience_orb")
    })
}

/// `/tp @e[type=experience_orb] <pos>`: moves every world-simulated orb
/// (LIMIT: no per-type filtering beyond the orb kind, no mixed target
/// lists). Success: `commands.teleport.success.location.multiple`.
fn teleport_orbs(ctx: &mut Ctx<'_>, notfound: CommandError) -> R {
    let Some(pos) = ctx.position("location") else {
        return Err(notfound);
    };
    if pos[0].abs() >= 3.0e7 || pos[2].abs() >= 3.0e7 || pos[1].abs() >= 2.0e7 {
        return Err(CommandError::new("commands.teleport.invalidPosition"));
    }
    let (tx, rx) = tokio::sync::oneshot::channel();
    world_op(
        ctx,
        WorldOp::TeleportOrbs {
            pos,
            reply: Some(tx),
        },
    )?;
    let coords: Vec<Arg> = pos.iter().map(|v| Arg::Str(fmt_f(*v).into())).collect();
    ctx.deferred.push(Deferred::TeleportOrbs { rx, coords });
    Ok(1)
}

/// `/tp @e[type=<mob>,limit=1] <player>` (`TeleportCommand.teleportToEntity`
/// on mobs): `EntityArgument.entity` resolves the destination, then
/// `WorldOp::TeleportMob` moves the nearest mob of the kind from the source
/// position. The success message names the entity type
/// (`entity.getDisplayName`); a missing mob reports the target error
/// vanilla's `EntityArgument.getEntities` would have thrown. LIMIT: only the
/// single-kind `type=` selector — no mixed player+mob target lists.
fn teleport_mob(ctx: &mut Ctx<'_>, kind: crate::replication::mobs::MobKind, path: &str) -> R {
    let dest = ctx.entity("destination")?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    world_op(
        ctx,
        WorldOp::TeleportMob {
            kind,
            from: ctx.src.pos,
            dest: dest.entity,
            reply: Some(tx),
        },
    )?;
    ctx.deferred.push(Deferred::TeleportMob {
        rx,
        target: Component::translatable(format!("entity.minecraft.{path}"), Vec::new()),
        dest: dest.display_name(),
    });
    Ok(1)
}

pub fn finish_teleport_mob(ctx: &mut Ctx<'_>, moved: bool, target: Component, dest: Component) {
    if moved {
        ctx.success(
            tr(
                "commands.teleport.success.entity.single",
                vec![target.into(), dest.into()],
            ),
            true,
        );
    } else {
        // `EntityArgument.getEntities` threw `argument.entity.notfound.entity`
        // before the teleport ran.
        ctx.failure(Component::translatable(
            "argument.entity.notfound.entity",
            Vec::new(),
        ));
    }
}

/// `/tp @e[type=experience_orb] <pos>` resolution: the moved orb count
/// drives `commands.teleport.success.location.multiple`; zero orbs report
/// the target error `EntityArgument.getEntities` would have thrown.
pub fn finish_teleport_orbs(ctx: &mut Ctx<'_>, moved: usize, coords: Vec<Arg>) {
    if moved == 0 {
        ctx.failure(Component::translatable(
            "argument.entity.notfound.entity",
            Vec::new(),
        ));
        return;
    }
    let mut args: Vec<Arg> = vec![(moved as i32).into()];
    args.extend(coords);
    ctx.success(
        tr("commands.teleport.success.location.multiple", args),
        true,
    );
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
    Rate(f32),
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

const CLOCKS: [&str; 2] = ["minecraft:overworld", "minecraft:the_end"];

/// `TimeCommand`'s clock: `of <clock>`, else the default clock of the
/// source's dimension (`DimensionType.defaultClock`: the Nether has none).
fn time_clock(ctx: &Ctx<'_>) -> Result<u8, CommandError> {
    if let Some(Value::Id(id)) = ctx.arg("clock") {
        let path = id.strip_prefix("minecraft:").unwrap_or(id);
        return Ok(u8::from(path == "the_end"));
    }
    match ctx.src.dimension {
        1 => Err(CommandError::with_args(
            "commands.time.no_default_clock",
            vec![super::exec::DIMENSIONS[1].into()],
        )),
        2 => Ok(1),
        _ => Ok(0),
    }
}

pub fn time(ctx: &mut Ctx<'_>) -> R {
    let gametime = ctx.literal("gametime");
    let clock = if gametime { 0 } else { time_clock(ctx)? };
    let op = if ctx.literal("rate") {
        ClockOp::Rate(ctx.float("rate").unwrap_or(1.0))
    } else if ctx.literal("set") {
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
    world_op(ctx, WorldOp::QueryClock { clock, reply: tx })?;
    ctx.deferred.push(Deferred::Clock { rx, op });
    Ok(0)
}

/// Completes a `/time` command with the world's clock state.
pub fn finish_clock(ctx: &mut Ctx<'_>, state: crate::replication::ClockState, op: ClockOp) -> R {
    let name = CLOCKS[usize::from(state.clock.min(1))];
    let clock = || -> Arg { name.into() };
    let clock_id = if state.clock == 1 {
        crate::env::world_clock_id(name).unwrap_or(ctx.svc.registries.clock_id)
    } else {
        ctx.svc.registries.clock_id
    };
    let end = state.clock == 1;
    let modify = |ctx: &Ctx<'_>,
                  ticks: Option<i64>,
                  add: Option<i64>,
                  paused: Option<bool>,
                  rate: Option<f32>| {
        world_op(
            ctx,
            WorldOp::SetTimeFull {
                clock_id,
                ticks,
                add,
                paused,
                rate,
            },
        )
    };
    let set = |ctx: &Ctx<'_>, ticks: Option<i64>, paused: Option<bool>| {
        modify(ctx, ticks, None, paused, None)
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
            // `ServerClockManager.moveToTimeMarker` -> `modifyClock`
            // broadcasts the clock even when it did not move.
            // Only the `day` timeline (overworld clock) has time markers.
            let Some(at) = marker_ticks(&id).filter(|_| !end) else {
                set(ctx, None, None)?;
                return Err(CommandError::with_args(
                    "commands.time.no_time_marker_found",
                    vec![id.into(), clock()],
                ));
            };
            let cur = state.day_time;
            if cur.rem_euclid(24000) == at {
                set(ctx, None, None)?;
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
            // `addTicks` keeps the partial tick.
            modify(ctx, None, Some(i64::from(t)), None, None)?;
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
            // `data/minecraft/timeline/*.json`: every 26.3 timeline runs on
            // the overworld clock; `early_game` has no period.
            let period = match id.as_str() {
                _ if end => {
                    return Err(CommandError::with_args(
                        "commands.time.wrong_timeline_for_clock",
                        vec![id.into(), clock()],
                    ));
                }
                "minecraft:day" | "minecraft:villager_schedule" => Some(24000i64),
                "minecraft:moon" => Some(192_000),
                "minecraft:early_game" => None,
                _ => {
                    return Err(CommandError::with_args(
                        "commands.time.wrong_timeline_for_clock",
                        vec![id.into(), clock()],
                    ));
                }
            };
            // `Timeline.getCurrentTicks` / `getPeriodCount`.
            let (key, v) = if repetitions {
                (
                    "commands.time.query.timeline.repetitions",
                    period.map_or(0, |p| state.day_time / p),
                )
            } else {
                (
                    "commands.time.query.timeline",
                    period.map_or(state.day_time, |p| state.day_time.rem_euclid(p)),
                )
            };
            ctx.success(tr(key, vec![id.into(), v.into()]), false);
            Ok(wrap(v))
        }
        ClockOp::Rate(rate) => {
            // `TimeCommand.setRate`.
            if state.rate == rate {
                return Err(CommandError::with_args(
                    "commands.time.rate.already_same",
                    vec![clock(), rate.into()],
                ));
            }
            modify(ctx, None, None, None, Some(rate))?;
            ctx.success(tr("commands.time.rate", vec![clock(), rate.into()]), true);
            Ok(1)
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
        // `ServerBossEvent.removeAllPlayers`: a packet only while visible.
        for p in bar.players.iter().filter(|_| bar.visible) {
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
        let before = bar.progress();
        bar.value = v;
        if bar.visible && bar.progress() != before {
            for p in &bar.players {
                notify.push((
                    p.clone(),
                    wire::boss_event_progress(&bar.uuid, bar.progress()),
                ));
            }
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
        let before = bar.progress();
        bar.max = v;
        if bar.visible && bar.progress() != before {
            for p in &bar.players {
                notify.push((
                    p.clone(),
                    wire::boss_event_progress(&bar.uuid, bar.progress()),
                ));
            }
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
        for p in bar.players.iter().filter(|_| bar.visible) {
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
        for p in bar.players.iter().filter(|_| bar.visible) {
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
        for p in bar.players.iter().filter(|_| bar.visible) {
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

// ---------------------------------------------------------------------------
// Boss bar access for `/execute store ... bossbar`.
// ---------------------------------------------------------------------------

/// `BossBarCommands.getBossBar` for `execute store ... bossbar`.
pub(super) fn bossbar_exists(ctx: &Ctx<'_>, id: &str) -> bool {
    ctx.svc
        .commands
        .bossbars
        .bars
        .lock()
        .unwrap()
        .contains_key(id)
}

/// `CustomBossEvent.setValue` / `setMax` from an `execute store` callback.
pub(super) fn store_bossbar(ctx: &mut Ctx<'_>, id: &str, value: bool, v: i32) {
    let mut notify = Vec::new();
    {
        let mut bars = ctx.svc.commands.bossbars.bars.lock().unwrap();
        let Some(bar) = bars.get_mut(id) else {
            return;
        };
        let before = bar.progress();
        if value {
            bar.value = v;
        } else {
            bar.max = v;
        }
        if bar.progress() != before {
            for p in &bar.players {
                notify.push((
                    p.clone(),
                    wire::boss_event_progress(&bar.uuid, bar.progress()),
                ));
            }
        }
    }
    for (t, p) in notify {
        ctx.send_to(&t, p);
    }
}
