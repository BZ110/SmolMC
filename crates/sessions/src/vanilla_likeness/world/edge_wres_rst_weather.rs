//! Weather state and timers across a same-world server restart. Stock
//! witness for `edge_dims_level::rain_persists_across_restart`, extended
//! to thunder and to the three weather timers. Status: awaiting
//! independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/saveddata/WeatherData.java` is `SavedData` with
//!   `clear_weather_time`, `rain_time`, `thunder_time`, `raining`,
//!   `thundering`; saved on `stop` (`MinecraftServer.stopServer`).
//! - `server/level/ServerLevel.java` constructor → `prepareWeather`: a
//!   loaded raining world starts with `rainLevel = 1`, and with
//!   `thunderLevel = 1` when also thundering (the levels themselves are not
//!   saved).
//! - `PlayerList.sendLevelInfo`: when `level.isRaining()` the join gets
//!   GameEvent START_RAINING (1, 0.0), RAIN_LEVEL_CHANGE (7,
//!   `getRainLevel(1)`), THUNDER_LEVEL_CHANGE (8, `getThunderLevel(1)` =
//!   thunder * rain).
//! - `ServerLevel.advanceWeatherCycle`: timers only change while
//!   `advance_weather` is true (a game rule, itself persisted); the levels
//!   move 0.01 per tick toward the flags (bit-faithful port:
//!   `edge_env_support::Wx`).
//! - `server/commands/WeatherCommand.java`: `thunder <d>` →
//!   `setWeatherParameters(0, d, true, true)`; `clear <d>` →
//!   `setWeatherParameters(d, 0, false, false)` (`thunderTime = rainTime`).
use super::edge_env_support::{
    Wx, assert_weather_ticks, expect_fb, s, tr, weather_events, weather_per_tick,
};
use super::edge_wres_rst_support::*;
use crate::vanilla_likeness::harness::fmt_events;

const P: &str = "WresWx";

/// Sets `advance_weather` false, runs `/weather <cmd>`, restarts, checks
/// the join weather packets, re-enables `advance_weather` and compares the
/// next `ticks` ticks of weather packets with the vanilla model started
/// from `model`.
async fn timers(r: &mut Rr, cmd: &str, key: &str, join: &[(u8, f32)], mut model: Wx, ticks: usize) {
    let c = r.join(P).await;
    {
        let b = r.b();
        op(b, &c).await;
        expect_fb(
            b,
            &c,
            "gamerule advance_weather false",
            tr("commands.gamerule.set", &[s("advance_weather"), s("false")]),
        )
        .await;
        expect_fb(b, &c, &format!("weather {cmd}"), tr(key, &[])).await;
    }
    let c = r.restart(vec![c], &[P]).await.remove(0);
    let b = r.b();
    let ev = c.events_since(0);
    assert_eq!(
        weather_events(&ev),
        join,
        "weather GameEvents at the rejoin after the restart (vanilla sendLevelInfo):\n{}",
        fmt_events(&ev)
    );
    op(b, &c).await;
    expect_fb(
        b,
        &c,
        "gamerule advance_weather true",
        tr("commands.gamerule.set", &[s("advance_weather"), s("true")]),
    )
    .await;
    let got = weather_per_tick(b, &c, ticks).await;
    let want: Vec<_> = (0..ticks).map(|_| model.step(true)).collect();
    assert_weather_ticks(
        &format!("after `/weather {cmd}` and a restart"),
        &got,
        &want,
    );
    c.assert_healthy();
}

/// VANILLA: module docs.
/// EXPECT: after `advance_weather false`, `/weather thunder 37` and a
///   restart, the rejoin gets exactly (1, 0.0), (7, 1.0), (8, 1.0); with
///   `advance_weather` back on, ticks 1..36 send nothing and tick 37 sends
///   (7, 0.99), (8, 0.99) (both 37-tick timers expire together), tick 38
///   (7, 0.98), (8, 0.98).
/// WHY: the timers were frozen by `advance_weather false` across the
///   restart, so the remaining time is exactly the 37 the command set.
/// DETECTS: rain or thunder lost by a restart, the levels not restored to
///   1, rain/thunder timers reset or resampled (no change at tick 37).
async fn thunder_timers(r: &mut Rr) {
    let mut m = Wx::fresh();
    m.set(0, 37, true, true);
    (m.rain, m.o_rain, m.thunder, m.o_thunder) = (1.0, 1.0, 1.0, 1.0);
    timers(
        r,
        "thunder 37",
        "commands.weather.set.thunder",
        &[(1, 0.0), (7, 1.0), (8, 1.0)],
        m,
        38,
    )
    .await;
}

/// VANILLA: module docs.
/// EXPECT: after `advance_weather false`, `/weather clear 23` and a
///   restart, the rejoin gets no weather packet; with `advance_weather`
///   on, ticks 1..23 send nothing (the clear timer counts down and holds
///   both other timers at 1), tick 24 starts rain and thunder together:
///   (7, 0.01), (8, 0.01); tick 25 (7, 0.02), (8, 0.02).
/// DETECTS: the clear-weather timer lost (natural delays of >= 12000
///   ticks instead), rain/thunder starting at another tick.
async fn clear_timer(r: &mut Rr) {
    let mut m = Wx::fresh();
    m.set(23, 0, false, false);
    timers(r, "clear 23", "commands.weather.set.clear", &[], m, 25).await;
}

dual_rst! {
    /// Witnesses `edge_dims_level::rain_persists_across_restart`.
    thunder_and_rain_timers_persist_across_restart => thunder_timers;
    clear_weather_timer_persists_across_restart => clear_timer;
}
