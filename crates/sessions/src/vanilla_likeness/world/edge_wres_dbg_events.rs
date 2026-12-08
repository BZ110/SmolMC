//! Debug values of game event listeners and debug events for game events
//! (`world::edge_wres_dbg_events`). Status: awaiting independent
//! validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/gameevent/EuclideanGameEventListenerRegistry.java`
//!   `register` 40-48 → `sendDebugInfo` 50-70: while anyone subscribes to
//!   `game_event_listeners`, every listener registration sends
//!   `DebugGameEventListenerInfo(listener.getListenerRadius())` as a
//!   DebugBlockValue at a `BlockPositionSource` position, or as a
//!   DebugEntityValue for an `EntityPositionSource` entity (to players
//!   tracking it). `DebugGameEventListenerInfo`: VarInt radius.
//! - Radii: `SculkSensorBlockEntity.VibrationUser.getListenerRadius` 8
//!   (95-97), `CalibratedSculkSensorBlockEntity` 16 (33-35); `Allay` has
//!   two dynamic listeners (`Allay.updateDynamicGameEventListener`
//!   366-373: the vibration listener, radius
//!   `VIBRATION_EVENT_LISTENER_RANGE` 16, then the `JukeboxListener` with
//!   `GameEvent.JUKEBOX_PLAY.notificationRadius()` 10, `GameEvent.java` 48).
//! - `world/level/gameevent/DynamicGameEventListener.java` `add` = `move`
//!   34-47: (re-)registers only when the listener's section changes.
//!   `ServerLevel.EntityCallbacks.onTrackingStart` first runs
//!   `ChunkMap.addEntity` (pairing with every player in range, 1278-1291)
//!   and last `updateDynamicGameEventListener(add)` (2099), so a summoned
//!   allay's two values reach a player that already tracks it;
//!   `onSectionChange` (2135-2137) runs `move`.
//! - `world/level/gameevent/GameEventDispatcher.java` `post` 24-63: the
//!   DebugEvent(`game_events`, `DebugGameEventInfo(event, position)`) is
//!   broadcast to players tracking the source block only if at least one
//!   listener was in range (`applicable`).
//!   `EuclideanGameEventListenerRegistry.getPostableListenerPosition`
//!   124-135: in range iff `BlockPos.containing(listener).distSqr(
//!   BlockPos.containing(source)) <= radius²`. `BlockItem.place` 96 posts
//!   `BLOCK_PLACE` at `Vec3.atCenterOf(pos)` (`LevelAccessor.gameEvent`
//!   93-95). `DebugGameEventInfo`: `holderRegistry(GAME_EVENT)` VarInt
//!   (block_place = 8, `GameEvent.java` order), `Vec3.STREAM_CODEC` three
//!   doubles.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::vanilla;

use super::edge_cmds_support::{idle, run_key, wait_events};
use super::edge_wres_dbg_support::*;
use super::edge_wres_support::dual_with;

/// VANILLA: module docs (`sendDebugInfo`, listener radii,
///   `DynamicGameEventListener.move`).
/// EXPECT: `setblock` of a sculk sensor at (4, 64, 9) and a calibrated
///   sculk sensor at (6, 64, 9) → exactly DebugBlockValue
///   (game_event_listeners) (4, 64, 9) radius 8 and (6, 64, 9) radius 16.
///   A NoAI allay summoned at (12.5, 64, 9.5) → DebugEntityValue radius 16
///   then 10 for the allay; teleported to (20.5, 64, 9.5) (section x 0 → 1)
///   → 16 then 10 again; teleported to (21.5, 64, 9.5) (same section) →
///   nothing. Exactly these four entity values. The non-operator gets
///   nothing.
/// DETECTS: missing listener values, wrong radii, values on moves within a
///   section, missing re-registration on a section change, leaks to
///   non-operators.
async fn listener_values(b: &Backend) {
    let (o, p) = setup(b, "GelOp", "GelPeer", &[SUB_GAME_EVENT_LISTENERS]).await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(
        b,
        &o,
        "setblock 4 64 9 minecraft:sculk_sensor",
        "commands.setblock.success",
    )
    .await;
    run_key(
        b,
        &o,
        "setblock 6 64 9 minecraft:calibrated_sculk_sensor",
        "commands.setblock.success",
    )
    .await;
    wait_events(b, &o, mo, 20, "two listener block values", |ev| {
        block_values(ev).len() >= 2
    })
    .await;
    idle(b, 5).await;
    let ev = o.events_since(mo);
    assert_eq!(
        block_values(&ev),
        vec![
            ([4, 64, 9], SUB_GAME_EVENT_LISTENERS, Some(vec![8u8])),
            ([6, 64, 9], SUB_GAME_EVENT_LISTENERS, Some(vec![16u8])),
        ],
        "sensor listener values:\n{}",
        fmt_events(&ev)
    );
    let m = o.mark();
    run_key(
        b,
        &o,
        "summon minecraft:allay 12.5 64 9.5 {NoAI:1b}",
        "commands.summon.success",
    )
    .await;
    wait_events(b, &o, m, 20, "allay listener values", |ev| {
        entity_values(ev).len() >= 2
    })
    .await;
    run_key(
        b,
        &o,
        "tp @e[type=minecraft:allay,limit=1] 20.5 64 9.5",
        "commands.teleport.success.location.single",
    )
    .await;
    wait_events(
        b,
        &o,
        m,
        20,
        "allay listener values after a section change",
        |ev| entity_values(ev).len() >= 4,
    )
    .await;
    run_key(
        b,
        &o,
        "tp @e[type=minecraft:allay,limit=1] 21.5 64 9.5",
        "commands.teleport.success.location.single",
    )
    .await;
    idle(b, 5).await;
    let ev = o.events_since(m);
    let allay =
        added(&ev, "allay").unwrap_or_else(|| panic!("allay AddEntity:\n{}", fmt_events(&ev)));
    let v = |r: u8| (allay, SUB_GAME_EVENT_LISTENERS, Some(vec![r]));
    assert_eq!(
        entity_values(&ev),
        vec![v(16), v(10), v(16), v(10)],
        "allay listener values (summon, section change, same-section move):\n{}",
        fmt_events(&ev)
    );
    assert!(
        block_values(&ev).is_empty(),
        "no block values for an entity listener:\n{}",
        fmt_events(&ev)
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

/// Decoded `game_events` debug events: (game event id, position).
fn game_events(ev: &[crate::vanilla_likeness::harness::Event]) -> Vec<(i32, [f64; 3])> {
    debug_events(ev)
        .into_iter()
        .filter(|(sub, _)| *sub == SUB_GAME_EVENTS)
        .map(|(_, v)| {
            let mut r = Rd::new(&v);
            let id = r.varint().unwrap();
            let pos = [r.f64().unwrap(), r.f64().unwrap(), r.f64().unwrap()];
            r.finish().unwrap();
            (id, pos)
        })
        .collect()
}

/// Places stone on top of the grass at `(x, 63, z)` with a real UseItemOn
/// and waits for the block to arrive.
async fn place_stone(
    b: &Backend,
    o: &crate::vanilla_likeness::harness::Client,
    x: i32,
    z: i32,
    seq: i32,
) {
    let m = o.mark();
    o.send(out::use_item_on(
        0,
        [x, 63, z],
        1,
        [0.5, 1.0, 0.5],
        false,
        seq,
    ));
    let stone = vanilla::default_state("stone");
    wait_events(b, o, m, 20, "placed stone (BlockUpdate)", |ev| {
        ev.iter().any(|e| {
            matches!(e.pkt, crate::vanilla_likeness::harness::packets::Cb::BlockUpdate { pos, state }
                if pos == [x, 64, z] && state == stone)
        })
    })
    .await;
}

/// VANILLA: module docs (`GameEventDispatcher.post`,
///   `getPostableListenerPosition`, `BlockItem.place`).
/// EXPECT: with only a sculk sensor (radius 8) at (10, 64, 2): placing
///   stone at (1, 64, 2) (block distance² 81 > 64) sends no game_events
///   debug event; placing stone at (2, 64, 2) (distance² 64) sends a
///   DebugEvent(game_events) whose first entry is block_place (8) at
///   (2.5, 64.5, 2.5), and block_place appears exactly once. The
///   non-operator gets nothing.
/// DETECTS: missing game event debug events, events broadcast without a
///   listener in range, an off-by-one radius, wrong event id or position,
///   leaks to non-operators.
/// LIMITS: the sensor may then emit its own events (tendrils clicking,
///   activation); only the block_place event is pinned.
async fn game_event_events(b: &Backend) {
    let (o, p) = setup(b, "GevOp", "GevPeer", &[SUB_GAME_EVENTS]).await;
    run_key(
        b,
        &o,
        "setblock 10 64 2 minecraft:sculk_sensor",
        "commands.setblock.success",
    )
    .await;
    run_key(
        b,
        &o,
        "give @s minecraft:stone 64",
        "commands.give.success.single",
    )
    .await;
    idle(b, 5).await;
    let (mo, mp) = (o.mark(), p.mark());
    place_stone(b, &o, 1, 2, 7101).await;
    idle(b, 5).await;
    let ev = o.events_since(mo);
    assert_eq!(
        game_events(&ev),
        vec![],
        "placement 9 blocks from the only listener must send no game event:\n{}",
        fmt_events(&ev)
    );
    let m = o.mark();
    place_stone(b, &o, 2, 2, 7102).await;
    wait_events(b, &o, m, 20, "game_events debug event", |ev| {
        !game_events(ev).is_empty()
    })
    .await;
    idle(b, 5).await;
    let ev = o.events_since(m);
    let got = game_events(&ev);
    let place = game_event_id("block_place");
    assert_eq!(
        got.first(),
        Some(&(place, [2.5, 64.5, 2.5])),
        "first game event:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        got.iter().filter(|e| e.0 == place).count(),
        1,
        "exactly one block_place: {got:?}"
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

dual_with! {
    debug_game_event_listeners_sensor_radii_and_allay_section_moves => listener_values() [StockOptions::default()];
    debug_game_events_only_with_a_listener_in_range_8_vs_9 => game_event_events() [StockOptions::default()];
}
