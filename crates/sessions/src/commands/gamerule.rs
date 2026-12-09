//! `/gamerule`, `/difficulty` and `/defaultgamemode`, plus the
//! `onGameRuleChanged` side effects shared with the `SetGameRule` packet.
//!
//! VANILLA: `unz/net/minecraft/server/commands/GameRuleCommand.java`,
//! `DifficultyCommand.java`, `DefaultGameModeCommands.java`,
//! `server/MinecraftServer.java` (`onGameRuleChanged` 2376-2416,
//! `setDifficulty` 1425-1431, `setDifficultyLocked` 1448-1451,
//! `sendDifficultyUpdate` 1453-1457, `enforceGameTypeForPlayers`
//! 1536-1554) and `server/dedicated/DedicatedServer.java`
//! (`getForcedGameType` is null unless `force-gamemode`).
use super::ops::Target;
use super::tree::{Kind, ROOT, graph};
use super::{CommandError, Ctx, tr};
use crate::gamerules::{self, DIFFICULTIES, GameRules, Rule};
use crate::replication::WorldOp;
use smolmc_protocol_777::text::Component;
use smolmc_world::WorldHandle;
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

type R = Result<i32, CommandError>;

/// `ClientboundGameEventPacket` types (`IMMEDIATE_RESPAWN` 11,
/// `LIMITED_CRAFTING` 12).
const IMMEDIATE_RESPAWN: u8 = 11;
const LIMITED_CRAFTING: u8 = 12;

/// Online players whose current world is `world`.
fn players_in(svc: &crate::Service, world: WorldHandle) -> Vec<Target> {
    let mut all = svc.commands.ops.online();
    all.retain(|t| t.cell.world.load(Relaxed) == world.id.0);
    all
}

/// Sends `packet(target)` to every player of `world`: the source's own
/// packets go into `own` (sent in order right after the command), every
/// other player's through its notice queue.
fn each_player(
    svc: &crate::Service,
    world: WorldHandle,
    me: Option<[u8; 16]>,
    own: &mut Vec<Vec<u8>>,
    packet: impl Fn(&Target) -> Vec<u8>,
) {
    for t in players_in(svc, world) {
        let p = packet(&t);
        if Some(t.uuid) == me {
            own.push(p);
        } else {
            svc.commands.ops.send_to(t.uuid, Arc::from(p));
        }
    }
}

/// `GameRules.set` followed by `MinecraftServer.onGameRuleChanged`.
pub(crate) fn apply(
    svc: &crate::Service,
    world: WorldHandle,
    rules: &GameRules,
    rule: Rule,
    value: i32,
    me: Option<[u8; 16]>,
    own: &mut Vec<Vec<u8>>,
) {
    rules.set(rule, value);
    let on = value != 0;
    match rule {
        Rule::ReducedDebugInfo => each_player(svc, world, me, own, |t| {
            smolmc_protocol_777::pvp::entity_event(t.entity, if on { 22 } else { 23 })
        }),
        Rule::LimitedCrafting | Rule::ImmediateRespawn => {
            let event = if rule == Rule::LimitedCrafting {
                LIMITED_CRAFTING
            } else {
                IMMEDIATE_RESPAWN
            };
            let packet = smolmc_protocol_777::ui::game_event(event, if on { 1.0 } else { 0.0 });
            each_player(svc, world, me, own, |_| packet.clone());
        }
        // `clockManager().createFullSyncPacket()` to every player; the
        // world task also stops or restarts its clock
        // (`ServerClockManager.tick`, `packNetworkState`).
        Rule::AdvanceTime => {
            if let Some(hub) = svc.replication.get() {
                let _ = hub.control_world(world.id, WorldOp::AdvanceTime { enabled: on });
            }
        }
        // The world's environment reads the rule each tick; wake its task
        // so a paused weather timer is rescheduled (`ServerLevel.tick`).
        Rule::AdvanceWeather => {
            if let Some(hub) = svc.replication.get() {
                let _ = hub.control_world(world.id, WorldOp::EnvWake);
            }
        }
        _ => {}
    }
}

/// The rule literal below `gamerule` (`pvp` or `minecraft:pvp`).
fn rule_literal(ctx: &Ctx<'_>) -> Option<Rule> {
    let g = graph();
    let skip = usize::from(ctx.level.root == ROOT);
    ctx.level
        .entries
        .iter()
        .skip(skip)
        .find(|e| g.node(e.node).kind == Kind::Literal)
        .and_then(|e| Rule::by_id(&g.node(e.node).name))
}

/// `GameRuleCommand.queryRule` / `setRule`.
pub fn gamerule(ctx: &mut Ctx<'_>) -> R {
    let Some(rule) = rule_literal(ctx) else {
        return super::handlers::unsupported(ctx);
    };
    let world = ctx.src.world;
    let rules = gamerules::of(world.id);
    let value = match rule.def().kind {
        gamerules::Kind::Bool => ctx.bool("value").map(i32::from),
        gamerules::Kind::Int { .. } => ctx.int("value"),
    };
    let Some(value) = value else {
        let current = rules.get(rule);
        ctx.success(
            tr(
                "commands.gamerule.query",
                vec![rule.id().into(), rule.serialize(current).into()],
            ),
            false,
        );
        return Ok(current);
    };
    let text = rule.serialize(value);
    if rules.get(rule) == value {
        return Err(CommandError::with_args(
            "commands.gamerule.not_set",
            vec![rule.id().into(), text.into()],
        ));
    }
    let me = ctx.src.uuid();
    let svc = ctx.svc;
    apply(svc, world, &rules, rule, value, me, &mut ctx.out.to_source);
    // The rule is set first, so `send_command_feedback` already applies
    // to this message.
    ctx.success(
        tr("commands.gamerule.set", vec![rule.id().into(), text.into()]),
        true,
    );
    Ok(value)
}

/// `Difficulty.getDisplayName`.
pub fn difficulty_name(id: u8) -> Component {
    Component::translatable(
        format!(
            "options.difficulty.{}",
            DIFFICULTIES[usize::from(id.min(3))]
        ),
        Vec::new(),
    )
}

/// `MinecraftServer.setDifficulty(difficulty, ignoreLock)`. Returns false
/// when the lock refused it.
pub(crate) fn set_difficulty(
    svc: &crate::Service,
    world: WorldHandle,
    id: u8,
    ignore_lock: bool,
    me: Option<[u8; 16]>,
    own: &mut Vec<Vec<u8>>,
) -> bool {
    let rules = gamerules::of(world.id);
    if !ignore_lock && rules.difficulty_locked() {
        return false;
    }
    rules.set_difficulty(id);
    // `DedicatedServer.setDifficulty` saves `difficulty`.
    svc.update_property("difficulty", DIFFICULTIES[usize::from(id.min(3))]);
    let packet = rules.difficulty_packet();
    each_player(svc, world, me, own, |_| packet.clone());
    true
}

/// `MinecraftServer.setDifficultyLocked`.
pub(crate) fn set_difficulty_locked(
    svc: &crate::Service,
    world: WorldHandle,
    locked: bool,
    me: Option<[u8; 16]>,
    own: &mut Vec<Vec<u8>>,
) {
    let rules = gamerules::of(world.id);
    rules.set_difficulty_locked(locked);
    let packet = rules.difficulty_packet();
    each_player(svc, world, me, own, |_| packet.clone());
}

/// `DifficultyCommand`.
pub fn difficulty(ctx: &mut Ctx<'_>) -> R {
    let world = ctx.src.world;
    let rules = gamerules::of(world.id);
    let Some(id) = (0..4u8).find(|&d| ctx.literal(DIFFICULTIES[usize::from(d)])) else {
        let current = rules.difficulty();
        ctx.success(
            tr(
                "commands.difficulty.query",
                vec![difficulty_name(current).into()],
            ),
            false,
        );
        return Ok(i32::from(current));
    };
    if rules.difficulty() == id {
        return Err(CommandError::with_args(
            "commands.difficulty.failure",
            vec![difficulty_name(id).into()],
        ));
    }
    let me = ctx.src.uuid();
    let svc = ctx.svc;
    set_difficulty(svc, world, id, true, me, &mut ctx.out.to_source);
    ctx.success(
        tr(
            "commands.difficulty.success",
            vec![difficulty_name(id).into()],
        ),
        true,
    );
    Ok(0)
}

/// `DefaultGameModeCommands.setMode`: `setDefaultGameType`, then
/// `enforceGameTypeForPlayers(getForcedGameType())`, which changes no one
/// without `force-gamemode` (not honoured by SmolMC yet) and returns 0.
pub fn defaultgamemode(ctx: &mut Ctx<'_>) -> R {
    let Some(super::args::Value::GameMode(mode)) = ctx.arg("gamemode").cloned() else {
        return super::handlers::unsupported(ctx);
    };
    gamerules::of(ctx.src.world.id).set_default_mode(mode);
    // `DedicatedServer.setDefaultGameType` saves `gamemode`.
    ctx.svc.update_property(
        "gamemode",
        crate::properties::GAME_MODES[usize::from(mode.min(3))],
    );
    let name = Component::key(super::handlers::GAME_MODE_KEYS[usize::from(mode.min(3))]);
    ctx.success(
        tr("commands.defaultgamemode.success", vec![name.into()]),
        true,
    );
    Ok(0)
}

/// `ServerGamePacketListenerImpl.handleChangeDifficulty` (2420-2427),
/// `handleLockDifficulty` (2440-2445) and `handleSetGameRule` (861-897):
/// GAMEMASTERS only (a dedicated server has no singleplayer owner);
/// otherwise ignored. Returns the sender's own packets.
pub(crate) fn handle_packet(
    svc: &crate::Service,
    world: WorldHandle,
    me: [u8; 16],
    level: u8,
    event: smolmc_protocol_777::play::Event,
) -> Vec<Vec<u8>> {
    use smolmc_protocol_777::play::Event;
    let mut own = Vec::new();
    if level < 2 {
        return own;
    }
    match event {
        Event::ChangeDifficulty(id) => {
            set_difficulty(svc, world, id, false, Some(me), &mut own);
        }
        Event::LockDifficulty(locked) => {
            set_difficulty_locked(svc, world, locked, Some(me), &mut own);
        }
        Event::SetGameRules(entries) => {
            let rules = gamerules::of(world.id);
            for (key, text) in entries {
                // Unknown keys and values `GameRule.deserialize` rejects are
                // skipped; `GameRules.set` has no unchanged check.
                let Some((rule, value)) =
                    Rule::by_id(&key).and_then(|r| r.deserialize(&text).map(|v| (r, v)))
                else {
                    continue;
                };
                apply(svc, world, &rules, rule, value, Some(me), &mut own);
                // `broadcastGameRuleChangeToOperators`: a system message to
                // every online operator.
                let message = tr(
                    "commands.gamerule.set",
                    vec![rule.id().into(), rule.serialize(value).into()],
                );
                let Ok(packet) = smolmc_protocol_777::text::system_chat(&message, false) else {
                    continue;
                };
                let ops = &svc.commands.ops;
                for t in ops.online() {
                    if !ops.is_op(t.uuid) {
                        continue;
                    }
                    if t.uuid == me {
                        own.push(packet.clone());
                    } else {
                        ops.send_to(t.uuid, Arc::from(packet.clone()));
                    }
                }
            }
        }
        _ => {}
    }
    own
}
