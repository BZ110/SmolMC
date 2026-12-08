//! Server-side view and simulation distance changes (World residual pass,
//! slice `edge_wres_net`). Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - The only dedicated-server path to a running change is the JSON-RPC
//!   management server: `server/jsonrpc/IncomingRpcMethods.java` (102-105)
//!   `serversettings/view_distance/set`, `.../simulation_distance/set` →
//!   `server/jsonrpc/internalapi/MinecraftServerSettingsServiceImpl.java`
//!   `setViewDistance` / `setSimulationDistance` (178-194): set, then return
//!   the getter.
//! - `server/dedicated/DedicatedServer.java` `setViewDistance` (376-381)
//!   stores the value in the `view-distance` property
//!   (`DedicatedServerProperties` 153: `getMutable("view-distance", 10)`, no
//!   validator, so the getter returns the raw value) and calls
//!   `PlayerList.setViewDistance` (888-899): `viewDistance = value`,
//!   `broadcastAll(ClientboundSetChunkCacheRadiusPacket(value))` FIRST, then
//!   every level's `ServerChunkCache.setViewDistance` →
//!   `ChunkMap.setServerViewDistance` (898-913): `Mth.clamp(value, 2, 32)`;
//!   only if that differs from the current server view distance, every
//!   player's `updateChunkTracking` (1213-1225) with
//!   `getPlayerViewDistance` = `clamp(requested, 2, serverViewDistance)`
//!   (915-916) → `applyChunkTrackingView` (1227-1253): a center packet only
//!   if the center changed, then `ChunkTrackingView.difference` (x-major,
//!   z-minor) → `PlayerChunkSender.dropChunk` (ForgetLevelChunk for a sent
//!   chunk) / `markChunkPendingToSend`.
//! - `setSimulationDistance` (387-392 / 901-912): property, then
//!   `broadcastAll(ClientboundSetSimulationDistancePacket(value))` and
//!   `DistanceManager.updateSimulationDistance` (no chunk packets).
//! - `PlayerList.placeNewPlayer` advertises `viewDistance` and
//!   `simulationDistance` (the PlayerList fields, i.e. the raw values) in
//!   the Play Login packet.
//! - The harness client requests view distance 8 (`configure_client`).
//!
//! SmolMC: no management server; `edge_wres_support::smolmc_options`
//! fails the SmolMC side at the option (MISSING FUNCTIONALITY).
use super::edge_chunks_support::{
    HARNESS_REQUESTED_VIEW, centers, chunks_sent, forgets, login_distances, player_view_distance,
    server_view_distance, settle_load, view_difference, wait_until,
};
use super::edge_wres_net_support::varints;
use super::edge_wres_support::{dual_with, stock_only};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, Event};
use crate::vanilla_likeness::vanilla::play_cb as cb;

fn mgmt() -> StockOptions {
    StockOptions::default().management_server()
}

/// Checks one server view-distance change: exactly one
/// SetChunkCacheRadius(`raw`) before any forget/chunk, the forgets equal the
/// vanilla difference in order, the chunks sent equal the entered set, no
/// center packet.
async fn change_view(b: &Backend, c: &Client, raw: i32, from: i32, to: i32) -> Vec<Event> {
    let (entered, left) = view_difference(((0, 0), from), ((0, 0), to));
    let m = c.mark();
    stock_only(
        b,
        "JSON-RPC management server (serversettings/view_distance/set)",
    )
    .set_view_distance(raw)
    .await;
    let done = wait_until(b, c, 60, |st| {
        entered.iter().all(|p| st.chunks.contains_key(p))
            && left.iter().all(|p| !st.chunks.contains_key(p))
    })
    .await;
    b.quiet().await;
    let ev = c.events_since(m);
    assert!(
        done,
        "view {raw}: tracking {from} → {to} not reached:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        varints(&ev, cb::SET_CHUNK_CACHE_RADIUS),
        vec![raw],
        "view {raw}: SetChunkCacheRadius values"
    );
    let radius = ev
        .iter()
        .position(|e| e.id == cb::SET_CHUNK_CACHE_RADIUS)
        .unwrap();
    let first_chunk_change = ev
        .iter()
        .position(|e| e.id == cb::FORGET_LEVEL_CHUNK || e.id == cb::LEVEL_CHUNK_WITH_LIGHT);
    assert!(
        first_chunk_change.is_none_or(|i| radius < i),
        "view {raw}: SetChunkCacheRadius must precede every forget/chunk:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        forgets(&ev),
        left,
        "view {raw}: forgets ({from} → {to}, x-major)"
    );
    let mut sent = chunks_sent(&ev);
    sent.sort();
    let mut want = entered.clone();
    want.sort();
    assert_eq!(sent, want, "view {raw}: chunks sent ({from} → {to})");
    assert!(
        centers(&ev).is_empty(),
        "view {raw}: no center change expected"
    );
    ev
}

/// VANILLA: module docs (`PlayerList.setViewDistance`,
///   `ChunkMap.setServerViewDistance`).
/// EXPECT: server view 10 → 5: SetChunkCacheRadius(5), then the chunks of
///   the radius-8 view outside radius 5 forgotten in `difference` order, no
///   chunk sent; 5 → 10: SetChunkCacheRadius(10), then exactly that ring
///   sent again (the player view is min(requested 8, 10) = 8). Both
///   players receive the radius packet.
/// DETECTS: no radius packet, radius packet after the forgets, tracking not
///   re-applied, the player's request ignored (re-sending radius 10).
async fn view_distance_shrink_and_restore(b: &Backend) {
    let a = b.join("WresViewA").await;
    let o = b.join("WresViewB").await;
    settle_load(b, &a).await;
    let sv = server_view_distance(&a);
    assert_eq!(sv, 10, "dedicated default view-distance");
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, sv);
    let mo = o.mark();
    change_view(b, &a, 5, vd, 5).await;
    assert_eq!(
        varints(&o.events_since(mo), cb::SET_CHUNK_CACHE_RADIUS),
        vec![5],
        "second player radius"
    );
    change_view(b, &a, 10, 5, vd).await;
    a.assert_healthy();
    o.assert_healthy();
}

/// VANILLA: module docs: the property and the packet keep the raw value;
///   only `ChunkMap` clamps to [2, 32], and an unchanged clamped value
///   skips re-tracking.
/// EXPECT: set 1 → reply 1, SetChunkCacheRadius(1), tracking 8 → 2; set 2
///   → SetChunkCacheRadius(2), no forget and no chunk (clamped 2 = 2); set
///   40 → SetChunkCacheRadius(40), tracking 2 → 8 (min(requested 8, 32));
///   a player joining afterwards gets Login view distance 40 (raw) and
///   simulation 10.
/// DETECTS: clamping the packet or the property, re-tracking on an
///   unchanged clamped value, no lower clamp (radius 1 view).
async fn view_distance_clamp_keeps_raw_value(b: &Backend) {
    let a = b.join("WresClampA").await;
    settle_load(b, &a).await;
    let vd = player_view_distance(HARNESS_REQUESTED_VIEW, server_view_distance(&a));
    change_view(b, &a, 1, vd, 2).await;
    let ev = change_view(b, &a, 2, 2, 2).await;
    assert!(
        forgets(&ev).is_empty() && chunks_sent(&ev).is_empty(),
        "view 2 after 1: clamped value unchanged, no re-tracking:\n{}",
        fmt_events(&ev)
    );
    change_view(b, &a, 40, 2, 8).await;
    let late = b.join("WresClampB").await;
    assert_eq!(
        login_distances(&late),
        (40, 10),
        "Login (view, simulation) after set 40"
    );
    late.assert_healthy();
    a.assert_healthy();
}

/// VANILLA: module docs (`PlayerList.setSimulationDistance`).
/// EXPECT: set 5: each of two players receives exactly one
///   SetSimulationDistance(5) and no SetChunkCacheRadius, forget or chunk;
///   set 12: SetSimulationDistance(12); a player joining afterwards gets
///   Login (view 10, simulation 12).
/// DETECTS: no packet, packet only to some players, chunk re-tracking on a
///   simulation change, Login advertising the start-up value.
async fn simulation_distance_broadcast(b: &Backend) {
    let a = b.join("WresSimA").await;
    let o = b.join("WresSimB").await;
    settle_load(b, &a).await;
    settle_load(b, &o).await;
    let s = stock_only(
        b,
        "JSON-RPC management server (serversettings/simulation_distance/set)",
    );
    for value in [5, 12] {
        let (ma, mo) = (a.mark(), o.mark());
        s.set_simulation_distance(value).await;
        b.quiet().await;
        for (who, c, m) in [("A", &a, ma), ("B", &o, mo)] {
            let ev = c.events_since(m);
            assert_eq!(
                varints(&ev, cb::SET_SIMULATION_DISTANCE),
                vec![value],
                "{who}: SetSimulationDistance after set {value}:\n{}",
                fmt_events(&ev)
            );
            assert!(
                varints(&ev, cb::SET_CHUNK_CACHE_RADIUS).is_empty()
                    && forgets(&ev).is_empty()
                    && chunks_sent(&ev).is_empty(),
                "{who}: simulation change must not touch chunk tracking:\n{}",
                fmt_events(&ev)
            );
        }
    }
    let late = b.join("WresSimC").await;
    assert_eq!(
        login_distances(&late),
        (10, 12),
        "Login (view, simulation) after set 12"
    );
    late.assert_healthy();
    a.assert_healthy();
    o.assert_healthy();
}

dual_with! {
    server_view_distance_change_sends_radius_then_forgets_and_resends_the_ring
        => view_distance_shrink_and_restore() [mgmt()];
    server_view_distance_packet_keeps_raw_value_tracking_clamps_to_2_and_32
        => view_distance_clamp_keeps_raw_value() [mgmt()];
    server_simulation_distance_change_broadcasts_packet_only
        => simulation_distance_broadcast() [mgmt()];
}
