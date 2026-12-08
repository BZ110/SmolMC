//! `/function` results, macros and tags, `execute if function`, `/return`,
//! `max_command_sequence_length` / `max_command_forks`, `/schedule`,
//! `/debug` (Awaiting validation).
use super::edge_cmds_support::{dual, expect_key, idle, int_arg};
use super::edge_waudit_fn_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;

/// Functions of the slice pack (`data/waudit/function/*.mcfunction`,
/// `data/waudit/tags/function/*.json`).
const FILES: &[(&str, &str)] = &[
    ("waudit/function/ret7.mcfunction", "return 7\n"),
    ("waudit/function/ret3.mcfunction", "return 3\n"),
    ("waudit/function/retz.mcfunction", "return 0\n"),
    (
        "waudit/function/noret.mcfunction",
        "scoreboard players set #n o 1\n",
    ),
    ("waudit/function/fail.mcfunction", "return fail\n"),
    (
        "waudit/function/runret.mcfunction",
        "return run gamerule random_tick_speed\n",
    ),
    ("waudit/function/macro.mcfunction", "$return $(v)\n"),
    (
        "waudit/function/blk.mcfunction",
        "$return $(lit_total_time)\n",
    ),
    (
        "waudit/function/seq.mcfunction",
        "scoreboard players add #s o 1\nscoreboard players add #s o 1\nscoreboard players add #s o 1\nscoreboard players add #s o 1\nscoreboard players add #s o 1\n",
    ),
    ("waudit/function/tick.mcfunction", "tellraw @a \"SCHED\"\n"),
    (
        "waudit/function/two.mcfunction",
        "# comment\nscoreboard players add #t o 1\n\nscoreboard players add #t o 1\n",
    ),
    (
        "waudit/tags/function/both.json",
        "{\"values\":[\"waudit:ret7\",\"waudit:ret3\"]}",
    ),
    ("waudit/tags/function/empty.json", "{\"values\":[]}"),
];

async fn setup(b: &Backend, name: &str) -> Client {
    let a = op_player(b, name).await;
    install_pack(b, &a, FILES).await;
    expect_key(
        b,
        &a,
        "scoreboard objectives add o dummy",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    a
}

async fn score(b: &Backend, a: &Client, holder: &str) -> Option<i64> {
    let r = reply(b, a, &format!("scoreboard players get {holder} o")).await;
    (r.key == "commands.scoreboard.players.get.success")
        .then(|| r.raw.get(1).and_then(int_arg))
        .flatten()
}

/// Sends `/cmd`, lets ~5 ticks pass and returns the plain text of every
/// SystemChat it produced.
async fn texts(b: &Backend, a: &Client, cmd: &str) -> Vec<String> {
    let m = a.mark();
    a.send(out::chat_command(cmd));
    plain_after(b, a, m, 6).await
}

/// VANILLA: `server/commands/FunctionCommand.java`
///   `FunctionCustomExecutor.runGuarded`: `commands.function.scheduled.single`
///   [id] (one function) / `scheduled.multiple` [list] (tag) is sent BEFORE
///   the functions are instantiated; empty tag → `scheduled.no_functions`
///   [id]; `decorateOutputIfNeeded` → `FULL_CONTEXT_CALLBACKS.signalResult`
///   sends `commands.function.result` [id, value] whenever the function frame
///   reports a result: `ReturnCommand` `return <n>` (`frame.returnSuccess`),
///   `return fail` (`frame.returnFailure` → `CommandResultCallback.onFailure`
///   → `onResult(false, 0)`), `return run` (result of the run command,
///   `GameRuleCommand.queryRule` = 3); a function that ends without `return`
///   reports nothing (`CallFunction`/`Frame` never call the consumer);
///   `getArgumentTag` (`with ... <path>` resolving to a non-compound →
///   `commands.function.error.argument_not_compound` [`TagType.getName`,
///   "INT" (`IntTag.TYPE.getName`; "TAG_Int" is `getPrettyName`)], thrown before the scheduled message);
///   `commands/functions/MacroFunction.java` `instantiate` (no arguments →
///   `commands.function.error.missing_arguments` [id]; missing key →
///   `missing_argument` [id, key]) wrapped in
///   `commands.function.instantiationFailure` [id, reason];
///   `DataCommands.SOURCE_PROVIDERS` (`with storage|entity|block`);
///   `server/commands/ExecuteCommand.java` `ExecuteIfFunctionCustomModifier`
///   (`if`: result != 0, `unless`: result == 0; every source runs inside an
///   `IsolatedCall` that ends with `FallthroughTask` (`frame.returnFailure`
///   → result 0), so a function without `return`, and one whose
///   instantiation failed (no function queued), count as result 0;
///   `scheduleFunctionConditionsAndTest` reports an instantiation failure with
///   `handleError(.., modifiers.isForked() = true, ..)`, which sends nothing,
///   `CommandSourceStack.handleError`).
/// EXPECT: the rows below.
/// DETECTS: missing function results, results for functions without
///   `return`, wrong macro substitution or error keys, `execute if function`
///   treating "no result" as success, a visible forked failure.
async fn function_results_and_macros(b: &Backend) {
    let a = setup(b, "FuncOp").await;
    let mut bad = Vec::new();
    let s = "commands.function.scheduled.single";
    let res = "commands.function.result";
    for (f, want) in [("ret7", "7"), ("fail", "0"), ("runret", "3")] {
        let cmd = format!("function waudit:{f}");
        let id = format!("waudit:{f}");
        let rs = replies(b, &a, &cmd, 2).await;
        check(&mut bad, &cmd, &rs[0], false, s, Some(&[id.as_str()]));
        check(
            &mut bad,
            &cmd,
            &rs[1],
            false,
            res,
            Some(&[id.as_str(), want]),
        );
    }
    row(
        b,
        &a,
        &mut bad,
        "function waudit:noret",
        false,
        s,
        Some(&["waudit:noret"]),
    )
    .await;
    if score(b, &a, "#n").await != Some(1) {
        bad.push("function waudit:noret did not run its body (#n != 1)".into());
    }
    let rs = replies(b, &a, "function waudit:macro {v:9}", 2).await;
    check(
        &mut bad,
        "macro {v:9}",
        &rs[1],
        false,
        res,
        Some(&["waudit:macro", "9"]),
    );
    let inst = "commands.function.instantiationFailure";
    for (cmd, reason) in [
        (
            "function waudit:macro",
            "commands.function.error.missing_arguments[waudit:macro]",
        ),
        (
            "function waudit:macro {w:1}",
            "commands.function.error.missing_argument[waudit:macro,v]",
        ),
    ] {
        let rs = replies(b, &a, cmd, 2).await;
        check(&mut bad, cmd, &rs[0], false, s, Some(&["waudit:macro"]));
        check(
            &mut bad,
            cmd,
            &rs[1],
            true,
            inst,
            Some(&["waudit:macro", reason]),
        );
    }
    expect_key(
        b,
        &a,
        "data modify storage waudit:m v set value 11",
        "commands.data.storage.modified",
    )
    .await;
    let rs = replies(b, &a, "function waudit:macro with storage waudit:m", 2).await;
    check(
        &mut bad,
        "with storage",
        &rs[1],
        false,
        res,
        Some(&["waudit:macro", "11"]),
    );
    row(
        b,
        &a,
        &mut bad,
        "function waudit:macro with storage waudit:m v",
        true,
        "commands.function.error.argument_not_compound",
        Some(&["INT"]),
    )
    .await;
    expect_key(
        b,
        &a,
        "summon minecraft:marker 3 64 3 {Tags:[\"fm\"],data:{v:12}}",
        "commands.summon.success",
    )
    .await;
    let rs = replies(
        b,
        &a,
        "function waudit:macro with entity @e[tag=fm,limit=1] data",
        2,
    )
    .await;
    check(
        &mut bad,
        "with entity",
        &rs[1],
        false,
        res,
        Some(&["waudit:macro", "12"]),
    );
    expect_key(
        b,
        &a,
        "setblock 2 64 2 minecraft:furnace",
        "commands.setblock.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "data merge block 2 64 2 {lit_total_time:13}",
        "commands.data.block.modified",
    )
    .await;
    let rs = replies(b, &a, "function waudit:blk with block 2 64 2", 2).await;
    check(
        &mut bad,
        "with block",
        &rs[1],
        false,
        res,
        Some(&["waudit:blk", "13"]),
    );
    let rs = replies(b, &a, "function #waudit:both", 3).await;
    check(
        &mut bad,
        "function #waudit:both",
        &rs[0],
        false,
        "commands.function.scheduled.multiple",
        None,
    );
    if !rs[0]
        .args
        .first()
        .is_some_and(|l| l.contains("waudit:ret7") && l.contains("waudit:ret3"))
    {
        bad.push(format!("scheduled.multiple list: {:?}", rs[0].args));
    }
    check(
        &mut bad,
        "#both 1",
        &rs[1],
        false,
        res,
        Some(&["waudit:ret7", "7"]),
    );
    check(
        &mut bad,
        "#both 2",
        &rs[2],
        false,
        res,
        Some(&["waudit:ret3", "3"]),
    );
    row(
        b,
        &a,
        &mut bad,
        "function #waudit:empty",
        true,
        "commands.function.scheduled.no_functions",
        Some(&["waudit:empty"]),
    )
    .await;
    for (cmd, want) in [
        (
            "execute if function waudit:ret7 run tellraw @s \"IF7\"",
            vec!["IF7"],
        ),
        (
            "execute if function waudit:retz run tellraw @s \"IFZ\"",
            vec![],
        ),
        (
            "execute unless function waudit:retz run tellraw @s \"UNZ\"",
            vec!["UNZ"],
        ),
        (
            "execute unless function waudit:ret7 run tellraw @s \"UN7\"",
            vec![],
        ),
        (
            "execute if function waudit:noret run tellraw @s \"IFN\"",
            vec![],
        ),
        (
            "execute unless function waudit:noret run tellraw @s \"UNN\"",
            vec!["UNN"],
        ),
        (
            "execute if function waudit:macro run tellraw @s \"IFM\"",
            vec![],
        ),
        (
            "execute unless function waudit:macro run tellraw @s \"UNM\"",
            vec!["UNM"],
        ),
    ] {
        let got = texts(b, &a, cmd).await;
        if got != want {
            bad.push(format!("/{cmd}: messages {got:?}, want {want:?}"));
        }
    }
    finish("function results and macros", &bad);
    a.assert_healthy();
}

/// VANILLA: `commands/Commands.java` `executeCommandInContext`:
///   `chainLimit = max(1, max_command_sequence_length)`,
///   `forkLimit = max_command_forks`; `commands/execution/ExecutionContext.java`
///   `runCommandQueue` stops when `commandQuota <= 0` (checked before every
///   queue entry); cost: `CallFunction.execute` 1, each
///   `tasks/ExecuteCommand.execute` 1, each redirect modifier 1
///   (`BuildContexts`); `tasks/BuildContexts.java`: a modifier whose
///   `nextSources.size() + newSources.size() >= forkLimit` raises
///   `command.forkLimit`, reported with `handleError(.., forked, ..)`, which
///   sends nothing in forked mode (`execute as` is a fork), and the chain stops.
/// PATH: limit 3: CallFunction (quota 2), line 1 (1), line 2 (0), stop →
///   `#s` = 2 of 5 additions. Forks: limit 2, one marker: 0 + 1 < 2 runs;
///   two markers: 0 + 2 >= 2 stops silently.
/// EXPECT: `#s` = 2 under limit 3 and 5 under the default; one
///   `commands.kill.success.single` for one marker; no message and both
///   markers alive for two.
/// DETECTS: unlimited command chains, off-by-one in the quota or fork limit,
///   a visible error for a forked limit.
async fn command_limits(b: &Backend) {
    let a = setup(b, "LimitOp").await;
    let mut bad = Vec::new();
    row(
        b,
        &a,
        &mut bad,
        "function waudit:seq",
        false,
        "commands.function.scheduled.single",
        Some(&["waudit:seq"]),
    )
    .await;
    if score(b, &a, "#s").await != Some(5) {
        bad.push("default limit: #s != 5".into());
    }
    // TRAP: `ScoreboardCommand.setScore` tracks the set value; with 0 there is
    // no NON_ZERO element, so the reply is `set.success.multiple` [obj, 0, 0].
    let r = row(
        b,
        &a,
        &mut bad,
        "scoreboard players set #s o 0",
        false,
        "commands.scoreboard.players.set.success.multiple",
        None,
    )
    .await;
    if r.args.get(1..) != Some(&["0".to_string(), "0".to_string()][..]) {
        bad.push(format!("set #s o 0: {:?}", r.args));
    }
    expect_key(
        b,
        &a,
        "gamerule max_command_sequence_length 3",
        "commands.gamerule.set",
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "function waudit:seq",
        false,
        "commands.function.scheduled.single",
        Some(&["waudit:seq"]),
    )
    .await;
    let got = score(b, &a, "#s").await;
    if got != Some(2) {
        bad.push(format!(
            "max_command_sequence_length 3: #s = {got:?}, want 2"
        ));
    }
    expect_key(
        b,
        &a,
        "gamerule max_command_sequence_length 65536",
        "commands.gamerule.set",
    )
    .await;
    expect_key(
        b,
        &a,
        "gamerule max_command_forks 2",
        "commands.gamerule.set",
    )
    .await;
    expect_key(
        b,
        &a,
        "summon minecraft:marker 3 64 3 {Tags:[\"f1\"]}",
        "commands.summon.success",
    )
    .await;
    for x in [4, 5] {
        expect_key(
            b,
            &a,
            &format!("summon minecraft:marker {x} 64 3 {{Tags:[\"f2\"]}}"),
            "commands.summon.success",
        )
        .await;
    }
    row(
        b,
        &a,
        &mut bad,
        "execute as @e[tag=f1] run kill @s",
        false,
        "commands.kill.success.single",
        None,
    )
    .await;
    let got = texts(b, &a, "execute as @e[tag=f2] run kill @s").await;
    if !got.is_empty() {
        bad.push(format!(
            "fork limit 2 with two markers: messages {got:?}, want none"
        ));
    }
    row(
        b,
        &a,
        &mut bad,
        "execute if entity @e[tag=f2]",
        false,
        "commands.execute.conditional.pass_count",
        Some(&["2"]),
    )
    .await;
    finish("command limits", &bad);
    a.assert_healthy();
}

/// VANILLA: `server/commands/ScheduleCommand.java`: time 0 →
///   `commands.schedule.same_tick`; a `MacroFunction` →
///   `commands.schedule.macro`; function → `created.function` [id, time,
///   gameTime + time]; tag → `created.tag` [id, time, gameTime + time];
///   default/`replace` removes the previous entry of the same id, `append`
///   keeps it; `TimerQueue.schedule` ignores an (id, time) pair that is
///   already queued, so two appends for the same tick keep one entry; `clear` → `cleared.success` [count, id] / `cleared.failure`
///   [id]; `server/level/ServerLevel.java` `tickTime`: `time = gameTime + 1`,
///   then `getScheduledEvents().tick(server, time)` runs every event with
///   `triggerTime <= time` (`world/level/timers/TimerQueue.java`).
///   `TickCommand` freeze stops `tickTime`; `tick step n` runs n ticks.
/// EXPECT: the rows below (append 10t, 10t, 20t → `cleared.success` 2);
///   `tick step 2` after a 3-tick schedule prints
///   nothing, the third step prints `SCHED`.
/// DETECTS: off-by-one scheduling, replace/append confusion, macros
///   scheduled, missing failure keys.
async fn schedule_rows(b: &Backend) {
    let a = setup(b, "SchedOp").await;
    let mut bad = Vec::new();
    replies(b, &a, "tick freeze", 1).await;
    let g = reply(b, &a, "time query gametime").await;
    let g0 = g
        .raw
        .first()
        .and_then(int_arg)
        .unwrap_or_else(|| panic!("gametime: {}", g.show()));
    row(
        b,
        &a,
        &mut bad,
        "schedule function waudit:tick 0t",
        true,
        "commands.schedule.same_tick",
        Some(&[]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "schedule function waudit:macro 5t",
        true,
        "commands.schedule.macro",
        Some(&[]),
    )
    .await;
    let t3 = (g0 + 3).to_string();
    row(
        b,
        &a,
        &mut bad,
        "schedule function waudit:tick 3t",
        false,
        "commands.schedule.created.function",
        Some(&["waudit:tick", "3", t3.as_str()]),
    )
    .await;
    let m = a.mark();
    replies(b, &a, "tick step 2", 1).await;
    let got = plain_after(b, &a, m, 6).await;
    if got.iter().any(|t| t == "SCHED") {
        bad.push(format!(
            "scheduled function ran before its third tick: {got:?}"
        ));
    }
    let m = a.mark();
    a.send(out::chat_command("tick step 1"));
    await_text(b, &a, m, 20, "SCHED").await;
    idle(b, 3).await;
    let t = (g0 + 3 + 10).to_string();
    for _ in 0..2 {
        row(
            b,
            &a,
            &mut bad,
            "schedule function waudit:tick 10t",
            false,
            "commands.schedule.created.function",
            Some(&["waudit:tick", "10", t.as_str()]),
        )
        .await;
    }
    row(
        b,
        &a,
        &mut bad,
        "schedule clear waudit:tick",
        false,
        "commands.schedule.cleared.success",
        Some(&["1", "waudit:tick"]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "schedule clear waudit:tick",
        true,
        "commands.schedule.cleared.failure",
        Some(&["waudit:tick"]),
    )
    .await;
    for t in ["10t", "10t", "20t"] {
        row(
            b,
            &a,
            &mut bad,
            &format!("schedule function waudit:tick {t} append"),
            false,
            "commands.schedule.created.function",
            None,
        )
        .await;
    }
    row(
        b,
        &a,
        &mut bad,
        "schedule clear waudit:tick",
        false,
        "commands.schedule.cleared.success",
        Some(&["2", "waudit:tick"]),
    )
    .await;
    let t5 = (g0 + 3 + 5).to_string();
    row(
        b,
        &a,
        &mut bad,
        "schedule function #waudit:both 5t",
        false,
        "commands.schedule.created.tag",
        Some(&["waudit:both", "5", t5.as_str()]),
    )
    .await;
    replies(b, &a, "tick unfreeze", 1).await;
    finish("schedule", &bad);
    a.assert_healthy();
}

fn two_decimals(s: &str) -> bool {
    let mut it = s.splitn(2, '.');
    let (i, f) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
    !i.is_empty()
        && i.chars().all(|c| c.is_ascii_digit())
        && f.len() == 2
        && f.chars().all(|c| c.is_ascii_digit())
}

fn trace_name(s: &str) -> bool {
    s.starts_with("debug-trace-") && s.ends_with(".txt")
}

/// VANILLA: `server/commands/DebugCommand.java` (`LEVEL_ADMINS`): `start`
///   → `commands.debug.started` / `alreadyRunning`; `stop` →
///   `commands.debug.stopped` [`%.2f` seconds, ticks, `%.2f` tps] /
///   `notRunning`; `TraceCustomExecutor`: `return run` →
///   `commands.debug.function.noReturnRun`; each function's
///   `instantiate(null)` (macro → failure sent immediately with the
///   `FunctionInstantiationException` message); the final
///   `tracker.dispatch(ANY, ..)` → `function.success.single` [entries, id,
///   "debug-trace-<time>.txt"] for exactly one tracked function, otherwise
///   `function.success.multiple` [total entries, function count, name]
///   (0 / 0 when the only function failed). Entries are command lines only
///   (comments and blank lines are skipped by `CommandFunction.fromLines`).
/// EXPECT: the rows below.
/// DETECTS: missing profiler/trace commands, wrong entry counts, success
///   reported for a failed instantiation, `return run` accepted.
/// LIMITS: `function.noRecursion` and `traceFailed` are not wire-visible
///   (inner failures go to the tracer; IO failure).
async fn debug_rows(b: &Backend) {
    let a = setup(b, "DebugOp").await;
    let mut bad = Vec::new();
    row(
        b,
        &a,
        &mut bad,
        "debug stop",
        true,
        "commands.debug.notRunning",
        Some(&[]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "debug start",
        false,
        "commands.debug.started",
        Some(&[]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "debug start",
        true,
        "commands.debug.alreadyRunning",
        Some(&[]),
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "debug stop",
        false,
        "commands.debug.stopped",
        None,
    )
    .await;
    let ok = r.args.len() == 3
        && two_decimals(&r.args[0])
        && r.raw.get(1).and_then(int_arg).is_some_and(|t| t >= 0)
        && two_decimals(&r.args[2]);
    if !ok {
        bad.push(format!("debug stop args: {:?}", r.args));
    }
    let r = row(
        b,
        &a,
        &mut bad,
        "debug function waudit:two",
        false,
        "commands.debug.function.success.single",
        None,
    )
    .await;
    if r.args.len() != 3 || r.args[0] != "2" || r.args[1] != "waudit:two" || !trace_name(&r.args[2])
    {
        bad.push(format!("debug function two: {:?}", r.args));
    }
    let r = row(
        b,
        &a,
        &mut bad,
        "debug function #waudit:both",
        false,
        "commands.debug.function.success.multiple",
        None,
    )
    .await;
    if r.args.len() != 3 || r.args[0] != "2" || r.args[1] != "2" || !trace_name(&r.args[2]) {
        bad.push(format!("debug function #both: {:?}", r.args));
    }
    let rs = replies(b, &a, "debug function waudit:macro", 2).await;
    check(
        &mut bad,
        "debug function macro",
        &rs[0],
        true,
        "commands.function.error.missing_arguments",
        Some(&["waudit:macro"]),
    );
    check(
        &mut bad,
        "debug function macro",
        &rs[1],
        false,
        "commands.debug.function.success.multiple",
        None,
    );
    if rs[1].args.len() != 3 || rs[1].args[0] != "0" || rs[1].args[1] != "0" {
        bad.push(format!("debug function macro summary: {:?}", rs[1].args));
    }
    row(
        b,
        &a,
        &mut bad,
        "return run debug function waudit:two",
        true,
        "commands.debug.function.noReturnRun",
        Some(&[]),
    )
    .await;
    finish("debug", &bad);
    a.assert_healthy();
}

dual! {
    function_results_macros_tags_and_execute_if_function => function_results_and_macros();
    command_sequence_and_fork_limits => command_limits();
    schedule_function_and_tag_rows => schedule_rows();
    debug_profiler_and_function_trace_rows => debug_rows();
}

#[test]
fn edge_waudit_fn_func_anchor() {
    assert!(two_decimals("0.05") && two_decimals("12.30"));
    assert!(!two_decimals("1.5") && !two_decimals("x.00"));
    assert!(trace_name("debug-trace-2026-12-08_10.00.00.txt"));
}
