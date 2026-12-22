//! Combat-facing commands: `/damage` (`server/commands/DamageCommand.java`),
//! `/enchant` (`EnchantCommand.java`) and `/item replace entity`
//! (`item/ItemCommands.java`, `EntityItemAccessor.java`).
use super::ops::Target;
use super::selector::Filter;
use super::{CommandError, Ctx, Deferred, tr};
use crate::damage::{Cause, Party};
use crate::replication::{DamageBy, PlayerOp, WorldOp};
use smolmc_protocol_777::components as comp;
use smolmc_protocol_777::encode_varint;
use smolmc_protocol_777::pvp::Item;
use smolmc_protocol_777::text::Component;
use std::sync::atomic::Ordering::Relaxed;

type R = Result<i32, CommandError>;

fn party(t: &Target) -> Party {
    Party {
        entity: t.entity,
        name: t.name.as_ref().into(),
        uuid: t.uuid,
        held_name: None,
    }
}

/// `EntitySelectorOptions` `type` filter: the mob kind (and the selector
/// text, for the feedback) a `@e[type=<mob>]` selector matches —
/// `EntityArgument.getEntity` includes mobs, not just players.
fn selector_mob(
    ctx: &Ctx<'_>,
    arg: &str,
) -> Result<(crate::replication::mobs::MobKind, String), CommandError> {
    let notfound = || CommandError::new("argument.entity.notfound.entity");
    let Some(sel) = ctx.selector(arg) else {
        return Err(notfound());
    };
    for f in &sel.filters {
        if let Filter::Type(path, false) = f
            && path.as_str() != "player"
            && let Some(kind) = crate::replication::mobs::MobKind::from_name(path)
        {
            return Ok((kind, path.to_string()));
        }
    }
    Err(notfound())
}

/// The world-simulated entity kinds (`sim.specials`) — the non-mob,
/// non-player entities SmolMC resolves. `EntityArgument.getEntity` takes
/// ANY entity (`DamageCommand` `by`/`from`, `/data get entity`); a selector
/// naming one of these kinds resolves hub-side to the first match.
const SIM_KINDS: [&str; 9] = [
    "end_crystal",
    "wind_charge",
    "breeze_wind_charge",
    "shulker_bullet",
    "block_display",
    "item_display",
    "text_display",
    "marker",
    "interaction",
];

/// `EntitySelectorOptions` `type` filter for a world-simulated entity kind:
/// the registry path (no `minecraft:` prefix) the `@e[type=<kind>]`
/// selector names. Not a mob, not a player, not simulated → not found.
pub(crate) fn selector_sim(ctx: &Ctx<'_>, arg: &str) -> Result<String, CommandError> {
    let notfound = || CommandError::new("argument.entity.notfound.entity");
    let Some(sel) = ctx.selector(arg) else {
        return Err(notfound());
    };
    for f in &sel.filters {
        if let Filter::Type(path, false) = f {
            let path = path.strip_prefix("minecraft:").unwrap_or(path.as_str());
            if SIM_KINDS.contains(&path) {
                return Ok(path.to_owned());
            }
        }
    }
    Err(notfound())
}

/// `damage <target> <amount> [<damageType> [at <location> | by <entity>
/// [from <cause>]]]`. The world applies `hurtServer` and replies; the
/// feedback follows in [`finish_damage`].
pub fn damage(ctx: &mut Ctx<'_>) -> R {
    let amount = ctx.float("amount").unwrap_or(0.);
    let type_id = match ctx.str("damageType") {
        // `damageSources().generic()`.
        None => crate::damage::id("generic"),
        Some(id) => crate::damage::id(id),
    }
    .ok_or_else(|| CommandError::new("command.failed"))?;
    let at = if ctx.literal("at") {
        ctx.position("location")
    } else {
        None
    };
    // `EntityArgument.getEntity`: an online player, else a mob matched by
    // the selector's type filter, else a world-simulated entity kind
    // (a marker is not a `MobKind`; `DamageCommand`'s `by` takes any
    // entity). A mob/sim target routes through
    // `WorldOp::CommandDamageMob`: the hub resolves the kinds to entity
    // ids and applies `hurtServer` with the same source shape (`by e` is
    // direct and causing alike). LIMIT: `by <mob> from <cause>` ignores
    // `from`.
    let target = match ctx.entity("target") {
        Ok(t) => t,
        Err(_) => {
            let (kind, name) = selector_mob(ctx, "target")?;
            let by = if ctx.literal("by") {
                Some(match ctx.entity("entity") {
                    Ok(t) => DamageBy::Player(Box::new(party(&t))),
                    Err(_) => match selector_sim(ctx, "entity") {
                        Ok(sim) => DamageBy::Sim(sim),
                        Err(_) => DamageBy::Mob(selector_mob(ctx, "entity")?.0),
                    },
                })
            } else {
                None
            };
            let (tx, rx) = tokio::sync::oneshot::channel();
            ctx.svc
                .replication
                .get()
                .ok_or_else(|| CommandError::new("command.failed"))?
                .control_world(
                    ctx.src.world.id,
                    WorldOp::CommandDamageMob {
                        target: kind,
                        by,
                        amount,
                        type_id,
                        reply: Some(tx),
                    },
                )
                .map_err(|_| CommandError::new("command.failed"))?;
            ctx.deferred.push(Deferred::Damage {
                rx,
                amount,
                target: Component::literal(name),
            });
            return Ok(1);
        }
    };
    // `new DamageSource(type, direct, causing)`: `by e` is both, `from c`
    // replaces the causing entity. A mob/sim `by` resolves hub-side (the
    // command side has no entity ids); `from` after a non-player `by` is
    // not modelled (mirrors the mob-target path LIMIT).
    let (direct, causing, by_mob, by_sim) = if ctx.literal("by") {
        match ctx.entity("entity") {
            Ok(t) => {
                let direct = party(&t);
                let causing = if ctx.literal("from") {
                    party(&ctx.entity("cause")?)
                } else {
                    direct.clone()
                };
                (Some(direct), Some(causing), None, None)
            }
            Err(_) => match selector_sim(ctx, "entity") {
                // `DamageCommand` `by`: `EntityArgument.entity()` — a
                // world-simulated kind (a marker is not a `MobKind`).
                Ok(sim) => (None, None, None, Some(sim)),
                Err(_) => (None, None, Some(selector_mob(ctx, "entity")?.0), None),
            },
        }
    } else {
        (None, None, None, None)
    };
    let cause = Cause {
        type_id,
        causing,
        direct,
    };
    let (tx, rx) = tokio::sync::oneshot::channel();
    let world = smolmc_world::WorldId(target.cell.world.load(Relaxed));
    ctx.svc
        .replication
        .get()
        .ok_or_else(|| CommandError::new("command.failed"))?
        .control_player(
            target.entity,
            world,
            PlayerOp::Damage {
                amount,
                cause: Box::new(cause),
                by_mob,
                by_sim,
                at,
                // `hurtServer(stack.getLevel(), ...)`: the DamageEvent goes
                // out on the COMMAND source's level; when that level is not
                // the target's world, its ChunkMap does not track the target
                // and nobody receives the event.
                suppress_event: ctx.src.world.id != world,
                reply: tx,
            },
        )
        .map_err(|_| CommandError::new("command.failed"))?;
    ctx.deferred.push(Deferred::Damage {
        rx,
        amount,
        target: target.display_name(),
    });
    Ok(1)
}

/// `DamageCommand.damage` after `hurtServer` returned `hurt`.
pub fn finish_damage(ctx: &mut Ctx<'_>, hurt: bool, amount: f32, target: Component) {
    if hurt {
        ctx.success(
            tr(
                "commands.damage.success",
                vec![amount.into(), target.into()],
            ),
            true,
        );
    } else {
        ctx.failure(Component::key("commands.damage.invulnerable"));
    }
}

// ---------------------------------------------------------------------------
// AttributeCommand.
// ---------------------------------------------------------------------------

/// `minecraft:attribute` registry ids SmolMC reads (generated `ids.rs`
/// ATTRIBUTES, mirrored by `item_arg.rs::attribute_id`).
fn attribute_id(path: &str) -> Option<i32> {
    Some(match path {
        "armor" => 1,
        "armor_toughness" => 2,
        "attack_damage" => 3,
        "attack_knockback" => 4,
        "attack_speed" => 5,
        "block_interaction_range" => 8,
        "entity_interaction_range" => 13,
        "knockback_resistance" => 20,
        "sweeping_damage_ratio" => 35,
        _ => return None,
    })
}

/// `attribute <target> <attribute> base set <value>` — the base-value
/// replacement (`AttributeCommand.java:48,152`). LIMIT: the `get` /
/// `modifier` / `reset` subcommands and non-player attribute holders are
/// not modelled; the attribute-name set covers the combat attributes.
pub fn attribute(ctx: &mut Ctx<'_>) -> R {
    let target = ctx.entity("target")?;
    if !ctx.literal("base") || !ctx.literal("set") {
        return Err(CommandError::new("command.failed"));
    }
    let name = ctx.str("attribute").unwrap_or_default();
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    let Some(attr) = attribute_id(path) else {
        return Err(CommandError::new("command.failed"));
    };
    let value = ctx.double("value").unwrap_or(0.);
    let (tx, rx) = tokio::sync::oneshot::channel();
    let world = smolmc_world::WorldId(target.cell.world.load(Relaxed));
    ctx.svc
        .replication
        .get()
        .ok_or_else(|| CommandError::new("command.failed"))?
        .control_player(
            target.entity,
            world,
            PlayerOp::SetAttributeBase {
                attr,
                value,
                reply: tx,
            },
        )
        .map_err(|_| CommandError::new("command.failed"))?;
    ctx.deferred.push(Deferred::Attribute {
        rx,
        // `Attribute.getAttributeDescription`: `getDescriptionId()` —
        // `attribute.name.<path>`, not the registry id.
        attr: Component::translatable(format!("attribute.name.{path}"), Vec::new()),
        target: target.display_name(),
        value,
    });
    Ok(1)
}

/// `AttributeCommand` after `setBaseValue` succeeded.
pub fn finish_attribute(
    ctx: &mut Ctx<'_>,
    set: bool,
    attr: Component,
    target: Component,
    value: f64,
) {
    if set {
        ctx.success(
            tr(
                "commands.attribute.base_value.set.success",
                vec![
                    attr.into(),
                    target.into(),
                    // `Double.toString` (1 → "1.0").
                    Component::literal(super::data::java_double(value)).into(),
                ],
            ),
            // `AttributeCommand.java:153`: executor-only, no admin broadcast.
            false,
        );
    } else {
        ctx.failure(Component::key("command.failed"));
    }
}

// ---------------------------------------------------------------------------
// EnchantCommand.
// ---------------------------------------------------------------------------

/// `ItemStack.getHoverName`: the custom name, else the item name.
fn hover_name(item: Item) -> Component {
    match item.custom_name() {
        Some(name) => Component::raw(name.into()),
        None => {
            let id = item.info().map_or("minecraft:air", |i| i.name);
            let path = id.strip_prefix("minecraft:").unwrap_or(id);
            let kind = if super::registries::BLOCKS.contains(&path) {
                "block"
            } else {
                "item"
            };
            Component::translatable(format!("{kind}.minecraft.{path}"), Vec::new())
        }
    }
}

/// `item` with `id` at `level` merged into its enchantments
/// (`ItemEnchantments.Mutable.upgrade`: level 0 changes nothing, otherwise
/// the higher level wins). `None` when no patch handle is left.
fn enchanted(item: Item, id: u8, level: i32) -> Option<Item> {
    if level <= 0 {
        return Some(item);
    }
    let level = level.min(comp::MAX_ENCHANTMENT_LEVEL) as u8;
    let mut list: Vec<(u8, u8)> = item.enchantments().to_vec();
    match list.iter_mut().find(|(e, _)| *e == id) {
        Some(entry) => entry.1 = entry.1.max(level),
        None => list.push((id, level)),
    }
    let mut value = Vec::with_capacity(1 + list.len() * 3);
    encode_varint(list.len() as i32, &mut value);
    for (e, l) in list {
        encode_varint(i32::from(e), &mut value);
        encode_varint(i32::from(l), &mut value);
    }
    let mut patch = comp::Builder::from_patch(item.patch());
    patch.set(comp::ty::ENCHANTMENTS, value).ok()?;
    let handle = comp::intern(patch.build())?;
    Item::with_components(item.id(), item.count(), item.damage(), handle)
}

/// `enchant <targets> <enchantment> [<level>]`.
pub fn enchant(ctx: &mut Ctx<'_>) -> R {
    let targets = ctx.entities("targets")?;
    let name = ctx.str("enchantment").unwrap_or("").to_owned();
    let id = comp::enchantment_id(&name).ok_or_else(|| CommandError::new("command.failed"))?;
    let info = crate::enchant::info(id).ok_or_else(|| CommandError::new("command.failed"))?;
    let level = ctx.int("level").unwrap_or(1);
    if level > i32::from(info.max_level) {
        return Err(CommandError::with_args(
            "commands.enchant.failed.level",
            vec![level.into(), i32::from(info.max_level).into()],
        ));
    }
    let single = targets.len() == 1;
    let mut done = Vec::new();
    for t in &targets {
        let Some(game) = ctx.svc.worlds.player_game(t.entity) else {
            continue;
        };
        let main = game.lock().unwrap().inventory.main();
        if main == Item::Empty {
            if single {
                return Err(CommandError::with_args(
                    "commands.enchant.failed.itemless",
                    vec![t.name.to_string().into()],
                ));
            }
            continue;
        }
        let book = smolmc_protocol_777::items::item_id("minecraft:enchanted_book");
        let existing = if Some(main.id()) == book {
            main.patch().map_or(&[][..], |p| p.stored_enchantments())
        } else {
            main.enchantments()
        };
        if crate::enchant::can_enchant(id, main)
            && existing
                .iter()
                .all(|&(e, _)| crate::enchant::compatible(e, id))
        {
            let item =
                enchanted(main, id, level).ok_or_else(|| CommandError::new("command.failed"))?;
            if item != main {
                player_op(ctx, t, PlayerOp::ReplaceMainHand { expect: main, item })?;
            }
            done.push(t);
        } else if single {
            return Err(CommandError::with_args(
                "commands.enchant.failed.incompatible",
                vec![hover_name(main).into()],
            ));
        }
    }
    let msg = match done.as_slice() {
        [] => return Err(CommandError::new("commands.enchant.failed")),
        [t] => tr(
            "commands.enchant.success.single",
            vec![
                crate::enchant::full_name(id, level).into(),
                t.display_name().into(),
            ],
        ),
        many => tr(
            "commands.enchant.success.multiple",
            vec![
                crate::enchant::full_name(id, level).into(),
                (many.len() as i32).into(),
            ],
        ),
    };
    ctx.success(msg, true);
    Ok(done.len() as i32)
}

fn player_op(ctx: &Ctx<'_>, t: &Target, op: PlayerOp) -> Result<(), CommandError> {
    let world = smolmc_world::WorldId(t.cell.world.load(Relaxed));
    ctx.svc
        .replication
        .get()
        .ok_or_else(|| CommandError::new("command.failed"))?
        .control_player(t.entity, world, op)
        .map_err(|_| CommandError::new("command.failed"))
}

// ---------------------------------------------------------------------------
// ItemCommands (`item replace entity`).
// ---------------------------------------------------------------------------

/// `SlotRanges` names of a player's slots as inventory-menu indices
/// (`MAIN_HAND` for `weapon`/`weapon.mainhand`).
fn player_slots(name: &str) -> Option<Vec<u8>> {
    let main = crate::replication::MAIN_HAND;
    let range = |prefix: &str, first: u8, n: u8| -> Option<Vec<u8>> {
        let rest = name.strip_prefix(prefix)?;
        if rest == "*" {
            return Some((0..n).map(|i| first + i).collect());
        }
        let i: u8 = rest.parse().ok()?;
        (i < n).then(|| vec![first + i])
    };
    Some(match name {
        "weapon" | "weapon.mainhand" => vec![main],
        "weapon.offhand" => vec![45],
        "weapon.*" => vec![main, 45],
        "armor.head" => vec![5],
        "armor.chest" => vec![6],
        "armor.legs" => vec![7],
        "armor.feet" => vec![8],
        "armor.*" => vec![8, 7, 6, 5],
        _ => {
            if let Some(v) = range("hotbar.", 36, 9).or_else(|| range("inventory.", 9, 27)) {
                v
            } else {
                // `container.0-8` is the hotbar, `container.9-35` the main
                // inventory (`Inventory` slot order).
                let rest = name.strip_prefix("container.")?;
                let map = |i: u8| if i < 9 { 36 + i } else { i };
                if rest == "*" {
                    (0..36).map(map).collect()
                } else {
                    let i: u8 = rest.parse().ok()?;
                    (i < 36).then(|| vec![map(i)])?
                }
            }
        }
    })
}

/// `item replace entity <target> <slots> with <item> [<count>]`. Block
/// targets, `from` sources and `item modify` are not modelled
/// (`command.failed`).
pub fn item(ctx: &mut Ctx<'_>) -> R {
    if !ctx.literal("replace") || !ctx.literal("entity") || !ctx.literal("with") {
        return super::handlers::unsupported(ctx);
    }
    let targets = ctx.entities("target")?;
    let slot_name = ctx.raw("slots").unwrap_or("").to_owned();
    let raw = ctx.str("item").unwrap_or("").to_owned();
    let count = ctx.int("count").unwrap_or(1);
    let input = super::item_arg::parse(&raw)?;
    let id = input.id.clone();
    let item = input.create(count)?;
    let (_, potion_kind) = super::handlers::item_spec(&raw);
    let Some(slots) = player_slots(&slot_name) else {
        return Err(CommandError::with_args(
            "commands.item.target.no_such_slot",
            vec![slot_name.into()],
        ));
    };
    for t in &targets {
        player_op(
            ctx,
            t,
            PlayerOp::SetSlots {
                slots: slots.clone(),
                item,
                potion_kind,
            },
        )?;
    }
    let shown = super::handlers::stack_display(&id, item);
    let msg = if let [t] = targets.as_slice() {
        tr(
            "commands.item.entity.replace.success.single.known_item",
            vec![
                (slots.len() as i32).into(),
                t.display_name().into(),
                shown.into(),
            ],
        )
    } else {
        tr(
            "commands.item.entity.replace.success.multiple.known_item",
            vec![(targets.len() as i32).into(), shown.into()],
        )
    };
    ctx.success(msg, true);
    Ok((slots.len() * targets.len()) as i32)
}
