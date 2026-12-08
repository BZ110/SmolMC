//! Time and world clocks: `/time` in every 26.3 form, clock packets and the
//! `advance_time` gamerule. Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`, data under `unz/data/minecraft/`)
//! - `server/commands/TimeCommand.java`: `set <time>` / `set <timemarker>` /
//!   `add` / `pause` / `resume` / `rate` / `query time|<timeline>
//!   [repetition]` under both `/time` (default clock of the source's
//!   dimension) and `/time of <clock>`; `/time query gametime`.
//! - `world/clock/ServerClockManager.java`: `modifyClock` broadcasts
//!   `ClientboundSetTimePacket(gameTime, {clock: packNetworkState})` after
//!   *every* modification, including `moveToTimeMarker` calls that end in
//!   `NOT_MOVED` or `NO_TIME_MARKER_FOUND`; `addTicks` clamps at 0;
//!   `packNetworkState` sends rate 0 when paused or `advance_time` is false;
//!   `ServerClockInstance.tick` (`partialTick += rate`, floor into total).
//! - `world/clock/ClockTimeMarker.java` `resolveTimeToMoveTo` /
//!   `occursAt` (periodic markers move forward to the next occurrence).
//! - `data/minecraft/timeline/day.json` (period 24000; markers day 1000,
//!   noon 6000, night 13000, midnight 18000, hidden `wake_up_from_sleep` 0
//!   and `roll_village_siege` 18000), `moon.json` (period 192000),
//!   `early_game.json` (no period), `villager_schedule.json` (24000);
//!   `world_clock/{overworld,the_end}.json`; `dimension_type/overworld.json`
//!   `default_clock`.
//! - `commands/arguments/TimeArgument.java` (units `d`=24000, `s`=20,
//!   `t`/none=1, `Math.round(value * factor)`, minimum check).
//! - Brigadier dispatch: when both `time` (TimeArgument) and `timemarker`
//!   (IdentifierArgument) parse, the first (`time`) wins; when TimeArgument
//!   fails, the identifier branch still parses, so `/time set -1` and
//!   `/time set 1x` reach `setTimeToTimeMarker` and report
//!   `commands.time.no_time_marker_found`.
//! - `server/MinecraftServer.java` `onGameRuleChanged` (ADVANCE_TIME ->
//!   `createFullSyncPacket` broadcast), `tickChildren` (clock tick only when
//!   `tickRateManager.runsNormally()`).

use super::edge_env_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;

const OW: &str = "minecraft:overworld";
const END: &str = "minecraft:the_end";

/// Clock entries of the `SetTime` packets in `ev` (game time ignored).
fn clocks_in(ev: &[crate::vanilla_likeness::harness::Event]) -> Vec<Vec<ClockState>> {
    clock_packets(ev).into_iter().map(|(_, c)| c).collect()
}

/// Reads the total ticks of `clock` with `/time [of <clock>] query time`.
async fn query_total(
    b: &Backend,
    c: &crate::vanilla_likeness::harness::Client,
    clock: &str,
) -> f64 {
    let cmd = if clock == OW {
        "time query time".to_owned()
    } else {
        format!("time of {clock} query time")
    };
    let ev = run(b, c, &cmd).await;
    let fb = feedback(&ev);
    match fb.first() {
        Some(Tr { key, args }) if key == "commands.time.query.absolute" && args.len() == 2 => {
            assert_eq!(args[0], s(clock), "query clock name");
            match args[1] {
                A::N(v) => v,
                ref other => panic!("query total is not numeric: {other:?}"),
            }
        }
        other => panic!("`/{cmd}`: expected commands.time.query.absolute, got {other:?}"),
    }
}

/// VANILLA: `PlayerList.sendLevelInfo` sends `clockManager().createFullSyncPacket()`:
///   every registered clock (`world_clock/overworld.json`, `the_end.json`),
///   `packNetworkState` = (totalTicks, partialTick, rate or 0). Both clocks
///   are created by `ServerClockManager.init` and ticked together by
///   `tick()` (rate 1, not paused), so on a fresh world their totals are
///   equal and `partialTick` stays 0 (`partialTick += 1.0`, floored out).
/// EXPECT: the join `SetTime` carrying clocks lists exactly the overworld and
///   the_end clocks, each with partial 0.0, rate 1.0 and the same total.
/// DETECTS: a join sync with only the overworld clock, a missing End clock,
///   a wrong rate, or clocks ticking at different speeds.
async fn join_full_sync_has_both_clocks(b: &Backend) {
    let c = b.join("ClockJoin").await;
    let ow = clock_id(&c, OW);
    let end = clock_id(&c, END);
    let ev = c.events_since(0);
    let syncs = clocks_in(&ev);
    let first = syncs.first().unwrap_or_else(|| {
        panic!(
            "join must send a SetTime with clock states:\n{}",
            crate::vanilla_likeness::harness::fmt_events(&ev)
        )
    });
    let mut want_ids = vec![ow, end];
    want_ids.sort();
    assert_eq!(
        first.iter().map(|x| x.0).collect::<Vec<_>>(),
        want_ids,
        "full sync clock ids (overworld={ow}, the_end={end}): {first:?}"
    );
    for (id, _, partial, rate) in first {
        assert_eq!(
            (*partial, *rate),
            (0.0, 1.0),
            "clock {id}: partial/rate {first:?}"
        );
    }
    assert_eq!(
        first[0].1, first[1].1,
        "both clocks tick together from world creation: {first:?}"
    );
    c.assert_healthy();
}

/// VANILLA: `TimeCommand.setTotalTicks`: if the clock already has the value,
///   throws `commands.time.set.already_at_time[clock, ticks]` *before*
///   `ServerClockManager.setTotalTicks`, so no packet is sent; otherwise
///   `modifyClock` broadcasts `SetTime({overworld: (ticks, 0.0, rate)})` to
///   every player and replies `commands.time.set.absolute[clock, ticks]`.
/// EXPECT: `/time set 1000` replies `set.absolute[minecraft:overworld,1000]`,
///   the operator and a non-operator peer each get one SetTime with exactly
///   `[(overworld, 1000, 0.0, 1.0)]`; repeating it replies
///   `already_at_time[minecraft:overworld,1000]` and sends no clock packet.
/// DETECTS: full-sync instead of single-clock updates, unicast instead of
///   broadcast, missing same-value failure, or a packet on failure.
async fn time_set_absolute_then_same_value_fails(b: &Backend) {
    let op = op_join(b, "TimeSetOp").await;
    let peer = b.join("TimePeer").await;
    let ow = clock_id(&op, OW);
    let (mo, mp) = (op.mark(), peer.mark());
    expect_fb(
        b,
        &op,
        "time set 1000",
        tr("commands.time.set.absolute", &[s(OW), n(1000.0)]),
    )
    .await;
    for (who, c, m) in [("op", &op, mo), ("peer", &peer, mp)] {
        assert_eq!(
            clocks_in(&c.events_since(m)),
            vec![vec![(ow, 1000, 0.0, 1.0)]],
            "{who}: one single-clock SetTime"
        );
    }
    let ev = expect_fb(
        b,
        &op,
        "time set 1000",
        tr("commands.time.set.already_at_time", &[s(OW), n(1000.0)]),
    )
    .await;
    assert!(
        clocks_in(&ev).is_empty(),
        "failed set must not send SetTime: {:?}",
        clocks_in(&ev)
    );
    op.assert_healthy();
    peer.assert_healthy();
}

/// VANILLA: `ClockTimeMarker.resolveTimeToMoveTo` = `total + durationToNext(
///   period, total % period, ticks)` (strictly forward: a zero duration
///   becomes a full period); `occursAt` -> `NOT_MOVED` ->
///   `commands.time.set.already_at_time_marker[clock, marker]`; unknown
///   marker -> `commands.time.no_time_marker_found[marker, clock]`. Markers
///   with `show_in_commands=false` (`wake_up_from_sleep`,
///   `roll_village_siege`) are still registered on the clock and settable.
///   `modifyClock` broadcasts SetTime even for the two failures.
/// EXPECT (from total 100): day 1000, noon 6000, night 13000, midnight
///   18000, day 25000 (next day), `minecraft:day` again fails with
///   `already_at_time_marker` (SetTime 25000 still sent),
///   `wake_up_from_sleep` 48000, `roll_village_siege` 66000, `foo` fails
///   with `no_time_marker_found[minecraft:foo,minecraft:overworld]` (SetTime
///   66000 sent), and `-1` (TimeArgument below 0, identifier branch parses)
///   fails the same way with `minecraft:-1`.
/// DETECTS: markers applied modulo the day instead of moving forward,
///   backwards jumps, hidden markers rejected, missing same-marker failure,
///   swapped error arguments, `-1` rejected as a tick count.
async fn time_set_markers_move_forward(b: &Backend) {
    let op = op_join(b, "MarkerOp").await;
    let ow = clock_id(&op, OW);
    expect_fb(
        b,
        &op,
        "time set 100",
        tr("commands.time.set.absolute", &[s(OW), n(100.0)]),
    )
    .await;
    let marker_ok = |m: &str| tr("commands.time.set.time_marker", &[s(OW), s(m)]);
    let steps: Vec<(&str, Tr, i64)> = vec![
        ("time set day", marker_ok("minecraft:day"), 1000),
        ("time set noon", marker_ok("minecraft:noon"), 6000),
        ("time set night", marker_ok("minecraft:night"), 13000),
        ("time set midnight", marker_ok("minecraft:midnight"), 18000),
        ("time set day", marker_ok("minecraft:day"), 25000),
        (
            "time set minecraft:day",
            tr(
                "commands.time.set.already_at_time_marker",
                &[s(OW), s("minecraft:day")],
            ),
            25000,
        ),
        (
            "time set wake_up_from_sleep",
            marker_ok("minecraft:wake_up_from_sleep"),
            48000,
        ),
        (
            "time set roll_village_siege",
            marker_ok("minecraft:roll_village_siege"),
            66000,
        ),
        (
            "time set foo",
            tr(
                "commands.time.no_time_marker_found",
                &[s("minecraft:foo"), s(OW)],
            ),
            66000,
        ),
        (
            "time set -1",
            tr(
                "commands.time.no_time_marker_found",
                &[s("minecraft:-1"), s(OW)],
            ),
            66000,
        ),
    ];
    for (cmd, want, total) in steps {
        let ev = expect_fb(b, &op, cmd, want).await;
        assert_eq!(
            clocks_in(&ev),
            vec![vec![(ow, total, 0.0, 1.0)]],
            "`/{cmd}` must broadcast exactly one SetTime with overworld total {total}"
        );
    }
    op.assert_healthy();
}

/// VANILLA: `TimeArgument.parse`: `Math.round(value * factor)` with `d` =
///   24000, `s` = 20, `t` / none = 1; `/time set` takes the `time` branch
///   when it parses (it precedes `timemarker`). An unknown unit fails
///   TimeArgument, but `1x` is a valid identifier, so the marker branch runs
///   and reports `no_time_marker_found[minecraft:1x, minecraft:overworld]`.
/// EXPECT: `1d` -> 24000, `0.5d` -> 12000, `30s` -> 600, `7t` -> 7, `2.6` ->
///   3 (rounded), each as `set.absolute` + one SetTime; `1x` -> marker error.
/// DETECTS: units ignored or misscaled, truncation instead of rounding, or
///   `invalid_unit` where vanilla falls through to the marker branch.
async fn time_set_units_and_rounding(b: &Backend) {
    let op = op_join(b, "UnitOp").await;
    let ow = clock_id(&op, OW);
    for (arg, ticks) in [
        ("1d", 24000),
        ("0.5d", 12000),
        ("30s", 600),
        ("7t", 7),
        ("2.6", 3),
    ] {
        let cmd = format!("time set {arg}");
        let ev = expect_fb(
            b,
            &op,
            &cmd,
            tr("commands.time.set.absolute", &[s(OW), n(ticks as f64)]),
        )
        .await;
        assert_eq!(
            clocks_in(&ev),
            vec![vec![(ow, ticks, 0.0, 1.0)]],
            "`/{cmd}` SetTime"
        );
    }
    expect_fb(
        b,
        &op,
        "time set 1x",
        tr(
            "commands.time.no_time_marker_found",
            &[s("minecraft:1x"), s(OW)],
        ),
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `TimeCommand.addTime` (`TimeArgument.time(Integer.MIN_VALUE)`,
///   so negative input is allowed) -> `ServerClockManager.addTicks`:
///   `max(total + ticks, 0)`, always broadcasts SetTime (also for `add 0`)
///   and replies `commands.time.set.absolute[clock, newTotal]`.
/// EXPECT: from 100: `add 50` -> 150, `add -1000` -> 0 (clamped), `add 0` ->
///   0 (success + SetTime), `add 1d` -> 24000, `add -0.5d` -> 12000.
/// DETECTS: negative totals, rejecting negative or zero additions, missing
///   unit support on `add`, or replies carrying the delta instead of total.
async fn time_add_clamps_at_zero_and_accepts_units(b: &Backend) {
    let op = op_join(b, "AddOp").await;
    let ow = clock_id(&op, OW);
    expect_fb(
        b,
        &op,
        "time set 100",
        tr("commands.time.set.absolute", &[s(OW), n(100.0)]),
    )
    .await;
    for (arg, total) in [
        ("50", 150),
        ("-1000", 0),
        ("0", 0),
        ("1d", 24000),
        ("-0.5d", 12000),
    ] {
        let cmd = format!("time add {arg}");
        let ev = expect_fb(
            b,
            &op,
            &cmd,
            tr("commands.time.set.absolute", &[s(OW), n(total as f64)]),
        )
        .await;
        assert_eq!(
            clocks_in(&ev),
            vec![vec![(ow, total, 0.0, 1.0)]],
            "`/{cmd}` SetTime"
        );
    }
    op.assert_healthy();
}

/// VANILLA: `TimeCommand.queryTime` (`commands.time.query.absolute[clock,
///   total]`), `queryTimelineTicks` (`Timeline.getCurrentTicks`: total %
///   period, or total without a period -> `commands.time.query.timeline`),
///   `queryTimelineRepetitions` (`getPeriodCount`: total / period, 0
///   without a period -> `commands.time.query.timeline.repetitions`),
///   `queryGameTime` (`commands.time.query.gametime[level.getGameTime()]`).
///   An unknown timeline fails in `ResourceArgument.parse` with
///   `argument.resource.not_found[id, minecraft:timeline]` (26.3 has no
///   `daytime` / `day` query literals: `day` is the timeline `minecraft:day`).
/// EXPECT (total 30500): time 30500; `minecraft:day` 6500 / repetition 1;
///   `day` 6500; `minecraft:villager_schedule` 6500; `minecraft:moon` 30500 /
///   repetition 0; `minecraft:early_game` 30500 / repetition 0; gametime =
///   the game time in the latest SetTime; `daytime` -> resource not found.
/// DETECTS: legacy `/time query daytime` semantics, wrong period maths,
///   ignoring unperiodic timelines, gametime/clock confusion.
async fn time_queries_cover_every_timeline(b: &Backend) {
    let op = op_join(b, "QueryOp").await;
    expect_fb(
        b,
        &op,
        "time set 30500",
        tr("commands.time.set.absolute", &[s(OW), n(30500.0)]),
    )
    .await;
    let tl = |id: &str, v: f64| tr("commands.time.query.timeline", &[s(id), n(v)]);
    let rep = |id: &str, v: f64| tr("commands.time.query.timeline.repetitions", &[s(id), n(v)]);
    let cases = [
        (
            "time query time",
            tr("commands.time.query.absolute", &[s(OW), n(30500.0)]),
        ),
        ("time query minecraft:day", tl("minecraft:day", 6500.0)),
        ("time query day", tl("minecraft:day", 6500.0)),
        (
            "time query minecraft:day repetition",
            rep("minecraft:day", 1.0),
        ),
        (
            "time query minecraft:villager_schedule",
            tl("minecraft:villager_schedule", 6500.0),
        ),
        ("time query minecraft:moon", tl("minecraft:moon", 30500.0)),
        (
            "time query minecraft:moon repetition",
            rep("minecraft:moon", 0.0),
        ),
        (
            "time query minecraft:early_game",
            tl("minecraft:early_game", 30500.0),
        ),
        (
            "time query minecraft:early_game repetition",
            rep("minecraft:early_game", 0.0),
        ),
        (
            "time query daytime",
            tr(
                "argument.resource.not_found",
                &[s("minecraft:daytime"), s("minecraft:timeline")],
            ),
        ),
    ];
    for (cmd, want) in cases {
        expect_fb(b, &op, cmd, want).await;
    }
    let gt = last_game_time(&op.events_since(0)).expect("a SetTime with game time");
    expect_fb(
        b,
        &op,
        "time query gametime",
        tr("commands.time.query.gametime", &[n(gt as f64)]),
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `TimeCommand.setPaused` / `setRate` (failures
///   `commands.time.pause.already_paused[clock]`,
///   `commands.time.pause.already_running[clock]`,
///   `commands.time.rate.already_same[clock, rate]` thrown before any
///   change, so no packet); success keys `commands.time.pause[clock]`,
///   `commands.time.resume[clock]`, `commands.time.rate[clock, rate]`.
///   `packNetworkState` sends rate 0.0 while paused. `ServerClockInstance
///   .tick`: paused clocks do not advance; otherwise `partialTick += rate`,
///   `total += floor(partialTick)`. Rate bounds `FloatArgumentType
///   .floatArg(1.0E-5F, 1000.0F)` -> `argument.float.low[min, found]` /
///   `argument.float.big[max, found]` (`commands/BrigadierExceptions.java`).
/// EXPECT: from 1000: pause (SetTime rate 0), pause again fails, 3 ticks
///   keep 1000, rate 2 while paused (SetTime rate still 0.0), resume
///   (SetTime rate 2.0), resume again fails, rate 2 again fails, 3 ticks ->
///   1006, rate 0.5 (SetTime (1006, 0.0, 0.5)), 3 ticks -> 1007, rate 0 /
///   1001 fail with the float bounds.
/// DETECTS: paused clocks advancing, rate ignored or applied per second,
///   partial ticks dropped, the paused rate leaking to clients, missing
///   same-state failures.
async fn time_pause_resume_and_rate(b: &Backend) {
    let op = op_join(b, "RateOp").await;
    let ow = clock_id(&op, OW);
    expect_fb(
        b,
        &op,
        "time set 1000",
        tr("commands.time.set.absolute", &[s(OW), n(1000.0)]),
    )
    .await;
    let ev = expect_fb(b, &op, "time pause", tr("commands.time.pause", &[s(OW)])).await;
    assert_eq!(
        clocks_in(&ev),
        vec![vec![(ow, 1000, 0.0, 0.0)]],
        "pause SetTime"
    );
    let ev = expect_fb(
        b,
        &op,
        "time pause",
        tr("commands.time.pause.already_paused", &[s(OW)]),
    )
    .await;
    assert!(clocks_in(&ev).is_empty(), "failed pause sent SetTime");
    b.tick(3).await;
    assert_eq!(
        query_total(b, &op, OW).await,
        1000.0,
        "paused clock advanced"
    );
    let ev = expect_fb(
        b,
        &op,
        "time rate 2",
        tr("commands.time.rate", &[s(OW), n(2.0)]),
    )
    .await;
    assert_eq!(
        clocks_in(&ev),
        vec![vec![(ow, 1000, 0.0, 0.0)]],
        "rate change while paused"
    );
    let ev = expect_fb(b, &op, "time resume", tr("commands.time.resume", &[s(OW)])).await;
    assert_eq!(
        clocks_in(&ev),
        vec![vec![(ow, 1000, 0.0, 2.0)]],
        "resume SetTime"
    );
    expect_fb(
        b,
        &op,
        "time resume",
        tr("commands.time.pause.already_running", &[s(OW)]),
    )
    .await;
    let ev = expect_fb(
        b,
        &op,
        "time rate 2",
        tr("commands.time.rate.already_same", &[s(OW), n(2.0)]),
    )
    .await;
    assert!(clocks_in(&ev).is_empty(), "failed rate sent SetTime");
    b.tick(3).await;
    assert_eq!(query_total(b, &op, OW).await, 1006.0, "rate 2 over 3 ticks");
    let ev = expect_fb(
        b,
        &op,
        "time rate 0.5",
        tr("commands.time.rate", &[s(OW), n(0.5)]),
    )
    .await;
    assert_eq!(
        clocks_in(&ev),
        vec![vec![(ow, 1006, 0.0, 0.5)]],
        "rate 0.5 SetTime"
    );
    b.tick(3).await;
    assert_eq!(
        query_total(b, &op, OW).await,
        1007.0,
        "rate 0.5 over 3 ticks"
    );
    expect_fb(
        b,
        &op,
        "time rate 0",
        tr("argument.float.low", &[n(f64::from(1.0E-5f32)), n(0.0)]),
    )
    .await;
    expect_fb(
        b,
        &op,
        "time rate 1001",
        tr("argument.float.big", &[n(1000.0), n(1001.0)]),
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `/time of <clock> ...` (`ResourceArgument.getClock`) addresses a
///   clock independently: `setTotalTicks` broadcasts only that clock.
///   `queryTimelineTicks` throws `commands.time.wrong_timeline_for_clock
///   [timeline, clock]` when the timeline belongs to another clock; the End
///   clock has no time markers, so `set day` ends in
///   `no_time_marker_found[minecraft:day, minecraft:the_end]` (SetTime still
///   broadcast by `modifyClock`). Unknown clock ids fail in parsing with
///   `argument.resource.not_found[id, minecraft:world_clock]`.
/// EXPECT: after `/time set 1000`, `/time of minecraft:the_end set 500`
///   replies `set.absolute[minecraft:the_end,500]` with SetTime
///   `[(the_end, 500, 0.0, 1.0)]` only; the End queries 500, the overworld
///   still 1000; the wrong-timeline, marker and unknown-clock failures above.
/// DETECTS: `of` ignored (overworld changed), both clocks synced together,
///   markers shared across clocks, missing clock validation.
async fn time_of_end_clock_is_independent(b: &Backend) {
    let op = op_join(b, "EndClockOp").await;
    let end = clock_id(&op, END);
    expect_fb(
        b,
        &op,
        "time set 1000",
        tr("commands.time.set.absolute", &[s(OW), n(1000.0)]),
    )
    .await;
    let ev = expect_fb(
        b,
        &op,
        "time of minecraft:the_end set 500",
        tr("commands.time.set.absolute", &[s(END), n(500.0)]),
    )
    .await;
    assert_eq!(
        clocks_in(&ev),
        vec![vec![(end, 500, 0.0, 1.0)]],
        "End-only SetTime"
    );
    assert_eq!(query_total(b, &op, END).await, 500.0);
    assert_eq!(query_total(b, &op, OW).await, 1000.0);
    expect_fb(
        b,
        &op,
        "time of minecraft:the_end query minecraft:day",
        tr(
            "commands.time.wrong_timeline_for_clock",
            &[s("minecraft:day"), s(END)],
        ),
    )
    .await;
    let ev = expect_fb(
        b,
        &op,
        "time of minecraft:the_end set day",
        tr(
            "commands.time.no_time_marker_found",
            &[s("minecraft:day"), s(END)],
        ),
    )
    .await;
    assert_eq!(
        clocks_in(&ev),
        vec![vec![(end, 500, 0.0, 1.0)]],
        "marker failure still syncs the End clock"
    );
    expect_fb(
        b,
        &op,
        "time of minecraft:moon set 5",
        tr(
            "argument.resource.not_found",
            &[s("minecraft:moon"), s("minecraft:world_clock")],
        ),
    )
    .await;
    op.assert_healthy();
}

/// VANILLA: `MinecraftServer.onGameRuleChanged` broadcasts
///   `createFullSyncPacket()` when `advance_time` changes;
///   `packNetworkState` sends rate 0 while `advance_time` is false and
///   `ServerClockManager.tick` does not advance any clock; `/time set` still
///   works (`modifyClock` is not gated) and reports rate 0.
/// EXPECT: `advance_time false` -> one SetTime with both clocks at rate 0.0
///   (overworld 1000); 5 ticks keep 1000; `/time set 2000` -> SetTime
///   `[(overworld, 2000, 0.0, 0.0)]`; `advance_time true` -> full sync with
///   rate 1.0; 5 more ticks -> 2005.
/// DETECTS: no resync on the gamerule change, clocks advancing while the
///   rule is false, a non-zero rate sent while frozen, `/time set` blocked.
async fn advance_time_gamerule_full_sync_and_freeze(b: &Backend) {
    let op = op_join(b, "AdvanceOp").await;
    let ow = clock_id(&op, OW);
    let end = clock_id(&op, END);
    expect_fb(
        b,
        &op,
        "time set 1000",
        tr("commands.time.set.absolute", &[s(OW), n(1000.0)]),
    )
    .await;
    let ev = run(b, &op, "gamerule advance_time false").await;
    assert_eq!(
        feedback(&ev).first().map(|t| t.key.as_str()),
        Some("commands.gamerule.set")
    );
    let syncs = clocks_in(&ev);
    assert_eq!(
        syncs.len(),
        1,
        "one full sync on advance_time change: {syncs:?}"
    );
    let full = &syncs[0];
    assert_eq!(full.len(), 2, "full sync lists both clocks: {full:?}");
    assert!(
        full.iter().all(|x| x.3 == 0.0),
        "rate 0 while advance_time=false: {full:?}"
    );
    assert!(
        full.iter().any(|x| x.0 == ow && x.1 == 1000),
        "overworld 1000: {full:?}"
    );
    assert!(
        full.iter().any(|x| x.0 == end),
        "End clock present: {full:?}"
    );
    b.tick(5).await;
    assert_eq!(
        query_total(b, &op, OW).await,
        1000.0,
        "clock advanced with advance_time=false"
    );
    let ev = expect_fb(
        b,
        &op,
        "time set 2000",
        tr("commands.time.set.absolute", &[s(OW), n(2000.0)]),
    )
    .await;
    assert_eq!(
        clocks_in(&ev),
        vec![vec![(ow, 2000, 0.0, 0.0)]],
        "set while frozen reports rate 0"
    );
    let ev = run(b, &op, "gamerule advance_time true").await;
    let syncs = clocks_in(&ev);
    assert_eq!(syncs.len(), 1, "one full sync on re-enable: {syncs:?}");
    assert!(
        syncs[0].len() == 2 && syncs[0].iter().all(|x| x.3 == 1.0),
        "full sync with rate 1.0: {syncs:?}"
    );
    b.tick(5).await;
    assert_eq!(
        query_total(b, &op, OW).await,
        2005.0,
        "clock resumes at one tick per tick"
    );
    op.assert_healthy();
}

dual! {
    edge_env_time_join_full_sync_has_both_clocks / edge_env_time_join_full_sync_has_both_clocks_stock
        => join_full_sync_has_both_clocks();
    edge_env_time_set_absolute_then_same_value_fails / edge_env_time_set_absolute_then_same_value_fails_stock
        => time_set_absolute_then_same_value_fails();
    edge_env_time_set_markers_move_forward / edge_env_time_set_markers_move_forward_stock
        => time_set_markers_move_forward();
    edge_env_time_set_units_and_rounding / edge_env_time_set_units_and_rounding_stock
        => time_set_units_and_rounding();
    edge_env_time_add_clamps_at_zero_and_accepts_units / edge_env_time_add_clamps_at_zero_and_accepts_units_stock
        => time_add_clamps_at_zero_and_accepts_units();
    edge_env_time_queries_cover_every_timeline / edge_env_time_queries_cover_every_timeline_stock
        => time_queries_cover_every_timeline();
    edge_env_time_pause_resume_and_rate / edge_env_time_pause_resume_and_rate_stock
        => time_pause_resume_and_rate();
    edge_env_time_of_end_clock_is_independent / edge_env_time_of_end_clock_is_independent_stock
        => time_of_end_clock_is_independent();
    edge_env_time_advance_time_gamerule_full_sync_and_freeze / edge_env_time_advance_time_gamerule_full_sync_and_freeze_stock
        => advance_time_gamerule_full_sync_and_freeze();
}
