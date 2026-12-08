//! Generated vanilla 26.3 potion effect catalog (`Awaiting validation`).
//! Derived from bootstrapped `BuiltInRegistries.POTION` in 26.3 (`ExtractCatalog26_3.java`).
//! VANILLA: `world/item/alchemy/Potions.java`, `PotionContents.java` (`applyToLivingEntity`),
//!   `Consumables.DEFAULT_DRINK` (`consumeSeconds = 1.6F` = 32 ticks).
//! EXPECT: drinking a `potion` with `potion_contents = <potion>` completes in 32 ticks,
//!   leaves a `glass_bottle` in hotbar 0, and emits exact `UpdateMobEffect(effect, amp, dur)`
//!   for every duration effect (or changes health immediately for instant healing/harming).
//! DETECTS: missing potion registry entries, wrong durations/amplifiers, or missing bottle remainder.

use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_sb as sb};

fn creative_potion_slot(slot: i16, potion: &str) -> Vec<u8> {
    let pid = vanilla::POTIONS
        .iter()
        .position(|&p| p == potion)
        .unwrap_or_else(|| panic!("unknown potion {potion}")) as i32;
    let mut payload = Wr::default();
    payload.u8(1).varint(pid).u8(0).varint(0).u8(0);
    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(1)
        .varint(vanilla::item_id("potion"))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id("potion_contents"))
        .varint(payload.0.len() as i32)
        .raw(&payload.0);
    w.finish()
}

async fn check_drink_potion(potion: &str, expected: &[(&str, i32, i32, bool)]) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Drinker").await;
    s.fixture_vitals(&a, 10.0, 20, 5.0, 0.0).await;
    s.fixture_game_mode(&a, 1).await;
    a.send(creative_potion_slot(36, potion));
    s.tick(2).await;
    s.fixture_game_mode(&a, 0).await;
    s.tick(1).await;

    let m = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    s.tick(36).await;
    let ev = a.events_since(m);

    for &(eff_name, dur, amp, instant) in expected {
        if instant {
            let hp = a.st().health.map(|h| h.0).unwrap_or(10.0);
            if eff_name == "instant_health" {
                let want = (10.0 + (4 << amp) as f32).min(20.0);
                assert!(
                    (hp - want).abs() < 1e-3,
                    "{potion}: instant_health want hp={want}, got {hp}"
                );
            } else if eff_name == "instant_damage" {
                let want = (10.0 - (6 << amp) as f32).max(0.0);
                assert!(
                    (hp - want).abs() < 1e-3,
                    "{potion}: instant_damage want hp={want}, got {hp}"
                );
            }
        } else {
            let eid = vanilla::mob_effect(eff_name);
            let saw = ev.iter().any(|e| {
                matches!(
                    e.pkt,
                    Cb::UpdateMobEffect { id, effect, amplifier, duration, .. }
                        if id == a.entity() && effect == eid && amplifier == amp && duration == dur
                )
            });
            assert!(
                saw,
                "{potion}: expected UpdateMobEffect({eff_name}#{eid}, amp={amp}, dur={dur});
{}",
                fmt_events(&ev)
            );
        }
    }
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
    s.tick(1).await;
    assert_eq!(
        a.st().inventory[36].name(),
        "glass_bottle",
        "{potion}: must leave glass_bottle"
    );
    a.assert_healthy();
}

macro_rules! potion_cases {
    ($($fn_name:ident: ($potion:literal, $effs:expr),)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $fn_name() {
            check_drink_potion($potion, $effs).await;
        }
    )*};
}

potion_cases! {
    drink_fire_resistance: ("fire_resistance", &[("fire_resistance", 3600i32, 0i32, false)]),
    drink_harming: ("harming", &[("instant_damage", 1i32, 0i32, true)]),
    drink_healing: ("healing", &[("instant_health", 1i32, 0i32, true)]),
    drink_infested: ("infested", &[("infested", 3600i32, 0i32, false)]),
    drink_invisibility: ("invisibility", &[("invisibility", 3600i32, 0i32, false)]),
    drink_leaping: ("leaping", &[("jump_boost", 3600i32, 0i32, false)]),
    drink_long_fire_resistance: ("long_fire_resistance", &[("fire_resistance", 9600i32, 0i32, false)]),
    drink_long_invisibility: ("long_invisibility", &[("invisibility", 9600i32, 0i32, false)]),
    drink_long_leaping: ("long_leaping", &[("jump_boost", 9600i32, 0i32, false)]),
    drink_long_night_vision: ("long_night_vision", &[("night_vision", 9600i32, 0i32, false)]),
    drink_long_poison: ("long_poison", &[("poison", 1800i32, 0i32, false)]),
    drink_long_regeneration: ("long_regeneration", &[("regeneration", 1800i32, 0i32, false)]),
    drink_long_slow_falling: ("long_slow_falling", &[("slow_falling", 4800i32, 0i32, false)]),
    drink_long_slowness: ("long_slowness", &[("slowness", 4800i32, 0i32, false)]),
    drink_long_strength: ("long_strength", &[("strength", 9600i32, 0i32, false)]),
    drink_long_swiftness: ("long_swiftness", &[("speed", 9600i32, 0i32, false)]),
    drink_long_turtle_master: ("long_turtle_master", &[("slowness", 800i32, 3i32, false), ("resistance", 800i32, 2i32, false)]),
    drink_long_water_breathing: ("long_water_breathing", &[("water_breathing", 9600i32, 0i32, false)]),
    drink_long_weakness: ("long_weakness", &[("weakness", 4800i32, 0i32, false)]),
    drink_luck: ("luck", &[("luck", 6000i32, 0i32, false)]),
    drink_night_vision: ("night_vision", &[("night_vision", 3600i32, 0i32, false)]),
    drink_oozing: ("oozing", &[("oozing", 3600i32, 0i32, false)]),
    drink_poison: ("poison", &[("poison", 900i32, 0i32, false)]),
    drink_regeneration: ("regeneration", &[("regeneration", 900i32, 0i32, false)]),
    drink_slow_falling: ("slow_falling", &[("slow_falling", 1800i32, 0i32, false)]),
    drink_slowness: ("slowness", &[("slowness", 1800i32, 0i32, false)]),
    drink_strength: ("strength", &[("strength", 3600i32, 0i32, false)]),
    drink_strong_harming: ("strong_harming", &[("instant_damage", 1i32, 1i32, true)]),
    drink_strong_healing: ("strong_healing", &[("instant_health", 1i32, 1i32, true)]),
    drink_strong_leaping: ("strong_leaping", &[("jump_boost", 1800i32, 1i32, false)]),
    drink_strong_poison: ("strong_poison", &[("poison", 432i32, 1i32, false)]),
    drink_strong_regeneration: ("strong_regeneration", &[("regeneration", 450i32, 1i32, false)]),
    drink_strong_slowness: ("strong_slowness", &[("slowness", 400i32, 3i32, false)]),
    drink_strong_strength: ("strong_strength", &[("strength", 1800i32, 1i32, false)]),
    drink_strong_swiftness: ("strong_swiftness", &[("speed", 1800i32, 1i32, false)]),
    drink_strong_turtle_master: ("strong_turtle_master", &[("slowness", 400i32, 5i32, false), ("resistance", 400i32, 3i32, false)]),
    drink_swiftness: ("swiftness", &[("speed", 3600i32, 0i32, false)]),
    drink_turtle_master: ("turtle_master", &[("slowness", 400i32, 3i32, false), ("resistance", 400i32, 2i32, false)]),
    drink_water_breathing: ("water_breathing", &[("water_breathing", 3600i32, 0i32, false)]),
    drink_weakness: ("weakness", &[("weakness", 1800i32, 0i32, false)]),
    drink_weaving: ("weaving", &[("weaving", 3600i32, 0i32, false)]),
    drink_wind_charged: ("wind_charged", &[("wind_charged", 3600i32, 0i32, false)]),
}
