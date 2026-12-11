//! Shared fixtures/readers for the `edge_proj` slice: hurting-projectile
//! (SmallFireball) entity mechanics reached through the SmolMC FireCharge
//! throw, plus the masked-entity reds (ghast egg / eye of ender / firework
//! rocket) and their stock witnesses. All expected values come only from
//! `unz/net/minecraft/**` and `unz/data/minecraft/**` (decompiled vanilla
//! 26.3); citations live in each test's doc block. Status: Awaiting
//! validation.
//!
//! Observation facts used here (traced in `unz/`, re-checked per test):
//! - `EntityTypes.SMALL_FIREBALL` is `sized(0.3125F, 0.3125F)` with
//!   `clientTrackingRange(4).updateInterval(10)` (EntityTypes.java:312), so
//!   stock position syncs arrive every 10 ticks plus event-driven packets
//!   (ServerEntity.java:147) — per-tick recurrences are NOT stock-observable
//!   for this class; the stock witness pins them through the shift-invariant
//!   affine relation between consecutive equal-spaced position samples.
//! - `Entity` defines the shared-flags byte at synched-data index 0 for EVERY
//!   entity in its constructor (Entity.java:337-347, `DATA_SHARED_FLAGS_ID`
//!   defined first), before the concrete class hook `defineSynchedData`;
//!   `setSharedFlagOnFire` (Entity.java:626-628) runs from `baseTick`
//!   (Entity.java:603), so the ON_FIRE bit (0x01) is wire-observable for any
//!   entity, including `AbstractHurtingProjectile` subclasses.
//! - MoveEntity deltas are quantised to 1/4096 (`VecDeltaCodec`), so a
//!   one-step recurrence relation errs by < 1.5/4096 per axis; TOL = 2/4096
//!   (same derivation as `projectile_matrix::assert_flight_recurrence`).

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server};
use crate::vanilla_likeness::vanilla;

/// Vanilla `AbstractHurtingProjectile.applyInertia` (AbstractHurtingProjectile.java:102-120)
/// recurrence tolerance: one 1/4096 MoveEntity quantisation step per observed
/// delta plus the 0.95-scaled error of the previous delta (< 1.5/4096);
/// 2/4096 matches the `projectile_matrix` precedent with margin.
pub(crate) const REC_TOL: f64 = 2.0 / 4096.0;

/// Entity type id of `small_fireball` (vanilla 121; SmolMC maps
/// `ThrowableKind::FireCharge` to the same id, replication/entities.rs:81).
pub(crate) fn small_fireball_kind() -> i32 {
    vanilla::entity_type("small_fireball")
}

/// Turn the player while standing, then throw the held fire charge at the
/// given yaw/pitch and wait for the spawned `small_fireball`. Returns
/// (entity id, AddEntity stamp tick, AddEntity `data` field). Preconditions:
/// `fire_charge` in hotbar slot 36; the caller has already placed the client.
pub(crate) async fn launch_fire_charge(
    s: &Server,
    a: &Client,
    yaw: f32,
    pitch: f32,
    seq: i32,
) -> (i32, u64, i32) {
    let kind = small_fireball_kind();
    let pos = a.position();
    a.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    let mark = a.mark();
    a.send(out::use_item(0, seq, yaw, pitch));
    s.settle().await;
    s.until(
        a,
        5,
        "fire charge use spawns a small_fireball AddEntity",
        |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == kind))
        },
    )
    .await;
    let ev = a.events_since(mark);
    let (id, tick, data) = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity {
                id, kind: k, data, ..
            } if k == kind => Some((id, e.tick, data)),
            _ => None,
        })
        .expect("until just observed the small_fireball spawn");
    (id, tick, data)
}

/// Sample the tracked position of `id` once per server tick, `n` times, from
/// the client's entity view (same shape as `projectile_matrix::sample_flight`).
/// Stops early when the entity leaves the client's view.
pub(crate) async fn per_tick_positions(
    s: &Server,
    c: &Client,
    id: i32,
    n: u64,
) -> Vec<([f64; 3], u64)> {
    let mut samples: Vec<([f64; 3], u64)> = Vec::new();
    for _ in 0..n {
        s.tick(1).await;
        // Read into a local so no state guard is held across ticks.
        let pos = c.st().entities.get(&id).map(|e| e.pos);
        match pos {
            Some(p) => samples.push((p, s.now())),
            None => break,
        }
    }
    samples
}

/// Tick of the first `RemoveEntities` containing `id`, if any
/// (same shape as `projectile_matrix::removed_tick`).
pub(crate) fn removed_tick(events: &[Event], id: i32) -> Option<u64> {
    events.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&id) => Some(e.tick),
        _ => None,
    })
}

/// `(tick, source_type, cause, direct)` of every DamageEvent on `target`.
pub(crate) fn damage_events(events: &[Event], target: i32) -> Vec<(u64, i32, i32, i32)> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::DamageEvent {
                id,
                source_type,
                cause,
                direct,
                ..
            } if *id == target => Some((e.tick, *source_type, *cause, *direct)),
            _ => None,
        })
        .collect()
}

/// First tick at which `id` shows the shared-flags ON_FIRE bit (index 0,
/// 0x01), if any.
pub(crate) fn first_on_fire_tick(events: &[Event], id: i32) -> Option<u64> {
    events.iter().find_map(|e| match &e.pkt {
        Cb::EntityData { id: eid, values } if *eid == id => values
            .iter()
            .any(|(k, v)| *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0))
            .then_some(e.tick),
        _ => None,
    })
}

/// True when any ClientboundExplode packet is present. Vanilla
/// `SmallFireball` never explodes (only `LargeFireball.onHit`,
/// LargeFireball.java:33-44, does); SmolMC's FireCharge impact branch sends
/// an explode packet (replication/entities.rs:790-850), so this reader
/// separates the two impact models.
pub(crate) fn has_explode(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e.pkt, Cb::Explode { .. }))
}

/// Latest FLOAT health (synched entity-data index 9) seen for entity `id`
/// in `events`, if any — the `projectiles_deep` cow-health reader pattern.
pub(crate) fn latest_cow_health(events: &[Event], id: i32) -> Option<f32> {
    events.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id: eid, values } if *eid == id => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (9, MetaValue::Float(h)) => Some(*h),
                _ => None,
            })
        }
        _ => None,
    })
}

/// Format `[I;a,b,c,d]` (four signed big-endian 32-bit words) of a 16-byte
/// UUID — the `Owner` NBT form `Projectile.readAdditionalSaveData` parses
/// through `EntityReference.read` (Projectile.java:119-120), as used by the
/// established `combat/edge_mobcfg_hostiles.rs` stock summons.
pub(crate) fn uuid_owner_nbt(uuid: &[u8; 16]) -> String {
    let words: Vec<i64> = uuid
        .chunks(4)
        .map(|c| i32::from_be_bytes([c[0], c[1], c[2], c[3]]) as i64)
        .collect();
    format!("[I;{},{},{},{}]", words[0], words[1], words[2], words[3])
}
