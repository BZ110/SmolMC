use super::util::*;
use crate::vanilla_likeness::vanilla;

/// VANILLA: `world/level/block/DoorBlock.java`: placing `oak_door` creates both
/// `half=lower` (`[2, 64, 0]`) and `half=upper` (`[2, 65, 0]`). `useWithoutItem`
/// cycles `OPEN` on the door, updating both halves (`open=true` then `false`)
/// and playing `block.wooden_door.open` / `block.wooden_door.close` (`SoundSource.BLOCKS = 4`).
/// `DoorBlock.playSound(player, ...)` (`DoorBlock.java:176, 217-218`) passes
/// the clicking player as `except`, so only other players receive the sound.
/// EXPECT: both halves exist with `open=false`, first click sets both `open=true`
///   and the watcher hears `block.wooden_door.open`, second click sets both
///   `open=false` and the watcher hears `block.wooden_door.close`. The
///   clicking player receives neither sound.
/// DETECTS: single-half doors, desynced upper half open state, missing door
///   sounds, or door sounds echoed to the player who clicked.
/// CORRECTION 2026-12-06: previously required the sounds on the clicking player.
#[tokio::test(start_paused = true)]
async fn oak_door_placement_creates_lower_and_upper_halves_and_right_click_toggles_both() {
    let (s, a, w) = setup_with_watcher("oak_door").await;
    let lower = [2, 64, 0];
    let upper = [2, 65, 0];
    use_on(&a, [2, 63, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;

    let lo_desc = describe(block_at(&a, lower));
    let up_desc = describe(block_at(&a, upper));
    assert!(
        lo_desc.contains("oak_door[")
            && lo_desc.contains("half=lower")
            && lo_desc.contains("open=false"),
        "lower={lo_desc}"
    );
    assert!(
        up_desc.contains("oak_door[")
            && up_desc.contains("half=upper")
            && up_desc.contains("open=false"),
        "upper={up_desc}"
    );

    let mark1 = a.mark();
    let wmark1 = w.mark();
    use_on(&a, lower, WEST, face_center(WEST), 2);
    s.settle().await;
    s.tick(1).await;
    assert!(
        describe(block_at(&a, lower)).contains("open=true"),
        "lower after open"
    );
    assert!(
        describe(block_at(&a, upper)).contains("open=true"),
        "upper after open"
    );
    let ev1 = w.events_since(wmark1);
    assert!(
        sounds(&ev1)
            .iter()
            .any(|(_, name, src, _, _, _)| *src == SOURCE_BLOCKS
                && name == "minecraft:block.wooden_door.open"),
        "watcher expected block.wooden_door.open sound:\n{}",
        show(&ev1)
    );
    assert!(
        sounds_named(&a.events_since(mark1), "minecraft:block.wooden_door.open").is_empty(),
        "the clicking player is excluded from its own door sound:\n{}",
        show(&a.events_since(mark1))
    );

    let mark2 = a.mark();
    let wmark2 = w.mark();
    use_on(&a, upper, WEST, face_center(WEST), 3);
    s.settle().await;
    s.tick(1).await;
    assert!(
        describe(block_at(&a, lower)).contains("open=false"),
        "lower after close"
    );
    assert!(
        describe(block_at(&a, upper)).contains("open=false"),
        "upper after close"
    );
    let ev2 = w.events_since(wmark2);
    assert!(
        sounds(&ev2)
            .iter()
            .any(|(_, name, src, _, _, _)| *src == SOURCE_BLOCKS
                && name == "minecraft:block.wooden_door.close"),
        "watcher expected block.wooden_door.close sound:\n{}",
        show(&ev2)
    );
    assert!(
        sounds_named(&a.events_since(mark2), "minecraft:block.wooden_door.close").is_empty(),
        "the clicking player is excluded from its own door sound:\n{}",
        show(&a.events_since(mark2))
    );
    w.assert_healthy();
    a.assert_healthy();
}

/// VANILLA: `DoorBlock.playerWillDestroy` + `data/minecraft/loot_table/blocks/oak_door.json`:
/// breaking the upper half removes both halves and drops exactly 1 `oak_door` item.
/// EXPECT: mining `[2, 65, 0]` (`oak_door[half=upper]`) with `diamond_axe` sets
///   both `[2, 64, 0]` and `[2, 65, 0]` to air and spawns exactly 1 `oak_door` drop.
/// DETECTS: orphaned lower half or duplicated 2-door drops.
#[tokio::test(start_paused = true)]
async fn breaking_upper_half_of_oak_door_removes_both_and_drops_one_door() {
    let (s, a) = setup("oak_door").await;
    let lower = [2, 64, 0];
    let upper = [2, 65, 0];
    use_on(&a, [2, 63, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;

    s.fixture_inventory(&a, &[(36, "diamond_axe", 1)]).await;
    let mark = a.mark();
    // oak_door hardness 3.0, diamond_axe speed 8.0 -> 8/3/30 = 0.08889/tick -> 8 ticks >= 0.7.
    start(&a, upper, 2);
    s.settle().await;
    s.tick(8).await;
    stop(&a, upper, 3);
    s.settle().await;
    s.tick(3).await;

    assert_eq!(
        block_at(&a, lower),
        0,
        "lower door half must break when upper is mined"
    );
    assert_eq!(block_at(&a, upper), 0, "upper door half must break");
    let ev = a.events_since(mark);
    let drops: Vec<_> = item_drops(&ev)
        .into_iter()
        .filter_map(|(_, _, _, st)| st)
        .collect();
    assert_eq!(
        drops,
        vec![("oak_door".to_string(), 1)],
        "breaking oak_door must drop exactly 1 oak_door:\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/component/BlockTransformers.java:46`: using `wooden_hoe`
/// on `grass_block` or `dirt` (face != DOWN, air above) transforms it to
/// `farmland[moisture=0]`, deals 1 wear damage, and plays `item.hoe.till`
/// (`SoundSource.BLOCKS = 4`).
/// The sound is played by `core/component/BlockTransformer.java:100` as
/// `level.playSound(player, ...)`, so the tilling player is excluded.
/// EXPECT: `[2, 63, 0]` (`grass_block`) becomes `farmland[moisture=0]`,
///   `wooden_hoe` damage becomes `1`, the watcher hears `item.hoe.till`, and
///   the tilling player receives no till sound.
/// DETECTS: missing hoe tilling, missing tool wear, or wrong sound recipients.
/// CORRECTION 2026-12-06: previously required the sound on the tilling player.
#[tokio::test(start_paused = true)]
async fn hoe_tills_dirt_and_grass_into_farmland_with_wear_and_sound() {
    let (s, a, w) = setup_with_watcher("wooden_hoe").await;
    let target = [2, 63, 0];
    let mark = a.mark();
    let wmark = w.mark();
    use_on(&a, target, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;

    let ev = a.events_since(mark);
    assert_eq!(
        block_at(&a, target),
        vanilla::state("farmland", &[("moisture", "0")]),
        "grass_block tilled to farmland[moisture=0]:\n{}",
        show(&ev)
    );
    let tool = held(&a);
    assert_eq!(
        (tool.name(), tool.damage()),
        ("wooden_hoe", Some(1)),
        "hoe must take 1 durability wear"
    );
    let wev = w.events_since(wmark);
    assert!(
        sounds(&wev)
            .iter()
            .any(|(_, name, src, _, _, _)| *src == SOURCE_BLOCKS
                && name == "minecraft:item.hoe.till"),
        "watcher expected item.hoe.till sound:\n{}",
        show(&wev)
    );
    assert!(
        sounds_named(&ev, "minecraft:item.hoe.till").is_empty(),
        "the tilling player is excluded from its own till sound:\n{}",
        show(&ev)
    );
    w.assert_healthy();
    a.assert_healthy();
}

/// VANILLA: `world/item/BoneMealItem.java` + `CropBlock.java` (`getBonemealAgeIncrease`
/// = `2..=5`): bonemealing `wheat[age=0]` increases `age` to `2..=5`, consumes 1
/// `bone_meal`, and emits `LevelEvent 1505` (`PARTICLES_AND_SOUND_PLANT_GROWTH`).
/// EXPECT: wheat age is in `2..=5`, `bone_meal` count drops by 1, and
///   `LevelEvent { kind: 1505 }` is sent.
/// DETECTS: missing bonemeal growth, wrong age range, missing consumption or level event 1505.
#[tokio::test(start_paused = true)]
async fn bonemeal_on_wheat_advances_age_emits_level_event_1505_and_consumes() {
    let (s, a) = setup("bone_meal").await;
    s.fixture_inventory(&a, &[(36, "bone_meal", 3)]).await;
    s.fixture_block([2, 63, 0], "farmland", &[("moisture", "0")])
        .await;
    s.fixture_block([2, 64, 0], "wheat", &[("age", "0")]).await;
    s.tick(1).await;

    let mark = a.mark();
    use_on(&a, [2, 64, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;

    let ev = a.events_since(mark);
    let state_desc = describe(block_at(&a, [2, 64, 0]));
    let age_ok = (2..=5).any(|age| state_desc == format!("wheat[age={age}]"));
    assert!(
        age_ok,
        "expected wheat[age=2..=5] after bonemeal, got {state_desc}"
    );
    assert_eq!(held(&a).count, 2, "one bone_meal consumed");
    assert!(
        !level_events(&ev, 1505).is_empty(),
        "expected LevelEvent 1505 (plant growth):\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `SaplingBlock.advanceTree`: bonemealing `oak_sapling[stage=0]`
/// advances `stage` to `1` (or with 45% roll per use, repeatedly bonemealing
/// grows an `oak_log` trunk).
/// EXPECT: applying up to 16 `bone_meal` uses to `oak_sapling[stage=0]` grows
///   an `oak_log` at `[2, 64, 0]` (and `oak_leaves` canopy above).
/// DETECTS: saplings never growing or failing to advance stage on bonemeal.
#[tokio::test(start_paused = true)]
async fn bonemeal_on_oak_sapling_grows_tree() {
    let (s, a) = setup("bone_meal").await;
    s.fixture_inventory(&a, &[(36, "bone_meal", 16)]).await;
    s.fixture_block([2, 64, 0], "oak_sapling", &[("stage", "0")])
        .await;
    s.tick(1).await;

    for seq in 1..=16 {
        if block_at(&a, [2, 64, 0]) == vanilla::default_state("oak_log") {
            break;
        }
        use_on(&a, [2, 64, 0], UP, face_center(UP), seq);
        s.settle().await;
        s.tick(1).await;
    }
    assert_eq!(
        block_at(&a, [2, 64, 0]),
        vanilla::default_state("oak_log"),
        "expected oak_sapling to grow into oak_log trunk within 16 bonemeal uses, got {}",
        describe(block_at(&a, [2, 64, 0]))
    );
    a.assert_healthy();
}
