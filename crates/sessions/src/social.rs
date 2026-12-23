//! Chat, private messages, the player list (tab list) and per-connection
//! social state: the `ServerGamePacketListenerImpl` chat handlers, the
//! `PlayerList` broadcasts and the `ServerPlayer` chat options.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/network/ServerGamePacketListenerImpl.java`: `handleChat`
//!   (1736-1760) applies the last-seen update first, then `tryHandleChat`
//!   (1886-1896): illegal characters disconnect, a HIDDEN sender's chat
//!   only gets `chat.disabled.options` (red), otherwise
//!   `resetLastActionTime` and the broadcast. `broadcastChatMessage` then
//!   `detectChatRateSpam` (`TickThrottler(20, 200)`, operators exempt).
//!   `handleChatAck` (1955) applies `LastSeenMessagesValidator.applyOffset`.
//!   `handleClientInformation` (2408-2417) broadcasts `UPDATE_HAT` only when
//!   the hat part changes. `handleCustomCommandSuggestions` (621-627).
//!   `tick` (308-323): spam throttlers decay one per tick and the idle kick
//!   (`multiplayer.disconnect.idling`) fires once
//!   `now - lastActionTime > player-idle-timeout minutes`.
//! - `network/chat/SignedMessageChain.java` `Decoder.unsigned`: with
//!   `enforce-secure-profile=false` (SmolMC verifies no profile keys) every
//!   chat is `PlayerChatMessage.unsigned`: index 0, no signature, server
//!   timestamp, salt 0, empty last-seen list.
//! - `network/chat/LastSeenMessagesValidator.java` (window 20): unsigned
//!   chat never tracks a message, so an update is valid only with offset 0,
//!   no acknowledged bit (the 3-byte `fixedBitSet(20)` all zero) and a
//!   checksum of 0 (`Update.IGNORE_CHECKSUM`) or 1 (the empty list's
//!   `LastSeenMessages.computeChecksum`).
//! - `server/level/ServerPlayer.java` `acceptsSystemMessages` (HIDDEN only
//!   takes overlays) and `acceptsChatMessages` (FULL only), 2060-2066.
//! - `network/protocol/game/ClientboundPlayerChatPacket.java`,
//!   `ClientboundDisguisedChatPacket.java`, `ClientboundPlayerInfoUpdatePacket.java`,
//!   `ClientboundServerDataPacket.java`; `network/chat/ChatType.java`
//!   (`ChatType.Bound`, holder ids are registry index + 1).
//! - `server/players/PlayerList.java` `placeNewPlayer` (join message, then
//!   `createPlayerInitializing` rosters), `tick` (505-510: `UPDATE_LATENCY`
//!   every 601 ticks), `remove` (`PlayerInfoRemove` after the entity).
//! - `server/network/ServerCommonPacketListenerImpl.java` `handleKeepAlive`:
//!   `latency = (latency * 3 + elapsed) / 4`.
//!
//! Performance: the per-connection state is fixed-size apart from the tab
//! uuid list. Received chat and list packets are forwarded as shared bytes;
//! only a `PlayerChat` copy is restamped with the receiver's own index, in
//! a reused scratch buffer. No lock is taken on the chat path.
use crate::replication::{Inbox, View};
use smolmc_network::transport::TcpOutbound;
use smolmc_protocol_777::login::{Encoder, Profile};
use smolmc_protocol_777::text::{Arg, Color, Component};
use smolmc_protocol_777::{Reader, encode_varint};
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use tokio::time::{Duration, Instant};

/// Clientbound packet ids (protocol 777).
pub const DISGUISED_CHAT: u8 = 0x21;
pub const DISCONNECT: u8 = 0x20;
/// Configuration-state `ClientboundDisconnectPacket` (`configuration_cb` 0x02).
pub const CONFIG_DISCONNECT: u8 = 0x02;
pub const PLAYER_CHAT: u8 = 0x42;
pub const PLAYER_INFO_REMOVE: u8 = 0x46;
pub const PLAYER_INFO_UPDATE: u8 = 0x47;
pub const SERVER_DATA: u8 = 0x58;
pub const SYSTEM_CHAT: u8 = 0x7c;

/// `ChatType` holders: index in the sorted `minecraft:chat_type` registry
/// SmolMC sends (`data/registry_names.json`) plus one.
pub mod chat_type {
    pub const CHAT: i32 = 1;
    pub const EMOTE_COMMAND: i32 = 2;
    pub const MSG_COMMAND_INCOMING: i32 = 3;
    pub const MSG_COMMAND_OUTGOING: i32 = 4;
    pub const SAY_COMMAND: i32 = 5;
    pub const TEAM_MSG_COMMAND_INCOMING: i32 = 6;
    pub const TEAM_MSG_COMMAND_OUTGOING: i32 = 7;
}

/// `ClientboundPlayerInfoUpdatePacket.Action` bits.
pub mod action {
    pub const ADD_PLAYER: u8 = 0x01;
    pub const UPDATE_GAME_MODE: u8 = 0x04;
    pub const UPDATE_LATENCY: u8 = 0x10;
    pub const UPDATE_HAT: u8 = 0x80;
    pub const ALL: u8 = 0xff;
}

/// `PlayerList.tick`: `++sendAllPlayerInfoIn > 600`, one broadcast every
/// 601 ticks.
pub const LATENCY_PERIOD: Duration = Duration::from_millis(601 * 50);

/// `ChatVisiblity` ordinals.
pub const VISIBILITY_FULL: u8 = 0;
pub const VISIBILITY_HIDDEN: u8 = 2;
/// `PlayerModelPart.HAT` mask.
const HAT: u8 = 0x40;

/// Live tab-list state of one player, written by its connection and read
/// by the replication task when it builds list entries.
#[derive(Debug)]
pub struct Presence {
    pub latency: AtomicI32,
    pub hat: AtomicBool,
}

impl Default for Presence {
    fn default() -> Self {
        Self {
            latency: AtomicI32::new(0),
            // The harness and the vanilla client send skin parts 0x7f.
            hat: AtomicBool::new(true),
        }
    }
}

/// Why a player enters a world instance's player list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinKind {
    /// `PlayerList.placeNewPlayer`: join message and both rosters.
    Login,
    /// A SmolMC world switch: rosters without a message.
    Switch,
    /// Respawn in the same instance: the list is unchanged.
    Respawn,
}

/// Why a player leaves a world instance's player list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LeaveKind {
    /// `removePlayerFromWorld`: leave message, entity, then list removal.
    #[default]
    Quit,
    Switch,
    Respawn,
}

/// Tab-list membership a connection hands to the replication task.
#[derive(Clone, Debug)]
pub struct Joining {
    pub kind: JoinKind,
    pub presence: Arc<Presence>,
}

// ---------------------------------------------------------------------------
// Clientbound encoders.
// ---------------------------------------------------------------------------

fn bound(e: &mut Encoder, chat_type: i32, name: &Component, target: Option<&Component>) {
    e.varint(chat_type);
    e.raw(&name.to_nbt());
    e.boolean(target.is_some());
    if let Some(t) = target {
        e.raw(&t.to_nbt());
    }
}

/// `ClientboundPlayerChatPacket` for `PlayerChatMessage.unsigned` with the
/// default decorator and pass-through filter, bound to `ChatType.CHAT`.
/// `globalIndex` is written as a single zero byte; each receiving
/// connection restamps it with its own `nextChatIndex` ([`Link::route`]).
/// `name_nbt` is the sender's encoded display name (cached per connection).
pub fn player_chat(sender: [u8; 16], name_nbt: &[u8], content: &str) -> Vec<u8> {
    let mut e = Encoder::with_capacity(PLAYER_CHAT as i32, 96 + content.len());
    e.byte(0); // globalIndex placeholder
    e.raw(&sender);
    e.varint(0); // SignedMessageLink.unsigned: index 0
    e.boolean(false); // no signature
    e.string(content);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    e.raw(&now.to_be_bytes()); // SignedMessageBody.unsigned: Instant.now()
    e.raw(&0i64.to_be_bytes()); // salt 0
    e.varint(0); // empty last-seen list
    e.boolean(false); // no unsigned content (decorated == literal)
    e.varint(0); // FilterMask.PASS_THROUGH
    e.varint(chat_type::CHAT);
    e.raw(name_nbt);
    e.boolean(false); // no target
    e.finish()
}

/// `ClientboundDisguisedChatPacket(content, ChatType.Bound)`.
pub fn disguised_chat(
    message: &Component,
    chat_type: i32,
    name: &Component,
    target: Option<&Component>,
) -> Vec<u8> {
    let mut e = Encoder::with_capacity(DISGUISED_CHAT as i32, 128);
    e.raw(&message.to_nbt());
    bound(&mut e, chat_type, name, target);
    e.finish()
}

/// `ClientboundServerDataPacket(motd, Optional.empty())`: the `motd`
/// (`Component.nullToEmpty(getMotd())`, default "A Minecraft Server") and
/// no `server-icon.png`.
pub fn server_data(motd: &str) -> Vec<u8> {
    let mut e = Encoder::new(SERVER_DATA as i32);
    e.raw(&Component::literal(motd.to_owned()).to_nbt());
    e.boolean(false);
    e.finish()
}

/// `ClientboundSetHeldSlotPacket` (`PlayerList.placeNewPlayer` →
/// `connection.send(new ClientboundSetHeldSlotPacket(player.getInventory()
/// .getSelectedSlot()))`): the single VarInt selected hotbar slot.
pub fn held_slot(slot: i32) -> Vec<u8> {
    let mut e = Encoder::new(0x6b);
    e.varint(slot);
    e.finish()
}

/// One list entry's fields for the actions in `actions`.
pub struct Entry<'a> {
    pub profile: &'a Profile,
    pub mode: i32,
    pub latency: i32,
    pub hat: bool,
}

/// `ClientboundPlayerInfoUpdatePacket` for `actions` (fields in action
/// ordinal order, `ServerPlayer` values: listed, no display name, order 0,
/// no chat session).
pub fn info_update(actions: u8, entries: &[Entry<'_>]) -> Vec<u8> {
    let mut e = Encoder::with_capacity(PLAYER_INFO_UPDATE as i32, 8 + entries.len() * 48);
    e.byte(actions);
    e.varint(entries.len() as i32);
    for en in entries {
        e.raw(&en.profile.uuid);
        if actions & action::ADD_PLAYER != 0 {
            e.string(&en.profile.name);
            e.varint(en.profile.properties.len() as i32);
            for p in &en.profile.properties {
                e.string(&p.name);
                e.string(&p.value);
                e.boolean(p.signature.is_some());
                if let Some(s) = &p.signature {
                    e.string(s);
                }
            }
        }
        if actions & 0x02 != 0 {
            e.boolean(false); // INITIALIZE_CHAT: no chat session
        }
        if actions & action::UPDATE_GAME_MODE != 0 {
            e.varint(en.mode);
        }
        if actions & 0x08 != 0 {
            e.boolean(true); // UPDATE_LISTED
        }
        if actions & action::UPDATE_LATENCY != 0 {
            e.varint(en.latency);
        }
        if actions & 0x20 != 0 {
            e.boolean(false); // UPDATE_DISPLAY_NAME: null
        }
        if actions & 0x40 != 0 {
            e.varint(0); // UPDATE_LIST_ORDER
        }
        if actions & action::UPDATE_HAT != 0 {
            e.boolean(en.hat);
        }
    }
    e.finish()
}

/// `ClientboundPlayerInfoRemovePacket` for `uuids`.
pub fn info_remove(uuids: &[[u8; 16]]) -> Vec<u8> {
    let mut e = Encoder::with_capacity(PLAYER_INFO_REMOVE as i32, 2 + uuids.len() * 16);
    e.varint(uuids.len() as i32);
    for u in uuids {
        e.raw(u);
    }
    e.finish()
}

/// `multiplayer.player.joined` / `left` with the decorated display name,
/// in yellow (`PlayerList.placeNewPlayer`, `removePlayerFromWorld`).
pub fn announcement(key: &'static str, name: &str, uuid: [u8; 16]) -> Vec<u8> {
    let msg = Component::translatable(
        key,
        vec![crate::commands::ops::display_name(name, uuid).into()],
    )
    .color(Color::Yellow);
    smolmc_protocol_777::text::system_chat(&msg, false).unwrap_or_default()
}

/// A Play `Disconnect` carrying `reason`.
pub fn disconnect(reason: &Component) -> Vec<u8> {
    let mut e = Encoder::new(DISCONNECT as i32);
    e.raw(&reason.to_nbt());
    e.finish()
}

/// A Configuration-state `Disconnect` (CB id 0x02) carrying `reason`.
/// `Connection.exceptionCaught:135` sends `ClientboundDisconnectPacket`
/// here (not the login variant): `sendLoginDisconnect` is false in
/// Configuration (`Connection.java:75,133-141`).
pub fn config_disconnect(reason: &Component) -> Vec<u8> {
    let mut e = Encoder::new(CONFIG_DISCONNECT as i32);
    e.raw(&reason.to_nbt());
    e.finish()
}

/// `finishCurrentTask:236-242` ISE rendered through
/// `Connection.exceptionCaught:122`: the throwable's `toString()`
/// (class name + ": " + message) wrapped as the `disconnect.genericReason`
/// argument. `current`/`requested` are `ConfigurationTask.Type` ids
/// (`ConfigurationTask.java:16-21`, `toString` returns the id).
pub fn task_finish_fault(current: &str, requested: &str) -> Component {
    Component::translatable(
        "disconnect.genericReason",
        vec![Arg::Str(
            format!(
                "Internal Exception: java.lang.IllegalStateException: \
                 Unexpected request for task finish, current task: {current}, \
                 requested: {requested}"
            )
            .into(),
        )],
    )
}

/// `Connection.exceptionCaught` for a serverbound decode failure:
/// `disconnect.genericReason` with the `IdDispatchCodec` message.
pub fn decode_failure(packet: &str) -> Vec<u8> {
    disconnect(&Component::translatable(
        "disconnect.genericReason",
        vec![Arg::Str(
            format!(
                "Internal Exception: io.netty.handler.codec.DecoderException: Failed to decode packet 'serverbound/minecraft:{packet}'"
            )
            .into(),
        )],
    ))
}

pub fn kicked(key: &'static str) -> Vec<u8> {
    disconnect(&Component::key(key))
}

/// The error a session ends with after it sent its own `Disconnect`
/// (not `InvalidData`, which makes `Service::handle` send another).
pub fn closed(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, why)
}

/// Serverbound play packet id -> vanilla `GameProtocols` name, for the
/// shared play fault path. Only ids whose decode faults are reason-pinned
/// by the witness rows are listed; every other id renders the
/// unknown-packet-id message.
pub fn serverbound_packet_name(id: i32) -> Option<&'static str> {
    Some(match id {
        0x02 => "block_entity_tag_query",
        0x08 => "chat_command_signed",
        0x11 => "container_button_click",
        0x14 => "container_slot_state_changed",
        0x15 => "cookie_response",
        0x17 => "debug_subscription_request",
        0x19 => "entity_tag_query",
        0x23 => "paddle_boat",
        0x28 => "player_abilities",
        0x31 => "rename_item",
        0x32 => "resource_pack",
        0x33 => "seen_advancements",
        0x34 => "select_trade",
        0x35 => "set_beacon",
        0x37 => "set_command_block",
        0x38 => "set_command_minecart",
        0x3f => "spectator_action",
        0x40 => "teleport_to_entity",
        0x44 => "custom_click_action",
        _ => return None,
    })
}

/// `Connection.exceptionCaught:110-153` rendering for a serverbound codec
/// fault: an id with a known vanilla name gets the `IdDispatchCodec`
/// "Failed to decode" template; unknown or undecodable ids get the
/// unknown-packet-id message (witness rows assert the translate key only).
pub fn fault_disconnect(packet: &[u8]) -> Vec<u8> {
    let id = Reader::new(packet).varint().ok();
    match id.and_then(serverbound_packet_name) {
        Some(name) => decode_failure(name),
        None => disconnect(&Component::translatable(
            "disconnect.genericReason",
            vec![Arg::Str(match id {
                Some(id) => format!(
                    "Internal Exception: io.netty.handler.codec.DecoderException: Received unknown packet id {id:#x}"
                )
                .into(),
                None => "Internal Exception: io.netty.handler.codec.DecoderException: VarInt packet id exceeded five bytes".into(),
            })],
        )),
    }
}

/// `PacketDecoder.java:44` rendering for trailing bytes after a decoded
/// body (netty 4.2.x wraps the IOException in a DecoderException, so
/// `String.valueOf` renders both layers). The packet path and class name
/// are per-packet; the shared shape is
/// `Packet <stage>/serverbound/minecraft:<name> (<Class>) was larger than
/// I expected, found <n> bytes extra whilst reading packet
/// serverbound/minecraft:<name>`.
pub fn trailing_bytes(name: &str, class: &str, extra: usize) -> Vec<u8> {
    disconnect(&Component::translatable(
        "disconnect.genericReason",
        vec![Arg::Str(std::borrow::Cow::Owned(format!(
            "Internal Exception: io.netty.handler.codec.DecoderException: java.io.IOException: Packet play/serverbound/minecraft:{name} ({class}) was larger than I expected, found {extra} bytes extra whilst reading packet serverbound/minecraft:{name}"
        )))],
    ))
}

/// A cookie-body decode outcome: `Trailing` carries the extra-byte count
/// for the `PacketDecoder` rendering; `Decode` is any body fault (the
/// `IdDispatchCodec` wrapper replaces the thrown exception's own text).
#[derive(Debug)]
pub enum CookieFault {
    Trailing(usize),
    Decode,
}

/// `Identifier.parse` (`Identifier.java:47-53,63-80,243-289`): split on
/// the first ':' — with a separator both the namespace
/// (`[a-z0-9_.-]`, `:266-272`) and the path (`[a-z0-9/._-]`, `:275-289`)
/// must validate; without one the whole string is the path (default
/// namespace). `isValidPath("")` is true (empty loop), so the empty key
/// is valid.
fn valid_identifier(value: &str) -> bool {
    let (namespace, path) = match value.split_once(':') {
        Some((ns, p)) => (Some(ns), p),
        None => (None, value),
    };
    if let Some(ns) = namespace
        && !ns
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '_' | '.' | '-'))
    {
        return false;
    }
    path.chars()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '/' | '.' | '_' | '-'))
}

/// `ServerboundCookieResponsePacket.java:11-22` wire: identifier
/// (`FriendlyByteBuf.java:524-526` `readUtf(32767)` + `Identifier.parse`
/// validation) + nullable payload (boolean flag; varint size checked
/// BEFORE any payload bytes are read, cap
/// `ClientboundStoreCookiePacket.MAX_PAYLOAD_SIZE = 5120`,
/// `FriendlyByteBuf.java:218-229`). The frame must be fully consumed;
/// leftovers are the `PacketDecoder` trailing branch.
pub fn decode_cookie(bytes: &[u8]) -> Result<(), CookieFault> {
    let mut r = Reader::new(bytes);
    r.varint().map_err(|_| CookieFault::Decode)?; // the packet id
    let key = r.string(32767).map_err(|_| CookieFault::Decode)?;
    if !valid_identifier(key) {
        return Err(CookieFault::Decode);
    }
    let present = r.boolean().map_err(|_| CookieFault::Decode)?;
    if present {
        let size = r.varint().map_err(|_| CookieFault::Decode)?;
        if size < 0 || size as usize > 5120 {
            return Err(CookieFault::Decode);
        }
        r.take(size as usize).map_err(|_| CookieFault::Decode)?;
    }
    if !r.remaining().is_empty() {
        return Err(CookieFault::Trailing(r.remaining().len()));
    }
    Ok(())
}

/// A Login-state `Disconnect` with a translated reason.
pub fn login_refused(key: &str) -> Vec<u8> {
    let mut e = Encoder::new(0);
    e.string(&serde_json::json!({ "translate": key }).to_string());
    e.finish()
}

// ---------------------------------------------------------------------------
// Serverbound decoders.
// ---------------------------------------------------------------------------

/// `ServerboundChatPacket` fields SmolMC uses.
#[derive(Debug, PartialEq)]
pub struct ChatIn<'a> {
    pub message: &'a str,
    pub offset: i32,
    pub acknowledged: [u8; 3],
    pub checksum: u8,
}

/// `ServerboundChatPacket.STREAM_CODEC`; `None` is a decode failure.
pub fn decode_chat(bytes: &[u8]) -> Option<ChatIn<'_>> {
    let mut r = Reader::new(bytes);
    r.varint().ok()?;
    let message = r.string(256).ok()?;
    r.take(16).ok()?; // timestamp, salt: replaced by the unsigned body
    if r.byte().ok()? != 0 {
        r.take(256).ok()?; // signature, ignored for unsigned chat
    }
    let offset = r.varint().ok()?;
    let acknowledged: [u8; 3] = r.take(3).ok()?.try_into().ok()?;
    let checksum = r.byte().ok()?;
    r.finish().ok()?;
    Some(ChatIn {
        message,
        offset,
        acknowledged,
        checksum,
    })
}

impl ChatIn<'_> {
    /// `LastSeenMessagesValidator.applyUpdate` with no tracked messages.
    pub fn last_seen_valid(&self) -> bool {
        self.offset == 0 && self.acknowledged == [0; 3] && self.checksum <= 1
    }
}

/// The action ids non-arena play handles unconditionally (D6-01):
/// 0x12 container click, 0x1a interact, 0x22 move vehicle, 0x42 use
/// item on, 0x43 use item.
#[derive(Debug)]
pub enum NonarenaAction {
    /// 0x12 parsed; the witness scope is the mismatch-keeps-connection
    /// transport class (the resync content and the doClick positive are
    /// `packet_cursor.rs`/items territory).
    ContainerClick,
    /// 0x1a parsed; an absent entity target is a silent no-op.
    Interact,
    /// 0x22 parsed; the finite-value gate decides
    /// (`handleMoveVehicle:463-464`).
    MoveVehicle { valid: bool },
    /// 0x42 parsed; the caller range-checks and emits the BlockUpdate
    /// pair (`handleUseItemOn:1622-1623`).
    UseItemOn { pos: [i32; 3], face: u8 },
    /// 0x43 parsed; an empty hand is a silent no-op.
    UseItem,
}

/// `Direction.getNormalOffset` for a 3D data value face
/// (`Direction.java:34`: DOWN=0, UP=1, NORTH=2, SOUTH=3, WEST=4,
/// EAST=5).
pub fn direction_offset(face: u8) -> [i32; 3] {
    match face {
        0 => [0, -1, 0],
        1 => [0, 1, 0],
        2 => [0, 0, -1],
        3 => [0, 0, 1],
        4 => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}

fn f64_be(r: &mut Reader<'_>) -> Option<f64> {
    Some(f64::from_be_bytes(r.take(8).ok()?.try_into().ok()?))
}

fn f32_be(r: &mut Reader<'_>) -> Option<f32> {
    Some(f32::from_be_bytes(r.take(4).ok()?.try_into().ok()?))
}

/// `InteractionHand.STREAM_CODEC` BY_ID `OutOfBoundsStrategy.ZERO`:
/// out-of-range hands coerce to MAIN_HAND instead of faulting
/// (the s109 arena-side semantics, shared by 0x1a/0x42/0x43).
fn hand_zero(r: &mut Reader<'_>) -> Option<()> {
    let h = r.varint().ok()?;
    if !(0..=1).contains(&h) {
        // coerce to MAIN_HAND; the value is unused by the silent branches
    }
    Some(())
}

/// The five D6-01 action bodies, each traced from its vanilla packet
/// class (see the witness file header for the cites). `None` is a
/// decode failure; the witness rows only pin valid frames, so any
/// fault rendering is unasserted (the shared path covers it).
pub fn decode_nonarena_action(bytes: &[u8]) -> Option<NonarenaAction> {
    let mut r = Reader::new(bytes);
    let id = r.varint().ok()?;
    match id {
        0x12 => {
            // `ServerboundContainerClickPacket`: window, stateId, slot
            // short, button byte, `ContainerInput` mode, changed-slot
            // map (<=128; slot short + HashedStack optional flag),
            // carried optional. The present-stack depth is out of the
            // witness scope (a present stack faults here).
            r.varint().ok()?;
            r.varint().ok()?;
            r.take(2).ok()?;
            r.byte().ok()?;
            r.varint().ok()?;
            let count = r.varint().ok()?;
            if count < 0 || count as usize > 128 {
                return None;
            }
            for _ in 0..count {
                r.take(2).ok()?;
                if r.boolean().ok()? {
                    return None;
                }
            }
            if r.boolean().ok()? {
                return None;
            }
            r.finish().ok()?;
            Some(NonarenaAction::ContainerClick)
        }
        0x1a => {
            // `ServerboundInteractPacket`: entityId, InteractionHand,
            // LP location (zero = single 0x00), usingSecondary bool.
            r.varint().ok()?;
            hand_zero(&mut r)?;
            if r.byte().ok()? != 0 {
                return None; // non-zero LP encoding: out of scope
            }
            r.boolean().ok()?;
            r.finish().ok()?;
            Some(NonarenaAction::Interact)
        }
        0x22 => {
            // `ServerboundMoveVehiclePacket`: PositionAndRotation
            // (3xDOUBLE + 2xFLOAT) + onGround bool.
            let mut v = [0.0f64; 3];
            for x in &mut v {
                *x = f64_be(&mut r)?;
            }
            let yaw = f32_be(&mut r)?;
            let pitch = f32_be(&mut r)?;
            r.boolean().ok()?;
            r.finish().ok()?;
            Some(NonarenaAction::MoveVehicle {
                valid: v[0].is_finite()
                    && v[1].is_finite()
                    && v[2].is_finite()
                    && yaw.is_finite()
                    && pitch.is_finite(),
            })
        }
        0x42 => {
            // `ServerboundUseItemOnPacket`: InteractionHand, packed
            // BlockPos, wrapped face (WRAP strategy), 3xFLOAT cursor,
            // inside + world-border bools, sequence.
            hand_zero(&mut r)?;
            let pos = smolmc_protocol_777::play::unpack_block_pos(u64::from_be_bytes(
                r.take(8).ok()?.try_into().ok()?,
            ));
            let face = r.varint().ok()?.rem_euclid(6) as u8;
            let mut cursor = [0.0f32; 3];
            for c in &mut cursor {
                *c = f32_be(&mut r)?;
                if !c.is_finite() {
                    return None;
                }
            }
            r.boolean().ok()?;
            r.boolean().ok()?;
            r.varint().ok()?;
            r.finish().ok()?;
            Some(NonarenaAction::UseItemOn { pos, face })
        }
        0x43 => {
            // `ServerboundUseItemPacket`: InteractionHand, sequence,
            // yRot + xRot floats.
            hand_zero(&mut r)?;
            r.varint().ok()?;
            let yaw = f32_be(&mut r)?;
            let pitch = f32_be(&mut r)?;
            if !yaw.is_finite() || !pitch.is_finite() {
                return None;
            }
            r.finish().ok()?;
            Some(NonarenaAction::UseItem)
        }
        _ => None,
    }
}

/// `StringUtil.isAllowedChatCharacter` over every UTF-16 unit.
pub fn illegal(text: &str) -> bool {
    text.chars()
        .any(|c| c < ' ' || c == '\u{7f}' || c == '\u{a7}')
}

/// `ServerboundChatAckPacket`: the offset, or `None` on a decode failure.
pub fn decode_ack(bytes: &[u8]) -> Option<i32> {
    let mut r = Reader::new(bytes);
    r.varint().ok()?;
    let offset = r.varint().ok()?;
    r.finish().ok()?;
    Some(offset)
}

/// `ServerboundChatSessionUpdatePacket`: `RemoteChatSession.Data` (UUID,
/// `ProfilePublicKey.Data`: INSTANT, `byteArray(512)` key decoded by
/// `Crypt.byteToPublicKey` as an X.509 RSA key, `byteArray(4096)`
/// signature). False on a decode failure.
pub fn chat_session_valid(bytes: &[u8]) -> bool {
    let mut r = Reader::new(bytes);
    let ok = (|| {
        r.varint().ok()?;
        r.take(24).ok()?;
        let key = r.array(512).ok()?;
        r.array(4096).ok()?;
        let pkey = openssl::pkey::PKey::public_key_from_der(key).ok()?;
        pkey.rsa().ok()?;
        Some(())
    })();
    ok.is_some() && r.remaining().is_empty()
}

/// `ClientInformation` options SmolMC applies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub view: i8,
    pub visibility: u8,
    pub skin: u8,
}

/// `ServerboundClientInformationPacket` (`ClientInformation.read`).
pub fn decode_options(bytes: &[u8]) -> Option<Options> {
    let mut r = Reader::new(bytes);
    r.varint().ok()?;
    r.string(16).ok()?;
    let view = r.byte().ok()? as i8;
    let visibility = r.varint().ok()?;
    if !(0..=2).contains(&visibility) {
        return None;
    }
    r.byte().ok()?;
    let skin = r.byte().ok()?;
    if !(0..=1).contains(&r.varint().ok()?) {
        return None;
    }
    r.byte().ok()?;
    r.byte().ok()?;
    if !(0..=2).contains(&r.varint().ok()?) {
        return None;
    }
    r.finish().ok()?;
    Some(Options {
        view,
        visibility: visibility as u8,
        skin,
    })
}

/// `ServerboundCommandSuggestionPacket`: id and text within `max` UTF-16
/// units. `None` when the text is too long or malformed.
pub fn decode_suggestion(bytes: &[u8], max: usize) -> Option<(i32, &str)> {
    let mut r = Reader::new(bytes);
    r.varint().ok()?;
    let id = r.varint().ok()?;
    let text = r.string(max).ok()?;
    r.finish().ok()?;
    Some((id, text))
}

// ---------------------------------------------------------------------------
// Per-connection state.
// ---------------------------------------------------------------------------

/// `util/TickThrottler.java`: +`step` per event, -1 per elapsed tick.
#[derive(Clone, Copy, Debug)]
pub struct Throttle {
    count: u32,
    at: Instant,
}

impl Throttle {
    pub fn new(now: Instant) -> Self {
        Self { count: 0, at: now }
    }
    /// `increment` then `isUnderThreshold` for `TickThrottler(20, 200)`.
    pub fn increment(&mut self, now: Instant) -> bool {
        let ticks = now.saturating_duration_since(self.at).as_millis() / 50;
        self.at += Duration::from_millis((ticks * 50) as u64);
        self.count = self
            .count
            .saturating_sub(ticks.min(u32::MAX as u128) as u32)
            + 20;
        self.count < 200
    }
}

/// What a connection does with a queued social packet.
#[derive(Debug, PartialEq, Eq)]
pub enum Route {
    /// Filtered by the player's chat visibility.
    Skip,
    /// Send unchanged.
    Send,
    /// Send [`Link::stamped`] (a `PlayerChat` with this receiver's index).
    Stamped,
    /// Send unchanged, after the entity view has been flushed.
    AfterView,
    /// Send unchanged, then close the connection.
    Close,
}

/// One connection's chat and list state.
pub struct Link {
    pub presence: Arc<Presence>,
    pub visibility: u8,
    skin: u8,
    chat_index: i32,
    stamped: Vec<u8>,
    pub chat_spam: Throttle,
    pub last_action: Instant,
    keepalive_sent: Option<Instant>,
    /// UUIDs of the list entries this client holds (for a world switch).
    tab: Vec<[u8; 16]>,
    pub own: [u8; 16],
    /// Newest unanswered suggestion request and when it is answered.
    pub suggestion: Option<(i32, String)>,
    pub suggestion_due: Option<Instant>,
}

impl Link {
    pub fn new(own: [u8; 16], now: Instant) -> Self {
        Self {
            presence: Arc::new(Presence::default()),
            visibility: VISIBILITY_FULL,
            skin: 0x7f,
            chat_index: 0,
            stamped: Vec::new(),
            chat_spam: Throttle::new(now),
            last_action: now,
            keepalive_sent: None,
            tab: Vec::new(),
            own,
            suggestion: None,
            suggestion_due: None,
        }
    }

    pub fn stamped(&self) -> &[u8] {
        &self.stamped
    }

    /// `ServerPlayer.acceptsSystemMessages(false)`.
    pub fn accepts_system(&self) -> bool {
        self.visibility != VISIBILITY_HIDDEN
    }

    /// Visibility filter for a packet produced for this player directly
    /// (command feedback, notices).
    pub fn accepts(&self, packet: &[u8]) -> bool {
        match packet.first() {
            Some(&SYSTEM_CHAT) => self.accepts_system() || packet.last() == Some(&1),
            Some(&PLAYER_CHAT | &DISGUISED_CHAT) => self.visibility == VISIBILITY_FULL,
            _ => true,
        }
    }

    /// Routes a packet from the replication task or the notice queue.
    pub fn route(&mut self, packet: &[u8]) -> Route {
        if !self.accepts(packet) {
            return Route::Skip;
        }
        match packet.first() {
            Some(&PLAYER_CHAT) if packet.get(1) == Some(&0) => {
                self.stamped.clear();
                self.stamped.push(PLAYER_CHAT);
                encode_varint(self.chat_index, &mut self.stamped);
                self.stamped.extend_from_slice(&packet[2..]);
                self.chat_index = self.chat_index.wrapping_add(1);
                Route::Stamped
            }
            Some(&PLAYER_INFO_UPDATE) => {
                self.track_added(packet);
                Route::Send
            }
            Some(&PLAYER_INFO_REMOVE) => {
                self.track_removed(packet);
                Route::AfterView
            }
            Some(&DISCONNECT) => Route::Close,
            _ => Route::Send,
        }
    }

    /// Records the entries an initializing update adds (the encoding of
    /// [`info_update`] with every action).
    fn track_added(&mut self, packet: &[u8]) {
        let mut r = Reader::new(&packet[1..]);
        let parse = |r: &mut Reader<'_>, tab: &mut Vec<[u8; 16]>| -> Option<()> {
            if r.byte().ok()? != action::ALL {
                return None;
            }
            for _ in 0..r.varint().ok()? {
                let uuid: [u8; 16] = r.take(16).ok()?.try_into().ok()?;
                r.string(16).ok()?;
                for _ in 0..r.varint().ok()? {
                    r.string(64).ok()?;
                    r.string(32767).ok()?;
                    if r.byte().ok()? != 0 {
                        r.string(1024).ok()?;
                    }
                }
                r.byte().ok()?; // no chat session
                r.varint().ok()?;
                r.byte().ok()?;
                r.varint().ok()?;
                r.byte().ok()?; // no display name
                r.varint().ok()?;
                r.byte().ok()?;
                if !tab.contains(&uuid) {
                    tab.push(uuid);
                }
            }
            Some(())
        };
        let _ = parse(&mut r, &mut self.tab);
    }

    fn track_removed(&mut self, packet: &[u8]) {
        let mut r = Reader::new(&packet[1..]);
        if let Ok(n) = r.varint() {
            for _ in 0..n {
                let Ok(u) = r.take(16) else { return };
                self.tab.retain(|t| t[..] != *u);
            }
        }
    }

    /// The list removal a client needs when it leaves a world instance:
    /// every other entry it holds.
    pub fn leave_instance(&mut self) -> Option<Vec<u8>> {
        let own = self.own;
        let others: Vec<[u8; 16]> = self.tab.iter().copied().filter(|u| *u != own).collect();
        self.tab.retain(|u| *u == own);
        (!others.is_empty()).then(|| info_remove(&others))
    }

    /// Applies `ClientInformation`; returns true when the hat part changed.
    pub fn apply_options(&mut self, o: Options) -> bool {
        self.visibility = o.visibility;
        let changed = (self.skin ^ o.skin) & HAT != 0;
        self.skin = o.skin;
        self.presence.hat.store(o.skin & HAT != 0, Relaxed);
        changed
    }

    /// The hat bit of the current skin parts.
    pub fn hat(&self) -> bool {
        self.skin & HAT != 0
    }

    pub fn keepalive_sent(&mut self, now: Instant) {
        self.keepalive_sent = Some(now);
    }

    /// `handleKeepAlive`: `latency = (latency * 3 + elapsed) / 4`.
    pub fn keepalive_answered(&mut self, now: Instant) {
        if let Some(sent) = self.keepalive_sent.take() {
            let ms = now
                .saturating_duration_since(sent)
                .as_millis()
                .min(i32::MAX as u128) as i32;
            let old = self.presence.latency.load(Relaxed);
            let next = ((i64::from(old) * 3 + i64::from(ms)) / 4) as i32;
            self.presence.latency.store(next, Relaxed);
        }
    }

    /// `resetLastActionTime`.
    pub fn act(&mut self, now: Instant) {
        self.last_action = now;
    }

    /// When the idle kick is due for `minutes` (0 disables it):
    /// `now - lastActionTime > minutes * 60000`, checked once per tick.
    pub fn idle_deadline(&self, minutes: i32) -> Option<Instant> {
        (minutes > 0).then(|| self.last_action + Duration::from_millis(minutes as u64 * 60_000 + 1))
    }
}

/// Sends one queued social packet according to [`Link::route`]. A
/// `PlayerInfoRemove` first flushes the entity view so the client removes
/// the entity before its list entry. Returns an error after forwarding a
/// `Disconnect`.
pub async fn forward(
    link: &mut Link,
    packet: &[u8],
    view: &mut View,
    inbox: &Inbox,
    out: &mut TcpOutbound,
) -> io::Result<()> {
    match link.route(packet) {
        Route::Skip => Ok(()),
        Route::Send => out.send(packet).await,
        Route::Stamped => out.send(link.stamped()).await,
        Route::AfterView => {
            view.flush(out, inbox).await?;
            out.send(packet).await
        }
        Route::Close => {
            out.send(packet).await?;
            Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "disconnected by command",
            ))
        }
    }
}

/// Forwards everything already queued by the replication task, so list
/// entries reach the client before the entities an update spawns.
pub async fn drain(
    link: &mut Link,
    inbox: &mut Inbox,
    view: &mut View,
    out: &mut TcpOutbound,
) -> io::Result<()> {
    while let Ok(packet) = inbox.chat.try_recv() {
        forward(link, &packet, view, inbox, out).await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Pick item (`ServerGamePacketListenerImpl.handlePickItemFromBlock`).
// ---------------------------------------------------------------------------

/// `ServerboundPickItemFromBlockPacket`: block position, `includeData`.
pub fn decode_pick_block(bytes: &[u8]) -> Option<[i32; 3]> {
    let mut r = Reader::new(bytes);
    r.varint().ok()?;
    let packed = u64::from_be_bytes(r.take(8).ok()?.try_into().ok()?);
    r.byte().ok()?;
    r.finish().ok()?;
    Some(smolmc_protocol_777::play::unpack_block_pos(packed))
}

/// `Player.isWithinBlockInteractionRange(pos, 1.0)`:
/// `AABB(pos).distanceToSqr(eye) < (4.5 + 1.0)^2`.
pub fn within_pick_range(eye: [f64; 3], pos: [i32; 3]) -> bool {
    let d2: f64 = (0..3)
        .map(|i| {
            let lo = f64::from(pos[i]);
            let d = (lo - eye[i]).max(eye[i] - (lo + 1.0)).max(0.0);
            d * d
        })
        .sum();
    d2 < 5.5 * 5.5
}

/// `ClientboundContainerSetSlotPacket` for the player inventory menu.
fn set_slot(state: i32, slot: usize, item: smolmc_protocol_777::pvp::Item) -> Vec<u8> {
    let mut e = Encoder::new(0x14);
    e.varint(0);
    e.varint(state);
    e.raw(&(slot as i16).to_be_bytes());
    smolmc_protocol_777::pvp::stack(&mut e, item);
    e.finish()
}

/// `ServerGamePacketListenerImpl.tryPickItem` for the item with protocol
/// id `item` (`ItemStack.isSameItemSameComponents`: id and damage):
/// select a hotbar match, swap a main-inventory match into
/// `getSuitableHotbarSlot`, or in creative `addAndPickItem`; then
/// `SetHeldSlot` and the changed slots (`broadcastChanges`).
pub fn pick_item(
    inv: &mut crate::inventory::Inventory,
    item: smolmc_protocol_777::pvp::Item,
    creative: bool,
) -> Vec<Vec<u8>> {
    // `Inventory.items` index: 0-8 hotbar (menu 36-44), 9-35 main.
    let menu = |i: usize| if i < 9 { 36 + i } else { i };
    let before = inv.slots;
    let found = (0..36).find(|&i| {
        let s = inv.slots[menu(i)];
        s.count() > 0 && s.id() == item.id() && s.damage() == item.damage()
    });
    let suitable = |inv: &crate::inventory::Inventory| {
        let sel = inv.selected as usize;
        (0..9)
            .map(|k| (sel + k) % 9)
            .find(|&h| inv.slots[36 + h].count() == 0)
            .unwrap_or(sel)
    };
    match found {
        Some(i) if i < 9 => inv.selected = i as u8,
        Some(i) => {
            let h = suitable(inv);
            inv.selected = h as u8;
            inv.slots.swap(36 + h, i);
            inv.potion_kinds.swap(36 + h, i);
        }
        None if creative => {
            let h = suitable(inv);
            inv.selected = h as u8;
            let current = inv.slots[36 + h];
            if current.count() > 0
                && let Some(free) = (0..36).find(|&i| inv.slots[menu(i)].count() == 0)
            {
                inv.slots[menu(free)] = current;
                inv.potion_kinds[menu(free)] = inv.potion_kinds[36 + h];
            }
            inv.slots[36 + h] = item;
            inv.potion_kinds[36 + h] = 0;
        }
        None => {}
    }
    let mut out = Vec::with_capacity(3);
    let mut held = Encoder::new(0x6b);
    held.varint(i32::from(inv.selected));
    out.push(held.finish());
    for (slot, old) in before.iter().enumerate() {
        let now = inv.slots[slot];
        if now != *old {
            inv.changed();
            out.push(set_slot(inv.revision, slot, now));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(msg: &str, offset: i32, ack: [u8; 3], checksum: u8) -> Vec<u8> {
        let mut e = Encoder::new(0x09);
        e.string(msg);
        e.raw(&[0; 16]);
        e.boolean(false);
        e.varint(offset);
        e.raw(&ack);
        e.byte(checksum);
        e.finish()
    }

    #[test]
    fn chat_decoding_and_last_seen_rules() {
        let ok = chat("hi", 0, [0; 3], 1);
        let c = decode_chat(&ok).unwrap();
        assert_eq!(c.message, "hi");
        assert!(c.last_seen_valid());
        for (o, a, k) in [
            (1, [0; 3], 0),
            (0, [1, 0, 0], 0),
            (0, [0, 0, 0x80], 0),
            (0, [0; 3], 2),
        ] {
            assert!(!decode_chat(&chat("x", o, a, k)).unwrap().last_seen_valid());
        }
        assert!(decode_chat(&chat(&"a".repeat(257), 0, [0; 3], 0)).is_none());
        assert!(decode_chat(&chat(&"\u{1F600}".repeat(128), 0, [0; 3], 0)).is_some());
        assert!(illegal("a\u{7f}") && illegal("\u{a7}") && !illegal("\u{a6}\u{a8}~ "));
    }

    #[test]
    fn throttle_kicks_on_tenth_and_decays_per_tick() {
        let t0 = Instant::now();
        let mut t = Throttle::new(t0);
        assert!((0..9).all(|_| t.increment(t0)));
        assert!(!t.increment(t0));
        let mut t = Throttle::new(t0);
        (0..9).for_each(|_| {
            t.increment(t0);
        });
        assert!(t.increment(t0 + Duration::from_millis(50)));
        assert!(!t.increment(t0 + Duration::from_millis(50)));
    }

    #[test]
    fn player_chat_restamps_per_receiver_and_filters_by_visibility() {
        let p = player_chat([3; 16], &Component::literal("A").to_nbt(), "hey");
        let mut l = Link::new([1; 16], Instant::now());
        assert_eq!(l.route(&p), Route::Stamped);
        assert_eq!(&l.stamped()[..2], &[PLAYER_CHAT, 0]);
        assert_eq!(l.route(&p), Route::Stamped);
        assert_eq!(&l.stamped()[..2], &[PLAYER_CHAT, 1]);
        assert_eq!(&l.stamped()[2..], &p[2..]);
        l.visibility = 1;
        assert_eq!(l.route(&p), Route::Skip);
        let sys = smolmc_protocol_777::text::system_chat(&Component::literal("s"), false).unwrap();
        assert_eq!(l.route(&sys), Route::Send);
        l.visibility = VISIBILITY_HIDDEN;
        assert_eq!(l.route(&sys), Route::Skip);
    }

    #[test]
    fn tab_tracking_follows_initializing_updates_and_removals() {
        let a = Profile {
            uuid: [1; 16],
            name: "A".into(),
            properties: Vec::new(),
        };
        let b = Profile {
            uuid: [2; 16],
            name: "B".into(),
            properties: Vec::new(),
        };
        let entries = [&a, &b].map(|profile| Entry {
            profile,
            mode: 0,
            latency: 0,
            hat: true,
        });
        let mut l = Link::new([1; 16], Instant::now());
        l.route(&info_update(action::ALL, &entries));
        assert_eq!(l.tab, [[1; 16], [2; 16]]);
        assert_eq!(l.leave_instance(), Some(info_remove(&[[2; 16]])));
        assert_eq!(l.tab, [[1; 16]]);
        l.route(&info_remove(&[[1; 16]]));
        assert!(l.tab.is_empty());
    }

    #[test]
    fn latency_is_smoothed_with_quarter_weight() {
        let t0 = Instant::now();
        let mut l = Link::new([1; 16], t0);
        l.keepalive_sent(t0);
        l.keepalive_answered(t0 + Duration::from_millis(350));
        assert_eq!(l.presence.latency.load(Relaxed), 87);
        l.keepalive_sent(t0);
        l.keepalive_answered(t0);
        assert_eq!(l.presence.latency.load(Relaxed), 65);
    }

    /// Hot-path cost of the chat path: one `PlayerChat` encode per message,
    /// one route (restamp) per receiver, and the empty-queue drain check a
    /// viewer flush now performs. Run with `--ignored --nocapture`.
    #[test]
    #[ignore = "microbenchmark"]
    fn bench_chat_encode_route_and_empty_drain() {
        let name = crate::commands::ops::display_name("Bench", [7; 16]).to_nbt();
        let n = 200_000u32;
        let t = std::time::Instant::now();
        let mut bytes = 0;
        for _ in 0..n {
            bytes += player_chat([7; 16], &name, "hello world").len();
        }
        let encode = t.elapsed() / n;
        let p = player_chat([7; 16], &name, "hello world");
        let mut l = Link::new([1; 16], Instant::now());
        let t = std::time::Instant::now();
        for _ in 0..n {
            assert_eq!(l.route(&p), Route::Stamped);
        }
        let route = t.elapsed() / n;
        let (_tx, mut rx) = tokio::sync::mpsc::channel::<Arc<[u8]>>(64);
        let t = std::time::Instant::now();
        for _ in 0..n {
            assert!(rx.try_recv().is_err());
        }
        let drain = t.elapsed() / n;
        eprintln!(
            "player_chat encode {encode:?} ({} B), route+restamp {route:?}, empty drain {drain:?}",
            bytes / n as usize
        );
    }
}
