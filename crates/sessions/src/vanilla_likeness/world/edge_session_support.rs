//! Shared helpers for the Play-session lifecycle, validation and chat edge
//! cases (`world::edge_session_*`). Status: awaiting independent validation.
//!
//! Every scenario that stock vanilla can reproduce runs on both backends
//! (`harness::backend::Backend`): a SmolMC `#[tokio::test]` plus an
//! `#[ignore]`d stock witness built by [`dual!`]. Scenarios whose expected
//! value depends on the server's *wall clock* (keep-alive, latency, idle
//! timeout, spam decay, the 60-tick load timeout) are tick-exact only on the
//! SmolMC backend: stock vanilla measures them with `Util.getMillis()` and
//! ticks its connections in real time even under `tick freeze`
//! (`MinecraftServer.tickServer` -> `tickChildren` -> `tickConnection` /
//! `PlayerList.tick` run every real tick; only level ticking is frozen).
//! Their stock witnesses therefore assert only the structural part.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - Decoders below follow the 26.3 stream codecs cited on each function.
//! - Stock profile `smolmc-flat` runs `enforce-secure-profile=false`,
//!   `online-mode=false` and otherwise default `server.properties`
//!   (`server/dedicated/DedicatedServerProperties.java`: `max-players` 20,
//!   `motd` "A Minecraft Server", `chat-spam-threshold-seconds` 10,
//!   `command-spam-threshold-seconds` 10, `player-idle-timeout` 0,
//!   `view-distance` 10). The SmolMC expectations are the same defaults.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, R, Rd, Text, Wr};
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{
    Client, ClientState, Event, Server, fmt_events, operator_gate_reached,
};
use crate::vanilla_likeness::vanilla::{play_cb as cb, play_sb as sb};
use std::time::Duration;

/// Generates a SmolMC test and an ignored stock witness for one scenario.
macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let b = $crate::vanilla_likeness::harness::backend::Backend::smolmc(
                $crate::vanilla_likeness::harness::Spec::survival(),
            )
            .await;
            $scenario(&b $(, $arg)*).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = $crate::vanilla_likeness::harness::backend::Backend::stock("smolmc-flat").await;
            $scenario(&b $(, $arg)*).await;
        }
    )*};
}
pub(super) use dual;

/// `ServerCommonPacketListenerImpl.LATENCY_CHECK_INTERVAL` (15000 ms) at
/// 50 ms per tick.
pub(super) const KEEP_ALIVE_TICKS: u64 = 15_000 / 50;
pub(super) const TIMEOUT: &str = "disconnect.timeout";
pub(super) const ILLEGAL: &str = "multiplayer.disconnect.illegal_characters";
pub(super) const SPAM: &str = "disconnect.spam";
pub(super) const CHAT_VALIDATION: &str = "multiplayer.disconnect.chat_validation_failed";
pub(super) const GENERIC: &str = "disconnect.genericReason";

/// `network/Connection.java` `exceptionCaught` (lines 122-139): a decoder
/// failure sends `disconnect.genericReason` with the single argument
/// `"Internal Exception: " + cause`. `network/codec/IdDispatchCodec.java`
/// `decode` (33-40) wraps a body failure in
/// `DecoderException("Failed to decode packet '" + type + "'")`
/// (`PacketType.toString` = `"serverbound/" + id`), and netty's
/// `ByteToMessageDecoder` rethrows a `DecoderException` unchanged.
pub(super) fn decode_failure(packet: &str) -> String {
    format!(
        "{GENERIC}[Internal Exception: io.netty.handler.codec.DecoderException: Failed to decode packet 'serverbound/minecraft:{packet}']"
    )
}

pub(super) fn smol(b: &Backend) -> Option<&Server> {
    match b {
        Backend::SmolMc(s) => Some(s),
        Backend::Stock(_) => None,
    }
}

/// Lets in-flight traffic arrive without advancing SmolMC's virtual clock.
pub(super) async fn settle(b: &Backend) {
    b.quiet().await;
}

/// Lets `ticks` server ticks pass: virtual ticks on SmolMC, real time on a
/// stock server (whose connections tick in real time).
pub(super) async fn pass(b: &Backend, ticks: u64) {
    match b {
        Backend::SmolMc(s) => s.tick(ticks).await,
        Backend::Stock(s) => {
            tokio::time::sleep(Duration::from_millis(ticks * 50)).await;
            s.quiet().await;
        }
    }
}

/// Waits until `pred` holds: at most `max` virtual ticks on SmolMC, or
/// `max` ticks of real time (doubled, plus 5 s of slack for a loaded stock
/// JVM) on a stock server.
pub(super) async fn wait_for(
    b: &Backend,
    c: &Client,
    max: u64,
    what: &str,
    pred: impl Fn(&ClientState) -> bool,
) {
    match b {
        Backend::SmolMc(s) => {
            s.until(c, max, what, pred).await;
        }
        Backend::Stock(s) => {
            s.quiet().await;
            let end = std::time::Instant::now() + Duration::from_millis(max * 100 + 5_000);
            loop {
                if pred(&c.st()) {
                    return;
                }
                if std::time::Instant::now() > end {
                    let st = c.st();
                    panic!(
                        "stock: condition `{what}` not reached for {}; last events:\n{}\nclosed: {:?}",
                        st.name,
                        fmt_events(&st.events[st.events.len().saturating_sub(25)..]),
                        st.closed
                    );
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }
}

/// The client's position, waiting for the first PlayerPosition (a stock
/// join returns as soon as the console logs it, possibly before the
/// teleport arrives).
pub(super) async fn position(b: &Backend, c: &Client) -> [f64; 3] {
    wait_for(b, c, 40, "first PlayerPosition", |st| {
        st.position.is_some() && st.pending_teleport.is_none()
    })
    .await;
    c.position()
}

/// Grants operator status (vanilla console `/op <name>`, OWNER level) and
/// waits for `EntityEvent(28)` followed by `Commands`
/// (`PlayerList.sendPlayerPermissionLevel`). On SmolMC this is the
/// harness's `grant_operator` (currently `MISSING FUNCTIONALITY`).
pub(super) async fn op(b: &Backend, c: &Client, name: &str) {
    match b {
        Backend::SmolMc(s) => s.grant_operator(c).await,
        Backend::Stock(s) => {
            let mark = c.mark();
            let entity = c.entity();
            s.op(name).await;
            wait_for(b, c, 40, "stock operator gate", |st| {
                operator_gate_reached(&st.events[mark..], entity)
            })
            .await;
        }
    }
}

/// Plain texts (`Text::plain`) of every Play Disconnect in `events`.
pub(super) fn disconnects(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect()
}

/// Asserts exactly one Play Disconnect with plain text `want` since `mark`
/// and a closed connection.
pub(super) fn assert_kicked(c: &Client, mark: usize, want: &str) {
    let events = c.events_since(mark);
    assert_eq!(
        disconnects(&events),
        [want.to_owned()],
        "{}: Play disconnect reasons:\n{}",
        c.st().name,
        fmt_events(&events)
    );
    let closed = c.st().closed.clone();
    assert!(
        closed.is_some(),
        "{}: connection must close after the Disconnect",
        c.st().name
    );
}

/// Asserts no Disconnect arrived since `mark` and the connection is open.
pub(super) fn assert_connected(c: &Client, mark: usize) {
    let events = c.events_since(mark);
    let reasons = disconnects(&events);
    assert!(
        reasons.is_empty(),
        "{}: unexpected disconnect {reasons:?}:\n{}",
        c.st().name,
        fmt_events(&events)
    );
    c.assert_healthy();
}

/// Plain texts of non-overlay SystemChat packets since `mark`.
pub(super) fn system_texts(events: &[Event], overlay: bool) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat { text, overlay: o } if *o == overlay => Some(plain(text)),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Serverbound encoders (vanilla `Serverbound*Packet` codecs).
// ---------------------------------------------------------------------------

/// `ServerboundChatPacket.STREAM_CODEC`: `stringUtf8(256)` message,
/// `ByteBufCodecs.INSTANT` (i64 epoch millis), i64 salt,
/// `Optional<MessageSignature>` (bool + 256 bytes),
/// `LastSeenMessages.Update` (VarInt offset, `fixedBitSet(20)` = 3 bytes,
/// i8 checksum).
pub(super) fn chat_full(
    msg: &str,
    timestamp: i64,
    salt: i64,
    signature: Option<[u8; 256]>,
    offset: i32,
    acknowledged: [u8; 3],
    checksum: u8,
) -> Vec<u8> {
    let mut w = Wr::packet(sb::CHAT);
    w.string(msg).i64(timestamp).i64(salt);
    match signature {
        Some(s) => {
            w.bool(true).raw(&s);
        }
        None => {
            w.bool(false);
        }
    }
    w.varint(offset).raw(&acknowledged).u8(checksum);
    w.finish()
}

/// A plain unsigned chat (timestamp 0, salt 0, no signature, empty update,
/// checksum 0 = `Update.IGNORE_CHECKSUM`).
pub(super) fn chat(msg: &str) -> Vec<u8> {
    chat_full(msg, 0, 0, None, 0, [0; 3], 0)
}

/// `ServerboundChatAckPacket`: VarInt offset.
pub(super) fn chat_ack(offset: i32) -> Vec<u8> {
    Wr::packet(sb::CHAT_ACK).varint(offset).finish()
}

/// `ServerboundCommandSuggestionPacket`: VarInt id, `stringUtf8(max)`.
pub(super) fn suggestion(id: i32, command: &str) -> Vec<u8> {
    Wr::packet(sb::COMMAND_SUGGESTION)
        .varint(id)
        .string(command)
        .finish()
}

/// `server/level/ClientInformation.java` `write`: language (16), byte view
/// distance, `ChatVisiblity` VarInt (FULL 0, SYSTEM 1, HIDDEN 2), bool
/// colors, u8 model customisation, `HumanoidArm` VarInt (RIGHT 1), bool
/// text filtering, bool allows listing, `ParticleStatus` VarInt (ALL 0).
#[derive(Clone, Copy)]
pub(super) struct Info {
    pub view: i8,
    pub chat: i32,
    pub skin: u8,
}
impl Default for Info {
    /// The harness's own configuration-phase values (`harness/mod.rs`
    /// `configure_client`: view 8, FULL, skin parts 0x7f).
    fn default() -> Self {
        Self {
            view: 8,
            chat: 0,
            skin: 0x7f,
        }
    }
}
pub(super) fn client_info(i: Info) -> Vec<u8> {
    let mut w = Wr::packet(sb::CLIENT_INFORMATION);
    w.string("en_us")
        .u8(i.view as u8)
        .varint(i.chat)
        .bool(true)
        .u8(i.skin)
        .varint(1)
        .bool(false)
        .bool(true)
        .varint(0);
    w.finish()
}

/// `ServerboundPickItemFromBlockPacket`: BlockPos, bool includeData.
pub(super) fn pick_block(pos: [i32; 3], include_data: bool) -> Vec<u8> {
    Wr::packet(sb::PICK_ITEM_FROM_BLOCK)
        .block_pos(pos)
        .bool(include_data)
        .finish()
}

/// `ServerboundPickItemFromEntityPacket`: VarInt id, bool includeData.
pub(super) fn pick_entity(id: i32, include_data: bool) -> Vec<u8> {
    Wr::packet(sb::PICK_ITEM_FROM_ENTITY)
        .varint(id)
        .bool(include_data)
        .finish()
}

/// `ServerboundSelectBundleItemPacket`: VarInt slotId, VarInt
/// selectedItemIndex.
pub(super) fn select_bundle(slot: i32, index: i32) -> Vec<u8> {
    Wr::packet(sb::BUNDLE_ITEM_SELECTED)
        .varint(slot)
        .varint(index)
        .finish()
}

/// `ServerboundChatSessionUpdatePacket` = `RemoteChatSession.Data`:
/// UUID session, `ProfilePublicKey.Data` (INSTANT i64, `byteArray(512)` key,
/// `byteArray(4096)` signature).
pub(super) fn chat_session(key: &[u8], signature: &[u8]) -> Vec<u8> {
    let mut w = Wr::packet(sb::CHAT_SESSION_UPDATE);
    w.raw(&[0x11; 16])
        .i64(4_102_444_800_000)
        .varint(key.len() as i32)
        .raw(key)
        .varint(signature.len() as i32)
        .raw(signature);
    w.finish()
}

// ---------------------------------------------------------------------------
// Clientbound decoders.
// ---------------------------------------------------------------------------

/// `network/chat/ChatTypeDecoration.java` `STREAM_CODEC`: translation key,
/// parameter list, style.
fn skip_decoration(r: &mut Rd<'_>) -> R<String> {
    let key = r.string()?;
    let n = r.varint()?;
    for _ in 0..n {
        r.varint()?;
    }
    r.nbt()?;
    Ok(key)
}

/// `ChatType.Bound.STREAM_CODEC`: `ByteBufCodecs.holder` (VarInt 0 = inline,
/// else registry id + 1), sender name, optional target name.
#[derive(Debug, Clone)]
pub(super) struct Bound {
    /// Registry index of the chat type, or `None` for an inline type.
    pub chat_type: Option<i32>,
    pub inline_key: Option<String>,
    pub name: Text,
    pub target: Option<Text>,
}
fn read_bound(r: &mut Rd<'_>) -> R<Bound> {
    let holder = r.varint()?;
    let (chat_type, inline_key) = if holder == 0 {
        let k = skip_decoration(r)?;
        skip_decoration(r)?;
        (None, Some(k))
    } else {
        (Some(holder - 1), None)
    };
    Ok(Bound {
        chat_type,
        inline_key,
        name: r.text()?,
        target: r.optional(|r| r.text())?,
    })
}

/// `ClientboundPlayerChatPacket.STREAM_CODEC`: VarInt globalIndex, UUID
/// sender, VarInt index, optional 256-byte signature,
/// `SignedMessageBody.Packed` (`stringUtf8(256)`, INSTANT, i64 salt,
/// `LastSeenMessages.Packed` list(20) of `MessageSignature.Packed` = VarInt
/// id+1, 256 bytes when 0), optional unsigned content, `FilterMask`
/// (VarInt type; PARTIALLY_FILTERED carries a BitSet as a long array),
/// `ChatType.Bound`.
#[derive(Debug, Clone)]
pub(super) struct PlayerChat {
    pub global_index: i32,
    pub sender: [u8; 16],
    pub index: i32,
    pub signed: bool,
    pub content: String,
    pub timestamp: i64,
    pub salt: i64,
    pub last_seen: usize,
    pub unsigned: Option<Text>,
    pub filter: i32,
    pub bound: Bound,
}
pub(super) fn decode_player_chat(raw: &[u8]) -> R<PlayerChat> {
    let mut r = Rd::new(raw);
    let global_index = r.varint()?;
    let sender = r.uuid()?;
    let index = r.varint()?;
    let signed = r.bool()?;
    if signed {
        r.take(256)?;
    }
    let content = r.string()?;
    let timestamp = r.i64()?;
    let salt = r.i64()?;
    let n = r.varint()?;
    for _ in 0..n {
        if r.varint()? == 0 {
            r.take(256)?;
        }
    }
    let unsigned = r.optional(|r| r.text())?;
    let filter = r.varint()?;
    if filter == 2 {
        let longs = r.varint()?;
        for _ in 0..longs {
            r.i64()?;
        }
    }
    let bound = read_bound(&mut r)?;
    r.finish()?;
    Ok(PlayerChat {
        global_index,
        sender,
        index,
        signed,
        content,
        timestamp,
        salt,
        last_seen: n as usize,
        unsigned,
        filter,
        bound,
    })
}

/// Every decodable PlayerChat since `events`.
pub(super) fn player_chats(events: &[Event]) -> Vec<PlayerChat> {
    events
        .iter()
        .filter(|e| e.id == cb::PLAYER_CHAT)
        .map(|e| {
            decode_player_chat(&e.raw)
                .unwrap_or_else(|err| panic!("PlayerChat at t{} undecodable: {err}", e.tick))
        })
        .collect()
}

/// `ClientboundDisguisedChatPacket.STREAM_CODEC`: TRUSTED component,
/// `ChatType.Bound`.
#[derive(Debug, Clone)]
pub(super) struct Disguised {
    pub message: Text,
    pub bound: Bound,
}
pub(super) fn disguised_chats(events: &[Event]) -> Vec<Disguised> {
    events
        .iter()
        .filter(|e| e.id == cb::DISGUISED_CHAT)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let d = (|| -> R<Disguised> {
                let message = r.text()?;
                let bound = read_bound(&mut r)?;
                r.finish()?;
                Ok(Disguised { message, bound })
            })()
            .unwrap_or_else(|err| panic!("DisguisedChat at t{} undecodable: {err}", e.tick));
            d
        })
        .collect()
}

/// One `ClientboundPlayerInfoUpdatePacket.Entry` as written for `actions`.
#[derive(Debug, Clone, Default)]
pub(super) struct InfoEntry {
    pub uuid: [u8; 16],
    pub name: Option<String>,
    pub properties: Option<usize>,
    pub chat_session: Option<bool>,
    pub game_mode: Option<i32>,
    pub listed: Option<bool>,
    pub latency: Option<i32>,
    pub display_name: Option<Option<Text>>,
    pub list_order: Option<i32>,
    pub hat: Option<bool>,
}
#[derive(Debug, Clone)]
pub(super) struct InfoUpdate {
    /// `writeEnumSet` bit set over the 8 `Action` ordinals (one byte).
    pub actions: u8,
    pub entries: Vec<InfoEntry>,
}
/// `ClientboundPlayerInfoUpdatePacket` (`write`, `entryCodec`, `Action`):
/// enum set byte; list of entries; each entry is a UUID followed by every
/// present action's field in ordinal order: ADD_PLAYER (name `stringUtf8(16)`,
/// `GAME_PROFILE_PROPERTIES` = count, name, value, optional signature),
/// INITIALIZE_CHAT (nullable `RemoteChatSession.Data`), UPDATE_GAME_MODE
/// (VarInt), UPDATE_LISTED (bool), UPDATE_LATENCY (VarInt),
/// UPDATE_DISPLAY_NAME (nullable component), UPDATE_LIST_ORDER (VarInt),
/// UPDATE_HAT (bool).
pub(super) fn decode_info_update(raw: &[u8]) -> R<InfoUpdate> {
    let mut r = Rd::new(raw);
    let actions = r.u8()?;
    let n = r.varint()?;
    let mut entries = Vec::new();
    for _ in 0..n {
        let mut e = InfoEntry {
            uuid: r.uuid()?,
            ..Default::default()
        };
        if actions & 1 != 0 {
            e.name = Some(r.string()?);
            let count = r.varint()?;
            for _ in 0..count {
                r.string()?;
                r.string()?;
                r.optional(|r| r.string())?;
            }
            e.properties = Some(count as usize);
        }
        if actions & 2 != 0 {
            let present = r.bool()?;
            if present {
                r.uuid()?;
                r.i64()?;
                let k = r.varint()?;
                r.take(k as usize)?;
                let s = r.varint()?;
                r.take(s as usize)?;
            }
            e.chat_session = Some(present);
        }
        if actions & 4 != 0 {
            e.game_mode = Some(r.varint()?);
        }
        if actions & 8 != 0 {
            e.listed = Some(r.bool()?);
        }
        if actions & 16 != 0 {
            e.latency = Some(r.varint()?);
        }
        if actions & 32 != 0 {
            e.display_name = Some(r.optional(|r| r.text())?);
        }
        if actions & 64 != 0 {
            e.list_order = Some(r.varint()?);
        }
        if actions & 128 != 0 {
            e.hat = Some(r.bool()?);
        }
        entries.push(e);
    }
    r.finish()?;
    Ok(InfoUpdate { actions, entries })
}

/// `(seq, update)` for every PlayerInfoUpdate in `events`.
pub(super) fn info_updates(events: &[Event]) -> Vec<(usize, u64, InfoUpdate)> {
    events
        .iter()
        .filter(|e| e.id == cb::PLAYER_INFO_UPDATE)
        .map(|e| {
            (
                e.seq,
                e.tick,
                decode_info_update(&e.raw).unwrap_or_else(|err| {
                    panic!("PlayerInfoUpdate at t{} undecodable: {err}", e.tick)
                }),
            )
        })
        .collect()
}

/// `ClientboundPlayerInfoRemovePacket`: list of UUIDs.
pub(super) fn info_removes(events: &[Event]) -> Vec<(usize, Vec<[u8; 16]>)> {
    events
        .iter()
        .filter(|e| e.id == cb::PLAYER_INFO_REMOVE)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let n = r.varint().expect("PlayerInfoRemove count");
            let ids = (0..n).map(|_| r.uuid().expect("uuid")).collect();
            r.finish().expect("PlayerInfoRemove trailing bytes");
            (e.seq, ids)
        })
        .collect()
}

/// `ClientboundCommandSuggestionsPacket.STREAM_CODEC`: VarInt id, VarInt
/// start, VarInt length, list of (STRING text, optional tooltip).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Suggestions {
    pub id: i32,
    pub start: i32,
    pub length: i32,
    pub texts: Vec<String>,
}
pub(super) fn suggestions(events: &[Event]) -> Vec<Suggestions> {
    events
        .iter()
        .filter(|e| e.id == cb::COMMAND_SUGGESTIONS)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            (|| -> R<Suggestions> {
                let id = r.varint()?;
                let start = r.varint()?;
                let length = r.varint()?;
                let n = r.varint()?;
                let mut texts = Vec::new();
                for _ in 0..n {
                    texts.push(r.string()?);
                    r.optional(|r| r.text())?;
                }
                r.finish()?;
                Ok(Suggestions {
                    id,
                    start,
                    length,
                    texts,
                })
            })()
            .unwrap_or_else(|err| panic!("CommandSuggestions at t{} undecodable: {err}", e.tick))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Component structure checks.
// ---------------------------------------------------------------------------

fn s<'a>(n: &'a Nbt, key: &str) -> Option<&'a str> {
    n.get(key).and_then(Nbt::as_str)
}

/// `UUIDUtil.CODEC` / `LENIENT_CODEC` write: int array of the four
/// big-endian 32-bit words.
pub(super) fn uuid_ints(u: [u8; 16]) -> Vec<i32> {
    u.chunks(4)
        .map(|c| i32::from_be_bytes(c.try_into().unwrap()))
        .collect()
}

/// `Player.getDisplayName` with no team: `PlayerTeam.formatNameForTeam(null,
/// name)` is the literal name, decorated by `decorateDisplayNameComponent`
/// with `ClickEvent.SuggestCommand("/tell <name> ")`, `HoverEvent.ShowEntity`
/// (`id` minecraft:player, `uuid` int array, `name` literal) and insertion
/// `<name>` (`world/entity/player/Player.java` 1660-1672,
/// `world/entity/Entity.java` `createHoverEvent`; field names from
/// `network/chat/Style.java` `Serializer` and `ClickEvent`/`HoverEvent`
/// codecs). Returns every mismatch.
pub(super) fn display_name_issues(n: &Nbt, name: &str, uuid: [u8; 16]) -> Vec<String> {
    let mut bad = Vec::new();
    // With a team, `formatNameForTeam` wraps the name as
    // `empty().append(prefix).append(name).append(suffix)`; the decoration
    // is always on the outermost component.
    let text = plain(&Text(n.clone()));
    if text != name {
        bad.push(format!("text {text:?} != {name:?}"));
    }
    if s(n, "insertion") != Some(name) {
        bad.push(format!("insertion {:?} != {name:?}", s(n, "insertion")));
    }
    match n.get("click_event") {
        Some(c) => {
            if s(c, "action") != Some("suggest_command") {
                bad.push(format!("click action {:?}", s(c, "action")));
            }
            let want = format!("/tell {name} ");
            if s(c, "command") != Some(want.as_str()) {
                bad.push(format!("click command {:?} != {want:?}", s(c, "command")));
            }
        }
        None => bad.push("no click_event".into()),
    }
    match n.get("hover_event") {
        Some(h) => {
            if s(h, "action") != Some("show_entity") {
                bad.push(format!("hover action {:?}", s(h, "action")));
            }
            if s(h, "id") != Some("minecraft:player") {
                bad.push(format!("hover id {:?}", s(h, "id")));
            }
            match h.get("uuid") {
                Some(Nbt::IntArray(v)) if *v == uuid_ints(uuid) => {}
                other => bad.push(format!("hover uuid {other:?}")),
            }
            let hover_name = h.get("name").map(|x| Text(x.clone()).plain());
            if hover_name.as_deref() != Some(name) {
                bad.push(format!("hover name {hover_name:?}"));
            }
        }
        None => bad.push("no hover_event".into()),
    }
    bad
}

/// `Text::plain` after unwrapping the `{"": value}` compounds that the NBT
/// component codec uses for translation arguments of mixed type (an NBT
/// list is homogeneous, so primitive arguments next to components are
/// wrapped: `ComponentSerialization` / `TranslatableContents` arguments).
pub(super) fn plain(t: &Text) -> String {
    fn unwrap(n: &Nbt) -> Nbt {
        match n {
            Nbt::Compound(v) if v.len() == 1 && v[0].0.is_empty() => unwrap(&v[0].1),
            Nbt::Compound(v) => {
                Nbt::Compound(v.iter().map(|(k, x)| (k.clone(), unwrap(x))).collect())
            }
            Nbt::List(v) => Nbt::List(v.iter().map(unwrap).collect()),
            other => other.clone(),
        }
    }
    Text(unwrap(&t.0)).plain()
}

/// `ChatFormatting.YELLOW` serialises as `color: "yellow"`.
pub(super) fn color(n: &Nbt) -> Option<&str> {
    s(n, "color")
}

/// The first translation argument of a translatable component.
pub(super) fn first_arg(n: &Nbt) -> Option<&Nbt> {
    match n.get("with") {
        Some(Nbt::List(v)) => v.first(),
        _ => None,
    }
}

/// `UUID.toString()`: lowercase 8-4-4-4-12 hex.
pub(super) fn uuid_string(u: [u8; 16]) -> String {
    let h: String = u.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[test]
fn edge_session_support_self_check() {
    assert_eq!(
        uuid_string([
            0x12, 0x34, 0x56, 0x78, 0x9a, 0xbc, 0xde, 0xf0, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
            0xcd, 0xef
        ]),
        "12345678-9abc-def0-0123-456789abcdef"
    );
    assert_eq!(
        uuid_ints([
            0, 0, 0, 1, 0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0x80, 0, 0, 0
        ]),
        [1, -1, 0, i32::MIN]
    );
    assert_eq!(
        decode_failure("chat"),
        "disconnect.genericReason[Internal Exception: io.netty.handler.codec.DecoderException: Failed to decode packet 'serverbound/minecraft:chat']"
    );
    // A PlayerInfoUpdate with UPDATE_LATENCY only and one entry.
    let mut w = Wr(Vec::new());
    w.u8(0x10).varint(1).raw(&[7; 16]).varint(87);
    let u = decode_info_update(&w.0).unwrap();
    assert_eq!(u.actions, 0x10);
    assert_eq!(u.entries[0].latency, Some(87));
    assert_eq!(u.entries[0].hat, None);
}
