//! Chat validation, unsigned chat delivery, last-seen validation, chat
//! visibility, spam throttling and chat-session decoding (`edge_session`).
//! Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `network/protocol/game/ServerboundChatPacket.java`: message is
//!   `ByteBufCodecs.stringUtf8(256)`; `network/Utf8String.java` `read`
//!   rejects more than `utf8MaxBytes(256)` = 768 bytes and then more than
//!   256 UTF-16 chars (`String.length()`). A decode failure disconnects with
//!   `disconnect.genericReason` (see `edge_session_support::decode_failure`).
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   `handleChat` (1736-1760): `unpackAndApplyLastSeen` first (failure ->
//!   `multiplayer.disconnect.chat_validation_failed`), then `tryHandleChat`
//!   (1886-1896): `isChatMessageIllegal` (`util/StringUtil.java`
//!   `isAllowedChatCharacter`: `ch != 167 && ch >= 32 && ch != 127`, applied to
//!   every UTF-16 char) -> `multiplayer.disconnect.illegal_characters`;
//!   `ChatVisiblity.HIDDEN` sender (not a command) -> SystemChat
//!   `chat.disabled.options` (RED); otherwise `resetLastActionTime` and the
//!   handler runs on the server thread.
//! - `network/chat/SignedMessageChain.java` `Decoder.unsigned`: with
//!   `enforce-secure-profile=false` every message becomes
//!   `PlayerChatMessage.unsigned(profileId, content)` whatever signature,
//!   timestamp or salt the client sent (no ordering check exists for
//!   unsigned chat). `SignedMessageBody.unsigned`: timestamp `Instant.now()`,
//!   salt 0, empty last-seen. `SignedMessageLink.unsigned`: index 0.
//!   `PlayerChatMessage.withUnsignedContent` keeps no unsigned content when
//!   the decorated text equals the literal content (default decorator).
//! - `server/players/PlayerList.java` `broadcastChatMessage` ->
//!   `OutgoingChatMessage.Player` (sender is not `SYSTEM_SENDER`) ->
//!   `ServerPlayer.sendChatMessage` (only `ChatVisiblity.FULL`) ->
//!   `ServerGamePacketListenerImpl.sendPlayerChatMessage` (2038-2057):
//!   `ClientboundPlayerChatPacket(nextChatIndex++, ...)` with
//!   `ChatType.bind(ChatType.CHAT, sender)` (name = sender display name).
//! - `network/chat/LastSeenMessagesValidator.java` (window 20): unsigned
//!   chat never calls `addPending`, so the tracked list is 20 nulls:
//!   `applyOffset` accepts only 0; any acknowledged bit at index < 20 is
//!   "unknown"; a bit set beyond 20 makes `BitSet.length() > 20`;
//!   `LastSeenMessages.Update.verifyChecksum` accepts 0 or
//!   `LastSeenMessages.EMPTY.computeChecksum()` = (byte) 1.
//!   `handleChatAck` applies the same `applyOffset`.
//! - Spam: `util/TickThrottler.java` (`increment` += 20, `tick` -= 1 when
//!   > 0, under threshold while `count < threshold`); chat and command
//!   throttlers are `TickThrottler(20, 20 * 10)` (default
//!   `chat-spam-threshold-seconds` / `command-spam-threshold-seconds` 10).
//!   `detectRateSpam` (1938-1944) increments, then kicks with
//!   `disconnect.spam` unless the player is an operator. Chat increments in
//!   `broadcastChatMessage` *after* broadcasting; commands increment after
//!   `performUnsignedChatCommand` (unknown commands included). The 10th
//!   increment inside one tick reaches 200 -> kick; 9 reach 180.
//! - `ServerGamePacketListenerImpl.handleChatSessionUpdate` decodes
//!   `RemoteChatSession.Data`: `ByteBufCodecs.PUBLIC_KEY` = `byteArray(512)`
//!   then `Crypt.byteToPublicKey`, which throws
//!   `DecoderException("Malformed public key bytes")` for non-X.509 bytes.
use super::edge_session_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{AutoReply, Client, Server, Spec, fmt_events};

fn chat_index(c: &Client) -> Option<i32> {
    c.st()
        .registry_index("minecraft:chat_type", "minecraft:chat")
}

/// Sends `packet` from a fresh client `name` and asserts it is kicked with
/// `reason` while `peer` sees no chat from it.
async fn kicked_by(b: &Backend, peer: &Client, name: &str, packet: Vec<u8>, reason: &str) {
    let c = b.join(name).await;
    settle(b).await;
    let (mark, pm) = (c.mark(), peer.mark());
    c.send(packet);
    wait_for(b, &c, 10, &format!("{name} disconnected"), |st| {
        st.closed.is_some()
    })
    .await;
    pass(b, 2).await;
    assert_kicked(&c, mark, reason);
    let leaked: Vec<_> = player_chats(&peer.events_since(pm))
        .into_iter()
        .filter(|p| p.sender == c.uuid())
        .map(|p| p.content)
        .collect();
    assert!(
        leaked.is_empty(),
        "{name}: rejected chat reached the peer: {leaked:?}"
    );
}

/// Sends `msg` from `c` and waits until `peer` holds a PlayerChat with
/// exactly that content from `c`.
async fn delivered(b: &Backend, c: &Client, peer: &Client, msg: &str) {
    let pm = peer.mark();
    let uuid = c.uuid();
    c.send(chat(msg));
    wait_for(b, peer, 10, &format!("peer receives {msg:?}"), |st| {
        st.events[pm..]
            .iter()
            .filter(|e| e.id == crate::vanilla_likeness::vanilla::play_cb::PLAYER_CHAT)
            .filter_map(|e| decode_player_chat(&e.raw).ok())
            .any(|p| p.sender == uuid && p.content == msg)
    })
    .await;
}

/// VANILLA: `Utf8String.read` with maxLength 256 (module doc).
/// EXPECT: 256 ASCII chars are broadcast unchanged; 257 disconnect with the
/// decoder failure for `serverbound/minecraft:chat`; 128 astral chars
/// (U+1F600, 4 UTF-8 bytes, 2 UTF-16 chars each = 256 chars, 512 bytes) are
/// accepted; 129 of them (258 chars, 516 bytes <= 768) are rejected by the
/// char count; 256 x U+20AC (3 bytes each = exactly 768 bytes) are accepted.
/// DETECTS: counting bytes or code points instead of UTF-16 chars, an
/// off-by-one length check, or closing without the Play Disconnect.
async fn chat_length_boundaries(b: &Backend) {
    let peer = b.join("LenPeer").await;
    let ok = b.join("LenOk").await;
    for msg in [
        "a".repeat(256),
        "\u{1F600}".repeat(128),
        "\u{20AC}".repeat(256),
    ] {
        delivered(b, &ok, &peer, &msg).await;
    }
    ok.assert_healthy();
    kicked_by(
        b,
        &peer,
        "Len257",
        chat(&"a".repeat(257)),
        &decode_failure("chat"),
    )
    .await;
    kicked_by(
        b,
        &peer,
        "LenAstral",
        chat(&"\u{1F600}".repeat(129)),
        &decode_failure("chat"),
    )
    .await;
    peer.assert_healthy();
}

/// VANILLA: `isAllowedChatCharacter` over every UTF-16 char (module doc).
/// EXPECT: U+0000, U+0009 (tab), U+000A (newline), U+001F and U+007F each
/// disconnect with `multiplayer.disconnect.illegal_characters`; U+0020,
/// U+007E, U+0080, U+00A6 and U+00A8 (the neighbours of every rejected
/// range) are broadcast unchanged.
/// DETECTS: trimming/escaping instead of rejecting, rejecting all
/// non-ASCII, or an off-by-one around 32, 127 or 167.
async fn chat_character_boundaries(b: &Backend) {
    let peer = b.join("ChrPeer").await;
    let ok = b.join("ChrOk").await;
    for ch in ['\u{20}', '\u{7e}', '\u{80}', '\u{a6}', '\u{a8}'] {
        delivered(b, &ok, &peer, &format!("x{ch}y")).await;
    }
    ok.assert_healthy();
    for (i, ch) in ['\u{0}', '\u{9}', '\u{a}', '\u{1f}', '\u{7f}']
        .into_iter()
        .enumerate()
    {
        kicked_by(
            b,
            &peer,
            &format!("Chr{i}"),
            chat(&format!("x{ch}y")),
            ILLEGAL,
        )
        .await;
    }
    peer.assert_healthy();
}

/// VANILLA: `tryHandleChat` checks only illegal characters; an empty or
/// whitespace-only message is a legal string and is broadcast.
/// EXPECT: PlayerChat with content "" and with "   " reaches the peer.
/// DETECTS: server-side blank-message filtering (a client-side rule only).
async fn empty_and_blank_chat(b: &Backend) {
    let peer = b.join("BlankPeer").await;
    let c = b.join("Blank").await;
    delivered(b, &c, &peer, "").await;
    delivered(b, &c, &peer, "   ").await;
    c.assert_healthy();
    peer.assert_healthy();
}

/// VANILLA: `handleChatCommand` -> `tryHandleChat(command, true, ...)`: the
/// same character rule applies to commands before parsing.
/// EXPECT: `/me a<U+0000>`, `/me a<U+001F>` and `/me a<U+007F>` disconnect
/// with `illegal_characters` and the peer gets no emote.
/// DETECTS: validating chat but not commands, or parsing first.
async fn command_character_rejections(b: &Backend) {
    let peer = b.join("CmdPeer").await;
    for (i, ch) in ['\u{0}', '\u{1f}', '\u{7f}'].into_iter().enumerate() {
        let pm = peer.mark();
        kicked_by(
            b,
            &peer,
            &format!("CmdChr{i}"),
            out::chat_command(&format!("me a{ch}")),
            ILLEGAL,
        )
        .await;
        let emotes = disguised_chats(&peer.events_since(pm));
        assert!(
            emotes.is_empty(),
            "rejected /me reached the peer: {emotes:?}"
        );
    }
    peer.assert_healthy();
}

/// VANILLA: unsigned delivery path (module doc).
/// EXPECT: a chat sent with a 256-byte signature, timestamp 1234 and salt
/// 0x5A5A5A5A reaches sender and peer as PlayerChat with: sender = the
/// sender's UUID, link index 0, no signature, the content, salt 0, a
/// server timestamp (not 1234), no last-seen entries, no unsigned content,
/// filter PASS_THROUGH (0), chat type `minecraft:chat`, name = the sender's
/// decorated display name, no target. `globalIndex` counts per receiver:
/// 0 then 1 for two messages.
/// DETECTS: relaying client signature/salt/timestamp, signed-looking
/// packets for unsigned chat, a shared or non-incrementing global index,
/// a wrong chat type or an undecorated sender name.
async fn unsigned_player_chat_wire(b: &Backend) {
    let sender = b.join("WireSrc").await;
    let peer = b.join("WirePeer").await;
    let chat_type = chat_index(&peer);
    assert!(chat_type.is_some(), "minecraft:chat missing from registry");
    let (sm, pm) = (sender.mark(), peer.mark());
    sender.send(chat_full(
        "wire_one",
        1234,
        0x5A5A_5A5A,
        Some([9; 256]),
        0,
        [0; 3],
        0,
    ));
    sender.send(chat("wire_two"));
    let uuid = sender.uuid();
    for (who, m) in [(&sender, sm), (&peer, pm)] {
        wait_for(b, who, 10, "two PlayerChat packets", |st| {
            st.events[m..]
                .iter()
                .filter(|e| e.id == crate::vanilla_likeness::vanilla::play_cb::PLAYER_CHAT)
                .count()
                >= 2
        })
        .await;
        let got = player_chats(&who.events_since(m));
        let summary: Vec<_> = got
            .iter()
            .map(|p| {
                (
                    p.global_index,
                    p.sender == uuid,
                    p.index,
                    p.signed,
                    p.content.clone(),
                    p.salt,
                    p.last_seen,
                    p.unsigned.is_some(),
                    p.filter,
                    p.bound.chat_type,
                    p.bound.target.is_some(),
                )
            })
            .collect();
        assert_eq!(
            summary,
            [
                (
                    0,
                    true,
                    0,
                    false,
                    "wire_one".to_owned(),
                    0,
                    0,
                    false,
                    0,
                    chat_type,
                    false
                ),
                (
                    1,
                    true,
                    0,
                    false,
                    "wire_two".to_owned(),
                    0,
                    0,
                    false,
                    0,
                    chat_type,
                    false
                ),
            ],
            "{}: (globalIndex, from sender, link index, signed, content, salt, last seen, unsigned, filter, chat type, target)",
            who.st().name
        );
        assert_ne!(
            got[0].timestamp, 1234,
            "timestamp must be the server's Instant.now()"
        );
        let issues = display_name_issues(&got[0].bound.name.0, "WireSrc", uuid);
        assert!(
            issues.is_empty(),
            "sender name decoration: {issues:?} in {:?}",
            got[0].bound.name
        );
    }
    sender.assert_healthy();
    peer.assert_healthy();
}

/// VANILLA: `SignedMessageChain.Decoder.unsigned` has no timestamp
/// ordering check (only the signed decoder throws `OUT_OF_ORDER_CHAT`).
/// EXPECT: timestamps 2000 then 1000 are both broadcast, in send order, and
/// the sender receives no `chat.disabled.out_of_order_chat` notice.
/// DETECTS: applying signed-chain ordering to unsigned chat.
async fn unsigned_out_of_order_accepted(b: &Backend) {
    let sender = b.join("OrdSrc").await;
    let peer = b.join("OrdPeer").await;
    let (sm, pm) = (sender.mark(), peer.mark());
    sender.send(chat_full("ord_late", 2000, 1, None, 0, [0; 3], 0));
    sender.send(chat_full("ord_early", 1000, 2, None, 0, [0; 3], 0));
    wait_for(b, &peer, 10, "both chats", |st| {
        st.events[pm..]
            .iter()
            .filter(|e| e.id == crate::vanilla_likeness::vanilla::play_cb::PLAYER_CHAT)
            .count()
            >= 2
    })
    .await;
    let got: Vec<_> = player_chats(&peer.events_since(pm))
        .into_iter()
        .map(|p| p.content)
        .collect();
    assert_eq!(got, ["ord_late", "ord_early"]);
    let notices = system_texts(&sender.events_since(sm), false);
    assert!(notices.is_empty(), "sender notices: {notices:?}");
    sender.assert_healthy();
}

/// VANILLA: `LastSeenMessagesValidator.applyUpdate` / `applyOffset` with
/// no tracked signed messages (module doc).
/// EXPECT: accepted: checksum 1 (the empty list's checksum) and a ChatAck
/// with offset 0. Rejected with `chat_validation_failed` (and not
/// broadcast): update offset 1; acknowledged bit 0; only bit 23 set (window
/// length 24 > 20); checksum 2; ChatAck offset 1; ChatAck offset -1.
/// DETECTS: ignoring the last-seen update for unsigned chat, accepting
/// acknowledgements of unknown messages, or rejecting the valid checksum.
async fn last_seen_validation(b: &Backend) {
    let peer = b.join("SeenPeer").await;
    let ok = b.join("SeenOk").await;
    let pm = peer.mark();
    ok.send(chat_full("seen_ck1", 0, 0, None, 0, [0; 3], 1));
    ok.send(chat_ack(0));
    ok.send(chat("seen_after_ack"));
    wait_for(b, &peer, 10, "accepted chats", |st| {
        st.events[pm..]
            .iter()
            .filter(|e| e.id == crate::vanilla_likeness::vanilla::play_cb::PLAYER_CHAT)
            .count()
            >= 2
    })
    .await;
    let got: Vec<_> = player_chats(&peer.events_since(pm))
        .into_iter()
        .map(|p| p.content)
        .collect();
    assert_eq!(got, ["seen_ck1", "seen_after_ack"]);
    ok.assert_healthy();
    let cases: [(&str, Vec<u8>); 6] = [
        ("SeenOff1", chat_full("x", 0, 0, None, 1, [0; 3], 0)),
        ("SeenBit0", chat_full("x", 0, 0, None, 0, [1, 0, 0], 0)),
        ("SeenBit23", chat_full("x", 0, 0, None, 0, [0, 0, 0x80], 0)),
        ("SeenCk2", chat_full("x", 0, 0, None, 0, [0; 3], 2)),
        ("SeenAck1", chat_ack(1)),
        ("SeenAckNeg", chat_ack(-1)),
    ];
    for (name, packet) in cases {
        kicked_by(b, &peer, name, packet, CHAT_VALIDATION).await;
    }
    peer.assert_healthy();
}

/// VANILLA: `tryHandleChat` HIDDEN branch; `ServerPlayer.acceptsChatMessages`
/// (FULL only) and `acceptsSystemMessages(false)` (not HIDDEN);
/// `handleClientInformation` -> `updateOptions` sets `chatVisibility`.
/// EXPECT: a HIDDEN sender's chat yields only SystemChat
/// `chat.disabled.options` (color red) to the sender and nothing to others;
/// its `/me` still runs and reaches FULL players but not itself (HIDDEN) or
/// a SYSTEM player; the SYSTEM player gets no PlayerChat from a FULL
/// player's chat but still gets the system join message of a new player,
/// which the HIDDEN player does not get.
/// DETECTS: ignoring ChatVisiblity, dropping commands of HIDDEN players,
/// or delivering player chat to SYSTEM-only clients.
async fn chat_visibility(b: &Backend) {
    let hidden = b.join("VisHidden").await;
    let system = b.join("VisSystem").await;
    let full = b.join("VisFull").await;
    hidden.send(client_info(Info {
        chat: 2,
        ..Info::default()
    }));
    system.send(client_info(Info {
        chat: 1,
        ..Info::default()
    }));
    settle(b).await;
    pass(b, 2).await;
    let marks = (hidden.mark(), system.mark(), full.mark());
    hidden.send(chat("vis_hidden_chat"));
    wait_for(b, &hidden, 10, "chat.disabled.options", |st| {
        st.events[marks.0..].iter().any(|e| {
            matches!(&e.pkt, Cb::SystemChat { text, .. } if text.plain() == "chat.disabled.options")
        })
    })
    .await;
    let reply: Vec<_> = hidden
        .events_since(marks.0)
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, overlay } => {
                Some((text.plain(), color(&text.0).map(str::to_owned), *overlay))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        reply,
        [(
            "chat.disabled.options".to_owned(),
            Some("red".to_owned()),
            false
        )]
    );
    pass(b, 2).await;
    for (who, m) in [(&system, marks.1), (&full, marks.2)] {
        let got = player_chats(&who.events_since(m));
        assert!(got.is_empty(), "HIDDEN sender's chat leaked: {got:?}");
    }
    let marks = (hidden.mark(), system.mark(), full.mark());
    hidden.send(out::chat_command("me vis_emote"));
    wait_for(b, &full, 10, "emote reaches FULL", |st| {
        st.events[marks.2..]
            .iter()
            .any(|e| e.id == crate::vanilla_likeness::vanilla::play_cb::DISGUISED_CHAT)
    })
    .await;
    pass(b, 2).await;
    let n = |c: &Client, m| disguised_chats(&c.events_since(m)).len();
    assert_eq!(
        (n(&hidden, marks.0), n(&system, marks.1), n(&full, marks.2)),
        (0, 0, 1),
        "/me from a HIDDEN player reaches (hidden, system, full)"
    );
    let marks = (hidden.mark(), system.mark());
    full.send(chat("vis_full_chat"));
    pass(b, 3).await;
    assert!(
        player_chats(&system.events_since(marks.1)).is_empty()
            && player_chats(&hidden.events_since(marks.0)).is_empty(),
        "player chat delivered to SYSTEM/HIDDEN client"
    );
    let marks = (hidden.mark(), system.mark());
    let _late = b.join("VisLate").await;
    wait_for(b, &system, 10, "join message to SYSTEM", |st| {
        st.events[marks.1..].iter().any(|e| {
            matches!(&e.pkt, Cb::SystemChat { text, .. } if text.translate_key() == Some("multiplayer.player.joined"))
        })
    })
    .await;
    pass(b, 2).await;
    let hidden_sys = system_texts(&hidden.events_since(marks.0), false);
    assert!(
        hidden_sys.is_empty(),
        "HIDDEN got system chat: {hidden_sys:?}"
    );
    hidden.assert_healthy();
    system.assert_healthy();
}

/// Sends `n` chat packets (or commands) from a fresh client in one burst.
async fn burst(b: &Backend, name: &str, n: usize, commands: bool) -> Client {
    let c = b.join(name).await;
    settle(b).await;
    let packets: Vec<Vec<u8>> = (0..n)
        .map(|i| {
            if commands {
                out::chat_command(&format!("nosuchcommand{i}"))
            } else {
                chat(&format!("{name}_{i}"))
            }
        })
        .collect();
    c.send_all(packets);
    settle(b).await;
    pass(b, 3).await;
    c
}

/// VANILLA: chat spam throttle (module doc).
/// EXPECT: 9 chats in one burst: all 9 broadcast, no kick. 10 chats: all 10
/// broadcast (the check runs after broadcasting), then
/// Disconnect(`disconnect.spam`). Commands: 9 unknown commands, no kick; 10
/// -> `disconnect.spam`. 9 chats + 9 commands in one burst: no kick (two
/// independent throttlers).
/// DETECTS: a different increment/threshold, `>` instead of `>=`, dropping
/// the 10th message, sharing one budget for chat and commands, or not
/// counting failed commands.
/// LIMITS: stock processes the burst in real time; a tick boundary inside
/// the burst would decrement once (then rerun the witness).
async fn spam_thresholds(b: &Backend) {
    let peer = b.join("SpamPeer").await;
    let pm = peer.mark();
    let nine = burst(b, "Spam9", 9, false).await;
    assert_connected(&nine, 0);
    let pm10 = peer.mark();
    let ten = burst(b, "Spam10", 10, false).await;
    wait_for(b, &ten, 10, "Spam10 kicked", |st| st.closed.is_some()).await;
    assert_kicked(&ten, 0, SPAM);
    let from = |m, who: &Client| {
        player_chats(&peer.events_since(m))
            .into_iter()
            .filter(|p| p.sender == who.uuid())
            .count()
    };
    assert_eq!(from(pm, &nine), 9, "all nine chats broadcast");
    assert_eq!(
        from(pm10, &ten),
        10,
        "the 10th chat is broadcast before the kick"
    );
    let c9 = burst(b, "Cmd9", 9, true).await;
    assert_connected(&c9, 0);
    let c10 = burst(b, "Cmd10", 10, true).await;
    wait_for(b, &c10, 10, "Cmd10 kicked", |st| st.closed.is_some()).await;
    assert_kicked(&c10, 0, SPAM);
    let both = b.join("SpamBoth").await;
    settle(b).await;
    let mut packets: Vec<Vec<u8>> = Vec::new();
    for i in 0..9 {
        packets.push(chat(&format!("both_{i}")));
        packets.push(out::chat_command(&format!("nosuchcommand{i}")));
    }
    both.send_all(packets);
    settle(b).await;
    pass(b, 3).await;
    assert_connected(&both, 0);
    peer.assert_healthy();
}

/// VANILLA: `detectRateSpam` skips the kick for `PlayerList.isOp`.
/// EXPECT: an operator's burst of 12 chats is fully broadcast and does not
/// disconnect.
/// DETECTS: kicking operators for chat volume.
async fn spam_operator_exempt(b: &Backend) {
    let peer = b.join("OpSpamPeer").await;
    let c = b.join("OpSpam").await;
    op(b, &c, "OpSpam").await;
    let (cm, pm) = (c.mark(), peer.mark());
    c.send_all((0..12).map(|i| chat(&format!("op_{i}"))).collect());
    wait_for(b, &peer, 10, "12 operator chats", |st| {
        st.events[pm..]
            .iter()
            .filter(|e| e.id == crate::vanilla_likeness::vanilla::play_cb::PLAYER_CHAT)
            .count()
            >= 12
    })
    .await;
    pass(b, 3).await;
    assert_connected(&c, cm);
}

/// VANILLA: `ServerboundChatSessionUpdatePacket` decoding (module doc);
/// `FriendlyByteBuf.readByteArray(512)` rejects a 513-byte key.
/// EXPECT: 16 zero bytes as a public key and a 513-byte key both disconnect
/// with the decoder failure for `serverbound/minecraft:chat_session_update`.
/// DETECTS: accepting malformed profile keys or skipping the packet.
/// LIMITS: a well-formed key's signature check depends on the Mojang
/// services key set fetched at stock start-up (ENV), so it is not tested.
async fn chat_session_malformed_key(b: &Backend) {
    let peer = b.join("KeyPeer").await;
    kicked_by(
        b,
        &peer,
        "KeyJunk",
        chat_session(&[0; 16], &[1; 8]),
        &decode_failure("chat_session_update"),
    )
    .await;
    kicked_by(
        b,
        &peer,
        "KeyLong",
        chat_session(&[0x30; 513], &[1; 8]),
        &decode_failure("chat_session_update"),
    )
    .await;
}

dual! {
    chat_length_256_utf16_chars_accepted_257_rejected
        / stock_chat_length_256_utf16_chars_accepted_257_rejected => chat_length_boundaries();
    chat_illegal_character_boundaries_disconnect_and_neighbours_broadcast
        / stock_chat_illegal_character_boundaries_disconnect_and_neighbours_broadcast => chat_character_boundaries();
    empty_and_whitespace_chat_is_broadcast
        / stock_empty_and_whitespace_chat_is_broadcast => empty_and_blank_chat();
    command_control_and_delete_characters_disconnect_before_dispatch
        / stock_command_control_and_delete_characters_disconnect_before_dispatch => command_character_rejections();
    unsigned_chat_is_player_chat_with_server_body_and_per_receiver_index
        / stock_unsigned_chat_is_player_chat_with_server_body_and_per_receiver_index => unsigned_player_chat_wire();
    unsigned_chat_with_decreasing_timestamps_is_accepted_in_order
        / stock_unsigned_chat_with_decreasing_timestamps_is_accepted_in_order => unsigned_out_of_order_accepted();
    last_seen_update_and_chat_ack_validation_for_unsigned_chat
        / stock_last_seen_update_and_chat_ack_validation_for_unsigned_chat => last_seen_validation();
    chat_visibility_hidden_and_system_filter_chat_and_system_messages
        / stock_chat_visibility_hidden_and_system_filter_chat_and_system_messages => chat_visibility();
    chat_and_command_spam_kick_on_tenth_in_one_tick
        / stock_chat_and_command_spam_kick_on_tenth_in_one_tick => spam_thresholds();
    operator_chat_burst_is_not_kicked_for_spam
        / stock_operator_chat_burst_is_not_kicked_for_spam => spam_operator_exempt();
    chat_session_update_with_malformed_public_key_disconnects
        / stock_chat_session_update_with_malformed_public_key_disconnects => chat_session_malformed_key();
}

/// VANILLA: `TickThrottler.tick` decrements once per connection tick.
/// EXPECT: 9 chats (180), one tick (179), then 1 chat (199) -> no kick; one
/// more chat in the same tick (219) -> `disconnect.spam`.
/// DETECTS: no decay, decay faster than 1/tick, or a reset per message.
/// LIMITS: SmolMC only (virtual ticks); stock ticks its connections in real
/// time.
#[tokio::test(start_paused = true)]
async fn chat_spam_counter_decays_one_per_tick() {
    let server = Server::start(Spec::survival()).await;
    let c = server.join("Decay").await;
    let mark = c.mark();
    c.send_all((0..9).map(|i| chat(&format!("d{i}"))).collect());
    server.settle().await;
    server.tick(1).await;
    c.send(chat("d9"));
    server.settle().await;
    server.tick(1).await;
    assert_connected(&c, mark);
    c.send_all(vec![chat("d10"), chat("d11")]);
    server.settle().await;
    server.tick(1).await;
    assert_kicked(&c, mark, SPAM);
}

/// VANILLA: `ServerGamePacketListenerImpl` constructor builds the command
/// throttler before `restartClientLoadTimerAfterRespawn`; chat is not gated
/// by `hasClientLoaded` (only movement/interaction handlers are).
/// EXPECT: a client that never sends PlayerLoaded can still chat; the peer
/// receives the PlayerChat.
/// DETECTS: blocking chat until the client-loaded handshake.
#[tokio::test(start_paused = true)]
async fn chat_is_not_gated_by_client_loaded() {
    let server = Server::start(Spec::survival()).await;
    let peer = server.join("GatePeer").await;
    let c = server
        .connect(
            "GateChat",
            AutoReply {
                player_loaded: false,
                ..AutoReply::default()
            },
        )
        .await;
    server.until(&c, 20, "login", |st| st.entity != 0).await;
    let pm = peer.mark();
    c.send(chat("before_loaded"));
    server.settle().await;
    server.tick(2).await;
    let got: Vec<_> = player_chats(&peer.events_since(pm))
        .into_iter()
        .map(|p| p.content)
        .collect();
    assert_eq!(
        got,
        ["before_loaded"],
        "{}",
        fmt_events(&peer.events_since(pm))
    );
    c.assert_healthy();
}
