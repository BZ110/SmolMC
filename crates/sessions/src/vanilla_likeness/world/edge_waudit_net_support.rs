//! Shared support for the `world::edge_waudit_net_*` slice (World audit,
//! fork 5: serverbound handlers without tests, game-rule behaviour,
//! advancements and waypoints). Status: awaiting independent validation.
//!
//! Every expectation lives in the scenario modules and is derived from
//! `unz/net/minecraft/**`. This module only encodes serverbound packets the
//! shared harness has no encoder for, decodes clientbound packets it does
//! not type, and provides an ordering sentinel.
//!
//! ORDERING SENTINEL ([`sync`]): `PacketUtils.ensureRunningOnSameThread`
//! (`network/protocol/PacketUtils.java` 24-29) queues every main-thread
//! Play packet on `server.packetProcessor()` in arrival order. A
//! `ServerboundUseItemOnPacket` (`ServerGamePacketListenerImpl.handleUseItemOn`
//! 1555-1558) records `ackBlockChangesUpTo(sequence)` for a loaded client
//! before any other check; aimed at a block 1000 blocks away it fails
//! `isWithinBlockInteractionRange` (1568) and does nothing else (1623-1625:
//! log only). The next `ServerGamePacketListenerImpl.tick` (309-310) sends
//! `ClientboundBlockChangedAckPacket(sequence)`. Any reply a handler queued
//! before the UseItem was therefore sent before that ack: "nothing arrived
//! before the ack" proves the handler sent nothing. Chat commands are NOT
//! usable as sentinels for packet handlers (`tryHandleChat` uses
//! `server.execute`, a different queue).
use crate::vanilla_likeness::harness::codec::{Nbt, R, Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, backend::Backend, fmt_events};
use crate::vanilla_likeness::vanilla::{play_cb as cb, play_sb as sb};
use std::sync::atomic::{AtomicI32, Ordering};

use super::edge_cmds_support::wait_events;

// ---------------------------------------------------------------------------
// Ordering sentinel
// ---------------------------------------------------------------------------

static SEQ: AtomicI32 = AtomicI32::new(1000);

/// Out of interaction range of every scenario position.
const SENTINEL_BLOCK: [i32; 3] = [0, 63, 1000];

/// Sends an out-of-range UseItemOn sentinel and waits for
/// its `BlockChangedAck`. Returns all events of `c` from `mark` up to (not
/// including) the ack.
pub(super) async fn sync(b: &Backend, c: &Client, mark: usize) -> Vec<Event> {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let m = c.mark();
    c.send(out::use_item_on(
        0,
        SENTINEL_BLOCK,
        1,
        [0.5, 1.0, 0.5],
        false,
        seq,
    ));
    let is_ack =
        move |e: &Event| matches!(e.pkt, Cb::BlockChangedAck { sequence } if sequence >= seq);
    wait_events(b, c, m, 20, "UseItemOn sentinel BlockChangedAck", |ev| {
        ev.iter().any(is_ack)
    })
    .await;
    let all = c.events_since(mark);
    let cut = all.iter().position(is_ack).unwrap_or(all.len());
    all[..cut].to_vec()
}

/// True for any packet of id `id`.
pub(super) fn has(ev: &[Event], id: i32) -> bool {
    ev.iter().any(|e| e.id == id)
}

/// Raw payloads of every packet with id `id`.
pub(super) fn raws(ev: &[Event], id: i32) -> Vec<Vec<u8>> {
    ev.iter()
        .filter(|e| e.id == id)
        .map(|e| e.raw.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// Serverbound encoders (vanilla `Serverbound*Packet` stream codecs)
// ---------------------------------------------------------------------------

/// `ServerboundChangeDifficultyPacket`: `Difficulty.STREAM_CODEC` =
/// `ByteBufCodecs.idMapper` (VarInt id: peaceful 0 .. hard 3).
pub(super) fn change_difficulty(id: i32) -> Vec<u8> {
    Wr::packet(sb::CHANGE_DIFFICULTY).varint(id).finish()
}

/// `ServerboundLockDifficultyPacket`: boolean.
pub(super) fn lock_difficulty(locked: bool) -> Vec<u8> {
    Wr::packet(sb::LOCK_DIFFICULTY).bool(locked).finish()
}

/// `ServerboundSetGameRulePacket`: list (VarInt count) of
/// `Entry(ResourceKey<GameRule> = Identifier string, STRING_UTF8 value)`.
pub(super) fn set_game_rule(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut w = Wr::packet(sb::SET_GAME_RULE);
    w.varint(entries.len() as i32);
    for (k, v) in entries {
        w.string(k).string(v);
    }
    w.finish()
}

/// `ServerboundTeleportToEntityPacket`: UUID (two longs).
pub(super) fn teleport_to_entity(uuid: [u8; 16]) -> Vec<u8> {
    Wr::packet(sb::TELEPORT_TO_ENTITY).raw(&uuid).finish()
}

/// `ServerboundSpectatorActionPacket`: `OPTIONAL_VAR_INT` (0 = empty,
/// else id + 1).
pub(super) fn spectator_action(entity: Option<i32>) -> Vec<u8> {
    Wr::packet(sb::SPECTATOR_ACTION)
        .varint(entity.map_or(0, |e| e + 1))
        .finish()
}

/// `ServerboundEntityTagQueryPacket`: VarInt transaction, VarInt entity.
pub(super) fn entity_tag_query(tx: i32, entity: i32) -> Vec<u8> {
    Wr::packet(sb::ENTITY_TAG_QUERY)
        .varint(tx)
        .varint(entity)
        .finish()
}

/// `ServerboundBlockEntityTagQueryPacket`: VarInt transaction, BlockPos.
pub(super) fn block_entity_tag_query(tx: i32, pos: [i32; 3]) -> Vec<u8> {
    Wr::packet(sb::BLOCK_ENTITY_TAG_QUERY)
        .varint(tx)
        .block_pos(pos)
        .finish()
}

/// `ServerboundSeenAdvancementsPacket`: `writeEnum(action)` (VarInt
/// ordinal: OPENED_TAB 0, CLOSED_SCREEN 1), then the tab identifier only
/// for OPENED_TAB.
pub(super) fn seen_advancements(tab: Option<&str>) -> Vec<u8> {
    let mut w = Wr::packet(sb::SEEN_ADVANCEMENTS);
    match tab {
        Some(t) => {
            w.varint(0).string(t);
        }
        None => {
            w.varint(1);
        }
    }
    w.finish()
}

/// `ServerboundConfigurationAcknowledgedPacket`: no payload.
pub(super) fn configuration_acknowledged() -> Vec<u8> {
    Wr::packet(sb::CONFIGURATION_ACKNOWLEDGED).finish()
}

/// `ServerboundPongPacket`: int id.
pub(super) fn pong(id: i32) -> Vec<u8> {
    Wr::packet(sb::PONG).i32(id).finish()
}

/// `ServerboundCustomPayloadPacket`: Identifier, then the payload bytes up
/// to the end of the packet (`DiscardedPayload.codec(id, 32767)`).
pub(super) fn custom_payload(channel: &str, payload: &[u8]) -> Vec<u8> {
    Wr::packet(sb::CUSTOM_PAYLOAD)
        .string(channel)
        .raw(payload)
        .finish()
}

/// `ServerboundCustomClickActionPacket`: Identifier, then
/// `UNTRUSTED_TAG_CODEC` = `optionalTagCodec(...)
/// .apply(ByteBufCodecs.lengthPrefixed(65536))`: a VarInt byte length,
/// then `FriendlyByteBuf.readNbt` (network NBT: type byte, no root name;
/// 0 = absent).
pub(super) fn custom_click_action(id: &str, nbt: &[u8]) -> Vec<u8> {
    Wr::packet(sb::CUSTOM_CLICK_ACTION)
        .string(id)
        .varint(nbt.len() as i32)
        .raw(nbt)
        .finish()
}

/// Network NBT of `depth` nested compounds: the root compound holds `"a"`
/// holding `"a"` ... (`CompoundTag.TYPE.load` pushes one depth level per
/// compound).
pub(super) fn nested_compounds(depth: usize) -> Vec<u8> {
    assert!(depth >= 1);
    let mut b = vec![10u8];
    for _ in 1..depth {
        // child entry: type 10, name "a" (writeUTF: u16 length + bytes)
        b.extend_from_slice(&[10, 0, 1, b'a']);
    }
    b.extend(std::iter::repeat_n(0u8, depth)); // one TAG_End per compound
    b
}

/// `ServerboundResourcePackPacket`: UUID, `writeEnum(action)` (VarInt;
/// SUCCESSFULLY_LOADED 0, DECLINED 1, FAILED_DOWNLOAD 2, ACCEPTED 3, ...).
pub(super) fn resource_pack(uuid: [u8; 16], action: i32) -> Vec<u8> {
    Wr::packet(sb::RESOURCE_PACK)
        .raw(&uuid)
        .varint(action)
        .finish()
}

/// `ServerboundCookieResponsePacket`: Identifier, nullable byte array
/// (`ByteBufCodecs.byteArray(5120)`).
pub(super) fn cookie_response(key: &str, payload: Option<&[u8]>) -> Vec<u8> {
    let mut w = Wr::packet(sb::COOKIE_RESPONSE);
    w.string(key);
    match payload {
        Some(p) => {
            w.bool(true).varint(p.len() as i32).raw(p);
        }
        None => {
            w.bool(false);
        }
    }
    w.finish()
}

/// `CommandBlockEntity.Mode` ordinals.
pub(super) const MODE_REDSTONE: i32 = 2;

/// `ServerboundSetCommandBlockPacket`: BlockPos, `readUtf` command,
/// `writeEnum(mode)`, byte flags (1 trackOutput, 2 conditional, 4 automatic).
pub(super) fn set_command_block(pos: [i32; 3], command: &str, mode: i32, flags: u8) -> Vec<u8> {
    Wr::packet(sb::SET_COMMAND_BLOCK)
        .block_pos(pos)
        .string(command)
        .varint(mode)
        .u8(flags)
        .finish()
}

/// `ServerboundChatCommandSignedPacket`: STRING_UTF8 command, INSTANT
/// (long millis), long salt, `ArgumentSignatures` (list of
/// `stringUtf8(16)` name + 256-byte `MessageSignature`),
/// `LastSeenMessages.Update` (VarInt offset 0, `fixedBitSet(20)` 3 bytes,
/// checksum 0 = ignore).
pub(super) fn chat_command_signed(command: &str, signatures: &[&str]) -> Vec<u8> {
    let mut w = Wr::packet(sb::CHAT_COMMAND_SIGNED);
    w.string(command)
        .i64(0)
        .i64(0)
        .varint(signatures.len() as i32);
    for name in signatures {
        w.string(name).raw(&[7u8; 256]);
    }
    w.varint(0).raw(&[0, 0, 0]).u8(0);
    w.finish()
}

/// `ServerboundDebugSubscriptionRequestPacket`: collection (VarInt count)
/// of `ByteBufCodecs.registry(DEBUG_SUBSCRIPTION)` VarInt ids.
pub(super) fn debug_subscriptions(ids: &[i32]) -> Vec<u8> {
    let mut w = Wr::packet(sb::DEBUG_SUBSCRIPTION_REQUEST);
    w.varint(ids.len() as i32);
    for id in ids {
        w.varint(*id);
    }
    w.finish()
}

/// `util/debug/DebugSubscriptions.java`: `DEDICATED_SERVER_TICK_TIME` is
/// the first entry registered in `BuiltInRegistries.DEBUG_SUBSCRIPTION`.
pub(super) const DEBUG_DEDICATED_SERVER_TICK_TIME: i32 = 0;

// ---------------------------------------------------------------------------
// Clientbound decoders
// ---------------------------------------------------------------------------

/// `ClientboundChangeDifficultyPacket`: VarInt difficulty id, bool locked.
pub(super) fn difficulties(ev: &[Event]) -> Vec<(i32, bool)> {
    raws(ev, cb::CHANGE_DIFFICULTY)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            (rd.varint().unwrap(), rd.bool().unwrap())
        })
        .collect()
}

/// `ClientboundTagQueryPacket`: VarInt transaction, `readNbt` (End = null).
pub(super) fn tag_queries(ev: &[Event]) -> Vec<(i32, Nbt)> {
    raws(ev, cb::TAG_QUERY)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let tx = rd.varint().unwrap();
            let tag = rd.nbt().unwrap();
            rd.finish().unwrap();
            (tx, tag)
        })
        .collect()
}

/// `ClientboundSelectAdvancementsTabPacket`: nullable Identifier.
pub(super) fn selected_tabs(ev: &[Event]) -> Vec<Option<String>> {
    raws(ev, cb::SELECT_ADVANCEMENTS_TAB)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let v = if rd.bool().unwrap() {
                Some(rd.identifier().unwrap())
            } else {
                None
            };
            rd.finish().unwrap();
            v
        })
        .collect()
}

/// `ClientboundDebugSamplePacket`: `readLongArray` (VarInt length + longs),
/// `readEnum(RemoteDebugSampleType)` (VarInt; TICK_TIME 0).
pub(super) fn debug_samples(ev: &[Event]) -> Vec<(usize, i32)> {
    raws(ev, cb::DEBUG_SAMPLE)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let n = rd.varint().unwrap() as usize;
            for _ in 0..n {
                rd.i64().unwrap();
            }
            let kind = rd.varint().unwrap();
            rd.finish().unwrap();
            (n, kind)
        })
        .collect()
}

/// `ClientboundSetCameraPacket`: VarInt camera entity id.
pub(super) fn cameras(ev: &[Event]) -> Vec<i32> {
    raws(ev, cb::SET_CAMERA)
        .iter()
        .map(|r| Rd::new(r).varint().unwrap())
        .collect()
}

/// `ClientboundUpdateAdvancementsPacket`: leading `BOOL shouldReset`.
pub(super) fn advancement_updates(ev: &[Event]) -> Vec<(bool, Vec<u8>)> {
    raws(ev, cb::UPDATE_ADVANCEMENTS)
        .into_iter()
        .map(|r| (r[0] != 0, r))
        .collect()
}

/// True if `hay` contains the VarInt-prefixed UTF-8 string `s` (an
/// Identifier as written by `Identifier.STREAM_CODEC`).
pub(super) fn contains_identifier(hay: &[u8], s: &str) -> bool {
    let mut needle = Wr::default();
    needle.string(s);
    hay.windows(needle.0.len())
        .any(|w| w == needle.0.as_slice())
}

/// One `ClientboundTrackedWaypointPacket`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Waypoint {
    /// `Operation` ordinal: TRACK 0, UNTRACK 1, UPDATE 2.
    pub op: i32,
    pub uuid: Option<[u8; 16]>,
    pub style: String,
    pub color: Option<[u8; 3]>,
    /// `TrackedWaypoint.Type` ordinal: EMPTY 0, VEC3I 1, CHUNK 2, AZIMUTH 3.
    pub kind: i32,
    pub contents: Vec<u8>,
}

/// `ClientboundTrackedWaypointPacket.STREAM_CODEC`: `Operation` (idMapper
/// VarInt), `TrackedWaypoint.write`: `writeEither(UUID | utf)` (bool true =
/// UUID), `Waypoint.Icon.STREAM_CODEC` (ResourceKey = Identifier,
/// `optional(RGB_COLOR)` = bool + 3 bytes r, g, b), `writeEnum(type)`,
/// type contents.
pub(super) fn decode_waypoint(raw: &[u8]) -> R<Waypoint> {
    let mut r = Rd::new(raw);
    let op = r.varint()?;
    let uuid = if r.bool()? {
        Some(r.uuid()?)
    } else {
        r.string()?;
        None
    };
    let style = r.identifier()?;
    let color = if r.bool()? {
        let b = r.take(3)?;
        Some([b[0], b[1], b[2]])
    } else {
        None
    };
    let kind = r.varint()?;
    let contents = r.rest().to_vec();
    Ok(Waypoint {
        op,
        uuid,
        style,
        color,
        kind,
        contents,
    })
}

pub(super) fn waypoints(ev: &[Event]) -> Vec<Waypoint> {
    raws(ev, cb::WAYPOINT)
        .iter()
        .map(|r| decode_waypoint(r).unwrap_or_else(|e| panic!("waypoint decode: {e:?}")))
        .collect()
}

/// EntityEvent ids addressed to `entity`.
pub(super) fn entity_events(ev: &[Event], entity: i32) -> Vec<i8> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id, event } if id == entity => Some(event),
            _ => None,
        })
        .collect()
}

/// Recursively true if some node of `n` has `translate == key`.
pub(super) fn mentions_key(n: &Nbt, key: &str) -> bool {
    match n {
        Nbt::Compound(v) => v
            .iter()
            .any(|(k, x)| (k == "translate" && x.as_str() == Some(key)) || mentions_key(x, key)),
        Nbt::List(v) => v.iter().any(|x| mentions_key(x, key)),
        _ => false,
    }
}

/// Panics with packet context.
pub(super) fn fail(what: &str, ev: &[Event]) -> ! {
    panic!("{what}\n{}", fmt_events(ev))
}

#[test]
fn edge_waudit_net_support_self_check() {
    // depth 1: {} = type 10, End
    assert_eq!(nested_compounds(1), vec![10, 0]);
    // depth 2: {a:{}}
    assert_eq!(nested_compounds(2), vec![10, 10, 0, 1, b'a', 0, 0]);
    let bytes = nested_compounds(16);
    let mut r = Rd::new(&bytes);
    let mut n = r.nbt().unwrap();
    let mut d = 1;
    while let Some(c) = n.get("a") {
        n = c.clone();
        d += 1;
    }
    assert_eq!(d, 16);
    assert_eq!(spectator_action(None)[1..], [0]);
    assert_eq!(spectator_action(Some(5))[1..], [6]);
    let mut w = Wr::default();
    w.string("minecraft:story/root");
    assert!(contains_identifier(&w.0, "minecraft:story/root"));
}
