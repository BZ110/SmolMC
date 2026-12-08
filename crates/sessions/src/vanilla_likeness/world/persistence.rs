use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static SAVE_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempSaveDir(PathBuf);
impl TempSaveDir {
    fn new(tag: &str) -> Self {
        let n = SAVE_SEQ.fetch_add(1, Relaxed);
        let dir =
            std::env::temp_dir().join(format!("smolmc_vl_save_{tag}_{}_{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp save dir");
        Self(dir)
    }
}
impl Drop for TempSaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn click(client: &Client, window: i32, state: i32, slot: i16, button: i8, input: i32) {
    client.send(out::container_click(
        window,
        state,
        slot,
        button,
        input,
        &[],
        None,
    ));
}

/// VANILLA: `world/level/chunk/storage/SerializableChunkData.java` +
/// `LevelStorageSource`: block placements and breaks persist across save and
/// server restart.
/// PATH: place/break blocks → save checkpoint → restart server on save dir →
///   rejoin → initial chunk + block edits.
/// EXPECT: placed `stone`, placed `torch`, and broken `grass_block` retain
///   their exact states after restart.
/// DETECTS: lost terrain edits, stale base terrain overwriting saved chunks.
/// LIMITS: uses `WorldSave::checkpoint` + `Server::start_with_save`.
#[tokio::test(start_paused = true)]
async fn placed_and_broken_blocks_persist_across_restart() {
    let dir = TempSaveDir::new("blocks");
    let stone_pos = [2, 64, 0];
    let torch_pos = [2, 65, 0];
    let broken_pos = [3, 63, 0];
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Builder").await;
        s.fixture_inventory(&a, &[(36, "stone", 1), (37, "torch", 1)])
            .await;
        a.move_to([0.5, 64.0, 0.5], true);
        s.tick(1).await;
        // Place stone on top of [2, 63, 0].
        a.send(out::use_item_on(
            0,
            [2, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
        s.settle().await;
        s.until(&a, 8, "stone placed", |st| {
            st.block(stone_pos) == Some(vanilla::default_state("stone"))
        })
        .await;
        // Place torch on top of the stone.
        a.send(out::set_carried_item(1));
        s.settle().await;
        a.send(out::use_item_on(0, stone_pos, 1, [0.5, 1.0, 0.5], false, 2));
        s.settle().await;
        s.until(&a, 8, "torch placed", |st| {
            st.block(torch_pos) == Some(vanilla::default_state("torch"))
        })
        .await;
        // Break grass_block at [3, 63, 0] with a diamond shovel:
        // getDestroyProgress = 8 / 0.6 / 30 = 0.444 per tick, so STOP after 2
        // ticks gives (2 + 1) * 0.444 >= 0.7 (`ServerPlayerGameMode`). START
        // alone does not break it (0.444 < 1).
        s.fixture_inventory(&a, &[(36, "diamond_shovel", 1)]).await;
        a.send(out::set_carried_item(0));
        s.settle().await;
        a.send(out::player_action(
            out::START_DESTROY_BLOCK,
            broken_pos,
            1,
            3,
        ));
        s.settle().await;
        s.tick(2).await;
        a.send(out::player_action(
            out::STOP_DESTROY_BLOCK,
            broken_pos,
            1,
            4,
        ));
        s.settle().await;
        s.until(&a, 8, "grass broken", |st| st.block(broken_pos) == Some(0))
            .await;

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Builder").await;
    assert_eq!(
        a2.st().block(stone_pos),
        Some(vanilla::default_state("stone")),
        "stone must persist"
    );
    assert_eq!(
        a2.st().block(torch_pos),
        Some(vanilla::default_state("torch")),
        "torch must persist"
    );
    assert_eq!(
        a2.st().block(broken_pos),
        Some(0),
        "broken grass_block must remain air"
    );
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `ChestBlockEntity.saveAdditional` / `loadAdditional` persists chest
/// inventory slots across server restarts.
/// EXPECT: depositing 12 cobblestone into slot 0 of a placed chest persists
///   across checkpoint and restart.
/// DETECTS: lost container contents, chest block reverted to empty container.
#[tokio::test(start_paused = true)]
async fn chest_contents_persist_across_restart() {
    let dir = TempSaveDir::new("chest");
    let chest_pos = [2, 64, 0];
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Keeper").await;
        s.fixture_inventory(&a, &[(36, "chest", 1), (9, "cobblestone", 12)])
            .await;
        a.move_to([0.5, 64.0, 0.5], true);
        s.tick(1).await;
        a.send(out::use_item_on(
            0,
            [2, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
        s.settle().await;
        s.until(&a, 8, "chest placed", |st| {
            st.block(chest_pos)
                .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
        })
        .await;
        a.send(out::use_item_on(0, chest_pos, 4, [0.0, 0.5, 0.5], false, 2));
        s.until(&a, 8, "chest opened", |st| {
            st.window
                .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
                && st.window_items.len() == 63
        })
        .await;
        let (win, state_id) = {
            let st = a.st();
            (st.window.unwrap().0, st.window_state)
        };
        click(&a, win, state_id, 27, 0, out::PICKUP);
        s.settle().await;
        let state_id = a.st().window_state;
        click(&a, win, state_id, 0, 0, out::PICKUP);
        s.settle().await;
        a.send(out::container_close(win));
        s.settle().await;
        assert_eq!(a.st().window_items[0].count, 12);

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Keeper").await;
    a2.send(out::use_item_on(0, chest_pos, 4, [0.0, 0.5, 0.5], false, 1));
    s2.until(&a2, 8, "chest reopened after restart", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
            && st.window_items.len() == 63
    })
    .await;
    let slot0 = a2.st().window_items[0].clone();
    assert_eq!(
        (slot0.name(), slot0.count),
        ("cobblestone", 12),
        "chest slot 0 after restart"
    );
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `AbstractFurnaceBlockEntity.saveAdditional` / `loadAdditional`
/// persists input, fuel, result, and remaining burn/cook times across restarts.
/// EXPECT: smelting `raw_iron` with `coal` for 20 ticks, checkpointing, and
///   restarting preserves the active burn/cook state and items.
/// DETECTS: furnace resetting fuel/cook progress or losing items on restart.
#[tokio::test(start_paused = true)]
async fn furnace_contents_and_burn_state_persist_across_restart() {
    let dir = TempSaveDir::new("furnace");
    let furn_pos = [2, 64, 0];
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Smelter").await;
        s.fixture_inventory(
            &a,
            &[(36, "furnace", 1), (9, "raw_iron", 2), (10, "coal", 1)],
        )
        .await;
        a.move_to([0.5, 64.0, 0.5], true);
        s.tick(1).await;
        a.send(out::use_item_on(
            0,
            [2, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
        s.settle().await;
        s.until(&a, 8, "furnace placed", |st| {
            st.block(furn_pos)
                .is_some_and(|id| vanilla::describe_state(id).starts_with("furnace["))
        })
        .await;
        a.send(out::use_item_on(0, furn_pos, 4, [0.0, 0.5, 0.5], false, 2));
        s.until(&a, 8, "furnace opened", |st| {
            st.window
                .is_some_and(|(_, m)| m == vanilla::menu("furnace"))
                && st.window_items.len() == 39
        })
        .await;
        let win = a.st().window.unwrap().0;
        // FurnaceMenu: 0=input, 1=fuel, 2=result, 3..30=main(9..36). So slot 9 -> 3, slot 10 -> 4.
        let st_id = a.st().window_state;
        click(&a, win, st_id, 3, 0, out::PICKUP);
        s.settle().await;
        let st_id = a.st().window_state;
        click(&a, win, st_id, 0, 0, out::PICKUP);
        s.settle().await;
        let st_id = a.st().window_state;
        click(&a, win, st_id, 4, 0, out::PICKUP);
        s.settle().await;
        let st_id = a.st().window_state;
        click(&a, win, st_id, 1, 0, out::PICKUP);
        s.settle().await;
        s.tick(20).await;
        a.send(out::container_close(win));
        s.settle().await;

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Smelter").await;
    a2.send(out::use_item_on(0, furn_pos, 4, [0.0, 0.5, 0.5], false, 1));
    s2.until(&a2, 8, "furnace reopened after restart", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("furnace"))
            && st.window_items.len() == 39
    })
    .await;
    s2.tick(2).await;
    let st = a2.st();
    assert_eq!(
        st.window_items[0].name(),
        "raw_iron",
        "furnace input persisted"
    );
    let lit_left = st.window_data.get(&0).copied().unwrap_or(0);
    let cook = st.window_data.get(&2).copied().unwrap_or(0);
    assert!(
        lit_left > 0,
        "furnace burn time must persist (lit_left={lit_left}, data={:?})",
        st.window_data
    );
    assert!(
        cook > 0,
        "furnace cook progress must persist (cook={cook}, data={:?})",
        st.window_data
    );
    drop(st);
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `ServerPlayer.addAdditionalSaveData` / `PlayerDataStorage.save`
/// persists inventory, health, food, and saturation per player UUID.
/// EXPECT: rejoining with the same player UUID restores modified inventory and
///   vitals (`health=12.0, food=14, saturation=2.5`).
/// DETECTS: player data reset to default/starter kit or full vitals on restart.
#[tokio::test(start_paused = true)]
async fn player_inventory_and_vitals_persist_across_restart() {
    let dir = TempSaveDir::new("player");
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Traveler").await;
        s.fixture_inventory(&a, &[(36, "diamond", 7), (45, "shield", 1)])
            .await;
        s.fixture_vitals(&a, 12.0, 14, 2.5, 0.0).await;
        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Traveler").await;
    s2.tick(1).await;
    let st = a2.st();
    assert_eq!(
        (st.inventory[36].name(), st.inventory[36].count),
        ("diamond", 7)
    );
    assert_eq!(
        (st.inventory[45].name(), st.inventory[45].count),
        ("shield", 1)
    );
    assert_eq!(
        st.health,
        Some((12.0, 14, 2.5)),
        "player vitals must persist"
    );
    drop(st);
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `PrimaryLevelData.dayTime` persists across save/load so world clock
/// resumes at the saved tick rather than resetting to default noon/morning.
/// EXPECT: setting time to `15000` (night), checkpointing, and restarting
///   delivers a `SetTime` clock total >= 15000 on rejoin.
/// DETECTS: day time reset on restart.
#[tokio::test(start_paused = true)]
async fn world_day_time_persists_across_restart() {
    let dir = TempSaveDir::new("time");
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("Keeper").await;
        s.fixture_time(15_000, true).await;
        s.tick(1).await;
        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Keeper").await;
    let ev = a2.events_since(0);
    let clock_ticks = ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
        _ => None,
    });
    assert!(
        clock_ticks.is_some_and(|t| t >= 15_000),
        "expected persisted dayTime >= 15000 in SetTime, got {clock_ticks:?}\n{}",
        fmt_events(&ev)
    );
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `ServerPlayer.respawnConfig` (bed respawn position) persists across
/// restart (`ServerPlayer.addAdditionalSaveData`).
/// EXPECT: placing a bed at `[6, 64, 0]`, interacting with it to set respawn,
///   checkpointing, restarting, dying, and respawning places the player near
///   `[6, 64, 0]` rather than `[0.5, 64.0, 0.5]`.
/// DETECTS: lost bed respawn point across restart.
#[tokio::test(start_paused = true)]
async fn bed_respawn_point_persists_across_restart() {
    let dir = TempSaveDir::new("bed");
    let bed_pos = [6, 64, 0];
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Sleeper").await;
        s.fixture_inventory(&a, &[(36, "white_bed", 1)]).await;
        a.move_to([4.5, 64.0, 0.5], true);
        s.tick(1).await;
        a.send(out::use_item_on(
            0,
            [6, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
        s.settle().await;
        s.until(&a, 8, "white_bed placed", |st| {
            st.block(bed_pos)
                .is_some_and(|id| vanilla::describe_state(id).starts_with("white_bed["))
        })
        .await;
        a.send(out::use_item_on(
            0,
            bed_pos,
            1,
            [0.5, 0.5625, 0.5],
            false,
            2,
        ));
        s.settle().await;
        s.tick(2).await;
        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Sleeper").await;
    // Die via fall damage (climb to y=90 then descend in 2-block steps to y=64).
    let mut y = 64.0_f64;
    while y < 90.0 {
        y = (y + 4.0).min(90.0);
        a2.send_all(vec![
            out::move_pos([0.5, y, 0.5], false),
            out::client_tick_end(),
        ]);
        s2.tick(1).await;
    }
    while y > 64.0 {
        y = (y - 2.0).max(64.0);
        a2.send_all(vec![
            out::move_pos([0.5, y, 0.5], y <= 64.0),
            out::client_tick_end(),
        ]);
        s2.tick(1).await;
    }
    s2.until(&a2, 10, "player died from fall", |st| {
        st.health.is_some_and(|h| h.0 <= 0.0)
    })
    .await;
    let mark = a2.mark();
    a2.send(out::client_command(0)); // PERFORM_RESPAWN
    s2.until(&a2, 20, "respawn teleport", |st| {
        st.events[mark..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    })
    .await;
    let pos = a2.position();
    assert!(
        (pos[0] - 6.5).abs() <= 2.5 && (pos[2] - 0.5).abs() <= 2.5,
        "expected respawn near bed [6.5, 64.x, 0.5], got {pos:?}"
    );
    a2.assert_healthy();
    s2.shutdown().await;
}
