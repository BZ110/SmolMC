//! Weather: `/weather` durations and units, exact per-tick rain/thunder
//! ramps and GameEvent ordering, timer expiry quirks, `advance_weather`,
//! join sync mid-ramp, and the no-lightning negative case.
//! Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `server/commands/WeatherCommand.java`: `clear|rain|thunder [duration]`,
//!   duration `TimeArgument.time(1)`; no duration samples `RAIN_DELAY`,
//!   `RAIN_DURATION` or `THUNDER_DURATION`. **26.3 has no `infinite`
//!   argument.**
//! - `server/MinecraftServer.java` `setWeatherParameters(clear, rainTime,
//!   raining, thundering)`: sets `thunderTime = rainTime` as well.
//! - `server/level/ServerLevel.java` `advanceWeatherCycle` (ported bit for
//!   bit in `edge_env_support::Wx`): with `clearWeatherTime > 0` the timers
//!   are forced to `thundering ? 0 : 1` / `raining ? 0 : 1`; otherwise each
//!   timer counts down and toggles its flag on reaching 0; levels move by
//!   `±0.01F` and clamp to `[0, 1]`; packets: RAIN_LEVEL_CHANGE(7) if
//!   changed, THUNDER_LEVEL_CHANGE(8) if changed, then on an `isRaining()`
//!   flip START(1)/STOP(2) followed by 7 and 8 again. `isRaining` =
//!   `(double) rainLevel > 0.2`.
//! - `server/players/PlayerList.java` `sendLevelInfo`: only while
//!   `level.isRaining()`: 1, 7 (`getRainLevel(1)`), 8 (`getThunderLevel(1)`
//!   = thunderLevel * rainLevel).
//! - `server/level/ServerLevel.java` `tickThunder`: lightning only when
//!   `isRaining() && isThundering()`.

use super::edge_env_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

fn model(setup: impl FnOnce(&mut Wx), ticks: usize, advance: bool) -> Vec<Vec<(u8, f32)>> {
    let mut w = Wx::fresh();
    setup(&mut w);
    (0..ticks).map(|_| w.step(advance)).collect()
}

/// VANILLA: `WeatherCommand.setRain(duration)` -> `setWeatherParameters(0,
///   100, true, false)`, so `rainTime = thunderTime = 100`. Each tick both
///   count down; on tick 100 both reach 0 and toggle: rain turns **off** and
///   thunder turns **on** (`thundering = !thundering`). `rainLevel` rises
///   by 0.01F for ticks 1..99, START_RAINING is sent on the tick
///   `(double) rainLevel` first exceeds 0.2 (order 7, 1, 7, 8), and on tick
///   100 rain falls by 0.01 while THUNDER_LEVEL_CHANGE(0.01) starts.
/// EXPECT: the 110 ticks after `/weather rain 100` produce exactly the
///   packets of the `Wx` model, tick by tick (feedback
///   `commands.weather.set.rain`).
/// DETECTS: duration ignored, rain stopping a tick early/late, a missing
///   thunder flip at expiry, wrong START_RAINING tick or packet order, a
///   ramp step other than 0.01F.
async fn rain_100_ramps_then_flips_to_thunder(b: &Backend) {
    let op = op_join(b, "RainTimer").await;
    expect_fb(
        b,
        &op,
        "weather rain 100",
        tr("commands.weather.set.rain", &[]),
    )
    .await;
    let got = weather_per_tick(b, &op, 110).await;
    let want = model(|w| w.set(0, 100, true, false), 110, true);
    assert_weather_ticks("/weather rain 100", &got, &want);
    op.assert_healthy();
}

/// VANILLA: `setThunder(30)` -> `setWeatherParameters(0, 30, true, true)`:
///   both levels rise together for 29 ticks; on tick 30 both timers toggle
///   their flags off and both levels start falling.
/// EXPECT: the 40 ticks after `/weather thunder 30` match the model exactly
///   (feedback `commands.weather.set.thunder`).
/// DETECTS: thunder outlasting its duration, only one level ramping, or a
///   wrong 7/8 packet order.
async fn thunder_30_ends_both_levels_together(b: &Backend) {
    let op = op_join(b, "ThunderTimer").await;
    expect_fb(
        b,
        &op,
        "weather thunder 30",
        tr("commands.weather.set.thunder", &[]),
    )
    .await;
    let got = weather_per_tick(b, &op, 40).await;
    let want = model(|w| w.set(0, 30, true, true), 40, true);
    assert_weather_ticks("/weather thunder 30", &got, &want);
    op.assert_healthy();
}

/// VANILLA: `setClear(20)` -> `setWeatherParameters(20, 0, false, false)`.
///   While `clearWeatherTime > 0` the timers are forced to 1, so on the
///   first tick after the clear period (tick 21) both timers reach 0 and
///   both flags toggle **on**: a clear period always ends in rain *and*
///   thunder. Levels stay 0 (no packets) for ticks 1..20.
/// EXPECT: no weather packets for 20 ticks, then from tick 21 the model's
///   rain + thunder ramp (checked through tick 45, including START_RAINING).
/// DETECTS: clear duration off by one, a clear period ending in plain rain
///   or nothing, packets sent while levels stay 0.
async fn clear_20_then_storm_starts_on_tick_21(b: &Backend) {
    let op = op_join(b, "ClearTimer").await;
    expect_fb(
        b,
        &op,
        "weather clear 20",
        tr("commands.weather.set.clear", &[]),
    )
    .await;
    let got = weather_per_tick(b, &op, 45).await;
    let want = model(|w| w.set(20, 0, false, false), 45, true);
    assert!(
        want[..20].iter().all(Vec::is_empty) && !want[20].is_empty(),
        "model sanity"
    );
    assert_weather_ticks("/weather clear 20", &got, &want);
    op.assert_healthy();
}

/// VANILLA: `TimeArgument.parse` for the duration: `s` = 20 ticks, rounding
///   `Math.round(value * factor)`, minimum 1 -> `argument.time.tick_count_too_low
///   [min, value]`; a non-number fails `StringReader.readFloat` with
///   `parsing.float.expected`; an unknown unit `argument.time.invalid_unit`.
///   `0.03s` -> `round(0.6F)` = 1 tick: tick 1 toggles rain **off** and
///   thunder **on** before the rain level ever rises, so the only packet is
///   THUNDER_LEVEL_CHANGE(0.01).
/// EXPECT: `rain 0` and `rain 0.02s` fail with `tick_count_too_low[1,0]`,
///   `clear infinite` fails with `parsing.float.expected`, `rain 5x` with
///   `argument.time.invalid_unit`, none of them changes the weather (no
///   packets over 3 ticks); `rain 0.03s` succeeds and yields only
///   `[(8, 0.01)]`, `[(8, 0.02)]`, `[(8, 0.03)]` on ticks 1..3; `rain 1s`
///   behaves exactly like `rain 20` (model, 25 ticks).
/// DETECTS: a vanilla-absent `infinite` keyword accepted, seconds treated
///   as ticks, truncation instead of rounding, zero durations accepted,
///   parse failures that still change the weather.
async fn duration_units_bounds_and_infinite(b: &Backend) {
    let op = op_join(b, "WeatherUnits").await;
    for (cmd, want) in [
        (
            "weather rain 0",
            tr("argument.time.tick_count_too_low", &[n(1.0), n(0.0)]),
        ),
        (
            "weather rain 0.02s",
            tr("argument.time.tick_count_too_low", &[n(1.0), n(0.0)]),
        ),
        ("weather clear infinite", tr("parsing.float.expected", &[])),
        ("weather rain 5x", tr("argument.time.invalid_unit", &[])),
    ] {
        expect_fb(b, &op, cmd, want).await;
    }
    let idle = weather_per_tick(b, &op, 3).await;
    assert!(
        idle.iter().all(Vec::is_empty),
        "failed /weather changed weather: {idle:?}"
    );
    expect_fb(
        b,
        &op,
        "weather rain 0.03s",
        tr("commands.weather.set.rain", &[]),
    )
    .await;
    let got = weather_per_tick(b, &op, 3).await;
    let want = model(|w| w.set(0, 1, true, false), 3, true);
    assert!(
        want.iter().all(|t| t.len() == 1 && t[0].0 == THUNDER_LEVEL),
        "model sanity: {want:?}"
    );
    assert_weather_ticks("/weather rain 0.03s (1 tick)", &got, &want);
    op.assert_healthy();
}

/// Second half of the unit checks on a fresh world: `1s` == 20 ticks.
async fn rain_1s_equals_20_ticks(b: &Backend) {
    let op = op_join(b, "WeatherSecs").await;
    expect_fb(
        b,
        &op,
        "weather rain 1s",
        tr("commands.weather.set.rain", &[]),
    )
    .await;
    let got = weather_per_tick(b, &op, 25).await;
    let want = model(|w| w.set(0, 20, true, false), 25, true);
    assert_weather_ticks("/weather rain 1s", &got, &want);
    op.assert_healthy();
}

/// VANILLA: `advanceWeatherCycle` only counts timers down when
///   `GameRules.ADVANCE_WEATHER` (`advance_weather`) is true; the level
///   ramps still run from the stored flags.
/// EXPECT: with `advance_weather false`, `/weather rain 20` keeps raining
///   past tick 20: the 40 ticks match the model with timers frozen (a
///   plain +0.01 ramp, START_RAINING once, no stop, no thunder).
/// DETECTS: durations expiring although weather advancement is off, or the
///   rule freezing the level ramps too.
async fn advance_weather_false_freezes_timers(b: &Backend) {
    let op = op_join(b, "NoWeatherCycle").await;
    let ev = run(b, &op, "gamerule advance_weather false").await;
    assert_eq!(
        feedback(&ev).first().map(|t| t.key.as_str()),
        Some("commands.gamerule.set")
    );
    expect_fb(
        b,
        &op,
        "weather rain 20",
        tr("commands.weather.set.rain", &[]),
    )
    .await;
    let got = weather_per_tick(b, &op, 40).await;
    let want = model(|w| w.set(0, 20, true, false), 40, false);
    assert_weather_ticks("/weather rain 20 with advance_weather=false", &got, &want);
    op.assert_healthy();
}

/// VANILLA: `PlayerList.sendLevelInfo`: weather packets only when
///   `level.isRaining()` (`rainLevel > 0.2`); THUNDER_LEVEL_CHANGE carries
///   `getThunderLevel(1.0F)` = `thunderLevel * rainLevel`, not the raw level.
/// EXPECT: a player joining 10 ticks after `/weather thunder 1000` (rain
///   about 0.1) receives no START_RAINING; a player joining after 30 ticks
///   receives, as its first weather events, exactly `[(1, 0.0), (7, r),
///   (8, t * r)]` where `r`/`t` are the last rain/thunder levels broadcast
///   to the operator (on the frozen stock server these equal the model's
///   tick-30 levels, also asserted there).
/// DETECTS: weather sync at join below the 0.2 threshold, or the raw
///   thunder level instead of the rain-scaled one.
/// LIMITS: SmolMC's `Server::join` may run ticks while the joiner logs in,
///   so the expectation is tied to the last broadcast levels rather than to
///   a fixed tick count.
async fn join_mid_ramp_uses_threshold_and_scaled_thunder(b: &Backend) {
    let op = op_join(b, "StormStart").await;
    let m = op.mark();
    expect_fb(
        b,
        &op,
        "weather thunder 1000",
        tr("commands.weather.set.thunder", &[]),
    )
    .await;
    b.tick(10).await;
    let early = b.join("EarlyJoin").await;
    let early_ev = weather_events(&early.events_since(0));
    assert!(
        !early_ev.iter().any(|e| e.0 == START_RAINING),
        "join below rainLevel 0.2 must not send START_RAINING: {early_ev:?}"
    );
    b.tick(20).await;
    let seen = weather_events(&op.events_since(m));
    let r = seen
        .iter()
        .rev()
        .find(|e| e.0 == RAIN_LEVEL)
        .map(|e| e.1)
        .expect("rain level broadcast");
    let t = seen
        .iter()
        .rev()
        .find(|e| e.0 == THUNDER_LEVEL)
        .map(|e| e.1)
        .expect("thunder level broadcast");
    if b.is_stock() {
        let mut w = Wx::fresh();
        w.set(0, 1000, true, true);
        for _ in 0..30 {
            w.step(true);
        }
        assert_eq!(
            (r, t),
            (w.rain, w.thunder),
            "stock levels after 30 frozen-stepped ticks"
        );
    }
    let late = b.join("LateJoin").await;
    let ev = weather_events(&late.events_since(0));
    assert_eq!(
        ev.get(..3),
        Some(
            &[
                (START_RAINING, 0.0),
                (RAIN_LEVEL, r),
                (THUNDER_LEVEL, t * r)
            ][..]
        ),
        "join sync during a thunderstorm at rain {r}, thunder {t}: {ev:?}"
    );
    op.assert_healthy();
    early.assert_healthy();
    late.assert_healthy();
}

/// VANILLA: `ServerLevel.tickThunder` strikes only when `raining &&
///   isThundering()` (`getThunderLevel(1) > 0.9`); `/weather rain 1000`
///   leaves `thundering` false for 1000 ticks.
/// EXPECT: no `lightning_bolt` AddEntity during 300 ticks of plain rain.
/// DETECTS: lightning in rain without thunder.
/// LIMITS: the positive case (a strike during thunder) is a 1/100000 per
///   chunk per tick roll and is not bounded usefully.
async fn plain_rain_never_spawns_lightning(b: &Backend) {
    let op = op_join(b, "RainOnly").await;
    expect_fb(
        b,
        &op,
        "weather rain 1000",
        tr("commands.weather.set.rain", &[]),
    )
    .await;
    let m = op.mark();
    b.tick_bulk(300).await;
    let bolt = vanilla::entity_type("lightning_bolt");
    let bolts = op
        .events_since(m)
        .iter()
        .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == bolt))
        .count();
    assert_eq!(bolts, 0, "lightning during rain without thunder");
    op.assert_healthy();
}

dual! {
    edge_env_weather_rain_100_ramps_then_flips_to_thunder / edge_env_weather_rain_100_ramps_then_flips_to_thunder_stock
        => rain_100_ramps_then_flips_to_thunder();
    edge_env_weather_thunder_30_ends_both_levels_together / edge_env_weather_thunder_30_ends_both_levels_together_stock
        => thunder_30_ends_both_levels_together();
    edge_env_weather_clear_20_then_storm_starts_on_tick_21 / edge_env_weather_clear_20_then_storm_starts_on_tick_21_stock
        => clear_20_then_storm_starts_on_tick_21();
    edge_env_weather_duration_units_bounds_and_infinite / edge_env_weather_duration_units_bounds_and_infinite_stock
        => duration_units_bounds_and_infinite();
    edge_env_weather_rain_1s_equals_20_ticks / edge_env_weather_rain_1s_equals_20_ticks_stock
        => rain_1s_equals_20_ticks();
    edge_env_weather_advance_weather_false_freezes_timers / edge_env_weather_advance_weather_false_freezes_timers_stock
        => advance_weather_false_freezes_timers();
    edge_env_weather_join_mid_ramp_uses_threshold_and_scaled_thunder / edge_env_weather_join_mid_ramp_uses_threshold_and_scaled_thunder_stock
        => join_mid_ramp_uses_threshold_and_scaled_thunder();
    edge_env_weather_plain_rain_never_spawns_lightning / edge_env_weather_plain_rain_never_spawns_lightning_stock
        => plain_rain_never_spawns_lightning();
}
