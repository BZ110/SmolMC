//! Scoreboard and team command keys not asserted elsewhere (Awaiting
//! validation). Objective and team names flatten to `chat.square_brackets[…]`
//! (`Objective.getFormattedDisplayName`, `PlayerTeam.getFormattedDisplayName`:
//! `ComponentUtils.wrapInSquareBrackets`).
use super::edge_cmds_support::*;
use super::edge_waudit_cmd_support::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// VANILLA: `server/commands/ScoreboardCommand.java`:
///   `listTrackedPlayers` → `players.list.empty` (no holders) or
///   `players.list.success` [count, holder names (`formatList`, map order)];
///   `getScore` without a score → `players.get.null` [objective NAME
///   string, holder]; `listTrackedPlayerScores` → `list.entity.empty`
///   [holder] or `list.entity.success` [holder, count] followed by one
///   `list.entity.entry` [objective, value] per score; add / remove /
///   operation use `ElementType.ANY` → `*.success.multiple` [value,
///   objective, count] / [objective, count]; display name / numberformat
///   set and clear → `display.name.set.success.multiple` [text, count,
///   objective], `display.name.clear.success.single|multiple`,
///   `display.numberFormat.set|clear.success.single|multiple`; trigger
///   `enable` on new (locked) scores → `enable.success.multiple`
///   [objective, count]; `reset <objective>` / `reset` →
///   `reset.specific.multiple` [objective, count], `reset.all.single`
///   [holder], `reset.all.multiple` [count]; `objectives modify`:
///   `displayname` → `modify.displayname` [name, new formatted name] (only
///   when changed), `displayautoupdate false` after true →
///   `displayAutoUpdate.disable` [name, formatted], `numberformat` without
///   a format → `objectiveFormat.clear` [name], `rendertype hearts` →
///   `modify.rendertype` [formatted].
/// EXPECT: the rows below in order on a fresh scoreboard.
/// DETECTS: missing list/get/display/reset variants, argument order slips.
async fn scoreboard_keys(b: &Backend) {
    let a = b.join("SbOp").await;
    let _p = b.join("SbPeer").await;
    op(b, &a).await;
    let o = "chat.square_brackets[o]";
    ok(
        b,
        &a,
        "scoreboard players list",
        "commands.scoreboard.players.list.empty",
        &[],
    )
    .await;
    ok_key(
        b,
        &a,
        "scoreboard objectives add o dummy",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    err(
        b,
        &a,
        "scoreboard players get @s o",
        "commands.scoreboard.players.get.null",
        &["o", "SbOp"],
    )
    .await;
    ok(
        b,
        &a,
        "scoreboard players list @s",
        "commands.scoreboard.players.list.entity.empty",
        &["SbOp"],
    )
    .await;
    ok_key(
        b,
        &a,
        "scoreboard players set @a o 5",
        "commands.scoreboard.players.set.success.multiple",
    )
    .await;
    let t = ok_key(
        b,
        &a,
        "scoreboard players list",
        "commands.scoreboard.players.list.success",
    )
    .await;
    let args = fargs(&t);
    assert!(
        args.len() == 2
            && args[0] == "2"
            && (args[1] == "SbOp, SbPeer" || args[1] == "SbPeer, SbOp"),
        "players.list.success args {args:?}"
    );
    let ev = run_key(
        b,
        &a,
        "scoreboard players list @s",
        "commands.scoreboard.players.list.entity.entry",
    )
    .await;
    let lines: Vec<(Option<String>, Vec<String>)> =
        msgs(&ev).iter().map(|m| (key_of(m), fargs(m))).collect();
    assert_eq!(
        lines,
        vec![
            (
                Some("commands.scoreboard.players.list.entity.success".to_string()),
                vec!["SbOp".to_string(), "1".to_string()]
            ),
            (
                Some("commands.scoreboard.players.list.entity.entry".to_string()),
                vec![o.to_string(), "5".to_string()]
            ),
        ]
    );
    for (cmd, key, args) in [
        (
            "scoreboard players add @a o 2",
            "commands.scoreboard.players.add.success.multiple",
            vec!["2", o, "2"],
        ),
        (
            "scoreboard players remove @a o 1",
            "commands.scoreboard.players.remove.success.multiple",
            vec!["1", o, "2"],
        ),
        (
            "scoreboard players operation @a o += @s o",
            "commands.scoreboard.players.operation.success.multiple",
            vec![o, "2"],
        ),
        (
            "scoreboard players display name @a o \"N\"",
            "commands.scoreboard.players.display.name.set.success.multiple",
            vec!["N", "2", o],
        ),
        (
            "scoreboard players display name @s o",
            "commands.scoreboard.players.display.name.clear.success.single",
            vec!["SbOp", o],
        ),
        (
            "scoreboard players display name @a o",
            "commands.scoreboard.players.display.name.clear.success.multiple",
            vec!["2", o],
        ),
        (
            "scoreboard players display numberformat @s o blank",
            "commands.scoreboard.players.display.numberFormat.set.success.single",
            vec!["SbOp", o],
        ),
        (
            "scoreboard players display numberformat @a o blank",
            "commands.scoreboard.players.display.numberFormat.set.success.multiple",
            vec!["2", o],
        ),
        (
            "scoreboard players display numberformat @s o",
            "commands.scoreboard.players.display.numberFormat.clear.success.single",
            vec!["SbOp", o],
        ),
        (
            "scoreboard players display numberformat @a o",
            "commands.scoreboard.players.display.numberFormat.clear.success.multiple",
            vec!["2", o],
        ),
    ] {
        ok(b, &a, cmd, key, &args).await;
    }
    ok_key(
        b,
        &a,
        "scoreboard objectives add t trigger",
        "commands.scoreboard.objectives.add.success",
    )
    .await;
    ok(
        b,
        &a,
        "scoreboard players enable @a t",
        "commands.scoreboard.players.enable.success.multiple",
        &["chat.square_brackets[t]", "2"],
    )
    .await;
    let x = "chat.square_brackets[X]";
    ok(
        b,
        &a,
        "scoreboard objectives modify o displayname \"X\"",
        "commands.scoreboard.objectives.modify.displayname",
        &["o", x],
    )
    .await;
    ok_key(
        b,
        &a,
        "scoreboard objectives modify o displayautoupdate true",
        "commands.scoreboard.objectives.modify.displayAutoUpdate.enable",
    )
    .await;
    ok(
        b,
        &a,
        "scoreboard objectives modify o displayautoupdate false",
        "commands.scoreboard.objectives.modify.displayAutoUpdate.disable",
        &["o", x],
    )
    .await;
    ok(
        b,
        &a,
        "scoreboard objectives modify o numberformat",
        "commands.scoreboard.objectives.modify.objectiveFormat.clear",
        &["o"],
    )
    .await;
    ok(
        b,
        &a,
        "scoreboard objectives modify o rendertype hearts",
        "commands.scoreboard.objectives.modify.rendertype",
        &[x],
    )
    .await;
    ok(
        b,
        &a,
        "scoreboard players reset @a o",
        "commands.scoreboard.players.reset.specific.multiple",
        &[x, "2"],
    )
    .await;
    ok(
        b,
        &a,
        "scoreboard players reset @s",
        "commands.scoreboard.players.reset.all.single",
        &["SbOp"],
    )
    .await;
    ok(
        b,
        &a,
        "scoreboard players reset @a",
        "commands.scoreboard.players.reset.all.multiple",
        &["2"],
    )
    .await;
    a.assert_healthy();
}

/// VANILLA: `server/commands/TeamCommand.java`: `joinTeam` counts holders
///   added → `join.success.multiple` [count, team]; a new `PlayerTeam` has
///   friendly fire and see-friendly-invisibles enabled and ALWAYS name tag,
///   death message and collision rules, so setting those defaults throws
///   `friendlyfire.alreadyEnabled`, `seeFriendlyInvisibles.alreadyEnabled`,
///   `nametagVisibility.unchanged`, `deathMessageVisibility.unchanged`,
///   `collisionRule.unchanged`; `seeFriendlyInvisibles false` →
///   `seeFriendlyInvisibles.disabled` [team], repeated →
///   `alreadyDisabled`; `friendlyFire false` twice → `alreadyDisabled`;
///   `seeFriendlyInvisibles true` → `seeFriendlyInvisibles.enabled` [team].
/// EXPECT: rows below.
/// DETECTS: unchanged options reported as success, missing enabled/disabled
///   keys.
async fn team_keys(b: &Backend) {
    let a = b.join("TeamOp").await;
    let _p = b.join("TeamPeer").await;
    op(b, &a).await;
    let t = "chat.square_brackets[t]";
    ok_key(b, &a, "team add t", "commands.team.add.success").await;
    ok(
        b,
        &a,
        "team join t @a",
        "commands.team.join.success.multiple",
        &["2", t],
    )
    .await;
    for (cmd, key) in [
        (
            "team modify t friendlyFire true",
            "commands.team.option.friendlyfire.alreadyEnabled",
        ),
        (
            "team modify t seeFriendlyInvisibles true",
            "commands.team.option.seeFriendlyInvisibles.alreadyEnabled",
        ),
        (
            "team modify t nametagVisibility always",
            "commands.team.option.nametagVisibility.unchanged",
        ),
        (
            "team modify t deathMessageVisibility always",
            "commands.team.option.deathMessageVisibility.unchanged",
        ),
        (
            "team modify t collisionRule always",
            "commands.team.option.collisionRule.unchanged",
        ),
    ] {
        err(b, &a, cmd, key, &[]).await;
    }
    ok(
        b,
        &a,
        "team modify t seeFriendlyInvisibles false",
        "commands.team.option.seeFriendlyInvisibles.disabled",
        &[t],
    )
    .await;
    err(
        b,
        &a,
        "team modify t seeFriendlyInvisibles false",
        "commands.team.option.seeFriendlyInvisibles.alreadyDisabled",
        &[],
    )
    .await;
    ok_key(
        b,
        &a,
        "team modify t friendlyFire false",
        "commands.team.option.friendlyfire.disabled",
    )
    .await;
    err(
        b,
        &a,
        "team modify t friendlyFire false",
        "commands.team.option.friendlyfire.alreadyDisabled",
        &[],
    )
    .await;
    ok(
        b,
        &a,
        "team modify t seeFriendlyInvisibles true",
        "commands.team.option.seeFriendlyInvisibles.enabled",
        &[t],
    )
    .await;
    a.assert_healthy();
}

dual! {
    scoreboard_list_get_display_reset_modify_keys => scoreboard_keys();
    team_join_multiple_and_unchanged_option_keys => team_keys();
}
