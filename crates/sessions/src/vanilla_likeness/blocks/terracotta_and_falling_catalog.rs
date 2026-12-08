//! Generated vanilla 26.3 glazed terracotta facing & falling-block gravity catalog (`Awaiting validation`).
//! Derived from `GlazedTerracottaBlock.java` (`getStateForPlacement`: `facing = horizontalDirection.getOpposite()`)
//! and `FallingBlock.java` (`getDelayAfterPlace = 2`, spawns `FallingBlockEntity` when unsupported).
//! EXPECT:
//! - Placing each of the 16 `*_glazed_terracotta` blocks while facing east (`yaw = -90`)
//!   sets `facing=west` (opposite of player facing).
//! - Placing each of the 23 gravity blocks 2 blocks above solid ground (`y+2`) spawns
//!   `falling_block` and lands it on `[2, y, 0]` within 20 ticks.

use super::util::*;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec};
use crate::vanilla_likeness::vanilla;

async fn check_glazed_terracotta(block: &str) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Tiler").await;
    s.fixture_inventory(&a, &[(36, block, 1)]).await;
    let y = a.position()[1].floor() as i32;
    // Face east (yaw = -90) -> GlazedTerracottaBlock.getStateForPlacement sets facing=west.
    a.send_all(vec![
        out::move_pos_rot([0.5, f64::from(y), 0.5], -90.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    let got = describe(block_at(&a, [2, y, 0]));
    assert!(
        got.starts_with(&format!("{block}[")) && got.contains("facing=west"),
        "{block} facing east expected facing=west, got {got}"
    );
    a.assert_healthy();
}

async fn check_falling_block(block: &str) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Dropper").await;
    s.fixture_inventory(&a, &[(36, block, 1)]).await;
    let y = a.position()[1].floor() as i32;
    a.move_to([0.5, f64::from(y), 0.5], true);
    // Support pillar at [3, y+2, 0] so we can place the falling block against its west face at [2, y+2, 0].
    s.fixture_block([3, y + 2, 0], "stone", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    use_on(&a, [3, y + 2, 0], WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(20).await;
    let ev = a.events_since(m);
    assert!(
        ev.iter().any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("falling_block"))),
        "{block} placed over air must spawn falling_block entity"
    );
    assert_eq!(
        block_at(&a, [2, y + 2, 0]),
        vanilla::default_state("air"),
        "{block} origin must vacate"
    );
    assert!(
        describe(block_at(&a, [2, y, 0])).starts_with(block),
        "{block} must land at [2, {y}, 0], got {}",
        describe(block_at(&a, [2, y, 0]))
    );
    a.assert_healthy();
}

macro_rules! terracotta_cases { ($($n:ident: $b:literal,)*) => { mod glazed_terracotta { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_glazed_terracotta($b).await; })* } }; }
macro_rules! falling_cases { ($($n:ident: $b:literal,)*) => { mod falling_blocks { use super::*; $(#[tokio::test(start_paused = true)] async fn $n() { check_falling_block($b).await; })* } }; }

terracotta_cases! {
    white_glazed_terracotta: "white_glazed_terracotta",
    orange_glazed_terracotta: "orange_glazed_terracotta",
    magenta_glazed_terracotta: "magenta_glazed_terracotta",
    light_blue_glazed_terracotta: "light_blue_glazed_terracotta",
    yellow_glazed_terracotta: "yellow_glazed_terracotta",
    lime_glazed_terracotta: "lime_glazed_terracotta",
    pink_glazed_terracotta: "pink_glazed_terracotta",
    gray_glazed_terracotta: "gray_glazed_terracotta",
    light_gray_glazed_terracotta: "light_gray_glazed_terracotta",
    cyan_glazed_terracotta: "cyan_glazed_terracotta",
    purple_glazed_terracotta: "purple_glazed_terracotta",
    blue_glazed_terracotta: "blue_glazed_terracotta",
    brown_glazed_terracotta: "brown_glazed_terracotta",
    green_glazed_terracotta: "green_glazed_terracotta",
    red_glazed_terracotta: "red_glazed_terracotta",
    black_glazed_terracotta: "black_glazed_terracotta",
}

falling_cases! {
    sand: "sand",
    red_sand: "red_sand",
    gravel: "gravel",
    anvil: "anvil",
    chipped_anvil: "chipped_anvil",
    damaged_anvil: "damaged_anvil",
    dragon_egg: "dragon_egg",
    white_concrete_powder: "white_concrete_powder",
    orange_concrete_powder: "orange_concrete_powder",
    magenta_concrete_powder: "magenta_concrete_powder",
    light_blue_concrete_powder: "light_blue_concrete_powder",
    yellow_concrete_powder: "yellow_concrete_powder",
    lime_concrete_powder: "lime_concrete_powder",
    pink_concrete_powder: "pink_concrete_powder",
    gray_concrete_powder: "gray_concrete_powder",
    light_gray_concrete_powder: "light_gray_concrete_powder",
    cyan_concrete_powder: "cyan_concrete_powder",
    purple_concrete_powder: "purple_concrete_powder",
    blue_concrete_powder: "blue_concrete_powder",
    brown_concrete_powder: "brown_concrete_powder",
    green_concrete_powder: "green_concrete_powder",
    red_concrete_powder: "red_concrete_powder",
    black_concrete_powder: "black_concrete_powder",
}
