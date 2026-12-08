//! `/advancement` with several target players: every `*.to.many.*` key and
//! the single-non-zero-target case (World audit, residual slice). Status:
//! awaiting independent validation.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - `server/commands/AdvancementCommands.java` `perform` / `performCriterion`:
//!   one `CommandResponseTracker` entry per target player with the number of
//!   advancements (or 0/1 for a criterion) it changed. Nothing changed
//!   (`totalValue() == 0`) → the error is dispatched with
//!   `ElementType.ANY`: one target → `*.to.one.failure` [.., player],
//!   several → `*.to.many.failure` [.., target count]. Otherwise
//!   `sendFeedback(NON_ZERO)`: exactly one target changed →
//!   `*.to.one.success` naming THAT player, else `*.to.many.success`
//!   [.., number of changed targets]. For several advancements the count
//!   argument is `advancements.size()` (the selected set), not the number
//!   actually changed. `Action` constructor 220-265: argument orders
//!   `one.*` [advancement name, player | count], `many.*` [advancement
//!   count, player | count], `criterion.*` [criterion, advancement name,
//!   player | count]; failures use `translatableEscape` (ints stay ints).
//! - `server/commands/CommandResponseTracker.java` `track`, `dispatch`,
//!   `firstElement`, `elementCount`.
//! - `data/minecraft/advancement/story/*.json`: `story/root` ← `mine_stone`
//!   (single criterion `get_stone`) ← `upgrade_tools` ← `smelt_iron`, so
//!   `until story/smelt_iron` selects 4 advancements
//!   (`AdvancementCommands.getAdvancements` UNTIL = ancestors + target).
//! - `advancements/Advancement.java` `name`: component holding the
//!   `advancements.story.<id>.title` translation.
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Text};
use crate::vanilla_likeness::harness::{Client, Event};

use super::edge_cmds_support::{args_of, dual, exec_error, int_arg as int_of, op, run_key};
use super::edge_session_support::position;
use super::edge_social_support::{args, chats, int_arg};
use super::edge_waudit_net_support::{fail, mentions_key};

const A: &str = "AdvManyA";
const B: &str = "AdvManyB";

async fn join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    position(b, &c).await;
    c
}

fn find(ev: &[Event], key: &str) -> Text {
    chats(ev)
        .into_iter()
        .find(|t| t.translate_key() == Some(key))
        .unwrap_or_else(|| fail(&format!("no {key}"), ev))
}

fn title(id: &str) -> String {
    format!("advancements.story.{id}.title")
}

fn arg(t: &Text, i: usize) -> Nbt {
    match t.0.get("with") {
        Some(Nbt::List(v)) => v[i].clone(),
        other => panic!("no args in {t:?}: {other:?}"),
    }
}

/// Runs a successful command and returns its feedback (key `key`).
async fn ok(b: &Backend, c: &Client, cmd: &str, key: &str) -> Text {
    let ev = run_key(b, c, cmd, key).await;
    find(&ev, key)
}

const ROOT: &str = "advancement {} @a only minecraft:story/root";
const CRIT: &str = "advancement {} @a only minecraft:story/mine_stone get_stone";
const UNTIL: &str = "advancement {} @a until minecraft:story/smelt_iron";

fn cmd(t: &str, action: &str) -> String {
    t.replacen("{}", action, 1)
}

/// `one.*` success: [advancement `id`, player name `who`] or [.., count].
fn check_one(t: &Text, id: &str, who: Result<&str, i32>, step: &str) {
    assert!(mentions_key(&arg(t, 0), &title(id)), "{step}: name {t:?}");
    match who {
        Ok(name) => assert_eq!(args(t)[1], name, "{step}: player {t:?}"),
        Err(n) => assert_eq!(int_arg(t, 1), n, "{step}: count {t:?}"),
    }
}

/// `criterion.*` success: [get_stone, mine_stone name, player | count].
fn check_crit(t: &Text, who: Result<&str, i32>, step: &str) {
    assert_eq!(args(t)[0], "get_stone", "{step}: criterion {t:?}");
    assert!(
        mentions_key(&arg(t, 1), &title("mine_stone")),
        "{step}: name {t:?}"
    );
    match who {
        Ok(name) => assert_eq!(args(t)[2], name, "{step}: player {t:?}"),
        Err(n) => assert_eq!(int_arg(t, 2), n, "{step}: count {t:?}"),
    }
}

/// `many.*` success: [4, player | count].
fn check_many(t: &Text, who: Result<&str, i32>, step: &str) {
    assert_eq!(int_arg(t, 0), 4, "{step}: selected advancements {t:?}");
    match who {
        Ok(name) => assert_eq!(args(t)[1], name, "{step}: player {t:?}"),
        Err(n) => assert_eq!(int_arg(t, 1), n, "{step}: count {t:?}"),
    }
}

/// Failure arguments: the last one is the target count 2.
fn check_fail_count(a: &[Nbt], step: &str) {
    assert_eq!(
        a.last().and_then(int_of),
        Some(2),
        "{step}: target count in {a:?}"
    );
}

/// VANILLA: module docs.
/// EXPECT (operator A, plain B, both targeted with `@a`):
///   1 `grant @a only root` → `grant.one.to.many.success` [root, 2];
///   2 again → failure `grant.one.to.many.failure` [root, 2];
///   3 `grant A only mine_stone get_stone` (setup);
///   4 `grant @a only mine_stone get_stone` → only B changes →
///     `grant.criterion.to.one.success` [get_stone, mine_stone, B];
///   5 again → `grant.criterion.to.many.failure` [get_stone, mine_stone, 2];
///   6 `revoke @a only mine_stone get_stone` →
///     `revoke.criterion.to.many.success` [get_stone, mine_stone, 2];
///   7 again → `revoke.criterion.to.many.failure` [.., 2];
///   8 `grant @a only mine_stone get_stone` →
///     `grant.criterion.to.many.success` [get_stone, mine_stone, 2];
///   9 `grant @a until smelt_iron` → `grant.many.to.many.success` [4, 2];
///   10 again → `grant.many.to.many.failure` [4, 2];
///   11 `revoke A until smelt_iron` (setup, `revoke.many.to.one.success`);
///   12 `revoke @a only root` → only B → `revoke.one.to.one.success`
///     [root, B]; 13 again → `revoke.one.to.many.failure` [root, 2];
///   14 `revoke @a until smelt_iron` → only B (3 of the 4 changed) →
///     `revoke.many.to.one.success` [4, B] (selected count, not 3);
///   15 `grant @a until smelt_iron` then `revoke @a until smelt_iron` →
///     `revoke.many.to.many.success` [4, 2]; 16 again →
///     `revoke.many.to.many.failure` [4, 2];
///   17 `grant @a only root` then `revoke @a only root` →
///     `revoke.one.to.many.success` [root, 2].
/// DETECTS: choosing to.one/to.many by the selector size instead of the
///   number of changed targets, counting changed instead of selected
///   advancements, missing multi-target failure keys, wrong argument order.
async fn advancement_many_targets(b: &Backend) {
    let a = join(b, A).await;
    op(b, &a).await;
    let bb = join(b, B).await;

    let t = ok(
        b,
        &a,
        &cmd(ROOT, "grant"),
        "commands.advancement.grant.one.to.many.success",
    )
    .await;
    check_one(&t, "root", Err(2), "1");
    let t = exec_error(
        b,
        &a,
        &cmd(ROOT, "grant"),
        "commands.advancement.grant.one.to.many.failure",
    )
    .await;
    assert!(mentions_key(&t.0, &title("root")), "2: {t:?}");
    check_fail_count(&args_of(&t), "2");

    ok(
        b,
        &a,
        &format!("advancement grant {A} only minecraft:story/mine_stone get_stone"),
        "commands.advancement.grant.criterion.to.one.success",
    )
    .await;
    let t = ok(
        b,
        &a,
        &cmd(CRIT, "grant"),
        "commands.advancement.grant.criterion.to.one.success",
    )
    .await;
    check_crit(&t, Ok(B), "4");
    let t = exec_error(
        b,
        &a,
        &cmd(CRIT, "grant"),
        "commands.advancement.grant.criterion.to.many.failure",
    )
    .await;
    assert!(
        mentions_key(&t.0, &title("mine_stone")) && Text(t.0.clone()).plain().contains("get_stone"),
        "5: {t:?}"
    );
    check_fail_count(&args_of(&t), "5");
    let t = ok(
        b,
        &a,
        &cmd(CRIT, "revoke"),
        "commands.advancement.revoke.criterion.to.many.success",
    )
    .await;
    check_crit(&t, Err(2), "6");
    let t = exec_error(
        b,
        &a,
        &cmd(CRIT, "revoke"),
        "commands.advancement.revoke.criterion.to.many.failure",
    )
    .await;
    check_fail_count(&args_of(&t), "7");
    let t = ok(
        b,
        &a,
        &cmd(CRIT, "grant"),
        "commands.advancement.grant.criterion.to.many.success",
    )
    .await;
    check_crit(&t, Err(2), "8");

    let t = ok(
        b,
        &a,
        &cmd(UNTIL, "grant"),
        "commands.advancement.grant.many.to.many.success",
    )
    .await;
    check_many(&t, Err(2), "9");
    let t = exec_error(
        b,
        &a,
        &cmd(UNTIL, "grant"),
        "commands.advancement.grant.many.to.many.failure",
    )
    .await;
    let f = args_of(&t);
    assert_eq!(f.first().and_then(int_of), Some(4), "10: {t:?}");
    check_fail_count(&f, "10");

    ok(
        b,
        &a,
        &format!("advancement revoke {A} until minecraft:story/smelt_iron"),
        "commands.advancement.revoke.many.to.one.success",
    )
    .await;
    let t = ok(
        b,
        &a,
        &cmd(ROOT, "revoke"),
        "commands.advancement.revoke.one.to.one.success",
    )
    .await;
    check_one(&t, "root", Ok(B), "12");
    let t = exec_error(
        b,
        &a,
        &cmd(ROOT, "revoke"),
        "commands.advancement.revoke.one.to.many.failure",
    )
    .await;
    check_fail_count(&args_of(&t), "13");
    let t = ok(
        b,
        &a,
        &cmd(UNTIL, "revoke"),
        "commands.advancement.revoke.many.to.one.success",
    )
    .await;
    check_many(&t, Ok(B), "14");

    ok(
        b,
        &a,
        &cmd(UNTIL, "grant"),
        "commands.advancement.grant.many.to.many.success",
    )
    .await;
    let t = ok(
        b,
        &a,
        &cmd(UNTIL, "revoke"),
        "commands.advancement.revoke.many.to.many.success",
    )
    .await;
    check_many(&t, Err(2), "15");
    let t = exec_error(
        b,
        &a,
        &cmd(UNTIL, "revoke"),
        "commands.advancement.revoke.many.to.many.failure",
    )
    .await;
    let f = args_of(&t);
    assert_eq!(f.first().and_then(int_of), Some(4), "16: {t:?}");
    check_fail_count(&f, "16");

    ok(
        b,
        &a,
        &cmd(ROOT, "grant"),
        "commands.advancement.grant.one.to.many.success",
    )
    .await;
    let t = ok(
        b,
        &a,
        &cmd(ROOT, "revoke"),
        "commands.advancement.revoke.one.to.many.success",
    )
    .await;
    check_one(&t, "root", Err(2), "17");

    a.assert_healthy();
    bb.assert_healthy();
}

dual! {
    advancement_to_many_keys_follow_changed_targets => advancement_many_targets();
}
