//! Chat commands: `/msg` (`/tell`, `/w`), `/me`, `/say`, `/teammsg`
//! (`/tm`) and `/tellraw`.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/commands/MsgCommand.java` `sendMessage`: per target, the
//!   source gets `MSG_COMMAND_OUTGOING` bound with the target's display name,
//!   then the target gets `MSG_COMMAND_INCOMING`.
//! - `commands/arguments/MessageArgument.java`: an unsigned command is
//!   `PlayerChatMessage.system(text)` → `OutgoingChatMessage.Disguised` →
//!   `ClientboundDisguisedChatPacket`; `Message.toComponent` replaces
//!   selector parts with `EntitySelector.joinNames` (only parsed with
//!   `COMMANDS_ENTITY_SELECTORS`).
//! - `server/commands/EmoteCommands.java`, `SayCommand.java`:
//!   `PlayerList.broadcastChatMessage` with `EMOTE_COMMAND` / `SAY_COMMAND`
//!   bound to the source's display name.
//! - `server/commands/TeamMsgCommand.java`: `commands.teammsg.failed.noteam`
//!   without a team (`scoreboard::Board`); otherwise the sender and the
//!   online members of its team, outgoing/incoming team chat types with
//!   the team's formatted name as target.
//! - `server/commands/TellRawMessageCommand.java`: `sendSystemMessage` per
//!   target, no feedback.
//!
//! Broadcasts reach the players of the source's world instance (the
//! instance is SmolMC's player-list scope, as for chat); visibility filters
//! run on each receiving connection.
use super::args::{Message, Value};
use super::handlers::select;
use super::ops::Target;
use super::{CommandError, Ctx};
use crate::social::{self, chat_type};
use smolmc_protocol_777::text::{Click, Color, Component, Hover};
use std::sync::atomic::Ordering::Relaxed;

type R = Result<i32, CommandError>;

/// `EntitySelector.joinNames`: display names, gray ", " separators.
pub fn join_names(targets: &[Target]) -> Component {
    if targets.len() == 1 {
        return targets[0].display_name();
    }
    let mut c = Component::empty();
    for (i, t) in targets.iter().enumerate() {
        if i > 0 {
            c.push(Component::literal(", ").color(Color::Gray));
        }
        c.push(t.display_name());
    }
    c
}

/// `MessageArgument.Message.toComponent`.
fn message(ctx: &Ctx<'_>, name: &str) -> Component {
    let Some(Value::Message(Message { text, parts })) = ctx.arg(name) else {
        return Component::empty();
    };
    if parts.is_empty() {
        return Component::literal(text.clone());
    }
    let mut out = Component::literal(text[..parts[0].0].to_owned());
    let mut last = parts[0].0;
    for (start, end, sel) in parts {
        if *start > last {
            out.push(Component::literal(text[last..*start].to_owned()));
        }
        let found = select(ctx, sel);
        if !found.is_empty() {
            out.push(join_names(&found));
        }
        last = *end;
    }
    if last < text.len() {
        out.push(Component::literal(text[last..].to_owned()));
    }
    out
}

/// `PlayerList.broadcastChatMessage` for a disguised message: every player
/// of the source's instance (the console reaches every online player).
fn broadcast(ctx: &mut Ctx<'_>, packet: Vec<u8>) {
    let world = ctx.src.uuid().map(|_| ctx.src.world.id.0);
    let packet: std::sync::Arc<[u8]> = packet.into();
    for t in ctx.svc.commands.ops.online() {
        if world.is_some_and(|w| t.cell.world.load(Relaxed) != w) {
            continue;
        }
        ctx.send_to(&t, packet.to_vec());
    }
}

/// `MsgCommand` (`/tell` and `/w` redirect here).
pub fn msg(ctx: &mut Ctx<'_>) -> R {
    let targets = ctx.players("targets")?;
    let content = message(ctx, "message");
    let sender = ctx.src.display_name();
    for t in &targets {
        let target = t.display_name();
        let outgoing = social::disguised_chat(
            &content,
            chat_type::MSG_COMMAND_OUTGOING,
            &sender,
            Some(&target),
        );
        if ctx.src.uuid().is_some() {
            ctx.out.to_source.push(outgoing);
        } else {
            // `CommandSourceStack.sendChatMessage` for a non-player source.
            ctx.out
                .log
                .push(format!("-> {}: {}", t.name, content.plain()));
        }
        let incoming =
            social::disguised_chat(&content, chat_type::MSG_COMMAND_INCOMING, &sender, None);
        ctx.send_to(t, incoming);
    }
    Ok(targets.len() as i32)
}

/// `EmoteCommands`: `/me <action>`.
pub fn me(ctx: &mut Ctx<'_>) -> R {
    let content = message(ctx, "action");
    let packet = social::disguised_chat(
        &content,
        chat_type::EMOTE_COMMAND,
        &ctx.src.display_name(),
        None,
    );
    broadcast(ctx, packet);
    Ok(1)
}

/// `SayCommand`: `/say <message>`.
pub fn say(ctx: &mut Ctx<'_>) -> R {
    let content = message(ctx, "message");
    let packet = social::disguised_chat(
        &content,
        chat_type::SAY_COMMAND,
        &ctx.src.display_name(),
        None,
    );
    broadcast(ctx, packet);
    Ok(1)
}

/// `TeamMsgCommand` (`/tm` redirects here): the sender's team, read from
/// the server scoreboard. Every online player on that team receives the
/// message bound to `TEAM_MSG_COMMAND_INCOMING`, the sender
/// `TEAM_MSG_COMMAND_OUTGOING`; both carry the team's formatted name
/// (hover `chat.type.team.hover`, click suggest `/teammsg `) as target.
pub fn teammsg(ctx: &mut Ctx<'_>) -> R {
    let Some(uuid) = ctx.src.uuid() else {
        return Err(CommandError::new("permissions.requires.entity"));
    };
    let sender_name = ctx.src.text_name().to_owned();
    // One scoreboard read: the team, its formatted name, the sender's
    // team-formatted display name and the online members.
    let found = ctx.svc.commands.scores.read(|st| {
        let team = st.team_of(&sender_name)?;
        let t = st.team(team);
        let target = t
            .formatted()
            .hover(Hover::ShowText(Box::new(Component::key(
                "chat.type.team.hover",
            ))))
            .click(Click::SuggestCommand("/teammsg ".into()));
        let name = st.player_name(&sender_name, uuid, false);
        let members: Vec<Box<str>> = t.members.clone();
        Some((target, name, members))
    });
    let Some((target, name, members)) = found else {
        return Err(CommandError::new("commands.teammsg.failed.noteam"));
    };
    // `PlayerList.getPlayers()` filtered to the sender and its team.
    let receivers: Vec<Target> = ctx
        .svc
        .commands
        .ops
        .online()
        .into_iter()
        .filter(|t| t.uuid == uuid || members.iter().any(|m| **m == *t.name))
        .collect();
    if receivers.is_empty() {
        return Ok(0);
    }
    let content = message(ctx, "message");
    let outgoing = social::disguised_chat(
        &content,
        chat_type::TEAM_MSG_COMMAND_OUTGOING,
        &name,
        Some(&target),
    );
    let incoming = social::disguised_chat(
        &content,
        chat_type::TEAM_MSG_COMMAND_INCOMING,
        &name,
        Some(&target),
    );
    for t in &receivers {
        let packet = if t.uuid == uuid {
            outgoing.clone()
        } else {
            incoming.clone()
        };
        ctx.send_to(t, packet);
    }
    Ok(receivers.len() as i32)
}

/// `TellRawMessageCommand`.
pub fn tellraw(ctx: &mut Ctx<'_>) -> R {
    let targets = ctx.players("targets")?;
    let Some(Value::Component(nbt)) = ctx.arg("message").cloned() else {
        return Err(CommandError::new("command.failed"));
    };
    let text = Component::raw(nbt);
    for t in &targets {
        ctx.tell(t, &text);
    }
    Ok(targets.len() as i32)
}
