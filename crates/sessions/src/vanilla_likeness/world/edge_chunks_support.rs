//! Shared helpers for the `edge_chunks_*` World slice (Awaiting validation).
//!
//! Chunk streaming, chunk and light encoding, and entity tracking. Every
//! expected value is derived from `unz/net/minecraft/**` (cited at each
//! helper). The helpers here only decode wire data, model the vanilla
//! formulas bit-faithfully, and drive both backends; they never consult
//! SmolMC to choose an expectation.
//!
//! # Backends
//! Scenarios take a [`Backend`] so one body runs against SmolMC (virtual
//! clock) and against stock vanilla 26.3. Each file uses [`dual!`] once.
//!
//! # Exact ticks on stock
//! `ChunkMap.tick` (entity tracking, `ServerEntity.sendChanges`) and
//! `ChunkHolder.broadcastChanges` run on every server tick whether or not the
//! level is frozen (`server/level/ServerChunkCache.java` `tick`: `chunkMap.tick()`
//! and `broadcastChangedChunks` are not gated by `runsNormally`), and
//! `PlayerChunkSender.sendNextChunks` runs in `MinecraftServer.tickChildren`
//! ("send chunks") every tick. `tick freeze` therefore cannot bound them. For
//! per-tick assertions on stock this module carries the same console-boundary
//! driver as `combat/pvp_support.rs` (whose items are `pub(super)` to
//! `combat` and so cannot be imported here): `tick rate 4`, one
//! `time query gametime` reply per server tick, `INFRA:` on catch-up ticks.

use std::collections::BTreeSet;

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Generates, for every row, a SmolMC test and a stock witness with the same
/// name in a nested `stock` module. Use once per file.
macro_rules! dual {
    ($($name:ident: $scenario:ident($($arg:expr),* $(,)?);)*) => {
        $(
            #[tokio::test(start_paused = true)]
            async fn $name() {
                let b = Backend::smolmc(Spec::survival()).await;
                $scenario(&b, $($arg),*).await;
            }
        )*
        mod stock {
            use super::*;
            $(
                #[tokio::test]
                #[ignore = "requires stock vanilla 26.3"]
                async fn $name() {
                    let b = Backend::stock("smolmc-flat").await;
                    $scenario(&b, $($arg),*).await;
                }
            )*
        }
    };
}
pub(super) use dual;

// ---------------------------------------------------------------------------
// View distance and chunk tracking geometry
// ---------------------------------------------------------------------------

/// `Cb::Login` view and simulation distance (`PlayerList.placeNewPlayer`:
/// `getViewDistance()`, `getSimulationDistance()`).
pub(super) fn login_distances(c: &Client) -> (i32, i32) {
    c.st()
        .events
        .iter()
        .find_map(|e| match e.pkt {
            Cb::Login { view, sim, .. } => Some((view, sim)),
            _ => None,
        })
        .expect("Play Login received")
}

/// Server view distance as `ChunkMap.setServerViewDistance` stores it
/// (`Mth.clamp(newViewDistance, 2, 32)`), from the advertised Login value.
pub(super) fn server_view_distance(c: &Client) -> i32 {
    login_distances(c).0.clamp(2, 32)
}

/// The view distance the harness client requests in configuration
/// (`harness::configure_client`: ClientInformation viewDistance = 8).
pub(super) const HARNESS_REQUESTED_VIEW: i32 = 8;

/// `ChunkMap.getPlayerViewDistance`: `Mth.clamp(requested, 2, serverViewDistance)`.
pub(super) fn player_view_distance(requested: i32, server_view: i32) -> i32 {
    requested.clamp(2, server_view)
}

/// `ChunkTrackingView.isWithinDistance(cx, cz, vd, x, z, includeNeighbors = true)`:
/// buffer 2, `max(0, |d| - 2)^2` summed, strictly below `vd^2`.
pub(super) fn within(center: (i32, i32), vd: i32, x: i32, z: i32) -> bool {
    let dx = i64::from(((x - center.0).abs() - 2).max(0));
    let dz = i64::from(((z - center.1).abs() - 2).max(0));
    dx * dx + dz * dz < i64::from(vd) * i64::from(vd)
}

/// `ChunkTrackingView.Positioned.forEach`: x from `cx - vd - 1` to
/// `cx + vd + 1` (outer), z likewise (inner), filtered by `contains`.
pub(super) fn view_list(center: (i32, i32), vd: i32) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for x in center.0 - vd - 1..=center.0 + vd + 1 {
        for z in center.1 - vd - 1..=center.1 + vd + 1 {
            if within(center, vd, x, z) {
                out.push((x, z));
            }
        }
    }
    out
}

pub(super) fn view_set(center: (i32, i32), vd: i32) -> BTreeSet<(i32, i32)> {
    view_list(center, vd).into_iter().collect()
}

/// `ChunkTrackingView.difference(from, to, onEnter, onLeave)` for two
/// positioned views whose squares intersect: the union bounding box is
/// walked x-major, z-minor. Returns (entered, left) in that order.
pub(super) fn view_difference(
    from: ((i32, i32), i32),
    to: ((i32, i32), i32),
) -> (Vec<(i32, i32)>, Vec<(i32, i32)>) {
    let (fc, fv) = from;
    let (tc, tv) = to;
    let (fminx, fmaxx, fminz, fmaxz) = (fc.0 - fv - 1, fc.0 + fv + 1, fc.1 - fv - 1, fc.1 + fv + 1);
    let (tminx, tmaxx, tminz, tmaxz) = (tc.0 - tv - 1, tc.0 + tv + 1, tc.1 - tv - 1, tc.1 + tv + 1);
    let intersects = fminx <= tmaxx && fmaxx >= tminx && fminz <= tmaxz && fmaxz >= tminz;
    let (mut entered, mut left) = (Vec::new(), Vec::new());
    if from == to {
        return (entered, left);
    }
    if intersects {
        for x in fminx.min(tminx)..=fmaxx.max(tmaxx) {
            for z in fminz.min(tminz)..=fmaxz.max(tmaxz) {
                let saw = within(fc, fv, x, z);
                let sees = within(tc, tv, x, z);
                if saw != sees {
                    if sees {
                        entered.push((x, z));
                    } else {
                        left.push((x, z));
                    }
                }
            }
        }
    } else {
        left = view_list(fc, fv);
        entered = view_list(tc, tv);
    }
    (entered, left)
}

/// `SectionPos.blockToSectionCoord(Mth.floor(v))`.
pub(super) fn chunk_of(v: f64) -> i32 {
    (v.floor() as i32) >> 4
}

/// Serverbound Play `ServerboundClientInformationPacket` (`ClientInformation
/// .STREAM_CODEC`): language, viewDistance (byte), chatVisibility, colors,
/// model customisation, main hand, text filtering, allow listing, particle
/// status. Same field values as `harness::configure_client` except the view.
pub(super) fn client_information(view: i8) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::play_sb::CLIENT_INFORMATION);
    w.string("en_us")
        .u8(view as u8)
        .varint(0)
        .bool(true)
        .u8(0x7f)
        .varint(1)
        .bool(false)
        .bool(true)
        .varint(0);
    w.finish()
}

// ---------------------------------------------------------------------------
// Event filters
// ---------------------------------------------------------------------------

pub(super) fn centers(ev: &[Event]) -> Vec<(i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::ChunkCacheCenter { x, z } => Some((x, z)),
            _ => None,
        })
        .collect()
}

pub(super) fn forgets(ev: &[Event]) -> Vec<(i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::ForgetChunk { x, z } => Some((x, z)),
            _ => None,
        })
        .collect()
}

pub(super) fn chunks_sent(ev: &[Event]) -> Vec<(i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Chunk { x, z, .. } => Some((x, z)),
            _ => None,
        })
        .collect()
}

/// Completed chunk batches: (tick of Finished, chunk positions, Finished size).
pub(super) fn batches(ev: &[Event]) -> Vec<(u64, Vec<(i32, i32)>, i32)> {
    let mut out = Vec::new();
    let mut open: Option<Vec<(i32, i32)>> = None;
    for e in ev {
        match e.pkt {
            Cb::ChunkBatchStart => {
                assert!(
                    open.replace(Vec::new()).is_none(),
                    "nested ChunkBatchStart:\n{}",
                    fmt_events(ev)
                );
            }
            Cb::Chunk { x, z, .. } => {
                if let Some(o) = open.as_mut() {
                    o.push((x, z));
                }
            }
            Cb::ChunkBatchFinished { size } => {
                let chunks = open.take().unwrap_or_else(|| {
                    panic!("ChunkBatchFinished without Start:\n{}", fmt_events(ev))
                });
                out.push((e.tick, chunks, size));
            }
            _ => {}
        }
    }
    out
}

pub(super) fn count_id(ev: &[Event], id: i32) -> usize {
    ev.iter().filter(|e| e.id == id).count()
}

// ---------------------------------------------------------------------------
// PlayerChunkSender model (server/network/PlayerChunkSender.java)
// ---------------------------------------------------------------------------

/// Bit-faithful port of `PlayerChunkSender`'s quota arithmetic (all `float`).
#[derive(Clone, Copy, Debug)]
pub(super) struct SenderModel {
    pub desired: f32,
    pub quota: f32,
    pub unack: i32,
    pub max_unack: i32,
}
impl SenderModel {
    /// `onChunkBatchReceivedByClient(desiredChunksPerTick)`.
    pub fn ack(&mut self, rate: f32) {
        self.unack = (self.unack - 1).max(0);
        self.desired = if rate.is_nan() {
            0.01
        } else {
            rate.clamp(0.01, 64.0)
        };
        if self.unack == 0 {
            self.quota = 1.0;
        }
        self.max_unack = 10;
    }
    /// One `sendNextChunks` with `pending` chunks waiting; returns the batch
    /// size sent (0 = nothing sent).
    pub fn tick(&mut self, pending: usize) -> usize {
        if self.unack >= self.max_unack {
            return 0;
        }
        let max_batch = 1.0f32.max(self.desired);
        self.quota = (self.quota + self.desired).min(max_batch);
        if self.quota < 1.0 || pending == 0 {
            return 0;
        }
        // collectChunksToSend: Mth.floor(batchQuota) nearest pending chunks.
        let n = (self.quota.floor() as usize).min(pending);
        self.unack += 1;
        self.quota -= n as f32;
        n
    }
    /// Batch sizes over `ticks` server ticks without acknowledgements.
    pub fn run(mut self, mut pending: usize, ticks: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for _ in 0..ticks {
            let n = self.tick(pending);
            pending -= n;
            out.push(n);
        }
        out
    }
}

// ---------------------------------------------------------------------------
// Movement helpers
// ---------------------------------------------------------------------------

/// Reports a position (`ServerboundMovePlayerPacket.Pos`) plus
/// `ServerboundClientTickEndPacket`, as one client tick does.
pub(super) fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

pub(super) fn send_move_rot(c: &Client, pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) {
    {
        let mut st = c.st();
        st.position = Some(pos);
        st.rotation = (yaw, pitch);
    }
    c.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, on_ground),
        out::client_tick_end(),
    ]);
}

/// Lets time pass between client movement steps: one virtual tick on
/// SmolMC, one traffic-quiet window (several real ticks) on stock.
pub(super) async fn pace(b: &Backend) {
    match b {
        Backend::SmolMc(s) => s.tick(1).await,
        Backend::Stock(s) => s.quiet().await,
    }
}

/// Walks horizontally on the flat surface (y unchanged, on ground) in
/// straight steps of at most `step` blocks. `ServerGamePacketListenerImpl
/// .handlePlayerPositionChange` rejects a step only when
/// `movedDist - expectedDist > 100`, so steps up to 8 blocks pass.
pub(super) async fn walk(b: &Backend, c: &Client, to: [f64; 3], step: f64) {
    let from = c.position();
    let dist = ((to[0] - from[0]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
    let steps = (dist / step).ceil().max(1.0) as usize;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let p = if i == steps {
            to
        } else {
            [
                from[0] + (to[0] - from[0]) * t,
                to[1],
                from[2] + (to[2] - from[2]) * t,
            ]
        };
        send_move(c, p, true);
        pace(b).await;
    }
}

/// Runs a command needing operator permission: the console on stock, the
/// operator gate plus a real chat command on SmolMC (which panics with
/// `MISSING FUNCTIONALITY` until SmolMC grows an operator list).
pub(super) async fn op_command(b: &Backend, operator: &Client, cmd: &str, stock_line: &str) {
    match b {
        Backend::Stock(s) => {
            s.run(cmd, stock_line).await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(operator).await;
            let mark = operator.mark();
            operator.send(out::chat_command(cmd));
            s.settle().await;
            s.tick(2).await;
            let _ = mark;
        }
    }
}

/// Fills hotbar slots `(0..=8, item, count)` on a cleared inventory:
/// `fixture_inventory` on SmolMC; console `clear` + `item replace` on stock
/// (no `tick step`, so the stock server need not be frozen).
pub(super) async fn hotbar(b: &Backend, c: &Client, name: &str, slots: &[(usize, &str, i32)]) {
    match b {
        Backend::SmolMc(s) => {
            let mapped: Vec<(usize, &str, i32)> =
                slots.iter().map(|&(h, it, n)| (36 + h, it, n)).collect();
            s.fixture_inventory(c, &mapped).await;
        }
        Backend::Stock(s) => {
            s.clear(name).await;
            for &(h, it, n) in slots {
                s.run(
                    &format!("item replace entity {name} hotbar.{h} with minecraft:{it} {n}"),
                    "Replaced ",
                )
                .await;
            }
            s.quiet().await;
        }
    }
}

/// Sets creative mode (`/gamemode creative` on stock, `fixture_game_mode`).
pub(super) async fn creative(b: &Backend, c: &Client, name: &str) {
    match b {
        Backend::Stock(s) => s.gamemode("creative", name).await,
        Backend::SmolMc(s) => s.fixture_game_mode(c, 1).await,
    }
}

/// Bounded wait for a client-state predicate. SmolMC: `Server::until`
/// (virtual ticks). Stock: up to `max` quiet windows of real time, each at
/// least 150 ms (3 server ticks).
pub(super) async fn wait_for(
    b: &Backend,
    c: &Client,
    max: u64,
    what: &str,
    pred: impl Fn(&crate::vanilla_likeness::harness::ClientState) -> bool,
) {
    match b {
        Backend::SmolMc(s) => {
            s.until(c, max, what, pred).await;
        }
        Backend::Stock(s) => {
            for _ in 0..=max {
                s.quiet().await;
                if pred(&c.st()) {
                    return;
                }
            }
            let ev = c.events_since(c.mark().saturating_sub(40));
            panic!(
                "stock: condition `{what}` not reached within {max} quiet windows; last events:\n{}",
                fmt_events(&ev)
            );
        }
    }
}

/// Waits until `watcher` tracks entity `id` (an AddEntity arrived).
pub(super) async fn wait_tracked(b: &Backend, watcher: &Client, id: i32) {
    wait_for(b, watcher, 40, "entity paired", |st| {
        st.entities.contains_key(&id)
    })
    .await;
}

// ---------------------------------------------------------------------------
// Exact tick driver (stock) / virtual ticks (SmolMC)
// ---------------------------------------------------------------------------

pub(super) const DRIVER_TPS: u32 = 4;
const HALF_PERIOD: std::time::Duration = std::time::Duration::from_millis(500 / DRIVER_TPS as u64);
const SEND_DEADLINE: std::time::Duration =
    std::time::Duration::from_millis(800 / DRIVER_TPS as u64);

thread_local! {
    static LAST_BOUNDARY: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

async fn boundary(s: &crate::vanilla_likeness::harness::stock::Stock) {
    s.run("time query gametime", "The game time is ").await;
    let now = std::time::Instant::now();
    if let Some(prev) = LAST_BOUNDARY.with(|c| c.replace(Some(now))) {
        let gap = now - prev;
        assert!(
            gap >= HALF_PERIOD,
            "INFRA: stock tick boundaries {gap:?} apart (catch-up tick); the exact-tick window is unreliable"
        );
    }
}

/// Puts stock into driver mode (`tick rate 4`) aligned to a tick boundary.
pub(super) async fn begin_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run(
                &format!("tick rate {DRIVER_TPS}"),
                "Set the target tick rate to ",
            )
            .await;
            boundary(s).await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

pub(super) async fn end_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run("tick rate 20", "Set the target tick rate to ").await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Sends packets so that they are handled before the next server tick.
pub(super) async fn send_exact(b: &Backend, c: &Client, packets: Vec<Vec<u8>>) {
    if b.is_stock()
        && let Some(last) = LAST_BOUNDARY.with(|c| c.get())
    {
        let late = last.elapsed();
        assert!(
            late < SEND_DEADLINE,
            "INFRA: packets sent {late:?} after the tick boundary"
        );
    }
    c.send_all(packets);
    if let Backend::SmolMc(s) = b {
        s.settle().await;
    }
}

/// Lets exactly one server tick pass and waits for its packets.
pub(super) async fn tick_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            boundary(s).await;
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        Backend::SmolMc(s) => s.tick(1).await,
    }
}

/// Drives `n` exact ticks and returns, per client, the events of each tick
/// (index 0 = the first tick after the call).
pub(super) async fn drive(b: &Backend, clients: &[&Client], n: usize) -> Vec<Vec<Vec<Event>>> {
    let mut per: Vec<Vec<Vec<Event>>> = vec![Vec::new(); clients.len()];
    let mut marks: Vec<usize> = clients.iter().map(|c| c.mark()).collect();
    for _ in 0..n {
        tick_exact(b).await;
        for (i, c) in clients.iter().enumerate() {
            let now = c.mark();
            per[i].push(c.events_since(marks[i])[..now - marks[i]].to_vec());
            marks[i] = now;
        }
    }
    per
}

/// Formats per-tick events for failure messages.
pub(super) fn fmt_ticks(ticks: &[Vec<Event>]) -> String {
    ticks
        .iter()
        .enumerate()
        .filter(|(_, ev)| !ev.is_empty())
        .map(|(i, ev)| format!("-- driven tick {} --\n{}", i + 1, fmt_events(ev)))
        .collect::<Vec<_>>()
        .join("\n")
}

// ---------------------------------------------------------------------------
// Chunk packet decoding (ClientboundLevelChunkWithLightPacket)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub(super) enum PaletteKind {
    Single(u32),
    Indirect(Vec<u32>),
    Direct,
}

/// One `PalettedContainer.Data.write`: bits byte, palette, fixed long array.
#[derive(Clone, Debug)]
pub(super) struct Container {
    pub bits: u8,
    pub palette: PaletteKind,
    pub longs: usize,
    pub values: Vec<u32>,
}

#[derive(Clone, Debug)]
pub(super) struct SectionWire {
    pub non_empty: i16,
    pub fluid: i16,
    pub states: Container,
    pub biomes: Container,
}

#[derive(Clone, Debug, Default)]
pub(super) struct LightData {
    pub sky_mask: u64,
    pub block_mask: u64,
    pub empty_sky: u64,
    pub empty_block: u64,
    pub sky: Vec<Vec<u8>>,
    pub block: Vec<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub(super) struct BlockEntityInfo {
    pub packed_xz: u8,
    pub y: i16,
    pub kind: i32,
    pub has_tag: bool,
}

#[derive(Clone, Debug)]
pub(super) struct ChunkWire {
    pub x: i32,
    pub z: i32,
    pub heightmaps: Vec<(i32, Vec<i64>)>,
    pub sections: Vec<SectionWire>,
    pub block_entities: Vec<BlockEntityInfo>,
    pub light: LightData,
}

/// Reads one paletted container. Block states (`Strategy.createForBlockStates`)
/// accept 0 (single), 4..=8 (linear/hash-map, indirect) or >= 9 (global);
/// biomes (`createForBiomes`) accept 0, 1..=3 (indirect) or >= 4 (global).
/// Storage is `SimpleBitStorage`: `64 / bits` values per long, no spanning.
fn container(r: &mut Rd<'_>, biomes: bool) -> Container {
    let entries: usize = if biomes { 64 } else { 4096 };
    let bits = r.u8().unwrap();
    let palette = if bits == 0 {
        PaletteKind::Single(r.varint().unwrap() as u32)
    } else if (biomes && bits <= 3) || (!biomes && bits <= 8) {
        let n = r.varint().unwrap();
        PaletteKind::Indirect((0..n).map(|_| r.varint().unwrap() as u32).collect())
    } else {
        PaletteKind::Direct
    };
    // The client sizes storage from `getConfigurationForBitCount(bits)
    // .bitsInMemory()`: block bits 1..=4 all read as `FOUR_BITS_LINEAR`
    // (4-bit storage); `bits` keeps the byte the server actually wrote.
    let width = if !biomes && (1..=4).contains(&bits) {
        4
    } else {
        bits as usize
    };
    let longs = if bits == 0 {
        0
    } else {
        entries.div_ceil(64 / width)
    };
    let raw: Vec<u64> = (0..longs).map(|_| r.i64().unwrap() as u64).collect();
    let values = if bits == 0 {
        let PaletteKind::Single(v) = palette else {
            unreachable!()
        };
        vec![v; entries]
    } else {
        let per = 64 / width;
        let mask = (1u64 << width) - 1;
        (0..entries)
            .map(|i| {
                let v = ((raw[i / per] >> ((i % per) * width)) & mask) as u32;
                match &palette {
                    PaletteKind::Indirect(p) => p[v as usize],
                    _ => v,
                }
            })
            .collect()
    };
    Container {
        bits,
        palette,
        longs,
        values,
    }
}

fn bit_set(r: &mut Rd<'_>) -> u64 {
    // `ByteBufCodecs.BIT_SET`: `writeByteArray(BitSet.toByteArray())`
    // (VarInt length, little-endian bytes).
    let len = r.varint().unwrap() as usize;
    assert!(len <= 8, "light mask of {len} bytes");
    let mut b = [0u8; 8];
    b[..len].copy_from_slice(r.take(len).unwrap());
    u64::from_le_bytes(b)
}

fn layers(r: &mut Rd<'_>) -> Vec<Vec<u8>> {
    let n = r.varint().unwrap();
    (0..n)
        .map(|_| {
            let len = r.varint().unwrap();
            assert_eq!(len, 2048, "DataLayer byte array length");
            r.take(2048).unwrap().to_vec()
        })
        .collect()
}

/// `ClientboundLightUpdatePacketData.STREAM_CODEC`.
pub(super) fn light_data(r: &mut Rd<'_>) -> LightData {
    let sky_mask = bit_set(r);
    let block_mask = bit_set(r);
    let empty_sky = bit_set(r);
    let empty_block = bit_set(r);
    let sky = layers(r);
    let block = layers(r);
    LightData {
        sky_mask,
        block_mask,
        empty_sky,
        empty_block,
        sky,
        block,
    }
}

impl LightData {
    /// Light section index of block y: `sectionY - minLightSection`, where
    /// `LevelLightEngine.getMinLightSection` = min section - 1 (-5 overworld).
    pub fn index(y: i32) -> u32 {
        ((y.div_euclid(16)) - (vanilla::OVERWORLD_MIN_Y / 16 - 1)) as u32
    }
    fn value(mask: u64, data: &[Vec<u8>], p: [i32; 3]) -> Option<u8> {
        let bit = 1u64 << Self::index(p[1]);
        if mask & bit == 0 {
            return None;
        }
        let layer = &data[(mask & (bit - 1)).count_ones() as usize];
        // `DataLayer.getIndex`: y << 8 | z << 4 | x, low nibble first.
        let i =
            (p[1].rem_euclid(16) << 8 | p[2].rem_euclid(16) << 4 | p[0].rem_euclid(16)) as usize;
        Some((layer[i / 2] >> (4 * (i % 2))) & 15)
    }
    pub fn block_at(&self, p: [i32; 3]) -> Option<u8> {
        Self::value(self.block_mask, &self.block, p)
    }
    pub fn sky_at(&self, p: [i32; 3]) -> Option<u8> {
        Self::value(self.sky_mask, &self.sky, p)
    }
}

/// Decodes the raw payload of `ClientboundLevelChunkWithLightPacket`
/// (`x`, `z`, `ClientboundLevelChunkPacketData`, `ClientboundLightUpdatePacketData`)
/// for an overworld chunk.
pub(super) fn decode_chunk(raw: &[u8]) -> ChunkWire {
    let mut r = Rd::new(raw);
    let x = r.i32().unwrap();
    let z = r.i32().unwrap();
    let n = r.varint().unwrap();
    let heightmaps = (0..n)
        .map(|_| {
            let kind = r.varint().unwrap();
            let len = r.varint().unwrap();
            (kind, (0..len).map(|_| r.i64().unwrap()).collect())
        })
        .collect();
    let len = r.varint().unwrap() as usize;
    let mut d = Rd::new(r.take(len).unwrap());
    let sections = (0..vanilla::OVERWORLD_SECTIONS)
        .map(|_| SectionWire {
            non_empty: d.i16().unwrap(),
            fluid: d.i16().unwrap(),
            states: container(&mut d, false),
            biomes: container(&mut d, true),
        })
        .collect();
    d.finish().expect("section buffer fully consumed");
    let n = r.varint().unwrap();
    let block_entities = (0..n)
        .map(|_| {
            let packed_xz = r.u8().unwrap();
            let y = r.i16().unwrap();
            let kind = r.varint().unwrap();
            let tag = r.nbt().unwrap();
            BlockEntityInfo {
                packed_xz,
                y,
                kind,
                has_tag: tag != crate::vanilla_likeness::harness::codec::Nbt::End,
            }
        })
        .collect();
    let light = light_data(&mut r);
    r.finish().expect("chunk packet fully consumed");
    ChunkWire {
        x,
        z,
        heightmaps,
        sections,
        block_entities,
        light,
    }
}

/// The most recent chunk packet for (x, z) received by `c`.
pub(super) fn last_chunk(c: &Client, x: i32, z: i32) -> ChunkWire {
    let raw = c
        .st()
        .events
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Chunk { x: cx, z: cz, .. } if cx == x && cz == z => Some(e.raw.clone()),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no chunk ({x}, {z}) received"));
    decode_chunk(&raw)
}

/// Decodes `ClientboundLightUpdatePacket`: VarInt x, VarInt z, light data.
pub(super) fn light_updates(ev: &[Event]) -> Vec<(u64, i32, i32, LightData)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::LIGHT_UPDATE)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let x = r.varint().unwrap();
            let z = r.varint().unwrap();
            let d = light_data(&mut r);
            r.finish().expect("light update fully consumed");
            (e.tick, x, z, d)
        })
        .collect()
}

/// Block state at world position `p` as encoded in the chunk packet itself
/// (`Strategy.getIndex`: `(y << 4 | z) << 4 | x`).
pub(super) fn wire_state(w: &ChunkWire, p: [i32; 3]) -> u32 {
    let s = &w.sections[section_index(p[1])].states;
    s.values[(p[1].rem_euclid(16) << 8 | p[2].rem_euclid(16) << 4 | p[0].rem_euclid(16)) as usize]
}

/// Lets the initial chunk load finish (every batch acknowledged by the
/// harness client at 64 chunks/tick): 40 virtual ticks on SmolMC; on stock
/// until four consecutive quiet windows add no chunk (at most 60 windows).
pub(super) async fn settle_load(b: &Backend, c: &Client) {
    match b {
        Backend::SmolMc(s) => s.tick(40).await,
        Backend::Stock(s) => {
            let mut stable = 0;
            let mut last = c.st().chunks.len();
            for _ in 0..60 {
                s.quiet().await;
                let now = c.st().chunks.len();
                if now == last {
                    stable += 1;
                    if stable >= 4 {
                        return;
                    }
                } else {
                    stable = 0;
                    last = now;
                }
            }
        }
    }
}

/// Bounded wait that reports instead of panicking, so the caller's own
/// assertion carries the vanilla expectation.
pub(super) async fn wait_until(
    b: &Backend,
    c: &Client,
    max: u64,
    pred: impl Fn(&crate::vanilla_likeness::harness::ClientState) -> bool,
) -> bool {
    for _ in 0..=max {
        if pred(&c.st()) {
            return true;
        }
        pace(b).await;
    }
    false
}

/// Section index of block y (`LevelHeightAccessor.getSectionIndex`).
pub(super) fn section_index(y: i32) -> usize {
    ((y - vanilla::OVERWORLD_MIN_Y) / 16) as usize
}

/// `Heightmap` storage: `SimpleBitStorage(ceillog2(height + 1) = 9, 256)`,
/// 7 values per long; index `x + z * 16`; value = first free y - minY.
pub(super) fn heightmap_value(longs: &[i64], x: usize, z: usize) -> u32 {
    let i = x + z * 16;
    ((longs[i / 7] as u64 >> ((i % 7) * 9)) & 0x1ff) as u32
}

/// Registry index of `minecraft:<name>` in `minecraft:block_entity_type`.
pub(super) fn block_entity_type(name: &str) -> i32 {
    crate::vanilla_likeness::generated::ids::BLOCK_ENTITY_TYPES
        .iter()
        .position(|e| *e == name)
        .unwrap_or_else(|| panic!("no block entity type {name}")) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Anchors for the geometry and quota arithmetic above.
    #[test]
    fn edge_chunks_support_anchor_values() {
        // Stock witness (probe, 2026-12-08): 329 chunks at view distance 8.
        assert_eq!(view_set((0, 0), 8).len(), 329);
        // View distance 2: the whole 7x7 square (corner 1 + 1 < 4).
        assert_eq!(view_set((0, 0), 2).len(), 49);
        // Corner boundary at vd 8: (9, 5) inside (49 + 9 < 64), (9, 6) outside.
        assert!(within((0, 0), 8, 9, 5) && !within((0, 0), 8, 9, 6));
        // One-chunk shift: entered = left in size, x-major order.
        let (e, l) = view_difference(((0, 0), 2), ((1, 0), 2));
        assert_eq!(e.len(), 7);
        assert_eq!(l, (-3..=3).map(|z| (-3, z)).collect::<Vec<_>>());
        // Quota: rate 4.99 after an ack with nothing outstanding sends 4s.
        let mut m = SenderModel {
            desired: 9.0,
            quota: 0.0,
            unack: 0,
            max_unack: 1,
        };
        m.ack(4.99);
        assert_eq!(m.run(9, 3), vec![4, 4, 1]);
        let mut m = SenderModel {
            desired: 9.0,
            quota: 0.0,
            unack: 0,
            max_unack: 1,
        };
        m.ack(5.0);
        assert_eq!(m.run(12, 3), vec![5, 5, 2]);
        assert_eq!(LightData::index(-64), 1);
        assert_eq!(LightData::index(64), 9);
        assert_eq!(chunk_of(15.999), 0);
        assert_eq!(chunk_of(16.0), 1);
        assert_eq!(chunk_of(-0.25), -1);
    }
}
