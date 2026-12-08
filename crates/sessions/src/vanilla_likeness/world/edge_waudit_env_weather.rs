//! Natural weather timers and the default durations of `/weather` without a
//! duration, asserted only through bounds vanilla guarantees for every
//! seed. Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `server/level/ServerLevel.java` `RAIN_DELAY = UniformInt.of(12000,
//!   180000)`, `RAIN_DURATION = UniformInt.of(12000, 24000)`, `THUNDER_DELAY
//!   = UniformInt.of(12000, 180000)`, `THUNDER_DURATION = UniformInt.of(3600,
//!   15600)` (`UniformInt.sample` = `nextIntBetweenInclusive`).
//! - `ServerLevel.advanceWeatherCycle` (level phase of every running tick):
//!   with `clearWeatherTime > 0` it decrements it and holds both timers at
//!   1 (or 0) with rain and thunder off; otherwise a timer > 0 counts down
//!   and flips its flag when it reaches 0, a timer at 0 resamples (rain:
//!   `RAIN_DURATION` if raining else `RAIN_DELAY`; thunder likewise). Then
//!   rain/thunder levels move by 0.01F toward their flags and changes are
//!   broadcast (`GameEvent` 7 / 8, START 1 / STOP 2 when `isRaining` flips).
//! - `world/level/saveddata/WeatherData.java`: a new world starts with all
//!   timers 0, not raining, not thundering, so the first running tick
//!   samples `RAIN_DELAY` / `THUNDER_DELAY`.
//! - `server/commands/WeatherCommand.java`: without a duration
//!   `getDuration` samples `RAIN_DELAY` (clear), `RAIN_DURATION` (rain) or
//!   `THUNDER_DURATION` (thunder); `MinecraftServer.setWeatherParameters`
//!   sets `thunderTime = rainTime`.
//! - `server/MinecraftServer.java` `tickChildren`: every 20th server tick a
//!   `ClientboundSetTimePacket` with the game time at the *start* of the
//!   tick is sent before the levels tick (`tickTime` increments it later in
//!   `ServerLevel.tick`).
//!
//! TIMING METHOD: an event that happens in the k-th tick after the command
//! (command handled at game time G0, frozen) is preceded by SetTimes
//! carrying at most G0 + k - 1 and followed by SetTimes carrying at least
//! G0 + k. So "event tick k >= L" is checked as "the first SetTime after the
//! event carries >= G0 + L" and "k <= U" as "the last SetTime before it
//! carries <= G0 + U - 1". These are necessary consequences of the vanilla
//! bounds (never stricter), resolved to the 20-tick SetTime period.
//!
//! Stock fast-forwards with `tick sprint` (see `edge_waudit_env_support`);
//! real time per witness is bounded by the sprint limit (about 60 s +
//! ticks / 400 s).

use super::edge_env_support::*;
use super::edge_waudit_env_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Event, Spec};

/// `/time query gametime` → `commands.time.query.gametime[G]`.
async fn game_time(b: &Backend, c: &Client) -> i64 {
    let ev = run(b, c, "time query gametime").await;
    let fb = feedback(&ev);
    match fb.first() {
        Some(Tr { key, args }) if key == "commands.time.query.gametime" => match args.first() {
            Some(A::N(g)) => *g as i64,
            other => panic!("gametime argument {other:?}"),
        },
        other => panic!("PRECONDITION: /time query gametime feedback, got {other:?}"),
    }
}

/// Index of the first weather event at which the (rain or thunder) level
/// `code` goes down compared with its previous value (levels start at 0).
fn first_drop(ev: &[Event], code: u8) -> Option<usize> {
    let mut last = 0.0f32;
    for (i, e, p) in weather_at(ev) {
        if e == code {
            if p < last {
                return Some(i);
            }
            last = p;
        }
    }
    None
}

/// VANILLA: module docs (new world timers 0 → `RAIN_DELAY` /
///   `THUNDER_DELAY` sampled in tick 1, >= 12000 each, so neither flag can
///   flip before tick 12001).
/// EXPECT: fast-forwarding a fresh world to game time > 12020, no weather
///   GameEvent (1, 2, 7, 8) arrives before any SetTime whose game time is
///   <= 12000.
/// DETECTS: natural rain or thunder delays shorter than 12000 ticks, rain
///   starting with the world.
/// LIMITS: only the guaranteed lower bound; the upper bound (180001) and
///   the natural rain duration need up to ~204000 ticks.
async fn natural_weather_not_before_12000(b: &Backend) {
    let c = b.join("NaturalSky").await;
    let m = c.mark();
    sprint(b, 12100).await;
    let ev = c.events_since(m);
    let cut = set_times(&ev)
        .into_iter()
        .filter(|(_, g)| *g <= 12000)
        .map(|(i, _)| i)
        .max()
        .unwrap_or_else(|| {
            panic!(
                "no SetTime with game time <= 12000 during 12100 ticks: vanilla broadcasts one every 20 server ticks (MinecraftServer.tickChildren forceGameTimeSynchronization)"
            )
        });
    let early: Vec<_> = weather_at(&ev)
        .into_iter()
        .filter(|(i, ..)| *i < cut)
        .collect();
    assert!(
        early.is_empty(),
        "weather changed before game time 12001 (RAIN_DELAY/THUNDER_DELAY >= 12000):\n{}",
        show_weather(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`/weather rain` → rainTime = thunderTime = R in
///   [12000, 24000], raining; at tick R rain flips off and thunder flips on
///   together).
/// EXPECT: after the 100-tick ramp the rain level first drops in a tick k
///   with 12000 <= k <= 24000 (SetTime bracket per module docs), and that
///   tick's weather packets are exactly RAIN_LEVEL 1.0F - 0.01F then
///   THUNDER_LEVEL 0.01F.
/// DETECTS: a fixed or out-of-range default rain duration, rain and thunder
///   timers that are not shared.
async fn rain_default_duration(b: &Backend) {
    let c = op_join(b, "RainDefault").await;
    let g0 = game_time(b, &c).await;
    let m = c.mark();
    expect_fb(b, &c, "weather rain", tr("commands.weather.set.rain", &[])).await;
    sprint(b, 24100).await;
    let ev = c.events_since(m);
    let i = first_drop(&ev, RAIN_LEVEL).unwrap_or_else(|| {
        panic!(
            "rain never stopped within 24100 ticks:\n{}",
            show_weather(&ev)
        )
    });
    let (before, after) = bracket(&ev, i);
    assert!(
        after.is_none_or(|g| g >= g0 + 12000) && before.is_some_and(|g| g <= g0 + 23999),
        "rain stopped between SetTime {before:?} and {after:?} (G0 {g0}); RAIN_DURATION is [12000, 24000]:\n{}",
        show_weather(&ev)
    );
    let w: Vec<(u8, f32)> = weather_at(&ev)
        .into_iter()
        .skip_while(|(j, ..)| *j < i)
        .take(2)
        .map(|(_, e, p)| (e, p))
        .collect();
    assert_eq!(
        w,
        vec![(RAIN_LEVEL, 1.0f32 - 0.01f32), (THUNDER_LEVEL, 0.01f32)],
        "the flip tick lowers rain and starts thunder (thunderTime == rainTime)"
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`/weather thunder` → both timers T in [3600,
///   15600], raining and thundering; both flip off in tick T).
/// EXPECT: after the ramp both levels first drop in a tick k with 3600 <= k
///   <= 15600, as the pair RAIN_LEVEL 0.99F, THUNDER_LEVEL 0.99F.
/// DETECTS: a fixed or out-of-range default thunder duration, rain
///   outliving the storm.
async fn thunder_default_duration(b: &Backend) {
    let c = op_join(b, "ThunderDefault").await;
    let g0 = game_time(b, &c).await;
    let m = c.mark();
    expect_fb(
        b,
        &c,
        "weather thunder",
        tr("commands.weather.set.thunder", &[]),
    )
    .await;
    sprint(b, 15700).await;
    let ev = c.events_since(m);
    let i = first_drop(&ev, RAIN_LEVEL).unwrap_or_else(|| {
        panic!(
            "storm never ended within 15700 ticks:\n{}",
            show_weather(&ev)
        )
    });
    let (before, after) = bracket(&ev, i);
    assert!(
        after.is_none_or(|g| g >= g0 + 3600) && before.is_some_and(|g| g <= g0 + 15599),
        "storm ended between SetTime {before:?} and {after:?} (G0 {g0}); THUNDER_DURATION is [3600, 15600]:\n{}",
        show_weather(&ev)
    );
    let w: Vec<(u8, f32)> = weather_at(&ev)
        .into_iter()
        .skip_while(|(j, ..)| *j < i)
        .take(2)
        .map(|(_, e, p)| (e, p))
        .collect();
    assert_eq!(
        w,
        vec![
            (RAIN_LEVEL, 1.0f32 - 0.01f32),
            (THUNDER_LEVEL, 1.0f32 - 0.01f32)
        ],
        "rain and thunder end in the same tick"
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`/weather clear` → clearWeatherTime C in [12000,
///   180000]; ticks 1..C stay clear; in tick C + 1 both timers (held at 1)
///   reach 0 and rain and thunder start together).
/// EXPECT: no weather packet before the last SetTime carrying <= G0 +
///   12000; the first weather packets are RAIN_LEVEL 0.01F, THUNDER_LEVEL
///   0.01F in a tick k <= 180001 (last SetTime before them <= G0 + 180000).
/// DETECTS: a default clear duration outside [12000, 180000], clear weather
///   that never ends, rain without thunder after a clear spell.
async fn clear_default_duration(b: &Backend) {
    let c = op_join(b, "ClearDefault").await;
    let g0 = game_time(b, &c).await;
    let m = c.mark();
    expect_fb(
        b,
        &c,
        "weather clear",
        tr("commands.weather.set.clear", &[]),
    )
    .await;
    sprint(b, 180100).await;
    let ev = c.events_since(m);
    let w = weather_at(&ev);
    let (i, ..) = *w
        .first()
        .unwrap_or_else(|| panic!("no weather change within 180100 ticks of /weather clear"));
    let (before, after) = bracket(&ev, i);
    assert!(
        after.is_none_or(|g| g > g0 + 12000) && before.is_some_and(|g| g <= g0 + 180000),
        "first weather change between SetTime {before:?} and {after:?} (G0 {g0}); the storm starts in tick C+1, C in [12000, 180000]:\n{}",
        show_weather(&ev)
    );
    let first: Vec<(u8, f32)> = w.iter().take(2).map(|(_, e, p)| (*e, *p)).collect();
    assert_eq!(
        first,
        vec![(RAIN_LEVEL, 0.01f32), (THUNDER_LEVEL, 0.01f32)],
        "rain and thunder start together after a clear spell"
    );
    c.assert_healthy();
}

dual! {
    edge_waudit_env_weather_natural_not_before_12000 / edge_waudit_env_weather_natural_not_before_12000_stock
        => natural_weather_not_before_12000();
    edge_waudit_env_weather_rain_default_duration / edge_waudit_env_weather_rain_default_duration_stock
        => rain_default_duration();
    edge_waudit_env_weather_thunder_default_duration / edge_waudit_env_weather_thunder_default_duration_stock
        => thunder_default_duration();
    edge_waudit_env_weather_clear_default_duration / edge_waudit_env_weather_clear_default_duration_stock
        => clear_default_duration();
}
