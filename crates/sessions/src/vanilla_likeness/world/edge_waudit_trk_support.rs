//! Shared helpers for the `edge_waudit_trk_*` audit slice (chunk, biome and
//! entity-tracking leftovers of the World area). Awaiting validation.
//!
//! The scenario files use `edge_chunks_support::dual!` (SmolMC test plus an
//! ignored stock witness of the same name). This module only decodes wire
//! data the harness does not type and drives setup on both backends; every
//! expectation lives in the scenario files and is derived from
//! `unz/net/minecraft/**`.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

use super::edge_cmds_support::{op, wait_events};

// ---------------------------------------------------------------------------
// Paletted containers (`world/level/chunk/PalettedContainer.java` `Data.write`)
// ---------------------------------------------------------------------------

/// One decoded biome container: the bits byte (`storage.getBits()`), the
/// palette (`None` for the global palette, which writes nothing:
/// `GlobalPalette.write` is empty), the long count and the 64 values (global
/// registry ids).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BiomeContainer {
    pub bits: u8,
    pub palette: Option<Vec<u32>>,
    pub longs: usize,
    pub values: Vec<u32>,
}

/// Reads one biome container (`Strategy.createForBiomes`: 4 x 4 x 4 = 64
/// entries; bits 0 single value, 1..=3 linear palette, otherwise global).
/// `SimpleBitStorage`: `64 / bits` values per long, never spanning longs.
pub(super) fn read_biomes(r: &mut Rd<'_>) -> BiomeContainer {
    let bits = r.u8().unwrap();
    if bits == 0 {
        let v = r.varint().unwrap() as u32;
        return BiomeContainer {
            bits,
            palette: Some(vec![v]),
            longs: 0,
            values: vec![v; 64],
        };
    }
    let palette = if bits <= 3 {
        let n = r.varint().unwrap();
        Some(
            (0..n)
                .map(|_| r.varint().unwrap() as u32)
                .collect::<Vec<_>>(),
        )
    } else {
        None
    };
    let width = bits as usize;
    let per = 64 / width;
    let longs = 64usize.div_ceil(per);
    let raw: Vec<u64> = (0..longs).map(|_| r.i64().unwrap() as u64).collect();
    let mask = (1u64 << width) - 1;
    let values = (0..64)
        .map(|i| {
            let v = ((raw[i / per] >> ((i % per) * width)) & mask) as u32;
            match &palette {
                Some(p) => p[v as usize],
                None => v,
            }
        })
        .collect();
    BiomeContainer {
        bits,
        palette,
        longs,
        values,
    }
}

/// `Strategy.getIndex` for biomes: `(y << 2 | z) << 2 | x` (quart coordinates
/// local to the section).
pub(super) fn quart_index(x: usize, y: usize, z: usize) -> usize {
    (y << 2 | z) << 2 | x
}

/// `ClientboundChunksBiomesPacket.STREAM_CODEC`: a list of
/// `ChunkBiomeData(ChunkPos pos, byte[] buffer)`; `ChunkPos.STREAM_CODEC` is
/// `FriendlyByteBuf.readChunkPos` = one long `ChunkPos.pack` (x in the low 32
/// bits, z in the high 32 bits); the buffer is
/// `ByteBufCodecs.byteArray(2 MiB)` (VarInt length + bytes) holding every
/// section's biome container in order (`extractChunkData`).
pub(super) fn chunks_biomes(e: &Event) -> Vec<((i32, i32), Vec<BiomeContainer>)> {
    let mut r = Rd::new(&e.raw);
    let n = r.varint().unwrap();
    let out = (0..n)
        .map(|_| {
            let packed = r.i64().unwrap();
            let x = packed as i32;
            let z = (packed >> 32) as i32;
            let len = r.varint().unwrap() as usize;
            let mut d = Rd::new(r.take(len).unwrap());
            let sections = (0..vanilla::OVERWORLD_SECTIONS)
                .map(|_| read_biomes(&mut d))
                .collect();
            d.finish()
                .expect("biome buffer fully consumed (`Didn't fill biome buffer`)");
            ((x, z), sections)
        })
        .collect();
    r.finish().expect("ChunksBiomes fully consumed");
    out
}

/// All `ClientboundChunksBiomesPacket`s in `ev`, decoded.
pub(super) fn all_chunks_biomes(ev: &[Event]) -> Vec<Vec<((i32, i32), Vec<BiomeContainer>)>> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::CHUNKS_BIOMES)
        .map(chunks_biomes)
        .collect()
}

/// Biome containers of every section of the most recent chunk packet for
/// (x, z) received by `c` (`ClientboundLevelChunkPacketData`: per section
/// non-empty count, fluid count, block states, biomes).
pub(super) fn chunk_biomes(c: &Client, x: i32, z: i32) -> Vec<BiomeContainer> {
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
    let wire = super::edge_chunks_support::decode_chunk(&raw);
    // Re-read the section buffer for the biome containers with this module's
    // reader (the chunks decoder keeps only decoded values for biomes).
    let mut r = Rd::new(&raw);
    r.i32().unwrap();
    r.i32().unwrap();
    let n = r.varint().unwrap();
    for _ in 0..n {
        r.varint().unwrap();
        let len = r.varint().unwrap();
        for _ in 0..len {
            r.i64().unwrap();
        }
    }
    let len = r.varint().unwrap() as usize;
    let mut d = Rd::new(r.take(len).unwrap());
    let mut out = Vec::new();
    for s in &wire.sections {
        d.i16().unwrap();
        d.i16().unwrap();
        skip_states(&mut d, s.states.bits, s.states.longs);
        out.push(read_biomes(&mut d));
    }
    d.finish().expect("section buffer fully consumed");
    out
}

fn skip_states(d: &mut Rd<'_>, bits: u8, longs: usize) {
    assert_eq!(d.u8().unwrap(), bits);
    if bits == 0 {
        d.varint().unwrap();
    } else if bits <= 8 {
        let n = d.varint().unwrap();
        for _ in 0..n {
            d.varint().unwrap();
        }
    }
    for _ in 0..longs {
        d.i64().unwrap();
    }
}

// ---------------------------------------------------------------------------
// Setup on both backends
// ---------------------------------------------------------------------------

/// Joins `name` and makes it an operator (stock: console `op`, waiting for
/// EntityEvent 28 + Commands; SmolMC: `grant_operator`, MISSING FUNCTIONALITY).
pub(super) async fn op_player(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    op(b, &c).await;
    c
}

/// Console setup command on stock (waits for `expect` in the console log);
/// on SmolMC the harness console (MISSING FUNCTIONALITY until SmolMC has one).
pub(super) async fn setup(b: &Backend, cmd: &str, expect: &str) {
    match b {
        Backend::Stock(s) => {
            s.run(cmd, expect).await;
        }
        Backend::SmolMc(s) => s.console(cmd).await,
    }
    b.quiet().await;
}

/// `{:?}` keeps the decimal point so stock never centres the coordinate.
pub(super) fn coord(v: f64) -> String {
    format!("{v:?}")
}

/// Summons through the console (`/summon kind x y z nbt`) and returns the id
/// of the first matching AddEntity `observer` receives (bounded wait).
pub(super) async fn summon(
    b: &Backend,
    observer: &Client,
    kind: &str,
    pos: [f64; 3],
    nbt: &str,
) -> i32 {
    let want = vanilla::entity_type(kind);
    let mark = observer.mark();
    let cmd = format!(
        "summon minecraft:{kind} {} {} {} {nbt}",
        coord(pos[0]),
        coord(pos[1]),
        coord(pos[2])
    );
    setup(b, cmd.trim_end(), "Summoned new ").await;
    let ev = wait_events(b, observer, mark, 20, &format!("AddEntity {kind}"), |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind: k, .. } if k == want))
    })
    .await;
    ev.iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
            _ => None,
        })
        .unwrap()
}

/// Bounded wait on events since `mark` (re-export of the command-slice wait
/// so scenario files need one import).
pub(super) async fn wait(
    b: &Backend,
    c: &Client,
    mark: usize,
    max: u64,
    what: &str,
    pred: impl Fn(&[Event]) -> bool,
) -> Vec<Event> {
    wait_events(b, c, mark, max, what, pred).await
}

/// `ServerboundMovePlayerPacket.Pos` + `ClientTickEnd` at the current
/// position: makes the server run `ChunkMap.move` for this player
/// (`ServerGamePacketListenerImpl.handlePlayerPositionChange`).
pub(super) fn nudge(c: &Client) {
    let p = c.position();
    super::edge_chunks_support::send_move(c, p, true);
}

/// Formats events for failure messages, dropping chunk/light/latency noise.
pub(super) fn quiet(ev: &[Event]) -> String {
    let kept: Vec<Event> = ev
        .iter()
        .filter(|e| {
            !matches!(
                e.pkt,
                Cb::Chunk { .. }
                    | Cb::ChunkBatchStart
                    | Cb::ChunkBatchFinished { .. }
                    | Cb::KeepAlive { .. }
            ) && e.id != vanilla::play_cb::LIGHT_UPDATE
                && e.id != vanilla::play_cb::PLAYER_INFO_UPDATE
        })
        .cloned()
        .collect();
    fmt_events(&kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Anchors: quart index layout and the biome long counts derived from
    /// `SimpleBitStorage` (`(64 + 64/bits - 1) / (64/bits)`).
    #[test]
    fn edge_waudit_trk_support_anchor_values() {
        assert_eq!(quart_index(1, 0, 0), 1);
        assert_eq!(quart_index(0, 0, 1), 4);
        assert_eq!(quart_index(0, 1, 0), 16);
        for (bits, longs) in [(1usize, 1usize), (2, 2), (3, 4), (7, 8)] {
            assert_eq!(64usize.div_ceil(64 / bits), longs, "{bits} bits");
        }
        // A 1-bit container: bits, palette [3, 5], one long with bit 0 set.
        let mut buf = vec![1u8, 2, 3, 5];
        buf.extend_from_slice(&1i64.to_be_bytes());
        let c = read_biomes(&mut Rd::new(&buf));
        assert_eq!((c.bits, c.longs, c.values[0], c.values[1]), (1, 1, 5, 3));
    }
}
