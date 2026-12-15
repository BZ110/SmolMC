//! Squid, GlowSquid, and Dolphin non-covered taxonomy witnesses:
//! - Squid & GlowSquid `spawnInk` (`lastHurtByMob != null` gate, 30 velocity-mode ink particles,
//!   adult 0.3 vs baby 0.1 vector range, squirt sound vol 0.4), `GlowSquid.DATA_DARK_TICKS_REMAINING`
//!   (idx 18 = 100 -> 0 countdown), dry-land air drain 300->-20->drown & water refill.
//! - Dolphin moistness idx 19 countdown + rain/water refill + `NoAI` gate, underwater air drain
//!   from `4800` + instant surface refill to `4800`, fish feeding (`GOT_FISH` idx 18, baby age-up),
//!   and `DolphinSwimWithPlayerGoal` (`dolphins_grace` dur 100 within 10 blocks through solid glass wall).
//!
//! VANILLA (`unz/net/minecraft/world/entity/animal/`):
//! - `squid/Squid.java:52,66-97,185-213`
//! - `squid/GlowSquid.java:28,41-108`
//! - `AgeableWaterCreature.java:38-57`
//! - `dolphin/Dolphin.java:77-88,119,197-316,366-511`
//! - `LivingEntity.java:438-457`, `Entity.java:576-578,1763-1770`

use super::edge_tax_aquatic_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Spec, fmt_events};

/// VANILLA (`Squid.java:95-97,185-213`, `GlowSquid.java:28,84-108`):
/// - Environmental `/damage` (no living attacker -> `lastHurtByMob == null`) emits `DamageEvent`
///   and reduces HP, but `Squid.hurtServer` skips `spawnInk()` and returns `false`, so `GlowSquid`
///   skips `setDarkTicks(100)`.
/// - Living-mob attack emits `entity.[glow_]squid.squirt` (`NEUTRAL=6`, vol `0.4F`, adult pitch
///   `(0.8, 1.2)`, baby `(1.3, 1.7)`), exactly 30 `Cb::Particles` (`count = 0`, `speed = [0.1,0.1,0.1]`,
///   `dist` norms in `[0.3, 2.5)` for adult and `[0.1, 2.29)` for baby), and sets GlowSquid idx `18 = 100`.
/// - Countdown: `{DarkTicksRemaining:10}` counts down `9, 8, ..., 0` across 10 NoAI ticks and stops.
/// EXPECT: generic damage skips ink & dark ticks; player hits produce exact 30 particles + squirt
///   vol 0.4 + baby pitch; `{DarkTicksRemaining:10}` counts 9..=0 over 10 ticks then stops.
/// DETECTS: environmental ink leak, wrong particle count/scale/speed, missing `DarkTicksRemaining` gate/countdown.
async fn sc_squid_and_glow_squid_ink_and_dark_ticks(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;
    fill_pen(b, &a, [1, 1], [7, 7], None, "minecraft:water", false).await;

    let (_, adult_sq, _, _) = summon_wait_trim(b, &a, "squid", [2.5, 64.0, 2.5], "{NoAI:1b}").await;
    let (_, baby_sq, _, _) =
        summon_wait_trim(b, &a, "squid", [4.5, 64.0, 2.5], "{NoAI:1b,Age:-24000}").await;
    let (_, glow_sq, _, _) =
        summon_wait_trim(b, &a, "glow_squid", [3.5, 64.0, 2.5], "{NoAI:1b}").await;
    let glow_uuid = a.st().entities.get(&glow_sq).unwrap().uuid;

    // 1) Environmental damage (no attacker): HP drops 10 -> 9, 0 ink particles, dark ticks untouched.
    // (`Squid.hurtServer` returns false without `lastHurtByMob`, so `/damage` emits `commands.damage.invulnerable`
    // after `super.hurtServer` has already applied 1.0 dmg.)
    let m_env = a.mark();
    a.send(out::chat_command(&format!(
        "damage {} 1 minecraft:generic",
        uuid_str(glow_uuid)
    )));
    await_event(
        b,
        &a,
        m_env,
        10,
        "environmental damage applies 1 dmg to glow_squid",
        |ev| {
            matches!(
                paired_meta(ev, glow_sq, IDX_HEALTH),
                Some(MetaValue::Float(h)) if (h - 9.0).abs() < 1e-4
            )
        },
    )
    .await;
    steps(b, 2).await;
    let ev_env = a.events_since(m_env);
    assert!(
        meta_float(&a, glow_sq, IDX_HEALTH) == Some(9.0),
        "environmental damage must apply 1 dmg:\n{}",
        fmt_events(&ev_env)
    );
    assert_eq!(
        count_particles(&ev_env, "glow_squid_ink"),
        0,
        "unattributed damage must not trigger spawnInk"
    );
    assert!(
        sounds_named(&ev_env, "entity.glow_squid.squirt").is_empty()
            && paired_meta(&ev_env, glow_sq, IDX_GLOW_SQUID_DARK_TICKS).is_none(),
        "unattributed damage must skip squirt and dark_ticks"
    );

    let squid_ink_id = particle_type_id("squid_ink");
    let glow_ink_id = particle_type_id("glow_squid_ink");

    // 2) Player hit on adult squid -> 30 squid_ink particles, vol 0.4, adult pitch.
    let m_as = a.mark();
    a.send(out::attack(adult_sq));
    let ev_as = await_event(b, &a, m_as, 5, "adult squid ink burst", |ev| {
        count_particles(ev, "squid_ink") == 30
    })
    .await;
    assert_sound_range(
        &ev_as,
        "entity.squid.squirt",
        SRC_NEUTRAL,
        0.4,
        (0.8, 1.2),
        "adult squid",
    );
    for e in &ev_as {
        if let Cb::Particles {
            particle,
            dist,
            speed,
            count,
            ..
        } = &e.pkt
            && particle.kind == squid_ink_id
        {
            assert_eq!(*count, 0);
            assert!((speed[0] - 0.1).abs() < 1e-3);
            let norm = (dist[0] * dist[0] + dist[1] * dist[1] + dist[2] * dist[2]).sqrt();
            assert!((0.29..=2.55).contains(&norm), "adult ink norm {norm}");
        }
    }

    // 3) Player hit on baby squid -> baby pitch (1.3..1.7) & 30 particles (offset scale 0.1).
    let m_bs = a.mark();
    a.send(out::attack(baby_sq));
    let ev_bs = await_event(b, &a, m_bs, 5, "baby squid ink burst", |ev| {
        count_particles(ev, "squid_ink") == 30
    })
    .await;
    assert_sound_range(
        &ev_bs,
        "entity.squid.squirt",
        SRC_NEUTRAL,
        0.4,
        (1.3, 1.7),
        "baby squid",
    );
    for e in &ev_bs {
        if let Cb::Particles {
            particle,
            dist,
            count,
            ..
        } = &e.pkt
            && particle.kind == squid_ink_id
        {
            assert_eq!(*count, 0);
            let norm = (dist[0] * dist[0] + dist[1] * dist[1] + dist[2] * dist[2]).sqrt();
            assert!((0.09..=2.35).contains(&norm), "baby ink norm {norm}");
        }
    }

    // 4) Player hit on glow_squid -> glow_squid_ink x30 + idx 18 = 100 (wait hurt invuln expiry first).
    steps(b, 12).await;
    let m_gs = a.mark();
    a.send(out::attack(glow_sq));
    let ev_gs = await_event(b, &a, m_gs, 5, "glow squid dark ticks 100", |ev| {
        count_particles(ev, "glow_squid_ink") == 30
            && ev.iter().any(|e| match &e.pkt {
                Cb::EntityData { id, values } if *id == glow_sq => values
                    .iter()
                    .any(|(k, v)| *k == IDX_GLOW_SQUID_DARK_TICKS && *v == MetaValue::Int(100)),
                _ => false,
            })
    })
    .await;
    let _ = glow_ink_id;
    assert_sound_range(
        &ev_gs,
        "entity.glow_squid.squirt",
        SRC_NEUTRAL,
        0.4,
        (0.8, 1.2),
        "glow squid",
    );

    // 5) Exact countdown from DarkTicksRemaining:10 -> 9,8,...,0 even under NoAI:1b.
    let (_, g_cnt, _, _) = summon_wait_trim(
        b,
        &a,
        "glow_squid",
        [5.5, 64.0, 4.5],
        "{NoAI:1b,DarkTicksRemaining:10}",
    )
    .await;
    assert_eq!(meta_int(&a, g_cnt, IDX_GLOW_SQUID_DARK_TICKS), Some(10));
    let mut seq = Vec::new();
    for _ in 0..10 {
        let m = a.mark();
        steps(b, 1).await;
        if let Some(MetaValue::Int(v)) =
            paired_meta(&a.events_since(m), g_cnt, IDX_GLOW_SQUID_DARK_TICKS)
        {
            seq.push(v);
        }
    }
    assert_eq!(seq, vec![9, 8, 7, 6, 5, 4, 3, 2, 1, 0]);
    let m_extra = a.mark();
    steps(b, 5).await;
    assert!(
        paired_meta(&a.events_since(m_extra), g_cnt, IDX_GLOW_SQUID_DARK_TICKS).is_none(),
        "dark ticks must stop updating at 0"
    );
    a.assert_healthy();
}

/// VANILLA (`AgeableWaterCreature.java:38-57`):
/// - Runs even under `NoAI:1b`: dry-land air decrements `4, 3, ..., -19`, resets to `0` at `-20`
///   and inflicts `2.0F` `drown` damage (`10 -> 8`). Submerging resets air directly to `300`.
/// EXPECT: air drains deterministically, triggers `drown` at `-20`, and refills to `300` in water.
/// DETECTS: gating water-creature suffocation on `!isNoAi()` or wrong drown threshold/reset.
async fn sc_squid_dry_land_air_drain_drown_and_water_refill(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;

    let (_, sq, _, _) = summon_wait_trim(b, &a, "squid", [3.5, 64.0, 3.5], "{NoAI:1b,Air:5}").await;
    let drown_ty = damage_type_id(&a, "minecraft:drown");

    let m = a.mark();
    steps(b, 25).await; // tick 25 reaches air=-20 -> resets 0 & deals 2.0F drown
    let ev = a.events_since(m);
    assert!(
        damage_events_for(&ev, sq)
            .iter()
            .any(|(_, st, _, _)| *st == drown_ty),
        "squid with Air:5 must take drown damage within 25 dry ticks:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(meta_float(&a, sq, IDX_HEALTH), Some(8.0));
    assert_eq!(meta_int(&a, sq, IDX_AIR), Some(0));

    // Place water at squid -> air refills to 300 in <=2 ticks.
    b.set_block([3, 64, 3], "water", &[]).await;
    let m_w = a.mark();
    await_event(b, &a, m_w, 5, "squid air refills to 300 in water", |ev| {
        matches!(paired_meta(ev, sq, IDX_AIR), Some(MetaValue::Int(300)))
    })
    .await;
    a.assert_healthy();
}

/// VANILLA (`Dolphin.java:77-88,119,197-257,296-316,463-511`):
/// - Dry stone moistness countdown (idx 19) gated by `!NoAI`, refilled to `2400` by rain/water.
/// - Underwater air drain from `4800` (AI ON, ceiling tank) -> drown `2.0F` at `-20`, instant
///   1-tick surface refill to `4800` (`NoAI:1b` forces air=4800 immediately).
/// - Feeding `cod` sets adult `GOT_FISH` (idx 18) `true`; feeding baby calls `ageUp(..., true)`
///   (`AgeableMob.java:202,277-279`: `forcedAgeTimer = 40` -> `HAPPY_VILLAGER` + `entity.dolphin.eat`,
///   skips `GOT_FISH`, matures across `Age=0` -> `IDX_BABY=false`).
/// - `DolphinSwimWithPlayerGoal`: swimming player within 10 blocks through solid glass divider
///   receives `dolphins_grace` (`dur = 100, amp = 0`); `> 16` blocks exits `canContinueToUse`.
/// EXPECT: moistness & air gates, feeding distinction, and through-wall `dolphins_grace` match exact values.
/// DETECTS: wrong 4800 air/2400 moistness defaults, wrong NoAI interaction, or LOS-blocking `SwimWithPlayer`.
async fn sc_dolphin_moistness_air_feed_and_grace(b: &Backend) {
    let a = rig(b, OP, [3.5, 64.0, 0.5]).await;
    setup_aqua_world(b, &a).await;

    // Part 1: Moistness countdown + NoAI gate + rain refill.
    fill_pen(
        b,
        &a,
        [1, 1],
        [6, 5],
        Some("minecraft:stone"),
        "minecraft:air",
        false,
    )
    .await;
    let (_, d_ai, _, _) =
        summon_wait_trim(b, &a, "dolphin", [2.5, 64.0, 3.0], "{Moistness:100}").await;
    let (_, d_noai, _, _) = summon_wait_trim(
        b,
        &a,
        "dolphin",
        [4.5, 64.0, 3.0],
        "{NoAI:1b,Moistness:100}",
    )
    .await;

    let m_m = a.mark();
    steps(b, 5).await;
    let ev_m = a.events_since(m_m);
    assert_eq!(meta_int(&a, d_ai, IDX_DOLPHIN_MOISTNESS), Some(95));
    assert!(
        paired_meta(&ev_m, d_noai, IDX_DOLPHIN_MOISTNESS).is_none()
            && meta_int(&a, d_noai, IDX_DOLPHIN_MOISTNESS) == Some(100),
        "NoAI dolphin must not count down Moistness"
    );

    cmd(b, &a, "weather rain", "commands.weather.set.rain").await;
    let m_r = a.mark();
    await_event(
        b,
        &a,
        m_r,
        35,
        "rain refills dolphin moistness to 2400",
        |ev| {
            any_meta(ev, d_ai, IDX_DOLPHIN_MOISTNESS, |v| {
                *v == MetaValue::Int(2400)
            })
        },
    )
    .await;
    cmd(b, &a, "weather clear", "commands.weather.set.clear").await;
    kill_one(b, &a, "@e[type=minecraft:dolphin,limit=1]").await;
    kill_one(b, &a, "@e[type=minecraft:dolphin,limit=1]").await;

    // Part 2: Closed water ceiling tank -> air drain to drown, open air block -> instant 4800 refill.
    fill_pen(
        b,
        &a,
        [10, 1],
        [14, 5],
        Some("minecraft:stone"),
        "minecraft:water",
        true,
    )
    .await;
    let (_, d_sub, _, _) = summon_wait_trim(b, &a, "dolphin", [12.5, 65.0, 3.5], "{Air:10}").await;
    let drown_ty = damage_type_id(&a, "minecraft:drown");
    let m_dr = a.mark();
    steps(b, 31).await;
    let ev_dr = a.events_since(m_dr);
    assert!(
        damage_events_for(&ev_dr, d_sub)
            .iter()
            .any(|(_, st, _, _)| *st == drown_ty),
        "submerged AI dolphin with Air:10 must drown within 31 ticks:\n{}",
        fmt_events(&ev_dr)
    );
    cmd(
        b,
        &a,
        "fill 11 64 2 13 66 4 minecraft:air",
        "commands.fill.success",
    )
    .await;
    let m_ref = a.mark();
    await_event(
        b,
        &a,
        m_ref,
        5,
        "dolphin air refills immediately to 4800",
        |ev| any_meta(ev, d_sub, IDX_AIR, |v| *v == MetaValue::Int(4800)),
    )
    .await;
    kill_one(b, &a, "@e[type=minecraft:dolphin,limit=1]").await;

    // Part 3: Feeding cod (adult -> GOT_FISH=true; baby Age:-15 -> ageUp branch + happy_villager, matures without GOT_FISH).
    let (_, d_ad, _, _) = summon_wait_trim(b, &a, "dolphin", [3.5, 64.0, 3.0], "{NoAI:1b}").await;
    let (_, d_bb, _, _) =
        summon_wait_trim(b, &a, "dolphin", [4.5, 64.0, 3.0], "{NoAI:1b,Age:-15}").await;
    inventory(b, &a, OP, &[(0, "cod", 4)]).await;

    let m_fad = a.mark();
    poke(b, &a, d_ad).await;
    let ev_fad = await_event(b, &a, m_fad, 5, "adult dolphin GOT_FISH=true", |ev| {
        matches!(
            paired_meta(ev, d_ad, IDX_DOLPHIN_GOT_FISH),
            Some(MetaValue::Bool(true))
        )
    })
    .await;
    assert_sound_range(
        &ev_fad,
        "entity.dolphin.eat",
        SRC_NEUTRAL,
        1.0,
        (1.0, 1.0),
        "dolphin eat",
    );

    let m_fbb = a.mark();
    poke(b, &a, d_bb).await;
    let ev_fbb = await_event(b, &a, m_fbb, 5, "baby dolphin enters ageUp on cod", |ev| {
        !sounds_named(ev, "entity.dolphin.eat").is_empty()
            && count_particles(ev, "happy_villager") >= 1
    })
    .await;
    assert_sound_range(
        &ev_fbb,
        "entity.dolphin.eat",
        SRC_NEUTRAL,
        1.0,
        (1.0, 1.0),
        "baby dolphin eat",
    );
    super::edge_interact_support::refresh_hand(b, &a).await;
    assert_eq!(
        slot(&a, 36).count,
        2,
        "adult and baby dolphin each consume 1 cod"
    );
    assert_ne!(
        meta_bool(&a, d_bb, IDX_DOLPHIN_GOT_FISH),
        Some(true),
        "feeding baby dolphin grows age without setting GOT_FISH"
    );
    await_event(b, &a, m_fbb, 25, "baby dolphin matures to adult", |ev| {
        any_meta(ev, d_bb, IDX_BABY, |v| *v == MetaValue::Bool(false))
    })
    .await;
    assert_ne!(
        meta_bool(&a, d_bb, IDX_DOLPHIN_GOT_FISH),
        Some(true),
        "maturing baby dolphin still has GOT_FISH unset"
    );
    kill_one(b, &a, "@e[type=minecraft:dolphin,sort=nearest,limit=1]").await;
    kill_one(b, &a, "@e[type=minecraft:dolphin,limit=1]").await;

    // Part 4: DolphinSwimWithPlayerGoal grants dolphins_grace (dur=100, amp=0) within 10 blocks through glass wall.
    fill_pen(
        b,
        &a,
        [20, 1],
        [24, 5],
        Some("minecraft:stone"),
        "minecraft:water",
        false,
    )
    .await;
    fill_pen(
        b,
        &a,
        [25, 1],
        [29, 5],
        Some("minecraft:stone"),
        "minecraft:water",
        false,
    )
    .await;
    // Note [24, *, *] / [25, *, *] glass walls completely separate the two water tanks (no LOS).
    let _d_swim = summon_wait_trim(b, &a, "dolphin", [22.5, 64.0, 3.5], "")
        .await
        .1;
    let grace_id = mob_effect_id("dolphins_grace");

    cmd(
        b,
        &a,
        "tp @s 27.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    steps(b, 2).await;
    a.send(out::player_command(a.entity(), CMD_START_SPRINTING, 0));
    let m_gr = a.mark();
    let ev_gr = await_event(
        b,
        &a,
        m_gr,
        25,
        "DolphinSwimWithPlayerGoal grants dolphins_grace",
        |ev| {
            mob_effects_for(ev, a.entity())
                .iter()
                .any(|(_, eff, amp, dur, _)| *eff == grace_id && *amp == 0 && *dur == 100)
        },
    )
    .await;
    assert_eq!(
        self_meta_byte(&a, IDX_SHARED_FLAGS).unwrap_or(0) & 0x10,
        0x10
    );
    let _ = ev_gr;

    // Negative control: > 16 blocks away (distance ~25) exits `canContinueToUse()` and grants NO dolphins_grace.
    fill_pen(
        b,
        &a,
        [45, 1],
        [49, 5],
        Some("minecraft:stone"),
        "minecraft:water",
        false,
    )
    .await;
    cmd(
        b,
        &a,
        "tp @s 47.5 64.0 3.5",
        "commands.teleport.success.location.single",
    )
    .await;
    cmd(
        b,
        &a,
        "effect clear @s minecraft:dolphins_grace",
        "commands.effect.clear.specific.success.single",
    )
    .await;
    steps(b, 2).await;
    a.send(out::player_command(a.entity(), CMD_START_SPRINTING, 0));
    let m_neg = a.mark();
    steps(b, 20).await;
    assert!(
        !mob_effects_for(&a.events_since(m_neg), a.entity())
            .iter()
            .any(|(_, eff, _, _, _)| *eff == grace_id),
        "dolphin >10 blocks away must not grant dolphins_grace"
    );
    a.assert_healthy();
}

dual! {
    squid_glow_ink_and_dark_ticks / squid_glow_ink_and_dark_ticks_stock => sc_squid_and_glow_squid_ink_and_dark_ticks();
    squid_dry_drown_and_refill / squid_dry_drown_and_refill_stock => sc_squid_dry_land_air_drain_drown_and_water_refill();
    dolphin_moistness_air_feed_grace / dolphin_moistness_air_feed_grace_stock => sc_dolphin_moistness_air_feed_and_grace();
}
