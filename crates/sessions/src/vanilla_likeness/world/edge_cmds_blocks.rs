//! `/fill`, `/setblock`, `/clone` limits, counting and modes not covered by
//! `commands_matrix` (Awaiting validation).
//!
//! Work area: x 10..50, y 70..131 — air in both the SmolMC flat preset and
//! the stock `smolmc-flat` profile, inside the loaded spawn area.
use super::edge_cmds_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Text;

fn fargs(t: &Text) -> Vec<String> {
    args_of(t).iter().map(flat).collect()
}

async fn ok(b: &Backend, a: &Client, cmd: &str, key: &str, want: &[&str], bad: &mut Vec<String>) {
    let t = expect_key(b, a, cmd, key).await;
    if fargs(&t) != want {
        bad.push(format!("/{cmd}: {key} {:?}, want {want:?}", fargs(&t)));
    }
}

async fn err(b: &Backend, a: &Client, cmd: &str, key: &str, want: &[&str], bad: &mut Vec<String>) {
    let t = exec_error(b, a, cmd, key).await;
    if fargs(&t) != want {
        bad.push(format!("/{cmd}: {key} {:?}, want {want:?}", fargs(&t)));
    }
}

async fn is_block(b: &Backend, a: &Client, pos: &str, block: &str) -> bool {
    let cmd = format!("execute if block {pos} {block}");
    let mark = a.mark();
    a.send(crate::vanilla_likeness::harness::packets::out::chat_command(&cmd));
    wait_events(b, a, mark, 10, &cmd, |ev| !msgs(ev).is_empty()).await;
    idle(b, 2).await;
    let t = &msgs(&a.events_since(mark))[0];
    key_of(t).as_deref() == Some("commands.execute.conditional.pass")
}

/// VANILLA: `server/commands/FillCommand.java` `fillBlocks`: area =
///   x*y*z spans (long) > gamerule `max_block_modifications` (default
///   32768, `GameRules`) → `commands.fill.toobig` [limit, area]; corners via
///   `BlockPosArgument.getLoadedBlockPos` (unloaded → `argument.pos.unloaded`,
///   outside build height → `argument.pos.outofworld`); `count` only
///   increments when `BlockInput.place` changed the state, so already
///   matching blocks are not counted and count 0 → `commands.fill.failed`;
///   success `commands.fill.success` [count]. `SetBlockCommand`: failed
///   placement (same state) or failing `keep` predicate →
///   `commands.setblock.failed`; success [x, y, z]. World build height of
///   the overworld: y -64..319.
/// EXPECT: the rows below (32768 accepted → `fill.failed` on all-air,
///   33792 rejected; after `max_block_modifications 8`: 8 accepted, 9
///   rejected; partially pre-filled box counts only changed blocks).
/// DETECTS: off-by-one volume limit, limit not tied to the gamerule,
///   counting unchanged blocks, wrong bounds/unloaded errors.
async fn fill_setblock_limits(b: &Backend) {
    let a = b.join("FillOp").await;
    op(b, &a).await;
    let mut bad = Vec::new();
    ok(
        b,
        &a,
        "fill 10 70 10 12 70 10 minecraft:stone",
        "commands.fill.success",
        &["3"],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "fill 10 70 10 13 70 10 minecraft:stone",
        "commands.fill.success",
        &["1"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "fill 10 70 10 13 70 10 minecraft:stone",
        "commands.fill.failed",
        &[],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "fill 10 70 10 13 70 10 minecraft:air replace minecraft:dirt",
        "commands.fill.failed",
        &[],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "fill 0 100 0 31 131 31 minecraft:air",
        "commands.fill.failed",
        &[],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "fill 0 100 0 31 131 32 minecraft:air",
        "commands.fill.toobig",
        &["32768", "33792"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "fill 0 70 0 1 70 5000 minecraft:stone",
        "argument.pos.unloaded",
        &[],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "fill 0 319 0 1 320 1 minecraft:stone",
        "argument.pos.outofworld",
        &[],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "setblock 10 319 10 minecraft:stone",
        "commands.setblock.success",
        &["10", "319", "10"],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "setblock 10 -64 10 minecraft:stone",
        "commands.setblock.success",
        &["10", "-64", "10"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "setblock 10 320 10 minecraft:stone",
        "argument.pos.outofworld",
        &[],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "setblock 10 -65 10 minecraft:stone",
        "argument.pos.outofworld",
        &[],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "setblock 10 70 10 minecraft:stone",
        "commands.setblock.failed",
        &[],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "setblock 10 70 10 minecraft:gold_block keep",
        "commands.setblock.failed",
        &[],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "setblock 10 70 5000 minecraft:stone",
        "argument.pos.unloaded",
        &[],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "gamerule max_block_modifications 8",
        "commands.gamerule.set",
        &["max_block_modifications", "8"],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "fill 20 80 20 21 81 21 minecraft:stone",
        "commands.fill.success",
        &["8"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "fill 20 90 20 22 92 20 minecraft:stone",
        "commands.fill.toobig",
        &["8", "9"],
        &mut bad,
    )
    .await;
    assert!(
        bad.is_empty(),
        "fill/setblock deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `SetBlockCommand`/`FillCommand` `strict` → `BlockInput.place`
///   flags `2 | 816` (816 includes `Block.UPDATE_SKIP_ON_PLACE` 512) and no
///   `updateNeighboursOnBlockSet`; non-strict → flags `2 | 256` so
///   `onPlace` runs: `FallingBlock.onPlace` schedules a tick and unsupported
///   sand falls (`FallingBlock.tick` → `FallingBlockEntity.fall`).
/// EXPECT: strict sand at y 75 (air below) is still sand after 40 ticks;
///   non-strict sand at the neighbouring column leaves air.
/// LIMITS: needs the server to tick (stock runs unfrozen in this scenario).
/// DETECTS: `strict` ignored (neighbour/onPlace side effects still run) or
///   ordinary placement skipping onPlace.
async fn strict_placement(b: &Backend) {
    let a = b.join("StrictOp").await;
    op(b, &a).await;
    expect_key(
        b,
        &a,
        "setblock 30 75 30 minecraft:sand strict",
        "commands.setblock.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "fill 32 75 30 32 75 30 minecraft:sand strict",
        "commands.fill.success",
    )
    .await;
    expect_key(
        b,
        &a,
        "setblock 34 75 30 minecraft:sand",
        "commands.setblock.success",
    )
    .await;
    idle(b, 40).await;
    let mut bad = Vec::new();
    for (pos, block, why) in [
        (
            "30 75 30",
            "minecraft:sand",
            "strict setblock sand must not fall",
        ),
        (
            "32 75 30",
            "minecraft:sand",
            "strict fill sand must not fall",
        ),
        (
            "34 75 30",
            "minecraft:air",
            "ordinary setblock sand must fall",
        ),
    ] {
        if !is_block(b, &a, pos, block).await {
            bad.push(format!("{pos} {block}: {why}"));
        }
    }
    assert!(
        bad.is_empty(),
        "strict placement deviations:\n  {}",
        bad.join("\n  ")
    );
    a.assert_healthy();
}

/// VANILLA: `server/commands/CloneCommands.java` `clone`: NORMAL mode with
///   intersecting source/destination boxes in one level →
///   `commands.clone.overlap` (checked BEFORE the size limit); FORCE/MOVE
///   may overlap; area > `max_block_modifications` → `commands.clone.toobig`
///   [limit, area]; every destination is first set to barrier, so `count`
///   = number of matching source blocks even when the destination already
///   held the same state (contrast: `fill` counts only changes); `masked`
///   skips air, `filtered <predicate>` keeps matches only; count 0 →
///   `commands.clone.failed`; MOVE sets the source to air; success
///   `commands.clone.success` [count].
/// EXPECT: the rows below.
/// DETECTS: overlap allowed in normal mode, wrong check order, identical
///   re-clone reported as failed, masked/filtered counting air, move
///   leaving the source.
async fn clone_modes(b: &Backend) {
    let a = b.join("CloneOp").await;
    op(b, &a).await;
    let mut bad = Vec::new();
    ok(
        b,
        &a,
        "fill 40 90 40 41 90 41 minecraft:stone",
        "commands.fill.success",
        &["4"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "clone 40 90 40 41 90 41 41 90 40",
        "commands.clone.overlap",
        &[],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "clone 40 90 40 41 90 41 41 90 40 replace force",
        "commands.clone.success",
        &["4"],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "clone 40 90 40 40 90 40 45 90 45",
        "commands.clone.success",
        &["1"],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "clone 40 90 40 40 90 40 45 90 45",
        "commands.clone.success",
        &["1"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "clone 46 90 46 47 90 47 48 90 48 masked",
        "commands.clone.failed",
        &[],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "clone 39 90 40 40 90 40 45 90 47 masked",
        "commands.clone.success",
        &["1"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "clone 40 90 40 40 90 40 45 90 48 filtered minecraft:dirt",
        "commands.clone.failed",
        &[],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "clone 40 90 40 40 90 40 45 90 49 filtered minecraft:stone",
        "commands.clone.success",
        &["1"],
        &mut bad,
    )
    .await;
    ok(
        b,
        &a,
        "clone 40 90 40 40 90 40 45 90 50 replace move",
        "commands.clone.success",
        &["1"],
        &mut bad,
    )
    .await;
    if !is_block(b, &a, "40 90 40", "minecraft:air").await {
        bad.push("move must leave air at the source".into());
    }
    ok(
        b,
        &a,
        "gamerule max_block_modifications 8",
        "commands.gamerule.set",
        &["max_block_modifications", "8"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "clone 40 90 40 42 92 40 50 90 50",
        "commands.clone.toobig",
        &["8", "9"],
        &mut bad,
    )
    .await;
    err(
        b,
        &a,
        "clone 40 90 40 42 92 40 41 90 40",
        "commands.clone.overlap",
        &[],
        &mut bad,
    )
    .await;
    assert!(bad.is_empty(), "clone deviations:\n  {}", bad.join("\n  "));
    a.assert_healthy();
}

dual! {
    fill_setblock_volume_limit_counting_and_bounds => fill_setblock_limits();
    strict_placement_skips_on_place_updates => strict_placement();
    clone_overlap_limit_counting_and_modes => clone_modes();
}
