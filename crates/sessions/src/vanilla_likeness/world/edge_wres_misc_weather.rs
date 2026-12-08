//! Natural rain: the start upper bound and the rain length, asserted only
//! through bounds vanilla guarantees for every seed (World residual pass,
//! fork 5). Status: awaiting independent validation.
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`)
//! - `server/level/ServerLevel.java`: `RAIN_DELAY = UniformInt.of(12000,
//!   180000)`, `RAIN_DURATION = UniformInt.of(12000, 24000)` (inclusive);
//!   `advanceWeatherCycle`: with `clearWeatherTime` 0, a rain timer > 0 is
//!   decremented and flips `raining` when it reaches 0; a timer at 0 is
//!   resampled (`RAIN_DURATION` while raining, else `RAIN_DELAY`). The rain
//!   level then moves 0.01F toward the flag and a change is broadcast as
//!   GameEvent RAIN_LEVEL_CHANGE (7) in the same tick.
//! - `world/level/saveddata/WeatherData.java`: a new world starts with
//!   every timer 0 and no rain.
//!
//! DERIVATION (tick n of the world starts at game time n - 1):
//! - tick 1 samples D in [12000, 180000]; the timer reaches 0 in tick
//!   D + 1, so rain starts (first RAIN_LEVEL_CHANGE, 0.01) in tick
//!   k1 = D + 1 <= 180001, i.e. in a tick that starts at game time <= 180000;
//! - tick k1 + 1 samples R in [12000, 24000]; the timer reaches 0 in tick
//!   k2 = k1 + 1 + R, where the level first drops: k2 - k1 in [12001, 24001].
//!
//! TIMING METHOD (`edge_waudit_env_weather` module docs): an event in tick
//! k is preceded by SetTimes carrying <= k - 1 and followed by SetTimes
//! carrying >= k (`MinecraftServer.tickChildren`, every 20 ticks). With
//! (b, a) the last SetTime before and the first after an event: the start
//! bound needs b1 <= 180000; the length bounds need a2 - b1 >= 12002 and
//! b2 - a1 <= 24000. These are necessary consequences of the vanilla
//! bounds, resolved to the 20-tick SetTime period.
use super::edge_waudit_env_support::{bracket, show_weather, sprint, weather_at};
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::Event;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::stock::StockOptions;

const RAIN_LEVEL: u8 = 7;

/// The timing method needs SetTime every 20 ticks
/// (`MinecraftServer.tickChildren` → `forceGameTimeSynchronization`): checks
/// it over 41 ticks before the long fast-forward.
async fn require_time_sync(b: &Backend, c: &crate::vanilla_likeness::harness::Client) {
    let m = c.mark();
    sprint(b, 41).await;
    let n = super::edge_waudit_env_support::set_times(&c.events_since(m)).len();
    assert!(
        n >= 2,
        "PRECONDITION: vanilla sends a SetTime every 20 server ticks; {n} in 41 ticks"
    );
}

/// Index of the first RAIN_LEVEL_CHANGE (rain starts; levels begin at 0).
fn rain_start(ev: &[Event]) -> Option<usize> {
    weather_at(ev)
        .into_iter()
        .find(|w| w.1 == RAIN_LEVEL)
        .map(|w| w.0)
}

/// Index of the first RAIN_LEVEL_CHANGE that lowers the level.
fn rain_end(ev: &[Event]) -> Option<usize> {
    let mut last = 0.0f32;
    for (i, e, p) in weather_at(ev) {
        if e == RAIN_LEVEL {
            if p < last {
                return Some(i);
            }
            last = p;
        }
    }
    None
}

/// VANILLA: module docs (start bound).
/// EXPECT: fast-forwarding a fresh world by 180100 ticks, rain starts
///   (a RAIN_LEVEL_CHANGE arrives), and the last SetTime before the first
///   one carries game time <= 180000.
/// DETECTS: natural rain delays above 180000 ticks or rain never starting.
async fn natural_rain_start_bound(b: &Backend) {
    let c = b.join("RainLate").await;
    require_time_sync(b, &c).await;
    let m = c.mark();
    sprint(b, 180_100).await;
    let ev = c.events_since(m);
    let i = rain_start(&ev).unwrap_or_else(|| {
        panic!(
            "no rain within 180100 ticks of a fresh world (RAIN_DELAY <= 180000):\n{}",
            show_weather(&ev)
        )
    });
    let (before, _) = bracket(&ev, i);
    assert!(
        before.is_some_and(|g| g <= 180_000),
        "rain started after the SetTime {before:?}; it must start in a tick beginning at game time <= 180000:\n{}",
        show_weather(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (length bound).
/// EXPECT: fast-forwarding a fresh world by 204200 ticks, natural rain
///   starts and stops; with the SetTime brackets (b1, a1) of the start and
///   (b2, a2) of the first drop: a2 - b1 >= 12002 and b2 - a1 <= 24000.
/// DETECTS: natural rain shorter than RAIN_DURATION's 12000 or longer than
///   24000 ticks (e.g. a fixed or `/weather`-style duration).
async fn natural_rain_length_bound(b: &Backend) {
    let c = b.join("RainLength").await;
    require_time_sync(b, &c).await;
    let m = c.mark();
    sprint(b, 204_200).await;
    let ev = c.events_since(m);
    let i1 = rain_start(&ev).unwrap_or_else(|| {
        panic!(
            "no natural rain within 204200 ticks:\n{}",
            show_weather(&ev)
        )
    });
    let i2 = rain_end(&ev)
        .unwrap_or_else(|| panic!("natural rain never stopped:\n{}", show_weather(&ev)));
    let (b1, a1) = bracket(&ev, i1);
    let (b2, a2) = bracket(&ev, i2);
    let (Some(b1), Some(a1), Some(b2), Some(a2)) = (b1, a1, b2, a2) else {
        panic!(
            "SetTime brackets missing: start ({b1:?}, {a1:?}), end ({b2:?}, {a2:?}):\n{}",
            show_weather(&ev)
        );
    };
    assert!(
        a2 - b1 >= 12_002 && b2 - a1 <= 24_000,
        "rain from tick in ({b1}, {a1}] to tick in ({b2}, {a2}]: length must be in [12001, 24001]:\n{}",
        show_weather(&ev)
    );
    c.assert_healthy();
}

dual_with! {
    natural_rain_starts_by_game_time_180000 => natural_rain_start_bound() [StockOptions::default()];
    natural_rain_lasts_12001_to_24001_ticks => natural_rain_length_bound() [StockOptions::default()];
}
