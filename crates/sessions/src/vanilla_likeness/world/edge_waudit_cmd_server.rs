//! Server-administration command keys not asserted elsewhere: ban-ip /
//! pardon-ip, setidletimeout, stopwatch, tick sprint/step/query, time
//! without a default clock, version, whitelist reload, transfer, perf,
//! random reset, forceload, locate and stop (Awaiting validation).
use super::edge_cmds_support::*;
use super::edge_waudit_cmd_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Text;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::vanilla::play_cb as cb;

/// VANILLA: `server/commands/BanIpCommands.java` `banIpOrName`: neither an
///   address nor an online player → `banip.invalid`; `banIp`: already
///   banned → `banip.failed`; else `banip.success` [ip, `getReasonMessage`
///   = `multiplayer.disconnect.banned.reason.default` without a reason],
///   then, if online players use that address, `banip.info` [count,
///   `EntitySelector.joinNames` (join order, ", ")] and each of them is
///   disconnected with `multiplayer.disconnect.ip_banned`. A player name
///   resolves to `ServerPlayer.getIpAddress` (`127.0.0.1` for both local
///   clients, so the issuing operator is banned too).
///   `PardonIpCommand.java`: not an address → `pardonip.invalid`; not
///   banned → `pardonip.failed`; else `pardonip.success` [ip].
/// EXPECT: rows below; finally both clients get the ip_banned disconnect
///   after the operator received success + info.
/// DETECTS: name targets not resolved to addresses, missing info line,
///   players on the address not kicked, idempotent bans reported as success.
async fn banip_keys(b: &Backend) {
    let a = b.join("BanOp").await;
    let v = b.join("BanVictim").await;
    op(b, &a).await;
    err(b, &a, "ban-ip notanip", "commands.banip.invalid", &[]).await;
    ok(
        b,
        &a,
        "ban-ip 10.1.2.3",
        "commands.banip.success",
        &["10.1.2.3", "multiplayer.disconnect.banned.reason.default"],
    )
    .await;
    err(b, &a, "ban-ip 10.1.2.3", "commands.banip.failed", &[]).await;
    err(b, &a, "pardon-ip notanip", "commands.pardonip.invalid", &[]).await;
    ok(
        b,
        &a,
        "pardon-ip 10.1.2.3",
        "commands.pardonip.success",
        &["10.1.2.3"],
    )
    .await;
    err(b, &a, "pardon-ip 10.1.2.3", "commands.pardonip.failed", &[]).await;
    let (am, vm) = (a.mark(), v.mark());
    a.send(out::chat_command("ban-ip BanVictim"));
    let ra = disconnect_reason(b, &a, am, "operator disconnected (same address)").await;
    let rv = disconnect_reason(b, &v, vm, "victim disconnected").await;
    let texts = msgs(&a.events_since(am));
    let keys: Vec<Option<String>> = texts.iter().map(key_of).collect();
    assert_eq!(
        keys,
        vec![
            Some("commands.banip.success".to_string()),
            Some("commands.banip.info".to_string())
        ],
        "operator messages before the kick:\n{}",
        show(&texts)
    );
    assert_eq!(
        fargs(&texts[0]),
        ["127.0.0.1", "multiplayer.disconnect.banned.reason.default"]
    );
    assert_eq!(fargs(&texts[1]), ["2", "BanOp, BanVictim"]);
    for (who, r) in [("operator", ra), ("victim", rv)] {
        assert_eq!(
            key_of(&r).as_deref(),
            Some("multiplayer.disconnect.ip_banned"),
            "{who} disconnect reason {:?}",
            r.0
        );
    }
}

/// VANILLA: `server/commands/SetPlayerIdleTimeoutCommand.java`: minutes 0
///   → `setidletimeout.success.disabled` (no argument).
/// EXPECT: the disabled key with no arguments.
/// DETECTS: "0 minutes" reported as a timeout value.
async fn idle_timeout_disabled(b: &Backend) {
    let a = b.join("IdleOp").await;
    op(b, &a).await;
    ok(
        b,
        &a,
        "setidletimeout 0",
        "commands.setidletimeout.success.disabled",
        &[],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/StopwatchCommand.java`: query / restart /
///   remove of an unknown id → `stopwatch.does_not_exist` [id]; `create` →
///   `create.success` [id]; a second create → `already_exists` [id];
///   `query` → `stopwatch.query` [id, elapsed seconds (double, real time)];
///   `restart` → `restart.success` [id]; `remove` → `remove.success` [id].
/// EXPECT: rows below; the elapsed value is a non-negative double.
/// DETECTS: missing stopwatch registry, overwritten stopwatches.
async fn stopwatch_keys(b: &Backend) {
    let a = b.join("WatchOp").await;
    op(b, &a).await;
    for cmd in [
        "stopwatch query edge:sw",
        "stopwatch restart edge:sw",
        "stopwatch remove edge:sw",
    ] {
        err(
            b,
            &a,
            cmd,
            "commands.stopwatch.does_not_exist",
            &["edge:sw"],
        )
        .await;
    }
    ok(
        b,
        &a,
        "stopwatch create edge:sw",
        "commands.stopwatch.create.success",
        &["edge:sw"],
    )
    .await;
    err(
        b,
        &a,
        "stopwatch create edge:sw",
        "commands.stopwatch.already_exists",
        &["edge:sw"],
    )
    .await;
    let t = ok_key(b, &a, "stopwatch query edge:sw", "commands.stopwatch.query").await;
    let args = args_of(&t);
    assert_eq!(args.len(), 2, "query args {:?}", t.0);
    assert_eq!(flat(&args[0]), "edge:sw");
    assert!(
        float_arg(&args[1]).is_some_and(|s| s >= 0.0),
        "elapsed seconds must be a non-negative double: {:?}",
        args[1]
    );
    ok(
        b,
        &a,
        "stopwatch restart edge:sw",
        "commands.stopwatch.restart.success",
        &["edge:sw"],
    )
    .await;
    ok(
        b,
        &a,
        "stopwatch remove edge:sw",
        "commands.stopwatch.remove.success",
        &["edge:sw"],
    )
    .await;
    a.assert_healthy();
}

fn one_decimal(s: &str) -> bool {
    s.parse::<f64>().is_ok() && s.len() >= 3 && s.as_bytes()[s.len() - 2] == b'.'
}

/// VANILLA: `server/commands/TickCommand.java`: `sprint` →
///   `requestGameToSprint` (interrupted = a sprint was running) →
///   `sprint.stop.success` only if interrupted, then `status.sprinting`;
///   `query` while sprinting → `status.sprinting`, `query.rate.sprinting`
///   ["%.1f" tick rate = 20.0, "%.1f" busy ms], then `query.percentiles`
///   [p50, p95, p99 ("%.1f"), sample count = `tickTimesNanos.length` = 100];
///   `sprint stop` → `ServerTickRateManager.finishTickSprint` (server
///   source broadcasts `sprint.report` to operators as `chat.type.admin`)
///   then `sprint.stop.success`; `step stop` while stepping →
///   `step.stop.success`.
/// EXPECT: the message sequences below.
/// DETECTS: missing sprint states, wrong sample count, report not
///   broadcast, interrupted sprint not reported.
async fn tick_keys(b: &Backend) {
    let a = b.join("TickOp").await;
    op(b, &a).await;
    let ev = run_key(
        b,
        &a,
        "tick sprint 1000000",
        "commands.tick.status.sprinting",
    )
    .await;
    let k: Vec<_> = msgs(&ev).iter().map(key_of).collect();
    assert_eq!(
        k,
        vec![Some("commands.tick.status.sprinting".to_string())],
        "first sprint"
    );
    let ev = run_key(b, &a, "tick query", "commands.tick.query.percentiles").await;
    let t = msgs(&ev);
    let k: Vec<_> = t.iter().map(key_of).collect();
    assert_eq!(
        k,
        vec![
            Some("commands.tick.status.sprinting".to_string()),
            Some("commands.tick.query.rate.sprinting".to_string()),
            Some("commands.tick.query.percentiles".to_string())
        ],
        "tick query while sprinting:\n{}",
        show(&t)
    );
    let rate = fargs(&t[1]);
    assert_eq!(rate.len(), 2, "rate.sprinting args {rate:?}");
    assert_eq!(rate[0], "20.0");
    assert!(one_decimal(&rate[1]), "busy time %.1f: {rate:?}");
    let pct = fargs(&t[2]);
    assert_eq!(pct.len(), 4, "percentiles args {pct:?}");
    assert!(
        pct[..3].iter().all(|s| one_decimal(s)),
        "percentiles %.1f: {pct:?}"
    );
    assert_eq!(pct[3], "100", "sample count = TICK_STATS_SPAN");
    let ev = run_key(
        b,
        &a,
        "tick sprint 1000000",
        "commands.tick.status.sprinting",
    )
    .await;
    let k: Vec<_> = msgs(&ev).iter().map(key_of).collect();
    assert_eq!(
        k,
        vec![
            Some("commands.tick.sprint.stop.success".to_string()),
            Some("commands.tick.status.sprinting".to_string())
        ],
        "interrupting sprint"
    );
    let ev = run_key(
        b,
        &a,
        "tick sprint stop",
        "commands.tick.sprint.stop.success",
    )
    .await;
    let t = msgs(&ev);
    let k: Vec<_> = t.iter().map(key_of).collect();
    assert_eq!(
        k,
        vec![
            Some("chat.type.admin".to_string()),
            Some("commands.tick.sprint.stop.success".to_string())
        ],
        "sprint stop:\n{}",
        show(&t)
    );
    let inner_args = args_of(&t[0]);
    assert_eq!(
        inner_args
            .get(1)
            .and_then(|n| n.get("translate"))
            .and_then(|n| n.as_str()),
        Some("commands.tick.sprint.report"),
        "admin broadcast carries the sprint report: {:?}",
        t[0].0
    );
    ok_key(b, &a, "tick freeze", "commands.tick.status.frozen").await;
    ok(
        b,
        &a,
        "tick step 100",
        "commands.tick.step.success",
        &["100"],
    )
    .await;
    ok(
        b,
        &a,
        "tick step stop",
        "commands.tick.step.stop.success",
        &[],
    )
    .await;
    ok_key(b, &a, "tick unfreeze", "commands.tick.status.running").await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/TimeCommand.java` `getDefaultClock`: the
///   Nether dimension type has no `default_clock`
///   (`data/minecraft/dimension_type/the_nether.json`) →
///   `time.no_default_clock` [`getRegisteredName` = minecraft:the_nether].
/// EXPECT: `execute in minecraft:the_nether run time query time` fails so.
/// DETECTS: a Nether clock invented from the overworld one.
async fn time_no_default_clock(b: &Backend) {
    let a = b.join("ClockOp").await;
    op(b, &a).await;
    err(
        b,
        &a,
        "execute in minecraft:the_nether run time query time",
        "commands.time.no_default_clock",
        &["minecraft:the_nether"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/VersionCommand.java` (GAMEMASTERS on a
///   dedicated server): `sendSystemMessage` of `version.header`, then
///   `dumpVersion` with `SharedConstants.getCurrentVersion()` =
///   `unz/version.json`: id 26.3, name 26.3, data 5023 (`world_version`),
///   series main, protocol [777, "0x309"], build_time [`Date.toString` of
///   2026-09-15T11:20:48Z, formatted in the JVM time zone], pack.resource
///   "97.1", pack.data "121.0" (`PackFormat.toString` "%d.%d"), and
///   `stable.yes` (stable true).
/// EXPECT: exactly these 10 messages in order; build_time is checked for
///   the `Date.toString` shape (six fields, year 2026) only.
/// DETECTS: wrong version constants or ordering.
async fn version_keys(b: &Backend) {
    let a = b.join("VerOp").await;
    op(b, &a).await;
    let ev = run_key(b, &a, "version", "commands.version.stable.yes").await;
    let t = msgs(&ev);
    let got: Vec<(Option<String>, Vec<String>)> = t.iter().map(|m| (key_of(m), fargs(m))).collect();
    let k = |s: &str| Some(format!("commands.version.{s}"));
    let exp: Vec<(Option<String>, Vec<String>)> = vec![
        (k("header"), vec![]),
        (k("id"), vec!["26.3".into()]),
        (k("name"), vec!["26.3".into()]),
        (k("data"), vec!["5023".into()]),
        (k("series"), vec!["main".into()]),
        (k("protocol"), vec!["777".into(), "0x309".into()]),
    ];
    assert!(t.len() == 10, "ten version lines:\n{}", show(&t));
    assert_eq!(&got[..6], &exp[..], "version lines 1-6");
    assert_eq!(got[6].0, k("build_time"));
    let bt = &got[6].1;
    assert!(
        bt.len() == 1 && bt[0].split(' ').count() == 6 && bt[0].ends_with(" 2026"),
        "build_time is Date.toString of 2026-09-15T11:20:48Z: {bt:?}"
    );
    assert_eq!(got[7], (k("pack.resource"), vec!["97.1".to_string()]));
    assert_eq!(got[8], (k("pack.data"), vec!["121.0".to_string()]));
    assert_eq!(got[9], (k("stable.yes"), vec![]));
    assert!(
        t.iter().all(|m| !is_failure(m)),
        "system messages, not failures"
    );
    a.assert_healthy();
}

/// VANILLA: `server/commands/WhitelistCommand.java` `reload` →
///   `PlayerList.reloadWhiteList`, `whitelist.reloaded` (no args), then
///   `kickUnlistedPlayers` (no-op while `enforce-whitelist` is false).
/// EXPECT: reloaded key; the caller stays connected.
/// DETECTS: missing reload, kicks without enforcement.
async fn whitelist_reload(b: &Backend) {
    let a = b.join("WlOp").await;
    op(b, &a).await;
    ok(
        b,
        &a,
        "whitelist reload",
        "commands.whitelist.reloaded",
        &[],
    )
    .await;
    idle(b, 10).await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/TransferCommand.java` (ADMINS): each target
///   gets `ClientboundTransferPacket(host, port)` (`writeUtf`, VarInt);
///   default port 25565 and target self; feedback `transfer.success.single`
///   [player, host, port] / `success.multiple` [count, host, port].
///   `transfer.error.no_players` is unreachable: the default form always has
///   the caller and `EntityArgument.getPlayers` throws
///   `argument.entity.notfound.player` for an empty selection.
/// EXPECT: rows below with one Transfer packet per target.
/// DETECTS: missing Transfer packets, wrong default port.
async fn transfer_keys(b: &Backend) {
    let a = b.join("XferOp").await;
    let p = b.join("XferPeer").await;
    op(b, &a).await;
    let ev = ok_events(
        b,
        &a,
        "transfer example.invalid",
        "commands.transfer.success.single",
        &["XferOp", "example.invalid", "25565"],
    )
    .await;
    let got: Vec<_> = raws(&ev, cb::TRANSFER)
        .iter()
        .map(|r| transfer(r))
        .collect();
    assert_eq!(got, vec![("example.invalid".to_string(), 25565)]);
    let pm = p.mark();
    let ev = ok_events(
        b,
        &a,
        "transfer example.invalid 1234 @a",
        "commands.transfer.success.multiple",
        &["2", "example.invalid", "1234"],
    )
    .await;
    let mine: Vec<_> = raws(&ev, cb::TRANSFER)
        .iter()
        .map(|r| transfer(r))
        .collect();
    let peer: Vec<_> = raws(&p.events_since(pm), cb::TRANSFER)
        .iter()
        .map(|r| transfer(r))
        .collect();
    let exp = vec![("example.invalid".to_string(), 1234)];
    assert_eq!((mine, peer), (exp.clone(), exp));
}

fn two_decimals(s: &str) -> bool {
    s.parse::<f64>().is_ok() && s.len() >= 4 && s.as_bytes()[s.len() - 3] == b'.'
}

/// VANILLA: `server/commands/PerfCommand.java` (OWNERS): `stop` while not
///   recording → `perf.notRunning`; `start` → `perf.started`; a second
///   `start` → `perf.alreadyRunning`; `stop` → `finishRecordingMetrics`:
///   `whenStopped` sends `perf.stopped` ["%.2f" seconds, ticks, "%.2f"
///   ticks/s], then `saveResults` sends `perf.reportSaved` [zip name =
///   `<date>-<level name "world">-<version id "26.3">` passed through
///   `FileUtil.findAvailableName` → `sanitizeName`, which replaces every
///   `.` with `_` (TRAP: "26_3"), + ".zip"].
///   `perf.reportFailed` needs an IO failure (not coverable).
/// EXPECT: rows below; ticks > 0 after letting ~1 s of server time pass.
/// DETECTS: missing profiler commands or report naming.
async fn perf_keys(b: &Backend) {
    let a = b.join("PerfOp").await;
    op(b, &a).await;
    err(b, &a, "perf stop", "commands.perf.notRunning", &[]).await;
    ok(b, &a, "perf start", "commands.perf.started", &[]).await;
    err(b, &a, "perf start", "commands.perf.alreadyRunning", &[]).await;
    idle(b, 30).await;
    let m = a.mark();
    a.send(out::chat_command("perf stop"));
    let ev = wait_events(b, &a, m, 200, "perf.reportSaved", |ev| {
        msgs(ev)
            .iter()
            .any(|t| key_of(t).as_deref() == Some("commands.perf.reportSaved"))
    })
    .await;
    let t = msgs(&ev);
    let k: Vec<_> = t.iter().map(key_of).collect();
    assert_eq!(
        k,
        vec![
            Some("commands.perf.stopped".to_string()),
            Some("commands.perf.reportSaved".to_string())
        ],
        "perf stop messages:\n{}",
        show(&t)
    );
    let s = fargs(&t[0]);
    assert!(
        s.len() == 3
            && two_decimals(&s[0])
            && s[1].parse::<i64>().is_ok_and(|n| n > 0)
            && two_decimals(&s[2]),
        "perf.stopped args {s:?}"
    );
    let r = fargs(&t[1]);
    assert!(
        r.len() == 1 && r[0].ends_with("-world-26_3.zip"),
        "reportSaved zip name {r:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `server/commands/RandomCommand.java` (`reset` needs
///   GAMEMASTERS): `reset <id>` and `reset <id> <seed>` →
///   `random.reset.success` [id]; `reset *` → `RandomSequences.clear` count
///   → `reset.all.success` [count]; `reset * <seed>` → new defaults, then
///   the same clear count.
/// EXPECT: after an initial clear, two resets create two sequences, so
///   `reset *` reports 2 and `reset * 3` reports 0.
/// DETECTS: reset not creating a sequence, wrong count.
async fn random_reset_keys(b: &Backend) {
    let a = b.join("RandOp").await;
    op(b, &a).await;
    ok_key(b, &a, "random reset *", "commands.random.reset.all.success").await;
    ok(
        b,
        &a,
        "random reset edge:a",
        "commands.random.reset.success",
        &["edge:a"],
    )
    .await;
    ok(
        b,
        &a,
        "random reset edge:b 7",
        "commands.random.reset.success",
        &["edge:b"],
    )
    .await;
    ok(
        b,
        &a,
        "random reset *",
        "commands.random.reset.all.success",
        &["2"],
    )
    .await;
    ok(
        b,
        &a,
        "random reset * 3",
        "commands.random.reset.all.success",
        &["0"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/ForceLoadCommand.java` `changeForceLoad`:
///   chunks counted through `CommandResponseTracker` (non-zero = changed);
///   two newly forced chunks → `forceload.added.multiple` [2, dimension id,
///   min `ChunkPos.toString` "[x, z]", max]; one removed →
///   `forceload.removed.single` ["[0, 0]", dimension id].
/// EXPECT: `forceload add 0 0 31 0` → [2, minecraft:overworld, [0, 0],
///   [1, 0]]; `forceload remove 0 0` → [[0, 0], minecraft:overworld].
/// DETECTS: per-chunk messages, wrong chunk formatting.
async fn forceload_keys(b: &Backend) {
    let a = b.join("FlOp").await;
    op(b, &a).await;
    ok(
        b,
        &a,
        "forceload add 0 0 31 0",
        "commands.forceload.added.multiple",
        &["2", "minecraft:overworld", "[0, 0]", "[1, 0]"],
    )
    .await;
    ok(
        b,
        &a,
        "forceload remove 0 0",
        "commands.forceload.removed.single",
        &["[0, 0]", "minecraft:overworld"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/LocateCommand.java`: unknown structure id →
///   `locate.structure.invalid` [id]; `biome` uses
///   `findClosestBiome3d(…, 6400, 32, 64)`, on a flat world
///   `FixedBiomeSource.findClosestBiome3d` returns the origin (y clamped) for
///   its biome and null otherwise → `biome.success` [id, coordinates,
///   distance with y] / `biome.not_found` [id]; `poi` searches radius 256
///   → `poi.success` [id, coordinates with "~" y, horizontal
///   `Mth.floor(sqrt)`] / `poi.not_found` [id]. Coordinates are
///   `chat.square_brackets` around `chat.coordinates` [x, y string, z].
///   A placed lodestone registers the `minecraft:lodestone` POI
///   (`ServerLevel.onBlockStateChange`). The smolmc-flat biome is plains.
/// EXPECT: player at (0.5, 64, 0.5): plains at (0, 64, 0) distance 0;
///   lodestone at (3, 64, 3) distance floor(sqrt 18) = 4.
/// DETECTS: missing locate modes, wrong distance metric per mode.
async fn locate_keys(b: &Backend) {
    let a = b.join("LocOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    ok_key(
        b,
        &a,
        "setblock 3 64 3 minecraft:lodestone",
        "commands.setblock.success",
    )
    .await;
    idle(b, 5).await;
    err(
        b,
        &a,
        "locate structure minecraft:nonexistent",
        "commands.locate.structure.invalid",
        &["minecraft:nonexistent"],
    )
    .await;
    ok(
        b,
        &a,
        "locate biome minecraft:plains",
        "commands.locate.biome.success",
        &[
            "minecraft:plains",
            "chat.square_brackets[chat.coordinates[0,64,0]]",
            "0",
        ],
    )
    .await;
    err(
        b,
        &a,
        "locate biome minecraft:desert",
        "commands.locate.biome.not_found",
        &["minecraft:desert"],
    )
    .await;
    ok(
        b,
        &a,
        "locate poi minecraft:lodestone",
        "commands.locate.poi.success",
        &[
            "minecraft:lodestone",
            "chat.square_brackets[chat.coordinates[3,~,3]]",
            "4",
        ],
    )
    .await;
    err(
        b,
        &a,
        "locate poi minecraft:home",
        "commands.locate.poi.not_found",
        &["minecraft:home"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/StopCommand.java` (OWNERS): `sendSuccess`
///   `stop.stopping` then `MinecraftServer.halt`; on shutdown
///   `PlayerList.removeAll` disconnects every player with
///   `multiplayer.disconnect.server_shutdown`.
/// EXPECT: operator gets `stop.stopping`, then both clients the shutdown
///   reason.
/// DETECTS: silent stop, players dropped without a reason.
async fn stop_key(b: &Backend) {
    let a = b.join("StopOp").await;
    let p = b.join("StopPeer").await;
    op(b, &a).await;
    let (am, pm) = (a.mark(), p.mark());
    a.send(out::chat_command("stop"));
    let ra: Text = disconnect_reason(b, &a, am, "operator disconnected by shutdown").await;
    let rp: Text = disconnect_reason(b, &p, pm, "peer disconnected by shutdown").await;
    let k: Vec<_> = msgs(&a.events_since(am)).iter().map(key_of).collect();
    assert_eq!(
        k.first().cloned().flatten().as_deref(),
        Some("commands.stop.stopping")
    );
    for r in [ra, rp] {
        assert_eq!(
            key_of(&r).as_deref(),
            Some("multiplayer.disconnect.server_shutdown"),
            "{:?}",
            r.0
        );
    }
}

dual! {
    banip_pardonip_all_keys_and_address_kick => banip_keys();
    setidletimeout_zero_is_disabled => idle_timeout_disabled();
    stopwatch_all_keys => stopwatch_keys();
    tick_sprint_query_step_stop_keys => tick_keys();
    time_in_nether_has_no_default_clock => time_no_default_clock();
    version_lines_from_version_json => version_keys();
    whitelist_reload_key => whitelist_reload();
    transfer_single_multiple_and_packets => transfer_keys();
    perf_start_stop_and_report_keys => perf_keys();
    random_reset_single_and_all_counts => random_reset_keys();
    forceload_added_multiple_removed_single => forceload_keys();
    locate_structure_biome_poi_keys => locate_keys();
    stop_stopping_and_shutdown_disconnect => stop_key();
}
