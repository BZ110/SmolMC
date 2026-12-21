//! Serverbound PLAY `ping_request` 0x26 → clientbound `pong_response` 0x3f.
//! Slice: the ONLY unhandled SB play id with an unconditional positive
//! observable (SB-id gap inventory, RANK 1). **Awaiting validation** —
//! authored from `unz/` only (MC 26.3, protocol 777). EXPAND mode: test-only,
//! production untouched.
//!
//! PRE-RUN CLASSIFICATION (source-derived before execution): EXPECTED
//! MISSING — SmolMC has no arm for 0x26 in ANY SB layer, so the first ping
//! closes the connection with NO disconnect packet; every test here is a red
//! defect report on SmolMC and a green parity witness on stock. See the
//! SmolMC trace below (read-only) for the exact fall-through.
//!
//! Source map (every cite re-verified line-by-line while authoring):
//!
//! - Wire (SB): `network/protocol/ping/ServerboundPingRequestPacket.java`
//!   `:10` `STREAM_CODEC = Packet.codec(write, new)`; `:18` constructor
//!   `this.time = input.readLong()`; `:22` `output.writeLong(this.time)` —
//!   body is EXACTLY one big-endian i64
//!   (`network/FriendlyByteBuf.java:1047` `readLong`, `:1175` `writeLong`).
//!   Frame: `[VarInt 0x26][8 BE bytes]` (0x26 < 0x80 → single-byte VarInt,
//!   `network/VarInt.java`).
//! - Wire (CB): `network/protocol/ping/ClientboundPongResponsePacket.java`
//!   `:8` `record(long time)`, `:10` STREAM_CODEC, `:13` `readLong`, `:17`
//!   `writeLong(this.time)` — body EXACTLY one big-endian i64, no transformation.
//! - Handler: `server/network/ServerGamePacketListenerImpl.java:2075-2077`
//!   `handlePingRequest`: `this.connection.send(new
//!   ClientboundPongResponsePacket(packet.getTime()))` — UNCONDITIONAL: no
//!   `ensureRunningOnSameThread`, no `hasClientLoaded`, no world/state gate
//!   (contrast `handleAttack:2079+` which HAS the thread/state gates), and
//!   the echo is the SAME `long` verbatim. Sole play-phase pong send site in
//!   `unz/` (the other construction site is the STATUS-phase
//!   `ServerStatusPacketListenerImpl.java:45`, a different state — covered by
//!   `protocol/handshake.rs`, not re-sliced here). Dispatch:
//!   `ServerboundPingRequestPacket.handle` → `listener.handlePingRequest`;
//!   `network/protocol/game/ServerGamePacketListener.java:7` the play
//!   listener interface extends `ServerPingPacketListener`.
//! - Registration ids (recounted through the chain, not taken on faith):
//!   `network/protocol/game/GameProtocols.java:62-65`
//!   `SERVERBOUND_TEMPLATE` — `SERVERBOUND_PING_REQUEST` is the 39th codec
//!   entry (index 38 = 0x26); `:68` `CLIENTBOUND_TEMPLATE` — `withBundlePacket`
//!   contributes the delimiter at index 0, `CLIENTBOUND_PONG_RESPONSE` is the
//!   64th entry (index 63 = 0x3f). Ids are registration-order positions
//!   (`network/protocol/ProtocolInfoBuilder.java:75-82` `listPackets` passes
//!   the list index; `ProtocolCodecBuilder` → `IdDispatchCodec.Builder`).
//!   Cross-checked against the same-build datagen tables:
//!   `generated/ids.rs` `play_sb::PING_REQUEST = 0x26` (line 261),
//!   `play_cb::PONG_RESPONSE = 0x3f` (line 139).
//! - `ping_request` is PLAY-only: `ConfigurationProtocols` registers no
//!   ping packet (grep: zero `PingRequest` hits), so the configuration phase
//!   has no 0x26 contract to test.
//!
//! SmolMC side (read-only; classifies the reds BEFORE running):
//! - No 0x26 arm anywhere: pre-dispatch match `crates/sessions/src/lib.rs:3973`
//!   arms are 0x09/0x06/0x0a/0x0e/0x0f/0x05/0x0c/0x24/0x25 + `_ => {}`;
//!   `protocol-777/src/pvp.rs:105+` arena decode arms 1/0x2e/0x22/… (no 0x26);
//!   `protocol-777/src/play.rs:243` `_ => return Err(ProtocolError::
//!   UnexpectedPacket)`.
//! - `lib.rs:4252-4274`: the `Err(error)` arm sends a disconnect packet ONLY
//!   for `InvalidMovement`/`IllegalChatCharacters`; `UnexpectedPacket` →
//!   `reason = None` → `return Err(malformed(error))` (`lib.rs:83`) → bare
//!   connection close, NO `ClientboundDisconnect` (the no-reason close path,
//!   same class as PLY-01/CFG-03/SBI-01).
//! - No CB pong (0x3f) encoder exists in `protocol-777` (grep: only the
//!   STATUS-phase `pong()` at `lib.rs:232`).
//!
//! Dedup (read-only, suite-wide grep for ping/pong/0x26/0x3f):
//! - `protocol/state_transitions.rs:82-121`
//!   `ping_request_echoes_exact_i64_payload_in_pong_response` — the basic
//!   burst echo (three CONSECUTIVE payloads 0x0123…, -987654321, 0). Recorded
//!   overlap; NOT re-sliced. Recorded FAILED in
//!   `docs/vanilla-likeness/test-status/runs/*.tsv` (known-red baseline).
//!   This slice adds strictly different rows: INTERLEAVED ordering with
//!   i64-extreme payloads, and echo durability across a BOUNDED IDLE WINDOW
//!   with world ticks in between.
//! - `protocol/handshake.rs:87-129` — STATUS-phase ping/pong
//!   (`ServerStatusPacketListenerImpl:44-46`): different connection state and
//!   listener; not a duplicate.
//! - `world/edge_session_keepalive.rs` — SB `keep_alive` 0x1c reply contracts
//!   (D4 keepalive asymmetry area); not a duplicate.
//!
//! Skipped optional row (author's call, with evidence): the scout's suggested
//! "no CB ping emitted during a bounded window" negative is FORBIDDEN here —
//! `ClientboundPingPacket` (CB 0x3e) has ZERO server construction/send sites
//! anywhere in `unz/net/minecraft/server/` (grep), so "no 0x3e arrives" would
//! be an empty-event exclusion (AUTHORING §6; the book-chat DELETE-CHAT
//! precedent in areas/protocol.md declined the identical shape). The
//! keepalive-side asymmetry itself is already covered by
//! `world/edge_session_keepalive.rs`.
//!
//! Uncovered branches (declared, not asserted): generic decode faults on 0x26
//! (truncated body → `IdDispatchCodec` DecoderException → `genericReason`
//! disconnect; trailing bytes → `PacketDecoder` reason) — the id-agnostic
//! fault BRANCH is already pinned live for 0x05 (`packet_gamemode.rs`) and
//! 0x14/0x35 (`packet_sb_ignore_paths.rs`); re-pinning per-id adds only a
//! different reason-string constant, no distinct behavior (AUTHORING §3
//! anti-padding). Pong recipient is the sender by construction
//! (`connection.send`, single connection) — no multi-recipient surface.
//! Client-side ping RTT usage is client-only (no `net/minecraft/client` in
//! `unz/`) and not assertable.
//!
//! Status: every test is NEWLY AUTHORED and AWAITING INDEPENDENT VALIDATION.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Raw SB `ping_request` frame: `[VarInt 0x26][8-byte big-endian long]`.
/// `ServerboundPingRequestPacket.java:10,18,22` (exact `readLong` body);
/// `FriendlyByteBuf.java:1047,1175` (big-endian long); VarInt 0x26 is a
/// single byte (< 0x80, `network/VarInt.java`).
fn sb_ping_raw(v: i64) -> Vec<u8> {
    let mut frame = Vec::with_capacity(9);
    frame.push(vanilla::play_sb::PING_REQUEST as u8);
    frame.extend_from_slice(&v.to_be_bytes());
    frame
}

/// Clientbound `pong_response` (0x3f) payloads in arrival order. Local codec
/// per AUTHORING §4: `ClientboundPongResponsePacket.java:13,17` — exactly one
/// big-endian i64 after the id, no trailing bytes allowed.
fn pongs(events: &[Event]) -> Vec<i64> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::Other { id, .. } if *id == vanilla::play_cb::PONG_RESPONSE => {
                let mut r = Rd::new(&e.raw);
                let v = r.i64().expect(
                    "ClientboundPongResponsePacket i64 (readLong, FriendlyByteBuf.java:1047)",
                );
                r.finish()
                    .expect("no trailing bytes on PongResponse (Packet.codec exact body)");
                Some(v)
            }
            _ => None,
        })
        .collect()
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePingRequest:2075-2077` sends
///   `ClientboundPongResponsePacket(packet.getTime())` UNCONDITIONALLY (no
///   thread/state/world gate), in per-connection send order.
/// PATH: SB raw `[0x26][long]` interleaved with SB `move_status` 0x21 frames
///   → play dispatch → handlePingRequest → CB `[0x3f][same long]` ×3.
/// EXPECT: pongs arrive in EXACTLY the sent order with the EXACT i64 values
///   [i64::MIN, i64::MAX, -1] (sign-bit extremes round-trip `writeLong`/
///   `readLong` verbatim), connection healthy afterwards.
/// WHY: echo identity — `getTime()` returns the stored long unchanged
///   (`ServerboundPingRequestPacket.java:11,34`), `writeLong` re-emits it
///   byte-exact; interleaved frames prove the pong stream is not disturbed
///   by other SB ids sharing the connection.
/// DETECTS: SmolMC's no-arm close (first ping kills the stream → empty pong
///   list), wrong id, dropped/reordered pongs, sign-truncated or transformed
///   payloads, a state-gated handler that ignores pings mid-stream.
/// LIMITS: `move_status` frames are stream fillers (vanilla StatusOnly move
///   emits no CB packet); the exact pong list IS the positive evidence.
///   Distinct from the recorded `state_transitions.rs` burst echo (consecutive
///   pings, non-extreme payloads).
async fn scenario_ping_interleaved_with_status_moves(b: &Backend) {
    let c = b.join("SbPingInterleave").await;
    b.freeze().await;
    let m = c.mark();
    c.send(sb_ping_raw(i64::MIN));
    c.send(out::move_status(true));
    c.send(sb_ping_raw(i64::MAX));
    c.send(out::move_status(true));
    c.send(sb_ping_raw(-1));
    b.tick(2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let got = pongs(&ev);
    assert_eq!(
        got,
        vec![i64::MIN, i64::MAX, -1],
        "vanilla handlePingRequest echoes each 0x26 payload verbatim as a \
         0x3f pong in send order, interleaved frames must not disturb it:\n\
         got {got:?}\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePingRequest:2075-2077` is
///   stateless and unconditional — it answers identically at any point in the
///   play session (no tick/state prerequisite).
/// PATH: join → bounded idle windows (`tick_bulk` 10/50/50) with one raw
///   `[0x26][long]` frame per window → CB `[0x3f][same long]` each time.
/// EXPECT: pongs [0x1111_2222_3333_4444, -0x5555_6666_7777_8888, 12345] in
///   exact order across the ~112-tick window (< the 300-tick keepalive
///   threshold, `ServerCommonPacketListenerImpl.keepConnectionAlive:123-127`),
///   connection healthy at the end.
/// WHY: echo identity per frame (same codec trace as the interleaved row);
///   the window separates the three sends by world ticks, so an
///   implementation that only pongs immediately post-join (or once) fails.
/// DETECTS: SmolMC's no-arm close (first ping), first-ping-only or
///   state-gated pong implementations, pong drift across ticks.
/// LIMITS: window kept under the keepalive threshold deliberately — the D4
///   keepalive asymmetry is owned by `world/edge_session_keepalive.rs`; no CB
///   0x3e assertion here (zero unz server send sites → empty-event exclusion,
///   AUTHORING §6).
async fn scenario_ping_echoes_across_bounded_window(b: &Backend) {
    let c = b.join("SbPingWindow").await;
    b.freeze().await;
    let m = c.mark();
    let payloads = [0x1111_2222_3333_4444_i64, -0x5555_6666_7777_8888, 12345];
    b.tick_bulk(10).await;
    c.send(sb_ping_raw(payloads[0]));
    b.tick_bulk(50).await;
    c.send(sb_ping_raw(payloads[1]));
    b.tick_bulk(50).await;
    c.send(sb_ping_raw(payloads[2]));
    b.tick(2).await;
    b.quiet().await;
    let ev = c.events_since(m);
    let got = pongs(&ev);
    assert_eq!(
        got,
        payloads.to_vec(),
        "vanilla handlePingRequest is stateless: every 0x26 at any point in \
         the window must echo as a 0x3f pong:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

// Paired `smolmc` (normal suite) and `stock` (`#[ignore]`, live vanilla 26.3
// via the play raw-client idiom: raw bytes through `Client::send`, per
// `packet_sb_ignore_paths.rs`). The class contract diverges (SmolMC silent-
// closes on the first 0x26), so the smolmc twins are expected RED defect
// reports and the stock twins are the vanilla-side witnesses.

macro_rules! sb_ping_pair {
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

sb_ping_pair!(
    ping_interleaved_with_status_moves_keeps_exact_pong_order_smolmc,
    ping_interleaved_with_status_moves_keeps_exact_pong_order_stock,
    scenario_ping_interleaved_with_status_moves
);
sb_ping_pair!(
    ping_echoes_across_bounded_idle_window_smolmc,
    ping_echoes_across_bounded_idle_window_stock,
    scenario_ping_echoes_across_bounded_window
);
