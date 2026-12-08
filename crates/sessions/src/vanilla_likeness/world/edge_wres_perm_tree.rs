//! Command trees and command execution gates at operator levels 1, 2 and 3
//! (closes the audit's "permission gates at levels 1, 2, 3 for every
//! command" row and the wave-1 "edge_cmds levels 1-3 trees" leftover).
//! Levels 0 and 4 are asserted in detail by `edge_cmds_tree`; this module
//! uses them only as references. Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/players/ServerOpListEntry.java`: an `ops.json` entry's `level`
//!   → `PermissionLevel.byId` → `LevelBasedPermissionSet.forLevel`.
//!   `MinecraftServer.getProfilePermissions` (1965-1973) returns it for an
//!   operator and `LevelBasedPermissionSet.ALL` otherwise.
//! - `server/players/PlayerList.java` `sendPlayerPermissionLevel`: EntityEvent
//!   `24 + level` then `Commands.sendCommands`.
//! - `commands/Commands.java` `sendCommands` / `fillUsableCommands`
//!   (445-477): every dispatcher child is copied iff `child.canUse(source)`;
//!   `COMMAND_NODE_INSPECTOR.isRestricted` tests the requirement against
//!   `noPermissionSource`, so FLAG_RESTRICTED does not depend on the
//!   receiving player's level.
//! - Requirements (`requires(Commands.hasPermission(...))` per class in
//!   `server/commands/**`, `gametest/framework/TestCommand.java:348`): see
//!   `edge_wres_perm_support::{ADMIN_ROOTS, OWNER_ONLY_ROOTS}`; every other
//!   operator root is GAMEMASTERS (including `seed` and `version`, whose
//!   `checkPermissions` is `commandSelection != INTEGRATED`);
//!   `LEVEL_MODERATORS` is used by no command.
//! - `server/permissions/LevelBasedPermissionSet.java` `hasPermission`:
//!   `COMMANDS_ENTITY_SELECTORS` needs GAMEMASTERS;
//!   `commands/arguments/selector/EntitySelectorParser.java` rejects `@`
//!   without it (`argument.entity.selector.not_allowed`).
use super::edge_cmds_support::{
    LEVEL0_ROOTS, OWNER_ROOTS, exec_error, expect_key, idle, is_failure, parse_error,
};
use super::edge_wres_perm_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::stock::StockOptions;
use std::collections::BTreeSet;

fn tree_options() -> StockOptions {
    StockOptions::default()
        .op("TreeOp0", 0)
        .op("TreeL1", 1)
        .op("TreeL2", 2)
        .op("TreeL3", 3)
        .op("TreeL4", 4)
}

/// VANILLA: module docs.
/// EXPECT: join permission events 24 (no entry), 24 (`ops.json` level 0),
///   25, 26, 27, 28, each followed by Commands. Root literals (`jfr`
///   ignored): level 1 = level 0 = `LEVEL0_ROOTS`; level 2 = every
///   GAMEMASTERS root plus the level-0 roots; level 3 = level 2 plus the 13
///   ADMINS roots; level 4 = `OWNER_ROOTS`. Whole trees, as node sets
///   (path, flags, argument type and properties, suggestion id, redirect
///   target): level 1 and the level-0 operator entry equal the plain level-0
///   tree; level 3 equals the level-4 tree without the OWNERS roots and
///   without `datapack create`; level 2 equals the level-4 tree without the
///   ADMINS and OWNERS roots and without `datapack create`. Sub-node gates:
///   `random reset` and `random value range sequence` present from level 2
///   (restricted flag set at every level); `datapack create` only at level 4;
///   `debug function` from level 3 (`debug` itself is ADMINS).
/// WHY: restricted flags are computed against `noPermissionSource`, so the
///   pruned level-4 tree is byte-for-byte the same node set.
/// DETECTS: level 1 treated as gamemaster (or as level 0 minus something),
///   admin/owner commands leaking to level 2/3, sub-node requirements not
///   filtered, restricted flags computed from the receiver's level, an
///   `ops.json` level-0 entry treated as a full operator.
async fn trees_per_level(b: &Backend) {
    let p0 = join_at(b, "TreePlain", 0).await;
    let o0 = join_at(b, "TreeOp0", 0).await;
    let l1 = join_at(b, "TreeL1", 1).await;
    let l2 = join_at(b, "TreeL2", 2).await;
    let l3 = join_at(b, "TreeL3", 3).await;
    let l4 = join_at(b, "TreeL4", 4).await;
    idle(b, 3).await;
    let trees = [
        ("TreePlain", 0u8, tree_of("TreePlain", &p0)),
        ("TreeOp0", 0, tree_of("TreeOp0", &o0)),
        ("TreeL1", 1, tree_of("TreeL1", &l1)),
        ("TreeL2", 2, tree_of("TreeL2", &l2)),
        ("TreeL3", 3, tree_of("TreeL3", &l3)),
        ("TreeL4", 4, tree_of("TreeL4", &l4)),
    ];
    let mut problems = Vec::new();
    for (who, level, t) in &trees {
        let mut roots = t.root_literals();
        roots.remove("jfr");
        let want = roots_at(*level);
        if roots != want {
            problems.push(format!(
                "{who} (level {level}) roots: missing {:?}, unexpected {:?}",
                want.difference(&roots).collect::<Vec<_>>(),
                roots.difference(&want).collect::<Vec<_>>()
            ));
        }
    }
    let level0: BTreeSet<String> = LEVEL0_ROOTS.iter().map(|s| s.to_string()).collect();
    assert_eq!(roots_at(0), level0);
    let c0 = canon(&trees[0].2, &[]);
    for i in [1, 2] {
        let c = canon(&trees[i].2, &[]);
        if c != c0 {
            problems.push(format!(
                "{} tree != plain level-0 tree:\n{}",
                trees[i].0,
                canon_diff(&c, &c0)
            ));
        }
    }
    let l4t = &trees[5].2;
    let owners: Vec<&[&str]> = OWNER_ONLY_ROOTS
        .iter()
        .map(std::slice::from_ref)
        .chain([&["jfr"][..], DATAPACK_CREATE])
        .collect();
    let mut owners_admins = owners.clone();
    owners_admins.extend(ADMIN_ROOTS.iter().map(std::slice::from_ref));
    let want3 = canon(l4t, &owners);
    let got3 = canon(&trees[4].2, &[&["jfr"]]);
    if got3 != want3 {
        problems.push(format!(
            "level-3 tree != level-4 tree minus OWNERS roots and datapack create:\n{}",
            canon_diff(&got3, &want3)
        ));
    }
    let want2 = canon(l4t, &owners_admins);
    let got2 = canon(&trees[3].2, &[&["jfr"]]);
    if got2 != want2 {
        problems.push(format!(
            "level-2 tree != level-4 tree minus ADMINS/OWNERS roots and datapack create:\n{}",
            canon_diff(&got2, &want2)
        ));
    }
    let sub: [(&[&str], [bool; 5]); 4] = [
        (&["random", "reset"], [false, false, true, true, true]),
        (
            &["random", "value", "range", "sequence"],
            [false, false, true, true, true],
        ),
        (DATAPACK_CREATE, [false, false, false, false, true]),
        (&["debug", "function"], [false, false, false, true, true]),
    ];
    for (path, present) in sub {
        for (i, idx) in [0usize, 2, 3, 4, 5].iter().enumerate() {
            let (who, level, t) = &trees[*idx];
            let node = t.path(path);
            if node.is_some() != present[i] {
                problems.push(format!(
                    "{who} (level {level}): `{}` present = {} (want {})",
                    path.join(" "),
                    node.is_some(),
                    present[i]
                ));
            }
            if let Some(n) = node {
                if path[0] == "random" && !t.nodes[n].restricted() {
                    problems.push(format!(
                        "{who}: `{}` must carry FLAG_RESTRICTED",
                        path.join(" ")
                    ));
                }
            }
        }
    }
    let mut l4roots = l4t.root_literals();
    l4roots.remove("jfr");
    let owner: BTreeSet<String> = OWNER_ROOTS.iter().map(|s| s.to_string()).collect();
    if l4roots != owner {
        problems.push("level-4 roots != OWNER_ROOTS".into());
    }
    assert!(
        problems.is_empty(),
        "command trees per level:\n  {}",
        problems.join("\n  ")
    );
    for c in [&p0, &o0, &l1, &l2, &l3, &l4] {
        c.assert_healthy();
    }
}

fn gate_options() -> StockOptions {
    StockOptions::default()
        .op("GateL1", 1)
        .op("GateL2", 2)
        .op("GateL3", 3)
        .op("GateL4", 4)
}

/// Sends `/cmd` and asserts a success reply with `key` (not the red
/// `sendFailure` wrapper).
async fn success(b: &Backend, c: &crate::vanilla_likeness::harness::Client, cmd: &str, key: &str) {
    let t = expect_key(b, c, cmd, key).await;
    assert!(
        !is_failure(&t),
        "/{cmd}: `{key}` must be a success reply: {:?}",
        t.0
    );
}

/// VANILLA: module docs; brigadier `CommandDispatcher.parse` only follows
///   children whose `canUse` passes, so an unusable root fails with
///   `command.unknown.command` (cursor 0) and an unusable child of a usable
///   root with `command.unknown.argument` (`Commands.finishParsing`, two
///   messages: error + context). Keys: `SeedCommand` `commands.seed.success`;
///   `RandomCommand.resetAllSequences` `commands.random.reset.all.success`;
///   `BanListCommands` `commands.banlist.none`; `SaveOnCommand`
///   `commands.save.alreadyOn` (saving is on by default);
///   `MsgCommand` → `EntityArgument.getPlayers` empty →
///   `argument.entity.notfound.player`.
/// EXPECT, per boundary:
///   1|2: level 1 `/seed` → unknown.command (cursor 0), `/random reset *` →
///   unknown.argument, `/msg @a hi` → `argument.entity.selector.not_allowed`
///   (parse); level 2 `/seed` → seed.success, `/random reset *` →
///   reset.all.success, `/msg @a[name=Nobody] hi` → execution error
///   notfound.player (the selector parsed).
///   2|3: level 2 `/banlist` → unknown.command; level 3 → banlist.none.
///   3|4: level 3 `/save-on` → unknown.command, `/datapack create vlx "x"`
///   → unknown.argument (cursor 9); level 4 `/save-on` → execution error
///   `commands.save.alreadyOn`.
/// DETECTS: execution gated differently from the tree, a missing selector
///   permission check, level comparisons off by one.
async fn execution_gates(b: &Backend) {
    let l1 = join_at(b, "GateL1", 1).await;
    let l2 = join_at(b, "GateL2", 2).await;
    let l3 = join_at(b, "GateL3", 3).await;
    let l4 = join_at(b, "GateL4", 4).await;
    idle(b, 3).await;

    let (_, cur) = parse_error(b, &l1, "seed", "command.unknown.command").await;
    assert_eq!(cur, 0, "level 1 /seed: unknown command at cursor 0");
    let (_, cur) = parse_error(b, &l1, "random reset *", "command.unknown.argument").await;
    assert_eq!(
        cur, 7,
        "level 1 /random reset: unknown argument after `random `"
    );
    parse_error(b, &l1, "msg @a hi", "argument.entity.selector.not_allowed").await;

    success(b, &l2, "seed", "commands.seed.success").await;
    success(
        b,
        &l2,
        "random reset *",
        "commands.random.reset.all.success",
    )
    .await;
    exec_error(
        b,
        &l2,
        "msg @a[name=Nobody] hi",
        "argument.entity.notfound.player",
    )
    .await;
    let (_, cur) = parse_error(b, &l2, "banlist", "command.unknown.command").await;
    assert_eq!(cur, 0);

    success(b, &l3, "banlist", "commands.banlist.none").await;
    let (_, cur) = parse_error(b, &l3, "save-on", "command.unknown.command").await;
    assert_eq!(cur, 0);
    let (_, cur) = parse_error(
        b,
        &l3,
        "datapack create vlx \"x\"",
        "command.unknown.argument",
    )
    .await;
    assert_eq!(
        cur, 9,
        "level 3 /datapack create: unknown argument after `datapack `"
    );

    exec_error(b, &l4, "save-on", "commands.save.alreadyOn").await;
    for c in [&l1, &l2, &l3, &l4] {
        c.assert_healthy();
    }
}

dual_with! {
    command_trees_at_levels_1_2_3_match_their_requirements => trees_per_level() [tree_options()];
    command_execution_gates_at_each_level_boundary => execution_gates() [gate_options()];
}
