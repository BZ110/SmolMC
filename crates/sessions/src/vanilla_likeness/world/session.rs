use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{AutoReply, Client, Server, Spec, fmt_events};

const KEEP_ALIVE_TICKS: u64 = 15_000 / 50;
const TIMEOUT: &str = "disconnect.timeout";
const INVALID_MOVEMENT: &str = "multiplayer.disconnect.invalid_player_movement";

fn assert_disconnect(client: &Client, mark: usize, tick: u64, key: &str) {
    let events = client.events_since(mark);
    let reasons: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.pkt {
            Cb::Disconnect { reason } => Some((event.tick, reason.plain())),
            _ => None,
        })
        .collect();
    assert_eq!(
        reasons,
        [(tick, key.to_owned())],
        "Play disconnect:\n{}",
        fmt_events(&events)
    );
    let state = client.st();
    assert!(
        state.decode_errors.is_empty(),
        "decoder: {:?}",
        state.decode_errors
    );
    assert!(
        state.closed.is_some(),
        "connection must close after Disconnect"
    );
}

/// VANILLA: `server/network/ServerCommonPacketListenerImpl.java` constructor,
/// `keepConnectionAlive`, `handleKeepAlive`. Listener checks elapsed real time
/// each tick and sets the next period from the send time. A matching response
/// clears the pending bit without resetting the start of the period.
/// EXPECT: no challenge until 15,000 ms, then one every 15,000 ms even with a
/// delayed valid reply. At a fixed 50 ms/tick this is exactly 300 ticks.
/// DETECTS: early or repeated challenges, and rebasing cadence on the reply.
#[tokio::test(start_paused = true)]
async fn keep_alive_cadence_is_independent_of_reply_delay() {
    let server = Server::start(Spec::survival()).await;
    let client = server
        .join_with(
            "Clock",
            AutoReply {
                keep_alive: false,
                ..AutoReply::default()
            },
        )
        .await;
    let login = client
        .st()
        .events
        .iter()
        .find(|event| matches!(event.pkt, Cb::Login { .. }))
        .unwrap()
        .tick;
    let first = login + KEEP_ALIVE_TICKS;
    server.tick(first - server.now()).await;
    let challenges = || {
        client
            .events_since(0)
            .into_iter()
            .filter_map(|event| match event.pkt {
                Cb::KeepAlive { id } => Some((event.tick, id)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let observed = challenges();
    assert_eq!(
        observed.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(),
        [first],
        "Play challenge ticks/IDs: {observed:?}"
    );
    server.tick(7).await;
    client.send(out::keep_alive(observed[0].1));
    server.settle().await;
    server.tick(KEEP_ALIVE_TICKS - 7).await;
    let next = challenges();
    assert_eq!(
        next.iter().map(|(tick, _)| *tick).collect::<Vec<_>>(),
        [first, first + KEEP_ALIVE_TICKS],
        "Play challenge ticks/IDs: {next:?}"
    );
    assert_ne!(
        next[0].1, next[1].1,
        "challenge contains the current millisecond clock"
    );
    client.assert_healthy();
}

/// VANILLA: `server/network/ServerCommonPacketListenerImpl.java`
/// `handleKeepAlive` rejects replies if no challenge is pending or the ID
/// differs. `keepConnectionAlive` rejects a pending challenge at 15,000 ms.
/// EXPECT: a remote player gets the timeout translation key and a closed
/// connection, immediately on an unsolicited reply or on the next deadline.
/// DETECTS: ignored unsolicited replies, early timeouts and silent closes.
#[tokio::test(start_paused = true)]
async fn unsolicited_keep_alive_reply_disconnects_at_receipt() {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("Clock").await;
    let mark = client.mark();
    client.send(out::keep_alive(0));
    server.settle().await;
    assert_disconnect(&client, mark, server.now(), TIMEOUT);
}

/// See the `keepConnectionAlive` path above. No reply is sent at any time.
#[tokio::test(start_paused = true)]
async fn unanswered_keep_alive_times_out_after_second_period() {
    let server = Server::start(Spec::survival()).await;
    let client = server
        .join_with(
            "Clock",
            AutoReply {
                keep_alive: false,
                ..AutoReply::default()
            },
        )
        .await;
    let login = client
        .st()
        .events
        .iter()
        .find(|event| matches!(event.pkt, Cb::Login { .. }))
        .unwrap()
        .tick;
    let deadline = login + 2 * KEEP_ALIVE_TICKS;
    server.tick(deadline - server.now() - 1).await;
    client.assert_healthy();
    let mark = client.mark();
    server.tick(1).await;
    assert_disconnect(&client, mark, deadline, TIMEOUT);
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java`
/// `handleMovePlayer` checks `receivedPositionThisTick`; only
/// `handleClientTickEnd` clears it. A rotation-only packet does not set it.
/// EXPECT: two position reports in one client tick disconnect, while a
/// ClientTickEnd or a rotation-only first packet allows the next position.
/// DETECTS: treating elapsed server time or a rotation as a client boundary.
async fn movement_packet_pair(boundary: bool, rotation_only: bool) {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("Mover").await;
    let [x, y, z] = client.position();
    let mark = client.mark();
    let mut packets = vec![if rotation_only {
        out::move_rot(90.0, 0.0, true)
    } else {
        out::move_pos([x + 0.125, y, z], true)
    }];
    if boundary {
        packets.push(out::client_tick_end());
    }
    packets.push(out::move_pos([x + 0.25, y, z], true));
    client.send_all(packets);
    server.settle().await;
    if boundary || rotation_only {
        client.assert_healthy();
        let events = client.events_since(mark);
        assert!(
            !events
                .iter()
                .any(|event| matches!(event.pkt, Cb::PlayerPosition { .. })),
            "legal sub-block movement was corrected:\n{}",
            fmt_events(&events)
        );
    } else {
        assert_disconnect(&client, mark, server.now(), INVALID_MOVEMENT);
    }
}

#[tokio::test(start_paused = true)]
async fn duplicate_position_without_client_tick_end_disconnects() {
    movement_packet_pair(false, false).await;
}

#[tokio::test(start_paused = true)]
async fn client_tick_end_allows_next_position() {
    movement_packet_pair(true, false).await;
}

#[tokio::test(start_paused = true)]
async fn rotation_does_not_consume_position_budget() {
    movement_packet_pair(false, true).await;
}

/// VANILLA: `ServerGamePacketListenerImpl.handleMovePlayer` calls
/// `containsInvalidValues` before the loaded check. The function rejects NaN
/// position coordinates and non-finite yaw/pitch.
/// EXPECT: immediate Play disconnect with the movement translation key.
/// DETECTS: rejected values passed to movement or use of an unrelated reason.
async fn invalid_move_disconnects(packet: Vec<u8>) {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("Mover").await;
    let mark = client.mark();
    client.send(packet);
    server.settle().await;
    assert_disconnect(&client, mark, server.now(), INVALID_MOVEMENT);
}

#[tokio::test(start_paused = true)]
async fn nan_position_disconnects() {
    invalid_move_disconnects(out::move_pos([f64::NAN, 64.0, 0.5], true)).await;
}

#[tokio::test(start_paused = true)]
async fn infinite_yaw_disconnects() {
    invalid_move_disconnects(out::move_rot(f32::INFINITY, 0.0, true)).await;
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlayerPositionChange` checks
/// `movedDist - expectedDist > metersPerTick * deltaPackets`. For the first
/// move of a tick, on ground and at rest, this is squared displacement >100.
/// EXPECT: ten clear horizontal blocks are accepted, but the next larger
/// representable destination is corrected to the original position.
/// DETECTS: >= vs >, missing speed correction, or rejecting both movements.
async fn one_movement_near_speed_limit(beyond: bool) {
    let server = Server::start(Spec::survival()).await;
    let watcher = server.join("Watcher").await;
    let mover = server.join("Mover").await;
    let id = mover.entity();
    server
        .until(&watcher, 10, "mover's tracked spawn", |state| {
            state.entities.contains_key(&id)
        })
        .await;
    server.tick(2).await;
    let origin = mover.position();
    let bound_x = origin[0] + 10.0;
    let destination = [
        if beyond { bound_x.next_up() } else { bound_x },
        origin[1],
        origin[2],
    ];
    let mark = mover.mark();
    mover.send_all(vec![
        out::move_pos(destination, true),
        out::client_tick_end(),
    ]);
    server.settle().await;
    server.tick(3).await;
    let events = mover.events_since(mark);
    let corrections: Vec<_> = events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::PlayerPosition { pos, relatives, .. } => Some((pos, relatives)),
            _ => None,
        })
        .collect();
    let observed = watcher
        .st()
        .entities
        .get(&id)
        .expect("mover still tracked")
        .pos;
    if beyond {
        assert_eq!(
            corrections,
            [(origin, 0)],
            "speed correction:\n{}",
            fmt_events(&events)
        );
        assert_eq!(
            observed, origin,
            "a rejected move must not leak to observers"
        );
    } else {
        assert!(
            corrections.is_empty(),
            "exact legal speed boundary:\n{}",
            fmt_events(&events)
        );
        assert_eq!(observed, destination, "accepted movement as seen by peer");
    }
    mover.assert_healthy();
    watcher.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn movement_accepts_exact_squared_speed_boundary() {
    one_movement_near_speed_limit(false).await;
}

#[tokio::test(start_paused = true)]
async fn movement_corrects_one_float_above_speed_boundary() {
    one_movement_near_speed_limit(true).await;
}

/// VANILLA: `ServerGamePacketListenerImpl.handleChatCommand` calls
/// `tryHandleChat`, whose first step rejects disallowed characters.
/// `StringUtil.isAllowedChatCharacter` excludes section sign, ASCII DEL and
/// characters below U+0020. A section sign is valid UTF-8 on the wire.
/// EXPECT: illegal-characters disconnect before attempting command parsing.
/// DETECTS: accepting the formatting marker or only rejecting it at parse.
#[tokio::test(start_paused = true)]
async fn command_with_section_sign_disconnects_before_dispatch() {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("Caller").await;
    let mark = client.mark();
    client.send(out::chat_command("li\u{00a7}st"));
    server.settle().await;
    assert_disconnect(
        &client,
        mark,
        server.now(),
        "multiplayer.disconnect.illegal_characters",
    );
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java` `handleMovePlayer`
/// invokes `updateAwaitingTeleport` after the load gate. It resends only if
/// `tickCount - awaitingTeleportTime > 20`. `teleport` increments the ID.
/// EXPECT: a position report at age 20 leaves the first teleport pending.
/// The report at age 21 resends to the same absolute coordinates with a new ID.
/// DETECTS: off-by-one timeout, reuse of the old ID, and acceptance of movement
/// while an earlier teleport still awaits a matching acknowledgment.
#[tokio::test(start_paused = true)]
async fn unconfirmed_teleport_resends_on_movement_after_tick_twenty() {
    let server = Server::start(Spec::survival()).await;
    let client = server
        .connect(
            "Mover",
            AutoReply {
                teleport: false,
                ..AutoReply::default()
            },
        )
        .await;
    server
        .until(&client, 10, "initial pending teleport", |state| {
            state.pending_teleport.is_some()
        })
        .await;
    let initial = client
        .events_since(0)
        .into_iter()
        .find(|event| matches!(event.pkt, Cb::PlayerPosition { .. }))
        .unwrap();
    let Cb::PlayerPosition { teleport, pos, .. } = initial.pkt else {
        unreachable!()
    };
    client.send(out::player_loaded());
    server.settle().await;
    server.tick(initial.tick + 20 - server.now()).await;
    let mark = client.mark();
    client.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
    server.settle().await;
    assert_eq!(
        client.st().pending_teleport,
        Some(teleport),
        "teleport ID at age 20"
    );
    server.tick(1).await;
    client.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
    server.settle().await;
    let events = client.events_since(mark);
    let resent: Vec<_> = events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::PlayerPosition {
                teleport,
                pos,
                relatives,
                ..
            } => Some((event.tick, teleport, pos, relatives)),
            _ => None,
        })
        .collect();
    assert_eq!(
        resent,
        [(initial.tick + 21, teleport + 1, pos, 0)],
        "absolute teleport resends:\n{}",
        fmt_events(&events)
    );
    client.assert_healthy();
}

/// VANILLA: `server/MinecraftServer.java` `tickChildren` calls
/// `forceGameTimeSynchronization` every 20 ticks, with an empty clock map.
/// EXPECT: three consecutive periodic packets 20 ticks apart, with game time
/// also increasing by 20. The full clock state in the join stream is distinct.
/// DETECTS: one-shot join-only time, incorrect cadence or frozen game time.
#[tokio::test(start_paused = true)]
async fn periodic_game_time_updates_have_empty_clock_map() {
    let server = Server::start(Spec::survival()).await;
    let client = server.join("Clock").await;
    let mark = client.mark();
    server.tick(60).await;
    let events = client.events_since(mark);
    let times: Vec<_> = events
        .iter()
        .filter_map(|event| match &event.pkt {
            Cb::SetTime { game_time, clocks } if clocks.is_empty() => {
                Some((event.tick, *game_time))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        times.len(),
        3,
        "periodic sparse clock updates:\n{}",
        fmt_events(&events)
    );
    for pair in times.windows(2) {
        assert_eq!(
            (pair[1].0 - pair[0].0, pair[1].1 - pair[0].1),
            (20, 20),
            "periodic game times: {times:?}"
        );
    }
    client.assert_healthy();
}
