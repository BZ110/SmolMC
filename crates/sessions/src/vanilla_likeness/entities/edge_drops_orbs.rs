//! Experience orbs end to end: pickup packets, level boundaries reached
//! through an orb, the Count field and the per-player 2-tick pickup
//! cooldown, one orb per tick, despawn, follow range, and the id-based
//! merge with its age rule (Awaiting validation).
//!
//! Already covered elsewhere and not repeated: `/xp` arithmetic at every
//! level boundary and with negative values (`world/experience_boundaries.rs`,
//! `world/edge_social_xp.rs`), Mending repair priority and leftover XP
//! (`combat/edge_enchant_items.rs`), player-death orb values
//! (`combat/edge_death_drops.rs`, `combat/edge_death2_misc.rs`), zombie and
//! passive-mob kill orbs (`entities/xp.rs`).
//!
//! VANILLA (`unz/net/minecraft/world/entity/ExperienceOrb.java` unless
//! noted):
//! - `playerTouch` 300-318: only while `player.takeXpDelay == 0`; sets it to
//!   2, `take(this, 1)` (TakeItemEntity amount 1, `LivingEntity.take`), XP
//!   after Mending (`repairPlayerItems`), `--count`, discard at 0.
//! - `world/entity/player/Player.java` `tick` 229-231 decrements
//!   `takeXpDelay` before `aiStep`; `aiStep` 467-484 touches every non-orb
//!   in the area but only ONE random orb per tick (`Util.getRandom`).
//! - `readAdditionalSaveData` 291-297: `Value` (short), `Count` (positive
//!   int, default 1), `Age`. `tick` 153-156: `++age`, discard at 6000.
//! - `followNearbyPlayer` 166-185: `level.getNearestPlayer(this, 8.0)`
//!   (`EntityGetter` 95-123: `NO_SPECTATORS`, `dist² < 64`, from the
//!   player's position), then `delta += normalize(player + (0, eye/2, 0) -
//!   pos) * (1 - |d| / 8)² * 0.1`.
//! - `scanForMerges` 192-204 on `tickCount % 20 == 1`: orbs whose box meets
//!   `inflate(0.5)` with `(other.id - id) % 40 == 0` and the same value;
//!   `merge` 248-252: `count += other.count`, `age = min`, other discarded.
//! - `world/entity/player/Player.java` `giveExperiencePoints` 1487-1510
//!   (float progress), `getXpNeededForNextLevel` 1544-1546;
//!   `ServerPlayer.doTick` sends SetExperience when the total changed.
use super::edge_drops_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "OrbOp";

async fn rig(b: &Backend) -> Client {
    let a = op_player(b, OP, SPAWN).await;
    b.freeze().await;
    a
}

fn orb_kind() -> i32 {
    vanilla::entity_type("experience_orb")
}

/// VANILLA: module docs (`playerTouch`, `giveExperiencePoints`).
/// SETUP: a fresh player (level 0, total 0); an orb {Value: `value`} on it.
/// EXPECT: TakeItemEntity (orb, player, 1), then RemoveEntities for the
///   orb, and SetExperience equal to the f32 port of
///   `giveExperiencePoints(value)` from zero: 6 → (6/7, 0, 6); 7 → level 1
///   progress 0; 314 / 315 and 1394 / 1395 straddle levels 15 and 30
///   (the 2n+7 → 5n-38 → 9n-158 formula changes).
/// DETECTS: TakeItemEntity carrying the orb value, orbs not removed,
///   wrong level curve at 15 and 30, integer instead of float progress.
async fn orb_level(b: &Backend, value: i32) {
    let a = rig(b).await;
    let me = a.st().entity;
    let m = a.mark();
    let (_, id, _, _) = summon(
        b,
        &a,
        "experience_orb",
        SPAWN,
        &format!("{{Value:{value}s}}"),
    )
    .await;
    let ev = wait(b, &a, m, 5, "orb pickup and SetExperience", |ev| {
        removed_at(ev, id).is_some() && last_xp(ev).is_some_and(|x| x.2 == value)
    })
    .await;
    let t = takes_of(&ev, id);
    assert_eq!(
        t.iter().map(|x| (x.2, x.3)).collect::<Vec<_>>(),
        vec![(me, 1)],
        "TakeItemEntity (collector, amount) for an orb of value {value}"
    );
    assert!(
        t[0].0 <= removed_at(&ev, id).unwrap(),
        "TakeItemEntity must not follow the removal"
    );
    let mut want = Xp {
        progress: 0.0,
        level: 0,
        total: 0,
    };
    give_points(&mut want, value);
    let got = last_xp(&ev).unwrap();
    assert_eq!(
        got,
        (want.progress, want.level, want.total),
        "SetExperience (progress, level, total) after a {value}-point orb"
    );
    a.assert_healthy();
}

/// Cumulative TakeItemEntity count of `id` seen by `c`.
fn taken(c: &Client, mark: usize, id: i32) -> usize {
    takes_of(&c.events_since(mark), id).len()
}

/// VANILLA: module docs (`takeXpDelay` 2, decremented before `aiStep`).
/// SETUP: exact-tick driver; an orb {Value 3, Count 3} summoned on the
///   player at the end of tick k.
/// EXPECT: cumulative TakeItemEntity count after ticks k+1..k+6 is
///   1,1,2,2,3,3; the orb is removed right after the third take; the
///   player's total is 9.
/// DETECTS: no cooldown (3 takes in 3 ticks), a 1-tick or longer cooldown,
///   Count ignored (one take removes the orb).
async fn orb_count_cooldown(b: &Backend) {
    let a = op_player(b, OP, SPAWN).await;
    begin_exact(b).await;
    let m = a.mark();
    exact_cmd(
        b,
        &a,
        "summon minecraft:experience_orb 0.5 64 0.5 {Value:3s,Count:3}",
        "Summoned new ",
        "commands.summon.success",
    )
    .await;
    settle_exact(b).await;
    let id = added(&a.events_since(m), orb_kind())
        .first()
        .map(|o| o.1)
        .expect("orb paired");
    let mut seen = Vec::new();
    for _ in 0..6 {
        ticks_exact(b, 1).await;
        settle_exact(b).await;
        seen.push(taken(&a, m, id));
    }
    end_exact(b).await;
    let ev = a.events_since(m);
    assert_eq!(
        seen,
        vec![1, 1, 2, 2, 3, 3],
        "cumulative orb takes per tick (2-tick cooldown):\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, id).is_some(),
        "orb removed after its Count ran out"
    );
    assert_eq!(last_xp(&ev).map(|x| x.2), Some(9), "total XP");
    a.assert_healthy();
}

/// VANILLA: module docs (one random orb per `aiStep`, then the cooldown).
/// SETUP: orbs of value 3 and 7 summoned NoGravity 20 blocks away (out of
///   follow range), then one `/tp @e[type=experience_orb]` moves both onto
///   the player at the end of tick k (exact-tick driver).
/// EXPECT: cumulative takes over both orbs after ticks k+1..k+4: 1,1,2,2;
///   total 10.
/// DETECTS: several orbs collected in one tick, cooldown skipped between
///   different orbs.
async fn two_orbs(b: &Backend) {
    let a = op_player(b, OP, SPAWN).await;
    let m = a.mark();
    for v in [3, 7] {
        summon(
            b,
            &a,
            "experience_orb",
            [20.5, 64.0, 0.5],
            &format!("{{Value:{v}s,NoGravity:1b}}"),
        )
        .await;
    }
    let ids: Vec<i32> = added(&a.events_since(m), orb_kind())
        .iter()
        .map(|o| o.1)
        .collect();
    assert_eq!(ids.len(), 2, "PRECONDITION: two orbs paired");
    begin_exact(b).await;
    exact_cmd(
        b,
        &a,
        "tp @e[type=minecraft:experience_orb] 0.5 64 0.5",
        "Teleported ",
        "commands.teleport.success.location.multiple",
    )
    .await;
    let mut seen = Vec::new();
    for _ in 0..4 {
        ticks_exact(b, 1).await;
        settle_exact(b).await;
        seen.push(ids.iter().map(|id| taken(&a, m, *id)).sum::<usize>());
    }
    end_exact(b).await;
    let ev = a.events_since(m);
    assert_eq!(
        seen,
        vec![1, 1, 2, 2],
        "cumulative takes:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(last_xp(&ev).map(|x| x.2), Some(10), "total XP");
    a.assert_healthy();
}

/// VANILLA: module docs (`takeXpDelay` is a per-player field).
/// SETUP: exact-tick driver; players A and B both at (0.5, 64, 0.5); an orb
///   {Value 3, Count 2} on them.
/// EXPECT: after the first tick both players were collectors of one
///   TakeItemEntity each (A observes both), the orb is removed, and each
///   player's total is 3.
/// DETECTS: a global cooldown, an orb giving its whole Count to one player.
async fn per_player(b: &Backend) {
    let a = op_player(b, OP, SPAWN).await;
    let bb = b.join("OrbTwo").await;
    b.quiet().await;
    place(b, &bb, "OrbTwo", SPAWN).await;
    let (ia, ib) = (a.st().entity, bb.st().entity);
    begin_exact(b).await;
    let m = a.mark();
    let mb = bb.mark();
    exact_cmd(
        b,
        &a,
        "summon minecraft:experience_orb 0.5 64 0.5 {Value:3s,Count:2}",
        "Summoned new ",
        "commands.summon.success",
    )
    .await;
    settle_exact(b).await;
    let id = added(&a.events_since(m), orb_kind())
        .first()
        .map(|o| o.1)
        .expect("orb paired");
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    let ev = a.events_since(m);
    end_exact(b).await;
    let mut collectors: Vec<i32> = takes_of(&ev, id).iter().map(|t| t.2).collect();
    collectors.sort_unstable();
    let mut want = vec![ia, ib];
    want.sort_unstable();
    assert_eq!(
        collectors,
        want,
        "collectors after one tick:\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_at(&ev, id).is_some(),
        "orb removed after both takes"
    );
    b.quiet().await;
    assert_eq!(
        last_xp(&a.events_since(m)).map(|x| x.2),
        Some(3),
        "A's total"
    );
    assert_eq!(
        last_xp(&bb.events_since(mb)).map(|x| x.2),
        Some(3),
        "B's total"
    );
    a.assert_healthy();
    bb.assert_healthy();
}

/// VANILLA: module docs (`++age`, discard at 6000).
/// EXPECT: a NoGravity orb with Age 5990, 20 blocks from the player, is
///   removed exactly 10 ticks after pairing.
/// DETECTS: orbs never despawning, item-like lifetimes off by one.
async fn orb_age(b: &Backend) {
    let a = rig(b).await;
    let m = a.mark();
    let (t0, id, _, _) = summon(
        b,
        &a,
        "experience_orb",
        [20.5, 65.0, 0.5],
        "{Value:1s,Age:5990s,NoGravity:1b}",
    )
    .await;
    let ev = wait(b, &a, m, 15, "orb despawn", |ev| {
        removed_at(ev, id).is_some()
    })
    .await;
    assert_eq!(removed_at(&ev, id).unwrap() - t0, 10, "ticks until despawn");
    a.assert_healthy();
}

/// VANILLA: module docs (`followNearbyPlayer`: `dist² < 64`, spectators
///   excluded).
/// SETUP: optional `/gamemode spectator`; a NoGravity orb at
///   (0.5 + `dx`, 64, 0.5), the player at (0.5, 64, 0.5).
/// EXPECT: `follows` → within 100 ticks the orb's position moves toward
///   the player by at least 0.01 in x; otherwise its position is unchanged
///   and it is never taken.
/// WHY: at 7.9 blocks the pull is (0.1/8)² * 0.1 = 1.6e-5 per tick, about
///   0.04 blocks in 100 ticks; at 8.1 there is no target.
/// DETECTS: a larger or smaller follow radius, spectators attracting orbs.
async fn orb_follow(b: &Backend, dx: f64, spectator: bool, follows: bool) {
    let a = rig(b).await;
    if spectator {
        cmd(
            b,
            &a,
            "gamemode spectator",
            "commands.gamemode.success.self",
        )
        .await;
        place(b, &a, OP, SPAWN).await;
    }
    let m = a.mark();
    let start = [0.5 + dx, 64.0, 0.5];
    let (_, id, pos, _) = summon(b, &a, "experience_orb", start, "{Value:1s,NoGravity:1b}").await;
    step(b, 100).await;
    let ev = a.events_since(m);
    let now = view_pos(&a, id).unwrap_or(pos);
    if follows {
        assert!(
            now[0] <= pos[0] - 0.01,
            "orb {dx} blocks away must drift toward the player: x {} -> {}:\n{}",
            pos[0],
            now[0],
            fmt_events(&ev)
        );
    } else {
        assert!(
            (now[0] - pos[0]).abs() <= DELTA && takes_of(&ev, id).is_empty(),
            "orb {dx} blocks away (spectator: {spectator}) must not follow: x {} -> {}",
            pos[0],
            now[0]
        );
    }
    a.assert_healthy();
}

/// VANILLA: module docs (`scanForMerges`, `merge`).
/// SETUP: orb A {Value 5, Age `age_a`, fixed UUID}, then `gap - 1` markers,
///   then orb B {Value 5}, all NoGravity at (20.5, 65, 0.5) in one window.
///   PRECONDITION: B.id - A.id == `gap` (every summon takes one id).
/// EXPECT: gap 40 → B removed on the first tick (A, older, scans first on
///   `tickCount` 1) and `/data get` A Count = 2; with Age 5990 on A, A is
///   still present 15 ticks after pairing (age = min). gap 39 → nothing
///   merges through tick 21 (the second scan) and A's Count stays 1.
/// DETECTS: orbs never merging, merging regardless of the id rule, count
///   not summed, survivor keeping its own age.
async fn orb_merge(b: &Backend, gap: i32, age_a: i32) {
    let a = rig(b).await;
    let at = [20.5, 65.0, 0.5];
    let u = fixed_uuid(0x0ed9, 5, gap, age_a);
    let m = a.mark();
    let (t0, ia, _, _) = summon(
        b,
        &a,
        "experience_orb",
        at,
        &format!(
            "{{Value:5s,Age:{age_a}s,NoGravity:1b,UUID:{}}}",
            uuid_nbt(u)
        ),
    )
    .await;
    for _ in 0..gap - 1 {
        cmd(
            b,
            &a,
            "summon minecraft:marker 20.5 65 0.5",
            "commands.summon.success",
        )
        .await;
    }
    let (_, ib, _, _) = summon(b, &a, "experience_orb", at, "{Value:5s,NoGravity:1b}").await;
    assert_eq!(ib - ia, gap, "PRECONDITION: entity id gap between the orbs");
    if gap % 40 == 0 {
        let ev = wait(b, &a, m, 3, "merge", |ev| removed_at(ev, ib).is_some()).await;
        assert_eq!(
            removed_at(&ev, ib).unwrap() - t0,
            1,
            "merge on the first tick"
        );
        assert_eq!(
            data_get(b, &a, u, "Count").await,
            "2",
            "A's Count after the merge"
        );
        if age_a > 0 {
            step(b, 15).await;
            let ev = a.events_since(m);
            assert_eq!(
                removed_at(&ev, ia),
                None,
                "the merged orb took age min(5990, 0) and must not despawn on tick 10"
            );
        }
    } else {
        step(b, 21).await;
        let ev = a.events_since(m);
        assert!(
            removed_at(&ev, ia).is_none() && removed_at(&ev, ib).is_none(),
            "orbs {gap} ids apart must not merge:\n{}",
            fmt_events(&ev)
        );
        assert_eq!(data_get(b, &a, u, "Count").await, "1", "A's Count");
    }
    a.assert_healthy();
}

dual! {
    orb_of_one_point_sends_take_amount_1_then_removal / stock_orb_of_one_point_sends_take_amount_1_then_removal => orb_level(1);
    orb_of_6_points_stays_level_0 / stock_orb_of_6_points_stays_level_0 => orb_level(6);
    orb_of_7_points_reaches_level_1 / stock_orb_of_7_points_reaches_level_1 => orb_level(7);
    orb_of_314_points_stays_level_14 / stock_orb_of_314_points_stays_level_14 => orb_level(314);
    orb_of_315_points_reaches_level_15 / stock_orb_of_315_points_reaches_level_15 => orb_level(315);
    orb_of_1394_points_stays_level_29 / stock_orb_of_1394_points_stays_level_29 => orb_level(1394);
    orb_of_1395_points_reaches_level_30 / stock_orb_of_1395_points_reaches_level_30 => orb_level(1395);
    orb_count_3_is_taken_every_second_tick / stock_orb_count_3_is_taken_every_second_tick => orb_count_cooldown();
    two_orbs_are_taken_one_per_cooldown / stock_two_orbs_are_taken_one_per_cooldown => two_orbs();
    xp_cooldown_is_per_player / stock_xp_cooldown_is_per_player => per_player();
    orb_with_age_5990_despawns_after_10_ticks / stock_orb_with_age_5990_despawns_after_10_ticks => orb_age();
    orb_7_9_blocks_away_follows_player / stock_orb_7_9_blocks_away_follows_player => orb_follow(7.9, false, true);
    orb_8_1_blocks_away_does_not_follow / stock_orb_8_1_blocks_away_does_not_follow => orb_follow(8.1, false, false);
    orb_does_not_follow_spectator / stock_orb_does_not_follow_spectator => orb_follow(3.0, true, false);
    orbs_40_ids_apart_merge_counts / stock_orbs_40_ids_apart_merge_counts => orb_merge(40, 0);
    orbs_39_ids_apart_do_not_merge / stock_orbs_39_ids_apart_do_not_merge => orb_merge(39, 0);
    merged_orb_takes_the_younger_age / stock_merged_orb_takes_the_younger_age => orb_merge(40, 5990);
}
