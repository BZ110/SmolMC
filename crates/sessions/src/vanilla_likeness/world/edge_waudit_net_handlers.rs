//! Serverbound Play handlers that had no test (World audit, fork 5).
//! Status: awaiting independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/network/ServerGamePacketListenerImpl.java`:
//!   `handleChangeDifficulty` 2420-2427 and `handleLockDifficulty`
//!   2440-2445 (GAMEMASTERS permission or singleplayer owner; a dedicated
//!   server has no owner) → `MinecraftServer.setDifficulty(d, false)`
//!   1425-1431 (ignored while locked) / `setDifficultyLocked` 1448-1451;
//!   both send `ClientboundChangeDifficultyPacket(difficulty, locked)` to
//!   every player (`sendDifficultyUpdate` 1453-1457), even when unchanged.
//! - `handleSetGameRule` 861-897: GAMEMASTERS only; unknown rule keys and
//!   values that `GameRule.deserialize` rejects are skipped;
//!   `GameRules.set` (130-140) has no unchanged check and calls
//!   `onGameRuleChanged`, then `commands.gamerule.set` [`rule.id()` short
//!   id, serialized value] goes to every operator.
//! - `MinecraftServer.onGameRuleChanged` 2376-2386: `reduced_debug_info`
//!   sends `EntityEvent(player, 22 | 23)` to every player.
//! - `handleTeleportToEntityPacket` 1667-1683: spectators only; teleports to
//!   the entity's position and rotation with no relatives
//!   (`ServerPlayer.teleportTo` 1897-1914).
//! - `handleSpectatorAction` 2165-2182: loaded spectator, target inside the
//!   border, `isWithinEntityInteractionRange(box, 3.0)` (3.0 + 3.0 = 6
//!   blocks from the eye) and pickable → `ServerPlayer.setCamera`
//!   2108-2129: teleport to the target, then `ClientboundSetCameraPacket`.
//! - `handleEntityTagQuery` 1160-1188 / `handleBlockEntityTagQuery`
//!   1212-1220: GAMEMASTERS only; unknown entity → nothing; a block
//!   without block entity → `ClientboundTagQueryPacket(tx, null)`;
//!   `Entity.saveWithoutId`, `BlockEntity.saveWithoutMetadata` (no `id`,
//!   `x`, `y`, `z`).
//! - `handleSeenAdvancements` 607-618 → `PlayerAdvancements.setSelectedTab`
//!   340-352: only a root with a display is selected, anything else
//!   selects null; a packet is sent only when the selection changes;
//!   unknown ids and CLOSED_SCREEN do nothing.
//! - `handleConfigurationAcknowledged` 2477-2483 throws
//!   `IllegalStateException("Client acknowledged config, but none was
//!   requested")` on the network thread → `Connection.exceptionCaught`
//!   sends `disconnect.genericReason` ["Internal Exception: " + cause].
//! - `server/network/ServerCommonPacketListenerImpl.java`: `handlePong` and
//!   `handleCustomPayload` are empty; `handleCustomClickAction` only logs
//!   (`MinecraftServer.handleCustomClickAction` 2336-2338);
//!   `handleResourcePackResponse` disconnects only for DECLINED while a
//!   required server pack is configured (none here); `handleCookieResponse`
//!   119-121 always disconnects with
//!   `multiplayer.disconnect.unexpected_query_response`.
//! - `network/protocol/common/ServerboundCustomPayloadPacket.java`:
//!   `DiscardedPayload.codec(id, 32767)` rejects a body > 32767 bytes;
//!   `ServerboundCustomClickActionPacket`: `NbtAccounter(32768, 16)`,
//!   `NbtAccounter.pushDepth` 50-56 rejects a 17th nested compound. A body
//!   decoding failure becomes `DecoderException("Failed to decode packet
//!   'serverbound/minecraft:<type>'")` (`network/codec/IdDispatchCodec.java`
//!   27-44).
//! - `handleDebugSubscriptionRequest` 2492-2495 stores the request;
//!   `ServerPlayer.debugSubscriptions` 2469-2471 is empty unless
//!   `ServerDebugSubscribers.hasRequiredPermissions` (operator);
//!   `RemoteSampleLogger.useSample` broadcasts
//!   `ClientboundDebugSamplePacket(long[4], TICK_TIME)` each tick to
//!   subscribers of `dedicated_server_tick_time`
//!   (`DedicatedServer` 247, 866-869; `TpsDebugDimensions` has 4 values).
//! - `handleSignedChatCommand` 1782-1813: with no argument signatures,
//!   `collectUnsignedArguments` runs the command (unsigned decoder,
//!   `enforce-secure-profile=false`); a signature for an argument the
//!   command does not have → `createSignedArgumentMismatchException` →
//!   `handleMessageDecodeFailure`: red `chat.disabled.invalid_command_signature`,
//!   command not run.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Nbt;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

use super::edge_cmds_support::{dual, idle, op, run_key, wait_events};
use super::edge_session_support::{position, uuid_ints};
use super::edge_social_support::{args, chats, key_matches, place, set_mode};
use super::edge_waudit_net_support::*;

async fn join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    c
}

fn player_positions(ev: &[Event]) -> Vec<([f64; 3], f32, f32, i32, [f64; 3])> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition {
                pos,
                vel,
                yaw,
                pitch,
                relatives,
                ..
            } => Some((pos, yaw, pitch, relatives, vel)),
            _ => None,
        })
        .collect()
}

async fn wait_disconnect(b: &Backend, c: &Client, mark: usize) -> Vec<String> {
    wait_events(b, c, mark, 40, "Play Disconnect", |ev| {
        ev.iter().any(|e| matches!(e.pkt, Cb::Disconnect { .. }))
    })
    .await;
    c.events_since(mark)
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect()
}

fn decode_failure(packet: &str) -> String {
    format!(
        "disconnect.genericReason[Internal Exception: io.netty.handler.codec.DecoderException: Failed to decode packet 'serverbound/minecraft:{packet}']"
    )
}

// ---------------------------------------------------------------------------
// Difficulty
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`handleChangeDifficulty`, `handleLockDifficulty`:
///   permission GAMEMASTERS or singleplayer owner).
/// EXPECT: a non-operator's ChangeDifficulty(hard) and LockDifficulty(true)
///   produce no ChangeDifficulty packet (checked with the UseItemOn sentinel)
///   and no disconnect.
/// DETECTS: unprivileged players changing or locking the difficulty.
async fn difficulty_non_operator(b: &Backend) {
    let c = join(b, "DiffPlain").await;
    let m = c.mark();
    c.send(change_difficulty(3));
    c.send(lock_difficulty(true));
    let ev = sync(b, &c, m).await;
    assert!(
        difficulties(&ev).is_empty(),
        "non-operator difficulty packets must be ignored:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`setDifficulty(d, false)` honours the lock;
///   `setDifficultyLocked`; `sendDifficultyUpdate` to every player).
/// EXPECT: operator ChangeDifficulty(hard) → both players get (3, false);
///   LockDifficulty(true) → (3, true); ChangeDifficulty(peaceful) while
///   locked → nothing; LockDifficulty(false) → (3, false); repeating
///   LockDifficulty(false) → (3, false) again (no unchanged check).
/// DETECTS: ignoring the lock, broadcasting only to the sender, missing
///   lock flag, suppressing the unchanged resend.
async fn difficulty_operator_and_lock(b: &Backend) {
    let o = join(b, "DiffOp").await;
    op(b, &o).await;
    let p = join(b, "DiffPeer").await;
    let steps: [(Vec<u8>, Vec<(i32, bool)>); 5] = [
        (change_difficulty(3), vec![(3, false)]),
        (lock_difficulty(true), vec![(3, true)]),
        (change_difficulty(0), vec![]),
        (lock_difficulty(false), vec![(3, false)]),
        (lock_difficulty(false), vec![(3, false)]),
    ];
    for (i, (pkt, want)) in steps.into_iter().enumerate() {
        let mo = o.mark();
        let mp = p.mark();
        o.send(pkt);
        let ev = sync(b, &o, mo).await;
        assert_eq!(
            difficulties(&ev),
            want,
            "step {i}: operator\n{}",
            fmt_events(&ev)
        );
        let pev = sync(b, &p, mp).await;
        assert_eq!(
            difficulties(&pev),
            want,
            "step {i}: peer\n{}",
            fmt_events(&pev)
        );
    }
    o.assert_healthy();
    p.assert_healthy();
}

// ---------------------------------------------------------------------------
// SetGameRule
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`handleSetGameRule` requires GAMEMASTERS).
/// EXPECT: a non-operator's SetGameRule(reduced_debug_info = true) changes
///   nothing: no EntityEvent 22 and no message before the sentinel.
/// DETECTS: unprivileged game-rule changes through the packet.
async fn set_game_rule_non_operator(b: &Backend) {
    let c = join(b, "RulePlain").await;
    let m = c.mark();
    c.send(set_game_rule(&[("minecraft:reduced_debug_info", "true")]));
    let ev = sync(b, &c, m).await;
    let me = c.entity();
    assert!(
        entity_events(&ev, me).is_empty() && chats(&ev).is_empty(),
        "non-operator SetGameRule must do nothing:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`handleSetGameRule`, `setGameRuleValue`,
///   `broadcastGameRuleChangeToOperators`, `onGameRuleChanged`).
/// EXPECT: (1) operator sets reduced_debug_info=true: the operator gets
///   EntityEvent(self, 22) then `commands.gamerule.set`
///   ["reduced_debug_info", "true"]; the non-operator peer gets
///   EntityEvent(self, 22) and no message. (2) one packet with
///   reduced_debug_info=false, an unknown rule and keep_inventory="maybe":
///   only the first entry applies (EntityEvent 23 + one message with
///   "false"). (3) repeating false (unchanged) still sends 23 and the
///   message.
/// DETECTS: missing operator echo, echo to non-operators, aborting the
///   whole packet on a bad entry, an unchanged check the packet path does
///   not have.
async fn set_game_rule_operator(b: &Backend) {
    let o = join(b, "RuleOp").await;
    op(b, &o).await;
    let p = join(b, "RulePeer").await;
    let (oe, pe) = (o.entity(), p.entity());
    let cases: [(Vec<u8>, i8, &str); 3] = [
        (
            set_game_rule(&[("minecraft:reduced_debug_info", "true")]),
            22,
            "true",
        ),
        (
            set_game_rule(&[
                ("minecraft:reduced_debug_info", "false"),
                ("minecraft:no_such_rule", "1"),
                ("minecraft:keep_inventory", "maybe"),
            ]),
            23,
            "false",
        ),
        (
            set_game_rule(&[("minecraft:reduced_debug_info", "false")]),
            23,
            "false",
        ),
    ];
    for (i, (pkt, event, value)) in cases.into_iter().enumerate() {
        let mo = o.mark();
        let mp = p.mark();
        o.send(pkt);
        let ev = sync(b, &o, mo).await;
        assert_eq!(
            entity_events(&ev, oe),
            vec![event],
            "case {i}: operator EntityEvent\n{}",
            fmt_events(&ev)
        );
        let texts = chats(&ev);
        assert_eq!(
            texts.len(),
            1,
            "case {i}: one operator message\n{}",
            fmt_events(&ev)
        );
        assert!(
            key_matches(&texts[0], "commands.gamerule.set")
                && args(&texts[0]) == ["reduced_debug_info", value],
            "case {i}: message {:?}",
            texts[0]
        );
        let ee = ev
            .iter()
            .position(|e| matches!(e.pkt, Cb::EntityEvent { .. }))
            .unwrap();
        let ce = ev
            .iter()
            .position(|e| matches!(e.pkt, Cb::SystemChat { .. }))
            .unwrap();
        assert!(ee < ce, "case {i}: EntityEvent precedes the message");
        let pev = sync(b, &p, mp).await;
        assert_eq!(
            entity_events(&pev, pe),
            vec![event],
            "case {i}: peer EntityEvent\n{}",
            fmt_events(&pev)
        );
        assert!(
            chats(&pev).is_empty(),
            "case {i}: peer gets no message\n{}",
            fmt_events(&pev)
        );
    }
    o.assert_healthy();
    p.assert_healthy();
}

// ---------------------------------------------------------------------------
// Spectator teleport and camera
// ---------------------------------------------------------------------------

const TARGET: [f64; 3] = [3.5, 64.0, 5.5];

/// VANILLA: module docs (`handleTeleportToEntityPacket`; teleport to the
///   entity's x/y/z and yRot/xRot, `Set.of()` relatives).
/// EXPECT: a survival player's TeleportToEntity → no PlayerPosition; a
///   spectator's TeleportToEntity with an unknown UUID → none; with the
///   target's UUID → PlayerPosition (3.5, 64, 5.5), yaw 90, pitch 10,
///   relatives 0, velocity 0.
/// DETECTS: non-spectator teleports, teleporting to the wrong place or
///   keeping the spectator's rotation.
async fn teleport_to_entity_paths(b: &Backend) {
    let t = join(b, "TpTarget").await;
    let s = join(b, "TpSpec").await;
    place(b, &t, "TpTarget", TARGET, true).await;
    t.send_all(vec![
        out::move_pos_rot(TARGET, 90.0, 10.0, true),
        out::client_tick_end(),
    ]);
    idle(b, 3).await;
    let t_uuid = t.st().uuid;
    let s_uuid = s.st().uuid;

    let m = t.mark();
    t.send(teleport_to_entity(s_uuid));
    let ev = sync(b, &t, m).await;
    assert!(
        player_positions(&ev).is_empty(),
        "survival sender must not teleport:\n{}",
        fmt_events(&ev)
    );

    set_mode(b, &s, "TpSpec", 3).await;
    let m = s.mark();
    s.send(teleport_to_entity([0x5a; 16]));
    let ev = sync(b, &s, m).await;
    assert!(
        player_positions(&ev).is_empty(),
        "unknown UUID must do nothing:\n{}",
        fmt_events(&ev)
    );

    let m = s.mark();
    s.send(teleport_to_entity(t_uuid));
    let ev = wait_events(b, &s, m, 10, "PlayerPosition", |ev| {
        !player_positions(ev).is_empty()
    })
    .await;
    assert_eq!(
        player_positions(&ev)[0],
        (TARGET, 90.0, 10.0, 0, [0.0; 3]),
        "spectator teleport to the target:\n{}",
        fmt_events(&ev)
    );
    s.assert_healthy();
    t.assert_healthy();
}

/// VANILLA: module docs (`handleSpectatorAction`, `setCamera`).
/// EXPECT: a survival sender → nothing; a spectator at (0.5, 64, 0.5)
///   targeting a player 11.7 blocks away (> 6) → nothing; targeting a
///   player at (2.5, 64, 0.5) (1.7 blocks) → PlayerPosition at the target
///   then SetCamera(target id).
/// DETECTS: camera changes for non-spectators or out of range, a missing
///   teleport before the camera packet.
async fn spectator_action_camera(b: &Backend) {
    let near = join(b, "CamNear").await;
    let far = join(b, "CamFar").await;
    let s = join(b, "CamSpec").await;
    place(b, &near, "CamNear", [2.5, 64.0, 0.5], true).await;
    place(b, &far, "CamFar", [1.5, 64.0, 3.5], true).await;

    let m = near.mark();
    near.send(spectator_action(Some(far.entity())));
    let ev = sync(b, &near, m).await;
    assert!(
        cameras(&ev).is_empty(),
        "survival sender gets no camera:\n{}",
        fmt_events(&ev)
    );

    place(b, &far, "CamFar", [12.5, 64.0, 0.5], true).await;
    set_mode(b, &s, "CamSpec", 3).await;
    place(b, &s, "CamSpec", [0.5, 64.0, 0.5], false).await;
    let m = s.mark();
    s.send(spectator_action(Some(far.entity())));
    let ev = sync(b, &s, m).await;
    assert!(
        cameras(&ev).is_empty() && player_positions(&ev).is_empty(),
        "target out of range (11.7 > 6) must be ignored:\n{}",
        fmt_events(&ev)
    );

    let m = s.mark();
    s.send(spectator_action(Some(near.entity())));
    let ev = wait_events(b, &s, m, 10, "SetCamera", |ev| !cameras(ev).is_empty()).await;
    assert_eq!(cameras(&ev), vec![near.entity()], "camera target");
    let pp = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::PlayerPosition { .. }));
    let sc = ev.iter().position(|e| e.id == cb::SET_CAMERA);
    assert!(
        pp.is_some() && pp < sc && player_positions(&ev)[0].0 == [2.5, 64.0, 0.5],
        "PlayerPosition to the target precedes SetCamera:\n{}",
        fmt_events(&ev)
    );
    s.assert_healthy();
}

// ---------------------------------------------------------------------------
// Tag queries
// ---------------------------------------------------------------------------

fn doubles(n: Option<&Nbt>) -> Vec<f64> {
    match n {
        Some(Nbt::List(v)) => v
            .iter()
            .map(|x| match x {
                Nbt::Double(d) => *d,
                o => panic!("not a double: {o:?}"),
            })
            .collect(),
        o => panic!("not a list: {o:?}"),
    }
}

/// VANILLA: module docs (`handleEntityTagQuery`, `handleBlockEntityTagQuery`).
/// EXPECT: operator: entity query tx 5 for the peer → TagQuery(5, compound)
///   with `UUID` = the peer's UUID ints, `Pos` = [4.5, 64.0, 8.5] and no
///   `id`; tx 6 for an unknown entity → nothing; block query tx 8 at an
///   air block → TagQuery(8, End); after placing a named chest, tx 9 →
///   compound with `CustomName` and without `id`, `x`, `y`, `z`.
///   Non-operator: entity and block queries → nothing.
/// DETECTS: missing permission gate, replying for unknown entities,
///   leaking block-entity metadata, ignoring the transaction id.
async fn tag_queries_paths(b: &Backend) {
    let o = join(b, "TagOp").await;
    op(b, &o).await;
    let p = join(b, "TagPeer").await;
    place(b, &p, "TagPeer", [4.5, 64.0, 8.5], true).await;
    idle(b, 3).await;

    let m = o.mark();
    o.send(entity_tag_query(5, p.entity()));
    let ev = wait_events(b, &o, m, 10, "TagQuery 5", |ev| has(ev, cb::TAG_QUERY)).await;
    let q = tag_queries(&ev);
    assert_eq!(q.len(), 1, "one TagQuery:\n{}", fmt_events(&ev));
    let (tx, tag) = &q[0];
    assert_eq!(*tx, 5);
    assert_eq!(
        tag.get("UUID"),
        Some(&Nbt::IntArray(uuid_ints(p.st().uuid))),
        "UUID"
    );
    assert_eq!(doubles(tag.get("Pos")), vec![4.5, 64.0, 8.5], "Pos");
    assert!(tag.get("id").is_none(), "saveWithoutId: no id");

    let m = o.mark();
    o.send(entity_tag_query(6, 987_654));
    let ev = sync(b, &o, m).await;
    assert!(
        tag_queries(&ev).is_empty(),
        "unknown entity: no reply\n{}",
        fmt_events(&ev)
    );

    let m = o.mark();
    o.send(block_entity_tag_query(8, [5, 64, 5]));
    let ev = wait_events(b, &o, m, 10, "TagQuery 8", |ev| has(ev, cb::TAG_QUERY)).await;
    assert_eq!(
        tag_queries(&ev),
        vec![(8, Nbt::End)],
        "no block entity → null tag"
    );

    run_key(
        b,
        &o,
        "setblock 5 64 5 minecraft:chest{CustomName:\"Box\"}",
        "commands.setblock.success",
    )
    .await;
    let m = o.mark();
    o.send(block_entity_tag_query(9, [5, 64, 5]));
    let ev = wait_events(b, &o, m, 10, "TagQuery 9", |ev| has(ev, cb::TAG_QUERY)).await;
    let q = tag_queries(&ev);
    assert_eq!(q.len(), 1);
    assert_eq!(q[0].0, 9);
    let tag = &q[0].1;
    assert!(
        tag.get("CustomName").is_some()
            && ["id", "x", "y", "z"].iter().all(|k| tag.get(k).is_none()),
        "saveWithoutMetadata: CustomName, no id/x/y/z: {tag:?}"
    );

    let m = p.mark();
    p.send(entity_tag_query(7, o.entity()));
    p.send(block_entity_tag_query(10, [5, 64, 5]));
    let ev = sync(b, &p, m).await;
    assert!(
        tag_queries(&ev).is_empty(),
        "non-operator: no reply\n{}",
        fmt_events(&ev)
    );
    o.assert_healthy();
    p.assert_healthy();
}

// ---------------------------------------------------------------------------
// Advancement tabs
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`handleSeenAdvancements`, `setSelectedTab`).
/// EXPECT, one step at a time: OPENED_TAB story/root → [Some(story/root)];
///   story/root again → []; story/mine_stone (not a root) → [None];
///   unknown id → []; CLOSED_SCREEN → []; adventure/root →
///   [Some(adventure/root)].
/// DETECTS: selecting non-root advancements, resending unchanged tabs,
///   reacting to unknown ids or CLOSED_SCREEN.
async fn seen_advancements_tabs(b: &Backend) {
    let c = join(b, "TabUser").await;
    let steps: [(Option<&str>, Vec<Option<String>>); 6] = [
        (
            Some("minecraft:story/root"),
            vec![Some("minecraft:story/root".into())],
        ),
        (Some("minecraft:story/root"), vec![]),
        (Some("minecraft:story/mine_stone"), vec![None]),
        (Some("minecraft:no_such_tab"), vec![]),
        (None, vec![]),
        (
            Some("minecraft:adventure/root"),
            vec![Some("minecraft:adventure/root".into())],
        ),
    ];
    for (i, (tab, want)) in steps.into_iter().enumerate() {
        let m = c.mark();
        c.send(seen_advancements(tab));
        let ev = sync(b, &c, m).await;
        assert_eq!(
            selected_tabs(&ev),
            want,
            "step {i} ({tab:?})\n{}",
            fmt_events(&ev)
        );
    }
    c.assert_healthy();
}

// ---------------------------------------------------------------------------
// Common-listener packets
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`handleConfigurationAcknowledged` throws when no
///   configuration was requested; `Connection.exceptionCaught`).
/// EXPECT: Disconnect `disconnect.genericReason` ["Internal Exception:
///   java.lang.IllegalStateException: Client acknowledged config, but none
///   was requested"], then the connection closes.
/// DETECTS: entering configuration unasked, ignoring the packet.
async fn configuration_ack_in_play(b: &Backend) {
    let c = join(b, "CfgAck").await;
    let m = c.mark();
    c.send(configuration_acknowledged());
    let reasons = wait_disconnect(b, &c, m).await;
    assert_eq!(
        reasons,
        [
            "disconnect.genericReason[Internal Exception: java.lang.IllegalStateException: Client acknowledged config, but none was requested]"
        ],
    );
}

/// VANILLA: module docs (`handleCookieResponse` 119-121).
/// EXPECT: an unrequested CookieResponse (with or without payload) →
///   Disconnect `multiplayer.disconnect.unexpected_query_response`.
/// DETECTS: accepting unsolicited cookie data.
async fn cookie_response_unexpected(b: &Backend) {
    for (name, payload) in [("CookieA", None), ("CookieB", Some(&[1u8, 2, 3][..]))] {
        let c = join(b, name).await;
        let m = c.mark();
        c.send(cookie_response("vl:cookie", payload));
        let reasons = wait_disconnect(b, &c, m).await;
        assert_eq!(
            reasons,
            ["multiplayer.disconnect.unexpected_query_response"],
            "{name}"
        );
    }
}

/// VANILLA: module docs (`handlePong`, `handleCustomPayload` empty;
///   `handleResourcePackResponse` with no required pack; custom click with
///   no payload only logs).
/// EXPECT: Pong 7, CustomPayload `vl:test` with 4 bytes, ResourcePack
///   DECLINED (1) and SUCCESSFULLY_LOADED (0) for an unknown pack, and
///   CustomClickAction `vl:click` without payload: no reply and no
///   disconnect before the sentinel.
/// DETECTS: kicking for ignorable packets, replying to them.
async fn ignored_common_packets(b: &Backend) {
    let c = join(b, "Ignored").await;
    let m = c.mark();
    c.send(pong(7));
    c.send(custom_payload("vl:test", &[1, 2, 3, 4]));
    c.send(resource_pack([0x11; 16], 1));
    c.send(resource_pack([0x12; 16], 0));
    c.send(custom_click_action("vl:click", &[0]));
    let ev = sync(b, &c, m).await;
    let unexpected: Vec<_> = ev
        .iter()
        .filter(|e| {
            matches!(e.pkt, Cb::Disconnect { .. } | Cb::SystemChat { .. })
                || [
                    cb::RESOURCE_PACK_POP,
                    cb::RESOURCE_PACK_PUSH,
                    cb::CUSTOM_PAYLOAD,
                ]
                .contains(&e.id)
        })
        .collect();
    assert!(
        unexpected.is_empty(),
        "ignored packets produced:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`DiscardedPayload.codec(id, 32767)`).
/// EXPECT: a 32767-byte body is accepted (connected after the sentinel);
///   a 32768-byte body disconnects with the decoder failure for
///   `serverbound/minecraft:custom_payload`.
/// DETECTS: a different size limit, an exclusive/inclusive slip.
async fn custom_payload_size_limit(b: &Backend) {
    let ok = join(b, "Payload32767").await;
    let m = ok.mark();
    ok.send(custom_payload("vl:big", &vec![0x41; 32767]));
    let ev = sync(b, &ok, m).await;
    assert!(
        !ev.iter().any(|e| matches!(e.pkt, Cb::Disconnect { .. })),
        "32767 bytes must be accepted:\n{}",
        fmt_events(&ev)
    );
    ok.assert_healthy();
    let big = join(b, "Payload32768").await;
    let m = big.mark();
    big.send(custom_payload("vl:big", &vec![0x41; 32768]));
    let reasons = wait_disconnect(b, &big, m).await;
    assert_eq!(reasons, [decode_failure("custom_payload")]);
}

/// VANILLA: module docs (`NbtAccounter(32768, 16)`, `pushDepth`).
/// EXPECT: a payload of 16 nested compounds is accepted; 17 disconnect
///   with the decoder failure for `serverbound/minecraft:custom_click_action`.
/// DETECTS: a missing or shifted NBT depth limit on untrusted click payloads.
async fn custom_click_depth_limit(b: &Backend) {
    let ok = join(b, "Click16").await;
    let m = ok.mark();
    ok.send(custom_click_action("vl:click", &nested_compounds(16)));
    let ev = sync(b, &ok, m).await;
    assert!(
        !ev.iter().any(|e| matches!(e.pkt, Cb::Disconnect { .. })),
        "depth 16 must be accepted:\n{}",
        fmt_events(&ev)
    );
    ok.assert_healthy();
    let deep = join(b, "Click17").await;
    let m = deep.mark();
    deep.send(custom_click_action("vl:click", &nested_compounds(17)));
    let reasons = wait_disconnect(b, &deep, m).await;
    assert_eq!(reasons, [decode_failure("custom_click_action")]);
}

// ---------------------------------------------------------------------------
// Debug subscriptions
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`requestDebugSubscriptions`, operator gate in
///   `debugSubscriptions`, `RemoteSampleLogger.useSample`).
/// EXPECT: after both request `dedicated_server_tick_time` (registry id 0),
///   the operator receives DebugSample packets (each 4 longs, type
///   TICK_TIME = 0); the non-operator receives none while the operator
///   gets 3.
/// DETECTS: leaking server timing to non-operators, wrong sample shape.
async fn debug_subscription_operator_gate(b: &Backend) {
    let o = join(b, "DbgOp").await;
    op(b, &o).await;
    let n = join(b, "DbgPlain").await;
    let mn = n.mark();
    n.send(debug_subscriptions(&[DEBUG_DEDICATED_SERVER_TICK_TIME]));
    sync(b, &n, mn).await;
    let mo = o.mark();
    o.send(debug_subscriptions(&[DEBUG_DEDICATED_SERVER_TICK_TIME]));
    let ev = wait_events(b, &o, mo, 40, "3 DebugSample", |ev| {
        debug_samples(ev).len() >= 3
    })
    .await;
    let samples = debug_samples(&ev);
    assert!(
        samples.iter().all(|s| *s == (4, 0)),
        "sample shape {samples:?}"
    );
    let nev = n.events_since(mn);
    assert!(
        debug_samples(&nev).is_empty(),
        "non-operator must get no DebugSample:\n{}",
        fmt_events(&nev)
    );
    o.assert_healthy();
    n.assert_healthy();
}

// ---------------------------------------------------------------------------
// Signed chat commands without a chat session
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`handleSignedChatCommand`,
///   `collectSignedArguments`, `createSignedArgumentMismatchException`).
/// EXPECT: ChatCommandSigned "list" with no argument signatures runs the
///   command (`commands.list.players`); with a signature for an argument
///   "message" that `/list` does not have → one red
///   `chat.disabled.invalid_command_signature` message and no list output.
/// DETECTS: rejecting unsigned-argument commands on an offline server,
///   running commands whose signatures do not match.
async fn signed_command_without_session(b: &Backend) {
    let c = join(b, "SignedCmd").await;
    let m = c.mark();
    c.send(chat_command_signed("list", &[]));
    let ev = wait_events(b, &c, m, 10, "commands.list.players", |ev| {
        chats(ev)
            .iter()
            .any(|t| key_matches(t, "commands.list.players"))
    })
    .await;
    assert!(
        !chats(&ev)
            .iter()
            .any(|t| key_matches(t, "chat.disabled.invalid_command_signature"))
    );

    let m = c.mark();
    c.send(chat_command_signed("list", &["message"]));
    let ev = wait_events(b, &c, m, 10, "invalid_command_signature", |ev| {
        chats(ev)
            .iter()
            .any(|t| t.translate_key() == Some("chat.disabled.invalid_command_signature"))
    })
    .await;
    idle(b, 3).await;
    let ev2 = c.events_since(m);
    let texts = chats(&ev2);
    assert_eq!(
        texts.len(),
        1,
        "exactly the failure message:\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(
        texts[0].0.get("color").and_then(Nbt::as_str),
        Some("red"),
        "red: {:?}",
        texts[0]
    );
    let _ = ev;
    c.assert_healthy();
}

dual! {
    non_operator_difficulty_packets_are_ignored => difficulty_non_operator();
    operator_difficulty_change_and_lock_broadcast => difficulty_operator_and_lock();
    non_operator_set_game_rule_is_ignored => set_game_rule_non_operator();
    operator_set_game_rule_applies_valid_entries_and_echoes_to_operators => set_game_rule_operator();
    teleport_to_entity_only_for_spectators => teleport_to_entity_paths();
    spectator_action_sets_camera_only_in_range => spectator_action_camera();
    tag_queries_need_gamemaster_and_strip_metadata => tag_queries_paths();
    seen_advancements_selects_only_changed_root_tabs => seen_advancements_tabs();
    configuration_acknowledged_in_play_disconnects => configuration_ack_in_play();
    unexpected_cookie_response_disconnects => cookie_response_unexpected();
    pong_payload_resource_pack_and_click_are_ignored => ignored_common_packets();
    custom_payload_body_limit_is_32767_bytes => custom_payload_size_limit();
    custom_click_payload_depth_limit_is_16 => custom_click_depth_limit();
    debug_subscriptions_only_reach_operators => debug_subscription_operator_gate();
    signed_command_without_session_runs_unsigned_and_rejects_mismatch => signed_command_without_session();
}
