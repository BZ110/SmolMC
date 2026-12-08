//! Parameterized block-placement matrix tests derived from `unz/` via
//! `scripts/vanilla_likeness/placement_derive.py` (`placement_generated.rs`).
//!
//! Covers:
//! - Pillar `axis` (`x`/`y`/`z`) from clicked face (`RotatedPillarBlock.java`, `HayBlock.java`)
//! - Slab `type` (`bottom`/`top`/`double`) & `waterlogged` (`SlabBlock.java`)
//! - Directional `facing` (4-way horizontal & 6-way pitch/yaw) (`AbstractFurnaceBlock.java`,
//!   `ChestBlock.java`, `EnderChestBlock.java`, `DispenserBlock.java`, `ObserverBlock.java`,
//!   `piston/PistonBaseBlock.java`, `DiodeBlock.java`, `StonecutterBlock.java`, `BarrelBlock.java`)
//! - Stair `half`, `facing`, `shape` (`straight`/`inner_*`/`outer_*`), & `waterlogged` (`StairBlock.java`)
//! - Trapdoor `half`, `facing`, `open`, & `waterlogged` (`TrapDoorBlock.java`)

use super::placement_generated::{
    DIRECTIONAL_BLOCKS, FacingRule, PILLAR_BLOCKS, SLAB_BLOCKS, STAIR_BLOCKS, TRAPDOOR_BLOCKS,
};
use super::util::*;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Server, Spec};
use crate::vanilla_likeness::vanilla;

async fn setup_controlled(tool: &str) -> (Server, Client, i32) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Miner").await;
    if tool != "hand" {
        s.fixture_inventory(&a, &[(36, tool, 64)]).await;
    }
    let pos = a.position();
    let y = pos[1].floor() as i32;
    let stand = [pos[0].floor() + 0.5, f64::from(y), pos[2].floor() + 0.5];
    a.move_to(stand, true);
    s.tick(1).await;
    (s, a, y)
}

async fn set_rot(s: &Server, a: &Client, yaw: f32, pitch: f32) {
    a.send_all(vec![
        out::move_rot(yaw, pitch, true),
        out::client_tick_end(),
    ]);
    s.settle().await;
    s.tick(1).await;
}

async fn assert_pillar_axis(
    s: &Server,
    a: &Client,
    y: i32,
    block: &str,
    face: u8,
    axis: &str,
    seq: i32,
) {
    let target = [2, y, 0];
    let support = rel(target, opposite_face(face));
    s.fixture_block(target, "air", &[]).await;
    s.fixture_block(support, "stone", &[]).await;
    s.fixture_inventory(a, &[(36, block, 64)]).await;
    let mark = a.mark();
    use_on(a, support, face, face_center(face), seq);
    s.settle().await;
    s.tick(1).await;
    let got = block_at(a, target);
    let want = vanilla::state(block, &[("axis", axis)]);
    assert_eq!(
        got,
        want,
        "{block} clicked on face {face} expected axis={axis} ({}), got {}:\n{}",
        describe(want),
        describe(got),
        show(&a.events_since(mark))
    );
    s.fixture_block(target, "air", &[]).await;
    s.fixture_block(support, "air", &[]).await;
}

fn opposite_face(face: u8) -> u8 {
    match face {
        DOWN => UP,
        UP => DOWN,
        NORTH => SOUTH,
        SOUTH => NORTH,
        WEST => EAST,
        _ => WEST,
    }
}

async fn assert_single_pillar_all_axes(block: &str) {
    let (s, a, y) = setup_controlled(block).await;
    // Place at [2, y+1, 0] so DOWN/UP/N/S/E/W supports never collide with player or ground.
    let target = [2, y + 1, 0];
    let cases = [
        (EAST, "x"),
        (WEST, "x"),
        (UP, "y"),
        (DOWN, "y"),
        (SOUTH, "z"),
        (NORTH, "z"),
    ];
    for (idx, (face, axis)) in cases.into_iter().enumerate() {
        let support = rel(target, opposite_face(face));
        s.fixture_block(target, "air", &[]).await;
        s.fixture_block(support, "stone", &[]).await;
        s.tick(1).await;
        let mark = a.mark();
        use_on(&a, support, face, face_center(face), idx as i32 + 1);
        s.settle().await;
        s.tick(1).await;
        let got = block_at(&a, target);
        let want = vanilla::state(block, &[("axis", axis)]);
        assert_eq!(
            got,
            want,
            "{block} face={face} expected axis={axis}, got {}:\n{}",
            describe(got),
            show(&a.events_since(mark))
        );
        s.fixture_block(target, "air", &[]).await;
        s.fixture_block(support, "air", &[]).await;
    }
    a.assert_healthy();
}

async fn clear_placed_block(
    s: &Server,
    a: &Client,
    target: [i32; 3],
    next_name: &str,
    seq: &mut i32,
) {
    // Container/block-entity blocks reject `edit_terrain` (`FeatureDisabled`), so
    // inspect what is CURRENTLY at `target` and mine it with the right tool & ticks.
    let cur = describe(block_at(a, target));
    let cur_base = cur.split('[').next().unwrap_or(cur.as_str());
    if cur_base == "air" {
        return;
    }
    if matches!(
        cur_base,
        "chest"
            | "trapped_chest"
            | "ender_chest"
            | "furnace"
            | "smoker"
            | "blast_furnace"
            | "dispenser"
            | "dropper"
            | "barrel"
    ) {
        let (tool, wait_ticks) = match cur_base {
            "chest" | "trapped_chest" | "barrel" => ("diamond_axe", 15),
            "ender_chest" => ("diamond_pickaxe", 90),
            _ => ("diamond_pickaxe", 25),
        };
        s.fixture_inventory(a, &[(37, tool, 1), (36, next_name, 64)])
            .await;
        a.send(out::set_carried_item(1));
        s.settle().await;
        a.send(out::player_action(
            out::START_DESTROY_BLOCK,
            target,
            UP as u8,
            *seq,
        ));
        *seq += 1;
        s.settle().await;
        s.tick(wait_ticks).await;
        a.send(out::player_action(
            out::STOP_DESTROY_BLOCK,
            target,
            UP as u8,
            *seq,
        ));
        *seq += 1;
        s.settle().await;
        s.tick(1).await;
        a.send(out::set_carried_item(0));
        s.settle().await;
    } else {
        s.fixture_block(target, "air", &[]).await;
    }
}

async fn assert_directional_all_yaws(name: &str, rule: FacingRule, needs_solid_below: bool) {
    let (s, a, y) = setup_controlled(name).await;
    let target = [2, y, 0];
    let support = [2, y - 1, 0];
    if needs_solid_below {
        s.fixture_block(support, "stone", &[]).await;
    }
    let yaws: &[(f32, f32, &str)] = match rule {
        FacingRule::HorizontalOpposite => &[
            (0.0, 0.0, "north"),
            (90.0, 0.0, "east"),
            (180.0, 0.0, "south"),
            (-90.0, 0.0, "west"),
        ],
        FacingRule::SixWayOpposite => &[
            (0.0, 0.0, "north"),
            (90.0, 0.0, "east"),
            (180.0, 0.0, "south"),
            (-90.0, 0.0, "west"),
            (0.0, -90.0, "down"),
            (0.0, 90.0, "up"),
        ],
        FacingRule::SixWaySame => &[
            (0.0, 0.0, "south"),
            (90.0, 0.0, "west"),
            (180.0, 0.0, "north"),
            (-90.0, 0.0, "east"),
            (0.0, -90.0, "up"),
            (0.0, 90.0, "down"),
        ],
    };
    let mut seq = 1i32;
    for &(yaw, pitch, want_facing) in yaws {
        clear_placed_block(&s, &a, target, name, &mut seq).await;
        set_rot(&s, &a, yaw, pitch).await;
        let mark = a.mark();
        use_on(&a, support, UP, face_center(UP), seq);
        seq += 1;
        s.settle().await;
        s.tick(1).await;
        let got = block_at(&a, target);
        let want = vanilla::state(name, &[("facing", want_facing)]);
        assert_eq!(
            got,
            want,
            "{name} at yaw={yaw} pitch={pitch} expected facing={want_facing} ({}), got {}:\n{}",
            describe(want),
            describe(got),
            show(&a.events_since(mark))
        );
    }
    a.assert_healthy();
}

// ============================================================================
// 1. Full generated-table batch tests (13 tests covering 100% of all tables)
// ============================================================================

/// VANILLA: `world/level/block/RotatedPillarBlock.java` `getStateForPlacement`
/// sets `AXIS = context.getClickedFace().getAxis()`.
/// EXPECT: clicking `EAST` on `[1, y, 0]` places every block in `PILLAR_BLOCKS`
///   at `[2, y, 0]` with `axis=x`.
/// DETECTS: any pillar block missing `axis=x` placement on X-axis faces.
#[tokio::test(start_paused = true)]
async fn all_pillar_blocks_axis_x_on_east_face() {
    let (s, a, y) = setup_controlled("hand").await;
    for (i, &block) in PILLAR_BLOCKS.iter().enumerate() {
        assert_pillar_axis(&s, &a, y, block, EAST, "x", i as i32 + 1).await;
    }
    a.assert_healthy();
}

/// VANILLA: `RotatedPillarBlock.getStateForPlacement`: clicking `UP` yields `axis=y`.
/// EXPECT: every block in `PILLAR_BLOCKS` placed on `UP` has `axis=y`.
/// DETECTS: non-Y default or axis rotation mismatch on vertical clicks.
#[tokio::test(start_paused = true)]
async fn all_pillar_blocks_axis_y_on_up_face() {
    let (s, a, y) = setup_controlled("hand").await;
    for (i, &block) in PILLAR_BLOCKS.iter().enumerate() {
        assert_pillar_axis(&s, &a, y, block, UP, "y", i as i32 + 1).await;
    }
    a.assert_healthy();
}

/// VANILLA: `RotatedPillarBlock.getStateForPlacement`: clicking `SOUTH` yields `axis=z`.
/// EXPECT: every block in `PILLAR_BLOCKS` placed on `SOUTH` has `axis=z`.
/// DETECTS: swapped X/Z axes in pillar placement.
#[tokio::test(start_paused = true)]
async fn all_pillar_blocks_axis_z_on_south_face() {
    let (s, a, y) = setup_controlled("hand").await;
    for (i, &block) in PILLAR_BLOCKS.iter().enumerate() {
        assert_pillar_axis(&s, &a, y, block, SOUTH, "z", i as i32 + 1).await;
    }
    a.assert_healthy();
}

/// VANILLA: `SlabBlock.getStateForPlacement`: clicking a horizontal side face at
/// `cursor_y <= 0.5` places `type=bottom`; `cursor_y > 0.5` places `type=top`.
/// EXPECT: every slab in `SLAB_BLOCKS` places `bottom` at `0.5` and `top` at `0.5f32.next_up()`.
/// DETECTS: missing slab registration, reversed half threshold, or wrong boundary.
#[tokio::test(start_paused = true)]
async fn all_slab_blocks_bottom_at_half_and_top_above_half() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    s.fixture_block(support, "stone", &[]).await;
    let mut seq = 1;
    for &slab in SLAB_BLOCKS {
        s.fixture_inventory(&a, &[(36, slab, 64)]).await;
        for (cursor_y, want_type) in [(0.5f32, "bottom"), (0.5f32.next_up(), "top")] {
            s.fixture_block(target, "air", &[]).await;
            use_on(&a, support, EAST, [1.0, cursor_y, 0.5], seq);
            seq += 1;
            s.settle().await;
            s.tick(1).await;
            let got = block_at(&a, target);
            let want = vanilla::state(slab, &[("type", want_type), ("waterlogged", "false")]);
            assert_eq!(
                got,
                want,
                "{slab} at y={cursor_y:?}: expected {}, got {}",
                describe(want),
                describe(got)
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `SlabBlock.canBeReplaced` + `getStateForPlacement`: clicking `UP` on a
/// `bottom` slab of the same block type combines it into `type=double, waterlogged=false`.
/// EXPECT: every slab in `SLAB_BLOCKS` combines into `type=double`.
/// DETECTS: slab merging failing for particular slab families (copper, wool, concrete, wood).
#[tokio::test(start_paused = true)]
async fn all_slab_blocks_combine_bottom_into_double() {
    let (s, a, y) = setup_controlled("hand").await;
    let target = [2, y, 0];
    for (i, &slab) in SLAB_BLOCKS.iter().enumerate() {
        s.fixture_inventory(&a, &[(36, slab, 64)]).await;
        s.fixture_block(
            target,
            slab,
            &[("type", "bottom"), ("waterlogged", "false")],
        )
        .await;
        use_on(&a, target, UP, face_center(UP), i as i32 + 1);
        s.settle().await;
        s.tick(1).await;
        let got = block_at(&a, target);
        let want = vanilla::state(slab, &[("type", "double"), ("waterlogged", "false")]);
        assert_eq!(
            got,
            want,
            "{slab} double combine: expected {}, got {}",
            describe(want),
            describe(got)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `SlabBlock.getStateForPlacement`: `replacedFluidState.is(Fluids.WATER)`
/// sets `waterlogged=true` when placed inside a water source block.
/// EXPECT: every slab in `SLAB_BLOCKS` placed into `water[level=0]` becomes `waterlogged=true`.
/// DETECTS: waterlogging omitted or cleared on slab placement.
#[tokio::test(start_paused = true)]
async fn all_slab_blocks_waterlogged_in_water_source() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    // Box in target horizontally so water cannot spread away during placement.
    for pos in [support, [3, y, 0], [2, y, -1], [2, y, 1]] {
        s.fixture_block(pos, "stone", &[]).await;
    }
    for (i, &slab) in SLAB_BLOCKS.iter().enumerate() {
        s.fixture_inventory(&a, &[(36, slab, 64)]).await;
        s.fixture_block(target, "water", &[("level", "0")]).await;
        use_on(&a, support, EAST, [1.0, 0.5, 0.5], i as i32 + 1);
        s.settle().await;
        s.tick(1).await;
        let got = block_at(&a, target);
        let want = vanilla::state(slab, &[("type", "bottom"), ("waterlogged", "true")]);
        assert_eq!(
            got,
            want,
            "{slab} waterlogged placement: expected {}, got {}",
            describe(want),
            describe(got)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `StairBlock.getStateForPlacement`: `FACING = context.getHorizontalDirection()`,
/// `HALF = (clickedFace != DOWN && (clickedFace == UP || clickY <= 0.5)) ? BOTTOM : TOP`.
/// EXPECT: every stair in `STAIR_BLOCKS` places `facing=south` (yaw 0), `half=bottom` at `0.5`,
///   and `half=top` at `0.5f32.next_up()`.
/// DETECTS: missing stair placement rules or reversed half/facing on any stair block.
#[tokio::test(start_paused = true)]
async fn all_stair_blocks_half_and_facing() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    s.fixture_block(support, "stone", &[]).await;
    set_rot(&s, &a, 0.0, 0.0).await; // looking SOUTH -> stair facing=south
    let mut seq = 1;
    for &stair in STAIR_BLOCKS {
        s.fixture_inventory(&a, &[(36, stair, 64)]).await;
        for (cursor_y, want_half) in [(0.5f32, "bottom"), (0.5f32.next_up(), "top")] {
            s.fixture_block(target, "air", &[]).await;
            use_on(&a, support, EAST, [1.0, cursor_y, 0.5], seq);
            seq += 1;
            s.settle().await;
            s.tick(1).await;
            let got = block_at(&a, target);
            let want = vanilla::state(
                stair,
                &[
                    ("facing", "south"),
                    ("half", want_half),
                    ("shape", "straight"),
                    ("waterlogged", "false"),
                ],
            );
            assert_eq!(
                got,
                want,
                "{stair} at y={cursor_y:?}: expected {}, got {}",
                describe(want),
                describe(got)
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `StairBlock.getStateForPlacement` sets `WATERLOGGED = replacedFluidState.is(Fluids.WATER)`.
/// EXPECT: every stair in `STAIR_BLOCKS` placed inside `water[level=0]` has `waterlogged=true`.
/// DETECTS: waterlogging missed on stairs.
#[tokio::test(start_paused = true)]
async fn all_stair_blocks_waterlogged_in_water_source() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    for pos in [support, [3, y, 0], [2, y, -1], [2, y, 1]] {
        s.fixture_block(pos, "stone", &[]).await;
    }
    set_rot(&s, &a, 0.0, 0.0).await;
    for (i, &stair) in STAIR_BLOCKS.iter().enumerate() {
        s.fixture_inventory(&a, &[(36, stair, 64)]).await;
        s.fixture_block(target, "water", &[("level", "0")]).await;
        use_on(&a, support, EAST, [1.0, 0.5, 0.5], i as i32 + 1);
        s.settle().await;
        s.tick(1).await;
        let got = block_at(&a, target);
        let want = vanilla::state(
            stair,
            &[
                ("facing", "south"),
                ("half", "bottom"),
                ("shape", "straight"),
                ("waterlogged", "true"),
            ],
        );
        assert_eq!(
            got,
            want,
            "{stair} waterlogged placement: expected {}, got {}",
            describe(want),
            describe(got)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `TrapDoorBlock.getStateForPlacement`: on horizontal side click
/// (`!replacingClickedOnBlock() && clickedFace.getAxis().isHorizontal()`),
/// `FACING = clickedFace` and `HALF = (clickY > 0.5) ? TOP : BOTTOM`.
/// EXPECT: every trapdoor in `TRAPDOOR_BLOCKS` places `facing=east`, `open=false`,
///   `half=bottom` at `0.5` and `half=top` at `0.5f32.next_up()`.
/// DETECTS: trapdoors using player yaw on wall clicks or inverted `> 0.5` boundary.
#[tokio::test(start_paused = true)]
async fn all_trapdoor_blocks_side_half_and_facing() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    s.fixture_block(support, "stone", &[]).await;
    let mut seq = 1;
    for &td in TRAPDOOR_BLOCKS {
        s.fixture_inventory(&a, &[(36, td, 64)]).await;
        for (cursor_y, want_half) in [(0.5f32, "bottom"), (0.5f32.next_up(), "top")] {
            s.fixture_block(target, "air", &[]).await;
            use_on(&a, support, EAST, [1.0, cursor_y, 0.5], seq);
            seq += 1;
            s.settle().await;
            s.tick(1).await;
            let got = block_at(&a, target);
            let want = vanilla::state(
                td,
                &[
                    ("facing", "east"),
                    ("half", want_half),
                    ("open", "false"),
                    ("powered", "false"),
                    ("waterlogged", "false"),
                ],
            );
            assert_eq!(
                got,
                want,
                "{td} at y={cursor_y:?}: expected {}, got {}",
                describe(want),
                describe(got)
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `TrapDoorBlock.getStateForPlacement` sets `WATERLOGGED = replacedFluidState.is(Fluids.WATER)`.
/// EXPECT: every trapdoor in `TRAPDOOR_BLOCKS` placed into `water[level=0]` has `waterlogged=true`.
/// DETECTS: waterlogging missed on trapdoor placement.
#[tokio::test(start_paused = true)]
async fn all_trapdoor_blocks_waterlogged_in_water_source() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    for pos in [support, [3, y, 0], [2, y, -1], [2, y, 1]] {
        s.fixture_block(pos, "stone", &[]).await;
    }
    for (i, &td) in TRAPDOOR_BLOCKS.iter().enumerate() {
        s.fixture_inventory(&a, &[(36, td, 64)]).await;
        s.fixture_block(target, "water", &[("level", "0")]).await;
        use_on(&a, support, EAST, [1.0, 0.5, 0.5], i as i32 + 1);
        s.settle().await;
        s.tick(1).await;
        let got = block_at(&a, target);
        let want = vanilla::state(
            td,
            &[
                ("facing", "east"),
                ("half", "bottom"),
                ("open", "false"),
                ("powered", "false"),
                ("waterlogged", "true"),
            ],
        );
        assert_eq!(
            got,
            want,
            "{td} waterlogged placement: expected {}, got {}",
            describe(want),
            describe(got)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `AbstractFurnaceBlock`, `ChestBlock`, `EnderChestBlock`, `DispenserBlock`,
/// `ObserverBlock`, `PistonBaseBlock`, `DiodeBlock`, `StonecutterBlock`, `BarrelBlock`:
/// horizontal `facing` from player yaw (`0 -> south`, `90 -> west`, `180 -> north`, `-90 -> east`).
/// EXPECT: every block in `DIRECTIONAL_BLOCKS` matches `FacingRule` across all 4 horizontal yaws.
/// DETECTS: missing directional placement, reversed observer facing, or wrong yaw quadrant.
#[tokio::test(start_paused = true)]
async fn all_directional_blocks_four_horizontal_yaws() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [2, y - 1, 0];
    let target = [2, y, 0];
    s.fixture_block(support, "stone", &[]).await;
    let mut seq = 1;
    for spec in DIRECTIONAL_BLOCKS {
        s.fixture_inventory(&a, &[(36, spec.name, 64)]).await;
        let cases = match spec.rule {
            FacingRule::HorizontalOpposite | FacingRule::SixWayOpposite => [
                (0.0f32, "north"),
                (90.0, "east"),
                (180.0, "south"),
                (-90.0, "west"),
            ],
            FacingRule::SixWaySame => [
                (0.0f32, "south"),
                (90.0, "west"),
                (180.0, "north"),
                (-90.0, "east"),
            ],
        };
        for (yaw, want_facing) in cases {
            clear_placed_block(&s, &a, target, spec.name, &mut seq).await;
            set_rot(&s, &a, yaw, 0.0).await;
            use_on(&a, support, UP, face_center(UP), seq);
            seq += 1;
            s.settle().await;
            s.tick(1).await;
            let got = block_at(&a, target);
            let want = vanilla::state(spec.name, &[("facing", want_facing)]);
            assert_eq!(
                got,
                want,
                "{} at yaw={yaw}: expected {}, got {}",
                spec.name,
                describe(want),
                describe(got)
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `DispenserBlock`, `DropperBlock`, `PistonBaseBlock`, `BarrelBlock`,
/// `ObserverBlock`: 6-way `facing` uses `context.getNearestLookingDirection()`
/// (`pitch = -90` -> looking UP, `pitch = 90` -> looking DOWN).
/// EXPECT: `SixWayOpposite` places `down`/`up`; `SixWaySame` (`observer`) places `up`/`down`.
/// DETECTS: 6-way blocks restricted to 4 horizontal directions.
#[tokio::test(start_paused = true)]
async fn all_six_way_directional_blocks_up_and_down_pitch() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [2, y - 1, 0];
    let target = [2, y, 0];
    s.fixture_block(support, "stone", &[]).await;
    let mut seq = 1;
    for spec in DIRECTIONAL_BLOCKS
        .iter()
        .filter(|d| d.rule != FacingRule::HorizontalOpposite)
    {
        s.fixture_inventory(&a, &[(36, spec.name, 64)]).await;
        let cases = match spec.rule {
            FacingRule::SixWayOpposite => [(-90.0f32, "down"), (90.0, "up")],
            FacingRule::SixWaySame => [(-90.0f32, "up"), (90.0, "down")],
            FacingRule::HorizontalOpposite => unreachable!(),
        };
        for (pitch, want_facing) in cases {
            clear_placed_block(&s, &a, target, spec.name, &mut seq).await;
            set_rot(&s, &a, 0.0, pitch).await;
            use_on(&a, support, UP, face_center(UP), seq);
            seq += 1;
            s.settle().await;
            s.tick(1).await;
            let got = block_at(&a, target);
            let want = vanilla::state(spec.name, &[("facing", want_facing)]);
            assert_eq!(
                got,
                want,
                "{} at pitch={pitch}: expected {}, got {}",
                spec.name,
                describe(want),
                describe(got)
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `ChestBlock.getStateForPlacement` & `EnderChestBlock.getStateForPlacement`
/// copy `WATERLOGGED` from `replacedFluidState.is(Fluids.WATER)`.
/// EXPECT: waterloggable directional blocks (`chest`, `trapped_chest`, `ender_chest`)
///   placed inside `water[level=0]` get `waterlogged=true`.
/// DETECTS: chest / ender_chest waterlogging missed during placement.
#[tokio::test(start_paused = true)]
async fn all_waterloggable_directional_blocks_in_water_source() {
    let (s, a, y) = setup_controlled("hand").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    for pos in [support, [3, y, 0], [2, y, -1], [2, y, 1]] {
        s.fixture_block(pos, "stone", &[]).await;
    }
    set_rot(&s, &a, 0.0, 0.0).await;
    let mut seq = 1i32;
    for spec in DIRECTIONAL_BLOCKS.iter().filter(|d| d.waterloggable) {
        clear_placed_block(&s, &a, target, spec.name, &mut seq).await;
        s.fixture_inventory(&a, &[(36, spec.name, 64)]).await;
        s.fixture_block(target, "water", &[("level", "0")]).await;
        use_on(&a, support, EAST, face_center(EAST), seq);
        seq += 1;
        s.settle().await;
        s.tick(1).await;
        let got = block_at(&a, target);
        let want = vanilla::state(spec.name, &[("facing", "north"), ("waterlogged", "true")]);
        assert_eq!(
            got,
            want,
            "{} waterlogged placement: expected {}, got {}",
            spec.name,
            describe(want),
            describe(got)
        );
    }
    a.assert_healthy();
}

// ============================================================================
// 2. Key Pillar Axis Parameterized Tests (12 tests)
// ============================================================================

macro_rules! pillar_tests {
    ($($fn_name:ident => $block:literal),* $(,)?) => {
        $(
            /// VANILLA: `RotatedPillarBlock.java` `getStateForPlacement` sets `AXIS = clickedFace.getAxis()`.
            /// EXPECT: `EAST`/`WEST` -> `axis=x`, `UP`/`DOWN` -> `axis=y`, `SOUTH`/`NORTH` -> `axis=z`.
            /// DETECTS: wrong axis mapping on any of the 6 face clicks.
            #[tokio::test(start_paused = true)]
            async fn $fn_name() {
                assert_single_pillar_all_axes($block).await;
            }
        )*
    };
}

pillar_tests! {
    pillar_axis_oak_log => "oak_log",
    pillar_axis_birch_log => "birch_log",
    pillar_axis_spruce_log => "spruce_log",
    pillar_axis_jungle_log => "jungle_log",
    pillar_axis_acacia_log => "acacia_log",
    pillar_axis_dark_oak_log => "dark_oak_log",
    pillar_axis_mangrove_log => "mangrove_log",
    pillar_axis_cherry_log => "cherry_log",
    pillar_axis_pale_oak_log => "pale_oak_log",
    pillar_axis_quartz_pillar => "quartz_pillar",
    pillar_axis_hay_block => "hay_block",
    pillar_axis_bone_block => "bone_block",
}

// ============================================================================
// 3. Key Directional Facing Parameterized Tests (13 tests)
// ============================================================================

macro_rules! directional_tests {
    ($($fn_name:ident => ($block:literal, $rule:ident, $solid:expr)),* $(,)?) => {
        $(
            /// VANILLA: `getStateForPlacement` computes `FACING` from player look yaw/pitch.
            /// EXPECT: placed `facing` matches `FacingRule::$rule` for every cardinal orientation.
            /// DETECTS: missing or inverted directional placement for `$block`.
            #[tokio::test(start_paused = true)]
            async fn $fn_name() {
                assert_directional_all_yaws($block, FacingRule::$rule, $solid).await;
            }
        )*
    };
}

directional_tests! {
    directional_facing_furnace => ("furnace", HorizontalOpposite, false),
    directional_facing_smoker => ("smoker", HorizontalOpposite, false),
    directional_facing_blast_furnace => ("blast_furnace", HorizontalOpposite, false),
    directional_facing_chest => ("chest", HorizontalOpposite, false),
    directional_facing_trapped_chest => ("trapped_chest", HorizontalOpposite, false),
    directional_facing_ender_chest => ("ender_chest", HorizontalOpposite, false),
    directional_facing_dispenser => ("dispenser", SixWayOpposite, false),
    directional_facing_dropper => ("dropper", SixWayOpposite, false),
    directional_facing_observer => ("observer", SixWaySame, false),
    directional_facing_piston => ("piston", SixWayOpposite, false),
    directional_facing_sticky_piston => ("sticky_piston", SixWayOpposite, false),
    directional_facing_repeater => ("repeater", HorizontalOpposite, true),
    directional_facing_comparator => ("comparator", HorizontalOpposite, true),
}

// ============================================================================
// 4. Slab Edge-Case Tests (4 tests)
// ============================================================================

/// VANILLA: `SlabBlock.getStateForPlacement`: clicking `UP` on a solid block places
/// `type=bottom`, while clicking `DOWN` on an overhead block places `type=top`.
/// EXPECT: `stone_slab` is `type=bottom` on `UP` and `type=top` on `DOWN`.
/// DETECTS: ignoring clicked face when placing slabs vertically.
#[tokio::test(start_paused = true)]
async fn slab_stone_up_places_bottom_and_down_places_top() {
    let (s, a, y) = setup_controlled("stone_slab").await;
    let floor = [2, y - 1, 0];
    let target_b = [2, y, 0];
    s.fixture_block(floor, "stone", &[]).await;
    use_on(&a, floor, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target_b),
        vanilla::state(
            "stone_slab",
            &[("type", "bottom"), ("waterlogged", "false")]
        )
    );

    let ceiling = [2, y + 2, 0];
    let target_t = [2, y + 1, 0];
    s.fixture_block(ceiling, "stone", &[]).await;
    use_on(&a, ceiling, DOWN, face_center(DOWN), 2);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target_t),
        vanilla::state("stone_slab", &[("type", "top"), ("waterlogged", "false")])
    );
    a.assert_healthy();
}

/// VANILLA: `SlabBlock.canBeReplaced` accepts `DOWN` click on a `top` slab and
/// `getStateForPlacement` merges it into `type=double, waterlogged=false`.
/// EXPECT: `cobblestone_slab[type=top, waterlogged=true]` clicked from `DOWN` becomes `double` dry.
/// DETECTS: top-slab merging broken or keeping waterlogged=true.
#[tokio::test(start_paused = true)]
async fn slab_top_waterlogged_combines_from_down_click_into_dry_double() {
    let (s, a, y) = setup_controlled("cobblestone_slab").await;
    let target = [2, y + 1, 0];
    s.fixture_block(
        target,
        "cobblestone_slab",
        &[("type", "top"), ("waterlogged", "true")],
    )
    .await;
    s.tick(1).await;
    use_on(&a, target, DOWN, face_center(DOWN), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "cobblestone_slab",
            &[("type", "double"), ("waterlogged", "false")]
        )
    );
    a.assert_healthy();
}

/// VANILLA: `SlabBlock.canBeReplaced` rejects replacing a `bottom` slab when clicked
/// with a DIFFERENT slab item (places adjacent instead).
/// EXPECT: clicking `UP` on `oak_slab[type=bottom]` while holding `stone_slab` places
///   `stone_slab[type=bottom]` at `y + 1`, leaving `oak_slab` untouched.
/// DETECTS: merging mismatched slab types.
#[tokio::test(start_paused = true)]
async fn slab_mismatched_item_does_not_combine() {
    let (s, a, y) = setup_controlled("stone_slab").await;
    let base = [2, y, 0];
    s.fixture_block(
        base,
        "oak_slab",
        &[("type", "bottom"), ("waterlogged", "false")],
    )
    .await;
    s.tick(1).await;
    use_on(&a, base, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, base),
        vanilla::state("oak_slab", &[("type", "bottom"), ("waterlogged", "false")])
    );
    assert_eq!(
        block_at(&a, [2, y + 1, 0]),
        vanilla::state(
            "stone_slab",
            &[("type", "bottom"), ("waterlogged", "false")]
        )
    );
    a.assert_healthy();
}

/// VANILLA: `SlabBlock.canBeReplaced` accepts horizontal side click with `cursor_y > 0.5`
/// on a `bottom` slab and merges it into `double`.
/// EXPECT: `quartz_slab[type=bottom]` clicked on `WEST` at `y=0.75` becomes `double`.
/// DETECTS: side-face slab merging ignoring half cursor height.
#[tokio::test(start_paused = true)]
async fn slab_bottom_combines_on_side_click_above_half() {
    let (s, a, y) = setup_controlled("quartz_slab").await;
    let target = [2, y, 0];
    s.fixture_block(
        target,
        "quartz_slab",
        &[("type", "bottom"), ("waterlogged", "false")],
    )
    .await;
    s.tick(1).await;
    use_on(&a, target, WEST, [0.0, 0.75, 0.5], 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "quartz_slab",
            &[("type", "double"), ("waterlogged", "false")]
        )
    );
    a.assert_healthy();
}

// ============================================================================
// 5. Stair Facing, Half, Corner Shapes & Waterlogging Tests (8 tests)
// ============================================================================

/// VANILLA: `StairBlock.getStateForPlacement`: `FACING = context.getHorizontalDirection()`.
/// EXPECT: `oak_stairs` faces `south` at yaw 0, `west` at 90, `north` at 180, `east` at -90.
/// DETECTS: stairs using `.getOpposite()` instead of player look direction.
#[tokio::test(start_paused = true)]
async fn stair_oak_four_horizontal_yaws() {
    let (s, a, y) = setup_controlled("oak_stairs").await;
    let support = [2, y - 1, 0];
    let target = [2, y, 0];
    s.fixture_block(support, "stone", &[]).await;
    for (idx, &(yaw, want_facing)) in [
        (0.0f32, "south"),
        (90.0, "west"),
        (180.0, "north"),
        (-90.0, "east"),
    ]
    .iter()
    .enumerate()
    {
        s.fixture_block(target, "air", &[]).await;
        set_rot(&s, &a, yaw, 0.0).await;
        use_on(&a, support, UP, face_center(UP), idx as i32 + 1);
        s.settle().await;
        s.tick(1).await;
        assert_eq!(
            block_at(&a, target),
            vanilla::state(
                "oak_stairs",
                &[
                    ("facing", want_facing),
                    ("half", "bottom"),
                    ("shape", "straight"),
                    ("waterlogged", "false"),
                ],
            )
        );
    }
    a.assert_healthy();
}

/// VANILLA: `StairBlock.getStateForPlacement`: `HALF` is `BOTTOM` on `UP` or side `y <= 0.5`,
/// `TOP` on `DOWN` or side `y > 0.5`.
/// EXPECT: `cobblestone_stairs` on `DOWN` face of `[2, y+2, 0]` places `half=top`.
/// DETECTS: `DOWN` face stair placement not setting `half=top`.
#[tokio::test(start_paused = true)]
async fn stair_down_face_click_places_top_half() {
    let (s, a, y) = setup_controlled("cobblestone_stairs").await;
    let ceiling = [2, y + 2, 0];
    let target = [2, y + 1, 0];
    s.fixture_block(ceiling, "stone", &[]).await;
    set_rot(&s, &a, 180.0, 0.0).await;
    use_on(&a, ceiling, DOWN, face_center(DOWN), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "cobblestone_stairs",
            &[
                ("facing", "north"),
                ("half", "top"),
                ("shape", "straight"),
                ("waterlogged", "false"),
            ],
        )
    );
    a.assert_healthy();
}

async fn assert_stair_corner_shape(
    neighbor_offset: [i32; 3],
    neighbor_facing: &str,
    want_shape: &str,
) {
    let (s, a, y) = setup_controlled("oak_stairs").await;
    let target = [2, y, 0];
    let support = [2, y - 1, 0];
    let neighbor = [
        target[0] + neighbor_offset[0],
        target[1] + neighbor_offset[1],
        target[2] + neighbor_offset[2],
    ];
    s.fixture_block(support, "stone", &[]).await;
    s.fixture_block(
        neighbor,
        "oak_stairs",
        &[("facing", neighbor_facing), ("half", "bottom")],
    )
    .await;
    set_rot(&s, &a, 180.0, 0.0).await; // placed stair faces NORTH
    use_on(&a, support, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "oak_stairs",
            &[
                ("facing", "north"),
                ("half", "bottom"),
                ("shape", want_shape),
                ("waterlogged", "false"),
            ],
        )
    );
    a.assert_healthy();
}

/// VANILLA: `StairBlock.getStairsShape`: stair behind (`pos.relative(NORTH)`) facing `WEST`
/// (`north.getCounterClockWise()`) produces `StairsShape.OUTER_LEFT`.
/// EXPECT: `oak_stairs` placed facing `north` gets `shape=outer_left`.
/// DETECTS: missing stair corner shapes or swapped left/right outer corners.
#[tokio::test(start_paused = true)]
async fn stair_shape_outer_left() {
    assert_stair_corner_shape([0, 0, -1], "west", "outer_left").await;
}

/// VANILLA: `StairBlock.getStairsShape`: stair behind (`pos.relative(NORTH)`) facing `EAST`
/// (`north.getClockWise()`) produces `StairsShape.OUTER_RIGHT`.
/// EXPECT: `oak_stairs` placed facing `north` gets `shape=outer_right`.
/// DETECTS: missing or swapped `outer_right` corner shape.
#[tokio::test(start_paused = true)]
async fn stair_shape_outer_right() {
    assert_stair_corner_shape([0, 0, -1], "east", "outer_right").await;
}

/// VANILLA: `StairBlock.getStairsShape`: stair in front (`pos.relative(SOUTH)`) facing `WEST`
/// (`north.getCounterClockWise()`) produces `StairsShape.INNER_LEFT`.
/// EXPECT: `oak_stairs` placed facing `north` gets `shape=inner_left`.
/// DETECTS: missing or swapped `inner_left` corner shape.
#[tokio::test(start_paused = true)]
async fn stair_shape_inner_left() {
    assert_stair_corner_shape([0, 0, 1], "west", "inner_left").await;
}

/// VANILLA: `StairBlock.getStairsShape`: stair in front (`pos.relative(SOUTH)`) facing `EAST`
/// (`north.getClockWise()`) produces `StairsShape.INNER_RIGHT`.
/// EXPECT: `oak_stairs` placed facing `north` gets `shape=inner_right`.
/// DETECTS: missing or swapped `inner_right` corner shape.
#[tokio::test(start_paused = true)]
async fn stair_shape_inner_right() {
    assert_stair_corner_shape([0, 0, 1], "east", "inner_right").await;
}

/// VANILLA: `StairBlock.getStairsShape` only joins stairs with the SAME `HALF`.
/// EXPECT: placing `oak_stairs[half=bottom]` behind `oak_stairs[half=top, facing=west]`
///   keeps `shape=straight`.
/// DETECTS: corner-joining stairs across mismatched `top`/`bottom` halves.
#[tokio::test(start_paused = true)]
async fn stair_does_not_corner_with_opposite_half() {
    let (s, a, y) = setup_controlled("oak_stairs").await;
    let target = [2, y, 0];
    let support = [2, y - 1, 0];
    s.fixture_block(support, "stone", &[]).await;
    s.fixture_block(
        [2, y, -1],
        "oak_stairs",
        &[("facing", "west"), ("half", "top")],
    )
    .await;
    set_rot(&s, &a, 180.0, 0.0).await;
    use_on(&a, support, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "oak_stairs",
            &[
                ("facing", "north"),
                ("half", "bottom"),
                ("shape", "straight"),
                ("waterlogged", "false"),
            ],
        )
    );
    a.assert_healthy();
}

/// VANILLA: `StairBlock.getStateForPlacement` sets `waterlogged=true` in `water[level=0]`.
/// EXPECT: `stone_stairs` placed inside `water[level=0]` has `waterlogged=true`.
/// DETECTS: waterlogging omitted for stone stairs.
#[tokio::test(start_paused = true)]
async fn stair_stone_waterlogged_in_water_source() {
    let (s, a, y) = setup_controlled("stone_stairs").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    for pos in [support, [3, y, 0], [2, y, -1], [2, y, 1]] {
        s.fixture_block(pos, "stone", &[]).await;
    }
    set_rot(&s, &a, 90.0, 0.0).await; // west
    s.fixture_block(target, "water", &[("level", "0")]).await;
    use_on(&a, support, EAST, [1.0, 0.75, 0.5], 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "stone_stairs",
            &[
                ("facing", "west"),
                ("half", "top"),
                ("shape", "straight"),
                ("waterlogged", "true"),
            ],
        )
    );
    a.assert_healthy();
}

// ============================================================================
// 6. Trapdoor Placement & Toggle Tests (4 tests)
// ============================================================================

/// VANILLA: `TrapDoorBlock.getStateForPlacement`: horizontal side click sets
/// `half=bottom` for `cursor_y <= 0.5` and `half=top` for `cursor_y > 0.5`.
/// EXPECT: `oak_trapdoor` at `0.5` is `bottom`, at `0.5f32.next_up()` is `top`.
/// DETECTS: trapdoor `> 0.5` boundary flipped or using `>= 0.5`.
#[tokio::test(start_paused = true)]
async fn trapdoor_oak_side_click_half_boundary() {
    let (s, a, y) = setup_controlled("oak_trapdoor").await;
    let support = [1, y, 0];
    let target = [2, y, 0];
    s.fixture_block(support, "stone", &[]).await;
    for (seq, &(cy, want_half)) in [(0.5f32, "bottom"), (0.5f32.next_up(), "top")]
        .iter()
        .enumerate()
    {
        s.fixture_block(target, "air", &[]).await;
        use_on(&a, support, EAST, [1.0, cy, 0.5], seq as i32 + 1);
        s.settle().await;
        s.tick(1).await;
        assert_eq!(
            block_at(&a, target),
            vanilla::state(
                "oak_trapdoor",
                &[
                    ("facing", "east"),
                    ("half", want_half),
                    ("open", "false"),
                    ("powered", "false"),
                    ("waterlogged", "false"),
                ],
            )
        );
    }
    a.assert_healthy();
}

/// VANILLA: `TrapDoorBlock.getStateForPlacement`: vertical click (`UP` or `DOWN`)
/// sets `FACING = context.getHorizontalDirection().getOpposite()` and `HALF = (UP ? BOTTOM : TOP)`.
/// EXPECT: `oak_trapdoor` on `UP` at yaw 0 gets `facing=north, half=bottom`; on `DOWN` gets `facing=north, half=top`.
/// DETECTS: vertical trapdoor placement using clickedFace or wrong half.
#[tokio::test(start_paused = true)]
async fn trapdoor_oak_up_and_down_face_uses_yaw_opposite() {
    let (s, a, y) = setup_controlled("oak_trapdoor").await;
    let floor = [2, y - 1, 0];
    let ceiling = [2, y + 2, 0];
    s.fixture_block(floor, "stone", &[]).await;
    s.fixture_block(ceiling, "stone", &[]).await;
    set_rot(&s, &a, 0.0, 0.0).await;

    use_on(&a, floor, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, [2, y, 0]),
        vanilla::state(
            "oak_trapdoor",
            &[("facing", "north"), ("half", "bottom"), ("open", "false")],
        )
    );

    use_on(&a, ceiling, DOWN, face_center(DOWN), 2);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, [2, y + 1, 0]),
        vanilla::state(
            "oak_trapdoor",
            &[("facing", "north"), ("half", "top"), ("open", "false")],
        )
    );
    a.assert_healthy();
}

/// VANILLA: `TrapDoorBlock.useWithoutItem`: wooden trapdoors (`canOpenByHand() = true`)
/// cycle `OPEN` on right-click and play `block.wooden_trapdoor.open` / `.close`.
/// `TrapDoorBlock.playSound(player, ...)` (`TrapDoorBlock.java:109-113`) passes
/// the clicking player as `except`.
/// EXPECT: `oak_trapdoor` toggles `open=true` then `open=false` on successive
///   clicks; an observer hears `.open` then `.close`; the clicking player
///   receives neither.
/// DETECTS: trapdoor failing to toggle `open`, missing sound, or the sound
///   echoed to the clicking player.
/// CORRECTION 2026-12-06: previously required the sounds on the clicking player.
#[tokio::test(start_paused = true)]
async fn trapdoor_oak_right_click_toggles_open_and_plays_sound() {
    let (s, a, y) = setup_controlled("hand").await;
    let target = [2, y, 0];
    s.fixture_block(
        target,
        "oak_trapdoor",
        &[("facing", "north"), ("half", "bottom"), ("open", "false")],
    )
    .await;
    s.tick(1).await;
    let o = join_observer(&s, "Listener", [0.5, f64::from(y), 3.5]).await;

    let mark1 = a.mark();
    let om1 = o.mark();
    use_on(&a, target, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "oak_trapdoor",
            &[("facing", "north"), ("half", "bottom"), ("open", "true")],
        )
    );
    let ev1 = o.events_since(om1);
    assert!(
        sounds(&ev1)
            .iter()
            .any(|(_, name, src, _, _, _)| *src == SOURCE_BLOCKS
                && name == "minecraft:block.wooden_trapdoor.open"),
        "observer expected wooden_trapdoor.open:\n{}",
        show(&ev1)
    );
    assert!(
        sounds_named(
            &a.events_since(mark1),
            "minecraft:block.wooden_trapdoor.open"
        )
        .is_empty(),
        "the clicking player is excluded from its own trapdoor sound:\n{}",
        show(&a.events_since(mark1))
    );

    let mark2 = a.mark();
    let om2 = o.mark();
    use_on(&a, target, WEST, face_center(WEST), 2);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "oak_trapdoor",
            &[("facing", "north"), ("half", "bottom"), ("open", "false")],
        )
    );
    let ev2 = o.events_since(om2);
    assert!(
        sounds(&ev2)
            .iter()
            .any(|(_, name, src, _, _, _)| *src == SOURCE_BLOCKS
                && name == "minecraft:block.wooden_trapdoor.close"),
        "observer expected wooden_trapdoor.close:\n{}",
        show(&ev2)
    );
    assert!(
        sounds_named(
            &a.events_since(mark2),
            "minecraft:block.wooden_trapdoor.close"
        )
        .is_empty(),
        "the clicking player is excluded from its own trapdoor sound:\n{}",
        show(&a.events_since(mark2))
    );
    o.assert_healthy();
    a.assert_healthy();
}

/// VANILLA: `TrapDoorBlock.useWithoutItem` checks `if (!this.type.canOpenByHand()) return PASS;`:
/// `BlockSetType.IRON` has `canOpenByHand = false`.
/// EXPECT: clicking `iron_trapdoor` with hand keeps `open=false`.
/// DETECTS: iron trapdoors erroneously opening on hand-click.
#[tokio::test(start_paused = true)]
async fn trapdoor_iron_cannot_be_opened_by_hand() {
    let (s, a, y) = setup_controlled("hand").await;
    let target = [2, y, 0];
    s.fixture_block(
        target,
        "iron_trapdoor",
        &[("facing", "north"), ("half", "bottom"), ("open", "false")],
    )
    .await;
    s.tick(1).await;
    use_on(&a, target, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(&a, target),
        vanilla::state(
            "iron_trapdoor",
            &[("facing", "north"), ("half", "bottom"), ("open", "false")],
        )
    );
    a.assert_healthy();
}
