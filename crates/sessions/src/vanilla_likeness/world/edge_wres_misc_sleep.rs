//! The time-of-day boundary for sleeping, derived bit-exactly from the
//! `day` timeline's sky-light track (World residual pass, fork 5). Status:
//! awaiting independent validation.
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`, data
//! `unz/data/minecraft/`)
//! - `server/level/ServerPlayer.java` `startSleepInBed`: range and
//!   obstruction checks, `setRespawnPosition` (chat
//!   `block.minecraft.set_spawn`), then `BedRule.canSleep` → the rule's
//!   problem `block.minecraft.bed.no_sleep` (overlay); otherwise sleep
//!   (pose SLEEPING).
//! - `world/attribute/BedRule.java`: the overworld default
//!   `CAN_SLEEP_WHEN_DARK` (`EnvironmentAttributes.BED_RULE`) tests
//!   `Level.isDarkOutside` = `!isBrightOutside` = `skyDarken >= 4`.
//! - `world/level/Level.java` `updateSkyBrightness`: `skyDarken = (int)
//!   (15.0F - SKY_LIGHT_LEVEL)`; `ServerLevel.tick` calls it every server
//!   tick (also while the tick rate is frozen) before `tickTime`.
//! - `world/attribute/EnvironmentAttributes.java`: `SKY_LIGHT_LEVEL`
//!   defaults to 15.0F; `data/minecraft/timeline/day.json` (period 24000,
//!   overworld clock) multiplies it by a linear track with keyframes
//!   133 → 1.0, 11867 → 1.0, 13670 → 0.26666668, 22330 → 0.26666668
//!   (`KeyframeTrack` default ease LINEAR, `FloatModifier.MULTIPLY`).
//! - `util/KeyframeTrackSampler.java` `sample`: `floorMod(ticks, 24000)`,
//!   the first segment whose end is after the time (wrap segments
//!   [-1670, 133] and [22330, 24133]), `alpha = (float)(t - from) /
//!   (float)(to - from)`, `Mth.lerp(alpha, from, to)` = `from + alpha *
//!   (to - from)`, all in float.
//!
//! [`sky_dark`] ports that float arithmetic; [`edge_wres_misc_sleep_anchor`]
//! shows the only flips in a day are at 12523 (dark from) and 23478 (bright
//! from): sky light 11.003882 at 12522, 10.997781 at 12523, 10.997781 at
//! 23477, 11.003883 at 23478. In clear weather (a fresh world) no other
//! layer changes the value.
use super::edge_env_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};

const FOOT: [i32; 3] = [2, 64, 0];
const HEAD: [i32; 3] = [2, 64, -1];
const POSE_SLEEPING: i32 = 2;

/// `Level.isDarkOutside` in clear weather at overworld day time `t`
/// (module docs; every operation rounded to f32 as Java does).
fn sky_light(t: i64) -> f32 {
    let t = t.rem_euclid(24000);
    let v1 = 0.266_666_68_f32;
    let segs: [(i64, f32, i64, f32); 5] = [
        (-1670, v1, 133, 1.0),
        (133, 1.0, 11867, 1.0),
        (11867, 1.0, 13670, v1),
        (13670, v1, 22330, v1),
        (22330, v1, 24133, 1.0),
    ];
    let &(a, va, z, vz) = segs.iter().find(|s| t < s.2).unwrap_or(&segs[4]);
    let f = if t <= a {
        va
    } else if t >= z {
        vz
    } else {
        let alpha = (t - a) as f32 / (z - a) as f32;
        va + alpha * (vz - va)
    };
    15.0_f32 * f
}

fn sky_dark(t: i64) -> bool {
    (15.0_f32 - sky_light(t)) as i32 >= 4
}

async fn settle(b: &Backend, n: u64) {
    match b {
        Backend::SmolMc(s) => s.tick(n).await,
        Backend::Stock(s) => {
            for _ in 0..n.max(3) {
                s.quiet().await;
            }
        }
    }
}

/// VANILLA: module docs.
/// EXPECT: with the level tick frozen, `/time set T`, then a click on the
///   bed: at T = 12522 and 23478 the player gets `block.minecraft.set_spawn`
///   then the overlay `block.minecraft.bed.no_sleep` and does not sleep; at
///   T = 12523 and 23477 it sleeps (pose SLEEPING) with no bed overlay.
/// DETECTS: a threshold off by one or more ticks (integer sky-light
///   tables, a different easing, rounding instead of truncation), sleeping
///   gated on a fixed tick range.
/// LIMITS: stock: the level tick is frozen, so `skyDarken` is recomputed at
///   T by the frozen ticks before the click (`ServerLevel.tick` runs
///   `updateSkyBrightness` without `tickTime`).
async fn sleep_at(b: &Backend, t: i64, sleeps: bool) {
    b.freeze().await;
    let c = op_join(b, "DuskSleeper").await;
    stock_console(b, "gamerule spawn_monsters false", "is now set to").await;
    b.set_block(HEAD, "white_bed", &[("facing", "north"), ("part", "head")])
        .await;
    b.set_block(FOOT, "white_bed", &[("facing", "north"), ("part", "foot")])
        .await;
    expect_fb(
        b,
        &c,
        &format!("time set {t}"),
        tr(
            "commands.time.set.absolute",
            &[s("minecraft:overworld"), n(t as f64)],
        ),
    )
    .await;
    settle(b, 3).await;
    let m = c.mark();
    c.send(out::use_item_on(0, FOOT, 1, [0.5, 0.5625, 0.5], false, 7));
    settle(b, 5).await;
    let ev = c.events_since(m);
    check(t, &ev, &c, sleeps);
    c.assert_healthy();
}

fn check(t: i64, ev: &[Event], c: &Client, sleeps: bool) {
    let slept = poses(ev, c.entity()).contains(&POSE_SLEEPING);
    let spawn = chat_keys(ev)
        .iter()
        .any(|k| k == "block.minecraft.set_spawn");
    let over: Vec<String> = overlays(ev).into_iter().map(|t| t.key).collect();
    assert!(
        spawn,
        "T={t}: the bed sets the spawn first (block.minecraft.set_spawn):\n{}",
        fmt_events(ev)
    );
    if sleeps {
        assert!(
            slept,
            "T={t}: dark (skyDarken >= 4), vanilla sleeps:\n{}",
            fmt_events(ev)
        );
        assert!(
            !over.iter().any(|k| k.starts_with("block.minecraft.bed.")),
            "T={t}: no bed problem, got {over:?}"
        );
    } else {
        assert!(!slept, "T={t}: bright (skyDarken < 4), vanilla refuses");
        assert_eq!(
            over.first().map(String::as_str),
            Some("block.minecraft.bed.no_sleep"),
            "T={t}: overlays {over:?}"
        );
    }
}

dual_with! {
    sleep_refused_at_12522_evening => sleep_at(12522, false) [StockOptions::default()];
    sleep_allowed_at_12523_evening => sleep_at(12523, true) [StockOptions::default()];
    sleep_allowed_at_23477_morning => sleep_at(23477, true) [StockOptions::default()];
    sleep_refused_at_23478_morning => sleep_at(23478, false) [StockOptions::default()];
}

/// Unit anchor for the float port: the only darkness flips in a day are at
/// 12523 and 23478, with the sky-light values quoted in the module docs.
#[test]
fn edge_wres_misc_sleep_anchor() {
    let flips: Vec<(i64, bool)> = (1..24000)
        .filter(|&t| sky_dark(t) != sky_dark(t - 1))
        .map(|t| (t, sky_dark(t)))
        .collect();
    assert_eq!(flips, vec![(12523, true), (23478, false)]);
    assert_eq!(sky_light(12522), 11.003_882_f32);
    assert_eq!(sky_light(12523), 10.997_781_f32);
    assert_eq!(sky_light(23477), 10.997_781_f32);
    assert_eq!(sky_light(23478), 11.003_883_f32);
    assert!(!sky_dark(6000) && sky_dark(18000));
}
