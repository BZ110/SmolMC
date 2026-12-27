//! `/recipe give|take <targets> <key|*>` (`commands/RecipeCommand.java`).
//!
//! VANILLA: `giveRecipes` -> `ServerPlayer.awardRecipes` (the
//! `ServerRecipeBook.addRecipes` ADD packet), `takeRecipes` ->
//! `resetRecipes` (the REMOVE packet); feedback
//! `commands.recipe.{give,take}.success.{single,multiple}` with the recipe
//! count and the target display name.
//!
//! LIMITS: SmolMC has no recipe resource-key registry, so a key matches the
//! book display whose output item id equals the key's item id (for every
//! generated display the vanilla recipe key equals its output item); `*`
//! covers every book display.

use super::ops::Target;
use super::reader::CommandError;
use super::{Ctx, tr};
use crate::replication::PlayerOp;
use std::sync::atomic::Ordering::Relaxed;

type R = Result<i32, CommandError>;

fn hub<'a>(ctx: &'a Ctx<'_>) -> Option<&'a crate::replication::Hub> {
    ctx.svc.replication.get()
}

fn player_op(ctx: &Ctx<'_>, t: &Target, op: PlayerOp) -> Result<(), CommandError> {
    let world = smolmc_world::WorldId(t.cell.world.load(Relaxed));
    hub(ctx)
        .ok_or_else(|| CommandError::new("command.failed"))?
        .control_player(t.entity, world, op)
        .map_err(|_| CommandError::new("command.failed"))
}

/// The book display ids for `key`: `*` = every display, otherwise the item
/// id the key names (the display's output).
fn displays(key: &str) -> Option<Vec<u16>> {
    if key == "*" {
        return Some(
            (0..crate::crafting::RECIPES.len())
                .map(|i| i as u16)
                .collect(),
        );
    }
    let name = key.strip_prefix("minecraft:").unwrap_or(key);
    let item = smolmc_protocol_777::items::item_id(&format!("minecraft:{name}"))?;
    let found = crate::crafting::by_output(item);
    (!found.is_empty()).then_some(found)
}

/// `/recipe give|take <targets> <key|*>`.
pub fn recipe(ctx: &mut Ctx<'_>) -> R {
    let give = ctx.literal("give");
    let take = ctx.literal("take");
    if !give && !take {
        return super::handlers::unsupported(ctx);
    }
    let targets = ctx.players("targets")?;
    let key = match ctx.raw("recipe") {
        Some(k) => k.to_owned(),
        None if ctx.literal("*") => "*".to_owned(),
        _ => return Err(CommandError::new("command.failed")),
    };
    let Some(ids) = displays(&key) else {
        return Err(CommandError::new(if give {
            "commands.recipe.give.failed"
        } else {
            "commands.recipe.take.failed"
        }));
    };
    let count = ids.len() as i32;
    for t in &targets {
        player_op(
            ctx,
            t,
            PlayerOp::RecipeBook {
                give: if give { ids.clone() } else { Vec::new() },
                take: if take { ids.clone() } else { Vec::new() },
            },
        )?;
    }
    let message = if targets.len() == 1 {
        if give {
            tr(
                "commands.recipe.give.success.single",
                vec![count.into(), targets[0].display_name().into()],
            )
        } else {
            tr(
                "commands.recipe.take.success.single",
                vec![count.into(), targets[0].display_name().into()],
            )
        }
    } else if give {
        tr(
            "commands.recipe.give.success.multiple",
            vec![count.into(), (targets.len() as i32).into()],
        )
    } else {
        tr(
            "commands.recipe.take.success.multiple",
            vec![count.into(), (targets.len() as i32).into()],
        )
    };
    ctx.success(message, true);
    Ok(1)
}
