//! Sleeping: `ServerPlayer.startSleepInBed` conditions and their order,
//! the monster box boundary, sleep status announcements for every
//! `players_sleeping_percentage` class, the exact 100-tick deep-sleep skip,
//! and weather reset on wake. Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`, data `unz/data/minecraft/`)
//! - `world/level/block/AbstractBedBlock.java` `useWithoutItem`: the clicked
//!   half is resolved to the HEAD; an occupied head -> overlay
//!   `block.minecraft.bed.occupied`; otherwise `startSleepInBed` and the
//!   problem's message as an overlay (`ServerPlayer.sendOverlayMessage` =
//!   `sendSystemMessage(message, true)`).
//! - `server/level/ServerPlayer.java` `startSleepInBed`: order
//!   `bedInRange` (|dx| <= 3, |dy| <= 2, |dz| <= 3 from the bottom centre of
//!   the head or the foot) -> TOO_FAR_AWAY; `bedBlocked` (suffocating block
//!   above the head or above the foot) -> OBSTRUCTED; then
//!   `setRespawnPosition(..., true)` (`block.minecraft.set_spawn` chat line)
//!   **before** the bed-rule and monster checks; `BedRule.canSleep` ->
//!   `block.minecraft.bed.no_sleep`; non-creative monster check
//!   `AABB(head centre ± 8, y ± 5, ± 8)` over `Monster` entities whose
//!   `isPreventingPlayerRest` is true -> NOT_SAFE; then sleep,
//!   `sleep.not_possible` overlay when `!canSleepThroughNights()`
//!   (percentage > 100), and `updateSleepingPlayerList`.
//! - `server/players/SleepStatus.java` (`sleepersNeeded = max(1,
//!   ceil(active * pct / 100F))`), `server/level/ServerLevel.java`
//!   `announceSleepStatus` (`sleep.skipping_night` or
//!   `sleep.players_sleeping[sleeping, needed]` as an overlay to every
//!   player of the level), `tick` (deep-sleep check before the player
//!   ticks; `moveToTimeMarker(WAKE_UP_FROM_SLEEP)`, `wakeUpAllPlayers`,
//!   `resetWeatherCycle` when `advance_weather` and raining).
//! - `world/entity/player/Player.java` `tick` (`sleepCounter` +1 per player
//!   tick, capped at 100), `isSleepingLongEnough` (`>= 100`);
//!   `ServerPlayer.stopSleepInBed`: `ClientboundAnimatePacket(this,
//!   WAKE_UP = 0)` to self and trackers.
//! - `world/attribute/BedRule.java` (`CAN_SLEEP_WHEN_DARK`:
//!   `Level.isDarkOutside` = `skyDarken >= 4`), `world/attribute/
//!   WeatherAttributes.java` (`THUNDER`: sky light `ALPHA_BLEND(4.0,
//!   0.52734375)`; `RAIN`: `ALPHA_BLEND(4.0, 0.3125)`), `Level
//!   .updateSkyBrightness`: at noon a full thunderstorm gives sky light
//!   `lerp(0.52734375, 15, 4)` = 9.199 -> skyDarken 5 (dark), full rain
//!   `lerp(0.3125, 15, 4)` = 11.5625 -> skyDarken 3 (bright).
//!
//! ENVIRONMENT: bed facing north, foot `[2,64,0]`, head `[2,64,-1]` (head
//! bottom centre `(2.5, 64, -0.5)`, foot `(2.5, 64, 0.5)`); time 18000 via
//! the time fixture unless stated; stock runs `gamerule spawn_monsters
//! false` so natural spawns cannot enter the monster box.

use super::edge_env_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};

const FOOT: [i32; 3] = [2, 64, 0];
const HEAD: [i32; 3] = [2, 64, -1];
const POSE_SLEEPING: i32 = 2;

/// Bed fixture. Must run after a player joined: a stock console `setblock`
/// in unloaded chunks fails with "That position is not loaded".
async fn setup_bed(b: &Backend) {
    stock_console(b, "gamerule spawn_monsters false", "is now set to").await;
    b.set_block(HEAD, "white_bed", &[("facing", "north"), ("part", "head")])
        .await;
    b.set_block(FOOT, "white_bed", &[("facing", "north"), ("part", "foot")])
        .await;
}

fn click_bed(seq: i32) -> Vec<u8> {
    out::use_item_on(0, FOOT, 1, [0.5, 0.5625, 0.5], false, seq)
}

/// Clicks the bed and returns the events of the following 2 ticks.
async fn click(b: &Backend, c: &Client, seq: i32) -> Vec<Event> {
    let m = c.mark();
    c.send(click_bed(seq));
    b.quiet().await;
    b.tick(2).await;
    c.events_since(m)
}

fn slept(ev: &[Event], c: &Client) -> bool {
    poses(ev, c.entity()).contains(&POSE_SLEEPING)
}

/// What one bed click is expected to produce.
#[derive(Clone, Copy, Debug)]
enum Outcome {
    Sleeps,
    /// Overlay key, and whether `block.minecraft.set_spawn` precedes it.
    Refused(&'static str, bool),
}

fn check(what: &str, ev: &[Event], c: &Client, want: Outcome) {
    let spawn = chat_keys(ev)
        .iter()
        .any(|k| k == "block.minecraft.set_spawn");
    let over: Vec<String> = overlays(ev).into_iter().map(|t| t.key).collect();
    match want {
        Outcome::Sleeps => {
            assert!(
                slept(ev, c),
                "{what}: vanilla sleeps (Pose SLEEPING):\n{}",
                fmt_events(ev)
            );
            assert!(
                spawn,
                "{what}: sleeping sets the spawn (block.minecraft.set_spawn)"
            );
            assert!(
                !over.iter().any(|k| k.starts_with("block.minecraft.bed.")),
                "{what}: no bed problem overlay expected, got {over:?}"
            );
        }
        Outcome::Refused(key, spawn_first) => {
            assert!(!slept(ev, c), "{what}: vanilla refuses sleep with {key}");
            assert_eq!(
                over.first().map(String::as_str),
                Some(key),
                "{what}: overlays {over:?}"
            );
            assert_eq!(
                spawn, spawn_first,
                "{what}: set_spawn is sent only for problems found after setRespawnPosition"
            );
        }
    }
}

/// VANILLA: `ServerPlayer.isReachableBedBlock`: `|x - cx| <= 3.0`, `|y - cy|
///   <= 2.0`, `|z - cz| <= 3.0` for the head or the foot bottom centre;
///   TOO_FAR_AWAY is returned before `setRespawnPosition`.
/// EXPECT: at `x = 5.5` (dx 3.0 from the foot) the player sleeps; at `x =
///   5.6` (dx 3.1 from both halves; still within block interaction range)
///   the overlay is `block.minecraft.bed.too_far_away` and no spawn is set.
/// DETECTS: an exclusive or Euclidean bound, using the interaction range
///   instead, or setting the spawn before the range check.
async fn bed_range_boundary(b: &Backend, x: f64, want: Outcome) {
    b.time_set(18000).await;
    let c = b.join("RangeSleeper").await;
    setup_bed(b).await;
    b.move_player(&c, "RangeSleeper", [x, 64.0, 0.5], None)
        .await;
    let ev = click(b, &c, 1).await;
    check(&format!("player at x={x}"), &ev, &c, want);
    c.assert_healthy();
}

/// VANILLA: `ServerPlayer.bedBlocked`: `!freeAt(head.above())` or
///   `!freeAt(head.above().relative(facing.getOpposite()))` (= above the
///   foot); `Player.freeAt` = `!state.isSuffocating`. Glass does not
///   suffocate. OBSTRUCTED precedes `setRespawnPosition`.
/// EXPECT: stone above the head or above the foot -> overlay
///   `block.minecraft.bed.obstructed`, no spawn set; glass above the head ->
///   sleeps.
/// DETECTS: checking only the head, treating any non-air block as an
///   obstruction, or setting the spawn for an obstructed bed.
async fn bed_obstruction(b: &Backend, block: &str, pos: [i32; 3], want: Outcome) {
    b.time_set(18000).await;
    let c = b.join("RoofSleeper").await;
    setup_bed(b).await;
    b.set_block(pos, block, &[]).await;
    let ev = click(b, &c, 1).await;
    check(&format!("{block} at {pos:?}"), &ev, &c, want);
    c.assert_healthy();
}

/// VANILLA: monster box `AABB(2.5 ± 8, 64 - 5 .. 64 + 5, -0.5 ± 8)` around
///   the head bottom centre, `getEntitiesOfClass` uses `AABB.intersects`
///   (strict `<`); a zombie's box is its position ± 0.3F (width 0.6F),
///   height 1.95F. NOT_SAFE comes after `setRespawnPosition`, so the spawn
///   message is still sent.
/// EXPECT: a NoAI zombie at x 10.79 (min x 10.49 < 10.5) -> set_spawn then
///   overlay `block.minecraft.bed.not_safe`; at x 10.81 (min x 10.51) ->
///   sleeps. On a pillar with feet at y 69 (min y = box max y 69) -> sleeps;
///   feet at y 68 -> not_safe.
/// DETECTS: a radius check instead of the box, inclusive intersection, a
///   wrong vertical extent, or the spawn not being set when unsafe.
/// LIMITS: SmolMC places the zombie with `fixture_mob` (no NoAI flag).
async fn bed_monster_box(b: &Backend, zombie: [f64; 3], pillar_top: Option<i32>, want: Outcome) {
    b.time_set(18000).await;
    let c = b.join("MonsterSleeper").await;
    setup_bed(b).await;
    if let Some(top) = pillar_top {
        for y in 64..=top {
            b.set_block(
                [zombie[0].floor() as i32, y, zombie[2].floor() as i32],
                "stone",
                &[],
            )
            .await;
        }
    }
    b.summon_mob(&c, "zombie", zombie).await;
    let ev = click(b, &c, 1).await;
    check(&format!("zombie at {zombie:?}"), &ev, &c, want);
    c.assert_healthy();
}

/// VANILLA: `BedRule.CAN_SLEEP_WHEN_DARK` -> `Level.isDarkOutside`
///   (`skyDarken >= 4`); at noon (6000) the weather layer of
///   `WeatherAttributes` lowers sky light to 9.199 in a full thunderstorm
///   (dark) but only to 11.5625 in full rain (bright). The `no_sleep`
///   problem comes after `setRespawnPosition`.
/// EXPECT: noon + `/weather thunder` ramped 100 ticks -> sleeps; noon +
///   `/weather rain` ramped 100 ticks -> set_spawn, then overlay
///   `block.minecraft.bed.no_sleep`.
/// DETECTS: sleeping gated on time of day only, rain alone allowing sleep.
async fn bed_daytime_weather(b: &Backend, weather: &str, want: Outcome) {
    let op = op_join(b, "StormSleeper").await;
    setup_bed(b).await;
    expect_fb(
        b,
        &op,
        "time set 6000",
        tr(
            "commands.time.set.absolute",
            &[s("minecraft:overworld"), n(6000.0)],
        ),
    )
    .await;
    expect_fb(
        b,
        &op,
        &format!("weather {weather}"),
        tr(&format!("commands.weather.set.{weather}"), &[]),
    )
    .await;
    b.tick_bulk(100).await;
    let ev = click(b, &op, 1).await;
    check(&format!("noon in full {weather}"), &ev, &op, want);
    op.assert_healthy();
}

/// VANILLA: `AbstractBedBlock.useWithoutItem`: an occupied head bed (set by
///   `LivingEntity.startSleeping`) -> `kickVillagerOutOfBed` (no villager)
///   -> overlay `block.minecraft.bed.occupied` to the clicking player.
/// EXPECT: A sleeps; B clicking the same bed gets that overlay and does not
///   sleep.
/// DETECTS: two players in one bed, or a missing/different message.
async fn bed_occupied(b: &Backend) {
    b.time_set(18000).await;
    let a = b.join("FirstSleeper").await;
    setup_bed(b).await;
    let other = b.join("SecondSleeper").await;
    b.move_player(&other, "SecondSleeper", [0.5, 64.0, -0.5], None)
        .await;
    let ev = click(b, &a, 1).await;
    assert!(slept(&ev, &a), "first player sleeps:\n{}", fmt_events(&ev));
    let ev = click(b, &other, 1).await;
    assert!(
        !slept(&ev, &other),
        "second player must not sleep in an occupied bed"
    );
    assert_eq!(
        overlays(&ev).first().map(|t| t.key.as_str()),
        Some("block.minecraft.bed.occupied"),
        "occupied overlay: {:?}",
        overlays(&ev)
    );
    a.assert_healthy();
    other.assert_healthy();
}

/// VANILLA: `SleepStatus.sleepersNeeded = max(1, ceil(active * pct / 100F))`;
///   `ServerLevel.announceSleepStatus` (only when `canSleepThroughNights()`,
///   i.e. pct <= 100) sends every player `sleep.skipping_night` when enough
///   sleep, else `sleep.players_sleeping[sleeping, needed]`; with pct > 100
///   the sleeper alone gets `sleep.not_possible` and nobody gets an
///   announcement. `players_sleeping_percentage` has minimum 0, no maximum.
/// EXPECT (2 players, A sleeps): default 100 -> both
///   `sleep.players_sleeping[1,2]`; 50 and 0 -> both `sleep.skipping_night`;
///   101 -> A `sleep.not_possible`, B nothing.
/// DETECTS: 0 treated as "never", > 100 still skipping, announcements sent
///   only to sleepers, wrong ceil.
async fn sleep_status_announcements(b: &Backend, pct: Option<u32>) {
    b.time_set(18000).await;
    let a = match pct {
        Some(p) => {
            let a = op_join(b, "StatusSleeper").await;
            let ev = run(b, &a, &format!("gamerule players_sleeping_percentage {p}")).await;
            assert_eq!(
                feedback(&ev).first().map(|t| t.key.as_str()),
                Some("commands.gamerule.set")
            );
            a
        }
        None => b.join("StatusSleeper").await,
    };
    let other = b.join("StatusAwake").await;
    setup_bed(b).await;
    let mo = other.mark();
    let ev = click(b, &a, 1).await;
    assert!(slept(&ev, &a), "A sleeps:\n{}", fmt_events(&ev));
    let a_over = overlays(&ev);
    let o_over = overlays(&other.events_since(mo));
    let (want_a, want_o) = match pct {
        None => (
            vec![tr("sleep.players_sleeping", &[n(1.0), n(2.0)])],
            vec![tr("sleep.players_sleeping", &[n(1.0), n(2.0)])],
        ),
        Some(0) | Some(50) => (
            vec![tr("sleep.skipping_night", &[])],
            vec![tr("sleep.skipping_night", &[])],
        ),
        Some(_) => (vec![tr("sleep.not_possible", &[])], vec![]),
    };
    assert_eq!(a_over, want_a, "sleeper overlays at pct {pct:?}");
    assert_eq!(o_over, want_o, "awake player overlays at pct {pct:?}");
    a.assert_healthy();
    other.assert_healthy();
}

/// VANILLA: `Player.tick` raises `sleepCounter` once per player tick after
///   `startSleepInBed` set it to 0; `ServerLevel.tick` checks
///   `areEnoughDeepSleeping` (`sleepCounter >= 100`) in the level phase,
///   which runs before the player ticks of the same server tick. So the
///   counter reaches 100 during tick 100 and the skip happens on tick 101:
///   `moveToTimeMarker(WAKE_UP_FROM_SLEEP)` (18000 -> 24000, SetTime
///   `[(overworld, 24000, 0.0, 1.0)]`) and `stopSleepInBed` ->
///   `Animate(self, WAKE_UP = 0)`. One player at 100% -> `sleep.skipping_night`.
/// EXPECT: nothing after exactly 100 ticks; the SetTime and wake animation
///   after tick 101.
/// DETECTS: skipping at 100 or 102+, waking without the time change, a
///   time jump that is not the next multiple of 24000.
async fn sleep_skip_exactly_on_tick_101(b: &Backend) {
    b.time_set(18000).await;
    let c = b.join("ExactSleeper").await;
    setup_bed(b).await;
    let ow = clock_id(&c, "minecraft:overworld");
    let me = c.entity();
    let woke = |ev: &[Event]| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, action: 0 } if id == me))
    };
    let m = c.mark();
    begin_exact(b).await;
    send_exact(b, &c, vec![click_bed(1)]).await;
    ticks_exact(b, 100).await;
    settle_exact(b).await;
    let ev100 = c.events_since(m);
    let skip_clock = |ev: &[Event]| {
        clock_packets(ev)
            .into_iter()
            .any(|(_, cl)| cl.iter().any(|x| x.0 == ow && x.1 % 24000 == 0))
    };
    let early = woke(&ev100) || skip_clock(&ev100);
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = c.events_since(m);
    assert!(
        slept(&ev, &c),
        "player must have slept:\n{}",
        fmt_events(&ev)
    );
    assert!(
        overlays(&ev).contains(&tr("sleep.skipping_night", &[])),
        "1 of 1 sleeping announces sleep.skipping_night: {:?}",
        overlays(&ev)
    );
    assert!(
        !early,
        "night skipped within 100 ticks of lying down:\n{}",
        fmt_events(&ev100)
    );
    assert!(
        woke(&ev),
        "Animate WAKE_UP(0) expected on tick 101:\n{}",
        fmt_events(&ev)
    );
    let wake_sync: Vec<_> = clock_packets(&ev[ev100.len()..])
        .into_iter()
        .map(|x| x.1)
        .collect();
    assert!(
        wake_sync.contains(&vec![(ow, 24000, 0.0, 1.0)]),
        "skip broadcasts SetTime [(overworld, 24000, 0.0, 1.0)], got {wake_sync:?}"
    );
    c.assert_healthy();
}

/// VANILLA: after the skip `ServerLevel.tick` calls `resetWeatherCycle`
///   (raining=false, timers 0) only when `advance_weather` is true and
///   `isRaining()`; the following `advanceWeatherCycle` then lowers
///   `rainLevel` from 1.0 by 0.01F per tick.
/// EXPECT: with full rain (110 ticks of ramp: 100 float steps give
///   0.99999934F, the clamp reaches 1.0 on tick 101), the 3 ticks after the skip send
///   RAIN_LEVEL_CHANGE 0.99, 0.98, 0.97 (model values); with
///   `advance_weather false` they send no weather packet (rain continues).
/// DETECTS: rain surviving a slept night, or the reset ignoring the rule.
async fn sleep_skip_resets_rain(b: &Backend, advance_weather: bool) {
    b.time_set(18000).await;
    let op = op_join(b, "RainSleeper").await;
    setup_bed(b).await;
    if !advance_weather {
        let ev = run(b, &op, "gamerule advance_weather false").await;
        assert_eq!(
            feedback(&ev).first().map(|t| t.key.as_str()),
            Some("commands.gamerule.set")
        );
    }
    expect_fb(
        b,
        &op,
        "weather rain 5000",
        tr("commands.weather.set.rain", &[]),
    )
    .await;
    // 100 steps of +0.01F end at 0.99999934F; the clamp to exactly 1.0
    // needs one more tick, so ramp 110 ticks before sleeping.
    b.tick_bulk(110).await;
    begin_exact(b).await;
    send_exact(b, &op, vec![click_bed(1)]).await;
    ticks_exact(b, 101).await;
    settle_exact(b).await;
    end_exact(b).await;
    let me = op.entity();
    assert!(
        op.events_since(0)
            .iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, action: 0 } if id == me)),
        "precondition: the night was skipped"
    );
    let got = weather_per_tick(b, &op, 3).await;
    let want: Vec<Vec<(u8, f32)>> = if advance_weather {
        let mut w = Wx::fresh();
        w.rain = 1.0;
        w.o_rain = 1.0;
        w.set(0, 0, false, false);
        (0..3).map(|_| w.step(true)).collect()
    } else {
        vec![vec![]; 3]
    };
    assert_weather_ticks(
        &format!("after skip, advance_weather={advance_weather}"),
        &got,
        &want,
    );
    op.assert_healthy();
}

dual! {
    edge_env_sleep_range_dx_3_0_sleeps / edge_env_sleep_range_dx_3_0_sleeps_stock
        => bed_range_boundary(5.5, Outcome::Sleeps);
    edge_env_sleep_range_dx_3_1_too_far / edge_env_sleep_range_dx_3_1_too_far_stock
        => bed_range_boundary(5.6, Outcome::Refused("block.minecraft.bed.too_far_away", false));
    edge_env_sleep_stone_above_head_obstructed / edge_env_sleep_stone_above_head_obstructed_stock
        => bed_obstruction("stone", [2, 65, -1], Outcome::Refused("block.minecraft.bed.obstructed", false));
    edge_env_sleep_stone_above_foot_obstructed / edge_env_sleep_stone_above_foot_obstructed_stock
        => bed_obstruction("stone", [2, 65, 0], Outcome::Refused("block.minecraft.bed.obstructed", false));
    edge_env_sleep_glass_above_head_sleeps / edge_env_sleep_glass_above_head_sleeps_stock
        => bed_obstruction("glass", [2, 65, -1], Outcome::Sleeps);
    edge_env_sleep_zombie_inside_box_not_safe / edge_env_sleep_zombie_inside_box_not_safe_stock
        => bed_monster_box([10.79, 64.0, -0.5], None, Outcome::Refused("block.minecraft.bed.not_safe", true));
    edge_env_sleep_zombie_outside_box_sleeps / edge_env_sleep_zombie_outside_box_sleeps_stock
        => bed_monster_box([10.81, 64.0, -0.5], None, Outcome::Sleeps);
    edge_env_sleep_zombie_feet_y69_sleeps / edge_env_sleep_zombie_feet_y69_sleeps_stock
        => bed_monster_box([2.5, 69.0, 4.5], Some(68), Outcome::Sleeps);
    edge_env_sleep_zombie_feet_y68_not_safe / edge_env_sleep_zombie_feet_y68_not_safe_stock
        => bed_monster_box([2.5, 68.0, 4.5], Some(67), Outcome::Refused("block.minecraft.bed.not_safe", true));
    edge_env_sleep_noon_thunder_allows_sleep / edge_env_sleep_noon_thunder_allows_sleep_stock
        => bed_daytime_weather("thunder", Outcome::Sleeps);
    edge_env_sleep_noon_rain_refuses_sleep / edge_env_sleep_noon_rain_refuses_sleep_stock
        => bed_daytime_weather("rain", Outcome::Refused("block.minecraft.bed.no_sleep", true));
    edge_env_sleep_occupied_bed / edge_env_sleep_occupied_bed_stock
        => bed_occupied();
    edge_env_sleep_status_default_100 / edge_env_sleep_status_default_100_stock
        => sleep_status_announcements(None);
    edge_env_sleep_status_50 / edge_env_sleep_status_50_stock
        => sleep_status_announcements(Some(50));
    edge_env_sleep_status_0 / edge_env_sleep_status_0_stock
        => sleep_status_announcements(Some(0));
    edge_env_sleep_status_101 / edge_env_sleep_status_101_stock
        => sleep_status_announcements(Some(101));
    edge_env_sleep_skip_exactly_on_tick_101 / edge_env_sleep_skip_exactly_on_tick_101_stock
        => sleep_skip_exactly_on_tick_101();
    edge_env_sleep_skip_resets_rain / edge_env_sleep_skip_resets_rain_stock
        => sleep_skip_resets_rain(true);
    edge_env_sleep_skip_keeps_rain_without_weather_cycle / edge_env_sleep_skip_keeps_rain_without_weather_cycle_stock
        => sleep_skip_resets_rain(false);
}
