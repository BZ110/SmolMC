//! Arrow-family stock witnesses for the committed ENT batch (slice
//! `ent-gate3-stock`), split out of `ent_stock_witness.rs` when the module
//! grew past the ~800-line guideline: Tier 2-3 (water inertia vs air drag),
//! Tier 2-4 (pickup shake-time lockout) and Tier 2-5 (lava ignition +
//! water extinguish) all pin contracts whose committed SmolMC side lives in
//! `entities/projectile_matrix.rs`.
//!
//! Stock-only (`#[ignore = "requires stock vanilla 26.3"]`, run with
//! `-- --ignored`); each witness cites the committed test it pins in its
//! `PINNED:` doc line. Expected values come only from `unz/net/minecraft/**`
//! and `unz/data/minecraft/**`. A stock failure means the witness
//! expectation or setup is wrong — reconstruct from `unz/`, never accept,
//! skip, or weaken.
//!
//! Status: AWAITING VALIDATION.
//!
//! Shared stock observation facts (traced this slice, `unz/`):
//! - `EntityTypes.ARROW` is built with `.clientTrackingRange(4).updateInterval(20)`
//!   (`world/entity/EntityTypes.java:161`); `ChunkMap` builds the tracker with
//!   `UpdateInterval.periodic(type.updateInterval())`
//!   (`server/level/ChunkMap.java:1287-1288`), and `ServerEntity.sendChanges`
//!   only emits a movement/metadata bundle when
//!   `needsSync || updateInterval.test(tickCount) || entityData.isDirty()`
//!   (`server/level/ServerEntity.java:147`). A free-flying arrow therefore
//!   receives position packets only every 20 ticks plus event-driven
//!   `needsSync` packets (spawn `Projectile.java:177`, hits
//!   `AbstractArrow.java:301,310`) — per-tick drag ratios are NOT observable
//!   on stock; the Tier 2-3 witnesses pin the same constants through the
//!   landing end-state instead.
//! - Ordering within a world tick: `ServerLevel.tick` runs
//!   `chunkSource.tick` (`ServerLevel.java:387` -> `ServerChunkCache.tick`
//!   `:323-341` -> `chunkMap.tick()` `:335` -> the sendChanges loop
//!   `ChunkMap.java:1332-1370`) BEFORE `entityTickList.forEach`
//!   (`ServerLevel.java:413`). A state change made during world tick T's
//!   entity phase (an embedding hit, an ignition) flushes during world tick
//!   T+1's sendChanges phase.
//! - Stock time model: after `tick freeze`, `step(n)` advances one tick per
//!   console `tick step 1` with exact per-tick packet stamps; `step_bulk(n)`
//!   advances `n` ticks in one command (all packets stamped `t+n`); see
//!   `harness/stock.rs` and `docs/vanilla-likeness/REFERENCE.md` "Time
//!   model".

use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::stock::Stock;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::vanilla;

// ---------------------------------------------------------------------------
// Tier 2-3: arrow water inertia (0.6) vs air drag (0.99).
//
// Stock observation-model finding (traced this slice, decisive for design):
// `EntityTypes.ARROW` is built with `.updateInterval(20)`
// (`world/entity/EntityTypes.java:161`); `ChunkMap` builds the tracker with
// `UpdateInterval.periodic(type.updateInterval())`
// (`server/level/ChunkMap.java:1287-1288`) and `ServerEntity.sendChanges`
// only emits a movement bundle when `needsSync || updateInterval.test(tickCount)
// || entityData.isDirty()` (`server/level/ServerEntity.java:147`). A free-
// flying arrow therefore receives position packets only every 20 ticks plus
// event-driven `needsSync` packets (spawn :177, hits `AbstractArrow.java:301,310`)
// — the committed test's per-tick delta-RATIO bands cannot be re-observed on
// stock. These witnesses instead pin the same constants through the
// vanilla-guaranteed end state of the flight: the landing position, which is
// fully determined by the per-tick recurrence
// `v_{k+1} = v_k * drag_k + (0, -0.05, 0)` (AbstractArrow.tick :225-271,
// `getDefaultGravity` :357-358) and observable exactly (the embedding hit
// sets `needsSync`, so the client receives the final position stamped at the
// hit tick).
//
// Band derivation (design-time simulation, `unz/` constants only; the
// generator is preserved at `scratchpad/entities/ent_stock_water_sim.py`):
// - `Projectile.getMovementToShoot` (:169-171): `v0 = ((0,0,1) + t) * 3.0`,
//   `t_i ~ triangle(0, 0.0172275 * 1.0)` per axis, open range `(-S, S)`
//   (`RandomSource.triangle` = mean + spread*(nextDouble()-nextDouble()),
//   uncertainty 1.0 from `BowItem.releaseUsing` `pow * 3.0F, 1.0F`, full
//   draw `pow = 1.0` via `getPowerForTime`).
// - Spawn: `[0.5, 64.0 + 1.62 - 0.10000000149011612, 9.5]`
//   (`AbstractArrow.java:122`: `mob.getEyeY() - 0.1`).
// - Per-tick drag selection uses `wasTouchingWater` — the fluid overlap at
//   the PREVIOUS tick's end position (`Entity.isInWater` :1717-1719 returns
//   `wasTouchingWater`, refreshed by `updateFluidInteraction` :1772-1784 in
//   `super.tick()` at the END of `AbstractArrow.tick` :271; the interaction
//   box is the entity box deflated 0.001, any-block overlap,
//   `EntityFluidInteraction.java:43-72`). So exactly one drag factor applies
//   per tick: 0.6 in water (`getWaterInertia` :840-841), 0.99 in air
//   (`getAirDrag` :276-277).
// - Landing: the 0.5 box contacts the ground top (y=64.0) -> clip contact
//   y=64.25, then `onHitBlock` backs off `0.05 * signum(movement)`
//   (`AbstractArrow.java:604-608`).
// - Water column (witness geometry): x=0, y in {64,65}, z in 10..=30,
//   level-0 sources (fluids are not colliders; `ClipContext.Fluid.NONE`,
//   `AbstractArrow.java:255`).
// Simulated landing-z bands over the open spread range (grid-refined to
// n=15 per axis; stable to <0.01):
// - water row, vanilla 0.6-in-water: [19.68, 20.03], landing ticks 11-13;
// - water row, 0.99-in-water (the SmolMC fluid-drag-gap model): [29.52, 35.79];
// - air row, vanilla 0.99: [29.52, 35.79], landing ticks 6-8;
// - air row, no-drag 1.0 alternative: [30.13, 36.86] (overlaps the 0.99 band:
//   the air row is a control, NOT a fine discriminator — see LIMITS).
// Assertion margin M = 0.05 covers: MoveEntity 1/4096 quantisation (<= 0.001
// accumulated, `VecDeltaCodec` TRUNCATION_STEPS), the open-range endpoint
// expansion (<= 0.005), and fluid-box sampling nuances (<= 0.01).

/// Shared Tier 2-3 scenario: equip bow + arrows, stand the shooter at
/// `[0.5, 64.0, 9.5]` facing +z (yaw 0, pitch 0), optionally place the
/// water column (x=0, y in {64,65}, z in 10..=30, level-0 sources — a
/// fixture: the behaviour under test is the arrow's drag inside it),
/// full-draw (25 held ticks >= 20 -> `getPowerForTime` clamps pow to 1.0 ->
/// velocity 3.0 + open spread), release, let the flight land (30 stepped
/// ticks covers the simulated 6-13 tick flights with margin) and return the
/// client-observed landing z plus the arrow id. Positive evidence: the
/// AddEntity is observed, the water fixture cells are read back from the
/// client's world view, and the arrow is tracked and has moved.
async fn arrow_landing_z(name: &str, with_water: bool) -> (i32, f64) {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join(name).await;
    stock.freeze().await;
    stock
        .run(
            &format!("item replace entity {name} hotbar.0 with minecraft:bow 1"),
            "Replaced ",
        )
        .await;
    stock
        .run(
            &format!("item replace entity {name} weapon.offhand with minecraft:arrow 1"),
            "Replaced ",
        )
        .await;
    stock
        .tp(name, [0.5, 64.0, 9.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    if with_water {
        for z in 10..=30 {
            stock.setblock([0, 64, z], "minecraft:water[level=0]").await;
            stock.setblock([0, 65, z], "minecraft:water[level=0]").await;
        }
        // Positive precondition evidence: the client actually sees the
        // column cells at the entry and landing zones.
        for pos in [[0, 65, 12], [0, 64, 20], [0, 65, 20]] {
            assert_eq!(
                a.st().block(pos),
                Some(vanilla::state("water", &[("level", "0")])),
                "water fixture cell {pos:?} not visible to the client"
            );
        }
    }
    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    stock.quiet().await;
    stock.step_bulk(25).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    stock.quiet().await;
    stock.step_bulk(30).await;
    let ev = a.events_since(mark);
    let arrow = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("arrow") => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION: arrow fired:\n{}", fmt_events(&ev)));
    let pos = a
        .st()
        .entities
        .get(&arrow)
        .map(|e| e.pos)
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: arrow #{arrow} tracked after the flight window:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    // The arrow must actually have flown (spawn z = 9.5).
    assert!(
        (pos[2] - 9.5).abs() > 1.0,
        "PRECONDITION: arrow #{arrow} barely moved (z {pos:?}); the flight \
         did not happen:\n{}",
        fmt_events(&a.events_since(mark))
    );
    a.assert_healthy();
    (arrow, pos[2])
}

/// VANILLA: `world/entity/projectile/arrow/AbstractArrow.java` `tick`
///   (225-271): an arrow whose tracked fluid state is water applies
///   `applyInertia(getWaterInertia())` with `getWaterInertia() = 0.6F`
///   (:840-841) instead of the air drag `getAirDrag() = 0.99F` (:276-277);
///   the drag selector is `wasTouchingWater` — the fluid overlap at the
///   previous tick's end position (`Entity.isInWater` :1717-1719, refreshed
///   by `updateFluidInteraction` :1772-1784 at the END of the arrow tick,
///   `super.tick()` :271) — and gravity `0.05` applies regardless (:357-358).
///   The landing position is the exact end state of the recurrence
///   `v_{k+1} = v_k * drag_k + (0, -0.05, 0)` from the shoot velocity
///   `v0 = ((0,0,1) + t) * 3.0`, `t_i` open `(-0.0172275, 0.0172275)`
///   (`Projectile.getMovementToShoot` :169-171; `BowItem.releaseUsing`
///   full draw; spawn `AbstractArrow.java:122`).
/// PATH: use_item -> release -> arrow spawn -> per-tick water inertia 0.6 ->
///   ground clip + `onHitBlock` back-off (:604-608) -> `needsSync` position
///   packet (the only position sync a flying arrow gets besides the 20-tick
///   periodic one, `ServerEntity.java:147`, `EntityTypes.java:161`).
/// EXPECT: a full-draw arrow fired from `[0.5, 64.0, 9.5]` along +z over a
///   water column (x=0, y 64..65, z 10..=30) lands at client-observed
///   z in [19.63, 20.08] — the simulated vanilla band [19.68, 20.03] plus
///   the derived M=0.05 margin — and NOT in the 0.99-in-water band
///   [29.47, 35.84] (the SmolMC fluid-drag-gap model).
/// WHY: inside the column the horizontal velocity decays by 0.6 per tick, so
///   the flight converges to `z_entry + 1.5 * v0z` (~19.9) long before the
///   simulated 11-13-tick landing; with 0.99-in-water the same shot flies
///   like the air row (>= 29.5). The 9.4-block gap between the bands dwarfs
///   the M=0.05 margin (MoveEntity 1/4096 quantisation <= 0.001 accumulated,
///   open-range endpoint expansion <= 0.005, fluid-box sampling <= 0.01).
/// DETECTS: water treated as air drag (the committed test's measured SmolMC
///   0.99-in-water), missing water drag entirely (1.0), a wrong water
///   inertia constant, or water acting as a collider (the arrow would stop
///   at z=10 instead of converging at ~19.9).
/// LIMITS: stock cannot observe per-tick arrow positions (`updateInterval(20)`,
///   `EntityTypes.java:161` + `ServerEntity.java:147`), so the committed
///   test's per-tick ratio bands [0.59,0.61]/[0.985,0.995] are pinned here
///   through the landing end-state instead — an equivalent constant pin with
///   a wider but still decisive window. The water sources spread while
///   stepping (5-tick flow delay); the arrow enters the column on its first
///   flight tick (before any spread) and stays inside it (x drift <= 0.13),
///   so spread does not touch the modelled path. Wall-time estimate: ~40-60 s
///   (42 setblocks + join + 55 stepped ticks).
/// PINNED: `entities::projectile_matrix::arrow_water_column_applies_vanilla_water_inertia`
///   (committed ENT-batch test; a designed red on SmolMC — SmolMC applies
///   0.99 in water, DISCREPANCY reported there; this witness pins the
///   vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_arrow_water_column_lands_in_the_vanilla_water_inertia_band() {
    let (arrow, z) = arrow_landing_z("HydroArcher", true).await;
    // The two simulated bands are disjoint with a 9.4-block gap, so this
    // single membership assert IS the discrimination: landing in the 0.99-in-
    // water band [29.52, 35.79] (SmolMC's fluid-drag-gap model) fails it.
    assert!(
        (19.63..=20.08).contains(&z),
        "arrow #{arrow} landed at z={z}; vanilla water inertia 0.6 per tick \
         (AbstractArrow.java:230-233, 840-841) over the column z=10..=30 \
         converges the flight to the simulated band [19.68, 20.03] (M=0.05 \
         for wire quantisation + open spread range). A landing near 29.5-35.8 \
         would mean the water column applied air drag 0.99 instead (SmolMC's \
         fluid-drag-gap behaviour)"
    );
}

/// VANILLA: same recurrence as the water row but over dry ground: the air
///   drag `getAirDrag() = 0.99F` (`AbstractArrow.java:263-265, 276-277` —
///   `if (!this.isInWater()) applyInertia(getAirDrag())` after the move)
///   applies for the whole flight, with gravity 0.05 (:357-358).
/// PATH: use_item -> release -> arrow spawn -> per-tick air drag 0.99 ->
///   ground clip + back-off -> `needsSync` landing position.
/// EXPECT: the identical shot with NO water column lands at client-observed
///   z in [29.47, 35.84] — the simulated 0.99 band [29.52, 35.79] plus
///   M=0.05.
/// WHY: the band is wide because the air flight length depends on the open
///   vertical spread `v0y` (flight time 6-8 ticks); it excludes gross
///   errors (missing drag/gravity, wrong spawn offset, wrong pow) but NOT
///   a 0.99-vs-1.0 air-drag swap (the no-drag band [30.13, 36.86] overlaps
///   it) — this row is the control proving stock arrows obey the unz air
///   constants under identical shot mechanics, while the water row carries
///   the fine pin.
/// DETECTS: air drag absent or grossly wrong, wrong gravity, wrong spawn
///   height, or a shot-mechanics difference between the two rows (the water
///   row's convergence depends on the same v0).
/// LIMITS: as above, the air row cannot finely discriminate 0.99 from 1.0
///   through landing distance alone (documented trade-off; the committed
///   test's per-tick air ratios [0.985,0.995] are SmolMC-side observation).
///   Wall-time estimate: ~30-45 s.
/// PINNED: `entities::projectile_matrix::arrow_water_column_applies_vanilla_water_inertia`
///   (the air-band half of the same committed test; stock control row).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_arrow_air_flight_lands_in_the_vanilla_air_drag_band() {
    let (arrow, z) = arrow_landing_z("DryArcher", false).await;
    assert!(
        (29.47..=35.84).contains(&z),
        "arrow #{arrow} landed at z={z}; vanilla air drag 0.99 per tick \
         (AbstractArrow.java:263-265, 276-277) with gravity 0.05 from the \
         full-draw spread band simulates to [29.52, 35.79] (M=0.05): \
         out-of-band"
    );
}

// ---------------------------------------------------------------------------
// Tier 2-4: embedded-arrow pickup shake-time lockout (T+7/T+8 gate opening).
//
// Stock embed anchor (traced this slice): `onHitBlock` sets `shakeTime = 7`
// and `setInGround(true)` (`AbstractArrow.java:611,609`); the dirty IN_GROUND
// synched data (index 10 — `ID_FLAGS` 8, `PIERCE_LEVEL` 9, `IN_GROUND` 10,
// `AbstractArrow.java:67-69` after the eight base accessors of
// `Entity.java:257-271`; defined at `:144-146`) flushes through the
// `entityData.isDirty()` arm of the `ServerEntity.sendChanges` gate
// (`ServerEntity.java:147`). Ordering within a world tick:
// `ServerLevel.tick` runs `chunkSource.tick` (:387 -> `ServerChunkCache.tick`
// :323-341 -> `chunkMap.tick()` :335 -> the sendChanges loop
// `ChunkMap.java:1332-1370`) BEFORE `entityTickList.forEach` (:413), so an
// arrow embedding during world tick T flushes its metadata during world tick
// T+1: the observed EntityData tick E is exactly T+1. The gate opens at
// T+7/T+8 = E+6/E+7 (player aiStep vs arrow tick ordering inside one world
// tick is not fixed by source, `Player.aiStep` :459-485 touches every tick);
// pickup runs `playerTouch` (`AbstractArrow.java:744-753`:
// `(isInGround() || isNoPhysics()) && shakeTime <= 0`) -> `tryPickup`
// (player-owned arrows are ALLOWED: the `setOwner` override :704-741 upgrades
// DISALLOWED -> ALLOWED for a `Player` owner) -> `player.take` broadcasts
// `ClientboundTakeItemEntityPacket` (`LivingEntity.java:3551`) -> discard.
// The witness therefore pins: NO TakeItem/RemoveEntities at ticks <= E+5
// (strictly before the earliest legitimate opening E+6) and the pickup
// (TakeItem collector=self amount=1 + RemoveEntities) by E+9 (vanilla worst
// case E+7 plus the committed test's proven packet margin shape).

/// VANILLA: `world/entity/projectile/arrow/AbstractArrow.java` `onHitBlock`
///   (591-616): a block hit zeroes the delta movement (:608), sets
///   `IN_GROUND` (:610) and `shakeTime = 7` (:611); `tick` (200-202)
///   decrements `shakeTime` once per server tick; `playerTouch` (744-753)
///   picks the arrow up only while `(isInGround() || isNoPhysics()) &&
///   shakeTime <= 0`; `Player.aiStep` (`world/entity/player/Player.java:459-485`)
///   touches every entity within the `inflate(1.0, 0.5, 1.0)` pickup area
///   each tick. A player-fired arrow is pickup-ALLOWED: the `setOwner`
///   override (`AbstractArrow.java:704-741`) upgrades the constructor
///   default DISALLOWED (:86) to ALLOWED for a `Player` owner. `player.take`
///   broadcasts `ClientboundTakeItemEntityPacket` (`LivingEntity.java:3551`)
///   and the arrow is discarded. The embedding hit at world tick T flushes
///   the dirty IN_GROUND data (index 10) during world tick T+1's sendChanges
///   phase (ordering: `ServerLevel.java:387` chunkSource BEFORE `:413`
///   entity tick), so the observed EntityData tick E equals T+1 and the
///   pickup gate opens at T+7/T+8 = E+6/E+7 (player-vs-entity tick ordering
///   inside one world tick is not fixed by source).
/// PATH: use_item -> release -> arrow spawn -> block hit (IN_GROUND +
///   shakeTime=7 flush at E) -> shooter walks into the touch area -> 7
///   shakeTime decrements -> aiStep touch -> tryPickup -> TakeItem +
///   RemoveEntities.
/// EXPECT: after the shooter stands on the embedded arrow: NO
///   TakeItem and NO RemoveEntities for the arrow at any tick <= E+5, and
///   the pickup (RemoveEntities + a TakeItem with collector = the shooter
///   and amount 1) arrives by E+9.
/// WHY: `shakeTime = 7` is set on the hit tick T; the decrements run on
///   each subsequent arrow tick, so the gate opens at T+7 at the latest
///   T+8 (E+6/E+7 with E = T+1). The E+5 lower bound is strictly before
///   the earliest legitimate opening (E+6), so a pickup at or below it
///   proves a missing/short lockout; the E+9 upper bound is the committed
///   test's proven worst-case-plus-packet-margin shape and catches any
///   lockout longer than vanilla's seven decrements.
/// DETECTS: a missing shake-time lockout (instant pickup on first touch),
///   a lockout that outlasts vanilla's seven decrements, or a pickup that
///   skips the TakeItem broadcast.
/// LIMITS: the walk is a single teleport onto the arrow (the touch area is
///   re-verified against the vanilla inflate(1.0,0.5,1.0) geometry before
///   the window, as positive trigger evidence); the arrow must not be
///   disturbed beneath it (flat ground, no block changes); the E anchor is
///   the metadata stamp, so the witness inherits the one-tick sendChanges
///   offset derived above rather than an observed-lag estimate. Stock
///   wall-time estimate: ~40-60 s (12 setblocks + join + ~35 stepped ticks).
/// PINNED: `entities::projectile_matrix::embedded_arrow_pickup_waits_out_seven_tick_shake_time`
///   (committed ENT-batch test; a designed red on SmolMC — SmolMC removed
///   the arrow at embed+10, one tick past the vanilla worst case; this
///   witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_embedded_arrow_pickup_waits_out_the_seven_tick_shake_time() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("Shaker").await;
    stock.freeze().await;
    stock
        .run(
            "item replace entity Shaker hotbar.0 with minecraft:bow 1",
            "Replaced ",
        )
        .await;
    stock
        .run(
            "item replace entity Shaker weapon.offhand with minecraft:arrow 1",
            "Replaced ",
        )
        .await;
    // Stone wall at z=4 (3 wide, 4 tall) — the committed setup geometry.
    for x in -1..=1 {
        for y in 64..=67 {
            stock.setblock([x, y, 4], "minecraft:stone").await;
        }
    }
    stock
        .tp("Shaker", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;

    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    stock.quiet().await;
    stock.step_bulk(25).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    stock.quiet().await;

    // Step tick-by-tick (exact stamps) until the arrow spawns and its
    // IN_GROUND flag (entity-data index 10) arrives: E, the embedding
    // anchor. Bounded at 25 ticks (the flight is ~2-3 ticks).
    let mut arrow_id: Option<i32> = None;
    let mut embed: Option<u64> = None;
    for _ in 0..25 {
        stock.step(1).await;
        let ev = a.events_since(mark);
        if arrow_id.is_none() {
            arrow_id = ev.iter().find_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("arrow") => {
                    Some(id)
                }
                _ => None,
            });
        }
        if let Some(id) = arrow_id {
            embed = ev.iter().find_map(|e| match &e.pkt {
                Cb::EntityData { id: eid, values }
                    if *eid == id
                        && values
                            .iter()
                            .any(|(k, v)| *k == 10 && matches!(v, MetaValue::Bool(true))) =>
                {
                    Some(e.tick)
                }
                _ => None,
            });
            if embed.is_some() {
                break;
            }
        }
    }
    let arrow_id = arrow_id
        .expect("PRECONDITION: arrow fired within 25 ticks of the release");
    let embed = embed.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: IN_GROUND (entity-data idx 10) true for arrow \
             #{arrow_id} within 25 ticks of the release — the embedding hit \
             must flush its dirty data at T+1 (ServerEntity.java:147 dirty \
             arm; AbstractArrow.java:610; ServerLevel.java:387 before :413):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });

    // Walk the shooter onto the arrow (single teleport, one world tick) and
    // verify positive trigger evidence: the arrow is inside the vanilla
    // touch area (player box 0.6x1.8x0.6 inflated by (1.0,0.5,1.0),
    // Player.java:465; arrow box 0.5^3, EntityTypes.java:161).
    stock
        .tp("Shaker", [0.5, 64.0, 3.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    let (ppos, apos) = {
        let st = a.st();
        (st.position, st.entities.get(&arrow_id).map(|e| e.pos))
    };
    let apos = apos.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: arrow #{arrow_id} still tracked at E+1:\n{}",
            fmt_events(&a.events_since(mark))
        )
    });
    let ppos = ppos.expect("player position synced");
    let in_area = (apos[0] - ppos[0]).abs() <= 0.3 + 1.0 + 0.25
        && (apos[2] - ppos[2]).abs() <= 0.3 + 1.0 + 0.25
        && apos[1] >= ppos[1] - 0.5 - 0.25
        && apos[1] <= ppos[1] + 1.8 + 0.5 + 0.25;
    assert!(
        in_area,
        "PRECONDITION: arrow at {apos:?} must sit inside the inflated touch \
         area around the player at {ppos:?} (Player.java:465), otherwise the \
         lockout window below observes nothing:\n{}",
        fmt_events(&a.events_since(mark))
    );

    // Phase 1: let six world ticks elapse (stamps E+1..E+6 — the earliest
    // legitimate opening is E+6 = T+7), then verify nothing was picked up
    // or removed strictly before it could expire.
    for _ in 0..6 {
        stock.step(1).await;
    }
    let ev = a.events_since(mark);
    let early_removal = ev.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&arrow_id) && e.tick <= embed + 5 => {
            Some(e.tick)
        }
        _ => None,
    });
    assert!(
        early_removal.is_none(),
        "arrow #{arrow_id} was removed at tick {early_removal:?}, only {} \
         ticks after the embedding anchor E={embed} — vanilla holds pickup \
         until shakeTime <= 0 (7 decrements: AbstractArrow.java:611, \
         200-202, 745; earliest legitimate opening E+6 = T+7):\n{}",
        early_removal.map(|t| t as i64 - embed as i64).unwrap_or(0),
        fmt_events(&ev)
    );
    let early_take = ev
        .iter()
        .find(|e| {
            matches!(&e.pkt, Cb::TakeItem { item, .. } if *item == arrow_id && e.tick <= embed + 5)
        })
        .map(|e| e.tick);
    assert!(
        early_take.is_none(),
        "TakeItem for arrow #{arrow_id} at tick {early_take:?}, only {} \
         ticks after E={embed} — vanilla requires shakeTime <= 0 \
         (AbstractArrow.java:745):\n{}",
        early_take.map(|t| t as i64 - embed as i64).unwrap_or(0),
        fmt_events(&ev)
    );

    // Phase 2: the pickup must arrive by E+9 (vanilla worst case E+7 plus
    // the committed test's packet margin). Scan the events already in hand
    // first — a legitimate opening at E+6 may already have fired — then
    // step up to three more ticks.
    let scan = |ev: &[crate::vanilla_likeness::harness::Event]| -> Option<u64> {
        ev.iter().find_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&arrow_id) => Some(e.tick),
            _ => None,
        })
    };
    let mut removed = scan(&ev);
    for _ in 0..3 {
        if removed.is_some() {
            break;
        }
        stock.step(1).await;
        removed = scan(&a.events_since(mark));
    }
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "the shake-time lockout must expire and the standing player \
             must pick the arrow up by E+9 = {} (vanilla gate opens at \
             T+7/T+8 = E+6/E+7: AbstractArrow.java:200-202,611,745; \
             Player.java:459-485):\n{}",
            embed + 9,
            fmt_events(&a.events_since(mark))
        )
    });
    assert!(
        removed <= embed + 9,
        "pickup/ removal at {removed} exceeds E+9 = {} — vanilla holds \
         pickup for exactly seven shakeTime decrements \
         (AbstractArrow.java:611,200-202,745)",
        embed + 9
    );
    let ev = a.events_since(mark);
    assert!(
        ev.iter().any(|e| matches!(
            &e.pkt,
            Cb::TakeItem { item, collector, amount: 1 }
                if *item == arrow_id && *collector == a.entity()
        )),
        "survival pickup must emit TakeItem for the embedded arrow \
         (LivingEntity.java:3551):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: ignition — `world/level/material/LavaFluid.java` `entityInside`
///   (119-123) applies `InsideBlockEffectType.LAVA_IGNITE`
///   (`world/entity/InsideBlockEffectType.java:14` -> `Entity::lavaIgnite`,
///   `Entity.java:660-663`: `if (!fireImmune()) igniteForSeconds(15.0F)` ->
///   `igniteForTicks` :685-694 sets `remainingFireTicks = 300`; arrows are
///   not fire-immune — `EntityType.Builder.fireImmune` defaults false
///   (`EntityType.java:499`) and the ARROW builder never sets it
///   (`EntityTypes.java:161`) — and the sweep that finds the lava cell runs
///   `applyEffectsFromBlocks(initialPosition, nextLocation)` on every flight
///   step (`AbstractArrow.java:293`). Extinguish — `AbstractArrow.tick`
///   (204-206): `if (isInWaterOrRain()) clearFire()`;
///   `Entity.clearFire` (705-707) zeroes the remaining fire ticks; the flag
///   refresh `setSharedFlagOnFire(remainingFireTicks > 0)` runs in
///   `baseTick` (called via `super.tick()` at `AbstractArrow.java:271` ->
///   `Entity.tick` :539) in the same arrow tick, updating shared-flags
///   synched data index 0, bit 0x01 (`Entity.java:257-258`, `:602-604`).
///   The arrow survives the lava: `Projectile.hurtServer` (450-456) always
///   returns false (no damage), so `lavaHurt` (:666-680) cannot kill it.
/// PATH: use_item -> release -> arrow spawn -> flight step sweeps the lava
///   cell (0,65,3) -> LAVA_IGNITE -> FLAG_ONFIRE sync (dirty arm of
///   `ServerEntity.java:147`) -> next flight steps cross the water cells
///   (0,65,5..7) -> clearFire -> FLAG_ONFIRE cleared.
/// EXPECT: an arrow shot at draw 14 / pitch -3 from [0.5, 64.0, 0.5] along
///   +z crosses the lava cell (trajectory y ~ 65.5-65.7, inside [65,66))
///   and gains FLAG_ONFIRE (index 0, bit 0x01) within 15 ticks, then loses
///   it within the window (lit, lit+8] after crossing the water.
/// WHY: at the draw-14 velocity (~1.9 blocks/tick, `BowItem.getPowerForTime`
///   14/20 -> pow 0.63 -> pow*3.0) the arrow covers the two-block gap from
///   the lava cell to the first water cell in ~1 tick; clearFire and the
///   flag refresh happen inside the same arrow tick, so extinguishing is
///   observed almost immediately. The +8-tick window absorbs the EntityData
///   broadcast granularity and player/entity tick ordering (committed-test
///   margins, re-derived here from the flush ordering
///   `ServerLevel.java:387` before `:413`).
/// DETECTS: fire never extinguished in water (missing
///   isInWaterOrRain/clearFire), a burning arrow that cannot ignite in the
///   first place (missing fluid->projectile ignition), or a wrong ignition
///   duration visible as an early self-extinguish.
/// LIMITS: mirrors the committed fixture geometry (raised lava source with
///   glass sides and stone beneath; water cells beyond it); fresh-world
///   weather holds clear for the whole ~30-tick window (the weather cycle
///   starts clear and needs 10^4 ticks to change), so `isInRain` cannot
///   trivially satisfy the extinguish (the committed test's documented
///   false-pass risk, bounded here by the fresh-world window); no
///   `fixture_time` equivalent is set. Stock wall-time estimate: ~40-60 s
///   (9 setblocks + join + ~30 stepped ticks).
/// PINNED: `entities::projectile_matrix::burning_arrow_entering_water_loses_on_fire_flag`
///   (committed ENT-batch test; a designed red on SmolMC — FLAG_ONFIRE
///   never arrives because SmolMC lacks the fluid<->arrow ignition path;
///   this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_burning_arrow_entering_water_loses_the_on_fire_flag() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("SteamArcher").await;
    stock.freeze().await;
    stock
        .run(
            "item replace entity SteamArcher hotbar.0 with minecraft:bow 1",
            "Replaced ",
        )
        .await;
    stock
        .run(
            "item replace entity SteamArcher weapon.offhand with minecraft:arrow 1",
            "Replaced ",
        )
        .await;
    // Raised lava source with glass sides and stone beneath (the committed
    // fixture geometry), then a water column beyond it.
    stock.setblock([0, 64, 3], "minecraft:stone").await;
    stock.setblock([-1, 65, 3], "minecraft:glass").await;
    stock.setblock([1, 65, 3], "minecraft:glass").await;
    stock.setblock([0, 64, 4], "minecraft:stone").await;
    stock.setblock([0, 65, 3], "minecraft:lava[level=0]").await;
    for z in 5..=7 {
        stock.setblock([0, 64, z], "minecraft:stone").await;
        stock.setblock([0, 65, z], "minecraft:water[level=0]").await;
    }
    stock
        .tp("SteamArcher", [0.5, 64.0, 0.5], Some((0.0, -3.0)))
        .await;
    stock.step(1).await;

    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, -3.0));
    stock.quiet().await;
    stock.step_bulk(14).await;
    a.send(out::player_action(out::RELEASE_USE_ITEM, [0; 3], 0, 2));
    stock.quiet().await;

    // Wait for the arrow to spawn and gain FLAG_ONFIRE (index 0, bit 0x01),
    // stepping tick-by-tick for exact stamps. Bounded at 15 ticks (the lava
    // cell is ~1.3 ticks ahead at the draw-14 velocity).
    let mut arrow_id: Option<i32> = None;
    let mut lit: Option<u64> = None;
    for _ in 0..15 {
        stock.step(1).await;
        let ev = a.events_since(mark);
        if arrow_id.is_none() {
            arrow_id = ev.iter().find_map(|e| match e.pkt {
                Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("arrow") => {
                    Some(id)
                }
                _ => None,
            });
        }
        if let Some(id) = arrow_id {
            lit = ev.iter().find_map(|e| match &e.pkt {
                Cb::EntityData { id: eid, values }
                    if *eid == id
                        && values.iter().any(|(k, v)| {
                            *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 != 0)
                        }) =>
                {
                    Some(e.tick)
                }
                _ => None,
            });
            if lit.is_some() {
                break;
            }
        }
    }
    let arrow_id =
        arrow_id.expect("PRECONDITION: arrow fired within 15 ticks of the release");
    let lit = lit.unwrap_or_else(|| {
        panic!(
            "PRECONDITION: arrow #{arrow_id} must gain FLAG_ONFIRE (entity-data \
             idx 0, bit 0x01) within 15 ticks — the flight step sweeps the lava \
             cell (0,65,3) and LAVA_IGNITE applies \
             (LavaFluid.java:119-123; InsideBlockEffectType.java:14; \
             Entity.java:660-663):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });

    // Extinguish: the next flight steps cross the water cells (0,65,5..7).
    let mut cleared: Option<u64> = None;
    for _ in 0..8 {
        stock.step(1).await;
        let ev = a.events_since(mark);
        cleared = ev.iter().find_map(|e| match &e.pkt {
            Cb::EntityData { id: eid, values }
                if *eid == arrow_id
                    && e.tick > lit
                    && values.iter().any(|(k, v)| {
                        *k == 0 && matches!(v, MetaValue::Byte(b) if *b & 0x01 == 0)
                    }) =>
            {
                Some(e.tick)
            }
            _ => None,
        });
        if cleared.is_some() {
            break;
        }
    }
    let cleared = cleared.unwrap_or_else(|| {
        panic!(
            "burning arrow #{arrow_id} (lit at {lit}) must lose the on-fire \
             bit within the window (lit, lit+8] — clearFire on \
             isInWaterOrRain (AbstractArrow.java:204-206 -> Entity.java:705-707, \
             602-604):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });
    assert!(
        cleared > lit && cleared <= lit + 8,
        "vanilla clears fire in water within the same tick chain \
         (AbstractArrow.java:204-206 -> Entity.java:705-707, 602-604): \
         expected the on-fire bit cleared in ({lit}, {}], observed {cleared}",
        lit + 8
    );
    a.assert_healthy();
}
