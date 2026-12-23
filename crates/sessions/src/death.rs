//! Combat tracker and death messages.
//!
//! Vanilla sources (paths relative to `unz/net/minecraft/`):
//! `world/damagesource/CombatTracker.java` (entries, combat enter/end, most
//! significant fall, death message), `world/damagesource/DamageSource.java`
//! `getLocalizedDeathMessage`, `world/damagesource/FallLocation.java`,
//! `data/minecraft/damage_type/*.json` (`message_id`, `death_message_type`)
//! and `data/minecraft/tags/damage_type/{is_fall,always_most_significant_fall}.json`.
//!
//! A tracker holds at most [`MAX_ENTRIES`] entries and only while the player
//! is taking damage; it allocates nothing while idle.
use smolmc_protocol_777::text::{Arg, Component, Content};

/// Registry id of `minecraft:<name>` (the `damage` catalog).
pub fn damage_type_id(name: &str) -> Option<i32> {
    crate::damage::id(name)
}

fn has(id: i32, tag: u64) -> bool {
    crate::damage::info(id).is_some_and(|t| t.is(tag))
}

/// `#minecraft:is_fall`.
pub fn is_fall(id: i32) -> bool {
    has(id, crate::damage::TAG_IS_FALL)
}

/// `#minecraft:always_most_significant_fall`.
pub fn always_most_significant_fall(id: i32) -> bool {
    has(id, crate::damage::TAG_ALWAYS_MOST_SIGNIFICANT_FALL)
}

/// `#minecraft:no_knockback`: no default knockback and no hurt animation.
pub fn no_knockback(id: i32) -> bool {
    has(id, crate::damage::TAG_NO_KNOCKBACK)
}

/// `FallLocation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FallLocation {
    Generic,
    Ladder,
    Vines,
    WeepingVines,
    TwistingVines,
    Scaffolding,
    OtherClimbable,
    Water,
}

impl FallLocation {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Generic => "death.fell.accident.generic",
            Self::Ladder => "death.fell.accident.ladder",
            Self::Vines => "death.fell.accident.vines",
            Self::WeepingVines => "death.fell.accident.weeping_vines",
            Self::TwistingVines => "death.fell.accident.twisting_vines",
            Self::Scaffolding => "death.fell.accident.scaffolding",
            Self::OtherClimbable => "death.fell.accident.other_climbable",
            Self::Water => "death.fell.accident.water",
        }
    }

    /// `FallLocation.blockToFallLocation` for a block in `#climbable` (or a
    /// trapdoor used as a ladder).
    pub fn of_block(name: &str) -> Option<Self> {
        Some(match name.strip_prefix("minecraft:").unwrap_or(name) {
            "ladder" => Self::Ladder,
            "vine" => Self::Vines,
            "weeping_vines" | "weeping_vines_plant" => Self::WeepingVines,
            "twisting_vines" | "twisting_vines_plant" => Self::TwistingVines,
            "scaffolding" => Self::Scaffolding,
            "cave_vines" | "cave_vines_plant" => Self::OtherClimbable,
            _ => return None,
        })
    }
}

/// `CombatEntry`: who caused one recorded hit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub damage_type: i32,
    /// Causing entity (`DamageSource.getEntity`), 0 for none.
    pub causing: i32,
    /// Direct entity (`DamageSource.getDirectEntity`), 0 for none.
    pub direct: i32,
    pub damage: f32,
    pub fall_distance: f32,
    pub fall_location: Option<FallLocation>,
}

pub const MAX_ENTRIES: usize = 64;
/// `CombatTracker.RESET_DAMAGE_STATUS_TIME`.
pub const RESET_DAMAGE: u64 = 100;
/// `CombatTracker.RESET_COMBAT_STATUS_TIME`.
pub const RESET_COMBAT: u64 = 300;

/// `CombatTracker`, on the owner's tick count.
#[derive(Clone, Debug, Default)]
pub struct Tracker {
    entries: Vec<Entry>,
    last_damage: u64,
    start: u64,
    end: u64,
    in_combat: bool,
    taking_damage: bool,
}

/// What a tracker update tells the client.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Change {
    /// `ClientboundPlayerCombatEndPacket` with this duration.
    pub ended: Option<i32>,
    /// `ClientboundPlayerCombatEnterPacket`.
    pub entered: bool,
}

impl Tracker {
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn in_combat(&self) -> bool {
        self.in_combat
    }

    /// `recordDamage`. `living_cause`: the causing entity is a living
    /// entity (`shouldEnterCombat`).
    pub fn record(&mut self, entry: Entry, tick: u64, alive: bool, living_cause: bool) -> Change {
        let mut change = Change {
            ended: self.recheck(tick, alive),
            entered: false,
        };
        if self.entries.len() >= MAX_ENTRIES {
            self.entries.remove(0);
        }
        self.entries.push(entry);
        self.last_damage = tick;
        self.taking_damage = true;
        if !self.in_combat && alive && living_cause {
            self.in_combat = true;
            self.start = tick;
            self.end = tick;
            change.entered = true;
        }
        change
    }

    /// `recheckStatus`: returns the combat duration when combat ends.
    pub fn recheck(&mut self, tick: u64, alive: bool) -> Option<i32> {
        let reset = if self.in_combat {
            RESET_COMBAT
        } else {
            RESET_DAMAGE
        };
        if self.taking_damage && (!alive || tick.saturating_sub(self.last_damage) > reset) {
            let was = self.in_combat;
            self.taking_damage = false;
            self.in_combat = false;
            self.end = tick;
            self.entries.clear();
            self.entries.shrink_to(0);
            return was.then(|| self.duration(tick));
        }
        None
    }

    /// `getCombatDuration`.
    pub fn duration(&self, tick: u64) -> i32 {
        let d = if self.in_combat {
            tick.saturating_sub(self.start)
        } else {
            self.end.saturating_sub(self.start)
        };
        d.min(i32::MAX as u64) as i32
    }

    /// First tick at which a periodic `recheckStatus` (every 20 ticks of the
    /// owner's tick count, from `origin`) would change the state.
    pub fn next_recheck(&self, origin: u64) -> Option<u64> {
        if !self.taking_damage {
            return None;
        }
        let reset = if self.in_combat {
            RESET_COMBAT
        } else {
            RESET_DAMAGE
        };
        let due = self.last_damage + reset + 1;
        let rel = due.saturating_sub(origin);
        Some(origin + rel.div_ceil(20) * 20)
    }

    /// `getMostSignificantFall`.
    fn most_significant_fall(&self) -> Option<&Entry> {
        let mut result = None;
        let mut alternative: Option<&Entry> = None;
        let mut alt_damage = 0.0f32;
        let mut best_fall = 0.0f32;
        for (i, entry) in self.entries.iter().enumerate() {
            let fake = always_most_significant_fall(entry.damage_type);
            let fall = if fake { f32::MAX } else { entry.fall_distance };
            if (is_fall(entry.damage_type) || fake)
                && fall > 0.0
                && (result.is_none() || fall > best_fall)
            {
                result = Some(if i > 0 { &self.entries[i - 1] } else { entry });
                best_fall = fall;
            }
            if entry.fall_location.is_some() && (alternative.is_none() || entry.damage > alt_damage)
            {
                alternative = Some(entry);
                alt_damage = entry.damage;
            }
        }
        if best_fall > 5.0 && result.is_some() {
            result
        } else if alt_damage > 5.0 {
            alternative
        } else {
            None
        }
    }
}

/// How the message names an entity: its display name and, for a living
/// entity, the custom name of the item in its main hand.
pub struct Named {
    pub name: Component,
    pub held_custom_name: Option<Component>,
}

fn named_variant(victim: &Component, key_with_item: &str, key: &str, attacker: Named) -> Component {
    match attacker.held_custom_name {
        Some(item) => Component::translatable(
            key_with_item.to_owned(),
            vec![
                Arg::Text(victim.clone()),
                Arg::Text(attacker.name),
                Arg::Text(item),
            ],
        ),
        None => Component::translatable(
            key.to_owned(),
            vec![Arg::Text(victim.clone()), Arg::Text(attacker.name)],
        ),
    }
}

/// `DamageSource.getLocalizedDeathMessage` for a tracker entry
/// ([`crate::damage::localized`]).
fn localized(
    entry: &Entry,
    victim: &Component,
    kill_credit: Option<Named>,
    name_of: &dyn Fn(i32) -> Option<Named>,
) -> Component {
    let ty = entry.damage_type;
    if entry.causing == 0 && entry.direct == 0 {
        return crate::damage::localized(victim, ty, None, kill_credit.map(|k| k.name));
    }
    let entity = if entry.causing != 0 {
        name_of(entry.causing)
    } else {
        name_of(entry.direct)
    };
    // An entity that is gone: vanilla still names it; SmolMC falls back to
    // the source-less form.
    crate::damage::localized(
        victim,
        ty,
        entity.map(|n| (n.name, n.held_custom_name)),
        None,
    )
}

/// `CombatTracker.getDeathMessage`. `killer` is the killing entry's causing
/// entity (`getFallMessage`'s killer), `kill_credit` is `getKillCredit()`.
pub fn death_message(
    tracker: &Tracker,
    victim: &Component,
    kill_credit: Option<Named>,
    name_of: &dyn Fn(i32) -> Option<Named>,
) -> Component {
    let Some(last) = tracker.entries.last() else {
        return Component::translatable("death.attack.generic", vec![Arg::Text(victim.clone())]);
    };
    let dmt = crate::damage::info(last.damage_type).map_or(0, |t| t.death_message);
    if dmt == crate::damage::DEATH_FALL_VARIANTS
        && let Some(knock_off) = tracker.most_significant_fall()
    {
        if is_fall(knock_off.damage_type) || always_most_significant_fall(knock_off.damage_type) {
            let location = knock_off.fall_location.unwrap_or(FallLocation::Generic);
            return Component::translatable(location.key(), vec![Arg::Text(victim.clone())]);
        }
        let killer = (last.causing != 0).then(|| name_of(last.causing)).flatten();
        let attacker = (knock_off.causing != 0)
            .then(|| name_of(knock_off.causing))
            .flatten();
        return match (attacker, killer) {
            (Some(a), k) if k.as_ref().is_none_or(|k| k.name != a.name) => {
                named_variant(victim, "death.fell.assist.item", "death.fell.assist", a)
            }
            (_, Some(k)) => named_variant(victim, "death.fell.finish.item", "death.fell.finish", k),
            _ => Component::translatable("death.fell.killer", vec![Arg::Text(victim.clone())]),
        };
    }
    if dmt == crate::damage::DEATH_INTENTIONAL {
        return crate::damage::intentional(victim, last.damage_type);
    }
    localized(last, victim, kill_credit, name_of)
}

// ---------------------------------------------------------------------------
// Oversized death-message fallback (`ServerPlayer.die` / `sendSystemMessage`).
//
// VANILLA: `ServerPlayer.die` (ServerPlayer.java:994-1024) sends the death
//   message as a `ClientboundPlayerCombatKillPacket` and, via
//   `broadcastSystemMessage`, as a `ClientboundSystemChatPacket`. Both are
//   sent through `PacketSendListener.exceptionallySend`: if encoding the
//   packet throws (a `StringTag.write` → `DataOutputStream.writeUTF` on a
//   string longer than the 65,535-byte modified-UTF-8 cap), the victim's
//   CombatKill is replaced by `death.attack.even_more_magic[displayName]`
//   with a hover `death.attack.message_too_long[<yellow literal>]`, where
//   the literal is `deathMessage.getString(256)` (Component.java:42-56:
//   flatten, then keep the first 256 chars); the broadcast SystemChat is
//   replaced by `multiplayer.message_not_delivered[<yellow literal>]`
//   styled RED (ServerPlayer.java:2001-2015).
// ---------------------------------------------------------------------------

/// en_us template table: `(key, template)`, sorted by key. Extracted
/// verbatim from `unz/assets/minecraft/lang/en_us.json`; only the
/// death-message families a death message can resolve to are included
/// (94 `death.attack.*` + 12 `death.fell.*` + `multiplayer.message_not_delivered`).
const TEMPLATES: &[(&str, &str)] = &[
    ("death.attack.anvil", "%1$s was squashed by a falling anvil"),
    (
        "death.attack.anvil.player",
        "%1$s was squashed by a falling anvil while fighting %2$s",
    ),
    ("death.attack.arrow", "%1$s was shot by %2$s"),
    (
        "death.attack.arrow.item",
        "%1$s was shot by %2$s using %3$s",
    ),
    (
        "death.attack.badRespawnPoint.link",
        "Intentional Game Design",
    ),
    (
        "death.attack.badRespawnPoint.message",
        "%1$s was killed by %2$s",
    ),
    ("death.attack.cactus", "%1$s was pricked to death"),
    (
        "death.attack.cactus.player",
        "%1$s walked into a cactus while trying to escape %2$s",
    ),
    ("death.attack.cramming", "%1$s was squished too much"),
    ("death.attack.cramming.player", "%1$s was squashed by %2$s"),
    (
        "death.attack.dragonBreath",
        "%1$s was roasted in dragon's breath",
    ),
    (
        "death.attack.dragonBreath.player",
        "%1$s was roasted in dragon's breath by %2$s",
    ),
    ("death.attack.drown", "%1$s drowned"),
    (
        "death.attack.drown.player",
        "%1$s drowned while trying to escape %2$s",
    ),
    ("death.attack.dryout", "%1$s died from dehydration"),
    (
        "death.attack.dryout.player",
        "%1$s died from dehydration while trying to escape %2$s",
    ),
    (
        "death.attack.even_more_magic",
        "%1$s was killed by even more magic",
    ),
    ("death.attack.explosion", "%1$s blew up"),
    ("death.attack.explosion.player", "%1$s was blown up by %2$s"),
    (
        "death.attack.explosion.player.item",
        "%1$s was blown up by %2$s using %3$s",
    ),
    ("death.attack.fall", "%1$s hit the ground too hard"),
    (
        "death.attack.fall.player",
        "%1$s hit the ground too hard while trying to escape %2$s",
    ),
    (
        "death.attack.fallingBlock",
        "%1$s was squashed by a falling block",
    ),
    (
        "death.attack.fallingBlock.player",
        "%1$s was squashed by a falling block while fighting %2$s",
    ),
    (
        "death.attack.fallingStalactite",
        "%1$s was skewered by a falling stalactite",
    ),
    (
        "death.attack.fallingStalactite.player",
        "%1$s was skewered by a falling stalactite while fighting %2$s",
    ),
    ("death.attack.fireball", "%1$s was fireballed by %2$s"),
    (
        "death.attack.fireball.item",
        "%1$s was fireballed by %2$s using %3$s",
    ),
    ("death.attack.fireworks", "%1$s went off with a bang"),
    (
        "death.attack.fireworks.item",
        "%1$s went off with a bang due to a firework fired from %3$s by %2$s",
    ),
    (
        "death.attack.fireworks.player",
        "%1$s went off with a bang while fighting %2$s",
    ),
    (
        "death.attack.flyIntoWall",
        "%1$s experienced kinetic energy",
    ),
    (
        "death.attack.flyIntoWall.player",
        "%1$s experienced kinetic energy while trying to escape %2$s",
    ),
    ("death.attack.freeze", "%1$s froze to death"),
    (
        "death.attack.freeze.player",
        "%1$s was frozen to death by %2$s",
    ),
    ("death.attack.generic", "%1$s died"),
    ("death.attack.generic.player", "%1$s died because of %2$s"),
    ("death.attack.genericKill", "%1$s was killed"),
    (
        "death.attack.genericKill.player",
        "%1$s was killed while fighting %2$s",
    ),
    (
        "death.attack.hotFloor",
        "%1$s discovered the floor was lava",
    ),
    (
        "death.attack.hotFloor.player",
        "%1$s walked into the danger zone due to %2$s",
    ),
    ("death.attack.inFire", "%1$s went up in flames"),
    (
        "death.attack.inFire.player",
        "%1$s walked into fire while fighting %2$s",
    ),
    ("death.attack.inWall", "%1$s suffocated in a wall"),
    (
        "death.attack.inWall.player",
        "%1$s suffocated in a wall while fighting %2$s",
    ),
    (
        "death.attack.indirectMagic",
        "%1$s was killed by %2$s using magic",
    ),
    (
        "death.attack.indirectMagic.item",
        "%1$s was killed by %2$s using %3$s",
    ),
    ("death.attack.lava", "%1$s tried to swim in lava"),
    (
        "death.attack.lava.player",
        "%1$s tried to swim in lava to escape %2$s",
    ),
    ("death.attack.lightningBolt", "%1$s was struck by lightning"),
    (
        "death.attack.lightningBolt.player",
        "%1$s was struck by lightning while fighting %2$s",
    ),
    ("death.attack.mace_smash", "%1$s was smashed by %2$s"),
    (
        "death.attack.mace_smash.item",
        "%1$s was smashed by %2$s with %3$s",
    ),
    ("death.attack.magic", "%1$s was killed by magic"),
    (
        "death.attack.magic.player",
        "%1$s was killed by magic while trying to escape %2$s",
    ),
    (
        "death.attack.message_too_long",
        "Actually, the message was too long to deliver fully. Sorry! Here's a stripped version: %s",
    ),
    ("death.attack.mob", "%1$s was slain by %2$s"),
    ("death.attack.mob.item", "%1$s was slain by %2$s using %3$s"),
    ("death.attack.onFire", "%1$s burned to death"),
    (
        "death.attack.onFire.item",
        "%1$s was burned to a crisp while fighting %2$s wielding %3$s",
    ),
    (
        "death.attack.onFire.player",
        "%1$s was burned to a crisp while fighting %2$s",
    ),
    ("death.attack.outOfWorld", "%1$s fell out of the world"),
    (
        "death.attack.outOfWorld.player",
        "%1$s didn't want to live in the same world as %2$s",
    ),
    (
        "death.attack.outsideBorder",
        "%1$s left the confines of this world",
    ),
    (
        "death.attack.outsideBorder.player",
        "%1$s left the confines of this world while fighting %2$s",
    ),
    ("death.attack.player", "%1$s was slain by %2$s"),
    (
        "death.attack.player.item",
        "%1$s was slain by %2$s using %3$s",
    ),
    (
        "death.attack.sonic_boom",
        "%1$s was obliterated by a sonically-charged shriek",
    ),
    (
        "death.attack.sonic_boom.item",
        "%1$s was obliterated by a sonically-charged shriek while trying to escape %2$s wielding %3$s",
    ),
    (
        "death.attack.sonic_boom.player",
        "%1$s was obliterated by a sonically-charged shriek while trying to escape %2$s",
    ),
    ("death.attack.spear", "%1$s was speared by %2$s"),
    (
        "death.attack.spear.item",
        "%1$s was speared by %2$s using %3$s",
    ),
    (
        "death.attack.stalagmite",
        "%1$s was impaled on a stalagmite",
    ),
    (
        "death.attack.stalagmite.player",
        "%1$s was impaled on a stalagmite while fighting %2$s",
    ),
    ("death.attack.starve", "%1$s starved to death"),
    (
        "death.attack.starve.player",
        "%1$s starved to death while fighting %2$s",
    ),
    ("death.attack.sting", "%1$s was stung to death"),
    (
        "death.attack.sting.item",
        "%1$s was stung to death by %2$s using %3$s",
    ),
    (
        "death.attack.sting.player",
        "%1$s was stung to death by %2$s",
    ),
    (
        "death.attack.sulfurCubeHot",
        "%1$s died because not just the floor is lava",
    ),
    (
        "death.attack.sulfurCubeHot.item",
        "%2$s showed %1$s that not just the floor is lava using %3$s",
    ),
    (
        "death.attack.sulfurCubeHot.player",
        "%2$s showed %1$s that not just the floor is lava",
    ),
    (
        "death.attack.sweetBerryBush",
        "%1$s was poked to death by a sweet berry bush",
    ),
    (
        "death.attack.sweetBerryBush.player",
        "%1$s was poked to death by a sweet berry bush while trying to escape %2$s",
    ),
    (
        "death.attack.thorns",
        "%1$s was killed while trying to hurt %2$s",
    ),
    (
        "death.attack.thorns.item",
        "%1$s was killed by %3$s while trying to hurt %2$s",
    ),
    ("death.attack.thrown", "%1$s was pummeled by %2$s"),
    (
        "death.attack.thrown.item",
        "%1$s was pummeled by %2$s using %3$s",
    ),
    ("death.attack.trident", "%1$s was impaled by %2$s"),
    (
        "death.attack.trident.item",
        "%1$s was impaled by %2$s with %3$s",
    ),
    ("death.attack.wither", "%1$s withered away"),
    (
        "death.attack.wither.player",
        "%1$s withered away while fighting %2$s",
    ),
    (
        "death.attack.witherSkull",
        "%1$s was shot by a skull from %2$s",
    ),
    (
        "death.attack.witherSkull.item",
        "%1$s was shot by a skull from %2$s using %3$s",
    ),
    ("death.fell.accident.generic", "%1$s fell from a high place"),
    ("death.fell.accident.ladder", "%1$s fell off a ladder"),
    (
        "death.fell.accident.other_climbable",
        "%1$s fell while climbing",
    ),
    (
        "death.fell.accident.scaffolding",
        "%1$s fell off scaffolding",
    ),
    (
        "death.fell.accident.twisting_vines",
        "%1$s fell off some twisting vines",
    ),
    ("death.fell.accident.vines", "%1$s fell off some vines"),
    (
        "death.fell.accident.weeping_vines",
        "%1$s fell off some weeping vines",
    ),
    ("death.fell.assist", "%1$s was doomed to fall by %2$s"),
    (
        "death.fell.assist.item",
        "%1$s was doomed to fall by %2$s using %3$s",
    ),
    (
        "death.fell.finish",
        "%1$s fell too far and was finished by %2$s",
    ),
    (
        "death.fell.finish.item",
        "%1$s fell too far and was finished by %2$s using %3$s",
    ),
    ("death.fell.killer", "%1$s was doomed to fall"),
    (
        "multiplayer.message_not_delivered",
        "Can't deliver chat message; check server logs: %s",
    ),
];

/// The en_us template for `key`, or `None` when the key is not a death
/// family in [`TEMPLATES`].
pub fn lang_template(key: &str) -> Option<&'static str> {
    TEMPLATES.iter().find(|(k, _)| *k == key).map(|(_, t)| *t)
}

/// Java `DataOutputStream.writeUTF` byte count: one to three bytes per
/// UTF-16 code unit (NUL → `C0 80` = 2; a supplementary character is a
/// surrogate pair = 3 + 3 = 6). Mirrors `text::string_payload`.
pub fn modified_utf8_len(text: &str) -> usize {
    text.encode_utf16()
        .map(|u| match u {
            0 => 2,
            0x1..=0x7f => 1,
            0x80..=0x7ff => 2,
            _ => 3,
        })
        .sum()
}

/// `StringTag.write` → `writeUTF` throws when a single string exceeds the
/// 65,535-byte cap (`u16::MAX`). True when any string the death message
/// writes (a literal, a translatable key, or a string argument) is that
/// long, so the packet encode fails and the fallback applies.
pub fn has_oversized_string(component: &Component) -> bool {
    fn rec(c: &Component) -> bool {
        const MAX: usize = 65_535;
        if let Content::Literal(t) = &c.content
            && modified_utf8_len(t) > MAX
        {
            return true;
        }
        if let Content::Translatable { key, args } = &c.content {
            if modified_utf8_len(key) > MAX {
                return true;
            }
            for a in args {
                match a {
                    Arg::Str(s) if modified_utf8_len(s) > MAX => return true,
                    Arg::Text(tc) if rec(tc) => return true,
                    _ => {}
                }
            }
        }
        c.extra.iter().any(rec)
    }
    rec(component)
}

fn flatten_into(c: &Component, out: &mut String) {
    match &c.content {
        Content::Literal(t) => out.push_str(t),
        Content::Translatable { key, args } => {
            let mut arg_strings: Vec<String> = Vec::with_capacity(args.len());
            for a in args {
                arg_strings.push(arg_to_string(a));
            }
            match lang_template(key) {
                Some(tpl) => out.push_str(&java_format(tpl, &arg_strings)),
                // A key outside the death families: render like
                // `Component.plain` (key + bracketed args) so flattening
                // never panics. Not reached by a real death message.
                None => {
                    out.push_str(key);
                    if !arg_strings.is_empty() {
                        out.push('[');
                        out.push_str(&arg_strings.join(", "));
                        out.push(']');
                    }
                }
            }
        }
        // An already-encoded network component carries no flattenable text;
        // death messages never produce one.
        Content::Raw(_) => {}
    }
    for e in &c.extra {
        flatten_into(e, out);
    }
}

fn arg_to_string(a: &Arg) -> String {
    match a {
        Arg::Text(c) => {
            let mut s = String::new();
            flatten_into(c, &mut s);
            s
        }
        Arg::Str(s) => s.to_string(),
        Arg::Int(v) => v.to_string(),
        Arg::Long(v) => v.to_string(),
        Arg::Float(v) => v.to_string(),
        Arg::Double(v) => v.to_string(),
        Arg::Bool(v) => v.to_string(),
    }
}

/// Java `Formatter` for the conversions the en_us death templates use:
/// `%N$s` (positional argument), `%s` (next argument in order) and `%%`
/// (a literal percent). Numeric arguments render with `to_string` (death
/// templates only interpolate names, never numbers).
pub fn java_format(template: &str, args: &[String]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut seq = 0usize;
    let mut it = template.chars().peekable();
    while let Some(c) = it.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match it.peek() {
            Some('%') => {
                it.next();
                out.push('%');
            }
            Some(&d) if d.is_ascii_digit() => {
                let mut idx: i64 = 0;
                while let Some(&d) = it.peek() {
                    if d.is_ascii_digit() {
                        idx = idx * 10 + i64::from(d as u8 - b'0');
                        it.next();
                    } else {
                        break;
                    }
                }
                if it.peek() == Some(&'$') {
                    it.next();
                }
                if it.next() == Some('s') {
                    let v = args
                        .get(usize::try_from(idx - 1).unwrap_or(usize::MAX))
                        .map(String::as_str)
                        .unwrap_or("");
                    out.push_str(v);
                }
            }
            Some(&conv) => {
                it.next();
                if conv == 's' {
                    let v = args.get(seq).map(String::as_str).unwrap_or("");
                    out.push_str(v);
                    seq += 1;
                }
            }
            None => out.push('%'),
        }
    }
    out
}

/// `Component.getString(limit)`: flatten the whole component, then keep
/// the first `limit` characters.
pub fn flatten_with_limit(component: &Component, limit: usize) -> String {
    let mut s = String::new();
    flatten_into(component, &mut s);
    s.chars().take(limit).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_the_registry_order() {
        let registries: serde_json::Value =
            serde_json::from_str(include_str!("../data/registry_names.json")).unwrap();
        let names: Vec<&str> = registries
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["registry"] == "minecraft:damage_type")
            .unwrap()["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n.as_str().unwrap())
            .collect();
        let ours: Vec<String> = crate::damage::DAMAGE_TYPES
            .iter()
            .map(|t| format!("minecraft:{}", t.name))
            .collect();
        assert_eq!(names, ours);
        assert_eq!(damage_type_id("minecraft:player_attack"), Some(34));
        assert!(is_fall(damage_type_id("fall").unwrap()));
        assert!(always_most_significant_fall(
            damage_type_id("out_of_world").unwrap()
        ));
    }

    fn entry(ty: &str, causing: i32, fall: f32, location: Option<FallLocation>) -> Entry {
        Entry {
            damage_type: damage_type_id(ty).unwrap(),
            causing,
            direct: causing,
            damage: 6.0,
            fall_distance: fall,
            fall_location: location,
        }
    }

    #[test]
    fn fall_variants_and_combat_window() {
        let victim = Component::literal("V");
        let name_of = |id: i32| {
            (id == 7).then(|| Named {
                name: Component::literal("A"),
                held_custom_name: None,
            })
        };
        let mut t = Tracker::default();
        assert!(
            t.record(entry("player_attack", 7, 0.0, None), 10, true, true)
                .entered
        );
        t.record(entry("fall", 0, 6.0, None), 20, true, false);
        let msg = death_message(&t, &victim, None, &name_of);
        assert_eq!(msg.plain(), "death.fell.assist[V, A]");
        let mut t = Tracker::default();
        t.record(
            entry("fall", 0, 8.0, Some(FallLocation::Ladder)),
            5,
            true,
            false,
        );
        assert_eq!(
            death_message(&t, &victim, None, &name_of).plain(),
            "death.fell.accident.ladder[V]"
        );
        // Combat ends on the first 20-tick recheck more than 300 ticks after
        // the last hit.
        let mut t = Tracker::default();
        t.record(entry("player_attack", 7, 0.0, None), 13, true, true);
        assert_eq!(t.next_recheck(0), Some(320));
        assert_eq!(t.recheck(300, true), None);
        assert_eq!(t.recheck(320, true), Some(307));
        assert!(t.entries().is_empty());
    }
}
