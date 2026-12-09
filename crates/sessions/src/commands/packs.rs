//! `/datapack`, `/function` and `/reload` over the built-in packs.
//!
//! VANILLA: `server/commands/DataPackCommand.java`, `ReloadCommand.java`,
//! `FunctionCommand.java`; `commands/arguments/item/FunctionArgument.java`;
//! `server/packs/repository/ServerPacksSource.java` (`vanilla`:
//! `PackSource.BUILT_IN`, not required; the feature packs of
//! `data/minecraft/datapacks/*` are `PackSource.FEATURE` and request the
//! flag of the same name); `server/packs/PackLocationInfo.java`
//! `createChatLink`; `server/packs/repository/PackSource.java`;
//! `util/FileUtil.java` (pack name checks); `server/players/PlayerList.java`
//! `reloadResources` (tags broadcast, then recipes per player).
//!
//! SmolMC loads no data packs: the repository is `vanilla` plus the three
//! feature packs, none of whose flags are enabled. The built-in data has no
//! functions and no function tags. Selecting or deselecting `vanilla` only
//! changes the selection SmolMC reports; the resync resends the same tags
//! and recipes. `datapack create` validates the name, then fails: SmolMC
//! has no world data-pack directory.
use super::reader::CommandError;
use super::{Ctx, tr};
use smolmc_protocol_777::text::{Arg, Color, Component, Hover};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

type R = Result<i32, CommandError>;

/// The pack selection (`PackRepository.getSelectedIds`).
pub struct Packs {
    vanilla: AtomicBool,
}

impl Default for Packs {
    fn default() -> Self {
        Self {
            vanilla: AtomicBool::new(true),
        }
    }
}

/// Feature packs (`data/minecraft/datapacks/*/pack.mcmeta`).
const FEATURE_PACKS: [&str; 3] = [
    "minecart_improvements",
    "redstone_experiments",
    "trade_rebalance",
];

/// `PackLocationInfo.createChatLink`.
fn link(id: &str, enabled: bool) -> Component {
    let (title, description, source) = if id == "vanilla" {
        (
            Component::key("dataPack.vanilla.name"),
            Component::key("dataPack.vanilla.description"),
            "pack.source.builtin",
        )
    } else {
        (
            Component::literal(id.to_owned()),
            Component::translatable(format!("dataPack.{id}.description"), Vec::new()),
            "pack.source.feature",
        )
    };
    let decorated = tr(
        "pack.nameAndSource",
        vec![
            Component::literal(id.to_owned()).into(),
            Component::key(source).into(),
        ],
    )
    .color(Color::Gray);
    tr("chat.square_brackets", vec![decorated.into()])
        .color(if enabled { Color::Green } else { Color::Red })
        .insertion(id.to_owned())
        .hover(Hover::ShowText(Box::new(
            Component::empty()
                .append(title)
                .append(Component::literal("\n"))
                .append(description),
        )))
}

/// `DataPackCommand.getPack`.
fn get_pack(ctx: &Ctx<'_>, enabling: bool) -> Result<String, CommandError> {
    let id = ctx.str("name").unwrap_or("").to_owned();
    let arg = || vec![Arg::Str(id.clone().into())];
    if id == "vanilla" {
        let selected = ctx.svc.commands.exec.packs.vanilla.load(Relaxed);
        if enabling && selected {
            return Err(CommandError::with_args(
                "commands.datapack.enable.failed",
                arg(),
            ));
        }
        if !enabling && !selected {
            return Err(CommandError::with_args(
                "commands.datapack.disable.failed",
                arg(),
            ));
        }
        return Ok(id);
    }
    if FEATURE_PACKS.contains(&id.as_str()) {
        // Never selected: their flags are not enabled.
        if !enabling {
            return Err(CommandError::with_args(
                "commands.datapack.disable.failed",
                arg(),
            ));
        }
        return Err(CommandError::with_args(
            "commands.datapack.enable.failed.no_flags",
            vec![
                Arg::Str(id.clone().into()),
                Arg::Str(format!("minecraft:{id}").into()),
            ],
        ));
    }
    Err(CommandError::with_args("commands.datapack.unknown", arg()))
}

/// `FileUtil.isValidPathSegment` and `isPathPartPortable`.
fn create_error(id: &str) -> CommandError {
    let arg = vec![Arg::Str(id.to_owned().into())];
    let valid = id != "."
        && id != ".."
        && !id.is_empty()
        && id.bytes().all(|c| {
            c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'-' | b'.' | b'_')
        });
    if !valid {
        return CommandError::with_args("commands.datapack.create.invalid_name", arg);
    }
    let upper = id.to_ascii_uppercase();
    let stem = upper.split('.').next().unwrap_or("");
    let reserved = matches!(stem, "COM" | "CLOCK$" | "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.as_bytes()[3], b'1'..=b'9'));
    if id.ends_with('.') || reserved {
        return CommandError::with_args("commands.datapack.create.invalid_full_name", arg);
    }
    CommandError::new("command.failed")
}

/// `/datapack`.
pub fn datapack(ctx: &mut Ctx<'_>) -> R {
    let packs = &ctx.svc.commands.exec.packs;
    if ctx.literal("create") {
        return Err(create_error(ctx.str("id").unwrap_or("")));
    }
    if ctx.literal("enable") {
        let id = get_pack(ctx, true)?;
        packs.vanilla.store(true, Relaxed);
        ctx.success(
            tr(
                "commands.datapack.modify.enable",
                vec![link(&id, true).into()],
            ),
            true,
        );
        reload_resources(ctx);
        return Ok(1);
    }
    if ctx.literal("disable") {
        let id = get_pack(ctx, false)?;
        packs.vanilla.store(false, Relaxed);
        ctx.success(
            tr(
                "commands.datapack.modify.disable",
                vec![link(&id, true).into()],
            ),
            true,
        );
        reload_resources(ctx);
        return Ok(0);
    }
    let selected = packs.vanilla.load(Relaxed);
    let enabled = !ctx.literal("available");
    let available = !ctx.literal("enabled");
    let mut total = 0;
    if enabled {
        if selected {
            ctx.success(
                tr(
                    "commands.datapack.list.enabled.success",
                    vec![1i32.into(), link("vanilla", true).into()],
                ),
                false,
            );
            total += 1;
        } else {
            ctx.success(Component::key("commands.datapack.list.enabled.none"), false);
        }
    }
    if available {
        if selected {
            ctx.success(
                Component::key("commands.datapack.list.available.none"),
                false,
            );
        } else {
            ctx.success(
                tr(
                    "commands.datapack.list.available.success",
                    vec![1i32.into(), link("vanilla", false).into()],
                ),
                false,
            );
            total += 1;
        }
    }
    Ok(total)
}

/// `/reload`: feedback first, then the resource resync.
pub fn reload(ctx: &mut Ctx<'_>) -> R {
    ctx.success(Component::key("commands.reload.success"), true);
    reload_resources(ctx);
    Ok(0)
}

/// `PlayerList.reloadResources`: `ClientboundUpdateTagsPacket` to every
/// player, then `ClientboundUpdateRecipesPacket` and the recipe book.
fn reload_resources(ctx: &mut Ctx<'_>) {
    let config = &ctx.svc.registries.tags;
    // The configuration packet's payload with the play packet id.
    let mut start = 0;
    while start < config.len() && config[start] & 0x80 != 0 {
        start += 1;
    }
    let mut tags = vec![0x89, 0x01];
    tags.extend_from_slice(config.get(start + 1..).unwrap_or_default());
    let recipes: Vec<Vec<u8>> = if ctx.svc.crafting {
        vec![crate::furnace::furnace_inputs(), crate::crafting::book()]
    } else {
        vec![smolmc_protocol_777::recipes::furnace_inputs(&[])]
    };
    let online = ctx.svc.commands.ops.online();
    for t in &online {
        ctx.send_to(t, tags.clone());
    }
    for t in &online {
        for p in &recipes {
            ctx.send_to(t, p.clone());
        }
    }
}

/// `/function`: the built-in data has no functions and no function tags
/// (`FunctionArgument.getFunction` / `getFunctionTag`,
/// `FunctionCommand.FunctionCustomExecutor.runGuarded`).
pub fn function(ctx: &mut Ctx<'_>) -> R {
    Err(missing_function(ctx, "name"))
}

/// The error for a function argument that names nothing.
pub(super) fn missing_function(ctx: &Ctx<'_>, name: &str) -> CommandError {
    match ctx.arg(name) {
        Some(super::args::Value::Tag(id)) => CommandError::with_args(
            "commands.function.scheduled.no_functions",
            vec![Component::literal(id.clone()).into()],
        ),
        Some(super::args::Value::Id(id)) => CommandError::with_args(
            "arguments.function.unknown",
            vec![Arg::Str(id.clone().into())],
        ),
        _ => CommandError::new("command.failed"),
    }
}
