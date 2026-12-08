//! Debug values of bees, breezes, bee hives and entity/block intersections
//! (`world::edge_wres_dbg_mobs`). Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - Entity values: `util/debug/TrackingDebugSynchronizer.java`
//!   `SourceSynchronizer` registers an entity's `registerDebugValues`
//!   sources when it is tracked and sends a value only when it differs from
//!   the last one sent (`ValueSource.pollUpdate`); the initial send happens
//!   on pairing (`startTrackingEntity`). A value that never changes is sent
//!   once (as `edge_waudit_net_debug::debug_goal_selectors_*` shows).
//! - `world/entity/animal/bee/Bee.java` 694-699: `bees` =
//!   `DebugBeeInfo(hivePos, savedFlowerPos, getTravellingTicks(),
//!   getBlacklistedHives())`; `readAdditionalSaveData` 220-230 reads
//!   `hive_pos` / `flower_pos` (`BlockPos.CODEC`, int array); travelling
//!   ticks and the blacklist belong to `BeeGoToHiveGoal` /
//!   `BeeGoToKnownFlowerGoal`, which never run with NoAI
//!   (`LivingEntity.aiStep` → `serverAiStep` only when `isEffectiveAi`);
//!   `Bee.aiStep` 487-489 drops the hive only when it is not a valid
//!   beehive block entity (`isHiveValid`).
//!   `util/debug/DebugBeeInfo.java`: optional BlockPos, optional BlockPos,
//!   VarInt, list of BlockPos.
//! - `world/entity/monster/breeze/Breeze.java` 291-296: `breezes` =
//!   `DebugBreezeInfo(ATTACK_TARGET entity id, BREEZE_JUMP_TARGET)` from the
//!   brain, which is ticked only by `customServerAiStep` (never with NoAI);
//!   `DebugBreezeInfo`: optional VarInt, optional BlockPos.
//! - `world/level/block/entity/BeehiveBlockEntity.java` 315-319: `bee_hives`
//!   = `DebugHiveInfo.pack`: block, `getOccupantCount` (stored bees, read
//!   from `bees` in `loadAdditional` 276-281), `honey_level` state,
//!   `isSedated` = `CampfireBlock.isSmokeyPos` (217-233: a lit campfire up
//!   to 5 blocks below). `DebugHiveInfo`: registry(BLOCK) VarInt, VarInt,
//!   VarInt, bool. Occupants leave only after `ticksInHive >
//!   minTicksInHive` (`BeeData.tick` 425).
//! - `world/entity/Entity.java` `checkInsideBlocks` 1410-1484 and
//!   `debugBlockIntersection` 1491-1504: while anyone subscribes to
//!   `entity_block_intersections`, every block the entity's deflated
//!   (1e-5) box intersects in a tick's movement is sent as a
//!   `DebugBlockValue`: air → IN_AIR (2); otherwise IN_FLUID (1) when the
//!   fluid AABB is hit, else IN_BLOCK (0) when the entity-inside shape is
//!   hit (`BlockBehaviour.getEntityInsideCollisionShape` default
//!   `Shapes.block()`, which counts as hit by identity). A NoAI mob does not
//!   travel, but `LivingEntity.aiStep` 3322-3324 still runs
//!   `applyEffectsFromBlocks`, whose movement list is then
//!   `Movement(oldPosition, position)` (`Entity.applyEffectsFromBlocks`
//!   984-995). `DebugEntityBlockIntersection`: `idMapper` VarInt.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::vanilla;

use super::edge_cmds_support::{idle, run_key, wait_events};
use super::edge_wres_dbg_support::*;
use super::edge_wres_support::dual_with;

/// VANILLA: module docs (`Bee.registerDebugValues`, `DebugBeeInfo`).
/// EXPECT: with a beehive at (3, 64, 8), a NoAI bee summoned with
///   `hive_pos` (3, 64, 8) and `flower_pos` (7, 64, 8) gets exactly one
///   DebugEntityValue(bees): present, hive present (3, 64, 8), flower
///   present (7, 64, 8), travelling ticks 0, no blacklisted hives; a plain
///   NoAI bee gets exactly one value with neither position, 0 and an empty
///   list. Both stay single values over 30 more ticks (the hive is valid,
///   so the 20-tick hive check keeps it). The non-operator gets nothing.
/// DETECTS: missing bee debug values, positions not read from NBT, hive
///   dropped although valid, values resent unchanged, leaks to non-ops.
async fn bee_values(b: &Backend) {
    let (o, p) = setup(b, "BeeOp", "BeePeer", &[SUB_BEES]).await;
    run_key(
        b,
        &o,
        "setblock 3 64 8 minecraft:beehive",
        "commands.setblock.success",
    )
    .await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(
        b,
        &o,
        "summon minecraft:bee 5.5 64 6.5 {NoAI:1b,hive_pos:[I;3,64,8],flower_pos:[I;7,64,8]}",
        "commands.summon.success",
    )
    .await;
    run_key(
        b,
        &o,
        "summon minecraft:bee 8.5 64 4.5 {NoAI:1b}",
        "commands.summon.success",
    )
    .await;
    let ev = wait_events(b, &o, mo, 40, "bees values for both bees", |ev| {
        entity_values(ev).iter().filter(|v| v.1 == SUB_BEES).count() >= 2
    })
    .await;
    idle(b, 30).await;
    let ev_all = o.events_since(mo);
    let bee = vanilla::entity_type("bee");
    let bees: Vec<i32> = ev_all
        .iter()
        .filter_map(|e| match e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::AddEntity { id, kind, .. }
                if kind == bee =>
            {
                Some(id)
            }
            _ => None,
        })
        .collect();
    assert_eq!(bees.len(), 2, "two bee AddEntity:\n{}", fmt_events(&ev));
    let mut with_hive = Wr::default();
    with_hive
        .bool(true)
        .block_pos([3, 64, 8])
        .bool(true)
        .block_pos([7, 64, 8])
        .varint(0)
        .varint(0);
    let plain = vec![0u8, 0, 0, 0];
    let mut vals = entity_values(&ev_all);
    vals.sort_by_key(|v| v.0);
    assert_eq!(
        vals,
        vec![
            (bees[0], SUB_BEES, Some(with_hive.0.clone())),
            (bees[1], SUB_BEES, Some(plain)),
        ],
        "bees values:\n{}",
        fmt_events(&ev_all)
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

/// VANILLA: module docs (`Breeze.registerDebugValues`, `DebugBreezeInfo`).
/// EXPECT: a NoAI breeze summoned at (3.5, 64, 10.5) gets exactly one
///   DebugEntityValue(breezes) over 30 ticks: present, no attack target,
///   no jump target (bytes 0, 0). The non-operator gets nothing.
/// DETECTS: missing breeze debug values, memories reported without a brain
///   tick, values resent unchanged, leaks to non-operators.
async fn breeze_values(b: &Backend) {
    let (o, p) = setup(b, "BrzOp", "BrzPeer", &[SUB_BREEZES]).await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(
        b,
        &o,
        "summon minecraft:breeze 3.5 64 10.5 {NoAI:1b}",
        "commands.summon.success",
    )
    .await;
    wait_events(b, &o, mo, 40, "breezes value", |ev| {
        entity_values(ev).iter().any(|v| v.1 == SUB_BREEZES)
    })
    .await;
    idle(b, 30).await;
    let ev = o.events_since(mo);
    let breeze =
        added(&ev, "breeze").unwrap_or_else(|| panic!("breeze AddEntity:\n{}", fmt_events(&ev)));
    assert_eq!(
        entity_values(&ev),
        vec![(breeze, SUB_BREEZES, Some(vec![0u8, 0]))],
        "breezes values:\n{}",
        fmt_events(&ev)
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

fn hive(block: &str, occupants: i32, honey: i32, sedated: bool) -> Vec<u8> {
    let mut w = Wr::default();
    w.varint(vanilla::block_id(block))
        .varint(occupants)
        .varint(honey)
        .bool(sedated);
    w.0
}

/// VANILLA: module docs (`BeehiveBlockEntity.registerDebugValues`,
///   `DebugHiveInfo.pack`, `CampfireBlock.isSmokeyPos`).
/// EXPECT: exactly one DebugBlockValue(bee_hives) per hive over 30 ticks:
///   (6, 64, 6) `beehive[honey_level=3]` with one stored bee
///   (`min_ticks_in_hive` 1000000) → (beehive, 1, 3, false);
///   (8, 64, 6) `bee_nest` → (bee_nest, 0, 0, false);
///   (10, 65, 6) `beehive` above a lit campfire placed first →
///   (beehive, 0, 0, true). The non-operator gets nothing.
/// DETECTS: missing hive values, wrong block id, occupants or honey level,
///   smoke not detected, values resent unchanged, leaks to non-operators.
async fn bee_hive_values(b: &Backend) {
    let (o, p) = setup(b, "HiveOp", "HivePeer", &[SUB_BEE_HIVES]).await;
    run_key(
        b,
        &o,
        "setblock 10 64 6 minecraft:campfire",
        "commands.setblock.success",
    )
    .await;
    let (mo, mp) = (o.mark(), p.mark());
    run_key(
        b,
        &o,
        "setblock 6 64 6 minecraft:beehive[honey_level=3]{bees:[{entity_data:{id:\"minecraft:bee\"},ticks_in_hive:0,min_ticks_in_hive:1000000}]}",
        "commands.setblock.success",
    )
    .await;
    run_key(
        b,
        &o,
        "setblock 8 64 6 minecraft:bee_nest",
        "commands.setblock.success",
    )
    .await;
    run_key(
        b,
        &o,
        "setblock 10 65 6 minecraft:beehive",
        "commands.setblock.success",
    )
    .await;
    wait_events(b, &o, mo, 40, "bee_hives values for three hives", |ev| {
        block_values(ev)
            .iter()
            .filter(|v| v.1 == SUB_BEE_HIVES)
            .count()
            >= 3
    })
    .await;
    idle(b, 30).await;
    let ev = o.events_since(mo);
    let mut vals = block_values(&ev);
    vals.sort_by_key(|v| v.0);
    assert_eq!(
        vals,
        vec![
            (
                [6, 64, 6],
                SUB_BEE_HIVES,
                Some(hive("beehive", 1, 3, false))
            ),
            (
                [8, 64, 6],
                SUB_BEE_HIVES,
                Some(hive("bee_nest", 0, 0, false))
            ),
            (
                [10, 65, 6],
                SUB_BEE_HIVES,
                Some(hive("beehive", 0, 0, true))
            ),
        ],
        "bee_hives values:\n{}",
        fmt_events(&ev)
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

/// VANILLA: module docs (`Entity.checkInsideBlocks`,
///   `debugBlockIntersection`).
/// EXPECT: three NoAI pigs (width 0.9, height 0.9) standing on the grass at
///   y 64, each inside one block: (3.5, 64, 6.5) in air, (6.5, 64, 6.5) in
///   `short_grass`, (9.5, 64, 6.5) in a water source enclosed by glass.
///   Over 20 ticks the operator receives entity_block_intersections
///   values at (3, 64, 6), (6, 64, 6) and (9, 64, 6) only (no other
///   position in x 2..11, y 62..66, z 4..9), each one present with IN_AIR
///   (2), IN_BLOCK (0) and IN_FLUID (1) respectively. The non-operator
///   gets nothing.
/// DETECTS: missing intersection values, wrong classification (fluid over
///   block priority, air), boxes not deflated (neighbour or floor blocks
///   reported), leaks to non-operators.
/// LIMITS: the value is re-sent every tick (no change filter), so the
///   test checks the set of (position, value) pairs, not a count.
async fn entity_block_intersection_values(b: &Backend) {
    let (o, p) = setup(b, "EbiOp", "EbiPeer", &[]).await;
    run_key(
        b,
        &o,
        "setblock 6 64 6 minecraft:short_grass",
        "commands.setblock.success",
    )
    .await;
    run_key(
        b,
        &o,
        "fill 8 64 5 10 64 7 minecraft:glass",
        "commands.fill.success",
    )
    .await;
    run_key(
        b,
        &o,
        "setblock 9 64 6 minecraft:water",
        "commands.setblock.success",
    )
    .await;
    for x in ["3.5", "6.5", "9.5"] {
        run_key(
            b,
            &o,
            &format!("summon minecraft:pig {x} 64 6.5 {{NoAI:1b}}"),
            "commands.summon.success",
        )
        .await;
    }
    let (mo, mp) = (o.mark(), p.mark());
    for c in [&o, &p] {
        let m = c.mark();
        c.send(super::edge_waudit_net_support::debug_subscriptions(&[
            SUB_ENTITY_BLOCK_INTERSECTIONS,
        ]));
        super::edge_waudit_net_support::sync(b, c, m).await;
    }
    let want = [
        ([3, 64, 6], vec![2u8]),
        ([6, 64, 6], vec![0u8]),
        ([9, 64, 6], vec![1u8]),
    ];
    wait_events(
        b,
        &o,
        mo,
        40,
        "intersection values for the three pigs",
        |ev| {
            let vals = block_values(ev);
            want.iter().all(|(pos, _)| vals.iter().any(|v| v.0 == *pos))
        },
    )
    .await;
    idle(b, 20).await;
    let ev = o.events_since(mo);
    let mut seen: Vec<([i32; 3], i32, Option<Vec<u8>>)> = block_values(&ev)
        .into_iter()
        .filter(|(pos, _, _)| {
            (2..=11).contains(&pos[0]) && (62..=66).contains(&pos[1]) && (4..=9).contains(&pos[2])
        })
        .collect();
    seen.sort();
    seen.dedup();
    let expect: Vec<_> = want
        .iter()
        .map(|(pos, v)| (*pos, SUB_ENTITY_BLOCK_INTERSECTIONS, Some(v.clone())))
        .collect();
    assert_eq!(
        seen,
        expect,
        "distinct intersection values near the pigs:\n{}",
        fmt_events(&ev)
    );
    assert_peer_silent(&p, mp);
    o.assert_healthy();
}

dual_with! {
    debug_bees_values_for_noai_bees_with_and_without_hive => bee_values() [StockOptions::default()];
    debug_breezes_value_for_noai_breeze_has_no_targets => breeze_values() [StockOptions::default()];
    debug_bee_hives_values_occupants_honey_and_smoke => bee_hive_values() [StockOptions::default()];
    debug_entity_block_intersections_air_block_fluid => entity_block_intersection_values() [StockOptions::default()];
}
