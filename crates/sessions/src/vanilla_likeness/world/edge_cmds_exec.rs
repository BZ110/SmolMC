//! `/execute` modifiers, conditions and stores; `/gamerule` bounds;
//! `/datapack` and `/function` built-in failures; `/trigger`; `/tellraw`
//! and `/title` component resolution (Awaiting validation).
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Text;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event};

fn fargs(t: &Text) -> Vec<String> {
    args_of(t).iter().map(flat).collect()
}

async fn score(b: &Backend, a: &Client, holder: &str, obj: &str) -> i64 {
    let t = expect_key(
        b,
        a,
        &format!("scoreboard players get {holder} {obj}"),
        "commands.scoreboard.players.get.success",
    )
    .await;
    args_of(&t)
        .get(1)
        .and_then(int_arg)
        .unwrap_or_else(|| panic!("score arg: {:?}", t.0))
}

/// One reply to `/cmd`: Ok(key) for success, Err(key) for a failure.
async fn reply(
    b: &Backend,
    a: &Client,
    cmd: &str,
) -> Result<(String, Vec<String>), (String, Vec<String>)> {
    let mark = a.mark();
    a.send(out::chat_command(cmd));
    wait_events(b, a, mark, 10, &format!("/{cmd} reply"), |ev| {
        !msgs(ev).is_empty()
    })
    .await;
    idle(b, 3).await;
    let ts = msgs(&a.events_since(mark));
    assert_eq!(ts.len(), 1, "/{cmd}: exactly one reply:\n{}", show(&ts));
    let k = key_of(&ts[0]).unwrap_or_default();
    if is_failure(&ts[0]) {
        Err((k, fargs(&ts[0])))
    } else {
        Ok((k, fargs(&ts[0])))
    }
}

/// VANILLA: `server/commands/ExecuteCommand.java`: `addConditional`
///   (executes form: `commands.execute.conditional.pass` or execution error
///   `commands.execute.conditional.fail`), `createNumericConditionalHandler`
///   (`if` → `pass_count` [n]; `unless` with n > 0 → `fail_count` [n]),
///   `checkIfRegions`/`checkUnlessRegions` for `blocks`, `if score ...
///   matches <int_range>` and comparison operators, `if dimension` against
///   the source level (changed by `in`), `if loaded` (`isChunkLoaded`),
///   block tags (`data/minecraft/tags/block/grass_blocks.json` contains
///   grass_block, `dirt.json` does not), masked `blocks` with an all-air
///   source → `OptionalInt.of(0)` → `pass_count` [0],
///   `if predicate` with an inline `entity_properties` condition on
///   `THIS_ENTITY` (`checkCustomPredicate`). TRAP: in 26.3 the loot
///   condition dispatch key is `type` (`LootItemCondition.DIRECT_CODEC` =
///   `byNameCodec().dispatch(...)`, as in `data/minecraft/loot_table/**`),
///   and `EntityPredicate` is a dispatched map of sub-predicates keyed by
///   id (`"minecraft:entity_type": ...`, cf.
///   `data/minecraft/loot_table/charged_creeper/root.json`).
/// EXPECT: the rows below.
/// DETECTS: inverted unless, missing counts, conditions ignoring `in`,
///   unknown inline predicates.
async fn execute_conditions(b: &Backend) {
    let a = b.join("CondOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    expect_key(
        b,
        &a,
        "scoreboard objectives add r dummy",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "scoreboard players set @s r 1",
        "commands.scoreboard.players.set.success.single",
    )
    .await;
    let p = "commands.execute.conditional.pass";
    let f = "commands.execute.conditional.fail";
    type R =
        Result<(&'static str, &'static [&'static str]), (&'static str, &'static [&'static str])>;
    let rows: &[(&str, R)] = &[
        (
            "execute if block ~ ~-1 ~ minecraft:grass_block",
            Ok((p, &[])),
        ),
        (
            "execute unless block ~ ~-1 ~ minecraft:grass_block",
            Err((f, &[])),
        ),
        (
            "execute if block ~ ~-1 ~ #minecraft:grass_blocks",
            Ok((p, &[])),
        ),
        ("execute if block ~ ~-1 ~ #minecraft:dirt", Err((f, &[]))),
        ("execute if score @s r matches 1", Ok((p, &[]))),
        ("execute if score @s r matches 2..", Err((f, &[]))),
        ("execute unless score @s r matches 2..", Ok((p, &[]))),
        ("execute if score @s r = @s r", Ok((p, &[]))),
        ("execute if score @s r > @s r", Err((f, &[]))),
        ("execute if score @s r >= @s r", Ok((p, &[]))),
        (
            "execute if entity @s",
            Ok(("commands.execute.conditional.pass_count", &["1"])),
        ),
        (
            "execute unless entity @s",
            Err(("commands.execute.conditional.fail_count", &["1"])),
        ),
        ("execute unless entity @e[type=minecraft:cow]", Ok((p, &[]))),
        ("execute if entity @e[type=minecraft:cow]", Err((f, &[]))),
        ("execute if dimension minecraft:overworld", Ok((p, &[]))),
        (
            "execute in minecraft:the_nether if dimension minecraft:overworld",
            Err((f, &[])),
        ),
        ("execute if loaded 0 64 0", Ok((p, &[]))),
        ("execute if loaded 0 64 100000", Err((f, &[]))),
        (
            "execute if blocks 0 63 0 1 63 1 4 63 4 all",
            Ok(("commands.execute.conditional.pass_count", &["4"])),
        ),
        (
            "execute unless blocks 0 63 0 1 63 1 4 63 4 all",
            Err(("commands.execute.conditional.fail_count", &["4"])),
        ),
        (
            "execute if blocks 0 70 0 1 70 1 4 63 4 masked",
            Ok(("commands.execute.conditional.pass_count", &["0"])),
        ),
        (
            "execute if predicate {type:\"minecraft:entity_properties\",entity:\"this\",predicate:{\"minecraft:entity_type\":\"minecraft:player\"}}",
            Ok((p, &[])),
        ),
        (
            "execute if predicate {type:\"minecraft:entity_properties\",entity:\"this\",predicate:{\"minecraft:entity_type\":\"minecraft:cow\"}}",
            Err((f, &[])),
        ),
    ];
    let mut bad = Vec::new();
    for (cmd, want) in rows {
        let got = reply(b, &a, cmd).await;
        let norm = |r: &R| match r {
            Ok((k, v)) => Ok((
                k.to_string(),
                v.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )),
            Err((k, v)) => Err((
                k.to_string(),
                v.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            )),
        };
        if got != norm(want) {
            bad.push(format!("/{cmd}: got {got:?}, want {:?}", norm(want)));
        }
    }
    assert!(
        bad.is_empty(),
        "execute condition deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `ExecuteCommand.storeValue`: the callback stores `result`
///   (`store result`) or `success ? 1 : 0` (`store success`); a failing
///   command calls `CommandResultCallback.onFailure` → (false, 0).
///   Result values: `GameRuleCommand.queryRule` → `getCommandResult` (int
///   value), `DifficultyCommand` query → `Difficulty.getId()` (EASY 1),
///   `ExecuteCommand` numeric conditional → count. Modifiers:
///   `positioned` (centring `Vec3Argument`), `align` (floor of the chosen
///   axes), `rotated` + `^` (`LocalCoordinates.apply`), `anchored eyes`
///   (`EntityAnchorArgument.Anchor.apply` → eye position, eye height
///   1.62F), `as` forks one execution per entity with the caller's output
///   (`withEntity` keeps the `CommandSource`).
/// EXPECT: stored scores 3, 0, 1, 2 for the store rows; teleport feedback
///   positions for the modifier rows; three `commands.kill.success.single`
///   from one `execute as` over three markers.
/// DETECTS: storing on failure, store success/result confusion, align
///   rounding instead of flooring, anchor ignored, forks collapsed.
async fn execute_store_and_modifiers(b: &Backend) {
    let a = b.join("StoreOp").await;
    op(b, &a).await;
    tp_self(b, &a, 0.5, 64.0, 0.5).await;
    expect_key(
        b,
        &a,
        "scoreboard objectives add r dummy",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    let mut bad = Vec::new();
    for (cmd, want) in [
        (
            "execute store result score @s r run gamerule random_tick_speed",
            3,
        ),
        ("execute store success score @s r run gamerule pvp true", 0),
        ("execute store result score @s r run difficulty", 1),
        ("execute store result score @s r if entity @a", 1),
        ("execute store success score @s r run gamerule pvp false", 1),
        ("execute store result score @s r run gamerule pvp", 0),
    ] {
        let m = a.mark();
        a.send(out::chat_command(cmd));
        wait_events(b, &a, m, 10, &format!("/{cmd} reply"), |ev| {
            !msgs(ev).is_empty()
        })
        .await;
        idle(b, 3).await;
        let got = score(b, &a, "@s", "r").await;
        if got != want {
            bad.push(format!("/{cmd}: stored {got}, want {want}"));
        }
    }
    let loc = "commands.teleport.success.location.single";
    for (cmd, pos) in [
        (
            "execute positioned 10 64 10 run tp @s ~ ~ ~",
            ["10.500000", "64.000000", "10.500000"],
        ),
        (
            "execute align xz run tp @s ~ ~ ~",
            ["10.000000", "64.000000", "10.000000"],
        ),
        (
            "execute positioned 0.5 64 0.5 rotated 90 0 run tp @s ^ ^ ^1",
            ["-0.500000", "64.000000", "0.500000"],
        ),
        (
            "execute anchored eyes run tp @s ^ ^ ^",
            ["-0.500000", "65.620000", "0.500000"],
        ),
        (
            "execute positioned -0.7 64.3 2.2 align xyz run tp @s ~ ~ ~",
            ["-1.000000", "64.000000", "2.000000"],
        ),
    ] {
        let t = expect_key(b, &a, cmd, loc).await;
        let got = fargs(&t);
        if got[1..] != pos {
            bad.push(format!("/{cmd}: {got:?}, want {pos:?}"));
        }
    }
    for x in [3, 4, 5] {
        expect_key(
            b,
            &a,
            &format!("summon minecraft:marker {x} 64 0 {{Tags:[\"fx\"]}}"),
            "commands.summon.success",
        )
        .await;
    }
    let m = a.mark();
    a.send(out::chat_command("execute as @e[tag=fx] run kill @s"));
    let ev = wait_events(b, &a, m, 10, "three kill feedbacks", |ev| {
        msgs(ev)
            .iter()
            .filter(|t| key_of(t).as_deref() == Some("commands.kill.success.single"))
            .count()
            >= 3
    })
    .await;
    idle(b, 3).await;
    let _ = ev;
    let n = msgs(&a.events_since(m)).len();
    if n != 3 {
        bad.push(format!("execute as over 3 markers: {n} messages, want 3"));
    }
    assert!(
        bad.is_empty(),
        "execute store/modifier deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/gamerules/GameRules.java` `registerInteger`
///   (`IntegerArgumentType.integer(min, max)`; BrigadierExceptions
///   `argument.integer.low`/`big` [limit, found]), `registerBoolean`
///   (`parsing.bool.invalid` [value]), `max_minecart_speed` requires
///   `FeatureFlags.MINECART_IMPROVEMENTS` (absent → no literal → unknown
///   argument); `GameRuleCommand`: qualified and unqualified literals,
///   feedback uses `gameRule.id()` (short form); setting the current value
///   → `commands.gamerule.not_set` [id, value] (execution error).
/// EXPECT: the rows below.
/// DETECTS: unbounded integer rules, qualified ids echoed in feedback,
///   same-value set reported as success, feature-gated rules exposed.
async fn gamerule_bounds(b: &Backend) {
    let a = b.join("RuleOp").await;
    op(b, &a).await;
    let mut bad = Vec::new();
    for (cmd, key, want) in [
        (
            "gamerule random_tick_speed -1",
            "argument.integer.low",
            vec!["0", "-1"],
        ),
        (
            "gamerule max_snow_accumulation_height 9",
            "argument.integer.big",
            vec!["8", "9"],
        ),
        (
            "gamerule fire_spread_radius_around_player -2",
            "argument.integer.low",
            vec!["-1", "-2"],
        ),
        (
            "gamerule max_block_modifications 0",
            "argument.integer.low",
            vec!["1", "0"],
        ),
        ("gamerule pvp maybe", "parsing.bool.invalid", vec!["maybe"]),
        (
            "gamerule random_tick_speed 2147483648",
            "parsing.int.invalid",
            vec!["2147483648"],
        ),
        (
            "gamerule max_minecart_speed",
            "command.unknown.argument",
            vec![],
        ),
        (
            "gamerule minecraft:max_minecart_speed 5",
            "command.unknown.argument",
            vec![],
        ),
    ] {
        let (e, _) = parse_error(b, &a, cmd, key).await;
        if fargs(&e) != want {
            bad.push(format!("/{cmd}: {key} {:?}, want {want:?}", fargs(&e)));
        }
    }
    for (cmd, key, want, is_err) in [
        (
            "gamerule random_tick_speed 0",
            "commands.gamerule.set",
            vec!["random_tick_speed", "0"],
            false,
        ),
        (
            "gamerule random_tick_speed 0",
            "commands.gamerule.not_set",
            vec!["random_tick_speed", "0"],
            true,
        ),
        (
            "gamerule max_snow_accumulation_height 8",
            "commands.gamerule.set",
            vec!["max_snow_accumulation_height", "8"],
            false,
        ),
        (
            "gamerule fire_spread_radius_around_player -1",
            "commands.gamerule.set",
            vec!["fire_spread_radius_around_player", "-1"],
            false,
        ),
        (
            "gamerule max_block_modifications 1",
            "commands.gamerule.set",
            vec!["max_block_modifications", "1"],
            false,
        ),
        (
            "gamerule max_command_forks 2147483647",
            "commands.gamerule.set",
            vec!["max_command_forks", "2147483647"],
            false,
        ),
        (
            "gamerule minecraft:pvp",
            "commands.gamerule.query",
            vec!["pvp", "true"],
            false,
        ),
        (
            "gamerule minecraft:pvp false",
            "commands.gamerule.set",
            vec!["pvp", "false"],
            false,
        ),
        (
            "gamerule pvp false",
            "commands.gamerule.not_set",
            vec!["pvp", "false"],
            true,
        ),
        (
            "gamerule minecraft:keep_inventory false",
            "commands.gamerule.not_set",
            vec!["keep_inventory", "false"],
            true,
        ),
    ] {
        let t = if is_err {
            exec_error(b, &a, cmd, key).await
        } else {
            expect_key(b, &a, cmd, key).await
        };
        if fargs(&t) != want {
            bad.push(format!("/{cmd}: {key} {:?}, want {want:?}", fargs(&t)));
        }
    }
    assert!(
        bad.is_empty(),
        "gamerule deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `server/commands/DataPackCommand.java` `getPack`: unknown id →
///   `commands.datapack.unknown` [id]; enabling a selected pack →
///   `commands.datapack.enable.failed` [id]; disabling an unselected one →
///   `commands.datapack.disable.failed` [id]; requested features not
///   enabled → `commands.datapack.enable.failed.no_flags` [id, flags]
///   (`unz/data/minecraft/datapacks/minecart_improvements` is a feature
///   pack); `list enabled` → `commands.datapack.list.enabled.success`
///   [count, links] with only `vanilla` selected on a default dedicated
///   server. `commands/arguments/item/FunctionArgument.java`: unknown
///   function → `arguments.function.unknown` [id], resolved at execution.
///   TRAP: an unknown function TAG does not raise
///   `arguments.function.tag.unknown`: `ServerFunctionLibrary.getTag` returns
///   `tags.getOrDefault(tag, List.of())`, never null, so
///   `FunctionCommand.FunctionCustomExecutor.runGuarded` sees an empty
///   collection and throws `commands.function.scheduled.no_functions`
///   [`translationArg(id)`].
/// EXPECT: the rows below (all execution errors except the list).
/// DETECTS: silently enabling unknown/flag-gated packs, re-enable success,
///   unknown functions accepted.
async fn datapack_function_failures(b: &Backend) {
    let a = b.join("PackOp").await;
    op(b, &a).await;
    let mut bad = Vec::new();
    for (cmd, key, want) in [
        (
            "datapack enable vanilla",
            "commands.datapack.enable.failed",
            vec!["vanilla"],
        ),
        (
            "datapack enable nosuchpack",
            "commands.datapack.unknown",
            vec!["nosuchpack"],
        ),
        (
            "datapack disable nosuchpack",
            "commands.datapack.unknown",
            vec!["nosuchpack"],
        ),
        (
            "datapack disable minecart_improvements",
            "commands.datapack.disable.failed",
            vec!["minecart_improvements"],
        ),
        (
            "function minecraft:nope",
            "arguments.function.unknown",
            vec!["minecraft:nope"],
        ),
        (
            "function #minecraft:nope",
            "commands.function.scheduled.no_functions",
            vec!["minecraft:nope"],
        ),
    ] {
        let t = exec_error(b, &a, cmd, key).await;
        if fargs(&t) != want {
            bad.push(format!("/{cmd}: {key} {:?}, want {want:?}", fargs(&t)));
        }
    }
    let t = exec_error(
        b,
        &a,
        "datapack enable minecart_improvements",
        "commands.datapack.enable.failed.no_flags",
    )
    .await;
    if fargs(&t).first().map(String::as_str) != Some("minecart_improvements") {
        bad.push(format!("no_flags first arg {:?}", fargs(&t)));
    }
    let t = expect_key(
        b,
        &a,
        "datapack list enabled",
        "commands.datapack.list.enabled.success",
    )
    .await;
    if args_of(&t).first().and_then(int_arg) != Some(1) {
        bad.push(format!("enabled pack count {:?}", fargs(&t)));
    }
    assert!(
        bad.is_empty(),
        "datapack/function deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

fn admin_echo(ev: &[Event], key: &str) -> bool {
    msgs(ev).iter().any(|t| {
        key_of(t).as_deref() == Some("chat.type.admin")
            && args_of(t)
                .get(1)
                .map(flat)
                .is_some_and(|m| m.starts_with(key))
    })
}

/// VANILLA: `server/commands/TriggerCommand.java` (LEVEL_ALL): non-trigger
///   objective → `commands.trigger.failed.invalid`; `getScore` requires an
///   existing unlocked score (`scoreboard players enable`) else
///   `commands.trigger.failed.unprimed`, and LOCKS it on use; `simple` adds
///   1 (`commands.trigger.simple.success` [objective]), `set` →
///   `set.success` [objective, value], `add` → `add.success` [objective,
///   value]; all `sendSuccess(..., true)` → other operators get
///   `chat.type.admin`. `ScoreboardCommand` enable: already enabled →
///   `commands.scoreboard.players.enable.failed`, non-trigger →
///   `commands.scoreboard.players.enable.invalid`.
/// EXPECT: the sequence below ends with score 5 (set 7, add -2).
/// DETECTS: trigger usable without enable, no re-lock after use, operator
///   echo missing, enable on dummy objectives.
async fn trigger_flow(b: &Backend) {
    let o = b.join("TrigOp").await;
    let n = b.join("TrigUser").await;
    op(b, &o).await;
    expect_key(
        b,
        &o,
        "scoreboard objectives add trig trigger",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    expect_key(
        b,
        &o,
        "scoreboard objectives add dum dummy",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    exec_error(b, &n, "trigger trig", "commands.trigger.failed.unprimed").await;
    exec_error(b, &n, "trigger dum", "commands.trigger.failed.invalid").await;
    exec_error(
        b,
        &o,
        "scoreboard players enable TrigUser dum",
        "commands.scoreboard.players.enable.invalid",
    )
    .await;
    let enable = "scoreboard players enable TrigUser trig";
    expect_key(
        b,
        &o,
        enable,
        "commands.scoreboard.players.enable.success.single",
    )
    .await;
    exec_error(b, &o, enable, "commands.scoreboard.players.enable.failed").await;
    let om = o.mark();
    let t = expect_key(b, &n, "trigger trig", "commands.trigger.simple.success").await;
    assert!(
        flat(&args_of(&t)[0]).contains("trig"),
        "objective arg {:?}",
        t.0
    );
    wait_events(b, &o, om, 10, "operator echo of trigger", |ev| {
        admin_echo(ev, "commands.trigger.simple.success")
    })
    .await;
    exec_error(b, &n, "trigger trig", "commands.trigger.failed.unprimed").await;
    expect_key(
        b,
        &o,
        enable,
        "commands.scoreboard.players.enable.success.single",
    )
    .await;
    let t = expect_key(b, &n, "trigger trig set 7", "commands.trigger.set.success").await;
    assert_eq!(args_of(&t).get(1).and_then(int_arg), Some(7));
    exec_error(
        b,
        &n,
        "trigger trig add 1",
        "commands.trigger.failed.unprimed",
    )
    .await;
    expect_key(
        b,
        &o,
        enable,
        "commands.scoreboard.players.enable.success.single",
    )
    .await;
    let t = expect_key(b, &n, "trigger trig add -2", "commands.trigger.add.success").await;
    assert_eq!(args_of(&t).get(1).and_then(int_arg), Some(-2));
    assert_eq!(score(b, &o, "TrigUser", "trig").await, 5, "7 then -2");
    o.assert_healthy();
    n.assert_healthy();
}

/// VANILLA: `TellRawCommand`: per target
///   `ComponentArgument.getResolvedComponent(cx, "message", player)` =
///   `ResolutionContext` with source = the EXECUTOR and entity override =
///   the RECIPIENT: `SelectorContents.resolve` runs the selector from the
///   source (`@s` = executor) and joins display names (empty → empty
///   component); `ScoreContents.resolve` replaces the `*` holder with the
///   override entity; the result goes out as a non-overlay SystemChat; no
///   feedback to the executor. Empty target list →
///   `argument.entity.notfound.player`. `TitleCommand.showTitle` resolves
///   the same way into `ClientboundSetActionBarTextPacket` and replies
///   `commands.title.show.actionbar.single` [name].
/// EXPECT: peer sees "TellOp" for `@s`, "7" for `*`, "3" for `@s` score;
///   styled text keeps colour/bold; actionbar resolves `@s` to "TellOp".
/// DETECTS: selectors resolved against the recipient, unresolved
///   selector/score components on the wire, tellraw feedback spam.
async fn tellraw_resolution(b: &Backend) {
    let a = b.join("TellOp").await;
    let p = b.join("TellPeer").await;
    op(b, &a).await;
    expect_key(
        b,
        &a,
        "scoreboard objectives add r dummy",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "scoreboard players set TellPeer r 7",
        "commands.scoreboard.players.set.success.single",
    )
    .await;
    expect_key(
        b,
        &a,
        "scoreboard players set TellOp r 3",
        "commands.scoreboard.players.set.success.single",
    )
    .await;
    let mut bad = Vec::new();
    for (cmd, want) in [
        ("tellraw TellPeer {\"selector\":\"@s\"}", "TellOp"),
        (
            "tellraw TellPeer {\"score\":{\"name\":\"*\",\"objective\":\"r\"}}",
            "7",
        ),
        (
            "tellraw TellPeer {\"score\":{\"name\":\"@s\",\"objective\":\"r\"}}",
            "3",
        ),
        ("tellraw TellPeer {\"selector\":\"@e[tag=nobody]\"}", ""),
        ("tellraw TellPeer \"plain\"", "plain"),
    ] {
        let (am, pm) = (a.mark(), p.mark());
        a.send(out::chat_command(cmd));
        let ev = wait_events(b, &p, pm, 10, &format!("/{cmd} delivery"), |ev| {
            ev.iter().any(|e| matches!(e.pkt, Cb::SystemChat { .. }))
        })
        .await;
        idle(b, 3).await;
        let _ = ev;
        let ev = p.events_since(pm);
        let got: Vec<(String, bool)> = ev
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::SystemChat { text, overlay } => Some((flat(&text.0), *overlay)),
                _ => None,
            })
            .collect();
        if got != vec![(want.to_string(), false)] {
            bad.push(format!(
                "/{cmd}: peer got {got:?}, want [({want:?}, false)]"
            ));
        }
        if !msgs(&a.events_since(am)).is_empty() {
            bad.push(format!("/{cmd}: executor must get no feedback"));
        }
    }
    let pm = p.mark();
    a.send(out::chat_command(
        "tellraw @a {\"text\":\"hi\",\"color\":\"red\",\"bold\":true}",
    ));
    let ev = wait_events(b, &p, pm, 10, "styled tellraw", |ev| !msgs(ev).is_empty()).await;
    let t = &msgs(&ev)[0];
    if !(str_field(&t.0, "text") == Some("hi")
        && str_field(&t.0, "color") == Some("red")
        && bool_field(&t.0, "bold") == Some(true))
    {
        bad.push(format!("styled tellraw: {:?}", t.0));
    }
    idle(b, 3).await;
    exec_error(
        b,
        &a,
        "tellraw @a[tag=nobody] \"x\"",
        "argument.entity.notfound.player",
    )
    .await;
    let pm = p.mark();
    let t = expect_key(
        b,
        &a,
        "title TellPeer actionbar {\"selector\":\"@s\"}",
        "commands.title.show.actionbar.single",
    )
    .await;
    if fargs(&t) != ["TellPeer"] {
        bad.push(format!("actionbar feedback {:?}", fargs(&t)));
    }
    let ev = wait_events(b, &p, pm, 10, "actionbar packet", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::SetActionBarText { .. }))
    })
    .await;
    let bar = ev.iter().find_map(|e| match &e.pkt {
        Cb::SetActionBarText { text } => Some(flat(&text.0)),
        _ => None,
    });
    if bar.as_deref() != Some("TellOp") {
        bad.push(format!("actionbar text {bar:?}, want TellOp"));
    }
    assert!(
        bad.is_empty(),
        "tellraw/title deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
    p.assert_healthy();
}

dual! {
    execute_if_unless_conditions_and_counts => execute_conditions();
    execute_store_positioning_and_fork_feedback => execute_store_and_modifiers();
    gamerule_integer_bounds_bool_parse_and_not_set => gamerule_bounds();
    datapack_and_function_builtin_failures => datapack_function_failures();
    trigger_enable_lock_set_add_and_operator_echo => trigger_flow();
    tellraw_and_title_resolve_against_executor_and_recipient => tellraw_resolution();
}
