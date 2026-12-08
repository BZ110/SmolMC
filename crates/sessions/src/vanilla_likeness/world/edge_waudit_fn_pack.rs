//! `/datapack create|list|enable|disable` success paths and `/reload`
//! (Awaiting validation).
use super::edge_cmds_support::{dual, expect_key, msgs, wait_events};
use super::edge_waudit_fn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

const PING: (&str, &str) = ("waudit/function/ping.mcfunction", "return 7\n");

/// Order of the reply and the resource resync after a reload: the
/// SystemChat with `key` must precede `UpdateTags`, which precedes
/// `UpdateRecipes` (`PlayerList.reloadResources`).
fn reload_order(bad: &mut Vec<String>, what: &str, ev: &[Event], key: &str) {
    let chat = position(ev, |p| match p {
        Cb::SystemChat { text, .. } => {
            super::edge_cmds_support::key_of(text).as_deref() == Some(key)
        }
        _ => false,
    });
    let tags = position(
        ev,
        |p| matches!(p, Cb::Other { id, .. } if *id == cb::UPDATE_TAGS),
    );
    let recipes = position(
        ev,
        |p| matches!(p, Cb::Other { id, .. } if *id == cb::UPDATE_RECIPES),
    );
    match (chat, tags, recipes) {
        (Some(c), Some(t), Some(r)) if c < t && t < r => {}
        _ => bad.push(format!(
            "{what}: want SystemChat {key} < UpdateTags < UpdateRecipes, got chat {chat:?} tags {tags:?} recipes {recipes:?}\n{}",
            fmt_events(ev)
        )),
    }
}

async fn wait_resync(b: &Backend, c: &Client, mark: usize, what: &str) -> Vec<Event> {
    wait_events(b, c, mark, 40, &format!("{what}: UpdateRecipes"), |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::Other { id, .. } if id == cb::UPDATE_RECIPES))
            && !msgs(ev).is_empty()
    })
    .await
}

/// VANILLA: `server/commands/DataPackCommand.java` `createPack`
///   (`FileUtil.isValidPathSegment`: `[-._a-z0-9]+`, not `.`/`..` →
///   `commands.datapack.create.invalid_name` [id]; `FileUtil.isPathPartPortable`:
///   `RESERVED_WINDOWS_FILENAMES` (case-insensitive `con`, trailing `.`) →
///   `invalid_full_name` [id]; existing directory → `already_exists` [id];
///   else `create.success` [id]); `listAvailablePacks` (`repository.reload()`,
///   unselected packs whose requested features are enabled: only
///   `file/waudit`, the feature packs need disabled flags →
///   `list.available.success` [count, links] / `list.available.none`);
///   `getPack` (`enable.failed` / `disable.failed` [id]); `enablePack` /
///   `disablePack` (`modify.enable` / `modify.disable` [chat link] sent
///   before `ReloadCommand.reloadPacks`); `server/MinecraftServer.java`
///   `reloadResources` (synchronous on the server thread via
///   `managedBlock`; the new `WorldDataConfiguration` lists every available
///   unselected pack as disabled, `getSelectedPacks(.., true)`);
///   `server/commands/ReloadCommand.java` `discoverNewPacks` (skips disabled
///   packs); `commands/arguments/item/FunctionArgument.java` (unknown id at
///   execution → `arguments.function.unknown`).
/// PATH: create → list → write `ping` (`return 7`) → enable → call →
///   enable again → list → disable → call → reload → call → disable again.
/// EXPECT: the rows below; the enable reply precedes UpdateTags and
///   UpdateRecipes; a disabled pack stays disabled across `/reload`.
/// DETECTS: missing pack lifecycle, wrong name validation, reload
///   re-enabling a disabled pack, feature packs listed as available,
///   feedback sent after the resync.
async fn datapack_lifecycle(b: &Backend) {
    let a = op_player(b, "PackOp").await;
    let mut bad = Vec::new();
    let c = "commands.datapack.create.";
    for (cmd, key, arg) in [
        ("datapack create \"Bad!\" \"d\"", "invalid_name", "Bad!"),
        ("datapack create .. \"d\"", "invalid_name", ".."),
        ("datapack create con \"d\"", "invalid_full_name", "con"),
        ("datapack create x. \"d\"", "invalid_full_name", "x."),
    ] {
        row(
            b,
            &a,
            &mut bad,
            cmd,
            true,
            &format!("{c}{key}"),
            Some(&[arg]),
        )
        .await;
    }
    let create = format!("datapack create {PACK} \"WAudit\"");
    row(
        b,
        &a,
        &mut bad,
        &create,
        false,
        "commands.datapack.create.success",
        Some(&[PACK]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        &create,
        true,
        "commands.datapack.create.already_exists",
        Some(&[PACK]),
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "datapack list available",
        false,
        "commands.datapack.list.available.success",
        None,
    )
    .await;
    if r.args.first().map(String::as_str) != Some("1")
        || !r.args.get(1).is_some_and(|s| s.contains(PACK))
    {
        bad.push(format!(
            "list available: want [1, [waudit]], got {:?}",
            r.args
        ));
    }
    write_pack_files(b, &[PING]);
    row(
        b,
        &a,
        &mut bad,
        "function waudit:ping",
        true,
        "arguments.function.unknown",
        Some(&["waudit:ping"]),
    )
    .await;
    let m = a.mark();
    a.send(out::chat_command("datapack enable \"file/waudit\""));
    let ev = wait_resync(b, &a, m, "enable").await;
    reload_order(
        &mut bad,
        "datapack enable",
        &ev,
        "commands.datapack.modify.enable",
    );
    let rs: Vec<Reply> = msgs(&ev).iter().map(Reply::of).collect();
    if rs.len() != 1 || rs[0].err || !rs[0].args.first().is_some_and(|s| s.contains(PACK)) {
        bad.push(format!(
            "enable reply: {:?}",
            rs.iter().map(Reply::show).collect::<Vec<_>>()
        ));
    }
    let rs = replies(b, &a, "function waudit:ping", 2).await;
    check(
        &mut bad,
        "function waudit:ping",
        &rs[0],
        false,
        "commands.function.scheduled.single",
        Some(&["waudit:ping"]),
    );
    check(
        &mut bad,
        "function waudit:ping",
        &rs[1],
        false,
        "commands.function.result",
        Some(&["waudit:ping", "7"]),
    );
    row(
        b,
        &a,
        &mut bad,
        "datapack enable \"file/waudit\"",
        true,
        "commands.datapack.enable.failed",
        Some(&["file/waudit"]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "datapack list available",
        false,
        "commands.datapack.list.available.none",
        Some(&[]),
    )
    .await;
    let m = a.mark();
    a.send(out::chat_command("datapack disable \"file/waudit\""));
    let ev = wait_resync(b, &a, m, "disable").await;
    reload_order(
        &mut bad,
        "datapack disable",
        &ev,
        "commands.datapack.modify.disable",
    );
    row(
        b,
        &a,
        &mut bad,
        "function waudit:ping",
        true,
        "arguments.function.unknown",
        Some(&["waudit:ping"]),
    )
    .await;
    let m = a.mark();
    a.send(out::chat_command("reload"));
    let ev = wait_resync(b, &a, m, "reload").await;
    reload_order(&mut bad, "reload", &ev, "commands.reload.success");
    row(
        b,
        &a,
        &mut bad,
        "function waudit:ping",
        true,
        "arguments.function.unknown",
        Some(&["waudit:ping"]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "datapack disable \"file/waudit\"",
        true,
        "commands.datapack.disable.failed",
        Some(&["file/waudit"]),
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "datapack list available",
        false,
        "commands.datapack.list.available.success",
        None,
    )
    .await;
    if r.args.first().map(String::as_str) != Some("1") {
        bad.push(format!(
            "list available after disable: want count 1, got {:?}",
            r.args
        ));
    }
    finish("datapack lifecycle", &bad);
    a.assert_healthy();
}

/// VANILLA: `server/commands/ReloadCommand.java` `register`:
///   `commands.reload.success` (broadcast) is sent before
///   `reloadPacks(discoverNewPacks(..))`; `discoverNewPacks` re-scans the
///   repository and adds every available pack that is neither selected nor
///   in the world's disabled list; `MinecraftServer.reloadResources` →
///   `PlayerList.reloadResources` broadcasts `ClientboundUpdateTagsPacket`,
///   then sends `ClientboundUpdateRecipesPacket` to each player.
/// EXPECT: `/reload` after `datapack create` + a function file: reply
///   `commands.reload.success` [], then UpdateTags, then UpdateRecipes; the
///   new pack's function runs (`scheduled.single`, `function.result` 7).
/// DETECTS: reload not picking up new packs, missing tag/recipe resync,
///   feedback after the resync.
async fn reload_selects_new_pack(b: &Backend) {
    let a = op_player(b, "ReloadOp").await;
    let mut bad = Vec::new();
    expect_key(
        b,
        &a,
        &format!("datapack create {PACK} \"WAudit\""),
        "commands.datapack.create.success",
    )
    .await;
    write_pack_files(b, &[PING]);
    let m = a.mark();
    a.send(out::chat_command("reload"));
    let ev = wait_resync(b, &a, m, "reload").await;
    reload_order(&mut bad, "reload", &ev, "commands.reload.success");
    let rs: Vec<Reply> = msgs(&ev).iter().map(Reply::of).collect();
    if rs.len() != 1 {
        bad.push(format!(
            "reload replies: {:?}",
            rs.iter().map(Reply::show).collect::<Vec<_>>()
        ));
    }
    let rs = replies(b, &a, "function waudit:ping", 2).await;
    check(
        &mut bad,
        "function waudit:ping",
        &rs[1],
        false,
        "commands.function.result",
        Some(&["waudit:ping", "7"]),
    );
    finish("reload", &bad);
    a.assert_healthy();
}

/// VANILLA: `server/packs/repository/ServerPacksSource.java`: the `vanilla`
///   pack is `PackSource.BUILT_IN` with `VANILLA_SELECTION_CONFIG`
///   (`required = false`), so `PackRepository.rebuildSelected` does not
///   re-add it; `DataPackCommand.getPack` only refuses to disable a
///   `PackSource.FEATURE` pack (`disable.failed.feature`), so `datapack
///   disable vanilla` → `commands.datapack.modify.disable` [link] and
///   `ReloadCommand.reloadPacks([])`; `MinecraftServer.reloadResources`
///   sets the selection to the empty list on success;
///   `listEnabledPacks` → `commands.datapack.list.enabled.none` when
///   `getSelectedPacks()` is empty (`list` = enabled + available).
/// EXPECT: disable reply `modify.disable`, then `datapack list enabled` →
///   `list.enabled.none` []; no `commands.reload.failure`.
/// DETECTS: the built-in pack treated as required, an empty selection
///   reported as non-empty.
/// LIMITS: relies on the reload with zero packs completing (no loader in
///   `ReloadableServerResources.loadResources` rejects an empty resource
///   manager); a `commands.reload.failure` here fails the row rather than
///   being accepted.
async fn disable_vanilla_leaves_none(b: &Backend) {
    let a = op_player(b, "VanillaOp").await;
    let mut bad = Vec::new();
    let m = a.mark();
    a.send(out::chat_command("datapack disable vanilla"));
    let ev = wait_resync(b, &a, m, "disable vanilla").await;
    super::edge_cmds_support::idle(b, 3).await;
    let ev2 = a.events_since(m);
    let rs: Vec<Reply> = msgs(&ev2).iter().map(Reply::of).collect();
    reload_order(
        &mut bad,
        "datapack disable vanilla",
        &ev,
        "commands.datapack.modify.disable",
    );
    if rs.len() != 1 || rs[0].err || rs[0].key != "commands.datapack.modify.disable" {
        bad.push(format!(
            "disable vanilla replies: {:?}",
            rs.iter().map(Reply::show).collect::<Vec<_>>()
        ));
    }
    row(
        b,
        &a,
        &mut bad,
        "datapack list enabled",
        false,
        "commands.datapack.list.enabled.none",
        Some(&[]),
    )
    .await;
    finish("disable vanilla", &bad);
    a.assert_healthy();
}

dual! {
    datapack_create_list_enable_disable_lifecycle => datapack_lifecycle();
    reload_selects_newly_created_pack_and_resyncs => reload_selects_new_pack();
    disabling_vanilla_pack_leaves_no_enabled_pack => disable_vanilla_leaves_none();
}
