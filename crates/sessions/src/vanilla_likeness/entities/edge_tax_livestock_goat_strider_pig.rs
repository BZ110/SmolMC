//! Goat, Strider, and Pig saddle/boost taxonomy witnesses:
//! - Goat: milking actor exclusion (`Cb::Sound(PLAYERS)` regular vs screaming milk, baby reject),
//!   `calculateFallDamage - 10` (13 blocks -> 0 dmg vs sheep death, 16 blocks -> 3 dmg), screaming
//!   breeding inheritance, and ramming + horn snap (`EntityEvent 58/59`, `SoundEntity`, `DATA_HAS_LEFT/RIGHT_HORN`
//!   idx `19/20`, `goat_horn` `Instrument` regular vs screaming tag, hornless gate).
//! - Strider: lava standing (`pos.y >= lava_y + 0.4`), warm vs dry shivering (`DATA_SUFFOCATING` idx `19` +
//!   `-0.34F ADD_MULTIPLIED_BASE` `movement_speed` modifier), `drown` water sensitivity, saddle equip/shear,
//!   and `warped_fungus_on_a_stick` boost (`DATA_BOOST_TIME` idx `18` `140..=980`, wear `1`, break at `99` -> `fishing_rod`).
//! - Pig: saddle equip (`entity.pig.saddle`), baby reject, shear (`item.saddle.unequip`), mounted shear
//!   reject (`!isVehicle()`), `carrot_on_a_stick` boost wear `7`, repeat-boost gate, cross-entity
//!   `warped_fungus_on_a_stick` reject, and break at `damage=18` -> undamaged `fishing_rod`.
//!
//! VANILLA (`unz/net/minecraft/`):
//! - `world/entity/animal/goat/Goat.java:76-364`, `PrepareRamNearestTarget.java`, `RamTarget.java`
//! - `world/entity/monster/Strider.java:65-459`, `LivingEntity.java:3358-3360`
//! - `world/entity/animal/pig/Pig.java:58-260`, `FoodOnAStickItem.java`, `ItemBasedSteering.java`

use super::edge_tax_livestock_support::*;
use crate::vanilla_likeness::harness::Spec;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, InstrumentRef, MetaValue, out};
use crate::vanilla_likeness::vanilla;

/// VANILLA (`Goat.java:115-179,229-237`):
/// - `mobInteract` bucket -> `milk_bucket` + `player.playSound(milk|screaming.milk, 1.0F, 1.0F)`:
///   `SoundSource::PLAYERS (7)` EXCLUDING actor; baby rejected.
/// - `calculateFallDamage`: `super - 10` (`13` blocks -> `0`, `16` blocks -> `3`, `10 -> 7 HP`).
/// - Two screaming adults `{IsScreamingGoat:1b}` always produce `DATA_IS_SCREAMING_GOAT(18) = true` baby.
/// EXPECT: witness hears milk sounds while actor hears none, exact `-10` fall HP, screaming baby.
/// DETECTS: actor receiving `player.playSound`, missing fall reduction, or losing screaming inheritance.
async fn sc_goat_milk_fall_and_screaming_breed(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;
    let w = op_player(b, WITNESS, [3.5, 64.0, 0.5]).await;

    let (_, g_reg, _, _) = summon_wait_trim(
        b,
        &a,
        "goat",
        [2.5, 64.0, 2.5],
        "{NoAI:1b,IsScreamingGoat:0b}",
    )
    .await;
    let (_, g_scr, _, _) = summon_wait_trim(
        b,
        &a,
        "goat",
        [3.5, 64.0, 2.5],
        "{NoAI:1b,IsScreamingGoat:1b}",
    )
    .await;
    let (_, g_baby, _, _) =
        summon_wait_trim(b, &a, "goat", [4.5, 64.0, 2.5], "{NoAI:1b,Age:-24000}").await;

    for (target, sound) in [
        (g_reg, "entity.goat.milk"),
        (g_scr, "entity.goat.screaming.milk"),
    ] {
        inventory(b, &a, OP, &[(0, "bucket", 1)]).await;
        let ma = a.mark();
        let mw = w.mark();
        poke(b, &a, target).await;
        await_event(b, &w, mw, 5, sound, |ev| {
            !sounds_named(ev, sound).is_empty()
        })
        .await;
        assert_sound_range(
            &w.events_since(mw),
            sound,
            SRC_PLAYERS,
            1.0,
            (0.99, 1.01),
            sound,
        );
        assert!(
            sounds_named(&a.events_since(ma), sound).is_empty(),
            "actor must be excluded from player.playSound"
        );
        super::edge_interact_support::refresh_hand(b, &a).await;
        assert_eq!(slot(&a, 36).name(), "milk_bucket");
    }

    inventory(b, &a, OP, &[(0, "bucket", 1)]).await;
    let mb = w.mark();
    poke(b, &a, g_baby).await;
    steps(b, 2).await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).name(), "bucket", "baby goat rejects bucket");
    assert!(sounds_named(&w.events_since(mb), "entity.goat.milk").is_empty());

    // Part 2: -10 fall damage reduction (+13 -> 0 dmg vs sheep death; +16 -> 3 dmg / 7.0 HP; AI ON for gravity).
    cmd(
        b,
        &a,
        "tp @s 12.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let (_, g13, _, _) = summon_wait_trim(b, &a, "goat", [11.5, 77.0, 3.5], "").await;
    let (_, s13, _, _) = summon_wait_trim(b, &a, "sheep", [13.5, 77.0, 3.5], "").await;
    let m13 = a.mark();
    steps(b, 30).await;
    let ev13 = a.events_since(m13);
    assert!(
        has_event(&ev13, s13, 3),
        "13-block sheep drop must kill 8 HP sheep"
    );
    assert!(damage_events_for(&ev13, g13).is_empty());
    assert_eq!(meta_float(&a, g13, IDX_HEALTH).unwrap_or(10.0), 10.0);

    let (_, g16, _, _) = summon_wait_trim(b, &a, "goat", [15.5, 80.0, 3.5], "").await;
    steps(b, 35).await;
    assert_eq!(
        meta_float(&a, g16, IDX_HEALTH),
        Some(7.0),
        "16-block drop must deal ceil(13)-10 = 3 dmg"
    );

    // Part 3: Two screaming adults always breed a screaming baby.
    fill_pen(
        b,
        &a,
        [20, 1],
        [24, 5],
        Some("minecraft:stone"),
        "minecraft:air",
        false,
    )
    .await;
    cmd(
        b,
        &a,
        "tp @s 22.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let brain_idle = "{IsScreamingGoat:1b,Brain:{memories:{\"minecraft:ram_cooldown_ticks\":{value:600},\"minecraft:long_jump_cooling_down\":{value:600}}}}";
    let (_, p1, _, _) = summon_wait_trim(b, &a, "goat", [21.8, 64.0, 3.0], brain_idle).await;
    let (_, p2, _, _) = summon_wait_trim(b, &a, "goat", [22.8, 64.0, 3.0], brain_idle).await;
    let goat_ty = vanilla::entity_type("goat");
    inventory(b, &a, OP, &[(0, "wheat", 2)]).await;
    let m_br = a.mark();
    poke(b, &a, p1).await;
    poke(b, &a, p2).await;
    let ev_br = await_event(
        b,
        &a,
        m_br,
        200,
        "screaming goats breed screaming baby",
        |ev| {
            added(ev, goat_ty)
                .iter()
                .any(|(_, id, _, _)| meta_bool(&a, *id, IDX_BABY) == Some(true))
        },
    )
    .await;
    assert!(has_event(&ev_br, p1, EVT_IN_LOVE) && has_event(&ev_br, p2, EVT_IN_LOVE));
    let baby_g = added(&ev_br, goat_ty)[0].1;
    assert_eq!(meta_bool(&a, baby_g, IDX_GOAT_SCREAMING), Some(true));
    a.assert_healthy();
}

/// VANILLA (`Goat.java:89-98,328-360`, `PrepareRamNearestTarget.java`, `RamTarget.java:70-126`):
/// - Corridor + sheep 5 blocks away + `{Brain:{memories:{"minecraft:long_jump_cooling_down":{value:10000}}}}`
///   activates `Activity.RAM` (`EntityEvent 58`, `prepare_ram`). Placing `#snaps_goat_horn` (`stone`) on path
///   snaps 1 horn (`DATA_HAS_LEFT/RIGHT_HORN` `19/20` -> `false`), plays `horn_break` & `ram_impact`
///   (`SoundEntity`), emits `EntityEvent 59`, and drops `goat_horn` with regular/screaming `Instrument`.
/// - `{HasLeftHorn:0b,HasRightHorn:0b}` emits `ram_impact` + `59` with 0 horn drop / `horn_break`.
/// EXPECT: all 3 ram trials match exact events, sounds, metadata flags, and `Instrument` registry IDs.
/// DETECTS: missing ram events, wrong screaming sound variants, bad `Instrument` wire tag, or hornless drop bug.
async fn sc_goat_ram_and_horn_snap(b: &Backend) {
    let a = rig(b, OP, [5.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;
    // Creative mode prevents `RAM_TARGET_CONDITIONS` (`TargetingConditions.forCombat()`) from picking player `a` through glass.
    cmd(
        b,
        &a,
        "gamemode creative @s",
        "commands.gamemode.success.self",
    )
    .await;
    fill_pen(
        b,
        &a,
        [1, 2],
        [9, 4],
        Some("minecraft:stone"),
        "minecraft:air",
        false,
    )
    .await;

    let item_ty = vanilla::entity_type("item");
    let reg_horns: Vec<i32> = [
        "minecraft:ponder_goat_horn",
        "minecraft:sing_goat_horn",
        "minecraft:seek_goat_horn",
        "minecraft:feel_goat_horn",
    ]
    .iter()
    .map(|s| instrument_id(&a, s))
    .collect();
    let scr_horns: Vec<i32> = [
        "minecraft:admire_goat_horn",
        "minecraft:call_goat_horn",
        "minecraft:yearn_goat_horn",
        "minecraft:dream_goat_horn",
    ]
    .iter()
    .map(|s| instrument_id(&a, s))
    .collect();

    let trials = [
        (
            "HasLeftHorn:1b,HasRightHorn:1b,IsScreamingGoat:0b",
            false,
            true,
        ),
        (
            "HasLeftHorn:1b,HasRightHorn:1b,IsScreamingGoat:1b",
            true,
            true,
        ),
        (
            "HasLeftHorn:0b,HasRightHorn:0b,IsScreamingGoat:0b",
            false,
            false,
        ),
    ];

    for (extra, screaming, expect_horn) in trials {
        let (_, sheep_id, _, _) =
            summon_wait_trim(b, &a, "sheep", [7.5, 64.0, 3.5], "{NoAI:1b}").await;
        let sheep_uuid = a.st().entities.get(&sheep_id).unwrap().uuid;
        let nbt = format!(
            "{{Brain:{{memories:{{\"minecraft:long_jump_cooling_down\":{{value:10000}}}}}},{extra}}}"
        );
        let (_, goat, _, _) = summon_wait_trim(b, &a, "goat", [2.5, 64.0, 3.5], &nbt).await;
        let goat_uuid = a.st().entities.get(&goat).unwrap().uuid;
        let prep_snd = if screaming {
            "entity.goat.screaming.prepare_ram"
        } else {
            "entity.goat.prepare_ram"
        };
        let imp_snd = if screaming {
            "entity.goat.screaming.ram_impact"
        } else {
            "entity.goat.ram_impact"
        };

        let m_prep = a.mark();
        let ev_prep = await_event(b, &a, m_prep, 140, "goat prepares ram", |ev| {
            has_event(ev, goat, EVT_GOAT_PREPARE_RAM) && !sounds_named(ev, prep_snd).is_empty()
        })
        .await;
        assert_sound_entity_range(
            &ev_prep,
            goat,
            prep_snd,
            SRC_NEUTRAL,
            1.0,
            (0.75, 1.25),
            prep_snd,
        );

        // Let RamTarget.start() + MoveToTargetSink.start() lock the open path before swapping target -> stone.
        steps(b, 2).await;
        cmd(
            b,
            &a,
            &format!("tp {} 20.5 64.0 3.5", uuid_str(sheep_uuid)),
            "commands.teleport.success.location.single",
        )
        .await;
        b.set_block([7, 64, 3], "stone", &[]).await;
        b.set_block([7, 65, 3], "stone", &[]).await;
        let m_imp = a.mark();
        let ev_imp = await_event(b, &a, m_imp, 60, "goat completes ram", |ev| {
            has_event(ev, goat, EVT_GOAT_STOP_RAM) && !sounds_named(ev, imp_snd).is_empty()
        })
        .await;
        assert_sound_entity_range(
            &ev_imp,
            goat,
            imp_snd,
            SRC_NEUTRAL,
            1.0,
            (0.75, 1.25),
            imp_snd,
        );

        if expect_horn {
            assert_sound_entity_range(
                &ev_imp,
                goat,
                "entity.goat.horn_break",
                SRC_NEUTRAL,
                1.0,
                (0.99, 1.01),
                "horn_break",
            );
            let left = meta_bool(&a, goat, IDX_GOAT_LEFT_HORN).unwrap_or(true);
            let right = meta_bool(&a, goat, IDX_GOAT_RIGHT_HORN).unwrap_or(true);
            assert!(
                left ^ right,
                "exactly one horn must snap (left={left}, right={right})"
            );
            let horn_stack = added(&ev_imp, item_ty)
                .into_iter()
                .flat_map(|(_, iid, _, _)| item_stacks_for(&ev_imp, iid))
                .find(|st| st.name() == "goat_horn")
                .expect("expected dropped goat_horn ItemEntity");
            let pool = if screaming { &scr_horns } else { &reg_horns };
            match stack_instrument(&horn_stack) {
                Some(InstrumentRef::Registry(id)) => {
                    assert!(
                        pool.contains(&id),
                        "instrument {id} not in expected horn pool {pool:?}"
                    );
                }
                other => panic!("expected Registry InstrumentRef, got {other:?}"),
            }
        } else {
            assert!(sounds_named(&ev_imp, "entity.goat.horn_break").is_empty());
            assert!(
                added(&ev_imp, item_ty)
                    .iter()
                    .all(|(_, iid, _, _)| !matches!(item_data(&ev_imp, *iid), Some((ref n, _)) if n == "goat_horn"))
            );
        }

        b.set_block([7, 64, 3], "air", &[]).await;
        b.set_block([7, 65, 3], "air", &[]).await;
        kill_entity_quiet(b, &a, &uuid_str(goat_uuid), goat).await;
        kill_entity_quiet(b, &a, &uuid_str(sheep_uuid), sheep_id).await;
    }
    a.assert_healthy();
}

/// VANILLA (`Strider.java:65-459`, `LivingEntity.java:3358-3360`, `FoodOnAStickItem.java`):
/// - Stands on `lava` (~y+0.5) unharmed (`fireImmune`); on dry stone (`!NoAI`) sets `DATA_SUFFOCATING(19)`
///   and applies `movement_speed` modifier `-0.34F` (`ADD_MULTIPLIED_BASE=1`), clearing when lava placed below.
/// - `isSensitiveToWater()` inflicts `1.0F` `drown` in water (even under `NoAI:1b`).
/// - Equip `saddle` (`!firstTick`) -> `entity.strider.saddle`, shear -> `item.saddle.unequip`; boost via
///   `warped_fungus_on_a_stick` (`DATA_BOOST_TIME(18) in 140..=980`, wear `1`, break at `99` -> `fishing_rod`).
/// EXPECT: exact suffocating modifier, water drown, saddle sounds, boost wear 1, and rod conversion.
/// DETECTS: missing suffocating speed penalty, water immunity bug, wrong boost range, or rod conversion failure.
async fn sc_strider_lava_shiver_water_and_boost(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;

    // 1x1 walled stone pen `[2..4, 2..4]` + 3x3 lava pen `[9..13, 1..5]`.
    fill_pen(
        b,
        &a,
        [2, 2],
        [4, 4],
        Some("minecraft:stone"),
        "minecraft:air",
        false,
    )
    .await;
    fill_pen(
        b,
        &a,
        [9, 1],
        [13, 5],
        Some("minecraft:lava"),
        "minecraft:air",
        false,
    )
    .await;

    let speed_attr = attribute_id("movement_speed");
    let (_, s_lava, _, _) = summon_wait_trim(b, &a, "strider", [11.5, 64.0, 3.0], "").await;
    steps(b, 15).await;
    assert!(
        a.st().entities.get(&s_lava).unwrap().pos[1] >= 63.4,
        "strider must stay afloat on lava"
    );
    assert_eq!(meta_float(&a, s_lava, IDX_HEALTH).unwrap_or(20.0), 20.0);
    assert_ne!(meta_bool(&a, s_lava, IDX_STRIDER_SUFFOCATING), Some(true));

    let m_sh = a.mark();
    let (_, s_cold, _, _) = summon_wait_trim(b, &a, "strider", [3.5, 64.0, 3.5], "").await;
    let ev_sh = await_event(
        b,
        &a,
        m_sh,
        10,
        "dry strider shivers + suffocating modifier",
        |ev| {
            any_meta(ev, s_cold, IDX_STRIDER_SUFFOCATING, |v| {
                *v == MetaValue::Bool(true)
            }) && ev.iter().any(|e| match &e.pkt {
                Cb::UpdateAttributes { id, values } if *id == s_cold => values.iter().any(|s| {
                    s.attribute == speed_attr
                        && s.modifiers.iter().any(|(n, amt, op)| {
                            n.ends_with("suffocating") && *op == 1 && (*amt + 0.34).abs() < 1e-3
                        })
                }),
                _ => false,
            })
        },
    )
    .await;
    let _ = ev_sh;

    let m_wm = a.mark();
    b.set_block([3, 63, 3], "lava", &[]).await;
    await_event(
        b,
        &a,
        m_wm,
        10,
        "lava warms strider & clears suffocating",
        |ev| {
            any_meta(ev, s_cold, IDX_STRIDER_SUFFOCATING, |v| {
                *v == MetaValue::Bool(false)
            })
        },
    )
    .await;

    // Water sensitivity.
    b.set_block([16, 64, 3], "water", &[]).await;
    let (_, s_wat, _, _) = summon_wait_trim(b, &a, "strider", [16.5, 64.0, 3.5], "{NoAI:1b}").await;
    let drown_ty = damage_type_id(&a, "minecraft:drown");
    let m_wat = a.mark();
    steps(b, 15).await;
    assert!(
        damage_events_for(&a.events_since(m_wat), s_wat)
            .iter()
            .any(|(_, st, _, _)| *st == drown_ty),
        "water-sensitive strider must take drown damage"
    );

    // Saddle equip/shear & warped_fungus_on_a_stick boost + break to fishing_rod.
    cmd(
        b,
        &a,
        "tp @s 20.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let (_, s_ride, _, _) =
        summon_wait_trim(b, &a, "strider", [20.5, 64.0, 2.5], "{NoAI:1b}").await;
    steps(b, 1).await;
    inventory(b, &a, OP, &[(0, "saddle", 1)]).await;
    let m_sad = a.mark();
    poke(b, &a, s_ride).await;
    let ev_sad = await_event(b, &a, m_sad, 5, "equip strider saddle", |ev| {
        has_equipment_slot(ev, s_ride, SLOT_SADDLE, Some("saddle"))
    })
    .await;
    assert_sound_range(
        &ev_sad,
        "entity.strider.saddle",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "strider saddle",
    );

    clear(b, &a, OP).await;
    let m_m1 = a.mark();
    poke(b, &a, s_ride).await;
    await_passengers(b, &a, m_m1, s_ride, &[a.entity()], 10, "mount strider").await;

    inventory(b, &a, OP, &[(0, "warped_fungus_on_a_stick", 1)]).await;
    let m_b1 = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    let ev_b1 = await_event(
        b,
        &a,
        m_b1,
        5,
        "strider boost from warped_fungus_on_a_stick",
        |ev| {
            any_meta(
                ev,
                s_ride,
                IDX_STRIDER_BOOST_TIME,
                |v| matches!(v, MetaValue::Int(t) if (140..=980).contains(t)),
            )
        },
    )
    .await;
    let _ = ev_b1;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(
        slot(&a, 36).damage(),
        Some(1),
        "fresh warped_fungus_on_a_stick wears by 1"
    );

    let m_b2 = a.mark();
    a.send(out::use_item(0, 2, 0.0, 0.0));
    steps(b, 2).await;
    assert!(!any_meta(
        &a.events_since(m_b2),
        s_ride,
        IDX_STRIDER_BOOST_TIME,
        |_| true
    ));
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(
        slot(&a, 36).damage(),
        Some(1),
        "repeat boost while active must not wear stick"
    );

    dismount(b, &a, s_ride).await;
    inventory(b, &a, OP, &[(0, "shears", 1)]).await;
    let item_ty = vanilla::entity_type("item");
    let m_sh = a.mark();
    poke(b, &a, s_ride).await;
    let ev_sh = await_event(b, &a, m_sh, 5, "shear strider saddle", |ev| {
        has_equipment_slot(ev, s_ride, SLOT_SADDLE, None)
            && added(ev, item_ty).iter().any(
                |(_, id, _, _)| matches!(item_data(ev, *id), Some((ref n, 1)) if n == "saddle"),
            )
    })
    .await;
    assert_sound_range(
        &ev_sh,
        "item.saddle.unequip",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "shear strider",
    );

    // Break at damage=99 -> fishing_rod on second fresh saddled strider.
    let (_, s_brk, _, _) = summon_wait_trim(
        b,
        &a,
        "strider",
        [22.5, 64.0, 2.5],
        "{NoAI:1b,equipment:{saddle:{id:\"minecraft:saddle\",count:1}}}",
    )
    .await;
    clear(b, &a, OP).await;
    let m_m2 = a.mark();
    poke(b, &a, s_brk).await;
    await_passengers(b, &a, m_m2, s_brk, &[a.entity()], 10, "mount strider 2").await;
    cmd(
        b,
        &a,
        "item replace entity @s container.0 with minecraft:warped_fungus_on_a_stick[minecraft:damage=99] 1",
        "commands.item.entity.replace.success.single.known_item",
    )
    .await;
    let m_brk = a.mark();
    a.send(out::use_item(0, 3, 0.0, 0.0));
    await_event(b, &a, m_brk, 5, "strider boost breaks 99-dmg stick", |ev| {
        any_meta(
            ev,
            s_brk,
            IDX_STRIDER_BOOST_TIME,
            |v| matches!(v, MetaValue::Int(t) if (140..=980).contains(t)),
        )
    })
    .await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).name(), "fishing_rod");
    assert!(slot(&a, 36).damage().unwrap_or(0) == 0);
    a.assert_healthy();
}

/// VANILLA (`Pig.java:102-125,185-260`, `FoodOnAStickItem.java:24-46`, `Items.java:1195-1197`, `Mob.java:628`):
/// - Adult Pig equips `saddle` (`!firstTick`) -> `entity.pig.saddle`, shears -> `item.saddle.unequip`; baby & mounted shear rejected.
/// - Riding saddled Pig with `carrot_on_a_stick`: `DATA_BOOST_TIME(18) in 140..=980`, wear `7`, repeat-boost suppressed,
///   `warped_fungus_on_a_stick` rejected, and `damage=18` breaks (`18+7=25`) to undamaged `fishing_rod`.
/// EXPECT: exact sounds, baby/mounted shear gates, wear 7, repeat gate, cross-item reject, and rod conversion.
/// DETECTS: wrong stick wear/vehicle check, missing `entity.pig.saddle`, or broken `fishing_rod` conversion.
async fn sc_pig_saddle_shear_and_carrot_boost(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;

    let (_, pig_ad, _, _) = summon_wait_trim(b, &a, "pig", [2.5, 64.0, 2.5], "{NoAI:1b}").await;
    let (_, pig_bb, _, _) =
        summon_wait_trim(b, &a, "pig", [4.5, 64.0, 2.5], "{NoAI:1b,Age:-24000}").await;
    steps(b, 1).await; // clear firstTick

    inventory(b, &a, OP, &[(0, "saddle", 1)]).await;
    let mb = a.mark();
    poke(b, &a, pig_bb).await;
    steps(b, 2).await;
    assert!(!has_equipment_slot(
        &a.events_since(mb),
        pig_bb,
        SLOT_SADDLE,
        Some("saddle")
    ));
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 1, "baby pig rejects saddle");

    let ms = a.mark();
    poke(b, &a, pig_ad).await;
    let ev_s = await_event(b, &a, ms, 5, "equip pig saddle", |ev| {
        has_equipment_slot(ev, pig_ad, SLOT_SADDLE, Some("saddle"))
    })
    .await;
    assert_sound_range(
        &ev_s,
        "entity.pig.saddle",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "pig saddle",
    );

    inventory(b, &a, OP, &[(0, "shears", 1)]).await;
    let item_ty = vanilla::entity_type("item");
    let m_sh = a.mark();
    poke(b, &a, pig_ad).await;
    let ev_sh = await_event(b, &a, m_sh, 5, "shear pig saddle", |ev| {
        has_equipment_slot(ev, pig_ad, SLOT_SADDLE, None)
            && added(ev, item_ty).iter().any(
                |(_, id, _, _)| matches!(item_data(ev, *id), Some((ref n, 1)) if n == "saddle"),
            )
    })
    .await;
    assert_sound_range(
        &ev_sh,
        "item.saddle.unequip",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "pig unequip",
    );

    // Re-saddle, mount, test mounted shear reject + boost wear 7 + repeat suppress + cross-item reject + break.
    inventory(b, &a, OP, &[(0, "saddle", 1)]).await;
    poke(b, &a, pig_ad).await;
    steps(b, 1).await;
    clear(b, &a, OP).await;
    let m_mnt = a.mark();
    poke(b, &a, pig_ad).await;
    await_passengers(b, &a, m_mnt, pig_ad, &[a.entity()], 10, "mount pig").await;

    inventory(b, &a, OP, &[(0, "shears", 1)]).await;
    let m_msh = a.mark();
    poke(b, &a, pig_ad).await;
    steps(b, 2).await;
    assert!(
        !has_equipment_slot(&a.events_since(m_msh), pig_ad, SLOT_SADDLE, None),
        "mounted pig rejects shear"
    );

    inventory(b, &a, OP, &[(0, "carrot_on_a_stick", 1)]).await;
    let m_b1 = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    await_event(b, &a, m_b1, 5, "pig boost wear 7", |ev| {
        any_meta(
            ev,
            pig_ad,
            IDX_PIG_BOOST_TIME,
            |v| matches!(v, MetaValue::Int(t) if (140..=980).contains(t)),
        )
    })
    .await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).damage(), Some(7));

    let m_b2 = a.mark();
    a.send(out::use_item(0, 2, 0.0, 0.0));
    steps(b, 2).await;
    assert!(!any_meta(
        &a.events_since(m_b2),
        pig_ad,
        IDX_PIG_BOOST_TIME,
        |_| true
    ));
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).damage(), Some(7));

    inventory(b, &a, OP, &[(0, "warped_fungus_on_a_stick", 1)]).await;
    let m_x = a.mark();
    a.send(out::use_item(0, 3, 0.0, 0.0));
    steps(b, 2).await;
    assert!(!any_meta(
        &a.events_since(m_x),
        pig_ad,
        IDX_PIG_BOOST_TIME,
        |_| true
    ));
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).damage().unwrap_or(0), 0);
    dismount(b, &a, pig_ad).await;

    let (_, pig2, _, _) = summon_wait_trim(
        b,
        &a,
        "pig",
        [6.5, 64.0, 2.5],
        "{NoAI:1b,equipment:{saddle:{id:\"minecraft:saddle\",count:1}}}",
    )
    .await;
    clear(b, &a, OP).await;
    let m_m2 = a.mark();
    poke(b, &a, pig2).await;
    await_passengers(b, &a, m_m2, pig2, &[a.entity()], 10, "mount pig 2").await;
    cmd(
        b,
        &a,
        "item replace entity @s container.0 with minecraft:carrot_on_a_stick[minecraft:damage=18] 1",
        "commands.item.entity.replace.success.single.known_item",
    )
    .await;
    let m_brk = a.mark();
    a.send(out::use_item(0, 4, 0.0, 0.0));
    await_event(
        b,
        &a,
        m_brk,
        5,
        "carrot_on_a_stick breaks 18+7 -> fishing_rod",
        |ev| {
            any_meta(
                ev,
                pig2,
                IDX_PIG_BOOST_TIME,
                |v| matches!(v, MetaValue::Int(t) if (140..=980).contains(t)),
            )
        },
    )
    .await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).name(), "fishing_rod");
    assert_eq!(slot(&a, 36).damage().unwrap_or(0), 0);
    a.assert_healthy();
}

dual! {
    goat_milk_fall_and_screaming_breed / goat_milk_fall_and_screaming_breed_stock => sc_goat_milk_fall_and_screaming_breed();
    goat_ram_and_horn_snap / goat_ram_and_horn_snap_stock => sc_goat_ram_and_horn_snap();
    strider_lava_shiver_water_and_boost / strider_lava_shiver_water_and_boost_stock => sc_strider_lava_shiver_water_and_boost();
    pig_saddle_shear_and_carrot_boost / pig_saddle_shear_and_carrot_boost_stock => sc_pig_saddle_shear_and_carrot_boost();
}
