//! Minimal advancement slice: the two damage-trigger criteria that
//! `LivingEntity.hurtServer` fires at the END of every hurt, blocked or not,
//! plus the `slept_in_bed` criterion `ServerPlayer.startSleepInBed` fires on
//! a successful bed sleep (granted in `replication/sleep.rs` `bed_use`).
//!
//! VANILLA: `world/entity/LivingEntity.java` `hurtServer` end-of-hurt block
//! calls `CriteriaTriggers.ENTITY_HURT_PLAYER.trigger` when the victim is a
//! `ServerPlayer` and `CriteriaTriggers.PLAYER_HURT_ENTITY.trigger` when
//! `source.getEntity()` is a `ServerPlayer` — both unconditionally on
//! `blocked` (`blocked = damageBlocked > 0`). `server/PlayerAdvancements.java`
//! `award` announces a newly completed criterion (`!wasDone && isDone`) via
//! `PlayerList.broadcastSystemMessage(component, false)` to ALL players while
//! the `show_advancement_messages` gamerule is on — once per criterion.
//! LIMITS: only the three criteria the wired paths can satisfy (the two
//! arrow damage criteria `data/minecraft/advancement/adventure/
//! shoot_arrow.json` criterion `shot_arrow`,
//! `data/minecraft/advancement/story/deflect_arrow.json` criterion
//! `deflected_projectile`, and `data/minecraft/advancement/adventure/
//! sleep_in_bed.json` criterion `slept_in_bed`); no advancement tree,
//! persistence, `/advancement` command or other triggers.

use std::collections::BTreeSet;

/// `advancement/adventure/shoot_arrow.json` criterion `shot_arrow` (Take
/// Aim): trigger `player_hurt_entity`; damage type in the
/// `#minecraft:is_projectile` DAMAGE_TYPE tag and the direct entity in the
/// `#minecraft:arrows` ENTITY_TYPE tag (`arrow`, `spectral_arrow`). There is
/// NO `blocked` condition — a shielded hit still earns it.
pub const SHOOT_ARROW: &str = "minecraft:adventure/shoot_arrow/shot_arrow";
/// `advancement/story/deflect_arrow.json` criterion `deflected_projectile`
/// (Not Today, Thank You): trigger `entity_hurt_player`; damage type in
/// `#minecraft:is_projectile` and `blocked: true`.
pub const DEFLECT_ARROW: &str = "minecraft:story/deflect_arrow/deflected_projectile";

/// `advancement/adventure/sleep_in_bed.json` criterion `slept_in_bed`:
/// `ServerPlayer.startSleepInBed` (1401-1403) fires
/// `CriteriaTriggers.SLEPT_IN_BED.trigger(this)` on a successful sleep
/// whose bed can set spawn (always true for standard beds,
/// `BedRule.CAN_SLEEP_WHEN_DARK`). Single criterion, announced display.
pub const SLEPT_IN_BED: &str = "minecraft:adventure/sleep_in_bed/slept_in_bed";

/// Announcement title translations (second `createAnnouncement` argument,
/// decorated by `Advancement.decorateName`).
pub const SHOOT_ARROW_TITLE: &str = "advancements.adventure.shoot_arrow.title";
pub const DEFLECT_ARROW_TITLE: &str = "advancements.story.deflect_arrow.title";
pub const SLEPT_IN_BED_TITLE: &str = "advancements.adventure.sleep_in_bed.title";

/// Per-player completed-criterion state (a `PlayerAdvancements.progress`
/// subset): `award` returns `true` exactly on the first completion, so the
/// caller announces once per criterion (vanilla gates the announcement on
/// `!wasDone && progress.isDone()`).
#[derive(Clone, Debug, Default)]
pub struct Progress {
    done: BTreeSet<&'static str>,
}

impl Progress {
    /// `PlayerAdvancements.award`'s idempotent grant: `true` only the first
    /// time the criterion completes.
    pub fn award(&mut self, criterion: &'static str) -> bool {
        self.done.insert(criterion)
    }
}

/// `AdvancementType.TASK.createAnnouncement(holder, player)`:
/// `chat.type.advancement.task` with the player display name and the
/// square-bracketed task title. `Advancement.decorateName` wraps the title
/// in `chat.square_brackets` and styles it TASK's chat color (green).
pub fn announcement(name: &str, title: &str) -> smolmc_protocol_777::text::Component {
    use smolmc_protocol_777::text::{Arg, Color, Component};
    let decorated = Component::translatable(
        "chat.square_brackets",
        vec![Arg::Text(Component::translatable(
            title.to_owned(),
            Vec::new(),
        ))],
    )
    .color(Color::Green);
    Component::translatable(
        "chat.type.advancement.task",
        vec![
            Arg::Str(std::borrow::Cow::Owned(name.to_owned())),
            Arg::Text(decorated),
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn award_is_first_completion_only() {
        let mut p = Progress::default();
        assert!(p.award(SHOOT_ARROW));
        assert!(!p.award(SHOOT_ARROW));
        assert!(p.award(DEFLECT_ARROW));
        assert!(!p.award(DEFLECT_ARROW));
    }
}
