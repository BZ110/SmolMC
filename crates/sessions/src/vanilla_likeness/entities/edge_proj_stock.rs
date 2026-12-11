//! `edge_proj` stock witnesses — unmodified vanilla 26.3 execution evidence
//! for the hurting-projectile (SmallFireball) contracts pinned on the
//! SmolMC side of this slice, plus the stock-reachable legs of the masked
//! entities (ghast egg chain, eye-of-ender flat-world branch, firework-rocket
//! item-use path). Stock-only: `#[ignore = "requires stock vanilla 26.3"]`,
//! run with `-- --ignored --test-threads=2` and
//! `VL_REFERENCE_ROOT=<main checkout>` (see docs/vanilla-likeness/REFERENCE.md).
//! Expected values come only from `unz/net/minecraft/**` and
//! `unz/data/minecraft/**`; a stock failure means the witness expectation or
//! setup is wrong — reconstruct from `unz/`, never accept, skip or weaken.
//!
//! Shared stock observation facts (traced for this slice):
//! - `EntityTypes.SMALL_FIREBALL` is `sized(0.3125F, 0.3125F)` with
//!   `clientTrackingRange(4).updateInterval(10)` (EntityTypes.java:312);
//!   `ServerEntity.sendChanges` emits a movement bundle only on
//!   `needsSync || updateInterval.test(tickCount) || entityData.isDirty()`
//!   (ServerEntity.java:147), so a free-flying fireball receives absolute or
//!   delta position packets every 10 ticks — per-tick recurrences are NOT
//!   stock-observable, and W1 pins them through the shift-invariant affine
//!   relation between consecutive equal-spaced sync samples instead
//!   (same design decision as `ent_stock_witness_arrows.rs` Tier 2-3).
//! - Ordering within a world tick: `ServerLevel.tick` runs the chunk/sendChanges
//!   phase BEFORE `entityTickList.forEach` (ent_stock_witness_arrows module
//!   note), so an entity-phase change made during tick T is flushed during
//!   tick T+1's sendChanges pass.
//! - Stock time model: after `tick freeze`, `step(n)` advances one tick per
//!   console `tick step 1` with exact per-tick packet stamps; `step_bulk(n)`
//!   advances n ticks in one command (REFERENCE.md "Time model").
//!
//! Status: Awaiting validation.

use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::stock::Stock;
use crate::vanilla_likeness::vanilla;

use super::edge_proj_support::{first_on_fire_tick, removed_tick, uuid_owner_nbt};

/// Parses the numeric value out of a `data get entity ...` console reply
/// ("... has the following entity data: <value>"), tolerating the float
/// 'f'/'d' display suffix. Used by the flight witness's SERVER-side per-tick
/// position sampling (ENT-edge_proj-12 fix): the recurrence is asserted on
/// ground-truth server positions, not on client-sync arrivals.
fn parse_data_float(line: &str) -> f64 {
    let idx = line
        .rfind("data: ")
        .map(|i| i + "data: ".len())
        .unwrap_or_else(|| panic!("no 'data: ' marker in the console line: {line}"));
    let tok = line[idx..].trim();
    let t = tok.trim_end_matches(['f', 'd']);
    t.parse::<f64>()
        .unwrap_or_else(|e| panic!("unparsable data-get value '{tok}' in line '{line}': {e}"))
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/AbstractHurtingProjectile.java`
///   `tick` (:70-100) applies `applyInertia` (:102-120) FIRST every server
///   tick: `v' = (v + normalize(v) * accelerationPower) * inertia` with
///   `accelerationPower = 0.1` (:23, :29 — it never grows; it only changes on
///   deflection, :180-189) and air inertia `getInertia() = 0.95F`
///   (:150-152). `Entity.tick` is `baseTick` only (Entity.java:538-540) — no
///   `applyGravity` anywhere in this class — so a SmallFireball flies LEVEL
///   forever and its direction is invariant (`v + v̂*0.1` stays parallel to
///   `v`). For the pure +z motion summoned here (Motion NBT [0,0,1],
///   Entity.java:2328), consecutive single-tick z-displacements obey the
///   exact affine law `d_{n+1} = 0.95*d_n + 0.095` (applyInertia runs BEFORE
///   setPos every tick, so the law is phase-invariant — no alignment with the
///   summon tick needed). The speed recurrence `v_{n+1} = 0.95(v_n + 0.1)`
///   increases monotonically toward the fixed point `v* = 1.9` from `v_0 = 1.0`,
///   so EVERY true per-tick delta is strictly `< 1.9` (and `> 0` for the +z
///   Motion) — the bound is asserted DIRECTLY on server-side deltas.
///
///   Sampling (ENT-edge_proj-12 fix, 2026-12-11/12): positions are read
///   SERVER-side (`data get entity @e[type=minecraft:small_fireball,limit=1]
///   Pos[i]`) after every `tick step 1` — ground truth, independent of the
///   client-sync cadence. The earlier client-side design sampled the synced
///   position view and filtered to "provably single-tick" pairs (label
///   spacing 1 AND |dz| < 2.0, separating single ticks < 1.9+2/4096 from
///   two-tick spans >= 2.133); that filter was TIMING-FRAGILE: the label
///   spacing is the sync-DELIVERY timing, not the true server-tick span. The
///   fix-round gate-3 run observed a spacing-2 flush with a lone spacing-1
///   label pair whose dz=2.370 was actually a TWO-tick span — 0 valid pairs,
///   the witness FAILED on code byte-identical to runs that passed (run1 +
///   fix-round FAIL vs run3/run4/rerun1/rerun2/solo1-5 PASS). Server-side
///   sampling removes the sync timing from the loop: consecutive samples are
///   consecutive server ticks BY CONSTRUCTION, no pair filter exists anymore,
///   and the fixed point is asserted as physics (v_n < 1.9), not approximated
///   through a threshold. The old cadence note is preserved here for the
///   record: the client view flushed at NEARLY-CONSECUTIVE labels in gate-3
///   run 1 (52,53,54,56,57,...; ServerEntity.java:147 broadcast gate + the
///   26.3 interpolation-tracker paths :139-146/:180-191 flush more often
///   than the updateInterval(10) grid, EntityTypes.java:312), and client
///   positions sat on the 1/4096 MoveEntity grid (3.76123046875 =
///   15406/4096 exactly).
///   `tick` (:90-92) also re-ignites the fireball every tick
///   (`shouldBurn` = true, :142-144 → `igniteForSeconds(1.0F)`), and
///   `baseTick` (Entity.java:603) broadcasts the shared-flags ON_FIRE bit
///   (index 0, defined for every entity in the Entity constructor,
///   Entity.java:337-347) from the second entity tick on.
/// PATH: frozen stock → `/summon small_fireball` with Motion [0,0,1] +
///   acceleration_power 0.1 → 8 ON_FIRE-phase steps → 16 sampling ticks,
///   each followed by a server-side `data get entity Pos[i]` read.
/// EXPECT: the AddEntity velocity round-trips the summoned Motion (±0.002);
///   the ON_FIRE bit (index 0, 0x01) arrives within 8 steps; ≥ 15 true
///   per-tick z-deltas all inside (0, 1.9) with ≥ 3 consecutive pairs
///   satisfying `d2 = 0.95*d1 + 0.095` within 0.002; server-side x/y stay
///   EXACTLY on the spawn axis (±1e-9; no gravity, no lateral drift); the
///   fireball is never removed inside the window (no lifetime, no ground
///   contact — checked every tick before each read).
/// WHY: the single-tick law is exact for any phase, and it separates the wrong
///   models by far more than the 0.002 bound: a constant-velocity flight
///   (SmolMC's current model) leaves residual |0.095 − 0.05·d| ≥ 0.04 for
///   d ∈ [1.0, 1.9]; ThrowableProjectile-style 0.99 drag gives
///   |0.095 − 0.04·d| ≈ 0.043+; an inertia-0.95 mutant WITHOUT acceleration
///   gives exactly 0.095. TOL 0.002 is UNCHANGED from the client-side
///   version (derived from 1/4096-grid quantisation: ≤ 2·(2/4096) ≈ 0.00095
///   compounded through 0.95·; client-side residuals observed ~0.00005);
///   server-side positions are unquantised doubles, so residuals there are
///   ~1e-15 and the bound is slack — kept identical so the fix strengthens
///   the cadence independence and nothing else.
/// DETECTS: constant-velocity flight (SmolMC's current model), wrong
///   acceleration/inertia constants, gravity leaking into the class, missing
///   self-ignition, or a fireball that despawns mid-flight.
/// LIMITS: the 0.1 CONSTRUCTOR launch speed (AbstractHurtingProjectile:37-42
///   `assignDirectionalMovement(direction, accelerationPower)`) is NOT
///   witnessable here — the summon NBT supplies its own Motion; the
///   deterministic constructor paths are the dispenser (FireChargeItem.java:69-79,
///   needs a dispenser + redstone rig) and blaze AI (Blaze.java:238-241, aim
///   noise ±17° at 6 blocks), neither set up in this slice (area doc, open
///   questions). The fireball flies to z ≈ 35 within the window (26 total
///   ticks); the observer stands ~39 blocks away at most, inside the 4-chunk
///   tracking range that the arrow witnesses already exercised at comparable
///   distances.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_small_fireball_flight_matches_the_acceleration_inertia_recurrence() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("FlameObserver").await;
    stock.freeze().await;
    stock
        .tp("FlameObserver", [0.5, 64.0, -3.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;

    let mark = a.mark();
    stock
        .summon(
            "small_fireball",
            [0.5, 65.5, 0.5],
            Some("{Motion:[0.0d,0.0d,1.0d],acceleration_power:0.1d}"),
        )
        .await;
    stock.step(2).await;
    stock.quiet().await;
    let ev0 = a.events_since(mark);
    let (fb, spawn_tick, vel) = ev0
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, vel, .. }
                if kind == vanilla::entity_type("small_fireball") =>
            {
                Some((id, e.tick, vel))
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION small_fireball summoned:\n{}",
                fmt_events(&ev0)
            )
        });
    for (axis, v) in vel.iter().enumerate() {
        let expected = if axis == 2 { 1.0 } else { 0.0 };
        assert!(
            (v - expected).abs() <= 0.002,
            "AddEntity velocity axis {axis} = {v}, expected the summoned Motion \
             {expected} (±0.002 LpVec3/float rounding; the spawn-data velocity \
             field must carry the delta movement, ClientboundAddEntityPacket \
             movement via Vec3.LP_STREAM_CODEC)"
        );
    }

    // Self-ignition: the ON_FIRE bit must arrive within 8 steps of the spawn.
    let lit_deadline = spawn_tick + 8;
    let mut lit: Option<u64> = None;
    for _ in 0..8 {
        stock.step(1).await;
        stock.quiet().await;
        if let Some(t) = first_on_fire_tick(&a.events_since(mark), fb) {
            lit = Some(t);
            break;
        }
    }
    assert!(
        lit.is_some_and(|t| t <= lit_deadline),
        "the vanilla SmallFireball ignites itself every tick (shouldBurn true, \
         AbstractHurtingProjectile.java:142-144 → igniteForSeconds(1.0F) :90-92) \
         and baseTick broadcasts the ON_FIRE bit (Entity.java:603, index 0 from \
         Entity.java:337-347); no bit within 8 steps of spawn (tick {spawn_tick})"
    );

    // Step out the flight sampling the SERVER's exact position after EVERY
    // tick (`data get entity`, ground truth). This replaces the old
    // client-side transition sampling + pair filter, which was flaky
    // (ENT-edge_proj-12): the client view's label spacing is the sync
    // delivery timing, NOT the true server-tick span — a spacing-2 flush
    // with a lone spacing-1 label pair whose dz=2.370 was actually a
    // TWO-tick span made the |dz|<2.0 filter find 0 pairs and fail the
    // witness on byte-identical code that passed other runs. Server-side
    // sampling removes the sync timing from the loop: consecutive samples
    // are consecutive server ticks BY CONSTRUCTION (one `tick step 1` per
    // sample), so no pair filter is needed and no bound is widened.
    const SAMPLES: usize = 16;
    let mut zs: Vec<(u64, f64)> = Vec::new();
    let mut xs: Vec<f64> = Vec::new();
    let mut ys: Vec<f64> = Vec::new();
    for _ in 0..SAMPLES {
        stock.step(1).await;
        stock.quiet().await;
        // Removal check first (client-visible contract); read into a local
        // so no state guard is held across the console commands.
        let rem = {
            let st = a.st();
            st.events
                .iter()
                .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&fb)))
        };
        assert!(
            !rem,
            "a free SmallFireball has no lifetime and never touches ground \
             or air here (AbstractHurtingProjectile.tick :70-100) — it must \
             not be removed within the window (RemoveEntities seen)"
        );
        let sel = "data get entity @e[type=minecraft:small_fireball,limit=1]";
        let zline = stock
            .run(&format!("{sel} Pos[2]"), "has the following entity data")
            .await;
        let xline = stock
            .run(&format!("{sel} Pos[0]"), "has the following entity data")
            .await;
        let yline = stock
            .run(&format!("{sel} Pos[1]"), "has the following entity data")
            .await;
        zs.push((stock.game_time().await, parse_data_float(&zline)));
        xs.push(parse_data_float(&xline));
        ys.push(parse_data_float(&yline));
    }
    // x/y stay EXACTLY on the spawn axis (server ground truth: no gravity,
    // no lateral drift — Entity.tick :538-540 is baseTick only and the
    // summoned Motion has zero x/y components).
    for i in 0..SAMPLES {
        assert!(
            (xs[i] - 0.5).abs() <= 1e-9 && (ys[i] - 65.5).abs() <= 1e-9,
            "server-side fireball drifted off its level +z axis at sample \
             {i}: x={} y={} — the class applies no gravity \
             (Entity.tick :538-540) and no lateral motion",
            xs[i],
            ys[i]
        );
    }
    // True per-tick deltas (consecutive samples = consecutive server ticks).
    let deltas: Vec<f64> = zs.windows(2).map(|w| w[1].1 - w[0].1).collect();
    assert!(
        deltas.len() >= 4,
        "expected >= 4 per-tick deltas from {SAMPLES} server-side samples; \
         got {} from z-samples {zs:?}",
        deltas.len()
    );
    // Fixed-point bound asserted DIRECTLY on ground-truth deltas: the speed
    // recurrence v_{n+1} = 0.95*(v_n + 0.1) increases monotonically toward
    // v* = 0.1*0.95/(1-0.95) = 1.9 and never reaches it, so every true
    // per-tick delta is strictly < 1.9 (and > 0 for the +z Motion). The old
    // client-side |dz|<2.0 threshold approximated this separation through
    // the sync cadence; 1.9 is the physics itself — NOT a widened bound.
    for (i, d) in deltas.iter().enumerate() {
        assert!(
            *d > 0.0 && *d < 1.9,
            "per-tick delta #{i} = {d} outside (0, 1.9): the speed sequence \
             v_n = 1.9 - 0.9*0.95^n is bounded by its fixed point \
             (applyInertia :102-120, inertia 0.95 :150-152 with no \
             SmallFireball override, acceleration 0.1 :23/:29); \
             z-samples {zs:?}"
        );
    }
    // Consecutive true per-tick deltas: d2 = 0.95*d1 + 0.095. Server-side
    // positions are unquantised doubles (residuals ~1e-15); the ±0.002
    // bound is kept UNCHANGED from the client-side version.
    let mut checked = 0;
    for w in deltas.windows(2) {
        let expected = 0.95 * w[0] + 0.095;
        assert!(
            (w[1] - expected).abs() <= 0.002,
            "fireball #{fb}: consecutive server-side per-tick z-deltas \
             d1={:.6} d2={:.6} violate the vanilla recurrence \
             d2 = 0.95*d1 + 0.095 = {expected:.6} (±0.002) — \
             AbstractHurtingProjectile.applyInertia :102-120 with \
             accelerationPower 0.1 (:23, :29) and air inertia 0.95 \
             (:150-152, no SmallFireball override); z-samples {zs:?}",
            w[0],
            w[1]
        );
        checked += 1;
    }
    assert!(
        checked >= 3,
        "only {checked} consecutive per-tick delta pairs available; \
         expected >= 3 to pin the recurrence; z-samples {zs:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/hurtingprojectile/SmallFireball.java`
///   `onHitBlock` (:57-73): a player-owned (non-Mob-owner) SmallFireball that
///   hits a block places `BaseFireBlock.getState` (BaseFireBlock.java:43-47)
///   at `hitResult.getBlockPos().relative(hitResult.getDirection())` — the
///   face-relative cell — when that cell `isEmptyBlock` (LevelReader.java:93-95:
///   isAir), and `onHit` (:76-82) discards the fireball. With a non-flammable
///   support and no flammable neighbour the placed state is the default fire
///   state (FireBlock.getStateForPlacement, both branches return
///   `defaultBlockState()` when no neighbour can burn).
/// PATH: frozen stock → stone wall z=4 (x -1..1, y 64..67) + support stone
///   at (0,64,3) (the fire cell's fuel-less support — `FireBlock.canSurvive`
///   :121-123 decays fire over air within a few ticks, empirically verified)
///   → summon small_fireball with Motion [0,0,1] at [0.5, 65.5, 0.5] → the
///   level flight clips the wall's north face around tick 4-5 (cumulative z:
///   1.545, 2.633, 3.761, 4.928 — the 0.15625 half-box reaches 3.844 inside
///   tick 4) → fire at (0,65,3) + RemoveEntities. The player stands 2 blocks
///   EAST of the spawn point at (2.5, 64, 0.5): a summon INSIDE the player's
///   hitbox would be hit on tick 1 (the owner exemption does not apply — the
///   console-summoned fireball has owner null, and even an owned fireball is
///   only exempt as a same-vehicle passenger, Projectile.canHitEntity
///   :368-376 + AbstractHurtingProjectile :138-140).
/// EXPECT: the client sees the default fire state at (0,65,3) and the
///   fireball removed, within 12 steps of the summon.
/// WHY: the recurrence above fixes the hit tick deterministically (Motion is
///   exact, no noise on this path); the +12 bound absorbs the pairing/flush
///   offsets. The placed-state equality is the same derivation the SmolMC-side
///   control uses.
/// DETECTS: fire placed on the wrong cell or inside the wall, no placement,
///   or a fireball that survives its block hit instead of discarding.
/// LIMITS: single deterministic flight; the fire's own spread/decay is out of
///   scope (the assertion reads the cell immediately after impact).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_small_fireball_block_hit_places_fire_and_discards() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("WallPyroStock").await;
    stock.freeze().await;
    stock
        .tp("WallPyroStock", [2.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    for y in 64..=67 {
        for x in -1..=1 {
            stock.setblock([x, y, 4], "minecraft:stone").await;
        }
    }
    // Solid support BELOW the fire cell: `FireBlock.canSurvive`
    // (FireBlock.java:121-123) keeps fire only when the block below is
    // face-sturdy (or a flammable neighbour exists); fuel-less fire over air
    // DECAYS within a few ticks — verified empirically 2026-12-11 (console
    // `setblock ... minecraft:fire` over air → "Changed the block at" but
    // `execute if block ... minecraft:fire` false and the client received
    // only the coalesced AIR update; the flat surface is y=63, so (0,64,3)
    // is air). The support stone also sits clear of the fireball's path
    // (bottom edge 65.5 − 0.15625 = 65.34375 > 65.0).
    stock.setblock([0, 64, 3], "minecraft:stone").await;

    let mark = a.mark();
    stock
        .summon(
            "small_fireball",
            [0.5, 65.5, 0.5],
            Some("{Motion:[0.0d,0.0d,1.0d],acceleration_power:0.1d}"),
        )
        .await;
    stock.step(12).await;
    stock.quiet().await;
    let ev = a.events_since(mark);
    let fb = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("small_fireball") => {
                Some(id)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION small_fireball summoned:\n{}", fmt_events(&ev)));
    // Read into a local first: a nested `a.st()` inside the assert message
    // re-locks the first argument's guard on the failure branch and masks the
    // real assertion (HARNESS DEADLOCK GUARD — hit in gate-3 run 1).
    let cell = a.st().block([0, 65, 3]);
    assert_eq!(
        cell,
        Some(vanilla::default_state("fire")),
        "vanilla places fire at the face-relative cell when it is air \
         (SmallFireball.java:65-69 + LevelReader.java:93-95); got {}\n{}",
        match cell {
            Some(id) => vanilla::describe_state(id),
            None => "None".to_string(),
        },
        fmt_events(&ev)
    );
    let rt = removed_tick(&ev, fb).unwrap_or_else(|| {
        panic!(
            "the fireball must discard after the block hit (SmallFireball.java:76-82):\n{}",
            fmt_events(&ev)
        )
    });
    let add_tick = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, .. } if id == fb => Some(e.tick),
            _ => None,
        })
        .expect("AddEntity seen above");
    assert!(
        rt <= add_tick + 10,
        "removal at {rt} is too late for the tick-4/5 impact (summon {add_tick})"
    );
    a.assert_healthy();
}

/// VANILLA (validator finding F1 companion witness): fuel-less fire over air
///   is REMOVED BY VANILLA IN THE SAME TICK AS PLACEMENT. `SmallFireball.onHitBlock`
///   (:57-73) places fire via `setBlockAndUpdate` (flags 3 — LevelWriter.java:13-15,
///   no SKIP_ON_PLACE) → `LevelChunk.setBlockState` calls `state.onPlace(...)`
///   (LevelChunk.java:355, gate `!isClientSide && (flags & 512) == 0`) →
///   `BaseFireBlock.onPlace` (:153) removes the fire when
///   `!state.canSurvive(level, pos)` (:164-166); `FireBlock.canSurvive`
///   (:120-124) needs a face-sturdy block below OR a flammable neighbour
///   (`isValidFireLocation` :252-265). With AIR below the fire cell and no
///   flammable neighbour, the placement and the removal coalesce into a
///   single AIR block update on the wire (empirically: probe logs
///   `edge_proj_diag3/4/5.log` — console `setblock ... minecraft:fire` over
///   air printed "Changed the block at" but `execute if block ...
///   minecraft:fire` was false and the client received only state 0).
/// PATH: frozen stock → stone wall z=4 (x -1..1, y 64..67) with NO support
///   under the fire cell → summon small_fireball with Motion [0,0,1] at
///   [0.5, 65.5, 0.5] (player 2 blocks east, out of the hitbox) → impact on
///   (0,65,4)'s north face at ~spawn+4 → discard.
/// EXPECT: the fireball IS removed (impact control) and the cell (0,65,3) is
///   NOT fire at the end of the window — vanilla leaves no fuel-less fire
///   burning over air.
/// WHY: this is the vanilla half of the ENT-edge_proj-11 divergence pair;
///   the SmolMC-side red is
///   `edge_proj_smolmc::fire_charge_small_fireball_leaves_no_fuel_less_fire_over_air`.
/// DETECTS: a backend change that leaves fuel-less fire burning over air
///   (this witness would still pass — it pins VANILLA), and conversely it
///   would fail if placement/impact regressed (the removal control).
/// LIMITS: the assertion reads the final cell state; a transient fire state
///   removed before the flush cannot flip it (the wire coalesces same-tick
///   place+remove — diag evidence above); W2 pins the SUSTAINABLE counterpart
///   (support stone) on the same geometry.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_small_fireball_fuel_less_fire_over_air_is_removed() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("FuelLessPyro").await;
    stock.freeze().await;
    stock
        .tp("FuelLessPyro", [2.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    for y in 64..=67 {
        for x in -1..=1 {
            stock.setblock([x, y, 4], "minecraft:stone").await;
        }
    }
    // NOTE: deliberately NO support stone under (0,65,3) — the fuel-less
    // configuration vanilla cannot sustain (onPlace:164-166).

    let mark = a.mark();
    stock
        .summon(
            "small_fireball",
            [0.5, 65.5, 0.5],
            Some("{Motion:[0.0d,0.0d,1.0d],acceleration_power:0.1d}"),
        )
        .await;
    stock.step(12).await;
    stock.quiet().await;
    let ev = a.events_since(mark);
    let fb = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("small_fireball") => {
                Some(id)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION small_fireball summoned:\n{}", fmt_events(&ev)));
    // Impact control: the fireball must reach the wall and discard.
    let rt = removed_tick(&ev, fb).unwrap_or_else(|| {
        panic!(
            "PRECONDITION the fireball must discard after the block hit \
             (SmallFireball.java:76-82):\n{}",
            fmt_events(&ev)
        )
    });
    let add_tick = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, .. } if id == fb => Some(e.tick),
            _ => None,
        })
        .expect("AddEntity seen above");
    assert!(
        rt <= add_tick + 10,
        "removal at {rt} is too late for the tick-4/5 impact (summon {add_tick})"
    );
    // Read into a local first (nested st() in the message would deadlock on
    // the failure branch — area-doc trap 16).
    let cell = a.st().block([0, 65, 3]);
    assert_ne!(
        cell,
        Some(vanilla::default_state("fire")),
        "vanilla removes fuel-less fire in the SAME tick as placement \
         (BaseFireBlock.onPlace:164-166 + FireBlock.canSurvive:120-124 + \
         LevelChunk.setBlockState:355; flags 3 via LevelWriter:13-15): the \
         cell (0,65,3) must NOT be burning after the impact. got {}\n{}",
        match cell {
            Some(id) => vanilla::describe_state(id),
            None => "None".to_string(),
        },
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/SpawnEggItem.java` `useOn` (:45-50): a ghast spawn
///   egg used on a block spawns the egg's `EntityType` (gated by
///   `type.canSpawn`) at the face-relative spawn position and consumes the
///   egg in survival. A ghast runs `GhastShootFireballGoal`
///   (Ghast.java:60-67 goal registration, :438-500): with a target within 64
///   blocks and line of sight it charges for 20 ticks (levelEvent 1015 at 10)
///   and spawns a `LargeFireball` — entity type `fireball` (vanilla registry
///   entry EntityTypes.java:224, the FIREBALL/LargeFireball registration —
///   resolved BY NAME here via `vanilla::entity_type("fireball")`; SmolMC's
///   separate constant ENTITY_FIREBALL=53, pvp.rs:387, plays no role in this
///   witness) — aimed at the target with NO aim noise
///   (Ghast.java:481-494), owned by the ghast (AbstractHurtingProjectile.java:44-48
///   setOwner).
/// PATH: frozen stock → `item replace` ghast_spawn_egg into hotbar.0 → use
///   the egg on the top face of the grass at (0,63,3) → ghast AddEntity →
///   within the goal cadence (target scan + 20-tick charge) a fireball
///   AddEntity.
/// EXPECT: one ghast AddEntity, the egg consumed (count 0), and — within 150
///   further steps — one `fireball` AddEntity whose owner data field is the
///   ghast's id.
/// WHY: the ghast is the vanilla fireball-family spawner; this witnesses the
///   egg→mob→fireball chain that the SmolMC side cannot reach at all (no
///   ghast in `MobKind`, replication/mobs.rs; `ENTITY_FIREBALL` unused in
///   production). The 150-step bound covers the NearestAttackableTargetGoal
///   scan (Ghast.java:64-66) + 20-tick charge + flush offsets.
/// DETECTS: eggs that spawn nothing, wrong-mob spawns, a ghast that never
///   fires, or a fireball without ghast ownership.
/// LIMITS: the fireball's explosion leg (LargeFireball.onHit → explode,
///   LargeFireball.java:33-44, power = Ghast.explosionPower = 1,
///   Ghast.java:50,78-79) and its 6.0 direct-hit damage (:47-59) are NOT
///   asserted here — the aimed flight makes the impact point
///   position-dependent; they stay source-traced (area doc). The ghast may
///   drift (RandomFloatAroundGoal, Ghast.java:61) but stays within the 64-block
///   firing range; the player may take incidental explosion damage/knockback
///   after the assertion window — only connection health is required.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_ghast_spawn_egg_spawns_ghast_which_fires_a_fireball() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("GhastHandler").await;
    stock.freeze().await;
    // NO difficulty call: the flat profile's default difficulty is already
    // easy, and 26.3 answers `difficulty easy` on an easy world with
    // "The difficulty did not change; it is already set to Easy" — a variant
    // `Stock::difficulty` does not accept (it waits for the success string),
    // so the call would time out. Nothing in this witness depends on the
    // difficulty level.
    stock
        .tp("GhastHandler", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    stock
        .run(
            "item replace entity GhastHandler hotbar.0 with minecraft:ghast_spawn_egg 1",
            "Replaced ",
        )
        .await;

    let mark = a.mark();
    a.send_all(vec![
        out::use_item_on(0, [0, 63, 3], 1, [0.5, 1.0, 0.5], false, 1),
        out::client_tick_end(),
    ]);
    stock.quiet().await;
    stock.step(6).await;
    stock.quiet().await;
    let ev = a.events_since(mark);
    let ghast_kind = vanilla::entity_type("ghast");
    let ghast = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == ghast_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION the ghast_spawn_egg must spawn a ghast \
                 (SpawnEggItem.java:45-50):\n{}",
                fmt_events(&ev)
            )
        });
    assert_eq!(
        a.st().inventory[36].count,
        0,
        "survival spawn-egg use consumes the egg (SpawnEggItem useOn → \
         ItemStack.consume):\n{}",
        fmt_events(&ev)
    );

    // The ghast charges 20 ticks once it has a target, then fires.
    let fireball_kind = vanilla::entity_type("fireball");
    let mut fired: Option<(i32, i32)> = None;
    for _ in 0..15 {
        stock.step_bulk(10).await;
        stock.quiet().await;
        let evs = a.events_since(mark);
        if let Some((id, data)) = evs.iter().find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, data, .. } if kind == fireball_kind => Some((id, data)),
            _ => None,
        }) {
            fired = Some((id, data));
            break;
        }
    }
    let (_fb, owner) = fired.unwrap_or_else(|| {
        panic!(
            "the charged ghast must fire a LargeFireball (entity type fireball, \
             id 53; Ghast.java:438-500 — 20-tick charge, no aim noise) within \
             150 steps; ghast #{ghast} fired nothing:\n{}",
            fmt_events(&a.events_since(mark))
        )
    });
    assert_eq!(
        owner, ghast,
        "the LargeFireball must carry the ghast as its owner (fireball AddEntity \
         data field; AbstractHurtingProjectile.java:44-48 setOwner)"
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/EnderEyeItem.java` `use` (:85-121): using an eye of
///   ender while NOT looking at an end portal frame starts the use (:92), then
///   searches for the nearest `EYE_OF_ENDER_LOCATED` structure within 100
///   blocks (:95). The tag
///   `data/minecraft/tags/worldgen/structure/eye_of_ender_located.json`
///   contains ONLY `minecraft:stronghold`, and the `smolmc-flat` profile
///   (`level-type=minecraft:flat`, reference_server.py SMOLMC_FLAT) generates
///   NO structures — so on this world the search returns null and the use
///   takes the CONSUME branch (:97-98): NO `EyeOfEnder` entity, NO item
///   consumption, no launch sound.
/// PATH: frozen stock → `item replace` ender_eye into hotbar.0 → look up
///   (pitch -80, open sky) → use_item → 10 stepped ticks.
/// EXPECT: no eye_of_ender AddEntity, the stack still exactly 1, client
///   healthy.
/// WHY: this pins the branch that IS executable on a flat world. The spawn
///   branch (:101-120: EyeOfEnder at mid-height, signalTo, launch sound with
///   pitch lerp(random, 0.33, 0.5), consume) requires a stronghold within 100
///   blocks and is therefore NOT witnessable on this profile — recorded as an
///   explicit non-witness in the area doc; the SmolMC-side red for that
///   branch carries the same double mask.
/// DETECTS: an eye entity spawning without a structure, the eye being
///   consumed on the CONSUME branch, or a crash on the null-structure path.
/// LIMITS: negative contract (absence of the spawn) with the positive
///   precondition that the item was granted and is visible in the mirror
///   before the use; the client's inventory mirror is authoritative here
///   because nothing mutates it.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_eye_of_ender_flat_world_spawns_nothing_and_consumes_nothing() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("EyeWalker").await;
    stock.freeze().await;
    stock
        .tp("EyeWalker", [0.5, 64.0, 0.5], Some((0.0, -80.0)))
        .await;
    stock.step(1).await;
    stock
        .run(
            "item replace entity EyeWalker hotbar.0 with minecraft:ender_eye 1",
            "Replaced ",
        )
        .await;
    stock.step(1).await;
    stock.quiet().await;
    assert_eq!(
        a.st().inventory[36].count,
        1,
        "PRECONDITION: the ender_eye must be in hotbar.0 before the use"
    );

    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, -80.0));
    stock.quiet().await;
    stock.step(10).await;
    stock.quiet().await;
    let ev = a.events_since(mark);
    let eye_kind = vanilla::entity_type("eye_of_ender");
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == eye_kind)),
        "the flat world has no EYE_OF_ENDER_LOCATED structure within 100 \
         blocks (tag: stronghold only), so vanilla must take the CONSUME \
         branch (EnderEyeItem.java:95-98) and spawn NO eye:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        a.st().inventory[36].count,
        1,
        "the CONSUME branch consumes nothing (EnderEyeItem.java:97-98 — the \
         consume(1) at :116 belongs to the spawn branch)"
    );
    a.assert_healthy();
}

/// VANILLA: `world/item/FireworkRocketItem.java` `useOn` (:30-50): using a
///   firework rocket on a block (not fall-flying) spawns a
///   `FireworkRocketEntity` via `Projectile.spawnProjectile` at
///   `clickLocation + direction.step * 0.15` with the player as owner (:43),
///   consumes one (:44) and returns SUCCESS. The entity launches with delta
///   `(triangle(0, 0.002297), 0.05, triangle(0, 0.002297))` (constructor
///   FireworkRocketEntity.java:56-73) and a PLAIN rocket's lifetime is
///   `10*flightCount + nextInt(6) + nextInt(7)` (:72) with
///   `flightCount = 1 + fireworks.flightDuration()` (:64-70) — a plain
///   `minecraft:firework_rocket` carries the FIREWORKS component with
///   `flight_duration = 1` (empirically verified 2026-12-11: the rocket's
///   own `LifeTime` NBT read 25 = 20+5; `Fireworks.java:19-23`), so
///   lifetime ∈ [20, 31] ticks. `tick` (:114-188) increments `life` (:173)
///   and explodes when `life > lifetime` (:178-186): `explode` (:188-193)
///   broadcasts entity event 17, fires the EXPLODE game event, deals the
///   (empty — no explosions list) explosion damage and discards. The launch
///   sound plays on the first tick where `life == 0` (:169-171).
/// PATH: frozen stock → `item replace` a plain firework_rocket into hotbar.0
///   → use it on the top face of the grass at (0,63,3) → the rocket spawns
///   near (0.5, 64.15, 3.5), rises ~0.05/tick accelerating +0.04/tick
///   vertically, and explodes after [21,32] entity ticks.
/// EXPECT: one firework_rocket AddEntity owned by the player with velocity
///   ≈ (≈0, 0.05, ≈0); the launch sound; the rocket still present 6 steps
///   after its AddEntity (lower bound: minimum lifetime 20); entity event 17
///   and RemoveEntities within [add+16, add+38]; the player at 20 HP (a
///   plain rocket deals zero explosion damage — the same harmless contract
///   `combat/pvp_ammo` pins for the crossbow contact path).
/// WHY: the item-use spawn path is distinct from the crossbow path already
///   covered by `combat/pvp_ammo.rs` (contact explosion) and the
///   `/summon{LifeTime}` path covered by `entities/edge_evt_stock.rs`
///   (lifetime explosion); this witness pins the natural item-use entry and
///   its RNG lifetime window. The window carries a −5/+6 margin around the
///   [add+21, add+32] entity-tick range for SetTime-stamp lag (observed
///   ±1-2); gate-3 run 3 witnessed an explosion at add+29 with LifeTime 25
///   (probe log `edge_proj_diag6.log`) — the earlier [add+8, add+28] window
///   was derived from a WRONG lifetime range ([10,22], assuming an absent
///   FIREWORKS component) and missed it. The 0.002297 triangle spread is an
///   OPEN range (RandomSource.triangle), hence the ±0.0035 velocity bound.
/// DETECTS: no entity on block use, wrong owner, wrong launch velocity, an
///   instant or missing explosion, explosion damage from a plain rocket.
/// LIMITS: the exact explosion tick is RNG-bound within [21,32] entity ticks
///   after the spawn tick — the window asserts the range, not a tick; the
///   rocket rises ~1.6 blocks within the window (open air, no collider).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_firework_rocket_block_use_launches_and_lifetime_explodes() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("RocketStocker").await;
    stock.freeze().await;
    stock
        .tp("RocketStocker", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    stock
        .run(
            "item replace entity RocketStocker hotbar.0 with minecraft:firework_rocket 1",
            "Replaced ",
        )
        .await;

    let mark = a.mark();
    a.send_all(vec![
        out::use_item_on(0, [0, 63, 3], 1, [0.5, 1.0, 0.5], false, 1),
        out::client_tick_end(),
    ]);
    stock.quiet().await;
    stock.step(3).await;
    stock.quiet().await;
    let ev = a.events_since(mark);
    let rocket_kind = vanilla::entity_type("firework_rocket");
    let (rocket, add_tick, vel) = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity {
                id,
                kind,
                vel,
                data,
                ..
            } if kind == rocket_kind => Some((id, e.tick, (vel, data))),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION the rocket block use must spawn a \
                 FireworkRocketEntity (FireworkRocketItem.java:43):\n{}",
                fmt_events(&ev)
            )
        });
    let (vel, data) = vel;
    assert_eq!(
        data,
        a.entity(),
        "the rocket must carry the using player as owner (useOn passes \
         context.getPlayer())"
    );
    assert!(
        vel[0].abs() <= 0.0035 && vel[2].abs() <= 0.0035 && (vel[1] - 0.05).abs() <= 0.002,
        "launch velocity {vel:?} outside the constructor's \
         (triangle(0, 0.002297), 0.05, triangle(0, 0.002297)) (±0.0035/0.002; \
         FireworkRocketEntity.java:69-71)"
    );
    // Launch sound on the first tick (life == 0).
    let launch = ev.iter().any(|e| match &e.pkt {
        Cb::Sound { sound, inline, .. } => {
            inline.as_deref() == Some("minecraft:entity.firework_rocket.launch")
                || *sound == vanilla::sound("entity.firework_rocket.launch")
        }
        _ => false,
    });
    assert!(
        launch,
        "the rocket plays entity.firework_rocket.launch on its first tick \
         (FireworkRocketEntity.java:169-171):\n{}",
        fmt_events(&ev)
    );

    // Lower bound: minimum lifetime 20 → no explosion/removal this early.
    stock.step(3).await;
    stock.quiet().await;
    let ev_mid = a.events_since(mark);
    assert!(
        removed_tick(&ev_mid, rocket).is_none(),
        "a plain rocket lives >= 20 entity ticks \
         (lifetime = 10*(1+flight_duration=1) + nextInt(6) + nextInt(7), \
         FireworkRocketEntity.java:64-73; empirically LifeTime NBT = 25); \
         removal before add+9 is too early:\n{}",
        fmt_events(&ev_mid)
    );

    // Upper bound: explode (event 17) + discard within the window. The search
    // must reach add+38 (the window's upper edge): the max lifetime 31
    // explodes at entity tick add+32 (`++life; life > lifetime`), plus flush
    // offsets. Gate-3 run 3 witnessed add+29 with LifeTime 25 — the earlier
    // 22/27-step searches and the [add+8, add+28] window came from a WRONG
    // lifetime derivation ([10,22], assuming an absent FIREWORKS component).
    let mut boom: Option<u64> = None;
    for _ in 0..36 {
        stock.step(1).await;
        stock.quiet().await;
        let evs = a.events_since(mark);
        if evs.iter().any(
            |e| matches!(&e.pkt, Cb::EntityEvent { id, event } if *id == rocket && *event == 17),
        ) {
            boom = evs
                .iter()
                .find(|e| matches!(&e.pkt, Cb::EntityEvent { id, event } if *id == rocket && *event == 17))
                .map(|e| e.tick);
            break;
        }
    }
    let boom = boom.unwrap_or_else(|| {
        panic!(
            "the rocket must explode with entity event 17 when life > lifetime \
             (FireworkRocketEntity.java:178-194; lifetime ∈ [20,31] for a \
             plain rocket — Items.java:1715 hard-carries \
             Fireworks(1, List.of()) ⇒ flightCount=2; LifeTime NBT probe read \
             25, log edge_proj_diag6.log):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });
    assert!(
        boom >= add_tick + 16 && boom <= add_tick + 38,
        "explosion at {boom} outside the lifetime window [{}..={}] around the \
         AddEntity at {add_tick} (lifetime 20..31 → explosion at add+[21,32] \
         entity ticks, minus a −5/+6 stamp-lag margin):\n{}",
        add_tick + 16,
        add_tick + 38,
        fmt_events(&a.events_since(mark))
    );
    stock.step(2).await;
    stock.quiet().await;
    let ev_end = a.events_since(mark);
    assert!(
        removed_tick(&ev_end, rocket).is_some(),
        "explode() discards the rocket (FireworkRocketEntity.java:194):\n{}",
        fmt_events(&ev_end)
    );
    assert_eq!(
        a.st().inventory[36].count,
        0,
        "the block use consumes one rocket (FireworkRocketItem.java:44)"
    );
    assert_eq!(
        a.st().health.map(|h| h.0),
        Some(20.0),
        "a plain rocket deals no explosion damage (empty explosions \
         list → dealExplosionDamage amounts to 0; FireworkRocketEntity.java:190-222)"
    );
    a.assert_healthy();
}

/// VANILLA (26.3, source-verified — this REPLACES the earlier "discard on
///   owner removal" reading of AbstractHurtingProjectile.tick :73-75):
///   `tick` (:73-75) discards when `owner != null && owner.isRemoved() ||
///   !level().hasChunkAt(pos)`. For a DISCONNECTED owner the first disjunct
///   can never fire in 26.3: `Projectile.getOwner()` (Projectile.java:92-94)
///   resolves through `EntityReference.getEntity` (EntityReference.java:58-82),
///   which NEVER returns a removed entity — the stored branch downgrades to
///   the UUID when the stored entity `isRemoved()`, and the UUID branch
///   returns only resolutions with `!isRemoved()`. After a full disconnect the
///   lookup itself fails (`PlayerList.remove` :308-340 calls
///   `level.removePlayerImmediately` + removes from `playersByUUID`;
///   `ServerLevel.getEntityInAnyDimension` :1442 → the level entity map no
///   longer holds the player) → `getOwner()` returns NULL → both disjuncts
///   false (the chunk stays loaded) → the fireball KEEPS FLYING. The only
///   owner-disconnect cleanup for thrown entities in 26.3 is the explicit
///   ThrownEnderpearl special case in `PlayerList.remove` (:326-332 — see the
///   companion witness below).
/// PATH: frozen stock → two clients (owner + watcher) → summon a
///   small_fireball with Motion [0,0,1], acceleration_power 0.1 and the
///   OWNER NBT = the owner's UUID (`[I;a,b,c,d]`, the form
///   `Projectile.readAdditionalSaveData` → `EntityReference.read` parses,
///   Projectile.java:119-120) → the watcher sees the AddEntity and the level
///   +z motion → the owner disconnects → 10 more steps.
/// EXPECT: NO RemoveEntities for the fireball within the 10 post-disconnect
///   steps; the watcher still tracks it; its z advances >= 2 blocks (it keeps
///   flying under the recurrence).
/// WHY: this is the NEGATIVE half of the owner-removal contract — it pins
///   that 26.3 does NOT discard the fireball (the :74 owner branch is dead
///   code for disconnected owners), so a future "fix" that adds an
///   owner-removal despawn must be re-verified against this trace first.
/// DETECTS: an owner-removal despawn that contradicts 26.3 semantics, or a
///   removal driven by the wrong cause (the watcher stays connected
///   throughout; the fireball flies away from both clients and hits nothing
///   inside the window).
/// LIMITS: the summon's Motion/Owner NBT make this deterministic; the 10-step
///   window stays inside the 4-chunk tracking range (z ≈ 16 at the end);
///   SmolMC's 30 s wall-clock despawn (replication/entities.rs:646) is far
///   outside the window, so the SmolMC-side parity control can mirror it.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_small_fireball_outlives_its_owner_disconnect() {
    let stock = Stock::start("smolmc-flat").await;
    let owner = stock.join("OwnerDiscarder").await;
    let watcher = stock.join("RemovalWatcher").await;
    stock.freeze().await;
    stock
        .tp("OwnerDiscarder", [0.5, 64.0, -3.5], Some((0.0, 0.0)))
        .await;
    stock
        .tp("RemovalWatcher", [6.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;

    let nbt = format!(
        "{{Motion:[0.0d,0.0d,1.0d],acceleration_power:0.1d,Owner:{}}}",
        uuid_owner_nbt(&owner.uuid())
    );
    let mark_w = watcher.mark();
    stock
        .summon("small_fireball", [0.5, 65.5, 0.5], Some(&nbt))
        .await;
    stock.step(3).await;
    stock.quiet().await;
    let ev = watcher.events_since(mark_w);
    let (fb, fb_data) = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, data, .. }
                if kind == vanilla::entity_type("small_fireball") =>
            {
                Some((id, data))
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION the watcher must see the summoned fireball:\n{}",
                fmt_events(&ev)
            )
        });
    // Ownership positive trigger (validator finding F4): the AddEntity data
    // field carries the OWNER's entity id (Projectile.getAddEntityPacket
    // :399-404 — `owner == null ? 0 : owner.getId()`). If the Owner NBT had
    // failed to parse, owner would be null from the start, data would be 0,
    // and every survival assertion below would pass VACUOUSLY.
    assert_eq!(
        fb_data,
        owner.entity(),
        "PRECONDITION the summoned fireball must carry the OWNER in its \
         AddEntity data field (Projectile.getAddEntityPacket :399-404) — \
         a mismatch means the Owner NBT did not resolve and the survival \
         assertions would be vacuous"
    );
    assert!(
        removed_tick(&ev, fb).is_none(),
        "the fireball must still be alive before the owner disconnects"
    );
    // Position at the disconnect, read into a local (no guard across steps).
    let z_before = watcher.st().entities.get(&fb).map(|e| e.pos[2]);
    assert!(
        z_before.is_some(),
        "PRECONDITION the watcher must track the fireball before the disconnect"
    );

    owner.disconnect().await;
    for _ in 0..10 {
        stock.step(1).await;
        stock.quiet().await;
    }
    let ev_end = watcher.events_since(mark_w);
    assert!(
        removed_tick(&ev_end, fb).is_none(),
        "vanilla 26.3 does NOT discard a SmallFireball when its owner \
         disconnects: `getOwner()` resolves through EntityReference which \
         never returns a removed entity (EntityReference.java:58-82) and the \
         post-removal lookup fails (PlayerList.remove :308-340), so the \
         `owner != null && owner.isRemoved()` disjunct \
         (AbstractHurtingProjectile.tick :74) is unreachable — the fireball \
         must STILL be tracked and flying (fireball #{fb}):\n{}",
        fmt_events(&ev_end)
    );
    let tracked = watcher.st().entities.get(&fb).map(|e| e.pos);
    assert!(
        tracked.is_some(),
        "the watcher must still track the fireball after the owner disconnect"
    );
    if let Some(p) = tracked {
        let z0 = z_before.unwrap_or(p[2]);
        assert!(
            p[2] - z0 >= 2.0,
            "the fireball must keep flying after the owner disconnect \
             (z {z0:.3} -> {:.3}, expected >= 2 blocks of advance under the \
             recurrence): {}",
            p[2],
            fmt_events(&ev_end)
        );
    }
    watcher.assert_healthy();
}

/// VANILLA: `server/players/PlayerList.remove` (:326-332): on a player
///   disconnect the server iterates `player.getEnderPearls()` and calls
///   `enderpearl.setRemoved(Entity.RemovalReason.UNLOADED_WITH_PLAYER)` —
///   the EXPLICIT inverse of the SmallFireball contract pinned by the witness
///   above. In-flight pearls register themselves with the owner
///   (`ThrownEnderpearl.setOwner` :51-55 → `registerToCurrentOwner` :65-71 →
///   `ServerPlayer.registerEnderPearl` :2416-2418; deregistered on landing,
///   :57-63), so `setRemoved` marks them removed → `levelCallback.onRemove`
///   (Entity.java:4364-4375) → RemoveEntities to every tracking viewer.
/// PATH: frozen stock → owner + watcher → owner gets an ender_pearl → throws
///   it STRAIGHT UP (pitch -90; ThrowableProjectile physics: rises ~1.5/tick
///   vs gravity 0.03/tick — airborne for the whole window) → the watcher
///   sees the AddEntity → the owner disconnects.
/// EXPECT: RemoveEntities for the pearl within 5 steps of the disconnect.
/// WHY: this is the contrast half of the owner-removal pair — pearls ARE
///   despawned on owner disconnect (explicit special case), fireballs are
///   NOT (dead owner branch). Pinning both prevents a future "fix" from
///   conflating the two.
/// DETECTS: a pearl that outlives its owner (missing special case), or a
///   fireball-style conflation where pearls are kept.
/// LIMITS: the owner-side teleport + 5.0 ender_pearl damage do NOT fire here
///   (the pearl is removed by the disconnect, not by a hit — ThrownEnderpearl
///   .onHit is never reached); the upward throw keeps the pearl clear of the
///   ground and of both clients' hitboxes inside the window.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_ender_pearl_is_despawned_when_its_owner_disconnects() {
    let stock = Stock::start("smolmc-flat").await;
    let owner = stock.join("PearlOwner").await;
    let watcher = stock.join("PearlWatcher").await;
    stock.freeze().await;
    stock
        .tp("PearlOwner", [0.5, 64.0, 0.5], Some((0.0, -90.0)))
        .await;
    stock
        .tp("PearlWatcher", [6.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    stock
        .run(
            "item replace entity PearlOwner hotbar.0 with minecraft:ender_pearl 1",
            "Replaced ",
        )
        .await;
    stock.step(1).await;
    stock.quiet().await;

    let pearl_kind = vanilla::entity_type("ender_pearl");
    let mark_w = watcher.mark();
    owner.send(out::use_item(0, 1, 0.0, -90.0));
    stock.step(2).await;
    stock.quiet().await;
    let ev = watcher.events_since(mark_w);
    let pearl = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == pearl_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION the watcher must see the thrown pearl:\n{}",
                fmt_events(&ev)
            )
        });
    assert!(
        removed_tick(&ev, pearl).is_none(),
        "the pearl must still be in flight before the owner disconnects"
    );

    owner.disconnect().await;
    let mut removal: Option<u64> = None;
    for _ in 0..5 {
        stock.step(1).await;
        stock.quiet().await;
        if let Some(t) = removed_tick(&watcher.events_since(mark_w), pearl) {
            removal = Some(t);
            break;
        }
    }
    assert!(
        removal.is_some(),
        "PlayerList.remove (:326-332) despawns the owner's IN-FLIGHT ender \
         pearls via setRemoved(UNLOADED_WITH_PLAYER) — the watcher must see \
         RemoveEntities for pearl #{pearl} within 5 steps of the disconnect:\n{}",
        fmt_events(&watcher.events_since(mark_w))
    );
    watcher.assert_healthy();
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/Snowball.java`
///   `onHit` (:67-74): EVERY snowball hit — block included — broadcasts
///   entity event 3 and discards the snowball server-side.
/// PATH: frozen stock → snowball thrown flat (power 1.5, gravity 0.03, drag
///   0.99 — `ThrowableProjectile.tick` :46-67, airborne ~10-12 ticks) →
///   ground contact → event 3 + RemoveEntities.
/// EXPECT: EntityEvent(snowball, 3) and the removal, both within 20 stepped
///   ticks of the throw.
/// WHY: the broadcast is unconditional on the hit type (:70); this pins the
///   block-hit leg that the SmolMC-side test reports as missing.
/// DETECTS: silent despawn without the break event, or a missing discard.
/// LIMITS: the landing tick is drag/gravity dependent; the 20-step bound
///   absorbs the ordering.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_snowball_block_hit_breaks_with_entity_event_three() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("SnowBreakerStock").await;
    stock.freeze().await;
    stock
        .tp("SnowBreakerStock", [0.5, 64.0, 0.5], Some((0.0, 0.0)))
        .await;
    stock.step(1).await;
    stock
        .run(
            "item replace entity SnowBreakerStock hotbar.0 with minecraft:snowball 1",
            "Replaced ",
        )
        .await;

    let mark = a.mark();
    a.send(out::use_item(0, 1, 0.0, 0.0));
    stock.quiet().await;
    stock.step_bulk(20).await;
    stock.quiet().await;
    let ev = a.events_since(mark);
    let snowball = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("snowball") => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| panic!("PRECONDITION snowball thrown:\n{}", fmt_events(&ev)));
    assert!(
        ev.iter().any(
            |e| matches!(&e.pkt, Cb::EntityEvent { id, event } if *id == snowball && *event == 3)
        ),
        "vanilla broadcasts entity event 3 on EVERY snowball hit, block \
         included (Snowball.java:67-74):\n{}",
        fmt_events(&ev)
    );
    assert!(
        removed_tick(&ev, snowball).is_some(),
        "the snowball discards on the hit (Snowball.java:71):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// Shared body of the two cow-registration witnesses: summon a cow 2.5 west,
/// throw `item` at the proven pitch-15 geometry, return the cow id.
async fn cow_registration_setup(
    stock: &Stock,
    name: &str,
    item: &str,
) -> (crate::vanilla_likeness::harness::Client, i32, usize) {
    let a = stock.join(name).await;
    stock.freeze().await;
    stock.tp(name, [0.5, 64.0, 0.5], Some((90.0, 15.0))).await;
    stock.step(1).await;
    let mark = a.mark();
    stock.summon("cow", [-2.5, 64.0, 0.5], None).await;
    stock.step(2).await;
    stock
        .run(
            &format!("item replace entity {name} hotbar.0 with minecraft:{item} 1"),
            "Replaced ",
        )
        .await;
    stock.step(1).await;
    stock.quiet().await;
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
                "PRECONDITION the cow must be summoned and tracked:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    (a, cow, mark)
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/Snowball.java`
///   `onHitEntity` (:58-64) + `DamageSources.thrown` (damage type
///   `minecraft:thrown`, direct = snowball, causing = owner;
///   `data/minecraft/damage_type/thrown.json`): a non-Blaze LivingEntity is
///   hurt with 0.0 — `LivingEntity.hurtServer` (LivingEntity.java:1254-1325)
///   still broadcasts the DamageEvent (:1317) and the health stays 10.
/// PATH: frozen stock → cow at [-2.5, 64, 0.5] → snowball at yaw 90 / pitch
///   15 (the geometry `projectiles_deep` derives: the cow box is crossed on
///   tick 2 under any spread).
/// EXPECT: exactly one DamageEvent on the cow with the (thrown, owner,
///   snowball) tuple; health unchanged (no update or 10.0).
/// WHY: mirrors the SmolMC-side red `snowball_on_cow_deals_zero_with_the_
///   thrown_damage_source_tuple`; the tuple is asserted nowhere else for
///   snowballs (the blaze twin is fixture-masked on SmolMC and HP-only).
/// DETECTS: missing hit registration, wrong source tuple, non-zero damage.
/// LIMITS: cow health 10; the 0-damage health may arrive as no EntityData.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_snowball_on_cow_deals_zero_with_the_thrown_source_tuple() {
    let stock = Stock::start("smolmc-flat").await;
    let (a, cow, mark) = cow_registration_setup(&stock, "FrostAuditStock", "snowball").await;
    a.send(out::use_item(0, 1, 90.0, 15.0));
    stock.quiet().await;
    stock.step_bulk(10).await;
    stock.quiet().await;
    let ev = a.events_since(mark);
    let hits = super::edge_proj_support::damage_events(&ev, cow);
    assert_eq!(
        hits.len(),
        1,
        "exactly one DamageEvent on the cow expected (Snowball.java:58-74):\n{}",
        fmt_events(&ev)
    );
    let thrown = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:thrown")
        .expect("minecraft:thrown in the synced registry");
    let snowball = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("snowball") => Some(id),
            _ => None,
        })
        .expect("snowball spawned");
    let (_, src, cause, direct) = hits[0];
    assert_eq!(
        (src, cause, direct),
        (thrown, a.entity(), snowball),
        "Snowball.onHitEntity hurts with damageSources().thrown(sb, owner) \
         (Snowball.java:63)\n{}",
        fmt_events(&ev)
    );
    let hp = super::edge_proj_support::latest_cow_health(&ev, cow);
    assert!(
        hp.is_none_or(|h| (h - 10.0).abs() < 1e-4),
        "0 damage to a non-Blaze (Snowball.java:61): health update {hp:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `world/entity/projectile/throwableitemprojectile/ThrownEnderpearl.java`
///   `onHitEntity` (:97-100): the pearl registers `hurt(thrown(this, owner),
///   0.0F)` on the struck entity — for a non-player LivingEntity that is a
///   broadcast DamageEvent (LivingEntity.java:1254-1325) with unchanged
///   health. (The player-target mirror — no event — is pinned by
///   `combat/edge_proj_throwables::pearl_on_player`.)
/// PATH: frozen stock → cow at [-2.5, 64, 0.5] → ender pearl at yaw 90 /
///   pitch 15 (identical ThrowableProjectile physics to the snowball).
/// EXPECT: exactly one DamageEvent on the cow with the (thrown, owner,
///   pearl) tuple; health unchanged; the pearl removed after the hit.
/// WHY: mirrors the SmolMC-side red
///   `ender_pearl_on_cow_registers_zero_damage_with_the_thrown_source_tuple`;
///   no existing test throws a pearl at a non-player entity.
/// DETECTS: pearls passing through mobs unregistered, wrong tuple, or the
///   pearl surviving the hit.
/// LIMITS: the owner-side teleport + 5.0 ender_pearl damage happen in this
///   scenario too (ThrownEnderpearl.onHit) but are covered contracts
///   (`projectiles::ender_pearl_impact_...`) and are not re-asserted; the 5%
///   endermite spawn (:123) is RNG and unasserted.
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_ender_pearl_on_cow_registers_zero_damage_with_the_thrown_tuple() {
    let stock = Stock::start("smolmc-flat").await;
    let (a, cow, mark) = cow_registration_setup(&stock, "PearlAuditStock", "ender_pearl").await;
    a.send(out::use_item(0, 1, 90.0, 15.0));
    stock.quiet().await;
    stock.step_bulk(10).await;
    stock.quiet().await;
    let ev = a.events_since(mark);
    let hits = super::edge_proj_support::damage_events(&ev, cow);
    assert_eq!(
        hits.len(),
        1,
        "ThrownEnderpearl.onHitEntity must register the hit on the struck \
         entity (ThrownEnderpearl.java:97-100):\n{}",
        fmt_events(&ev)
    );
    let thrown = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:thrown")
        .expect("minecraft:thrown in the synced registry");
    let pearl = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == vanilla::entity_type("ender_pearl") => {
                Some(id)
            }
            _ => None,
        })
        .expect("pearl spawned");
    let (_, src, cause, direct) = hits[0];
    assert_eq!(
        (src, cause, direct),
        (thrown, a.entity(), pearl),
        "ThrownEnderpearl.onHitEntity uses damageSources().thrown(pearl, \
         owner) (ThrownEnderpearl.java:99)\n{}",
        fmt_events(&ev)
    );
    let hp = super::edge_proj_support::latest_cow_health(&ev, cow);
    assert!(
        hp.is_none_or(|h| (h - 10.0).abs() < 1e-4),
        "the registered pearl hit deals 0.0 (ThrownEnderpearl.java:99): \
         health update {hp:?}"
    );
    assert!(
        removed_tick(&ev, pearl).is_some(),
        "the pearl discards after the hit (ThrownEnderpearl.onHit):\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}
