//! `CommandSourceStack` equivalent and feedback routing.
//!
//! VANILLA: `commands/CommandSourceStack.java` (`sendSuccess`,
//! `broadcastToAdmins`, `sendFailure`, `sendSystemMessage`),
//! `server/level/ServerPlayer.java` (`acceptsSuccess` = the
//! `send_command_feedback` game rule, `acceptsFailure` and
//! `shouldInformAdmins` = true), `server/MinecraftServer.java`
//! (`createCommandSourceStack`: OWNER, "Server", spawn lower corner,
//! rotation zero) and `server/dedicated/DedicatedServer.java`
//! (`shouldInformAdmins` = `broadcast-console-to-ops`, default true).
use super::ops::{Operators, display_name};
use smolmc_protocol_777::text::{Color, Component, system_chat};
use smolmc_world::WorldHandle;
use std::sync::Arc;

/// Settings the feedback path reads: `GameRules.SEND_COMMAND_FEEDBACK` and
/// `LOG_ADMIN_COMMANDS` of the source world ([`super::Ctx::rules`]) and the
/// `broadcast-console-to-ops` property (vanilla default here).
#[derive(Clone, Copy, Debug)]
pub struct FeedbackRules {
    pub send_command_feedback: bool,
    pub log_admin_commands: bool,
    pub broadcast_console_to_ops: bool,
}

impl Default for FeedbackRules {
    fn default() -> Self {
        Self {
            send_command_feedback: true,
            log_admin_commands: true,
            broadcast_console_to_ops: true,
        }
    }
}

#[derive(Clone, Debug)]
pub enum Origin {
    Player {
        entity: i32,
        uuid: [u8; 16],
        name: Arc<str>,
    },
    Console,
}

/// Who runs a command, from where, with which permission level.
#[derive(Clone, Debug)]
pub struct Source {
    pub origin: Origin,
    pub level: u8,
    pub pos: [f64; 3],
    /// (yaw, pitch); vanilla stores `Vec2(xRot, yRot)`.
    pub rot: [f32; 2],
    pub world: WorldHandle,
    /// The `CommandSource` that receives feedback when `execute as` gave
    /// the stack another entity (`CommandSourceStack.withEntity` keeps the
    /// original source). `None`: `origin` itself.
    pub caller: Option<Origin>,
    /// `EntityAnchorArgument.Anchor.EYES` (`execute anchored eyes`).
    pub anchor_eyes: bool,
    /// Index into `commands::exec::DIMENSIONS` (`execute in`).
    pub dimension: u8,
}

impl Source {
    pub fn player(
        entity: i32,
        uuid: [u8; 16],
        name: Arc<str>,
        level: u8,
        pos: [f64; 3],
        rot: [f32; 2],
        world: WorldHandle,
    ) -> Self {
        Self {
            origin: Origin::Player { entity, uuid, name },
            level,
            pos,
            rot,
            world,
            caller: None,
            anchor_eyes: false,
            dimension: 0,
        }
    }
    /// `MinecraftServer.createCommandSourceStack`.
    pub fn console(spawn: [f64; 3], world: WorldHandle) -> Self {
        Self {
            origin: Origin::Console,
            level: 4,
            pos: spawn.map(f64::floor),
            rot: [0.0, 0.0],
            world,
            caller: None,
            anchor_eyes: false,
            dimension: 0,
        }
    }
    pub fn uuid(&self) -> Option<[u8; 16]> {
        match &self.origin {
            Origin::Player { uuid, .. } => Some(*uuid),
            Origin::Console => None,
        }
    }
    pub fn entity(&self) -> Option<i32> {
        match &self.origin {
            Origin::Player { entity, .. } => Some(*entity),
            Origin::Console => None,
        }
    }
    /// `CommandSourceStack.getDisplayName`.
    pub fn display_name(&self) -> Component {
        match &self.origin {
            Origin::Player { uuid, name, .. } => display_name(name, *uuid),
            Origin::Console => Component::literal("Server"),
        }
    }
    /// The origin feedback is delivered to (`CommandSourceStack.source`).
    pub fn feedback(&self) -> &Origin {
        self.caller.as_ref().unwrap_or(&self.origin)
    }
    /// UUID of the player that receives this source's feedback.
    pub fn feedback_uuid(&self) -> Option<[u8; 16]> {
        match self.feedback() {
            Origin::Player { uuid, .. } => Some(*uuid),
            Origin::Console => None,
        }
    }
    pub fn text_name(&self) -> &str {
        match &self.origin {
            Origin::Player { name, .. } => name,
            Origin::Console => "Server",
        }
    }
}

/// Messages produced by one command execution. Packets for the source
/// player are returned to its connection (it is mid-command, so they are
/// sent in order right after); other players get theirs through the
/// operator directory.
#[derive(Default)]
pub struct Output {
    pub to_source: Vec<Vec<u8>>,
    /// Console lines (rendered with [`Component::plain`]).
    pub log: Vec<String>,
}

impl Output {
    fn deliver(&mut self, source: &Source, message: &Component) {
        match source.feedback() {
            Origin::Player { .. } => {
                if let Ok(p) = system_chat(message, false) {
                    self.to_source.push(p);
                }
            }
            Origin::Console => self.log.push(message.plain()),
        }
    }

    /// `sendSuccess(message, broadcast)`.
    pub fn success(
        &mut self,
        ops: &Operators,
        rules: FeedbackRules,
        source: &Source,
        message: Component,
        broadcast: bool,
    ) {
        let accepts = match source.feedback() {
            Origin::Player { .. } => rules.send_command_feedback,
            Origin::Console => true,
        };
        let inform = match source.feedback() {
            Origin::Player { .. } => true,
            Origin::Console => rules.broadcast_console_to_ops,
        };
        if accepts {
            self.deliver(source, &message);
        }
        if broadcast && inform {
            let admin = Component::translatable(
                "chat.type.admin",
                vec![source.display_name().into(), message.into()],
            )
            .color(Color::Gray)
            .italic();
            if rules.send_command_feedback
                && let Ok(p) = system_chat(&admin, false)
            {
                ops.send_to_ops(source.feedback_uuid(), &Arc::from(p));
            }
            if !matches!(source.feedback(), Origin::Console) && rules.log_admin_commands {
                self.log.push(admin.plain());
            }
        }
    }

    /// `sendFailure`: `Component.empty().append(message).withStyle(RED)`.
    pub fn failure(&mut self, source: &Source, message: Component) {
        let wrapped = Component::empty().append(message).color(Color::Red);
        self.deliver(source, &wrapped);
    }

    /// `sendSystemMessage`.
    pub fn system(&mut self, source: &Source, message: Component) {
        self.deliver(source, &message);
    }
}
