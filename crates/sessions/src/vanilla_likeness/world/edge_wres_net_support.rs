//! Support for the `world::edge_wres_net_*` slice (World residual pass:
//! loaded-client gating, server-side view/simulation distance, server
//! resource pack). Status: awaiting independent validation.
//!
//! Nothing here computes an expected value; expectations live in the
//! scenario modules and come from `unz/net/minecraft/**`.
//!
//! # Exact player ticks on stock
//!
//! The client-loaded timer (`ServerGamePacketListenerImpl
//! .clientLoadedTimeoutTimer`, 60) counts PLAYER ticks (`ServerPlayer.tick`
//! → `tickClientLoadTimeout`), which stock runs in real time even under
//! `tick freeze`. The gating scenarios therefore run a stock server that is
//! NOT frozen, at [`DRIVER_TPS`], and drive it with the console boundary
//! method of `combat/pvp_support.rs` (copied, as `edge_move_support` and
//! `edge_dims_support` do, because that module is private to `combat`):
//! - client packets are queued in `PacketProcessor` and handled at the start
//!   of the next tick (`MinecraftServer` → `packetProcessor
//!   .processQueuedPackets()` before `tickServer`), so before that tick's
//!   player tick;
//! - queued console input runs at the end of a tick
//!   (`DedicatedServer.tickConnection` → `handleConsoleInputs`), so the
//!   reply to `time query gametime` marks a tick boundary and carries that
//!   tick's game time (`ServerLevel.tickTime` advances it once per tick
//!   while the game runs normally).
//!
//! Packets sent right after a boundary reply are therefore handled before
//! the next player tick. The driver panics with `INFRA:` when two replies
//! arrive less than half a period apart (a catch-up tick) or when packets
//! are sent later than 80% of a period after a reply. On SmolMC the same
//! calls map to the virtual clock.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Text};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::stock::parse_game_time;
use crate::vanilla_likeness::harness::{AutoReply, Client, ClientState, Event, fmt_events};

/// Tick rate of the stock server while the driver runs (`/tick rate`). At
/// 4 TPS the 60-tick load timeout is 15 s of wall-clock time.
pub(super) const DRIVER_TPS: u32 = 4;
const HALF_PERIOD: std::time::Duration = std::time::Duration::from_millis(500 / DRIVER_TPS as u64);
const SEND_DEADLINE: std::time::Duration =
    std::time::Duration::from_millis(800 / DRIVER_TPS as u64);

thread_local! {
    static LAST_BOUNDARY: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

/// One stock tick boundary; returns the game time of the tick that just
/// ended.
async fn boundary(s: &crate::vanilla_likeness::harness::stock::Stock) -> u64 {
    let line = s.run("time query gametime", "The game time is ").await;
    let now = std::time::Instant::now();
    if let Some(previous) = LAST_BOUNDARY.with(|c| c.replace(Some(now))) {
        let gap = now - previous;
        assert!(
            gap >= HALF_PERIOD,
            "INFRA: stock tick boundaries {gap:?} apart (catch-up tick); the exact-tick window is unreliable"
        );
    }
    parse_game_time(&line).unwrap_or_else(|| panic!("unparsable game time line: {line}"))
}

/// Starts the driver: stock runs normally (not frozen) at [`DRIVER_TPS`].
pub(super) async fn begin(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run(
                &format!("tick rate {DRIVER_TPS}"),
                "Set the target tick rate to ",
            )
            .await;
            s.run("tick unfreeze", "The game is running normally").await;
            boundary(s).await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Ends the driver (20 TPS again).
pub(super) async fn end(b: &Backend) {
    if let Backend::Stock(s) = b {
        LAST_BOUNDARY.with(|c| c.set(None));
        s.run("tick rate 20", "Set the target tick rate to ").await;
    }
}

/// Re-aligns to a tick boundary after console fixtures (whose replies end
/// at arbitrary points of the window).
pub(super) async fn align(b: &Backend) {
    if let Backend::Stock(s) = b {
        LAST_BOUNDARY.with(|c| c.set(None));
        boundary(s).await;
    }
}

/// Exactly `n` ticks.
pub(super) async fn ticks(b: &Backend, n: u64) {
    match b {
        Backend::Stock(s) => {
            for _ in 0..n {
                boundary(s).await;
            }
        }
        Backend::SmolMc(s) => s.tick(n).await,
    }
}

/// Stock only: boundaries until the reply carries game time `target`
/// (`INFRA:` if the server is already past it).
pub(super) async fn stock_until_game_time(b: &Backend, target: u64) {
    let Backend::Stock(s) = b else {
        panic!("test design: stock_until_game_time on SmolMC")
    };
    for _ in 0..400 {
        let g = boundary(s).await;
        if g == target {
            return;
        }
        assert!(
            g < target,
            "INFRA: stock game time {g} already past the target {target} (setup too slow for the driver)"
        );
    }
    panic!("ENV: stock game time never reached {target}");
}

/// Sends packets so they are handled before the next player tick.
pub(super) async fn send(b: &Backend, c: &Client, packets: Vec<Vec<u8>>) {
    if b.is_stock()
        && let Some(last) = LAST_BOUNDARY.with(|x| x.get())
    {
        let late = last.elapsed();
        assert!(
            late < SEND_DEADLINE,
            "INFRA: packets sent {late:?} after the tick boundary; the exact-tick window is unreliable"
        );
    }
    c.send_all(packets);
    if let Backend::SmolMc(s) = b {
        s.settle().await;
    }
}

/// Lets the packets of the last driven tick arrive.
pub(super) async fn settle(b: &Backend) {
    match b {
        Backend::Stock(_) => tokio::time::sleep(std::time::Duration::from_millis(150)).await,
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Bounded wait on client state that does not drive ticks on stock (40
/// polls of 100 ms) and ticks the virtual clock on SmolMC (40 ticks).
pub(super) async fn wait_state(
    b: &Backend,
    c: &Client,
    what: &str,
    pred: impl Fn(&ClientState) -> bool,
) {
    for _ in 0..40 {
        if pred(&c.st()) {
            return;
        }
        match b {
            Backend::Stock(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
            Backend::SmolMc(s) => s.tick(1).await,
        }
    }
    let ev = c.events_since(0);
    panic!(
        "`{what}` not reached; last events:\n{}",
        fmt_events(&ev[ev.len().saturating_sub(20)..])
    );
}

/// `AutoReply` that withholds `ServerboundPlayerLoadedPacket`.
pub(super) fn unloaded() -> AutoReply {
    AutoReply {
        player_loaded: false,
        ..AutoReply::default()
    }
}

/// Puts `count` x `item` in hotbar slot 0 (menu slot 36): SmolMC
/// `fixture_inventory`, stock console `give` (empty inventory at join).
pub(super) async fn hold(b: &Backend, c: &Client, name: &str, item: &str, count: i32) {
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(c, &[(36, item, count)]).await,
        Backend::Stock(s) => s.give(name, &format!("minecraft:{item}"), count).await,
    }
}

/// Switches `c` to spectator: SmolMC `fixture_game_mode(3)`, stock console
/// `gamemode spectator`.
pub(super) async fn spectator(b: &Backend, c: &Client, name: &str) {
    match b {
        Backend::SmolMc(s) => s.fixture_game_mode(c, 3).await,
        Backend::Stock(s) => s.gamemode("spectator", name).await,
    }
}

/// Sequences of every `ClientboundBlockChangedAckPacket` in `ev`.
pub(super) fn acks(ev: &[Event]) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::BlockChangedAck { sequence } => Some(sequence),
            _ => None,
        })
        .collect()
}

/// Own shared flags (`Entity.DATA_SHARED_FLAGS_ID`, index 0) from the
/// client's own SetEntityData; 0 when never sent (the defined default).
pub(super) fn self_flags(c: &Client) -> i8 {
    match c.st().self_meta.get(&0) {
        Some(MetaValue::Byte(v)) => *v,
        None => 0,
        other => panic!("unexpected own shared flags {other:?}"),
    }
}

/// Own pose (`Entity.DATA_POSE`, index 6); STANDING (0) when never sent.
pub(super) fn self_pose(c: &Client) -> i32 {
    match c.st().self_meta.get(&6) {
        Some(MetaValue::Pose(p)) => *p,
        None => 0,
        other => panic!("unexpected own pose {other:?}"),
    }
}

/// First `ClientboundSetTimePacket` game time in `ev` (the join full sync,
/// `PlayerList.sendLevelInfo` → `ServerClockManager.createFullSyncPacket`).
pub(super) fn first_game_time(ev: &[Event]) -> Option<u64> {
    ev.iter().find_map(|e| match e.pkt {
        Cb::SetTime { game_time, .. } => Some(game_time as u64),
        _ => None,
    })
}

/// VarInt payloads of every packet `id` in `ev`
/// (`ClientboundSetChunkCacheRadiusPacket` / `ClientboundSetSimulation
/// DistancePacket`: one VarInt each).
pub(super) fn varints(ev: &[Event], id: i32) -> Vec<i32> {
    ev.iter()
        .filter(|e| e.id == id)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let v = r.varint().expect("varint payload");
            r.finish().expect("no trailing bytes");
            v
        })
        .collect()
}

/// `ClientboundResourcePackPushPacket.STREAM_CODEC` (packet id included):
/// UUID, STRING_UTF8 url, `stringUtf8(40)` hash, BOOL required, optional
/// trusted component prompt.
#[derive(Debug, PartialEq)]
pub(super) struct Push {
    pub id: [u8; 16],
    pub url: String,
    pub hash: String,
    pub required: bool,
    pub prompt: Option<Text>,
}

pub(super) fn decode_push(raw: &[u8]) -> Push {
    let mut r = Rd::new(raw);
    let _packet_id = r.varint().unwrap();
    let p = Push {
        id: r.uuid().unwrap(),
        url: r.string().unwrap(),
        hash: r.string().unwrap(),
        required: r.bool().unwrap(),
        prompt: r.optional(|r| r.text()).unwrap(),
    };
    r.finish().expect("ResourcePackPush trailing bytes");
    p
}

/// Parses `8-4-4-4-12` hex into UUID bytes (`UUID.fromString`).
pub(super) fn uuid_bytes(s: &str) -> [u8; 16] {
    let hex: String = s.chars().filter(|c| *c != '-').collect();
    assert_eq!(hex.len(), 32, "uuid {s}");
    let mut out = [0u8; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap();
    }
    out
}

#[test]
fn edge_wres_net_support_self_check() {
    assert_eq!(
        uuid_bytes("00010203-0405-0607-0809-0a0b0c0d0e0f"),
        [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]
    );
    // id 0x09, uuid, "u", "h", true, present string tag "p" (network NBT:
    // tag type 8 then u16 length + bytes).
    let mut raw = vec![0x09];
    raw.extend_from_slice(&[7; 16]);
    raw.extend_from_slice(&[1, b'u', 1, b'h', 1, 1, 8, 0, 1, b'p']);
    let p = decode_push(&raw);
    assert_eq!(
        (p.id, p.url.as_str(), p.hash.as_str(), p.required),
        ([7; 16], "u", "h", true)
    );
    assert_eq!(p.prompt.map(|t| t.plain()), Some("p".to_string()));
}
