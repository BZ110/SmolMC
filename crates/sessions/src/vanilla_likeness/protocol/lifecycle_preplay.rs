//! Pre-login lifecycle beyond the handshake/status basics covered in
//! `handshake.rs`: hello name validation, unknown handshake intents,
//! unexpected login-state query/cookie packets, duplicate hello, and the
//! full `buildServerStatus` JSON shape. Track A: real `Service::handle`
//! over raw TCP (pattern: `handshake.rs`), pre-authentication only.
//!
//! Expectation sources (re-verified against `unz/`, MC 26.3):
//! - `util/StringUtil.java` `isValidPlayerName`:76-80 — a name is valid iff
//!   its length is ≤ 16 and no char is ≤ 32 or ≥ 127; the EMPTY name is
//!   VALID (zero chars pass the filter trivially).
//! - `server/network/ServerLoginPacketListenerImpl.java` `handleHello`:123-140 —
//!   `Validate.validState(state == HELLO, "Unexpected hello packet")`:124 and
//!   `Validate.validState(StringUtil.isValidPlayerName, "Invalid characters in
//!   username")`:125; a valid hello advances to KEY (:133) and sends
//!   `ClientboundHelloPacket("", publicKey, challenge, true)`:134.
//! - `network/Connection.java` `channelRead0`:155-179 catches only
//!   RunningOnDifferentThread/RejectedExecution/ClassCastException, so an
//!   `IllegalStateException` escapes to `exceptionCaught`:110-153, which
//!   builds `disconnect.genericReason` with the argument
//!   `"Internal Exception: " + String.valueOf(cause)`:122 and — with
//!   `sendLoginDisconnect` still true (initial value :75; only
//!   `setupOutboundProtocol`:252-256 changes it, and that runs later inside
//!   `beginLogin`) — sends `ClientboundLoginDisconnectPacket`:135-139.
//! - `network/protocol/handshake/ClientIntent.java` `byId`:13-31 — ids other
//!   than 1/2/3 throw `IllegalArgumentException("Unknown connection intent: "
//!   + id)`:27 inside `ClientIntentionPacket` decoding
//!   (`ClientIntentionPacket.java`:13-15), which
//!   `network/codec/IdDispatchCodec.java`:33-41 wraps in
//!   `DecoderException("Failed to decode packet '" + type + "'")`; the type
//!   string is `serverbound/minecraft:intention`
//!   (`HandshakePacketTypes.java`).
//! - `network/protocol/login/LoginProtocols.java`:14-20 +
//!   `network/protocol/ProtocolInfoBuilder.java`:23,31-38,95-116 — packet ids
//!   are assigned in `addPacket` order: serverbound hello=0, key=1,
//!   custom_query_answer=2, login_acknowledged=3, cookie_response=4;
//!   clientbound login_disconnect=0, hello=1.
//! - `server/network/ServerLoginPacketListenerImpl.java`
//!   `handleCustomQueryPacket`:256-258 and `handleCookieResponse`:280-282 —
//!   such packets during login disconnect with
//!   `ServerCommonPacketListenerImpl.DISCONNECT_UNEXPECTED_QUERY`:40
//!   (`multiplayer.disconnect.unexpected_query_response`); with the login
//!   protocol active the delivery is a LoginDisconnect packet
//!   (`Connection`:134-139), then close.
//! - `network/protocol/status/ServerStatus.java` CODEC:19-21 (keys
//!   description/players/version/favicon/enforcesSecureChat, all
//!   lenient-optional) + `server/MinecraftServer.java` `buildServerStatus`:1157-1161
//!   (nullToEmpty motd, players{max,online,sample}, Version.current(),
//!   `Optional.ofNullable(statusIcon)`, `enforceSecureProfile()`) +
//!   `buildPlayerStatus`:1163-1183 (0 players → sample []) +
//!   `server/dedicated/DedicatedServer.java` `enforceSecureProfile`:685-689
//!   (enforce-secure-profile default true,
//!   `DedicatedServerProperties.java`:175; online-mode default true :59;
//!   `Services.canValidateProfileKeys`:32-34 non-empty for a shipped build) +
//!   `network/chat/ComponentSerialization.java`:113-117 with
//!   `Component.tryCollapseToString` (`Component.java`:60-67): a plain
//!   literal with empty style encodes as a bare JSON string. Defaults: motd
//!   "A Minecraft Server" (`DedicatedServerProperties.java`:63), max-players
//!   20 (:155); statusIcon null without server-icon.png (`MinecraftServer`:769,
//!   998-1003).
//! - `server/network/ServerHandshakePacketListenerImpl.java`:33-42 — with
//!   `repliesToStatus()` false (`DedicatedServer.java`:588-590; property
//!   default true, `DedicatedServerProperties.java`:165) the STATUS intent
//!   calls `Connection.disconnect(IGNORE_STATUS_REASON)`; `Connection`:430-440
//!   only closes the channel — NO packet is sent.

use crate::Service;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::stock::Stock;
use serde_json::{Value, json};
use smolmc_network::transport::{ByteBudget, Connection, Packet};
use smolmc_network::{Config, Metrics, serve_with};
use std::{io::ErrorKind, sync::Arc, time::Duration};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::time::timeout;

const IO_LIMIT: Duration = Duration::from_secs(3);
const LOGIN_INTENT: i32 = 2;
const STATUS_INTENT: i32 = 1;
const STATUS_REQUEST: &[u8] = &[0];
const HELLO_ID: i32 = 0;
const LOGIN_DISCONNECT_ID: i32 = 0;
const HELLO_PACKET_ID: i32 = 1;
const CUSTOM_QUERY_ANSWER_ID: i32 = 2;
const COOKIE_RESPONSE_ID: i32 = 4;
const GENERIC_REASON: &str = "disconnect.genericReason";
const ISE_INVALID_NAME: &str =
    "Internal Exception: java.lang.IllegalStateException: Invalid characters in username";
const ISE_DUPLICATE_HELLO: &str =
    "Internal Exception: java.lang.IllegalStateException: Unexpected hello packet";
const DECODE_HELLO: &str = "Internal Exception: io.netty.handler.codec.DecoderException: \
     Failed to decode packet 'serverbound/minecraft:hello'";
const UNEXPECTED_QUERY: &str = "multiplayer.disconnect.unexpected_query_response";

/// Spawns `serve_with` over a fresh listener with the given service and
/// returns the address plus the shutdown sender (the caller keeps it alive).
async fn spawn_service(service: Arc<Service>) -> (std::net::SocketAddr, oneshot::Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (stop, done) = oneshot::channel();
    tokio::spawn(serve_with(
        listener,
        Config::default(),
        Arc::new(Metrics::default()),
        async {
            let _ = done.await;
        },
        move |connection, context| {
            let service = Arc::clone(&service);
            async move { service.handle(connection, context).await }
        },
    ));
    (address, stop)
}

/// Connects and sends the handshake for `intent` at `protocol`
/// (`ClientIntentionPacket`: protocolVersion, host UTF-8, unsigned port,
/// intent id).
async fn connect(address: std::net::SocketAddr, intent: i32, protocol: i32) -> Connection {
    let stream = timeout(IO_LIMIT, TcpStream::connect(address))
        .await
        .unwrap()
        .unwrap();
    let mut client = Connection::new(stream, ByteBudget::new(1 << 20));
    let mut handshake = Wr::packet(0);
    handshake
        .varint(protocol)
        .string("localhost")
        .raw(&address.port().to_be_bytes())
        .varint(intent);
    send(&mut client, &handshake.finish()).await;
    client
}

async fn send(client: &mut Connection, bytes: &[u8]) {
    timeout(IO_LIMIT, client.outbound.send(bytes))
        .await
        .expect("send deadline")
        .expect("send packet");
}

/// `ServerboundHelloPacket`: name UTF-8 (max 16) + profile UUID
/// (`ServerboundHelloPacket.java`:15-16). `handleHello` never inspects the
/// UUID, so zeros are a neutral value.
fn hello(name: &str) -> Vec<u8> {
    let mut packet = Wr::packet(HELLO_ID);
    packet.string(name).raw(&[0u8; 16]);
    packet.finish()
}

enum Observed {
    Packet(Packet),
    Closed,
    Deadline,
}

/// One bounded observation: a packet, a clean EOF, or nothing within
/// `IO_LIMIT`. Never panics, so table rows can report every divergence.
async fn observe(client: &mut Connection) -> Observed {
    match timeout(IO_LIMIT, client.inbound.read_packet()).await {
        Ok(Ok(packet)) => Observed::Packet(packet),
        Ok(Err(error)) if error.kind() == ErrorKind::UnexpectedEof => Observed::Closed,
        Ok(Err(error)) => panic!("unexpected read error: {error}"),
        Err(_) => Observed::Deadline,
    }
}

/// Decodes a LoginDisconnect payload packet (login clientbound id 0,
/// `ClientboundLoginDisconnectPacket.java`:16-19: one lenient JSON component)
/// without panicking, for table reporting.
fn decode_login_disconnect(packet: &Packet) -> Result<Value, String> {
    let mut reader = Rd::new(packet);
    let id = reader.varint().map_err(|e| e.to_string())?;
    if id != LOGIN_DISCONNECT_ID {
        return Err(format!("packet id {id}, expected login disconnect 0"));
    }
    let text = reader.string().map_err(|e| e.to_string())?;
    reader.finish().map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("invalid JSON: {e}"))
}

/// The exact `disconnect.genericReason` contract from `Connection`:122,135:
/// one argument, `"Internal Exception: " + String.valueOf(cause)`. Returns
/// `Err` with a diagnostic instead of panicking.
fn check_generic_reason(actual: &Value, expected_arg: &str) -> Result<(), String> {
    if actual["translate"] != json!(GENERIC_REASON) {
        return Err(format!(
            "translate is {}, want {GENERIC_REASON}",
            actual["translate"]
        ));
    }
    let args = actual["with"]
        .as_array()
        .ok_or_else(|| format!("no with arguments: {actual}"))?;
    if args.len() != 1 {
        return Err(format!(
            "with has {} arguments, want 1: {actual}",
            args.len()
        ));
    }
    if args[0] != json!(expected_arg) {
        return Err(format!("argument is {}, want {expected_arg:?}", args[0]));
    }
    Ok(())
}

/// VANILLA: `util/StringUtil.java` `isValidPlayerName`:76-80 — a name is
/// valid iff its length is ≤ 16 and no char is ≤ 32 or ≥ 127; the empty name
/// is valid. `ServerLoginPacketListenerImpl.handleHello`:125 rejects
/// violations with `IllegalStateException` → `Connection.exceptionCaught`:110-153
/// → LoginDisconnect `disconnect.genericReason`; a valid name advances to KEY
/// (:133) and sends `ClientboundHelloPacket("", …)`:134 (clientbound login id
/// 1, `LoginProtocols.java`:18-20). A 17-char name never reaches the handler:
/// `ServerboundHelloPacket` decodes with `readUtf(16)`
/// (`ServerboundHelloPacket.java`:15), which throws at
/// `Utf8String.java`:30-33 and is wrapped by `IdDispatchCodec.java`:39.
/// PATH: handshake(LOGIN, 777) → ServerboundHelloPacket → handleHello →
///   validState → KEY + hello packet | exceptionCaught → LoginDisconnect + close.
/// EXPECT: 16 chars, char 33 ('!'), char 126 ('~') and the empty name reach
///   the hello packet; 17 chars, char 32 and char 127 produce
///   LoginDisconnect `disconnect.genericReason` (decode failure for 17,
///   `IllegalStateException` for the charset rows) then close.
/// WHY: `name.length() > 16 ? false : name.chars().filter(cx -> cx <= 32 ||
///   cx >= 127).findAny().isEmpty()`; 32/127 are the exact rejected
///   boundaries, 33/126 the exact accepted ones; empty passes both clauses.
/// DETECTS: an over-strict charset that rejects vanilla-valid names (33, 126,
///   empty), a length limit at the wrong boundary, and silent closes that
///   omit the LoginDisconnect packet.
/// LIMITS: the 17-char row asserts the netty-wrapped decode message (the
///   inner Utf8String text is the cause, not part of `Throwable.toString`);
///   Track A observes up to KEY and never sends a key response.
#[tokio::test]
async fn hello_name_boundaries() {
    struct Row {
        label: &'static str,
        name: String,
        /// `Some(expected genericReason argument)` for a rejection; `None`
        /// when the name must reach the KEY hello packet.
        reject: Option<&'static str>,
    }
    let rows = [
        Row {
            label: "16 chars",
            name: "A".repeat(16),
            reject: None,
        },
        Row {
            label: "17 chars",
            name: "A".repeat(17),
            reject: Some(DECODE_HELLO),
        },
        Row {
            label: "char 32 (space)",
            name: format!("{} ", "A".repeat(15)),
            reject: Some(ISE_INVALID_NAME),
        },
        Row {
            label: "char 33 (!)",
            name: format!("{}!", "A".repeat(15)),
            reject: None,
        },
        Row {
            label: "char 126 (~)",
            name: format!("{}~", "A".repeat(15)),
            reject: None,
        },
        Row {
            label: "char 127 (DEL)",
            name: format!("{}\u{7f}", "A".repeat(15)),
            reject: Some(ISE_INVALID_NAME),
        },
        Row {
            label: "empty",
            name: String::new(),
            reject: None,
        },
    ];
    let mut failures: Vec<String> = Vec::new();
    for row in &rows {
        let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
        let mut client = connect(address, LOGIN_INTENT, 777).await;
        send(&mut client, &hello(&row.name)).await;
        match observe(&mut client).await {
            Observed::Packet(packet) => {
                if let Some(expected_arg) = row.reject {
                    match decode_login_disconnect(&packet) {
                        Ok(actual) => {
                            if let Err(problem) = check_generic_reason(&actual, expected_arg) {
                                failures.push(format!("{}: {problem}", row.label));
                            }
                        }
                        Err(problem) => failures.push(format!("{}: {problem}", row.label)),
                    }
                    match observe(&mut client).await {
                        Observed::Closed => {}
                        Observed::Packet(_) => failures.push(format!(
                            "{}: expected close after the disconnect",
                            row.label
                        )),
                        Observed::Deadline => {
                            failures.push(format!("{}: no close within {IO_LIMIT:?}", row.label))
                        }
                    }
                } else {
                    let mut reader = Rd::new(&packet);
                    match reader.varint() {
                        Ok(id) if id == HELLO_PACKET_ID => {
                            if let Ok(server_id) = reader.string() {
                                if server_id != "" {
                                    failures.push(format!(
                                        "{}: expected empty serverId (handleHello:134), got {server_id:?}",
                                        row.label
                                    ));
                                }
                            }
                        }
                        Ok(id) => failures.push(format!(
                            "{}: expected clientbound hello (login id {HELLO_PACKET_ID}), got id {id}",
                            row.label
                        )),
                        Err(e) => failures.push(format!("{}: unreadable packet: {e}", row.label)),
                    }
                }
            }
            Observed::Closed => failures.push(format!(
                "{}: connection closed with no packet (vanilla sends {})",
                row.label,
                if row.reject.is_some() {
                    "LoginDisconnect genericReason"
                } else {
                    "ClientboundHelloPacket"
                }
            )),
            Observed::Deadline => failures.push(format!(
                "{}: no packet within {IO_LIMIT:?} (vanilla sends a reply)",
                row.label
            )),
        }
    }
    assert!(
        failures.is_empty(),
        "hello name rows diverged:\n{}",
        failures.join("\n")
    );
}

/// VANILLA: `network/protocol/handshake/ClientIntent.java` `byId`:13-31 —
/// only ids 1/2/3 exist; anything else throws
/// `IllegalArgumentException("Unknown connection intent: " + id)`:27 while
/// decoding `ClientIntentionPacket`:13-15, wrapped by `IdDispatchCodec`:33-41
/// into `DecoderException("Failed to decode packet 'serverbound/minecraft:intention'")`.
/// MECHANISM (corrected by the stock differential — see the witness NOTE in
/// this file): the throw happens while the outbound pipeline is STILL the
/// handshake protocol (`Connection`:73,509 INITIAL_PROTOCOL), so
/// `exceptionCaught`:134-139 builds a `ClientboundLoginDisconnectPacket`
/// (`sendLoginDisconnect` initial true :75; `getSending()==CLIENTBOUND` via
/// :450-452) that the handshake encoder cannot encode
/// (`UnconfiguredPipelineHandler.Outbound.write`:70-73 — INITIAL_PROTOCOL configures
/// inbound only; `IdDispatchCodec.encode`:47-52 is the mismatched-config case) → the double-fault
/// branch (:145-148) closes WITHOUT a packet. Live stock evidence:
/// `.agent-state/agent/runs/shard-5qwc3itd` (first witness run falsified the
/// genericReason expectation) and `runs/shard-gvumzwbu` (silent close
/// confirmed, witness green).
/// WITHDRAWN (parent-authorized reclassification, 2026-12-20): the gate-1
/// expectation of a LoginDisconnect genericReason packet for this row was a
/// TEST BUG, not a SmolMC defect — SmolMC also closes silently (gate-1 log
/// `runs/shard-viihvs37`: "connection closed with no packet" for intents
/// 0/4/-1), so the two agree on the wire. The function name keeps the
/// withdrawn wording for evidence continuity with the gate-1 logs.
/// PATH: handshake with intent ∉ {1,2,3} → decode IAE → exceptionCaught →
///   double fault → close, no packet.
/// EXPECT: silent close, no packet, within IO_LIMIT.
/// WHY: silent close is the only wire-observable vanilla behaviour for this
///   fault (unz chain above); ANY packet would mean the outbound protocol
///   switched before intent validation.
/// DETECTS: a server sending any packet for unknown intents, or keeping the
///   connection open.
/// LIMITS: rows 0, 4 and -1 exercise the same default branch; each is a
///   distinct wire value and is reported individually. The stock witness
///   pins the same expectation on live vanilla (intent loop, same file).
///   This correction does not touch the enforcesSecureChat row.
#[tokio::test]
async fn unknown_handshake_intent_disconnects_with_generic_reason() {
    let mut failures: Vec<String> = Vec::new();
    for intent in [0, 4, -1] {
        let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
        let mut client = connect(address, intent, 777).await;
        match observe(&mut client).await {
            Observed::Packet(packet) => failures.push(format!(
                "intent {intent}: expected silent close, got packet {:02x?}",
                &packet[..packet.len().min(64)]
            )),
            Observed::Closed => {}
            Observed::Deadline => failures.push(format!(
                "intent {intent}: connection stayed open within {IO_LIMIT:?}"
            )),
        }
    }
    assert!(
        failures.is_empty(),
        "unknown intent rows diverged:\n{}",
        failures.join("\n")
    );
}

/// VANILLA: `ServerLoginPacketListenerImpl.handleCustomQueryPacket`:256-258 —
/// a `ServerboundCustomQueryAnswerPacket` (serverbound login id 2,
/// `LoginProtocols.java`:15) during login disconnects with
/// `DISCONNECT_UNEXPECTED_QUERY` (`ServerCommonPacketListenerImpl`:40 =
/// `multiplayer.disconnect.unexpected_query_response`); with the login
/// protocol active the delivery is a LoginDisconnect packet
/// (`Connection`:134-139), then close.
/// PATH: handshake(LOGIN, 777) → custom query answer (transaction 0) →
///   handleCustomQueryPacket → LoginDisconnect + close.
/// EXPECT: LoginDisconnect {"translate":
///   "multiplayer.disconnect.unexpected_query_response"} with no arguments,
///   then EOF.
/// WHY: the handler ignores the packet payload and state; any such packet in
///   the login state is rejected with that exact translation.
/// DETECTS: treating a login-state query answer as a key packet, ignoring it,
///   or closing without the disconnect packet.
/// LIMITS: Track A sends it before the hello (state HELLO); the handler is
///   state-independent, so the expectation is identical in any login state.
#[tokio::test]
async fn unexpected_custom_query_in_login_state() {
    let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
    let mut client = connect(address, LOGIN_INTENT, 777).await;
    let mut query = Wr::packet(CUSTOM_QUERY_ANSWER_ID);
    query.varint(0); // transactionId; the payload is "remaining bytes" (codec :22-33)
    send(&mut client, &query.finish()).await;
    let packet = timeout(IO_LIMIT, client.inbound.read_packet())
        .await
        .expect("reply deadline")
        .expect("server reply");
    let actual = decode_login_disconnect(&packet).expect("login disconnect packet");
    assert_eq!(
        actual,
        json!({"translate": UNEXPECTED_QUERY}),
        "login-state custom query answer"
    );
    expect_clean_eof(&mut client).await;
}

/// VANILLA: `ServerLoginPacketListenerImpl.handleCookieResponse`:280-282 —
/// a `ServerboundCookieResponsePacket` (serverbound login id 4,
/// `LoginProtocols.java`:15; wire = identifier + nullable byte[] payload,
/// `ServerboundCookieResponsePacket.java`:15-17) during login disconnects
/// with `multiplayer.disconnect.unexpected_query_response`, exactly like the
/// custom query answer.
/// PATH: handshake(LOGIN, 777) → cookie response (key, null payload) →
///   handleCookieResponse → LoginDisconnect + close.
/// EXPECT: LoginDisconnect {"translate":
///   "multiplayer.disconnect.unexpected_query_response"}, then EOF.
/// WHY: the handler is state- and payload-independent; the key is only parsed
///   as an Identifier, never checked.
/// DETECTS: accepting unsolicited cookie data in the login state, or closing
///   without the disconnect packet.
/// LIMITS: sent before the hello (state HELLO).
#[tokio::test]
async fn unexpected_cookie_in_login_state() {
    let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
    let mut client = connect(address, LOGIN_INTENT, 777).await;
    let mut cookie = Wr::packet(COOKIE_RESPONSE_ID);
    cookie.string("minecraft:latency").varint(0); // null payload
    send(&mut client, &cookie.finish()).await;
    let packet = timeout(IO_LIMIT, client.inbound.read_packet())
        .await
        .expect("reply deadline")
        .expect("server reply");
    let actual = decode_login_disconnect(&packet).expect("login disconnect packet");
    assert_eq!(
        actual,
        json!({"translate": UNEXPECTED_QUERY}),
        "login-state cookie response"
    );
    expect_clean_eof(&mut client).await;
}

async fn expect_clean_eof(client: &mut Connection) {
    match timeout(IO_LIMIT, client.inbound.read_packet()).await {
        Ok(Err(error)) if error.kind() == ErrorKind::UnexpectedEof => {}
        Ok(Err(error)) => panic!("expected clean EOF, got {error}"),
        Ok(Ok(_)) => panic!("expected close, got another packet"),
        Err(_) => panic!("server kept the connection open"),
    }
}

/// VANILLA: `ServerLoginPacketListenerImpl.handleHello`:124 —
/// `Validate.validState(state == HELLO, "Unexpected hello packet")`: a second
/// hello while the listener is in KEY fails the state check; the ISE escapes
/// `channelRead0`:162-172 (only three exception types are caught), and
/// `Connection.exceptionCaught`:110-153 sends LoginDisconnect
/// `disconnect.genericReason` ["Internal Exception: java.lang.IllegalStateException:
/// Unexpected hello packet"], then closes.
/// PATH: handshake(LOGIN, 777) → hello "Test" → hello packet (state KEY) →
///   second hello → validState failure → LoginDisconnect + close.
/// EXPECT: first hello answered with clientbound login id 1; second hello
///   answered with the exact genericReason above, then EOF.
/// WHY: the state enum (`State`:284-289) leaves HELLO only at :133 when the
///   hello is accepted, so any later hello violates :124.
/// DETECTS: reprocessing a duplicate hello, or closing without the disconnect
///   packet.
/// LIMITS: Track A stops after observing the first hello packet; no key is sent.
#[tokio::test]
async fn second_hello_in_login_state() {
    let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
    let mut client = connect(address, LOGIN_INTENT, 777).await;
    send(&mut client, &hello("Test")).await;
    let packet = timeout(IO_LIMIT, client.inbound.read_packet())
        .await
        .expect("reply deadline")
        .expect("first hello reply");
    let mut reader = Rd::new(&packet);
    assert_eq!(
        reader.varint().expect("packet ID"),
        HELLO_PACKET_ID,
        "first hello must advance to KEY"
    );
    send(&mut client, &hello("Test")).await;
    let packet = timeout(IO_LIMIT, client.inbound.read_packet())
        .await
        .expect("reply deadline")
        .expect("second hello reply");
    let actual = decode_login_disconnect(&packet).expect("login disconnect packet");
    if let Err(problem) = check_generic_reason(&actual, ISE_DUPLICATE_HELLO) {
        panic!("second hello: {problem}");
    }
    expect_clean_eof(&mut client).await;
}

/// VANILLA: `status/ServerStatus.java` CODEC:19-21 + `MinecraftServer`:
/// `buildServerStatus`:1157-1161 and `buildPlayerStatus`:1163-1183 — the
/// status JSON carries description (nullToEmpty motd; default "A Minecraft
/// Server", `DedicatedServerProperties.java`:63), players {max: 20 (:155),
/// online: 0 with no logged-in players, sample: []}, version {name "26.3",
/// protocol 777} (`Version.current()`:36-40), NO favicon (statusIcon null
/// without server-icon.png, `MinecraftServer`:769,998-1003) and
/// enforcesSecureChat = `DedicatedServer.enforceSecureProfile`:685-689 = true
/// under default properties (enforce-secure-profile :175, online-mode :59,
/// `Services.canValidateProfileKeys`:32-34). A plain literal component with
/// empty style collapses to a bare JSON string
/// (`ComponentSerialization`:113-117, `Component.tryCollapseToString`:60-67).
/// PATH: handshake(STATUS, 777) → status request → ServerStatusPacketListenerImpl
///   → buildServerStatus JSON.
/// EXPECT: exactly the keys description, players, version, enforcesSecureChat;
///   description "A Minecraft Server" as a string; players {max 20, online 0,
///   sample []}; version {26.3, 777}; enforcesSecureChat true.
/// WHY: field presence follows the record constructor arguments at :1160; the
///   sample is empty because sampleSize = min(0, 12) = 0 (:1170); favicon is
///   `Optional.ofNullable(null)` → lenient-optional omission (:20).
/// DETECTS: a favicon key without an icon, an object-wrapped description for
///   a plain motd, a non-empty sample, or enforcesSecureChat disagreeing with
///   the default property chain.
/// LIMITS: Track A has no authenticated player, so online/sample stay zero;
///   version/online/max overlap `handshake.rs` and are re-checked only as part
///   of the exact key/value shape.
#[tokio::test]
async fn status_response_field_shape() {
    let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
    let mut client = connect(address, STATUS_INTENT, 777).await;
    send(&mut client, STATUS_REQUEST).await;
    let packet = timeout(IO_LIMIT, client.inbound.read_packet())
        .await
        .expect("reply deadline")
        .expect("status reply");
    let mut reader = Rd::new(&packet);
    assert_eq!(reader.varint().expect("packet ID"), 0, "StatusResponse");
    let text = reader.string().expect("JSON string");
    reader.finish().expect("exactly one JSON value");
    let status: Value = serde_json::from_str(&text).expect("valid JSON");
    let keys: Vec<&str> = status
        .as_object()
        .expect("status object")
        .keys()
        .map(String::as_str)
        .collect();
    let mut sorted = keys.clone();
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        vec!["description", "enforcesSecureChat", "players", "version"],
        "top-level keys (favicon must be absent without server-icon.png)"
    );
    assert_eq!(
        status["description"],
        json!("A Minecraft Server"),
        "description is the plain default motd, collapsed to a string"
    );
    assert_eq!(
        status["players"],
        json!({"max": 20, "online": 0, "sample": []}),
        "players block with no logged-in players"
    );
    assert_eq!(
        status["version"],
        json!({"name": "26.3", "protocol": 777}),
        "Version.current()"
    );
}

/// VANILLA: `server/dedicated/DedicatedServer.java` `enforceSecureProfile`:685-689 —
/// the status `enforcesSecureChat` flag is `enforce-secure-profile` (default
/// true, `DedicatedServerProperties.java`:175) AND `online-mode` (default
/// true, :59) AND `Services.canValidateProfileKeys`:32-34 (the shipped
/// PROFILE_KEY set), so a default dedicated server reports true. Split out of
/// `status_response_field_shape` so this divergence is observed independently
/// of the description shape.
/// PATH: handshake(STATUS, 777) → status request → buildServerStatus:1160 →
///   `enforceSecureProfile()` → JSON field.
/// EXPECT: `"enforcesSecureChat": true`.
/// WHY: all three default-property conjuncts are true for an unmodified
///   dedicated 26.3 server.
/// DETECTS: a hardcoded false (or any value not derived from the property
///   chain).
/// LIMITS: Track A cannot change server.properties; the default is the
///   expectation.
#[tokio::test]
async fn status_enforces_secure_chat_default_is_true() {
    let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
    let mut client = connect(address, STATUS_INTENT, 777).await;
    send(&mut client, STATUS_REQUEST).await;
    let packet = timeout(IO_LIMIT, client.inbound.read_packet())
        .await
        .expect("reply deadline")
        .expect("status reply");
    let mut reader = Rd::new(&packet);
    assert_eq!(reader.varint().expect("packet ID"), 0, "StatusResponse");
    let text = reader.string().expect("JSON string");
    reader.finish().expect("exactly one JSON value");
    let status: Value = serde_json::from_str(&text).expect("valid JSON");
    assert_eq!(
        status["enforcesSecureChat"],
        json!(true),
        "default dedicated-server property chain (enforce-secure-profile=true, online-mode=true, shipped profile keys)"
    );
}

/// VANILLA: `ServerHandshakePacketListenerImpl.handleIntention`:33-42 — with
/// `repliesToStatus()` false (`DedicatedServer`:588-590 reads `enable-status`,
/// default true, `DedicatedServerProperties.java`:165) the STATUS intent calls
/// `Connection.disconnect(IGNORE_STATUS_REASON)`, which only closes the
/// channel (`Connection`:430-440): NO packet is ever sent (the reason at :18
/// is never serialized on this path).
/// PATH: service with enable-status disabled → handshake(STATUS, 777) →
///   immediate close, no status response.
/// EXPECT: EOF with zero packets, both before and after a status request.
/// WHY: disconnect(details) at :430-440 closes without sending; the
///   IGNORE_STATUS_REASON component exists only for logging here.
/// DETECTS: answering a status request while status is disabled, or sending
///   any packet on the disabled path.
/// LIMITS: `Service.settings.enable_status` is the test-side equivalent of the
///   `enable-status` property (harness precedent: `harness/mod.rs`:530 mutates
///   `settings.view_distance` directly).
#[tokio::test]
async fn status_disabled_closes_without_response() {
    let mut service = Service::new().expect("service");
    service.settings.enable_status = false;
    let (address, _stop) = spawn_service(Arc::new(service)).await;
    let mut client = connect(address, STATUS_INTENT, 777).await;
    // Stimulate with well-formed status requests immediately: vanilla closes
    // on receiving the handshake, so no request is ever answered. A send
    // racing the close may fail; that is the same expected state, so the
    // error is not asserted on.
    let _ = client.outbound.send(STATUS_REQUEST).await;
    expect_silent_eof(&mut client, "first").await;
    let _ = client.outbound.send(STATUS_REQUEST).await;
    expect_silent_eof(&mut client, "second").await;
}

async fn expect_silent_eof(client: &mut Connection, round: &str) {
    match timeout(IO_LIMIT, client.inbound.read_packet()).await {
        Ok(Ok(packet)) => {
            panic!(
                "status-disabled server sent a {round} reply: {:02x?}",
                &*packet
            )
        }
        Ok(Err(error)) if error.kind() == ErrorKind::UnexpectedEof => {}
        Ok(Err(error)) => panic!("expected clean EOF, got {error}"),
        Err(_) => panic!("server kept the connection open ({round})"),
    }
}

// ---------------------------------------------------------------------------
// Stock differential witness (pre-login transport faults on live vanilla 26.3)
// ---------------------------------------------------------------------------

/// One `[VarInt length][payload]` frame, the framing vanilla's
/// `ProtocolCodecBuilder` decoder and the `smolmc_network` transport both use.
fn framed(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + 5);
    let mut len = payload.len() as u32;
    loop {
        if len & !0x7f == 0 {
            out.push(len as u8);
            break;
        }
        out.push((len as u8 & 0x7f) | 0x80);
        len >>= 7;
    }
    out.extend_from_slice(payload);
    out
}

/// Raw pre-login client: no harness login machinery, only the TCP stream, so
/// the fault packets reach the stock server exactly as the Track A tests send
/// them to SmolMC.
struct RawClient {
    stream: TcpStream,
}

impl RawClient {
    async fn dial(address: std::net::SocketAddr) -> Self {
        let stream = timeout(IO_LIMIT, TcpStream::connect(address))
            .await
            .unwrap()
            .unwrap();
        Self { stream }
    }

    async fn write(&mut self, bytes: &[u8]) {
        timeout(IO_LIMIT, self.stream.write_all(bytes))
            .await
            .expect("stock write deadline")
            .expect("stock write");
    }

    /// One inbound frame; `None` is a clean EOF at a frame boundary.
    async fn read_frame(&mut self) -> std::io::Result<Option<Vec<u8>>> {
        const MAX_FRAME: usize = 1 << 20;
        let mut len: u32 = 0;
        let mut shift = 0;
        loop {
            let mut byte = [0u8; 1];
            if self.stream.read(&mut byte).await? == 0 {
                if shift == 0 {
                    return Ok(None);
                }
                return Err(std::io::Error::new(
                    ErrorKind::UnexpectedEof,
                    "truncated varint",
                ));
            }
            len |= ((byte[0] & 0x7f) as u32) << shift;
            shift += 7;
            if byte[0] & 0x80 == 0 {
                break;
            }
            if shift > 35 || len as usize > MAX_FRAME {
                return Err(std::io::Error::new(
                    ErrorKind::InvalidData,
                    "frame length out of bounds",
                ));
            }
        }
        let mut buf = vec![0u8; len as usize];
        self.stream.read_exact(&mut buf).await?;
        Ok(Some(buf))
    }
}

enum RawObserved {
    Packet(Vec<u8>),
    Closed,
    Deadline,
}

async fn raw_observe(client: &mut RawClient) -> RawObserved {
    match timeout(IO_LIMIT, client.read_frame()).await {
        Ok(Ok(Some(packet))) => RawObserved::Packet(packet),
        Ok(Ok(None)) | Ok(Err(_)) => RawObserved::Closed,
        Err(_) => RawObserved::Deadline,
    }
}

/// Decodes a LoginDisconnect payload from raw bytes (login clientbound id 0).
fn raw_login_disconnect(payload: &[u8]) -> Result<Value, String> {
    let mut reader = Rd::new(payload);
    let id = reader.varint().map_err(|e| e.to_string())?;
    if id != LOGIN_DISCONNECT_ID {
        return Err(format!("packet id {id}, expected login disconnect 0"));
    }
    let text = reader.string().map_err(|e| e.to_string())?;
    reader.finish().map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| format!("invalid JSON: {e}"))
}

/// Connects to the stock server, sends the handshake plus one stimulus write
/// (already framed by the caller), observes the first reply, and returns the
/// client so rejection rows can check the close that follows.
async fn stock_line(
    address: std::net::SocketAddr,
    intent: i32,
    stimulus: Vec<u8>,
) -> (RawObserved, RawClient) {
    let mut client = RawClient::dial(address).await;
    let mut handshake = Wr::packet(0);
    handshake
        .varint(777)
        .string("localhost")
        .raw(&address.port().to_be_bytes())
        .varint(intent);
    client.write(&framed(&handshake.finish())).await;
    if !stimulus.is_empty() {
        client.write(&stimulus).await;
    }
    let observed = raw_observe(&mut client).await;
    (observed, client)
}

/// After a LoginDisconnect, vanilla closes the channel
/// (`Connection`:137-139 thenRun(disconnect); `Connection.disconnect`:430-440).
async fn closed_after_disconnect(client: &mut RawClient) -> bool {
    matches!(raw_observe(client).await, RawObserved::Closed)
}

/// The shared hello-name rows: same names and same expected wire reasons as
/// `hello_name_boundaries` above.
fn stock_hello_rows() -> Vec<(&'static str, String, Option<&'static str>)> {
    vec![
        ("16 chars", "A".repeat(16), None),
        ("17 chars", "A".repeat(17), Some(DECODE_HELLO)),
        (
            "char 32 (space)",
            format!("{} ", "A".repeat(15)),
            Some(ISE_INVALID_NAME),
        ),
        ("char 33 (!)", format!("{}!", "A".repeat(15)), None),
        ("char 126 (~)", format!("{}~", "A".repeat(15)), None),
        (
            "char 127 (DEL)",
            format!("{}\u{7f}", "A".repeat(15)),
            Some(ISE_INVALID_NAME),
        ),
        ("empty", String::new(), None),
    ]
}

/// VANILLA: every pre-login transport fault of this slice, re-checked on the
/// LIVE unmodified 26.3 reference server. Two fault classes, pinned by the
/// live run (`Connection.exceptionCaught`:110-153):
/// (a) LOGIN-phase faults — hello-name boundaries
/// (`util/StringUtil.java`:76-80 + `handleHello`:125), unexpected custom
/// query / cookie response (`ServerLoginPacketListenerImpl`:256-258,
/// 280-282), second hello (`handleHello`:124): `beginLogin`:61 switches the
/// OUTBOUND pipeline to LoginProtocols.CLIENTBOUND before any hello arrives,
/// so the LoginDisconnect IS encodable — delivered as
/// `disconnect.genericReason` (or the exact query translation) then close.
/// (b) UNKNOWN-INTENT faults (intents 0/4/-1): `ClientIntent.byId` throws
/// (`ClientIntent.java`:27) while the outbound pipeline is STILL the
/// handshake protocol (`Connection`:73,509 INITIAL_PROTOCOL); the
/// exceptionCaught:134-139 send of a ClientboundLoginDisconnectPacket cannot
/// be encoded (UnconfiguredPipelineHandler.Outbound.write:70-73 — outbound not yet
/// configured; IdDispatchCodec.encode:47-52 is the mismatched-config case), so the
/// double-fault branch (:145-148) closes WITHOUT a packet — silent close,
/// pinned by the live stock run. NOTE: this retracts the gate-1
/// classification of the Track A `unknown_handshake_intent...` red: SmolMC
/// also closes silently there (shard-viihvs37 log), so SmolMC and vanilla
/// AGREE on the wire for unknown intents; the expectation, not SmolMC, was
/// wrong.
/// Plus the status description SHAPE row: a plain literal motd collapses to
/// a bare JSON string (`ComponentSerialization`:113-117,
/// `Component.tryCollapseToString`:60-67; default motd
/// `DedicatedServerProperties.java`:63, not overridden by the reference
/// profile).
/// PATH: raw TCP → handshake (LOGIN/STATUS, 777) → fault packet → first reply.
/// EXPECT: the exact reason strings the Track A tests assert for SmolMC for
/// class (a); class (b) asserts the STOCK-pinned silent close (no packet),
/// which — see NOTE above — also matches SmolMC's observed behaviour.
/// Accepted hello names reach past `handleHello`: on the stock profile
/// (`online-mode=false`, `reference_server.py`:164; REFERENCE.md:30) the
/// `handleHello`:132-137 authentication branch is false, so the offline path
/// (`startClientVerification`, :136 → `tick`:77-78 →
/// `verifyLoginAndFinishConnectionSetup`:147-169) sends NO hello packet; the
/// first reply is the compression packet (:154-158): clientbound login id 3
/// (`LoginProtocols.java`:19) with threshold 256
/// (`DedicatedServerProperties.java`:156). Rejection rows are identical
/// because name validation precedes the authentication branch.
/// WHY: the netty-wrapped reason strings pin the exact wire detail this gate
/// exists for: `String.valueOf(Throwable)` (`Connection`:122) prints only the
/// outer exception's type and message, so the 17-char row expects the
/// IdDispatchCodec wrapper text and the charset rows the bare
/// `IllegalStateException` description from `handleHello`:125.
/// DETECTS: a stock server sending a LoginDisconnect for unknown intents
/// (would mean the outbound protocol switched before the intent was
/// validated), sending a non-login disconnect packet for class (a) faults,
/// truncating the genericReason argument, wrapping the description in an
/// object, or rejecting vanilla-valid names (33/126/empty).
/// LIMITS: (1) EXCLUDED: `enforcesSecureChat` — the reference profile sets
/// `online-mode=false` + `enforce-secure-profile=false`
/// (`reference_server.py`:164-165; REFERENCE.md:30-31), so
/// `DedicatedServer.enforceSecureProfile`:688 is false regardless of the unz
/// default chain (verified true at gate-1); profile-masked, never asserted
/// here. (2) The second-hello row sends both frames in ONE write; a rare
/// main-thread tick between the two hellos would queue compression /
/// login_finished first (state PROTOCOL_SWITCHING), surfacing as first-packet
/// id 3/2 — an ENV observation, rerun, not a contract change. (3) Real-time
/// server; every wait bounded by `IO_LIMIT`.
#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_lifecycle_preplay_transport_faults_match_expectations() {
    let stock = Stock::start("smolmc-flat").await;
    let address = stock.address;
    let mut bad: Vec<String> = Vec::new();

    // --- hello-name boundary rows -------------------------------------
    for (label, name, reject) in stock_hello_rows() {
        let (observed, mut client) = stock_line(address, LOGIN_INTENT, framed(&hello(&name))).await;
        match observed {
            RawObserved::Packet(payload) => {
                if let Some(expected_arg) = reject {
                    let problem = match raw_login_disconnect(&payload) {
                        Ok(actual) => check_generic_reason(&actual, expected_arg).err(),
                        Err(e) => Some(e),
                    };
                    if let Some(problem) = problem {
                        bad.push(format!("hello {label}: {problem}"));
                    }
                    if !closed_after_disconnect(&mut client).await {
                        bad.push(format!(
                            "hello {label}: expected close after the disconnect"
                        ));
                    }
                } else {
                    // Accepted: offline mode skips KEY, so the first reply
                    // is the compression packet (id 3, threshold 256).
                    let mut reader = Rd::new(&payload);
                    match reader.varint() {
                        Ok(3) => {
                            if reader.varint().map_or(true, |t| t != 256) {
                                bad.push(format!(
                                    "hello {label}: compression threshold is not 256"
                                ));
                            }
                        }
                        Ok(other) => bad.push(format!(
                            "hello {label}: expected compression packet (id 3), got id {other}"
                        )),
                        Err(e) => bad.push(format!("hello {label}: unreadable packet: {e}")),
                    }
                }
            }
            RawObserved::Closed => {
                bad.push(format!("hello {label}: connection closed with no packet"))
            }
            RawObserved::Deadline => {
                bad.push(format!("hello {label}: no reply within {IO_LIMIT:?}"))
            }
        }
    }

    // --- unknown handshake intents --------------------------------------
    // NO packet: the intent IAE fires while the outbound pipeline is still
    // the handshake protocol (Connection:73,509), so the LoginDisconnect
    // exceptionCaught:135 tries to send cannot be encoded (outbound still
    // UnconfiguredPipelineHandler.Outbound.write:70-73 — INITIAL_PROTOCOL
    // configures inbound only; IdDispatchCodec.encode:47-52 is the
    // configured-but-mismatched case) and the double-fault
    // branch (Connection:145-148) closes silently. Pinned by the live stock
    // run; the SmolMC Track A test asserting a genericReason packet here is
    // a TEST-BUG (see the area report).
    for intent in [0, 4, -1] {
        let (observed, _client) = stock_line(address, intent, Vec::new()).await;
        match observed {
            RawObserved::Packet(payload) => bad.push(format!(
                "intent {intent}: expected silent close, got packet {:02x?}",
                &payload[..payload.len().min(64)]
            )),
            RawObserved::Closed => {}
            RawObserved::Deadline => bad.push(format!("intent {intent}: connection stayed open")),
        }
    }

    // --- unexpected custom query answer ---------------------------------
    let mut query = Wr::packet(CUSTOM_QUERY_ANSWER_ID);
    query.varint(0);
    let (observed, mut client) = stock_line(address, LOGIN_INTENT, framed(&query.finish())).await;
    match observed {
        RawObserved::Packet(payload) => {
            match raw_login_disconnect(&payload) {
                Ok(actual) => {
                    if actual != json!({"translate": UNEXPECTED_QUERY}) {
                        bad.push(format!(
                            "custom query: expected {UNEXPECTED_QUERY}, got {actual}"
                        ));
                    }
                }
                Err(problem) => bad.push(format!("custom query: {problem}")),
            }
            if !closed_after_disconnect(&mut client).await {
                bad.push("custom query: expected close after the disconnect".into());
            }
        }
        RawObserved::Closed => bad.push("custom query: connection closed with no packet".into()),
        RawObserved::Deadline => bad.push(format!("custom query: no reply within {IO_LIMIT:?}")),
    }

    // --- unexpected cookie response --------------------------------------
    let mut cookie = Wr::packet(COOKIE_RESPONSE_ID);
    cookie.string("minecraft:latency").varint(0);
    let (observed, mut client) = stock_line(address, LOGIN_INTENT, framed(&cookie.finish())).await;
    match observed {
        RawObserved::Packet(payload) => {
            match raw_login_disconnect(&payload) {
                Ok(actual) => {
                    if actual != json!({"translate": UNEXPECTED_QUERY}) {
                        bad.push(format!("cookie: expected {UNEXPECTED_QUERY}, got {actual}"));
                    }
                }
                Err(problem) => bad.push(format!("cookie: {problem}")),
            }
            if !closed_after_disconnect(&mut client).await {
                bad.push("cookie: expected close after the disconnect".into());
            }
        }
        RawObserved::Closed => bad.push("cookie: connection closed with no packet".into()),
        RawObserved::Deadline => bad.push(format!("cookie: no reply within {IO_LIMIT:?}")),
    }

    // --- second hello (both frames in one write) --------------------------
    let double = [framed(&hello("Test")), framed(&hello("Test"))].concat();
    let (observed, mut client) = stock_line(address, LOGIN_INTENT, double).await;
    match observed {
        RawObserved::Packet(payload) => {
            let problem = match raw_login_disconnect(&payload) {
                Ok(actual) => check_generic_reason(&actual, ISE_DUPLICATE_HELLO).err(),
                Err(e) => Some(e),
            };
            if let Some(problem) = problem {
                bad.push(format!("second hello: {problem}"));
            }
            if !closed_after_disconnect(&mut client).await {
                bad.push("second hello: expected close after the disconnect".into());
            }
        }
        RawObserved::Closed => bad.push("second hello: connection closed with no packet".into()),
        RawObserved::Deadline => bad.push(format!("second hello: no reply within {IO_LIMIT:?}")),
    }

    // --- status description shape -----------------------------------------
    let (observed, _client) = stock_line(address, STATUS_INTENT, framed(STATUS_REQUEST)).await;
    match observed {
        RawObserved::Packet(payload) => {
            let mut reader = Rd::new(&payload);
            let id = reader.varint();
            let text = reader.string();
            match (id, text) {
                (Ok(0), Ok(text)) => match serde_json::from_str::<Value>(&text) {
                    Ok(status) => {
                        if status["description"] != json!("A Minecraft Server") {
                            bad.push(format!(
                                    "status description: expected bare string \"A Minecraft Server\", got {}",
                                    status["description"]
                                ));
                        }
                    }
                    Err(e) => bad.push(format!("status description: invalid JSON: {e}")),
                },
                (Ok(0), Err(e)) => bad.push(format!("status: unreadable JSON string: {e}")),
                (Ok(other), _) => {
                    bad.push(format!("status: expected StatusResponse id 0, got {other}"))
                }
                (Err(e), _) => bad.push(format!("status: unreadable packet: {e}")),
            }
        }
        RawObserved::Closed => bad.push("status: connection closed with no packet".into()),
        RawObserved::Deadline => bad.push(format!("status: no reply within {IO_LIMIT:?}")),
    }

    assert!(
        bad.is_empty(),
        "stock pre-login rows diverged:\n{}",
        bad.join("\n")
    );
}

// ---------------------------------------------------------------------------
// INTENTION hostname boundaries and trailing bytes (residual R2).
// Appended additively; everything above is byte-identical to the base
// snapshot. Track A raw bytes via Service::handle, pre-auth; the stock
// witness pins the same rows on live vanilla.
// ---------------------------------------------------------------------------

/// Raw `ClientIntentionPacket` payload with an explicit declared host-length
/// varint and host bytes (`ClientIntentionPacket.java`:13-15 field order:
/// varint protocol, UTF host, big-endian unsigned port, varint intent).
/// `declared` is independent of `host_bytes.len()` so boundary rows can
/// declare lengths that differ from the bytes present — `Utf8String.read`
/// checks the declared value twice (`Utf8String.java`:17,24).
fn intention_raw(
    proto: i32,
    declared_host_len: i32,
    host_bytes: &[u8],
    port: u16,
    intent: i32,
    trailing: &[u8],
) -> Vec<u8> {
    let mut packet = Wr::packet(0);
    packet
        .varint(proto)
        .varint(declared_host_len)
        .raw(host_bytes)
        .raw(&port.to_be_bytes())
        .varint(intent);
    if !trailing.is_empty() {
        packet.raw(trailing);
    }
    packet.finish()
}

/// A `ClientIntentionPacket` fault row for the hostname tables: the declared
/// length varint, the bytes actually present, and whether the frame ends
/// right after the host bytes (the declared > available case).
struct HostFault {
    label: &'static str,
    declared: i32,
    bytes: Vec<u8>,
    truncated: bool,
}

/// The hostname fault rows shared by the Track A test and the stock witness.
fn hostname_fault_rows() -> Vec<HostFault> {
    vec![
        HostFault {
            label: "256 ASCII (unit limit +1)",
            declared: 256,
            bytes: vec![b'A'; 256],
            truncated: false,
        },
        HostFault {
            label: "766 ASCII (encoded limit 765 +1)",
            declared: 766,
            bytes: vec![b'A'; 766],
            truncated: false,
        },
        HostFault {
            label: "256×界 (768 encoded bytes > 765)",
            declared: 768,
            bytes: "界".repeat(256).into_bytes(),
            truncated: false,
        },
        HostFault {
            label: "128×😀 (512 encoded bytes, 256 UTF-16 units)",
            declared: 512,
            bytes: "😀".repeat(128).into_bytes(),
            truncated: false,
        },
        HostFault {
            label: "negative declared length (-1)",
            declared: -1,
            bytes: Vec::new(),
            truncated: false,
        },
        HostFault {
            label: "declared 300 > 299 available",
            declared: 300,
            bytes: vec![b'A'; 299],
            truncated: true,
        },
    ]
}

/// The boundary-valid host rows shared by both tests (STATUS intent): the
/// declared length and the exact UTF-8 bytes that must decode cleanly.
fn hostname_accept_rows() -> Vec<(&'static str, i32, Vec<u8>)> {
    vec![
        ("255 ASCII (exact unit limit)", 255, vec![b'A'; 255]),
        (
            "255×界 (765 encoded bytes = limit, 255 units)",
            765,
            "界".repeat(255).into_bytes(),
        ),
        (
            "85×😀 (340 encoded bytes, 170 units)",
            340,
            "😀".repeat(85).into_bytes(),
        ),
    ]
}

/// Build a fault row's frame payload (full intention, or a frame truncated
/// after the declared host bytes).
fn hostname_fault_payload(fault: &HostFault, port: u16) -> Vec<u8> {
    if fault.truncated {
        let mut packet = Wr::packet(0);
        packet.varint(777).varint(fault.declared).raw(&fault.bytes);
        packet.finish()
    } else {
        intention_raw(777, fault.declared, &fault.bytes, port, LOGIN_INTENT, &[])
    }
}

/// VANILLA: `network/protocol/handshake/ClientIntentionPacket.java`:13-15 —
/// the intention decodes as varint protocol, `readUtf(255)` host, unsigned
/// short port, varint intent (`MAX_HOST_LENGTH = 255`, :11). `readUtf(255)`
/// (`FriendlyByteBuf.java`:511-513) is `Utf8String.read(source, 255)`
/// (`Utf8String.java`:13-39), which rejects in this order: declared byte
/// length > `utf8MaxBytes(255)` = 765 (:17-18; one UTF-16 unit encodes to at
/// most 3 UTF-8 bytes), declared < 0 (:19-20), declared > bytes available
/// (:24-25), decoded `result.length()` — Java String length counts UTF-16
/// code units — > 255 (:30-33). Any throw is wrapped by
/// `IdDispatchCodec.decode`:33-41 into `DecoderException("Failed to decode
/// packet 'serverbound/minecraft:intention'")` (type string
/// `HandshakePacketTypes.java`:10,14-16) and rethrown by
/// `PacketDecoder.decode`:28-36 BEFORE `out.add` and the terminal handling
/// (:41-52): `isTerminal` (:34-36) + `ProtocolSwapHandler`:8-15 never run,
/// so no listener dispatch, no protocol swap and no login setup happens.
/// PATH: raw frame → intention decode → Utf8String throw →
///   `Connection.exceptionCaught`:110-153 → LoginDisconnect send attempt
///   (`Connection`:134-139, `sendLoginDisconnect` still the initial true :75;
///   `getSending()==CLIENTBOUND` :450-452) fails because the outbound
///   pipeline is still `UnconfiguredPipelineHandler.Outbound` (`Connection`:509;
///   `UnconfiguredPipelineHandler.Outbound.write`:70-73 throws
///   EncoderException) → double-fault branch (`Connection`:145-148) →
///   `disconnect` (:430-440) closes WITHOUT a packet. Same mechanism the
///   live stock run pinned for unknown intents (witness NOTE above, shards
///   5qwc3itd/gvumzwbu).
/// EXPECT: hosts past either boundary (255 UTF-16 units OR 765 encoded
///   bytes), a negative declared length, or a declared length beyond the
///   frame close silently: no packet, EOF within IO_LIMIT. Boundary-valid
///   hosts (255 units / 765 encoded bytes) with a STATUS intention answer
///   the status request with StatusResponse (status clientbound id 0,
///   `ServerStatusPacketListenerImpl` via `handleIntention`:33-42), proving
///   the accept side of the boundary.
/// WHY: `utf8MaxBytes(255)` = 765; `result.length()` counts UTF-16 units, so
///   128 surrogate pairs (256 units, 512 bytes) fail the unit check while a
///   code-point count of 128 would pass; 255×'界' sits exactly on the
///   encoded boundary with exactly 255 units; the 766-ASCII row fails the
///   encoded check alone. (For the 256×界 row the 768 bytes also imply 256
///   units, but the byte check fires first.)
/// DETECTS: a server accepting oversize hosts (boundary off by one),
///   counting code points instead of UTF-16 units, answering a faulted
///   intention with any packet (e.g. a LoginDisconnect genericReason that
///   vanilla cannot encode at this stage), or keeping a faulted connection
///   open.
/// LIMITS: Track A observes the first reply only; accept rows stop after
///   the StatusResponse (no ping). The faulted-reason text is
///   server-log-only at this stage (never serialized) and is not asserted.
#[tokio::test]
async fn intention_hostname_length_boundaries() {
    let mut failures: Vec<String> = Vec::new();
    for fault in hostname_fault_rows() {
        let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
        let stream = timeout(IO_LIMIT, TcpStream::connect(address))
            .await
            .unwrap()
            .unwrap();
        let mut client = Connection::new(stream, ByteBudget::new(1 << 20));
        send(&mut client, &hostname_fault_payload(&fault, address.port())).await;
        match observe(&mut client).await {
            Observed::Packet(packet) => failures.push(format!(
                "{}: expected silent close, got packet {:02x?}",
                fault.label,
                &packet[..packet.len().min(64)]
            )),
            Observed::Closed => {}
            Observed::Deadline => failures.push(format!(
                "{}: connection stayed open within {IO_LIMIT:?}",
                fault.label
            )),
        }
    }
    for (label, declared, bytes) in hostname_accept_rows() {
        let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
        let stream = timeout(IO_LIMIT, TcpStream::connect(address))
            .await
            .unwrap()
            .unwrap();
        let mut client = Connection::new(stream, ByteBudget::new(1 << 20));
        send(
            &mut client,
            &intention_raw(777, declared, &bytes, address.port(), STATUS_INTENT, &[]),
        )
        .await;
        send(&mut client, STATUS_REQUEST).await;
        match observe(&mut client).await {
            Observed::Packet(packet) => {
                let mut reader = Rd::new(&packet);
                match reader.varint() {
                    Ok(0) => {}
                    Ok(id) => failures.push(format!(
                        "{}: expected StatusResponse (id 0), got id {id}",
                        label
                    )),
                    Err(e) => failures.push(format!("{label}: unreadable packet: {e}")),
                }
            }
            Observed::Closed => failures.push(format!(
                "{label}: connection closed with no packet (vanilla answers a valid host)"
            )),
            Observed::Deadline => failures.push(format!(
                "{label}: no status reply within {IO_LIMIT:?} (host was valid)"
            )),
        }
    }
    assert!(
        failures.is_empty(),
        "intention hostname rows diverged:\n{}",
        failures.join("\n")
    );
}

/// VANILLA: `network/PacketDecoder.java`:41-44 — after a successful decode,
/// `input.readableBytes() > 0` throws
/// `IOException("Packet … (ClientIntentionPacket) was larger than I
/// expected, found N bytes extra whilst reading packet …")` BEFORE
/// `out.add(packet)` and the `isTerminal` handling (:45-52;
/// `ClientIntentionPacket.isTerminal`:34-36 +
/// `ProtocolSwapHandler`:8-15). The intention therefore never reaches
/// `handleIntention` (`ServerHandshakePacketListenerImpl`:28-58): no login
/// setup, no status listener. The IOException is rethrown by
/// `PacketDecoder.decode`:28-36 and lands in `Connection.exceptionCaught`
/// while the outbound pipeline is still the handshake protocol
/// (`Connection`:73,509): the LoginDisconnect send (`Connection`:134-139)
/// cannot be encoded (`UnconfiguredPipelineHandler.Outbound.write`:70-73) →
/// double-fault branch (:145-148) → `disconnect` (:430-440) closes WITHOUT
/// a packet. This is the INTENTION-stage analogue of the PLAY-stage
/// trailing-byte row in `packet_gamemode.rs` (there the login protocol is
/// active and the reason IS delivered as a Disconnect packet; here the
/// reason never reaches the wire).
/// PATH: one frame = valid intention + trailing bytes → decode ok →
///   trailing check throws → exceptionCaught → double fault → close.
/// EXPECT: no packet and EOF within IO_LIMIT for 1 and 2 trailing bytes on
///   LOGIN and STATUS intentions. Control: a bare valid LOGIN intention
///   keeps the session open (vanilla waits for hello up to
///   MAX_TICKS_BEFORE_LOGIN = 600 ticks, `ServerLoginPacketListenerImpl`:53,
///   85-87; SmolMC reads the hello first within LOGIN_SECONDS = 15), proving
///   the close in the other rows is caused by the trailing bytes.
/// WHY: the trailing check runs after the packet codec consumed its fields,
///   so the fault is stage-independent of the intention's content; the
///   control bounds the observation window against a server that would
///   wrongly close a valid intention.
/// DETECTS: dispatching an intention that has trailing bytes (login setup or
///   status listener running), answering the fault with any packet, or
///   closing a bare valid intention.
/// LIMITS: the control row costs one IO_LIMIT window; Track A never sends a
///   hello, so the open connection is only observed as "no reply".
#[tokio::test]
async fn intention_trailing_bytes_rejected_before_dispatch() {
    struct TrailRow {
        label: &'static str,
        intent: i32,
        trailing: &'static [u8],
        /// `true`: control — a bare valid intention keeps the session open.
        expect_open: bool,
    }
    let rows = [
        TrailRow {
            label: "LOGIN intention + 1 trailing byte",
            intent: LOGIN_INTENT,
            trailing: &[0xff],
            expect_open: false,
        },
        TrailRow {
            label: "LOGIN intention + 2 trailing bytes",
            intent: LOGIN_INTENT,
            trailing: &[0x01, 0x02],
            expect_open: false,
        },
        TrailRow {
            label: "STATUS intention + 1 trailing byte",
            intent: STATUS_INTENT,
            trailing: &[0x00],
            expect_open: false,
        },
        TrailRow {
            label: "valid LOGIN intention, no trailing (control)",
            intent: LOGIN_INTENT,
            trailing: &[],
            expect_open: true,
        },
    ];
    let mut failures: Vec<String> = Vec::new();
    for row in &rows {
        let (address, _stop) = spawn_service(Arc::new(Service::new().expect("service"))).await;
        let stream = timeout(IO_LIMIT, TcpStream::connect(address))
            .await
            .unwrap()
            .unwrap();
        let mut client = Connection::new(stream, ByteBudget::new(1 << 20));
        send(
            &mut client,
            &intention_raw(
                777,
                9,
                b"localhost",
                address.port(),
                row.intent,
                row.trailing,
            ),
        )
        .await;
        match observe(&mut client).await {
            Observed::Packet(packet) => failures.push(format!(
                "{}: expected {}, got packet {:02x?}",
                row.label,
                if row.expect_open {
                    "silence (control)"
                } else {
                    "silent close (fault before dispatch)"
                },
                &packet[..packet.len().min(64)]
            )),
            Observed::Closed if row.expect_open => failures.push(format!(
                "{}: control closed — a bare valid intention must keep the session open",
                row.label
            )),
            Observed::Closed => {}
            Observed::Deadline if row.expect_open => {}
            Observed::Deadline => failures.push(format!(
                "{}: connection stayed open within {IO_LIMIT:?} (trailing bytes must fault)",
                row.label
            )),
        }
    }
    assert!(
        failures.is_empty(),
        "intention trailing-byte rows diverged:\n{}",
        failures.join("\n")
    );
}

/// VANILLA: the R2 rows re-checked on the LIVE unmodified 26.3 reference
/// server: oversize / negative / truncated host intentions and trailing
/// bytes after a valid intention all close SILENTLY (no packet), and
/// boundary-valid hosts answer the status request. Mechanism (same as the
/// unknown-intent NOTE above): the fault fires while the outbound pipeline
/// is still the handshake protocol (`Connection`:73,509), so the
/// exceptionCaught:134-139 LoginDisconnect send cannot be encoded
/// (`UnconfiguredPipelineHandler.Outbound.write`:70-73) and the double-fault
/// branch (`Connection`:145-148) closes without a packet.
/// PATH: raw TCP → intention frame (custom host / trailing bytes) → first
///   reply.
/// EXPECT: fault rows: EOF with zero packets within IO_LIMIT; accept rows:
///   StatusResponse (id 0) after the status request; control: the connection
///   stays open (vanilla waits for hello, 600 ticks).
/// WHY: pins the wire-observable outcome the Track A tests assert for
///   SmolMC; the genericReason text never reaches the wire at this stage.
/// DETECTS: a stock server sending any packet for these faults (would mean
///   the outbound protocol switched before the intention decoded), rejecting
///   boundary-valid hosts, or closing a bare valid intention.
/// LIMITS: real-time server; every wait bounded by IO_LIMIT; the control row
///   costs one IO_LIMIT window; STATUS rows rely on the reference profile's
///   default `enable-status=true` (REFERENCE.md:28-36 — the profile does not
///   override it).
#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_intention_hostname_and_trailing_faults() {
    let stock = Stock::start("smolmc-flat").await;
    let address = stock.address;
    let mut bad: Vec<String> = Vec::new();

    // --- hostname fault rows: silent close -------------------------------
    for fault in hostname_fault_rows() {
        let mut client = RawClient::dial(address).await;
        client
            .write(&framed(&hostname_fault_payload(&fault, address.port())))
            .await;
        match raw_observe(&mut client).await {
            RawObserved::Packet(payload) => bad.push(format!(
                "host {}: expected silent close, got packet {:02x?}",
                fault.label,
                &payload[..payload.len().min(64)]
            )),
            RawObserved::Closed => {}
            RawObserved::Deadline => bad.push(format!(
                "host {}: connection stayed open within {IO_LIMIT:?}",
                fault.label
            )),
        }
    }

    // --- trailing bytes after a valid intention ---------------------------
    for (label, trailing) in [
        ("1 trailing byte", vec![0xffu8]),
        ("2 trailing bytes", vec![0x01u8, 0x02]),
    ] {
        let payload = intention_raw(
            777,
            9,
            b"localhost",
            address.port(),
            LOGIN_INTENT,
            &trailing,
        );
        let mut client = RawClient::dial(address).await;
        client.write(&framed(&payload)).await;
        match raw_observe(&mut client).await {
            RawObserved::Packet(payload) => bad.push(format!(
                "trailing {label}: expected silent close, got packet {:02x?}",
                &payload[..payload.len().min(64)]
            )),
            RawObserved::Closed => {}
            RawObserved::Deadline => bad.push(format!("trailing {label}: connection stayed open")),
        }
    }

    // --- boundary-valid hosts answer the status request --------------------
    for (label, declared, bytes) in hostname_accept_rows() {
        let mut client = RawClient::dial(address).await;
        client
            .write(&framed(&intention_raw(
                777,
                declared,
                &bytes,
                address.port(),
                STATUS_INTENT,
                &[],
            )))
            .await;
        client.write(&framed(STATUS_REQUEST)).await;
        match raw_observe(&mut client).await {
            RawObserved::Packet(payload) => {
                let mut reader = Rd::new(&payload);
                match reader.varint() {
                    Ok(0) => {}
                    Ok(id) => bad.push(format!(
                        "host {label}: expected StatusResponse (id 0), got id {id}"
                    )),
                    Err(e) => bad.push(format!("host {label}: unreadable packet: {e}")),
                }
            }
            RawObserved::Closed => bad.push(format!("host {label}: closed with no status reply")),
            RawObserved::Deadline => {
                bad.push(format!("host {label}: no status reply within {IO_LIMIT:?}"))
            }
        }
    }

    // --- control: a bare valid intention keeps the session open ------------
    let mut client = RawClient::dial(address).await;
    client
        .write(&framed(&intention_raw(
            777,
            9,
            b"localhost",
            address.port(),
            LOGIN_INTENT,
            &[],
        )))
        .await;
    if !matches!(raw_observe(&mut client).await, RawObserved::Deadline) {
        bad.push(
            "control: a bare valid LOGIN intention must keep the connection open \
             (vanilla waits for hello up to 600 ticks)"
                .into(),
        );
    }

    assert!(
        bad.is_empty(),
        "stock R2 rows diverged:\n{}",
        bad.join("\n")
    );
}
