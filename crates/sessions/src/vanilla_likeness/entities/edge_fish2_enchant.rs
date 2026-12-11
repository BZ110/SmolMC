//! Lure (fishing_speed) bite-time bounds and the Luck-of-the-Sea enchantment
//! definitions (scout row E4; Awaiting validation).
//!
//! Source trace (paths relative to `unz/`):
//! - `world/item/FishingRodItem.java:40-41` (cast): `lureSpeed =
//!   (int)(EnchantmentHelper.getFishingTimeReduction(serverLevel, itemStack,
//!   player) * 20.0F)`; `luck = EnchantmentHelper.getFishingLuckBonus(...)`.
//! - `world/item/enchantment/Enchantments.java:175-176`: LUCK_OF_THE_SEA and
//!   LURE both `maxLevel` 3 (definition arg), effects
//!   `AddValue(LevelBasedValue.perLevel(1.0F))` and
//!   `AddValue(LevelBasedValue.perLevel(5.0F))`.
//! - `world/item/enchantment/LevelBasedValue.java` `perLevel(x)` =
//!   `Linear(x, x)`; `Linear.calculate(level) = base +
//!   perLevelAboveFirst * (level - 1)` = `x * level`. `AddValue.process`
//!   (`effects/AddValue.java`) adds it to the accumulated 0.
//!   `EnchantmentHelper.getFishingTimeReduction:462-470` clamps at 0 and
//!   returns the float; so lureSpeed = `(int)(5 * level * 20)` = 100 * level
//!   ticks: Lure I 100, II 200, III 300. Luck bonus = level (1..3).
//! - `world/entity/projectile/FishingHook.java:76-83`: the hook clamps both
//!   to `Math.max(0, ·)` at construction (they are FROZEN at cast time).
//! - `catchingFish:394-397`: `timeUntilLured = Mth.nextInt(random, 100, 600)`
//!   (`Mth.java:140-141`: BOTH ends inclusive) then `-= lureSpeed`; when the
//!   stored value is <= 0 the next bobbing tick re-rolls (the `else` branch
//!   runs again), so with Lure the accepted value is uniform over
//!   `[1, 600 - lureSpeed]` and the number of re-roll ticks W >= 0 has a
//!   geometric tail — THERE IS NO FINITE STRICT UPPER BOUND on the bite
//!   tick once Lure >= I (re-roll tail), while the strict LOWER bound is
//!   `first_bobbing_tick + 1 + 1 + 20`. Without Lure the roll is always in
//!   [100,600] and the window is strict on both ends
//!   (`fishing_deep.rs` T2 asserts [spawn+120, entry+690]).
//! - `catchingFish:390-393`: at `timeUntilLured <= 0`,
//!   `timeUntilHooked = Mth.nextInt(random, 20, 80)`; `:358-365`: at
//!   `timeUntilHooked <= 0` the splash sound plays, `nibble =
//!   Mth.nextInt(random, 20, 40)` and `DATA_BITING = true`; `:320-326`: the
//!   nibble decrements per bobbing tick and is NOT touched by Lure.
//! - `catchingFish:309-318`: `fishingSpeed` = 1, +1 only when raining at the
//!   hook (25%/tick) and -1 only when the sky is not visible (50%/tick); the
//!   `clear_weather` fixture keeps it at exactly 1 every tick.
//!
//! What IS assertable per-seed with Lure (this file):
//! 1. the enchantment is on the rod over the wire (PRECONDITION read-back);
//! 2. the bite never arrives before the strict reduced floor
//!    `spawn + 2 + 1 + 1 + 20 = spawn + 24` (t0 >= spawn+2, one setting
//!    tick, accepted R >= 1, H >= 20) — asserted with the same -3
//!    observation slack `fishing_deep.rs` T2 uses for its floor;
//! 3. the nibble duration stays `nextInt(20,40)` — Lure must not leak into
//!    it;
//! 4. the splash sound couples to the bite tick.
//! What is NOT assertable per-seed: an upper bound (the re-roll geometric
//! tail — see above) and therefore the falsification of an IGNORED Lure
//! (an ignored Lure also satisfies every floor). That limitation is recorded
//! in the area doc; the monotonic-reduction claim is an expectation-level
//! property (E[R] shifts down by exactly lureSpeed), not a per-seed one.

use super::edge_drops_support::dual;
use super::edge_drops_support::{SPAWN, op_player, wait};
use super::edge_fish2_support::{
    DATA_BITING, cast_rod, clear_weather, equip_enchanted_rod, is_named_sound, open_water_pool,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::{Spec, fmt_events};

/// VANILLA: module docs — Lure III rod, open water, dry weather, open sky.
/// PATH: FishingRodItem.use (captures lureSpeed = 300) -> FishingHook
///   constructor clamp -> catchingFish re-rolling timeUntilLured until
///   `nextInt(100,600) - 300 > 0` -> timeUntilHooked nextInt(20,80) ->
///   splash + DATA_BITING + nibble nextInt(20,40).
/// EXPECT: the rod in hotbar.0 carries exactly `enchantments={lure:3}`
///   (wire read-back); `DATA_BITING` arrives no earlier than spawn+21 (strict
///   floor spawn+24 minus 3 ticks of observation slack); the splash sound
///   shares the bite tick with volume 0.25, source NEUTRAL (6) and pitch in
///   [0.6, 1.4]; `DATA_BITING` clears 19..=43 ticks after the bite (nibble
///   20..=40 untouched by Lure).
/// WHY: accepted timeUntilLured >= 1 and timeUntilHooked >= 20 are inclusive
///   (`Mth.java:140-141`); the first catching-fish tick is at least
///   spawn+2; re-rolls only ever DELAY the bite, so the floor is strict for
///   every seed.
/// DETECTS: a bite state machine that ignores the floor (instant bites),
///   Lure leaking into the nibble range, a missing/mis-volumed splash, or a
///   rod that silently loses its enchantment component.
/// LIMITS: no strict upper bound exists with Lure (re-roll geometric tail,
///   module docs) — an ignored Lure is not falsifiable per-seed here; the
///   bounded wait is 450 ticks (strict max 385 + re-roll margin ~1e-26
///   failure probability), so a pathologically late bite fails the wait
///   instead. SmolMC's bobber currently never enters the bite machine
///   (water-surface/equilibrium finding + no catchingFish), so on SmolMC the
///   test stops at the bounded bite wait — a valid MISSING defect report.
async fn lure_three_reduced_floor_and_untouched_nibble(b: &Backend) {
    let a = op_player(b, "LureAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "LureAngler", &[(0, "fishing_rod", 1)]).await;
    clear_weather(b, &a, "LureAngler").await;
    equip_enchanted_rod(b, &a, "LureAngler", "lure", 3).await;
    open_water_pool(b).await;

    let (spawn_tick, hook) = cast_rod(b, &a, 1, 80.0).await;
    let mark = a.mark();
    // Exact per-tick wait: the floor and the nibble window are asserted
    // against the observed tick, which must not be smeared by chunking.
    let ev = wait(
        b,
        &a,
        mark,
        450,
        &format!(
            "DATA_BITING (index {DATA_BITING}) for the Lure-III bobber #{hook} \
             within the reduced window"
        ),
        |ev| super::edge_fish2_support::biting_in(ev, hook),
    )
    .await;
    let bite = super::edge_fish2_support::bite_tick(&ev, hook)
        .expect("wait returned: the biting event is present");
    assert!(
        bite >= spawn_tick + 21,
        "DATA_BITING arrived at {bite}, only {} ticks after the spawn at \
         {spawn_tick}; with Lure III the earliest vanilla bite is \
         spawn+2+1+1+20 = spawn+24 (timeUntilLured re-rolls until > 0, then \
         timeUntilHooked >= 20 inclusive: FishingHook.java:390-397,358-365; \
         Mth.java:140-141); the floor is asserted with the -3 observation \
         slack fishing_deep.rs T2 uses:\n{}",
        bite - spawn_tick,
        fmt_events(&ev[ev.len().saturating_sub(30)..])
    );

    // The splash couples to the bite tick (FishingHook.java:359-365).
    let splash = ev.iter().find_map(|e| match &e.pkt {
        Cb::Sound {
            sound,
            inline,
            source,
            volume,
            pitch,
            ..
        } if is_named_sound(e, "entity.fishing_bobber.splash") => {
            Some((*source, *volume, *pitch, e.tick))
        }
        _ => None,
    });
    let (source, volume, pitch, splash_tick) = splash.unwrap_or_else(|| {
        panic!(
            "missing FISHING_BOBBER_SPLASH at the Lure-III bite tick {bite} \
             (FishingHook.java:359):\n{}",
            fmt_events(&ev)
        )
    });
    assert_eq!(
        source, 6,
        "splash source must be NEUTRAL (SoundSource ordinal 6)"
    );
    assert_eq!(
        volume, 0.25,
        "splash volume must be 0.25F (FishingHook.java:359)"
    );
    assert!(
        (0.6..=1.4).contains(&pitch),
        "splash pitch {pitch} outside [0.6, 1.4] (FishingHook.java:359)"
    );
    assert!(
        splash_tick >= bite.saturating_sub(2) && splash_tick <= bite + 3,
        "splash at tick {splash_tick} is not concurrent with the bite at {bite}"
    );

    // Lure must not touch the nibble: cleared 19..=43 ticks after the bite
    // (nibble = nextInt(20,40), FishingHook.java:364,320-326).
    let mark2 = a.mark();
    wait(
        b,
        &a,
        mark2,
        60,
        "DATA_BITING cleared after the Lure-III nibble",
        |ev| {
            ev.iter().any(|e| {
                matches!(
                    &e.pkt,
                    Cb::EntityData { id, values }
                        if *id == hook && values.iter().any(|(k, v)| *k == DATA_BITING
                            && matches!(v, MetaValue::Bool(false)))
                )
            })
        },
    )
    .await;
    let ev2 = a.events_since(mark2);
    let cleared = ev2
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == hook => values
                .iter()
                .any(|(k, v)| *k == DATA_BITING && matches!(v, MetaValue::Bool(false)))
                .then_some(e.tick),
            _ => None,
        })
        .expect("clearing event present");
    assert!(
        cleared >= bite + 19 && cleared <= bite + 43,
        "nibble lasted {} ticks under Lure III (bite {bite}, clear {cleared}); \
         Lure reduces only timeUntilLured (FishingHook.java:396) — the nibble \
         stays nextInt(20,40) inclusive (:364,320-326)",
        cleared - bite
    );
    a.assert_healthy();
}

dual! {
    enchant_lure_three_reduced_floor_and_untouched_nibble / stock_enchant_lure_three_reduced_floor_and_untouched_nibble => lure_three_reduced_floor_and_untouched_nibble();
}
