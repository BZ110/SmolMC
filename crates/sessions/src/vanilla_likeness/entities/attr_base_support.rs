//! Shared support for the H3 attribute-system slices (`attr_base_*`,
//! `attr_ops_*`). Status: Awaiting validation.
//!
//! Scope: the client-syncable attribute system traced in
//! `unz/net/minecraft/world/entity/ai/attributes/` (Attributes.java
//! registrations incl. `setSyncable`, AttributeInstance op ordering and
//! sanitizeValue, AttributeMap.getSyncableAttributes), the per-species
//! supplier chains resolved by `scripts/vanilla_likeness/attr_base_derive.py`
//! into `attr_base_rows.rs`, and the two observation channels:
//! - `ClientboundUpdateAttributesPacket`
//!   (`unz/net/minecraft/network/protocol/game/ClientboundUpdateAttributesPacket.java`:
//!   varint entity id, then a list of (attribute registry id, double base,
//!   modifier list (identifier, double amount, operation id))), decoded by
//!   `harness::packets::Cb::UpdateAttributes`;
//! - `/data get entity ... attributes` console/NBT readback of
//!   `LivingEntity.addAdditionalSaveData` (`unz/net/minecraft/world/entity/LivingEntity.java:767`
//!   stores `attributes` = `AttributeMap.pack()` = per-instance base +
//!   PERMANENT modifiers only, `AttributeInstance.pack()` lines 207-209),
//!   rendered by `NbtUtils.toPrettyComponent` (`TextComponentTagVisitor`,
//!   empty indentation: inline, `key: value`, doubles as `Double.toString` +
//!   `d` suffix via `StringTagVisitor.visitDouble`/`TextComponentTagVisitor.visitDouble`).
//!
//! Nothing here computes an expectation from SmolMC. The generated rows file
//! carries the exact Java double literals and their `Double.toString`
//! renderings (the console rendering path is
//! `TranslatableContents.getArgument` -> `arg.toString()`, and command
//! templates come from `unz/assets/minecraft/lang/en_us.json`).
use super::attr_base_rows::{ATTRIBUTE_META, attr_meta};
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::packets::{AttributeSnapshot, Cb};
use crate::vanilla_likeness::vanilla;

/// The 8 non-syncable attributes: registered in `Attributes.java` WITHOUT
/// `setSyncable(true)` (attack_damage :14, attack_knockback :15, follow_range
/// :27, knockback_resistance :31, spawn_reinforcements :43, tempt_range :47,
/// waypoint_transmit_range :49, waypoint_receive_range :50). `AttributeMap
/// .onAttributeModified` (AttributeMap.java:28-34) only adds an instance to
/// `attributesToSync` when `isClientSyncable()`, and both
/// `ServerEntity.sendPairingData` (ServerEntity.java:347-350) and
/// `ServerEntity.sendDirtyEntityData` (ServerEntity.java:420-427) send only
/// syncable collections — so these ids may NEVER appear on the wire.
pub(super) fn nonsyncable_attr_names() -> Vec<&'static str> {
    ATTRIBUTE_META
        .iter()
        .filter(|a| !a.syncable)
        .map(|a| a.name)
        .collect()
}

/// Wire ids of the non-syncable attributes (ordered by name like
/// `ATTRIBUTE_META`).
pub(super) fn nonsyncable_ids() -> Vec<i32> {
    nonsyncable_attr_names()
        .into_iter()
        .map(|n| vanilla::attribute(n))
        .collect()
}

/// Wire ids of every syncable attribute.
pub(super) fn syncable_ids() -> Vec<i32> {
    ATTRIBUTE_META
        .iter()
        .filter(|a| a.syncable)
        .map(|a| vanilla::attribute(a.name))
        .collect()
}

/// Every `UpdateAttributes` packet for entity `id`, in arrival order:
/// (tick, rows).
pub(super) fn attr_packets(ev: &[Event], id: i32) -> Vec<(u64, &Vec<AttributeSnapshot>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::UpdateAttributes { id: i, values } if *i == id => Some((e.tick, values)),
            _ => None,
        })
        .collect()
}

/// The (base, modifiers) of the row for attribute `name`, if present.
pub(super) fn row_for<'a>(
    snaps: &'a [AttributeSnapshot],
    name: &str,
) -> Option<(f64, &'a Vec<(String, f64, i32)>)> {
    let want = vanilla::attribute(name);
    snaps
        .iter()
        .find(|s| s.attribute == want)
        .map(|s| (s.base, &s.modifiers))
}

/// Asserts (with `what` in the message) that NO `UpdateAttributes` packet for
/// `id` in `ev` carries a non-syncable attribute id, and returns the number
/// of packets scanned (callers assert it is > 0 as positive evidence).
pub(super) fn assert_no_nonsyncable_rows(what: &str, ev: &[Event], id: i32) -> usize {
    let bad = nonsyncable_ids();
    let packets = attr_packets(ev, id);
    for (_, rows) in &packets {
        for r in rows.iter() {
            assert!(
                !bad.contains(&r.attribute),
                "{what}: UpdateAttributes for #{id} carries non-syncable attribute id {} \
                 ({}); the syncable filter (AttributeMap.getSyncableAttributes / \
                 onAttributeModified) must keep it off the wire:\nrows: {rows:?}",
                r.attribute,
                vanilla::ATTRIBUTES
                    .get(usize::try_from(r.attribute).unwrap_or(usize::MAX))
                    .copied()
                    .unwrap_or("<invalid attribute id>"),
            );
        }
    }
    packets.len()
}

/// Asserts every row of every `UpdateAttributes` packet for `id` in `ev`
/// carries a syncable attribute id (stronger than the 8-name negative: it
/// also catches an unknown id leaking through). Returns packets scanned.
pub(super) fn assert_only_syncable_rows(what: &str, ev: &[Event], id: i32) -> usize {
    let good = syncable_ids();
    let packets = attr_packets(ev, id);
    for (_, rows) in &packets {
        for r in rows.iter() {
            assert!(
                good.contains(&r.attribute),
                "{what}: UpdateAttributes for #{id} carries attribute id {} which is not in \
                 the 32 syncable Attributes.java registrations",
                r.attribute,
            );
        }
    }
    packets.len()
}

/// Fails loudly if the generated tables are empty (a truncated generator
/// output would otherwise make every row loop vacuous).
pub(super) fn attr_meta_guard() {
    assert!(
        ATTRIBUTE_META.len() == 40,
        "attr_base_rows: expected 40 Attributes.java registrations, got {}",
        ATTRIBUTE_META.len()
    );
    assert!(
        super::attr_base_rows::SPECIES_ATTRS.len() == 90,
        "attr_base_rows: expected 90 species, got {}",
        super::attr_base_rows::SPECIES_ATTRS.len()
    );
    let _ = attr_meta("max_health");
}

/// The `/attribute ... base get` success template arguments for the four
/// matrix attributes: (registry name, en_us `attribute.name.*` rendering).
/// Templates: `unz/assets/minecraft/lang/en_us.json`
/// `commands.attribute.base_value.get.success` = "The base value of attribute
/// %s for entity %s is %s"; the `%s` name renderings below are the
/// `attribute.name.*` entries the command resolves
/// (`AttributeCommand.getAttributeDescription` -> `getDescriptionId`).
pub(super) const ATTR_DISPLAY: &[(&str, &str)] = &[
    ("attack_damage", "Attack Damage"),
    ("armor", "Armor"),
    ("max_health", "Max Health"),
    ("movement_speed", "Speed"),
];

/// Success line of `/attribute <t> <attr> base get` for a supplier-present
/// attribute: "The base value of attribute <Display> for entity <name> is
/// <Double.toString(base)>" (lang `commands.attribute.base_value.get.success`
/// + `TranslatableContents.getArgument` -> `arg.toString()`).
pub(super) fn base_get_line(attr: &str, entity: &str, base_console: &str) -> String {
    let display = ATTR_DISPLAY
        .iter()
        .find(|(n, _)| *n == attr)
        .unwrap_or_else(|| panic!("base_get_line: no display name for {attr}"))
        .1;
    format!("The base value of attribute {display} for entity {entity} is {base_console}")
}

/// Failure line of `/attribute <t> <attr> base get` when the attribute is
/// absent from the target's supplier: lang
/// `commands.attribute.failed.no_attribute` = "Entity %s has no attribute %s"
/// with args (target display name, attribute description component)
/// (`AttributeCommand.java:35-37, 97-105` — `getEntityWithAttribute` checks
/// `AttributeMap.hasAttribute`, which falls back to the supplier, so no
/// instance is created and no packet is sent).
pub(super) fn no_attribute_line(entity: &str, attr: &str) -> String {
    let display = ATTR_DISPLAY
        .iter()
        .find(|(n, _)| *n == attr)
        .unwrap_or_else(|| panic!("no_attribute_line: no display name for {attr}"))
        .1;
    format!("Entity {entity} has no attribute {display}")
}
