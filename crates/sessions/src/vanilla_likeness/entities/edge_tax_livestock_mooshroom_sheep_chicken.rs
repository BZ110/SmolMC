//! Mooshroom, Sheep extras, and Chicken taxonomy witnesses:
//! - Mooshroom: bowl milking (`mushroom_stew`), Brown Mooshroom flower feeding -> `suspicious_stew`
//!   (`SuspiciousStewEffects`) & cleared reset, second-flower reject + 2x smoke, baby reject, shearing
//!   (`Cb::SoundEntity` PLAYERS, 5 mushroom items, Cow conversion, shears dmg, baby reject), and
//!   lightning `RED <-> BROWN` toggle + UUID dedup without lightning damage/fire.
//! - Sheep extras: deterministic 2-dye breeding mixes (`RED+YELLOW->ORANGE`, `RED+WHITE->PINK`,
//!   `BLUE+RED->PURPLE`), non-mix parent fallback (`RED+GREEN->{14,13}`), and plains `finalizeSpawn`
//!   color set (`{0,6,7,8,12,15}`).
//! - Chicken: 26.3 variant eggs (`egg`, `brown_egg`, `blue_egg`), `IsChickenJockey` & baby egg
//!   suppression + jockey 10 XP drop, and fall-damage immunity + `vy *= 0.6` slow-fall vs cow.
//!
//! VANILLA (`unz/net/minecraft/`):
//! - `world/entity/animal/cow/MushroomCow.java:65-309`
//! - `world/entity/animal/sheep/Sheep.java:269-308`, `SheepColorSpawnRules.java:12-61`, `DyeColor.java:121-164`
//! - `world/entity/animal/chicken/Chicken.java:56-281`, `data/minecraft/loot_table/gameplay/chicken_lay.json`

use super::edge_tax_livestock_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA (`MushroomCow.java:83-195`):
/// - Survival `bowl` on adult -> replaces with `mushroom_stew` (or `suspicious_stew` with
///   `DataComponents.SUSPICIOUS_STEW_EFFECTS`, then clears `stewEffects`!) + `NEUTRAL` vol `1.0`.
/// - Flower (`SuspiciousEffectHolder`) on adult Brown only -> consumes 1, `4x effect` particles,
///   `entity.mooshroom.eat` (`NEUTRAL`, vol `2.0`). Repeating when full consumes 0 and emits `2x smoke`.
/// - Shears on adult -> `Cb::SoundEntity(PLAYERS, 1.0, 1.0)`, `cow` swap, `5` mushroom items, shears dmg +1.
/// - Lightning -> toggles `DATA_TYPE(18)` `0 <-> 1` once per bolt UUID, `entity.mooshroom.convert`
///   (`NEUTRAL`, 2.0, 1.0), 0 lightning damage, 0 fire.
/// EXPECT: exact stew components, sound sources/volumes, 5 mushroom drops, and lightning dedup/no-burn.
/// DETECTS: stew effect leak across milks, missing flower repeat gate, missing shear loot/cow, or lightning burn.
async fn sc_mooshroom_stew_flower_shear_and_lightning(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;
    fill_pen(
        b,
        &a,
        [1, 1],
        [7, 5],
        Some("minecraft:stone"),
        "minecraft:air",
        false,
    )
    .await;

    let (_, red_m, _, _) = summon_wait_trim(
        b,
        &a,
        "mooshroom",
        [2.5, 64.0, 2.5],
        "{NoAI:1b,Type:\"red\"}",
    )
    .await;
    let (_, brown_m, _, _) = summon_wait_trim(
        b,
        &a,
        "mooshroom",
        [3.5, 64.0, 2.5],
        "{NoAI:1b,Type:\"brown\"}",
    )
    .await;
    let (_, baby_br, _, _) = summon_wait_trim(
        b,
        &a,
        "mooshroom",
        [4.5, 64.0, 2.5],
        "{NoAI:1b,Type:\"brown\",Age:-24000}",
    )
    .await;
    assert_eq!(meta_int(&a, brown_m, IDX_MOOSHROOM_TYPE), Some(1));

    // Part 1: Bowl on adult red -> mushroom_stew + entity.mooshroom.milk.
    inventory(b, &a, OP, &[(0, "bowl", 1)]).await;
    let m1 = a.mark();
    poke(b, &a, red_m).await;
    steps(b, 2).await;
    let ev1 = a.events_since(m1);
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).name(), "mushroom_stew");
    assert_sound_range(
        &ev1,
        "entity.mooshroom.milk",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "red milk",
    );

    // Red rejects poppy; Brown accepts 1 poppy (4 effect + mooshroom.eat), rejects 2nd poppy (2 smoke).
    inventory(b, &a, OP, &[(0, "poppy", 2)]).await;
    let m_rp = a.mark();
    poke(b, &a, red_m).await;
    steps(b, 2).await;
    let ev_rp = a.events_since(m_rp);
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 2, "red mooshroom must reject flower");
    assert_eq!(count_particles(&ev_rp, "effect"), 0);
    assert!(sounds_named(&ev_rp, "entity.mooshroom.eat").is_empty());

    let m_bp1 = a.mark();
    poke(b, &a, brown_m).await;
    steps(b, 2).await;
    let ev_bp1 = a.events_since(m_bp1);
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 1, "brown mooshroom consumes 1 poppy");
    assert!(
        ev_bp1.iter().any(|e| matches!(
            &e.pkt,
            Cb::Particles {
                particle,
                count: 4,
                ..
            } if particle.name() == "effect"
        )),
        "expected Cb::Particles(effect, count=4):\n{}",
        fmt_events(&ev_bp1)
    );
    assert_sound_range(
        &ev_bp1,
        "entity.mooshroom.eat",
        SRC_NEUTRAL,
        2.0,
        (0.99, 1.01),
        "brown eat",
    );

    let m_bp2 = a.mark();
    poke(b, &a, brown_m).await;
    steps(b, 2).await;
    let ev_bp2 = a.events_since(m_bp2);
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "2nd flower on fed brown must not consume"
    );
    assert!(
        ev_bp2.iter().any(|e| matches!(
            &e.pkt,
            Cb::Particles {
                particle,
                count: 2,
                ..
            } if particle.name() == "smoke"
        )),
        "expected Cb::Particles(smoke, count=2):\n{}",
        fmt_events(&ev_bp2)
    );
    assert!(sounds_named(&ev_bp2, "entity.mooshroom.eat").is_empty());

    // Bowl on fed brown -> suspicious_stew (night_vision, 100), clears stewEffects on 2nd bowl!
    let nv_id = mob_effect_id("night_vision");
    inventory(b, &a, OP, &[(0, "bowl", 1)]).await;
    let m_bs1 = a.mark();
    poke(b, &a, brown_m).await;
    steps(b, 2).await;
    let ev_bs1 = a.events_since(m_bs1);
    super::edge_interact_support::refresh_hand(b, &a).await;
    let st_sus = slot(&a, 36).clone();
    assert_eq!(st_sus.name(), "suspicious_stew");
    assert_eq!(stack_suspicious_effects(&st_sus), Some(vec![(nv_id, 100)]));
    assert_sound_range(
        &ev_bs1,
        "entity.mooshroom.suspicious_milk",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "brown suspicious milk",
    );

    inventory(b, &a, OP, &[(0, "bowl", 1)]).await;
    let m_bs2 = a.mark();
    poke(b, &a, brown_m).await;
    steps(b, 2).await;
    let ev_bs2 = a.events_since(m_bs2);
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).name(), "mushroom_stew");
    assert_sound_range(
        &ev_bs2,
        "entity.mooshroom.milk",
        SRC_NEUTRAL,
        1.0,
        (0.99, 1.01),
        "cleared brown milk",
    );

    // Baby brown rejects both bowl and poppy.
    inventory(b, &a, OP, &[(0, "bowl", 1)]).await;
    let m_bb1 = a.mark();
    poke(b, &a, baby_br).await;
    steps(b, 2).await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).name(), "bowl");
    assert!(sounds_named(&a.events_since(m_bb1), "entity.mooshroom.milk").is_empty());

    inventory(b, &a, OP, &[(0, "poppy", 1)]).await;
    let m_bb2 = a.mark();
    poke(b, &a, baby_br).await;
    steps(b, 2).await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 1);
    assert!(sounds_named(&a.events_since(m_bb2), "entity.mooshroom.eat").is_empty());

    // Part 2: Shearing drops 5 red/brown mushrooms + SoundEntity(PLAYERS) + cow conversion + baby reject.
    let (_, baby_r, _, _) =
        summon_wait_trim(b, &a, "mooshroom", [5.5, 64.0, 2.5], "{NoAI:1b,Age:-24000}").await;
    let cow_ty = vanilla::entity_type("cow");
    let item_ty = vanilla::entity_type("item");
    inventory(b, &a, OP, &[(0, "shears", 1)]).await;

    let m_shr = a.mark();
    poke(b, &a, red_m).await;
    let ev_shr = await_event(b, &a, m_shr, 10, "shear red mooshroom", |ev| {
        !added(ev, cow_ty).is_empty() && removed_at(ev, red_m).is_some()
    })
    .await;
    assert_sound_entity_range(
        &ev_shr,
        red_m,
        "entity.mooshroom.shear",
        SRC_PLAYERS,
        1.0,
        (0.99, 1.01),
        "shear red",
    );
    let red_drops: i32 = added(&ev_shr, item_ty)
        .iter()
        .filter_map(|(_, id, _, _)| item_data(&ev_shr, *id))
        .filter(|(n, _)| n == "red_mushroom")
        .map(|(_, c)| c)
        .sum();
    assert_eq!(
        red_drops, 5,
        "shearing red mooshroom must drop 5 red_mushroom"
    );
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).damage(), Some(1));

    let m_shb = a.mark();
    poke(b, &a, brown_m).await;
    let ev_shb = await_event(b, &a, m_shb, 10, "shear brown mooshroom", |ev| {
        !added(ev, cow_ty).is_empty() && removed_at(ev, brown_m).is_some()
    })
    .await;
    assert_sound_entity_range(
        &ev_shb,
        brown_m,
        "entity.mooshroom.shear",
        SRC_PLAYERS,
        1.0,
        (0.99, 1.01),
        "shear brown",
    );
    let br_drops: i32 = added(&ev_shb, item_ty)
        .iter()
        .filter_map(|(_, id, _, _)| item_data(&ev_shb, *id))
        .filter(|(n, _)| n == "brown_mushroom")
        .map(|(_, c)| c)
        .sum();
    assert_eq!(
        br_drops, 5,
        "shearing brown mooshroom must drop 5 brown_mushroom"
    );
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).damage(), Some(2));

    let m_shbaby = a.mark();
    poke(b, &a, baby_r).await;
    steps(b, 2).await;
    assert!(
        added(&a.events_since(m_shbaby), cow_ty).is_empty(),
        "baby mooshroom rejects shears"
    );
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).damage(), Some(2));

    // Part 3: Lightning toggles RED <-> BROWN once per bolt UUID with 0 dmg & 0 fire.
    // (Bolt at y=65 keeps `spawnFire(0)` off dry air above [9,63,3] while
    // `LightningBolt`'s y-3..y+9 AABB still strikes `lt_m` at y=64 cleanly.)
    let (_, lt_m, _, _) = summon_wait_trim(
        b,
        &a,
        "mooshroom",
        [9.5, 64.0, 3.5],
        "{NoAI:1b,Type:\"red\"}",
    )
    .await;
    let m_lt1 = a.mark();
    let (_, bolt1, _, _) = summon_wait_trim(b, &a, "lightning_bolt", [9.5, 65.0, 3.5], "").await;
    let ev_lt1 = await_event(b, &a, m_lt1, 60, "bolt1 converts and discards", |ev| {
        removed_at(ev, bolt1).is_some()
    })
    .await;
    assert!(any_meta(&ev_lt1, lt_m, IDX_MOOSHROOM_TYPE, |v| *v
        == MetaValue::Int(1)));
    assert_eq!(
        sounds_named(&ev_lt1, "entity.mooshroom.convert").len(),
        1,
        "one convert per lightning UUID"
    );
    assert_sound_range(
        &ev_lt1,
        "entity.mooshroom.convert",
        SRC_NEUTRAL,
        2.0,
        (0.99, 1.01),
        "convert 1",
    );
    assert!(
        damage_events_for(&ev_lt1, lt_m).is_empty(),
        "mooshroom lightning conversion must deal 0 dmg"
    );
    assert_eq!(meta_byte(&a, lt_m, IDX_SHARED_FLAGS).unwrap_or(0) & 0x01, 0);

    let m_lt2 = a.mark();
    let (_, bolt2, _, _) = summon_wait_trim(b, &a, "lightning_bolt", [9.5, 65.0, 3.5], "").await;
    let ev_lt2 = await_event(b, &a, m_lt2, 60, "bolt2 converts and discards", |ev| {
        removed_at(ev, bolt2).is_some()
    })
    .await;
    assert!(any_meta(&ev_lt2, lt_m, IDX_MOOSHROOM_TYPE, |v| *v
        == MetaValue::Int(0)));
    assert_eq!(sounds_named(&ev_lt2, "entity.mooshroom.convert").len(), 1);
    a.assert_healthy();
}

/// VANILLA (`Sheep.java:269-308`, `DyeColor.java:121-164`, `SheepColorSpawnRules.java:12-61`):
/// - Breeding mixes via 2x1 crafting recipe lookup (`RED+YELLOW->ORANGE`, `RED+WHITE->PINK`,
///   `BLUE+RED->PURPLE`), or random parent on non-mix (`RED+GREEN->{14,13}`).
/// - Temperate `finalizeSpawn` allows ONLY `{0=WHITE, 6=PINK, 7=GRAY, 8=LIGHT_GRAY, 12=BROWN, 15=BLACK}`.
/// EXPECT: exact mixed baby wool bytes, parent-only fallback, and all 20 bare summons inside temperate set.
/// DETECTS: broken dye-mix recipe lookup, sheared baby bit, or wrong natural spawn color table.
async fn sc_sheep_breed_mix_and_spawn_colors(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;

    let sheep_ty = vanilla::entity_type("sheep");
    let cases = [
        (1, 14, 4, &[1u8][..]),        // RED + YELLOW -> ORANGE
        (7, 14, 0, &[6u8][..]),        // RED + WHITE -> PINK
        (13, 11, 14, &[10u8][..]),     // BLUE + RED -> PURPLE
        (19, 14, 13, &[14u8, 13][..]), // RED + GREEN -> parent only
    ];
    for &(px, c1, c2, allowed) in &cases {
        fill_pen(
            b,
            &a,
            [px, 1],
            [px + 4, 5],
            Some("minecraft:stone"),
            "minecraft:air",
            false,
        )
        .await;
        cmd(
            b,
            &a,
            &format!("tp @s {}.5 64.0 0.5", px + 2),
            "commands.teleport.success.location.single",
        )
        .await;
        let (_, s1, _, _) = summon_wait_trim(
            b,
            &a,
            "sheep",
            [px as f64 + 1.8, 64.0, 2.5],
            &format!("{{Color:{c1}b}}"),
        )
        .await;
        let (_, s2, _, _) = summon_wait_trim(
            b,
            &a,
            "sheep",
            [px as f64 + 2.6, 64.0, 2.5],
            &format!("{{Color:{c2}b}}"),
        )
        .await;
        inventory(b, &a, OP, &[(0, "wheat", 2)]).await;
        let m_br = a.mark();
        poke(b, &a, s1).await;
        poke(b, &a, s2).await;
        let ev_br = await_event(b, &a, m_br, 100, "sheep breed offspring", |ev| {
            added(ev, sheep_ty)
                .iter()
                .any(|(_, id, _, _)| meta_bool(&a, *id, IDX_BABY) == Some(true))
        })
        .await;
        let baby = added(&ev_br, sheep_ty)[0].1;
        let wool = meta_byte(&a, baby, IDX_SHEEP_WOOL).unwrap_or(0) as u8;
        assert_eq!(wool & 0x10, 0, "newborn sheep must be unsheared");
        assert!(
            allowed.contains(&(wool & 0x0F)),
            "parents ({c1},{c2}) produced wool {wool}, expected one of {allowed:?}"
        );
    }

    // Natural finalizeSpawn colors (20 bare summons WITHOUT NBT).
    let mut seen = Vec::new();
    for i in 0..20 {
        let (_, id, _, _) =
            summon_wait_trim(b, &a, "sheep", [2.5 + i as f64, 64.0, 10.5], "").await;
        let col = (meta_byte(&a, id, IDX_SHEEP_WOOL).unwrap_or(0) as u8) & 0x0F;
        assert!(
            [0, 6, 7, 8, 12, 15].contains(&col),
            "temperate natural sheep color {col} outside allowed set {{0,6,7,8,12,15}}"
        );
        seen.push(col);
    }
    assert!(
        seen.contains(&0),
        "expected >=1 WHITE(0) among 20 plains sheep: {seen:?}"
    );
    a.assert_healthy();
}

/// VANILLA (`Chicken.java:56-281`, `loot_table/gameplay/chicken_lay.json`, `#fall_damage_immune`):
/// - `variant`: `temperate`->`egg`, `warm`->`brown_egg`, `cold`->`blue_egg` + `entity.chicken.egg`.
/// - `IsChickenJockey:1b` & baby suppress egg laying; killing jockey drops `10` XP vs `1..=3` normal.
/// - `#fall_damage_immune` + `aiStep` `vy *= 0.6`: slow-fall survives `+15.0` drop unharmed vs cow death.
/// EXPECT: exact 3 egg item IDs, jockey/baby egg silence, 10 XP orb reward, and slow-fall altitude/0 dmg.
/// DETECTS: legacy egg loot without 26.3 variants, jockey egg leak/wrong XP, or missing slow-fall/immunity.
async fn sc_chicken_variant_eggs_jockey_and_slowfall(b: &Backend) {
    let a = rig(b, OP, [4.5, 64.0, 0.5]).await;
    setup_livestock_world(b, &a).await;

    // Part 1: 26.3 variant eggs.
    let item_ty = vanilla::entity_type("item");
    let m_eggs = a.mark();
    summon_wait_trim(
        b,
        &a,
        "chicken",
        [2.5, 64.0, 2.5],
        "{NoAI:1b,EggLayTime:2,variant:\"minecraft:temperate\"}",
    )
    .await;
    summon_wait_trim(
        b,
        &a,
        "chicken",
        [4.5, 64.0, 2.5],
        "{NoAI:1b,EggLayTime:2,variant:\"minecraft:warm\"}",
    )
    .await;
    summon_wait_trim(
        b,
        &a,
        "chicken",
        [6.5, 64.0, 2.5],
        "{NoAI:1b,EggLayTime:2,variant:\"minecraft:cold\"}",
    )
    .await;
    let ev_eggs = await_event(b, &a, m_eggs, 8, "3 variant chickens lay eggs", |ev| {
        added(ev, item_ty).len() >= 3
    })
    .await;
    let names: Vec<String> = added(&ev_eggs, item_ty)
        .iter()
        .filter_map(|(_, id, _, _)| item_data(&ev_eggs, *id).map(|(n, _)| n))
        .collect();
    for want in ["egg", "brown_egg", "blue_egg"] {
        assert!(
            names.iter().any(|n| n == want),
            "missing `{want}` in {names:?}"
        );
    }
    assert_sound_range(
        &ev_eggs,
        "entity.chicken.egg",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "variant chicken egg",
    );

    // Part 2: Jockey & baby egg suppression + jockey 10 XP reward.
    cmd(
        b,
        &a,
        "tp @s 4.5 64.0 8.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let (_, jock, _, _) = summon_wait_trim(
        b,
        &a,
        "chicken",
        [3.5, 64.0, 10.5],
        "{NoAI:1b,EggLayTime:2,IsChickenJockey:1b}",
    )
    .await;
    summon_wait_trim(
        b,
        &a,
        "chicken",
        [4.5, 64.0, 10.5],
        "{NoAI:1b,EggLayTime:2,Age:-24000}",
    )
    .await;
    summon_wait_trim(
        b,
        &a,
        "chicken",
        [5.5, 64.0, 10.5],
        "{NoAI:1b,EggLayTime:2}",
    )
    .await;
    let m_sup = a.mark();
    steps(b, 8).await;
    let ev_sup = a.events_since(m_sup);
    assert_eq!(
        added(&ev_sup, item_ty).len(),
        1,
        "only control adult must lay egg"
    );
    assert_eq!(sounds_named(&ev_sup, "entity.chicken.egg").len(), 1);

    inventory(b, &a, OP, &[(0, "diamond_sword", 1)]).await;
    let orb_ty = vanilla::entity_type("experience_orb");
    let m_jk = a.mark();
    a.send(crate::vanilla_likeness::harness::packets::out::attack(jock));
    let ev_jk = await_event(b, &a, m_jk, 30, "jockey death drops 10 XP orb", |ev| {
        has_event(ev, jock, 3) && !added(ev, orb_ty).is_empty()
    })
    .await;
    let jock_xp: i32 = added(&ev_jk, orb_ty)
        .iter()
        .filter_map(|(_, id, _, _)| orb_value(&ev_jk, *id))
        .sum();
    assert_eq!(
        jock_xp,
        10,
        "IsChickenJockey must yield 10 XP:\n{}",
        fmt_events(&ev_jk)
    );

    let (_, ctl2, _, _) = summon_wait_trim(b, &a, "chicken", [6.5, 64.0, 10.5], "{NoAI:1b}").await;
    let m_ck = a.mark();
    a.send(crate::vanilla_likeness::harness::packets::out::attack(ctl2));
    let ev_ck = await_event(b, &a, m_ck, 30, "normal chicken drops 1..=3 XP", |ev| {
        has_event(ev, ctl2, 3) && !added(ev, orb_ty).is_empty()
    })
    .await;
    let norm_xp: i32 = added(&ev_ck, orb_ty)
        .iter()
        .filter_map(|(_, id, _, _)| orb_value(&ev_ck, *id))
        .sum();
    assert!(
        (1..=3).contains(&norm_xp),
        "normal chicken XP {norm_xp} not in 1..=3"
    );

    // Part 3: Fall-damage immunity + slow-fall from y=79 (AI ON so LivingEntity.aiStep runs gravity travel).
    cmd(
        b,
        &a,
        "tp @s 13.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let (_, chick_f, _, _) = summon_wait_trim(b, &a, "chicken", [12.5, 79.0, 3.5], "").await;
    let (_, cow_f, _, _) = summon_wait_trim(b, &a, "cow", [14.5, 79.0, 3.5], "").await;
    let m_f1 = a.mark();
    steps(b, 25).await;
    let ev_f1 = a.events_since(m_f1);
    assert!(
        has_event(&ev_f1, cow_f, 3),
        "control cow dropped 15 blocks must die"
    );
    assert!(damage_events_for(&ev_f1, chick_f).is_empty());
    let mid_y = a.st().entities.get(&chick_f).expect("tracked chicken").pos[1];
    assert!(
        mid_y > 68.0,
        "slow-falling chicken must still be airborne at tick 25, y={mid_y}"
    );

    let m_f2 = a.mark();
    steps(b, 125).await;
    let ev_f2 = a.events_since(m_f2);
    let end_y = a.st().entities.get(&chick_f).expect("tracked chicken").pos[1];
    assert!(
        end_y < 65.0,
        "chicken must reach ground after slow-fall, y={end_y}"
    );
    assert!(damage_events_for(&ev_f2, chick_f).is_empty());
    assert_eq!(meta_float(&a, chick_f, IDX_HEALTH).unwrap_or(4.0), 4.0);
    a.assert_healthy();
}

dual! {
    mooshroom_stew_flower_shear_lightning / mooshroom_stew_flower_shear_lightning_stock => sc_mooshroom_stew_flower_shear_and_lightning();
    sheep_breed_mix_and_spawn_colors / sheep_breed_mix_and_spawn_colors_stock => sc_sheep_breed_mix_and_spawn_colors();
    chicken_variant_eggs_jockey_and_slowfall / chicken_variant_eggs_jockey_and_slowfall_stock => sc_chicken_variant_eggs_jockey_and_slowfall();
}
