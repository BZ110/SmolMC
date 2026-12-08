//! `execute store` into storage / block / entity / bossbar, the
//! `execute if blocks` area limit (Awaiting validation).
use super::edge_cmds_support::{dual, expect_key};
use super::edge_waudit_fn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;

const Q: &str = "commands.data.storage.query";

/// VANILLA: `server/commands/ExecuteCommand.java` `wrapStores` /
///   `storeData`: the callback stores `result` (`store result`) or
///   `success ? 1 : 0` (`store success`) converted by the chosen type:
///   `int` `(int)(v * scale)`, `float` `(float)(v * scale)`, `short`
///   `(short)(int)(v * scale)`, `long`, `double`, `byte`; it writes through
///   `DataAccessor.setData` and swallows a `CommandSyntaxException` (a
///   player target: `EntityDataAccessor.setData` →
///   `commands.data.entity.invalid` is never shown); `storeValue` (bossbar
///   `value` / `max`); `GameRuleCommand.queryRule` returns the rule value
///   (`random_tick_speed` 3), setting the current value fails
///   (`commands.gamerule.not_set`). Rendering: `TextComponentTagVisitor`
///   (`6`, `1.5f`, `6s`, `6L`, `1.5d`, `3b`).
/// EXPECT: the stored values below; the player keeps `foodLevel` 20 and
///   only the gamerule query reply is shown.
/// DETECTS: wrong numeric type or scale truncation, storing on failure,
///   visible errors for swallowed store failures, missing bossbar store.
async fn execute_store_targets(b: &Backend) {
    let a = op_player(b, "StoreOp2").await;
    let mut bad = Vec::new();
    let x = "waudit:x";
    let q = "run gamerule random_tick_speed";
    for (store, path, want) in [
        ("result", "vi int 2", "6"),
        ("result", "vf float 0.5", "1.5f"),
        ("result", "vs short 2", "6s"),
        ("result", "vl long 2", "6L"),
        ("result", "vd double 0.5", "1.5d"),
        ("result", "vb byte 1", "3b"),
        ("result", "vt int 0.9", "2"),
    ] {
        let cmd = format!("execute store {store} storage {x} {path} {q}");
        row(
            b,
            &a,
            &mut bad,
            &cmd,
            false,
            "commands.gamerule.query",
            Some(&["random_tick_speed", "3"]),
        )
        .await;
        let key = path.split(' ').next().unwrap();
        row(
            b,
            &a,
            &mut bad,
            &format!("data get storage {x} {key}"),
            false,
            Q,
            Some(&[x, want]),
        )
        .await;
    }
    let cmd = format!("execute store success storage {x} ok byte 1 run gamerule pvp true");
    row(
        b,
        &a,
        &mut bad,
        &cmd,
        true,
        "commands.gamerule.not_set",
        None,
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        &format!("data get storage {x} ok"),
        false,
        Q,
        Some(&[x, "0b"]),
    )
    .await;
    let cmd = format!("execute store success storage {x} ok byte 1 {q}");
    row(
        b,
        &a,
        &mut bad,
        &cmd,
        false,
        "commands.gamerule.query",
        None,
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        &format!("data get storage {x} ok"),
        false,
        Q,
        Some(&[x, "1b"]),
    )
    .await;
    expect_key(
        b,
        &a,
        "setblock 2 64 2 minecraft:furnace",
        "commands.setblock.success",
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        &format!("execute store result block 2 64 2 lit_total_time int 1 {q}"),
        false,
        "commands.gamerule.query",
        None,
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "data get block 2 64 2 lit_total_time",
        false,
        "commands.data.block.query",
        Some(&["2", "64", "2", "3"]),
    )
    .await;
    expect_key(
        b,
        &a,
        "summon minecraft:marker 3 64 3 {Tags:[\"sm\"]}",
        "commands.summon.success",
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        &format!("execute store result entity @e[tag=sm,limit=1] data.v int 1 {q}"),
        false,
        "commands.gamerule.query",
        None,
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "data get entity @e[tag=sm,limit=1] data.v",
        false,
        "commands.data.entity.query",
        None,
    )
    .await;
    if r.args.get(1).map(String::as_str) != Some("3") {
        bad.push(format!("marker data.v: {:?}", r.args));
    }
    row(
        b,
        &a,
        &mut bad,
        &format!("execute store result entity @s foodLevel int 1 {q}"),
        false,
        "commands.gamerule.query",
        None,
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "data get entity @s foodLevel",
        false,
        "commands.data.entity.query",
        None,
    )
    .await;
    if r.args.get(1).map(String::as_str) != Some("20") {
        bad.push(format!(
            "player foodLevel after swallowed store: {:?}",
            r.args
        ));
    }
    expect_key(
        b,
        &a,
        "bossbar add waudit:b \"B\"",
        "commands.bossbar.create.success",
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        &format!("execute store result bossbar waudit:b max {q}"),
        false,
        "commands.gamerule.query",
        None,
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "bossbar get waudit:b max",
        false,
        "commands.bossbar.get.max",
        None,
    )
    .await;
    if r.args.get(1).map(String::as_str) != Some("3") {
        bad.push(format!("bossbar max: {:?}", r.args));
    }
    row(
        b,
        &a,
        &mut bad,
        &format!("execute store result bossbar waudit:b value {q}"),
        false,
        "commands.gamerule.query",
        None,
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "bossbar get waudit:b value",
        false,
        "commands.bossbar.get.value",
        None,
    )
    .await;
    if r.args.get(1).map(String::as_str) != Some("3") {
        bad.push(format!("bossbar value: {:?}", r.args));
    }
    finish("execute store targets", &bad);
    a.assert_healthy();
}

/// VANILLA: `server/commands/ExecuteCommand.java` `checkRegions`: area =
///   `getXSpan * getYSpan * getZSpan` (inclusive spans); `area > 32768` →
///   `commands.execute.blocks.toobig` [32768, area]; exactly 32768 is
///   compared (a region compared with itself matches every block →
///   `commands.execute.conditional.pass_count` [32768]).
/// EXPECT: 32 x 32 x 32 → pass_count 32768; 33 x 32 x 32 → toobig
///   [32768, 33792].
/// DETECTS: off-by-one in the area limit, missing limit.
async fn execute_blocks_area_limit(b: &Backend) {
    let a = op_player(b, "AreaOp").await;
    let mut bad = Vec::new();
    row(
        b,
        &a,
        &mut bad,
        "execute if blocks 0 0 0 31 31 31 0 0 0 all",
        false,
        "commands.execute.conditional.pass_count",
        Some(&["32768"]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "execute if blocks 0 0 0 32 31 31 0 0 0 all",
        true,
        "commands.execute.blocks.toobig",
        Some(&["32768", "33792"]),
    )
    .await;
    finish("execute blocks area", &bad);
    a.assert_healthy();
}

dual! {
    execute_store_into_storage_block_entity_bossbar => execute_store_targets();
    execute_if_blocks_area_limit_32768 => execute_blocks_area_limit();
}
