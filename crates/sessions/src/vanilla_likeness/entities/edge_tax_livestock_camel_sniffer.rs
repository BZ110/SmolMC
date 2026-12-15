//! Camel, 26.3 CamelHusk, and Sniffer taxonomy witnesses:
//! - Camel: 2-passenger limit + baby mount reject, sit/stand poses (`LastPoseTick < 0`, `Pose=SITTING=10`,
//!   `standUpInstantly` on damage & water without stand sound), and cactus heal `+2.0` / love.
//! - Camel dash (`entity.camel.saddle`, `DASH` idx 19, tick+6 clear, tick+55 `dash_ready`, sit/unsaddled gates)
//!   + 26.3 `CamelHusk` (`camel_husk.saddle`/`dash`/`dash_ready`, rejects cactus, `rabbit_foot` heals +2 without
//!   love, no daylight burn, `#ignores_poison_and_regen`).
//! - Sniffer: `torchflower_seeds` breeding (`Cb::SoundEntity("entity.sniffer.eat")`, drops `sniffer_egg` +
//!   `block.sniffer_egg.plop`, NO baby spawn), baby `-48000` spawn-egg age, and full grass-pad digging
//!   state machine (`SNIFFER_STATE` idx 18: `SNIFFING=3 -> SEARCHING=4 -> DIGGING=5` (`Event 63`, `drop_seed`)
//!   `-> RISING=6` vs `stone` negative control).
//!
//! VANILLA (`unz/net/minecraft/`):
//! - `world/entity/animal/camel/Camel.java:78-188,315-388,414-656`, `CamelHusk.java:45-134`
//! - `world/entity/animal/sniffer/Sniffer.java:74-467`, `SnifferAi.java:83-265`

use super::edge_tax_livestock_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA (`Camel.java:156-200,368-388,414-454,487-490,568-633`):
/// - `mobInteract`: mounts up to 2 passengers (`< 2`), blocks baby (`!isBaby`).
/// - `{LastPoseTick:-1L}` pairs `Pose.SITTING(10)` & `idx 20 = -1`; damage or water calls `standUpInstantly()`
///   (flips `Pose.STANDING(0)` & `idx 20 >= 0` with NO `entity.camel.stand`).
/// - `cactus` heals `2.0F` (`32 -> 28 -> 30`) and triggers love `EntityEvent(18)` at full HP + `SoundEntity`.
/// EXPECT: 2-seat cap, sit->stand pose transition on damage & water, and cactus heal/love.
/// DETECTS: 1-passenger horse limit on camel, missing instant stand on damage/water, or wrong camel food.
async fn sc_camel_riding_sit_stand_and_cactus(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;

    let (_, adult, _, _) = summon_wait_trim(b, &a, "camel", [3.5, 64.0, 3.0], "{NoAI:1b}").await;
    let (_, baby, _, _) =
        summon_wait_trim(b, &a, "camel", [5.5, 64.0, 3.0], "{NoAI:1b,Age:-24000}").await;

    let p2 = op_player(b, RIDER2, [3.5, 64.0, 1.0]).await;
    let p3 = op_player(b, RIDER3, [4.0, 64.0, 1.0]).await;

    // 2-passenger riding + 3rd player reject + baby reject.
    let m1 = a.mark();
    poke(b, &a, adult).await;
    await_passengers(
        b,
        &a,
        m1,
        adult,
        &[a.entity()],
        10,
        "1st rider mounts camel",
    )
    .await;

    let m2 = a.mark();
    poke(b, &p2, adult).await;
    await_passengers(
        b,
        &a,
        m2,
        adult,
        &[a.entity(), p2.entity()],
        10,
        "2nd rider mounts camel",
    )
    .await;

    let m3 = a.mark();
    poke(b, &p3, adult).await;
    steps(b, 3).await;
    assert!(
        !set_passengers_events(&a.events_since(m3))
            .iter()
            .any(|(_, v, ps)| *v == adult && ps.contains(&p3.entity())),
        "3rd player must NOT mount 2-seat camel"
    );

    let mb = p3.mark();
    poke(b, &p3, baby).await;
    steps(b, 3).await;
    assert!(
        set_passengers_events(&p3.events_since(mb)).is_empty(),
        "baby camel rejects mount"
    );

    dismount(b, &p2, adult).await;
    dismount(b, &a, adult).await;

    // Sit pose + instant stand on damage and water (no stand sound).
    cmd(
        b,
        &a,
        "tp @s 8.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let (_, c_dmg, _, _) = summon_wait_trim(
        b,
        &a,
        "camel",
        [8.5, 64.0, 3.0],
        "{NoAI:1b,LastPoseTick:-1L}",
    )
    .await;
    let c_dmg_uuid = a.st().entities.get(&c_dmg).unwrap().uuid;
    assert_eq!(
        meta(&a, c_dmg, IDX_POSE),
        Some(MetaValue::Pose(POSE_SITTING))
    );
    assert_eq!(
        meta(&a, c_dmg, IDX_CAMEL_LAST_POSE_TICK),
        Some(MetaValue::Long(-1))
    );

    let m_st1 = a.mark();
    cmd(
        b,
        &a,
        &format!("damage {} 4 minecraft:generic", uuid_str(c_dmg_uuid)),
        "commands.damage.success",
    )
    .await;
    let ev_st1 = await_event(
        b,
        &a,
        m_st1,
        5,
        "damaged sitting camel stands instantly",
        |ev| {
            any_meta(ev, c_dmg, IDX_POSE, |v| {
                *v == MetaValue::Pose(POSE_STANDING)
            })
        },
    )
    .await;
    assert!(
        sounds_named(&ev_st1, "entity.camel.stand").is_empty(),
        "standUpInstantly emits NO stand sound"
    );
    assert!(matches!(
        meta(&a, c_dmg, IDX_CAMEL_LAST_POSE_TICK),
        Some(MetaValue::Long(t)) if t >= 0
    ));

    let (_, c_wat, _, _) = summon_wait_trim(
        b,
        &a,
        "camel",
        [11.5, 64.0, 3.0],
        "{NoAI:1b,LastPoseTick:-1L}",
    )
    .await;
    let m_st2 = a.mark();
    b.set_block([11, 64, 3], "water", &[]).await;
    let ev_st2 = await_event(
        b,
        &a,
        m_st2,
        5,
        "sitting camel in water stands instantly",
        |ev| {
            any_meta(ev, c_wat, IDX_POSE, |v| {
                *v == MetaValue::Pose(POSE_STANDING)
            })
        },
    )
    .await;
    assert!(sounds_named(&ev_st2, "entity.camel.stand").is_empty());

    // Cactus heals +2.0 (28 -> 30) and puts full-HP adult in love.
    inventory(b, &a, OP, &[(0, "cactus", 2)]).await;
    let m_heal = a.mark();
    poke(b, &a, c_dmg).await;
    let ev_heal = await_event(b, &a, m_heal, 5, "cactus heals camel +2.0", |ev| {
        any_meta(
            ev,
            c_dmg,
            IDX_HEALTH,
            |v| matches!(v, MetaValue::Float(h) if (*h - 30.0).abs() < 1e-4),
        )
    })
    .await;
    assert_sound_range(
        &ev_heal,
        "entity.camel.eat",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "camel eat heal",
    );

    cmd(
        b,
        &a,
        "tp @s 3.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let m_lv = a.mark();
    poke(b, &a, adult).await;
    let ev_lv = await_event(b, &a, m_lv, 5, "cactus puts full-HP camel in love", |ev| {
        has_event(ev, adult, EVT_IN_LOVE)
    })
    .await;
    assert_sound_range(
        &ev_lv,
        "entity.camel.eat",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "camel eat love",
    );
    a.assert_healthy();
}

/// VANILLA (`Camel.java:78-81,179-188,319-340,645-651`, `CamelHusk.java:45-134`):
/// - Equip saddle after `!firstTick` -> slot 7 + `entity.camel.saddle` (`entity.camel_husk.saddle`).
/// - Standing, non-transitioning saddled Camel/Husk `START_RIDING_JUMP(3)` -> `DASH(19)=true` +
///   `dash` (`NEUTRAL`, 0.8), clears at tick+6, plays `dash_ready` (`NEUTRAL`, 1.0) at tick+55 (49t after clear).
/// - Sitting or unsaddled camel rejects dash; CamelHusk uses `rabbit_foot` (+2 heal, no love/breed), rejects
///   cactus, ignores sunburn (`!#burn_in_daylight`) and Poison (`#ignores_poison_and_regen`).
/// EXPECT: exact camel & camel_husk dash/saddle/food/undead behaviors.
/// DETECTS: missing 26.3 CamelHusk, wrong CamelHusk food/sounds/undead tags, or missing pose/saddle dash gates.
async fn sc_camel_dash_and_camel_husk(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;

    let (_, camel, _, _) = summon_wait_trim(
        b,
        &a,
        "camel",
        [3.5, 64.0, 3.0],
        "{NoAI:1b,OnGround:1b,LastPoseTick:0L}",
    )
    .await;
    steps(b, 1).await; // clear firstTick
    // Ensure gameTime >= 55 so stand-up transition has finished.
    b.tick_bulk(55).await;

    inventory(b, &a, OP, &[(0, "saddle", 1)]).await;
    let m_sad = a.mark();
    poke(b, &a, camel).await;
    let ev_sad = await_event(b, &a, m_sad, 5, "equip camel saddle", |ev| {
        has_equipment_slot(ev, camel, SLOT_SADDLE, Some("saddle"))
    })
    .await;
    assert_sound_range(
        &ev_sad,
        "entity.camel.saddle",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "camel saddle",
    );

    clear(b, &a, OP).await;
    let m_mnt = a.mark();
    poke(b, &a, camel).await;
    await_passengers(b, &a, m_mnt, camel, &[a.entity()], 10, "mount camel").await;

    let m_dash = a.mark();
    a.send(out::player_command(a.entity(), CMD_START_RIDING_JUMP, 90));
    let mut saw_true = false;
    let mut t_clear: Option<u64> = None;
    let mut t_clear_at: Option<std::time::Instant> = None;
    let mut t_ready: Option<u64> = None;
    let mut t_ready_at: Option<std::time::Instant> = None;
    for _ in 0..65 {
        let m = a.mark();
        steps(b, 1).await;
        let ev = a.events_since(m);
        for e in &ev {
            if let Cb::EntityData { id, values } = &e.pkt
                && *id == camel
            {
                for (k, v) in values {
                    if *k == IDX_CAMEL_DASH {
                        match v {
                            MetaValue::Bool(true) => saw_true = true,
                            MetaValue::Bool(false) if saw_true && t_clear.is_none() => {
                                t_clear = Some(e.tick);
                                t_clear_at = Some(std::time::Instant::now());
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        if t_ready.is_none() && !sounds_named(&ev, "entity.camel.dash_ready").is_empty() {
            t_ready = Some(sounds_named(&ev, "entity.camel.dash_ready")[0].0);
            t_ready_at = Some(std::time::Instant::now());
            break;
        }
    }
    assert!(
        saw_true,
        "DASH(19) must flip true on standing saddled camel"
    );
    assert_sound_range(
        &a.events_since(m_dash),
        "entity.camel.dash",
        SRC_NEUTRAL,
        0.8,
        (0.8, 1.2),
        "camel dash",
    );
    let (tc, tr) = (
        t_clear.expect("DASH clear"),
        t_ready.expect("camel dash_ready"),
    );
    assert_sound_range(
        &a.events_since(m_dash),
        "entity.camel.dash_ready",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "camel dash_ready",
    );
    if !b.is_stock() {
        assert_eq!(
            tr - tc,
            49,
            "dash_ready 49 ticks after tick+6 DASH clear (55t total)"
        );
    } else {
        // `TickRateManager.java:73` does not freeze ridden camel under `tick freeze`.
        assert!(tr > tc);
        let dt_ms = t_ready_at
            .unwrap()
            .duration_since(t_clear_at.unwrap())
            .as_millis();
        assert!(
            (1400..=4500).contains(&dt_ms),
            "Stock 20Hz dash_ready wall delta {dt_ms}ms"
        );
    }
    dismount(b, &a, camel).await;

    // Negative gates: sitting saddled camel & unsaddled standing camel reject START_RIDING_JUMP.
    let (_, sit_cam, _, _) = summon_wait_trim(
        b,
        &a,
        "camel",
        [5.5, 64.0, 3.0],
        "{NoAI:1b,LastPoseTick:-1L,equipment:{saddle:{id:\"minecraft:saddle\",count:1}}}",
    )
    .await;
    let (_, bare_cam, _, _) = summon_wait_trim(
        b,
        &a,
        "camel",
        [7.5, 64.0, 3.0],
        "{NoAI:1b,LastPoseTick:0L}",
    )
    .await;
    for (label, target) in [("sitting", sit_cam), ("unsaddled", bare_cam)] {
        let mx = a.mark();
        poke(b, &a, target).await;
        await_passengers(b, &a, mx, target, &[a.entity()], 10, label).await;
        let mj = a.mark();
        a.send(out::player_command(a.entity(), CMD_START_RIDING_JUMP, 90));
        steps(b, 4).await;
        let evj = a.events_since(mj);
        assert!(
            !any_meta(&evj, target, IDX_CAMEL_DASH, |v| *v
                == MetaValue::Bool(true))
                && sounds_named(&evj, "entity.camel.dash").is_empty(),
            "{label} camel must reject START_RIDING_JUMP"
        );
        dismount(b, &a, target).await;
    }

    // Part 2: 26.3 CamelHusk.
    cmd(
        b,
        &a,
        "tp @s 11.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let (_, husk, _, _) = summon_wait_trim(
        b,
        &a,
        "camel_husk",
        [11.5, 64.0, 3.0],
        "{NoAI:1b,OnGround:1b,LastPoseTick:0L}",
    )
    .await;
    let husk_uuid = a.st().entities.get(&husk).unwrap().uuid;
    steps(b, 1).await;

    inventory(b, &a, OP, &[(0, "saddle", 1)]).await;
    let m_hs = a.mark();
    poke(b, &a, husk).await;
    let ev_hs = await_event(b, &a, m_hs, 5, "equip camel_husk saddle", |ev| {
        has_equipment_slot(ev, husk, SLOT_SADDLE, Some("saddle"))
    })
    .await;
    assert_sound_range(
        &ev_hs,
        "entity.camel_husk.saddle",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "camel_husk saddle",
    );

    clear(b, &a, OP).await;
    let m_hm = a.mark();
    poke(b, &a, husk).await;
    await_passengers(b, &a, m_hm, husk, &[a.entity()], 10, "mount camel_husk").await;
    let m_hd = a.mark();
    a.send(out::player_command(a.entity(), CMD_START_RIDING_JUMP, 90));
    let ev_hd = await_event(b, &a, m_hd, 65, "camel_husk dash + dash_ready", |ev| {
        !sounds_named(ev, "entity.camel_husk.dash_ready").is_empty()
    })
    .await;
    assert_sound_range(
        &ev_hd,
        "entity.camel_husk.dash",
        SRC_NEUTRAL,
        0.8,
        (0.8, 1.2),
        "camel_husk dash",
    );
    assert_sound_range(
        &ev_hd,
        "entity.camel_husk.dash_ready",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "camel_husk dash_ready",
    );
    dismount(b, &a, husk).await;

    // Cactus rejected; rabbit_foot heals +2.0 (28 -> 30 -> 32) then refuses love at full HP.
    inventory(b, &a, OP, &[(0, "cactus", 1)]).await;
    let m_hc = a.mark();
    poke(b, &a, husk).await;
    steps(b, 2).await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 1, "camel_husk rejects cactus");
    assert!(sounds_named(&a.events_since(m_hc), "entity.camel_husk.eat").is_empty());

    cmd(
        b,
        &a,
        &format!("damage {} 4 minecraft:generic", uuid_str(husk_uuid)),
        "commands.damage.success",
    )
    .await;
    inventory(b, &a, OP, &[(0, "rabbit_foot", 3)]).await;
    let m_hr = a.mark();
    poke(b, &a, husk).await;
    let ev_hr = await_event(b, &a, m_hr, 5, "rabbit_foot heals camel_husk +2.0", |ev| {
        any_meta(
            ev,
            husk,
            IDX_HEALTH,
            |v| matches!(v, MetaValue::Float(h) if (*h - 30.0).abs() < 1e-4),
        )
    })
    .await;
    assert_sound_range(
        &ev_hr,
        "entity.camel_husk.eat",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "husk eat",
    );

    poke(b, &a, husk).await; // heal 30 -> 32
    steps(b, 2).await;
    let m_hlv = a.mark();
    poke(b, &a, husk).await; // full health: canFallInLove=false -> rejected
    steps(b, 3).await;
    assert!(
        !has_event(&a.events_since(m_hlv), husk, EVT_IN_LOVE),
        "camel_husk cannot breed/love"
    );
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 1);

    // Undead: no daylight burn & poison immunity.
    b.time_set(6000).await;
    cmd(b, &a, "weather clear", "commands.weather.set.clear").await;
    let m_und = a.mark();
    a.send(out::chat_command(&format!(
        "effect give {} minecraft:poison 5 0",
        uuid_str(husk_uuid)
    )));
    steps(b, 25).await;
    let ev_und = a.events_since(m_und);
    assert_eq!(
        meta_byte(&a, husk, IDX_SHARED_FLAGS).unwrap_or(0) & 0x01,
        0,
        "camel_husk must not burn in daylight"
    );
    assert!(
        damage_events_for(&ev_und, husk).is_empty(),
        "camel_husk immune to poison"
    );
    a.assert_healthy();
}

/// VANILLA (`Sniffer.java:74,119-121,354-399,439-447`):
/// - Feeding `torchflower_seeds` emits `Cb::SoundEntity("entity.sniffer.eat", NEUTRAL, 1.0, 0.8..1.2)` +
///   `EVT_IN_LOVE(18)` (does NOT heal).
/// - Breeding lays `ItemEntity(sniffer_egg)` + `Cb::Sound("block.sniffer_egg.plop", NEUTRAL, 1.0, 0.3..0.7)`
///   + XP orb and spawns NO baby sniffer entity.
/// - `sniffer_spawn_egg` on adult sets baby age `-48000` (`getBabyStartAge()`).
/// EXPECT: egg item + plop sound + 0 baby spawns on breeding, and `-48000` age on spawn-egg baby.
/// DETECTS: breeding spawning baby sniffer instead of egg item, wrong plop pitch, or `-24000` baby age.
async fn sc_sniffer_breed_egg_and_baby_age(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;
    fill_pen(
        b,
        &a,
        [1, 1],
        [7, 7],
        Some("minecraft:stone"),
        "minecraft:air",
        false,
    )
    .await;

    let sniffer_ty = vanilla::entity_type("sniffer");
    let item_ty = vanilla::entity_type("item");
    let (_, s1, _, _) = summon_wait_trim(b, &a, "sniffer", [3.0, 64.0, 3.5], "").await;
    let (_, s2, _, _) = summon_wait_trim(b, &a, "sniffer", [5.0, 64.0, 3.5], "").await;
    inventory(b, &a, OP, &[(0, "torchflower_seeds", 2)]).await;

    let m_br = a.mark();
    poke(b, &a, s1).await;
    poke(b, &a, s2).await;
    let ev_br = await_event(b, &a, m_br, 150, "sniffers breed sniffer_egg item", |ev| {
        added(ev, item_ty).iter().any(
            |(_, id, _, _)| matches!(item_data(ev, *id), Some((ref n, _)) if n == "sniffer_egg"),
        )
    })
    .await;
    assert_sound_entity_range(
        &ev_br,
        s1,
        "entity.sniffer.eat",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "sniffer eat",
    );
    assert_sound_range(
        &ev_br,
        "block.sniffer_egg.plop",
        SRC_NEUTRAL,
        1.0,
        (0.3, 0.7),
        "sniffer egg plop",
    );
    assert!(
        added(&ev_br, sniffer_ty).is_empty(),
        "sniffer breeding must drop egg item, not baby"
    );

    // Baby -48000 age via spawn-egg right-click on adult s1.
    inventory(b, &a, OP, &[(0, "sniffer_spawn_egg", 1)]).await;
    let m_bb = a.mark();
    poke(b, &a, s1).await;
    let ev_bb = await_event(b, &a, m_bb, 10, "sniffer_spawn_egg creates baby", |ev| {
        added(ev, sniffer_ty)
            .iter()
            .any(|(_, id, _, _)| meta_bool(&a, *id, IDX_BABY) == Some(true))
    })
    .await;
    let baby = added(&ev_bb, sniffer_ty)[0].1;
    let baby_uuid = a.st().entities.get(&baby).unwrap().uuid;
    let m_dg = a.mark();
    cmd(
        b,
        &a,
        &format!("data get entity {} Age", uuid_str(baby_uuid)),
        "commands.data.entity.query",
    )
    .await;
    let chats = a.events_since(m_dg);
    let age_val = chats.iter().find_map(|e| match &e.pkt {
        Cb::SystemChat {
            text,
            overlay: false,
        } => format!("{text:?}")
            .contains("-48000")
            .then_some(-48000)
            .or_else(|| format!("{text:?}").contains("-47999").then_some(-47999))
            .or_else(|| format!("{text:?}").contains("-47998").then_some(-47998)),
        _ => None,
    });
    assert!(
        age_val.is_some(),
        "expected Sniffer baby Age ~ -48000 in /data get:\n{}",
        fmt_events(&chats)
    );
    a.assert_healthy();
}

/// VANILLA (`Sniffer.java:212-297,458-467`, `SnifferAi.java:83-265`):
/// - Over `#sniffer_diggable_block` (`grass_block`), AI-ON Sniffer transitions through
///   `SNIFFING(3)` (`entity.sniffer.sniffing`) -> `SEARCHING(4)` -> `DIGGING(5)` (`Event 63`,
///   `DATA_DROP_SEED_AT_TICK(19) > 0`), drops `torchflower_seeds` or `pitcher_pod` 120 ticks later
///   + `entity.sniffer.drop_seed`, then `RISING(6)` (`entity.sniffer.digging_stop`) -> `IDLING(0)`.
/// - Confined on `stone` (no diggable block in 20x20): `SNIFFING(3)` completes without entering `DIGGING(5)`.
/// EXPECT: full state pipeline + loot drop on grass vs zero dig/loot on stone.
/// DETECTS: missing `SNIFFER_STATE` wire updates, missing `EntityEvent 63`, wrong seed loot, or stone dig bug.
async fn sc_sniffer_digging_state_machine(b: &Backend) {
    let a = rig(b, OP, [6.5, 64.0, 4.5]).await;
    setup_livestock_world(b, &a).await;
    // Open flat grass_block (Sniffer.calculateDigPosition searches 10..18 blocks with path reach).

    let item_ty = vanilla::entity_type("item");
    let (_, snif, _, _) = summon_wait_trim(b, &a, "sniffer", [6.5, 64.0, 6.5], "").await;
    let snif_uuid = a.st().entities.get(&snif).unwrap().uuid;
    let mut ear_pos = [6.5_f64, 4.5];
    let m_dig = a.mark();
    let mut states = Vec::new();
    let mut saw_evt63 = false;
    let mut saw_seed_tick = false;
    let mut dropped_seed = false;
    let mut saw_rising = false;
    for _ in 0..50 {
        // Keep actor within 12 blocks (< 16-block sound radius) as the sniffer roams & digs.
        let spos = a.st().entities.get(&snif).map(|e| e.pos);
        if let Some(pos) = spos {
            let dx = pos[0] - ear_pos[0];
            let dz = pos[2] - ear_pos[1];
            if dx * dx + dz * dz > 64.0 {
                ear_pos = [pos[0], pos[2] - 2.0];
                cmd(
                    b,
                    &a,
                    &format!("tp @s {:.1} 64.0 {:.1}", ear_pos[0], ear_pos[1]),
                    "commands.teleport.success.location.single",
                )
                .await;
            }
        }
        let ms = a.mark();
        b.tick_bulk(40).await;
        let ev = a.events_since(ms);
        for e in &ev {
            if let Cb::EntityData { id, values } = &e.pkt
                && *id == snif
            {
                for (k, v) in values {
                    if *k == IDX_SNIFFER_STATE
                        && let MetaValue::Int(s) = v
                    {
                        states.push(*s);
                        if *s == SNIFFER_RISING {
                            saw_rising = true;
                        }
                    } else if *k == IDX_SNIFFER_DROP_SEED_AT_TICK
                        && let MetaValue::Int(t) = v
                        && *t > 0
                    {
                        saw_seed_tick = true;
                    }
                }
            }
        }
        if has_event(&ev, snif, EVT_SNIFFER_DIGGING) {
            saw_evt63 = true;
        }
        for (_, iid, _, _) in added(&ev, item_ty) {
            if matches!(item_data(&ev, iid), Some((ref n, _)) if n == "torchflower_seeds" || n == "pitcher_pod")
            {
                dropped_seed = true;
            }
        }
        if dropped_seed && saw_rising {
            break;
        }
    }
    let ev_all = a.events_since(m_dig);
    assert!(
        states.contains(&SNIFFER_SNIFFING),
        "must enter SNIFFING(3): {states:?}"
    );
    assert!(
        states.contains(&SNIFFER_SEARCHING),
        "must enter SEARCHING(4): {states:?}"
    );
    assert!(
        states.contains(&SNIFFER_DIGGING),
        "must enter DIGGING(5): {states:?}"
    );
    assert!(
        states.contains(&SNIFFER_RISING),
        "must enter RISING(6): {states:?}"
    );
    assert!(saw_evt63, "DIGGING must broadcast EntityEvent(63)");
    assert!(saw_seed_tick, "DIGGING must set DATA_DROP_SEED_AT_TICK > 0");
    assert!(
        dropped_seed,
        "sniffer must drop torchflower_seeds or pitcher_pod"
    );
    assert_sound_range(
        &ev_all,
        "entity.sniffer.sniffing",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "sniffer sniffing",
    );
    assert_sound_range(
        &ev_all,
        "entity.sniffer.drop_seed",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "sniffer drop_seed",
    );
    assert_sound_range(
        &ev_all,
        "entity.sniffer.digging_stop",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "sniffer digging_stop",
    );
    let _ = (SNIFFER_IDLING, SNIFFER_FEELING_HAPPY);

    // Negative control: 51x51 stone pad (radius 25 > max 18-block dig search) prevents DIGGING(5) and seed drops.
    kill_entity_quiet(b, &a, &uuid_str(snif_uuid), snif).await;
    cmd(
        b,
        &a,
        "fill 35 63 35 85 63 85 minecraft:stone",
        "commands.fill.success",
    )
    .await;
    cmd(
        b,
        &a,
        "tp @s 60.5 64.0 56.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let (_, sn_st1, _, _) = summon_wait_trim(b, &a, "sniffer", [58.5, 64.0, 60.5], "").await;
    let (_, sn_st2, _, _) = summon_wait_trim(b, &a, "sniffer", [62.5, 64.0, 60.5], "").await;
    let m_neg = a.mark();
    let mut saw_neg_sniff = false;
    for _ in 0..15 {
        let ms = a.mark();
        b.tick_bulk(40).await;
        let ev = a.events_since(ms);
        if any_meta(&ev, sn_st1, IDX_SNIFFER_STATE, |v| {
            *v == MetaValue::Int(SNIFFER_SNIFFING)
        }) || any_meta(&ev, sn_st2, IDX_SNIFFER_STATE, |v| {
            *v == MetaValue::Int(SNIFFER_SNIFFING)
        }) {
            saw_neg_sniff = true;
            break;
        }
    }
    assert!(saw_neg_sniff, "stone sniffer must still enter SNIFFING(3)");
    b.tick_bulk(100).await;
    let ev_neg = a.events_since(m_neg);
    for sn_st in [sn_st1, sn_st2] {
        assert!(!any_meta(&ev_neg, sn_st, IDX_SNIFFER_STATE, |v| *v
            == MetaValue::Int(SNIFFER_DIGGING)));
        assert!(!has_event(&ev_neg, sn_st, EVT_SNIFFER_DIGGING));
    }
    assert!(sounds_named(&ev_neg, "entity.sniffer.drop_seed").is_empty());
    a.assert_healthy();
}

dual! {
    camel_riding_sit_stand_and_cactus / camel_riding_sit_stand_and_cactus_stock => sc_camel_riding_sit_stand_and_cactus();
    camel_dash_and_camel_husk / camel_dash_and_camel_husk_stock => sc_camel_dash_and_camel_husk();
    sniffer_breed_egg_and_baby_age / sniffer_breed_egg_and_baby_age_stock => sc_sniffer_breed_egg_and_baby_age();
    sniffer_digging_state_machine / sniffer_digging_state_machine_stock => sc_sniffer_digging_state_machine();
}
