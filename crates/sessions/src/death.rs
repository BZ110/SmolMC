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
use smolmc_protocol_777::text::{Arg, Component};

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
