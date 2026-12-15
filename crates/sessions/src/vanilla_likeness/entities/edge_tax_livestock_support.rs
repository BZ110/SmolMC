//! Shared support and wire constants for `entities::edge_tax_livestock_*`:
//! Mooshroom, Sheep, Chicken, Camel, CamelHusk (26.3), Sniffer, Goat, Strider, and Pig.
//!
//! Every expectation lives in the scenario modules and cites `unz/net/minecraft/**` and
//! `unz/data/minecraft/**` directly.

pub(super) use super::edge_tax_aquatic_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{
    Cb, Component, InstrumentRef, MetaValue, Stack, out,
};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

pub(super) const OP: &str = "LiveOp";
pub(super) const WITNESS: &str = "LiveWit";
pub(super) const RIDER2: &str = "LiveR2";
pub(super) const RIDER3: &str = "LiveR3";

pub(super) const SRC_PLAYERS: i32 = 7;

/// Shared `Pose` ordinals (`Entity.java` `Pose.java:7-22`).
pub(super) const POSE_STANDING: i32 = 0;
pub(super) const POSE_SITTING: i32 = 10;

/// Leaf synched data indices (`livestock_dossier.md` §2).
pub(super) const IDX_MOOSHROOM_TYPE: u8 = 18;
pub(super) const IDX_SHEEP_WOOL: u8 = 18;
pub(super) const IDX_CAMEL_DASH: u8 = 19;
pub(super) const IDX_CAMEL_LAST_POSE_TICK: u8 = 20;
pub(super) const IDX_SNIFFER_STATE: u8 = 18;
pub(super) const IDX_SNIFFER_DROP_SEED_AT_TICK: u8 = 19;
pub(super) const IDX_GOAT_SCREAMING: u8 = 18;
pub(super) const IDX_GOAT_LEFT_HORN: u8 = 19;
pub(super) const IDX_GOAT_RIGHT_HORN: u8 = 20;
pub(super) const IDX_STRIDER_BOOST_TIME: u8 = 18;
pub(super) const IDX_STRIDER_SUFFOCATING: u8 = 19;
pub(super) const IDX_PIG_BOOST_TIME: u8 = 18;

/// Sniffer state ordinals (`Sniffer.java:458-467`).
pub(super) const SNIFFER_IDLING: i32 = 0;
pub(super) const SNIFFER_FEELING_HAPPY: i32 = 1;
pub(super) const SNIFFER_SNIFFING: i32 = 3;
pub(super) const SNIFFER_SEARCHING: i32 = 4;
pub(super) const SNIFFER_DIGGING: i32 = 5;
pub(super) const SNIFFER_RISING: i32 = 6;

/// EntityEvents.
pub(super) const EVT_GOAT_PREPARE_RAM: i8 = 58;
pub(super) const EVT_GOAT_STOP_RAM: i8 = 59;
pub(super) const EVT_SNIFFER_DIGGING: i8 = 63;

/// `EquipmentSlot.SADDLE` wire ordinal (`EquipmentSlot.java:15-24`).
pub(super) const SLOT_SADDLE: u8 = 7;

pub(super) async fn setup_livestock_world(b: &Backend, c: &Client) {
    setup_aqua_world(b, c).await;
}

/// All `ItemEntity` stacks carried by `EntityData(8, Slot(_))` for `entity_id` in `ev`.
pub(super) fn item_stacks_for(ev: &[Event], entity_id: i32) -> Vec<Stack> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == entity_id => {
                values.iter().find_map(|(k, v)| match v {
                    MetaValue::Stack(st) if *k == 8 => Some(st.clone()),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect()
}

pub(super) fn stack_suspicious_effects(stack: &Stack) -> Option<Vec<(i32, i32)>> {
    let cid = vanilla::component_id("suspicious_stew_effects");
    stack.components.iter().find_map(|(k, v)| match v {
        Component::SuspiciousStewEffects(list) if *k == cid => Some(list.clone()),
        _ => None,
    })
}

pub(super) fn stack_instrument(stack: &Stack) -> Option<InstrumentRef> {
    let cid = vanilla::component_id("instrument");
    stack.components.iter().find_map(|(k, v)| match v {
        Component::Instrument(iref) if *k == cid => Some(iref.clone()),
        _ => None,
    })
}

pub(super) fn instrument_id(c: &Client, namespaced: &str) -> i32 {
    c.st()
        .registry_index("minecraft:instrument", namespaced)
        .unwrap_or_else(|| panic!("synced minecraft:instrument registry missing {namespaced}"))
}

pub(super) fn has_equipment_slot(
    ev: &[Event],
    entity_id: i32,
    slot_idx: u8,
    item_name: Option<&str>,
) -> bool {
    ev.iter().any(|e| match &e.pkt {
        Cb::Equipment { id, slots } if *id == entity_id => slots.iter().any(|(s, st)| {
            *s == slot_idx
                && match item_name {
                    Some(name) => st.count > 0 && st.name() == name,
                    None => st.count == 0,
                }
        }),
        _ => false,
    })
}

pub(super) async fn dismount(b: &Backend, c: &Client, vehicle_id: i32) {
    let rider = c.entity();
    let m = c.mark();
    c.send_all(vec![out::player_input(0x20), out::client_tick_end()]);
    await_event(
        b,
        c,
        m,
        10,
        &format!("rider {rider} dismounts vehicle {vehicle_id}"),
        move |ev| {
            set_passengers_events(ev)
                .iter()
                .any(|(_, v, ps)| *v == vehicle_id && !ps.contains(&rider))
        },
    )
    .await;
    c.send_all(vec![out::player_input(0), out::client_tick_end()]);
    steps(b, 1).await;
}

/// Verifies at least one `Cb::SoundEntity` on `entity_id` matches `name`, source,
/// volume, and pitch range.
pub(super) fn assert_sound_entity_range(
    ev: &[Event],
    entity_id: i32,
    name: &str,
    want_source: i32,
    want_vol: f32,
    pitch_range: (f32, f32),
    ctx: &str,
) {
    let want_id = vanilla::sound(name);
    let full = format!("minecraft:{name}");
    let ok = ev.iter().any(|e| match &e.pkt {
        Cb::SoundEntity {
            sound,
            inline,
            source,
            id,
            volume,
            pitch,
            ..
        } if *id == entity_id
            && (*sound == want_id || inline.as_deref() == Some(full.as_str())) =>
        {
            *source == want_source
                && (*volume - want_vol).abs() < 1e-3
                && *pitch >= pitch_range.0
                && *pitch <= pitch_range.1
        }
        _ => false,
    });
    assert!(
        ok,
        "{ctx}: expected SoundEntity `{name}` on {entity_id} src={want_source}, vol={want_vol}, pitch in {pitch_range:?}:\n{}",
        fmt_events(ev)
    );
}
