//! Shared helpers for the second death/respawn wave (`edge_death2_*`).
//! Awaiting independent validation.
//!
//! Nothing here computes an expected value from SmolMC. The helpers trigger
//! mechanics, decode packets the harness leaves untyped (each from the
//! vanilla codec cited), and port the few vanilla float routines the
//! respawn expectations need, bit for bit.

use super::edge_death_common::*;
use super::formulas::{mth_atan2, mth_cos, mth_sin};
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Rd};

/// Moves `c` (named `name`) to `pos` facing `yaw` on the ground. Stock:
/// console `tp`. SmolMC: client movement in steps of at most 4 blocks
/// (one `ServerboundMovePlayerPacket` per client tick, each well below the
/// `handleMovePlayer` "moved too quickly" threshold).
pub(super) async fn relocate(b: &Backend, c: &Client, name: &str, pos: [f64; 3], yaw: f32) {
    match b {
        Backend::Stock(_) => b.move_player(c, name, pos, Some((yaw, 0.0))).await,
        Backend::SmolMc(_) => {
            let mut p = c.position();
            for _ in 0..64 {
                let d = [pos[0] - p[0], pos[2] - p[2]];
                let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
                if len <= 4.0 {
                    break;
                }
                p = [p[0] + d[0] / len * 4.0, pos[1], p[2] + d[1] / len * 4.0];
                b.move_player(c, name, p, Some((yaw, 0.0))).await;
            }
            b.move_player(c, name, pos, Some((yaw, 0.0))).await;
        }
    }
    // A second identical packet so the server's last known position and
    // on-ground state are the target on both backends.
    c.st().position = Some(pos);
    c.st().rotation = (yaw, 0.0);
    c.send_all(vec![
        out::move_pos_rot(pos, yaw, 0.0, true),
        out::client_tick_end(),
    ]);
    b.quiet().await;
    b.tick_bulk(2).await;
}

/// Kills `d` where it stands: weakened to 1 HP (`edge_death_common::weaken`,
/// no combat entry, no kill credit), then a client-reported 4-block fall
/// (`LivingEntity.calculateFallDamage`: floor(4 + 1e-6 - 3) = 1).
pub(super) async fn die_by_fall(b: &Backend, a: &Client, d: &Client) {
    weaken(b, a, d, DEFENDER, 1.0).await;
    let p = d.position();
    fall(b, d, p[1] + 4.0, None, p).await;
    assert_health(d, 0.0, "PRECONDITION lethal 4-block fall");
}

/// The packets `PlayerList.respawn` sends, read from the events after a
/// PERFORM_RESPAWN request.
#[derive(Debug)]
pub(super) struct RespawnView {
    /// Indices of `ClientboundGameEventPacket(NO_RESPAWN_BLOCK_AVAILABLE = 0)`.
    pub notices: Vec<usize>,
    /// Index and decoded body of the first Respawn packet.
    pub respawn: (usize, SpawnInfo),
    /// First PlayerPosition after the Respawn: (pos, yaw, pitch).
    pub tp: ([f64; 3], f32, f32),
}
pub(super) fn respawn_view(ev: &[Event]) -> RespawnView {
    let notices = ev
        .iter()
        .enumerate()
        .filter(|(_, e)| matches!(e.pkt, Cb::GameEvent { event: 0, .. }))
        .map(|(i, _)| i)
        .collect();
    let ri = ev
        .iter()
        .position(|e| e.id == vanilla::play_cb::RESPAWN)
        .unwrap_or_else(|| panic!("no Respawn packet:\n{}", quiet(ev)));
    let (info, _) = respawn_packet(&ev[ri].raw);
    let tp = ev[ri..]
        .iter()
        .find_map(|e| match e.pkt {
            Cb::PlayerPosition {
                pos, yaw, pitch, ..
            } => Some((pos, yaw, pitch)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no PlayerPosition after the Respawn:\n{}", quiet(ev)));
    RespawnView {
        notices,
        respawn: (ri, info),
        tp,
    }
}

/// `Mth.wrapDegrees(double)`: Java `%` on doubles is IEEE fmod, as Rust's.
pub(super) fn wrap_degrees(angle: f64) -> f64 {
    let mut a = angle % 360.0;
    if a >= 180.0 {
        a -= 360.0;
    }
    if a < -180.0 {
        a += 360.0;
    }
    a
}

/// `ServerPlayer.RespawnPosAngle.calculateLookAtYaw`:
/// `Vec3.atBottomCenterOf(block).subtract(position).normalize()` (Vec3
/// `normalize`: divide by `Math.sqrt` length, zero below 9.999999747378752E-6),
/// then `(float) Mth.wrapDegrees(Mth.atan2(z, x) * 57.2957763671875D - 90.0D)`.
pub(super) fn look_at_yaw(position: [f64; 3], block: [i32; 3]) -> f32 {
    let target = [
        f64::from(block[0]) + 0.5,
        f64::from(block[1]),
        f64::from(block[2]) + 0.5,
    ];
    let v = [
        target[0] - position[0],
        target[1] - position[1],
        target[2] - position[2],
    ];
    let dist = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let n = if dist < 9.999999747378752E-6 {
        [0.0; 3]
    } else {
        [v[0] / dist, v[1] / dist, v[2] / dist]
    };
    wrap_degrees(mth_atan2(n[2], n[0]) * 57.2957763671875 - 90.0) as f32
}

/// `Direction.isFacingAngle(yAngle)` for a horizontal direction with
/// normal (`step_x`, `step_z`): `radians = yAngle * 0.017453292F`,
/// `dx = -Mth.sin((double) radians)`, `dz = Mth.cos((double) radians)`,
/// `(float) stepX * dx + (float) stepZ * dz > 0.0F`.
pub(super) fn is_facing_angle(step: (i32, i32), yaw: f32) -> bool {
    let radians = yaw * 0.017453292_f32;
    let dx = -mth_sin(f64::from(radians));
    let dz = mth_cos(f64::from(radians));
    step.0 as f32 * dx + step.1 as f32 * dz > 0.0
}

/// `assert_healthy` for a client that visited a non-overworld dimension.
/// The shared harness decodes `ClientboundLevelChunkWithLightPacket` with a
/// fixed overworld section count (24, `vanilla::OVERWORLD_SECTIONS`), so a
/// nether chunk (16 sections, `dimension_type/the_nether.json` height 256)
/// is recorded as a decode error (harness request in the area doc). Every
/// other decode error and any disconnect still fail.
pub(super) fn assert_healthy_except_dimension_chunks(c: &Client) {
    let st = c.st();
    let chunk = format!(
        "play packet {:#04x} ",
        vanilla::play_cb::LEVEL_CHUNK_WITH_LIGHT
    );
    let other: Vec<&String> = st
        .decode_errors
        .iter()
        .filter(|e| !e.starts_with(&chunk))
        .collect();
    assert!(
        other.is_empty(),
        "{}: packets failed vanilla decoding: {other:#?}",
        st.name
    );
    assert!(
        st.closed.is_none(),
        "{}: connection closed: {:?}",
        st.name,
        st.closed
    );
}

/// `ClientboundSetPassengersPacket`: VarInt vehicle id, VarInt array of
/// passenger ids (`ClientboundSetPassengersPacket.write`).
pub(super) fn set_passengers(ev: &[Event]) -> Vec<(i32, Vec<i32>, u64)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SET_PASSENGERS)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let vehicle = r.varint().unwrap();
            let n = r.varint().unwrap();
            let ids = (0..n).map(|_| r.varint().unwrap()).collect();
            (vehicle, ids, e.tick)
        })
        .collect()
}

/// `Entity.DATA_SHARED_FLAGS_ID` (index 0) of entity `id` as last seen by
/// `obs` (bit 0 = `FLAG_ONFIRE`).
pub(super) fn shared_flags(obs: &Client, id: i32) -> i8 {
    match obs.st().entities.get(&id).and_then(|e| e.meta.get(&0)) {
        Some(MetaValue::Byte(b)) => *b,
        None => 0,
        other => panic!("unexpected shared flags {other:?}"),
    }
}

/// Item entities added in `ev` as "<count>x<item>", the stack read from
/// the observer's entity view (`ItemEntity.DATA_ITEM`, index 8).
pub(super) fn item_drops(obs: &Client, ev: &[Event]) -> Vec<String> {
    let item = vanilla::entity_type("item");
    let ids: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == item => Some(id),
            _ => None,
        })
        .collect();
    let st = obs.st();
    ids.into_iter()
        .map(
            |id| match st.entities.get(&id).and_then(|e| e.meta.get(&8)) {
                Some(MetaValue::Stack(s)) => format!("{}x{}", s.count, s.name()),
                _ => "<no item data>".into(),
            },
        )
        .collect()
}

/// Experience orb values added in `ev` (`ExperienceOrb.DATA_VALUE`, index
/// 8, from the entity data that accompanies each AddEntity), sorted.
pub(super) fn orb_values(ev: &[Event]) -> Vec<i32> {
    let orb = vanilla::entity_type("experience_orb");
    let mut v: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == orb => Some(id),
            _ => None,
        })
        .map(|id| {
            ev.iter()
                .find_map(|e| match &e.pkt {
                    Cb::EntityData { id: i, values } if *i == id => {
                        values.iter().find_map(|(k, val)| match (k, val) {
                            (8, MetaValue::Int(x)) => Some(*x),
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("experience orb {id}: no DATA_VALUE in its entity data"))
        })
        .collect();
    v.sort_unstable();
    v
}

/// Element `i` of an NBT list.
pub(super) fn nth(n: &Nbt, i: usize) -> Option<&Nbt> {
    match n {
        Nbt::List(v) => v.get(i),
        _ => None,
    }
}

/// `/experience set <name> <n> levels|points` (`ExperienceCommand`).
pub(super) async fn set_xp(b: &Backend, op: &Client, name: &str, n: i32, unit: &str) {
    let (stock, key) = match unit {
        "levels" => (
            "experience levels on",
            "commands.experience.set.levels.success.single[",
        ),
        _ => (
            "experience points on",
            "commands.experience.set.points.success.single[",
        ),
    };
    admin(
        b,
        op,
        &format!("experience set {name} {n} {unit}"),
        stock,
        key,
    )
    .await;
    b.tick_bulk(2).await;
}

#[test]
fn edge_death2_formula_self_check() {
    // Axis-aligned look directions: Mth.atan2 is exact on the axes.
    assert_eq!(
        look_at_yaw([23.5, 64.0, 0.5], [22, 64, 0]),
        (std::f64::consts::PI * 57.2957763671875 - 90.0) as f32
    );
    assert_eq!(look_at_yaw([21.5, 64.0, 0.5], [22, 64, 0]), -90.0);
    // Yaw 90 faces -x: east (+x) is not the facing side, west is.
    assert!(!is_facing_angle((1, 0), 90.0));
    assert!(is_facing_angle((-1, 0), 90.0));
    assert_eq!(wrap_degrees(200.0), -160.0);
}
