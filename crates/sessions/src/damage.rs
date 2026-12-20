//! Damage types, damage sources and death messages.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/damagesource/DamageType.java` and `data/minecraft/damage_type/`:
//!   message id, scaling, exhaustion, effects, death message type. The
//!   table and the damage type tags are generated into `damage_catalog.rs`
//!   by `scripts/generate_damage_catalog.py`; ids are the synced registry
//!   order.
//! - `world/damagesource/DamageSource.java`: causing and direct entity,
//!   `scalesWithDifficulty`, `getLocalizedDeathMessage`.
//! - `world/damagesource/CombatTracker.java` `getDeathMessage`: intentional
//!   game design link.
//! - `world/entity/LivingEntity.java` `getKillCredit`,
//!   `resolvePlayerResponsibleForDamage` (memory 100 ticks).
//!
//! Nothing here runs per tick. A [`Cause`] is built only when a damage
//! source with attribution (`/damage`) hits a player; it is stored boxed on
//! the victim's gameplay state and read once at death.
use smolmc_protocol_777::text::{Arg, Click, Component, Hover};

/// One `minecraft:damage_type` registry entry.
#[derive(Debug)]
pub struct DamageTypeInfo {
    /// Registry path (`generic`, `in_fire`, ...).
    pub name: &'static str,
    /// `message_id`.
    pub msg_id: &'static str,
    /// `death_message_type`: 0 default, 1 fall variants, 2 intentional
    /// game design.
    pub death_message: u8,
    /// `scaling`: 0 never, 1 when caused by a living non-player, 2 always.
    pub scaling: u8,
    /// `exhaustion` (`Player.actuallyHurt` → `causeFoodExhaustion`).
    pub exhaustion: f32,
    /// `effects`: 0 hurt, 1 thorns, 2 drowning, 3 burning, 4 poking,
    /// 5 freezing.
    pub effects: u8,
    /// Membership bits of the damage type tags (`TAG_*`).
    pub tags: u64,
}

impl DamageTypeInfo {
    #[inline]
    pub fn is(&self, tag: u64) -> bool {
        self.tags & tag != 0
    }
}

include!("damage_catalog.rs");

pub const DEATH_DEFAULT: u8 = 0;
pub const DEATH_FALL_VARIANTS: u8 = 1;
pub const DEATH_INTENTIONAL: u8 = 2;
pub const SCALING_LIVING_NON_PLAYER: u8 = 1;
pub const SCALING_ALWAYS: u8 = 2;

/// Registry id of `minecraft:<name>` or `<name>` (binary search, no
/// allocation).
pub fn id(name: &str) -> Option<i32> {
    let path = name.strip_prefix("minecraft:").unwrap_or(name);
    DAMAGE_TYPES
        .binary_search_by(|t| t.name.cmp(path))
        .ok()
        .map(|i| i as i32)
}

pub fn info(id: i32) -> Option<&'static DamageTypeInfo> {
    usize::try_from(id).ok().and_then(|i| DAMAGE_TYPES.get(i))
}

/// An entity that took part in a damage source, captured when the damage
/// was dealt (vanilla keeps the entity reference; SmolMC keeps what the
/// death message needs).
#[derive(Clone, Debug, PartialEq)]
pub struct Party {
    pub entity: i32,
    pub name: Box<str>,
    pub uuid: [u8; 16],
    /// The causing living entity's main-hand item display name
    /// (`ItemStack.getDisplayName`) when it carries `custom_name`.
    pub held_name: Option<Component>,
}

impl Party {
    /// `Player.getDisplayName`.
    pub fn display_name(&self) -> Component {
        crate::commands::ops::display_name(&self.name, self.uuid)
    }
}

/// `DamageSource`: a damage type plus optional causing and direct entity.
#[derive(Clone, Debug, PartialEq)]
pub struct Cause {
    pub type_id: i32,
    pub causing: Option<Party>,
    pub direct: Option<Party>,
}

impl Cause {
    /// `DamageSource.scalesWithDifficulty`: only players are SmolMC
    /// command-visible entities, so "caused by a living non-player" never
    /// holds for an attributed source.
    pub fn scales_with_difficulty(&self) -> bool {
        match info(self.type_id).map_or(0, |t| t.scaling) {
            SCALING_ALWAYS => true,
            SCALING_LIVING_NON_PLAYER => false,
            _ => false,
        }
    }
}

/// `LivingEntity.lastHurtByPlayer` with its memory: valid for 100 ticks
/// after the hit (`lastHurtByPlayerMemoryTime`).
#[derive(Clone, Debug, PartialEq)]
pub struct KillCredit {
    pub party: Party,
    pub tick: u64,
}

pub const KILL_CREDIT_TICKS: u64 = 100;

/// `CombatTracker.getDeathMessage` for a killing blow from `cause`
/// (no fall history: `getMostSignificantFall` is null, see module docs).
pub fn death_message(victim: Component, cause: &Cause, credit: Option<&Party>) -> Component {
    if info(cause.type_id).is_some_and(|t| t.death_message == DEATH_INTENTIONAL) {
        return intentional(&victim, cause.type_id);
    }
    let entity = cause.causing.as_ref().or(cause.direct.as_ref()).map(|e| {
        let held = cause.causing.as_ref().and_then(|c| c.held_name.clone());
        (e.display_name(), held)
    });
    localized(
        &victim,
        cause.type_id,
        entity,
        credit.map(Party::display_name),
    )
}

/// The `intentional_game_design` message: `death.attack.<id>.message` with
/// the bracketed MCPE-28723 link.
pub fn intentional(victim: &Component, type_id: i32) -> Component {
    let msg = info(type_id).map_or("badRespawnPoint", |t| t.msg_id);
    let key = format!("death.attack.{msg}");
    let link = Component::translatable(
        "chat.square_brackets",
        vec![Component::translatable(format!("{key}.link"), Vec::new()).into()],
    )
    .click(Click::OpenUrl(
        "https://bugs.mojang.com/browse/MCPE-28723".into(),
    ))
    .hover(Hover::ShowText(Box::new(Component::literal("MCPE-28723"))));
    Component::translatable(
        format!("{key}.message"),
        vec![victim.clone().into(), link.into()],
    )
}

/// `DamageSource.getLocalizedDeathMessage`: `entity` is the source's
/// entity (causing, else direct) with the causing entity's held item
/// custom name; `credit` is `getKillCredit()` for a source without one.
pub fn localized(
    victim: &Component,
    type_id: i32,
    entity: Option<(Component, Option<Component>)>,
    credit: Option<Component>,
) -> Component {
    let msg = info(type_id).map_or("generic", |t| t.msg_id);
    let key = format!("death.attack.{msg}");
    match entity {
        None => match credit {
            Some(killer) => Component::translatable(
                format!("{key}.player"),
                vec![victim.clone().into(), killer.into()],
            ),
            None => Component::translatable(key, vec![victim.clone().into()]),
        },
        Some((name, Some(item))) => Component::translatable(
            format!("{key}.item"),
            vec![victim.clone().into(), name.into(), Arg::Text(item)],
        ),
        Some((name, None)) => {
            Component::translatable(key, vec![victim.clone().into(), name.into()])
        }
    }
}

/// `Item.Properties.fireResistant()` (`world/item/Item.java:472-476`): the
/// item definition's default `DamageResistant` component over
/// `DamageTypeTags.IS_FIRE`, present on every stack of the item.
/// `world/item/Items.java` is the only user (`.fireResistant()` on exactly
/// these registrations; `registerBlock` items carry it as a block item):
const FIRE_RESISTANT_ITEMS: [&str; 16] = [
    "minecraft:ancient_debris",
    "minecraft:netherite_block",
    "minecraft:netherite_ingot",
    "minecraft:netherite_scrap",
    "minecraft:netherite_sword",
    "minecraft:netherite_shovel",
    "minecraft:netherite_pickaxe",
    "minecraft:netherite_axe",
    "minecraft:netherite_hoe",
    "minecraft:netherite_helmet",
    "minecraft:netherite_chestplate",
    "minecraft:netherite_leggings",
    "minecraft:netherite_boots",
    "minecraft:netherite_horse_armor",
    "minecraft:netherite_spear",
    "minecraft:netherite_nautilus_armor",
];

/// `ItemStack.canBeHurtBy` (`world/item/ItemStack.java:1211-1215`) with
/// `DamageResistant.isResistantTo` (`world/item/component/DamageResistant.java:21-23`,
/// `types.contains(source.typeHolder())`): false only when the stack's
/// effective `damage_resistant` holder set contains the damage type —
/// direct registry ids, or a tag resolved through this catalog. A tag
/// unknown to the catalog contains nothing (`HolderSet.Tag` over a missing
/// tag is empty), so it never resists. A stack without an explicit
/// component keeps the item definition's default (`fireResistant()`:
/// [`FIRE_RESISTANT_ITEMS`] resist `#is_fire`), matching vanilla, where
/// the component lives on the item definition itself.
pub fn can_be_hurt_by(item: smolmc_protocol_777::pvp::Item, type_id: i32) -> bool {
    use smolmc_protocol_777::components::HolderSetIds;
    match item.damage_resistant() {
        None => {
            !(item
                .info()
                .is_some_and(|i| FIRE_RESISTANT_ITEMS.contains(&i.name))
                && info(type_id).is_some_and(|t| t.is(TAG_IS_FIRE)))
        }
        Some(HolderSetIds::Tag(name)) => {
            !info(type_id).is_some_and(|t| tag_bit(name).is_some_and(|bit| t.is(bit)))
        }
        Some(HolderSetIds::Ids(ids)) => !ids.contains(&type_id),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_ids_and_tags() {
        assert_eq!(DAMAGE_TYPES.len(), 51);
        assert!(DAMAGE_TYPES.windows(2).all(|w| w[0].name < w[1].name));
        assert_eq!(id("minecraft:arrow"), Some(0));
        assert_eq!(id("generic"), id("minecraft:generic"));
        assert_eq!(id("minecraft:nope"), None);
        let campfire = info(id("campfire").unwrap()).unwrap();
        assert_eq!(campfire.msg_id, "inFire");
        assert!(campfire.is(TAG_IS_FIRE) && campfire.is(TAG_BYPASSES_SHIELD));
        let kill = info(id("generic_kill").unwrap()).unwrap();
        assert!(kill.is(TAG_BYPASSES_INVULNERABILITY) && kill.is(TAG_BYPASSES_ARMOR));
        let bad = info(id("bad_respawn_point").unwrap()).unwrap();
        assert_eq!(
            (bad.death_message, bad.scaling),
            (DEATH_INTENTIONAL, SCALING_ALWAYS)
        );
        assert_eq!(
            info(id("fall").unwrap()).unwrap().death_message,
            DEATH_FALL_VARIANTS
        );
    }

    #[test]
    fn localized_death_messages() {
        let v = || Component::literal("V");
        let a = Party {
            entity: 2,
            name: "A".into(),
            uuid: [0; 16],
            held_name: None,
        };
        let plain = Cause {
            type_id: id("cactus").unwrap(),
            causing: None,
            direct: None,
        };
        assert_eq!(
            death_message(v(), &plain, None).plain(),
            "death.attack.cactus[V]"
        );
        assert_eq!(
            death_message(v(), &plain, Some(&a)).plain(),
            "death.attack.cactus.player[V, A]"
        );
        let by = Cause {
            causing: Some(a.clone()),
            direct: Some(a.clone()),
            ..plain.clone()
        };
        assert_eq!(
            death_message(v(), &by, None).plain(),
            "death.attack.cactus[V, A]"
        );
        let mut named = a.clone();
        named.held_name = Some(Component::translatable(
            "chat.square_brackets",
            vec![Component::literal("Blade").into()],
        ));
        let item = Cause {
            causing: Some(named),
            ..by.clone()
        };
        assert_eq!(
            death_message(v(), &item, None).plain(),
            "death.attack.cactus.item[V, A, chat.square_brackets[Blade]]"
        );
        let bad = Cause {
            type_id: id("bad_respawn_point").unwrap(),
            ..by
        };
        assert_eq!(
            death_message(v(), &bad, None).plain(),
            "death.attack.badRespawnPoint.message[V, chat.square_brackets[death.attack.badRespawnPoint.link]]"
        );
    }
}
