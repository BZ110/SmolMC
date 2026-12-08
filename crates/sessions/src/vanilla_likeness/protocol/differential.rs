//! Shared dual-backend behavioral parity scenarios (`Awaiting validation`).
//!
//! Each `scenario_*` function executes the **exact same behavioral assertions**
//! (traced exclusively to `unz/`) against BOTH:
//! - SmolMC (`smolmc_*`, run in the normal `vanilla_likeness::` suite), and
//! - live unmodified vanilla 26.3 (`stock_*`, `#[ignore]`, run with `--ignored`).
//!
//! A failure on `stock_*` indicates a bug in the scenario expectation or stock
//! harness; a failure on `smolmc_*` records a SmolMC parity gap or discrepancy.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb};

fn desc(c: &Client, pos: [i32; 3]) -> String {
    c.st()
        .block(pos)
        .map(vanilla::describe_state)
        .unwrap_or_else(|| "<unloaded>".into())
}

fn sound_name(sound: i32, inline: &Option<String>) -> String {
    inline
        .clone()
        .unwrap_or_else(|| format!("minecraft:{}", vanilla::sound_name(sound)))
}

fn sounds_of(ev: &[Event]) -> Vec<(u64, String, i32, f32, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Sound {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            }
            | Cb::SoundEntity {
                sound,
                inline,
                source,
                volume,
                pitch,
                ..
            } => Some((e.tick, sound_name(*sound, inline), *source, *volume, *pitch)),
            _ => None,
        })
        .collect()
}

fn first_block_tick(ev: &[Event], pos: [i32; 3], want: i32) -> Option<u64> {
    ev.iter().find_map(|e| match &e.pkt {
        Cb::BlockUpdate { pos: p, state } if *p == pos && *state == want => Some(e.tick),
        Cb::SectionBlocks { updates } => updates
            .iter()
            .find_map(|(p, s)| (*p == pos && *s == want).then_some(e.tick)),
        _ => None,
    })
}

/// Generates paired `smolmc_<name>` (normal suite) and `stock_<name>` (`#[ignore]`
/// live vanilla 26.3) tests from a single shared `async fn(&Backend)` scenario.
macro_rules! dual_scenario {
    ($name:ident, $body:path) => {
        mod $name {
            use super::*;
            #[tokio::test(start_paused = true)]
            async fn smolmc() {
                let b = Backend::smolmc(Spec::survival()).await;
                $body(&b).await;
            }
            #[tokio::test]
            #[ignore = "needs the stock 26.3 reference server"]
            async fn stock() {
                let b = Backend::stock("smolmc-flat").await;
                $body(&b).await;
            }
        }
    };
}

/// VANILLA: `RedstoneTorchBlock.java` (`TOGGLE_DELAY = 2`): powering the
/// attached support block turns the torch OFF after exactly 2 ticks, and
/// unpowering turns it ON after exactly 2 ticks.
async fn scenario_redstone_torch_2_tick_inverter(b: &Backend) {
    let a = b.join("Actor").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;
    let lever = [1, 64, 0];
    let block = [2, 64, 0];
    let torch = [2, 65, 0];
    b.set_block(block, "stone", &[]).await;
    b.set_block(
        lever,
        "lever",
        &[("face", "wall"), ("facing", "west"), ("powered", "false")],
    )
    .await;
    b.set_block(torch, "redstone_torch", &[("lit", "true")])
        .await;
    b.tick(1).await;

    // Pull lever ON -> torch stays lit=true at tick +1, flips lit=false at tick +2.
    a.send(out::use_item_on(0, lever, 4, [0.0, 0.5, 0.5], false, 1));
    b.quiet().await;
    assert!(
        desc(&a, torch).contains("lit=true"),
        "torch lit at t+0: {}",
        desc(&a, torch)
    );
    b.tick(1).await;
    assert!(
        desc(&a, torch).contains("lit=true"),
        "torch still lit at t+1: {}",
        desc(&a, torch)
    );
    b.tick(1).await;
    assert!(
        desc(&a, torch).contains("lit=false"),
        "torch inverted off at t+2: {}",
        desc(&a, torch)
    );

    // Pull lever OFF -> torch stays lit=false at tick +1, flips lit=true at tick +2.
    a.send(out::use_item_on(0, lever, 4, [0.0, 0.5, 0.5], false, 2));
    b.quiet().await;
    assert!(
        desc(&a, torch).contains("lit=false"),
        "torch still off at t+0: {}",
        desc(&a, torch)
    );
    b.tick(1).await;
    assert!(
        desc(&a, torch).contains("lit=false"),
        "torch still off at t+1: {}",
        desc(&a, torch)
    );
    b.tick(1).await;
    assert!(
        desc(&a, torch).contains("lit=true"),
        "torch inverted on at t+2: {}",
        desc(&a, torch)
    );
    a.assert_healthy();
}

/// VANILLA: `RepeaterBlock.java` + `DiodeBlock.java`: delay=2 repeater waits
/// exactly 4 ticks (`2 * delay`); side repeater locks output state.
async fn scenario_repeater_delay_and_side_lock(b: &Backend) {
    let a = b.join("Actor").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;
    for x in 1..=5 {
        for z in 0..=2 {
            b.set_block([x, 63, z], "stone", &[]).await;
        }
    }
    let lever = [1, 64, 0];
    let rep = [2, 64, 0];
    let out_wire = [3, 64, 0];
    let side_rep = [2, 64, 1];
    let side_lever = [2, 64, 2];
    b.set_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    // Repeater facing=west means input is west (-X, lever at x=1) and output is east (+X, wire at x=3).
    b.set_block(
        rep,
        "repeater",
        &[
            ("facing", "west"),
            ("delay", "2"),
            ("locked", "false"),
            ("powered", "false"),
        ],
    )
    .await;
    b.set_block(out_wire, "redstone_wire", &[("power", "0")])
        .await;
    b.set_block(
        side_rep,
        "repeater",
        &[
            ("facing", "south"),
            ("delay", "1"),
            ("locked", "false"),
            ("powered", "false"),
        ],
    )
    .await;
    b.set_block(
        side_lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    b.tick(1).await;

    // Turn main lever ON -> delay=2 = 4 ticks.
    a.send(out::use_item_on(0, lever, 1, [0.5, 0.5, 0.5], false, 1));
    b.quiet().await;
    b.tick(3).await;
    assert!(
        desc(&a, rep).contains("powered=false"),
        "delay=2 repeater still off at +3t: {}",
        desc(&a, rep)
    );
    b.tick(1).await;
    assert!(
        desc(&a, rep).contains("powered=true"),
        "delay=2 repeater on at +4t: {}",
        desc(&a, rep)
    );
    assert!(
        desc(&a, out_wire).contains("power=15"),
        "output wire power=15: {}",
        desc(&a, out_wire)
    );

    // Power side lever -> side repeater powers after 2 ticks -> locks main repeater.
    a.send(out::use_item_on(
        0,
        side_lever,
        1,
        [0.5, 0.5, 0.5],
        false,
        2,
    ));
    b.quiet().await;
    b.tick(3).await;
    assert!(
        desc(&a, rep).contains("locked=true"),
        "main repeater locked: {}",
        desc(&a, rep)
    );

    // Turn main lever OFF while locked -> output must remain powered=true!
    a.send(out::use_item_on(0, lever, 1, [0.5, 0.5, 0.5], false, 3));
    b.quiet().await;
    b.tick(6).await;
    assert!(
        desc(&a, rep).contains("powered=true"),
        "locked repeater must hold powered=true: {}",
        desc(&a, rep)
    );
    a.assert_healthy();
}

/// VANILLA: `PistonBaseBlock.java` + `PistonStructureResolver.java`: piston
/// pushes a stone block 1 cell east and cannot push obsidian.
async fn scenario_piston_pushes_stone_and_refuses_obsidian(b: &Backend) {
    let a = b.join("Actor").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;
    let lever = [1, 64, 0];
    let piston = [2, 64, 0];
    let stone_pos = [3, 64, 0];
    let pushed_pos = [4, 64, 0];
    b.set_block([1, 63, 0], "stone", &[]).await;
    b.set_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    b.set_block(
        piston,
        "piston",
        &[("facing", "east"), ("extended", "false")],
    )
    .await;
    b.set_block(stone_pos, "stone", &[]).await;
    b.set_block(pushed_pos, "air", &[]).await;
    b.tick(1).await;

    a.send(out::use_item_on(0, lever, 1, [0.5, 0.5, 0.5], false, 1));
    b.quiet().await;
    b.tick(4).await;
    assert!(
        desc(&a, piston).contains("extended=true"),
        "piston extended: {}",
        desc(&a, piston)
    );
    assert!(
        desc(&a, stone_pos).starts_with("piston_head["),
        "piston_head at [3,64,0]: {}",
        desc(&a, stone_pos)
    );
    assert_eq!(
        a.st().block(pushed_pos),
        Some(vanilla::default_state("stone")),
        "stone pushed to [4,64,0]"
    );

    // Obsidian immovable: second piston at z=2 facing east into obsidian.
    let lever2 = [1, 64, 2];
    let piston2 = [2, 64, 2];
    let obs_pos = [3, 64, 2];
    b.set_block([1, 63, 2], "stone", &[]).await;
    b.set_block(
        lever2,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    b.set_block(
        piston2,
        "piston",
        &[("facing", "east"), ("extended", "false")],
    )
    .await;
    b.set_block(obs_pos, "obsidian", &[]).await;
    b.tick(1).await;

    a.send(out::use_item_on(0, lever2, 1, [0.5, 0.5, 0.5], false, 2));
    b.quiet().await;
    b.tick(4).await;
    assert!(
        desc(&a, piston2).contains("extended=false"),
        "obsidian blocks piston extension: {}",
        desc(&a, piston2)
    );
    assert_eq!(
        a.st().block(obs_pos),
        Some(vanilla::default_state("obsidian")),
        "obsidian unmoved"
    );
    a.assert_healthy();
}

/// VANILLA: `LiquidBlock.shouldSpreadLiquid` + `WaterFluid.getTickDelay` = 5:
/// placing water beside lava source forms `obsidian` with `LevelEvent(1501)`
/// (fizz), and placing a torch on tick 4 never delays water's 5-tick spread (`FLU-01`).
async fn scenario_water_lava_obsidian_fizz_and_torch_concurrent_5t_spread(b: &Backend) {
    let a = b.join("Actor").await;
    let obs = b.join("Watcher").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], Some((0.0, 45.0)))
        .await;
    b.move_player(&obs, "Watcher", [0.5, 64.0, -2.5], None)
        .await;

    // 1. Water next to lava source -> obsidian + LevelEvent(1501) at lava pos.
    b.set_block([1, 64, 2], "lava", &[("level", "0")]).await;
    b.set_hotbar0(&a, "Actor", Some(("water_bucket", 1))).await;
    let wm = obs.mark();
    a.send(out::use_item(0, 1, 0.0, 45.0));
    b.quiet().await;
    b.tick(2).await;
    assert_eq!(
        a.st().block([1, 64, 2]),
        Some(vanilla::default_state("obsidian")),
        "lava source cooled to obsidian"
    );
    let w_ev = obs.events_since(wm);
    assert!(
        w_ev.iter().any(|e| matches!(
            e.pkt,
            Cb::LevelEvent {
                kind: 1501,
                pos: [1, 64, 2],
                data: 0,
                global: false
            }
        )),
        "expected LevelEvent(1501) fizz at [1,64,2]:\n{}",
        fmt_events(&w_ev)
    );

    // 2. Concurrent lighting (torch placed at tick +4) must NOT delay water spread past exact tick +5 (`FLU-01`).
    b.move_player(&a, "Actor", [10.5, 64.0, 0.5], Some((0.0, 45.0)))
        .await;
    b.set_hotbar_slots(&a, "Actor", &[(0, "water_bucket", 1), (1, "torch", 4)])
        .await;
    let mark = a.mark();
    a.send(out::use_item(0, 2, 0.0, 45.0));
    b.quiet().await;
    b.tick(1).await;
    let water0 = vanilla::state("water", &[("level", "0")]);
    let water1 = vanilla::state("water", &[("level", "1")]);
    assert_eq!(
        a.st().block([10, 64, 2]),
        Some(water0),
        "water source placed at [10,64,2]"
    );
    // Switch to torch and place a torch at [8, 64, 0] on tick +4 (1 tick before spread is due).
    a.send(out::set_carried_item(1));
    b.tick(3).await;
    assert_eq!(
        a.st().block([11, 64, 2]),
        Some(vanilla::default_state("air")),
        "not spread yet at tick +4"
    );
    a.send(out::use_item_on(
        0,
        [8, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        3,
    ));
    b.quiet().await;
    b.tick(1).await;
    assert_eq!(
        a.st().block([11, 64, 2]),
        Some(water1),
        "water[level=1] must arrive at exact tick +5 even with torch placed at tick +4"
    );
    let _ = first_block_tick(&a.events_since(mark), [11, 64, 2], water1);
    a.assert_healthy();
    obs.assert_healthy();
}

/// VANILLA: `HopperBlockEntity.java` (`MOVE_ITEM_SPEED = 8`): hopper transfers
/// 1 item per 8 ticks from an input chest into an output chest, and redstone
/// power locks it (`enabled=false`).
async fn scenario_hopper_8_tick_transfer_and_redstone_lock(b: &Backend) {
    let a = b.join("Actor").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;
    let top_chest = [2, 65, 0];
    let hopper = [2, 64, 0];
    let out_chest = [3, 64, 0];
    let lock_lever = [2, 64, 1];
    b.set_block([2, 63, 1], "stone", &[]).await;
    b.set_block(out_chest, "chest", &[("facing", "north")])
        .await;
    b.set_block(hopper, "hopper", &[("facing", "east"), ("enabled", "true")])
        .await;
    b.set_block(top_chest, "chest", &[("facing", "north")])
        .await;
    b.set_block(
        lock_lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "true")],
    )
    .await;
    b.tick(2).await;
    assert!(
        desc(&a, hopper).contains("enabled=false"),
        "powered lever must lock hopper: {}",
        desc(&a, hopper)
    );

    // Put 3 stone into top_chest while hopper is locked.
    b.set_hotbar0(&a, "Actor", Some(("stone", 3))).await;
    a.send(out::use_item_on(0, top_chest, 4, [0.0, 0.5, 0.5], false, 1));
    b.quiet().await;
    b.tick(2).await;
    let tw = a.st().window.expect("top chest open").0;
    let st_id = a.st().window_state;
    a.send(out::container_click(
        tw,
        st_id,
        54,
        0,
        out::QUICK_MOVE,
        &[],
        None,
    ));
    b.quiet().await;
    a.send(out::container_close(tw));
    b.tick(12).await;

    // Unlock hopper -> wait 26 ticks (3 transfers at 8t each) -> check output chest has all 3 stone.
    a.send(out::use_item_on(
        0,
        lock_lever,
        1,
        [0.5, 0.5, 0.5],
        false,
        2,
    ));
    b.quiet().await;
    b.tick_bulk(30).await;
    assert!(
        desc(&a, hopper).contains("enabled=true"),
        "unpowered hopper enabled: {}",
        desc(&a, hopper)
    );

    a.send(out::use_item_on(0, out_chest, 4, [0.0, 0.5, 0.5], false, 3));
    b.quiet().await;
    b.tick(2).await;
    let ow = a.st().window.expect("output chest open").0;
    let slot0 = a.st().window_items.first().cloned().unwrap_or_default();
    assert_eq!(
        (slot0.name(), slot0.count),
        ("stone", 3),
        "hopper must move all 3 stone into output chest"
    );
    a.send(out::container_close(ow));
    b.tick(1).await;
    a.assert_healthy();
}

/// VANILLA: `CampfireBlock.java` + `CampfireBlockEntity.java`: campfire holds
/// up to 4 raw `beef` (5th rejected) and ejects `cooked_beef` after 600 ticks.
async fn scenario_campfire_4_slot_cap_and_600_tick_cook(b: &Backend) {
    let a = b.join("Camper").await;
    b.freeze().await;
    b.move_player(&a, "Camper", [0.5, 64.0, 0.5], None).await;
    let camp = [2, 64, 0];
    b.set_block(camp, "campfire", &[("lit", "true")]).await;
    b.set_hotbar0(&a, "Camper", Some(("beef", 6))).await;
    b.tick(1).await;

    let mark = a.mark();
    for seq in 1..=5 {
        a.send(out::use_item_on(0, camp, 1, [0.5, 0.4375, 0.5], false, seq));
        b.quiet().await;
        b.tick(1).await;
    }
    b.refresh_inventory(&a).await;
    assert_eq!(
        a.st().inventory[36].count,
        2,
        "4 of 6 beef placed on campfire, 5th rejected -> 2 left"
    );

    // Not done before tick 590.
    b.tick_bulk(585).await;
    let count_cooked = |ev: &[Event]| -> i32 {
        let item_kind = vanilla::entity_type("item");
        ev.iter()
            .filter_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, .. } if kind == item_kind => Some(id),
                _ => None,
            })
            .filter_map(|id| {
                ev.iter().find_map(|m| match &m.pkt {
                    Cb::EntityData { id: mid, values } if *mid == id => {
                        values.iter().find_map(|(k, v)| match v {
                            MetaValue::Stack(st) if *k == 8 && st.name() == "cooked_beef" => {
                                Some(st.count)
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                })
            })
            .sum()
    };
    assert_eq!(
        count_cooked(&a.events_since(mark)),
        0,
        "no cooked_beef ejected before 600 ticks"
    );
    b.tick_bulk(25).await;
    assert_eq!(
        count_cooked(&a.events_since(mark)),
        4,
        "all 4 cooked_beef ejected after 600 ticks"
    );
    a.assert_healthy();
}

/// VANILLA: `SleepStatus.java`: with 2 survival players and default 100%
/// sleeping rule, 1 sleeper at night (13000) for 105 ticks does NOT skip night;
/// once both sleep, night skips to morning (`< 1000 mod 24000`) by 105 ticks.
async fn scenario_sleep_quorum_100_percent_two_players(b: &Backend) {
    let a = b.join("SleeperA").await;
    let c = b.join("SleeperB").await;
    b.freeze().await;
    b.time_set(13_000).await;
    b.move_player(&a, "SleeperA", [0.5, 64.0, -2.5], Some((180.0, 0.0)))
        .await;
    b.move_player(&c, "SleeperB", [0.5, 64.0, 2.5], Some((180.0, 0.0)))
        .await;

    // Place two complete beds (foot + head).
    b.set_block(
        [2, 64, -2],
        "white_bed",
        &[("facing", "east"), ("part", "foot")],
    )
    .await;
    b.set_block(
        [3, 64, -2],
        "white_bed",
        &[("facing", "east"), ("part", "head")],
    )
    .await;
    b.set_block(
        [2, 64, 2],
        "white_bed",
        &[("facing", "east"), ("part", "foot")],
    )
    .await;
    b.set_block(
        [3, 64, 2],
        "white_bed",
        &[("facing", "east"), ("part", "head")],
    )
    .await;
    b.tick(1).await;

    let latest_clock = |ev: &[Event]| -> Option<i64> {
        ev.iter().rev().find_map(|e| match &e.pkt {
            Cb::SetTime { clocks, .. } if !clocks.is_empty() => Some(clocks[0].1),
            _ => None,
        })
    };

    // A sleeps alone for 105 ticks -> must NOT skip night.
    let ma = a.mark();
    a.send(out::use_item_on(
        0,
        [2, 64, -2],
        1,
        [0.5, 0.5625, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    b.tick_bulk(105).await;
    let t_alone = latest_clock(&a.events_since(ma));
    assert!(
        t_alone.is_none_or(|t| (t % 24_000) >= 13_000),
        "1/2 sleeping must not skip night: {t_alone:?}"
    );

    // B also sleeps -> must not skip early (20t < 100t; kept short because
    // ServerPlayer.doTick keeps ticking while `tick freeze` is active on stock),
    // then skips to morning after 100 sleep ticks.
    let mb = a.mark();
    c.send(out::use_item_on(
        0,
        [2, 64, 2],
        1,
        [0.5, 0.5625, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    b.tick_bulk(20).await;
    let t_mid = latest_clock(&a.events_since(mb));
    assert!(
        t_mid.is_none_or(|t| (t % 24_000) >= 13_000),
        "must not skip at 20t: {t_mid:?}"
    );
    b.tick_bulk(85).await;
    let t_end = latest_clock(&a.events_since(mb));
    assert!(
        t_end.is_some_and(|t| (t % 24_000) < 1000),
        "2/2 sleeping must skip to morning, got {t_end:?}"
    );
    a.assert_healthy();
    c.assert_healthy();
}

/// VANILLA: `DoorBlock.java` + `BlockTransformer.java` + `LivingEntity.drop`:
/// unified dual-backend check of actor sound exclusion (door/hoe) and drop swing.
async fn scenario_sound_exclusions_and_drop_swing(b: &Backend) {
    let a = b.join("Actor").await;
    let o = b.join("Observer").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;
    b.move_player(&o, "Observer", [0.5, 64.0, 2.5], None).await;

    // Oak door toggle: observer hears open sound, actor does NOT.
    b.set_block(
        [2, 64, 0],
        "oak_door",
        &[
            ("facing", "east"),
            ("half", "lower"),
            ("hinge", "left"),
            ("open", "false"),
        ],
    )
    .await;
    b.set_block(
        [2, 65, 0],
        "oak_door",
        &[
            ("facing", "east"),
            ("half", "upper"),
            ("hinge", "left"),
            ("open", "false"),
        ],
    )
    .await;
    b.tick(1).await;
    let am = a.mark();
    let om = o.mark();
    a.send(out::use_item_on(
        0,
        [2, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    b.tick(1).await;
    assert!(desc(&a, [2, 64, 0]).contains("open=true"));
    assert!(
        sounds_of(&o.events_since(om))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:block.wooden_door.open"),
        "observer hears door open"
    );
    assert!(
        !sounds_of(&a.events_since(am))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:block.wooden_door.open"),
        "actor excluded from door open"
    );

    // Drop 1 of 10 stone: observer sees SwingAnimation, dropper does NOT, slot 36 has 9 after resync.
    b.set_hotbar0(&a, "Actor", Some(("stone", 10))).await;
    let aid = a.entity();
    let am = a.mark();
    let om = o.mark();
    a.send(out::player_action(out::DROP_ITEM, [0, 0, 0], 0, 0));
    b.quiet().await;
    b.tick(2).await;
    b.refresh_inventory(&a).await;
    assert_eq!(
        a.st().inventory[36].count,
        9,
        "dropper hotbar 0 holds 9 stone"
    );
    let saw_swing = |ev: &[Event]| {
        ev.iter()
            .any(|e| e.id == cb::SWING_ANIMATION && Rd::new(&e.raw).varint().ok() == Some(aid))
    };
    assert!(
        saw_swing(&o.events_since(om)),
        "observer sees dropper SwingAnimation"
    );
    assert!(
        !saw_swing(&a.events_since(am)),
        "dropper excluded from own SwingAnimation"
    );
    a.assert_healthy();
    o.assert_healthy();
}

/// VANILLA: `DispenserBlock.java` (`TRIGGER_DURATION = 4`) & `DropperBlock.java`:
/// powering a dispenser containing an `arrow` fires an `arrow` entity after 4 ticks;
/// powering a dropper containing `stone` ejects a `stone` item entity after 4 ticks.
async fn scenario_dispenser_shoots_arrow_and_dropper_ejects_item(b: &Backend) {
    let a = b.join("Actor").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;

    // 1. Dispenser facing east with 1 arrow + floor lever at west.
    let d_lever = [1, 64, 0];
    let disp = [2, 64, 0];
    b.set_block([1, 63, 0], "stone", &[]).await;
    b.set_block(
        d_lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    b.set_block(
        disp,
        "dispenser",
        &[("facing", "east"), ("triggered", "false")],
    )
    .await;
    b.set_hotbar0(&a, "Actor", Some(("arrow", 1))).await;
    b.tick(1).await;

    // Open dispenser (3x3 = 9 slots, hotbar 0 = slot 36 in DispenserMenu) and quick-move arrow in.
    a.send(out::use_item_on(0, disp, 4, [0.0, 0.5, 0.5], false, 1));
    b.quiet().await;
    b.tick(2).await;
    let dw = a.st().window.expect("dispenser open").0;
    let st_id = a.st().window_state;
    a.send(out::container_click(
        dw,
        st_id,
        36,
        0,
        out::QUICK_MOVE,
        &[],
        None,
    ));
    b.quiet().await;
    a.send(out::container_close(dw));
    b.tick(1).await;

    let dm = a.mark();
    a.send(out::use_item_on(0, d_lever, 1, [0.5, 0.5, 0.5], false, 2));
    b.quiet().await;
    b.tick(3).await;
    let arrow_type = vanilla::entity_type("arrow");
    assert!(
        !a.events_since(dm)
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_type)),
        "dispenser must not fire arrow before 4 ticks"
    );
    b.tick(2).await;
    assert!(
        a.events_since(dm)
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == arrow_type)),
        "dispenser must fire arrow entity at tick +4"
    );

    // 2. Dropper facing east with 1 stone + floor lever at west.
    let dr_lever = [1, 64, 3];
    let drop = [2, 64, 3];
    b.set_block([1, 63, 3], "stone", &[]).await;
    b.set_block(
        dr_lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    b.set_block(
        drop,
        "dropper",
        &[("facing", "east"), ("triggered", "false")],
    )
    .await;
    b.set_hotbar0(&a, "Actor", Some(("stone", 1))).await;
    b.tick(1).await;

    a.send(out::use_item_on(0, drop, 4, [0.0, 0.5, 0.5], false, 3));
    b.quiet().await;
    b.tick(2).await;
    let drw = a.st().window.expect("dropper open").0;
    let st_id = a.st().window_state;
    a.send(out::container_click(
        drw,
        st_id,
        36,
        0,
        out::QUICK_MOVE,
        &[],
        None,
    ));
    b.quiet().await;
    a.send(out::container_close(drw));
    b.tick(1).await;

    let drm = a.mark();
    a.send(out::use_item_on(0, dr_lever, 1, [0.5, 0.5, 0.5], false, 4));
    b.quiet().await;
    b.tick(5).await;
    let item_type = vanilla::entity_type("item");
    assert!(
        a.events_since(drm)
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == item_type)),
        "dropper must eject item entity when powered"
    );
    a.assert_healthy();
}

/// VANILLA: `ComparatorBlock.java` + `AbstractContainerMenu.getRedstoneSignalFromContainer`:
/// comparator reads chest fullness (`1` stack of 64 in 27-slot chest -> `floor(1 + 14/27) = 1`;
/// `2` stacks -> `floor(1 + 28/27) = 2`), and subtract mode computes `max(0, rear - side)`.
async fn scenario_comparator_reads_chest_fill_and_subtract_mode(b: &Backend) {
    let a = b.join("Actor").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;
    for x in 1..=4 {
        for z in 0..=2 {
            b.set_block([x, 63, z], "stone", &[]).await;
        }
    }
    let chest = [2, 64, 0];
    let cmp = [3, 64, 0];
    let wire = [4, 64, 0];
    b.set_block(chest, "chest", &[("facing", "north")]).await;
    // Comparator facing=west reads rear at west (x=2, chest) and outputs east (x=4, wire).
    b.set_block(
        cmp,
        "comparator",
        &[
            ("facing", "west"),
            ("mode", "compare"),
            ("powered", "false"),
        ],
    )
    .await;
    b.set_block(wire, "redstone_wire", &[("power", "0")]).await;
    b.tick(2).await;
    assert!(
        desc(&a, wire).contains("power=0"),
        "empty chest comparator power=0: {}",
        desc(&a, wire)
    );

    // Insert 2 full stacks (128 stone) -> floor(1 + (2/27)*14) = floor(2.037) = 2.
    b.set_hotbar_slots(&a, "Actor", &[(0, "stone", 64), (1, "stone", 64)])
        .await;
    a.send(out::use_item_on(0, chest, 4, [0.0, 0.5, 0.5], false, 1));
    b.quiet().await;
    b.tick(2).await;
    let cw = a.st().window.expect("chest open").0;
    for slot in [54_i16, 55] {
        let st_id = a.st().window_state;
        a.send(out::container_click(
            cw,
            st_id,
            slot,
            0,
            out::QUICK_MOVE,
            &[],
            None,
        ));
        b.quiet().await;
        b.tick(1).await;
    }
    a.send(out::container_close(cw));
    b.tick(4).await;
    assert!(
        desc(&a, wire).contains("power=2"),
        "2 stacks in chest -> power=2: {}",
        desc(&a, wire)
    );

    // Toggle comparator to subtract mode and feed side power 15 from [3,64,1] -> max(0, 2 - 15) = 0.
    a.send(out::use_item_on(0, cmp, 1, [0.5, 0.5, 0.5], false, 2));
    b.quiet().await;
    b.set_block([3, 64, 1], "redstone_block", &[]).await;
    b.tick(4).await;
    assert!(
        desc(&a, cmp).contains("mode=subtract"),
        "comparator switched to subtract: {}",
        desc(&a, cmp)
    );
    assert!(
        desc(&a, wire).contains("power=0"),
        "subtract mode max(0, 2-15)=0: {}",
        desc(&a, wire)
    );
    a.assert_healthy();
}

/// VANILLA: `ObserverBlock.java` (2t delay, 2t pulse) + `CopperBulbBlock.java`
/// (toggles `lit` on rising edge, holds on falling edge).
async fn scenario_observer_2_tick_pulse_and_copper_bulb_toggle(b: &Backend) {
    let a = b.join("Actor").await;
    b.freeze().await;
    b.move_player(&a, "Actor", [0.5, 64.0, 0.5], None).await;
    let target = [2, 64, 0];
    let obs = [3, 64, 0];
    let bulb = [4, 64, 0];
    b.set_block(target, "air", &[]).await;
    // Observer facing=west watches x=2 and outputs east to copper_bulb at x=4.
    b.set_block(obs, "observer", &[("facing", "west"), ("powered", "false")])
        .await;
    b.set_block(
        bulb,
        "copper_bulb",
        &[("lit", "false"), ("powered", "false")],
    )
    .await;
    b.set_hotbar0(&a, "Actor", Some(("stone", 1))).await;
    b.tick(2).await;

    // Place stone in front of observer -> observer pulses at +2t for 2t, toggling bulb lit=true.
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    b.quiet().await;
    b.tick(1).await;
    assert!(
        desc(&a, obs).contains("powered=false"),
        "observer not yet powered at +1t: {}",
        desc(&a, obs)
    );
    b.tick(1).await;
    assert!(
        desc(&a, obs).contains("powered=true"),
        "observer powered at +2t: {}",
        desc(&a, obs)
    );
    assert!(
        desc(&a, bulb).contains("lit=true"),
        "copper_bulb lit=true on rising edge: {}",
        desc(&a, bulb)
    );
    b.tick(2).await;
    assert!(
        desc(&a, obs).contains("powered=false"),
        "observer pulse ends at +4t: {}",
        desc(&a, obs)
    );
    assert!(
        desc(&a, bulb).contains("lit=true"),
        "copper_bulb holds lit=true on falling edge: {}",
        desc(&a, bulb)
    );
    a.assert_healthy();
}

/// VANILLA: `AbstractFurnaceBlockEntity.java`: furnace smelts `raw_iron` with `coal`
/// into `iron_ingot` in exact 200 ticks (not complete before tick 195, complete by 202).
async fn scenario_furnace_smelts_raw_iron_in_200_ticks(b: &Backend) {
    let a = b.join("Smelter").await;
    b.freeze().await;
    b.move_player(&a, "Smelter", [0.5, 64.0, 0.5], None).await;
    let furn = [2, 64, 0];
    b.set_block(furn, "furnace", &[("facing", "west"), ("lit", "false")])
        .await;
    b.set_hotbar_slots(&a, "Smelter", &[(0, "raw_iron", 1), (1, "coal", 1)])
        .await;
    b.tick(1).await;

    a.send(out::use_item_on(0, furn, 4, [0.0, 0.5, 0.5], false, 1));
    b.quiet().await;
    b.tick(2).await;
    let fw = a.st().window.expect("furnace open").0;
    // FurnaceMenu slots: 0 input, 1 fuel, 2 output, 3..30 main, 30..39 hotbar.
    for slot in [30_i16, 31] {
        let st_id = a.st().window_state;
        a.send(out::container_click(
            fw,
            st_id,
            slot,
            0,
            out::QUICK_MOVE,
            &[],
            None,
        ));
        b.quiet().await;
        b.tick(1).await;
    }
    b.tick_bulk(190).await;
    let mid = a.st().window_items.get(2).cloned().unwrap_or_default();
    assert!(
        mid.is_empty(),
        "furnace output must still be empty before 200t, got {}",
        mid.show()
    );
    b.tick_bulk(15).await;
    let done = a.st().window_items.get(2).cloned().unwrap_or_default();
    assert_eq!(
        (done.name(), done.count),
        ("iron_ingot", 1),
        "furnace must output 1 iron_ingot at 200t"
    );
    assert!(
        desc(&a, furn).contains("lit=true"),
        "furnace remains lit while coal burns"
    );
    a.send(out::container_close(fw));
    b.tick(1).await;
    a.assert_healthy();
}

/// VANILLA: `ComposterBlock.java`: `pumpkin_pie` has 100% fill chance (`+1` per use);
/// filling to level 7 schedules a 20-tick tick to transition `7 -> 8`, then right-click pops `bone_meal`.
async fn scenario_composter_fills_to_7_transitions_at_20_ticks_and_pops_bonemeal(b: &Backend) {
    let a = b.join("Farmer").await;
    b.freeze().await;
    b.move_player(&a, "Farmer", [0.5, 64.0, 0.5], None).await;
    let comp = [2, 64, 0];
    b.set_block(comp, "composter", &[("level", "0")]).await;
    b.set_hotbar0(&a, "Farmer", Some(("pumpkin_pie", 8))).await;
    b.tick(1).await;

    for seq in 1..=7 {
        a.send(out::use_item_on(0, comp, 1, [0.5, 1.0, 0.5], false, seq));
        b.quiet().await;
        b.tick(1).await;
    }
    assert!(
        desc(&a, comp).contains("level=7"),
        "composter reaches level 7 after 7 pumpkin_pies: {}",
        desc(&a, comp)
    );
    b.tick(18).await;
    assert!(
        desc(&a, comp).contains("level=7"),
        "composter still level 7 at +19t: {}",
        desc(&a, comp)
    );
    b.tick(2).await;
    assert!(
        desc(&a, comp).contains("level=8"),
        "composter reaches level 8 after 20 ticks: {}",
        desc(&a, comp)
    );

    let bm_mark = a.mark();
    a.send(out::use_item_on(0, comp, 1, [0.5, 1.0, 0.5], false, 8));
    b.quiet().await;
    b.tick(2).await;
    assert!(
        desc(&a, comp).contains("level=0"),
        "harvesting level-8 composter resets to level 0: {}",
        desc(&a, comp)
    );
    let item_type = vanilla::entity_type("item");
    assert!(
        a.events_since(bm_mark)
            .iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == item_type)),
        "harvesting level-8 composter must pop bone_meal item entity"
    );
    a.assert_healthy();
}

dual_scenario!(
    redstone_torch_2_tick_inverter,
    scenario_redstone_torch_2_tick_inverter
);
dual_scenario!(
    repeater_delay_and_side_lock,
    scenario_repeater_delay_and_side_lock
);
dual_scenario!(
    piston_pushes_stone_and_refuses_obsidian,
    scenario_piston_pushes_stone_and_refuses_obsidian
);
dual_scenario!(
    water_lava_obsidian_fizz_and_torch_concurrent_5t_spread,
    scenario_water_lava_obsidian_fizz_and_torch_concurrent_5t_spread
);
dual_scenario!(
    hopper_8_tick_transfer_and_redstone_lock,
    scenario_hopper_8_tick_transfer_and_redstone_lock
);
dual_scenario!(
    campfire_4_slot_cap_and_600_tick_cook,
    scenario_campfire_4_slot_cap_and_600_tick_cook
);
dual_scenario!(
    sleep_quorum_100_percent_two_players,
    scenario_sleep_quorum_100_percent_two_players
);
dual_scenario!(
    sound_exclusions_and_drop_swing,
    scenario_sound_exclusions_and_drop_swing
);
dual_scenario!(
    dispenser_shoots_arrow_and_dropper_ejects_item,
    scenario_dispenser_shoots_arrow_and_dropper_ejects_item
);
dual_scenario!(
    comparator_reads_chest_fill_and_subtract_mode,
    scenario_comparator_reads_chest_fill_and_subtract_mode
);
dual_scenario!(
    observer_2_tick_pulse_and_copper_bulb_toggle,
    scenario_observer_2_tick_pulse_and_copper_bulb_toggle
);
dual_scenario!(
    furnace_smelts_raw_iron_in_200_ticks,
    scenario_furnace_smelts_raw_iron_in_200_ticks
);
dual_scenario!(
    composter_fills_to_7_transitions_at_20_ticks_and_pops_bonemeal,
    scenario_composter_fills_to_7_transitions_at_20_ticks_and_pops_bonemeal
);
