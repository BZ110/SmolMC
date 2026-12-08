//! Differential checks against the stock 26.3 dedicated server
//! (`harness::stock`). All tests here are `#[ignore]`d because they need
//! the reference files under `.tools/` (see `docs/vanilla-likeness/REFERENCE.md`).
//! Run them with
//! `scripts/vanilla_likeness/test.sh vanilla_likeness::protocol::stock_reference -- --ignored --test-threads=1`.
//!
//! They do not test SmolMC. They check that expectations elsewhere in the
//! suite, all traced from `unz/`, hold on the unmodified server. A failure
//! here means the expectation (or the stock harness) is wrong, not SmolMC.
//!
//! Status: Awaiting validation; not yet executed (reference files absent
//! in the environments used so far).
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::stock::Stock;
use crate::vanilla_likeness::harness::{Event, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;

/// Infrastructure smoke: login, freeze, and exactly-counted stepping.
/// `TickCommand.step` → `TickRateManager.stepGameIfPaused(1)`; the frozen
/// game time advances by one per step.
#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_backend_joins_freezes_and_steps_exactly() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("Alice").await;
    let t0 = stock.freeze().await;
    stock.step(10).await;
    assert_eq!(
        stock.game_time().await,
        t0 + 10,
        "tick step 1 x10 from a frozen game time"
    );
    a.assert_healthy();
}

/// The join-sequence expectations of `protocol::join`, re-checked on the
/// stock server. Sources as cited there (`PlayerList.placeNewPlayer`,
/// `sendLevelInfo`, `ServerTickRateManager.updateJoiningPlayer`,
/// `WorldBorder.Settings.DEFAULT`). Collects every mismatch before failing.
#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_join_sequence_matches_protocol_join_expectations() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("Alice").await;
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    stock.quiet().await;
    let all = a.events_since(0);
    let end = all
        .iter()
        .position(|e| matches!(e.pkt, Cb::ContainerContent { window: 0, .. }))
        .map_or(all.len().min(400), |i| i + 1);
    let ev: Vec<Event> = all[..end].to_vec();
    let me = a.entity();
    let mut bad: Vec<String> = Vec::new();
    let mut check = |what: &str, ok: bool, got: String| {
        if !ok {
            bad.push(format!("{what}: got {got}"));
        }
    };

    check(
        "first Play packet is Login",
        ev.first().map(|e| e.id) == Some(cb::LOGIN),
        format!("{:?}", ev.first().map(|e| e.id)),
    );
    if let Some(Cb::Login {
        hardcore,
        dimension,
        game_mode,
        prev_game_mode,
        reduced_debug,
        death_screen,
        limited_crafting,
        debug,
        death_loc,
        portal_cooldown,
        ..
    }) = ev.first().map(|e| &e.pkt)
    {
        check("Login not hardcore", !hardcore, format!("{hardcore}"));
        check(
            "Login dimension",
            dimension == "minecraft:overworld",
            dimension.clone(),
        );
        check(
            "Login game modes",
            (*game_mode, *prev_game_mode) == (0, -1),
            format!("{:?}", (game_mode, prev_game_mode)),
        );
        check(
            "Login rule flags",
            (*reduced_debug, *death_screen, *limited_crafting) == (false, true, false),
            format!("{:?}", (reduced_debug, death_screen, limited_crafting)),
        );
        check(
            "Login debug/death/portal",
            (*debug, *death_loc, *portal_cooldown) == (false, false, 0),
            format!("{:?}", (debug, death_loc, portal_cooldown)),
        );
    }
    let second = ev.get(1).map(|e| (e.id, e.raw.clone()));
    check(
        "second packet ChangeDifficulty(EASY, unlocked)",
        second == Some((cb::CHANGE_DIFFICULTY, vec![1, 0])),
        format!("{second:?}"),
    );
    let ab: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerAbilities {
                flags,
                fly_speed,
                walk_speed,
            } => Some((flags, fly_speed, walk_speed)),
            _ => None,
        })
        .collect();
    check(
        "abilities",
        ab.first().copied() == Some((0, 0.05, 0.1)),
        format!("{ab:?}"),
    );
    let held: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::HeldSlot { slot } => Some(slot),
            _ => None,
        })
        .collect();
    check("held slot", held == [0], format!("{held:?}"));
    let perm: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::EntityEvent { id, event } if id == me && (24..=28).contains(&event) => Some(event),
            _ => None,
        })
        .collect();
    check("permission event", perm == [24], format!("{perm:?}"));
    let tp: Vec<_> = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition {
                teleport,
                vel,
                relatives,
                ..
            } => Some((teleport, vel, relatives)),
            _ => None,
        })
        .collect();
    check(
        "first teleport",
        tp.first().copied() == Some((1, [0.0; 3], 0)),
        format!("{tp:?}"),
    );
    let info = ev
        .iter()
        .find(|e| e.id == cb::PLAYER_INFO_UPDATE)
        .and_then(|e| e.raw.first().copied());
    check(
        "PlayerInfoUpdate action set",
        info == Some(0xff),
        format!("{info:?}"),
    );
    if let Some(b) = ev.iter().find(|e| e.id == cb::INITIALIZE_BORDER) {
        let mut r = Rd::new(&b.raw);
        let v = (
            r.f64().unwrap(),
            r.f64().unwrap(),
            r.f64().unwrap(),
            r.f64().unwrap(),
            r.varlong().unwrap(),
            r.varint().unwrap(),
            r.varint().unwrap(),
            r.varint().unwrap(),
        );
        check(
            "default border",
            v == (0.0, 0.0, 5.9999968E7, 5.9999968E7, 0, 29_999_984, 5, 300),
            format!("{v:?}"),
        );
    } else {
        check("InitializeBorder present", false, "none".into());
    }
    let wanted = [
        cb::INITIALIZE_BORDER,
        cb::SET_TIME,
        cb::SET_DEFAULT_SPAWN_POSITION,
        cb::GAME_EVENT,
        cb::TICKING_STATE,
        cb::TICKING_STEP,
    ];
    let start = ev
        .iter()
        .position(|e| e.id == cb::INITIALIZE_BORDER)
        .unwrap_or(0);
    let order: Vec<i32> = ev[start..]
        .iter()
        .map(|e| e.id)
        .filter(|i| wanted.contains(i))
        .take(6)
        .collect();
    check("sendLevelInfo order", order == wanted, format!("{order:?}"));
    let mut ticking = 20.0f32.to_be_bytes().to_vec();
    ticking.push(0);
    let st = ev
        .iter()
        .find(|e| e.id == cb::TICKING_STATE)
        .map(|e| e.raw.clone());
    check(
        "TickingState(20.0, false)",
        st == Some(ticking),
        format!("{st:?}"),
    );
    let pe = ev
        .iter()
        .find(|e| e.id == cb::POST_EFFECTS)
        .map(|e| e.raw.clone());
    check("PostEffects empty", pe == Some(vec![0]), format!("{pe:?}"));

    assert!(
        bad.is_empty(),
        "stock server disagrees with protocol::join expectations:\n{}\n\nsequence:\n{}",
        bad.join("\n"),
        fmt_events(&ev[..ev.len().min(60)])
    );
    a.assert_healthy();
}

use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::vanilla;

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

fn state_ticks(ev: &[Event], pos: [i32; 3]) -> Vec<(u64, i32)> {
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::BlockUpdate { pos: p, state } if *p == pos => out.push((e.tick, *state)),
            Cb::SectionBlocks { updates } => {
                for (p, s) in updates {
                    if *p == pos {
                        out.push((e.tick, *s));
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn desc(c: &Client, pos: [i32; 3]) -> String {
    c.st()
        .block(pos)
        .map(vanilla::describe_state)
        .unwrap_or_else(|| "<unloaded>".into())
}

/// Differential confirmation against stock 26.3 for MISSING-only redstone
/// scenarios (lever + strong power + sound exclusion, stone button 20-tick
/// pulse + sound exclusion, stone pressure plate 20-tick recheck / 19-tick
/// delta, and powered-rail 8-block propagation).
#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_redstone_timing_and_sound_exclusion_match_expectations() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("Actor").await;
    let o = stock.join("Listener").await;
    stock.freeze().await;
    stock.tp("Actor", [0.5, 64.0, 0.5], Some((0.0, 0.0))).await;
    stock
        .tp("Listener", [0.5, 64.0, 3.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;

    // 1. Lever toggle, strong power through stone, and sound exclusion.
    let lever = [2, 64, 0];
    let support = [3, 64, 0];
    let far_wire = [4, 64, 0];
    stock.setblock(support, "minecraft:stone").await;
    stock.setblock([4, 63, 0], "minecraft:stone").await;
    stock
        .setblock(
            lever,
            "minecraft:lever[face=wall,facing=west,powered=false]",
        )
        .await;
    stock
        .setblock(far_wire, "minecraft:redstone_wire[power=0]")
        .await;
    stock.step(1).await;

    let am1 = a.mark();
    let om1 = o.mark();
    a.send(out::use_item_on(0, lever, 4, [0.0, 0.5, 0.5], false, 1));
    stock.step(1).await;
    assert!(
        desc(&a, lever).contains("powered=true"),
        "lever on: {}",
        desc(&a, lever)
    );
    assert!(
        desc(&a, far_wire).contains("power=15"),
        "far wire 15: {}",
        desc(&a, far_wire)
    );
    let os1 = sounds_of(&o.events_since(om1));
    assert!(
        os1.iter().any(|(_, n, src, v, p)| *src == 4
            && n == "minecraft:block.lever.click"
            && (*v - 0.3).abs() < 1e-4
            && (*p - 0.6).abs() < 1e-4),
        "observer lever on click: {os1:?}"
    );
    // LeverBlock.useWithoutItem (line 71) calls pull(..., null), so the actor ALSO receives lever.click.
    let as1 = sounds_of(&a.events_since(am1));
    assert!(
        as1.iter().any(|(_, n, src, v, p)| *src == 4
            && n == "minecraft:block.lever.click"
            && (*v - 0.3).abs() < 1e-4
            && (*p - 0.6).abs() < 1e-4),
        "actor also receives lever.click (LeverBlock.java:71 passes null): {as1:?}"
    );

    let am2 = a.mark();
    let om2 = o.mark();
    a.send(out::use_item_on(0, lever, 4, [0.0, 0.5, 0.5], false, 2));
    stock.step(1).await;
    assert!(
        desc(&a, lever).contains("powered=false"),
        "lever off: {}",
        desc(&a, lever)
    );
    assert!(
        desc(&a, far_wire).contains("power=0"),
        "far wire 0: {}",
        desc(&a, far_wire)
    );
    let os2 = sounds_of(&o.events_since(om2));
    assert!(
        os2.iter().any(|(_, n, src, v, p)| *src == 4
            && n == "minecraft:block.lever.click"
            && (*v - 0.3).abs() < 1e-4
            && (*p - 0.5).abs() < 1e-4),
        "observer lever off click: {os2:?}"
    );
    let as2 = sounds_of(&a.events_since(am2));
    assert!(
        as2.iter().any(|(_, n, src, v, p)| *src == 4
            && n == "minecraft:block.lever.click"
            && (*v - 0.3).abs() < 1e-4
            && (*p - 0.5).abs() < 1e-4),
        "actor also receives lever.click off (LeverBlock.java:71 passes null): {as2:?}"
    );

    // 1b. Comparator mode toggle: ComparatorBlock.useWithoutItem (line 124) passes `player` as except.
    let comp = [2, 64, -2];
    stock.setblock([2, 63, -2], "minecraft:stone").await;
    stock
        .setblock(
            comp,
            "minecraft:comparator[facing=north,mode=compare,powered=false]",
        )
        .await;
    stock.step(1).await;
    let cam = a.mark();
    let com = o.mark();
    a.send(out::use_item_on(0, comp, 1, [0.5, 0.125, 0.5], false, 20));
    stock.step(1).await;
    assert!(
        desc(&a, comp).contains("mode=subtract"),
        "comparator toggled: {}",
        desc(&a, comp)
    );
    assert!(
        sounds_of(&o.events_since(com))
            .iter()
            .any(|(_, n, src, v, p)| *src == 4
                && n == "minecraft:block.comparator.click"
                && (*v - 0.3).abs() < 1e-4
                && (*p - 0.55).abs() < 1e-4),
        "observer comparator click"
    );
    assert!(
        !sounds_of(&a.events_since(cam))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:block.comparator.click"),
        "actor excluded from comparator click"
    );

    // 2. Stone button exact 20-tick pulse & sound exclusion (`click_on` observer only, `click_off` both).
    let btn = [2, 64, 2];
    stock.setblock([2, 63, 2], "minecraft:stone").await;
    stock
        .setblock(
            btn,
            "minecraft:stone_button[face=floor,facing=north,powered=false]",
        )
        .await;
    stock.step(1).await;
    let am_btn = a.mark();
    let om_btn = o.mark();
    a.send(out::use_item_on(0, btn, 1, [0.5, 1.0, 0.5], false, 3));
    stock.step(1).await;
    assert!(
        desc(&a, btn).contains("powered=true"),
        "button pressed: {}",
        desc(&a, btn)
    );
    // use_item_on executed via pollTask() at gameTime T (scheduling tick at T+20);
    // step(1) reached T+1, so step_bulk(18) reaches T+19 (still powered) and
    // the next step(1) reaches T+20 (released).
    stock.step_bulk(18).await;
    assert!(
        desc(&a, btn).contains("powered=true"),
        "button still powered at +19 ticks: {}",
        desc(&a, btn)
    );
    stock.step(1).await;
    assert!(
        desc(&a, btn).contains("powered=false"),
        "button released at +20 ticks: {}",
        desc(&a, btn)
    );
    let a_btn_s = sounds_of(&a.events_since(am_btn));
    let o_btn_s = sounds_of(&o.events_since(om_btn));
    assert!(
        o_btn_s
            .iter()
            .any(|(_, n, src, ..)| *src == 4 && n == "minecraft:block.stone_button.click_on"),
        "observer click_on: {o_btn_s:?}"
    );
    assert!(
        !a_btn_s
            .iter()
            .any(|(_, n, ..)| n == "minecraft:block.stone_button.click_on"),
        "actor excluded from click_on: {a_btn_s:?}"
    );
    assert!(
        o_btn_s
            .iter()
            .any(|(_, n, src, ..)| *src == 4 && n == "minecraft:block.stone_button.click_off"),
        "observer click_off: {o_btn_s:?}"
    );
    assert!(
        a_btn_s
            .iter()
            .any(|(_, n, src, ..)| *src == 4 && n == "minecraft:block.stone_button.click_off"),
        "actor hears click_off: {a_btn_s:?}"
    );

    // 3. Stone pressure plate: exact release timing after stepping on & immediately off.
    let plate = [-2, 64, 0];
    let pwire = [-3, 64, 0];
    stock.setblock([-2, 63, 0], "minecraft:stone").await;
    stock.setblock([-3, 63, 0], "minecraft:stone").await;
    stock
        .setblock(plate, "minecraft:stone_pressure_plate[powered=false]")
        .await;
    stock
        .setblock(pwire, "minecraft:redstone_wire[power=0]")
        .await;
    stock.step(1).await;
    let pm = a.mark();
    a.send_all(vec![
        out::move_pos([-1.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    stock.step(1).await;
    assert!(
        desc(&a, plate).contains("powered=true"),
        "plate pressed: {}",
        desc(&a, plate)
    );
    assert!(
        desc(&a, pwire).contains("power=15"),
        "plate wire 15: {}",
        desc(&a, pwire)
    );
    a.send_all(vec![
        out::move_pos([0.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    let off = vanilla::state("stone_pressure_plate", &[("powered", "false")]);
    let on = vanilla::state("stone_pressure_plate", &[("powered", "true")]);
    for _ in 0..25 {
        stock.step(1).await;
        if a.st().block(plate) == Some(off) {
            break;
        }
    }
    let changes = state_ticks(&a.events_since(pm), plate);
    let t_on = changes
        .iter()
        .find(|(_, s)| *s == on)
        .map(|c| c.0)
        .expect("plate on tick");
    let t_off = changes
        .iter()
        .find(|(t, s)| *t >= t_on && *s == off)
        .map(|c| c.0)
        .expect("plate off tick");
    assert_eq!(
        t_off - t_on,
        19,
        "stock pressure plate release delta (expect 19 per VALIDATION.md): {changes:?}"
    );
    assert!(
        desc(&a, pwire).contains("power=0"),
        "plate wire off: {}",
        desc(&a, pwire)
    );

    // 4. Powered rail propagation: PoweredRailBlock.findPoweredRailSignal (searchDepth < 8).
    // Directly powered rail at x=2 powers x=2..=10 (8 propagated), NOT x=11.
    stock
        .fill([2, 63, -4], [12, 63, -4], "minecraft:stone")
        .await;
    for x in 2..=12 {
        stock
            .setblock(
                [x, 64, -4],
                "minecraft:powered_rail[shape=east_west,powered=false]",
            )
            .await;
    }
    stock
        .setblock([2, 63, -4], "minecraft:redstone_block")
        .await;
    stock.step(2).await;
    for x in 2..=10 {
        assert!(
            desc(&a, [x, 64, -4]).contains("powered=true"),
            "powered_rail at x={x} should be powered=true, got {}",
            desc(&a, [x, 64, -4])
        );
    }
    assert!(
        desc(&a, [11, 64, -4]).contains("powered=false"),
        "powered_rail at x=11 (dist 9) must stay powered=false, got {}",
        desc(&a, [11, 64, -4])
    );

    a.assert_healthy();
    o.assert_healthy();
}

/// Differential confirmation against stock 26.3 for the 2026-12-06 audited
/// sound exclusions (SND-01: door, trapdoor, hoe), the two user-authorized
/// strengthened contracts (CMB-08 hurt sound, ITM-07 drop swing), and ENT-08
/// (0-damage snowball hit on a cow).
#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_actor_sounds_strengthened_contracts_and_snowball_match_expectations() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("Actor").await;
    let b = stock.join("Observer").await;
    stock.freeze().await;
    stock.tp("Actor", [0.5, 64.0, 0.5], Some((0.0, 0.0))).await;
    stock
        .tp("Observer", [0.5, 64.0, 2.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;

    // 1. Oak door sound exclusion (SND-01).
    stock
        .setblock(
            [2, 64, 0],
            "minecraft:oak_door[facing=east,half=lower,hinge=left,open=false]",
        )
        .await;
    stock
        .setblock(
            [2, 65, 0],
            "minecraft:oak_door[facing=east,half=upper,hinge=left,open=false]",
        )
        .await;
    stock.step(1).await;
    let am = a.mark();
    let bm = b.mark();
    a.send(out::use_item_on(
        0,
        [2, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        1,
    ));
    stock.step(1).await;
    assert!(desc(&a, [2, 64, 0]).contains("open=true"));
    assert!(
        sounds_of(&b.events_since(bm))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:block.wooden_door.open"),
        "observer door sound"
    );
    assert!(
        !sounds_of(&a.events_since(am))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:block.wooden_door.open"),
        "actor excluded from door sound"
    );

    // 2. Oak trapdoor sound exclusion (SND-01).
    stock
        .setblock(
            [2, 64, 2],
            "minecraft:oak_trapdoor[facing=north,half=bottom,open=false]",
        )
        .await;
    stock.step(1).await;
    let am = a.mark();
    let bm = b.mark();
    a.send(out::use_item_on(
        0,
        [2, 64, 2],
        1,
        [0.5, 0.1875, 0.5],
        false,
        2,
    ));
    stock.step(1).await;
    assert!(desc(&a, [2, 64, 2]).contains("open=true"));
    assert!(
        sounds_of(&b.events_since(bm))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:block.wooden_trapdoor.open"),
        "observer trapdoor sound"
    );
    assert!(
        !sounds_of(&a.events_since(am))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:block.wooden_trapdoor.open"),
        "actor excluded from trapdoor sound"
    );

    // 3. Hoe tilling dirt -> farmland sound exclusion (SND-01).
    stock.setblock([1, 63, 0], "minecraft:dirt").await;
    stock.clear("Actor").await;
    stock.give("Actor", "minecraft:wooden_hoe", 1).await;
    stock.step(1).await;
    let am = a.mark();
    let bm = b.mark();
    a.send(out::use_item_on(
        0,
        [1, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        3,
    ));
    stock.step(1).await;
    assert!(
        desc(&a, [1, 63, 0]).starts_with("farmland["),
        "farmland tilled: {}",
        desc(&a, [1, 63, 0])
    );
    assert!(
        sounds_of(&b.events_since(bm))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:item.hoe.till"),
        "observer hoe.till sound"
    );
    assert!(
        !sounds_of(&a.events_since(am))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:item.hoe.till"),
        "actor excluded from hoe.till sound"
    );

    // 4. Strengthened CMB-08: attacker hears entity.player.hurt, victim does NOT, and victim HP drops.
    let bid = b.entity();
    stock.clear("Actor").await;
    stock.step(1).await;
    let am = a.mark();
    let bm = b.mark();
    a.send(out::attack(bid));
    stock.step(2).await;
    let b_hp = b.st().health.map(|h| h.0).unwrap_or(20.0);
    assert!(b_hp < 20.0, "victim health must drop, got {b_hp}");
    assert!(
        sounds_of(&a.events_since(am))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:entity.player.hurt"),
        "attacker must hear entity.player.hurt"
    );
    assert!(
        !sounds_of(&b.events_since(bm))
            .iter()
            .any(|(_, n, ..)| n == "minecraft:entity.player.hurt"),
        "victim must NOT receive own hurt sound"
    );

    // 5. Strengthened ITM-07: dropping 1 of 10 stone spawns item, leaves 9, observer sees SwingAnimation, dropper does NOT.
    stock.clear("Actor").await;
    stock.give("Actor", "minecraft:stone", 10).await;
    stock.step(1).await;
    let aid = a.entity();
    let am = a.mark();
    let bm = b.mark();
    a.send(out::player_action(out::DROP_ITEM, [0, 0, 0], 0, 0));
    stock.step(2).await;
    // ServerPlayer.drop (line 2262) updates remoteSlots without pushing a slot
    // packet because the client predicts DROP_ITEM; trigger a stale-state resync
    // (same as items::hands::refresh) to read the authoritative server slot.
    let stale = a.st().inventory_state.wrapping_add(1);
    a.send(out::container_click(
        0,
        stale,
        -1,
        0,
        out::PICKUP,
        &[],
        None,
    ));
    stock.step(1).await;
    assert_eq!(
        a.st().inventory[36].count,
        9,
        "dropper hotbar 0 must hold 9 stone"
    );
    assert!(
        b.events_since(bm).iter().any(
            |e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("item"))
        ),
        "dropped item entity must spawn"
    );
    let saw_swing = |ev: &[Event]| {
        ev.iter()
            .any(|e| e.id == cb::SWING_ANIMATION && Rd::new(&e.raw).varint().ok() == Some(aid))
    };
    assert!(
        saw_swing(&b.events_since(bm)),
        "observer must see dropper's SwingAnimation"
    );
    assert!(
        !saw_swing(&a.events_since(am)),
        "dropper must NOT receive own SwingAnimation"
    );

    // 6. ENT-08: Snowball hit on cow broadcasts DamageEvent for 0 damage without lowering cow health.
    stock.clear("Actor").await;
    stock.give("Actor", "minecraft:snowball", 1).await;
    stock
        .tp("Actor", [-5.5, 64.0, 0.5], Some((0.0, 15.0)))
        .await;
    let cm = a.mark();
    stock
        .summon("minecraft:cow", [-5.5, 64.0, 3.0], Some("{NoAI:1b}"))
        .await;
    stock.step(1).await;
    let cow_id = a
        .events_since(cm)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("cow") => Some(id),
            _ => None,
        })
        .expect("cow AddEntity");
    let sm = a.mark();
    a.send(out::use_item(0, 4, 0.0, 15.0));
    let mut saw_dmg = false;
    for _ in 0..10 {
        stock.step(1).await;
        if a.events_since(sm)
            .iter()
            .any(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == cow_id))
        {
            saw_dmg = true;
            break;
        }
    }
    assert!(
        saw_dmg,
        "snowball hit on cow must broadcast DamageEvent even for 0.0 damage:\n{}",
        fmt_events(&a.events_since(sm))
    );
    // Health metadata (index 9) must not drop below 10.0.
    let cow_hp = a
        .st()
        .entities
        .get(&cow_id)
        .and_then(|e| e.meta.get(&9))
        .cloned();
    if let Some(crate::vanilla_likeness::harness::packets::MetaValue::Float(hp)) = cow_hp {
        assert!(
            (hp - 10.0).abs() < 1e-4,
            "snowball must deal 0 damage to cow, got hp={hp}"
        );
    }

    a.assert_healthy();
    b.assert_healthy();
}

/// Differential confirmation against stock 26.3 for concurrent chest viewing,
/// water 5-tick sideways flow, and fishing bobber grounded landing & wear=2.
#[tokio::test]
#[ignore = "needs the stock 26.3 reference server"]
async fn stock_containers_fluids_and_fishing_match_expectations() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("Alice").await;
    let b = stock.join("Bob").await;
    stock.freeze().await;
    stock.tp("Alice", [0.5, 64.0, 0.5], Some((0.0, 0.0))).await;
    stock.tp("Bob", [0.5, 64.0, 2.5], Some((0.0, 0.0))).await;
    stock.step(1).await;

    // 1. Concurrent shared chest viewing (two players open same chest simultaneously).
    let chest = [2, 64, 1];
    stock.setblock(chest, "minecraft:chest[facing=west]").await;
    stock.clear("Alice").await;
    stock.give("Alice", "minecraft:stone", 4).await;
    stock.step(1).await;
    a.send(out::use_item_on(0, chest, 4, [0.0, 0.5, 0.5], false, 1));
    b.send(out::use_item_on(0, chest, 4, [0.0, 0.5, 0.5], false, 1));
    stock.step(2).await;
    let aw = a.st().window.expect("Alice chest open").0;
    let bw = b.st().window.expect("Bob chest open").0;
    // Alice quick-moves 4 stone from chest menu's player hotbar 0 (slot 54) into chest slot 0.
    let st_id = a.st().window_state;
    a.send(out::container_click(
        aw,
        st_id,
        54,
        0,
        out::QUICK_MOVE,
        &[],
        None,
    ));
    stock.step(2).await;
    let b_slot0 = b.st().window_items.first().cloned().unwrap_or_default();
    assert_eq!(
        (b_slot0.name(), b_slot0.count),
        ("stone", 4),
        "Bob must see Alice's chest deposit live"
    );
    a.send(out::container_close(aw));
    b.send(out::container_close(bw));
    stock.step(1).await;

    // 2. Water bucket exact 5-tick sideways spread (`WaterFluid.getTickDelay = 5`).
    stock.clear("Alice").await;
    stock.give("Alice", "minecraft:water_bucket", 1).await;
    stock
        .tp("Alice", [10.5, 64.0, 0.5], Some((0.0, 45.0)))
        .await;
    stock.step(1).await;
    a.send(out::use_item(0, 2, 0.0, 45.0));
    stock.step(1).await;
    assert_eq!(
        a.st().block([10, 64, 2]),
        Some(vanilla::state("water", &[("level", "0")])),
        "water source placed"
    );
    stock.step(3).await;
    assert_eq!(
        a.st().block([11, 64, 2]),
        Some(vanilla::default_state("air")),
        "no sideways water before tick 5"
    );
    stock.step(1).await;
    assert_eq!(
        a.st().block([11, 64, 2]),
        Some(vanilla::state("water", &[("level", "1")])),
        "sideways water level=1 at tick 5"
    );

    // 3. Fishing bobber grounded landing & rod wear = 2 (HANDOFF fishing confirmation).
    stock.clear("Alice").await;
    stock.give("Alice", "minecraft:fishing_rod", 1).await;
    stock
        .tp("Alice", [-10.5, 64.0, 0.5], Some((0.0, 80.0)))
        .await;
    stock.step(1).await;
    let fm = a.mark();
    a.send(out::use_item(0, 3, 0.0, 80.0));
    stock.step(1).await;
    let hook = a
        .events_since(fm)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("fishing_bobber") => {
                Some(id)
            }
            _ => None,
        })
        .expect("fishing_bobber AddEntity");
    // Check on_ground BEFORE stepping further: FishingHook.onGround() alternates
    // true/false on dry ground every tick after landing (FishingHook.java:242-251
    // skips gravity when onGround, then Entity.move(ZERO) clears onGround), while
    // EntityTypes.FISHING_BOBBER only syncs every 5 ticks. Retrieving immediately
    // on the tick a fresh on_ground=true sync arrives observes server onGround=true.
    let mut landed_at = None;
    for t in 0..=20 {
        if a.st().entities.get(&hook).is_some_and(|e| e.on_ground) {
            landed_at = Some(t);
            break;
        }
        stock.step(1).await;
    }
    assert!(
        landed_at.is_some(),
        "fishing hook cast at pitch 80 must report on_ground within 20 ticks"
    );
    // Let pollTask() process use_item while frozen (before the next tick's
    // FishingHook.tick() flips onGround to false via move(Vec3.ZERO)).
    a.send(out::use_item(0, 4, 0.0, 80.0));
    stock.quiet().await;
    stock.step(1).await;
    let rod = a.st().inventory[36].clone();
    assert_eq!(
        (rod.name(), rod.damage().unwrap_or(0)),
        ("fishing_rod", 2),
        "grounded hook retrieval must wear rod by 2 (landed_at={landed_at:?}):\n{}",
        fmt_events(&a.events_since(fm))
    );

    a.assert_healthy();
    b.assert_healthy();
}
