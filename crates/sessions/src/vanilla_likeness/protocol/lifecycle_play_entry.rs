//! Play-state entry + connection-level fault parity (EXPAND slice).
//!
//! Source map (all re-verified against `unz/`, MC 26.3 / protocol 777):
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   - `handleAcceptTeleportPacket` (557-576): id gate (560), invalid-value
//!     / no-pending disconnect (561-564), success snap + reported pose
//!     (566-573).
//!   - `containsInvalidValues` (445-447): NaN x/y/z; non-finite yRot/xRot
//!     (Guava `Floats.isFinite`, import line 4).
//!   - `teleport` (1445-1455): `++awaitingTeleport`,
//!     `ClientboundPlayerPositionPacket`.
//!   - `tickPlayer` (327-345) + `getMaximumFlyingTicks` (374-384): floating
//!     kick `++aboveGroundTickCount > ceil(80 * max(0.08/gravity, 1))`.
//!   - floating flag assignment (1348) and `handleMovePlayer` (1222-1253),
//!     `handleClientTickEnd` (2510-2518).
//! - `server/MinecraftServer.java` `processPacketsAndTick` (1095-1108):
//!   queued serverbound packets are processed BEFORE the tick;
//!   `network/Connection.java` `tick` (385-391): flushQueue → listener tick.
//! - `network/Connection.java` `channelInactive` (106-108),
//!   `exceptionCaught` (110-153), `channelRead0` catches (155-179).
//! - `network/codec/IdDispatchCodec.java:43` (unknown packet id →
//!   `DecoderException`, not a `SkipPacketException`),
//!   `network/PacketDecoder.java` (24-34: non-Skip decode errors rethrown).
//! - `world/entity/LivingEntity.java` `getDefaultGravity` (2552) →
//!   `world/entity/ai/attributes/Attributes.java:29` GRAVITY default 0.08.
//!
//! Track B (harness `Server`/`Client`, synthetic authenticated transport).
//! Status: Awaiting validation (author-created; no independent review yet).
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{AutoReply, Client, Event, Server, Spec, fmt_events};

/// Join a client that answers teleports manually
/// (`AutoReply.teleport = false`). `Server::join` waits for
/// `pending_teleport` to clear, which a manual client never does, so this
/// gate stops just short of it (entity spawned, position received, chunk
/// batches flowing).
async fn join_manual_tp(s: &Server, name: &str) -> Client {
    let c = s
        .connect(
            name,
            AutoReply {
                teleport: false,
                ..AutoReply::default()
            },
        )
        .await;
    s.until(&c, 200, "manual-tp join (login, position, chunks)", |st| {
        st.entity != 0 && st.position.is_some() && st.batches > 0
    })
    .await;
    c
}

/// The pending teleport id from harness client state, read into a local.
fn pending_tp_id(c: &Client) -> i32 {
    let st = c.st();
    st.pending_teleport
        .expect("PRECONDITION: expected a pending teleport")
}

/// The client's own recorded position (harness state local).
fn client_pos(c: &Client) -> [f64; 3] {
    let st = c.st();
    st.position.expect("PRECONDITION: expected a position")
}

/// Translation key of the first `ClientboundDisconnect` since `mark`, if any
/// (`Cb::Disconnect` carries the reason `Text`; `translate_key()` is the
/// vanilla translatable key, `plain()` renders `key[args]`).
fn disconnect_key(c: &Client, mark: usize) -> Option<String> {
    c.events_since(mark).iter().find_map(|e| match &e.pkt {
        Cb::Disconnect { reason } => Some(
            reason
                .translate_key()
                .map(str::to_owned)
                .unwrap_or_else(|| reason.plain()),
        ),
        _ => None,
    })
}

/// The first `ClientboundDisconnect` event since `mark`, if any.
fn disconnect_event(c: &Client, mark: usize) -> Option<Event> {
    c.events_since(mark)
        .into_iter()
        .find(|e| matches!(e.pkt, Cb::Disconnect { .. }))
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java`
/// `handleAcceptTeleportPacket` (557-576): the packet is handled only when
/// `packet.id() == this.awaitingTeleport` (gate 560); a mismatched id does
/// nothing at all — no disconnect, no state change. A matching id with valid
/// values completes the teleport: `absSnapTo(awaitingPositionFromClient)`,
/// lastGood update, `hasChangedDimension()`, `awaitingPositionFromClient =
/// null` (566-571), then `handlePlayerPositionChange` applies the reported
/// pose (573).
/// PATH: console `/tp` → `teleport` (1445-1455: `++awaitingTeleport`, sends
///   `ClientboundPlayerPositionPacket`) → harness client records the pending
///   id → `ServerboundAcceptTeleportationPacket`.
/// EXPECT: `accept(id+7, valid values)` is ignored (no `ClientboundDisconnect`);
///   the subsequent `accept(id, valid values)` succeeds: no disconnect and the
///   mover remains at the teleport destination as seen by `Watcher`.
/// WHY: the gate compares against `awaitingTeleport`, which only `teleport()`
///   increments (1448); a wrong id never matches and cannot consume the
///   pending teleport.
/// DETECTS: a wrong id consuming the pending teleport, disconnecting on a
///   wrong id, or a correct id being dropped/ignored.
/// LIMITS: flat spawn area; no other movement packets in the window.
#[tokio::test(start_paused = true)]
async fn accept_teleport_mismatched_id_ignored_then_matching_id_completes() {
    let s = Server::start(Spec::survival()).await;
    let watcher = s.join("Watcher").await;
    let mover = join_manual_tp(&s, "Manual").await;
    // Acknowledge the JOIN teleport first. Setup note: SmolMC withholds
    // entity visibility from other players while a teleport is pending
    // (replication `pending_teleport_and_unsent_chunks_do_not_expose_entities`),
    // while vanilla `placeNewPlayer` → `addNewPlayer` exposes the entity
    // before any acknowledgement; acknowledging keeps that cross-area
    // difference from masking the behaviour under test (flagged to parent).
    let (join_id, join_pos, join_rot) = {
        let st = mover.st();
        (
            st.pending_teleport
                .expect("PRECONDITION: join teleport pending"),
            st.position.expect("PRECONDITION: join position"),
            st.rotation,
        )
    };
    mover.send(out::accept_teleport(
        join_id, join_pos, join_rot.0, join_rot.1,
    ));
    s.settle().await;
    s.tick(1).await;
    let mid = mover.entity();
    s.until(&watcher, 10, "mover paired", |st| {
        st.entities.contains_key(&mid)
    })
    .await;

    s.console("tp Manual 5.5 64.0 0.5").await;
    s.settle().await;
    let id = pending_tp_id(&mover);
    let dest = client_pos(&mover);
    assert_eq!(
        dest,
        [5.5, 64.0, 0.5],
        "PRECONDITION: the teleport packet must carry the /tp destination"
    );

    let mark = mover.mark();
    // Mismatched id with otherwise valid values: vanilla ignores it (gate 560).
    mover.send(out::accept_teleport(id + 7, dest, 90.0, 0.0));
    s.settle().await;
    s.tick(2).await;
    assert!(
        disconnect_key(&mover, mark).is_none(),
        "a mismatched accept id must be ignored, not a disconnect \
         (vanilla handleAcceptTeleportPacket gate :560):\n{}",
        fmt_events(&mover.events_since(mark))
    );

    // Matching id with valid values: must complete.
    mover.send(out::accept_teleport(id, dest, 90.0, 0.0));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        disconnect_key(&mover, mark),
        None,
        "a matching accept with valid values must complete silently:\n{}",
        fmt_events(&mover.events_since(mark))
    );
    assert_eq!(
        watcher.st().entities[&mid].pos,
        dest,
        "the mover must remain at the teleport destination after the matching \
         accept (vanilla :566-573):\n{}",
        fmt_events(&watcher.events_since(mark))
    );
    mover.assert_healthy();
    watcher.assert_healthy();
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java`
/// `handleAcceptTeleportPacket` (561-564): with a matching id,
/// `awaitingPositionFromClient == null` disconnects
/// `multiplayer.disconnect.invalid_player_movement`. A success sets
/// `awaitingPositionFromClient = null` (571) and never resets
/// `awaitingTeleport` (only `teleport()` 1448 changes it), so a second
/// accept with the same id hits exactly that branch.
/// EXPECT: after a successful accept, a duplicate accept with the same id
/// disconnects with exactly `multiplayer.disconnect.invalid_player_movement`.
/// WHY: the id gate (560) still matches while the pending position is gone.
/// DETECTS: an idempotent re-accept, a duplicate that closes silently, or a
///   duplicate that disconnects with a different reason.
/// LIMITS: flat spawn area; single mover.
#[tokio::test(start_paused = true)]
async fn accept_teleport_duplicate_id_disconnects_invalid_player_movement() {
    let s = Server::start(Spec::survival()).await;
    let mover = join_manual_tp(&s, "Dup").await;
    s.console("tp Dup 5.5 64.0 0.5").await;
    s.settle().await;
    let id = pending_tp_id(&mover);
    let dest = client_pos(&mover);

    let mark = mover.mark();
    mover.send(out::accept_teleport(id, dest, 90.0, 0.0));
    s.settle().await;
    s.tick(2).await;
    assert!(
        disconnect_key(&mover, mark).is_none(),
        "the first accept must succeed silently:\n{}",
        fmt_events(&mover.events_since(mark))
    );

    mover.send(out::accept_teleport(id, dest, 90.0, 0.0));
    s.settle().await;
    s.tick(2).await;
    let closed = mover.st().closed.clone();
    assert_eq!(
        disconnect_key(&mover, mark).as_deref(),
        Some("multiplayer.disconnect.invalid_player_movement"),
        "a duplicate accept (awaitingPositionFromClient == null, vanilla :561-564) \
         must disconnect with invalid_player_movement; closed={closed:?}\n{}",
        fmt_events(&mover.events_since(mark))
    );
    assert!(
        closed.is_some(),
        "the connection must close after the duplicate accept"
    );
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java`
/// `containsInvalidValues` (445-447):
/// `Double.isNaN(x) || Double.isNaN(y) || Double.isNaN(z) ||
/// !Floats.isFinite(yRot) || !Floats.isFinite(xRot)` — Guava
/// `com.google.common.primitives.Floats.isFinite` (import line 4) is false
/// for NaN and ±Inf. `handleAcceptTeleportPacket` (561-564): matching id +
/// invalid values → `multiplayer.disconnect.invalid_player_movement`.
/// EXPECT: for each field, an accept whose position field is NaN or whose
///   rotation field is NaN/±Inf disconnects with exactly that key.
/// WHY: finite values, however large, are valid at this gate (clamping to
///   ±3e7/±2e7 happens later in `handlePlayerPositionChange` 1249-1255), so
///   only NaN positions and non-finite rotations are rejected.
/// DETECTS: accepting NaN positions/rotations, a wrong reason key, or a
///   silent close without the disconnect packet.
/// LIMITS: one fresh connection per row (the disconnect ends the scenario);
///   flat spawn area.
#[tokio::test(start_paused = true)]
async fn accept_teleport_invalid_values_disconnect_invalid_player_movement() {
    let s = Server::start(Spec::survival()).await;
    let rows: Vec<(&str, [f64; 3], f32, f32)> = vec![
        ("x NaN", [f64::NAN, 64.0, 0.5], 90.0, 0.0),
        ("y NaN", [5.5, f64::NAN, 0.5], 90.0, 0.0),
        ("z NaN", [5.5, 64.0, f64::NAN], 90.0, 0.0),
        ("yRot NaN", [5.5, 64.0, 0.5], f32::NAN, 0.0),
        ("xRot NaN", [5.5, 64.0, 0.5], 90.0, f32::NAN),
        ("yRot +Inf", [5.5, 64.0, 0.5], f32::INFINITY, 0.0),
        ("xRot -Inf", [5.5, 64.0, 0.5], 90.0, f32::NEG_INFINITY),
    ];
    for (i, (label, pos, yaw, pitch)) in rows.iter().enumerate() {
        let name = format!("Bad{i}");
        let mover = join_manual_tp(&s, &name).await;
        s.console(&format!("tp {name} 5.5 64.0 0.5")).await;
        s.settle().await;
        let id = pending_tp_id(&mover);
        let _dest = client_pos(&mover);
        let mark = mover.mark();
        mover.send(out::accept_teleport(id, *pos, *yaw, *pitch));
        s.settle().await;
        s.tick(2).await;
        let closed = mover.st().closed.clone();
        assert_eq!(
            disconnect_key(&mover, mark).as_deref(),
            Some("multiplayer.disconnect.invalid_player_movement"),
            "row `{label}`: a non-finite accept value must disconnect with \
             multiplayer.disconnect.invalid_player_movement (vanilla :445-447, \
             :561-564); closed={closed:?}\n{}",
            fmt_events(&mover.events_since(mark))
        );
        assert!(
            mover.st().closed.is_some(),
            "row `{label}`: the connection must close after the invalid accept"
        );
    }
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java`
/// `handleAcceptTeleportPacket` success path (566-573): after
/// `absSnapTo(awaitingPositionFromClient)`, `handlePlayerPositionChange`
/// (573) applies the pose reported in the accept packet — the mover ends at
/// the reported position, not at the server's teleport destination.
/// EXPECT: `/tp` to D=[5.5,64,0.5], then accept reporting
///   R=[5.75,64,0.5]: no disconnect and `Watcher` sees the mover at R (not D).
/// WHY: R is exactly 0.25 from D, so `movedDist > 0.0625` (1335, squared
///   distance from firstGood) is false at equality and no rollback teleport
///   fires; the accepted branch ends in `absSnapTo(target)` = R (1359).
/// DETECTS: snap-only implementations (mover stays at D), a disconnect on a
///   valid accept, or a reported pose rejected by the movement check.
/// LIMITS: flat ground at y=64; single mover + watcher.
#[tokio::test(start_paused = true)]
async fn accept_teleport_success_applies_reported_pose_after_snap() {
    let s = Server::start(Spec::survival()).await;
    let watcher = s.join("Watcher").await;
    let mover = join_manual_tp(&s, "Snap").await;
    // Acknowledge the JOIN teleport first (see the mismatched-id test for
    // why: pending teleports hide the mover from `Watcher` in SmolMC, which
    // would mask the behaviour under test).
    let (join_id, join_pos, join_rot) = {
        let st = mover.st();
        (
            st.pending_teleport
                .expect("PRECONDITION: join teleport pending"),
            st.position.expect("PRECONDITION: join position"),
            st.rotation,
        )
    };
    mover.send(out::accept_teleport(
        join_id, join_pos, join_rot.0, join_rot.1,
    ));
    s.settle().await;
    s.tick(1).await;
    let mid = mover.entity();
    s.until(&watcher, 10, "mover paired", |st| {
        st.entities.contains_key(&mid)
    })
    .await;

    s.console("tp Snap 5.5 64.0 0.5").await;
    s.settle().await;
    let id = pending_tp_id(&mover);
    let dest = client_pos(&mover);
    assert_eq!(
        dest,
        [5.5, 64.0, 0.5],
        "PRECONDITION: the teleport packet must carry the /tp destination"
    );
    let reported = [5.75, 64.0, 0.5];

    let mark = mover.mark();
    mover.send(out::accept_teleport(id, reported, 90.0, 0.0));
    s.settle().await;
    s.tick(2).await;
    assert!(
        disconnect_key(&mover, mark).is_none(),
        "a valid accept must not disconnect:\n{}",
        fmt_events(&mover.events_since(mark))
    );
    assert_eq!(
        watcher.st().entities[&mid].pos,
        reported,
        "the mover must end at the reported pose R, not the destination D \
         (vanilla :573 handlePlayerPositionChange after :566 absSnapTo):\n{}",
        fmt_events(&watcher.events_since(mark))
    );
    mover.assert_healthy();
    watcher.assert_healthy();
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java` `tickPlayer`
/// (336-345): while `clientIsFloating && !isSleeping && !isPassenger &&
/// !isDeadOrDying`, `++aboveGroundTickCount > getMaximumFlyingTicks(player)`
/// disconnects `multiplayer.disconnect.flying`; otherwise the counter resets
/// (343-345). `getMaximumFlyingTicks` (374-384): gravity < 9.999999747378752E-6
/// → `Integer.MAX_VALUE`, else `Mth.ceil(80 * max(0.08/gravity, 1))`.
/// `floating_kick` requires the client to keep reporting an upward or level
/// move: the flag is set in `handlePlayerPositionChange` (1348) when
/// `oyDist >= -0.03125 && !playerStandsOnSomething && ... && noBlocksAround`.
/// Ordering: `server/MinecraftServer.java` `processPacketsAndTick`
/// (1095-1108) processes queued serverbound packets BEFORE the tick, and
/// `network/Connection.java` `tick` (385-391) flushes before
/// `ServerGamePacketListenerImpl.tick` → `tickPlayer`, so a hover packet
/// processed at tick T makes `aboveGroundTickCount` 1 at tick T (not T+1).
/// EXPECT: a survival player hovering in mid-air (gravity attribute 0.08,
/// `world/entity/ai/attributes/Attributes.java:29`) is healthy through the
/// 80th consecutive hover tick (counter 80, not > 80) and is disconnected
/// with `multiplayer.disconnect.flying` on exactly the 81st hover tick
/// (counter 81 > 80).
/// WHY: survival player gravity is `LivingEntity.getDefaultGravity` (2552) =
/// the GRAVITY attribute default 0.08 → threshold `ceil(80 * max(0.08/0.08,
/// 1)) = ceil(80 * 1) = 80`; the kick needs counter > 80, i.e. the 81st
/// increment. One `ServerboundMovePlayerPacket.Pos` per tick (a second
/// position packet in one tick would hit `receivedPositionThisTick` 1233-1238,
/// reset only by `handleClientTickEnd` 2510-2518).
/// DETECTS: a missing fly kick, a wrong threshold (kick at ≤80 or ≥82
/// ticks), a silent close without the disconnect packet, or a kick stamped
/// at the wrong tick.
/// LIMITS: flat world air at y=80 (`noBlocksAround` 552-556); not sleeping,
/// not a passenger, not dead; server `allow-flight` default false
/// (`DedicatedServer.java:345-346`); survival (no mayfly, 1348). The
/// `Integer.MAX_VALUE` gravity branch is unreachable for a player: gravity is
/// attribute-based 0.08 and only `noGravity` entities reach it (recorded as
/// an uncovered branch, not a test).
#[tokio::test(start_paused = true)]
async fn floating_kick_threshold_kicks_on_81st_floating_tick() {
    let s = Server::start(Spec::survival()).await;
    let flyer = s.join("Flyer").await;
    s.console("tp Flyer 0.5 80.0 0.5").await;
    s.settle().await;
    // The teleport packet must have been received AND auto-accepted (a
    // pending-only gate would also pass before the packet arrived).
    s.until(&flyer, 5, "teleport to mid-air processed", |st| {
        st.position == Some([0.5, 80.0, 0.5]) && st.pending_teleport.is_none()
    })
    .await;
    let hover = client_pos(&flyer);
    assert_eq!(
        hover,
        [0.5, 80.0, 0.5],
        "PRECONDITION: the player must be teleported into mid-air"
    );

    // t0 = virtual tick before the first hover tick; the first hover packet
    // is processed at t0+1 (= vanilla T0), so the kick must land at t0+81.
    let t0 = s.now();
    let mark = flyer.mark();
    for _ in 0..80 {
        flyer.send_all(vec![out::move_pos(hover, false), out::client_tick_end()]);
        s.settle().await;
        s.tick(1).await;
    }
    let closed = flyer.st().closed.clone();
    assert!(
        disconnect_key(&flyer, mark).is_none() && closed.is_none(),
        "80 consecutive floating ticks (aboveGroundTickCount == 80, not > 80) \
         must not kick (vanilla tickPlayer :338-341); closed={closed:?}\n{}",
        fmt_events(&flyer.events_since(mark))
    );

    flyer.send_all(vec![out::move_pos(hover, false), out::client_tick_end()]);
    s.settle().await;
    s.tick(1).await;
    let ev = flyer.events_since(mark);
    let kick = disconnect_event(&flyer, mark);
    let key = kick.as_ref().and_then(|e| match &e.pkt {
        Cb::Disconnect { reason } => Some(
            reason
                .translate_key()
                .map(str::to_owned)
                .unwrap_or_else(|| reason.plain()),
        ),
        _ => None,
    });
    let closed = flyer.st().closed.clone();
    assert_eq!(
        key.as_deref(),
        Some("multiplayer.disconnect.flying"),
        "the 81st floating tick must disconnect with multiplayer.disconnect.flying \
         (vanilla :338-341, threshold 80 from gravity 0.08); closed={closed:?}\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        kick.as_ref().map(|e| e.tick),
        Some(t0 + 81),
        "the kick must arrive on exactly the 81st hover tick: first hover tick \
         T0 = t0+1 (packets processed before tickPlayer, processPacketsAndTick \
         :1101 → tickConnection → Connection.tick :385-391), counter hits 81 at \
         T0+80 = t0+81; got tick {:?} (t0={t0})\n{}",
        kick.as_ref().map(|e| e.tick),
        fmt_events(&ev)
    );
    assert!(
        closed.is_some(),
        "the connection must close after the flying kick"
    );
}

/// VANILLA: an unknown Play packet id throws
/// `network/codec/IdDispatchCodec.java:43` `DecoderException("Received
/// unknown packet id ...")`, which is NOT a `SkipPacketException`
/// (`network/PacketDecoder.java:24-34` rethrows non-Skip decode errors), so
/// netty fires it at `network/Connection.java` `exceptionCaught` (110-153):
/// first fault, not a timeout → reason `disconnect.genericReason`
/// ("Internal Exception: ..."); with `getSending() == CLIENTBOUND` (Play
/// state) the server SENDS `ClientboundDisconnectPacket(reason)` before
/// disconnecting (128-136).
/// EXPECT: sending Play packet id `0x7ff` receives a
/// `ClientboundDisconnect` whose reason translates to
/// `disconnect.genericReason`, then the connection closes.
/// WHY: `handlingFault` starts false (first fault) and the Play connection's
/// sending flow is CLIENTBOUND, so the packet path applies.
/// DETECTS: a silent close without the disconnect packet, or a wrong reason
/// key. Strengthens the close-only assertion of
/// `state_transitions::unknown_play_packet_id_disconnects_offender_without_affecting_peer`
/// with the exact reason (that test asserts only `closed.is_some()`).
/// LIMITS: single client; peer isolation is covered by the existing test.
#[tokio::test(start_paused = true)]
async fn connection_fault_unknown_play_packet_id_sends_generic_reason() {
    let s = Server::start(Spec::survival()).await;
    let bad = s.join("BadId").await;
    let mark = bad.mark();

    bad.send(Wr::packet(0x7ff).finish());
    s.settle().await;
    s.tick(2).await;

    let closed = bad.st().closed.clone();
    assert_eq!(
        disconnect_key(&bad, mark).as_deref(),
        Some("disconnect.genericReason"),
        "an unknown Play packet id must produce ClientboundDisconnect with \
         disconnect.genericReason (vanilla IdDispatchCodec:43 → \
         Connection.exceptionCaught:110-153); closed={closed:?}\n{}",
        fmt_events(&bad.events_since(mark))
    );
    assert!(
        closed.is_some(),
        "the connection must close after the fault packet"
    );
}

/// VANILLA: malformed serverbound packets fail in the codec and — because the
/// thrown `DecoderException` is not a `SkipPacketException` — surface through
/// `network/Connection.java` `exceptionCaught` (110-153) exactly like an
/// unknown id: first fault + CLIENTBOUND sending →
/// `ClientboundDisconnect(disconnect.genericReason)` before closing.
/// EXPECT: (row 1) an overlong VarInt packet id (> 5 continuation bytes) and
/// (row 2) a `ServerboundChatPacket` with invalid UTF-8 bytes each produce a
/// `ClientboundDisconnect` whose reason translates to
/// `disconnect.genericReason`.
/// WHY: `Utf8String.read` and the VarInt reader throw `DecoderException`
/// inside `PacketDecoder.decode`, rethrown at `PacketDecoder.java:31-33`;
/// only `SkipPacketException` is skipped (`Connection.java:111-113`).
/// DETECTS: a silent close without the disconnect packet, or a wrong reason
/// key (e.g. `multiplayer.disconnect.illegal_characters`, which vanilla
/// reserves for `tryHandleChat` :1886-1888 on successfully-decoded text).
/// Strengthens the close-only assertions of
/// `state_transitions::malformed_varint_and_invalid_utf8_chat_disconnect_cleanly_without_affecting_peer`.
/// LIMITS: single client per row; peer isolation covered by the existing test.
#[tokio::test(start_paused = true)]
async fn connection_fault_malformed_packet_sends_generic_reason() {
    let s = Server::start(Spec::survival()).await;
    for (i, label) in ["overlong varint packet id", "invalid utf8 chat"]
        .iter()
        .enumerate()
    {
        let name = format!("Malformed{i}");
        let bad = s.join(&name).await;
        let mark = bad.mark();
        match *label {
            "overlong varint packet id" => {
                // 6 continuation bytes = invalid >5-byte VarInt packet id.
                bad.send(vec![0x80, 0x80, 0x80, 0x80, 0x80, 0x01]);
            }
            _ => {
                // ServerboundChatPacket with invalid UTF-8 bytes 0xff 0xfe 0x80.
                let mut w = Wr::packet(crate::vanilla_likeness::vanilla::play_sb::CHAT);
                w.varint(3)
                    .raw(&[0xff, 0xfe, 0x80])
                    .i64(0)
                    .i64(0)
                    .bool(false)
                    .varint(0)
                    .raw(&[0, 0, 0])
                    .u8(0);
                bad.send(w.finish());
            }
        }
        s.settle().await;
        s.tick(2).await;
        let closed = bad.st().closed.clone();
        assert_eq!(
            disconnect_key(&bad, mark).as_deref(),
            Some("disconnect.genericReason"),
            "row `{label}`: a codec-level fault must produce \
             ClientboundDisconnect with disconnect.genericReason (vanilla \
             Connection.exceptionCaught:110-153); closed={closed:?}\n{}",
            fmt_events(&bad.events_since(mark))
        );
        assert!(
            bad.st().closed.is_some(),
            "row `{label}`: the connection must close after the fault packet"
        );
    }
}
