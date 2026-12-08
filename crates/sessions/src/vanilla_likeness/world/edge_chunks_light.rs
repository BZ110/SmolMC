//! Light: which chunks receive `ClientboundLightUpdatePacket`, the 15-block
//! reach of a level-15 source, and sky light under leaves and slabs
//! (Awaiting validation).

use std::collections::BTreeSet;

use super::edge_chunks_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};

async fn settle(b: &Backend, n: usize) {
    for _ in 0..n {
        pace(b).await;
    }
}

/// Chunks of `view` whose eight neighbours are all in `view`
/// (`ChunkMap.isChunkOnTrackedBorder` is false for them).
fn interior(view: &BTreeSet<(i32, i32)>) -> BTreeSet<(i32, i32)> {
    view.iter()
        .copied()
        .filter(|&(x, z)| (-1..=1).all(|dx| (-1..=1).all(|dz| view.contains(&(x + dx, z + dz)))))
        .collect()
}

/// VANILLA: `server/level/ChunkHolder.java` `broadcastChanges` sends
///   `ClientboundLightUpdatePacket` only to `playerProvider.getPlayers(pos,
///   true)`, i.e. `ChunkMap.isChunkOnTrackedBorder`: the chunk is tracked and
///   at least one of its 8 neighbours is not. Interior chunks get no light
///   packets; the client relights them itself. Block changes still go to every
///   tracking player (`getPlayers(pos, false)`).
/// EXPECT: a torch at (4, 70, 4) (deep interior) produces a BlockUpdate but no
///   LightUpdate for any interior chunk; a torch in the border chunk
///   (vd + 1, 0) produces a LightUpdate for that chunk with block light 14 at
///   the torch, and every LightUpdate received is for a border chunk.
/// DETECTS: broadcasting light updates for every tracked chunk, or never
///   sending border updates.
/// LIMITS: the vanilla view set for the advertised server view distance is the
///   tracked set; which neighbouring border chunks also change is not asserted.
async fn light_updates_only_for_border_chunks(b: &Backend) {
    let a = b.join("A").await;
    settle_load(b, &a).await;
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, server_view_distance(&a));
    let view = view_set((0, 0), vd);
    let inner = interior(&view);
    let m = a.mark();
    b.set_block([4, 70, 4], "torch", &[]).await;
    settle(b, 6).await;
    let ev = a.events_since(m);
    assert!(
        ev.iter().any(|e| matches!(
            e.pkt,
            crate::vanilla_likeness::harness::packets::Cb::BlockUpdate {
                pos: [4, 70, 4],
                ..
            }
        )),
        "interior torch BlockUpdate:\n{}",
        fmt_events(&ev)
    );
    let interior_light: Vec<(i32, i32)> = light_updates(&ev)
        .iter()
        .map(|(_, x, z, _)| (*x, *z))
        .filter(|p| inner.contains(p))
        .collect();
    assert!(
        interior_light.is_empty(),
        "LightUpdate for interior chunks {interior_light:?}"
    );

    let border = (vd + 1, 0);
    let torch = [border.0 * 16 + 8, 70, 8];
    let m2 = a.mark();
    b.set_block(torch, "torch", &[]).await;
    wait_until(b, &a, 20, |st| {
        light_updates(&st.events[m2..])
            .iter()
            .any(|(_, x, z, _)| (*x, *z) == border)
    })
    .await;
    settle(b, 3).await;
    let ev = a.events_since(m2);
    let updates = light_updates(&ev);
    for (_, x, z, _) in &updates {
        assert!(
            view.contains(&(*x, *z)) && !inner.contains(&(*x, *z)),
            "LightUpdate for non-border chunk ({x}, {z})"
        );
    }
    let (_, _, _, data) = updates
        .iter()
        .find(|(_, x, z, _)| (*x, *z) == border)
        .unwrap_or_else(|| {
            panic!(
                "no LightUpdate for border chunk {border:?}:\n{}",
                fmt_events(&ev)
            )
        });
    assert_eq!(
        data.block_at(torch),
        Some(14),
        "border update block light at the torch"
    );
    assert_eq!(
        data.block_mask & data.empty_block,
        0,
        "populated and empty block masks disjoint"
    );
    a.assert_healthy();
}

/// VANILLA: `BlockLightEngine` / `LightEngine.propagateIncrease`: each step
///   into a non-occluding cell loses `getOpacity = max(1, lightDampening)` = 1
///   in air; glowstone emits 15 (`Blocks.GLOWSTONE` lightLevel 15).
/// EXPECT: along +x from glowstone at (2, 70, 8): distance 13 → 2, 14 → 1
///   (x = 16, chunk 1), 15 → 0; straight up: y = 84 → 1 and y = 85 → 0 across
///   the section boundary at y = 80.
/// DETECTS: light reaching 15 blocks, chunk/section-local clamping, off-by-one
///   attenuation.
async fn glowstone_reaches_fourteen_blocks(b: &Backend) {
    let a = b.join("A").await;
    b.set_block([2, 70, 8], "glowstone", &[]).await;
    settle(b, 4).await;
    let late = b.join("B").await;
    wait_for(b, &late, 40, "chunks (0,0) and (1,0)", |st| {
        st.chunks.contains_key(&(1, 0))
    })
    .await;
    let c0 = last_chunk(&late, 0, 0);
    let c1 = last_chunk(&late, 1, 0);
    assert_eq!(
        wire_state(&c0, [2, 70, 8]),
        crate::vanilla_likeness::vanilla::default_state("glowstone") as u32,
        "glowstone in the chunk packet"
    );
    let at = |p: [i32; 3]| {
        if p[0] >= 16 {
            c1.light.block_at(p)
        } else {
            c0.light.block_at(p)
        }
    };
    let got = [
        at([15, 70, 8]),
        at([16, 70, 8]),
        at([17, 70, 8]),
        at([2, 84, 8]),
        at([2, 85, 8]),
    ];
    assert_eq!(
        got,
        [Some(2), Some(1), Some(0), Some(1), Some(0)],
        "block light at d = 13/14/15 (+x) and 14/15 (+y)"
    );
    a.assert_healthy();
    late.assert_healthy();
}

/// Places a 5x5 roof centred on (8, 70, 8).
async fn roof(b: &Backend, block: &str, props: &[(&str, &str)]) {
    for x in 6..=10 {
        for z in 6..=10 {
            b.set_block([x, 70, z], block, props).await;
        }
    }
}

fn sky(c: &Client, p: [i32; 3]) -> Option<u8> {
    last_chunk(c, 0, 0).light.sky_at(p)
}

/// The roof must be part of the late joiner's chunk packet itself
/// (`ClientboundLevelChunkPacketData` serialises the live sections).
fn assert_roof_in_packet(c: &Client, block: &str, props: &[(&str, &str)]) {
    let w = last_chunk(c, 0, 0);
    let want = crate::vanilla_likeness::vanilla::state(block, props) as u32;
    assert_eq!(
        wire_state(&w, [8, 70, 8]),
        want,
        "roof block at (8, 70, 8) in the chunk packet"
    );
}

/// VANILLA: `LeavesBlock.getLightDampening` = 1, so
///   `ChunkSkyLightSources.isEdgeOccluded` stops the sky source column above
///   the leaves; `SkyLightEngine.propagateIncrease` then loses
///   `max(1, 1) = 1` per step (leaves have no occlusion shape:
///   `noOcclusion`). Open columns next to the roof are sources (15).
/// EXPECT: centre column under a 5x5 persistent oak-leaves roof at y = 70:
///   leaves cell 14, y = 69 → 13 (from above, beats 15 - 3 from the side),
///   y = 68 → 12; edge cell (6, 69, 8) → 14 (from the open side).
/// DETECTS: leaves treated as fully transparent (15) or opaque (12 at y = 69).
async fn sky_light_under_leaves_roof(b: &Backend) {
    let a = b.join("A").await;
    roof(b, "oak_leaves", &[("persistent", "true")]).await;
    settle(b, 4).await;
    let late = b.join("B").await;
    assert_roof_in_packet(&late, "oak_leaves", &[("persistent", "true")]);
    let got = [
        sky(&late, [8, 70, 8]),
        sky(&late, [8, 69, 8]),
        sky(&late, [8, 68, 8]),
        sky(&late, [6, 69, 8]),
    ];
    assert_eq!(
        got,
        [Some(14), Some(13), Some(12), Some(14)],
        "sky light: leaves cell, below 1, below 2, edge"
    );
    a.assert_healthy();
}

/// VANILLA: slabs have `lightDampening` 0 (`propagatesSkylightDown`: not a
///   full shape, no fluid) but `useShapeForLightOcclusion`;
///   `ChunkSkyLightSources.isEdgeOccluded` and `LightEngine.shapeOccludes` use
///   the face occlusion shapes. A bottom slab's UP face is empty and its DOWN
///   face full: its own cell stays a sky source (15) but nothing passes down.
///   A top slab's UP face is full (not a source; lit sideways through the
///   half side faces) and its DOWN face empty.
/// EXPECT: centre of a 5x5 roof at y = 70: bottom slabs → slab cell 15, cell
///   below 12; top slabs → slab cell 12, cell below 12.
/// DETECTS: slabs treated as full opaque blocks, or as air, for sky light.
async fn sky_light_under_slab_roof(b: &Backend, kind: &str, want: [u8; 2]) {
    let a = b.join("A").await;
    roof(b, "stone_slab", &[("type", kind), ("waterlogged", "false")]).await;
    settle(b, 4).await;
    let late = b.join("B").await;
    assert_roof_in_packet(
        &late,
        "stone_slab",
        &[("type", kind), ("waterlogged", "false")],
    );
    let got = [sky(&late, [8, 70, 8]), sky(&late, [8, 69, 8])];
    assert_eq!(
        got,
        [Some(want[0]), Some(want[1])],
        "{kind} slab roof: slab cell, cell below"
    );
    a.assert_healthy();
}

dual! {
    light_update_packets_go_only_to_border_chunks: light_updates_only_for_border_chunks();
    glowstone_light_is_1_at_14_blocks_and_0_at_15: glowstone_reaches_fourteen_blocks();
    leaves_roof_attenuates_sky_light_by_one_per_block: sky_light_under_leaves_roof();
    bottom_slab_roof_cell_is_sky_source_but_blocks_below: sky_light_under_slab_roof("bottom", [15, 12]);
    top_slab_roof_cell_lit_from_side_and_passes_down: sky_light_under_slab_roof("top", [12, 12]);
}
