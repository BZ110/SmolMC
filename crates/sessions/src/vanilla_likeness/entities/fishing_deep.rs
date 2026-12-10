//! Deep fishing-loop conformance: bobber ground despawn, the bite-timing
//! state machine over water, catch rewards during a nibble, and the
//! `shouldStopFishing` distance gate.
//!
//! All expected values come from `unz/net/minecraft/world/entity/projectile/
//! FishingHook.java`, `unz/net/minecraft/util/Mth.java`,
//! `unz/data/minecraft/loot_table/gameplay/fishing*.json` and the base
//! entity classes; line citations are in each doc block.

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Casts the rod in main hand and returns the bobber entity id.
async fn cast_hook(s: &Server, a: &Client, pitch: f32) -> i32 {
    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, pitch));
    s.settle().await;
    s.tick(1).await;
    let events = a.events_since(mark);
    let hooks: Vec<i32> = events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("fishing_bobber") => {
                Some(id)
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        hooks.len(),
        1,
        "one fishing hook after casting:\n{}",
        fmt_events(&events)
    );
    hooks[0]
}

/// Fills a rectangular pool of water source blocks (a fixture: the behaviour
/// under test is what the bobber does once it is in water).
async fn water_pool(s: &Server, x0: i32, x1: i32, z0: i32, z1: i32, y: i32) {
    for x in x0..=x1 {
        for z in z0..=z1 {
            s.fixture_block([x, y, z], "water", &[("level", "0")]).await;
        }
    }
}

/// The pool used by the water tests: a long channel south of the angler at
/// y=63 (the block under the angler stays solid so the angler does not fall
/// in). A pitch-80 cast lands within a couple of blocks under vanilla flight,
/// but the implementation's bobber has been observed sliding ~10 blocks
/// before resting (ENT-07 territory), so the channel spans both landing zones.
const POOL: (i32, i32, i32, i32) = (-2, 3, 1, 19);

/// Casts into `POOL` at y=63 and waits until the client observes the hook
/// inside the water column. Returns `(hook_id, spawn_tick, observed_entry_tick)`.
async fn cast_into_pool(s: &Server, a: &Client) -> (i32, u64, u64) {
    water_pool(s, POOL.0, POOL.1, POOL.2, POOL.3, 63).await;
    let mark = a.mark();
    let hook = cast_hook(s, a, 80.0).await;
    let spawn_tick = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { kind, .. } if kind == vanilla::entity_type("fishing_bobber") => {
                Some(e.tick)
            }
            _ => None,
        })
        .expect("bobber AddEntity");
    // Water occupies block y=63, i.e. world y in [63, 64). The hook is "in
    // the water column" once its observed position is inside that slab and
    // within the pool footprint.
    let (px0, px1, pz0, pz1) = (POOL.0, POOL.1 + 1, POOL.2, POOL.3 + 1);
    s.until(a, 40, "hook observed inside the water pool", |st| {
        st.entities.get(&hook).is_some_and(|e| {
            e.pos[0] >= px0 as f64
                && e.pos[0] < px1 as f64
                && e.pos[2] >= pz0 as f64
                && e.pos[2] < pz1 as f64
                && e.pos[1] > 62.5
                && e.pos[1] < 63.95
        })
    })
    .await;
    let entry_tick = s.now();
    (hook, spawn_tick, entry_tick)
}

/// Waits for `DATA_BITING` (entity-data index 9) to become true for `hook`.
/// Returns the tick of the first such `Cb::EntityData` event.
async fn wait_biting(s: &Server, a: &Client, hook: i32, mark: usize, max: u64) -> u64 {
    s.until(a, max, "DATA_BITING true for the bobber", |st| {
        st.events[mark..].iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::EntityData { id, values }
                    if *id == hook && values.iter().any(|(k, v)| *k == 9
                        && matches!(v, MetaValue::Bool(true)))
            )
        })
    })
    .await;
    a.events_since(mark)
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == hook => values
                .iter()
                .any(|(k, v)| *k == 9 && matches!(v, MetaValue::Bool(true)))
                .then_some(e.tick),
            _ => None,
        })
        .expect("biting event present")
}

/// Waits until the client observes the hook's position unchanged for 6
/// consecutive ticks (at rest) and returns the tick at which the stable run
/// began (conservatively `now - 5`). The vanilla `life` counter starts on the
/// first grounded tick, which coincides with coming to rest; the synced
/// `on_ground` flag cannot be used as a gate because the implementation has
/// never been observed setting it for the bobber (ENT-07).
async fn wait_at_rest(s: &Server, a: &Client, hook: i32) -> u64 {
    let last = std::cell::Cell::new(None::<[f64; 3]>);
    let stable = std::cell::Cell::new(0u32);
    s.until(
        a,
        80,
        "hook at rest (position unchanged 6 ticks)",
        |st| match st.entities.get(&hook).map(|e| e.pos) {
            Some(p) => {
                if last
                    .get()
                    .is_some_and(|q| (0..3).all(|i| (p[i] - q[i]).abs() < 1e-9))
                {
                    stable.set(stable.get() + 1);
                } else {
                    stable.set(0);
                }
                last.set(Some(p));
                stable.get() >= 6
            }
            None => false,
        },
    )
    .await;
    s.now().saturating_sub(5)
}

/// VANILLA: `FishingHook.java` `tick` (lines 164-172): while `onGround()`,
///   `life` increments once per tick and the hook is discarded at
///   `life >= 1200`; a non-grounded tick resets `life = 0`. A bobber
///   resting on DRY ground never accumulates `life`, though: the life check
///   reads `onGround` before this tick's `move()` (line 246), and on the
///   server the authoritative move gate (`Entity.java:826-836`:
///   `movedVertically || isLocalInstanceAuthoritative()`; a bobber has no
///   controlling passenger, so it is authoritative, `Entity.java:3968-3982`)
///   evaluates `verticalCollision = delta.y != movement.y` even for a zero
///   delta. A resting bobber's delta is zero (FLYING zeroing,
///   `FishingHook.java:249-251`), so `0 != 0` is false and
///   `setOnGroundWithMovement(false)` (`Entity.java:730-734`) clears
///   `onGround` on the next tick — after which gravity pulls it down onto
///   the ground again and the cycle repeats. `life` therefore oscillates in
///   {0, 1} and never reaches 1200; the reachable discard paths are the
///   `shouldStopFishing` gates (rod in either hand, `distanceToSqr <=
///   1024.0D`, `FishingHook.java:260-274`; plus the owner-null discard at
///   `:161-162` and `owner.canInteractWithLevel()` at `:261`), covered by
///   the 32-block test below and by the retrieve tests.
/// PATH: ServerLevel tick -> FishingHook.tick -> life reset -> move ->
///   onGround oscillation; no discard while `shouldStopFishing` passes.
/// EXPECT: a bobber cast onto dry ground (pitch 80), never retrieved, with
///   the angler staying put holding the rod, is still tracked and unremoved
///   across the whole grounded window — the `RemoveEntities` scan starts at
///   the cast and ends at rest+1300, past the 1200 boundary a naive life
///   rule would reach (the cast-start scan is broader than the window alone).
/// WHY: vanilla never discards a dry-ground bobber via the life rule
///   (oscillation above). CORRECTION 2026-12-10: independent validation
///   finding F-1 (`scratchpad/entities/VALIDATION_ENT_BATCH.md`)
///   reconstructed this from `unz/`; it is corroborated by the live-stock
///   26.3 observation in `docs/vanilla-likeness/REFERENCE.md` finding #3
///   (onGround oscillates true/false every tick on dry ground). The
///   original expectation (removal within [rest+1198, rest+1225]) misread
///   the onGround lifecycle; the original run is preserved in
///   `scratchpad/recovered-entities-run1.log`.
/// DETECTS: an implementation that counts grounded life monotonically
///   without the authoritative-move onGround oscillation (SmolMC currently
///   does exactly that — it removes the hook at cast+1200, a DISCREPANCY
///   this test reports), early despawn, or a discard driven by anything
///   other than the `shouldStopFishing` gates.
/// LIMITS: the angler stays put holding the rod, so the distance gate and
///   hand checks of `shouldStopFishing` cannot fire; dry terrain only; the
///   1300-tick window is a bounded sample of the persistent property.
#[tokio::test(start_paused = true)]
async fn bobber_on_dry_ground_is_never_discarded_by_the_1200_life_rule() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("DryFisher").await;
    s.fixture_inventory(&a, &[(36, "fishing_rod", 1)]).await;
    let cast_mark = a.mark();
    let hook = cast_hook(&s, &a, 80.0).await;
    let landing = wait_at_rest(&s, &a, hook).await;

    // Still tracked deep into the grounded window: at server tick
    // landing+1180 a naive life rule is below 1200 and vanilla's
    // oscillating `life` is at most 1.
    let now = s.now();
    s.tick((landing + 1180).saturating_sub(now)).await;
    // Past the 1200 boundary: vanilla still never discards.
    s.tick(120).await;

    let events = a.events_since(cast_mark);
    let removed_at = events.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&hook) => Some(e.tick),
        _ => None,
    });
    let tracked = {
        let st = a.st();
        st.entities.contains_key(&hook)
    };
    assert!(
        removed_at.is_none() && tracked,
        "a dry-ground bobber must never be discarded by the 1200-life rule \
         (vanilla `life` oscillates in {{0,1}}: the authoritative zero-delta \
         move clears onGround every other tick, Entity.java:826-836; \
         FishingHook.java:164-172): hook #{hook}, rest tick {landing}, \
         RemoveEntities arrived at {removed_at:?}, tracked={tracked} \
         (a monotonic grounded-life counter removes at cast+1200 — \
         DISCREPANCY):\n{}",
        fmt_events(&events)
    );
    a.assert_healthy();
}

/// VANILLA: `FishingHook.java` `catchingFish` (lines 307-400): the first
///   bobbing-in-water tick sets `timeUntilLured = Mth.nextInt(random, 100,
///   600)` minus `lureSpeed` (line 395; `Mth.java:140-141` makes both ends
///   inclusive); each later bobbing tick decrements it by `fishingSpeed`
///   (+1 only when raining at the hook with probability 0.25, -1 only when
///   the sky is not visible with probability 0.5 — lines 312-318; this flat
///   open-sky dry-weather world keeps it at 1). At `<= 0` (line 392)
///   `timeUntilHooked = Mth.nextInt(random, 20, 80)`; when that reaches
///   `<= 0` (lines 358-365) the hook plays `FISHING_BOBBER_SPLASH` at volume
///   `0.25F` (`SoundEvents.java:640`; source NEUTRAL=6 via
///   `Entity.getSoundSource`, `Entity.java:4037-4039`; pitch
///   `1.0 + (nextFloat - nextFloat) * 0.4`), sets `nibble =
///   Mth.nextInt(random, 20, 40)` and `DATA_BITING = true`. `DATA_BITING` is
///   entity-data index 9 (`FishingHook.java:62-63,120-123`: `DATA_HOOKED_ENTITY`
///   first at index 8 after the eight base accessors of `Entity.java:257-271`,
///   then `DATA_BITING`). The nibble decrements per bobbing tick and clears
///   `DATA_BITING` after 20..=40 ticks (lines 320-326).
/// PATH: FishingHook.tick -> BOBBING state + isInWater -> catchingFish ->
///   SynchedEntityData -> ClientboundSetEntityDataPacket.
/// EXPECT: with the bobber floating in an open-water pool, `DATA_BITING`
///   true arrives no earlier than 120 ticks after the hook spawned and no
///   later than 690 ticks after water entry was observed (vanilla-implied
///   window is [entry+120, entry+682] relative to the first bobbing tick;
///   the +8 covers client observation granularity of the entry), a splash
///   sound with volume 0.25 and pitch in [0.6, 1.4] accompanies it, and
///   `DATA_BITING` clears 19..=43 ticks later (nibble 20..=40 plus one tick
///   of packet-stamp granularity on each end).
/// DETECTS: missing bite state machine, wrong lure/hooked/nibble ranges,
///   missing or mis-volumed splash sound.
/// LIMITS: dry weather, open sky (fishingSpeed stays 1); one pool, no fish
///   entities to hook (`hookedIn` stays null).
#[tokio::test(start_paused = true)]
async fn water_bobber_bites_in_window_with_splash_and_clears_nibble() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("WetFisher").await;
    s.fixture_inventory(&a, &[(36, "fishing_rod", 1)]).await;
    let (hook, spawn_tick, entry_tick) = cast_into_pool(&s, &a).await;
    let mark = a.mark();

    // Vanilla: biting is set at first_catching_fish_tick + N + M with
    // N in [100,600] and M in [20,80], both inclusive (Mth.java:140-141),
    // and the first catchingFish tick is at least spawn+2.
    let bite = wait_biting(&s, &a, hook, mark, 750).await;
    assert!(
        bite >= spawn_tick + 120,
        "DATA_BITING arrived {bite} ticks after spawn {spawn_tick}; vanilla \
         cannot set it before spawn+120 (timeUntilLured >= 100 then \
         timeUntilHooked >= 20, FishingHook.java:395,392,364)"
    );
    assert!(
        bite <= entry_tick + 690,
        "DATA_BITING arrived {bite} ticks after observed water entry \
         {entry_tick}; vanilla sets it at most 680 bobbing ticks after the \
         first one (FishingHook.java:395,392,364)"
    );

    // The splash sound shares the tick that sets DATA_BITING.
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
            "missing FISHING_BOBBER_SPLASH sound at the bite tick {bite} \
             (FishingHook.java:359):\n{}",
            fmt_events(&events)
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
    // Pitch = 1.0 + (nextFloat - nextFloat) * 0.4 with each nextFloat in
    // [0,1): the real range is open (0.6, 1.4); binary32 rounding at the
    // boundary can land exactly on an endpoint.
    assert!(
        (0.6..=1.4).contains(&pitch),
        "splash pitch {pitch} outside [0.6, 1.4] (FishingHook.java:359)"
    );
    assert!(
        splash_tick >= bite.saturating_sub(2) && splash_tick <= bite + 3,
        "splash at tick {splash_tick} is not concurrent with the bite at {bite}"
    );

    // Nibble: set to nextInt(20,40) inclusive at the bite tick, decremented
    // per bobbing tick, clearing DATA_BITING at bite+20..=bite+40.
    s.until(&a, 60, "DATA_BITING cleared after the nibble", |st| {
        st.events[mark..].iter().any(|e| {
            matches!(
                &e.pkt,
                Cb::EntityData { id, values }
                    if *id == hook && values.iter().any(|(k, v)| *k == 9
                        && matches!(v, MetaValue::Bool(false)))
            )
        })
    })
    .await;
    let cleared = a
        .events_since(mark)
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == hook => values
                .iter()
                .any(|(k, v)| *k == 9 && matches!(v, MetaValue::Bool(false)))
                .then_some(e.tick),
            _ => None,
        })
        .expect("clearing event present");
    assert!(
        cleared >= bite + 19 && cleared <= bite + 43,
        "nibble lasted {} ticks (bite {bite}, clear {cleared}); vanilla \
         nibble is nextInt(20,40) inclusive (FishingHook.java:364,320-326)",
        cleared - bite
    );
    a.assert_healthy();
}

/// VANILLA: `FishingHook.java` `retrieve` (lines 457-504): retrieving while
///   `nibble > 0` and the hook is not on an entity rolls
///   `BuiltInLootTables.FISHING` once (`unz/data/minecraft/loot_table/gameplay/fishing.json`:
///   one pool, rolls=1, weighted junk 10 / treasure 5 (gated by the
///   `in_open_water` predicate, quality 2) / fish 85), spawns one `ItemEntity`
///   per rolled stack plus one `ExperienceOrb` worth `random.nextInt(6)+1`
///   in [1,6] per stack (line 486), and returns damage 1 — overridden to 2
///   only when the hook is on ground (lines 495-497). The orb value syncs as
///   `DATA_VALUE`, entity-data index 8 (`ExperienceOrb.java:33`, first
///   accessor after the eight base ones of `Entity.java:257-271`).
/// PATH: FishingRodItem.use -> FishingHook.retrieve -> addFreshEntity x2 ->
///   AddEntity + SetEntityData; rod damage via inventory sync.
/// EXPECT: retrieving a nibbling bobber floating in open water (not on
///   ground) wears the rod by exactly 1, spawns exactly one `experience_orb`
///   whose synced value is in [1,6], and exactly one dropped `item`.
/// DETECTS: missing loot/orb on catch, wrong nibble wear (0 or 2), orb value
///   outside nextInt(6)+1.
/// LIMITS: the loot *type* distribution (junk/treasure/fish weights) is not
///   statistically asserted here — one roll per run cannot bound it; the
///   table facts are recorded in the area doc instead.
#[tokio::test(start_paused = true)]
async fn retrieving_biting_bobber_wears_rod_by_one_and_spawns_loot_and_orb() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("CatchFisher").await;
    s.fixture_inventory(&a, &[(36, "fishing_rod", 1)]).await;
    let (hook, _spawn_tick, _entry_tick) = cast_into_pool(&s, &a).await;
    let mark = a.mark();
    let bite = wait_biting(&s, &a, hook, mark, 750).await;

    // Scenario precondition: a floating bobber is not on ground. If the
    // implementation lets it rest on the pool bottom, vanilla `retrieve`
    // would return 2 (lines 495-497) and this test correctly fails here —
    // that is missing bobbing physics, not a wrong expectation.
    let grounded = {
        let st = a.st();
        st.entities.get(&hook).map(|e| e.on_ground)
    };
    assert!(
        !grounded.unwrap_or(true),
        "bobber #{hook} must float (not on ground) during the nibble for \
         wear 1; observed on_ground={grounded:?} at bite tick {bite}"
    );

    let retrieve_mark = a.mark();
    a.send(out::use_item(0, 2, 0.0, 80.0));
    s.settle().await;
    s.tick(5).await;
    let events = a.events_since(retrieve_mark);
    assert!(
        events
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&hook))),
        "retrieval removes the hook:\n{}",
        fmt_events(&events)
    );

    let rod = a.st().inventory[36].clone();
    assert_eq!(rod.name(), "fishing_rod");
    assert_eq!(
        rod.damage(),
        Some(1),
        "retrieving during the nibble over water must wear the rod by \
         exactly 1 (FishingHook.java:492, not overridden because the hook \
         is not on ground):\n{}",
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
        orbs.len(),
        1,
        "the fishing loot table rolls exactly one stack (rolls=1) and each \
         stack spawns one ExperienceOrb (FishingHook.java:486):\n{}",
        fmt_events(&events)
    );
    assert_eq!(
        items.len(),
        1,
        "exactly one ItemEntity per rolled stack (FishingHook.java:478-485):\n{}",
        fmt_events(&events)
    );

    // Orb value: DATA_VALUE index 8, nextInt(6)+1 in [1,6]. Wait for the
    // synced metadata rather than assuming it arrived with AddEntity.
    let orb = orbs[0];
    s.until(&a, 20, "experience_orb value synced", |st| {
        st.entities.get(&orb).and_then(|e| e.meta.get(&8)).is_some()
    })
    .await;
    let value = {
        let st = a.st();
        match st.entities.get(&orb).and_then(|e| e.meta.get(&8)) {
            Some(MetaValue::Int(v)) => *v,
            other => panic!("experience_orb DATA_VALUE (index 8) missing or not an Int: {other:?}"),
        }
    };
    assert!(
        (1..=6).contains(&value),
        "orb value {value} outside nextInt(6)+1 = [1,6] (FishingHook.java:486)"
    );
    a.assert_healthy();
}

/// VANILLA: `FishingHook.java` `shouldStopFishing` (lines 260-274): every
///   tick the hook discards itself unless the owner can interact with the
///   level, holds a rod in either hand, and is within `distanceToSqr <=
///   1024.0D` — i.e. 32 blocks. Beyond that radius the hook is removed even
///   though the rod is still held.
/// PATH: FishingHook.tick -> shouldStopFishing -> discard -> RemoveEntities.
/// EXPECT: after a grounded cast, moving the angler 40 blocks away (past the
///   32-block gate) removes the bobber within a few ticks while the rod stays
///   in hand.
/// DETECTS: hooks surviving arbitrarily far casts, or a distance gate other
///   than 32 blocks.
/// LIMITS: relies on the harness `move_to` setup being accepted by the
///   server; if the position packet is rejected the hook legitimately stays
///   and this test fails as an environment/infra issue, not a vanilla one.
///   Rest (not the unsynced `on_ground` flag) gates the settled state.
#[tokio::test(start_paused = true)]
async fn bobber_is_discarded_when_angler_moves_past_32_blocks() {
    let s = Server::start(Spec::survival()).await;
    let a = s.join("FarFisher").await;
    s.fixture_inventory(&a, &[(36, "fishing_rod", 1)]).await;
    let hook = cast_hook(&s, &a, 80.0).await;
    wait_at_rest(&s, &a, hook).await;

    let mark = a.mark();
    // Walk 40 blocks east in plausible walking steps (a single 40-block Pos
    // packet is rejected by the server's movement validation, which would
    // leave the distance precondition unestablished). Final position
    // [40.5, 64, 0.5]: distanceToSqr to the hook >= 1600 > 1024.
    for step in 1..=80 {
        a.move_to([0.5 + 0.5 * step as f64, 64.0, 0.5], true);
        s.tick(1).await;
    }
    let events = a.events_since(mark);
    if let Some(e) = events
        .iter()
        .find(|e| matches!(e.pkt, Cb::PlayerPosition { .. }))
    {
        panic!(
            "setup rejected: the server sent a position correction (teleport \
             {:?}) at tick {}, so the angler never got 32 blocks from the \
             hook and the distance gate cannot be tested:\n{}",
            match &e.pkt {
                Cb::PlayerPosition { teleport, pos, .. } => (*teleport, *pos),
                _ => unreachable!(),
            },
            e.tick,
            fmt_events(&events)
        );
    }
    let removed = events
        .iter()
        .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&hook)));
    assert!(
        removed,
        "bobber #{hook} must be discarded once the angler is 40 blocks away \
         (distanceToSqr >= 1600 > 1024, FishingHook.java:267):\n{}",
        fmt_events(&events)
    );
    let rod = a.st().inventory[36].clone();
    assert_eq!(rod.name(), "fishing_rod", "the rod stays in hand");
    a.assert_healthy();
}
