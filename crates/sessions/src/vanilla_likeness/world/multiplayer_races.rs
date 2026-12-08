//! Multi-player concurrency & race-condition parity tests.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`):
//! - `server/level/ServerPlayerGameMode.java`: per-player `destroyPos`,
//!   `isDestroyingBlock`, `tick()` (`blockState.isAir()` -> `destroyBlockProgress(-1)`),
//!   `handleBlockBreakAction(STOP_DESTROY_BLOCK)` (`if (!blockState.isAir())`), `destroyBlock`.
//! - `world/level/block/entity/ChestBlockEntity.java`, `AbstractFurnaceBlockEntity.java`,
//!   `world/inventory/AbstractContainerMenu.java` (`stillValid`), `server/level/ServerPlayer.java`
//!   (`tick()`: `if (!this.containerMenu.stillValid(this)) this.closeContainer()`),
//!   `world/Containers.java` (`dropContents`).
//! - `world/level/block/DoorBlock.java` (`useWithoutItem`), `LeverBlock.java` (`useWithoutItem`, `pull`).
//! - `world/entity/LivingEntity.java` (`getItemBlockingWith`, `applyItemBlocking`, `hurtServer`).
//! - `server/level/ServerPlayer.java` (`die`), `world/entity/player/Player.java` (`dropEquipment`),
//!   `world/entity/item/ItemEntity.java` (`playerTouch`, `mergeWithNeighbours`).
//! - `server/players/SleepStatus.java`, `server/level/ServerLevel.java` (`tick()` sleep skip),
//!   `world/entity/player/Player.java` (`isSleepingLongEnough()`: `sleepCounter >= 100`),
//!   `world/level/gamerules/GameRules.java` (`PLAYERS_SLEEPING_PERCENTAGE`).

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

fn send_move(c: &Client, pos: [f64; 3], on_ground: bool) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

fn send_move_rot(c: &Client, pos: [f64; 3], yaw: f32, pitch: f32, on_ground: bool) {
    c.st().position = Some(pos);
    c.st().rotation = (yaw, pitch);
    c.send_all(vec![
        out::move_pos_rot(pos, yaw, pitch, on_ground),
        out::client_tick_end(),
    ]);
}

async fn walk_to(s: &Server, c: &Client, to: [f64; 3]) {
    let from = c.position();
    let dist = ((to[0] - from[0]).powi(2) + (to[2] - from[2]).powi(2)).sqrt();
    let steps = (dist / 0.25).ceil().max(1.0) as usize;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        send_move(
            c,
            [
                from[0] + (to[0] - from[0]) * t,
                to[1],
                from[2] + (to[2] - from[2]) * t,
            ],
            true,
        );
        s.tick(1).await;
    }
}

fn spawned_item_stacks(ev: &[Event]) -> Vec<(i32, String, i32)> {
    let item_kind = vanilla::entity_type("item");
    let mut out_vec = Vec::new();
    for e in ev {
        if let Cb::AddEntity { id, kind, .. } = e.pkt
            && kind == item_kind
        {
            if let Some((name, count)) = ev.iter().find_map(|m| match &m.pkt {
                Cb::EntityData { id: mid, values } if *mid == id => {
                    values.iter().find_map(|(idx, val)| match val {
                        MetaValue::Stack(st) if *idx == 8 => Some((st.name().to_owned(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            }) {
                out_vec.push((id, name, count));
            }
        }
    }
    out_vec
}

fn count_item_in_stacks(stacks: &[(i32, String, i32)], name: &str) -> i32 {
    stacks
        .iter()
        .filter(|(_, n, _)| n == name)
        .map(|(_, _, c)| *c)
        .sum()
}

fn count_item_in_client_inv(c: &Client, name: &str) -> i32 {
    let st = c.st();
    let inv_sum: i32 = st
        .inventory
        .iter()
        .filter(|s| !s.is_empty() && s.name() == name)
        .map(|s| s.count)
        .sum();
    let cur_sum = if !st.cursor.is_empty() && st.cursor.name() == name {
        st.cursor.count
    } else {
        0
    };
    inv_sum + cur_sum
}

fn click(c: &Client, window: i32, state: i32, slot: i16, button: i8, input: i32) {
    c.send(out::container_click(
        window,
        state,
        slot,
        button,
        input,
        &[],
        None,
    ));
}

async fn refresh_player_inventory(s: &Server, c: &Client) {
    // Vanilla transfers synchronized slots when closing a menu. A no-op
    // click with a mismatched state ID requests an authoritative window 0
    // snapshot (ServerGamePacketListenerImpl.handleContainerClick).
    let stale_state = (c.st().inventory_state + 1) & 0x7fff;
    let mark = c.mark();
    click(c, 0, stale_state, -1, 0, out::PICKUP);
    s.settle().await;
    s.tick(1).await;
    let events = c.events_since(mark);
    assert!(
        events
            .iter()
            .any(|e| matches!(&e.pkt, Cb::ContainerContent { window: 0, .. })),
        "expected authoritative inventory resync:\n{}",
        fmt_events(&events)
    );
}

fn latest_clock_ticks(ev: &[Event]) -> Option<i64> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
        _ => None,
    })
}

fn describe(c: &Client, pos: [i32; 3]) -> Option<String> {
    c.st().block(pos).map(vanilla::describe_state)
}

fn block_sounds<'a>(events: &[Event], block: [i32; 3], names: &[&'a str]) -> Vec<(&'a str, f32)> {
    let block_center = block.map(|coordinate| coordinate * 8 + 4);
    let sounds: Vec<_> = names
        .iter()
        .map(|&name| (name, vanilla::sound(name)))
        .collect();
    events
        .iter()
        .filter_map(|event| {
            let Cb::Sound {
                sound,
                inline,
                pos,
                pitch,
                ..
            } = &event.pkt
            else {
                return None;
            };
            if *pos != block_center {
                return None;
            }
            let inline = inline
                .as_deref()
                .and_then(|name| name.strip_prefix("minecraft:"));
            sounds.iter().find_map(|&(name, id)| {
                (*sound == id || inline == Some(name)).then_some((name, *pitch))
            })
        })
        .collect()
}

/// VANILLA: `ServerPlayerGameMode.handleBlockBreakAction` (`ServerPlayerGameMode.java:244-257`):
/// when two players mine the same `stone` block and both send `STOP_DESTROY_BLOCK`
/// in the same tick, the first `destroyBlock` removes the block and drops 1
/// `cobblestone`, while the second finds `blockState.isAir()` and does nothing.
/// EXPECT: `[2, 64, 0]` becomes air for both miners and observer, and total
///   spawned `cobblestone` equals 1 (no duplication).
/// DETECTS: duplicate block drops from concurrent same-tick `STOP_DESTROY_BLOCK`.
#[tokio::test(start_paused = true)]
async fn concurrent_mining_same_block_same_tick_stop_drops_once_without_duplication() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("MinerA").await;
    let b = s.join("MinerB").await;
    let obs = s.join("Observer").await;

    let target = [2, 64, 0];
    s.fixture_block(target, "stone", &[]).await;
    s.fixture_inventory(&a, &[(36, "iron_pickaxe", 1)]).await;
    s.fixture_inventory(&b, &[(36, "iron_pickaxe", 1)]).await;
    send_move(&a, [0.5, 64.0, 0.5], true);
    send_move(&b, [0.5, 64.0, 1.5], true);
    send_move(&obs, [5.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark = obs.mark();
    a.send(out::player_action(out::START_DESTROY_BLOCK, target, 4, 1));
    b.send(out::player_action(out::START_DESTROY_BLOCK, target, 4, 1));
    s.settle().await;
    s.tick(7).await;

    a.send(out::player_action(out::STOP_DESTROY_BLOCK, target, 4, 2));
    b.send(out::player_action(out::STOP_DESTROY_BLOCK, target, 4, 2));
    s.settle().await;
    s.tick(2).await;

    assert_eq!(a.st().block(target), Some(0));
    assert_eq!(b.st().block(target), Some(0));
    assert_eq!(obs.st().block(target), Some(0));

    let ev = obs.events_since(mark);
    let stacks = spawned_item_stacks(&ev);
    assert_eq!(
        count_item_in_stacks(&stacks, "cobblestone"),
        1,
        "concurrent break must drop exactly 1 cobblestone, got {stacks:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
    b.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: `ServerPlayerGameMode.tick()` (`ServerPlayerGameMode.java:134-140`):
/// when `isDestroyingBlock` is active and another player destroys the block,
/// `blockState.isAir()` clears `isDestroyingBlock = false`, resets `lastSentState = -1`,
/// and broadcasts `ClientboundBlockDestructionPacket(player.id, pos, -1)`.
/// The STOP branch (`ServerPlayerGameMode.java:244-264`) still uses the previous
/// position and start tick. It destroys the replacement immediately when its
/// progress computed from that original START has reached 0.7.
/// EXPECT: `MinerA` (`diamond_pickaxe`) breaks `stone` while `MinerB` (bare hand)
///   is mid-mine. The observer sees B's crack and its removal. After dirt is
///   placed at the same position, B's late STOP breaks it without a second START.
/// DETECTS: stuck crack overlays or forgotten START position after the air tick.
#[tokio::test(start_paused = true)]
async fn concurrent_mining_one_finishes_early_clears_other_miners_crack_progress() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("FastMiner").await;
    let b = s.join("SlowMiner").await;
    let obs = s.join("Observer").await;

    let target = [2, 64, 0];
    s.fixture_block(target, "stone", &[]).await;
    s.fixture_inventory(&a, &[(36, "diamond_pickaxe", 1)]).await;
    s.fixture_inventory(&b, &[]).await;
    send_move(&a, [0.5, 64.0, 0.5], true);
    send_move(&b, [0.5, 64.0, 1.5], true);
    send_move(&obs, [5.5, 64.0, 0.5], true);
    s.tick(1).await;

    let mark_start = obs.mark();
    a.send(out::player_action(out::START_DESTROY_BLOCK, target, 4, 1));
    b.send(out::player_action(out::START_DESTROY_BLOCK, target, 4, 1));
    s.settle().await;
    s.tick(5).await;
    let b_id = b.entity();
    let started = obs.events_since(mark_start);
    assert!(
        started.iter().any(|e| matches!(
            e.pkt,
            Cb::BlockDestruction { id, pos, progress: 0..=9 } if id == b_id && pos == target
        )),
        "expected a SlowMiner crack before stone breaks:\n{}",
        fmt_events(&started)
    );

    let mark_after_break = obs.mark();
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, target, 4, 2));
    s.settle().await;
    s.tick(3).await;
    assert_eq!(
        obs.st().block(target),
        Some(0),
        "FastMiner must break stone"
    );

    let ev = obs.events_since(mark_after_break);
    let cleared = ev.iter().any(|e| {
        matches!(
            e.pkt,
            Cb::BlockDestruction { id, pos, progress: -1 } if id == b_id && pos == target
        )
    });
    assert!(
        cleared,
        "expected BlockDestruction(SlowMiner, pos, -1) after block turned air:\n{}",
        fmt_events(&ev)
    );

    // Use the direct STOP threshold. The delayed branch in this build passes
    // delayedTickStart directly into incrementDestroyProgress.
    s.tick(20).await;
    s.fixture_block(target, "dirt", &[]).await;
    assert_eq!(
        obs.st().block(target),
        Some(vanilla::default_state("dirt")),
        "the observer must see the replacement before STOP"
    );
    b.send(out::player_action(out::STOP_DESTROY_BLOCK, target, 4, 2));
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        obs.st().block(target),
        Some(0),
        "late STOP uses the original start tick"
    );
    a.assert_healthy();
    b.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: `ServerPlayer.tick()` (`ServerPlayer.java:674, 745`) calls
/// `closeContainer()` when `!this.containerMenu.stillValid(this)` (`ChestMenu`
/// checks `ChestBlockEntity.stillValid`, which is false once the chest is broken),
/// sending `ClientboundContainerClosePacket`, while `ChestBlock` drops the chest
/// and `Containers.dropContents` drops all stored stacks.
/// EXPECT: when `Breaker` breaks a chest containing `diamond x7` and `iron_ingot x5`
///   while `Viewer` has its `generic_9x3` menu open, `Viewer` receives
///   `ContainerClose`, and spawned items equal `chest x1, diamond x7, iron_ingot x5`.
/// DETECTS: dangling open chest screen after block destruction, lost contents, or duplication.
#[tokio::test(start_paused = true)]
async fn breaking_chest_while_viewer_open_closes_menu_and_drops_exact_contents() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Breaker").await;
    let b = s.join("Viewer").await;

    let chest_pos = [2, 64, 0];
    s.fixture_inventory(
        &a,
        &[
            (36, "chest", 1),
            (37, "diamond_axe", 1),
            (9, "diamond", 7),
            (10, "iron_ingot", 5),
        ],
    )
    .await;
    send_move(&a, [0.5, 64.0, 0.5], true);
    send_move(&b, [0.5, 64.0, 2.0], true);
    s.tick(1).await;

    a.send(out::use_item_on(
        0,
        [2, 63, 0],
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

    // A stocks chest with 7 diamonds + 5 iron_ingots then closes.
    a.send(out::use_item_on(0, chest_pos, 4, [0.0, 0.5, 0.5], false, 2));
    s.until(&a, 8, "A opened chest", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
            && st.window_items.len() == 63
    })
    .await;
    let win_a = a.st().window.unwrap().0;
    for (src, dst) in [(27_i16, 0_i16), (28_i16, 1_i16)] {
        let st_id = a.st().window_state;
        click(&a, win_a, st_id, src, 0, out::PICKUP);
        s.settle().await;
        let st_id = a.st().window_state;
        click(&a, win_a, st_id, dst, 0, out::PICKUP);
        s.settle().await;
    }
    a.send(out::container_close(win_a));
    s.settle().await;

    // B opens the chest and keeps it open.
    b.send(out::use_item_on(0, chest_pos, 4, [0.0, 0.5, 0.5], false, 1));
    s.until(&b, 8, "B opened chest", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
            && st.window_items.len() == 63
    })
    .await;
    let win_b = b.st().window.unwrap().0;

    // A breaks the chest while B holds it open.
    let m_a = a.mark();
    let m_b = b.mark();
    a.send(out::set_carried_item(1));
    s.settle().await;
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        chest_pos,
        4,
        3,
    ));
    s.settle().await;
    s.tick(9).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, chest_pos, 4, 4));
    s.settle().await;
    s.tick(3).await;

    assert_eq!(a.st().block(chest_pos), Some(0), "chest must be broken");
    assert!(
        b.st().window.is_none(),
        "B's chest window must close after chest break"
    );
    assert!(
        b.events_since(m_b)
            .iter()
            .any(|e| matches!(e.pkt, Cb::ContainerClose { window } if window == win_b)),
        "B must receive ContainerClose({win_b}):\n{}",
        fmt_events(&b.events_since(m_b))
    );

    let stacks = spawned_item_stacks(&a.events_since(m_a));
    assert_eq!(
        count_item_in_stacks(&stacks, "chest"),
        1,
        "drops: {stacks:?}"
    );
    assert_eq!(
        count_item_in_stacks(&stacks, "diamond"),
        7,
        "drops: {stacks:?}"
    );
    assert_eq!(
        count_item_in_stacks(&stacks, "iron_ingot"),
        5,
        "drops: {stacks:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: same-tick chest destruction vs viewer `ContainerClick` (`AbstractContainerMenu.stillValid`
/// + `ServerPlayer.tick()` + `Containers.dropContents`): items are processed
/// atomically on the server thread in arrival order and never duplicated or lost.
/// EXPECT: when `Breaker` finishes breaking a chest holding `emerald x4` on the
///   same tick `Viewer` clicks slot 0 (`QUICK_MOVE`), `Viewer`'s window closes
///   and total `emerald` across `Viewer`'s inventory/cursor + spawned drops == 4,
///   plus `chest x1` dropped.
/// DETECTS: item duplication or deletion when click and break race on the same tick.
#[tokio::test(start_paused = true)]
async fn same_tick_chest_break_and_viewer_click_conserves_items() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Breaker").await;
    let b = s.join("Viewer").await;

    let chest_pos = [2, 64, 0];
    s.fixture_inventory(
        &a,
        &[(36, "chest", 1), (37, "diamond_axe", 1), (9, "emerald", 4)],
    )
    .await;
    s.fixture_inventory(&b, &[]).await;
    send_move(&a, [0.5, 64.0, 0.5], true);
    send_move(&b, [0.5, 64.0, 2.0], true);
    s.tick(1).await;

    a.send(out::use_item_on(
        0,
        [2, 63, 0],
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
    s.until(&a, 8, "A opened chest", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
            && st.window_items.len() == 63
    })
    .await;
    let win_a = a.st().window.unwrap().0;
    let st_id = a.st().window_state;
    click(&a, win_a, st_id, 27, 0, out::PICKUP);
    s.settle().await;
    let st_id = a.st().window_state;
    click(&a, win_a, st_id, 0, 0, out::PICKUP);
    s.settle().await;
    a.send(out::container_close(win_a));
    s.settle().await;

    b.send(out::use_item_on(0, chest_pos, 4, [0.0, 0.5, 0.5], false, 1));
    s.until(&b, 8, "B opened chest", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("generic_9x3"))
            && st.window_items.len() == 63
    })
    .await;
    let (win_b, win_b_state) = {
        let st = b.st();
        let stock = &st.window_items[0];
        assert_eq!(
            (stock.name(), stock.count),
            ("emerald", 4),
            "Viewer must see chest stock before race"
        );
        (st.window.unwrap().0, st.window_state)
    };

    a.send(out::set_carried_item(1));
    s.settle().await;
    let m_a = a.mark();
    a.send(out::player_action(
        out::START_DESTROY_BLOCK,
        chest_pos,
        4,
        3,
    ));
    s.settle().await;
    s.tick(9).await;

    // Same-tick race: A stops destroy while B quick-moves slot 0.
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, chest_pos, 4, 4));
    click(&b, win_b, win_b_state, 0, 0, out::QUICK_MOVE);
    s.settle().await;
    s.tick(3).await;

    assert_eq!(a.st().block(chest_pos), Some(0), "chest must break");
    assert!(b.st().window.is_none(), "viewer window must close");

    let stacks = spawned_item_stacks(&a.events_since(m_a));
    assert_eq!(
        count_item_in_stacks(&stacks, "chest"),
        1,
        "chest drop: {stacks:?}"
    );
    refresh_player_inventory(&s, &a).await;
    refresh_player_inventory(&s, &b).await;
    assert_eq!(
        count_item_in_client_inv(&a, "emerald"),
        0,
        "Breaker already deposited the emeralds"
    );
    let total_emerald =
        count_item_in_stacks(&stacks, "emerald") + count_item_in_client_inv(&b, "emerald");
    assert_eq!(
        total_emerald, 4,
        "exact conservation of 4 emeralds required across drops+inventories (stacks={stacks:?})"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `AbstractFurnaceMenu.stillValid` (`AbstractFurnaceMenu.java:74-76`)
/// + `ServerPlayer.tick()` (`ServerPlayer.java:674, 745`) closes a viewer's
/// `FurnaceMenu` (`ContainerClose`) when the furnace block is broken, and drops
/// the furnace block plus input, fuel, and output slots.
/// EXPECT: after smelting 1 of 2 `raw_iron` with `coal x2` (`205` ticks), breaking
///   the furnace while `Viewer` holds `FurnaceMenu` open closes `Viewer`'s window
///   and drops `furnace x1, raw_iron x1, coal x1, iron_ingot x1`.
/// DETECTS: unclosed `FurnaceMenu` after furnace break or lost input/fuel/output drops.
#[tokio::test(start_paused = true)]
async fn breaking_furnace_while_viewer_open_closes_menu_and_drops_all_slots() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Breaker").await;
    let b = s.join("Viewer").await;

    let furn_pos = [2, 64, 0];
    s.fixture_inventory(
        &a,
        &[
            (36, "furnace", 1),
            (37, "diamond_pickaxe", 1),
            (9, "raw_iron", 2),
            (10, "coal", 2),
        ],
    )
    .await;
    send_move(&a, [0.5, 64.0, 0.5], true);
    send_move(&b, [0.5, 64.0, 2.0], true);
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
    s.until(&a, 8, "A opened furnace", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("furnace"))
            && st.window_items.len() == 39
    })
    .await;
    let win_a = a.st().window.unwrap().0;
    // FurnaceMenu: 0=input, 1=fuel, 2=output, 3..30=main(9..36).
    for (src, dst) in [(3_i16, 0_i16), (4_i16, 1_i16)] {
        let st_id = a.st().window_state;
        click(&a, win_a, st_id, src, 0, out::PICKUP);
        s.settle().await;
        let st_id = a.st().window_state;
        click(&a, win_a, st_id, dst, 0, out::PICKUP);
        s.settle().await;
    }
    a.send(out::container_close(win_a));
    s.settle().await;

    // 205 ticks smelts 1 raw_iron into iron_ingot, leaving 1 raw_iron in input and 1 coal in fuel.
    s.tick(205).await;

    b.send(out::use_item_on(0, furn_pos, 4, [0.0, 0.5, 0.5], false, 1));
    s.until(&b, 8, "B opened furnace", |st| {
        st.window
            .is_some_and(|(_, m)| m == vanilla::menu("furnace"))
            && st.window_items.len() == 39
    })
    .await;
    let win_b = b.st().window.unwrap().0;

    let m_a = a.mark();
    let m_b = b.mark();
    a.send(out::set_carried_item(1));
    s.settle().await;
    a.send(out::player_action(out::START_DESTROY_BLOCK, furn_pos, 4, 3));
    s.settle().await;
    s.tick(13).await;
    a.send(out::player_action(out::STOP_DESTROY_BLOCK, furn_pos, 4, 4));
    s.settle().await;
    s.tick(3).await;

    assert_eq!(a.st().block(furn_pos), Some(0), "furnace must break");
    assert!(b.st().window.is_none(), "viewer FurnaceMenu must close");
    assert!(
        b.events_since(m_b)
            .iter()
            .any(|e| matches!(e.pkt, Cb::ContainerClose { window } if window == win_b)),
        "expected ContainerClose({win_b}) on furnace break"
    );

    let stacks = spawned_item_stacks(&a.events_since(m_a));
    assert_eq!(
        count_item_in_stacks(&stacks, "furnace"),
        1,
        "drops: {stacks:?}"
    );
    assert_eq!(
        count_item_in_stacks(&stacks, "raw_iron"),
        1,
        "drops: {stacks:?}"
    );
    assert_eq!(
        count_item_in_stacks(&stacks, "coal"),
        1,
        "drops: {stacks:?}"
    );
    assert_eq!(
        count_item_in_stacks(&stacks, "iron_ingot"),
        1,
        "drops: {stacks:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `DoorBlock.useWithoutItem` (`DoorBlock.java:170-179`) cycles
/// `DoorBlock.OPEN` (`level.setBlock(pos, state, 10)`) and broadcasts updates to
/// tracking clients. Sequential server-thread processing guarantees all observers
/// converge on the same final state for both lower and upper door halves.
/// EXPECT: alternating clicks by `A` and `B` toggle `oak_door` `open=true` then
///   `open=false`, and same-tick clicks by `A` then `B` leave `A`, `B`, and
///   `Observer` agreeing on identical `open` state for both `[2,64,0]` and `[2,65,0]`.
/// DETECTS: desynced upper/lower door halves or inconsistent client replication.
#[tokio::test(start_paused = true)]
async fn two_players_toggling_door_same_and_alternating_ticks_replicate_consistently() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("ActorA").await;
    let b = s.join("ActorB").await;
    let obs = s.join("Observer").await;

    let door_lo = [2, 64, 0];
    let door_hi = [2, 65, 0];
    s.fixture_inventory(&a, &[(36, "oak_door", 1)]).await;
    send_move(&a, [0.5, 64.0, 0.5], true);
    send_move(&b, [0.5, 64.0, 1.5], true);
    send_move(&obs, [5.5, 64.0, 0.5], true);
    s.tick(1).await;

    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    s.until(&obs, 8, "oak_door placed", |st| {
        st.block(door_lo)
            .is_some_and(|id| vanilla::describe_state(id).starts_with("oak_door["))
    })
    .await;
    s.fixture_inventory(&a, &[]).await;

    // Alternating ticks: A opens, then B closes.
    a.send(out::use_item_on(0, door_lo, 4, [0.0, 0.5, 0.5], false, 2));
    s.settle().await;
    s.tick(1).await;
    for (who, c) in [("A", &a), ("B", &b), ("Observer", &obs)] {
        let d = describe(c, door_lo).unwrap();
        assert!(
            d.contains("open=true"),
            "{who} must see door open=true: {d}"
        );
    }

    b.send(out::use_item_on(0, door_lo, 4, [0.0, 0.5, 0.5], false, 1));
    s.settle().await;
    s.tick(1).await;
    for (who, c) in [("A", &a), ("B", &b), ("Observer", &obs)] {
        let d = describe(c, door_lo).unwrap();
        assert!(
            d.contains("open=false"),
            "{who} must see door open=false: {d}"
        );
    }

    // Same-tick race: A and B toggle in the same tick -> 2 toggles -> all agree on final state.
    let mark = obs.mark();
    a.send(out::use_item_on(0, door_lo, 4, [0.0, 0.5, 0.5], false, 3));
    b.send(out::use_item_on(0, door_lo, 4, [0.0, 0.5, 0.5], false, 2));
    s.settle().await;
    s.tick(2).await;

    let lo_obs = describe(&obs, door_lo).unwrap();
    let hi_obs = describe(&obs, door_hi).unwrap();
    assert_eq!(describe(&a, door_lo).as_deref(), Some(lo_obs.as_str()));
    assert_eq!(describe(&b, door_lo).as_deref(), Some(lo_obs.as_str()));
    assert_eq!(describe(&a, door_hi).as_deref(), Some(hi_obs.as_str()));
    assert_eq!(describe(&b, door_hi).as_deref(), Some(hi_obs.as_str()));
    let lo_open = lo_obs.contains("open=true");
    let hi_open = hi_obs.contains("open=true");
    assert_eq!(
        lo_open, hi_open,
        "lower and upper door halves must agree: lo={lo_obs}, hi={hi_obs}"
    );
    assert!(
        !lo_open,
        "two sequential toggles from closed must end open=false: {lo_obs}"
    );
    // DoorBlock.playSound runs on every successful use, even when the chunk
    // broadcasts only the final state of the two changes in the same tick.
    let events = obs.events_since(mark);
    let door_sounds = ["block.wooden_door.open", "block.wooden_door.close"];
    let heard: Vec<_> = block_sounds(&events, door_lo, &door_sounds)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(
        heard,
        door_sounds,
        "observer must hear both door toggles:\n{}",
        fmt_events(&events)
    );

    a.assert_healthy();
    b.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: `LeverBlock.useWithoutItem` (`LeverBlock.java:63-92`) cycles
/// `LeverBlock.POWERED` (`level.setBlockAndUpdate`) and plays `block.lever.click`.
/// EXPECT: clicking a floor `lever` flips `powered=true` for all 3 clients, and
///   same-tick clicks from `A` and `B` toggle twice cleanly (`true -> false -> true`)
///   with identical final state across `A`, `B`, and `Observer`.
/// DETECTS: lost lever toggles or diverged client block states under same-tick clicks.
#[tokio::test(start_paused = true)]
async fn two_players_toggling_lever_same_tick_converges_consistently_for_observer() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("ActorA").await;
    let b = s.join("ActorB").await;
    let obs = s.join("Observer").await;

    let lever_pos = [2, 64, 0];
    s.fixture_block(
        lever_pos,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    send_move(&a, [0.5, 64.0, 0.5], true);
    send_move(&b, [0.5, 64.0, 1.5], true);
    send_move(&obs, [5.5, 64.0, 0.5], true);
    s.tick(1).await;

    // Single toggle -> powered=true.
    a.send(out::use_item_on(0, lever_pos, 1, [0.5, 0.2, 0.5], false, 1));
    s.settle().await;
    s.tick(1).await;
    for (who, c) in [("A", &a), ("B", &b), ("Observer", &obs)] {
        let d = describe(c, lever_pos).unwrap();
        assert!(
            d.contains("powered=true"),
            "{who} must see powered=true: {d}"
        );
    }

    // Same-tick toggles by A and B -> two sequential toggles -> powered=true consistently.
    let mark = obs.mark();
    a.send(out::use_item_on(0, lever_pos, 1, [0.5, 0.2, 0.5], false, 2));
    b.send(out::use_item_on(0, lever_pos, 1, [0.5, 0.2, 0.5], false, 1));
    s.settle().await;
    s.tick(2).await;

    let obs_state = describe(&obs, lever_pos).unwrap();
    assert!(
        obs_state.contains("powered=true"),
        "two toggles from true must end true: {obs_state}"
    );
    assert_eq!(describe(&a, lever_pos).as_deref(), Some(obs_state.as_str()));
    assert_eq!(describe(&b, lever_pos).as_deref(), Some(obs_state.as_str()));
    let events = obs.events_since(mark);
    let heard = block_sounds(&events, lever_pos, &["block.lever.click"]);
    assert_eq!(
        heard,
        [("block.lever.click", 0.5), ("block.lever.click", 0.6)],
        "observer must hear both lever toggles:\n{}",
        fmt_events(&events)
    );
    a.assert_healthy();
    b.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: `LivingEntity.getItemBlockingWith` (`blockDelayTicks = 5`),
/// `applyItemBlocking`, and `hurtServer`:
/// - At tick 0 (`< 5` ticks of use), shield does not block (`7.0` damage, `0` shield wear).
/// - After `5` ticks of shield use, frontal `diamond_sword` (`7.0`) is fully blocked
///   (`health=20.0`, shield durability wear `floor(1 + 7) = 8`, no `DamageEvent`).
/// - When `use_item` / `RELEASE_USE_ITEM` and `attack` race on the same tick 5
///   boundary, conservation holds strictly: either `(blocked: hp=20, wear=8)` OR
///   `(hit: hp=13, wear=0)` — never both damage and wear, never neither.
/// DETECTS: shield delay off-by-one at tick 5 or broken damage/durability conservation.
#[tokio::test(start_paused = true)]
async fn same_tick_shield_raise_and_release_vs_melee_attack_preserves_conservation() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Attacker").await;
    let b = s.join("Defender").await;
    let bid = b.entity();
    s.until(&a, 10, "defender paired", |st| {
        st.entities.contains_key(&bid)
    })
    .await;

    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    s.fixture_inventory(&b, &[(45, "shield", 1)]).await;
    send_move_rot(&a, [0.5, 64.0, 0.5], -90.0, 0.0, true);
    send_move_rot(&b, [2.5, 64.0, 0.5], 90.0, 0.0, true);
    s.tick(15).await;

    // 1. Same-tick initial raise + attack (< 5 ticks): shield cannot block yet -> 7.0 dmg, 0 wear.
    b.send(out::use_item(1, 1, 90.0, 0.0));
    a.send(out::attack(bid));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        b.st().health.map(|h| h.0),
        Some(13.0),
        "same-tick raise cannot block before 5t"
    );
    assert_eq!(
        b.st().inventory[45].damage().unwrap_or(0),
        0,
        "no shield wear when unblocked"
    );

    // 2. Deterministic tick-5 boundary: 5 ticks raised -> fully blocks -> hp=20.0, wear=8.
    b.send(out::player_action(out::RELEASE_USE_ITEM, [0, 0, 0], 0, 1));
    s.fixture_vitals(&b, 20.0, 20, 5.0, 0.0).await;
    s.tick(15).await;

    b.send(out::use_item(1, 2, 90.0, 0.0));
    s.settle().await;
    s.tick(5).await;
    a.send(out::attack(bid));
    s.settle().await;
    s.tick(2).await;
    assert_eq!(
        b.st().health.map(|h| h.0),
        Some(20.0),
        "tick 5 shield must block frontal sword"
    );
    assert_eq!(
        b.st().inventory[45].damage().unwrap_or(0),
        8,
        "shield wear must be floor(1+7)=8"
    );

    // 3. Same-tick release vs attack at tick 5 boundary: strict conservation invariant.
    b.send(out::player_action(out::RELEASE_USE_ITEM, [0, 0, 0], 0, 2));
    s.fixture_inventory(&b, &[(45, "shield", 1)]).await;
    s.fixture_vitals(&b, 20.0, 20, 5.0, 0.0).await;
    s.tick(15).await;

    b.send(out::use_item(1, 3, 90.0, 0.0));
    s.settle().await;
    s.tick(5).await;
    let mark = b.mark();
    b.send(out::player_action(out::RELEASE_USE_ITEM, [0, 0, 0], 0, 3));
    a.send(out::attack(bid));
    s.settle().await;
    s.tick(2).await;

    let hp = b.st().health.map(|h| h.0).expect("health");
    let wear = b.st().inventory[45].damage().unwrap_or(0);
    let took_dmg_event = b
        .events_since(mark)
        .iter()
        .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == bid));
    let blocked_cleanly = (hp - 20.0).abs() < 1e-4 && wear == 8 && !took_dmg_event;
    let landed_cleanly = (hp - 13.0).abs() < 1e-4 && wear == 0 && took_dmg_event;
    assert!(
        blocked_cleanly ^ landed_cleanly,
        "conservation violated: hp={hp}, wear={wear}, took_dmg_event={took_dmg_event}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// Raises every client to `y = 92` and drops them together onto `y = 64` at
/// `xz`. The 28-block fall exceeds the 3-block safe distance by 25
/// (`LivingEntity.calculateFallDamage`), more than 20 health, so each player
/// dies from the same fall in the same tick. Steps match the fatal fall in
/// `world/commands_deep.rs` (`+4` up, `-2` down, on ground only at `y = 64`).
async fn fatal_fall_together(s: &Server, clients: &[&Client], xz: [f64; 2]) {
    let mut y = 64.0;
    while y < 92.0 {
        y = f64::min(y + 4.0, 92.0);
        for c in clients {
            send_move(c, [xz[0], y, xz[1]], false);
        }
        s.tick(1).await;
    }
    while y > 64.0 {
        y = f64::max(y - 2.0, 64.0);
        for c in clients {
            send_move(c, [xz[0], y, xz[1]], y <= 64.0);
        }
        s.tick(1).await;
    }
    for c in clients {
        s.until(c, 12, "fatal fall killed the player", |st| {
            st.health.is_some_and(|h| h.0 <= 0.0)
        })
        .await;
    }
}

/// VANILLA: `ServerPlayer.die` -> `Player.dropEquipment` -> `Inventory.dropAll`
/// (`Inventory.java:488-501`) drops every stack through
/// `LivingEntity.createItemStackToDrop` (`LivingEntity.java:3676-3700`): an
/// `ItemEntity` at `(getX(), getEyeY() - 0.3, getZ())` with pickup delay `40`
/// and a random horizontal push. `ItemEntity.playerTouch`
/// (`ItemEntity.java:356-374`) transfers each stack into a collecting player's
/// inventory without loss or duplication.
/// EXPECT: `DropA` (`diamond x5, gold_ingot x3`) and `DropB`
///   (`diamond x4, emerald x2`) die from one fall at `[0.5, 64.0, 0.5]`; every
///   observed drop spawns at `x = z = 0.5`. After the 40-tick pickup delay,
///   `Collector` visits each observed resting position and ends with exact
///   totals `diamond=9, gold_ingot=3, emerald=2` and 0 leftover item entities.
/// DETECTS: item loss or duplication when two players drop/merge stacks on the same cell.
/// LIMITS: setup uses a real fatal fall instead of `/kill`, which needs an
///   operator. Merged stacks are followed by their last observed position.
#[tokio::test(start_paused = true)]
async fn two_players_dying_at_same_cell_and_third_collecting_conserves_all_items() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("DropA").await;
    let b = s.join("DropB").await;
    let c = s.join("Collector").await;

    send_move(&a, [0.5, 64.0, 0.5], true);
    send_move(&b, [0.5, 64.0, 0.5], true);
    walk_to(&s, &c, [8.5, 64.0, 0.5]).await;
    s.fixture_inventory(&a, &[(36, "diamond", 5), (37, "gold_ingot", 3)])
        .await;
    s.fixture_inventory(&b, &[(36, "diamond", 4), (37, "emerald", 2)])
        .await;
    s.fixture_inventory(&c, &[]).await;
    s.tick(1).await;

    let mark = c.mark();
    fatal_fall_together(&s, &[&a, &b], [0.5, 0.5]).await;
    let spawned: Vec<[f64; 3]> = c
        .events_since(mark)
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { kind, pos, .. } if kind == vanilla::entity_type("item") => Some(pos),
            _ => None,
        })
        .collect();
    assert!(
        !spawned.is_empty(),
        "vanilla keep_inventory=false (GameRules default) drops every stack through Inventory.dropAll, \
         but Collector observed no item AddEntity after both deaths (see CMB-10: items-keep policy)"
    );
    assert!(
        spawned
            .iter()
            .all(|p| (p[0] - 0.5).abs() < 1e-3 && (p[2] - 0.5).abs() < 1e-3),
        "death drops must spawn at the shared death cell x = z = 0.5: {spawned:?}"
    );

    // Pickup delay 40 (`createItemStackToDrop`), plus time to come to rest.
    s.tick(60).await;
    let item_kind = vanilla::entity_type("item");
    let resting: Vec<[f64; 3]> = c
        .st()
        .entities
        .values()
        .filter(|e| e.kind == item_kind)
        .map(|e| e.pos)
        .collect();
    for p in resting {
        walk_to(&s, &c, [p[0], 64.0, p[2]]).await;
        s.tick(2).await;
    }
    s.tick(5).await;

    assert_eq!(count_item_in_client_inv(&c, "diamond"), 9, "diamond total");
    assert_eq!(
        count_item_in_client_inv(&c, "gold_ingot"),
        3,
        "gold_ingot total"
    );
    assert_eq!(count_item_in_client_inv(&c, "emerald"), 2, "emerald total");
    let item_kind = vanilla::entity_type("item");
    let remaining_items = c
        .st()
        .entities
        .values()
        .filter(|e| e.kind == item_kind)
        .count();
    assert_eq!(remaining_items, 0, "all dropped items must be collected");
    a.assert_healthy();
    b.assert_healthy();
    c.assert_healthy();
}

async fn place_bed_at(s: &Server, c: &Client, below: [i32; 3], seq: i32) {
    let bed_pos = [below[0], below[1] + 1, below[2]];
    s.fixture_inventory(c, &[(36, "white_bed", 1)]).await;
    let cur = c.position();
    let lane_z = below[2] as f64 + 0.5;
    walk_to(s, c, [cur[0], 64.0, lane_z]).await;
    let stand = [below[0] as f64 - 1.5, 64.0, lane_z];
    walk_to(s, c, stand).await;
    send_move_rot(c, stand, 180.0, 0.0, true);
    s.tick(1).await;
    c.send(out::use_item_on(0, below, 1, [0.5, 1.0, 0.5], false, seq));
    s.until(c, 8, "white_bed placed", |st| {
        st.block(bed_pos)
            .is_some_and(|id| vanilla::describe_state(id).starts_with("white_bed["))
    })
    .await;
}

/// VANILLA: `SleepStatus.sleepersNeeded(100)` (`SleepStatus.java:26-28`) returns
/// `max(1, ceil(2 * 100 / 100.0)) = 2` for 2 non-spectator players, and
/// `ServerLevel.tick` (`ServerLevel.java:350-363`) checks both `areEnoughSleeping`
/// and `areEnoughDeepSleeping` (`Player.isSleepingLongEnough`: `sleepCounter >= 100`).
/// EXPECT: at night (`13000`), `A` sleeping alone for 110 ticks does NOT skip
///   night; once `B` also enters a bed, night does NOT skip at 50 ticks, then
///   skips to morning (`time % 24000 < 1000`) by 105 ticks after `B` entered bed.
/// DETECTS: 1 player skipping night under default 100% rule, or counting the
///   first sleeper's timer instead of requiring all sleepers to reach 100 ticks.
#[tokio::test(start_paused = true)]
async fn multiplayer_sleep_percentage_100_waits_for_second_sleeper_then_skips_100_ticks_after() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SleeperA").await;
    let b = s.join("SleeperB").await;
    s.fixture_time(13_000, false).await;

    place_bed_at(&s, &a, [2, 63, -2], 1).await;
    place_bed_at(&s, &b, [2, 63, 2], 1).await;

    // A enters bed 1 alone.
    let m_a = a.mark();
    a.send(out::use_item_on(
        0,
        [2, 64, -2],
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(110).await;

    let t_alone = latest_clock_ticks(&a.events_since(m_a));
    assert!(
        t_alone.is_none_or(|t| (t % 24_000) >= 13_000),
        "1 of 2 sleeping with 100% rule must NOT skip night (t={t_alone:?})"
    );

    // B enters bed 2: must not skip at 50t, must skip by 105t.
    let m_b = a.mark();
    b.send(out::use_item_on(
        0,
        [2, 64, 2],
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(50).await;

    let t_mid = latest_clock_ticks(&a.events_since(m_b));
    assert!(
        t_mid.is_none_or(|t| (t % 24_000) >= 13_000),
        "must not skip before 2nd sleeper reaches 100 ticks (t={t_mid:?})"
    );

    s.tick(55).await;
    let t_end = latest_clock_ticks(&a.events_since(m_b));
    assert!(
        t_end.is_some_and(|t| (t % 24_000) < 1000),
        "expected morning (<1000 mod 24000) at 105t after 2nd sleeper entered bed, got {t_end:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `GameRules.PLAYERS_SLEEPING_PERCENTAGE` (`players_sleeping_percentage`)
/// set to `50` yields `SleepStatus.sleepersNeeded(50) = max(1, ceil(2 * 50 / 100.0)) = 1`.
/// EXPECT: with `gamerule players_sleeping_percentage 50`, `A` sleeping alone while
///   `B` remains awake does not skip at 50 ticks, then skips night to morning
///   (`time % 24000 < 1000`) by 105 ticks.
/// DETECTS: ignoring `players_sleeping_percentage` gamerule or wrong `ceil` math.
/// PATH: operator `SleeperA` sets the rule with `/gamerule`, verified by
///   `commands.gamerule.set[players_sleeping_percentage,50]`.
#[tokio::test(start_paused = true)]
async fn multiplayer_sleep_percentage_50_skips_night_with_one_of_two_sleeping() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("SleeperA").await;
    let b = s.join("AwakeB").await;
    s.grant_operator(&a).await;
    s.command_feedback(
        &a,
        "gamerule players_sleeping_percentage 50",
        "commands.gamerule.set[players_sleeping_percentage,50]",
        5,
    )
    .await;
    s.fixture_time(13_000, false).await;

    place_bed_at(&s, &a, [2, 63, -2], 1).await;
    walk_to(&s, &b, [0.5, 64.0, 2.5]).await;
    walk_to(&s, &b, [2.5, 64.0, 2.5]).await;
    s.tick(1).await;

    let mark = a.mark();
    a.send(out::use_item_on(
        0,
        [2, 64, -2],
        1,
        [0.5, 0.5625, 0.5],
        false,
        2,
    ));
    s.settle().await;
    s.tick(50).await;
    let t_mid = latest_clock_ticks(&a.events_since(mark));
    assert!(
        t_mid.is_none_or(|t| (t % 24_000) >= 13_000),
        "must not skip before 100 sleep ticks (t={t_mid:?})"
    );

    s.tick(55).await;
    let t_end = latest_clock_ticks(&a.events_since(mark));
    assert!(
        t_end.is_some_and(|t| (t % 24_000) < 1000),
        "1 of 2 sleeping with percentage=50 must skip night by 105 ticks, got {t_end:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}
