//! Shared helpers for the `world::edge_wres_misc_*` slice (World residual
//! pass, fork 5: large clientbound packets, `/place`, the `raids` rule,
//! natural rain bounds and the sleeping sky-light boundary). Status:
//! awaiting independent validation.
//!
//! Nothing here computes an expected value; the helpers configure the stock
//! client, write fixture files and decode packets the harness leaves untyped.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, Event};
use crate::vanilla_likeness::vanilla;
use std::path::PathBuf;

/// Stock options for scenarios whose server sends one packet above the
/// network crate's 256 KiB client frame limit (harness opt-in
/// `StockOptions::client_inbound_limit`, see
/// `docs/vanilla-likeness/areas/world-edge_wres-harness.patch`): vanilla's
/// own client limit, `network/CompressionDecoder.java`
/// `MAXIMUM_UNCOMPRESSED_LENGTH` = 8388608. It changes nothing on the
/// server and is not a SmolMC server option.
pub(super) fn wide() -> StockOptions {
    StockOptions::default().client_inbound_limit(8_388_608)
}

/// Entry count of a `ClientboundRecipeBookAddPacket` or
/// `ClientboundRecipeBookRemovePacket` body (both start with the VarInt
/// size of their list: `Entry.STREAM_CODEC.apply(ByteBufCodecs.list())`,
/// `RecipeDisplayId.STREAM_CODEC.apply(ByteBufCodecs.list())`).
pub(super) fn list_len(raw: &[u8]) -> i32 {
    Rd::new(raw).varint().expect("list size VarInt")
}

/// Sum of the list sizes of every packet `id` in `ev`, and how many there were.
pub(super) fn list_total(ev: &[Event], id: i32) -> (i32, usize) {
    let lens: Vec<i32> = ev
        .iter()
        .filter(|e| e.id == id)
        .map(|e| list_len(&e.raw))
        .collect();
    (lens.iter().sum(), lens.len())
}

/// Every BossEvent in `ev`: (uuid, operation, name key, progress, color,
/// overlay, flags). `ClientboundBossEventPacket`: ADD = 0, REMOVE = 1.
pub(super) type Boss = (
    [u8; 16],
    i32,
    Option<String>,
    Option<f32>,
    Option<i32>,
    Option<i32>,
    Option<u8>,
);

pub(super) fn boss_events(ev: &[Event]) -> Vec<Boss> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::BossEvent {
                id,
                op,
                name,
                progress,
                color,
                overlay,
                flags,
            } => Some((
                *id,
                *op,
                name.as_ref()
                    .and_then(|t| t.translate_key().map(str::to_string)),
                *progress,
                *color,
                *overlay,
                *flags,
            )),
            _ => None,
        })
        .collect()
}

/// `ClientboundEntityEventPacket` events of `entity` in `ev`.
pub(super) fn entity_events(ev: &[Event], entity: i32) -> Vec<i8> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id, event } if id == entity => Some(event),
            _ => None,
        })
        .collect()
}

/// First AddEntity of `kind` in `ev`.
pub(super) fn added(ev: &[Event], kind: &str) -> Option<i32> {
    let want = vanilla::entity_type(kind);
    ev.iter().find_map(|e| match e.pkt {
        Cb::AddEntity { id, kind: k, .. } if k == want => Some(id),
        _ => None,
    })
}

/// Mob effect ids removed (`ClientboundRemoveMobEffectPacket`) from `entity`.
pub(super) fn removed_effects(ev: &[Event], entity: i32) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::RemoveMobEffect { id, effect } if id == entity => Some(effect),
            _ => None,
        })
        .collect()
}

/// Mob effect ids added or updated (`ClientboundUpdateMobEffectPacket`) on
/// `entity`.
pub(super) fn updated_effects(ev: &[Event], entity: i32) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect { id, effect, .. } if id == entity => Some(effect),
            _ => None,
        })
        .collect()
}

/// `<work>/world` of the stock server behind `b`. SmolMC has no world
/// directory the harness can write fixture files into: MISSING
/// FUNCTIONALITY.
pub(super) fn stock_world_dir(b: &Backend) -> PathBuf {
    match b {
        Backend::SmolMc(_) => panic!(
            "MISSING FUNCTIONALITY: no world directory for structure-template fixtures \
             (vanilla LevelResource.GENERATED_DIR)"
        ),
        Backend::Stock(s) => s.work_dir().join("world"),
    }
}

/// Writes `nbt` (an uncompressed named root compound) gzip-compressed to
/// `world/generated/<ns>/structure/<path>.nbt`, which
/// `StructureTemplateManager` reads first (`DirectoryTemplateSource` on
/// `LevelResource.GENERATED_DIR` with `WORLD_STRUCTURE_LISTER` =
/// `FileToIdConverter("structure", ".nbt")`; `NbtIo.readCompressed`).
/// Fixture only (stock).
pub(super) fn write_generated_template(b: &Backend, ns: &str, path: &str, nbt: &[u8]) {
    use std::io::Write as _;
    let file = stock_world_dir(b)
        .join("generated")
        .join(ns)
        .join("structure")
        .join(format!("{path}.nbt"));
    std::fs::create_dir_all(file.parent().unwrap())
        .unwrap_or_else(|e| panic!("ENV: mkdir {}: {e}", file.display()));
    let mut z = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(nbt).unwrap();
    std::fs::write(&file, z.finish().unwrap())
        .unwrap_or_else(|e| panic!("ENV: write {}: {e}", file.display()));
}

/// A structure-template root compound (`StructureTemplate.save` layout:
/// `size` list of 3 ints, `blocks`, `palette`, `entities` lists,
/// `DataVersion` int) with the given size and NO blocks, palette entries or
/// entities. `DataVersion` 5023 is the value the 26.3 templates in
/// `unz/data/minecraft/structure/*.nbt` carry, so no data fix runs.
pub(super) fn empty_template_nbt(size: [i32; 3]) -> Vec<u8> {
    let mut o = vec![10u8, 0, 0]; // TAG_Compound, empty root name
    let name = |o: &mut Vec<u8>, t: u8, n: &str| {
        o.push(t);
        o.extend_from_slice(&(n.len() as u16).to_be_bytes());
        o.extend_from_slice(n.as_bytes());
    };
    name(&mut o, 9, "size");
    o.push(3);
    o.extend_from_slice(&3i32.to_be_bytes());
    for v in size {
        o.extend_from_slice(&v.to_be_bytes());
    }
    for list in ["blocks", "palette", "entities"] {
        name(&mut o, 9, list);
        o.push(10);
        o.extend_from_slice(&0i32.to_be_bytes());
    }
    name(&mut o, 3, "DataVersion");
    o.extend_from_slice(&5023i32.to_be_bytes());
    o.push(0);
    o
}

/// Block state of `c`'s view at `p`.
pub(super) fn block_at(c: &Client, p: [i32; 3]) -> Option<i32> {
    c.st().block(p)
}

#[test]
fn edge_wres_misc_support_self_check() {
    let n = empty_template_nbt([1, 1, 1]);
    assert_eq!(
        &n[..3],
        &[10, 0, 0],
        "named root compound with an empty name"
    );
    let mut unnamed = vec![10u8];
    unnamed.extend_from_slice(&n[3..]);
    let mut r = Rd::new(&unnamed);
    let root = r.nbt().unwrap();
    r.finish().unwrap();
    let list_len = |k: &str| match root.get(k) {
        Some(crate::vanilla_likeness::harness::codec::Nbt::List(v)) => v.len(),
        other => panic!("{k}: {other:?}"),
    };
    assert_eq!(list_len("size"), 3);
    assert_eq!(list_len("blocks"), 0);
    assert_eq!(list_len("palette"), 0);
    assert_eq!(list_len("entities"), 0);
    assert_eq!(
        root.get("DataVersion"),
        Some(&crate::vanilla_likeness::harness::codec::Nbt::Int(5023))
    );
    let mut w = crate::vanilla_likeness::harness::codec::Wr(Vec::new());
    w.varint(300).varint(1);
    assert_eq!(list_len_raw(&w.0), 300);
}

#[cfg(test)]
fn list_len_raw(raw: &[u8]) -> i32 {
    list_len(raw)
}
