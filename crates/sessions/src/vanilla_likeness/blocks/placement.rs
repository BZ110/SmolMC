use super::util::*;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;

/// VANILLA: `world/level/block/SlabBlock.java` `getStateForPlacement`.
/// PATH: UseItemOn → BlockItem.place → placement context at the adjacent
/// cell. A horizontal click at relative y <= 0.5 is bottom; above is top.
/// EXPECT: exactly 0.5 is bottom, the next f32 is top. The hit coordinates
/// are transmitted as float offsets (`FriendlyByteBuf.writeBlockHitResult`).
/// DETECTS: boundary comparison flipped, top chosen arbitrarily, or using
/// a float approximation that collapses the immediately adjacent values.
async fn slab_at_side(height: f32, half: &str) {
    let (server, client) = setup("oak_slab").await;
    let support = [1, 64, 0];
    let slab = rel(support, EAST);
    server.fixture_block(support, "stone", &[]).await;
    server.tick(1).await;
    let mark = client.mark();
    use_on(&client, support, EAST, [1.0, height, 0.5], 1);
    server.settle().await;
    server.tick(1).await;
    let expected = vanilla::state("oak_slab", &[("type", half), ("waterlogged", "false")]);
    assert_eq!(
        block_at(&client, slab),
        expected,
        "side placement at y={height:?}:\n{}",
        show(&client.events_since(mark))
    );
    client.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn slab_side_click_at_half_places_bottom() {
    slab_at_side(0.5, "bottom").await;
}

#[tokio::test(start_paused = true)]
async fn slab_side_click_one_float_above_half_places_top() {
    slab_at_side(0.5f32.next_up(), "top").await;
}

/// VANILLA: `SlabBlock.canBeReplaced` accepts an UP click on a bottom slab
/// when the held item is that slab. `getStateForPlacement` writes DOUBLE
/// in the same cell and clears WATERLOGGED.
/// EXPECT: waterlogged bottom becomes a dry double, with the above cell
/// left air. This setup has no independent water source in that cell.
/// DETECTS: replacing the cell above, preserving water in a double slab,
/// or blocking combination of a waterlogged slab.
#[tokio::test(start_paused = true)]
async fn combining_waterlogged_bottom_slab_clears_waterlogging() {
    let (server, client) = setup("oak_slab").await;
    server
        .fixture_block(
            P,
            "oak_slab",
            &[("type", "bottom"), ("waterlogged", "true")],
        )
        .await;
    server.tick(1).await;
    let mark = client.mark();
    use_on(&client, P, UP, [0.5, 0.5, 0.5], 1);
    server.settle().await;
    server.tick(1).await;
    let expected = vanilla::state("oak_slab", &[("type", "double"), ("waterlogged", "false")]);
    assert_eq!(
        block_at(&client, P),
        expected,
        "waterlogged slab combination:\n{}",
        show(&client.events_since(mark))
    );
    assert_eq!(block_at(&client, rel(P, UP)), vanilla::default_state("air"));
    client.assert_healthy();
}

/// VANILLA: `StandingAndWallBlockItem.getPlacementState` tries the nearest
/// legal directions. `WallTorchBlock.canSurvive` requires a sturdy face
/// opposite its FACING, and the replacement below is air.
/// EXPECT: a torch attached to the east face of the only support uses
/// `wall_torch[facing=east]`, and the floor below does not change.
/// DETECTS: wall/floor mix-ups and reversed facing.
#[tokio::test(start_paused = true)]
async fn torch_attaches_to_east_face_without_floor_support() {
    let (server, client) = setup("torch").await;
    let support = [1, 65, 0];
    let wall_torch = rel(support, EAST);
    server.fixture_block(support, "stone", &[]).await;
    server.tick(1).await;
    let mark = client.mark();
    use_on(&client, support, EAST, face_center(EAST), 1);
    server.settle().await;
    server.tick(1).await;
    assert_eq!(
        block_at(&client, wall_torch),
        vanilla::state("wall_torch", &[("facing", "east")]),
        "wall support:\n{}",
        show(&client.events_since(mark))
    );
    assert_eq!(
        block_at(&client, rel(wall_torch, DOWN)),
        vanilla::default_state("air")
    );
    client.assert_healthy();
}

/// VANILLA: `world/level/block/FallingBlock.java` `onPlace` schedules a
/// tick after two game ticks. If below is empty, `FallingBlockEntity.fall`
/// replaces the origin with the fluid state and spawns the original state.
/// EXPECT: the block exists after one tick, and at tick two it becomes air
/// with one FallingBlock AddEntity that carries its original state ID.
/// DETECTS: immediate/delayed conversion, falling entities with default
/// state, and duplicated or missing source blocks.
async fn unsupported_falling_block(block: &str) {
    let (server, client) = setup(block).await;
    let support = [1, 65, 0];
    let origin = rel(support, EAST);
    server.fixture_block(support, "stone", &[]).await;
    server.tick(1).await;
    let mark = client.mark();
    use_on(&client, support, EAST, face_center(EAST), 1);
    server.settle().await;
    let placed = server.now();
    let state = vanilla::default_state(block);
    server.tick(1).await;
    assert_eq!(
        block_at(&client, origin),
        state,
        "{block} still placed after one tick:\n{}",
        show(&client.events_since(mark))
    );
    server.tick(1).await;
    let events = client.events_since(mark);
    let falling: Vec<_> = events
        .iter()
        .filter_map(|event| match event.pkt {
            Cb::AddEntity {
                kind, data, pos, ..
            } if kind == vanilla::entity_type("falling_block") => Some((event.tick, pos, data)),
            _ => None,
        })
        .collect();
    let coords = [
        f64::from(origin[0]) + 0.5,
        f64::from(origin[1]),
        f64::from(origin[2]) + 0.5,
    ];
    assert_eq!(
        falling,
        [(placed + 2, coords, state)],
        "{block} falling entity:\n{}",
        show(&events)
    );
    assert_eq!(block_at(&client, origin), vanilla::default_state("air"));
    client.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn unsupported_sand_becomes_falling_block_after_two_ticks() {
    unsupported_falling_block("sand").await;
}

#[tokio::test(start_paused = true)]
async fn unsupported_gravel_becomes_falling_block_after_two_ticks() {
    unsupported_falling_block("gravel").await;
}
