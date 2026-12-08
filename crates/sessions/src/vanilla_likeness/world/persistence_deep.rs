use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Server, Spec};
use crate::vanilla_likeness::vanilla::{self, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static SAVE_DEEP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempSaveDir(PathBuf);
impl TempSaveDir {
    fn new(tag: &str) -> Self {
        let n = SAVE_DEEP_SEQ.fetch_add(1, Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "smolmc_vl_pdeep_{tag}_{}_{}",
            std::process::id(),
            n
        ));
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

fn read_light_mask(r: &mut Rd<'_>) -> u64 {
    let bits = OVERWORLD_SECTIONS + 2;
    let len = usize::try_from(r.varint().unwrap()).unwrap();
    assert!(len <= bits.div_ceil(8), "invalid light mask length {len}");
    let mut bytes = [0u8; 8];
    bytes[..len].copy_from_slice(r.take(len).unwrap());
    u64::from_le_bytes(bytes)
}

fn read_light_layers<'a>(r: &mut Rd<'a>, mask: u64) -> Vec<&'a [u8]> {
    let count = r.varint().unwrap();
    assert_eq!(count as u32, mask.count_ones(), "light layer count vs mask");
    (0..count)
        .map(|_| {
            assert_eq!(r.varint().unwrap(), 2048);
            r.take(2048).unwrap()
        })
        .collect()
}

fn block_light_nibble(layer: &[u8], [x, y, z]: [usize; 3]) -> u8 {
    let idx = (y << 8) | (z << 4) | x;
    (layer[idx / 2] >> (4 * (idx % 2))) & 0x0f
}

/// VANILLA: `PlayerDataStorage.save` / `load` (`PlayerDataStorage.java:35-116`)
/// stores each player's inventory (armor, main, hotbar, offhand) keyed by UUID.
/// EXPECT: two players with distinct armor, hotbar, main, and offhand items
///   retain their own independent inventories across checkpoint and restart.
/// DETECTS: cross-player inventory bleed, lost armor/offhand slots on save/load.
#[tokio::test(start_paused = true)]
async fn two_players_inventories_with_armor_and_offhand_persist_independently_by_uuid() {
    let dir = TempSaveDir::new("two_inv");
    let (uuid_a, uuid_b);
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("PlayerA").await;
        let b = s.join("PlayerB").await;
        uuid_a = a.uuid();
        uuid_b = b.uuid();
        assert_ne!(uuid_a, uuid_b);

        s.fixture_inventory(
            &a,
            &[
                (5, "diamond_helmet", 1),
                (6, "iron_chestplate", 1),
                (36, "diamond_sword", 1),
                (45, "shield", 1),
            ],
        )
        .await;
        s.fixture_inventory(
            &b,
            &[
                (8, "golden_boots", 1),
                (9, "arrow", 12),
                (36, "bow", 1),
                (45, "torch", 7),
            ],
        )
        .await;

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        drop(b);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    // Rejoin in the same connection order so harness assigns matching UUIDs.
    let a2 = s2.join("PlayerA").await;
    let b2 = s2.join("PlayerB").await;
    assert_eq!(a2.uuid(), uuid_a);
    assert_eq!(b2.uuid(), uuid_b);
    s2.tick(1).await;

    let sta = a2.st();
    assert_eq!(
        (sta.inventory[5].name(), sta.inventory[5].count),
        ("diamond_helmet", 1)
    );
    assert_eq!(
        (sta.inventory[6].name(), sta.inventory[6].count),
        ("iron_chestplate", 1)
    );
    assert_eq!(
        (sta.inventory[36].name(), sta.inventory[36].count),
        ("diamond_sword", 1)
    );
    assert_eq!(
        (sta.inventory[45].name(), sta.inventory[45].count),
        ("shield", 1)
    );
    assert!(sta.inventory[9].is_empty());
    drop(sta);

    let stb = b2.st();
    assert_eq!(
        (stb.inventory[8].name(), stb.inventory[8].count),
        ("golden_boots", 1)
    );
    assert_eq!(
        (stb.inventory[9].name(), stb.inventory[9].count),
        ("arrow", 12)
    );
    assert_eq!(
        (stb.inventory[36].name(), stb.inventory[36].count),
        ("bow", 1)
    );
    assert_eq!(
        (stb.inventory[45].name(), stb.inventory[45].count),
        ("torch", 7)
    );
    assert!(stb.inventory[5].is_empty());
    drop(stb);

    a2.assert_healthy();
    b2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `ServerPlayer.addAdditionalSaveData` / `readAdditionalSaveData`
/// persists health, food, saturation, and experience points/level per UUID.
/// EXPECT: two players with distinct vitals and XP (`A`: 11 HP, 10 XP; `B`: 17 HP,
///   25 XP) retain their exact independent values across restart.
/// DETECTS: lost XP levels/progress or shared/reset vitals across players.
#[tokio::test(start_paused = true)]
async fn two_players_vitals_and_xp_persist_independently_across_restart() {
    let dir = TempSaveDir::new("two_vitals_xp");
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("VitalA").await;
        let b = s.join("VitalB").await;
        s.fixture_vitals(&a, 11.0, 13, 1.5, 0.0).await;
        s.fixture_vitals(&b, 17.0, 19, 4.0, 0.0).await;
        s.service
            .invoke_command("xp add VitalA 10 points")
            .expect("xp A");
        s.service
            .invoke_command("xp add VitalB 25 points")
            .expect("xp B");
        s.tick(2).await;

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        drop(b);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("VitalA").await;
    let b2 = s2.join("VitalB").await;
    s2.tick(1).await;

    assert_eq!(
        a2.st().health,
        Some((11.0, 13, 1.5)),
        "VitalA health/food/sat"
    );
    assert_eq!(
        b2.st().health,
        Some((17.0, 19, 4.0)),
        "VitalB health/food/sat"
    );
    let xp_a = a2
        .events_since(0)
        .into_iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { level, total, .. } => Some((level, total)),
            _ => None,
        });
    let xp_b = b2
        .events_since(0)
        .into_iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { level, total, .. } => Some((level, total)),
            _ => None,
        });
    assert_eq!(xp_a, Some((1, 10)), "VitalA XP");
    assert_eq!(xp_b, Some((2, 25)), "VitalB XP");

    a2.assert_healthy();
    b2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `LivingEntity.addAdditionalSaveData` / `PlayerList.sendActivePlayerEffects`
/// (`PlayerList.java:202`) persists active `MobEffectInstance`s (type, amplifier,
/// remaining duration) and sends `ClientboundUpdateMobEffectPacket` on rejoin.
/// EXPECT: `speed` (amp 1, 600t) and `regeneration` (amp 0, 400t) survive
///   checkpoint and restart with remaining durations `< 600` / `< 400` and `> 500` / `> 300`.
/// DETECTS: active potion effects lost or reset to full/zero duration on restart.
#[tokio::test(start_paused = true)]
async fn active_potion_effects_persist_across_restart() {
    let dir = TempSaveDir::new("effects");
    let speed = vanilla::mob_effect("speed");
    let regen = vanilla::mob_effect("regeneration");
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        s.service.enable_control().expect("enable_control");
        let a = s.join("Alchemist").await;
        s.fixture_effect(&a, "speed", 1, 600).await;
        s.fixture_effect(&a, "regeneration", 0, 400).await;
        s.tick(10).await;

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Alchemist").await;
    s2.tick(1).await;
    let st = a2.st();
    let sp = st.effects.get(&speed).copied().expect("speed persisted");
    let rg = st
        .effects
        .get(&regen)
        .copied()
        .expect("regeneration persisted");
    assert_eq!(sp.0, 1, "speed amplifier persisted");
    assert!(
        (550..=595).contains(&sp.1),
        "speed remaining duration ~590, got {}",
        sp.1
    );
    assert_eq!(rg.0, 0, "regen amplifier persisted");
    assert!(
        (350..=395).contains(&rg.1),
        "regen remaining duration ~390, got {}",
        rg.1
    );
    drop(st);
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `ChestBlockEntity.saveAdditional` / `loadAdditional` (`ChestBlockEntity.java`)
/// persists both halves of a double chest (`generic_9x6`, slots `0..27` and `27..54`).
/// EXPECT: placing `diamond x3` in slot 0 and `emerald x5` in slot 53 of a
///   double chest persists across restart and is visible when opening either half.
/// DETECTS: second half of double chest losing items or chests unlinking on reload.
#[tokio::test(start_paused = true)]
async fn double_chest_contents_across_both_halves_persist_across_restart() {
    let dir = TempSaveDir::new("double_chest");
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Hoarder").await;
        s.fixture_inventory(
            &a,
            &[(36, "chest", 2), (9, "diamond", 3), (10, "emerald", 5)],
        )
        .await;
        a.send_all(vec![
            out::move_pos_rot([2.5, 64.0, 2.5], 180.0, 20.0, true),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
        a.send(out::use_item_on(
            0,
            [2, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
        a.send(out::use_item_on(
            0,
            [3, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            2,
        ));
        s.until(&a, 8, "double chest placed", |st| {
            st.block([2, 64, 0])
                .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
                && st
                    .block([3, 64, 0])
                    .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
        })
        .await;

        a.send(out::use_item_on(
            0,
            [2, 64, 0],
            4,
            [0.0, 0.5, 0.5],
            false,
            3,
        ));
        s.until(&a, 8, "double chest opened", |st| {
            st.window
                .is_some_and(|(_, m)| m == vanilla::menu("generic_9x6"))
                && st.window_items.len() == 90
        })
        .await;
        let win = a.st().window.unwrap().0;
        // Move diamond (inv 9 -> menu 54) to slot 0, and emerald (inv 10 -> menu 55) to slot 53.
        for (src, dst) in [(54i16, 0i16), (55, 53)] {
            let sid = a.st().window_state;
            click(&a, win, sid, src, 0, out::PICKUP);
            s.settle().await;
            let sid = a.st().window_state;
            click(&a, win, sid, dst, 0, out::PICKUP);
            s.settle().await;
        }
        a.send(out::container_close(win));
        s.settle().await;

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Hoarder").await;
    a2.send(out::use_item_on(
        0,
        [3, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        1,
    ));
    s2.until(&a2, 8, "opposite half opens generic_9x6", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x6"))
            && st.window_items.len() == 90
    })
    .await;
    let st = a2.st();
    assert_eq!(
        (st.window_items[0].name(), st.window_items[0].count),
        ("diamond", 3)
    );
    assert_eq!(
        (st.window_items[53].name(), st.window_items[53].count),
        ("emerald", 5)
    );
    drop(st);
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `AbstractFurnaceBlockEntity.saveAdditional` / `loadAdditional`
/// (`AbstractFurnaceBlockEntity.java:135-158`) saves `lit_time_remaining`,
/// `cooking_time_spent`, and items so a furnace mid-smelt resumes after restart
/// and finishes smelting at `cookingTotalTime = 200`.
/// EXPECT: smelting `raw_iron` with `coal` for 100 ticks, checkpointing,
///   restarting, and ticking 120 more ticks produces `iron_ingot x1` in output.
/// DETECTS: furnace resetting cook timer or stopping ticking after reload.
#[tokio::test(start_paused = true)]
async fn burning_furnace_resumes_and_completes_smelt_after_restart() {
    let dir = TempSaveDir::new("furnace_resume");
    let furn_pos = [2, 64, 0];
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Blacksmith").await;
        s.fixture_inventory(
            &a,
            &[(36, "furnace", 1), (9, "raw_iron", 1), (10, "coal", 1)],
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
        for (src, dst) in [(3i16, 0i16), (4, 1)] {
            let sid = a.st().window_state;
            click(&a, win, sid, src, 0, out::PICKUP);
            s.settle().await;
            let sid = a.st().window_state;
            click(&a, win, sid, dst, 0, out::PICKUP);
            s.settle().await;
        }
        a.send(out::container_close(win));
        s.settle().await;
        s.tick(100).await;
        let desc = vanilla::describe_state(a.st().block(furn_pos).unwrap());
        assert!(
            desc.contains("lit=true"),
            "furnace must be lit mid-smelt: {desc}"
        );

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Blacksmith").await;
    let desc_after = vanilla::describe_state(a2.st().block(furn_pos).unwrap());
    assert!(
        desc_after.contains("lit=true"),
        "furnace must remain lit on reload: {desc_after}"
    );

    s2.tick(120).await;
    a2.send(out::use_item_on(0, furn_pos, 4, [0.0, 0.5, 0.5], false, 1));
    s2.until(&a2, 8, "furnace reopened after completion", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("furnace"))
            && st.window_items.len() == 39
    })
    .await;
    let st = a2.st();
    assert!(
        st.window_items[0].is_empty(),
        "raw_iron input must be consumed"
    );
    assert_eq!(
        (st.window_items[2].name(), st.window_items[2].count),
        ("iron_ingot", 1)
    );
    drop(st);
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `DoorBlock` persists both `half=lower` and `half=upper` block states
/// including `open=true` across chunk save/load.
/// EXPECT: placing `oak_door`, toggling it open, checkpointing, and restarting
///   preserves both halves with `open=true`.
/// DETECTS: door reverting to closed, losing upper half, or reverting to air.
#[tokio::test(start_paused = true)]
async fn placed_oak_door_halves_and_open_state_persist_across_restart() {
    let dir = TempSaveDir::new("door");
    let lower = [2, 64, 0];
    let upper = [2, 65, 0];
    let (want_lo, want_up);
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Carpenter").await;
        s.fixture_inventory(&a, &[(36, "oak_door", 1)]).await;
        a.send(out::use_item_on(
            0,
            [2, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
        s.until(&a, 8, "oak_door placed", |st| {
            st.block(lower)
                .is_some_and(|id| vanilla::describe_state(id).starts_with("oak_door["))
                && st
                    .block(upper)
                    .is_some_and(|id| vanilla::describe_state(id).starts_with("oak_door["))
        })
        .await;
        a.send(out::use_item_on(0, lower, 4, [0.0, 0.5, 0.5], false, 2));
        s.until(&a, 8, "door opened", |st| {
            st.block(lower)
                .is_some_and(|id| vanilla::describe_state(id).contains("open=true"))
        })
        .await;
        want_lo = a.st().block(lower).unwrap();
        want_up = a.st().block(upper).unwrap();
        assert!(vanilla::describe_state(want_lo).contains("half=lower"));
        assert!(vanilla::describe_state(want_up).contains("half=upper"));
        assert!(vanilla::describe_state(want_up).contains("open=true"));

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Carpenter").await;
    assert_eq!(
        a2.st().block(lower),
        Some(want_lo),
        "lower door half persisted"
    );
    assert_eq!(
        a2.st().block(upper),
        Some(want_up),
        "upper door half persisted"
    );
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `CropBlock` (`CropBlock.java:29, 90`) stores `age` (`0..=7`) in block
/// state; `FarmlandBlock` stores `moisture`.
/// EXPECT: tilling grass to farmland, planting `wheat_seeds`, bonemealing to
///   `wheat[age=2..=5]`, checkpointing, and restarting preserves exact states.
/// DETECTS: crop age resetting to 0 or farmland reverting to dirt on reload.
#[tokio::test(start_paused = true)]
async fn wheat_crop_age_and_farmland_persist_across_restart() {
    let dir = TempSaveDir::new("crop");
    let (want_farm, want_wheat);
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Farmer").await;
        s.fixture_inventory(
            &a,
            &[
                (36, "wooden_hoe", 1),
                (37, "wheat_seeds", 1),
                (38, "bone_meal", 1),
            ],
        )
        .await;
        a.send(out::use_item_on(
            0,
            [2, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
        s.until(&a, 8, "farmland tilled", |st| {
            st.block([2, 63, 0])
                .is_some_and(|id| vanilla::describe_state(id).starts_with("farmland["))
        })
        .await;
        a.send(out::set_carried_item(1));
        s.settle().await;
        a.send(out::use_item_on(
            0,
            [2, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            2,
        ));
        s.until(&a, 8, "wheat planted", |st| {
            st.block([2, 64, 0]) == Some(vanilla::state("wheat", &[("age", "0")]))
        })
        .await;
        a.send(out::set_carried_item(2));
        s.settle().await;
        a.send(out::use_item_on(
            0,
            [2, 64, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            3,
        ));
        s.until(&a, 8, "wheat bonemealed", |st| {
            st.block([2, 64, 0]).is_some_and(|id| {
                let d = vanilla::describe_state(id);
                d.starts_with("wheat[age=") && d != "wheat[age=0]"
            })
        })
        .await;
        want_farm = a.st().block([2, 63, 0]).unwrap();
        want_wheat = a.st().block([2, 64, 0]).unwrap();

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Farmer").await;
    assert_eq!(
        a2.st().block([2, 63, 0]),
        Some(want_farm),
        "farmland persisted"
    );
    assert_eq!(
        a2.st().block([2, 64, 0]),
        Some(want_wheat),
        "wheat crop age persisted"
    );
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `WallTorchBlock` (`facing=east`) emits block light `14`, attenuating
/// by `1` per air block (`13` at `+X`). Chunk save/load + relighting restores both
/// the exact `wall_torch[facing=east]` state and its block light layer.
/// EXPECT: after restart, `[2, 65, 0]` is `wall_torch[facing=east]` and chunk
///   `(0, 0)` block light is `14` at `[2, 65, 0]` and `13` at `[3, 65, 0]`.
/// DETECTS: wall torch losing facing or block light failing to recompute after restart.
#[tokio::test(start_paused = true)]
async fn wall_torch_facing_and_block_light_persist_across_restart() {
    let dir = TempSaveDir::new("wall_torch");
    let support = [1, 65, 0];
    let torch_pos = [2, 65, 0];
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Lighter").await;
        s.fixture_block(support, "stone", &[]).await;
        s.fixture_inventory(&a, &[(36, "torch", 1)]).await;
        s.tick(1).await;
        a.send(out::use_item_on(0, support, 5, [1.0, 0.5, 0.5], false, 1)); // EAST = 5
        s.until(&a, 8, "wall_torch placed", |st| {
            st.block(torch_pos) == Some(vanilla::state("wall_torch", &[("facing", "east")]))
        })
        .await;

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Lighter").await;
    assert_eq!(
        a2.st().block(torch_pos),
        Some(vanilla::state("wall_torch", &[("facing", "east")])),
        "wall_torch[facing=east] must persist"
    );

    let raw = a2
        .st()
        .events
        .iter()
        .find_map(|e| match e.pkt {
            Cb::Chunk { x: 0, z: 0, .. } => Some(e.raw.clone()),
            _ => None,
        })
        .expect("spawn chunk (0,0)");
    let mut r = Rd::new(&raw);
    assert_eq!((r.i32().unwrap(), r.i32().unwrap()), (0, 0));
    for _ in 0..r.varint().unwrap() {
        r.varint().unwrap();
        let l = usize::try_from(r.varint().unwrap()).unwrap();
        r.take(8 * l).unwrap();
    }
    let sec_len = usize::try_from(r.varint().unwrap()).unwrap();
    r.take(sec_len).unwrap();
    assert_eq!(r.varint().unwrap(), 0, "no block entities in (0,0)");
    let sky = read_light_mask(&mut r);
    let block = read_light_mask(&mut r);
    let _empty_sky = read_light_mask(&mut r);
    let _empty_block = read_light_mask(&mut r);
    read_light_layers(&mut r, sky);
    let layers = read_light_layers(&mut r, block);
    r.finish().unwrap();

    let section = ((65 - OVERWORLD_MIN_Y) / 16) + 1;
    let bit = 1u64 << section;
    assert_ne!(
        block & bit,
        0,
        "wall_torch section missing from block light mask"
    );
    let layer = layers[(block & (bit - 1)).count_ones() as usize];
    assert_eq!(
        block_light_nibble(layer, [2, 1, 0]),
        14,
        "wall_torch light at [2,65,0]"
    );
    assert_eq!(
        block_light_nibble(layer, [3, 1, 0]),
        13,
        "attenuated light at [3,65,0]"
    );
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: fluid block states (`water[level=0]`, `lava[level=0]`) persist in
/// chunk sections across server save/load.
/// EXPECT: placed `water` and `lava` source blocks at `[2, 63, 0]` and `[4, 63, 0]`
///   retain `level=0` across checkpoint and restart.
/// DETECTS: fluid sources lost or converted to flowing/air on reload.
#[tokio::test(start_paused = true)]
async fn placed_water_and_lava_sources_persist_across_restart() {
    let dir = TempSaveDir::new("fluids");
    let wpos = [2, 63, 0];
    let lpos = [4, 63, 0];
    let water_src = vanilla::state("water", &[("level", "0")]);
    let lava_src = vanilla::state("lava", &[("level", "0")]);
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        s.fixture_block(wpos, "water", &[("level", "0")]).await;
        s.fixture_block(lpos, "lava", &[("level", "0")]).await;
        let a = s.join("Plumber").await;
        assert_eq!(a.st().block(wpos), Some(water_src));
        assert_eq!(a.st().block(lpos), Some(lava_src));

        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(a);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a2 = s2.join("Plumber").await;
    assert_eq!(
        a2.st().block(wpos),
        Some(water_src),
        "water source persisted"
    );
    assert_eq!(a2.st().block(lpos), Some(lava_src), "lava source persisted");
    a2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: saving and loading an unchanged world state must be idempotent across
/// consecutive restarts without dropping or mutating blocks, container contents,
/// or player inventories.
/// EXPECT: restarting a second time after a no-op checkpoint preserves identical
///   `gold_block`, chest slot 4 (`emerald x9`), and player inventory (`diamond x3`).
/// DETECTS: destructive double-save bugs, double-offsetting or data loss on re-save.
#[tokio::test(start_paused = true)]
async fn double_restart_without_mutations_is_idempotent() {
    let dir = TempSaveDir::new("idempotent");
    let gold_pos = [2, 64, 0];
    let chest_pos = [3, 64, 0];
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a = s.join("Auditor").await;
        s.fixture_block(gold_pos, "gold_block", &[]).await;
        s.fixture_inventory(
            &a,
            &[(36, "chest", 1), (37, "diamond", 3), (9, "emerald", 9)],
        )
        .await;
        a.send(out::use_item_on(
            0,
            [3, 63, 0],
            1,
            [0.5, 1.0, 0.5],
            false,
            1,
        ));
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
        let win = a.st().window.unwrap().0;
        let sid = a.st().window_state;
        click(&a, win, sid, 27, 0, out::PICKUP);
        s.settle().await;
        let sid = a.st().window_state;
        click(&a, win, sid, 4, 0, out::PICKUP);
        s.settle().await;
        a.send(out::container_close(win));
        s.settle().await;

        save.checkpoint(&s.service).await.expect("checkpoint 1");
        drop(a);
        s.shutdown().await;
    }

    {
        let (s2, save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let a2 = s2.join("Auditor").await;
        assert_eq!(
            a2.st().block(gold_pos),
            Some(vanilla::default_state("gold_block"))
        );
        let inv37 = a2.st().inventory[37].clone();
        assert_eq!((inv37.name(), inv37.count), ("diamond", 3));
        save2.checkpoint(&s2.service).await.expect("checkpoint 2");
        drop(a2);
        s2.shutdown().await;
    }

    let (s3, _save3) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let a3 = s3.join("Auditor").await;
    assert_eq!(
        a3.st().block(gold_pos),
        Some(vanilla::default_state("gold_block"))
    );
    let inv37 = a3.st().inventory[37].clone();
    assert_eq!((inv37.name(), inv37.count), ("diamond", 3));
    a3.send(out::use_item_on(0, chest_pos, 4, [0.0, 0.5, 0.5], false, 1));
    s3.until(&a3, 8, "chest opened on 3rd boot", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
            && st.window_items.len() == 63
    })
    .await;
    let slot4 = a3.st().window_items[4].clone();
    assert_eq!(
        (slot4.name(), slot4.count),
        ("emerald", 9),
        "chest slot 4 after 2nd restart"
    );
    a3.assert_healthy();
    s3.shutdown().await;
}
