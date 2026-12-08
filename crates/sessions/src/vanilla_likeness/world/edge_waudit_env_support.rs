//! Shared helpers for the `edge_waudit_env_*` audit slice (sleep variants,
//! natural / default weather durations, End gateways, the overworld-side
//! portal search square and the `ServerEntity` forced resync). Status:
//! **Awaiting validation**.
//!
//! Nothing here computes an expected value: the helpers drive commands,
//! fast-forward the server and decode packets the harness leaves untyped.
//!
//! Fast-forward (`sprint`): stock runs `tick sprint <n>` on the console
//! (`server/commands/TickCommand.java` → `ServerTickRateManager
//! .requestGameToSprint`: unfreezes, runs `n` ticks without waiting, then
//! `finishTickSprint` restores the previous frozen state and broadcasts
//! `commands.tick.sprint.report` "Sprint completed with ..." to the console);
//! SmolMC advances its virtual clock by `n` ticks.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use std::time::Duration;

/// Runs `n` server ticks as fast as the backend can (see module docs).
/// Real time on stock is bounded by `60 s + n / 400 s` (the reference
/// server sprints a one-player flat world at well over 400 ticks/s).
pub(super) async fn sprint(b: &Backend, n: u64) {
    match b {
        Backend::SmolMc(s) => s.tick(n).await,
        Backend::Stock(s) => {
            let m = s.mark();
            s.command(&format!("tick sprint {n}"));
            let limit = Duration::from_secs(60 + n / 400);
            s.wait_line(m, |l| l.contains("Sprint completed"), limit, "tick sprint")
                .await;
            s.quiet().await;
            s.quiet().await;
        }
    }
}

/// `ClientboundSetTimePacket.gameTime` of every SetTime in `ev`, with its
/// index into `ev`.
pub(super) fn set_times(ev: &[Event]) -> Vec<(usize, i64)> {
    ev.iter()
        .enumerate()
        .filter_map(|(i, e)| match &e.pkt {
            Cb::SetTime { game_time, .. } => Some((i, *game_time)),
            _ => None,
        })
        .collect()
}

/// Weather `ClientboundGameEventPacket`s (START_RAINING 1, STOP_RAINING 2,
/// RAIN_LEVEL_CHANGE 7, THUNDER_LEVEL_CHANGE 8) with their index into `ev`.
pub(super) fn weather_at(ev: &[Event]) -> Vec<(usize, u8, f32)> {
    ev.iter()
        .enumerate()
        .filter_map(|(i, e)| match e.pkt {
            Cb::GameEvent { event, param } if matches!(event, 1 | 2 | 7 | 8) => {
                Some((i, event, param))
            }
            _ => None,
        })
        .collect()
}

/// The game times of the last SetTime before and the first SetTime after
/// event index `i` (`MinecraftServer.tickChildren` sends one every 20
/// server ticks, *before* the levels tick, carrying the game time at the
/// start of that tick).
pub(super) fn bracket(ev: &[Event], i: usize) -> (Option<i64>, Option<i64>) {
    let t = set_times(ev);
    let before = t.iter().rev().find(|(j, _)| *j < i).map(|x| x.1);
    let after = t.iter().find(|(j, _)| *j > i).map(|x| x.1);
    (before, after)
}

/// Describes weather events with their SetTime bracket for failures.
pub(super) fn show_weather(ev: &[Event]) -> String {
    weather_at(ev)
        .iter()
        .take(40)
        .map(|(i, e, p)| {
            let (a, z) = bracket(ev, *i);
            format!("  ({e}, {p}) between SetTime {a:?} and {z:?}")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Every `ClientboundPlayerPositionPacket` (position, yaw, pitch, relative
/// flags) in `ev`.
pub(super) fn positions(ev: &[Event]) -> Vec<([f64; 3], f32, f32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition {
                pos,
                yaw,
                pitch,
                relatives,
                ..
            } => Some((pos, yaw, pitch, relatives)),
            _ => None,
        })
        .collect()
}

/// `ClientboundBlockEventPacket`s (pos, b0, b1, block id) in `ev`.
pub(super) fn block_events(ev: &[Event]) -> Vec<([i32; 3], u8, u8, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::BlockEvent { pos, b0, b1, block } => Some((pos, b0, b1, block)),
            _ => None,
        })
        .collect()
}

/// Waits (bounded) until `c` has received a PlayerPosition since `mark`:
/// SmolMC up to `max` ticks, stock up to `max` quiet periods (players tick
/// in real time while the level is frozen). Panics with `what` otherwise.
pub(super) async fn wait_position(b: &Backend, c: &Client, mark: usize, max: u64, what: &str) {
    for _ in 0..max {
        if !positions(&c.events_since(mark)).is_empty() {
            return;
        }
        match b {
            Backend::SmolMc(s) => s.tick(1).await,
            Backend::Stock(s) => s.quiet().await,
        }
    }
    panic!(
        "{what}: no PlayerPosition within {max} ticks/quiet periods:\n{}",
        fmt_events(&c.events_since(mark))
    );
}

/// Lets `n` player ticks pass without level ticks on stock (`n` quiet
/// periods of >= 150 ms each, players tick at 20/s) or `n` ticks on SmolMC.
pub(super) async fn player_time(b: &Backend, n: u64) {
    for _ in 0..n {
        match b {
            Backend::SmolMc(s) => s.tick(1).await,
            Backend::Stock(s) => s.quiet().await,
        }
    }
}

/// UUID as the four big-endian ints of `UUIDUtil.CODEC`'s int-array form
/// (`core/UUIDUtil.java` `uuidToIntArray`).
pub(super) fn uuid_ints(u: [u8; 16]) -> [i32; 4] {
    let mut out = [0i32; 4];
    for (k, o) in out.iter_mut().enumerate() {
        *o = i32::from_be_bytes([u[4 * k], u[4 * k + 1], u[4 * k + 2], u[4 * k + 3]]);
    }
    out
}

#[test]
fn edge_waudit_env_support_self_check() {
    let mut u = [0u8; 16];
    u[0] = 0x80;
    u[3] = 1;
    u[15] = 0xff;
    assert_eq!(uuid_ints(u), [i32::MIN + 1, 0, 0, 255]);
}
