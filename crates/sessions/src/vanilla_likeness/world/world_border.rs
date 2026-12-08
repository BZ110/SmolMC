//! WorldBorder wire protocol, commands, movement/interaction bounds, and
//! `minecraft:outside_border` damage parity.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/level/border/WorldBorder.java`: `MAX_SIZE = 5.9999968E7D`,
//!   `MAX_CENTER_COORDINATE = 2.9999984E7D`, `Settings.DEFAULT` (`center=(0,0)`,
//!   `damagePerBlock=0.2`, `safeZone=5.0`, `warningBlocks=5`, `warningTime=300`,
//!   `size=5.9999968E7`, `lerpTime=0`, `lerpTarget=0.0`), `isWithinBounds`,
//!   `clampToBounds` / `clampVec3ToBound`, `getDistanceToBorder`, `MovingBorderExtent`.
//! - `world/level/border/BorderChangeListener.java` + `server/players/PlayerList.java`
//!   (`addWorldborderListener`, `sendLevelInfo`): `ClientboundInitializeBorderPacket`
//!   on join and `SetBorderSize` / `SetBorderLerpSize` / `SetBorderCenter` /
//!   `SetBorderWarningDelay` / `SetBorderWarningDistance` broadcasts on mutation.
//! - `server/commands/WorldBorderCommand.java`: `LEVEL_GAMEMASTERS` root permission,
//!   `/worldborder get|set|add|center|damage|warning`.
//! - `server/level/ServerLevel.java` (`mayInteract`, `getWorldBorder`),
//!   `server/level/ServerPlayerGameMode.java` (`handleBlockBreakAction`),
//!   `server/network/ServerGamePacketListenerImpl.java` (`handleUseItemOn`,
//!   `handlePlayerPositionChange`), `world/entity/LivingEntity.java` (`baseTick`).
//! - `data/minecraft/damage_type/outside_border.json` and
//!   `data/minecraft/tags/damage_type/{bypasses_armor,no_knockback,bypasses_invulnerability}.json`.

use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

#[derive(Debug, Clone, PartialEq)]
struct InitBorder {
    center_x: f64,
    center_z: f64,
    old_size: f64,
    new_size: f64,
    lerp_time: i64,
    abs_max_size: i32,
    warning_blocks: i32,
    warning_time: i32,
}

fn decode_init_border(raw: &[u8]) -> InitBorder {
    let mut r = Rd::new(raw);
    let pkt = InitBorder {
        center_x: r.f64().expect("center_x"),
        center_z: r.f64().expect("center_z"),
        old_size: r.f64().expect("old_size"),
        new_size: r.f64().expect("new_size"),
        lerp_time: r.varlong().expect("lerp_time"),
        abs_max_size: r.varint().expect("abs_max_size"),
        warning_blocks: r.varint().expect("warning_blocks"),
        warning_time: r.varint().expect("warning_time"),
    };
    r.finish()
        .expect("ClientboundInitializeBorderPacket trailing bytes");
    pkt
}

fn decode_border_center(raw: &[u8]) -> (f64, f64) {
    let mut r = Rd::new(raw);
    let x = r.f64().expect("center_x");
    let z = r.f64().expect("center_z");
    r.finish()
        .expect("ClientboundSetBorderCenterPacket trailing bytes");
    (x, z)
}

fn decode_border_size(raw: &[u8]) -> f64 {
    let mut r = Rd::new(raw);
    let size = r.f64().expect("size");
    r.finish()
        .expect("ClientboundSetBorderSizePacket trailing bytes");
    size
}

fn decode_border_lerp_size(raw: &[u8]) -> (f64, f64, i64) {
    let mut r = Rd::new(raw);
    let old_size = r.f64().expect("old_size");
    let new_size = r.f64().expect("new_size");
    let lerp_time = r.varlong().expect("lerp_time");
    r.finish()
        .expect("ClientboundSetBorderLerpSizePacket trailing bytes");
    (old_size, new_size, lerp_time)
}

fn decode_border_varint(raw: &[u8]) -> i32 {
    let mut r = Rd::new(raw);
    let v = r.varint().expect("varint");
    r.finish().expect("border warning packet trailing bytes");
    v
}

fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

async fn walk_to_x(s: &Server, c: &Client, target_x: f64) {
    let mut pos = c.position();
    while (pos[0] - target_x).abs() > 1e-6 {
        let step = (target_x - pos[0]).clamp(-2.0, 2.0);
        pos[0] += step;
        send_move(c, pos, true);
        s.tick(1).await;
    }
}

fn system_chats(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => Some(text.plain()),
            _ => None,
        })
        .collect()
}

fn damage_type_names(c: &Client, ev: &[Event], victim: i32) -> Vec<String> {
    let table = c
        .st()
        .registries
        .get("minecraft:damage_type")
        .cloned()
        .unwrap_or_default();
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::DamageEvent {
                id, source_type, ..
            } if id == victim => Some(
                table
                    .get(source_type as usize)
                    .cloned()
                    .unwrap_or_else(|| format!("<unknown:{source_type}>")),
            ),
            _ => None,
        })
        .collect()
}

/// VANILLA: `PlayerList.sendLevelInfo` (`PlayerList.java:713-715`) sends
/// `ClientboundInitializeBorderPacket(worldBorder)` on Play join, initialized by
/// `ServerLevel.getWorldBorder()` (`ServerLevel.java:1501-1505`) via
/// `WorldBorder.applyInitialSettings` from `WorldBorder.Settings.DEFAULT`
/// (`WorldBorder.java:343`: center `(0, 0)`, size `5.9999968E7`,
/// `warningBlocks=5`, `warningTime=300` ticks = 15 s, `absoluteMaxSize=29999984`).
/// EXPECT: join delivers exactly one `InitializeBorder` with vanilla defaults.
/// DETECTS: missing, duplicate, or malformed `InitializeBorder` on join.
#[tokio::test(start_paused = true)]
async fn join_delivers_exactly_one_default_initialize_border() {
    let s = Server::start(Spec::survival()).await;
    let c = s.join("BorderJoiner").await;

    let ev = c.events_since(0);
    let init_pkts: Vec<InitBorder> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Other { id, .. } if id == cb::INITIALIZE_BORDER => Some(decode_init_border(&e.raw)),
            _ => None,
        })
        .collect();
    assert_eq!(
        init_pkts.len(),
        1,
        "join must send exactly one ClientboundInitializeBorderPacket:\n{}",
        fmt_events(&ev)
    );
    let init = &init_pkts[0];
    assert_eq!(init.center_x, 0.0);
    assert_eq!(init.center_z, 0.0);
    assert_eq!(init.old_size, 5.9999968E7);
    assert_eq!(init.new_size, 5.9999968E7);
    assert_eq!(init.lerp_time, 0);
    assert_eq!(init.abs_max_size, 29_999_984);
    assert_eq!(init.warning_blocks, 5);
    assert_eq!(init.warning_time, 300);
    c.assert_healthy();
}

/// VANILLA: `WorldBorderCommand.getSize` (`WorldBorderCommand.java:116-123`)
/// sends `commands.worldborder.get[59999968]` with `broadcastToAdmins=false`.
/// EXPECT: a Game Master querying the default border sees its size privately.
/// DETECTS: incorrect default size in command feedback or a broadcast to peers.
#[tokio::test(start_paused = true)]
async fn worldborder_get_reports_default_size_only_to_caller() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("BorderOp").await;
    let peer = s.join("Peer").await;
    s.grant_operator(&op).await;
    let m_op = op.mark();
    let m_peer = peer.mark();
    op.send(out::chat_command("worldborder get"));
    s.settle().await;
    s.tick(2).await;

    let op_msgs = system_chats(&op.events_since(m_op));
    assert!(
        op_msgs
            .iter()
            .any(|m| m == "commands.worldborder.get[59999968]"),
        "expected commands.worldborder.get[59999968], got {op_msgs:?}"
    );
    let peer_msgs = system_chats(&peer.events_since(m_peer));
    assert!(
        !peer_msgs
            .iter()
            .any(|m| m.starts_with("commands.worldborder.get[")),
        "/worldborder get must not broadcast to peer: {peer_msgs:?}"
    );
    op.assert_healthy();
    peer.assert_healthy();
}

/// VANILLA: `WorldBorderCommand.register` (`WorldBorderCommand.java:37`) gates
/// `/worldborder` behind `Commands.LEVEL_GAMEMASTERS` (level 2). Non-operators
/// receive `command.unknown.command` and trigger zero `BorderChangeListener` packets.
/// EXPECT: non-op `/worldborder set 20` and `/worldborder center 10 10` both
///   reply `command.unknown.command` and emit no border packets.
/// DETECTS: privilege escalation allowing non-operators to shrink/move border.
#[tokio::test(start_paused = true)]
async fn worldborder_command_requires_gamemaster_permission() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Plain").await;

    for cmd in ["worldborder set 20", "worldborder center 10 10"] {
        let mark = a.mark();
        a.send(out::chat_command(cmd));
        s.settle().await;
        s.tick(2).await;
        let ev = a.events_since(mark);
        let chats = system_chats(&ev);
        assert!(
            chats.iter().any(|c| c == "command.unknown.command"),
            "non-op `/{cmd}` must return command.unknown.command, got {chats:?}"
        );
        assert!(
            !ev.iter().any(|e| matches!(
                e.pkt,
                Cb::Other { id, .. }
                    if id == cb::SET_BORDER_SIZE
                        || id == cb::SET_BORDER_CENTER
                        || id == cb::SET_BORDER_LERP_SIZE
            )),
            "rejected `/{cmd}` must not emit border packets:\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `WorldBorderCommand.setCenter` -> `WorldBorder.setCenter(x, z)` ->
/// `BorderChangeListener.onSetCenter` (`PlayerList.java:259`) broadcasts
/// `ClientboundSetBorderCenterPacket`; `WorldBorderCommand.setSize` (ticks = 0)
/// -> `WorldBorder.setSize(d)` -> `BorderChangeListener.onSetSize` broadcasts
/// `ClientboundSetBorderSizePacket`.
/// `Vec2Argument.java:31-33,45-57` and `WorldCoordinate.java:32-33` add
/// 0.5 to each absolute coordinate written without a decimal point.
/// EXPECT: integer and decimal center inputs broadcast `(10.5, -11.5)`
///   and `(10.0, -12.0)` respectively, then setting 40 broadcasts size 40 to
///   all online players and `/worldborder get` reports `40`.
/// DETECTS: missing border broadcasts, swapped X/Z fields, or stale border size.
#[tokio::test(start_paused = true)]
async fn worldborder_center_and_set_immediate_broadcast_border_packets() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("BorderOp").await;
    let watcher = s.join("Watcher").await;
    s.grant_operator(&op).await;

    let m_op = op.mark();
    let m_w = watcher.mark();
    op.send(out::chat_command("worldborder center 10 -12"));
    s.settle().await;
    op.send(out::chat_command("worldborder center 10.0 -12.0"));
    s.settle().await;
    op.send(out::chat_command("worldborder set 40"));
    s.settle().await;
    s.tick(2).await;

    for (who, ev) in [
        ("op", op.events_since(m_op)),
        ("watcher", watcher.events_since(m_w)),
    ] {
        let centers: Vec<(f64, f64)> = ev
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::Other { id, .. } if id == cb::SET_BORDER_CENTER => {
                    Some(decode_border_center(&e.raw))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            centers,
            vec![(10.5, -11.5), (10.0, -12.0)],
            "{who} must receive both centered integer and literal decimal coordinates:\n{}",
            fmt_events(&ev)
        );
        let sizes: Vec<f64> = ev
            .iter()
            .filter_map(|e| match e.pkt {
                Cb::Other { id, .. } if id == cb::SET_BORDER_SIZE => {
                    Some(decode_border_size(&e.raw))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            sizes,
            vec![40.0],
            "{who} must receive SetBorderSize(40.0):\n{}",
            fmt_events(&ev)
        );
    }

    let m_get = op.mark();
    op.send(out::chat_command("worldborder get"));
    s.settle().await;
    s.tick(1).await;
    let msgs = system_chats(&op.events_since(m_get));
    assert!(
        msgs.iter().any(|m| m == "commands.worldborder.get[40]"),
        "expected size 40 after set, got {msgs:?}"
    );
    op.assert_healthy();
    watcher.assert_healthy();
}

/// VANILLA: `WorldBorderCommand.setSize` with `ticks > 0` calls
/// `WorldBorder.lerpSizeBetween(from, to, ticks, gameTime)` ->
/// `BorderChangeListener.onLerpSize` sends `ClientboundSetBorderLerpSizePacket`;
/// `ServerLevel.tick()` ticks `WorldBorder.tick()` -> `MovingBorderExtent.update()`
/// (`WorldBorder.java:527-566`), interpolating size linearly across `ticks` ticks.
/// EXPECT: from size `40.0`, `/worldborder set 20 20` emits
///   `SetBorderLerpSize(40.0, 20.0, 20)`, `/worldborder get` reports `30` after
///   10 ticks and `20` after 20 ticks, and a late joiner receives static `20.0`.
/// DETECTS: instant border resize ignoring lerp time, wrong packet fields, or
///   `WorldBorder.tick` not advancing `MovingBorderExtent`.
#[tokio::test(start_paused = true)]
async fn worldborder_set_with_time_lerps_size_over_ticks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("BorderOp").await;
    s.grant_operator(&op).await;

    s.command_feedback(
        &op,
        "worldborder set 40",
        "commands.worldborder.set.immediate[",
        5,
    )
    .await;
    s.tick(1).await;

    let mark = op.mark();
    op.send(out::chat_command("worldborder set 20 20"));
    s.settle().await;

    let ev = op.events_since(mark);
    let lerps: Vec<(f64, f64, i64)> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Other { id, .. } if id == cb::SET_BORDER_LERP_SIZE => {
                Some(decode_border_lerp_size(&e.raw))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        lerps,
        vec![(40.0, 20.0, 20)],
        "expected SetBorderLerpSize(40.0, 20.0, 20):\n{}",
        fmt_events(&ev)
    );

    s.tick(10).await;
    let m_mid = op.mark();
    op.send(out::chat_command("worldborder get"));
    s.settle().await;
    let mid_msgs = system_chats(&op.events_since(m_mid));
    assert!(
        mid_msgs.iter().any(|m| m == "commands.worldborder.get[30]"),
        "expected midpoint size 30 after 10/20 ticks, got {mid_msgs:?}"
    );

    s.tick(10).await;
    let m_end = op.mark();
    op.send(out::chat_command("worldborder get"));
    s.settle().await;
    let end_msgs = system_chats(&op.events_since(m_end));
    assert!(
        end_msgs.iter().any(|m| m == "commands.worldborder.get[20]"),
        "expected final size 20 after 20 ticks, got {end_msgs:?}"
    );

    let late = s.join("Late").await;
    let init = late
        .events_since(0)
        .into_iter()
        .find_map(|e| match e.pkt {
            Cb::Other { id, .. } if id == cb::INITIALIZE_BORDER => Some(decode_init_border(&e.raw)),
            _ => None,
        })
        .expect("late joiner InitializeBorder");
    assert_eq!(
        (init.old_size, init.new_size, init.lerp_time),
        (20.0, 20.0, 0)
    );
    op.assert_healthy();
    late.assert_healthy();
}

/// VANILLA: `WorldBorderCommand.setWarningDistance` / `setWarningTime` trigger
/// `BorderChangeListener.onSetWarningBlocks` (`ClientboundSetBorderWarningDistancePacket`)
/// and `onSetWarningTime` (`ClientboundSetBorderWarningDelayPacket`), and
/// `PlayerList.sendLevelInfo` sends updated values to subsequent joiners.
/// EXPECT: `/worldborder warning distance 12` emits `SetBorderWarningDistance(12)`,
///   `/worldborder warning time 100` emits `SetBorderWarningDelay(100)`, and a
///   new joiner receives `warning_blocks=12, warning_time=100` in `InitializeBorder`.
/// DETECTS: missing warning packet broadcasts or wrong warning time units.
#[tokio::test(start_paused = true)]
async fn worldborder_warning_commands_broadcast_delay_and_distance_packets() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let op = s.join("WarnOp").await;
    s.grant_operator(&op).await;

    let mark = op.mark();
    op.send(out::chat_command("worldborder warning distance 12"));
    op.send(out::chat_command("worldborder warning time 100"));
    s.settle().await;
    s.tick(2).await;

    let ev = op.events_since(mark);
    let dists: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Other { id, .. } if id == cb::SET_BORDER_WARNING_DISTANCE => {
                Some(decode_border_varint(&e.raw))
            }
            _ => None,
        })
        .collect();
    let delays: Vec<i32> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::Other { id, .. } if id == cb::SET_BORDER_WARNING_DELAY => {
                Some(decode_border_varint(&e.raw))
            }
            _ => None,
        })
        .collect();
    assert_eq!(dists, vec![12], "expected warning distance 12");
    assert_eq!(delays, vec![100], "expected warning delay 100 ticks");

    let joiner = s.join("Joiner").await;
    let init = joiner
        .events_since(0)
        .into_iter()
        .find_map(|e| match e.pkt {
            Cb::Other { id, .. } if id == cb::INITIALIZE_BORDER => Some(decode_init_border(&e.raw)),
            _ => None,
        })
        .expect("joiner InitializeBorder");
    assert_eq!(init.warning_blocks, 12);
    assert_eq!(init.warning_time, 100);
    op.assert_healthy();
    joiner.assert_healthy();
}

/// VANILLA: `WorldBorder.getCollisionShape()` (`WorldBorder.java:419`) +
/// `Entity.collectAllColliders` (`Entity.java:1312-1317`) +
/// `ServerGamePacketListenerImpl.handlePlayerPositionChange` (`line 1340`)
/// blocks players inside the border from crossing outside `[minX, maxX] x [minZ, maxZ]`,
/// correcting out-of-bounds moves via `ClientboundPlayerPositionPacket`.
/// EXPECT: with border center `(0, 0)` size `10` (`maxX = 5.0`), a
///   move from `x = 4.5` to `x = 5.5` is corrected to the prior position
///   and the observer continues to see the player at `x = 4.5`.
/// DETECTS: players walking freely outside the world border wall.
#[tokio::test(start_paused = true)]
async fn worldborder_clamps_player_movement_at_boundary() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Walker").await;
    let peer = s.join("Watcher").await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "worldborder set 10",
        "commands.worldborder.set.immediate[",
        5,
    )
    .await;

    walk_to_x(&s, &a, 4.5).await;
    let walker_id = a.entity();
    s.until(&peer, 6, "peer sees Walker just inside the wall", |st| {
        st.entities
            .get(&walker_id)
            .is_some_and(|e| (e.pos[0] - 4.5).abs() < 1e-3)
    })
    .await;

    let mark = a.mark();
    let mut target = a.position();
    target[0] = 5.5;
    send_move(&a, target, true);
    s.settle().await;
    s.tick(2).await;

    let events = a.events_since(mark);
    assert!(
        events
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. })),
        "server must correct a move crossing +X=5.0:\n{}",
        fmt_events(&events)
    );
    assert!(
        (a.position()[0] - 4.5).abs() < 1e-3,
        "correction must return Walker to x=4.5"
    );
    let peer_x = peer.st().entities.get(&walker_id).map(|e| e.pos[0]);
    assert!(
        peer_x.is_some_and(|x| (x - 4.5).abs() < 1e-3),
        "peer saw Walker at x={peer_x:?}"
    );
    a.assert_healthy();
    peer.assert_healthy();
}

/// VANILLA: `ServerLevel.mayInteract` (`ServerLevel.java:926`) checks
/// `this.getWorldBorder().isWithinBounds(pos)`, where `WorldBorder.isWithinBounds`
/// (`WorldBorder.java:80-82`) requires `x >= minX && x < maxX && z >= minZ && z < maxZ`.
/// `ServerPlayerGameMode.handleBlockBreakAction` (`line 196`) and
/// `ServerGamePacketListenerImpl.handleUseItemOn` (`line 1588`) reject outside-border
/// break/place attempts and resync with `ClientboundBlockUpdatePacket`.
/// EXPECT: with border `(0, 0)` size `6` (`[-3.0, +3.0)`), player at `[1.5, 64.0, 0.5]`
///   cannot break `stone` at `[3, 64, 0]` (`x=3 == maxX`) or place `cobblestone`
///   onto `[4, 63, 0]` (stack preserved), while breaking `[2, 64, 0]` (`x=2`) succeeds.
/// DETECTS: missing `WorldBorder.isWithinBounds` check on break/place or off-by-one `< maxX`.
#[tokio::test(start_paused = true)]
async fn worldborder_rejects_block_break_and_placement_outside_bounds() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Builder").await;
    s.grant_operator(&a).await;
    s.fixture_block([3, 64, 0], "stone", &[]).await;
    s.fixture_block([2, 64, 0], "stone", &[]).await;
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1), (37, "cobblestone", 5)])
        .await;
    s.command_feedback(
        &a,
        "worldborder set 6",
        "commands.worldborder.set.immediate[",
        5,
    )
    .await;
    walk_to_x(&s, &a, 1.5).await;

    // 1. Reject breaking [3, 64, 0] (outside: x=3 is not < maxX=3.0).
    let stone = vanilla::default_state("stone");
    let m1 = a.mark();
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [3, 64, 0],
        4,
        1,
    ));
    s.tick(6).await;
    a.send(out::player_action(
        out::STOP_DESTROY_BLOCK,
        [3, 64, 0],
        4,
        2,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        a.st().block([3, 64, 0]),
        Some(stone),
        "outside-border stone must stay intact"
    );
    assert!(
        a.events_since(m1)
            .iter()
            .any(|e| matches!(e.pkt, Cb::BlockUpdate { pos: [3, 64, 0], state } if state == stone)),
        "expected BlockUpdate resync for outside-border break"
    );

    // 2. Reject placing cobblestone on [4, 63, 0] (outside border, [4, 64, 0] is air).
    a.send(out::set_carried_item(1));
    s.settle().await;
    a.send(out::use_item_on(
        0,
        [4, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        3,
    ));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        a.st().block([4, 64, 0]),
        Some(0),
        "outside-border placement must fail"
    );
    let slot37 = a.st().inventory[37].clone();
    assert_eq!(
        (slot37.name(), slot37.count),
        ("cobblestone", 5),
        "stack count must stay 5"
    );

    // 3. Inside-border [2, 64, 0] (x=2 < maxX=3.0) CAN be broken.
    a.send(out::set_carried_item(0));
    s.settle().await;
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        4,
    ));
    s.tick(6).await;
    a.send(out::player_action(
        out::STOP_DESTROY_BLOCK,
        [2, 64, 0],
        4,
        5,
    ));
    s.settle().await;
    s.until(&a, 8, "inside-border stone broken", |st| {
        st.block([2, 64, 0]) == Some(0)
    })
    .await;
    a.assert_healthy();
}

/// VANILLA: `LivingEntity.baseTick` (`LivingEntity.java:426-435`):
/// `dist = worldBorder.getDistanceToBorder(this) + worldBorder.getSafeZone()`.
/// Damage applies only when `dist < 0.0` (i.e. distance outside > `safeZone`).
/// EXPECT: standing at `x = 7.5` after setting border size `10` (`maxX = 5.0`,
///   outside distance `2.5 <= default safeZone 5.0`) deals 0 damage over 30 ticks.
/// DETECTS: missing `damageSafeZone` buffer or dealing damage right at border edge.
#[tokio::test(start_paused = true)]
async fn outside_border_safe_zone_prevents_damage_within_buffer() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Buffered").await;
    s.grant_operator(&a).await;
    walk_to_x(&s, &a, 7.5).await;

    let mark = a.mark();
    s.command_feedback(
        &a,
        "worldborder set 10",
        "commands.worldborder.set.immediate[",
        5,
    )
    .await;
    s.tick(30).await;

    assert_eq!(
        a.st().health.map(|h| h.0),
        Some(20.0),
        "player within 5-block safeZone must take 0 border damage"
    );
    assert!(
        damage_type_names(&a, &a.events_since(mark), a.entity()).is_empty(),
        "no DamageEvent expected inside safeZone"
    );
    a.assert_healthy();
}

/// VANILLA: `LivingEntity.baseTick` (`LivingEntity.java:427-434`):
/// when `dist = getDistanceToBorder(this) + getSafeZone() < 0.0` and
/// `damagePerBlock > 0.0`, deals `(float) Math.max(1, Mth.floor(-dist * damagePerBlock))`
/// of `DamageTypes.OUTSIDE_BORDER` (`minecraft:outside_border`), gated by
/// `LivingEntity.hurtServer` invulnerability cooldown (`20` ticks).
/// EXPECT: with border size `10` (`maxX=5.0`), `damage buffer 2.0`,
///   `damage amount 2.0`, player at `x = 10.5` (`-dist = 5.5 - 2.0 = 3.5`)
///   takes `floor(3.5 * 2.0) = 7.0` damage (`health == 13.0`) with
///   `DamageEvent` source type `minecraft:outside_border`.
/// DETECTS: wrong damage formula, wrong damage type, or ignored `/worldborder damage`.
#[tokio::test(start_paused = true)]
async fn outside_border_damage_scales_with_distance_and_damage_per_block() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Outcast").await;
    s.grant_operator(&a).await;
    walk_to_x(&s, &a, 10.5).await;

    s.command_feedback(
        &a,
        "worldborder damage buffer 2.0",
        "commands.worldborder.damage.buffer.success[",
        5,
    )
    .await;
    s.command_feedback(
        &a,
        "worldborder damage amount 2.0",
        "commands.worldborder.damage.amount.success[",
        5,
    )
    .await;
    let mark = a.mark();
    s.command_feedback(
        &a,
        "worldborder set 10",
        "commands.worldborder.set.immediate[",
        5,
    )
    .await;
    s.tick(2).await;

    let hp = a.st().health.map(|h| h.0).expect("health");
    assert!(
        (hp - 13.0).abs() < 1e-4,
        "expected health 13.0 (20.0 - floor(3.5 * 2.0)), got {hp}"
    );
    let types = damage_type_names(&a, &a.events_since(mark), a.entity());
    assert!(
        types.iter().any(|t| t == "minecraft:outside_border"),
        "expected minecraft:outside_border DamageEvent, got {types:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `data/minecraft/tags/damage_type/bypasses_armor.json` includes
/// `"minecraft:outside_border"`, while `bypasses_invulnerability.json` does NOT
/// (`Player.isInvulnerableTo`, `LivingEntity.getDamageAfterArmorAbsorb`).
/// EXPECT: wearing full diamond armor (`slots 5..=8`) outside the border still
///   takes the full unreduced `7.0` damage (`health == 13.0`), and switching to
///   Creative (`game_mode=1`) prevents further border damage over 25 ticks.
/// DETECTS: armor absorbing `outside_border` damage or Creative dying to border.
#[tokio::test(start_paused = true)]
async fn outside_border_damage_bypasses_armor_and_respects_creative_invulnerability() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Armored").await;
    s.grant_operator(&a).await;
    s.fixture_inventory(
        &a,
        &[
            (5, "diamond_helmet", 1),
            (6, "diamond_chestplate", 1),
            (7, "diamond_leggings", 1),
            (8, "diamond_boots", 1),
        ],
    )
    .await;
    walk_to_x(&s, &a, 10.5).await;

    s.command_feedback(
        &a,
        "worldborder damage buffer 2.0",
        "commands.worldborder.damage.buffer.success[",
        5,
    )
    .await;
    s.command_feedback(
        &a,
        "worldborder damage amount 2.0",
        "commands.worldborder.damage.amount.success[",
        5,
    )
    .await;
    s.command_feedback(
        &a,
        "worldborder set 10",
        "commands.worldborder.set.immediate[",
        5,
    )
    .await;
    s.tick(2).await;

    let hp_armored = a.st().health.map(|h| h.0).expect("health");
    assert!(
        (hp_armored - 13.0).abs() < 1e-4,
        "outside_border must bypass full diamond armor (expected 13.0, got {hp_armored})"
    );

    s.fixture_game_mode(&a, 1).await;
    s.tick(25).await;
    let hp_creative = a.st().health.map(|h| h.0).expect("health");
    assert!(
        (hp_creative - 13.0).abs() < 1e-4,
        "Creative mode must be invulnerable to outside_border (expected 13.0, got {hp_creative})"
    );
    a.assert_healthy();
}
