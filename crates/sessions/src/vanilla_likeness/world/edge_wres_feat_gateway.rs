//! Exact searched exit of an End gateway created in the End (fixed
//! `level-seed`). Status: awaiting independent validation.
//!
//! `edge_waudit_env_gateway::end_creates_linked_exit` asserts only bounds
//! for the first trip, because the outer-island terrain around the search
//! target depends on the seed. Porting the End terrain generator
//! (`NoiseBasedChunkGenerator` with the `end` noise settings, the
//! `EndIslandDensityFunction` simplex noise, interpolation, surface rules,
//! end-city / chorus features) is not practical as a test anchor. Instead
//! this scenario fixes the seed (`level-seed=7213`, for reproducibility
//! only) AND clears every block of the 3 x 3 chunks the search can read with
//! `/fill ... air`, then builds two end-stone blocks. The derivation below
//! reads only those chunks, so the exit is exact for every seed.
//!
//! VANILLA (`world/level/block/entity/TheEndGatewayBlockEntity.java`):
//! - `getPortalPosition` (no exit, in the End): `findOrCreateValidTeleportPos
//!   (level, entry)`, `.above(10)`, `spawnGatewayPortal` there
//!   (`EndGatewayFeature.knownExit(entry, false)`), `setExitPosition(pos,
//!   false)`, then `findExitPosition(exit)` and `Vec3.atBottomCenterOf`.
//! - `findExitPortalXZPosTentative`: entry (100, 64, 0) → direction
//!   `normalize(100, 0, 0)` = (1, 0, 0), tentative (1024, 0, 0), chunk
//!   (64, 0). Loop 1 steps back 16 while the chunk is non-empty: chunk 64
//!   holds our end stone → (1008, 0, 0), chunk 63 (cleared, empty) stops it.
//!   Loop 2 steps forward while empty: chunk 63 empty → (1024, 0, 0), chunk
//!   64 non-empty stops it. `isChunkEmpty` = `getHighestFilledSectionIndex
//!   () == -1`.
//! - `findValidSpawnInChunk(chunk 64)`: x 1024..1039, z 0..15, y 30 ..
//!   highest section + 15; END_STONE with two non-full blocks above, closest
//!   to the origin by `distToCenterSqr(0, 0, 0)`: E (1030, 60, 3) beats F
//!   (1032, 61, 3).
//! - `findTallestBlock(E, 16, true)`: columns x -16..16, z -16..16 around E
//!   (centre included, bedrock allowed), outer loop x, inner z, each scanned
//!   from `maxY` down to above the best y so far: E's column (xd 0) gives
//!   y 60, then F's column (xd 2) gives y 61 → F. `.above(10)` = G (1032,
//!   71, 3).
//! - `world/level/levelgen/feature/EndGatewayFeature.java` `place(G)`:
//!   `end_gateway` at G; bedrock at G ± (0, 1, 0), G ± (0, 2, 0) and the
//!   plus shape (x or z equal to G's) at y 70 and 72; everything else in
//!   the 3 x 5 x 3 box air.
//! - `findExitPosition(G)` = `findTallestBlock(G + (0, 2, 0), 5,
//!   false).above()`: centre column skipped, bedrock skipped: E's column
//!   (xd -2) gives (1030, 60, 3) → (1030, 61, 3) → arrival (1030.5, 61.0,
//!   3.5), yaw / pitch 0, relatives DELTA ∪ ROTATION
//!   (`EndGatewayBlock.getPortalDestination`).
//! - Cleared region x 1008..1055, z -16..31 (chunks 63..65 × -1..1), y
//!   0..255 (`data/minecraft/dimension_type/the_end.json`: min_y 0, height
//!   256) covers every column `findTallestBlock(E, 16, ..)` reads (x
//!   1014..1046, z -13..19) and chunks 63 and 64. 48 × 256 × 48 = 589824
//!   blocks, so `max_block_modifications` (default 32768) is raised first.
use super::edge_waudit_env_support::{player_time, positions};
use super::edge_wres_feat_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
#[allow(unused_imports)]
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla;

const END: &str = "minecraft:the_end";
/// Bits of `Relative.union(DELTA, ROTATION)` (see `edge_waudit_env_gateway`).
const PORTAL_RELATIVES: i32 = (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6) | (1 << 7) | (1 << 8);

fn walk(c: &Client, pos: [f64; 3]) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
}

/// VANILLA: module docs.
/// EXPECT: walking into an exit-less `end_gateway` at (100, 64, 0) in the
///   End teleports the player to exactly (1030.5, 61.0, 3.5), yaw 0, pitch
///   0, relatives DELTA ∪ ROTATION; the client then sees `end_gateway` at
///   (1032, 71, 3), bedrock at (1032, 69 / 70 / 72 / 73, 3) and end stone
///   at (1030, 60, 3).
/// DETECTS: a wrong search direction or step, the wrong chunk spawn
///   candidate (not closest to the origin), `findTallestBlock` without the
///   centre column or bedrock rule, a gateway height other than +10, an
///   arrival on the gateway's own column.
async fn exact_searched_exit(b: &Backend) {
    let name = "GateSeed";
    let c = join_op(b, name).await;
    b.freeze().await;
    console(
        b,
        "gamerule max_block_modifications 600000",
        &["is now set to"],
    )
    .await;
    for area in ["80 -16 111 15", "1008 -16 1055 31"] {
        console(
            b,
            &format!("execute in {END} run forceload add {area}"),
            &["force loaded"],
        )
        .await;
    }
    fill_loaded(
        b,
        &format!("execute in {END} run fill 1008 0 -16 1055 255 31 minecraft:air"),
    )
    .await;
    for p in ["1030 60 3", "1032 61 3"] {
        console(
            b,
            &format!("execute in {END} run setblock {p} minecraft:end_stone"),
            &["Changed the block"],
        )
        .await;
    }
    fill_loaded(
        b,
        &format!("execute in {END} run fill 95 63 -5 105 63 5 minecraft:obsidian"),
    )
    .await;
    fill_loaded(
        b,
        &format!("execute in {END} run fill 95 64 -5 105 90 5 minecraft:air"),
    )
    .await;
    console(
        b,
        &format!("execute in {END} run setblock 100 64 0 minecraft:end_gateway"),
        &["Changed the block", "Could not set the block"],
    )
    .await;
    console(
        b,
        &format!("execute in {END} run tp {name} 100.5 64 -2.5 0 0"),
        &["Teleported"],
    )
    .await;
    wait_state(b, &c, 200, "in the End with the platform chunk", |st| {
        st.dimension.as_deref() == Some(END)
            && st.block([100, 63, 0]) == Some(vanilla::default_state("obsidian"))
            && st.pending_teleport.is_none()
    })
    .await;
    player_time(b, 5).await;
    let m = c.mark();
    walk(&c, [100.5, 64.0, 0.5]);
    b.quiet().await;
    for _ in 0..80 {
        if positions(&c.events_since(m))
            .iter()
            .any(|p| p.3 == PORTAL_RELATIVES)
        {
            break;
        }
        player_time(b, 1).await;
    }
    let ev = c.events_since(m);
    let trip = positions(&ev)
        .into_iter()
        .find(|p| p.3 == PORTAL_RELATIVES)
        .unwrap_or_else(|| panic!("no gateway teleport:\n{}", fmt_events(&ev)));
    assert_eq!(
        trip,
        ([1030.5, 61.0, 3.5], 0.0, 0.0, PORTAL_RELATIVES),
        "End gateway searched exit (position, yaw, pitch, relatives)"
    );
    wait_state(b, &c, 200, "chunk of the created gateway", |st| {
        st.block([1032, 71, 3]).is_some() && st.block([1030, 60, 3]).is_some()
    })
    .await;
    let bedrock = vanilla::default_state("bedrock");
    let st = c.st();
    let got = [
        st.block([1032, 71, 3]),
        st.block([1032, 69, 3]),
        st.block([1032, 70, 3]),
        st.block([1032, 72, 3]),
        st.block([1032, 73, 3]),
        st.block([1030, 60, 3]),
    ];
    drop(st);
    assert_eq!(
        got,
        [
            Some(vanilla::default_state("end_gateway")),
            Some(bedrock),
            Some(bedrock),
            Some(bedrock),
            Some(bedrock),
            Some(vanilla::default_state("end_stone")),
        ],
        "created gateway at (1032, 71, 3) with its bedrock column, end stone E"
    );
    c.assert_healthy();
}

dual_with! {
    edge_wres_feat_gateway_exact_searched_exit_1030_61_3 => exact_searched_exit()
        [StockOptions::default().property("level-seed", "7213")];
}
