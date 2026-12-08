use super::util::*;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::vanilla;

// At standing eye height 1.62 above flat ground, a 45-degree pitch
// south hits the top of [0, 63, 2], just over 2 blocks away along the ray.
const SOURCE: [i32; 3] = [0, 64, 2];
const EAST_CELL: [i32; 3] = [1, 64, 2];

/// VANILLA: `world/item/BucketItem.java` `use` clips with Fluid.NONE for
/// a filled bucket. `emptyContents` starts a source adjacent to the hit
/// face. `WaterFluid.getTickDelay` returns 5 and `FlowingFluid.spreadToSides`
/// puts the first flowing level in a neighboring air cell over solid ground.
/// EXPECT: centered source and empty bucket, no side water before tick 5,
/// then level 1 water to its east.
/// DETECTS: fluid from a wrong ray or face, consuming the bucket itself,
/// missing scheduling or a shifted first spread.
#[tokio::test(start_paused = true)]
async fn water_bucket_source_spreads_sideways_after_five_ticks() {
    let (server, client) = setup("water_bucket").await;
    let mark = client.mark();
    client.send(out::use_item(0, 1, 0.0, 45.0));
    server.settle().await;
    server.tick(4).await;
    let source = vanilla::state("water", &[("level", "0")]);
    assert_eq!(
        block_at(&client, SOURCE),
        source,
        "source created by BucketItem ray cast:\n{}",
        show(&client.events_since(mark))
    );
    let held = client.st().inventory[36].clone();
    assert_eq!((held.name(), held.count), ("bucket", 1));
    assert_eq!(
        block_at(&client, EAST_CELL),
        vanilla::default_state("air"),
        "sideways flow before due tick"
    );
    server.tick(1).await;
    assert_eq!(
        block_at(&client, EAST_CELL),
        vanilla::state("water", &[("level", "1")]),
        "sideways flow at tick five:\n{}",
        show(&client.events_since(mark))
    );
    client.assert_healthy();
}

/// VANILLA: `LiquidBlock.neighborChanged` calls `shouldSpreadLiquid`.
/// Horizontal contact with water replaces a lava source with obsidian and
/// flowing lava with cobblestone, then sends level event 1501 at the lava.
/// EXPECT: the two input levels choose different solid blocks and produce
/// one event after BucketItem places adjacent water.
/// DETECTS: merging both branches, wrong converted cell or omitted fizz.
async fn adjacent_water_cools_lava(level: &str, cooled: &str) {
    let (server, client, watcher) = setup_with_watcher("water_bucket").await;
    server
        .fixture_block(EAST_CELL, "lava", &[("level", level)])
        .await;
    server.tick(1).await;
    assert_eq!(
        block_at(&client, EAST_CELL),
        vanilla::state("lava", &[("level", level)])
    );
    let mark = watcher.mark();
    client.send(out::use_item(0, 1, 0.0, 45.0));
    server.settle().await;
    server.tick(1).await;
    let events = watcher.events_since(mark);
    assert_eq!(
        block_at(&watcher, EAST_CELL),
        vanilla::default_state(cooled),
        "lava level {level} touching water:\n{}",
        show(&events)
    );
    assert_eq!(
        block_at(&watcher, SOURCE),
        vanilla::state("water", &[("level", "0")])
    );
    let fizz: Vec<_> = events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::LevelEvent {
                kind: 1501,
                pos,
                data: 0,
                global: false,
            } => Some(pos),
            _ => None,
        })
        .collect();
    assert_eq!(
        fizz,
        [EAST_CELL],
        "fizz emitted at the solidified lava:\n{}",
        show(&events)
    );
    client.assert_healthy();
    watcher.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn water_next_to_lava_source_makes_obsidian_and_fizzes() {
    adjacent_water_cools_lava("0", "obsidian").await;
}

#[tokio::test(start_paused = true)]
async fn water_next_to_flowing_lava_makes_cobblestone_and_fizzes() {
    adjacent_water_cools_lava("1", "cobblestone").await;
}

/// VANILLA: `world/level/material/LavaFluid.java` `getTickDelay` returns `30`
/// in non-ultrawarm dimensions (overworld) and `getDropOff` returns `2`.
/// EXPECT: lava bucket placement places `lava[level=0]` at `SOURCE`, does not
///   spread to `EAST_CELL` through tick 29, and places `lava[level=2]` at tick 30.
/// DETECTS: using water delay (5 ticks) or dropOff 1 (level 1) for overworld lava.
#[tokio::test(start_paused = true)]
async fn lava_bucket_spreads_sideways_after_thirty_ticks_in_overworld() {
    let (server, client) = setup("lava_bucket").await;
    let mark = client.mark();
    client.send(out::use_item(0, 1, 0.0, 45.0));
    server.settle().await;
    assert_eq!(
        block_at(&client, SOURCE),
        vanilla::state("lava", &[("level", "0")]),
        "lava source placed:\n{}",
        show(&client.events_since(mark))
    );
    server.tick(29).await;
    assert_eq!(
        block_at(&client, EAST_CELL),
        vanilla::default_state("air"),
        "lava must not spread sideways before tick 30"
    );
    server.tick(1).await;
    assert_eq!(
        block_at(&client, EAST_CELL),
        vanilla::state("lava", &[("level", "2")]),
        "overworld lava dropOff=2 should place level=2 at tick 30:\n{}",
        show(&client.events_since(mark))
    );
    client.assert_healthy();
}

/// VANILLA: `world/item/BucketItem.java` `use` clips with `Fluid.SOURCE_ONLY`:
/// an empty bucket collects a fluid source (`level=0`) into `water_bucket` and
/// sets the block to air, whereas flowing fluid (`level=1`) cannot be scooped.
/// EXPECT: scooping `water[level=0]` yields `water_bucket` and air; clicking
///   `water[level=1]` keeps `bucket` empty and water intact.
/// DETECTS: scooping flowing water or failing to empty source cell.
#[tokio::test(start_paused = true)]
async fn empty_bucket_scoops_water_source_and_not_flowing_water() {
    let (server, client) = setup("bucket").await;
    server
        .fixture_block(SOURCE, "water", &[("level", "0")])
        .await;
    server.tick(1).await;
    let mark = client.mark();
    client.send(out::use_item(0, 1, 0.0, 45.0));
    server.settle().await;
    server.tick(1).await;
    assert_eq!(
        block_at(&client, SOURCE),
        vanilla::default_state("air"),
        "source water scooped to air:\n{}",
        show(&client.events_since(mark))
    );
    let held = client.st().inventory[36].clone();
    assert_eq!((held.name(), held.count), ("water_bucket", 1));

    // Reset to empty bucket and flowing level=1 water: must NOT scoop.
    server
        .fixture_inventory(&client, &[(36, "bucket", 1)])
        .await;
    server
        .fixture_block(SOURCE, "water", &[("level", "1")])
        .await;
    server.tick(1).await;
    client.send(out::use_item(0, 2, 0.0, 45.0));
    server.settle().await;
    server.tick(1).await;
    assert_eq!(
        block_at(&client, SOURCE),
        vanilla::state("water", &[("level", "1")]),
        "flowing water must not be scooped"
    );
    assert_eq!(client.st().inventory[36].name(), "bucket");
    client.assert_healthy();
}

/// VANILLA: `WaterFluid.getDropOff` = `1` with max liquid level `7` (`FlowingFluid`):
/// on flat ground, water spreads outward from level 0 (`SOURCE`) through level 7
/// (7 blocks away) and stops before block 8.
/// EXPECT: after 45 ticks (7 × 5 = 35+ ticks), cells +1..=+7 east of `[0, 64, 2]`
///   have water levels `1..=7`, while `+8` remains `air`.
/// DETECTS: truncated flow distance, infinite spread, or wrong level progression.
#[tokio::test(start_paused = true)]
async fn water_reaches_distance_seven_and_stops_at_level_seven() {
    let (server, client) = setup("water_bucket").await;
    // Place stone walls north/south so channel behavior is clear, or open flat grass works too.
    client.send(out::use_item(0, 1, 0.0, 45.0));
    server.settle().await;
    server.tick(45).await;

    for dist in 1..=7 {
        let p = [SOURCE[0] + dist, SOURCE[1], SOURCE[2]];
        assert_eq!(
            block_at(&client, p),
            vanilla::state("water", &[("level", &dist.to_string())]),
            "expected water level {dist} at distance {dist}"
        );
    }
    let beyond = [SOURCE[0] + 8, SOURCE[1], SOURCE[2]];
    assert_eq!(
        block_at(&client, beyond),
        vanilla::default_state("air"),
        "water must stop at level 7 and not reach distance 8"
    );
    client.assert_healthy();
}

/// VANILLA: `WaterFluid.getTickDelay` returns a fixed `5` ticks and `getDropOff`
/// returns `1` (`FlowingFluid.spreadToSides`). Each flowing wave must arrive at
/// exact 5-tick multiples (`5 * dist`) with `level = dist`, never earlier and
/// never delayed by lighting work.
/// EXPECT: for every `dist` in `1..=7`, `[SOURCE.x + dist, 64, 2]` is still
///   `air` at tick `5 * dist - 1` and becomes `water[level=dist]` at tick
///   `5 * dist`, while `dist = 8` stays `air` at tick `40`.
/// DETECTS: fluid tick drift, per-step delay under lighting load (`FLU-cand`),
///   or non-uniform spread cadence.
#[tokio::test(start_paused = true)]
async fn water_spreads_one_level_every_five_ticks_through_distance_seven() {
    let (server, client) = setup("water_bucket").await;
    client.send(out::use_item(0, 1, 0.0, 45.0));
    server.settle().await;
    assert_eq!(
        block_at(&client, SOURCE),
        vanilla::state("water", &[("level", "0")]),
        "water source placed at tick 0"
    );
    for dist in 1..=7 {
        let cell = [SOURCE[0] + dist, SOURCE[1], SOURCE[2]];
        server.tick(4).await;
        assert_eq!(
            block_at(&client, cell),
            vanilla::default_state("air"),
            "distance {dist} must still be air at tick {} (before due tick {})",
            dist * 5 - 1,
            dist * 5
        );
        server.tick(1).await;
        assert_eq!(
            block_at(&client, cell),
            vanilla::state("water", &[("level", &dist.to_string())]),
            "distance {dist} must reach water[level={dist}] at exact tick {}",
            dist * 5
        );
    }
    server.tick(5).await;
    assert_eq!(
        block_at(&client, [SOURCE[0] + 8, SOURCE[1], SOURCE[2]]),
        vanilla::default_state("air"),
        "distance 8 must remain air at tick 40"
    );
    client.assert_healthy();
}

/// VANILLA: `WaterFluid.getTickDelay` is a fixed `5` ticks (`ServerLevel.tick`
/// runs scheduled fluid ticks synchronously inside the tick loop; lighting updates
/// never defer a scheduled fluid tick to a later game tick).
/// EXPECT: placing a `water_bucket` source at tick `t0`, then placing a `torch`
///   at tick `t0 + 4` and advancing ticks via `tick_no_light_wait` (without pausing
///   virtual time for background lighting jobs), still delivers `water[level=1]` at
///   `EAST_CELL` at exact `t_spread - t0 == 5` and reaches `dist=7` by `t0 + 35`.
/// DETECTS: `FLU-01` — async lighting jobs causing `WorldError::Busy` retries or
///   `pending` batch polling to delay fixed 5-tick water propagation past tick 5/35.
#[tokio::test(start_paused = true)]
async fn water_spread_is_not_delayed_by_concurrent_lighting() {
    let (server, client) = setup("water_bucket").await;
    server
        .fixture_inventory(&client, &[(36, "water_bucket", 1), (37, "torch", 8)])
        .await;
    let mark = client.mark();
    client.send(out::use_item(0, 1, 0.0, 45.0));
    server.settle().await;
    let t0 = server.now();
    assert_eq!(
        block_at(&client, SOURCE),
        vanilla::state("water", &[("level", "0")]),
        "water source placed at tick {t0}"
    );

    // Switch to torch and place a light-emitting block on every tick during
    // propagation while advancing virtual ticks without waiting on lighting.
    client.send(out::set_carried_item(1));
    server.settle().await;
    let mut seq = 2;
    for step in 1..=35 {
        if step % 5 == 4 {
            // Place a torch on tick 4, 9, 14, ... just before each 5-tick fluid wave.
            let x = -2 - (step / 5) as i32;
            client.send(out::use_item_on(
                0,
                [x, 63, 0],
                1,
                [0.5, 1.0, 0.5],
                false,
                seq,
            ));
            seq += 1;
        }
        server.tick_no_light_wait(1).await;
    }
    server.settle().await;

    let ev = client.events_since(mark);
    let water_lvl = |lvl: u8| vanilla::state("water", &[("level", &lvl.to_string())]);
    let first_tick_of = |pos: [i32; 3], want: i32| -> Option<u64> {
        ev.iter().find_map(|e| match &e.pkt {
            Cb::BlockUpdate { pos: p, state } if *p == pos && *state == want => Some(e.tick),
            Cb::SectionBlocks { updates } => updates
                .iter()
                .find_map(|(p, s)| (*p == pos && *s == want).then_some(e.tick)),
            _ => None,
        })
    };
    let t1 = first_tick_of(EAST_CELL, water_lvl(1))
        .unwrap_or_else(|| panic!("water[level=1] never reached EAST_CELL:\n{}", show(&ev)));
    let t7 = first_tick_of([SOURCE[0] + 7, SOURCE[1], SOURCE[2]], water_lvl(7));
    assert_eq!(
        t1 - t0,
        5,
        "first water spread wave must arrive at exact tick +5 even with concurrent lighting (got +{}, t7={t7:?})",
        t1 - t0
    );
    assert_eq!(
        t7.map(|t| t - t0),
        Some(35),
        "distance-7 water wave must arrive at exact tick +35 without lighting-induced drift (got {:?})",
        t7.map(|t| t - t0)
    );
    client.assert_healthy();
}

/// VANILLA: `world/entity/Entity.java` `updateFluidHeightAndDoFluidPushing` applies
/// `WATER_FLOW_SCALE = 0.014D` along the fluid's flow vector each tick.
/// EXPECT: a dropped `stone` item entity spawned inside flowing water moves
///   eastward (positive X) along the flow over 20 ticks.
/// DETECTS: static items ignoring water current.
#[tokio::test(start_paused = true)]
async fn flowing_water_pushes_dropped_item_entity_downstream() {
    let (server, client) = setup("stone").await;
    // Build a 1-wide eastbound channel at z=2, y=64 (stone walls at z=1 and z=3, x=0..=5).
    for x in -1..=5 {
        server.fixture_block([x, 64, 1], "stone", &[]).await;
        server.fixture_block([x, 64, 3], "stone", &[]).await;
    }
    server.fixture_block([-1, 64, 2], "stone", &[]).await;
    server
        .fixture_block([0, 64, 2], "water", &[("level", "0")])
        .await;
    server
        .fixture_block([1, 64, 2], "water", &[("level", "1")])
        .await;
    server
        .fixture_block([2, 64, 2], "water", &[("level", "2")])
        .await;
    // Stand just above [1, 64, 2] facing east (yaw -90, pitch 85) and drop stone.
    client.send_all(vec![
        out::move_pos_rot([1.5, 65.0, 2.5], -90.0, 85.0, false),
        out::client_tick_end(),
    ]);
    server.tick(1).await;
    let mark = client.mark();
    client.send(out::player_action(out::DROP_ITEM, [0; 3], 0, 0));
    server.settle().await;
    let item_kind = vanilla::entity_type("item");
    server
        .until(&client, 10, "dropped stone entity spawned", |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == item_kind))
        })
        .await;
    let item_id = client
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == item_kind => Some(id),
            _ => None,
        })
        .unwrap();
    let start_x = client.st().entities.get(&item_id).unwrap().pos[0];
    server.tick(25).await;
    let end_x = client
        .st()
        .entities
        .get(&item_id)
        .map(|e| e.pos[0])
        .unwrap_or(start_x);
    assert!(
        end_x > start_x + 0.3,
        "flowing water must push item downstream (+X): start_x={start_x}, end_x={end_x}"
    );
    client.assert_healthy();
}

/// VANILLA: `FlowingFluid.spreadTo` / `LiquidBlock.shouldSpreadLiquid`: water
/// flowing downward onto a `lava[level=0]` source converts the lava cell to `obsidian`.
/// EXPECT: water placed at `[2, 66, 0]` above `lava[level=0]` at `[2, 64, 0]`
///   solidifies `[2, 64, 0]` into `obsidian` within 15 ticks.
/// DETECTS: vertical water-onto-lava missing obsidian conversion.
#[tokio::test(start_paused = true)]
async fn falling_water_onto_lava_source_forms_obsidian() {
    let (server, client) = setup("hand").await;
    server
        .fixture_block([2, 64, 0], "lava", &[("level", "0")])
        .await;
    server
        .fixture_block([2, 66, 0], "water", &[("level", "0")])
        .await;
    server.tick(15).await;
    assert_eq!(
        block_at(&client, [2, 64, 0]),
        vanilla::default_state("obsidian"),
        "water falling onto lava source must form obsidian"
    );
    client.assert_healthy();
}
