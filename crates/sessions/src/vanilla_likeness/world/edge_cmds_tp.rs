//! `/teleport` edge cases: centring, relative flags on the wire, rotation
//! wrapping, facing, spawnable bounds, cross-dimension sequence
//! (Awaiting validation).
//!
//! VANILLA: `server/commands/TeleportCommand.java` (`teleportToPos`,
//! `getRelatives`, `performTeleport`, `formatDouble` = `%f`),
//! `world/entity/Relative.java` (bit = ordinal: X 1, Y 2, Z 4, Y_ROT 8,
//! X_ROT 16, DELTA_X 32, DELTA_Y 64, DELTA_Z 128, ROTATE_DELTA 256),
//! `server/level/ServerPlayer.java` `teleport(TeleportTransition)` →
//! `ServerGamePacketListenerImpl.teleport` → `ClientboundPlayerPositionPacket.of`
//! carrying the (relative or absolute) values exactly as computed.
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

#[derive(Debug, PartialEq)]
struct Pos {
    pos: [f64; 3],
    yaw: f32,
    pitch: f32,
    rel: i32,
}

fn positions(ev: &[Event]) -> Vec<Pos> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition {
                pos,
                yaw,
                pitch,
                relatives,
                ..
            } => Some(Pos {
                pos,
                yaw,
                pitch,
                rel: relatives,
            }),
            _ => None,
        })
        .collect()
}

/// `ClientboundPlayerLookAtPacket.write`: enum fromAnchor, double x/y/z,
/// bool atEntity, [VarInt entity, enum toAnchor].
fn look_ats(ev: &[Event]) -> Vec<(i32, [f64; 3], Option<(i32, i32)>)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::PLAYER_LOOK_AT)
        .filter_map(|e| {
            let mut r = Rd::new(&e.raw);
            let from = r.varint().ok()?;
            let p = [r.f64().ok()?, r.f64().ok()?, r.f64().ok()?];
            let at = if r.bool().ok()? {
                Some((r.varint().ok()?, r.varint().ok()?))
            } else {
                None
            };
            r.finish().ok()?;
            Some((from, p, at))
        })
        .collect()
}

async fn tp(b: &Backend, a: &Client, cmd: &str) -> (Vec<String>, Vec<Event>) {
    let ev = run_key(b, a, cmd, "commands.teleport.success.location.single").await;
    let t = msgs(&ev)
        .into_iter()
        .find(|t| key_of(t).as_deref() == Some("commands.teleport.success.location.single"))
        .unwrap();
    (args_of(&t).iter().map(flat).collect(), ev)
}

const ROT: i32 = 8 | 16;
const ALL_REL: i32 = 1 | 2 | 4 | 32 | 64 | 128 | ROT;

/// VANILLA: `Vec3Argument.vec3()` (centerCorrect) → `WorldCoordinate.parseDouble`:
///   x/z without `.` and not relative get +0.5, y never; `teleportToPos`
///   with no rotation keeps the entity's rotation as RELATIVE (Relative.ROTATION,
///   value `yRot - getYRot()` = 0); `~` axes add Relative.X/Y/Z (same
///   dimension) and DELTA_X/Y/Z, with the packet carrying `x - getX()`;
///   explicit rotation → absolute, `Mth.wrapDegrees` on both angles (no
///   pitch clamp before the packet); `~` rotation → relative delta;
///   feedback `commands.teleport.success.location.single` [name, %f x, %f y,
///   %f z] from the absolute target; `Level.isInSpawnableBounds(BlockPos.containing)`
///   false → `commands.teleport.invalidPosition` (execution error).
/// EXPECT: per row the feedback strings and exactly one PlayerPosition with
///   the listed position/rotation/relative mask.
/// DETECTS: missing centring (or centring decimals / y), absolute packets for
///   relative input, pitch clamped or yaw unwrapped on the wire, out-of-bounds
///   teleports accepted.
async fn tp_matrix(b: &Backend) {
    let a = b.join("TpOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    #[allow(clippy::type_complexity)]
    let rows: &[(&str, [&str; 3], [f64; 3], f32, f32, i32)] = &[
        (
            "tp @s 3 64 -2",
            ["3.500000", "64.000000", "-1.500000"],
            [3.5, 64.0, -1.5],
            0.0,
            0.0,
            ROT,
        ),
        (
            "tp @s 3.0 64 -2.0",
            ["3.000000", "64.000000", "-2.000000"],
            [3.0, 64.0, -2.0],
            0.0,
            0.0,
            ROT,
        ),
        (
            "tp @s 3. 64.5 -2.",
            ["3.000000", "64.500000", "-2.000000"],
            [3.0, 64.5, -2.0],
            0.0,
            0.0,
            ROT,
        ),
        (
            "tp @s ~1 ~-0.5 ~-1",
            ["4.000000", "64.000000", "-3.000000"],
            [1.0, -0.5, -1.0],
            0.0,
            0.0,
            ALL_REL,
        ),
        (
            "tp @s ~ ~ ~",
            ["4.000000", "64.000000", "-3.000000"],
            [0.0, 0.0, 0.0],
            0.0,
            0.0,
            ALL_REL,
        ),
        (
            "tp @s 0 64 0 370 100",
            ["0.500000", "64.000000", "0.500000"],
            [0.5, 64.0, 0.5],
            10.0,
            100.0,
            0,
        ),
        (
            "tp @s 0 64 0 0 0",
            ["0.500000", "64.000000", "0.500000"],
            [0.5, 64.0, 0.5],
            0.0,
            0.0,
            0,
        ),
        (
            "tp @s 0 64 0 ~90 ~",
            ["0.500000", "64.000000", "0.500000"],
            [0.5, 64.0, 0.5],
            90.0,
            0.0,
            ROT,
        ),
        (
            "tp @s 0 64 0 -180 -90",
            ["0.500000", "64.000000", "0.500000"],
            [0.5, 64.0, 0.5],
            -180.0,
            -90.0,
            0,
        ),
        (
            "tp @s 0 64 0 540 0",
            ["0.500000", "64.000000", "0.500000"],
            [0.5, 64.0, 0.5],
            -180.0,
            0.0,
            0,
        ),
    ];
    let mut bad = Vec::new();
    for &(cmd, fb, pos, yaw, pitch, rel) in rows {
        let (got, ev) = tp(b, &a, cmd).await;
        if got != ["TpOp", fb[0], fb[1], fb[2]] {
            bad.push(format!("/{cmd}: feedback {got:?}, want {fb:?}"));
        }
        let ps = positions(&ev);
        let want = Pos {
            pos,
            yaw,
            pitch,
            rel,
        };
        if ps != vec![want] {
            bad.push(format!(
                "/{cmd}: PlayerPosition {ps:?}, want [{:?}]",
                Pos {
                    pos,
                    yaw,
                    pitch,
                    rel
                }
            ));
        }
    }
    for cmd in [
        "tp @s 0 20000000 0",
        "tp @s 0 -20000001 0",
        "tp @s 30000000 64 0",
        "tp @s -30000001 64 0",
    ] {
        let m = a.mark();
        exec_error(b, &a, cmd, "commands.teleport.invalidPosition").await;
        if !positions(&a.events_since(m)).is_empty() {
            bad.push(format!(
                "/{cmd}: rejected teleport must not move the player"
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "teleport deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `TeleportCommand` `facing <pos>` → `LookAt.LookAtPosition.perform`
///   → `ServerPlayer.lookAt(source.getAnchor(), pos)` → `ClientboundPlayerLookAtPacket(fromAnchor,
///   x, y, z)` after the PlayerPosition; `facingLocation` is a centring
///   `Vec3Argument`. `facing entity <e> <anchor>` → `ServerPlayer.lookAt(fromAnchor,
///   entity, toAnchor)` → packet with `toAnchor.apply(entity)` coordinates,
///   atEntity, the entity id and the anchor (`EntityAnchorArgument.Anchor`
///   FEET 0, EYES 1; EYES = `getEyePosition()`, player eye height 1.62F).
///   `execute anchored eyes` changes the source anchor → fromAnchor EYES.
/// EXPECT: rows below; PlayerPosition precedes the LookAt packet.
/// DETECTS: facing ignored, uncentred facing target, wrong anchors, entity
///   facing sent as a bare position.
async fn tp_facing(b: &Backend) {
    let a = b.join("FaceOp").await;
    let p = b.join("FacePeer").await;
    op(b, &a).await;
    let pid = p.entity();
    run_key(
        b,
        &a,
        "tp FacePeer 2 64 4",
        "commands.teleport.success.location.single",
    )
    .await;
    let check = |ev: &[Event], want: (i32, [f64; 3], Option<(i32, i32)>), what: &str| {
        let pp = ev
            .iter()
            .position(|e| matches!(e.pkt, Cb::PlayerPosition { .. }));
        let la = ev
            .iter()
            .position(|e| e.id == vanilla::play_cb::PLAYER_LOOK_AT);
        assert!(
            pp.is_some() && la.is_some() && pp < la,
            "{what}: PlayerPosition then PlayerLookAt expected:\n{}",
            fmt_events(ev)
        );
        assert_eq!(look_ats(ev), vec![want], "{what}: PlayerLookAt payload");
    };
    let (_, ev) = tp(b, &a, "tp @s 0 64 0 facing 0 64 5").await;
    check(&ev, (0, [0.5, 64.0, 5.5], None), "facing position");
    let (_, ev) = tp(
        b,
        &a,
        "execute anchored eyes run tp @s 0 64 0 facing 0 64 5",
    )
    .await;
    check(
        &ev,
        (1, [0.5, 64.0, 5.5], None),
        "anchored eyes facing position",
    );
    let eye = 64.0 + 1.62f32 as f64;
    let (_, ev) = tp(b, &a, "tp @s 0 64 0 facing entity FacePeer eyes").await;
    check(
        &ev,
        (0, [2.5, eye, 4.5], Some((pid, 1))),
        "facing entity eyes",
    );
    let (_, ev) = tp(b, &a, "tp @s 0 64 0 facing entity FacePeer").await;
    check(
        &ev,
        (0, [2.5, 64.0, 4.5], Some((pid, 0))),
        "facing entity (default feet)",
    );
    a.assert_healthy();
    p.assert_healthy();
}

/// VANILLA: `execute in <dim> run tp` → `teleportToPos` with the target
///   level; `getRelatives(..., sameDimension=false)` drops position
///   relatives; `ServerPlayer.teleport` (different dimension) sends
///   `ClientboundRespawnPacket(spawnInfo, 3)`, `ClientboundChangeDifficultyPacket`,
///   `PlayerList.sendPlayerPermissionLevel` (EntityEvent 24+level, then
///   Commands), then `connection.teleport` (PlayerPosition), in that order.
/// EXPECT: Respawn(dimension minecraft:the_nether, data kept 3) →
///   ChangeDifficulty → EntityEvent 28 (owner) → Commands → PlayerPosition
///   (0.5, 70, 0.5, relatives = ROTATION only); feedback location
///   0.500000/70.000000/0.500000; and back to minecraft:overworld likewise.
/// DETECTS: cross-dimension teleport as a same-level move, missing
///   permission/command resend, wrong data-kept flags.
async fn tp_cross_dimension(b: &Backend) {
    let a = b.join("DimOp").await;
    op(b, &a).await;
    let me = a.entity();
    for (dim, cmd) in [
        (
            "minecraft:the_nether",
            "execute in minecraft:the_nether run tp @s 0 70 0",
        ),
        (
            "minecraft:overworld",
            "execute in minecraft:overworld run tp @s 0 70 0",
        ),
    ] {
        let (fb, ev) = tp(b, &a, cmd).await;
        assert_eq!(
            fb,
            ["DimOp", "0.500000", "70.000000", "0.500000"],
            "/{cmd} feedback"
        );
        let i_resp = ev.iter().position(
            |e| matches!(&e.pkt, Cb::Respawn { dimension, keep: 3, .. } if dimension == dim),
        );
        let i_diff = ev
            .iter()
            .position(|e| e.id == vanilla::play_cb::CHANGE_DIFFICULTY);
        let i_perm = ev
            .iter()
            .position(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 28 } if id == me));
        let i_cmds = ev.iter().position(|e| e.id == vanilla::play_cb::COMMANDS);
        let i_pos = ev
            .iter()
            .position(|e| matches!(e.pkt, Cb::PlayerPosition { .. }));
        let order = [i_resp, i_diff, i_perm, i_cmds, i_pos];
        assert!(
            order.iter().all(Option::is_some) && order.windows(2).all(|w| w[0] < w[1]),
            "/{cmd}: Respawn → ChangeDifficulty → EntityEvent 28 → Commands → PlayerPosition, got {order:?}:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(
            positions(&ev),
            vec![Pos {
                pos: [0.5, 70.0, 0.5],
                yaw: 0.0,
                pitch: 0.0,
                rel: ROT
            }],
            "/{cmd}: PlayerPosition"
        );
        assert_eq!(
            a.st().dimension.as_deref(),
            Some(dim),
            "/{cmd}: client dimension"
        );
    }
    a.assert_healthy();
}

dual! {
    teleport_centering_relative_flags_rotation_wrap_and_bounds => tp_matrix();
    teleport_facing_position_entity_and_anchor => tp_facing();
    teleport_cross_dimension_packet_sequence => tp_cross_dimension();
}
