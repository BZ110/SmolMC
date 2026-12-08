//! `/item replace|modify` for blocks and entities and `/loot` sources and
//! targets (Awaiting validation).
use super::edge_cmds_support::{dual, expect_key};
use super::edge_waudit_fn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// `bad` row for a reply whose arguments must satisfy `pred`.
fn args_where(bad: &mut Vec<String>, what: &str, r: &Reply, pred: impl Fn(&[String]) -> bool) {
    if !pred(&r.args) {
        bad.push(format!("{what}: arguments {:?}", r.args));
    }
}

fn has(s: &str, needle: &str) -> bool {
    s.contains(needle)
}

/// VANILLA: `server/commands/item/ItemCommands.java` `setItems`: slots
///   resolved through `SlotSourceArgument` (a `SlotRanges` name is
///   "named", an inline slot source `{type:"minecraft:empty"}` is unnamed);
///   no selected slot → `commands.item.target.no_such_slot` [range name] /
///   `target.no_such_slot.unnamed`; `getItems` with no source item →
///   `commands.item.source.no_such_slot` [name] / `.unnamed`;
///   `BlockItemAccessor.getContainer` (not a `Container` →
///   `target.not_a_container` / `source.not_a_container` [x, y, z]);
///   `CommandResponseTracker.sendFeedback(.., NON_ZERO, ..)`: zero changed
///   slots → `commands.item.target.failed` (from a source) /
///   `target.failed.known_item` [item] (`with <item>`; the exception uses
///   `Component.translatableEscape`, so the ItemStack becomes
///   `String.valueOf` = `ItemStack.toString` "1 minecraft:stone");
///   distributors: `replace` = `ItemProvider.of(items)` (each item once:
///   one slot of `container.*`), `fill` = `ItemProvider.cycle` and
///   `override` = `of(..).orElseProvide(EMPTY)` (every selected slot); one changed target →
///   `*.single` [count, target (, item)], several → `*.multiple` [targets
///   (, item)]; `world/entity/LivingEntity.java` `createEquipmentSlotAccess`
///   (chest/legs/feet/body only accept items whose equipment slot matches;
///   `SlotAccess.set` returns false otherwise); `Container.getSlot`
///   (in-range slots always accept); `modifyItems` (only non-empty slots
///   are selected, `SlotSelector.NON_EMPTY_SLOTS`; `CountingModifier` counts
///   successful `set`s) → `item.block.modify.success` [count, x, y, z],
///   `item.entity.modify.success.single|multiple`.
///   Loot modifiers use the 26.3 `type` dispatch key
///   (`LootItemFunctions`: `set_count`, `set_item`).
/// EXPECT: the rows below (item and entity display names compared by
///   their translation key or player name).
/// DETECTS: wrong slot resolution, armor slots accepting any item, success
///   reported for zero changes, single/multiple confusion.
async fn item_rows(b: &Backend) {
    let a = op_player(b, "ItemOp").await;
    let mut bad = Vec::new();
    expect_key(
        b,
        &a,
        "setblock 2 64 2 minecraft:chest",
        "commands.setblock.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "setblock 3 64 3 minecraft:stone",
        "commands.setblock.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "setblock 2 64 4 minecraft:chest",
        "commands.setblock.success",
    )
    .await;
    for x in [4, 5] {
        expect_key(
            b,
            &a,
            &format!("summon minecraft:armor_stand {x} 64 6 {{Tags:[\"is\"]}}"),
            "commands.summon.success",
        )
        .await;
    }
    expect_key(
        b,
        &a,
        "summon minecraft:marker 6 64 6 {Tags:[\"im\"]}",
        "commands.summon.success",
    )
    .await;
    let i = "commands.item.";
    let r = row(
        b,
        &a,
        &mut bad,
        "item replace block 2 64 2 container.0 with minecraft:stone",
        false,
        &format!("{i}block.replace.success.known_item"),
        None,
    )
    .await;
    args_where(&mut bad, "block known_item", &r, |a| {
        a.len() == 5 && a[..4] == ["1", "2", "64", "2"] && has(&a[4], "block.minecraft.stone")
    });
    for (verb, n) in [("replace", "1"), ("fill", "27"), ("override", "27")] {
        let cmd = format!("item {verb} block 2 64 4 container.* with minecraft:dirt");
        let r = row(
            b,
            &a,
            &mut bad,
            &cmd,
            false,
            &format!("{i}block.replace.success.known_item"),
            None,
        )
        .await;
        args_where(&mut bad, &cmd, &r, |a| {
            a.first().map(String::as_str) == Some(n)
        });
    }
    let rows: &[(&str, bool, &str, Option<&[&str]>)] = &[
        (
            "item replace block 3 64 3 container.0 with minecraft:stone",
            true,
            "target.not_a_container",
            Some(&["3", "64", "3"]),
        ),
        (
            "item replace block 2 64 2 container.0 from block 3 64 3 container.0",
            true,
            "source.not_a_container",
            Some(&["3", "64", "3"]),
        ),
        (
            "item replace block 2 64 2 container.53 with minecraft:stone",
            true,
            "target.no_such_slot",
            Some(&["container.53"]),
        ),
        (
            "item replace block 2 64 2 {type:\"minecraft:empty\"} with minecraft:stone",
            true,
            "target.no_such_slot.unnamed",
            Some(&[]),
        ),
        (
            "item replace block 2 64 2 container.1 from block 2 64 2 container.53",
            true,
            "source.no_such_slot",
            Some(&["container.53"]),
        ),
        (
            "item replace block 2 64 2 container.1 from block 2 64 2 {type:\"minecraft:empty\"}",
            true,
            "source.no_such_slot.unnamed",
            Some(&[]),
        ),
        (
            "item replace block 2 64 2 container.1 from block 2 64 2 container.0",
            false,
            "block.replace.success",
            Some(&["1", "2", "64", "2"]),
        ),
        (
            "item replace entity @s armor.chest from block 2 64 2 container.0",
            true,
            "target.failed",
            Some(&[]),
        ),
        (
            "item replace entity @e[tag=im] weapon.mainhand with minecraft:stone",
            true,
            "target.no_such_slot",
            Some(&["weapon.mainhand"]),
        ),
        (
            "item modify block 2 64 2 container.0 {type:\"minecraft:set_count\",count:5}",
            false,
            "block.modify.success",
            Some(&["1", "2", "64", "2"]),
        ),
        (
            "item modify block 2 64 2 container.5 {type:\"minecraft:set_count\",count:5}",
            true,
            "target.no_such_slot",
            Some(&["container.5"]),
        ),
    ];
    for (cmd, err, key, args) in rows {
        row(b, &a, &mut bad, cmd, *err, &format!("{i}{key}"), *args).await;
    }
    row(
        b,
        &a,
        &mut bad,
        "item replace entity @s armor.chest with minecraft:stone",
        true,
        &format!("{i}target.failed.known_item"),
        Some(&["1 minecraft:stone"]),
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "item replace entity @s weapon.mainhand with minecraft:stone",
        false,
        &format!("{i}entity.replace.success.single.known_item"),
        None,
    )
    .await;
    args_where(&mut bad, "single.known_item", &r, |a| {
        a.len() == 3 && a[0] == "1" && has(&a[1], "ItemOp") && has(&a[2], "block.minecraft.stone")
    });
    let r = row(
        b,
        &a,
        &mut bad,
        "item replace entity @e[tag=is] weapon.mainhand with minecraft:stone",
        false,
        &format!("{i}entity.replace.success.multiple.known_item"),
        None,
    )
    .await;
    args_where(&mut bad, "multiple.known_item", &r, |a| {
        a.len() == 2 && a[0] == "2" && has(&a[1], "block.minecraft.stone")
    });
    row(
        b,
        &a,
        &mut bad,
        "item replace entity @e[tag=is] weapon.offhand from entity @s weapon.mainhand",
        false,
        &format!("{i}entity.replace.success.multiple"),
        Some(&["2"]),
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "item modify entity @s weapon.mainhand {type:\"minecraft:set_count\",count:3}",
        false,
        &format!("{i}entity.modify.success.single"),
        None,
    )
    .await;
    args_where(&mut bad, "modify single", &r, |a| {
        a.len() == 2 && a[0] == "1" && has(&a[1], "ItemOp")
    });
    row(
        b,
        &a,
        &mut bad,
        "item modify entity @e[tag=is] weapon.mainhand {type:\"minecraft:set_count\",count:2}",
        false,
        &format!("{i}entity.modify.success.multiple"),
        Some(&["2"]),
    )
    .await;
    expect_key(
        b,
        &a,
        "item replace entity @s armor.chest with minecraft:leather_chestplate",
        &format!("{i}entity.replace.success.single.known_item"),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        "item modify entity @s armor.chest {type:\"minecraft:set_item\",item:\"minecraft:stone\"}",
        true,
        &format!("{i}target.failed"),
        Some(&[]),
    )
    .await;
    finish("item", &bad);
    a.assert_healthy();
}

const ONE_STONE: &str =
    "{pools:[{rolls:1,entries:[{type:\"minecraft:item\",name:\"minecraft:stone\"}]}]}";
const STONE_AND_DIRT: &str = "{pools:[{rolls:1,entries:[{type:\"minecraft:item\",name:\"minecraft:stone\"}]},{rolls:1,entries:[{type:\"minecraft:item\",name:\"minecraft:dirt\"}]}]}";

/// VANILLA: `server/commands/LootCommand.java`: `drop` (`loot`/`fish`
///   sources) → `RESPONSE_WITHOUT_LOOT_TABLE` (`commands.drop.success.single`
///   [count, item] for exactly one used drop, `success.multiple` [drops]);
///   `dropBlockLoot` / `dropKillLoot` → `RESPONSE_WITH_LOOT_TABLE`
///   (`single_with_table` [count, item, table], `multiple_with_table`
///   [drops, table]); a block / entity without loot table →
///   `commands.drop.no_loot_table.block` [block name] /
///   `no_loot_table.entity` [entity name]; `mainhand` with a non-living
///   source entity → `commands.drop.no_held_items` [name] (reached with
///   `execute summon minecraft:marker`, a redirect: under `execute as`, a
///   fork, `handleError(.., forked = true, ..)` sends nothing); targets:
///   `insert` (`target.not_a_container` [x, y, z]), `replace block`
///   (slot outside the container → `commands.item.target.no_such_slot`
///   [slot int]), `replace entity`, `give`, `spawn`.
///   `data/minecraft/loot_table/blocks/stone.json` (no silk touch →
///   1 cobblestone); `entities/sheep.json` (mutton 1–2 and the colour's wool
///   table: always two stacks); `world/entity/Marker.java` has no loot table
///   (`Entity.getLootTable` empty); air has none (`noLootTable`).
///   Inline tables: `LootTable.DIRECT_CODEC` (`pools`), `LootPool.CODEC`
///   (`rolls`, `entries`), item entries `type`/`name`.
/// EXPECT: the rows below.
/// DETECTS: missing loot sources/targets, wrong single/multiple choice,
///   table id missing, wrong failure keys.
async fn loot_rows(b: &Backend) {
    let a = op_player(b, "LootOp").await;
    let mut bad = Vec::new();
    expect_key(
        b,
        &a,
        "setblock 2 64 2 minecraft:chest",
        "commands.setblock.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "setblock 3 64 3 minecraft:stone",
        "commands.setblock.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "summon minecraft:marker 6 64 6 {Tags:[\"lm\"]}",
        "commands.summon.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "summon minecraft:sheep 7 64 7 {NoAI:1b,Tags:[\"ls\"]}",
        "commands.summon.success",
    )
    .await;
    let d = "commands.drop.";
    let r = row(
        b,
        &a,
        &mut bad,
        &format!("loot give @s loot {ONE_STONE}"),
        false,
        &format!("{d}success.single"),
        None,
    )
    .await;
    args_where(&mut bad, "give single", &r, |a| {
        a.len() == 2 && a[0] == "1" && has(&a[1], "block.minecraft.stone")
    });
    row(
        b,
        &a,
        &mut bad,
        &format!("loot give @s loot {STONE_AND_DIRT}"),
        false,
        &format!("{d}success.multiple"),
        Some(&["2"]),
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        &format!("loot insert 2 64 2 fish {ONE_STONE} 3 64 3"),
        false,
        &format!("{d}success.single"),
        None,
    )
    .await;
    args_where(&mut bad, "insert fish single", &r, |a| {
        a.first().map(String::as_str) == Some("1")
    });
    row(
        b,
        &a,
        &mut bad,
        &format!("loot insert 3 64 3 loot {ONE_STONE}"),
        true,
        "commands.item.target.not_a_container",
        Some(&["3", "64", "3"]),
    )
    .await;
    row(
        b,
        &a,
        &mut bad,
        &format!("loot replace block 2 64 2 container.27 loot {ONE_STONE}"),
        true,
        "commands.item.target.no_such_slot",
        Some(&["27"]),
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        &format!("loot replace block 2 64 2 container.26 loot {ONE_STONE}"),
        false,
        &format!("{d}success.single"),
        None,
    )
    .await;
    args_where(&mut bad, "replace block 26", &r, |a| {
        a.first().map(String::as_str) == Some("1")
    });
    let r = row(
        b,
        &a,
        &mut bad,
        &format!("loot replace entity @s weapon.offhand loot {ONE_STONE}"),
        false,
        &format!("{d}success.single"),
        None,
    )
    .await;
    args_where(&mut bad, "replace entity", &r, |a| {
        a.first().map(String::as_str) == Some("1")
    });
    let r = row(
        b,
        &a,
        &mut bad,
        "loot spawn 20 70 20 mine 3 64 3",
        false,
        &format!("{d}success.single_with_table"),
        None,
    )
    .await;
    args_where(&mut bad, "mine stone", &r, |a| {
        a.len() == 3
            && a[0] == "1"
            && has(&a[1], "block.minecraft.cobblestone")
            && a[2] == "minecraft:blocks/stone"
    });
    let r = row(
        b,
        &a,
        &mut bad,
        "loot spawn 20 70 20 mine 3 70 3",
        true,
        &format!("{d}no_loot_table.block"),
        None,
    )
    .await;
    args_where(&mut bad, "mine air", &r, |a| {
        a.len() == 1 && has(&a[0], "block.minecraft.air")
    });
    let r = row(
        b,
        &a,
        &mut bad,
        "loot spawn 20 70 20 kill @e[tag=lm,limit=1]",
        true,
        &format!("{d}no_loot_table.entity"),
        None,
    )
    .await;
    args_where(&mut bad, "kill marker", &r, |a| {
        a.len() == 1 && has(&a[0], "entity.minecraft.marker")
    });
    row(
        b,
        &a,
        &mut bad,
        "loot spawn 20 70 20 kill @e[tag=ls,limit=1]",
        false,
        &format!("{d}success.multiple_with_table"),
        Some(&["2", "minecraft:entities/sheep"]),
    )
    .await;
    let r = row(
        b,
        &a,
        &mut bad,
        "execute summon minecraft:marker run loot spawn 20 70 20 mine 3 64 3 mainhand",
        true,
        &format!("{d}no_held_items"),
        None,
    )
    .await;
    args_where(&mut bad, "no_held_items", &r, |a| {
        a.len() == 1 && has(&a[0], "entity.minecraft.marker")
    });
    finish("loot", &bad);
    a.assert_healthy();
}

dual! {
    item_replace_and_modify_rows => item_rows();
    loot_sources_and_targets_rows => loot_rows();
}
