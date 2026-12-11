//! Gate-3 stock-side witnesses for the committed ENT batch (slice
//! `ent-gate3-stock`).
//!
//! Every witness here is STOCK-ONLY: it runs against an unmodified vanilla
//! 26.3 dedicated server (`#[ignore = "requires stock vanilla 26.3"]`, run
//! with `-- --ignored`). The SmolMC half of each pinned contract already
//! exists as a committed ENT-batch test (several are designed reds), so no
//! dual! twin is emitted — each witness cites the committed test it pins in
//! its `PINNED:` doc line (a documented exception to the dual! template per
//! the slice work order).
//!
//! Expected values come only from `unz/net/minecraft/**` and
//! `unz/data/minecraft/**`; line citations are per witness. A stock failure
//! means the witness expectation or setup is wrong and must be reconstructed
//! from `unz/` — never accepted, skipped, or weakened.
//!
//! Status: AWAITING VALIDATION.
//!
//! Shared stock observation facts used across this module (traced this
//! slice, `unz/`):
//! - `EntityTypes.FISHING_BOBBER` is built with `.updateInterval(5)` and
//!   `.clientTrackingRange(4)` (`world/entity/EntityTypes.java:355`);
//!   `EntityTypes.ARROW` with `.clientTrackingRange(4).updateInterval(20)`
//!   (`:161`). `ChunkMap` builds the tracker with
//!   `UpdateInterval.periodic(type.updateInterval())`
//!   (`server/level/ChunkMap.java:1287-1288`), and `ServerEntity.sendChanges`
//!   only emits a movement/metadata bundle when
//!   `needsSync || updateInterval.test(tickCount) || entityData.isDirty()`
//!   (`server/level/ServerEntity.java:147`).
//! - Stock time model: after `tick freeze`, `step(n)` advances one tick per
//!   console `tick step 1` with the client stamping; `step_bulk(n)` advances
//!   `n` ticks in one command (all packets stamped `t+n`); see
//!   `harness/stock.rs` `step`/`step_bulk` and
//!   `docs/vanilla-likeness/REFERENCE.md` "Time model".

use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::stock::Stock;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::vanilla;

/// VANILLA: `world/entity/projectile/FishingHook.java` `tick` (164-172):
///   while `onGround()`, `++life` and `discard` at `life >= 1200`; any
///   non-grounded tick resets `life = 0`. On dry ground a resting bobber
///   never accumulates `life`: the life check precedes this tick's `move()`
///   (246), gravity is skipped while `onGround()` (242-244), and on the
///   server the authoritative move gate fires every tick (`Entity.java:826-836`:
///   `movedVertically || isLocalInstanceAuthoritative()`; a bobber has no
///   controlling passenger so it is authoritative, `Entity.java:3968-3982`),
///   evaluating `verticalCollision = delta.y != movement.y` even for the
///   zero delta (FLYING && onGround zeroes it, `FishingHook.java:249-251`).
///   `0 != 0` is false, so `setOnGroundWithMovement(false)`
///   (`Entity.java:730-734`) clears `onGround` on the next tick; gravity then
///   re-lands it. `life` oscillates in {0, 1} and the hook is never discarded
///   by the life rule. Corroborated by live-stock 26.3 observation:
///   `docs/vanilla-likeness/REFERENCE.md` finding #3 (onGround alternates
///   every tick; `updateInterval(5)` sync).
/// PATH: ServerLevel tick -> FishingHook.tick -> life reset/oscillation ->
///   authoritative zero-delta move -> onGround cleared; `shouldStopFishing`
///   (260-274: owner can interact, rod in either hand, `distanceToSqr <=
///   1024.0D`) keeps passing while the angler stays put holding the rod, so
///   no discard fires.
/// EXPECT: a bobber cast onto dry ground (pitch 80), never retrieved, with
///   the angler staying put holding the rod, emits NO `RemoveEntities` for
///   the hook across the whole window — cast through landing+1320 ticks —
///   and the hook is still tracked at every chunk boundary of the window.
/// WHY: vanilla never discards a dry-ground bobber via the life rule
///   (oscillation above). The window is 4x330 = 1320 ticks after the
///   observed landing (landing is detected at or before the true grounded
///   tick, so the window from true rest is >= 1320 > 1200, the boundary a
///   monotonic grounded-life rule would reach). 330 is the largest
///   `tick step N` bulk used by existing stock tests; chunking keeps each
///   command bounded and gives fresh mid-window observations.
/// DETECTS: an implementation (or a future vanilla) that counts grounded
///   life monotonically without the authoritative-move onGround oscillation,
///   early despawn, or a discard driven by anything other than the
///   `shouldStopFishing` gates.
/// LIMITS: the angler stays put holding the rod (distance gate and hand
///   checks cannot fire; the rod is re-asserted in hand at the end); dry
///   terrain only (smolmc-flat, `doMobSpawning` off so no entity can hook
///   the bobber and change its state); the 1320-tick window is a bounded
///   sample of the persistent property. Stock wall-time estimate: ~2-3
///   minutes (landing wait <= 40 stepped ticks + 4 bulk chunks of 330 at
///   ~50 ms/tick + quiet windows).
/// PINNED: `entities::fishing_deep::bobber_on_dry_ground_is_never_discarded_by_the_1200_life_rule`
///   (committed ENT-batch test; a designed red on SmolMC — SmolMC removes
///   the hook at cast+1200 with a monotonic counter, DISCREPANCY reported
///   there; this witness pins the vanilla side only and must NOT be used to
///   green that SmolMC test).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_bobber_on_dry_ground_persists_past_the_1200_life_boundary() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("DryFisher").await;
    stock.freeze().await;
    // Fixture: a rod in hand and no mob that could hook the bobber.
    stock
        .run("gamerule doMobSpawning false", "doMobSpawning")
        .await;
    stock.clear("DryFisher").await;
    stock.give("DryFisher", "minecraft:fishing_rod", 1).await;
    stock
        .tp("DryFisher", [0.5, 64.0, 0.5], Some((0.0, 80.0)))
        .await;
    stock.step(1).await;

    // Cast the rod: the hook must appear (positive evidence the scenario
    // started). Same shape as the passing stock fishing confirmation
    // (`protocol/stock_reference.rs` `stock_containers_fluids_and_fishing_match_expectations`).
    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 80.0));
    stock.step(1).await;
    let hook = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("fishing_bobber") => {
                Some(id)
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: fishing_bobber AddEntity after casting:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });

    // Landing: the synced `on_ground` flag flips every server tick on dry
    // ground (REFERENCE.md #3) and the bobber syncs every 5 ticks
    // (`EntityTypes.java:355`), so a bounded 40-tick scan observes at least
    // one grounded sample while the oscillation lasts. Same pattern as the
    // passing stock fishing confirmation (which scans 20 ticks).
    let mut landed = None;
    for t in 0..=40 {
        if a.st().entities.get(&hook).is_some_and(|e| e.on_ground) {
            landed = Some(t);
            break;
        }
        stock.step(1).await;
    }
    let landed = landed.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: bobber #{hook} grounded within 40 ticks of the cast \
             (pitch 80 onto dry smolmc-flat ground; on_ground syncs every 5 \
             ticks and alternates on dry ground, REFERENCE.md finding #3):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });

    // The persistence window: 4 x 330 = 1320 ticks after the observed
    // landing, with a fresh tracked-observation at every chunk boundary.
    for chunk in 0..4 {
        stock.step_bulk(330).await;
        let tracked = a.st().entities.contains_key(&hook);
        assert!(
            tracked,
            "bobber #{hook} stopped being tracked during persistence chunk \
             {chunk}/4 (landing observed at +{landed} ticks): vanilla never \
             discards a dry-ground bobber (FishingHook.java:164-172 life \
             oscillates in {{0,1}}, Entity.java:826-836 authoritative zero-delta \
             move):\n{}",
            fmt_events(&a.events_since(mark))
        );
    }

    let events = a.events_since(mark);
    let removed_at = events.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&hook) => Some(e.tick),
        _ => None,
    });
    let tracked = a.st().entities.contains_key(&hook);
    assert!(
        removed_at.is_none() && tracked,
        "a dry-ground bobber must never be discarded by the 1200-life rule \
         (vanilla `life` oscillates in {{0,1}}: FishingHook.java:164-172 + \
         Entity.java:826-836,730-734,3968-3982): hook #{hook}, \
         RemoveEntities arrived at {removed_at:?}, tracked={tracked} \
         (a monotonic grounded-life counter removes at cast+1200):\n{}",
        fmt_events(&events)
    );

    // shouldStopFishing preconditions held for the whole window: the rod is
    // still in hand and the angler is still within the 32-block gate
    // (`FishingHook.java:260-274`, `distanceToSqr <= 1024.0D`).
    let rod = a.st().inventory[36].clone();
    assert_eq!(
        (rod.name(), rod.damage()),
        ("fishing_rod", None),
        "the angler must still hold an undamaged rod (shouldStopFishing \
         hand check, FishingHook.java:262-268):\n{}",
        fmt_events(&events)
    );
    let d2 = {
        let st = a.st();
        let Some(hook_pos) = st.entities.get(&hook).map(|e| e.pos) else {
            panic!("hook vanished before the distance check");
        };
        let Some(player_pos) = st.position else {
            panic!("no player position synced");
        };
        let dx = hook_pos[0] - player_pos[0];
        let dy = hook_pos[1] - player_pos[1];
        let dz = hook_pos[2] - player_pos[2];
        dx * dx + dy * dy + dz * dz
    };
    assert!(
        d2 <= 1024.0,
        "hook #{hook} distanceToSqr {d2} exceeds the 1024.0 gate yet the \
         hook persists — the distance precondition of the witness is broken \
         (FishingHook.java:267)"
    );
    a.assert_healthy();
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.java` `handleAttack`
///   (2091-2119): with the target inside the attack-range check
///   (`isWithinAttackRange(mainHand, targetBox, 3.0D)`, :2091; reach =
///   `ENTITY_INTERACTION_RANGE` 3.0 (`world/entity/ai/attributes/
///   Attributes.java:24`) + hitbox margin 0.0 (`AttackRange.java`
///   `defaultFor`/`isInRange`, max = 3.0 + 0.0 + 3.0 = 6.0 inclusive), not
///   an ItemEntity/ExperienceOrb/self (:2093), and the target an
///   `AbstractArrow` with `!isAttackable()` (:2096-2101), control
///   `break label49`s out of the attack block and falls through to
///   `this.disconnect(Component.translatable(
///   "multiplayer.disconnect.invalid_entity_attacked"))` (:2117) — the
///   player is disconnected and `player.attack` never runs.
///   `AbstractArrow.isAttackable()` is `is(EntityTypeTags.REDIRECTABLE_PROJECTILE)`
///   (`world/entity/projectile/arrow/AbstractArrow.java:793-796`), and that
///   tag (`unz/data/minecraft/tags/entity_type/redirectable_projectile.json`)
///   lists only `minecraft:fireball`, `minecraft:wind_charge` and
///   `minecraft:breeze_wind_charge` — a plain `minecraft:arrow` is not
///   attackable, so attacking one disconnects.
/// PATH: ServerboundAttackPacket -> handleAttack -> range check (passes:
///   embedded arrow well inside 6.0) -> non-attackable AbstractArrow ->
///   `break label49` -> `disconnect(invalid_entity_attacked)`.
/// EXPECT: a player who full-draws an arrow into a stone wall 4 blocks
///   ahead, waits for the embedding hit, and attacks the embedded arrow is
///   disconnected with exactly the translation key
///   `multiplayer.disconnect.invalid_entity_attacked` after the attack
///   packet (within 3 stepped ticks).
/// WHY: the vanilla contract IS the disconnect; "the arrow survives" is a
///   consequence (the attack never executes). Positive trigger evidence in
///   the same scenario: the arrow AddEntity is observed, its tracked
///   position is asserted stopped at the wall (x in (3,5)), and the
///   eye-to-box distance (standing eye 64 + 1.62; arrow box 0.5^3,
///   `EntityTypes.java:161`) is asserted < 6.0 — the range check of
///   `handleAttack` necessarily passed, so the disconnect can only come
///   from the non-attackable-arrow branch. Re-authored from `unz/` per the
///   slice work order; the scaffolded-but-never-run
///   `combat/edge_melee_validation.rs::stock::attacking_stuck_arrow_disconnects`
///   (via `dual_cases!` at :502) carries the same contract shape and was
///   read for SHAPE only — that file is not modified here.
/// DETECTS: an implementation that silently ignores attacks on
///   non-attackable arrows, that treats a plain arrow as attackable, or
///   that disconnects with a different key.
/// LIMITS: single observer client; the attack is sent while the arrow is
///   embedded (shakeTime already expired — the lockout gates pickup, not
///   attackability); the player never moves after the shot, so no pickup
///   confound (the arrow rests ~3.5 blocks away, outside the
///   `Player.aiStep` pickup inflate(1.0,0.5,1.0) area, `Player.java:459-485`).
///   Intentional disconnect: no `assert_healthy()` afterwards (AUTHORING:
///   assert the exact expected disconnect instead). Stock wall-time
///   estimate: ~30-45 s (join + 30-tick draw + 10-tick flight + 3-tick
///   attack window, all bulk-stepped).
/// PINNED: `entities::projectile_matrix::melee_attack_on_embedded_arrow_disconnects_with_invalid_entity_attacked`
///   (committed ENT-batch test; a designed red on SmolMC — SmolMC silently
///   ignores the attack, DISCREPANCY CMB-27/CMB-edge_melee-11; this
///   witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_melee_attack_on_embedded_arrow_disconnects_invalid_entity_attacked() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("ArrowSlayer").await;
    stock.freeze().await;
    // Fixture: bow in the selected main-hand slot, arrows in the off hand —
    // `ProjectileWeaponItem.getHeldProjectile` only accepts ammo from the
    // two hands (off hand first), mirroring the established combat setup.
    stock
        .run(
            "item replace entity ArrowSlayer hotbar.0 with minecraft:bow 1",
            "Replaced ",
        )
        .await;
    stock
        .run(
            "item replace entity ArrowSlayer weapon.offhand with minecraft:arrow 1",
            "Replaced ",
        )
        .await;
    // Stone wall at x=4 (y 64..65), shooter at [0.5, 64.0, 0.5] facing +x.
    stock.setblock([4, 64, 0], "minecraft:stone").await;
    stock.setblock([4, 65, 0], "minecraft:stone").await;
    stock
        .tp("ArrowSlayer", [0.5, 64.0, 0.5], Some((-90.0, 0.0)))
        .await;
    stock.step(1).await;

    // Full-draw bow shot: 30 held ticks >= 20 -> pow = 1.0
    // (`BowItem.getPowerForTime`: (p^2+2p)/3 clamped; velocity pow*3.0 =
    // 3.0, `BowItem.releaseUsing`), released via RELEASE_USE_ITEM (the
    // action's sequence is not validated, `ServerGamePacketListenerImpl`
    // :1506-1508).
    let mark = a.mark();
    a.send(out::use_item(0, 1, -90.0, 0.0));
    stock.quiet().await;
    stock.step_bulk(30).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    stock.quiet().await;
    stock.step_bulk(10).await;
    let ev = a.events_since(mark);
    let arrow = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("arrow") => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION: arrow fired:\n{}", fmt_events(&ev)));

    // Precondition: the arrow stopped at the wall (the embedding hit sets
    // the delta movement to zero, `AbstractArrow.onHitBlock`:608) and is
    // within the handleAttack range check.
    let at = a
        .st()
        .entities
        .get(&arrow)
        .map(|e| e.pos)
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: arrow #{arrow} tracked after embedding:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert!(
        at[0] > 3.0 && at[0] < 5.0,
        "PRECONDITION: arrow stopped at the wall (x=4), at {at:?}:\n{}",
        fmt_events(&a.events_since(mark))
    );
    // Positive trigger evidence: the attack is inside the 6.0 reach, so
    // the disconnect below can only come from the non-attackable branch.
    let half = 0.25f64; // arrow box 0.5 x 0.5 x 0.5 (EntityTypes.java:161)
    let gap = |e: f64, c: f64| {
        let (lo, hi) = (c - half, c + half);
        if e < lo {
            lo - e
        } else if e > hi {
            e - hi
        } else {
            0.0
        }
    };
    let eye = [0.5f64, 65.62f64, 0.5f64]; // 64.0 + standing eye 1.62
    let dist = (gap(eye[0], at[0]).powi(2)
        + gap(eye[1], at[1]).powi(2)
        + gap(eye[2], at[2]).powi(2))
        .sqrt();
    assert!(
        dist < 6.0,
        "PRECONDITION: embedded arrow at {at:?} is {dist} from the standing \
         eye — outside the 6.0 reach (3.0 interaction range + 3.0 buffer, \
         AttackRange.java isInRange), the range check would drop the attack \
         silently instead of reaching the arrow branch"
    );

    // The attack itself.
    let atk_mark = a.mark();
    a.send_all(vec![out::attack(arrow), out::client_tick_end()]);
    stock.quiet().await;
    stock.step_bulk(3).await;
    let ev = a.events_since(atk_mark);
    let dc = ev.iter().find_map(|e| match &e.pkt {
        Cb::Disconnect { reason } => Some(reason.translate_key().unwrap_or("<literal>").to_owned()),
        _ => None,
    });
    assert_eq!(
        dc.as_deref(),
        Some("multiplayer.disconnect.invalid_entity_attacked"),
        "attacking a non-redirectable embedded arrow must disconnect with \
         multiplayer.disconnect.invalid_entity_attacked \
         (ServerGamePacketListenerImpl.java:2096-2117); got {} \
         (no or a different disconnect means the attack was silently \
         ignored or the arrow was treated as attackable):\n{}",
        match &dc {
            Some(r) => format!("disconnect key {r:?}"),
            None => "no Disconnect event".to_string(),
        },
        fmt_events(&ev)
    );
    // Intentional disconnect: the client is gone; asserting a healthy
    // connected client afterwards is wrong (AUTHORING).
}

