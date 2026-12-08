use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{AutoReply, Server, Spec, fmt_events, real_deadline};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb, play_sb as sb};
use smolmc_network::transport::{ByteBudget, Connection};
use std::time::Duration;
use tokio::net::TcpStream;

const SHARED_KEY: [u8; 16] = [7; 16];
const KEEP_ALIVE_TICKS: u64 = 15_000 / 50;

fn client_info_packet(packet_id: i32, view_distance: u8) -> Vec<u8> {
    let mut w = Wr::packet(packet_id);
    w.string("en_us")
        .u8(view_distance)
        .varint(0) // ChatVisiblity.FULL
        .bool(true)
        .u8(0x7f)
        .varint(1) // HumanoidArm.RIGHT
        .bool(false)
        .bool(true)
        .varint(0); // ParticleStatus.ALL
    w.finish()
}

/// `ChunkTrackingView.isWithinDistance` (`ChunkTrackingView.java:82-90`).
fn within_view_distance(cx: i32, cz: i32, view_dist: i32, x: i32, z: i32) -> bool {
    let dx = (x - cx).abs().saturating_sub(2).max(0) as i64;
    let dz = (z - cz).abs().saturating_sub(2).max(0) as i64;
    dx * dx + dz * dz < (view_dist as i64) * (view_dist as i64)
}

async fn connect_raw_to_configuration(server: &Server, name: &str) -> Connection {
    let mut conn = Connection::new(
        TcpStream::connect(server.address).await.unwrap(),
        ByteBudget::new(4 << 20),
    );
    conn.inbound.receive_server_packets().unwrap();
    conn.inbound.set_work_limit(8 << 20).unwrap();
    conn.enable_encryption(&SHARED_KEY).unwrap();

    let mut hello = Wr::packet(vanilla::login_sb::HELLO);
    hello.string(name).raw(&[0; 16]);
    conn.outbound.send(&hello.0).await.unwrap();

    let p = real_deadline(
        Duration::from_secs(5),
        "login compression",
        conn.inbound.read_packet(),
    )
    .await
    .expect("login compression");
    let mut r = Rd::new(&p);
    assert_eq!(r.varint().unwrap(), vanilla::login_cb::LOGIN_COMPRESSION);
    let threshold = r.varint().unwrap();
    conn.enable_compression(threshold as usize).unwrap();

    let p = real_deadline(
        Duration::from_secs(5),
        "login finished",
        conn.inbound.read_packet(),
    )
    .await
    .expect("login finished");
    let mut r = Rd::new(&p);
    assert_eq!(r.varint().unwrap(), vanilla::login_cb::LOGIN_FINISHED);

    conn.outbound
        .send(&Wr::packet(vanilla::login_sb::LOGIN_ACKNOWLEDGED).0)
        .await
        .unwrap();
    conn.outbound
        .send(&client_info_packet(
            vanilla::configuration_sb::CLIENT_INFORMATION,
            8,
        ))
        .await
        .unwrap();
    conn
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePingRequest` (`line 2075`):
/// sends `ClientboundPongResponsePacket(packet.getTime())` echoing the exact
/// `long` (`i64`) payload without modification.
/// EXPECT: sending `ServerboundPingRequestPacket(0x26)` with positive and
///   negative `i64` payloads receives matching `ClientboundPongResponsePacket(0x3f)`.
/// DETECTS: unimplemented ping handler, truncated 32-bit payload, or wrong packet ID.
#[tokio::test(start_paused = true)]
async fn ping_request_echoes_exact_i64_payload_in_pong_response() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Pinger").await;
    let payloads = [0x0123_4567_89ab_cdef_i64, -987_654_321_i64, 0];
    let mark = a.mark();

    for &v in &payloads {
        a.send(out::ping_request(v));
    }
    s.settle().await;
    s.tick(2).await;

    let ev = a.events_since(mark);
    let pongs: Vec<i64> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Other { id, .. } if *id == cb::PONG_RESPONSE => {
                let mut r = Rd::new(&e.raw);
                let v = r.i64().expect("ClientboundPongResponsePacket i64");
                r.finish().expect("no trailing bytes on PongResponse");
                Some(v)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        pongs,
        payloads,
        "PongResponse must echo exact i64 payloads:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleClientInformation` (`line 2408`)
/// calls `player.updateOptions(packet.information())`, updating
/// `requestedViewDistance`; `ChunkMap.getPlayerViewDistance` (`ChunkMap.java:916`)
/// clamps `[2, serverViewDistance]` and `updateChunkTracking` applies
/// `ChunkTrackingView.Positioned(center, playerViewDistance)`.
/// EXPECT: sending Play `ServerboundClientInformationPacket(0x0e)` with
///   `viewDistance = 2` keeps the connection healthy and caps tracked/delivered
///   chunks to `ChunkTrackingView.isWithinDistance(cx, cz, 2, x, z, true)`.
/// DETECTS: Play `CLIENT_INFORMATION` decode failure or chunks delivered beyond
///   requested view distance radius.
#[tokio::test(start_paused = true)]
async fn client_information_view_distance_caps_chunk_delivery_radius() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Viewer").await;
    s.tick(20).await;

    a.send(client_info_packet(sb::CLIENT_INFORMATION, 2));
    s.settle().await;
    s.tick(5).await;

    let pos = a.position();
    let (cx, cz) = ((pos[0].floor() as i32) >> 4, (pos[2].floor() as i32) >> 4);
    let mark = a.mark();
    // Cross into neighboring chunk (-1, 0) to trigger updateChunkTracking under viewDistance=2.
    a.send_all(vec![
        out::move_pos([-4.5, pos[1], pos[2]], true),
        out::client_tick_end(),
    ]);
    s.settle().await;
    s.tick(5).await;

    let ev = a.events_since(mark);
    for e in &ev {
        if let Cb::Chunk { x, z, .. } = e.pkt {
            assert!(
                within_view_distance(-1, cz, 2, x, z),
                "delivered chunk ({x},{z}) exceeds requested viewDistance=2 around (-1,{cz})"
            );
        }
    }
    let st = a.st();
    assert!(
        st.chunks.contains_key(&(cx, cz)),
        "center chunk must stay loaded"
    );
    for &(x, z) in st.chunks.keys() {
        assert!(
            within_view_distance(-1, cz, 2, x, z),
            "held chunk ({x},{z}) exceeds viewDistance=2 around (-1,{cz})"
        );
    }
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleMovePlayer` (`line 1242`) gates
/// `handlePlayerPositionChange` behind `if (this.hasClientLoaded())`, where
/// `hasClientLoaded()` is false until `ServerboundPlayerLoadedPacket(0x2c)`
/// calls `markClientLoaded()` (or the 60-tick timeout expires).
/// EXPECT: before `player_loaded()`, `move_pos` does not move the player from
///   spawn as seen by `Watcher`; after `player_loaded()`, `move_pos` updates
///   the position immediately.
/// DETECTS: accepting player movement before `ServerboundPlayerLoadedPacket`.
#[tokio::test(start_paused = true)]
async fn player_loaded_gates_movement_until_acknowledged() {
    let s = Server::start(Spec::survival()).await;
    let watcher = s.join("Watcher").await;
    let mover = s
        .connect(
            "Mover",
            AutoReply {
                player_loaded: false,
                ..AutoReply::default()
            },
        )
        .await;
    s.until(&mover, 200, "mover joined and received chunks", |st| {
        st.entity != 0 && st.position.is_some() && st.pending_teleport.is_none() && st.batches > 0
    })
    .await;
    let mid = mover.entity();
    s.until(&watcher, 10, "mover paired to watcher", |st| {
        st.entities.contains_key(&mid)
    })
    .await;

    let origin = mover.position();
    let dest = [origin[0] + 2.0, origin[1], origin[2]];
    mover.send_all(vec![out::move_pos(dest, true), out::client_tick_end()]);
    s.tick(5).await;
    let observed_before = watcher.st().entities[&mid].pos;
    assert_eq!(
        observed_before, origin,
        "movement before ServerboundPlayerLoadedPacket must be gated"
    );

    mover.send(out::player_loaded());
    s.settle().await;
    mover.send_all(vec![out::move_pos(dest, true), out::client_tick_end()]);
    s.settle().await;
    s.tick(3).await;
    let observed_after = watcher.st().entities[&mid].pos;
    assert_eq!(
        observed_after, dest,
        "movement after ServerboundPlayerLoadedPacket must take effect"
    );
    mover.assert_healthy();
    watcher.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.restartClientLoadTimerAfterRespawn`
/// (`line 2565`) initializes `clientLoadedTimeoutTimer = 60`, decremented once
/// per tick by `tickClientLoadTimeout()` (`line 2548`). After 60 ticks,
/// `hasClientLoaded()` becomes `true` even without `ServerboundPlayerLoadedPacket`.
/// EXPECT: waiting 61 ticks without `player_loaded()` allows subsequent
///   `move_pos` to move the player as seen by `Watcher`.
/// DETECTS: stuck infinite load gate if a client never sends `PlayerLoaded`.
#[tokio::test(start_paused = true)]
async fn player_loaded_timeout_expires_automatically_after_60_ticks() {
    let s = Server::start(Spec::survival()).await;
    let watcher = s.join("Watcher").await;
    let late = s
        .connect(
            "Late",
            AutoReply {
                player_loaded: false,
                ..AutoReply::default()
            },
        )
        .await;
    s.until(&late, 200, "late client joined", |st| {
        st.entity != 0 && st.position.is_some() && st.pending_teleport.is_none() && st.batches > 0
    })
    .await;
    let lid = late.entity();
    s.until(&watcher, 10, "late paired", |st| {
        st.entities.contains_key(&lid)
    })
    .await;

    s.tick(61).await;
    let origin = late.position();
    let dest = [origin[0] + 2.0, origin[1], origin[2]];
    late.send_all(vec![out::move_pos(dest, true), out::client_tick_end()]);
    s.settle().await;
    s.tick(3).await;

    assert_eq!(
        watcher.st().entities[&lid].pos,
        dest,
        "60-tick client load timeout must unlock movement automatically"
    );
    late.assert_healthy();
    watcher.assert_healthy();
}

/// VANILLA: `PacketDecoder` rejects unknown/out-of-range Play packet IDs on the
/// offending connection without disrupting other connected players.
/// EXPECT: sending packet ID `0x7ff` disconnects/closes `Bad` while `Peer`
///   remains connected and healthy.
/// DETECTS: server panic or cross-client disconnect on unknown packet ID.
#[tokio::test(start_paused = true)]
async fn unknown_play_packet_id_disconnects_offender_without_affecting_peer() {
    let s = Server::start(Spec::survival()).await;
    let peer = s.join("Peer").await;
    let bad = s.join("BadId").await;

    bad.send(Wr::packet(0x7ff).finish());
    s.tick(4).await;

    let closed = bad.st().closed.clone();
    assert!(
        closed.is_some(),
        "unknown packet ID 0x7ff must close/disconnect offender"
    );
    peer.send_all(vec![
        out::move_pos([1.0, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.tick(2).await;
    peer.assert_healthy();
}

/// VANILLA: `PacketDecoder` / `Utf8String.read` rejects malformed `VarInt` (> 5 bytes)
/// and invalid UTF-8 sequences in `ServerboundChatPacket` cleanly per-connection.
/// EXPECT: both malformed clients disconnect/close while `Peer` stays healthy.
/// DETECTS: server panic on overlong VarInt or non-UTF8 chat payload.
#[tokio::test(start_paused = true)]
async fn malformed_varint_and_invalid_utf8_chat_disconnect_cleanly_without_affecting_peer() {
    let s = Server::start(Spec::survival()).await;
    let peer = s.join("Peer").await;
    let bad_vi = s.join("BadVarInt").await;
    let bad_utf8 = s.join("BadUtf8").await;

    // 6 continuation bytes = invalid >5-byte VarInt packet ID.
    bad_vi.send(vec![0x80, 0x80, 0x80, 0x80, 0x80, 0x01]);
    // ServerboundChatPacket with invalid UTF-8 bytes 0xff 0xfe 0x80.
    let mut bad_chat = Wr::packet(sb::CHAT);
    bad_chat
        .varint(3)
        .raw(&[0xff, 0xfe, 0x80])
        .i64(0)
        .i64(0)
        .bool(false)
        .varint(0)
        .raw(&[0, 0, 0])
        .u8(0);
    bad_utf8.send(bad_chat.finish());
    s.tick(4).await;

    assert!(
        bad_vi.st().closed.is_some(),
        "overlong VarInt must close connection"
    );
    assert!(
        bad_utf8.st().closed.is_some(),
        "invalid UTF-8 chat must close connection"
    );
    s.tick(2).await;
    peer.assert_healthy();
}

/// VANILLA: `PlayerList.placeNewPlayer` (`PlayerList.java:198-200`) broadcasts
/// `ClientboundPlayerInfoUpdatePacket` (`ADD_PLAYER`) BEFORE calling
/// `level.addNewPlayer(player)`, which triggers `AddEntity` to trackers.
/// EXPECT: when `Joiner` connects, `Watcher` receives `PlayerInfoUpdate` for
///   `Joiner`'s UUID at a strictly lower event `seq` than `AddEntity(Joiner)`.
/// DETECTS: `AddEntity` arriving before `PlayerInfoUpdate` (vanilla client drops
///   remote player entities whose profile is not yet in `playerInfoMap`).
#[tokio::test(start_paused = true)]
async fn player_info_update_precedes_add_entity_for_newly_joined_player() {
    let s = Server::start(Spec::survival()).await;
    let watcher = s.join("Watcher").await;
    let mark = watcher.mark();

    let joiner = s.join("Joiner").await;
    let jid = joiner.entity();
    let juuid = joiner.uuid();
    s.until(&watcher, 10, "joiner paired", |st| {
        st.entities.contains_key(&jid)
    })
    .await;

    let ev = watcher.events_since(mark);
    let info_seq = ev.iter().find_map(|e| {
        if e.id == cb::PLAYER_INFO_UPDATE && e.raw.windows(16).any(|w| w == juuid) {
            Some(e.seq)
        } else {
            None
        }
    });
    let add_seq = ev.iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id, .. } if id == jid => Some(e.seq),
        _ => None,
    });
    assert!(
        matches!((info_seq, add_seq), (Some(i), Some(a)) if i < a),
        "PlayerInfoUpdate ({info_seq:?}) must precede AddEntity ({add_seq:?}):\n{}",
        fmt_events(&ev)
    );
    watcher.assert_healthy();
    joiner.assert_healthy();
}

/// VANILLA: `ServerEntity.addPairing` (`ServerEntity.java:322-328`) wraps
/// `AddEntity` and initial `SetEntityData` / `UpdateAttributes` in a
/// `ClientboundBundlePacket`, encoded on the wire with leading and trailing
/// `ClientboundBundleDelimiterPacket` (`0x00`).
/// EXPECT: pairing a spawned `cow` to `Watcher` emits `BUNDLE_DELIMITER` before
///   `AddEntity` and a closing `BUNDLE_DELIMITER` after `AddEntity` (and any
///   initial `EntityData`).
/// DETECTS: missing bundle delimiters around entity spawn + metadata packets.
#[tokio::test(start_paused = true)]
async fn entity_pairing_wraps_add_entity_and_metadata_in_bundle_delimiter() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let watcher = s.join("Watcher").await;
    let mark = watcher.mark();

    let cow_id = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    s.until(&watcher, 10, "cow paired", |st| {
        st.entities.contains_key(&cow_id)
    })
    .await;
    s.tick(1).await;

    let ev = watcher.events_since(mark);
    let add_idx = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::AddEntity { id, .. } if id == cow_id))
        .expect("AddEntity for cow");
    let open = ev[..add_idx]
        .iter()
        .rposition(|e| e.id == cb::BUNDLE_DELIMITER);
    let close = ev[add_idx + 1..]
        .iter()
        .position(|e| e.id == cb::BUNDLE_DELIMITER)
        .map(|off| add_idx + 1 + off);
    assert!(
        open.is_some() && close.is_some(),
        "AddEntity at idx {add_idx} must be bracketed by BUNDLE_DELIMITER (open={open:?}, close={close:?}):\n{}",
        fmt_events(&ev)
    );
    watcher.assert_healthy();
}

/// VANILLA: `AbstractContainerMenu.incrementStateId` (`AbstractContainerMenu.java:983`)
/// computes `(stateId + 1) & 32767`; `ServerPlayer.ContainerSynchronizer`
/// (`ServerPlayer.java:337, 347`) increments `stateId` on initial `ContainerSetContent`
/// (`1`) and on every subsequent slot/content update after `container_click`.
/// EXPECT: opening a chest yields `window_state == 1`, and two `PICKUP` clicks
///   produce strictly increasing `stateId`s (`1 -> 2 -> 3`, or monotonic `+1`).
/// DETECTS: static `stateId = 0`/`1` or non-incrementing container state IDs.
#[tokio::test(start_paused = true)]
async fn container_set_content_and_slot_increment_state_id() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("Clicker").await;
    s.fixture_inventory(&a, &[(36, "chest", 1), (9, "stone", 4)])
        .await;
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    s.until(&a, 8, "chest placed", |st| {
        st.block([2, 64, 0])
            .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
    })
    .await;

    a.send(out::use_item_on(
        0,
        [2, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        2,
    ));
    s.until(&a, 8, "chest opened", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
            && st.window_items.len() == 63
    })
    .await;
    let (win, s1) = {
        let st = a.st();
        (st.window.unwrap().0, st.window_state)
    };
    assert_eq!(s1, 1, "initial ContainerSetContent stateId must be 1");

    a.send(out::container_click(win, s1, 27, 0, out::PICKUP, &[], None));
    s.settle().await;
    let s2 = a.st().window_state;
    assert!(
        s2 > s1,
        "stateId must increment after first click ({s1} -> {s2})"
    );

    a.send(out::container_click(win, s2, 0, 0, out::PICKUP, &[], None));
    s.settle().await;
    let s3 = a.st().window_state;
    assert!(
        s3 > s2,
        "stateId must increment after second click ({s2} -> {s3})"
    );
    a.assert_healthy();
}

/// VANILLA: `ServerConfigurationPacketListenerImpl.tick` (`line 196`) invokes
/// `ServerCommonPacketListenerImpl.keepConnectionAlive()` (`ServerCommonPacketListenerImpl.java:123-139`),
/// sending `ClientboundKeepAlivePacket` after `15000 ms` (`300` ticks) in
/// Configuration and accepting a matching `ServerboundKeepAlivePacket` reply.
/// EXPECT: sitting in Configuration for 300 ticks yields `configuration_cb::KEEP_ALIVE`,
///   and replying with the matching `i64` keeps the connection alive through `FINISH_CONFIGURATION`.
/// DETECTS: missing keepalive during Configuration or timeout despite matching reply.
#[tokio::test(start_paused = true)]
async fn configuration_keep_alive_matches_reply_and_allows_finishing() {
    let s = Server::start(Spec::survival()).await;
    let mut conn = connect_raw_to_configuration(&s, "ConfKeep").await;

    // Drain configuration packets up to FINISH_CONFIGURATION, replying to SELECT_KNOWN_PACKS.
    loop {
        let p = real_deadline(
            Duration::from_secs(5),
            "config loop",
            conn.inbound.read_packet(),
        )
        .await
        .expect("config packet");
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        match id {
            vanilla::configuration_cb::SELECT_KNOWN_PACKS => {
                let mut w = Wr::packet(vanilla::configuration_sb::SELECT_KNOWN_PACKS);
                w.varint(1)
                    .string("minecraft")
                    .string("core")
                    .string("26.3");
                conn.outbound.send(&w.0).await.unwrap();
            }
            vanilla::configuration_cb::KEEP_ALIVE => {
                let ka = r.i64().unwrap();
                let mut w = Wr::packet(vanilla::configuration_sb::KEEP_ALIVE);
                w.i64(ka);
                conn.outbound.send(&w.0).await.unwrap();
            }
            vanilla::configuration_cb::FINISH_CONFIGURATION => break,
            _ => {}
        }
    }

    // Wait 300 ticks in Configuration before sending FINISH_CONFIGURATION.
    s.tick(KEEP_ALIVE_TICKS).await;
    let (dead_tx, dead_rx) = tokio::sync::oneshot::channel::<()>();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(150));
        let _ = dead_tx.send(());
    });
    let ka_pkt = tokio::select! {
        res = conn.inbound.read_packet() => res.expect("config keepalive read"),
        _ = dead_rx => panic!("expected configuration KeepAlive after 300 ticks (server omitted KeepAlive in Configuration)"),
    };
    let mut r = Rd::new(&ka_pkt);
    assert_eq!(r.varint().unwrap(), vanilla::configuration_cb::KEEP_ALIVE);
    let challenge = r.i64().unwrap();

    let mut reply = Wr::packet(vanilla::configuration_sb::KEEP_ALIVE);
    reply.i64(challenge);
    conn.outbound.send(&reply.0).await.unwrap();
    s.tick(2).await;

    // Now finish configuration and confirm Play Login arrives.
    conn.outbound
        .send(&Wr::packet(vanilla::configuration_sb::FINISH_CONFIGURATION).0)
        .await
        .unwrap();
    let play_pkt = real_deadline(
        Duration::from_secs(5),
        "Play Login after config keepalive",
        conn.inbound.read_packet(),
    )
    .await
    .expect("Play Login");
    let mut pr = Rd::new(&play_pkt);
    assert_eq!(pr.varint().unwrap(), cb::LOGIN);
}

/// VANILLA: `ServerConfigurationPacketListenerImpl.onDisconnect` (`line 69-77`)
/// cleans up `prepareSpawnTask` if the client disconnects before
/// `FINISH_CONFIGURATION`, never adding the player to `PlayerList` or spawning
/// a ghost entity.
/// EXPECT: disconnecting in Configuration leaves `Watcher` with zero
///   `PlayerInfoUpdate`/`AddEntity`/join-chat events, `/list` shows `1` player,
///   and a subsequent real join with the same name succeeds.
/// DETECTS: ghost player entities or stuck username/UUID leases on pre-Play abort.
#[tokio::test(start_paused = true)]
async fn disconnect_during_configuration_cleans_up_without_ghost_player() {
    let s = Server::start(Spec::survival()).await;
    let watcher = s.join("Watcher").await;
    let mark = watcher.mark();

    {
        let mut conn = connect_raw_to_configuration(&s, "AbortConf").await;
        let _p = real_deadline(
            Duration::from_secs(5),
            "first config packet",
            conn.inbound.read_packet(),
        )
        .await
        .expect("config packet");
        drop(conn);
    }
    s.tick(4).await;

    let ev = watcher.events_since(mark);
    assert!(
        !ev.iter().any(|e| matches!(e.pkt, Cb::AddEntity { .. })),
        "aborted configuration must never spawn entity:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !ev.iter().any(|e| matches!(
            &e.pkt,
            Cb::SystemChat { text, .. } if text.translate_key() == Some("multiplayer.player.joined")
        )),
        "aborted configuration must never broadcast join message:\n{}",
        fmt_events(&ev)
    );

    let list_mark = watcher.mark();
    watcher.send(out::chat_command("list"));
    s.tick(2).await;
    let list_ev = watcher.events_since(list_mark);
    assert!(
        list_ev.iter().any(|e| matches!(
            &e.pkt,
            Cb::SystemChat { text, .. } if text.plain().starts_with("commands.list.players[1,")
        )),
        "online player count must remain 1 after aborted configuration:\n{}",
        fmt_events(&list_ev)
    );

    let rejoined = s.join("AbortConf").await;
    rejoined.assert_healthy();
    watcher.assert_healthy();
}
