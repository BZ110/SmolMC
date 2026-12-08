//! Vanilla redstone mechanics parity tests derived from `unz/`.
//!
//! Covers:
//! - Redstone wire attenuation `power=15..=0` (`DefaultRedstoneWireEvaluator.java`, `RedstoneWireEvaluator.java`)
//! - Lever toggle & strong block power (`LeverBlock.java`)
//! - Stone button 20-tick pulse vs oak button 30-tick pulse (`ButtonBlock.java`, `Blocks.java`)
//! - Stone (`MOBS`) vs oak (`EVERYTHING`) pressure plates & 20-tick release (`PressurePlateBlock.java`, `BasePressurePlateBlock.java`)
//! - Redstone torch 2-tick inverter & 8-toggles-in-60-ticks burnout (`RedstoneTorchBlock.java`)
//! - Repeater 2/4/6/8-tick delay (`delay=1..=4`) & side locking (`RepeaterBlock.java`, `DiodeBlock.java`)
//! - Comparator compare vs subtract modes (`ComparatorBlock.java`)
//! - Redstone lamp immediate on & 4-tick turn-off delay (`RedstoneLampBlock.java`)
//! - Piston & sticky piston extend/retract, 12-block push limit, obsidian/bedrock immovability (`PistonBaseBlock.java`, `PistonStructureResolver.java`)
//! - Iron door redstone-only opening (`DoorBlock.java`, `BlockSetType.java`)
//! - Redstone-activated TNT priming & 80-tick explosion (`TntBlock.java`, `PrimedTnt.java`)

use super::util::*;
use crate::vanilla_likeness::harness::packets::{Cb, out};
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

fn assert_prop(a: &Client, pos: [i32; 3], block: &str, prop: &str) {
    let got = describe(block_at(a, pos));
    assert!(
        got.starts_with(&format!("{block}[")) && got.contains(prop),
        "at {pos:?}: expected {block} with `{prop}`, got {got}"
    );
}

fn send_step(a: &Client, pos: [f64; 3], on_ground: bool) {
    a.st().position = Some(pos);
    a.send_all(vec![out::move_pos(pos, on_ground), out::client_tick_end()]);
}

/// VANILLA: `world/level/redstone/DefaultRedstoneWireEvaluator.java` +
/// `RedstoneWireEvaluator.java` (`Math.max(0, wireSignal - 1)`):
/// signal strength starts at 15 next to a powered lever and attenuates by 1
/// per block along redstone wire until reaching 0 at distance 16.
/// EXPECT: wire cells `z=1..=15` have `power=15..=1`, `z=16` has `power=0`, and
///   toggling the lever off returns all cells to `power=0`.
/// DETECTS: wrong attenuation step, off-by-one wire range, or stale power after off.
#[tokio::test(start_paused = true)]
async fn redstone_wire_attenuates_power_15_to_0_across_16_blocks() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever_pos = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever_pos,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    for z in 1..=16 {
        s.fixture_block([2, y - 1, z], "stone", &[]).await;
        s.fixture_block(
            [2, y, z],
            "redstone_wire",
            &[("north", "side"), ("south", "side"), ("power", "0")],
        )
        .await;
    }
    s.tick(1).await;

    use_on(&a, lever_pos, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;

    assert_prop(&a, lever_pos, "lever", "powered=true");
    for z in 1..=16 {
        let expected_power = (16 - z).max(0);
        assert_prop(
            &a,
            [2, y, z],
            "redstone_wire",
            &format!("power={expected_power}"),
        );
    }

    use_on(&a, lever_pos, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, lever_pos, "lever", "powered=false");
    for z in 1..=16 {
        assert_prop(&a, [2, y, z], "redstone_wire", "power=0");
    }
    a.assert_healthy();
}

/// VANILLA: `world/level/block/LeverBlock.java`: right-clicking cycles `POWERED`,
/// plays `SoundEvents.LEVER_CLICK` (`minecraft:block.lever.click`, `SoundSource.BLOCKS`,
/// vol `0.3F`, pitch `0.6F` on / `0.5F` off), and `getDirectSignal` strongly powers the
/// attached support block at signal 15.
/// `LeverBlock.useWithoutItem` (line 71) calls `pull(stateBefore, level, pos, null)` on
/// the server, so `playSound(null, ...)` broadcasts the click to EVERY player including
/// the acting player (confirmed on stock 26.3).
/// EXPECT: wall lever on `[3, y, 0]`'s west face toggles `powered=true`, powers
///   adjacent wire on the far side `[4, y, 0]` to `power=15`, then turns off
///   cleanly. Both the acting player and an observer hear each click with the
///   vanilla volume and pitch.
/// DETECTS: lever failing to power attached block, missing `lever.click`, or wrong pitch.
/// CORRECTION 2026-12-06 (stock-verified): reverted erroneous actor exclusion;
///   `LeverBlock.useWithoutItem` line 71 passes `(Player) null` to `pull()`.
#[tokio::test(start_paused = true)]
async fn lever_toggles_with_sound_and_strongly_powers_attached_block() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever_pos = [2, y, 0];
    let support = [3, y, 0];
    let far_wire = [4, y, 0];
    s.fixture_block(support, "stone", &[]).await;
    s.fixture_block([4, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever_pos,
        "lever",
        &[("face", "wall"), ("facing", "west"), ("powered", "false")],
    )
    .await;
    s.fixture_block(far_wire, "redstone_wire", &[("power", "0")])
        .await;
    s.tick(1).await;
    let o = join_observer(&s, "Listener", [0.5, f64::from(y), 3.5]).await;

    let mark1 = a.mark();
    let om1 = o.mark();
    use_on(&a, lever_pos, WEST, face_center(WEST), 1);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, lever_pos, "lever", "powered=true");
    assert_prop(&a, far_wire, "redstone_wire", "power=15");
    for (who, ev) in [
        ("observer", o.events_since(om1)),
        ("actor", a.events_since(mark1)),
    ] {
        assert!(
            sounds(&ev).iter().any(|(_, name, src, _, vol, pitch)| {
                *src == SOURCE_BLOCKS
                    && name == "minecraft:block.lever.click"
                    && (*vol - 0.3).abs() < 1e-4
                    && (*pitch - 0.6).abs() < 1e-4
            }),
            "{who} expected lever.click on pitch 0.6:\n{}",
            show(&ev)
        );
    }

    let mark2 = a.mark();
    let om2 = o.mark();
    use_on(&a, lever_pos, WEST, face_center(WEST), 2);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, lever_pos, "lever", "powered=false");
    assert_prop(&a, far_wire, "redstone_wire", "power=0");
    for (who, ev) in [
        ("observer", o.events_since(om2)),
        ("actor", a.events_since(mark2)),
    ] {
        assert!(
            sounds(&ev).iter().any(|(_, name, src, _, vol, pitch)| {
                *src == SOURCE_BLOCKS
                    && name == "minecraft:block.lever.click"
                    && (*vol - 0.3).abs() < 1e-4
                    && (*pitch - 0.5).abs() < 1e-4
            }),
            "{who} expected lever.click off pitch 0.5:\n{}",
            show(&ev)
        );
    }
    o.assert_healthy();
    a.assert_healthy();
}

/// VANILLA: `world/level/block/ButtonBlock.java` + `Blocks.STONE_BUTTON` (`ticksToStayPressed = 20`):
/// pressing schedules a tick for 20 game ticks (`tick()` turns `POWERED` off and plays
/// `block.stone_button.click_off`).
/// `ButtonBlock.playSound(pressed ? player : null, ...)` (`ButtonBlock.java:97-98`)
/// skips the presser for `click_on`; the scheduled release uses `null`.
/// EXPECT: `stone_button` is `powered=true` immediately and at tick 19, and returns
///   to `powered=false` on tick 20. An observer hears `click_on` and
///   `click_off`; the presser receives only `click_off`.
/// CORRECTION 2026-12-06: previously required `click_on` on the presser.
/// DETECTS: wrong button pulse duration or stone/wood pulse confusion.
#[tokio::test(start_paused = true)]
async fn stone_button_pulses_for_exactly_20_ticks() {
    let (s, a, y) = setup_controlled("hand").await;
    let btn = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        btn,
        "stone_button",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;
    let o = join_observer(&s, "Listener", [0.5, f64::from(y), 3.5]).await;

    let mark = a.mark();
    let omark = o.mark();
    use_on(&a, btn, UP, face_center(UP), 1);
    s.settle().await;
    assert_prop(&a, btn, "stone_button", "powered=true");

    s.tick(19).await;
    assert_prop(&a, btn, "stone_button", "powered=true");
    s.tick(1).await;
    assert_prop(&a, btn, "stone_button", "powered=false");

    let ev = a.events_since(mark);
    let snds = sounds(&ev);
    // Pressed: `ButtonBlock.playSound(pressed ? player : null, ...)` skips
    // the presser. Released by the scheduled tick: `except = null`, so all hear.
    let oev = o.events_since(omark);
    assert!(
        sounds(&oev)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.stone_button.click_on"),
        "observer missing stone_button.click_on:\n{}",
        show(&oev)
    );
    assert!(
        sounds_named(&ev, "minecraft:block.stone_button.click_on").is_empty(),
        "the presser is excluded from its own click_on:\n{}",
        show(&ev)
    );
    assert!(
        sounds(&oev)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.stone_button.click_off"),
        "observer missing stone_button.click_off:\n{}",
        show(&oev)
    );
    assert!(
        snds.iter().any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
            && n == "minecraft:block.stone_button.click_off"),
        "missing stone_button.click_off:\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/level/block/ButtonBlock.java` + `Blocks.OAK_BUTTON` (`ticksToStayPressed = 30`).
/// Sound recipients as in `stone_button_pulses_for_exactly_20_ticks`.
/// EXPECT: `oak_button` stays `powered=true` through tick 29 and turns `powered=false` at tick 30.
///   An observer hears `click_on` and `click_off`; the presser only `click_off`.
/// CORRECTION 2026-12-06: previously required `click_on` on the presser.
/// DETECTS: wooden button using 20-tick stone button duration.
#[tokio::test(start_paused = true)]
async fn oak_button_pulses_for_exactly_30_ticks() {
    let (s, a, y) = setup_controlled("hand").await;
    let btn = [2, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        btn,
        "oak_button",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;
    let o = join_observer(&s, "Listener", [0.5, f64::from(y), 3.5]).await;

    let mark = a.mark();
    let omark = o.mark();
    use_on(&a, btn, UP, face_center(UP), 1);
    s.settle().await;
    assert_prop(&a, btn, "oak_button", "powered=true");

    s.tick(29).await;
    assert_prop(&a, btn, "oak_button", "powered=true");
    s.tick(1).await;
    assert_prop(&a, btn, "oak_button", "powered=false");

    let ev = a.events_since(mark);
    let snds = sounds(&ev);
    // Pressed: `ButtonBlock.playSound(pressed ? player : null, ...)` skips
    // the presser. Released by the scheduled tick: `except = null`, so all hear.
    let oev = o.events_since(omark);
    assert!(
        sounds(&oev)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.wooden_button.click_on"),
        "observer missing wooden_button.click_on:\n{}",
        show(&oev)
    );
    assert!(
        sounds_named(&ev, "minecraft:block.wooden_button.click_on").is_empty(),
        "the presser is excluded from its own click_on:\n{}",
        show(&ev)
    );
    assert!(
        sounds(&oev)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.wooden_button.click_off"),
        "observer missing wooden_button.click_off:\n{}",
        show(&oev)
    );
    assert!(
        snds.iter().any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
            && n == "minecraft:block.wooden_button.click_off"),
        "missing wooden_button.click_off:\n{}",
        show(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `BasePressurePlateBlock.java`: `entityInside` presses an
/// unpowered plate (`checkPressed`) and schedules a recheck after
/// `getPressedTime() = 20` ticks; the recheck releases it once no entity
/// touches it.
/// PATH (tick order): packets run between ticks, and the player's
/// `applyEffectsFromBlocks` runs in `ServerPlayer.doTick` during
/// `MinecraftServer.tickConnection`, after `ServerLevel.tick` has broadcast
/// chunk changes (`getChunkSource().tick`). A press in tick N is therefore
/// broadcast in tick N+1. The recheck scheduled at gameTime G runs in tick
/// N+20's `blockTicks`, before that tick's broadcast.
/// EXPECT: the plate and adjacent wire (15) power when the player steps on;
///   after stepping off at once, the client receives powered=false exactly
///   19 ticks after powered=true.
/// DETECTS: pressure plate ignoring player movement, instant release without
///   the 20-tick recheck, or stuck powered state.
/// CORRECTION 2026-12-06: the earlier check accepted any release 1..=21
///   ticks after stepping off, which also passed an instant release.
#[tokio::test(start_paused = true)]
async fn stone_pressure_plate_activates_for_player_and_releases_after_20_ticks() {
    let (s, a, y) = setup_controlled("hand").await;
    let plate = [2, y, 0];
    let wire = [3, y, 0];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([3, y - 1, 0], "stone", &[]).await;
    s.fixture_block(plate, "stone_pressure_plate", &[("powered", "false")])
        .await;
    s.fixture_block(wire, "redstone_wire", &[("power", "0")])
        .await;
    s.tick(1).await;

    let mark = a.mark();
    send_step(&a, [2.5, f64::from(y), 0.5], true);
    s.tick(1).await;
    assert_prop(&a, plate, "stone_pressure_plate", "powered=true");
    assert_prop(&a, wire, "redstone_wire", "power=15");

    // Step off straight away; the release comes from the scheduled recheck.
    send_step(&a, [0.5, f64::from(y), 0.5], true);
    let off = vanilla::state("stone_pressure_plate", &[("powered", "false")]);
    let on = vanilla::state("stone_pressure_plate", &[("powered", "true")]);
    s.until(&a, 25, "stone_pressure_plate release", |st| {
        st.block(plate) == Some(off)
    })
    .await;
    let changes = state_ticks(&a.events_since(mark), plate);
    let t_on = changes
        .iter()
        .find(|(_, s)| *s == on)
        .map(|c| c.0)
        .expect("powered=true update");
    let t_off = changes
        .iter()
        .find(|(t, s)| *t >= t_on && *s == off)
        .map(|c| c.0)
        .expect("powered=false update");
    assert_eq!(
        t_off - t_on,
        19,
        "release must arrive 19 ticks after the press update: {changes:?}"
    );
    assert_prop(&a, wire, "redstone_wire", "power=0");
    a.assert_healthy();
}

/// VANILLA: `PressurePlateBlock.java`: `BlockSetType.OAK` has
/// `PressurePlateSensitivity.EVERYTHING` (`Entity.class`), whereas `BlockSetType.STONE`
/// has `PressurePlateSensitivity.MOBS` (`LivingEntity.class`).
/// EXPECT: a dropped item entity keeps `oak_pressure_plate` powered past 25 ticks,
///   while `stone_pressure_plate` ignores a dropped item entity and releases.
/// DETECTS: stone pressure plate erroneously triggered by items or oak ignoring items.
#[tokio::test(start_paused = true)]
async fn oak_pressure_plate_activates_for_item_while_stone_plate_ignores_item() {
    let (s, a, y) = setup_controlled("stone").await;
    let oak_plate = [2, y, 0];
    let stone_plate = [2, y, 2];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([2, y - 1, 2], "stone", &[]).await;
    s.fixture_block(oak_plate, "oak_pressure_plate", &[("powered", "false")])
        .await;
    s.fixture_block(stone_plate, "stone_pressure_plate", &[("powered", "false")])
        .await;
    s.fixture_inventory(&a, &[(36, "stone", 2)]).await;

    // Drop 1 item straight down onto oak_pressure_plate and step away.
    a.send_all(vec![
        out::move_pos_rot([2.5, f64::from(y), 0.5], 0.0, 90.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::player_action(out::DROP_ITEM, [0, 0, 0], DOWN, 0));
    s.settle().await;
    send_step(&a, [0.5, f64::from(y), 0.5], true);
    s.tick(25).await;
    assert_prop(&a, oak_plate, "oak_pressure_plate", "powered=true");

    // Drop 1 item straight down onto stone_pressure_plate and step away.
    a.send_all(vec![
        out::move_pos_rot([2.5, f64::from(y), 2.5], 0.0, 90.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;
    a.send(out::player_action(out::DROP_ITEM, [0, 0, 0], DOWN, 0));
    s.settle().await;
    send_step(&a, [0.5, f64::from(y), 0.5], true);
    s.tick(25).await;
    assert_prop(&a, stone_plate, "stone_pressure_plate", "powered=false");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/RedstoneTorchBlock.java`: `TOGGLE_DELAY = 2` ticks.
/// When the support block receives signal, the torch stays `lit=true` at tick 1
/// and becomes `lit=false` at tick 2; when signal is removed, it stays `lit=false`
/// at tick 1 and becomes `lit=true` at tick 2.
/// EXPECT: exact 2-tick inverter transition in both directions.
/// DETECTS: 0-tick or 1-tick torch inversion, or non-inverting torch.
#[tokio::test(start_paused = true)]
async fn redstone_torch_inverts_with_exact_2_tick_delay() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [1, y, 0];
    let block = [2, y, 0];
    let torch = [2, y + 1, 0];
    s.fixture_block(block, "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "wall"), ("facing", "west"), ("powered", "false")],
    )
    .await;
    s.fixture_block(torch, "redstone_torch", &[("lit", "true")])
        .await;
    s.tick(1).await;

    // Power support block -> torch turns OFF after 2 ticks.
    use_on(&a, lever, WEST, face_center(WEST), 1);
    s.settle().await;
    assert_prop(&a, torch, "redstone_torch", "lit=true");
    s.tick(1).await;
    assert_prop(&a, torch, "redstone_torch", "lit=true");
    s.tick(1).await;
    assert_prop(&a, torch, "redstone_torch", "lit=false");

    // Unpower support block -> torch turns ON after 2 ticks.
    use_on(&a, lever, WEST, face_center(WEST), 2);
    s.settle().await;
    assert_prop(&a, torch, "redstone_torch", "lit=false");
    s.tick(1).await;
    assert_prop(&a, torch, "redstone_torch", "lit=false");
    s.tick(1).await;
    assert_prop(&a, torch, "redstone_torch", "lit=true");
    a.assert_healthy();
}

/// VANILLA: `RedstoneTorchBlock.java`: `MAX_RECENT_TOGGLES = 8`,
/// `RECENT_TOGGLE_TIMER = 60`, `RESTART_DELAY = 160`.
/// Turning off 8 times within 60 ticks triggers burnout (`LevelEvent 1502`), keeps
/// the torch `lit=false` even when unpowered, and restarts after 160 ticks.
/// EXPECT: 8 rapid toggles within 60 ticks emit `LevelEvent 1502` at `torch`,
///   torch stays `lit=false` while unpowered during burnout, then recovers to `lit=true`.
/// DETECTS: missing torch burnout, wrong 8/60 threshold, missing `LevelEvent 1502`, or permanent deadlock.
#[tokio::test(start_paused = true)]
async fn redstone_torch_burns_out_after_8_toggles_in_60_ticks_and_restarts() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [1, y, 0];
    let block = [2, y, 0];
    let torch = [2, y + 1, 0];
    s.fixture_block(block, "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "wall"), ("facing", "west"), ("powered", "false")],
    )
    .await;
    s.fixture_block(torch, "redstone_torch", &[("lit", "true")])
        .await;
    s.tick(1).await;

    let mark = a.mark();
    let mut seq = 1;
    // Each cycle: lever ON -> tick(2) (torch off #k), lever OFF -> tick(2) (torch on).
    // 8 cycles = 32 ticks (< 60 ticks).
    for _ in 0..8 {
        use_on(&a, lever, WEST, face_center(WEST), seq);
        seq += 1;
        s.settle().await;
        s.tick(2).await;

        use_on(&a, lever, WEST, face_center(WEST), seq);
        seq += 1;
        s.settle().await;
        s.tick(2).await;
    }

    // Lever is now OFF, yet torch must stay burned out (lit=false) and LevelEvent 1502 must have fired.
    assert_prop(&a, lever, "lever", "powered=false");
    assert_prop(&a, torch, "redstone_torch", "lit=false");
    let ev = a.events_since(mark);
    assert!(
        level_events(&ev, 1502)
            .iter()
            .any(|(_, pos, _)| *pos == torch),
        "expected burnout LevelEvent 1502 at {torch:?}:\n{}",
        show(&ev)
    );

    // Wait past RESTART_DELAY (160 ticks) and confirm the torch restarts to lit=true.
    s.tick(162).await;
    assert_prop(&a, torch, "redstone_torch", "lit=true");
    a.assert_healthy();
}

/// VANILLA: `RepeaterBlock.java` + `DiodeBlock.java`:
/// `getDelay(state) = delay * 2` ticks; right-click cycles `delay` `1 -> 2 -> 3 -> 4 -> 1`.
/// EXPECT: `delay=1` outputs after 2 ticks, `delay=2` after 4 ticks, `delay=3` after 6 ticks,
///   `delay=4` after 8 ticks, and a 4th click wraps `delay` back to `1`.
/// DETECTS: wrong repeater tick multiplier (1x instead of 2x) or broken delay cycling.
#[tokio::test(start_paused = true)]
async fn repeater_cycles_delays_2_4_6_8_ticks_on_right_click() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [1, y, 0];
    let rep = [2, y, 0];
    let out_wire = [3, y, 0];
    for x in 1..=3 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
    }
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    // facing=west means back/input is WEST ([1, y, 0]), front/output is EAST ([3, y, 0]).
    s.fixture_block(
        rep,
        "repeater",
        &[
            ("facing", "west"),
            ("delay", "1"),
            ("locked", "false"),
            ("powered", "false"),
        ],
    )
    .await;
    s.fixture_block(out_wire, "redstone_wire", &[("power", "0")])
        .await;
    s.tick(1).await;

    let mut seq = 1;
    for delay in 1..=4u64 {
        assert_prop(&a, rep, "repeater", &format!("delay={delay}"));
        use_on(&a, lever, UP, face_center(UP), seq);
        seq += 1;
        s.settle().await;
        let expected_ticks = delay * 2;
        s.tick(expected_ticks - 1).await;
        assert_prop(&a, rep, "repeater", "powered=false");
        s.tick(1).await;
        assert_prop(&a, rep, "repeater", "powered=true");
        assert_prop(&a, out_wire, "redstone_wire", "power=15");

        // Turn lever off and wait for repeater to turn off before next delay step.
        use_on(&a, lever, UP, face_center(UP), seq);
        seq += 1;
        s.settle().await;
        s.tick(expected_ticks).await;
        assert_prop(&a, rep, "repeater", "powered=false");

        // Right-click repeater to advance delay.
        use_on(&a, rep, UP, face_center(UP), seq);
        seq += 1;
        s.settle().await;
        s.tick(1).await;
    }
    // Wrapped back to delay=1 after 4 clicks.
    assert_prop(&a, rep, "repeater", "delay=1");
    a.assert_healthy();
}

/// VANILLA: `RepeaterBlock.java` `isLocked`: a powered diode (`RepeaterBlock`/`ComparatorBlock`)
/// pointing into the side of a repeater sets `locked=true` and freezes `powered` state until unlocked.
/// EXPECT: when side repeater powers on, target repeater gets `locked=true`; toggling main input
///   on while locked does NOT power target repeater; turning side repeater off unlocks and updates it.
/// DETECTS: missing repeater side-locking or unlocking failure.
#[tokio::test(start_paused = true)]
async fn repeater_side_locks_when_powered_by_perpendicular_repeater() {
    let (s, a, y) = setup_controlled("hand").await;
    let main_lever = [1, y, 0];
    let target_rep = [2, y, 0];
    let side_rep = [2, y, -1];
    let side_lever = [2, y, -2];
    for pos in [[1, y - 1, 0], [2, y - 1, 0], [2, y - 1, -1], [2, y - 1, -2]] {
        s.fixture_block(pos, "stone", &[]).await;
    }
    s.fixture_block(
        main_lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        target_rep,
        "repeater",
        &[
            ("facing", "west"),
            ("delay", "1"),
            ("locked", "false"),
            ("powered", "false"),
        ],
    )
    .await;
    // side_rep at [2, y, -1] with facing=north outputs SOUTH into target_rep [2, y, 0].
    s.fixture_block(
        side_rep,
        "repeater",
        &[
            ("facing", "north"),
            ("delay", "1"),
            ("locked", "false"),
            ("powered", "false"),
        ],
    )
    .await;
    s.fixture_block(
        side_lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;

    // Lock target_rep by powering side_lever (2 ticks for side_rep).
    use_on(&a, side_lever, UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, side_rep, "repeater", "powered=true");
    assert_prop(&a, target_rep, "repeater", "locked=true");
    assert_prop(&a, target_rep, "repeater", "powered=false");

    // Turn main_lever ON: target_rep must remain powered=false while locked.
    use_on(&a, main_lever, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(4).await;
    assert_prop(&a, target_rep, "repeater", "locked=true");
    assert_prop(&a, target_rep, "repeater", "powered=false");

    // Unlock by turning side_lever OFF: target_rep unlocks and turns ON.
    use_on(&a, side_lever, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(4).await;
    assert_prop(&a, target_rep, "repeater", "locked=false");
    assert_prop(&a, target_rep, "repeater", "powered=true");
    a.assert_healthy();
}

/// VANILLA: `world/level/block/ComparatorBlock.java`:
/// - `calculateOutputSignal` (60-70): input 0 -> 0; `side > input` -> 0;
///   otherwise `subtract ? input - side : input`.
/// - `DiodeBlock.getInputSignal` reads `pos.relative(FACING)`; the output goes
///   to `pos.relative(FACING.getOpposite())`; side inputs come from FACING's
///   clockwise and counter-clockwise neighbours, where a wire contributes its
///   `POWER` (`SignalGetter.getControlInputSignal`).
/// - `useWithoutItem` (117-132) cycles MODE, plays `block.comparator.click`
///   (BLOCKS, volume 0.3, pitch 0.55 for subtract / 0.5 for compare) with the
///   acting player as `except`, then `refreshOutputState` at once.
/// - Wire strength falls by 1 per wire from 15 next to a powered lever
///   (`RedstoneWireEvaluator`).
/// - `ServerGamePacketListenerImpl.handleMovePlayer` (1270-1300) rejects one
///   move whose squared length exceeds 100 + expected, so the player walks in
///   steps of at most 3 blocks.
/// SETUP: comparator at `[2, y, 0]` facing west (back `[1, y, 0]`, output
///   `[3, y, 0]`, side `[2, y, -1]`). Back line: lever `[-5, y, 0]`, wires
///   x = -4..=1 (15 at x = -4 down to 10 at x = 1). Side line: lever
///   `[2, y, -11]`, wires z = -10..=-1 (15 at z = -10 down to 6 at z = -1).
///   Strong side phase: a powered lever replaces the wire at `[2, y, -2]`, so
///   the side wire `[2, y, -1]` reads 15.
/// EXPECT: back 10, side 6: compare outputs 10, subtract outputs 4. Side 15 >
///   10 in compare: output 0 (`powered=false`). An observer hears the subtract
///   click (pitch 0.55); the clicking player receives no click packet.
/// DETECTS: missing subtract mode, wrong compare threshold, wrong click
///   recipients or pitch, comparator delay errors.
/// CORRECTION 2026-12-06: the earlier version jumped 10.4 blocks in one move
///   (vanilla rejects it, so the side lever was never reached), asserted the
///   click on the acting player, documented the strong side signal as 12, and
///   carried unresolved circuit notes.
#[tokio::test(start_paused = true)]
async fn comparator_compare_vs_subtract_modes() {
    let (s, a, y) = setup_controlled("hand").await;
    let yf = f64::from(y);
    for pos in [
        [-4, y - 1, 0],
        [-3, y - 1, 0],
        [-2, y - 1, 0],
        [-1, y - 1, 0],
        [0, y - 1, 0],
        [1, y - 1, 0],
        [2, y - 1, 0],
        [3, y - 1, 0],
    ] {
        s.fixture_block(pos, "stone", &[]).await;
    }
    s.fixture_block([-5, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        [-5, y, 0],
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    for x in -4..=1 {
        s.fixture_block(
            [x, y, 0],
            "redstone_wire",
            &[("east", "side"), ("west", "side"), ("power", "0")],
        )
        .await;
    }
    for z in -11..=-1 {
        s.fixture_block([2, y - 1, z], "stone", &[]).await;
    }
    s.fixture_block(
        [2, y, -11],
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    for z in -10..=-1 {
        s.fixture_block(
            [2, y, z],
            "redstone_wire",
            &[("north", "side"), ("south", "side"), ("power", "0")],
        )
        .await;
    }
    let comp = [2, y, 0];
    let out_wire = [3, y, 0];
    s.fixture_block(
        comp,
        "comparator",
        &[
            ("facing", "west"),
            ("mode", "compare"),
            ("powered", "false"),
        ],
    )
    .await;
    s.fixture_block(
        out_wire,
        "redstone_wire",
        &[("west", "side"), ("power", "0")],
    )
    .await;
    s.tick(1).await;
    let o = join_observer(&s, "Listener", [0.5, yf, 3.5]).await;

    // Back lever is 3.5 blocks from [-1.5, y, 0.5].
    send_step(&a, [-1.5, yf, 0.5], true);
    s.tick(1).await;
    use_on(&a, [-5, y, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, [1, y, 0], "redstone_wire", "power=10");
    assert_prop(&a, comp, "comparator", "powered=true");
    assert_prop(&a, out_wire, "redstone_wire", "power=10");

    // Walk to the side lever along x = 1.5 (no wire or diode there).
    for p in [
        [1.5, yf, 0.5],
        [1.5, yf, -2.5],
        [1.5, yf, -5.5],
        [1.5, yf, -8.5],
        [1.5, yf, -9.5],
    ] {
        send_step(&a, p, true);
        s.tick(1).await;
    }
    use_on(&a, [2, y, -11], UP, face_center(UP), 2);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, [2, y, -1], "redstone_wire", "power=6");
    // Compare: 10 >= 6, output stays 10.
    assert_prop(&a, comp, "comparator", "powered=true");
    assert_prop(&a, out_wire, "redstone_wire", "power=10");

    for p in [
        [1.5, yf, -6.5],
        [1.5, yf, -3.5],
        [1.5, yf, -0.5],
        [1.5, yf, 0.5],
    ] {
        send_step(&a, p, true);
        s.tick(1).await;
    }
    // Subtract: 10 - 6 = 4.
    let mark = a.mark();
    let omark = o.mark();
    use_on(&a, comp, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, comp, "comparator", "mode=subtract");
    assert_prop(&a, out_wire, "redstone_wire", "power=4");
    let oev = o.events_since(omark);
    assert!(
        sounds(&oev)
            .iter()
            .any(|(_, n, src, _, vol, pitch)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.comparator.click"
                && (*vol - 0.3).abs() < 1e-4
                && (*pitch - 0.55).abs() < 1e-4),
        "observer expected comparator.click (volume 0.3, pitch 0.55):\n{}",
        show(&oev)
    );
    assert!(
        sounds_named(&a.events_since(mark), "minecraft:block.comparator.click").is_empty(),
        "the clicking player is excluded from its own comparator click:\n{}",
        show(&a.events_since(mark))
    );

    // Back to compare, then a strong side signal: 15 > 10 -> output 0.
    use_on(&a, comp, UP, face_center(UP), 4);
    s.settle().await;
    s.fixture_block(
        [2, y, -2],
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "true")],
    )
    .await;
    // Toggle the new lever off and on so its neighbours are updated by a
    // real interaction rather than by the fixture edit.
    use_on(&a, [2, y, -2], UP, face_center(UP), 5);
    s.settle().await;
    use_on(&a, [2, y, -2], UP, face_center(UP), 6);
    s.settle().await;
    s.tick(2).await;
    assert_prop(&a, comp, "comparator", "mode=compare");
    assert_prop(&a, [2, y, -1], "redstone_wire", "power=15");
    assert_prop(&a, comp, "comparator", "powered=false");
    assert_prop(&a, out_wire, "redstone_wire", "power=0");
    o.assert_healthy();
    a.assert_healthy();
}

/// VANILLA: `world/level/block/RedstoneLampBlock.java`:
/// `neighborChanged` turns `LIT` on immediately when `hasNeighborSignal` becomes true,
/// and schedules a 4-tick delay (`scheduleTick(pos, this, 4)`) when turning off.
/// EXPECT: `redstone_lamp` becomes `lit=true` immediately on lever ON; after lever OFF,
///   stays `lit=true` through tick 3 and becomes `lit=false` on tick 4.
/// DETECTS: delayed lamp turn-on, instant turn-off without 4-tick delay, or wrong delay.
#[tokio::test(start_paused = true)]
async fn redstone_lamp_lights_immediately_and_turns_off_after_4_ticks() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [1, y, 0];
    let lamp = [2, y, 0];
    s.fixture_block([1, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(lamp, "redstone_lamp", &[("lit", "false")])
        .await;
    s.tick(1).await;

    use_on(&a, lever, UP, face_center(UP), 1);
    s.settle().await;
    assert_prop(&a, lamp, "redstone_lamp", "lit=true");

    use_on(&a, lever, UP, face_center(UP), 2);
    s.settle().await;
    assert_prop(&a, lamp, "redstone_lamp", "lit=true");
    s.tick(3).await;
    assert_prop(&a, lamp, "redstone_lamp", "lit=true");
    s.tick(1).await;
    assert_prop(&a, lamp, "redstone_lamp", "lit=false");
    a.assert_healthy();
}

/// VANILLA: `piston/PistonBaseBlock.java` + `PistonMovingBlockEntity.java`:
/// regular `piston` pushes `stone` 1 block forward and leaves it on retraction;
/// `sticky_piston` pushes `stone` forward and pulls it back on retraction.
/// Emits `block.piston.extend` and `block.piston.contract`.
/// EXPECT: both piston types extend (`extended=true`, `piston_head` at +1, `stone` at +2)
///   and retract (`extended=false`, `stone` stays at +2 for regular vs returns to +1 for sticky).
/// DETECTS: missing piston movement, sticky piston not pulling, or missing piston sounds.
#[tokio::test(start_paused = true)]
async fn piston_and_sticky_piston_extend_and_retract() {
    let (s, a, y) = setup_controlled("hand").await;
    // Regular piston at [2, y, 0] facing east; lever at [1, y, 0].
    let reg_lever = [1, y, 0];
    let reg_piston = [2, y, 0];
    s.fixture_block([1, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        reg_lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        reg_piston,
        "piston",
        &[("facing", "east"), ("extended", "false")],
    )
    .await;
    s.fixture_block([3, y, 0], "stone", &[]).await;

    // Sticky piston at [2, y, 2] facing east; lever at [1, y, 2].
    let sticky_lever = [1, y, 2];
    let sticky_piston = [2, y, 2];
    s.fixture_block([1, y - 1, 2], "stone", &[]).await;
    s.fixture_block(
        sticky_lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        sticky_piston,
        "sticky_piston",
        &[("facing", "east"), ("extended", "false")],
    )
    .await;
    s.fixture_block([3, y, 2], "stone", &[]).await;
    s.tick(1).await;

    // Extend both.
    let mark_ext = a.mark();
    use_on(&a, reg_lever, UP, face_center(UP), 1);
    use_on(&a, sticky_lever, UP, face_center(UP), 2);
    s.settle().await;
    s.tick(3).await;

    assert_prop(&a, reg_piston, "piston", "extended=true");
    assert_eq!(
        block_at(&a, [3, y, 0]),
        vanilla::state("piston_head", &[("facing", "east"), ("type", "normal")])
    );
    assert_eq!(block_at(&a, [4, y, 0]), vanilla::default_state("stone"));

    assert_prop(&a, sticky_piston, "sticky_piston", "extended=true");
    assert_eq!(
        block_at(&a, [3, y, 2]),
        vanilla::state("piston_head", &[("facing", "east"), ("type", "sticky")])
    );
    assert_eq!(block_at(&a, [4, y, 2]), vanilla::default_state("stone"));

    let ev_ext = a.events_since(mark_ext);
    assert!(
        sounds(&ev_ext)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.piston.extend"),
        "expected block.piston.extend:\n{}",
        show(&ev_ext)
    );

    // Retract both.
    let mark_ret = a.mark();
    use_on(&a, reg_lever, UP, face_center(UP), 3);
    use_on(&a, sticky_lever, UP, face_center(UP), 4);
    s.settle().await;
    s.tick(3).await;

    assert_prop(&a, reg_piston, "piston", "extended=false");
    assert_eq!(block_at(&a, [3, y, 0]), vanilla::default_state("air"));
    assert_eq!(block_at(&a, [4, y, 0]), vanilla::default_state("stone"));

    assert_prop(&a, sticky_piston, "sticky_piston", "extended=false");
    assert_eq!(block_at(&a, [3, y, 2]), vanilla::default_state("stone"));
    assert_eq!(block_at(&a, [4, y, 2]), vanilla::default_state("air"));

    let ev_ret = a.events_since(mark_ret);
    assert!(
        sounds(&ev_ret)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.piston.contract"),
        "expected block.piston.contract:\n{}",
        show(&ev_ret)
    );
    a.assert_healthy();
}

/// VANILLA: `PistonStructureResolver.MAX_PUSH_DEPTH = 12`, and `PistonBaseBlock.isPushable`
/// rejects `destroySpeed == -1.0F` (`bedrock`) and `PushReaction.IMMOVEABLE` (`obsidian`).
/// EXPECT: a piston pushes 12 `stone` blocks, refuses to extend against 13 `stone` blocks,
///   and refuses to extend against `obsidian` or `bedrock`.
/// DETECTS: off-by-one push limit (11 or 13), or pushing immovable obsidian/bedrock.
#[tokio::test(start_paused = true)]
async fn piston_enforces_12_block_push_limit_and_immovable_obsidian_bedrock() {
    let (s, a, y) = setup_controlled("hand").await;

    // Row z=0: 12 stone blocks in front of piston at [2, y, 0] -> pushes!
    let lever12 = [1, y, 0];
    let piston12 = [2, y, 0];
    s.fixture_block([1, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever12,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        piston12,
        "piston",
        &[("facing", "east"), ("extended", "false")],
    )
    .await;
    for x in 3..=14 {
        s.fixture_block([x, y, 0], "stone", &[]).await;
    }

    // Row z=2: 13 stone blocks in front of piston at [2, y, 2] -> blocked!
    let lever13 = [1, y, 2];
    let piston13 = [2, y, 2];
    s.fixture_block([1, y - 1, 2], "stone", &[]).await;
    s.fixture_block(
        lever13,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        piston13,
        "piston",
        &[("facing", "east"), ("extended", "false")],
    )
    .await;
    for x in 3..=15 {
        s.fixture_block([x, y, 2], "stone", &[]).await;
    }

    // Row z=4: obsidian; Row z=6: bedrock -> both blocked!
    let lever_obs = [1, y, 4];
    let piston_obs = [2, y, 4];
    s.fixture_block([1, y - 1, 4], "stone", &[]).await;
    s.fixture_block(
        lever_obs,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        piston_obs,
        "piston",
        &[("facing", "east"), ("extended", "false")],
    )
    .await;
    s.fixture_block([3, y, 4], "obsidian", &[]).await;

    let lever_bed = [1, y, 6];
    let piston_bed = [2, y, 6];
    s.fixture_block([1, y - 1, 6], "stone", &[]).await;
    s.fixture_block(
        lever_bed,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(
        piston_bed,
        "piston",
        &[("facing", "east"), ("extended", "false")],
    )
    .await;
    s.fixture_block([3, y, 6], "bedrock", &[]).await;
    s.tick(1).await;

    // Trigger all four pistons (move southwards as needed to stay in reach).
    use_on(&a, lever12, UP, face_center(UP), 1);
    use_on(&a, lever13, UP, face_center(UP), 2);
    send_step(&a, [0.5, f64::from(y), 4.5], true);
    s.tick(1).await;
    use_on(&a, lever_obs, UP, face_center(UP), 3);
    use_on(&a, lever_bed, UP, face_center(UP), 4);
    s.settle().await;
    s.tick(3).await;

    assert_prop(&a, piston12, "piston", "extended=true");
    assert_eq!(block_at(&a, [15, y, 0]), vanilla::default_state("stone"));

    assert_prop(&a, piston13, "piston", "extended=false");
    assert_eq!(block_at(&a, [16, y, 2]), vanilla::default_state("air"));

    assert_prop(&a, piston_obs, "piston", "extended=false");
    assert_eq!(block_at(&a, [3, y, 4]), vanilla::default_state("obsidian"));

    assert_prop(&a, piston_bed, "piston", "extended=false");
    assert_eq!(block_at(&a, [3, y, 6]), vanilla::default_state("bedrock"));
    a.assert_healthy();
}

/// VANILLA: `DoorBlock.java` + `BlockSetType.IRON` (`canOpenByHand() = false`):
/// hand-clicking an `iron_door` does nothing, while powering it opens both `lower`
/// and `upper` halves (`open=true, powered=true`) and plays `block.iron_door.open`.
/// EXPECT: hand click leaves `open=false`; lever ON opens both halves; lever OFF closes both.
/// DETECTS: iron door opening by hand or failing to respond to redstone.
#[tokio::test(start_paused = true)]
async fn iron_door_opens_only_by_redstone_and_ignores_hand_click() {
    let (s, a, y) = setup_controlled("iron_door").await;
    let lower = [2, y, 0];
    let upper = [2, y + 1, 0];
    let lever = [2, y, 1];
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.fixture_block([2, y - 1, 1], "stone", &[]).await;
    use_on(&a, [2, y - 1, 0], UP, face_center(UP), 1);
    s.settle().await;
    s.tick(1).await;

    assert_prop(&a, lower, "iron_door", "open=false");
    assert_prop(&a, upper, "iron_door", "open=false");

    // Hand-click fails to open iron_door.
    s.fixture_inventory(&a, &[]).await;
    use_on(&a, lower, WEST, face_center(WEST), 2);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, lower, "iron_door", "open=false");
    assert_prop(&a, upper, "iron_door", "open=false");

    // Lever ON opens both halves.
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.tick(1).await;
    let mark1 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 3);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, lower, "iron_door", "open=true");
    assert_prop(&a, upper, "iron_door", "open=true");
    let ev1 = a.events_since(mark1);
    assert!(
        sounds(&ev1)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.iron_door.open"),
        "expected block.iron_door.open:\n{}",
        show(&ev1)
    );

    // Lever OFF closes both halves.
    let mark2 = a.mark();
    use_on(&a, lever, UP, face_center(UP), 4);
    s.settle().await;
    s.tick(1).await;
    assert_prop(&a, lower, "iron_door", "open=false");
    assert_prop(&a, upper, "iron_door", "open=false");
    let ev2 = a.events_since(mark2);
    assert!(
        sounds(&ev2)
            .iter()
            .any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS
                && n == "minecraft:block.iron_door.close"),
        "expected block.iron_door.close:\n{}",
        show(&ev2)
    );
    a.assert_healthy();
}

/// VANILLA: `TntBlock.neighborChanged`: when `level.hasNeighborSignal(pos)` becomes true,
/// `TntBlock.prime` spawns `PrimedTnt` (fuse 80 ticks) at block center, removes the TNT block,
/// and plays `entity.tnt.primed`.
/// EXPECT: toggling an adjacent lever primes `tnt` -> `air` + `PrimedTnt` entity,
///   then explodes at tick 80.
/// DETECTS: TNT ignoring redstone neighbor updates or wrong fuse after redstone priming.
#[tokio::test(start_paused = true)]
async fn redstone_signal_primes_tnt_to_explode_at_80_ticks() {
    let (s, a, y) = setup_controlled("hand").await;
    let lever = [1, y, 0];
    let tnt = [2, y, 0];
    s.fixture_block([1, y - 1, 0], "stone", &[]).await;
    s.fixture_block(
        lever,
        "lever",
        &[("face", "floor"), ("facing", "north"), ("powered", "false")],
    )
    .await;
    s.fixture_block(tnt, "tnt", &[("unstable", "false")]).await;
    s.tick(1).await;

    let mark = a.mark();
    use_on(&a, lever, UP, face_center(UP), 1);
    s.settle().await;
    let primed_tick = s.now();
    s.tick(1).await;

    assert_eq!(block_at(&a, tnt), vanilla::default_state("air"));
    let ev = a.events_since(mark);
    let spawned: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { kind, pos, .. } if kind == vanilla::entity_type("tnt") => Some(pos),
            _ => None,
        })
        .collect();
    assert_eq!(
        spawned,
        vec![[2.5, f64::from(y), 0.5]],
        "expected one primed TNT at block center:\n{}",
        show(&ev)
    );
    assert!(
        sounds(&ev).iter().any(|(_, n, src, _, _, _)| *src == SOURCE_BLOCKS && n == "minecraft:entity.tnt.primed"),
        "expected entity.tnt.primed:\n{}",
        show(&ev)
    );

    s.tick(78).await;
    assert!(
        !a.events_since(mark)
            .iter()
            .any(|e| matches!(e.pkt, Cb::Explode { .. })),
        "exploded before tick 80"
    );
    s.tick(1).await;
    let explosions: Vec<_> = a
        .events_since(mark)
        .iter()
        .filter(|e| matches!(e.pkt, Cb::Explode { .. }))
        .map(|e| e.tick)
        .collect();
    assert_eq!(explosions, [primed_tick + 80]);
    a.assert_healthy();
}

/// VANILLA: `world/level/block/PoweredRailBlock.java` `findPoweredRailSignal` (lines 24-123):
/// returns `false` when `searchDepth >= 8`, so a directly powered rail (`hasNeighborSignal`)
/// propagates `powered=true` across up to 8 adjacent aligned `powered_rail` blocks (total 9
/// powered rails: distance 0..=8) and stops at distance 9. Confirmed on stock 26.3.
/// EXPECT: placing a `redstone_block` under `[2, y, 0]` powers `powered_rail[shape=east_west]`
///   at `x=2..=10` (`powered=true`) while `x=11` stays `powered=false`; removing the
///   `redstone_block` unpowers all of `x=2..=10`.
/// DETECTS: missing powered-rail propagation, off-by-one search depth, or stale power after removal.
#[tokio::test(start_paused = true)]
async fn powered_rail_propagates_8_blocks_and_stops_at_9() {
    let (s, a, y) = setup_controlled("hand").await;
    for x in 2..=12 {
        s.fixture_block([x, y - 1, 0], "stone", &[]).await;
        s.fixture_block(
            [x, y, 0],
            "powered_rail",
            &[("shape", "east_west"), ("powered", "false")],
        )
        .await;
    }
    s.tick(1).await;

    // Power x=2 from below with redstone_block -> x=2..=10 powered, x=11..=12 unpowered.
    s.fixture_block([2, y - 1, 0], "redstone_block", &[]).await;
    s.tick(2).await;
    for x in 2..=10 {
        assert_prop(&a, [x, y, 0], "powered_rail", "powered=true");
    }
    assert_prop(&a, [11, y, 0], "powered_rail", "powered=false");
    assert_prop(&a, [12, y, 0], "powered_rail", "powered=false");

    // Replace redstone_block with stone -> all rails unpower.
    s.fixture_block([2, y - 1, 0], "stone", &[]).await;
    s.tick(2).await;
    for x in 2..=12 {
        assert_prop(&a, [x, y, 0], "powered_rail", "powered=false");
    }
    a.assert_healthy();
}
