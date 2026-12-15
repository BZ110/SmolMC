//! Turtle taxonomy witnesses: breeding (`HAS_EGG` without baby, second-love reject),
//! sand egg-laying lifecycle (`LAYING_EGG`, 2001 sand particles, `entity.turtle.lay_egg`,
//! `turtle_egg` + 2012), baby->adult scute drop, lightning instant kill (`bowl` drop),
//! and `canBeLeashed=false`.
//!
//! VANILLA (`unz/net/minecraft/`):
//! - `world/entity/animal/turtle/Turtle.java:71-72,114-142,212-296,378-471`
//! - `world/level/block/TurtleEggBlock.java:131-136`
//! - `data/minecraft/loot_table/gameplay/turtle_grow.json`, `loot_table/entities/turtle.json`

use super::edge_tax_aquatic_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// VANILLA (`Turtle.java:212-214,378-417`):
/// - `canFallInLove()` returns `!this.hasEgg()` (`Turtle.java:212-214`); feeding a `has_egg`
///   turtle seagrass emits no EntityEvent 18 and preserves hand count.
/// - `TurtleBreedGoal`: sets one parent `HAS_EGG = true` (idx 18), spawns 1 XP orb `[1,7]`,
///   sets both adults' age to 6000, emits NO baby turtle, and emits NO EntityEvent 18 in `breed()`.
/// EXPECT: both parents enter love on seagrass; one flips `HAS_EGG` (idx 18) `true`, XP orb
///   spawns, 0 baby turtles spawn; subsequent seagrass feed on the `has_egg` turtle fails while
///   a 3rd adult turtle accepts seagrass as positive control.
/// DETECTS: turtle spawning babies directly instead of `HAS_EGG`, or allowing double-love when `hasEgg`.
async fn sc_turtle_breed_has_egg_and_rejects_second_love(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    fill_pen(b, &a, [1, 1], [5, 5], None, "minecraft:air", false).await;

    // Summon two AI-ON adult turtles close together + third control adult outside in [8.5, 64.0, 3.5].
    let (_, t1, _, _) = summon_wait_trim(b, &a, "turtle", [2.5, 64.0, 3.0], "").await;
    let (_, t2, _, _) = summon_wait_trim(b, &a, "turtle", [3.5, 64.0, 3.0], "").await;
    let (_, t3, _, _) = summon_wait_trim(b, &a, "turtle", [7.5, 64.0, 1.5], "{NoAI:1b}").await;
    inventory(b, &a, OP, &[(0, "seagrass", 8)]).await;

    let m_love = a.mark();
    poke(b, &a, t1).await;
    poke(b, &a, t2).await;
    await_event(
        b,
        &a,
        m_love,
        10,
        "both turtles enter love on seagrass",
        |ev| has_event(ev, t1, EVT_IN_LOVE) && has_event(ev, t2, EVT_IN_LOVE),
    )
    .await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 6, "2 seagrass consumed for breeding");

    // Wait up to 80 ticks for TurtleBreedGoal to set HAS_EGG=true on one turtle and spawn XP orb.
    let xp_ty = vanilla::entity_type("experience_orb");
    let turtle_ty = vanilla::entity_type("turtle");
    let ev_b = await_event(
        b,
        &a,
        m_love,
        80,
        "TurtleBreedGoal sets HAS_EGG + spawns XP",
        |ev| {
            (matches!(
                paired_meta(ev, t1, IDX_TURTLE_HAS_EGG),
                Some(MetaValue::Bool(true))
            ) || matches!(
                paired_meta(ev, t2, IDX_TURTLE_HAS_EGG),
                Some(MetaValue::Bool(true))
            )) && !added(ev, xp_ty).is_empty()
        },
    )
    .await;
    let babies_spawned = added(&ev_b, turtle_ty).len();
    assert_eq!(
        babies_spawned, 0,
        "TurtleBreedGoal must not spawn a baby turtle"
    );
    let egg_holder = if meta_bool(&a, t1, IDX_TURTLE_HAS_EGG) == Some(true) {
        t1
    } else {
        t2
    };
    let xp_id = added(&ev_b, xp_ty)[0].1;
    let xp_val = orb_value(&ev_b, xp_id).expect("breeding XP orb value");
    assert!(
        (1..=7).contains(&xp_val),
        "turtle breed XP in 1..=7, got {xp_val}"
    );

    // Teleport t3 into reach (still at [7.5, 64.0, 1.5]) and move player near both or feed egg_holder first.
    let m_rej = a.mark();
    poke(b, &a, egg_holder).await;
    steps(b, 3).await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert!(
        !has_event(&a.events_since(m_rej), egg_holder, EVT_IN_LOVE) && slot(&a, 36).count == 6,
        "has_egg=true turtle must reject seagrass love:\n{}",
        fmt_events(&a.events_since(m_rej))
    );

    // Positive control: feed 3rd adult turtle seagrass at [7.5, 64.0, 1.5].
    cmd(
        b,
        &a,
        "tp @s 7.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let m_pos = a.mark();
    poke(b, &a, t3).await;
    await_event(
        b,
        &a,
        m_pos,
        10,
        "control adult turtle accepts seagrass",
        |ev| has_event(ev, t3, EVT_IN_LOVE),
    )
    .await;
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 5);
    a.assert_healthy();
}

/// VANILLA (`Turtle.java:135,247-258,419-471`, `TurtleEggBlock.java:131-136`):
/// - Summoned with `{has_egg:1b,home_pos:[3,64,3]}` sets `home_pos` at the turtle's pen block
///   (`SummonCommand` calls `readAdditionalSaveData` before `snapTo`, so omitted `home_pos` stays `[0,0,0]`).
/// - `TurtleLayEggGoal` finds `#minecraft:sand`, sets `LAYING_EGG` (idx 19) `true`, emits
///   `LevelEvent(2001, data=sand_state)` every 5 ticks during digging (`Turtle.java:247-258`),
///   then at `layEggCounter > 200` emits `entity.turtle.lay_egg` (`BLOCKS=4`, vol `0.3`,
///   pitch `[0.9, 1.1)`), places `turtle_egg` block (`TurtleEggBlock` emits `LevelEvent(2012, data=15)`),
///   and clears both `HAS_EGG` (18) and `LAYING_EGG` (19) to `false`.
/// EXPECT: within 80 ticks `LAYING_EGG` becomes `true`, then within 220 ticks >=20 `2001` dig
///   events occur, followed by `entity.turtle.lay_egg`, `LevelEvent(2012, data=15)`, `turtle_egg`
///   placement, and `idx 18 = false, 19 = false`.
/// DETECTS: broken `home_pos` default on NBT summon, wrong dig duration, missing 2001/2012 events,
///   or sound source/volume/pitch mismatch on egg laying.
async fn sc_turtle_lay_egg_on_sand_and_dig_lifecycle(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    fill_pen(
        b,
        &a,
        [1, 1],
        [5, 5],
        Some("minecraft:sand"),
        "minecraft:air",
        false,
    )
    .await;

    let (_, t, _, _) = summon_wait_trim(
        b,
        &a,
        "turtle",
        [3.5, 64.0, 3.5],
        "{has_egg:1b,home_pos:[3,64,3]}",
    )
    .await;

    let m_start = a.mark();
    await_event(
        b,
        &a,
        m_start,
        80,
        "TurtleLayEggGoal sets LAYING_EGG=true",
        |ev| {
            matches!(
                paired_meta(ev, t, IDX_TURTLE_LAYING_EGG),
                Some(MetaValue::Bool(true))
            )
        },
    )
    .await;

    let m_lay = a.mark();
    let ev_lay = await_event(
        b,
        &a,
        m_lay,
        230,
        "turtle completes 200-tick egg lay",
        |ev| {
            !sounds_named(ev, "entity.turtle.lay_egg").is_empty()
                && !level_events(ev, 2012).is_empty()
                && matches!(
                    paired_meta(ev, t, IDX_TURTLE_HAS_EGG),
                    Some(MetaValue::Bool(false))
                )
                && matches!(
                    paired_meta(ev, t, IDX_TURTLE_LAYING_EGG),
                    Some(MetaValue::Bool(false))
                )
        },
    )
    .await;

    let digs = level_events(&ev_lay, 2001);
    assert!(
        digs.len() >= 35,
        "expected ~40 LevelEvent(2001) sand dig emissions every 5 ticks during 200t dig, got {}",
        digs.len()
    );
    let sand_state = vanilla::default_state("sand") as i32;
    let has_sand_2001 = ev_lay
        .iter()
        .any(|e| matches!(e.pkt, Cb::LevelEvent { kind: 2001, data, .. } if data == sand_state));
    assert!(
        has_sand_2001,
        "LevelEvent 2001 must carry sand block state {sand_state}"
    );

    let has_2012_15 = ev_lay.iter().any(|e| {
        matches!(
            e.pkt,
            Cb::LevelEvent {
                kind: 2012,
                data: 15,
                ..
            }
        )
    });
    assert!(
        has_2012_15,
        "TurtleEggBlock.onPlace on sand must emit LevelEvent(2012, 15)"
    );

    assert_sound_range(
        &ev_lay,
        "entity.turtle.lay_egg",
        SRC_BLOCKS,
        0.3,
        (0.89, 1.11),
        "turtle lay egg sound",
    );

    let egg_pos = level_events(&ev_lay, 2012)[0].1;
    let placed_state = a.st().block(egg_pos).expect("placed turtle_egg block");
    let desc = vanilla::describe_state(placed_state);
    assert!(
        desc.starts_with("turtle_egg[") && desc.contains("hatch=0"),
        "expected turtle_egg[eggs=1..=4,hatch=0], got `{desc}` at {egg_pos:?}"
    );
    a.assert_healthy();
}

/// VANILLA:
/// - `Turtle.ageBoundaryReached` (`Turtle.java:261-275`): growing from baby to adult drops 1x
///   `minecraft:turtle_scute` (`gameplay/turtle_grow.json`, runs even with `NoAI:1b`).
/// - `Turtle.thunderHit` (`Turtle.java:294-296`): instant kill (`Float.MAX_VALUE`), `entities/turtle.json`
///   drops `minecraft:bowl` on `#minecraft:is_lightning`.
/// - `Turtle.canBeLeashed()` (`Turtle.java:289-291`) returns `false` (contrast with `Squid` `true`).
/// EXPECT: baby `{NoAI:1b,Age:-2}` flips `DATA_BABY_ID=false` and drops 1 `turtle_scute`; adult
///   turtle struck by `lightning_bolt` dies instantly with `bowl` drop; adult turtle rejects `lead`
///   while adjacent `squid` accepts `lead`.
/// DETECTS: missing growth scute drop, lightning failing to bypass 30 HP / drop bowl, or wrong leash override.
async fn sc_turtle_scute_lightning_bowl_and_no_leash(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;

    let item_ty = vanilla::entity_type("item");
    let (_, baby, _, _) =
        summon_wait_trim(b, &a, "turtle", [3.5, 64.0, 2.5], "{NoAI:1b,Age:-2}").await;
    let m_grow = a.mark();
    let ev_grow = await_event(b, &a, m_grow, 10, "baby turtle matures & drops scute", |ev| {
        matches!(paired_meta(ev, baby, IDX_BABY), Some(MetaValue::Bool(false)))
            && added(ev, item_ty)
                .iter()
                .any(|(_, id, _, _)| matches!(item_data(ev, *id), Some((ref n, 1)) if n == "turtle_scute"))
    })
    .await;
    assert_eq!(
        added(&ev_grow, item_ty).len(),
        1,
        "exact 1 turtle_scute drop on grow-up"
    );

    // Adult turtle + lightning_bolt -> instant death & bowl drop.
    let (_, adult, _, _) = summon_wait_trim(b, &a, "turtle", [7.5, 64.0, 3.5], "{NoAI:1b}").await;
    let m_lt = a.mark();
    summon_wait_trim(b, &a, "lightning_bolt", [7.5, 64.0, 3.5], "").await;
    let ev_lt = await_event(
        b,
        &a,
        m_lt,
        10,
        "lightning kills turtle & drops bowl",
        |ev| {
            has_event(ev, adult, 3 /* DEATH */)
                && added(ev, item_ty).iter().any(
                    |(_, id, _, _)| matches!(item_data(ev, *id), Some((ref n, _)) if n == "bowl"),
                )
        },
    )
    .await;
    assert_sound_range(
        &ev_lt,
        "entity.turtle.death",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "adult turtle lightning death",
    );

    // No leash on turtle (negative) vs squid (positive control).
    let (_, no_leash_t, _, _) =
        summon_wait_trim(b, &a, "turtle", [2.5, 64.0, 2.5], "{NoAI:1b}").await;
    let (_, squid_ctl, _, _) =
        summon_wait_trim(b, &a, "squid", [4.5, 64.0, 2.5], "{NoAI:1b}").await;
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;

    let m_t = a.mark();
    poke(b, &a, no_leash_t).await;
    steps(b, 3).await;
    assert!(
        links(&a.events_since(m_t)).is_empty(),
        "turtle must reject lead (`canBeLeashed = false`)"
    );
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(slot(&a, 36).count, 1);

    let m_s = a.mark();
    poke(b, &a, squid_ctl).await;
    await_event(b, &a, m_s, 10, "control squid accepts lead", |ev| {
        links(ev).contains(&(squid_ctl, a.entity()))
    })
    .await;
    a.assert_healthy();
}

dual! {
    turtle_breed_has_egg / turtle_breed_has_egg_stock => sc_turtle_breed_has_egg_and_rejects_second_love();
    turtle_lay_egg_sand / turtle_lay_egg_sand_stock => sc_turtle_lay_egg_on_sand_and_dig_lifecycle();
    turtle_scute_lightning_leash / turtle_scute_lightning_leash_stock => sc_turtle_scute_lightning_bowl_and_no_leash();
}
