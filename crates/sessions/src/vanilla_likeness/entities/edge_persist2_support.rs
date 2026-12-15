//! Support helpers and metadata index constants for `entities::edge_persist2_*`.
//!
//! All vanilla expectations live in `edge_persist2_stock.rs` and
//! `edge_persist2_smolmc.rs` with direct citations to `unz/net/minecraft/**`.

pub(super) use super::edge_persist_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Text;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, Stack};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};

/// Decodes `SetEntityLink` (`0x66`) `(source_id, dest_id)` pairs using
/// `edge_leash_support::decode_set_entity_link`.
pub(super) fn set_entity_link_events(ev: &[Event]) -> Vec<(i32, i32)> {
    super::edge_leash_support::links(ev)
}

/// Steps up to `max_ticks` (1 tick per iteration) until `pred` matches
/// `c.events_since(mark)`. Works cleanly on frozen Stock and SmolMC.
pub(super) async fn await_ev(
    b: &Backend,
    c: &Client,
    mark: usize,
    max_ticks: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    for _ in 0..=max_ticks {
        let ev = c.events_since(mark);
        if pred(&ev) {
            return ev;
        }
        b.tick(1).await;
        b.quiet().await;
    }
    let ev = c.events_since(mark);
    panic!(
        "`{what}` not observed within {max_ticks} ticks:\n{}",
        fmt_events(&ev)
    );
}

/// Entity ID of the currently tracked entity with `uuid`.
pub(super) fn tracked_id(c: &Client, uuid: &[u8; 16]) -> Option<i32> {
    c.st()
        .entities
        .iter()
        .find(|(_, e)| e.uuid == *uuid)
        .map(|(&id, _)| id)
}

/// Finds `AddEntity.data` for an entity with `uuid` in `ev`.
pub(super) fn added_data(ev: &[Event], uuid: &[u8; 16]) -> Option<i32> {
    ev.iter().find_map(|e| match e.pkt {
        Cb::AddEntity { uuid: u, data, .. } if u == *uuid => Some(data),
        _ => None,
    })
}

/// Collects paired `Cb::Equipment { id, slots }` entries for `entity_id`
/// (`EquipmentSlot.ordinal()`: 0=MAINHAND, 1=OFFHAND, 2=FEET, 3=LEGS, 4=CHEST, 5=HEAD).
pub(super) fn equipment_for(ev: &[Event], entity_id: i32) -> Vec<(u8, Stack)> {
    let mut out = Vec::new();
    for e in ev {
        if let Cb::Equipment { id, slots } = &e.pkt
            && *id == entity_id
        {
            out.extend(slots.iter().cloned());
        }
    }
    out
}

pub(super) fn meta_int(c: &Client, uuid: &[u8; 16], index: u8) -> Option<i32> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Int(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_float(c: &Client, uuid: &[u8; 16], index: u8) -> Option<f32> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Float(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_byte(c: &Client, uuid: &[u8; 16], index: u8) -> Option<i8> {
    let st = c.st();
    byte_meta(&st, uuid, index)
}

pub(super) fn meta_bool(c: &Client, uuid: &[u8; 16], index: u8) -> Option<bool> {
    let st = c.st();
    bool_meta(&st, uuid, index)
}

pub(super) fn meta_dir(c: &Client, uuid: &[u8; 16], index: u8) -> Option<i32> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Direction(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_holder(c: &Client, uuid: &[u8; 16], index: u8) -> Option<i32> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Holder(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_rot(c: &Client, uuid: &[u8; 16], index: u8) -> Option<[f32; 3]> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Rotations(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_vec3f(c: &Client, uuid: &[u8; 16], index: u8) -> Option<[f32; 3]> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Vec3f(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_quat(c: &Client, uuid: &[u8; 16], index: u8) -> Option<[f32; 4]> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Quat(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_stack(c: &Client, uuid: &[u8; 16], index: u8) -> Option<Stack> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Stack(s) => Some(s.clone()),
        _ => None,
    }
}

pub(super) fn meta_block_state(c: &Client, uuid: &[u8; 16], index: u8) -> Option<i32> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::BlockState(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_opt_block_state(c: &Client, uuid: &[u8; 16], index: u8) -> Option<i32> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::OptBlockState(v) => Some(*v),
        _ => None,
    }
}

pub(super) fn meta_text(c: &Client, uuid: &[u8; 16], index: u8) -> Option<Text> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Text(t) => Some(t.clone()),
        _ => None,
    }
}

pub(super) fn meta_opt_text(c: &Client, uuid: &[u8; 16], index: u8) -> Option<Option<Text>> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::OptText(t) => Some(t.clone()),
        _ => None,
    }
}

pub(super) fn meta_particle_kind(c: &Client, uuid: &[u8; 16], index: u8) -> Option<i32> {
    let st = c.st();
    match meta(&st, uuid, index)? {
        MetaValue::Particle(p) => Some(p.kind),
        _ => None,
    }
}
