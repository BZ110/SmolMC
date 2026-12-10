//! Shared support for the `entities::edge_ai_*` slice: mob AI, goals,
//! targeting and behavior end to end (Awaiting validation).
//!
//! Every scenario is one `async fn(&Backend)`; [`dual!`] from
//! `edge_spawn_support` generates the SmolMC test and an ignored `stock::`
//! witness with the identical body. Expected values live in the scenario
//! bodies and come only from `unz/net/minecraft/**` and
//! `unz/data/minecraft/**`.
//!
//! This module only adds the decoders/geometry the AI scenarios need; the
//! setup, summon, command-reply and waiting helpers are reused from
//! `edge_spawn_support` (no shared file is edited).

use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::Event;

/// Every `Cb::RotateHead` for `id`: (tick, packed byte yaw).
pub(super) fn rotate_heads(ev: &[Event], id: i32) -> Vec<(u64, i8)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::RotateHead { id: i, yaw } if *i == id => Some((e.tick, *yaw)),
            _ => None,
        })
        .collect()
}

/// `ClientboundDamageEvent` with victim `victim` and cause `cause`
/// (`ClientboundDamageEventPacket(entityId, sourceType, sourceCauseId,
/// sourceDirectId, sourcePosition)`; the cause is `source.getEntity()`).
pub(super) fn damage_from(ev: &[Event], victim: i32, cause: i32) -> Vec<u64> {
    ev.iter()
        .filter(|e| {
            matches!(&e.pkt, Cb::DamageEvent { id, cause: c, .. } if *id == victim && *c == cause)
        })
        .map(|e| e.tick)
        .collect()
}

/// Any `Cb::DamageEvent` with victim `victim`.
pub(super) fn damage_to(ev: &[Event], victim: i32) -> Vec<u64> {
    ev.iter()
        .filter(|e| matches!(&e.pkt, Cb::DamageEvent { id, .. } if *id == victim))
        .map(|e| e.tick)
        .collect()
}

/// The entity's own health reports below `max` (self `Cb::Health`).
pub(super) fn health_below(ev: &[Event], max: f32) -> Vec<(u64, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Health { health, .. } if *health < max => Some((e.tick, *health)),
            _ => None,
        })
        .collect()
}

/// `Mth.packDegrees` (`util/Mth.java:176`): `(byte) floor(angle * 256.0F /
/// 360.0F)` — float arithmetic, then Java's narrowing to byte (mod-256
/// wrap: 135 becomes -121), which `as i32 as i8` reproduces.
pub(super) fn pack_degrees(angle: f32) -> i8 {
    (angle * 256.0_f32 / 360.0_f32).floor() as i32 as i8
}

/// `Mth.unpackDegrees` (`util/Mth.java:180`): `rot * 360 / 256`.
pub(super) fn unpack_degrees(rot: i8) -> f32 {
    rot as f32 * 360.0 / 256.0
}

/// Wrap degrees to `(-180, 180]`.
pub(super) fn wrap_deg(mut d: f64) -> f64 {
    while d <= -180.0 {
        d += 360.0;
    }
    while d > 180.0 {
        d -= 360.0;
    }
    d
}

/// Minecraft yaw (degrees) of the horizontal direction `from -> to`.
///
/// Vanilla facing convention: direction `= (-sin(yaw), cos(yaw))`
/// (`Entity` getRelativeFold / `Mth` usage; cf. `LivingEntity.tick`
/// `walkDirection = atan2(zd, xd) * 57.295776 - 90`), so
/// `yaw = atan2(-dx, dz)` in degrees.
pub(super) fn bearing_yaw_deg(from: [f64; 3], to: [f64; 3]) -> f64 {
    let dx = to[0] - from[0];
    let dz = to[2] - from[2];
    wrap_deg((-dx).atan2(dz).to_degrees())
}

/// Horizontal displacement between two positions.
pub(super) fn horizontal_disp(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dz = a[2] - b[2];
    (dx * dx + dz * dz).sqrt()
}

/// 3D distance.
pub(super) fn dist3(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dx = a[0] - b[0];
    let dy = a[1] - b[1];
    let dz = a[2] - b[2];
    (dx * dx + dy * dy + dz * dz).sqrt()
}

/// The glass pen perimeter around the given ground cells: every neighbour
/// cell of every listed cell that is not itself listed, at the three block
/// layers `y`, `y+1`, `y+2` (deduplicated). A mob of height <= 1.7 inside is
/// contained: it cannot pass a 1-block-high gap (body taller than the gap)
/// nor climb a 3-high wall.
pub(super) fn pen(cells: &[[i32; 2]], y: i32) -> Vec<[i32; 3]> {
    let set: std::collections::HashSet<[i32; 2]> = cells.iter().copied().collect();
    let mut ring: Vec<[i32; 2]> = Vec::new();
    for &[cx, cz] in cells {
        for dx in -1..=1 {
            for dz in -1..=1 {
                let n = [cx + dx, cz + dz];
                if n != [cx, cz] && !set.contains(&n) && !ring.contains(&n) {
                    ring.push(n);
                }
            }
        }
    }
    let mut out = Vec::new();
    for dy in 0..3 {
        for [x, z] in &ring {
            out.push([*x, y + dy, *z]);
        }
    }
    out
}

#[test]
fn edge_ai_support_self_check() {
    // packDegrees/unpackDegrees round-trip on whole degrees and the
    // quantisation step 360/256 = 1.40625.
    assert_eq!(pack_degrees(0.0), 0);
    assert_eq!(pack_degrees(90.0), 64);
    assert_eq!(pack_degrees(-10.0), -8); // floor(-10*256/360) = floor(-7.11) = -8
    assert_eq!(pack_degrees(190.0), -121); // floor(135.11) = 135 -> byte wrap -121
    assert!((unpack_degrees(64) - 90.0).abs() < 1e-4);
    assert!((unpack_degrees(-8) - (-11.25)).abs() < 1e-4);
    // Bearing convention: west (-x) is +90, east (+x) is -90, south (+z) 0,
    // north (-z) 180.
    let o = [0.0, 64.0, 0.0];
    assert!((wrap_deg(bearing_yaw_deg(o, [-1.0, 64.0, 0.0])) - 90.0).abs() < 1e-9);
    assert!((wrap_deg(bearing_yaw_deg(o, [1.0, 64.0, 0.0])) + 90.0).abs() < 1e-9);
    assert!(wrap_deg(bearing_yaw_deg(o, [0.0, 64.0, 1.0])).abs() < 1e-9);
    assert!((wrap_deg(bearing_yaw_deg(o, [0.0, 64.0, -1.0])) - 180.0).abs() < 1e-9);
    // wrap_deg
    assert!((wrap_deg(190.0) + 170.0).abs() < 1e-9);
    assert!((wrap_deg(-190.0) - 170.0).abs() < 1e-9);
    assert_eq!(horizontal_disp([0.0, 0.0, 0.0], [3.0, 9.0, 4.0]), 5.0);
    assert_eq!(dist3([0.0, 0.0, 0.0], [0.0, 4.0, 0.0]), 4.0);
}
