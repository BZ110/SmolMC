//! `/data` get/merge/modify/remove for storage, blocks and entities;
//! `/compute` (Awaiting validation).
use super::edge_cmds_support::{dual, expect_key};
use super::edge_waudit_fn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;

const Q: &str = "commands.data.storage.query";
const MOD: &str = "commands.data.storage.modified";
const FAILED: &str = "commands.data.merge.failed";

/// VANILLA: `server/commands/data/DataCommands.java` and
///   `StorageDataAccessor.java`: `getData(source, accessor)` →
///   `getPrintSuccess(data)` = `commands.data.storage.query` [id,
///   `NbtUtils.toPrettyComponent`] (a missing storage is an empty compound,
///   `CommandStorage.get`); `getData(.., path)` →
///   `getSingleTag` (more than one match → `commands.data.get.multiple`)
///   then `query` [id, value]; `getNumeric` → `commands.data.storage.get`
///   [path, id, `%.2f` scale, `Mth.floor(value * scale)`], non-numeric →
///   `commands.data.get.invalid` [path]; `mergeData` (unchanged →
///   `commands.data.merge.failed`) → `modified` [id]; `manipulateData` (0
///   changes → `merge.failed`); `modify ... merge` (source not a compound →
///   `commands.data.modify.expected_object` [source tag], target not a
///   compound → same key with the target tag); `string` sources
///   (`getAsText`: only string/primitive tags, else
///   `commands.data.modify.expected_value` [tag]; `substring` with negative
///   offsets from the end, `validatedSubstring` → `invalid_substring` [start,
///   end] unless `0 <= start <= end <= length`); `removeData` (nothing
///   removed → `merge.failed`). `nbt/TextComponentTagVisitor.java` renders
///   ints bare, bytes with `b`, strings quoted, single-key compounds as
///   `{k: v}`; `Tag.toString` (exception args) is SNBT (`[1,2]`, `3`).
/// EXPECT: the rows below.
/// DETECTS: missing storage, wrong scale flooring, merges of equal data
///   reported as success, substring bounds, wrong error keys.
async fn data_storage_rows(b: &Backend) {
    let a = op_player(b, "StorOp").await;
    let mut bad = Vec::new();
    let s = "waudit:s";
    type Row<'a> = (&'a str, bool, &'a str, Option<&'a [&'a str]>);
    let rows: &[Row] = &[
        ("data get storage waudit:s", false, Q, Some(&[s, "{}"])),
        ("data merge storage waudit:s {a:5}", false, MOD, Some(&[s])),
        ("data merge storage waudit:s {a:5}", true, FAILED, Some(&[])),
        ("data get storage waudit:s a", false, Q, Some(&[s, "5"])),
        ("data get storage waudit:s", false, Q, Some(&[s, "{a: 5}"])),
        (
            "data get storage waudit:s a 2.5",
            false,
            "commands.data.storage.get",
            Some(&["a", s, "2.50", "12"]),
        ),
        (
            "data get storage waudit:s a -0.5",
            false,
            "commands.data.storage.get",
            Some(&["a", s, "-0.50", "-3"]),
        ),
        (
            "data modify storage waudit:s a set value 5",
            true,
            FAILED,
            Some(&[]),
        ),
        (
            "data modify storage waudit:s s set value \"hello\"",
            false,
            MOD,
            Some(&[s]),
        ),
        (
            "data get storage waudit:s s",
            false,
            Q,
            Some(&[s, "\"hello\""]),
        ),
        (
            "data get storage waudit:s s 1",
            true,
            "commands.data.get.invalid",
            Some(&["s"]),
        ),
        (
            "data modify storage waudit:s l set value [1,2]",
            false,
            MOD,
            Some(&[s]),
        ),
        (
            "data get storage waudit:s l[]",
            true,
            "commands.data.get.multiple",
            Some(&[]),
        ),
        (
            "data modify storage waudit:s t set string storage waudit:s s 1 3",
            false,
            MOD,
            Some(&[s]),
        ),
        (
            "data get storage waudit:s t",
            false,
            Q,
            Some(&[s, "\"el\""]),
        ),
        (
            "data modify storage waudit:s t set string storage waudit:s s -2",
            false,
            MOD,
            Some(&[s]),
        ),
        (
            "data get storage waudit:s t",
            false,
            Q,
            Some(&[s, "\"lo\""]),
        ),
        (
            "data modify storage waudit:s t set string storage waudit:s s 3 1",
            true,
            "commands.data.modify.invalid_substring",
            Some(&["3", "1"]),
        ),
        (
            "data modify storage waudit:s t set string storage waudit:s s 0 6",
            true,
            "commands.data.modify.invalid_substring",
            Some(&["0", "6"]),
        ),
        (
            "data modify storage waudit:s t set string storage waudit:s l",
            true,
            "commands.data.modify.expected_value",
            Some(&["[1,2]"]),
        ),
        (
            "data modify storage waudit:s a merge value 3",
            true,
            "commands.data.modify.expected_object",
            Some(&["3"]),
        ),
        (
            "data modify storage waudit:s s merge value {x:1}",
            true,
            "commands.data.modify.expected_object",
            Some(&["\"hello\""]),
        ),
        ("data remove storage waudit:s nope", true, FAILED, Some(&[])),
        ("data remove storage waudit:s t", false, MOD, Some(&[s])),
    ];
    for (cmd, err, key, args) in rows {
        row(b, &a, &mut bad, cmd, *err, key, *args).await;
    }
    finish("data storage", &bad);
    a.assert_healthy();
}

/// VANILLA: `server/commands/data/BlockDataAccessor.java`: `PROVIDER`
///   (no block entity → `commands.data.block.invalid`), `getModifiedSuccess`
///   → `commands.data.block.modified` [x, y, z], `getPrintSuccess(tag)` →
///   `commands.data.block.query` [x, y, z, value], numeric →
///   `commands.data.block.get` [path, x, y, z, `%.2f` scale, floor];
///   `world/level/block/entity/AbstractFurnaceBlockEntity.java`
///   `saveAdditional` (`lit_total_time` int, unchanged while unlit).
/// EXPECT: the rows below.
/// DETECTS: data on non-block-entity blocks, lost block-entity fields,
///   wrong coordinate arguments.
async fn data_block_rows(b: &Backend) {
    let a = op_player(b, "BlockDataOp").await;
    let mut bad = Vec::new();
    expect_key(
        b,
        &a,
        "setblock 2 64 2 minecraft:furnace",
        "commands.setblock.success",
    )
    .await;
    let rows: &[(&str, bool, &str, Option<&[&str]>)] = &[
        (
            "data get block 2 64 2 lit_total_time",
            false,
            "commands.data.block.query",
            Some(&["2", "64", "2", "0"]),
        ),
        (
            "data merge block 2 64 2 {lit_total_time:13}",
            false,
            "commands.data.block.modified",
            Some(&["2", "64", "2"]),
        ),
        (
            "data get block 2 64 2 lit_total_time 2",
            false,
            "commands.data.block.get",
            Some(&["lit_total_time", "2", "64", "2", "2.00", "26"]),
        ),
        (
            "data merge block 2 64 2 {lit_total_time:13}",
            true,
            FAILED,
            Some(&[]),
        ),
        (
            "data get block 3 64 3",
            true,
            "commands.data.block.invalid",
            Some(&[]),
        ),
        (
            "data merge block 3 63 3 {a:1}",
            true,
            "commands.data.block.invalid",
            Some(&[]),
        ),
    ];
    for (cmd, err, key, args) in rows {
        row(b, &a, &mut bad, cmd, *err, key, *args).await;
    }
    finish("data block", &bad);
    a.assert_healthy();
}

/// VANILLA: `server/commands/data/EntityDataAccessor.java`: `setData` on a
///   `Player` → `commands.data.entity.invalid` (merge, modify and remove all
///   reach `setData`; `get` does not); `getModifiedSuccess` →
///   `commands.data.entity.modified` [display name]; `getPrintSuccess` →
///   `commands.data.entity.query` [name, value] / `commands.data.entity.get`
///   [path, name, `%.2f`, floor]; `world/entity/Marker.java` keeps `data`;
///   `world/entity/player/Player.java` saves `foodLevel` (20 at join).
/// EXPECT: the rows below (names compared by their translation key / player
///   name text).
/// DETECTS: player NBT writable by commands, missing marker data, wrong
///   argument order.
async fn data_entity_rows(b: &Backend) {
    let a = op_player(b, "EntDataOp").await;
    let mut bad = Vec::new();
    expect_key(
        b,
        &a,
        "summon minecraft:marker 4 64 4 {Tags:[\"dm\"],data:{v:1}}",
        "commands.summon.success",
    )
    .await;
    let e = "@e[tag=dm,limit=1]";
    let marker = |r: &Reply, i: usize| {
        r.args
            .get(i)
            .is_some_and(|n| n.contains("entity.minecraft.marker"))
    };
    let r = row(
        b,
        &a,
        &mut bad,
        &format!("data get entity {e} data.v"),
        false,
        "commands.data.entity.query",
        None,
    )
    .await;
    if !(marker(&r, 0) && r.args.get(1).map(String::as_str) == Some("1")) {
        bad.push(format!("query marker: {:?}", r.args));
    }
    let r = row(
        b,
        &a,
        &mut bad,
        &format!("data get entity {e} data.v 3"),
        false,
        "commands.data.entity.get",
        None,
    )
    .await;
    if !(r.args.first().map(String::as_str) == Some("data.v")
        && marker(&r, 1)
        && r.args[2..] == ["3.00", "3"])
    {
        bad.push(format!("get marker: {:?}", r.args));
    }
    let r = row(
        b,
        &a,
        &mut bad,
        &format!("data merge entity {e} {{data:{{v:2}}}}"),
        false,
        "commands.data.entity.modified",
        None,
    )
    .await;
    if !marker(&r, 0) {
        bad.push(format!("modified marker: {:?}", r.args));
    }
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
    if !(r.args.first().is_some_and(|n| n.contains("EntDataOp"))
        && r.args.get(1).map(String::as_str) == Some("20"))
    {
        bad.push(format!("query player: {:?}", r.args));
    }
    for cmd in [
        "data merge entity @s {foodLevel:3}",
        "data modify entity @s foodLevel set value 3",
        "data remove entity @s foodLevel",
    ] {
        row(
            b,
            &a,
            &mut bad,
            cmd,
            true,
            "commands.data.entity.invalid",
            Some(&[]),
        )
        .await;
    }
    finish("data entity", &bad);
    a.assert_healthy();
}

/// VANILLA: `server/commands/ComputeCommand.java`: `integer` →
///   `getIntUnsafe`; `ArithmeticException` (Java int `/ by zero`,
///   `world/level/storage/loot/providers/number/ints/Quotient.java`) →
///   `command.compute.result.unnamed.invalid` [message]; `float` →
///   `getFloatUnsafe`, non-finite → `unnamed.invalid` [`Float.toString`];
///   `result = Mth.floor(original * scale)`; `(float) result == original` →
///   `*.exact` [(id,) result], else `*.rounded` [(id,) original, result]
///   (the comparison uses `original`, not `original * scale`); a registry
///   reference → `named.*` with `Component.translationArg(id)`.
///   `ResourceOrIdArgument` tries an identifier first, so inline providers
///   are written as compounds (`ConstantValue.MAP_CODEC` `value`).
///   `data/minecraft/context_int_provider/cooking/normal_burn_time_reduction_factor.json`
///   = 1, `context_float_provider/cooking/fast_speed_multiplier.json` = 2.0.
///   `LootContextSources.addContextSources`: `default`, `block <pos>`,
///   `entity <target>`.
/// EXPECT: the rows below.
/// DETECTS: rounding instead of flooring, scale applied to the exactness
///   test, missing invalid-value handling, named/unnamed confusion.
/// LIMITS: `named.invalid` needs a registered provider that fails, i.e. a
///   data pack loaded at server start (dynamic registry): NEEDS HARNESS.
async fn compute_rows(b: &Backend) {
    let a = op_player(b, "ComputeOp").await;
    let mut bad = Vec::new();
    let c = "command.compute.result.";
    let fast = "minecraft:cooking/fast_speed_multiplier";
    let norm = "minecraft:cooking/normal_burn_time_reduction_factor";
    let rows: Vec<(String, bool, String, Vec<&str>)> = vec![
        (
            "compute default integer {type:\"minecraft:constant\",value:5}".into(),
            false,
            format!("{c}unnamed.exact"),
            vec!["5"],
        ),
        (
            format!("compute default integer {norm}"),
            false,
            format!("{c}named.exact"),
            vec![norm, "1"],
        ),
        (
            "compute default integer {type:\"minecraft:div\",left:1,right:0}".into(),
            true,
            format!("{c}unnamed.invalid"),
            vec!["/ by zero"],
        ),
        (
            "compute default float {type:\"minecraft:constant\",value:2.0f}".into(),
            false,
            format!("{c}unnamed.exact"),
            vec!["2"],
        ),
        (
            "compute default float {type:\"minecraft:constant\",value:2.5f}".into(),
            false,
            format!("{c}unnamed.rounded"),
            vec!["2.5", "2"],
        ),
        (
            "compute default float {type:\"minecraft:constant\",value:2.0f} 0.5".into(),
            false,
            format!("{c}unnamed.rounded"),
            vec!["2.0", "1"],
        ),
        (
            "compute default float {type:\"minecraft:constant\",value:-0.5f}".into(),
            false,
            format!("{c}unnamed.rounded"),
            vec!["-0.5", "-1"],
        ),
        (
            format!("compute default float {fast}"),
            false,
            format!("{c}named.exact"),
            vec![fast, "2"],
        ),
        (
            format!("compute default float {fast} 0.75"),
            false,
            format!("{c}named.rounded"),
            vec![fast, "2.0", "1"],
        ),
        (
            "compute default float {type:\"minecraft:div\",left:1,right:0}".into(),
            true,
            format!("{c}unnamed.invalid"),
            vec!["Infinity"],
        ),
        (
            "compute default float {type:\"minecraft:div\",left:0,right:0}".into(),
            true,
            format!("{c}unnamed.invalid"),
            vec!["NaN"],
        ),
        (
            "compute entity @s integer {type:\"minecraft:constant\",value:4}".into(),
            false,
            format!("{c}unnamed.exact"),
            vec!["4"],
        ),
        (
            "compute block 0 63 0 integer {type:\"minecraft:constant\",value:6}".into(),
            false,
            format!("{c}unnamed.exact"),
            vec!["6"],
        ),
    ];
    for (cmd, err, key, args) in &rows {
        row(b, &a, &mut bad, cmd, *err, key, Some(args.as_slice())).await;
    }
    finish("compute", &bad);
    a.assert_healthy();
}

dual! {
    data_storage_get_merge_modify_remove_rows => data_storage_rows();
    data_block_rows_on_furnace_and_non_block_entity => data_block_rows();
    data_entity_rows_marker_and_player_refusal => data_entity_rows();
    compute_integer_and_float_rows => compute_rows();
}
