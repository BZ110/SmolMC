//! Pufferfish and non-bucket Fish (`cod`, `salmon`, `tropical_fish`) taxonomy witnesses:
//! - Pufferfish 0->1->2->1->0 inflate/deflate state machine (exact 40-tick steps) + creative/tag gates
//! - Pufferfish sting on mobs (`1+puffState` dmg, Poison `60*puffState`, `Cb::Sound` `entity.puffer_fish.sting`
//!   `1.0/1.0`, `#not_scary_for_pufferfish` exclusion) & players (`Cb::GameEvent { event: 9 }`!)
//! - Dry-land flop (`entity.cod.flop`), air drain 300->-20->2 drown kills (3 HP), and no-leash
//! - Salmon `type` weights/NBT (`small/medium/large`) & TropicalFish `Variant` bit-packing
//!
//! VANILLA (`unz/net/minecraft/world/entity/animal/fish/`):
//! - `Pufferfish.java:34-60,81-90,104-252`
//! - `AbstractFish.java:37-126`, `WaterAnimal.java:40-74`
//! - `Salmon.java:37-99,138-183`, `TropicalFish.java:49-87,239-299`

use super::edge_tax_aquatic_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};

/// VANILLA (`Pufferfish.java:37-46,104-130,225-252`):
/// - Creative players & `#not_scary_for_pufferfish` (`cod`, `turtle`) never trigger puffing.
/// - Survival player within `bbox.inflate(2.0)`: `0->1` (`T1`), then **`T1 + 40`** `1->2` (`blow_up`
///   `NEUTRAL=6`, `vol=1.0`, pitch `(0.8, 1.2)`). Stepping away deflates `2->1` (`T3`), then
///   **`T3 + 40`** `1->0` (`blow_out`).
/// EXPECT: creative/cod/turtle produce 0 puff updates; survival triggers exact 40-tick inflation
///   and exact 40-tick deflation intervals on `PUFF_STATE` (idx 17).
/// DETECTS: creative/tag scary bypass, wrong puff interval, or wrong blow_up/blow_out sound metadata.
async fn sc_pufferfish_inflate_deflate_and_scary_gates(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    fill_pen(
        b,
        &a,
        [2, 2],
        [4, 4],
        Some("minecraft:stone"),
        "minecraft:water",
        false,
    )
    .await;

    cmd(
        b,
        &a,
        "gamemode creative @s",
        "commands.gamemode.success.self",
    )
    .await;
    cmd(
        b,
        &a,
        "tp @s 3.5 64.0 1.8",
        "commands.teleport.success.location.single",
    )
    .await;
    let (_, puf, _, _) = summon_wait_trim(b, &a, "pufferfish", [3.5, 64.0, 3.5], "").await;
    summon_wait_trim(b, &a, "cod", [3.5, 64.0, 3.5], "{NoAI:1b}").await;
    summon_wait_trim(b, &a, "turtle", [3.5, 64.0, 3.5], "{NoAI:1b}").await;

    let m_neg = a.mark();
    steps(b, 15).await;
    assert!(
        paired_meta(&a.events_since(m_neg), puf, IDX_PUFFER_STATE).is_none()
            && sounds_named(&a.events_since(m_neg), "entity.puffer_fish.blow_up").is_empty(),
        "creative player + #not_scary_for_pufferfish must never puff pufferfish"
    );

    // Survival triggers inflate 0 -> 1 -> 2 (+40 ticks).
    cmd(
        b,
        &a,
        "gamemode survival @s",
        "commands.gamemode.success.self",
    )
    .await;
    let mut t1 = None;
    let mut t2 = None;
    let m_inf = a.mark();
    for _ in 0..55 {
        let m = a.mark();
        steps(b, 1).await;
        let ev = a.events_since(m);
        if let Some(MetaValue::Int(s)) = paired_meta(&ev, puf, IDX_PUFFER_STATE) {
            if s == 1 && t1.is_none() {
                t1 = Some(
                    ev.iter()
                        .find(|e| matches!(e.pkt, Cb::EntityData { id, .. } if id == puf))
                        .unwrap()
                        .tick,
                );
            } else if s == 2 && t2.is_none() {
                t2 = Some(
                    ev.iter()
                        .find(|e| matches!(e.pkt, Cb::EntityData { id, .. } if id == puf))
                        .unwrap()
                        .tick,
                );
                break;
            }
        }
    }
    let (t1, t2) = (t1.expect("puff 0->1"), t2.expect("puff 1->2"));
    assert_eq!(
        t2 - t1,
        40,
        "exact 40-tick interval between puff 0->1 and 1->2"
    );
    assert_sound_range(
        &a.events_since(m_inf),
        "entity.puffer_fish.blow_up",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "pufferfish blow_up",
    );

    // Move away -> deflate 2 -> 1 -> 0 (+40 ticks).
    cmd(
        b,
        &a,
        "tp @s 10.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let mut t3 = None;
    let mut t4 = None;
    let m_def = a.mark();
    for _ in 0..120 {
        let m = a.mark();
        steps(b, 1).await;
        let ev = a.events_since(m);
        if let Some(MetaValue::Int(s)) = paired_meta(&ev, puf, IDX_PUFFER_STATE) {
            if s == 1 && t3.is_none() {
                t3 = Some(
                    ev.iter()
                        .find(|e| matches!(e.pkt, Cb::EntityData { id, .. } if id == puf))
                        .unwrap()
                        .tick,
                );
            } else if s == 0 && t4.is_none() {
                t4 = Some(
                    ev.iter()
                        .find(|e| matches!(e.pkt, Cb::EntityData { id, .. } if id == puf))
                        .unwrap()
                        .tick,
                );
                break;
            }
        }
    }
    let (t3, t4) = (t3.expect("deflate 2->1"), t4.expect("deflate 1->0"));
    assert_eq!(
        t4 - t3,
        40,
        "exact 40-tick interval between deflate 2->1 and 1->0"
    );
    assert_sound_range(
        &a.events_since(m_def),
        "entity.puffer_fish.blow_out",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "pufferfish blow_out",
    );
    a.assert_healthy();
}

/// VANILLA (`Pufferfish.java:133-186`):
/// - Mob sting (under `NoAI:1b`!): `1 + puffState` dmg (state1=2.0, state2=3.0), Poison (`60*puffState`),
///   `entity.puffer_fish.sting` `Cb::Sound` `NEUTRAL=6` `1.0/1.0`; `#not_scary_for_pufferfish` (`turtle`) immune.
/// - Player sting: in NORMAL difficulty, state1=`2.0` dmg + `poison` `60` ticks, state2=`3.0` dmg +
///   `poison` `120` ticks + `Cb::GameEvent { event: 9, param: 0.0 }` (NOT `Cb::Sound`).
/// EXPECT: exact mob/player damage values, poison durations 60 vs 120, turtle immunity, and `GameEvent(9)`.
/// DETECTS: player sting using `Cb::Sound` instead of `GameEvent(9)`, wrong poison durations, or missing tag guard.
async fn sc_pufferfish_sting_mob_and_player_game_event_9(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    set_difficulty(b, &a, "normal", 2).await;

    let poison_id = mob_effect_id("poison");
    let (_, p1, _, _) = summon_wait_trim(
        b,
        &a,
        "pufferfish",
        [3.5, 64.0, 3.5],
        "{NoAI:1b,PuffState:1}",
    )
    .await;
    let (_, p2, _, _) = summon_wait_trim(
        b,
        &a,
        "pufferfish",
        [10.5, 64.0, 3.5],
        "{NoAI:1b,PuffState:2}",
    )
    .await;

    let (_, pig, _, _) = summon_wait_trim(b, &a, "pig", [3.5, 64.0, 3.5], "{NoAI:1b}").await;
    let (_, cow, _, _) = summon_wait_trim(b, &a, "cow", [10.5, 64.0, 3.5], "{NoAI:1b}").await;
    let (_, turtle, _, _) = summon_wait_trim(b, &a, "turtle", [10.5, 64.0, 3.5], "{NoAI:1b}").await;

    let m_mob = a.mark();
    steps(b, 3).await;
    let ev_mob = a.events_since(m_mob);
    assert_eq!(
        meta_float(&a, pig, IDX_HEALTH),
        Some(8.0),
        "state 1 stings pig for 2.0"
    );
    assert_eq!(
        meta_float(&a, cow, IDX_HEALTH),
        Some(7.0),
        "state 2 stings cow for 3.0"
    );
    assert!(
        damage_events_for(&ev_mob, turtle).is_empty(),
        "turtle (#not_scary_for_pufferfish) must never be stung"
    );
    assert_sound_range(
        &ev_mob,
        "entity.puffer_fish.sting",
        SRC_NEUTRAL,
        1.0,
        (1.0, 1.0),
        "mob puffer sting sound",
    );
    // Move pig/cow away so they stop overlapping before player touches.
    cmd(
        b,
        &a,
        "tp @e[type=minecraft:pig] 3.5 64.0 20.0",
        "commands.teleport.success.location.single",
    )
    .await;
    cmd(
        b,
        &a,
        "tp @e[type=minecraft:cow] 10.5 64.0 20.0",
        "commands.teleport.success.location.single",
    )
    .await;

    // Player touches P1 (state 1 -> poison 60 + GameEvent(9)).
    cmd(
        b,
        &a,
        "tp @s 3.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let m_p1 = a.mark();
    let ev_p1 = await_event(b, &a, m_p1, 5, "player stung by puffState=1", |ev| {
        ev.iter().any(|e| matches!(e.pkt, Cb::GameEvent { event: PUFFER_STING_GAME_EVENT, param } if param == 0.0))
    })
    .await;
    assert!(
        mob_effects_for(&ev_p1, a.entity())
            .iter()
            .any(|(_, eff, amp, dur, _)| *eff == poison_id && *amp == 0 && *dur == 60),
        "state 1 player sting grants poison duration 60:\n{}",
        fmt_events(&ev_p1)
    );
    assert!(sounds_named(&ev_p1, "entity.puffer_fish.sting").is_empty());

    // Wait hurt invulnerable cooldown (25 ticks) + clear poison + heal, then touch P2 (state 2 -> poison 120).
    cmd(
        b,
        &a,
        "tp @s 10.5 64.0 0.5",
        "commands.teleport.success.location.single",
    )
    .await;
    cmd(
        b,
        &a,
        "effect clear @s minecraft:poison",
        "commands.effect.clear.specific.success.single",
    )
    .await;
    steps(b, 25).await;

    cmd(
        b,
        &a,
        "tp @s 10.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    let m_p2 = a.mark();
    let ev_p2 = await_event(b, &a, m_p2, 5, "player stung by puffState=2", |ev| {
        ev.iter().any(|e| matches!(e.pkt, Cb::GameEvent { event: PUFFER_STING_GAME_EVENT, param } if param == 0.0))
            && !damage_events_for(ev, a.entity()).is_empty()
    })
    .await;
    assert!(
        mob_effects_for(&ev_p2, a.entity())
            .iter()
            .any(|(_, eff, amp, dur, _)| *eff == poison_id && *amp == 0 && *dur == 120),
        "state 2 player sting grants poison duration 120:\n{}",
        fmt_events(&ev_p2)
    );
    let _ = (p1, p2);
    a.assert_healthy();
}

/// VANILLA (`AbstractFish.java:46,117-126`, `WaterAnimal.java:40-74`, `Salmon.java:37-99`, `TropicalFish.java:49-87,239-277`):
/// - AI-ON dry `cod` emits `entity.cod.flop` (`NEUTRAL=6`, `1.0`, `(0.8, 1.2)`); NoAI `salmon {Air:5}`
///   drains to `-20`, deals 2.0F drown (3->1 HP) at tick ~25, then kills (1->0) 20 ticks later with loot.
/// - `cod` in water stays at default air and refuses `lead` (`canBeLeashed = false`).
/// - `salmon` `type:"small"|"medium"|"large"` -> idx `17` `0 / omitted / 2`; `tropical_fish`
///   `Variant:0` (omitted) vs `Variant:185467393` (`0x0B0E0201`: LARGE GLITTER RED base + BLUE pattern) -> idx `17`.
/// EXPECT: flop, 2-hit drown death, no-leash, and exact Salmon/TropicalFish variant wire indices.
/// DETECTS: NoAI skipping `WaterAnimal` air drain, missing flop sound, or bit-packing drift.
async fn sc_fish_flop_drown_noleash_and_variants(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    fill_pen(
        b,
        &a,
        [1, 1],
        [5, 5],
        Some("minecraft:stone"),
        "minecraft:air",
        false,
    )
    .await;

    let _cod_flop = summon_wait_trim(b, &a, "cod", [2.5, 64.0, 3.0], "").await.1;
    let (_, sal_drown, _, _) =
        summon_wait_trim(b, &a, "salmon", [4.5, 64.0, 3.0], "{NoAI:1b,Air:5}").await;

    let m = a.mark();
    let ev = await_event(b, &a, m, 55, "cod flop + salmon 2-hit drown death", |ev| {
        !sounds_named(ev, "entity.cod.flop").is_empty()
            && has_event(ev, sal_drown, 3 /* DEATH */)
    })
    .await;
    assert_sound_range(
        &ev,
        "entity.cod.flop",
        SRC_NEUTRAL,
        1.0,
        (0.8, 1.2),
        "cod flop",
    );
    let drown_ty = damage_type_id(&a, "minecraft:drown");
    assert_eq!(
        damage_events_for(&ev, sal_drown)
            .iter()
            .filter(|(_, st, _, _)| *st == drown_ty)
            .count(),
        2,
        "3 HP salmon must die on exactly 2nd drown hit (2.0F x 2)"
    );

    // In-reach no-leash + positive control + variants check.
    b.set_block([3, 64, 7], "water", &[]).await;
    let (_, cod_w, _, _) = summon_wait_trim(b, &a, "cod", [3.5, 64.0, 7.5], "{NoAI:1b}").await;
    let (_, squid_ctl, _, _) =
        summon_wait_trim(b, &a, "squid", [4.5, 64.0, 7.5], "{NoAI:1b}").await;
    cmd(
        b,
        &a,
        "tp @s 3.5 64.0 5.5",
        "commands.teleport.success.location.single",
    )
    .await;
    inventory(b, &a, OP, &[(0, "lead", 1)]).await;
    let ml = a.mark();
    poke(b, &a, cod_w).await;
    steps(b, 3).await;
    assert!(
        links(&a.events_since(ml)).is_empty(),
        "in-reach cod must reject lead"
    );
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(
        slot(&a, 36).count,
        1,
        "rejected lead on cod keeps stack size 1"
    );
    let m_sq = a.mark();
    poke(b, &a, squid_ctl).await;
    await_event(
        b,
        &a,
        m_sq,
        10,
        "in-reach control squid accepts lead",
        |ev| links(ev).contains(&(squid_ctl, a.entity())),
    )
    .await;

    let (_, s_sm, _, _) = summon_wait_trim(
        b,
        &a,
        "salmon",
        [8.5, 64.0, 2.5],
        "{NoAI:1b,NoGravity:1b,type:\"small\"}",
    )
    .await;
    let (_, s_md, _, _) = summon_wait_trim(
        b,
        &a,
        "salmon",
        [9.5, 64.0, 2.5],
        "{NoAI:1b,NoGravity:1b,type:\"medium\"}",
    )
    .await;
    let (_, s_lg, _, _) = summon_wait_trim(
        b,
        &a,
        "salmon",
        [10.5, 64.0, 2.5],
        "{NoAI:1b,NoGravity:1b,type:\"large\"}",
    )
    .await;
    assert_eq!(meta_int(&a, s_sm, IDX_SALMON_TYPE), Some(0));
    assert_eq!(meta_int(&a, s_md, IDX_SALMON_TYPE), None); // default medium=1 omitted
    assert_eq!(meta_int(&a, s_lg, IDX_SALMON_TYPE), Some(2));

    let packed: i32 = 0x0B0E_0201; // LARGE(1) | GLITTER(2)<<8 | RED(14)<<16 | BLUE(11)<<24
    let (_, tf_def, _, _) = summon_wait_trim(
        b,
        &a,
        "tropical_fish",
        [8.5, 64.0, 4.5],
        "{NoAI:1b,NoGravity:1b,Variant:0}",
    )
    .await;
    let (_, tf_custom, _, _) = summon_wait_trim(
        b,
        &a,
        "tropical_fish",
        [9.5, 64.0, 4.5],
        &format!("{{NoAI:1b,NoGravity:1b,Variant:{packed}}}"),
    )
    .await;
    assert_eq!(meta_int(&a, tf_def, IDX_TROPICAL_VARIANT), None); // 0 omitted
    assert_eq!(meta_int(&a, tf_custom, IDX_TROPICAL_VARIANT), Some(packed));
    assert_eq!(
        meta(&a, tf_custom, 2),
        None,
        "TropicalFish never sets server CustomName"
    );
    a.assert_healthy();
}

dual! {
    pufferfish_inflate_deflate / pufferfish_inflate_deflate_stock => sc_pufferfish_inflate_deflate_and_scary_gates();
    pufferfish_sting / pufferfish_sting_stock => sc_pufferfish_sting_mob_and_player_game_event_9();
    fish_flop_drown_variants / fish_flop_drown_variants_stock => sc_fish_flop_drown_noleash_and_variants();
}
