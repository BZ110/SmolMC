//! Chunk view geometry: advertised distances, the cylindrical tracking set,
//! cache-center moves, client view-distance requests and far teleports
//! (Awaiting validation).

use super::edge_chunks_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA: `server/dedicated/DedicatedServerProperties.java` defaults
///   `view-distance` and `simulation-distance` to 10; `DedicatedPlayerList`
///   applies both (`setViewDistance`, `setSimulationDistance`) and
///   `PlayerList.placeNewPlayer` puts `getViewDistance()` and
///   `getSimulationDistance()` into `ClientboundLoginPacket`.
/// EXPECT: Login view distance 10 and simulation distance 10.
/// DETECTS: a server advertising a non-default radius (product policy) or
///   swapping the two fields.
/// LIMITS: a server operator may configure other values; this pins the
///   dedicated-server default only.
async fn login_distances_are_dedicated_defaults(b: &Backend) {
    let a = b.join("A").await;
    assert_eq!(
        login_distances(&a),
        (10, 10),
        "Login (viewDistance, simulationDistance)"
    );
    a.assert_healthy();
}

/// VANILLA: `server/level/ChunkMap.java` `updateChunkTracking` builds
///   `ChunkTrackingView.of(chunkPos, getPlayerViewDistance(player))` with
///   `getPlayerViewDistance = clamp(requestedViewDistance, 2, serverViewDistance)`;
///   `ChunkTrackingView.Positioned.contains` uses `isWithinDistance(...,
///   includeNeighbors = true)`: buffer 2, `max(0,|dx|-2)^2 + max(0,|dz|-2)^2
///   < vd^2`, over the square `|d| <= vd + 1`. Every chunk in it is marked
///   pending and sent (`PlayerChunkSender.sendNextChunks`).
/// PATH: ChunkMap.addEntity → updatePlayerStatus(added) → updateChunkTracking
///   → applyChunkTrackingView → difference(EMPTY, view) → markChunkPendingToSend.
/// EXPECT: after the initial load the client holds exactly that set for
///   requested view 8 and the advertised server view (stock: 329 chunks).
/// WHY: the harness requests 8 in configuration; corners such as (9, 5) are
///   inside and (9, 6) outside at vd 8; at vd 2 the whole 7x7 square is inside.
/// DETECTS: square views, radius vd instead of vd + 1, missing corners, extra
///   chunks.
async fn initial_chunks_are_cylindrical_view_set(b: &Backend) {
    let a = b.join("A").await;
    settle_load(b, &a).await;
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, server_view_distance(&a));
    let want = view_set((0, 0), vd);
    let got: std::collections::BTreeSet<_> = a.st().chunks.keys().copied().collect();
    let missing: Vec<_> = want.difference(&got).collect();
    let extra: Vec<_> = got.difference(&want).collect();
    assert!(
        missing.is_empty() && extra.is_empty(),
        "view distance {vd}: expected {} chunks, got {}; missing {missing:?}; extra {extra:?}",
        want.len(),
        got.len()
    );
    a.assert_healthy();
}

/// VANILLA: `ChunkMap.move` compares `SectionPos` and calls
///   `updateChunkTracking`, which returns early when the chunk position and
///   view distance are unchanged; otherwise `applyChunkTrackingView` sends
///   `ClientboundSetChunkCacheCenterPacket` first, then walks
///   `ChunkTrackingView.difference` x-major / z-minor, sending
///   `ClientboundForgetLevelChunkPacket` for each chunk that left
///   (`PlayerChunkSender.dropChunk`) and marking entered ones pending.
///   `SectionPos.blockToSectionCoord(Mth.floor(x))`: x = 15.999 is chunk 0,
///   x = 16.0 is chunk 1.
/// EXPECT: walking to x = 15.999 sends no center; stepping to x = 16.0 sends
///   center (1, 0) once, then the left chunks as Forget packets in exactly
///   the difference order, and afterwards exactly the entered chunks.
/// DETECTS: off-by-one chunk boundary, center after the forgets, unsorted or
///   missing forgets, resending kept chunks.
async fn center_moves_at_x_sixteen_and_forgets_in_difference_order(b: &Backend) {
    let a = b.join("A").await;
    settle_load(b, &a).await;
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, server_view_distance(&a));
    let m0 = a.mark();
    walk(b, &a, [15.999, 64.0, 0.5], 8.0).await;
    pace(b).await;
    let before = a.events_since(m0);
    assert!(
        centers(&before).is_empty(),
        "no center inside chunk 0:\n{}",
        fmt_events(&before)
    );
    assert!(forgets(&before).is_empty(), "no forget inside chunk 0");

    let m1 = a.mark();
    send_move(&a, [16.0, 64.0, 0.5], true);
    let (entered, left) = view_difference(((0, 0), vd), ((1, 0), vd));
    wait_until(b, &a, 40, |st| {
        entered.iter().all(|p| st.chunks.contains_key(p))
    })
    .await;
    pace(b).await;
    let ev = a.events_since(m1);
    assert_eq!(
        centers(&ev),
        vec![(1, 0)],
        "center packets:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        forgets(&ev),
        left,
        "Forget packets in ChunkTrackingView.difference order"
    );
    let center_at = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::ChunkCacheCenter { .. }))
        .unwrap();
    let first_forget = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::ForgetChunk { .. }));
    assert!(
        first_forget.is_none_or(|f| center_at < f),
        "center must precede forgets:\n{}",
        fmt_events(&ev)
    );
    let sent = chunks_sent(&ev);
    let mut sorted_sent = sent.clone();
    sorted_sent.sort();
    let mut sorted_entered = entered.clone();
    sorted_entered.sort();
    assert_eq!(
        sorted_sent, sorted_entered,
        "chunks sent after the crossing"
    );
    let first_chunk = ev.iter().position(|e| matches!(e.pkt, Cb::Chunk { .. }));
    assert!(
        first_chunk.is_none_or(|f| center_at < f),
        "entered chunks before the center"
    );
    a.assert_healthy();
}

/// VANILLA: `ChunkMap.move` calls `updateChunkTracking` when the
///   `SectionPos` changes (including y), but `updateChunkTracking` returns
///   when `view.center().equals(chunkPos) && view.viewDistance() == vd`, so a
///   vertical section crossing sends nothing.
/// EXPECT: rising from y = 64 (section 4) to y = 80.5 (section 5) in the same
///   chunk column sends no center, forget or chunk packet.
/// DETECTS: treating a section change as a chunk change (center spam,
///   re-sending or forgetting the column).
async fn vertical_section_crossing_sends_no_view_packets(b: &Backend) {
    let a = b.join("A").await;
    settle_load(b, &a).await;
    let m = a.mark();
    send_move(&a, [0.5, 72.0, 0.5], false);
    pace(b).await;
    send_move(&a, [0.5, 80.5, 0.5], false);
    for _ in 0..4 {
        pace(b).await;
    }
    let ev = a.events_since(m);
    assert!(
        centers(&ev).is_empty() && forgets(&ev).is_empty() && chunks_sent(&ev).is_empty(),
        "vertical crossing produced view packets:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleClientInformation` →
///   `ServerPlayer.updateOptions` stores `requestedViewDistance`;
///   `ChunkMap.tick` runs `updateChunkTracking` for every player each tick,
///   with `getPlayerViewDistance = clamp(requested, 2, serverViewDistance)`.
///   Same center → no center packet; the difference forgets (x-major order)
///   or sends chunks. `ClientboundSetChunkCacheRadiusPacket` is only sent by
///   `PlayerList.setViewDistance` (server-side change), never for a client
///   request.
/// EXPECT: per request in [1, 2, 3, sv+1, sv, sv-1] (sv = advertised server
///   view): the forgets equal the vanilla difference in order, the newly sent
///   chunks equal the entered set, no center and no SetChunkCacheRadius.
/// WHY: 1 → 2 and 2 → 2 are the lower clamp boundary; sv+1 → sv and sv → sv
///   the upper one.
/// DETECTS: ignoring client view requests, no lower/upper clamp, radius packet
///   echoes, square shrink.
async fn view_requests_clamp_between_two_and_server_view(b: &Backend) {
    let a = b.join("A").await;
    settle_load(b, &a).await;
    let sv = server_view_distance(&a);
    let mut vd = player_view_distance(HARNESS_REQUESTED_VIEW, sv);
    for req in [1, 2, 3, sv + 1, sv, sv - 1] {
        let next = player_view_distance(req, sv);
        let (entered, left) = view_difference(((0, 0), vd), ((0, 0), next));
        let m = a.mark();
        a.send(client_information(req as i8));
        wait_until(b, &a, 60, |st| {
            entered.iter().all(|p| st.chunks.contains_key(p))
                && left.iter().all(|p| !st.chunks.contains_key(p))
        })
        .await;
        for _ in 0..3 {
            pace(b).await;
        }
        let ev = a.events_since(m);
        assert_eq!(
            forgets(&ev),
            left,
            "request {req} (vd {vd} → {next}): forgets\n{}",
            fmt_events(&ev)
        );
        let mut sent = chunks_sent(&ev);
        sent.sort();
        let mut want = entered.clone();
        want.sort();
        assert_eq!(sent, want, "request {req} (vd {vd} → {next}): chunks sent");
        assert!(centers(&ev).is_empty(), "request {req}: unexpected center");
        assert_eq!(
            count_id(&ev, vanilla::play_cb::SET_CHUNK_CACHE_RADIUS),
            0,
            "request {req}: SetChunkCacheRadius is server-change only"
        );
        vd = next;
    }
    a.assert_healthy();
}

/// VANILLA: `ChunkTrackingView.difference`: when the old and new squares do
///   not intersect, `from.forEach(onLeave)` then `to.forEach(onEnter)`;
///   `forEach` walks x-major, z-minor. `applyChunkTrackingView` sends the
///   center before the difference. `/tp` (`TeleportCommand` →
///   `ServerPlayer.teleportTo` → same-level `connection.teleport`) sends
///   `ClientboundPlayerPositionPacket`; the next `ChunkMap.tick`
///   `updateChunkTracking` applies the new view.
/// EXPECT: teleporting 400 blocks east: one center (25, 0) after the
///   PlayerPosition, then every old chunk forgotten in x-major order, and
///   afterwards the new view's chunks.
/// DETECTS: partial unloads, forgets before the center, wrong order.
async fn far_teleport_forgets_whole_view_after_new_center(b: &Backend) {
    let a = b.join("A").await;
    settle_load(b, &a).await;
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, server_view_distance(&a));
    let m = a.mark();
    op_command(b, &a, "tp A 400.5 64 0.5", "Teleported A to ").await;
    wait_until(b, &a, 60, |st| st.chunks.contains_key(&(25, 0))).await;
    pace(b).await;
    let ev = a.events_since(m);
    assert_eq!(
        centers(&ev),
        vec![(25, 0)],
        "center packets:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        forgets(&ev),
        view_list((0, 0), vd),
        "whole old view forgotten x-major"
    );
    let tp = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
        .expect("PlayerPosition");
    let c = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::ChunkCacheCenter { .. }))
        .unwrap();
    let f = ev
        .iter()
        .position(|e| matches!(e.pkt, Cb::ForgetChunk { .. }))
        .unwrap();
    assert!(
        tp < c && c < f,
        "order PlayerPosition < center < forgets:\n{}",
        fmt_events(&ev[..f.min(ev.len())])
    );
    a.assert_healthy();
}

dual! {
    login_advertises_dedicated_default_view_and_simulation_distance: login_distances_are_dedicated_defaults();
    initial_tracked_chunks_equal_cylindrical_view_set: initial_chunks_are_cylindrical_view_set();
    chunk_center_moves_exactly_at_x_16_and_forgets_follow_center: center_moves_at_x_sixteen_and_forgets_in_difference_order();
    vertical_section_crossing_sends_no_center_forget_or_chunk: vertical_section_crossing_sends_no_view_packets();
    client_view_requests_clamp_to_two_and_server_view_without_radius_packet: view_requests_clamp_between_two_and_server_view();
    far_teleport_sends_center_then_forgets_entire_old_view_x_major: far_teleport_forgets_whole_view_after_new_center();
}
