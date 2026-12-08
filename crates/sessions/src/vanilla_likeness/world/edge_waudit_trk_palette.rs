//! Block-state palettes at the hash-map / global boundary (256 vs 257
//! entries) in `ClientboundLevelChunkWithLightPacket` — audit slice
//! `edge_waudit` (Awaiting validation).

use super::edge_chunks_support::{
    PaletteKind, dual, last_chunk, section_index, wait_for, wire_state,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Spec};
use crate::vanilla_likeness::vanilla;

const COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];
const WOODS: [&str; 9] = [
    "oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak",
];
const FUNGI: [&str; 2] = ["crimson", "warped"];

/// 256 distinct, neighbour-independent, non-ticking block states: 64 single
/// state colour blocks, 64 glazed terracotta facings, 108 wood axes and the
/// first 20 nether stem axes (every name and property checked against the
/// datagen state table by `vanilla::state`).
fn states() -> Vec<(String, Vec<(&'static str, &'static str)>)> {
    let mut v: Vec<(String, Vec<(&str, &str)>)> = Vec::new();
    for suffix in ["wool", "concrete", "terracotta", "stained_glass"] {
        for c in COLORS {
            v.push((format!("{c}_{suffix}"), vec![]));
        }
    }
    for c in COLORS {
        for f in ["north", "south", "west", "east"] {
            v.push((format!("{c}_glazed_terracotta"), vec![("facing", f)]));
        }
    }
    let axes = ["x", "y", "z"];
    for w in WOODS {
        for kind in [
            format!("{w}_log"),
            format!("stripped_{w}_log"),
            format!("{w}_wood"),
            format!("stripped_{w}_wood"),
        ] {
            for a in axes {
                v.push((kind.clone(), vec![("axis", a)]));
            }
        }
    }
    for f in FUNGI {
        for kind in [
            format!("{f}_stem"),
            format!("stripped_{f}_stem"),
            format!("{f}_hyphae"),
            format!("stripped_{f}_hyphae"),
        ] {
            for a in axes {
                v.push((kind.clone(), vec![("axis", a)]));
            }
        }
    }
    v.truncate(256);
    v
}

fn pos(n: usize) -> [i32; 3] {
    [
        16 + 2 * (n % 8) as i32,
        80 + 2 * (n / 64) as i32,
        16 + 2 * ((n / 8) % 8) as i32,
    ]
}

fn id(s: &(String, Vec<(&str, &str)>)) -> u32 {
    vanilla::state(&s.0, &s.1) as u32
}

async fn late(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    wait_for(b, &c, 40, "chunk (1, 1) received", |st| {
        st.chunks.contains_key(&(1, 1))
    })
    .await;
    c
}

/// `Mth.ceillog2(Block.BLOCK_STATE_REGISTRY.size())` for the datagen state
/// count (35723 → 16): `Strategy.globalPaletteBitsInMemory`.
fn global_bits() -> u8 {
    let n = vanilla::BLOCK_STATE_COUNT;
    (32 - (n - 1).leading_zeros()) as u8
}

/// VANILLA: `world/level/chunk/Strategy.java` `createForBlockStates`: 5..=8
///   bits `HashMapPalette`, any other width above 4 `Configuration.Global
///   (globalPaletteBitsInMemory = ceillog2(BLOCK_STATE_REGISTRY.size()),
///   bits)`; `HashMapPalette.idFor` asks `onResize(bits + 1)` once its 2^bits
///   entries are used; `Data.write` writes `storage.getBits()` (16 in memory
///   for 35723 states), `GlobalPalette.write` writes nothing, then the fixed
///   long array (`SimpleBitStorage`: 4096 / (64 / bits) longs).
/// PATH: 255 distinct states in section 9 (y 80..95) of chunk (1, 1), a late
///   joiner, one more state, a second late joiner.
/// EXPECT: air + 255 states = 256 entries → bits 8, indirect palette of exactly
///   those 256 ids, 512 longs; 257 entries → bits 16, no palette, 1024 longs,
///   each placed position decoding to its global state id and air elsewhere.
/// DETECTS: a 9-bit or 15-bit global width, global palettes one entry early
///   or late, palettes recomputed on send, wrong long counts.
/// LIMITS: states are placed 2 blocks apart so no placement updates another.
async fn hashmap_to_global_at_257_entries(b: &Backend) {
    let a = b.join("A").await;
    let all = states();
    for (n, s) in all.iter().enumerate().take(255) {
        b.set_block(pos(n), &s.0, &s.1).await;
    }
    b.quiet().await;
    let first = late(b, "B1").await;
    let w = last_chunk(&first, 1, 1);
    let sec = &w.sections[section_index(80)].states;
    let mut got = match &sec.palette {
        PaletteKind::Indirect(p) => p.clone(),
        other => panic!(
            "256 entries: expected an indirect palette, got {other:?} with {} bits",
            sec.bits
        ),
    };
    got.sort();
    let mut want: Vec<u32> = std::iter::once(0)
        .chain(all.iter().take(255).map(id))
        .collect();
    want.sort();
    assert_eq!(
        (sec.bits, sec.longs, got),
        (8, 512, want),
        "256 entries: (bits, longs, sorted palette)"
    );
    b.set_block(pos(255), &all[255].0, &all[255].1).await;
    b.quiet().await;
    let second = late(b, "B2").await;
    let w = last_chunk(&second, 1, 1);
    let sec = &w.sections[section_index(80)].states;
    assert_eq!(
        (sec.bits, &sec.palette, sec.longs),
        (global_bits(), &PaletteKind::Direct, 1024),
        "257 entries: (bits, palette, longs)"
    );
    for (n, s) in all.iter().enumerate() {
        assert_eq!(
            wire_state(&w, pos(n)),
            id(s),
            "global value at {:?} ({})",
            pos(n),
            s.0
        );
    }
    assert_eq!(
        wire_state(&w, [17, 80, 16]),
        0,
        "air between the placed blocks"
    );
    a.assert_healthy();
    first.assert_healthy();
    second.assert_healthy();
}

dual! {
    block_palette_is_8_bit_hashmap_at_256_entries_and_global_16_bit_at_257: hashmap_to_global_at_257_entries();
}

#[test]
fn edge_waudit_trk_palette_states_are_distinct() {
    let ids: std::collections::BTreeSet<u32> = states().iter().map(id).collect();
    assert_eq!(ids.len(), 256);
    assert!(!ids.contains(&0));
    assert_eq!(global_bits(), 16);
    let p: std::collections::BTreeSet<[i32; 3]> = (0..256).map(pos).collect();
    assert_eq!(p.len(), 256);
}
