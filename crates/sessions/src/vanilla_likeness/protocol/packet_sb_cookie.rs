//! Serverbound `cookie_response` 0x15 in the PLAY stage: the purpose-built
//! UNCONDITIONAL-DISCONNECT row (SCOUT_PROTOCOL_SB_GAPS RANK 2/3 class —
//! distinct from the ignore class in `packet_sb_ignore_paths.rs`, which is a
//! silent no-op; this id DISCONNECTS with `multiplayer.disconnect.
//! unexpected_query_response`). **Awaiting validation** — authored from
//! `unz/` only (MC 26.3, protocol 777). EXPAND mode: test-only, production
//! untouched.
//!
//! Source map (re-verified line-by-line while authoring):
//!
//! - Handler: `server/network/ServerCommonPacketListenerImpl.java:118-121`
//!   `handleCookieResponse` — the WHOLE body is
//!   `this.disconnect(DISCONNECT_UNEXPECTED_QUERY)`; no gate, no state check,
//!   and the packet fields (key/payload) are never read. The reason constant
//!   is `:40`
//!   `static final Component DISCONNECT_UNEXPECTED_QUERY =
//!   Component.translatable("multiplayer.disconnect.unexpected_query_response")`.
//!   `disconnect(Component)` `:186-188` → `disconnect(DisconnectionDetails)`
//!   `:190-199`: sends `ClientboundDisconnectPacket(details.reason())` with
//!   `PacketSendListener.thenRun(connection.disconnect)` then
//!   `setReadOnly()` + `handleDisconnection()` — i.e. the client observes
//!   exactly ONE Disconnect packet carrying the reason, then close.
//!   `ServerGamePacketListenerImpl.java:233` extends SCPLI and does NOT
//!   override `handleCookieResponse` (suite-wide grep: the only overrides are
//!   SCPLI:119 and `ServerLoginPacketListenerImpl.java:280-282`, the latter
//!   the LOGIN-stage twin owned by the preplay slice) — so in PLAY the SCPLI
//!   handler is the contract.
//! - SB wire: `network/protocol/cookie/ServerboundCookieResponsePacket.java:
//!   11-22` record `(Identifier key, byte @Nullable [] payload)`;
//!   `STREAM_CODEC = Packet.codec(write, read)` `:13`; reader `:15-17` =
//!   `input.readIdentifier()` then `input.readNullable(
//!   ClientboundStoreCookiePacket.PAYLOAD_STREAM_CODEC)`.
//!   Identifier on the wire: `FriendlyByteBuf.java:524-526` `readIdentifier`
//!   = `Identifier.parse(readUtf(32767))` — VarInt byte length + UTF-8 bytes
//!   (`writeUtf` `:515-522`, `Utf8String`). Payload codec:
//!   `ClientboundStoreCookiePacket.java:15-16` `MAX_PAYLOAD_SIZE = 5120`,
//!   `PAYLOAD_STREAM_CODEC = ByteBufCodecs.byteArray(5120)`;
//!   `network/codec/ByteBufCodecs.java:289-303` →
//!   `FriendlyByteBuf.readByteArray(input, maxSize)` `:218-229`: VarInt size
//!   FIRST, `size > maxSize` throws `DecoderException("ByteArray with size "
//!   + size + " is bigger than allowed 5120")` BEFORE any payload bytes are
//!   read; else `new byte[size]` + `readBytes`. Null gate:
//!   `FriendlyByteBuf.readNullable` `:174-180` = one `readBoolean()` flag.
//! - Identifier validation: `resources/Identifier.java` `parse` `:47-49` →
//!   `bySeparator(id, ':')` `:63-80`: with a separator, `createUntrusted
//!   (namespace, path)` `:39-41` → `assertValidNamespace`/`assertValidPath`
//!   `:266-289` throw `IdentifierException` on chars outside `[a-z0-9_.-]` /
//!   `[a-z0-9/._-]`; WITHOUT a separator, `withDefaultNamespace` `:51-53` →
//!   `assertValidPath`. `isValidPath("")` `:243-251` is TRUE (empty loop) →
//!   an EMPTY key decodes to `minecraft:` (empty path) and reaches the
//!   handler. An uppercase path char throws INSIDE body decode.
//! - Registration: `network/protocol/cookie/CookiePacketTypes.java:11`
//!   `SERVERBOUND_COOKIE_RESPONSE = createServerbound("cookie_response")`,
//!   wired in `network/protocol/game/GameProtocols.java:62-66`
//!   SERVERBOUND_TEMPLATE as the 22nd `addPacket` → id 0x15; cross-checked
//!   against the same-build datagen `generated/ids.rs` `play_sb`
//!   `COOKIE_RESPONSE = 0x15` (positional 69/69 match per scout §1).
//! - Decode faults: `network/codec/IdDispatchCodec.java:27-43` wraps ANY body
//!   exception (except `DontDecorateException`) in
//!   `DecoderException("Failed to decode packet '<type>'")`;
//!   `network/Connection.java:110-153` `exceptionCaught` (first fault while
//!   receiving) sends `ClientboundDisconnectPacket(
//!   disconnect.genericReason["Internal Exception: " + cause])` then closes —
//!   the exact rendering pattern already proven for 0x05
//!   (`protocol/packet_gamemode.rs`) and 0x35/0x14
//!   (`protocol/packet_sb_ignore_paths.rs`) with DIFFERENT ids/reason
//!   strings. Trailing bytes are rejected OUTSIDE IdDispatchCodec by
//!   `network/PacketDecoder.java:44`: `IOException("Packet " + protocolId +
//!   "/" + packetType + " (" + simpleName + ") was larger than I expected,
//!   found " + n + " bytes extra whilst reading packet " + packetType)`;
//!   netty 4.2.16 `ByteToMessageDecoder.callDecode` wraps it in
//!   `DecoderException(cause)` (verified against the 26.3 netty jars + JDK 25
//!   per `packet_gamemode.rs`), so `String.valueOf` renders
//!   `DecoderException: java.io.IOException: <msg>`.
//!
//! SCOPE BOUNDARY + PLAINSIBILITY CONTEXT (recorded, not sliced):
//!
//! - LOGIN stage only: `ServerLoginPacketListenerImpl.java:280-282` overrides
//!   the same unconditional disconnect (login SB id 0x04,
//!   `LoginProtocols.java:15`); already sliced by the preplay owner as
//!   `protocol/lifecycle_preplay.rs::unexpected_cookie_in_login_state` +
//!   its stock witness (~:999-1018, LGO family). Overlap recorded; the login
//!   stage is NOT re-sliced here.
//! - CONFIGURATION stage: `ServerConfigurationPacketListenerImpl.java:45`
//!   extends SCPLI with no `handleCookieResponse` override (grep-verified) →
//!   the same unconditional disconnect applies there; `ConfigurationProtocols
//!   .java:40` registers the CB cookie_request for that stage. Out of scope
//!   (preplay owner), recorded.
//! - Cookie REQUEST send sites: ZERO. `ClientboundCookieRequestPacket` is
//!   referenced only by imports/template registrations (Login:19,
//!   Configuration:40, Game:68) — grep over `net/minecraft/**` finds NO
//!   construction/send site anywhere in server code, and
//!   `ClientboundStoreCookiePacket` likewise has none; `handleRequestCookie`
//!   has no caller outside the client interface. So in this build the server
//!   never asks a real client for a cookie in ANY stage — a real client can
//!   never legitimately send a play-stage cookie_response. The handler is
//!   purely defensive; every row here is therefore authorable ONLY via raw
//!   bytes (the handler's behavior is the contract). Recorded honestly as
//!   client-plausibility context.
//! - `server/network/CommonListenerCookie.java:6-11` is a listener-internal
//!   profile/latency record carried across stage transitions — a NAME
//!   collision with the wire cookie packet, unrelated to this contract.
//!
//! Existing coverage (dedup, read-only):
//!
//! - `world/edge_waudit_net_handlers.rs::cookie_response_unexpected`
//!   (registered `unexpected_cookie_response_disconnects`, dual smolmc +
//!   stock-ignored via `edge_cmds_support::dual`) ALREADY covers the plain
//!   handler row: play 0x15, key "vl:cookie", null payload AND payload
//!   [1,2,3], expecting exactly `multiplayer.disconnect.
//!   unexpected_query_response`. This slice does NOT re-slice that shape; it
//!   adds the identifier validity boundary (empty key), the two decode-fault
//!   branches (truncated body, invalid key), the payload-size threshold
//!   (5120 accepted / 5121 rejected), the frame-boundary (trailing-bytes
//!   PacketDecoder) branch, the per-connection interaction row and the
//!   ordering/liveness row.
//! - `protocol/packet_sb_ignore_paths.rs` (0x14/0x35): same unhandled-id
//!   bare-close defect CLASS on SmolMC but different ids and reason strings —
//!   no row overlap.
//! - `protocol/packet_gamemode.rs` (0x05): the truncated/trailing fault
//!   CONVENTIONS are reused here with cookie-specific reason text (different
//!   packet name/class in the message) — not duplicates.
//! - `protocol/lifecycle_preplay.rs`: login-stage cookie row (LGO family) —
//!   different stage and id space; recorded above.
//!
//! SmolMC classification before running (read-only trace): 0x15 appears in
//! NONE of the three SB layers — pre-match dispatch (`crates/sessions/src/
//! lib.rs` Layer A ids, no 0x15), arena `wire::pvp::decode`
//! (`crates/protocol-777/src/pvp.rs`, no 0x15 arm) and `play::decode`
//! (`crates/protocol-777/src/play.rs:77-247`, default `_ =>
//! Err(ProtocolError::UnexpectedPacket)`). Consequence at
//! `lib.rs:4252-4272`: only `InvalidMovement`/`IllegalChatCharacters` map to
//! a Disconnect packet; `UnexpectedPacket` → `reason = None` → NO disconnect
//! packet → `Err(malformed(error))` → BARE CLOSE. Vanilla sends a disconnect
//! WITH the unexpected_query_response reason; SmolMC closes bare → every
//! smolmc twin below is expected RED as a defect report (class MISSING:
//! vanilla behaviour absent — the reason-packet disconnect).
//!
//! Uncovered branches (declared, not asserted): the positive payload effect
//! (none exists — the handler never reads the fields); a real cookie
//! request/response flow (no server send site exists in this build);
//! negative payload sizes (VarInt.read has no unsigned semantics,
//! `VarInt.java:28-43`, so a negative size is reachable ONLY via the
//! declared-uncovered 5-byte wrap → NegativeArraySizeException fault); a
//! 5-byte VarInt size wrap in the payload length (gamemode-specific
//! declared there); >1 trailing byte (same PacketDecoder branch, count
//! differs only); configuration-stage cookie (configuration SB id 0x01,
//! `generated/ids.rs` configuration_sb + `ConfigurationProtocols.java:36-38`;
//! status_sb has NO cookie — ids.rs:16-19 is 0x00/0x01 only; preplay owner,
//! not this slice);
//! keepalive-timeout interactions (real-time mask).
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Play Disconnect reasons in `events` (plain text), in order.
fn disconnects(events: &[Event]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Disconnect { reason } => Some(reason.plain()),
            _ => None,
        })
        .collect()
}

/// The vanilla handler reason, plain-rendered
/// (`SCPLI.java:40` translatable without args).
const UNEXPECTED_QUERY: &str = "multiplayer.disconnect.unexpected_query_response";

/// The wrapped body-decode fault reason for this packet id
/// (`IdDispatchCodec.java:33-40` + `Connection.java:122` rendering, the
/// pattern proven for 0x05/0x35/0x14 in `packet_gamemode.rs` /
/// `packet_sb_ignore_paths.rs`).
fn decode_fault_reason() -> String {
    "disconnect.genericReason[Internal Exception: io.netty.handler.codec.\
     DecoderException: Failed to decode packet 'serverbound/minecraft:\
     cookie_response']"
        .to_string()
}

/// `ServerboundCookieResponsePacket` wire: id 0x15 + identifier
/// (`readUtf` = VarInt length + UTF-8) + nullable payload (boolean flag;
/// when present VarInt length + bytes, cap 5120).
fn sb_cookie(key: &str, payload: Option<&[u8]>) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::COOKIE_RESPONSE);
    w.string(key);
    match payload {
        Some(p) => {
            w.bool(true).varint(p.len() as i32).raw(p);
        }
        None => {
            w.bool(false);
        }
    }
    w.0
}

/// Raw 0x15 frame bytes for fault rows (id byte + arbitrary body).
fn sb_cookie_raw(body: &[u8]) -> Vec<u8> {
    let mut v = vec![vanilla::play_sb::COOKIE_RESPONSE as u8];
    v.extend_from_slice(body);
    v
}

// ---- scenarios ---------------------------------------------------------------

/// VANILLA: `SCPLI.java:118-121` — `handleCookieResponse` disconnects
///   unconditionally; the key is decoded (`FriendlyByteBuf.java:524-526` →
///   `Identifier.java:47-53,63-80`) but never checked. The EMPTY key decodes
///   cleanly: `bySeparator("")` finds no ':' → `withDefaultNamespace("")` →
///   `assertValidPath("minecraft", "")` with `isValidPath("")` true
///   (`Identifier.java:243-251`, empty loop) → the handler runs →
///   `disconnect(DISCONNECT_UNEXPECTED_QUERY)` (`:40`).
/// PATH: join → freeze → SB 0x15 body `[VarInt 0 (empty key), 0x00 (null
///   payload flag)]` → SCPLI handler → ClientboundDisconnectPacket + close.
/// EXPECT: exactly one Disconnect `multiplayer.disconnect.
///   unexpected_query_response`, connection closed.
/// WHY: the handler has no gate at all (`:119-121` is a single disconnect
///   call); the empty-key row pins the identifier-validity boundary that
///   lets the frame reach the handler at all.
/// DETECTS: SmolMC bare-closing without the reason packet (the defect under
///   report), a key-validity check that would reject the empty key, or a
///   different reason.
/// LIMITS: join fixture only; the plain null/payload handler rows with a
///   non-empty key live in `world/edge_waudit_net_handlers.rs::
///   unexpected_cookie_response_disconnects` (dedup, not re-sliced).
async fn scenario_cookie_empty_key_disconnects(b: &Backend) {
    let c = b.join("CookieEmptyKey").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_cookie("", None));
    b.until(&c, 10, "disconnect after empty-key cookie_response", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [UNEXPECTED_QUERY.to_string()],
        "empty-key cookie_response must disconnect with the unexpected-query \
         reason:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: ordering/liveness — `ServerGamePacketListenerImpl.java:2510-2516`
///   `handleClientTickEnd` is benign (resets `receivedMovementThisTick`,
///   known-movement ZERO) and keeps the connection; a cookie_response
///   immediately after still hits the unconditional SCPLI disconnect
///   (`SCPLI.java:118-121`) — no movement/chat state can gate it.
/// PATH: join → freeze → SB 0x0d client_tick_end → stepped window must stay
///   healthy (no close, no decode errors, no Disconnect) → SB 0x15 (key
///   "vl:cookie_order", null payload) → Disconnect + close.
/// EXPECT: the prelude leaves the client healthy; the cookie then produces
///   exactly one Disconnect `multiplayer.disconnect.
///   unexpected_query_response` and a closed connection.
/// WHY: proves the disconnect is caused by the cookie frame itself (fresh
///   observation after a proven-alive window), not by a stage mismatch or an
///   earlier packet; the handler is state-independent.
/// DETECTS: a close/desync caused by tick_end, a cookie disconnect that only
///   fires after movement state, or SmolMC bare-closing without the reason
///   packet.
/// LIMITS: join fixture + one benign packet; the window is bounded
///   (`tick(3)`), no sleeps.
async fn scenario_cookie_after_tick_end_ordering(b: &Backend) {
    let c = b.join("CookieOrder").await;
    b.freeze().await;
    let pm = c.mark();
    c.send(out::client_tick_end());
    b.quiet().await;
    b.tick(3).await;
    let (closed, errors, events) = {
        let st = c.st();
        (st.closed.clone(), st.decode_errors.clone(), st.events.len())
    };
    assert!(
        closed.is_none(),
        "tick_end must NOT close the connection: {closed:?}"
    );
    assert!(
        errors.is_empty(),
        "tick_end must decode cleanly: {errors:#?}"
    );
    let prelude = c.events_since(pm);
    assert!(
        disconnects(&prelude).is_empty(),
        "tick_end must not disconnect: {}",
        fmt_events(&prelude)
    );
    let _ = events;
    let m = c.mark();
    c.send(sb_cookie("vl:cookie_order", None));
    b.until(&c, 10, "disconnect after cookie following tick_end", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [UNEXPECTED_QUERY.to_string()],
        "cookie after tick_end must disconnect with the unexpected-query \
         reason:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: a truncated 0x15 frame (id byte only) fails the FIRST body read
///   (`readIdentifier` → `readUtf` → `VarInt.read` on an empty buffer,
///   `ServerboundCookieResponsePacket.java:16`) → wrapped by
///   `IdDispatchCodec.java:33-40` into `DecoderException("Failed to decode
///   packet 'serverbound/minecraft:cookie_response'")` →
///   `Connection.java:110-153` `disconnect.genericReason["Internal
///   Exception: ..."]` + close. The handler never runs.
/// PATH: SB frame `[0x15]` (no body) → decode fault → Disconnect + close.
/// EXPECT: exactly one Disconnect with the exact wrapped decode-fault reason
///   (NOT the unexpected-query reason); connection closed.
/// WHY: the fault precedes `handleCookieResponse`; permission/game-mode
///   irrelevant; the reason text comes from IdDispatchCodec + Connection
///   rendering (pattern proven for 0x05/0x35/0x14 with other ids).
/// DETECTS: accepting a truncated 0x15 frame, a SmolMC close WITHOUT any
///   reason packet (the class defect), or the handler reason leaking onto a
///   decode fault.
/// LIMITS: mirrors the 0x05 truncated row in `packet_gamemode.rs` for a
///   DIFFERENT id — not a duplicate (distinct reason string).
async fn scenario_cookie_truncated_body_fails_decode(b: &Backend) {
    let c = b.join("CookieTrunc").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_cookie_raw(&[]));
    b.until(&c, 10, "disconnect after truncated cookie_response", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [decode_fault_reason()],
        "truncated cookie_response disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: an identifier with an invalid path character throws INSIDE body
///   decode BEFORE the handler: `readIdentifier` → `Identifier.parse` →
///   `bySeparator` → `createUntrusted` (`Identifier.java:39-41,63-80`) →
///   `assertValidPath` `:283-289` throws `IdentifierException` for 'I'
///   (outside `[a-z0-9/._-]`, `validPathChar` `:275-277`) → wrapped by
///   `IdDispatchCodec.java:33-40` → the same wrapped decode-fault reason.
/// PATH: SB 0x15 body `[key "minecraft:INVALID", 0x00]` → decode throw →
///   Disconnect + close with the exact reason.
/// EXPECT: exactly one Disconnect with the wrapped decode-fault reason; the
///   unexpected-query reason must NOT appear (the handler never sees the
///   packet).
/// WHY: pins that identifier validation is part of the wire contract and
///   precedes the unconditional disconnect — the two observable classes
///   (decode fault vs handler disconnect) are distinguished by reason text.
/// DETECTS: a server that skips identifier validation (would disconnect with
///   the unexpected-query reason instead), a SmolMC close without a reason
///   packet, or a wrong packet name in the reason.
/// LIMITS: uppercase 'I' stands in for any invalid path char; namespace-side
///   validation (`assertValidNamespace` `:266-272`) is the same mechanism.
async fn scenario_cookie_invalid_key_fails_decode(b: &Backend) {
    let c = b.join("CookieBadKey").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_cookie("minecraft:INVALID", None));
    b.until(&c, 10, "disconnect after invalid cookie key", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [decode_fault_reason()],
        "invalid-key cookie_response disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: payload-size threshold — a payload of EXACTLY 5120 bytes is the
///   last accepted size: `readByteArray(input, 5120)` (`FriendlyByteBuf.java
///   :218-229`) only throws for `size > maxSize`, so 5120 reads cleanly →
///   the handler runs → `disconnect(DISCONNECT_UNEXPECTED_QUERY)`
///   (`SCPLI.java:118-121`). The payload content is irrelevant (never read).
/// PATH: SB 0x15 body `[key "minecraft:latency", 0x01, VarInt 5120, 5120
///   bytes]` → decode OK → handler → Disconnect + close.
/// EXPECT: exactly one Disconnect `multiplayer.disconnect.
///   unexpected_query_response`; connection closed.
/// WHY: 5120 = `ClientboundStoreCookiePacket.MAX_PAYLOAD_SIZE`
///   (`:15-16`), the boundary value of the `>` comparison at
///   `FriendlyByteBuf.java:221`; the next size up (5121) is the fault row
///   below.
/// DETECTS: an off-by-one threshold (5120 rejected as the fault row
///   expects), a payload-dependent handler branch, or a SmolMC bare close.
/// LIMITS: 0x42 filler bytes stand in for any cookie payload; the frame is
///   ~5.1 KB, within any realistic buffer.
async fn scenario_cookie_payload_at_5120_disconnects(b: &Backend) {
    let c = b.join("CookieAtMax").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_cookie(
        "minecraft:latency",
        Some(&vec![0x42u8; 5120][..]),
    ));
    b.until(&c, 10, "disconnect after max-size cookie payload", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [UNEXPECTED_QUERY.to_string()],
        "max-size (5120) payload must reach the handler and disconnect with \
         the unexpected-query reason:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: payload-size threshold — the FIRST rejected size:
///   `readByteArray(input, 5120)` (`FriendlyByteBuf.java:218-229`) reads the
///   VarInt size first and throws `DecoderException("ByteArray with size
///   5121 is bigger than allowed 5120")` when `size > maxSize` (5120 ==
///   `ClientboundStoreCookiePacket.MAX_PAYLOAD_SIZE`, `:15-16`), BEFORE any
///   payload bytes are consumed → wrapped by `IdDispatchCodec.java:33-40` →
///   the wrapped decode-fault reason. The handler never runs.
/// PATH: SB 0x15 body `[key "minecraft:latency", 0x01, VarInt 5121 = bytes
/// 0x81 0x28]` (no payload bytes needed — the size check throws first) →
/// decode fault → Disconnect + close.
/// EXPECT: exactly one Disconnect with the wrapped decode-fault reason; the
///   unexpected-query reason must NOT appear.
/// WHY: exact boundary pair with the 5120 row above (5120 accepted / 5121
///   rejected); the thrown exception's own message is replaced by the
///   IdDispatchCodec wrapper text, exactly as for the truncated/invalid-key
///   faults.
/// DETECTS: an off-by-one threshold in the other direction (5121 accepted),
///   a raw DecoderException leaking instead of the wrapper text, or a SmolMC
///   close without a reason packet.
/// LIMITS: the declared size alone triggers the throw; actual payload bytes
///   are never read on this branch.
async fn scenario_cookie_payload_over_5120_fails_decode(b: &Backend) {
    let c = b.join("CookieOverMax").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_cookie_raw(&{
        let mut body = Vec::new();
        let key = "minecraft:latency";
        body.push(key.len() as u8);
        body.extend_from_slice(key.as_bytes());
        body.push(0x01); // payload present
        body.extend_from_slice(&[0x81, 0x28]); // VarInt 5121 (low7 0x01|0x80, then 5121>>7 = 40)
        body
    }));
    b.until(&c, 10, "disconnect after oversized cookie payload", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [decode_fault_reason()],
        "oversized (5121) payload disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: frame boundary — a VALID cookie frame followed by one extra byte
///   is rejected by `network/PacketDecoder.java:44` (outside IdDispatchCodec):
///   `IOException("Packet play/serverbound/minecraft:cookie_response
///   (ServerboundCookieResponsePacket) was larger than I expected, found 1
///   bytes extra whilst reading packet serverbound/minecraft:cookie_response")`
///   (protocol id `ConnectionProtocol.PLAY`, packet type
///   `CookiePacketTypes.java:11`); netty wraps it in `DecoderException`
///   (26.3 netty jars verified per `packet_gamemode.rs`) →
///   `Connection.java:122` renders `disconnect.genericReason["Internal
///   Exception: DecoderException: java.io.IOException: <msg>"]` + close. The
///   handler never runs, so the unexpected-query reason must NOT appear.
/// PATH: SB frame `[0x15, key, 0x00, 0xFF]` → body decodes → 1 trailing byte
///   → IOException → Disconnect + close with the PacketDecoder reason.
/// EXPECT: exactly one Disconnect with the packet-decoder reason above and a
///   closed connection.
/// WHY: the trailing-byte check happens after a successful body decode, so
///   its message names the packet class and keeps the IOException text
///   (unlike body faults, which are replaced by the wrapper text).
/// DETECTS: answering trailing bytes with the body-decode reason, accepting
///   the extra byte, or a SmolMC close without any reason packet.
/// LIMITS: the 0x05 trailing-bytes row in `packet_gamemode.rs` proves the
///   same convention for another id — distinct reason string, not a
///   duplicate.
async fn scenario_cookie_trailing_bytes_fails_packet_decoder(b: &Backend) {
    let c = b.join("CookieTrail").await;
    b.freeze().await;
    let m = c.mark();
    let mut frame = sb_cookie("minecraft:latency", None);
    frame.push(0xFF);
    c.send(frame);
    b.until(
        &c,
        10,
        "disconnect after trailing byte on cookie_response",
        |st| st.closed.is_some(),
    )
    .await;
    let ev = c.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [format!(
            "disconnect.genericReason[Internal Exception: io.netty.handler.\
             codec.DecoderException: java.io.IOException: Packet play/\
             serverbound/minecraft:cookie_response \
             (ServerboundCookieResponsePacket) was larger than I expected, \
             found 1 bytes extra whilst reading packet serverbound/minecraft:\
             cookie_response]"
        )],
        "trailing-bytes cookie disconnect reasons:\n{}",
        fmt_events(&ev)
    );
    assert!(c.st().closed.is_some(), "connection must close");
}

/// VANILLA: per-connection scope — `SCPLI.java:120` disconnects
///   `this.connection` (the sender's own); `disconnect(DisconnectionDetails)`
///   `:190-199` sends the reason packet to that connection only and calls
///   `connection.handleDisconnection` — nothing touches the player list or
///   other connections. A second, already-joined client must stay healthy.
/// PATH: watcher B joins first, sender A joins; freeze; A sends SB 0x15 →
///   A disconnects with the unexpected-query reason; B must show no
///   Disconnect, no close, no decode errors.
/// EXPECT: exactly one Disconnect `multiplayer.disconnect.
///   unexpected_query_response` on A + A closed; B healthy
///   (`assert_healthy`).
/// WHY: the disconnect is per-listener by construction (`this.connection`);
///   a server-halt-style misimplementation would take B down too.
/// DETECTS: a global kick on cookie_response, B leaking the Disconnect, or a
///   SmolMC bare close without the reason packet.
/// LIMITS: B must be in the player list before A's frame is processed (both
///   joined and frozen first); plain non-op clients.
async fn scenario_cookie_disconnects_only_sender(b: &Backend) {
    let w = b.join("CookieWatch").await;
    let a = b.join("CookieSend").await;
    b.freeze().await;
    let wm = w.mark();
    let m = a.mark();
    a.send(sb_cookie("minecraft:latency", None));
    b.until(&a, 10, "sender disconnects after cookie_response", |st| {
        st.closed.is_some()
    })
    .await;
    let ev = a.events_since(m);
    assert_eq!(
        disconnects(&ev),
        [UNEXPECTED_QUERY.to_string()],
        "sender cookie_response must disconnect with the unexpected-query \
         reason:\n{}",
        fmt_events(&ev)
    );
    assert!(a.st().closed.is_some(), "sender connection must close");
    // Positive evidence the watcher is a real, tracked connection: it stays
    // healthy (no Disconnect, no close, no decode errors) after the mark.
    let (w_closed, w_errors) = {
        let st = w.st();
        (st.closed.clone(), st.decode_errors.clone())
    };
    let w_ev = w.events_since(wm);
    assert!(
        disconnects(&w_ev).is_empty(),
        "watcher must NOT receive a Disconnect:\n{}",
        fmt_events(&w_ev)
    );
    assert!(
        w_closed.is_none(),
        "watcher must stay connected: {w_closed:?}"
    );
    assert!(
        w_errors.is_empty(),
        "watcher must decode cleanly: {w_errors:#?}"
    );
    w.assert_healthy();
}

// ---- registration ------------------------------------------------------------
//
// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3)
// tests from one shared scenario body, mirroring
// `protocol/packet_sb_ignore_paths.rs::sb_ignore_pair`. The class contract
// diverges (vanilla sends the reason-packet disconnect; SmolMC bare-closes on
// the unhandled id), so the smolmc twins are expected RED defect reports.

macro_rules! cookie_pair {
    ($smolmc:ident, $stock:ident, $body:path) => {
        #[tokio::test(start_paused = true)]
        async fn $smolmc() {
            let b = Backend::smolmc(Spec::survival()).await;
            $body(&b).await;
        }
        #[tokio::test]
        #[ignore = "needs the stock 26.3 reference server"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            $body(&b).await;
        }
    };
}

cookie_pair!(
    cookie_empty_key_disconnects_smolmc,
    cookie_empty_key_disconnects_stock,
    scenario_cookie_empty_key_disconnects
);
cookie_pair!(
    cookie_after_tick_end_ordering_smolmc,
    cookie_after_tick_end_ordering_stock,
    scenario_cookie_after_tick_end_ordering
);
cookie_pair!(
    cookie_truncated_body_fails_decode_smolmc,
    cookie_truncated_body_fails_decode_stock,
    scenario_cookie_truncated_body_fails_decode
);
cookie_pair!(
    cookie_invalid_key_fails_decode_smolmc,
    cookie_invalid_key_fails_decode_stock,
    scenario_cookie_invalid_key_fails_decode
);
cookie_pair!(
    cookie_payload_at_5120_disconnects_smolmc,
    cookie_payload_at_5120_disconnects_stock,
    scenario_cookie_payload_at_5120_disconnects
);
cookie_pair!(
    cookie_payload_over_5120_fails_decode_smolmc,
    cookie_payload_over_5120_fails_decode_stock,
    scenario_cookie_payload_over_5120_fails_decode
);
cookie_pair!(
    cookie_trailing_bytes_fails_packet_decoder_smolmc,
    cookie_trailing_bytes_fails_packet_decoder_stock,
    scenario_cookie_trailing_bytes_fails_packet_decoder
);
cookie_pair!(
    cookie_disconnects_only_sender_smolmc,
    cookie_disconnects_only_sender_stock,
    scenario_cookie_disconnects_only_sender
);
