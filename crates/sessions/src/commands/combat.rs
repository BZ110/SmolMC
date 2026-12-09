//! Combat-facing commands: `/damage` (`server/commands/DamageCommand.java`).
use super::ops::Target;
use super::{CommandError, Ctx, Deferred, tr};
use crate::damage::{Cause, Party};
use crate::replication::PlayerOp;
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

/// `damage <target> <amount> [<damageType> [at <location> | by <entity>
/// [from <cause>]]]`. The world applies `hurtServer` and replies; the
/// feedback follows in [`finish_damage`].
pub fn damage(ctx: &mut Ctx<'_>) -> R {
    let target = ctx.entity("target")?;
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
    // `new DamageSource(type, direct, causing)`: `by e` is both, `from c`
    // replaces the causing entity.
    let (direct, causing) = if ctx.literal("by") {
        let direct = party(&ctx.entity("entity")?);
        let causing = if ctx.literal("from") {
            party(&ctx.entity("cause")?)
        } else {
            direct.clone()
        };
        (Some(direct), Some(causing))
    } else {
        (None, None)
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
                at,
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
