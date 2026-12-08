//! Level data across a same-world server restart: world clocks and game
//! time, game rules, difficulty and its lock, world border (center, size
//! lerp in progress, warning and damage settings). Stock witnesses for the
//! SmolMC-only rows of `edge_dims_level.rs`. Status: awaiting independent
//! validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/MinecraftServer.java` `stopServer` saves players, chunks, level
//!   data and saved data; `server/Main` loads the existing world on the
//!   next start.
//! - Clocks: `world/clock/ServerClockManager.java` is `SavedData`
//!   (`PackedClockStates`: per clock `ClockState(totalTicks, partialTick,
//!   rate, paused)`); `init` → `ServerClockInstance.loadFrom` restores all
//!   four fields; `packNetworkState` sends `(totalTicks, partialTick,
//!   paused || !advance_time ? 0 : rate)`; `PlayerList.sendLevelInfo` sends
//!   `createFullSyncPacket` (game time + every clock) at join. Game time is
//!   `PrimaryLevelData` `Time` (`ServerLevel.tickTime`).
//! - Game rules: level data (`GameRules` codec); `GameRuleCommand` query →
//!   `commands.gamerule.query` [id, serialized value].
//! - Difficulty: `PrimaryLevelData` stores `Difficulty` and
//!   `DifficultyLocked`, BUT `DedicatedServer.initServer` → `loadLevel`
//!   (`MinecraftServer.java:423`) → `DedicatedServer.forceDifficulty`
//!   → `setDifficulty(properties.difficulty, ignoreLock = true)`: every
//!   dedicated-server start resets the difficulty to the `difficulty`
//!   property (default EASY, `DedicatedServerProperties`). `/difficulty`
//!   (`DifficultyCommand.setDifficulty` → `MinecraftServer.setDifficulty(d,
//!   true)`) changes only the level data, not `server.properties`. The lock
//!   (`setDifficultyLocked`) is untouched by `forceDifficulty`.
//! - World border: `world/level/border/WorldBorder.java` is `SavedData`
//!   (`Settings`: center, damage per block, safe zone, warning blocks and
//!   time, size, lerp time, lerp target); `applyInitialSettings` restarts a
//!   saved lerp with `lerpSizeBetween(size, lerpTarget, lerpTime)`;
//!   `MovingBorderExtent.getSize` = `Mth.lerp((duration - progress) /
//!   duration, from, to)`, `progress` decremented per border tick
//!   (`ServerLevel.tick`, only while the tick rate runs normally).
//!   `ClientboundInitializeBorderPacket(border)`: centerX, centerZ,
//!   `getSize`, `getLerpTarget`, `getLerpTime` (remaining ticks), absolute
//!   max size, warning blocks, warning time. `WorldBorderCommand` throws
//!   `*.failed` when a setting equals the current value (damage buffer and
//!   amount are not on the wire, so this is their only wire witness).
use super::edge_env_support::{A, clock_id, clock_packets, expect_fb, feedback, n, run, s, tr};
use super::edge_waudit_env_support::sprint;
use super::edge_waudit_net_support::{difficulties, lock_difficulty};
use super::edge_wres_rst_support::*;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::{Client, Event, backend::Backend};
use crate::vanilla_likeness::vanilla;

const P: &str = "WresLvl";
const OW: &str = "minecraft:overworld";
const END: &str = "minecraft:the_end";

/// `time query gametime` → `commands.time.query.gametime` [gameTime].
async fn game_time(b: &Backend, c: &Client) -> f64 {
    let ev = run(b, c, "time query gametime").await;
    match feedback(&ev).first() {
        Some(t) if t.key == "commands.time.query.gametime" => match t.args.first() {
            Some(A::N(v)) => *v,
            other => panic!("gametime argument {other:?}"),
        },
        other => panic!("`/time query gametime`: {other:?}"),
    }
}

/// `time of <clock> query time` → `commands.time.query.absolute` [clock, total].
async fn clock_total(b: &Backend, c: &Client, clock: &str) -> f64 {
    let ev = run(b, c, &format!("time of {clock} query time")).await;
    match feedback(&ev).first() {
        Some(t) if t.key == "commands.time.query.absolute" && t.args.len() == 2 => {
            match t.args[1] {
                A::N(v) => v,
                ref other => panic!("total {other:?}"),
            }
        }
        other => panic!("`/time of {clock} query time`: {other:?}"),
    }
}

/// `ClientboundInitializeBorderPacket` fields (see module docs).
#[derive(Debug, PartialEq)]
struct Border {
    center: [f64; 2],
    old_size: f64,
    new_size: f64,
    lerp: i64,
    max: i32,
    warn_blocks: i32,
    warn_time: i32,
}
fn border(raw: &[u8]) -> Border {
    let mut r = Rd::new(raw);
    Border {
        center: [r.f64().unwrap(), r.f64().unwrap()],
        old_size: r.f64().unwrap(),
        new_size: r.f64().unwrap(),
        lerp: r.varlong().unwrap(),
        max: r.varint().unwrap(),
        warn_blocks: r.varint().unwrap(),
        warn_time: r.varint().unwrap(),
    }
}
fn borders(ev: &[Event]) -> Vec<Border> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::INITIALIZE_BORDER)
        .map(|e| border(&e.raw))
        .collect()
}

/// Runs `/cmd` and records a deviation if its first feedback line is not
/// `want` (instead of failing at once, so every persisted value is reported).
async fn row(b: &Backend, c: &Client, bad: &mut Vec<String>, cmd: &str, key: &str, args: &[A]) {
    let ev = run(b, c, cmd).await;
    let fb = feedback(&ev);
    let want = tr(key, args);
    if fb.first() != Some(&want) {
        bad.push(format!("/{cmd}: vanilla {want:?}, got {fb:?}"));
    }
}

/// Border lerp length used below (ticks; `TimeArgument` without unit).
const LERP: i64 = 20_000;

/// VANILLA: module docs.
/// PATH: set-up as an operator (time, game rules, difficulty + lock
///   packet, border) under `tick freeze` → `stop` (save) → new server on
///   the same world → `tick freeze` → rejoin → `sendLevelInfo` /
///   `placeNewPlayer` packets and command read-backs.
/// EXPECT (each row reported individually):
///   1. clocks: the join full-sync SetTime has game time >= the game time
///      queried before the stop; overworld clock (1234, 0.0, rate 0.0:
///      paused); End clock total >= its pre-stop total, rate 0.5;
///      `/time pause` → `commands.time.pause.already_paused`
///      [minecraft:overworld]; `/time of minecraft:the_end rate 0.5` →
///      `commands.time.rate.already_same` [minecraft:the_end, 0.5];
///      `/time query time` → `commands.time.query.absolute`
///      [minecraft:overworld, 1234].
///   2. game rules: `fall_damage` false, `max_entity_cramming` 7,
///      `players_sleeping_percentage` 37 (`commands.gamerule.query`).
///   3. difficulty: the first ChangeDifficulty after the restart is
///      (1 EASY, locked true): the lock persists, the `/difficulty hard`
///      value does not (dedicated `forceDifficulty`).
///   4. border: InitializeBorder center (10.5, -20.5), lerp target 50,
///      remaining lerp ticks `lt` with `LERP - 2000 <= lt <= LERP`, current
///      size exactly `Mth.lerp((LERP - lt) / LERP, 100, 50)`, absolute max
///      29999984, warning blocks 7, warning time 33; re-issuing center,
///      warning distance/time, damage buffer 3 and damage amount 0.5 fails
///      with the four/five `*.failed` keys.
/// WHY: the paused overworld clock and the frozen level make clock 1 and
///   the warnings exact; the End clock, the game time and the lerp run for
///   the few ticks between the new server's "Done" and `tick freeze`
///   (bounded by 2000 ticks = 100 s), so they get lower bounds plus the
///   exact lerp relation. 20000 = `LERP`.
/// DETECTS: game time or clocks reset by a restart, pause/rate not saved,
///   game rules reset, difficulty persisted (or the lock lost), border
///   settings or the lerp dropped.
/// LIMITS: `edge_dims_level::difficulty_persists_across_restart` expects
///   HARD after a restart; this contradicts it (see the area doc).
async fn level_data(r: &mut Rr) {
    let mut bad = Vec::new();
    let c = r.join(P).await;
    let (g0, e0) = {
        let b = r.b();
        op(b, &c).await;
        expect_fb(
            b,
            &c,
            "time set 1234",
            tr("commands.time.set.absolute", &[s(OW), n(1234.0)]),
        )
        .await;
        expect_fb(b, &c, "time pause", tr("commands.time.pause", &[s(OW)])).await;
        expect_fb(
            b,
            &c,
            "time of minecraft:the_end rate 0.5",
            tr("commands.time.rate", &[s(END), n(0.5)]),
        )
        .await;
        // Game time and the End clock advance; the paused overworld does not.
        sprint(b, 3000).await;
        let g0 = game_time(b, &c).await;
        let e0 = clock_total(b, &c, END).await;
        for (rule, v) in [
            ("fall_damage", "false"),
            ("max_entity_cramming", "7"),
            ("players_sleeping_percentage", "37"),
        ] {
            expect_fb(
                b,
                &c,
                &format!("gamerule {rule} {v}"),
                tr("commands.gamerule.set", &[s(rule), s(v)]),
            )
            .await;
        }
        let ev = run(b, &c, "difficulty hard").await;
        assert_eq!(
            feedback(&ev).first().map(|t| t.key.as_str()),
            Some("commands.difficulty.success"),
            "PRECONDITION: /difficulty hard"
        );
        let m = c.mark();
        c.send(lock_difficulty(true));
        wait(b, &c, 40, "ChangeDifficulty (3, locked)", |st| {
            difficulties(&st.events[m..]).contains(&(3, true))
        })
        .await;
        expect_fb(
            b,
            &c,
            "worldborder center 10.5 -20.5",
            tr(
                "commands.worldborder.center.success",
                &[s("10.50"), s("-20.50")],
            ),
        )
        .await;
        expect_fb(
            b,
            &c,
            "worldborder set 100",
            tr("commands.worldborder.set.immediate", &[s("100.0")]),
        )
        .await;
        expect_fb(
            b,
            &c,
            "worldborder warning distance 7",
            tr("commands.worldborder.warning.distance.success", &[n(7.0)]),
        )
        .await;
        let ev = run(b, &c, "worldborder warning time 33").await;
        assert_eq!(
            feedback(&ev).first().map(|t| t.key.as_str()),
            Some("commands.worldborder.warning.time.success"),
            "PRECONDITION: warning time"
        );
        expect_fb(
            b,
            &c,
            "worldborder damage buffer 3",
            tr("commands.worldborder.damage.buffer.success", &[s("3.00")]),
        )
        .await;
        expect_fb(
            b,
            &c,
            "worldborder damage amount 0.5",
            tr("commands.worldborder.damage.amount.success", &[s("0.50")]),
        )
        .await;
        let ev = run(b, &c, &format!("worldborder set 50 {LERP}")).await;
        assert_eq!(
            feedback(&ev).first().map(|t| t.key.as_str()),
            Some("commands.worldborder.set.shrink"),
            "PRECONDITION: border lerp started"
        );
        (g0, e0)
    };

    let c = r.restart(vec![c], &[P]).await.remove(0);
    let b = r.b();
    let ev = c.events_since(0);

    // 1. Clocks and game time.
    let (ow, end) = (clock_id(&c, OW), clock_id(&c, END));
    match clock_packets(&ev).first() {
        Some((game, clocks)) => {
            if (*game as f64) < g0 {
                bad.push(format!(
                    "join SetTime game time {game} < pre-stop game time {g0}"
                ));
            }
            let o = clocks.iter().find(|x| x.0 == ow);
            if o != Some(&(ow, 1234, 0.0, 0.0)) {
                bad.push(format!(
                    "overworld clock after restart {o:?}, vanilla (1234, 0.0, rate 0.0 paused)"
                ));
            }
            match clocks.iter().find(|x| x.0 == end) {
                Some(&(_, total, _, rate)) if (total as f64) >= e0 && rate == 0.5 => {}
                other => bad.push(format!(
                    "End clock after restart {other:?}, vanilla total >= {e0}, rate 0.5"
                )),
            }
        }
        None => bad.push(format!(
            "no full-sync SetTime at the rejoin:\n{}",
            fmt_events(&ev)
        )),
    }
    op(b, &c).await;
    row(
        b,
        &c,
        &mut bad,
        "time pause",
        "commands.time.pause.already_paused",
        &[s(OW)],
    )
    .await;
    row(
        b,
        &c,
        &mut bad,
        "time of minecraft:the_end rate 0.5",
        "commands.time.rate.already_same",
        &[s(END), n(0.5)],
    )
    .await;
    row(
        b,
        &c,
        &mut bad,
        "time query time",
        "commands.time.query.absolute",
        &[s(OW), n(1234.0)],
    )
    .await;

    // 2. Game rules.
    for (rule, v) in [
        ("fall_damage", "false"),
        ("max_entity_cramming", "7"),
        ("players_sleeping_percentage", "37"),
    ] {
        row(
            b,
            &c,
            &mut bad,
            &format!("gamerule {rule}"),
            "commands.gamerule.query",
            &[s(rule), s(v)],
        )
        .await;
    }

    // 3. Difficulty.
    let d = difficulties(&ev);
    if d.first() != Some(&(1, true)) {
        bad.push(format!(
            "ChangeDifficulty after restart {d:?}, vanilla first (1 EASY, locked true)"
        ));
    }

    // 4. Border.
    match borders(&ev).first() {
        Some(bd) => {
            let lt = bd.lerp;
            if !(LERP - 2000..=LERP).contains(&lt) {
                bad.push(format!(
                    "border remaining lerp {lt}, vanilla {}..={LERP}",
                    LERP - 2000
                ));
            }
            let progress = (LERP as f64 - lt as f64) / LERP as f64;
            let size = if progress < 1.0 {
                100.0 + progress * (50.0 - 100.0)
            } else {
                50.0
            };
            let want = Border {
                center: [10.5, -20.5],
                old_size: size,
                new_size: 50.0,
                lerp: lt,
                max: 29_999_984,
                warn_blocks: 7,
                warn_time: 33,
            };
            if *bd != want {
                bad.push(format!(
                    "InitializeBorder after restart {bd:?}, vanilla {want:?}"
                ));
            }
        }
        None => bad.push(format!(
            "no InitializeBorder at the rejoin:\n{}",
            fmt_events(&ev)
        )),
    }
    row(
        b,
        &c,
        &mut bad,
        "worldborder center 10.5 -20.5",
        "commands.worldborder.center.failed",
        &[],
    )
    .await;
    row(
        b,
        &c,
        &mut bad,
        "worldborder warning distance 7",
        "commands.worldborder.warning.distance.failed",
        &[],
    )
    .await;
    row(
        b,
        &c,
        &mut bad,
        "worldborder warning time 33",
        "commands.worldborder.warning.time.failed",
        &[],
    )
    .await;
    row(
        b,
        &c,
        &mut bad,
        "worldborder damage buffer 3",
        "commands.worldborder.damage.buffer.failed",
        &[],
    )
    .await;
    row(
        b,
        &c,
        &mut bad,
        "worldborder damage amount 0.5",
        "commands.worldborder.damage.amount.failed",
        &[],
    )
    .await;

    assert!(
        bad.is_empty(),
        "{} level-data deviation(s) from vanilla after a restart:\n  {}",
        bad.len(),
        bad.join("\n  ")
    );
    c.assert_healthy();
}

dual_rst! {
    /// Witnesses `edge_dims_level::{game_time_persists_across_restart,
    /// world_border_size_persists_across_restart,
    /// gamerule_value_persists_across_restart}` and contradicts
    /// `difficulty_persists_across_restart`.
    level_data_persists_across_restart => level_data;
}
