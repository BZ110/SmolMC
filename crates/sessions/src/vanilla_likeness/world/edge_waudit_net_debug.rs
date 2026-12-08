//! Debug value and event packets an operator can subscribe to on a stock
//! dedicated server without debug flags (World audit, fork 5 follow-up).
//! Status: awaiting independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `ServerGamePacketListenerImpl.handleDebugSubscriptionRequest`
//!   2492-2495 stores the request; `ServerPlayer.debugSubscriptions`
//!   2469-2471 returns it only when `ServerDebugSubscribers
//!   .hasRequiredPermissions` (operator; `util/debug/ServerDebugSubscribers.java`
//!   67-71), so a non-operator never receives a debug packet.
//! - `util/debug/DebugSubscriptions.java` registration order = registry ids:
//!   dedicated_server_tick_time 0, bees 1, brains 2, breezes 3,
//!   goal_selectors 4, entity_paths 5, entity_block_intersections 6,
//!   bee_hives 7, pois 8, redstone_wire_orientations 9, village_sections
//!   10, raids 11, structures 12, game_event_listeners 13,
//!   neighbor_updates 14, game_events 15.
//! - `util/debug/DebugSubscription.java`: `Update` = registry VarInt +
//!   `optional(value codec)` (bool + value); `Event` = registry VarInt +
//!   value. Packets: `ClientboundDebugEventPacket(Event)`,
//!   `ClientboundDebugBlockValuePacket(BlockPos long, Update)`,
//!   `ClientboundDebugEntityValuePacket(VarInt id, Update)`,
//!   `ClientboundDebugChunkValuePacket(ChunkPos long, Update)`
//!   (`FriendlyByteBuf.writeChunkPos`: x low 32 bits, z high 32 bits).
//! - `util/debug/LevelDebugSynchronizers.java`: wakes when any player has
//!   a subscription (`tick`), registers chunks, block entities and tracked
//!   entities from then on; `broadcastEventToTracking` /
//!   `broadcastToTracking` send only to players tracking the chunk whose
//!   `debugSubscriptions()` contain the subscription.
//!   `util/debug/TrackingDebugSynchronizer.java` `SourceSynchronizer
//!   .pollAndSendUpdates` sends a value when it differs from the last one
//!   sent (`ValueSource.pollUpdate`); `PoiSynchronizer.onPoiAdded` /
//!   `onPoiRemoved` send `DebugPoiInfo` / an empty update.
//!   Expiry (`expireAfterTicks`, e.g. 200 for neighbor_updates) is applied
//!   by the client only: no server packet marks it.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{R, Rd};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

use super::edge_cmds_support::{dual, idle, op, run_key, wait_events};
use super::edge_session_support::position;
use super::edge_waudit_net_support::*;

const SUB_GOAL_SELECTORS: i32 = 4;
const SUB_POIS: i32 = 8;
const SUB_RAIDS: i32 = 11;
const SUB_NEIGHBOR_UPDATES: i32 = 14;
/// `world/entity/ai/village/poi/PoiTypes.java` `bootstrap`: LODESTONE is
/// the 19th registration (id 18).
const POI_LODESTONE: i32 = 18;

const DEBUG_PACKETS: [i32; 4] = [
    cb::DEBUG_EVENT,
    cb::DEBUG_BLOCK_VALUE,
    cb::DEBUG_ENTITY_VALUE,
    cb::DEBUG_CHUNK_VALUE,
];

async fn join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    c
}

/// Operator + non-operator peer, both subscribed to `subs`; the
/// subscription is processed (sentinel) and the synchronizers have woken.
async fn setup(b: &Backend, op_name: &str, peer_name: &str, subs: &[i32]) -> (Client, Client) {
    let o = join(b, op_name).await;
    op(b, &o).await;
    let p = join(b, peer_name).await;
    for c in [&o, &p] {
        let m = c.mark();
        c.send(debug_subscriptions(subs));
        sync(b, c, m).await;
    }
    idle(b, 5).await;
    (o, p)
}

fn assert_peer_silent(p: &Client, mark: usize) {
    let ev = p.events_since(mark);
    assert!(
        !ev.iter().any(|e| DEBUG_PACKETS.contains(&e.id)),
        "non-operator must receive no debug packet:\n{}",
        fmt_events(&ev)
    );
}

/// `ClientboundDebugEventPacket` for `neighbor_updates`: (sub, BlockPos).
fn neighbor_events(ev: &[Event]) -> Vec<(i32, [i32; 3])> {
    raws(ev, cb::DEBUG_EVENT)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let sub = rd.varint().unwrap();
            let pos = rd.block_pos().unwrap();
            rd.finish().unwrap();
            (sub, pos)
        })
        .collect()
}

/// `ClientboundDebugBlockValuePacket`: (pos, sub, value bytes if present).
fn block_values(ev: &[Event]) -> Vec<([i32; 3], i32, Option<Vec<u8>>)> {
    raws(ev, cb::DEBUG_BLOCK_VALUE)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let pos = rd.block_pos().unwrap();
            let sub = rd.varint().unwrap();
            let v = if rd.bool().unwrap() {
                Some(rd.rest().to_vec())
            } else {
                None
            };
            (pos, sub, v)
        })
        .collect()
}

/// `ClientboundDebugEntityValuePacket`: (entity, sub, value bytes).
fn entity_values(ev: &[Event]) -> Vec<(i32, i32, Option<Vec<u8>>)> {
    raws(ev, cb::DEBUG_ENTITY_VALUE)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let id = rd.varint().unwrap();
            let sub = rd.varint().unwrap();
            let v = if rd.bool().unwrap() {
                Some(rd.rest().to_vec())
            } else {
                None
            };
            (id, sub, v)
        })
        .collect()
}

/// `ClientboundDebugChunkValuePacket`: ((x, z), sub, value bytes).
fn chunk_values(ev: &[Event]) -> Vec<((i32, i32), i32, Option<Vec<u8>>)> {
    raws(ev, cb::DEBUG_CHUNK_VALUE)
        .iter()
        .map(|r| {
            let mut rd = Rd::new(r);
            let l = rd.i64().unwrap();
            let sub = rd.varint().unwrap();
            let v = if rd.bool().unwrap() {
                Some(rd.rest().to_vec())
            } else {
                None
            };
            ((l as i32, (l >> 32) as i32), sub, v)
        })
        .collect()
}

/// `DebugGoalInfo.STREAM_CODEC`: list of (VarInt priority, BOOL running,
/// `stringUtf8(255)` simple class name).
fn decode_goals(b: &[u8]) -> R<Vec<(i32, bool, String)>> {
    let mut r = Rd::new(b);
    let n = r.varint()?;
    let mut out = Vec::new();
    for _ in 0..n {
        out.push((r.varint()?, r.bool()?, r.string()?));
    }
    r.finish()?;
    Ok(out)
}

/// VANILLA: module docs; `server/level/ServerLevel.java` 446-452 installs
///   the neighbour-update debug listener while anyone subscribes to
///   neighbor_updates; `world/level/redstone/CollectingNeighborUpdater.java`
///   `runUpdates` reports `forEachUpdatedPos` of each queued update;
///   `server/commands/SetBlockCommand.java` 64-69 (non-strict: flags 2|256,
///   then `ServerLevel.updateNeighboursOnBlockSet` 905-919);
///   `Level.setBlock` 245-247 → `BlockBehaviour.updateNeighbourShapes`
///   1129-1141 (`UPDATE_SHAPE_ORDER` W, E, N, S, D, U, one `ShapeUpdate`
///   per neighbour); `updateNeighborsAt` → `MultiNeighborUpdate` over
///   `NeighborUpdater.UPDATE_ORDER` W, E, D, U, N, S.
/// EXPECT: `/setblock 4 64 4 minecraft:stone` on air (grass below, air
///   around) gives the operator exactly 12 DebugEvent(neighbor_updates)
///   packets: shape updates (3,64,4) (5,64,4) (4,64,3) (4,64,5) (4,63,4)
///   (4,65,4), then neighbour updates (3,64,4) (5,64,4) (4,63,4) (4,65,4)
///   (4,64,3) (4,64,5). The non-operator gets none.
/// DETECTS: missing debug events, leaking them to non-operators, wrong
///   update order.
/// LIMITS: assumes no other block change in chunk (0, 0) during the
///   command (flat grass world, no random-tick changes).
async fn neighbor_update_events(b: &Backend) {
    let (o, p) = setup(b, "NbrOp", "NbrPeer", &[SUB_NEIGHBOR_UPDATES]).await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(
        b,
        &o,
        "setblock 4 64 4 minecraft:stone",
        "commands.setblock.success",
    )
    .await;
    idle(b, 3).await;
    let ev = o.events_since(mo);
    let got = neighbor_events(&ev);
    let s = |x, y, z| (SUB_NEIGHBOR_UPDATES, [x, y, z]);
    assert_eq!(
        got,
        vec![
            s(3, 64, 4),
            s(5, 64, 4),
            s(4, 64, 3),
            s(4, 64, 5),
            s(4, 63, 4),
            s(4, 65, 4),
            s(3, 64, 4),
            s(5, 64, 4),
            s(4, 63, 4),
            s(4, 65, 4),
            s(4, 64, 3),
            s(4, 64, 5),
        ],
        "neighbor_updates events:\n{}",
        fmt_events(&ev)
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

/// VANILLA: module docs; `ServerLevel.updatePOIOnBlockStateChange`
///   1569-1593 (`registerPoi` / `dropPoi` on the server thread);
///   `PoiSynchronizer.onPoiAdded` (DebugPoiInfo: pos, poi type registry id,
///   free tickets = `PoiType.maxTickets`, 0 for lodestone,
///   `PoiTypes.bootstrap` 113) and `onPoiRemoved` (empty update).
/// EXPECT: placing a lodestone at (6, 64, 6) → one DebugBlockValue at
///   (6, 64, 6), subscription pois (8), present, value = BlockPos (6, 64,
///   6), VarInt 18, VarInt 0; replacing it with air → one DebugBlockValue
///   at (6, 64, 6), pois, empty. The non-operator gets none.
/// DETECTS: missing POI debug sync, wrong POI type ids or ticket counts,
///   leaking to non-operators.
async fn poi_block_values(b: &Backend) {
    let (o, p) = setup(b, "PoiOp", "PoiPeer", &[SUB_POIS]).await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(
        b,
        &o,
        "setblock 6 64 6 minecraft:lodestone",
        "commands.setblock.success",
    )
    .await;
    let ev = wait_events(b, &o, mo, 10, "pois value", |ev| {
        !block_values(ev).is_empty()
    })
    .await;
    idle(b, 3).await;
    let mut value = crate::vanilla_likeness::harness::codec::Wr::default();
    value.block_pos([6, 64, 6]).varint(POI_LODESTONE).varint(0);
    assert_eq!(
        block_values(&o.events_since(mo)),
        vec![([6, 64, 6], SUB_POIS, Some(value.0.clone()))],
        "POI added:\n{}",
        fmt_events(&ev)
    );
    let m = o.mark();
    run_key(
        b,
        &o,
        "setblock 6 64 6 minecraft:air",
        "commands.setblock.success",
    )
    .await;
    wait_events(b, &o, m, 10, "pois removal", |ev| {
        !block_values(ev).is_empty()
    })
    .await;
    idle(b, 3).await;
    assert_eq!(
        block_values(&o.events_since(m)),
        vec![([6, 64, 6], SUB_POIS, None)],
        "POI removed"
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

/// VANILLA: module docs; `world/entity/Mob.java` `registerDebugValues`
///   1580-1601 (goal_selectors: every available goal with priority,
///   `isRunning`, simple class name, in `GoalSelector.availableGoals`
///   insertion order, an `ObjectLinkedOpenHashSet`, 27);
///   `world/entity/animal/pig/Pig.java` `registerGoals` 81-95; NoAI →
///   `Mob.isEffectiveAi` false (1419) so no goal ever runs;
///   `ChunkMap.TrackedEntity.updatePlayer` 1605-1622 registers the entity
///   when its first viewer is added; the value never changes, so it is
///   sent once.
/// EXPECT: after `summon pig 3.5 64 6.5 {NoAI:1b}` the operator gets
///   exactly one DebugEntityValue for the pig, subscription
///   goal_selectors (4), with goals (0 FloatGoal), (1 PanicGoal),
///   (3 BreedGoal), (4 TemptGoal), (4 TemptGoal), (5 FollowParentGoal),
///   (6 WaterAvoidingRandomStrollGoal), (7 LookAtPlayerGoal),
///   (8 RandomLookAroundGoal), none running. The non-operator gets none.
/// DETECTS: missing entity debug values, wrong goal lists or order,
///   resending an unchanged value, leaking to non-operators.
async fn goal_selector_entity_values(b: &Backend) {
    let (o, p) = setup(b, "GoalOp", "GoalPeer", &[SUB_GOAL_SELECTORS]).await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(
        b,
        &o,
        "summon minecraft:pig 3.5 64 6.5 {NoAI:1b}",
        "commands.summon.success",
    )
    .await;
    wait_events(b, &o, mo, 20, "goal_selectors value", |ev| {
        !entity_values(ev).is_empty()
    })
    .await;
    idle(b, 10).await;
    let ev = o.events_since(mo);
    let pig = crate::vanilla_likeness::vanilla::entity_type("pig");
    let pig_id = ev
        .iter()
        .find_map(|e| match e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::AddEntity { id, kind, .. }
                if kind == pig =>
            {
                Some(id)
            }
            _ => None,
        })
        .unwrap_or_else(|| fail("pig AddEntity", &ev));
    let vals = entity_values(&ev);
    assert_eq!(vals.len(), 1, "one DebugEntityValue:\n{}", fmt_events(&ev));
    let (id, sub, v) = &vals[0];
    assert_eq!((*id, *sub), (pig_id, SUB_GOAL_SELECTORS));
    let goals = decode_goals(v.as_ref().expect("present value")).expect("DebugGoalInfo");
    let want: Vec<(i32, bool, String)> = [
        (0, "FloatGoal"),
        (1, "PanicGoal"),
        (3, "BreedGoal"),
        (4, "TemptGoal"),
        (4, "TemptGoal"),
        (5, "FollowParentGoal"),
        (6, "WaterAvoidingRandomStrollGoal"),
        (7, "LookAtPlayerGoal"),
        (8, "RandomLookAroundGoal"),
    ]
    .iter()
    .map(|(p, n)| (*p, false, (*n).to_owned()))
    .collect();
    assert_eq!(goals, want, "pig goals");
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

/// VANILLA: module docs; `world/level/chunk/LevelChunk.java`
///   `registerDebugValues` 735-763 (every chunk registers `raids` =
///   `Raids.getRaidCentersInChunk`, an empty list without raids);
///   `SourceSynchronizer.pollAndSendUpdates` sends the first value because
///   it differs from the initial null; `sendToPlayersTrackingChunk`.
/// EXPECT: after subscribing to raids (11), the operator receives a
///   DebugChunkValue for its own chunk (0, 0); every DebugChunkValue it
///   receives is subscription raids with a present, empty list (VarInt 0),
///   each chunk at most once. The non-operator gets none.
/// DETECTS: missing chunk debug values, resending unchanged values,
///   leaking to non-operators.
async fn raid_chunk_values(b: &Backend) {
    let (o, p) = setup(b, "RaidOp", "RaidPeer", &[]).await;
    let (mo, mp) = (o.mark(), p.mark());
    for c in [&o, &p] {
        let m = c.mark();
        c.send(debug_subscriptions(&[SUB_RAIDS]));
        sync(b, c, m).await;
    }
    wait_events(b, &o, mo, 20, "raids value for chunk (0, 0)", |ev| {
        chunk_values(ev).iter().any(|x| x.0 == (0, 0))
    })
    .await;
    idle(b, 10).await;
    let vals = chunk_values(&o.events_since(mo));
    assert!(
        vals.iter()
            .all(|(_, sub, v)| *sub == SUB_RAIDS && v.as_deref() == Some(&[0u8][..])),
        "raids values {vals:?}"
    );
    let mut chunks: Vec<_> = vals.iter().map(|x| x.0).collect();
    let n = chunks.len();
    chunks.sort();
    chunks.dedup();
    assert_eq!(chunks.len(), n, "each chunk value sent once: {vals:?}");
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

dual! {
    debug_neighbor_updates_events_reach_only_operators => neighbor_update_events();
    debug_poi_block_values_on_add_and_remove => poi_block_values();
    debug_goal_selectors_entity_value_for_noai_pig => goal_selector_entity_values();
    debug_raids_chunk_values_empty_per_tracked_chunk => raid_chunk_values();
}
