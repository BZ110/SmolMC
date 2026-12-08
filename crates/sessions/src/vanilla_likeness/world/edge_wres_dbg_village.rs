//! Debug values of village sections and structures
//! (`world::edge_wres_dbg_village`). Status: awaiting independent
//! validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `util/debug/TrackingDebugSynchronizer.java` `VillageSectionSynchronizer`
//!   128-184: on every POI add or removal (`LevelDebugSynchronizers
//!   .registerPoi` / `dropPoi` 214-233, from
//!   `ServerLevel.updatePOIOnBlockStateChange` 1570-1593) it sends, for the
//!   27 sections around the POI's section in the order offset z outer, x,
//!   y inner, a DebugBlockValue at `SectionPos.center()` (section origin +
//!   8 on each axis) with `Unit` if `ServerLevel.isVillage` else an empty
//!   update, to subscribed players tracking that chunk
//!   (`sendToPlayersTrackingChunk` 78-92).
//! - `ServerLevel.isVillage` 1600-1610 = `PoiManager.sectionsToVillage <=
//!   1`; `PoiManager.DistanceTracker` (269-303, `SectionTracker` 3D cube
//!   neighbours, cost 1 per step) is 0 in sections holding an OCCUPIED
//!   village POI (`isVillageCenter` 195-203: `PoiTypeTags.VILLAGE`,
//!   `Occupancy.IS_OCCUPIED`), so a section is a village iff its Chebyshev
//!   section distance to such a section is <= 1. A bed head is a `home`
//!   POI; a villager occupies it through `AcquirePoi` and broadcasts
//!   EntityEvent 14 (`Villager.onPoiAcquisitionEvent`), see
//!   `edge_wres_misc_raids` module docs.
//! - `world/level/chunk/LevelChunk.java` `registerDebugValues` 734-763: a
//!   chunk registers `structures` only if it holds structure starts; the
//!   value lists, per start, `DebugStructureInfo(start.getBoundingBox(),
//!   pieces)` with `isStart = (index == 0)`.
//!   `StructureStart.getBoundingBox` 74-83 =
//!   `structure.adjustBoundingBox(encapsulating box of all pieces)`, and
//!   `Structure.adjustBoundingBox` 86-88 inflates by 12 when
//!   `terrain_adaptation` is not NONE (villages: `beard_thin`,
//!   `data/minecraft/worldgen/structure/village_*.json`; strongholds:
//!   `bury`). `DebugStructureInfo`: BoundingBox (two BlockPos longs), list
//!   of (BoundingBox, bool).
//! - `FlatLevelGeneratorSettings.getDefault` 214-223 (profile
//!   `vanilla-flat`): structure sets strongholds and villages; the
//!   `smolmc-flat` profile has `structure_overrides: []`.
//!   `PlaceCommand.placeStructure` does not store a start in any chunk, so
//!   only generated structures are observable.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{R, Rd};
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::stock::StockOptions;

use super::edge_cmds_support::{args_of, expect_key, flat, idle, run_key, wait_events};
use super::edge_waudit_net_support::entity_events;
use super::edge_wres_dbg_support::*;
use super::edge_wres_support::dual_with;

/// The 27 expected village-section updates around `center` (section
/// coordinates), `village(section)` deciding Unit vs empty.
fn section_updates(
    center: [i32; 3],
    village: impl Fn([i32; 3]) -> bool,
) -> Vec<([i32; 3], i32, Option<Vec<u8>>)> {
    let mut out = Vec::new();
    for oz in -1..=1 {
        for ox in -1..=1 {
            for oy in -1..=1 {
                let s = [center[0] + ox, center[1] + oy, center[2] + oz];
                let pos = [s[0] * 16 + 8, s[1] * 16 + 8, s[2] * 16 + 8];
                out.push((pos, SUB_VILLAGE_SECTIONS, village(s).then(Vec::new)));
            }
        }
    }
    out
}

async fn section_values(
    b: &Backend,
    o: &crate::vanilla_likeness::harness::Client,
    cmd: &str,
) -> Vec<([i32; 3], i32, Option<Vec<u8>>)> {
    let m = o.mark();
    run_key(b, o, cmd, "commands.setblock.success").await;
    wait_events(
        b,
        o,
        m,
        20,
        &format!("27 village_sections values after /{cmd}"),
        |ev| block_values(ev).len() >= 27,
    )
    .await;
    idle(b, 5).await;
    block_values(&o.events_since(m))
}

/// VANILLA: module docs (`VillageSectionSynchronizer`, `isVillage`,
///   `PoiManager.DistanceTracker`).
/// EXPECT: the bed head at (3, 64, 4) (section (0, 4, 0)) is added while
///   unoccupied → 27 empty updates at the section centres around (0, 4, 0)
///   in z/x/y order. After a villager occupies it (EntityEvent 14), a bell
///   at (3, 64, 6) → the same 27 positions, all Unit. A lodestone at
///   (35, 64, 4) (section (2, 4, 0)) → 27 updates around (2, 4, 0): Unit for
///   the 9 sections with x = 1 (Chebyshev distance 1 to (0, 4, 0)), empty
///   for x = 2 and 3. The non-operator gets nothing.
/// DETECTS: missing village-section debug values, unoccupied POIs counted
///   as villages, wrong distance metric or radius, wrong section centre or
///   order, leaks to non-operators.
async fn village_section_values(b: &Backend) {
    let (o, p) = setup(b, "VsOp", "VsPeer", &[SUB_VILLAGE_SECTIONS]).await;
    let mp = p.mark();
    run_key(
        b,
        &o,
        "setblock 3 64 3 minecraft:white_bed[facing=south,part=foot]",
        "commands.setblock.success",
    )
    .await;
    idle(b, 3).await;
    let got = section_values(
        b,
        &o,
        "setblock 3 64 4 minecraft:white_bed[facing=south,part=head]",
    )
    .await;
    assert_eq!(
        got,
        section_updates([0, 4, 0], |_| false),
        "unoccupied bed head: no village"
    );
    let m = o.mark();
    run_key(
        b,
        &o,
        "summon minecraft:villager 5.5 64 4.5",
        "commands.summon.success",
    )
    .await;
    let ev = wait_events(b, &o, m, 20, "villager AddEntity", |ev| {
        added(ev, "villager").is_some()
    })
    .await;
    let villager = added(&ev, "villager").unwrap();
    wait_events(
        b,
        &o,
        m,
        600,
        "PRECONDITION: villager claims the bed (EntityEvent 14)",
        |ev| entity_events(ev, villager).contains(&14),
    )
    .await;
    idle(b, 3).await;
    let got = section_values(b, &o, "setblock 3 64 6 minecraft:bell").await;
    assert_eq!(
        got,
        section_updates([0, 4, 0], |_| true),
        "bell next to the occupied bed"
    );
    let got = section_values(b, &o, "setblock 35 64 4 minecraft:lodestone").await;
    assert_eq!(
        got,
        section_updates([2, 4, 0], |s| s[0] == 1),
        "lodestone two sections east of the village centre"
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

type BoxI = ([i32; 3], [i32; 3]);

fn read_box(r: &mut Rd) -> R<BoxI> {
    Ok((r.block_pos()?, r.block_pos()?))
}

/// `List<DebugStructureInfo>`: (structure box, [(piece box, isStart)]).
fn decode_structures(v: &[u8]) -> R<Vec<(BoxI, Vec<(BoxI, bool)>)>> {
    let mut r = Rd::new(v);
    let n = r.varint()?;
    let mut out = Vec::new();
    for _ in 0..n {
        let bx = read_box(&mut r)?;
        let m = r.varint()?;
        let mut pieces = Vec::new();
        for _ in 0..m {
            pieces.push((read_box(&mut r)?, r.bool()?));
        }
        out.push((bx, pieces));
    }
    r.finish()?;
    Ok(out)
}

/// VANILLA: module docs (`LevelChunk.registerDebugValues`,
///   `StructureStart.getBoundingBox`, `Structure.adjustBoundingBox`).
/// EXPECT: on the `vanilla-flat` world, after teleporting (creative) to the
///   chunk `locate structure minecraft:village_plains` reports, the
///   operator receives a DebugChunkValue(structures) for that chunk with a
///   non-empty list. Every structures value received is present and
///   non-empty, and every entry has a non-empty piece list whose first
///   piece is the start (`isStart` true) and no other piece is, and a
///   structure box equal to the box encapsulating all piece boxes inflated
///   by 12 on every side. The non-operator gets nothing.
/// DETECTS: missing structure debug values, wrong start flags, boxes not
///   adjusted for terrain adaptation, leaks to non-operators.
/// LIMITS: `locate` is a fixture (where to go); piece layouts are world
///   generation RNG, so only the per-seed invariants above are asserted.
///   Events are read from the join on: a start chunk already tracked from
///   the spawn gets its value when the subscription wakes the
///   synchronizers (`LevelDebugSynchronizers.wakeUp`, first poll), before
///   the teleport.
async fn structure_values(b: &Backend) {
    let (o, p) = setup(b, "StrOp", "StrPeer", &[SUB_STRUCTURES]).await;
    let mp = p.mark();
    expect_key(b, &o, "gamemode creative", "commands.gamemode.success.self").await;
    let t = expect_key(
        b,
        &o,
        "locate structure minecraft:village_plains",
        "commands.locate.structure.success",
    )
    .await;
    let coords = flat(&args_of(&t)[1]);
    let inner = coords
        .split("chat.coordinates[")
        .nth(1)
        .unwrap_or_else(|| panic!("locate coordinates {coords:?}"));
    let parts: Vec<&str> = inner.trim_end_matches(']').split(',').collect();
    let (x, z): (i32, i32) = (
        parts[0].trim().parse().unwrap(),
        parts[2].trim().parse().unwrap(),
    );
    let chunk = (x.div_euclid(16), z.div_euclid(16));
    let m = o.mark();
    run_key(
        b,
        &o,
        &format!("tp @s {} -60 {}", x + 8, z + 8),
        "commands.teleport.success.location.single",
    )
    .await;
    // Mark 0: if the start chunk was already tracked from the spawn, its
    // value arrived when the subscription woke the synchronizers.
    wait_events(
        b,
        &o,
        0,
        400,
        "structures value for the village start chunk",
        |ev| {
            chunk_values(ev)
                .iter()
                .any(|v| v.0 == chunk && v.1 == SUB_STRUCTURES)
        },
    )
    .await;
    idle(b, 10).await;
    let _ = m;
    let ev = o.events_since(0);
    for (pos, sub, v) in chunk_values(&ev) {
        assert_eq!(
            sub, SUB_STRUCTURES,
            "only structures values were subscribed"
        );
        let v = v.unwrap_or_else(|| panic!("chunk {pos:?}: structures value must be present"));
        let infos =
            decode_structures(&v).unwrap_or_else(|e| panic!("DebugStructureInfo {pos:?}: {e:?}"));
        assert!(!infos.is_empty(), "chunk {pos:?}: empty structures list");
        for (bx, pieces) in &infos {
            assert!(
                !pieces.is_empty(),
                "chunk {pos:?}: structure without pieces"
            );
            let starts: Vec<bool> = pieces.iter().map(|p| p.1).collect();
            assert!(
                starts[0] && starts[1..].iter().all(|s| !s),
                "chunk {pos:?}: isStart flags {starts:?}"
            );
            let mut lo = pieces[0].0.0;
            let mut hi = pieces[0].0.1;
            for ((a, c), _) in pieces {
                for i in 0..3 {
                    lo[i] = lo[i].min(a[i]);
                    hi[i] = hi[i].max(c[i]);
                }
            }
            let want = (
                [lo[0] - 12, lo[1] - 12, lo[2] - 12],
                [hi[0] + 12, hi[1] + 12, hi[2] + 12],
            );
            assert_eq!(
                *bx, want,
                "chunk {pos:?}: structure box vs pieces inflated by 12"
            );
        }
    }
    assert_peer_silent(&p, mp);
    // INFRA: naturally spawned villagers carry VILLAGER_DATA entity data,
    // which the shared harness cannot decode; that gap is recorded in
    // world-edge_wres.md and tolerated here only by its exact message.
    let (closed, errors) = {
        let st = o.st();
        (st.closed.clone(), st.decode_errors.clone())
    };
    assert!(closed.is_none(), "operator connection closed: {closed:?}");
    let other: Vec<_> = errors
        .iter()
        .filter(|e| !e.ends_with("harness has no codec for entity data VILLAGER_DATA"))
        .collect();
    assert!(other.is_empty(), "decode errors: {other:?}");
}

/// VANILLA: module docs (`structure_overrides: []` in `smolmc-flat`; a
///   chunk without starts never registers `structures`; `raids` is
///   registered by every chunk, `edge_waudit_net_debug`).
/// EXPECT: subscribed to structures and raids on the `smolmc-flat` world,
///   the operator receives the raids value for its chunk (0, 0) (the
///   positive control) and no structures value at all.
/// DETECTS: structures values for chunks without structure starts.
async fn no_structure_values_without_starts(b: &Backend) {
    let (o, _p) = setup(b, "NoStrOp", "NoStrPeer", &[]).await;
    let m = o.mark();
    o.send(super::edge_waudit_net_support::debug_subscriptions(&[
        SUB_STRUCTURES,
        SUB_RAIDS,
    ]));
    super::edge_waudit_net_support::sync(b, &o, m).await;
    wait_events(b, &o, m, 20, "raids value for chunk (0, 0)", |ev| {
        chunk_values(ev)
            .iter()
            .any(|v| v.0 == (0, 0) && v.1 == SUB_RAIDS)
    })
    .await;
    idle(b, 10).await;
    let ev = o.events_since(m);
    let structures: Vec<_> = chunk_values(&ev)
        .into_iter()
        .filter(|v| v.1 == SUB_STRUCTURES)
        .collect();
    assert!(
        structures.is_empty(),
        "structures values without starts: {structures:?}\n{}",
        fmt_events(&ev)
    );
    o.assert_healthy();
}

dual_with! {
    debug_village_sections_follow_occupied_village_poi_distance => village_section_values() [StockOptions::default()];
    debug_structures_values_for_a_generated_village => structure_values() [StockOptions::default()] in "vanilla-flat";
    debug_structures_none_without_structure_starts => no_structure_values_without_starts() [StockOptions::default()];
}
