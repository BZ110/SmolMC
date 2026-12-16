//! `edge_tax_golem_copper` — the COPPER GOLEM slice (T3, INFRA-safe subset):
//! the honeycomb-wax / axe-scrape state machine. Status: AWAITING VALIDATION
//! (stock witnesses carry the contract — SmolMC cannot summon golems, see
//! the support mask inventory).
//!
//! The oxidation-progress, statue-conversion and lightning-de-oxidation
//! surfaces are excluded/blocked — see `edge_tax_golem_support.rs`
//! (504000–552000-tick wait; 0.0058/tick RNG; the missing harness codec for
//! `WEATHERING_COPPER_STATE`/`COPPER_GOLEM_STATE` + the proposed patch).
//!
//! All expectations come from `unz/net/minecraft/world/entity/animal/golem/
//! CopperGolem.java`; citations inline.

use super::edge_spawn_support::summon;
use super::edge_tax_golem_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Spec, fmt_events};

const OP_COPPER: &str = "TaxGoCu";
const COPPER_POS: [f64; 3] = [10.5, 64.0, 8.5];
/// The golem's block cell (floor of the summon position).
const CELL: [i32; 3] = [10, 64, 8];

/// VANILLA: `CopperGolem.mobInteract` (`CopperGolem.java:208-265`) +
/// `updateWeathering` (`:267-289`): a fresh golem has
/// `nextWeatheringTick = -1` (`:81`), so the honeycomb branch
/// (`is(HONEYCOMB) && tick != -2`, `:235-242`) fires: levelEvent 3003 at the
/// golem cell (`:238`), `HONEYCOMB_WAX_ON` (BLOCKS source, 1.0/1.0, `:239`),
/// `tick = -2` (`:240`), consume 1 (`usePlayerItem`, `:241`). The AXES branch
/// `is(AXES) && tick == -2` (`:243-248`): `AXE_SCRAPE` (`:244`), levelEvent
/// 3004 (`:245`), `tick = -1` (`:246`), `hurtAndBreak(1)` (`:247`). The
/// de-oxidising axe branch (`:250-260`) needs a NON-UNAFFECTED weather
/// state — a fresh golem is UNAFFECTED (`:163`) → PASS. A second honeycomb
/// while `tick == -2` fails the `:235` gate → PASS (no 3003, no consume).
/// PATH: NoAI golem (stationary; `Mob.isEffectiveAi` gates the brain,
/// `Mob.java:1418-1419` + `LivingEntity.java:3261-3264`) → interact sequence
/// with item swaps → level events + sounds + held counts.
/// EXPECT: axe-on-fresh: NOTHING (no scrape sound, no 3004/3005, axe kept);
/// wax: one 3003 at CELL + one wax_on 1.0/1.0 + count 2→1; wax-again:
/// NOTHING + count stays 1; scrape: one AXE_SCRAPE 1.0/1.0 + one 3004 at
/// CELL + axe kept; re-wax: one MORE 3003 + wax_on + count 1→0 (the scrape
/// reset -2 → -1 re-opened the wax gate — the ordering proof).
/// WHY: the tick state machine `-1 → -2 (wax) → -1 (scrape) → -2 (re-wax)`
/// is fully observable through the three level-event ids and the two sounds;
/// `usePlayerItem` consumes exactly 1.
/// DETECTS: wax/scrape gate inversions, wrong level-event ids, consume on
/// PASS, missing re-wax after scrape, position drift of the level event.
/// LIMITS: `tick = -1` after scraping schedules the NEXT oxidation ≥
/// 504000–552000 ticks out (`:269-270`) — unobservable here (exclusion);
/// axe durability loss has no exact wire assertion.
async fn sc_copper_golem_wax_scrape_rewax_order(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP_COPPER, [8.5, 64.0, 8.5]).await;
    inventory(b, &a, OP_COPPER, &[(0, "wooden_axe", 1)]).await;
    let golem = summon(b, &a, "copper_golem", COPPER_POS, "{NoAI:1b}").await;
    assert!(
        antenna_slot(&golem.events, golem.id).is_none(),
        "setup: a fresh copper golem pairs with NO equipment row"
    );

    // Phase 1 — axe on the fresh (tick = -1, UNAFFECTED) golem: PASS.
    let m = a.mark();
    poke(b, &a, golem.id).await;
    steps(b, 2).await;
    let ev = a.events_since(m);
    assert!(
        sound_reports(&ev, "item.axe.scrape").is_empty()
            && level_events(&ev, LEVEL_EVENT_SCRAPE_WAXED).is_empty()
            && level_events(&ev, LEVEL_EVENT_SCRAPE_DEOX).is_empty(),
        "vanilla: an unwaxed, unoxidised golem fails BOTH axe branches \
         (CopperGolem.java:243 needs tick == -2; :250-253 needs weather \
         != UNAFFECTED) → PASS:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(slot(&a, 36).count, 1, "vanilla: PASS does not wear the axe");

    // Phase 2 — wax (honeycomb, tick -1 → -2).
    inventory(b, &a, OP_COPPER, &[(0, "honeycomb", 2)]).await;
    assert_eq!(slot(&a, 36).count, 2, "setup: 2 honeycomb selected");
    let m = a.mark();
    poke(b, &a, golem.id).await;
    let ev = await_event(b, &a, m, 6, "the wax level event", |ev| {
        !level_events(ev, LEVEL_EVENT_WAX).is_empty()
    })
    .await;
    let wax = level_events(&ev, LEVEL_EVENT_WAX);
    assert_eq!(
        wax.len(),
        1,
        "vanilla: exactly one 3003 per wax (CopperGolem.java:238), got \
         {wax:?}:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(wax[0].1, CELL, "vanilla: the 3003 rides the golem cell");
    assert_one_sound_exact(&ev, "item.honeycomb.wax_on", 1.0, 1.0, "the wax");
    assert_eq!(slot(&a, 36).count, 1, "vanilla: usePlayerItem consumes 1");

    // Phase 3 — second wax while tick == -2: PASS.
    let m = a.mark();
    poke(b, &a, golem.id).await;
    steps(b, 2).await;
    let ev = a.events_since(m);
    assert!(
        level_events(&ev, LEVEL_EVENT_WAX).is_empty()
            && sound_reports(&ev, "item.honeycomb.wax_on").is_empty(),
        "vanilla: the honeycomb branch requires tick != -2 \
         (CopperGolem.java:235) → second wax is PASS:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(slot(&a, 36).count, 1, "vanilla: PASS consumes nothing");

    // Phase 4 — scrape the waxed golem (tick -2 → -1).
    inventory(b, &a, OP_COPPER, &[(0, "wooden_axe", 1)]).await;
    let m = a.mark();
    poke(b, &a, golem.id).await;
    let ev = await_event(b, &a, m, 6, "the scrape level event", |ev| {
        !level_events(ev, LEVEL_EVENT_SCRAPE_WAXED).is_empty()
    })
    .await;
    assert_eq!(
        level_events(&ev, LEVEL_EVENT_SCRAPE_WAXED)
            .iter()
            .map(|(_, p)| *p)
            .collect::<Vec<_>>(),
        vec![CELL],
        "vanilla: exactly one 3004 at the golem cell (CopperGolem.java:245)"
    );
    assert_one_sound_exact(&ev, "item.axe.scrape", 1.0, 1.0, "the scrape");
    assert_eq!(
        slot(&a, 36).count,
        1,
        "vanilla: hurtAndBreak does not consume the stack"
    );

    // Phase 5 — re-wax: the scrape reset the gate (tick -1) → 3003 again.
    inventory(b, &a, OP_COPPER, &[(0, "honeycomb", 1)]).await;
    let m = a.mark();
    poke(b, &a, golem.id).await;
    let ev = await_event(b, &a, m, 6, "the re-wax level event", |ev| {
        !level_events(ev, LEVEL_EVENT_WAX).is_empty()
    })
    .await;
    assert_eq!(
        level_events(&ev, LEVEL_EVENT_WAX)
            .iter()
            .map(|(_, p)| *p)
            .collect::<Vec<_>>(),
        vec![CELL],
        "vanilla: re-wax fires 3003 again (CopperGolem.java:235 gate open \
         after the scrape reset tick to -1, :246)"
    );
    assert_one_sound_exact(&ev, "item.honeycomb.wax_on", 1.0, 1.0, "the re-wax");
    assert_eq!(
        slot(&a, 36).count,
        0,
        "vanilla: the last honeycomb consumed"
    );
    a.assert_healthy();
}

dual! {
    copper_golem_wax_scrape_rewax_order / stock_copper_golem_wax_scrape_rewax_order => sc_copper_golem_wax_scrape_rewax_order();
}
