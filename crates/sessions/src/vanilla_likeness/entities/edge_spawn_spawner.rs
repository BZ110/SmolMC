//! Monster spawners placed with `/setblock ... spawner{...}`: Delay and the
//! fixed (Min = Max) period, the default [200, 800) delay bound, the
//! 16-block player activation range, SpawnCount and MaxNearbyEntities, and
//! the per-spawn packets (Awaiting validation).
//!
//! Armor stands are used where counts matter: an `ArmorStand` is not a
//! `Mob`, so `BaseSpawner.serverTick` skips `checkSpawnObstruction` and
//! every attempt at a fixed `Pos` succeeds, and it has no spawn placement
//! (`SpawnPlacements.checkSpawnRules`: no data → true). `world::
//! edge_waudit_net_rules` already covers `spawner_blocks_work` and the
//! one-mob-per-fixed-position obstruction.
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::vanilla;

/// `LevelEvent` id of `level.levelEvent(2004, pos, 0)` (spawner smoke).
const SPAWNER_SMOKE: i32 = 2004;

fn spawner_cmd(at: [i32; 3], fields: &str) -> String {
    format!(
        "setblock {} {} {} minecraft:spawner{{{fields}}}",
        at[0], at[1], at[2]
    )
}

fn stand_data(pos: [f64; 3]) -> String {
    format!(
        "SpawnData:{{entity:{{id:\"minecraft:armor_stand\",Pos:[{:?}d,{:?}d,{:?}d],NoGravity:1b}}}}",
        pos[0], pos[1], pos[2]
    )
}

/// Places a spawner with the operator's `/setblock` and returns the reply
/// tick (the spawner's first `serverTick` is the next tick) and the mark
/// before the command.
async fn place(
    b: &Backend,
    c: &crate::vanilla_likeness::harness::Client,
    at: [i32; 3],
    fields: &str,
) -> (u64, usize) {
    let m = c.mark();
    let cmd = spawner_cmd(at, fields);
    ok(b, c, &cmd, "commands.setblock.success").await;
    let t = msgs_at(&c.events_since(m))
        .first()
        .map(|(t, _)| *t)
        .unwrap();
    (t, m)
}

/// VANILLA: `world/level/BaseSpawner.java` `serverTick` (player near,
///   spawners enabled): `spawnDelay > 0` → decrement; at 0 run
///   `spawnCount` attempts; a cycle that spawned calls `delay()`:
///   `spawnDelay = minSpawnDelay` when `max <= min`, and
///   `broadcastEvent(level, pos, 1)` → `ServerLevel.blockEvent` (queued,
///   sent in the next tick's `runBlockEvents`: BlockEvent(pos, 1, 0,
///   spawner)). Each spawned entity: `level.levelEvent(2004, pos, 0)` in the
///   same tick. `load`: `Delay` short, `MinSpawnDelay` / `MaxSpawnDelay` /
///   `SpawnCount` ints.
/// EXPECT: Delay 3, Min = Max 7, SpawnCount 1, armor stand at fixed Pos
///   (3.5, 66.0, 5.5): AddEntity at +4, +12, +20 after the setblock reply
///   (Delay + 1, then period Min + 1 = 8), LevelEvent 2004 at (3, 64, 5)
///   data 0 at those ticks, BlockEvent (1, 0, spawner) at +5, +13, +21.
/// DETECTS: off-by-one delays, a period of Min instead of Min + 1, missing
///   smoke or spawner block events.
async fn spawner_delay_then_fixed_period(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let at = [3, 64, 5];
    let (t0, m) = place(
        b,
        &c,
        at,
        &format!(
            "Delay:3s,MinSpawnDelay:7,MaxSpawnDelay:7,SpawnCount:1,{}",
            stand_data([3.5, 66.0, 5.5])
        ),
    )
    .await;
    b.tick(21).await;
    let ev = c.events_since(m);
    let rel = |t: u64| t.saturating_sub(t0);
    let stands: Vec<(u64, [f64; 3])> = adds_of(&ev, "armor_stand")
        .into_iter()
        .map(|(t, _, p)| (rel(t), p))
        .collect();
    let smoke: Vec<(u64, [i32; 3], i32)> = level_events(&ev, SPAWNER_SMOKE)
        .into_iter()
        .map(|(t, p, d)| (rel(t), p, d))
        .collect();
    let spawner = vanilla::block_id("spawner");
    let blocks: Vec<(u64, u8, u8, i32)> = block_events(&ev, at)
        .into_iter()
        .map(|(t, b0, b1, blk)| (rel(t), b0, b1, blk))
        .collect();
    let p = [3.5, 66.0, 5.5];
    assert_eq!(
        stands,
        vec![(4, p), (12, p), (20, p)],
        "armor stands (tick after setblock, pos)\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        smoke,
        vec![(4, at, 0), (12, at, 0), (20, at, 0)],
        "LevelEvent 2004 per spawn"
    );
    assert_eq!(
        blocks,
        vec![(5, 1, 0, spawner), (13, 1, 0, spawner), (21, 1, 0, spawner)],
        "spawner BlockEvent(1, 0) one tick after each spawning cycle"
    );
    c.assert_healthy();
}

/// VANILLA: `BaseSpawner.delay` without Min/Max (defaults 200 / 800):
///   `spawnDelay = 200 + random.nextInt(600)` ∈ [200, 799], so after a
///   spawn at tick T no further spawn happens before T + 201.
/// EXPECT: Delay 0 → one armor stand at +1; none more in the next 200
///   ticks.
/// DETECTS: default delays shorter than 200 ticks, Delay 0 waiting a cycle.
/// LIMITS: the exact second spawn tick is random and not asserted.
async fn spawner_default_delay_lower_bound(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let (t0, m) = place(
        b,
        &c,
        [3, 64, 5],
        &format!("Delay:0s,SpawnCount:1,{}", stand_data([3.5, 66.0, 5.5])),
    )
    .await;
    b.tick(1).await;
    b.tick_bulk(200).await;
    let ev = c.events_since(m);
    let stands: Vec<u64> = adds_of(&ev, "armor_stand")
        .into_iter()
        .map(|(t, _, _)| t - t0)
        .collect();
    assert_eq!(
        stands,
        vec![1],
        "default delay: first stand at +1, then nothing for 200 ticks\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `BaseSpawner.isNearPlayer` →
///   `EntityGetter.hasNearbyAlivePlayer(x + 0.5, y + 0.5, z + 0.5, 16)`:
///   true iff a non-spectator living player has `distanceToSqr < 16²`
///   (strict). Player at (0.51, 64.0, 0.5): spawner A at (16, 64, 0),
///   centre (16.5, 64.5, 0.5): 15.99² + 0.5² = 255.93 < 256 → active;
///   spawner B at (-16, 64, 0), centre (-15.5, 64.5, 0.5): 16.01² + 0.25 =
///   256.57 → inactive. Both Delay 0, Min = Max 200, armor stand at a fixed
///   Pos.
/// EXPECT: A spawns its stand one tick after its setblock reply (and its
///   BlockEvent follows a tick later); B spawns nothing and sends no
///   BlockEvent in 20 ticks.
/// DETECTS: a non-strict or rounded range check, horizontal-only distance,
///   range off by the 0.5 centre offset.
async fn spawner_activation_range_boundary(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    b.move_player(&c, OP, [0.51, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    let far = [-16, 64, 0];
    let near = [16, 64, 0];
    let (_, m) = place(
        b,
        &c,
        far,
        &format!(
            "Delay:0s,MinSpawnDelay:200,MaxSpawnDelay:200,SpawnCount:1,{}",
            stand_data([-15.5, 66.0, 0.5])
        ),
    )
    .await;
    let (t_near, _) = place(
        b,
        &c,
        near,
        &format!(
            "Delay:0s,MinSpawnDelay:200,MaxSpawnDelay:200,SpawnCount:1,{}",
            stand_data([16.5, 66.0, 0.5])
        ),
    )
    .await;
    b.tick(2).await;
    b.tick_bulk(18).await;
    let ev = c.events_since(m);
    let stands: Vec<(u64, [f64; 3])> = adds_of(&ev, "armor_stand")
        .into_iter()
        .map(|(t, _, p)| (t - t_near, p))
        .collect();
    let near_events: Vec<u64> = block_events(&ev, near)
        .into_iter()
        .map(|(t, ..)| t - t_near)
        .collect();
    let far_events = block_events(&ev, far);
    assert!(
        stands == vec![(1, [16.5, 66.0, 0.5])] && near_events == vec![2] && far_events.is_empty(),
        "range 16 (strict): only the spawner at 15.99 blocks runs (stand at +1, BlockEvent +2); got stands {stands:?}, near BlockEvents {near_events:?}, far BlockEvents {far_events:?}\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `BaseSpawner.serverTick`: before each of the `spawnCount`
///   attempts, the entities of the exact class inside the spawner's block
///   box inflated by `spawnRange` are counted; `nearBy >= maxNearbyEntities`
///   calls `delay()` and returns (BlockEvent, no spawn). Armor stands at a
///   fixed Pos never fail the collision check (`Entity.canBeCollidedWith`
///   false) and skip the mob obstruction check.
/// EXPECT: SpawnCount 3, MaxNearbyEntities 4, Delay 0, Min = Max 5: three
///   stands at +1, one at +7, none at +13 (cap), so exactly 4 stands and 4
///   LevelEvents 2004 in 15 ticks; BlockEvents at +2, +8, +14.
/// DETECTS: ignoring SpawnCount, checking the cap once per cycle instead of
///   per attempt, a cap that is never reached or overshot.
async fn spawner_count_and_nearby_cap(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let at = [3, 64, 5];
    let (t0, m) = place(
        b,
        &c,
        at,
        &format!(
            "Delay:0s,MinSpawnDelay:5,MaxSpawnDelay:5,SpawnCount:3,MaxNearbyEntities:4,{}",
            stand_data([3.5, 66.0, 5.5])
        ),
    )
    .await;
    b.tick(15).await;
    let ev = c.events_since(m);
    let stands: Vec<u64> = adds_of(&ev, "armor_stand")
        .into_iter()
        .map(|(t, _, _)| t - t0)
        .collect();
    let smoke: Vec<u64> = level_events(&ev, SPAWNER_SMOKE)
        .into_iter()
        .map(|(t, ..)| t - t0)
        .collect();
    let blocks: Vec<u64> = block_events(&ev, at)
        .into_iter()
        .map(|(t, ..)| t - t0)
        .collect();
    assert_eq!(
        (stands, smoke, blocks),
        (vec![1, 1, 1, 7], vec![1, 1, 1, 7], vec![2, 8, 14]),
        "(stand ticks, smoke ticks, BlockEvent ticks)\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: `BaseSpawner.serverTick` for a `Mob`: after
///   `tryAddFreshEntityWithPassengers`, `level.levelEvent(2004, pos, 0)`
///   and `mob.spawnAnim()` → `level.broadcastEntityEvent(this, 20)`
///   (`Mob.spawnAnim`, server side); a configured SpawnData (more than an
///   `id`) skips `finalizeSpawn`; `custom_spawn_rules` replace the
///   placement and `checkSpawnRules` checks; later attempts at the same Pos
///   are obstructed (`Mob.checkSpawnObstruction`).
/// EXPECT: pig spawner (Delay 0, Pos (3.5, 64.0, 8.5), NoAI): one pig at the
///   Pos at +1, its EntityEvent 20 at +1, LevelEvent 2004 at the spawner at
///   +1, BlockEvent at +2.
/// DETECTS: spawned mobs without the poof event or smoke, events sent for
///   the wrong position.
async fn spawner_mob_spawn_packets(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let at = [3, 64, 5];
    let (t0, m) = place(
        b,
        &c,
        at,
        "Delay:0s,MinSpawnDelay:200,MaxSpawnDelay:200,SpawnData:{entity:{id:\"minecraft:pig\",Pos:[3.5d,64.0d,8.5d],NoAI:1b},custom_spawn_rules:{}}",
    )
    .await;
    b.tick(3).await;
    let ev = c.events_since(m);
    let pigs: Vec<(u64, i32, [f64; 3])> = adds_of(&ev, "pig")
        .into_iter()
        .map(|(t, id, p)| (t - t0, id, p))
        .collect();
    assert!(
        pigs.len() == 1 && pigs[0].0 == 1 && pigs[0].2 == [3.5, 64.0, 8.5],
        "one pig at (3.5, 64.0, 8.5) one tick after setblock; got {pigs:?}\n{}",
        fmt_events(&ev)
    );
    let poof: Vec<(u64, i8)> = entity_events(&ev, pigs[0].1)
        .into_iter()
        .map(|(t, e)| (t - t0, e))
        .collect();
    let smoke: Vec<(u64, [i32; 3], i32)> = level_events(&ev, SPAWNER_SMOKE)
        .into_iter()
        .map(|(t, p, d)| (t - t0, p, d))
        .collect();
    let blocks: Vec<u64> = block_events(&ev, at)
        .into_iter()
        .map(|(t, ..)| t - t0)
        .collect();
    assert_eq!(
        (poof, smoke, blocks),
        (vec![(1, 20)], vec![(1, at, 0)], vec![2]),
        "(pig EntityEvents, LevelEvent 2004, spawner BlockEvents)\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

dual! {
    spawner_first_spawn_after_delay_then_every_min_plus_one_ticks => spawner_delay_then_fixed_period();
    spawner_default_delay_never_respawns_within_200_ticks => spawner_default_delay_lower_bound();
    spawner_player_range_is_strictly_below_sixteen_blocks => spawner_activation_range_boundary();
    spawner_spawn_count_and_max_nearby_entities_cap => spawner_count_and_nearby_cap();
    spawner_mob_spawn_sends_poof_entity_event_and_smoke => spawner_mob_spawn_packets();
}
