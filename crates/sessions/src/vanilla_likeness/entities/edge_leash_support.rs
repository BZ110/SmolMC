//! Shared support for the `entities::edge_leash_*` slice: lead items,
//! fence knots, 26.3 leash interactions/shearing, elastic/snap thresholds, and
//! `canBeLeashed` entity matrix.
//!
//! Every vanilla expectation lives in the scenario modules with citations to
//! `unz/net/minecraft/**` and `unz/data/minecraft/**` only. No production code
//! or external documentation was used as a specification.

pub(super) use super::edge_tame2_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

pub(super) const OP: &str = "LeashOp";

/// Entity metadata indices used by this slice (declaration-order verified):
/// - `HappyGhast.IS_LEASH_HOLDER` = 18 (`Entity` 0-7, `LivingEntity` 8-14,
///   `Mob` 15, `AgeableMob` 16-17, `Animal` none; `HappyGhast.java:76,489`).
pub(super) const IDX_HAPPY_GHAST_LEASH_HOLDER: u8 = 18;
/// - `Camel.LAST_POSE_CHANGE_TICK` = 20 (`AbstractHorse.DATA_ID_FLAGS` = 18,
///   `Camel.DASH` = 19, `Camel.LAST_POSE_CHANGE_TICK` = 20; `Camel.java:80-81,126-130`).
pub(super) const IDX_CAMEL_LAST_POSE_TICK: u8 = 20;
/// `Entity.DATA_POSE` (Entity.java:267); `Pose.STANDING` = 0 (`Pose.java:13`).
pub(super) const IDX_POSE: u8 = 6;
pub(super) const POSE_STANDING: i32 = 0;

/// Decodes all `ClientboundSetEntityLinkPacket` (`0x66`) events as
/// `(source_id, dest_id)` pairs where `dest_id == 0` encodes `null` (unlink)
/// (`ClientboundSetEntityLinkPacket.java:22-30`).
pub(super) fn links(ev: &[Event]) -> Vec<(i32, i32)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SET_ENTITY_LINK)
        .map(|e| decode_set_entity_link(&e.raw))
        .collect()
}

pub(super) fn decode_set_entity_link(raw: &[u8]) -> (i32, i32) {
    let mut r = Rd::new(raw);
    let pair = (
        r.i32().expect("SetEntityLink source_id i32"),
        r.i32().expect("SetEntityLink dest_id i32"),
    );
    r.finish().expect("SetEntityLink has exactly 8 bytes");
    pair
}

pub(super) fn links_for(ev: &[Event], source_id: i32) -> Vec<i32> {
    links(ev)
        .into_iter()
        .filter(|(s, _)| *s == source_id)
        .map(|(_, d)| d)
        .collect()
}

pub(super) async fn await_link_for(
    b: &Backend,
    c: &Client,
    mark: usize,
    source_id: i32,
    want_dest: i32,
    max_ticks: u64,
    what: &str,
) -> Vec<Event> {
    await_event(b, c, mark, max_ticks, what, move |ev| {
        links_for(ev, source_id).contains(&want_dest)
    })
    .await
}

pub(super) async fn await_removed(
    b: &Backend,
    c: &Client,
    mark: usize,
    entity_id: i32,
    max_ticks: u64,
    what: &str,
) -> Vec<Event> {
    await_event(b, c, mark, max_ticks, what, move |ev| {
        removed_at(ev, entity_id).is_some()
    })
    .await
}

/// Asserts no `SetEntityLink` arrives for `source_id` across `ticks` stepped ticks.
pub(super) async fn assert_no_link_for(
    b: &Backend,
    c: &Client,
    mark: usize,
    source_id: i32,
    ticks: u64,
    ctx: &str,
) {
    steps(b, ticks).await;
    let ev = c.events_since(mark);
    assert!(
        links_for(&ev, source_id).is_empty(),
        "{ctx}: expected no SetEntityLink for {source_id}, got {:?}:\n{}",
        links_for(&ev, source_id),
        fmt_events(&ev)
    );
}

/// Verifies at least one `name` sound matches the exact source, volume, and
/// pitch (`Cb::Sound` or `Cb::SoundEntity`).
pub(super) fn assert_sound(
    ev: &[Event],
    name: &str,
    want_source: i32,
    want_vol: f32,
    want_pitch: f32,
    ctx: &str,
) {
    let hits = sounds_named(ev, name);
    assert!(
        !hits.is_empty(),
        "{ctx}: expected `{name}` sound:\n{}",
        fmt_events(ev)
    );
    let ok = hits.iter().any(|(_, pkt)| match pkt {
        Cb::Sound {
            source,
            volume,
            pitch,
            ..
        }
        | Cb::SoundEntity {
            source,
            volume,
            pitch,
            ..
        } => {
            *source == want_source
                && (*volume - want_vol).abs() < 1e-4
                && (*pitch - want_pitch).abs() < 1e-4
        }
        _ => false,
    });
    assert!(
        ok,
        "{ctx}: `{name}` sound did not match source={want_source}, vol={want_vol}, pitch={want_pitch}: {hits:?}"
    );
}

pub(super) fn item_drops(ev: &[Event]) -> usize {
    added(ev, vanilla::entity_type("item")).len()
}

pub(super) async fn kill_one(b: &Backend, c: &Client, target: &str) {
    cmd(
        b,
        c,
        &format!("kill {target}"),
        "commands.kill.success.single",
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::decode_set_entity_link;

    #[test]
    fn decode_set_entity_link_8_bytes() {
        let mut raw = Vec::new();
        raw.extend_from_slice(&123_i32.to_be_bytes());
        raw.extend_from_slice(&456_i32.to_be_bytes());
        assert_eq!(decode_set_entity_link(&raw), (123, 456));

        let mut unlink = Vec::new();
        unlink.extend_from_slice(&77_i32.to_be_bytes());
        unlink.extend_from_slice(&0_i32.to_be_bytes());
        assert_eq!(decode_set_entity_link(&unlink), (77, 0));
    }

    #[test]
    #[should_panic]
    fn decode_set_entity_link_rejects_short_payload() {
        decode_set_entity_link(&[0, 0, 0, 1]);
    }
}
