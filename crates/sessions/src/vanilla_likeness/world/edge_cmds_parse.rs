//! Command dispatch error paths, parser edge cases and level-0 commands
//! (Awaiting validation).
//!
//! VANILLA: `commands/Commands.java` `performCommand`, `finishParsing`,
//! `getParseException`; `commands/BrigadierExceptions.java`;
//! `commands/CommandSourceStack.java` `sendFailure`, `handleError`.
//!
//! TRAP (Commands.finishParsing vs CommandSourceStack.handleError): parse
//! errors produce TWO red messages (the error, then a GRAY context line
//! wrapped in a red `sendFailure` wrapper); execution errors thrown from a
//! command body produce exactly ONE message and no context.
//!
//! Brigadier itself (`com.mojang.brigadier`) is not in `unz/`. Where a
//! cursor position depends on brigadier's reader handling, the WHY says so
//! and the stock witness is the evidence.
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::backend::Backend;

// ---------------------------------------------------------------------------
// Level-0 parse errors (no operator needed)
// ---------------------------------------------------------------------------

/// VANILLA: `Commands.getParseException`: when the reader can still read,
///   one recorded exception wins; otherwise an empty context range yields
///   `dispatcherUnknownCommand` (`command.unknown.command`) and a non-empty
///   one `dispatcherUnknownArgument` (`command.unknown.argument`).
///   `finishParsing` then also sends the context line built from
///   `exception.getCursor()`. An empty command string has nothing to parse;
///   `ContextChain.tryFlatten` fails and `orElseThrow` raises
///   `command.unknown.command` with the reader at 0.
/// EXPECT: per row, exactly the error key, then the context line; cursor:
///   unknown first word → 0 (no node consumed input), `list foo` → 5,
///   `list ` (trailing space) → 4, `random roll 5x` → 13 (brigadier
///   `dispatcherExpectedArgumentSeparator` at the first non-space after the
///   int range; `MinMaxBounds.readNumber` stops at `x`).
/// WHY: the error/context structure, ellipsis rule and colours are from
///   `finishParsing`; cursor positions for unknown argument / separator are
///   brigadier reader positions (not in unz), confirmed by the stock witness.
/// DETECTS: one-message parse errors, missing context, wrong key choice
///   between unknown command / unknown argument / expected separator,
///   wrong ellipsis, missing suggest_command click event.
async fn dispatcher_errors(b: &Backend) {
    let a = b.join("ParseZero").await;
    idle(b, 3).await;
    let rows: &[(&str, &str, usize)] = &[
        ("nosuchcommand", "command.unknown.command", 0),
        (
            "thisisalongerunknowncommand x",
            "command.unknown.command",
            0,
        ),
        ("", "command.unknown.command", 0),
        ("list foo", "command.unknown.argument", 5),
        ("list ", "command.unknown.argument", 4),
        ("random roll 5x", "command.expected.separator", 13),
    ];
    for &(cmd, key, cursor) in rows {
        let (_, got) = parse_error(b, &a, cmd, key).await;
        assert_eq!(got, cursor, "/{cmd}: context cursor");
    }
    a.assert_healthy();
}

/// VANILLA: `server/commands/RandomCommand.java` `randomSample`: span =
///   (long) max - min with missing bounds as Integer.MIN/MAX; span == 0 →
///   `commands.random.error.range_too_small`, span >= 2147483647 →
///   `range_too_large` (execution errors). `RangeArgument.intRange` →
///   `MinMaxBounds.Ints.fromReader`: swapped → `argument.range.swapped`,
///   neither bound → `argument.range.empty`, unparsable number →
///   `parsing.int.invalid` (BrigadierExceptions, arg = the text). `reset`
///   and the `sequence` argument require GAMEMASTERS: brigadier skips nodes
///   that `canUse` rejects, leaving unparsed input → `command.unknown.argument`.
/// EXPECT: each row's exact key and kind (parse = 2 messages, exec = 1);
///   successes report `commands.random.sample.success` [v] with v inside the
///   inclusive range, only to the caller.
/// DETECTS: off-by-one span limits, unbounded ranges treated as 0, parse vs
///   execution error confusion, permission-gated children reachable by
///   non-operators.
async fn random_bounds(b: &Backend) {
    let a = b.join("Roller").await;
    let peer = b.join("RollPeer").await;
    idle(b, 3).await;
    let exec_rows = [
        ("random value 5", "commands.random.error.range_too_small"),
        ("random value 5..5", "commands.random.error.range_too_small"),
        (
            "random value 0..2147483647",
            "commands.random.error.range_too_large",
        ),
        ("random value 0..", "commands.random.error.range_too_large"),
        (
            "random value -2147483648..-1",
            "commands.random.error.range_too_large",
        ),
    ];
    for (cmd, key) in exec_rows {
        exec_error(b, &a, cmd, key).await;
    }
    let parse_rows = [
        ("random value 7..3", "argument.range.swapped"),
        ("random value ..", "argument.range.empty"),
        ("random value 1.5..3", "parsing.int.invalid"),
        ("random value 2147483648", "parsing.int.invalid"),
        ("random reset *", "command.unknown.argument"),
        (
            "random value 1..5 minecraft:seq",
            "command.unknown.argument",
        ),
    ];
    for (cmd, key) in parse_rows {
        let (err, _) = parse_error(b, &a, cmd, key).await;
        if key == "parsing.int.invalid" {
            let want = if cmd.contains("1.5") {
                "1.5"
            } else {
                "2147483648"
            };
            assert_eq!(
                args_of(&err).iter().map(flat).collect::<Vec<_>>(),
                vec![want.to_string()],
                "/{cmd}: parsing.int.invalid argument"
            );
        }
    }
    let ok_rows: [(&str, i64, i64); 4] = [
        ("random value 1..2147483647", 1, 2147483647),
        ("random value 1..", 1, 2147483647),
        ("random value 5..6", 5, 6),
        ("random value ..-2147483647", -2147483648, -2147483647),
    ];
    for (cmd, lo, hi) in ok_rows {
        let pm = peer.mark();
        let t = expect_key(b, &a, cmd, "commands.random.sample.success").await;
        let v = args_of(&t).first().and_then(int_arg);
        assert!(
            v.is_some_and(|v| (lo..=hi).contains(&v)),
            "/{cmd}: sample {v:?} outside [{lo}, {hi}]: {:?}",
            t.0
        );
        assert!(
            msgs(&peer.events_since(pm)).is_empty(),
            "/{cmd}: sendSuccess(broadcast=false) must not reach another player"
        );
    }
    a.assert_healthy();
    peer.assert_healthy();
}

/// VANILLA: `RandomCommand.randomSample` with `announce` (roll):
///   `PlayerList.broadcastSystemMessage(translatable("commands.random.roll",
///   source.getDisplayName(), value, min, max), false)` to every player.
/// EXPECT: roller and peer each receive one `commands.random.roll` system
///   message with args [Roller display name, v, 1, 6], 1 <= v <= 6, same v.
/// DETECTS: roll delivered only to the caller, missing bounds in the
///   message, different values per recipient.
async fn random_roll_broadcast(b: &Backend) {
    let a = b.join("Roller").await;
    let peer = b.join("RollPeer").await;
    idle(b, 3).await;
    let pm = peer.mark();
    let t = expect_key(b, &a, "random roll 1..6", "commands.random.roll").await;
    let ev = wait_events(b, &peer, pm, 10, "peer receives the roll", |ev| {
        msgs(ev)
            .iter()
            .any(|t| key_of(t).as_deref() == Some("commands.random.roll"))
    })
    .await;
    let pt: Vec<_> = msgs(&ev);
    assert_eq!(pt.len(), 1, "peer: exactly one message:\n{}", show(&pt));
    for (who, t) in [("Roller", &t), ("RollPeer", &pt[0])] {
        let args = args_of(t);
        assert_eq!(args.len(), 4, "{who}: roll arity {:?}", t.0);
        assert_eq!(flat(&args[0]), "Roller", "{who}: roller display name");
        let v = int_arg(&args[1]).unwrap_or(-1);
        assert!((1..=6).contains(&v), "{who}: value {v}");
        assert_eq!(
            (int_arg(&args[2]), int_arg(&args[3])),
            (Some(1), Some(6)),
            "{who}: bounds"
        );
    }
    assert_eq!(
        args_of(&t)[1],
        args_of(&pt[0])[1],
        "same rolled value for every recipient"
    );
    a.assert_healthy();
    peer.assert_healthy();
}

/// VANILLA: `EntitySelectorParser.parse`: `@` without
///   `Permissions.COMMANDS_ENTITY_SELECTORS` (level >= GAMEMASTERS,
///   `LevelBasedPermissionSet.hasPermission`) → `argument.entity.selector.not_allowed`;
///   `parseNameOrUUID`: a UUID string sets includesEntities, a non-UUID
///   name longer than 16 → `argument.entity.invalid`. `EntityArgument.parse`
///   for players-only with includesEntities and not `@s` →
///   `reader.setCursor(0)` + `argument.player.entities`. `MsgCommand` →
///   `EntityArgument.getPlayers` → empty → `argument.entity.notfound.player`
///   (execution error).
/// EXPECT: per row the exact key and kind; the player.entities row's
///   context cursor is 0, so the whole command line is red.
/// DETECTS: selectors usable by non-operators, missing 16-char name limit,
///   UUID targets accepted for player-only arguments, not-found reported as
///   a parse error.
async fn nonop_target_errors(b: &Backend) {
    let a = b.join("TargetZero").await;
    idle(b, 3).await;
    for cmd in ["msg @a hi", "msg @s hi", "msg @p[limit=1] hi"] {
        parse_error(b, &a, cmd, "argument.entity.selector.not_allowed").await;
    }
    parse_error(b, &a, "msg ABCDEFGHIJKLMNOPQ hi", "argument.entity.invalid").await;
    let (_, cur) = parse_error(
        b,
        &a,
        "msg 00000000-0000-0000-0000-000000000001 hi",
        "argument.player.entities",
    )
    .await;
    assert_eq!(cur, 0, "EntityArgument.parse resets the reader to 0");
    for cmd in ["msg ABCDEFGHIJKLMNOP hi", "msg Nobody hi"] {
        exec_error(b, &a, cmd, "argument.entity.notfound.player").await;
    }
    a.assert_healthy();
}

/// VANILLA: `HelpCommand`: `help` sends one literal `"/" + usage` per root
///   node in `dispatcher.getSmartUsage(root, source)` (only nodes the source
///   can use); `help <command>` with no parsed nodes → `commands.help.failed`
///   (execution error); `help list` → one line `"/list " + usage`.
/// EXPECT: a non-operator's `/help` lists exactly the level-0 roots, one
///   message each; `/help gamemode` fails; `/help list` → one line starting
///   `/list ` that names `uuids`.
/// LIMITS: usage text formatting is brigadier `getSmartUsage` (not in unz).
/// DETECTS: help leaking operator commands, usage format drift.
async fn nonop_help(b: &Backend) {
    let a = b.join("HelpZero").await;
    idle(b, 3).await;
    let mark = a.mark();
    a.send(crate::vanilla_likeness::harness::packets::out::chat_command("help"));
    let ev = wait_events(b, &a, mark, 10, "help lines", |ev| {
        msgs(ev).len() >= LEVEL0_ROOTS.len()
    })
    .await;
    idle(b, 3).await;
    let _ = ev;
    let lines: Vec<String> = msgs(&a.events_since(mark))
        .iter()
        .map(|t| flat(&t.0))
        .collect();
    let mut firsts: Vec<String> = lines
        .iter()
        .map(|l| {
            assert!(l.starts_with('/'), "help line must start with `/`: {l:?}");
            l[1..].split(' ').next().unwrap().to_string()
        })
        .collect();
    firsts.sort();
    assert_eq!(
        firsts, LEVEL0_ROOTS,
        "help lines (one per usable root): {lines:?}"
    );
    exec_error(b, &a, "help gamemode", "commands.help.failed").await;
    let mark = a.mark();
    a.send(crate::vanilla_likeness::harness::packets::out::chat_command("help list"));
    wait_events(b, &a, mark, 10, "help list", |ev| !msgs(ev).is_empty()).await;
    idle(b, 3).await;
    let lines: Vec<String> = msgs(&a.events_since(mark))
        .iter()
        .map(|t| flat(&t.0))
        .collect();
    // HelpCommand builds "/" + "list" + " " + usage; the usage string itself
    // comes from brigadier's getSmartUsage (not in unz; stock shows
    // `[uuids]` for an optional child), so only its prefix and the child
    // literal are asserted.
    assert!(
        lines.len() == 1 && lines[0].starts_with("/list ") && lines[0].contains("uuids"),
        "help list: one line `/list <usage mentioning uuids>`: {lines:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `ObjectiveArgument.getObjective` → `arguments.objective.notFound`
///   (thrown while executing `TriggerCommand`, so one message).
/// EXPECT: non-op `/trigger nope` → one red `arguments.objective.notFound` ["nope"].
/// DETECTS: trigger unavailable to non-operators, wrong error kind.
async fn nonop_trigger_unknown(b: &Backend) {
    let a = b.join("TrigZero").await;
    idle(b, 3).await;
    let t = exec_error(b, &a, "trigger nope", "arguments.objective.notFound").await;
    assert_eq!(
        args_of(&t).iter().map(flat).collect::<Vec<_>>(),
        vec!["nope"]
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Operator parse errors: coordinates
// ---------------------------------------------------------------------------

/// VANILLA: `commands/arguments/coordinates/WorldCoordinate.java`
///   `parseInt`/`parseDouble`: a `^` where a world coordinate is expected →
///   `argument.pos.mixed` at that character; `LocalCoordinates.readDouble`:
///   a non-`^` → `setCursor(start)` + `argument.pos.mixed`;
///   `WorldCoordinates.parseInt` / `LocalCoordinates.parse`: fewer than
///   three parts → `setCursor(start)` + `argument.pos3d.incomplete`;
///   `RotationArgument.parse`: one part → `argument.rotation.incomplete` at
///   start, `^` → mixed; `ColumnPosArgument` one part →
///   `argument.pos2d.incomplete`. `BlockPosArgument.getSpawnablePos` →
///   `argument.pos.outofbounds` when |x|,|z| >= 30000000 or y outside
///   [-20000000, 20000000) (`Level.isInSpawnableBounds`, execution error).
/// EXPECT: keys, kinds and cursors per row (cursor = index into the full
///   command string; argument start for setCursor(start) rows).
/// DETECTS: mixing `~`/`^` accepted, partial coordinates accepted,
///   non-integer block coordinates accepted, wrong spawnable bounds.
async fn coordinate_errors(b: &Backend) {
    let a = b.join("CoordOp").await;
    op(b, &a).await;
    let rows: &[(&str, &str, Option<usize>)] = &[
        ("setworldspawn 1 2", "argument.pos3d.incomplete", Some(14)),
        ("setworldspawn ~ ^ ~", "argument.pos.mixed", Some(16)),
        ("setworldspawn ^ ~ ^", "argument.pos.mixed", Some(14)),
        ("setworldspawn ^ ^", "argument.pos3d.incomplete", Some(14)),
        ("setworldspawn 1.5 64 0", "parsing.int.invalid", None),
        (
            "setworldspawn 0 64 0 90",
            "argument.rotation.incomplete",
            Some(21),
        ),
        ("setworldspawn 0 64 0 ^ 0", "argument.pos.mixed", Some(21)),
        (
            "execute positioned ~ ^ ~ run say x",
            "argument.pos.mixed",
            Some(21),
        ),
        ("forceload add 1", "argument.pos2d.incomplete", Some(14)),
    ];
    for &(cmd, key, cursor) in rows {
        let (_, got) = parse_error(b, &a, cmd, key).await;
        if let Some(c) = cursor {
            assert_eq!(got, c, "/{cmd}: cursor");
        }
    }
    for cmd in [
        "setworldspawn 30000000 64 0",
        "setworldspawn 0 64 -30000001",
        "setworldspawn 0 20000000 0",
        "setworldspawn 0 -20000001 0",
    ] {
        exec_error(b, &a, cmd, "argument.pos.outofbounds").await;
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Operator parse errors: selectors
// ---------------------------------------------------------------------------

/// VANILLA: `commands/arguments/selector/EntitySelectorParser.java`
///   `parseSelector` (unknown type → `argument.entity.selector.unknown`
///   ["@x"], nothing after `@` → `selector.missing`), `parseOptions`
///   (missing `=` → `options.valueless` [key], end of input →
///   `options.unterminated`); `options/EntitySelectorOptions.java` `get`
///   (unknown → `options.unknown` [key], `canUse` false →
///   `options.inapplicable` [key]) and the modifiers: limit < 1 →
///   `limit.toosmall`, sort name → `sort.irreversible` [name], negative
///   distance → `distance.negative`, negative level → `level.negative`,
///   unknown game mode → `mode.invalid` [name], unknown type →
///   `type.invalid` [id], `InvertableSetOptionState` (second positive or a
///   positive after a negative → inapplicable). `limit`/`sort` are not
///   usable with `@s` (`!isCurrentEntity()`). `EntityArgument.parse`:
///   single + maxResults > 1 → `argument.entity.toomany` /
///   `argument.player.toomany`; players-only + includesEntities (not @s) →
///   `argument.player.entities`; `type=player` (not inverted) clears
///   includesEntities.
/// EXPECT: per row the key and its argument list; `give @e[type=player]`
///   succeeds (`commands.give.success.single`).
/// DETECTS: silently ignored bad options, duplicate options accepted,
///   option allowed on @s, wrong error text arguments, entity selectors
///   accepted for player-only arguments.
async fn selector_option_errors(b: &Backend) {
    let a = b.join("SelErrOp").await;
    op(b, &a).await;
    let rows: &[(&str, &str, &[&str])] = &[
        ("kill @x", "argument.entity.selector.unknown", &["@x"]),
        ("kill @", "argument.entity.selector.missing", &[]),
        ("kill @e[", "argument.entity.options.unterminated", &[]),
        (
            "kill @e[limit=1",
            "argument.entity.options.unterminated",
            &[],
        ),
        (
            "kill @e[foo=1]",
            "argument.entity.options.unknown",
            &["foo"],
        ),
        (
            "kill @e[limit]",
            "argument.entity.options.valueless",
            &["limit"],
        ),
        (
            "kill @e[limit=0]",
            "argument.entity.options.limit.toosmall",
            &[],
        ),
        (
            "kill @e[limit=1,limit=2]",
            "argument.entity.options.inapplicable",
            &["limit"],
        ),
        (
            "kill @s[limit=1]",
            "argument.entity.options.inapplicable",
            &["limit"],
        ),
        (
            "kill @s[sort=nearest]",
            "argument.entity.options.inapplicable",
            &["sort"],
        ),
        (
            "kill @e[sort=sideways]",
            "argument.entity.options.sort.irreversible",
            &["sideways"],
        ),
        (
            "kill @e[distance=-1]",
            "argument.entity.options.distance.negative",
            &[],
        ),
        (
            "kill @e[distance=..-0.5]",
            "argument.entity.options.distance.negative",
            &[],
        ),
        (
            "kill @e[distance=1,distance=2]",
            "argument.entity.options.inapplicable",
            &["distance"],
        ),
        (
            "kill @e[level=-1]",
            "argument.entity.options.level.negative",
            &[],
        ),
        (
            "kill @e[gamemode=hardcore]",
            "argument.entity.options.mode.invalid",
            &["hardcore"],
        ),
        (
            "kill @e[gamemode=creative,gamemode=survival]",
            "argument.entity.options.inapplicable",
            &["gamemode"],
        ),
        (
            "kill @e[type=minecraft:not_a_mob]",
            "argument.entity.options.type.invalid",
            &["minecraft:not_a_mob"],
        ),
        (
            "kill @e[type=cow,type=pig]",
            "argument.entity.options.inapplicable",
            &["type"],
        ),
        (
            "kill @e[type=!cow,type=pig]",
            "argument.entity.options.inapplicable",
            &["type"],
        ),
        (
            "kill @e[name=a,name=b]",
            "argument.entity.options.inapplicable",
            &["name"],
        ),
        (
            "kill @e[name=!a,name=b]",
            "argument.entity.options.inapplicable",
            &["name"],
        ),
        ("kill ABCDEFGHIJKLMNOPQ", "argument.entity.invalid", &[]),
        ("spectate @e", "argument.entity.toomany", &[]),
        ("spectate @s @a", "argument.player.toomany", &[]),
        ("give @e minecraft:stone", "argument.player.entities", &[]),
        (
            "give @e[type=!cow] minecraft:stone",
            "argument.player.entities",
            &[],
        ),
    ];
    let mut bad = Vec::new();
    for &(cmd, key, want) in rows {
        let (err, _) = parse_error(b, &a, cmd, key).await;
        let got: Vec<String> = args_of(&err).iter().map(flat).collect();
        if got != want {
            bad.push(format!("/{cmd}: {key} args {got:?}, want {want:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "selector error arguments:\n  {}",
        bad.join("\n  ")
    );
    expect_key(
        b,
        &a,
        "give @e[type=player] minecraft:stone",
        "commands.give.success.single",
    )
    .await;
    a.assert_healthy();
}

dual! {
    dispatcher_unknown_command_argument_separator_contexts => dispatcher_errors();
    random_command_span_limits_and_parse_errors => random_bounds();
    random_roll_broadcasts_to_every_player => random_roll_broadcast();
    nonop_selector_name_uuid_and_notfound_errors => nonop_target_errors();
    nonop_help_lists_exactly_level0_commands => nonop_help();
    nonop_trigger_unknown_objective_is_execution_error => nonop_trigger_unknown();
    coordinate_mixing_incomplete_and_bounds_errors => coordinate_errors();
    selector_option_errors_and_entity_argument_limits => selector_option_errors();
}
