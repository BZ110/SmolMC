//! Generated vanilla 26.3 potion effect catalog (`Awaiting validation`).
//! Derived from bootstrapped `BuiltInRegistries.POTION` in 26.3 (`ExtractCatalog26_3.java`).
//! VANILLA: `world/item/alchemy/Potions.java`, `PotionContents.java` (`applyToLivingEntity`),
//!   `Consumables.DEFAULT_DRINK` (`consumeSeconds = 1.6F` = 32 ticks).
//! EXPECT: drinking a `potion` with `potion_contents = <potion>` completes in 32 ticks,
//!   leaves a `glass_bottle` in hotbar 0, and emits exact `UpdateMobEffect(effect, amp, dur)`
//!   for every duration effect (or changes health immediately for instant healing/harming).
//! FIXTURE NOTE: saturation 0 keeps vanilla natural regeneration (`FoodData.java:48-58`
//!   requires `saturation > 0`) out of the 32-tick window, so the instant-health/damage
//!   hp assertions measure exactly the potion's instant amount (heal `4 << amp`,
//!   harm `6 << amp`, `HealOrHarmMobEffect.java:18-44`) with no regen term.
//!   Each row pins its own fixture health (default 10.0). `strong_harming` uses 20.0:
//!   instant damage II (12) at 10 HP is lethal in vanilla — health clamps to 0, the
//!   player dies and drops its loot (`LivingEntity.java:1241-1247`,
//!   `ServerPlayer.java:994-1033`) — so the glass-bottle remainder would not hold;
//!   20.0 keeps the row non-lethal (8.0 HP) while still witnessing `6 << amp`.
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

async fn check_drink_potion(potion: &str, health: f32, expected: &[(&str, i32, i32, bool)]) {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Drinker").await;
    s.fixture_vitals(&a, health, 20, 0.0, 0.0).await;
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
            let hp = a.st().health.map(|h| h.0).unwrap_or(health);
            if eff_name == "instant_health" {
                let want = (health + (4 << amp) as f32).min(20.0);
                assert!(
                    (hp - want).abs() < 1e-3,
                    "{potion}: instant_health want hp={want}, got {hp}"
                );
            } else if eff_name == "instant_damage" {
                let want = (health - (6 << amp) as f32).max(0.0);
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
    ($($fn_name:ident: ($potion:literal, $health:literal, $effs:expr),)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $fn_name() {
            check_drink_potion($potion, $health, $effs).await;
        }
    )*};
}

potion_cases! {
    drink_fire_resistance: ("fire_resistance", 10.0, &[("fire_resistance", 3600i32, 0i32, false)]),
    drink_harming: ("harming", 10.0, &[("instant_damage", 1i32, 0i32, true)]),
    drink_healing: ("healing", 10.0, &[("instant_health", 1i32, 0i32, true)]),
    drink_infested: ("infested", 10.0, &[("infested", 3600i32, 0i32, false)]),
    drink_invisibility: ("invisibility", 10.0, &[("invisibility", 3600i32, 0i32, false)]),
    drink_leaping: ("leaping", 10.0, &[("jump_boost", 3600i32, 0i32, false)]),
    drink_long_fire_resistance: ("long_fire_resistance", 10.0, &[("fire_resistance", 9600i32, 0i32, false)]),
    drink_long_invisibility: ("long_invisibility", 10.0, &[("invisibility", 9600i32, 0i32, false)]),
    drink_long_leaping: ("long_leaping", 10.0, &[("jump_boost", 9600i32, 0i32, false)]),
    drink_long_night_vision: ("long_night_vision", 10.0, &[("night_vision", 9600i32, 0i32, false)]),
    drink_long_poison: ("long_poison", 10.0, &[("poison", 1800i32, 0i32, false)]),
    drink_long_regeneration: ("long_regeneration", 10.0, &[("regeneration", 1800i32, 0i32, false)]),
    drink_long_slow_falling: ("long_slow_falling", 10.0, &[("slow_falling", 4800i32, 0i32, false)]),
    drink_long_slowness: ("long_slowness", 10.0, &[("slowness", 4800i32, 0i32, false)]),
    drink_long_strength: ("long_strength", 10.0, &[("strength", 9600i32, 0i32, false)]),
    drink_long_swiftness: ("long_swiftness", 10.0, &[("speed", 9600i32, 0i32, false)]),
    drink_long_turtle_master: ("long_turtle_master", 10.0, &[("slowness", 800i32, 3i32, false), ("resistance", 800i32, 2i32, false)]),
    drink_long_water_breathing: ("long_water_breathing", 10.0, &[("water_breathing", 9600i32, 0i32, false)]),
    drink_long_weakness: ("long_weakness", 10.0, &[("weakness", 4800i32, 0i32, false)]),
    drink_luck: ("luck", 10.0, &[("luck", 6000i32, 0i32, false)]),
    drink_night_vision: ("night_vision", 10.0, &[("night_vision", 3600i32, 0i32, false)]),
    drink_oozing: ("oozing", 10.0, &[("oozing", 3600i32, 0i32, false)]),
    drink_poison: ("poison", 10.0, &[("poison", 900i32, 0i32, false)]),
    drink_regeneration: ("regeneration", 10.0, &[("regeneration", 900i32, 0i32, false)]),
    drink_slow_falling: ("slow_falling", 10.0, &[("slow_falling", 1800i32, 0i32, false)]),
    drink_slowness: ("slowness", 10.0, &[("slowness", 1800i32, 0i32, false)]),
    drink_strength: ("strength", 10.0, &[("strength", 3600i32, 0i32, false)]),
    drink_strong_harming: ("strong_harming", 20.0, &[("instant_damage", 1i32, 1i32, true)]),
    drink_strong_healing: ("strong_healing", 10.0, &[("instant_health", 1i32, 1i32, true)]),
    drink_strong_leaping: ("strong_leaping", 10.0, &[("jump_boost", 1800i32, 1i32, false)]),
    drink_strong_poison: ("strong_poison", 10.0, &[("poison", 432i32, 1i32, false)]),
    drink_strong_regeneration: ("strong_regeneration", 10.0, &[("regeneration", 450i32, 1i32, false)]),
    drink_strong_slowness: ("strong_slowness", 10.0, &[("slowness", 400i32, 3i32, false)]),
    drink_strong_strength: ("strong_strength", 10.0, &[("strength", 1800i32, 1i32, false)]),
    drink_strong_swiftness: ("strong_swiftness", 10.0, &[("speed", 1800i32, 1i32, false)]),
    drink_strong_turtle_master: ("strong_turtle_master", 10.0, &[("slowness", 400i32, 5i32, false), ("resistance", 400i32, 3i32, false)]),
    drink_swiftness: ("swiftness", 10.0, &[("speed", 3600i32, 0i32, false)]),
    drink_turtle_master: ("turtle_master", 10.0, &[("slowness", 400i32, 3i32, false), ("resistance", 400i32, 2i32, false)]),
    drink_water_breathing: ("water_breathing", 10.0, &[("water_breathing", 3600i32, 0i32, false)]),
    drink_weakness: ("weakness", 10.0, &[("weakness", 1800i32, 0i32, false)]),
    drink_weaving: ("weaving", 10.0, &[("weaving", 3600i32, 0i32, false)]),
    drink_wind_charged: ("wind_charged", 10.0, &[("wind_charged", 3600i32, 0i32, false)]),
}
