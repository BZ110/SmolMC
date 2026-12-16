//! Second stock-witness batch for the committed ENT slice
//! (`entities/fishing_deep.rs`, `loot_xp_matrix.rs`, `lifecycle_deep.rs`),
//! complementing `ent_stock_witness.rs` / `ent_stock_witness_arrows.rs`.
//!
//! Stock-only (`#[ignore = "requires stock vanilla 26.3"]`, run with
//! `-- --ignored --test-threads=2`); each witness cites the committed
//! SmolMC test it pins in its `PINNED:` doc line. Expected values come only
//! from `unz/net/minecraft/**` and `unz/data/minecraft/**` (re-verified per
//! witness); a stock failure means the witness expectation or setup is wrong
//! — reconstruct from `unz/`, never accept, skip, or weaken.
//!
//! Status: AWAITING VALIDATION.
//!
//! Shared stock observation facts reused here (traced in the sibling witness
//! files and re-confirmed against `unz/` for this batch):
//! - `EntityTypes.FISHING_BOBBER` syncs every 5 ticks
//!   (`world/entity/EntityTypes.java:355`, `.updateInterval(5)`), so bobber
//!   position/flag observations are granular to 5 ticks; the fishing
//!   assertions below therefore use bounds that absorb that granularity.
//! - Retrieval is processed by `pollTask()` while frozen: send the retrieve
//!   `use_item`, `stock.quiet()` so the packet reaches the server, then
//!   `step(1)` (the pattern proven by `protocol/stock_reference.rs`
//!   `stock_containers_fluids_and_fishing_match_expectations`, grounded wear
//!   = 2). `FishingRodItem.use` (29-31) retrieves whenever
//!   `player.fishing != null` and applies `hurtAndBreak(dmg, ...)`.
//! - `ExperienceOrb`'s `DATA_VALUE` is the first subclass accessor after
//!   `Entity`'s eight base accessors → synched-data index 8
//!   (`world/entity/ExperienceOrb.java:33`; `Entity.java:257-271`).
//! - `FishingHook.retrieve` spawns the loot `ExperienceOrb` at the OWNER's
//!   position (`FishingHook.java:486`: `owner.getX(), owner.getY() + 0.5,
//!   owner.getZ() + 0.5`), so the orb is collected almost immediately; its
//!   spawn-sync `AddEntity` + `SetEntityData` (value) still arrive first.

use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::stock::Stock;
use crate::vanilla_likeness::vanilla;

// ---------------------------------------------------------------------------
// Shared fishing scenario helpers.
// ---------------------------------------------------------------------------

/// Water pool footprint copied from the committed `fishing_deep.rs` `POOL`
/// (x -2..=3, z 1..=19 at y = 63): a pitch-80 cast from [0.5, 64.0, 0.5]
/// lands within a few blocks, and the pool spans the landing zone.
const POOL: (i32, i32, i32, i32) = (-2, 3, 1, 19);

/// Starts a fresh stock server with one angler holding a rod at
/// [0.5, 64.0, 0.5], pitch 80, mob spawning off (no entity can hook the
/// bobber and change its state). Returns (stock, client).
async fn start_angler(name: &str) -> (Stock, crate::vanilla_likeness::harness::Client) {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join(name).await;
    stock.freeze().await;
    stock
        .run("gamerule doMobSpawning false", "doMobSpawning")
        .await;
    stock.clear(name).await;
    stock.give(name, "minecraft:fishing_rod", 1).await;
    stock.tp(name, [0.5, 64.0, 0.5], Some((0.0, 80.0))).await;
    stock.step(1).await;
    (stock, a)
}

/// Fills the `POOL` footprint with level-0 water sources at y = 63
/// (a fixture: the behaviour under test is the bobber's fishing loop once
/// it is in water). Sources do not spread, so the pool is stable.
async fn fill_pool(stock: &Stock) {
    for x in POOL.0..=POOL.1 {
        for z in POOL.2..=POOL.3 {
            stock.setblock([x, 63, z], "minecraft:water[level=0]").await;
        }
    }
}

/// Casts the rod and returns the bobber id plus its AddEntity tick.
async fn cast_and_find_hook(
    stock: &Stock,
    a: &crate::vanilla_likeness::harness::Client,
) -> (i32, u64) {
    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 80.0));
    stock.step(1).await;
    let ev = a.events_since(mark);
    let (hook, tick) = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("fishing_bobber") => {
                Some((id, e.tick))
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: fishing_bobber AddEntity after casting:\n{}",
                fmt_events(&ev)
            )
        });
    (hook, tick)
}

/// Waits until the client observes the hook inside the pool's water slab
/// (committed `fishing_deep.rs` entry predicate). Returns the observed entry
/// tick computed from the AddEntity stamp + stepped ticks (stock has no
/// `s.now()`); bounded at 60 ticks. `None` means never observed.
async fn wait_pool_entry(
    stock: &Stock,
    a: &crate::vanilla_likeness::harness::Client,
    hook: i32,
    spawn_tick: u64,
) -> Option<u64> {
    for j in 0..60u64 {
        let inside = {
            let st = a.st();
            st.entities.get(&hook).is_some_and(|e| {
                e.pos[0] >= POOL.0 as f64
                    && e.pos[0] < (POOL.1 + 1) as f64
                    && e.pos[2] >= POOL.2 as f64
                    && e.pos[2] < (POOL.3 + 1) as f64
                    && e.pos[1] > 62.5
                    && e.pos[1] < 63.95
            })
        };
        if inside {
            return Some(spawn_tick + j);
        }
        stock.step(1).await;
    }
    None
}

/// Steps tick-by-tick (exact stamps) until `DATA_BITING` (entity-data index
/// 9, `FishingHook.java:63,122` defined after `DATA_HOOKED_ENTITY` at index
/// 8, `:62,121`) is true for `hook`; returns its event tick. Bounded at
/// `max` ticks.
async fn wait_biting_exact(
    stock: &Stock,
    a: &crate::vanilla_likeness::harness::Client,
    hook: i32,
    mark: usize,
    max: u64,
) -> Option<u64> {
    for _ in 0..max {
        stock.step(1).await;
        let bite = a.events_since(mark).iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == hook => values
                .iter()
                .any(|(k, v)| *k == 9 && matches!(v, MetaValue::Bool(true)))
                .then_some(e.tick),
            _ => None,
        });
        if bite.is_some() {
            return bite;
        }
    }
    None
}

// ---------------------------------------------------------------------------
// 1. shouldStopFishing distance gate (32 blocks).
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/projectile/FishingHook.java` `shouldStopFishing`
///   (260-274): every tick, unless the owner can interact with the level,
///   holds a rod in either hand, and satisfies `distanceToSqr(owner) <=
///   1024.0D` (32 blocks), the hook calls `this.discard()` — the rod itself
///   is never damaged by that path (`discard`, not `hurtAndBreak`).
/// PATH: ServerLevel tick -> FishingHook.tick -> shouldStopFishing ->
///   discard -> RemoveEntities broadcast.
/// EXPECT: a bobber resting on dry ground (pitch-80 cast, `on_ground`
///   observed), then the angler teleported to [40.5, 64.0, 0.5] (distance
///   from the hook >= 40 - 3 = 37 blocks, distanceToSqr >= 1369 > 1024),
///   is removed by RemoveEntities within 20 stepped ticks, while the rod
///   stays in hand undamaged.
/// WHY: the gate constant is exactly 1024.0D squared blocks
///   (`FishingHook.java:267`); 40 blocks east gives distanceToSqr >= 1369,
///   far past it, and the discard happens on the first hook tick after the
///   teleport, so a 20-tick bound is generous. Positive trigger evidence in
///   the same witness: the hook AddEntity is observed, `on_ground` flips
///   true (landing), the hook is tracked before the teleport, and the rod is
///   asserted still present afterwards.
/// DETECTS: hooks surviving arbitrarily far casts, a distance gate other
///   than 32 blocks, or a distance discard that also wears the rod.
/// LIMITS: the gate's near side (persistence at <= 32 blocks) is pinned by
///   `ent_stock_witness.rs::stock_bobber_on_dry_ground_persists_past_the_1200_life_boundary`
///   (angler stays put); dry terrain only; single teleport (stock `tp` is
///   console-authoritative, so no movement-validation confound). Stock
///   wall-time estimate: ~20-30 s.
/// PINNED: `entities::fishing_deep::bobber_is_discarded_when_angler_moves_past_32_blocks`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_bobber_is_discarded_when_angler_moves_past_32_blocks() {
    let (stock, a) = start_angler("FarCaster").await;
    let (hook, _spawn) = cast_and_find_hook(&stock, &a).await;

    // Landing: on_ground flips every tick on dry ground and syncs every 5
    // ticks (REFERENCE.md finding #3), so a bounded 40-tick scan observes a
    // grounded sample while the oscillation lasts (same pattern as the
    // committed persistence witness).
    let mut landed = false;
    for _ in 0..41 {
        if a.st().entities.get(&hook).is_some_and(|e| e.on_ground) {
            landed = true;
            break;
        }
        stock.step(1).await;
    }
    assert!(
        landed,
        "PRECONDITION: bobber #{hook} must report on_ground within 40 ticks \
         of the pitch-80 cast onto dry smolmc-flat ground:\n{}",
        fmt_events(&a.events_since(0))
    );
    assert!(
        a.st().entities.contains_key(&hook),
        "PRECONDITION: bobber #{hook} must be tracked before the teleport"
    );

    // Teleport 40 blocks east: distanceToSqr to the resting hook >= 1369 >
    // 1024 (the hook landed within ~3 blocks of the cast point).
    let mark = a.mark();
    stock
        .tp("FarCaster", [40.5, 64.0, 0.5], Some((0.0, 80.0)))
        .await;
    let mut removed: Option<u64> = None;
    for _ in 0..20 {
        stock.step(1).await;
        removed = a.events_since(mark).iter().find_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&hook) => Some(e.tick),
            _ => None,
        });
        if removed.is_some() {
            break;
        }
    }
    let events = a.events_since(mark);
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "bobber #{hook} must be discarded once the angler is 40 blocks \
             away (distanceToSqr >= 1369 > 1024.0D, FishingHook.java:260-274 \
             shouldStopFishing; the scan above is bounded at 20 stepped \
             ticks after the teleport):\n{}",
            fmt_events(&events)
        )
    });
    let rod = a.st().inventory[36].clone();
    assert_eq!(
        (rod.name(), rod.damage()),
        ("fishing_rod", None),
        "the rod stays in hand and undamaged — the distance gate discards \
         the hook without hurting the rod (FishingHook.java:271 discard; \
         only FishingRodItem.use calls hurtAndBreak, 29-31); removed at \
         {removed}:\n{}",
        fmt_events(&events)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 2. Bite-timing state machine: window, splash, nibble clear.
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/projectile/FishingHook.java` `catchingFish`
///   (307-400): the first bobbing-in-water tick sets `timeUntilLured =
///   Mth.nextInt(random, 100, 600)` minus `lureSpeed` (395-396; both ends
///   inclusive, `util/Mth.java:140-141`); each later bobbing tick decrements
///   it by `fishingSpeed` (+1 only raining at the hook p=0.25, -1 only with
///   no sky visibility p=0.5 — 312-318; a fresh clear-sky world keeps it 1).
///   At `<= 0` (391-394) `timeUntilHooked = Mth.nextInt(random, 20, 80)`;
///   when that reaches `<= 0` (358-365) the hook plays
///   `FISHING_BOBBER_SPLASH` at volume `0.25F` and pitch
///   `1.0 + (nextFloat - nextFloat) * 0.4` (359; `Entity.getSoundSource` =
///   `SoundSource.NEUTRAL`, `Entity.java:4037-4039`, enum ordinal 6,
///   `sounds/SoundSource.java:5`), sets `nibble = Mth.nextInt(random, 20, 40)`
///   and `DATA_BITING = true` (364-365). The nibble decrements per bobbing
///   tick (320-321) and clears `DATA_BITING` at nibble <= 0 (322-326).
///   `DATA_BITING` is entity-data index 9 (`FishingHook.java:63,122`, after
///   `DATA_HOOKED_ENTITY` index 8, `:62,121`, after `Entity`'s eight base
///   accessors, `Entity.java:257-271`).
/// PATH: use_item -> hook spawn -> BOBBING in pool water -> catchingFish ->
///   SynchedEntityData index 9 -> ClientboundSetEntityDataPacket; sound via
///   the level broadcast (stamped at the splash tick).
/// EXPECT: with the bobber floating in the open-water pool, `DATA_BITING`
///   true arrives no earlier than spawn+120 and no later than the observed
///   water entry +690 ticks (vanilla window: lure 100..600 + hooked 20..80
///   from the first bobbing tick, which is >= spawn+1), a splash sound with
///   source NEUTRAL (6), volume 0.25 and pitch in [0.6, 1.4] accompanies it
///   within [bite-2, bite+3], and `DATA_BITING` clears 20..=40 ticks after
///   the bite (nibble 20..=40, source-exact: FishingHook.java:364 set,
///   :322-326 clear at nibble <= 0).
/// WHY: exact per-tick stepping keeps the stamps exact; the +690 entry bound
///   absorbs the 5-tick position-sync granularity of the entry observation
///   (the observed entry is >= the true entry, so the vanilla hard bound
///   entry_true+680 stays inside entry_obs+690). Volume 0.25 and pitch
///   endpoints are wire-exact (f32); pitch's open range (0.6, 1.4) is
///   asserted with closed endpoints because binary32 rounding can land on an
///   endpoint (committed-test argument).
/// DETECTS: missing bite state machine, wrong lure/hooked/nibble ranges,
///   missing or mis-volumed splash, a splash detached from the bite tick.
/// LIMITS: dry weather (fresh world; fishingSpeed stays 1), no fish entities
///   (doMobSpawning off, so `hookedIn` stays null and the nibble branch is
///   the only one reachable), one pool; the RNG draws (lure/hooked/nibble
///   values) are only bounded, never asserted exactly (AUTHORING §3). Stock
///   wall-time estimate: ~2.5-4 min (up to 750 per-tick steps for the lure
///   phase).
/// PINNED: `entities::fishing_deep::water_bobber_bites_in_window_with_splash_and_clears_nibble`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_water_bobber_bites_in_window_with_splash_and_clears_nibble() {
    let (stock, a) = start_angler("WetWitness").await;
    fill_pool(&stock).await;
    // Fixture read-back (positive precondition evidence): the client sees
    // the pool cells at the entry zone.
    for pos in [[0, 63, 5], [0, 63, 12], [1, 63, 18]] {
        assert_eq!(
            a.st().block(pos),
            Some(vanilla::state("water", &[("level", "0")])),
            "water fixture cell {pos:?} not visible to the client after fill"
        );
    }

    let mark = a.mark();
    let (hook, spawn_tick) = cast_and_find_hook(&stock, &a).await;
    let entry = wait_pool_entry(&stock, &a, hook, spawn_tick)
        .await
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: bobber #{hook} must be observed inside the water \
             pool within 60 ticks of the cast (pitch 80 onto the y=63 pool):\n{}",
                fmt_events(&a.events_since(mark))
            )
        });

    let bite = wait_biting_exact(&stock, &a, hook, mark, 750)
        .await
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION/window: DATA_BITING must arrive within 750 ticks \
             of the cast (vanilla max: lure <= 600 + hooked <= 80 from the \
             first bobbing tick, FishingHook.java:395,392,364; entry at \
             {entry}):\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert!(
        bite >= spawn_tick + 120,
        "DATA_BITING arrived {bite} ticks after spawn {spawn_tick}; vanilla \
         cannot set it before spawn+120 (timeUntilLured >= 100 then \
         timeUntilHooked >= 20, FishingHook.java:395,392,364)"
    );
    assert!(
        bite <= entry + 690,
        "DATA_BITING arrived {bite} ticks after the observed water entry \
         {entry}; vanilla sets it at most 680 bobbing ticks after the first \
         one (FishingHook.java:395,392,364; the +10 covers the 5-tick \
         position-sync granularity of the entry observation)"
    );

    // The splash sound shares the bite tick (± packet-stamp granularity).
    let events = a.events_since(mark);
    let splash_id = vanilla::sound("entity.fishing_bobber.splash");
    let splash = events.iter().find_map(|e| match &e.pkt {
        Cb::Sound {
            sound,
            inline,
            source,
            volume,
            pitch,
            ..
        } if *sound == splash_id || inline.as_deref() == Some("entity.fishing_bobber.splash") => {
            Some((*source, *volume, *pitch, e.tick))
        }
        _ => None,
    });
    let (source, volume, pitch, splash_tick) = splash.unwrap_or_else(|| {
        panic!(
            "missing FISHING_BOBBER_SPLASH at the bite tick {bite} \
             (FishingHook.java:359):\n{}",
            fmt_events(&events)
        )
    });
    assert_eq!(
        source, 6,
        "splash source must be NEUTRAL (SoundSource ordinal 6, \
         sounds/SoundSource.java:5; Entity.java:4037-4039)"
    );
    assert_eq!(
        volume, 0.25,
        "splash volume must be 0.25F (FishingHook.java:359)"
    );
    assert!(
        (0.6..=1.4).contains(&pitch),
        "splash pitch {pitch} outside [0.6, 1.4] (1.0 + (nextF - nextF)*0.4, \
         FishingHook.java:359)"
    );
    assert!(
        splash_tick >= bite.saturating_sub(2) && splash_tick <= bite + 3,
        "splash at tick {splash_tick} is not concurrent with the bite at \
         {bite} (both are set in the same catchingFish call, \
         FishingHook.java:358-365)"
    );

    // Nibble: set to nextInt(20,40) at the bite tick, decremented per
    // bobbing tick, clearing DATA_BITING at bite+20..=bite+40.
    let mut cleared: Option<u64> = None;
    for _ in 0..60 {
        stock.step(1).await;
        cleared = a.events_since(mark).iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == hook && e.tick > bite => values
                .iter()
                .any(|(k, v)| *k == 9 && matches!(v, MetaValue::Bool(false)))
                .then_some(e.tick),
            _ => None,
        });
        if cleared.is_some() {
            break;
        }
    }
    let cleared = cleared.unwrap_or_else(|| {
        panic!(
            "DATA_BITING must clear after the nibble expires (bite {bite}, \
             nibble 20..=40, FishingHook.java:364,320-326):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });
    assert!(
        cleared >= bite + 20 && cleared <= bite + 40,
        "nibble lasted {} ticks (bite {bite}, clear {cleared}); vanilla \
         nibble is nextInt(20,40) inclusive (FishingHook.java:364,320-326)",
        cleared as i64 - bite as i64
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 3. Retrieval during a nibble: wear 1, one loot stack, one orb [1,6].
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/projectile/FishingHook.java` `retrieve` (457-504):
///   retrieving while `nibble > 0` and `hookedIn == null` rolls
///   `BuiltInLootTables.FISHING` once (`unz/data/minecraft/loot_table/gameplay/
///   fishing.json`: one pool, rolls=1, weighted junk 10 / treasure 5 (gated
///   `in_open_water`) / fish 85), and per rolled stack spawns ONE `ItemEntity`
///   thrown toward the owner plus ONE `ExperienceOrb` worth
///   `random.nextInt(6) + 1` in [1,6] at the OWNER's position (486), then
///   sets `dmg = 1` (492) — overridden to 2 only when the hook `onGround()`
///   (495-497). `FishingRodItem.use` (29-31) applies `hurtAndBreak(dmg)`.
///   The grounded wear=2 half is already pinned by `protocol/stock_reference.rs`
///   `stock_containers_fluids_and_fishing_match_expectations`; this witness
///   pins the FLOATING (wear-1) half plus the loot/orb contract.
/// PATH: retrieve use_item -> pollTask while frozen -> FishingHook.retrieve ->
///   addFreshEntity(ItemEntity) + addFreshEntity(ExperienceOrb) ->
///   AddEntity + SetEntityData; rod damage via inventory sync.
/// EXPECT: retrieving a nibbling bobber floating in open water (observed
///   `on_ground == false` at the bite) removes the hook, wears the rod by
///   exactly 1, spawns exactly one `item` AddEntity and exactly one
///   `experience_orb` whose synched index-8 Int value is in [1,6].
/// WHY: rolls=1 guarantees exactly one stack (fishing.json); the orb value
///   range is `nextInt(6)+1` (FishingHook.java:486); wear 1 is the non-
///   grounded branch (492 vs 495-497). The floating precondition is asserted
///   in the same witness before retrieving (a resting bobber would legally
///   wear 2, so the scenario would be testing the other branch).
/// DETECTS: missing loot/orb on catch, wrong nibble wear (0 or 2 while
///   floating), orb value outside [1,6], extra stacks per roll.
/// LIMITS: the loot *type* distribution is not statistically asserted (one
///   roll per run; junk/treasure/fish weights recorded in the area doc);
///   dry weather; no fish entities to hook. Stock wall-time estimate:
///   ~2.5-4 min (per-tick lure wait).
/// PINNED: `entities::fishing_deep::retrieving_biting_bobber_wears_rod_by_one_and_spawns_loot_and_orb`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_retrieving_a_nibbling_water_bobber_wears_the_rod_by_one_and_spawns_one_loot_item_and_an_orb_in_1_to_6()
 {
    let (stock, a) = start_angler("CatchWitness").await;
    fill_pool(&stock).await;
    let mark = a.mark();
    let (hook, spawn_tick) = cast_and_find_hook(&stock, &a).await;
    let _entry = wait_pool_entry(&stock, &a, hook, spawn_tick)
        .await
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: bobber #{hook} must be observed inside the water \
             pool within 60 ticks of the cast:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });

    let bite = wait_biting_exact(&stock, &a, hook, mark, 750)
        .await
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: DATA_BITING must arrive within 750 ticks (the \
             nibble is the retrieve-loot trigger, FishingHook.java:468):\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    // Scenario precondition: a floating bobber is NOT on ground; if the
    // server let it rest on the pool bottom, `retrieve` would legally return
    // 2 (495-497) and this scenario would test the grounded branch instead.
    let grounded = {
        let st = a.st();
        st.entities.get(&hook).map(|e| e.on_ground)
    };
    assert!(
        !grounded.unwrap_or(true),
        "bobber #{hook} must float (not on ground) during the nibble for \
         wear 1 (FishingHook.java:492 vs 495-497); observed on_ground={grounded:?} \
         at bite tick {bite}"
    );

    let retrieve_mark = a.mark();
    a.send(out::use_item(0, 2, 0.0, 80.0));
    stock.quiet().await;
    stock.step(1).await;
    let events = a.events_since(retrieve_mark);
    assert!(
        events
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&hook))),
        "retrieval removes the hook (FishingHook.java:499 discard):\n{}",
        fmt_events(&events)
    );

    let rod = a.st().inventory[36].clone();
    assert_eq!(rod.name(), "fishing_rod");
    assert_eq!(
        rod.damage(),
        Some(1),
        "retrieving during the nibble over water must wear the rod by \
         exactly 1 (FishingHook.java:492, not overridden because the hook \
         is not on ground; FishingRodItem.java:29-31 hurtAndBreak):\n{}",
        fmt_events(&events)
    );

    let orb_kind = vanilla::entity_type("experience_orb");
    let item_kind = vanilla::entity_type("item");
    let orbs: Vec<i32> = events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == orb_kind => Some(id),
            _ => None,
        })
        .collect();
    let items: Vec<i32> = events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == item_kind => Some(id),
            _ => None,
        })
        .collect();
    assert_eq!(
        items.len(),
        1,
        "the fishing loot table rolls exactly one stack (rolls=1, fishing.json) \
         and each stack spawns one ItemEntity (FishingHook.java:478-485):\n{}",
        fmt_events(&events)
    );
    assert_eq!(
        orbs.len(),
        1,
        "exactly one ExperienceOrb per rolled stack (FishingHook.java:486):\n{}",
        fmt_events(&events)
    );

    // Orb value: DATA_VALUE index 8. The orb spawns at the owner and is
    // collected within the same tick(s) (TakeItem + RemoveEntities arrive
    // almost immediately), so the value must be read from the EVENT stream
    // (the spawn-sync SetEntityData precedes any removal), never from the
    // live entity view — a removed orb leaves `st().entities`. Bounded.
    let orb = orbs[0];
    let mut value: Option<i32> = None;
    for _ in 0..10 {
        value = a
            .events_since(retrieve_mark)
            .iter()
            .find_map(|e| match &e.pkt {
                Cb::EntityData { id, values } if *id == orb => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Int(v)) => Some(*v),
                        _ => None,
                    })
                }
                _ => None,
            });
        if value.is_some() {
            break;
        }
        stock.step(1).await;
    }
    let value = value.unwrap_or_else(|| {
        panic!(
            "experience_orb #{orb} DATA_VALUE (index 8) never synced:\n{}",
            fmt_events(&a.events_since(retrieve_mark))
        )
    });
    assert!(
        (1..=6).contains(&value),
        "orb value {value} outside nextInt(6)+1 = [1,6] (FishingHook.java:486)"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 4. Cow death-loot row (loot-table bounds on stock).
// ---------------------------------------------------------------------------

/// VANILLA: `unz/data/minecraft/loot_table/entities/cow.json`: pool 0
///   `minecraft:leather`, count uniform [0..2] (rolls=1; the looting
///   modifier contributes nothing unenchanted); pool 1 `minecraft:beef`,
///   count uniform [1..3] (rolls=1; the `furnace_smelt` modifier's condition
///   — victim on fire or smelting attacker — is false here). Drop gates:
///   the scenario kills with a sword (player-attributed), satisfying
///   `dropExperience`'s `lastHurtByPlayerMemoryTime>0` XP gate; `cow.json`
///   itself carries no `killed_by_player` condition.
/// PATH: /summon cow -> creative sword hits -> death -> dropAllDeathLoot ->
///   ItemEntity AddEntity + SetEntityData index 8 (stack).
/// EXPECT: a player-killed cow drops leather 0..=2 and at least 1 beef, at
///   most 3, and nothing else; death is evidenced by EntityEvent(3) for the
///   cow before any drop assertion.
/// WHY: the counts are the table's own uniform ranges (re-derived from the
///   JSON above); zero leather is legal vanilla, beef is guaranteed by
///   min=1. Positive evidence: the cow AddEntity, the death event, and the
///   drop packets themselves are all observed in the same window.
/// DETECTS: wrong drop ids, out-of-range counts, missing guaranteed beef,
///   loot from a non-player kill leaking in.
/// LIMITS: creative player (never a mob target, so no confounding AI; loot
///   gates are unaffected by the killer's gamemode), night not needed (cows
///   do not burn), unenchanted sword, no fire (no smelt modifier); single
///   roll per run bounds ranges, not distributions. Stock wall-time: ~30-45 s.
/// PINNED: `entities::loot_xp_matrix::loot_matrix_cow_player_kill_drops_leather_0_to_2_and_beef_1_to_3`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_cow_killed_by_a_player_drops_leather_0_to_2_and_beef_1_to_3() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("Looter").await;
    stock.freeze().await;
    stock.gamemode("creative", "Looter").await;
    stock
        .run(
            "item replace entity Looter hotbar.0 with minecraft:diamond_sword 1",
            "Replaced ",
        )
        .await;
    stock.tp("Looter", [0.5, 64.0, 0.5], Some((0.0, 0.0))).await;
    stock.step(1).await;
    // Charge the first swing to full damage (Player.java:1167-1171,
    // baseDamageScaleFactor 0.2 + s^2*0.8; diamond sword delay 12.5 ticks).
    stock.step(14).await;

    // Mark BEFORE the summon: the console `summon` can flush the cow's
    // spawn-sync AddEntity before the command feedback returns (observed
    // 2026-12-15 gate run: the first run's window started after the AddEntity
    // and saw only the cow's later sync packets).
    let mark = a.mark();
    stock.summon("minecraft:cow", [2.5, 64.0, 0.5], None).await;
    stock.step(2).await;
    let cow_kind = vanilla::entity_type("cow");
    let cow = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cow_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: cow AddEntity after /summon:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert!(
        a.st().entities.contains_key(&cow),
        "PRECONDITION: cow #{cow} tracked after summon"
    );

    // Kill loop (max 3 full swings: 10 HP, 7.0 raw per full hit): re-approach
    // before each swing (knockback drift), attack, wait 13 ticks to recharge.
    let died = |a: &crate::vanilla_likeness::harness::Client| {
        a.events_since(mark)
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 3 } if id == cow))
    };
    for _ in 0..3 {
        if died(&a) {
            break;
        }
        let pos = {
            let st = a.st();
            st.entities.get(&cow).map(|e| e.pos)
        };
        let Some(p) = pos else { break };
        stock.tp("Looter", [p[0] - 1.0, p[1], p[2]], None).await;
        stock.step(1).await;
        a.send(out::attack(cow));
        stock.step(13).await;
    }
    stock.step(25).await;
    let ev = a.events_since(mark);
    assert!(
        died(&a)
            || ev
                .iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&cow))),
        "cow #{cow} did not die after up to 3 full-damage sword hits — the \
         loot row cannot be evaluated:\n{}",
        fmt_events(&ev)
    );

    // Drops: item AddEntity + EntityData index 8 (stack), summed per name.
    let item_kind = vanilla::entity_type("item");
    let mut counts: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
    for e in &ev {
        if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
            && kind == item_kind
            && let Some((name, n)) = ev.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: did, values } if *did == eid => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Stack(st)) => Some((st.name().to_string(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            })
        {
            *counts.entry(name).or_default() += n;
        }
    }
    for (item, n) in &counts {
        match item.as_str() {
            "leather" => assert!(
                (0..=2).contains(n),
                "cow dropped leather x{n} outside the vanilla uniform [0..2] \
                 (cow.json pool 0); got {counts:?}"
            ),
            "beef" => assert!(
                (1..=3).contains(n),
                "cow dropped beef x{n} outside the vanilla uniform [1..3] \
                 (cow.json pool 1); got {counts:?}"
            ),
            other => panic!(
                "cow dropped unexpected item {other} x{n}; the vanilla table \
                 allows only leather and beef; got {counts:?}\n{}",
                fmt_events(&ev)
            ),
        }
    }
    assert!(
        counts.get("beef").copied().unwrap_or(0) >= 1,
        "a player-killed cow must drop at least 1 beef (cow.json pool 1 \
         uniform min 1); got {counts:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 5. Zombie death XP: greedy orb split {3,1} or {3,1,1}.
// ---------------------------------------------------------------------------

/// VANILLA: an adult zombie has `xpReward = 5` (`world/entity/monster/
///   Monster.java:34`); on death `LivingEntity.dropExperience` (1663-1668,
///   gated on `lastHurtByPlayerMemoryTime > 0`, set by a player melee hit)
///   awards via `ExperienceOrb.awardWithDirection` (`world/entity/
///   ExperienceOrb.java:210-219`), which greedily spawns orbs of
///   `getExperienceValue(amount)` (357-358: 5 -> 3, then 1, then 1). The
///   third orb merges into the second only when a random id in [0,40) is
///   congruent to its id mod 40 (`tryMergeToExisting`/`canMerge`, 223-245;
///   p = 1/40), so vanilla itself yields either {3,1} or {3,1,1}. The orb
///   value synches at entity-data index 8 (`ExperienceOrb.java:33` after
///   `Entity.java:257-271`'s eight base accessors).
/// PATH: /summon zombie (night, creative killer) -> 3 full-damage sword hits
///   -> death -> dropExperience -> orb AddEntity + SetEntityData index 8.
/// EXPECT: killing a zombie spawns 2 or 3 `experience_orb` AddEntity whose
///   index-8 Int values are exactly {3,1} or {3,1,1} (sorted: [1,3] or
///   [1,1,3]).
/// WHY: 5 >= 3 picks 3 first, then 1+1 greedily (357-358); the merge is
///   probabilistic (p = 1/40 per orb), so both legal outcomes are accepted —
///   asserting one exact multiset would be a seed-dependent assertion
///   (AUTHORING §3). Zombie HP 20 vs 6.888 per full armor-reduced hit
///   (CombatRules.java:20-46, Zombie ARMOR 2.0) means 3 hits suffice.
/// DETECTS: missing orbs, wrong XP reward, non-greedy splitting, wrong
///   metadata index, orbs from a non-player kill.
/// LIMITS: night (`time set 18000`) so the zombie does not burn; creative
///   killer (never a mob target, no retaliation confound; drops/XP gates are
///   unaffected by gamemode); single kill, one merge sample. Stock wall-time:
///   ~1-1.5 min.
/// PINNED: `entities::loot_xp_matrix::zombie_death_experience_orbs_follow_vanilla_greedy_split`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_zombie_death_experience_orbs_follow_the_vanilla_greedy_split() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("OrbSplitter").await;
    stock.freeze().await;
    stock.time_set(18_000).await;
    stock.gamemode("creative", "OrbSplitter").await;
    stock
        .run(
            "item replace entity OrbSplitter hotbar.0 with minecraft:diamond_sword 1",
            "Replaced ",
        )
        .await;
    stock
        .tp("OrbSplitter", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    stock.step(14).await;

    // Mark BEFORE the summon (spawn-sync flush race, see the cow row note).
    let mark = a.mark();
    stock
        .summon("minecraft:zombie", [2.5, 64.0, 0.5], None)
        .await;
    stock.step(2).await;
    let zombie_kind = vanilla::entity_type("zombie");
    let zid = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == zombie_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: zombie AddEntity after /summon:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });

    let died = |a: &crate::vanilla_likeness::harness::Client| {
        a.events_since(mark)
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 3 } if id == zid))
    };
    for _ in 0..4 {
        if died(&a) {
            break;
        }
        let pos = {
            let st = a.st();
            st.entities.get(&zid).map(|e| e.pos)
        };
        let Some(p) = pos else { break };
        stock
            .tp("OrbSplitter", [p[0] - 1.0, p[1], p[2]], None)
            .await;
        stock.step(1).await;
        a.send(out::attack(zid));
        stock.step(13).await;
    }
    stock.step(25).await;
    let ev = a.events_since(mark);
    assert!(
        died(&a)
            || ev
                .iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&zid))),
        "zombie #{zid} did not die after up to 4 full-damage sword hits:\n{}",
        fmt_events(&ev)
    );

    let orb_kind = vanilla::entity_type("experience_orb");
    let mut values: Vec<i32> = Vec::new();
    for e in &ev {
        if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
            && kind == orb_kind
            && let Some(v) = ev.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: did, values } if *did == eid => {
                    values.iter().find_map(|(k, val)| match (k, val) {
                        (8, MetaValue::Int(v)) => Some(*v),
                        _ => None,
                    })
                }
                _ => None,
            })
        {
            values.push(v);
        }
    }
    values.sort_unstable();
    assert!(
        !values.is_empty(),
        "the killed zombie (xpReward = 5, Monster.java:34) must spawn \
         experience_orb entities (LivingEntity.dropExperience 1663-1668):\n{}",
        fmt_events(&ev)
    );
    assert!(
        values.len() == 2 || values.len() == 3,
        "5 XP must split into 2 or 3 orbs (greedy getExperienceValue; the \
         third orb merges with p = 1/40, ExperienceOrb.java:210-219, \
         223-245), got {values:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        values.iter().all(|&v| v == 1 || v == 3) && *values.last().unwrap() == 3,
        "5 XP must split greedily into orbs of value 3 then 1s \
         (ExperienceOrb.java:357-358): expected [1,3] or [1,1,3], got \
         {values:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}
// ---------------------------------------------------------------------------
// Tier 2: baby growth (bounded window), environmental-death loot/XP gates,
// feeding particles.
// ---------------------------------------------------------------------------

/// Newest BOOLEAN synched-data value for index `idx` of entity `target`
/// across `ev` (oldest first, newest wins).
fn latest_meta_bool(
    ev: &[crate::vanilla_likeness::harness::Event],
    target: i32,
    idx: u8,
) -> Option<bool> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == target => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (k, MetaValue::Bool(b)) if *k == idx => Some(*b),
                _ => None,
            })
        }
        _ => None,
    })
}

/// VANILLA: `world/entity/AgeableMob.java`: `aiStep` (196-223) increments
///   the age by exactly 1 per server tick while `canAgeUp()` (baby &&
///   !ageLocked); `setAge` (145-154) flips `DATA_BABY_ID` (index 16: after
///   `Entity`'s eight base accessors, `Entity.java:257-271`, plus
///   `LivingEntity`'s seven and `Mob`'s one — the committed-test define-order
///   argument) when the age crosses negative -> >= 0. The `Age` NBT enters
///   through `readAdditionalSaveData` (`AgeableMob.java:176-184`,
///   `setAge(input.getIntOr("Age", 0))`) via `/summon ... {Age:N}`.
/// PATH: console /summon cow {Age:-100} -> Entity.load -> AgeableMob
///   .readAdditionalSaveData -> AddEntity (+baby flag) -> per-tick aiStep
///   increments -> index-16 flip at the crossing.
/// EXPECT: a calf summoned with `{Age:-100}` shows index 16 = true right
///   after AddEntity, is STILL baby at t0+98, and adult (index 16 false) by
///   t0+102 (t0 = AddEntity tick).
/// WHY: ±2 ticks around the 100-tick crossing absorbs the packet-stamp
///   granularity of the AddEntity observation; vanilla adds the increment then
///   ticks (the first `aiStep` lands at or after t0+1, AgeableMob.java:212-214),
///   so at t0+98 the age is <= -2 and at t0+102 >= 0 for the observed
///   alignment. The per-tick increment rate is
///   pinned by the two-sided window: a 2x rate would already be adult at
///   t0+50..98 (fail), a 0x rate still baby at t0+102 (fail).
/// DETECTS: missing per-tick age increment, `Age` NBT ignored at summon
///   (then the calf is an adult from the start and the first assertion
///   fails), index-16 never flipping.
/// LIMITS: the `BABY_START_AGE = -24000` constant itself is NOT pinned here
///   — a full 24000-tick stock window is ~20-40 min of wall time and the
///   constant is data-level; the committed SmolMC test
///   (`lifecycle_deep::baby_cow_grows_to_adult_after_24000_ticks`) pins the
///   -24000 breeding default. This witness pins the growth MECHANISM with a
///   bounded window. Stock wall-time: ~40-60 s.
/// PINNED: `entities::lifecycle_deep::baby_cow_grows_to_adult_after_24000_ticks`
///   (committed ENT-batch test, mechanism half; this witness pins the
///   vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_baby_cow_summoned_with_age_minus_100_grows_to_adult_within_102_ticks() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("GrowthWatcher").await;
    stock.freeze().await;
    let mark = a.mark();
    stock
        .summon("minecraft:cow", [2.5, 64.0, 0.5], Some("{Age:-100}"))
        .await;
    stock.step(2).await;
    let cow_kind = vanilla::entity_type("cow");
    let (calf, t0) = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cow_kind => Some((id, e.tick)),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: cow AddEntity after /summon {{Age:-100}}:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert_eq!(
        latest_meta_bool(&a.events_since(mark), calf, 16),
        Some(true),
        "vanilla: /summon cow {{Age:-100}} loads Age via AgeableMob.\
         readAdditionalSaveData (AgeableMob.java:179) and setAge flips \
         DATA_BABY_ID (index 16) true (AgeableMob.java:145-154): the calf \
         must be flagged baby right after AddEntity at tick {t0}"
    );

    // Still baby just before the 100-tick crossing (t0+98).
    stock.step(96).await;
    assert_eq!(
        latest_meta_bool(&a.events_since(mark), calf, 16),
        Some(true),
        "vanilla: age starts at -100 and increments once per tick \
         (AgeableMob.java:212-214), so at t0+98 the calf is still baby"
    );

    // Adult just after the crossing (t0+102).
    stock.step(4).await;
    assert_eq!(
        latest_meta_bool(&a.events_since(mark), calf, 16),
        Some(false),
        "vanilla: after 100 age increments the calf reaches age 0 and \
         setAge flips DATA_BABY_ID (index 16) false (AgeableMob.java:145-154); \
         by t0+102 it must be adult"
    );
    a.assert_healthy();
}

/// Item drop counts (name -> total) from `item` AddEntity + EntityData
/// index 8 stack packets in `ev` (the committed `loot_xp_matrix.rs` reader).
fn drop_counts(
    ev: &[crate::vanilla_likeness::harness::Event],
    item_kind: i32,
) -> std::collections::BTreeMap<String, i32> {
    let mut counts: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
    for e in ev {
        if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
            && kind == item_kind
            && let Some((name, n)) = ev.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: did, values } if *did == eid => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Stack(st)) => Some((st.name().to_string(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            })
        {
            *counts.entry(name).or_default() += n;
        }
    }
    counts
}

/// VANILLA: `LivingEntity.dropAllDeathLoot` (1649-1660) passes
///   `playerKilled = lastHurtByPlayerMemoryTime > 0`; the memory is set to
///   100 ONLY by `resolvePlayerResponsibleForDamage` (1480-1497: a player or
///   tamed-wolf owner) and decremented per tick (480-481), so a fall-damage
///   death (no source entity) has playerKilled = false. `zombie.json` pool 2
///   (iron_ingot/carrot/potato) is conditioned on `killed_by_player` +
///   2.5% (`unz/data/minecraft/loot_table/entities/zombie.json`), and
///   `LivingEntity.dropExperience` (1663-1668) gates orbs on the same
///   memory. Fall death: `calculateFallDamage` = floor((dist + 1e-6 -
///   SAFE_FALL_DISTANCE(3.0)) * modifier * FALL_DAMAGE_MULTIPLIER)
///   (LivingEntity.java:1962-1974); from y=90 onto y=64 (~26 blocks) the
///   zombie (20 HP) takes ~23 and dies.
/// PATH: console /summon zombie y=90 -> free fall -> landing ->
///   hurtServer(fall) -> die -> dropAllDeathLoot(playerKilled=false) +
///   dropExperience(gated out).
/// EXPECT: a zombie killed by fall damage spawns ZERO `experience_orb`
///   AddEntity and drops no iron_ingot/carrot/potato; the fall death itself
///   is evidenced by EntityEvent(3) in the same window (positive trigger).
/// WHY: the gated pool and the XP gate share the player-kill memory; an
///   environmental death has none. Zero orbs is exact (the memory is 0,
///   not "probably not set"); the rare pool is additionally p = 2.5% even
///   on a player kill, so its absence here is doubly safe.
/// DETECTS: XP on environmental death, ungated rare pool, missing fall
///   damage (then no EntityEvent(3) arrives and the precondition panics).
/// LIMITS: rotten flesh (ungated pool 0, 0..=2) may or may not drop and is
///   not asserted; the zombie must land on solid ground (smolmc-flat grass
///   at y=63/64); single fall, bounded 150-tick death wait. Stock wall-time:
///   ~30-45 s.
/// PINNED: `entities::loot_xp_matrix::fall_killed_zombie_drops_no_player_gated_loot_or_experience`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fall_killed_zombie_drops_no_player_gated_loot_or_experience() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("FallZombie").await;
    stock.freeze().await;
    stock
        .tp("FallZombie", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;

    let mark = a.mark();
    stock
        .summon("minecraft:zombie", [2.5, 90.0, 0.5], None)
        .await;
    stock.step(2).await;
    let zombie_kind = vanilla::entity_type("zombie");
    let zid = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == zombie_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: zombie AddEntity after /summon at y=90:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });

    // Bounded wait for the fall death (EntityEvent 3 = positive trigger).
    let mut died: Option<u64> = None;
    for _ in 0..150 {
        stock.step(1).await;
        died = a.events_since(mark).iter().find_map(|e| match e.pkt {
            Cb::EntityEvent { id, event: 3 } if id == zid => Some(e.tick),
            _ => None,
        });
        if died.is_some() {
            break;
        }
    }
    let died = died.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the zombie must die from the y=90 fall (~26 \
             blocks, ~23 damage >= 20 HP; LivingEntity.java:1962-1974) within \
             150 ticks — no EntityEvent(3):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });
    stock.step(25).await;
    let ev = a.events_since(mark);

    let orb_kind = vanilla::entity_type("experience_orb");
    let orbs: Vec<&crate::vanilla_likeness::harness::Event> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == orb_kind))
        .collect();
    assert!(
        orbs.is_empty(),
        "environmental (fall, death at tick {died}) death must drop ZERO \
         experience_orb: LivingEntity.dropExperience (1663-1668) requires \
         lastHurtByPlayerMemoryTime > 0, which fall damage never sets \
         (resolvePlayerResponsibleForDamage 1480-1497); got {} orb packet(s)\n{}",
        orbs.len(),
        fmt_events(&ev)
    );
    let item_kind = vanilla::entity_type("item");
    let counts = drop_counts(&ev, item_kind);
    for gated in ["iron_ingot", "carrot", "potato"] {
        assert!(
            !counts.contains_key(gated),
            "environmental (fall) death must not drop the killed_by_player-\
             gated rare drop {gated} (zombie.json pool 2); got {counts:?}\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

/// VANILLA: `spider.json` pool 1 (`spider_eye`) is conditioned on
///   `minecraft:killed_by_player` (`unz/data/minecraft/loot_table/entities/
///   spider.json`, count uniform [-1..1]); a fall-damage death has no source
///   entity, so `lastHurtByPlayerMemoryTime` stays 0 and the pool is skipped
///   (LivingEntity.java:1649-1653 playerKilled = false). Fall death: from
///   y=90 (~26 blocks, ~23 damage) the 16 HP spider dies
///   (LivingEntity.java:1962-1974).
/// PATH: console /summon spider y=90 -> fall -> landing -> hurtServer(fall)
///   -> die -> dropAllDeathLoot(playerKilled=false) skips pool 1.
/// EXPECT: a fall-killed spider drops no `spider_eye`; the fall death is
///   evidenced by EntityEvent(3) in the same window. String (ungated pool 0,
///   0..=2) may or may not drop and is not asserted.
/// WHY: p = 0 for the gated pool on an environmental death (the condition
///   reads the player-kill memory, which fall damage never sets) — this is
///   a deterministic negative, not a chance observation.
/// DETECTS: ungated eye pool on environmental death, missing fall damage.
/// LIMITS: as above; single fall; bounded 150-tick death wait. Stock
///   wall-time: ~30-45 s.
/// PINNED: `entities::loot_xp_matrix::fall_killed_spider_never_drops_gated_spider_eye`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_fall_killed_spider_never_drops_gated_spider_eye() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("FallSpider").await;
    stock.freeze().await;
    stock
        .tp("FallSpider", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;

    let mark = a.mark();
    stock
        .summon("minecraft:spider", [2.5, 90.0, 0.5], None)
        .await;
    stock.step(2).await;
    let spider_kind = vanilla::entity_type("spider");
    let sid = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == spider_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: spider AddEntity after /summon at y=90:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });

    let mut died: Option<u64> = None;
    for _ in 0..150 {
        stock.step(1).await;
        died = a.events_since(mark).iter().find_map(|e| match e.pkt {
            Cb::EntityEvent { id, event: 3 } if id == sid => Some(e.tick),
            _ => None,
        });
        if died.is_some() {
            break;
        }
    }
    let died = died.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: the spider must die from the y=90 fall (~26 \
             blocks, ~23 damage >= 16 HP; LivingEntity.java:1962-1974) within \
             150 ticks — no EntityEvent(3):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });
    stock.step(25).await;
    let ev = a.events_since(mark);
    let item_kind = vanilla::entity_type("item");
    let counts = drop_counts(&ev, item_kind);
    assert!(
        !counts.contains_key("spider_eye"),
        "environmental (fall, death at tick {died}) death must not drop the \
         killed_by_player-gated spider_eye (spider.json pool 1; \
         LivingEntity.java:1649-1653 playerKilled=false); got {counts:?}\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/animal/Animal.java` `mobInteract` (144-174):
///   feeding a baby (`canAgeUp()`) its food (`wheat`,
///   `unz/data/minecraft/tags/item/cow_food.json`) consumes one item
///   (`usePlayerItem`, 162) and calls
///   `ageUp(getSpeedUpSecondsWhenFeeding(-age), true)` (163); the formula
///   `(int)((float)(ticksUntilAdult / 20) * 0.1F)` (`AgeableMob.java:277-279`)
///   maps 24000 remaining ticks to 120 seconds = +2400 ticks (leaving age
///   -21600, still baby); `ageUp(_, forced=true)` sets `forcedAgeTimer = 40`
///   (`AgeableMob.java:128-133`) and `aiStep` emits one HAPPY_VILLAGER
///   particle per tick while `forcedAgeTimer % 4 == 0`, decrementing after
///   each check (`AgeableMob.java:201-207`): timers 40,36,...,4 emit —
///   exactly 10 particles over the next 40 server ticks.
/// PATH: interact packet -> Animal.mobInteract -> usePlayerItem (consume 1
///   wheat) -> ageUp(+120s, forced) -> forcedAgeTimer=40 -> per-tick
///   HAPPY_VILLAGER particles -> ClientboundLevelParticlesPacket.
/// EXPECT: feeding a freshly summoned calf ({Age:-24000}) wheat consumes
///   exactly 1 wheat, emits exactly 10 `happy_villager` particles within 45
///   ticks, and index 16 stays true (the calf is still baby: -24000 + 2400
///   = -21600 < 0).
/// WHY: the particle cadence is exact (10 = ceil(40/4) emissions at
///   %4==0 then decrement); wheat consumption is exact; the baby flag is
///   exact (the acceleration is far short of adulthood). Positive evidence:
///   the consumption assert and the particle count are both in the same
///   window; the calf AddEntity + baby flag gate the scenario.
/// DETECTS: missing feeding acceleration particles, wrong cadence/count,
///   wheat not consumed, premature adulthood from feeding.
/// LIMITS: the +2400-tick acceleration itself is not observable within the
///   45-tick window (growth spans 24000 ticks); single observer adjacent to
///   the calf; stock wall-time: ~40-60 s.
/// PINNED: `entities::lifecycle_deep::feeding_baby_cow_wheat_emits_10_happy_villager_particles_and_accelerates_growth`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_feeding_baby_cow_wheat_emits_10_happy_villager_particles() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("Feeder").await;
    stock.freeze().await;
    stock.give("Feeder", "minecraft:wheat", 8).await;
    let mark = a.mark();
    stock
        .summon("minecraft:cow", [2.5, 64.0, 0.5], Some("{Age:-24000}"))
        .await;
    stock.step(2).await;
    let cow_kind = vanilla::entity_type("cow");
    let calf = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cow_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: calf AddEntity after /summon {{Age:-24000}}:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert_eq!(
        latest_meta_bool(&a.events_since(mark), calf, 16),
        Some(true),
        "setup gate: the summoned calf must be flagged baby (index 16) \
         before feeding"
    );

    // Stand adjacent and feed (wheat in hotbar.0 is the selected slot).
    stock
        .tp("Feeder", [2.5, 64.0, 1.5], Some((180.0, 0.0)))
        .await;
    stock.step(1).await;
    let before = a.st().inventory[36].count;
    let feed_mark = a.mark();
    a.send(out::interact(calf, 0, [0.0, 0.4, 0.0], false));
    stock.step(45).await;
    let ev = a.events_since(feed_mark);

    assert_eq!(
        a.st().inventory[36].count,
        before - 1,
        "vanilla: Animal.mobInteract calls usePlayerItem before ageUp \
         (Animal.java:162-163); feeding the calf must consume exactly 1 wheat"
    );
    let happy = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::Particles { particle, .. } if particle.name() == "happy_villager"))
        .count();
    assert_eq!(
        happy,
        10,
        "vanilla: forcedAgeTimer=40 emits HAPPY_VILLAGER at %4==0 then \
         decrements (AgeableMob.java:201-207) — timers 40,36,...,4 give \
         exactly 10 particles over 40 ticks; got {happy} within 45 ticks:\n{}",
        fmt_events(&ev)
    );
    // The baby flag was set at summon time and does not change while the
    // calf stays baby, so no index-16 update exists inside the feed window;
    // scan the full event stream for the newest known value.
    assert_eq!(
        latest_meta_bool(&a.events_since(0), calf, 16),
        Some(true),
        "vanilla: ageUp(+120s) leaves age -21600 (AgeableMob.java:116-139, \
         277-279); the calf must still be baby (index 16 true) after feeding"
    );
    a.assert_healthy();
}
