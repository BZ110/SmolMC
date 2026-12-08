//! Pre-login cases use the real session entry point. These paths finish
//! before online authentication or world selection begins.

use crate::Service;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use serde_json::Value;
use smolmc_network::transport::{ByteBudget, Connection, Packet};
use smolmc_network::{Config, Metrics, serve_with};
use std::{io::ErrorKind, sync::Arc, time::Duration};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;
use tokio::time::timeout;

const IO_LIMIT: Duration = Duration::from_secs(3);
const STATUS_INTENT: i32 = 1;
const LOGIN_INTENT: i32 = 2;
const TRANSFER_INTENT: i32 = 3;
const STATUS_REQUEST: &[u8] = &[0];

async fn connect(intent: i32, protocol: i32) -> (Connection, oneshot::Sender<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let service = Arc::new(Service::new().expect("session service"));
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

    let stream = timeout(IO_LIMIT, TcpStream::connect(address))
        .await
        .unwrap()
        .unwrap();
    let mut client = Connection::new(stream, ByteBudget::new(1 << 20));
    // ClientIntentionPacket writes host UTF-8, a big-endian unsigned port,
    // and the ClientIntent ID after the protocol version.
    let mut handshake = Wr::packet(0);
    handshake
        .varint(protocol)
        .string("localhost")
        .raw(&address.port().to_be_bytes())
        .varint(intent);
    send(&mut client, &handshake.finish()).await;
    (client, stop)
}

async fn send(client: &mut Connection, bytes: &[u8]) {
    timeout(IO_LIMIT, client.outbound.send(bytes))
        .await
        .expect("send deadline")
        .expect("send packet");
}

async fn read(client: &mut Connection) -> Packet {
    timeout(IO_LIMIT, client.inbound.read_packet())
        .await
        .expect("reply deadline")
        .expect("server reply")
}

async fn assert_closed(client: &mut Connection) {
    match timeout(IO_LIMIT, client.inbound.read_packet()).await {
        Ok(Err(error)) if error.kind() == ErrorKind::UnexpectedEof => {}
        Ok(Err(error)) => panic!("expected clean EOF, got {error}"),
        Ok(Ok(extra)) => panic!("expected close, got packet {:02x?}", &*extra),
        Err(_) => panic!("server kept the connection open"),
    }
}

async fn json_reply(client: &mut Connection, kind: &str) -> Value {
    let packet = read(client).await;
    let mut reader = Rd::new(&packet);
    assert_eq!(reader.varint().expect("packet ID"), 0, "{kind}");
    let text = reader.string().expect("JSON string");
    reader.finish().expect("exactly one JSON value in packet");
    serde_json::from_str(&text).expect("valid structured JSON")
}

async fn ping_and_expect_pong(client: &mut Connection, payload: i64) {
    let mut ping = Wr::packet(1);
    ping.i64(payload);
    send(client, &ping.finish()).await;
    let packet = read(client).await;
    let mut reader = Rd::new(&packet);
    assert_eq!(
        reader.varint().unwrap(),
        1,
        "StatusProtocols PongResponse ID"
    );
    assert_eq!(
        reader.i64().unwrap(),
        payload,
        "signed 64-bit ping payload is echoed"
    );
    reader.finish().unwrap();
    assert_closed(client).await;
}

/// VANILLA: STATUS in `ServerHandshakePacketListenerImpl.handleIntention`
/// accepts older protocol versions. `MinecraftServer.buildServerStatus`
/// reports this server's version from `version.json` and the current online
/// player count. `ServerStatusPacketListenerImpl` echoes the ping and closes.
/// LIMITS: MOTD and capacity are server properties, and no player is logged in.
#[tokio::test]
async fn status_reports_server_version_to_an_older_client_then_echoes_ping() {
    let (mut client, _stop) = connect(STATUS_INTENT, 753).await;
    send(&mut client, STATUS_REQUEST).await;
    let status = json_reply(&mut client, "StatusResponse").await;
    assert_eq!(status["version"]["name"], "26.3");
    assert_eq!(status["version"]["protocol"], 777);
    assert_eq!(status["players"]["online"], 0);
    assert!(status["players"]["max"].as_i64().is_some_and(|max| max > 0));
    ping_and_expect_pong(&mut client, -0x0102_0304_0506_0708_i64).await;
}

/// VANILLA: `ServerStatusPacketListenerImpl.handlePingRequest` is valid
/// before a status request and answers even with no requested status.
#[tokio::test]
async fn status_ping_can_be_the_first_request() {
    let (mut client, _stop) = connect(STATUS_INTENT, 777).await;
    ping_and_expect_pong(&mut client, i64::MAX - 1).await;
}

/// VANILLA: `ServerStatusPacketListenerImpl.handleStatusRequest` sends a
/// single response. A second request disconnects without another packet.
#[tokio::test]
async fn repeated_status_request_closes_without_a_second_response() {
    let (mut client, _stop) = connect(STATUS_INTENT, 777).await;
    send(&mut client, STATUS_REQUEST).await;
    let status = json_reply(&mut client, "first StatusResponse").await;
    assert_eq!(status["version"]["protocol"], 777);
    send(&mut client, STATUS_REQUEST).await;
    assert_closed(&mut client).await;
}

async fn expect_login_rejection(intent: i32, protocol: i32, reason: &str, with_version: bool) {
    let (mut client, _stop) = connect(intent, protocol).await;
    let actual = json_reply(&mut client, "LoginDisconnect").await;
    assert_eq!(
        actual["translate"], reason,
        "structured login disconnect payload {actual}"
    );
    if with_version {
        let args = actual["with"].as_array().expect("translation arguments");
        assert_eq!(args.len(), 1, "one version argument");
        assert!(
            args[0] == "26.3" || args[0]["text"] == "26.3",
            "version argument: {}",
            args[0]
        );
    }
    assert_closed(&mut client).await;
}

/// VANILLA: `ServerHandshakePacketListenerImpl.beginLogin` uses the
/// outdated-client translation only when the requested protocol is below 754.
#[tokio::test]
async fn login_at_protocol_753_returns_outdated_client() {
    expect_login_rejection(
        LOGIN_INTENT,
        753,
        "multiplayer.disconnect.outdated_client",
        true,
    )
    .await;
}

/// VANILLA: at the 754 cutoff, the same mismatch selects the incompatible
/// translation with the actual server version as the argument.
#[tokio::test]
async fn login_at_protocol_754_returns_incompatible() {
    expect_login_rejection(
        LOGIN_INTENT,
        754,
        "multiplayer.disconnect.incompatible",
        true,
    )
    .await;
}

/// VANILLA: `DedicatedServerProperties.acceptsTransfers` defaults to false.
/// TRANSFER is handled by `ServerHandshakePacketListenerImpl.handleIntention`
/// before LoginStart, with the login disconnect codec and its own translation.
#[tokio::test]
async fn default_server_rejects_transfer_during_handshake() {
    expect_login_rejection(
        TRANSFER_INTENT,
        777,
        "multiplayer.disconnect.transfers_disabled",
        false,
    )
    .await;
}
