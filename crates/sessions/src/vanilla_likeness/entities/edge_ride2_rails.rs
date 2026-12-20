//! `edge_ride2` rails and free-fall: the ASCENDING_EAST slope slide (V16),
//! the submerged slope slowdown (V27), the powered-rail acceleration from a
//! redstone-conductor kick (V17, both directions) and the off-track fall
//! (V18). Status: AWAITING INDEPENDENT VALIDATION.
//!
//! Stock-first slice — premise REFRESHED 2026-12-20 (OP-14B R4 residual):
//! the old "SmolMC cannot summon any minecart" (ENT-edge_ride-01) claim is
//! STALE — `replication/mobs.rs:216` maps `"minecart"` and `/summon`
//! dispatches through `from_name` (`commands/handlers.rs:1482`) at base
//! e68d68d, so these setups EXECUTE on SmolMC; remaining reds are genuine
//! defect reports (U2 ruling — no mask, no weakened assertion). The stock
//! witnesses carry the contracts. The flat-rail 0.96 coast, the
//! rider push, the unpowered `haltTrack` stop (via the dismount trap) and the
//! activator-rail contracts are CITED from the existing `edge_ride` slice,
//! not re-pinned here. The operative physics is `OldMinecartBehavior`:
//! `AbstractMinecart.useExperimentalMovement` is
//! `FeatureFlags.MINECART_IMPROVEMENTS`, which is not in
//! `FeatureFlags.DEFAULT_FLAGS` (= `VANILLA_SET`), so a default dedicated
//! server runs the OLD behavior.
//!
//! All paths below are relative to `unz/net/minecraft/`.

use super::edge_ride_support::*;
use super::edge_ride2_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

/// The X0/Y0 anchor of the staircase used by the slope scenarios. Y0 = 72
/// keeps the whole slide window ABOVE the smolmc-flat terrain (grass top
/// y = 64, `reference_server.py`: grass 63, dirt 61-62, bedrock 60): the
/// wet+current cart covers ~6.5 blocks west in 40 ticks and descends the
/// same distance, ending at y ≈ 66.1 — two blocks clear of the grass. A
/// y = 64 anchor descends INTO the terrain, and the cart's bbox then clips
/// an unreplaced terrain cell one column south-west of the ramp — observed
/// stock twice: the dry cart at a y = 64 anchor stopped dead at x ≈ 28.49
/// (dirt cell (27, 62)), and the first wet+current draft at Y0 = 68 stopped
/// at x ≈ 24.49 (dirt cell (23, 62), tick 38). The staircase is a floating
/// diagonal on a stone support chain instead.
const X0: f64 = 30.0;
const Y0: f64 = 72.0;
/// The staircase extent: rails at `(X0 + k, Y0 + k, 0)` for `k` in
/// `KNEG..=KPOS` (the dry slide covers ~4 blocks west in 30 ticks, the wet
/// ~1.7 in 60; the margins below are generous).
const KNEG: i32 = -8;
const KPOS: i32 = 2;

/// Lays the ASCENDING_EAST staircase (`world/level/block/RailBlock` shapes
/// come from `data/minecraft`/`unz` blockstate names — `setblock` accepts
/// `rail[shape=ascending_east]`). With `water` every rail is WATERLOGGED
/// (`rail[shape=ascending_east,waterlogged=true]`) instead of carrying a
/// source block above: the V27 wet law needs `isInWater()` (the cart's fluid
/// box intersects the waterlogged water inside each rail cell — height
/// `amount/9 = 8/9 ≈ 0.888` above the cell floor vs the feet at 0.5625 into
/// the cell. Waterlogged water is STATIC for the world — it never spreads
/// (a cart-free probe saw ZERO water packets over 20 ticks, where an open
/// `water[level=0]` band leaked level-1 water within 5 ticks and falling
/// water down both z sides every 5 ticks thereafter) — but it is NOT
/// flow-free for ENTITY interaction: the water inside a ramp rail cell has a
/// WESTWARD `getFlow` (the next ramp rail south-west holds water one step
/// below its empty neighbour — `FlowingFluid.getFlow` 59-115), so the cart
/// riding the ramp receives the full `applyCurrentTo(WATER, this, 0.014)`
/// current impulse EVERY tick (`Entity.updateFluidInteraction`
/// 1785-1788). The V27 port models that impulse; the open-band spread, by
/// contrast, changed the flow direction as it evolved, which no fixed port
/// can track.
///
/// STABILITY (stock 26.3, observed): a diagonal staircase is fragile in two
/// independent ways, both fixed here.
/// 1. SUPPORT — `BaseRailBlock.neighborChanged` → `shouldBeRemoved`
///    (BaseRailBlock.java:78-117) drops a rail whose `pos.below()` (or, for
///    ASCENDING_*, `pos.east()`) lacks `canSupportRigidBlock` — observed as
///    `rail` item drops (item 947) and air holes. Every rail gets its own
///    stone `below` cell (the chain `(X0+k, Y0+k-1)`, k in KNEG..=KPOS);
///    each of those cells is ALSO the `east()` support of the rail one step
///    south-west (`(X0+k+1, Y0+k)` = `(X0+(k+1), Y0+(k+1)-1)`), so the chain
///    covers both checks for every rail except the top rail's east, which
///    gets one extra stone at `(X0+KPOS+1, Y0+KPOS)`. The stones are placed
///    terrain-INDEPENDENTLY (they may replace bedrock/dirt/grass cells) so
///    the fixture does not depend on the flat preset's layer layout.
/// 2. SHAPE — `BaseRailBlock.onPlace` → `updateState` → `updateDir` →
///    `RailState.place` (RailState.java:231-363) RECOMPUTES the shape from
///    the neighbour graph on every fresh placement (`getRail` also scans
///    pos.above()/pos.below(), so a diagonal staircase self-references, and
///    `connectTo` 154-218 re-derives a placed rail's shape from its x/z-only
///    connection list). Observed stock outcomes with one west-to-east pass:
///    each rail lands `rail[shape=east_west]` at placement and is repaired
///    to `ascending_east` by the NEXT rail's connectTo cascade (internal
///    `setBlockAndUpdate`) — the LAST rail stays corrupted because nothing
///    follows it. The fix is a TWELFTH SACRIFICIAL rail one step
///    north-east at `(X0+KPOS+1, Y0+KPOS+1)`: its own placement cascade
///    repairs the real top rail internally, and the sacrificial itself stays
///    corrupted — one step outside the cart's path (the cart never moves
///    east of the summon column). NO second pass may follow: a rail-to-rail
///    `/setblock` write on a WATERLOGGED rail RELEASES its water — observed
///    stock: the pass-2-repaired top rail leaked level-1 water beside it 5
///    ticks later and falling water down both z sides every 5 ticks (a
///    cart-free probe reproduced it), which would re-introduce the flow
///    currents this fixture exists to eliminate. An earlier draft's second
///    pass (rail→rail write, `onPlace` skips `updateState` for rail oldState,
///    BaseRailBlock.java:62-66, so the explicit shape sticks) was leak-free
///    for DRY rails only.
async fn staircase(b: &Backend, w: &Client, water: bool) {
    // Support chain: below each rail (doubles as the south-west rail's east
    // support) + the top rail's east support. The sacrificial rail needs no
    // support: a command placement never runs `shouldBeRemoved` (it fires on
    // `neighborChanged` only) and nothing changes its neighbours afterwards.
    for k in KNEG..=KPOS {
        setblock(b, w, [(X0 as i32) + k, (Y0 as i32) + k - 1, 0], "stone").await;
    }
    setblock(
        b,
        w,
        [(X0 as i32) + KPOS + 1, (Y0 as i32) + KPOS, 0],
        "stone",
    )
    .await;
    // ONE placement pass, west to east, then the sacrificial: every real
    // rail ends `ascending_east` (each repaired by its successor's cascade;
    // the top by the sacrificial's), the sacrificial stays `east_west` one
    // step outside the path.
    let spec = if water {
        "rail[shape=ascending_east,waterlogged=true]"
    } else {
        "rail[shape=ascending_east]"
    };
    for k in KNEG..=KPOS {
        setblock(b, w, [(X0 as i32) + k, (Y0 as i32) + k, 0], spec).await;
    }
    setblock(
        b,
        w,
        [(X0 as i32) + KPOS + 1, (Y0 as i32) + KPOS + 1, 0],
        spec,
    )
    .await;
    // Let the block updates flush before the cart exists.
    b.tick(2).await;
}

/// VANILLA: `world/entity/vehicle/minecart/OldMinecartBehavior.java`
///   `moveAlongTrack` lines 125-150: every tick on an `ASCENDING_EAST` rail
///   the motion gains `-slideSpeed` on x with `slideSpeed = 0.0078125D`, so a
///   cart at rest slides WEST (downhill); the renormalisation (lines 166-169)
///   and the rail-line projection are the identity for a pure-x motion, the
///   move clamps `xx·v` (xx = 1.0 riderless) to ±0.4 (`getMaxSpeed` land),
///   `applyNaturalSlowdown` scales by 0.96, and the y-snap plus speed
///   coupling (lines 236-250, `speed = (oldY - newY)·0.05`) rides the 45°
///   rail-surface law `y = Y0 + 0.0625 + (x - X0)` (each staircase column's
///   `getPos` resolves through the rail-below shift to the same line).
/// PATH: an ASCENDING_EAST staircase at (30+k, 72+k) on a stone support
///   chain (the fixture doc), a minecart summoned at rest at the rail surface
///   (30.5, 72.5625, 0.5), observed 30 ticks.
/// EXPECT: the cart slides west (downhill) on the ported slide path — x and
///   y reports on the ported surfaces, motions on the ported velocity path
///   (v₁ = -0.007890625, growing toward the 0.4 move clamp), y always the
///   rail surface; the cart stays tracked and on the line.
/// WHY: 0.0078125 = 2⁻⁷ is the exact source `slideSpeed`; the slide is the
///   discriminator against a flat rail (a stationary cart there never moves —
///   the cited `edge_ride` coast test) and against a wrong slide sign (the
///   cart would climb east). The staircase sits ABOVE the smolmc-flat terrain
///   (Y0 = 72): a lower anchor descends into the grass/dirt layer and the
///   cart's bbox clips an unreplaced terrain cell mid-slide (observed stock:
///   a dead stop at x ≈ 28.49 against the dirt cell (27, 62) at Y0 = 64). Wire error ≤
///   1/8192 (position), scale/32766 (motion).
/// DETECTS: a missing slide term (the cart stays at rest), a wrong slide
///   sign/direction, a wrong slideSpeed magnitude, missing motion syncs, and
///   a cart that leaves the rail surface.
/// LIMITS: dry rails only (the waterlogged variant is the V27 row); the
///   cascade at the staircase's west end is out of the window; curved rails
///   are not covered (the cited `edge_ride` scope note).
async fn ascending_rail_cart_slides_downhill(b: &Backend) {
    // The observer stands 4 blocks south of the drop column: a player inside
    // the cart's start bbox would be a pushable collider (`LivingEntity.
    // isPushable` 3593-3608 + `AbstractMinecart.canCollideWith` →
    // `AbstractBoat.canVehicleCollide` 119-122) for the first slide steps.
    let w = observer(b, "Slideman", [X0 + 0.5, 64.0, 4.5]).await;
    staircase(b, &w, false).await;
    let cart = summon(b, &w, "minecart", [X0 + 0.5, Y0 + 0.5625, 0.5], "{}").await;
    b.tick(30).await;
    let ev = w.events_since(0);
    let (xs, ys, vs) = slope_slide(X0 + 0.5, Y0 + 0.5625, 0.0, 30, false, 0.0);
    let reports = track(&ev, cart);
    let matched = assert_axis_on_path("slope slide x", &reports, &xs, 0, &ev);
    assert!(
        matched.len() >= 6,
        "at least six slide reports expected, got {}: {:?}\n{}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>(),
        fmt_events(&ev)
    );
    let matched_y = assert_axis_on_path("slope slide y", &reports, &ys, 1, &ev);
    assert!(
        matched_y.len() >= 6,
        "the y reports must ride the rail surface law: {:?}",
        matched_y
    );
    let motions: Vec<[f64; 3]> = vs.iter().map(|&v| [v, 0.0, 0.0]).collect();
    let matched_m = assert_motion_on_path("slope slide motion", &ev, cart, &motions);
    assert!(
        matched_m.len() >= 6,
        "at least six motion reports expected, got {:?}",
        matched_m
    );
    // Positive trigger: the cart actually slid west (downhill) a real way.
    let last = reports.last().unwrap();
    assert!(
        last.pos[0] < X0 + 0.5 - 3.0,
        "the cart must slide WEST (downhill) on an ASCENDING_EAST rail, saw x = {}",
        last.pos[0]
    );
    assert!(
        removed_at(&ev, cart).is_none(),
        "the sliding cart is never removed"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.moveAlongTrack` lines 127-129:
///   `if (this.minecart.isInWater()) slideSpeed *= 0.2D` — a submerged cart
///   on a slope gets only 0.0015625 of slide acceleration; `getMaxSpeed`
///   (lines 443-445) drops to 0.2 in water; and
///   `AbstractMinecart.applyNaturalSlowdown` (lines 469-478) adds the water
///   factor `0.949999988079071` (`WATER_SLOWDOWN_FACTOR = 0.95F` widened) on
///   top of the 0.96 rail slowdown. `Entity.isInWater()` is
///   `wasTouchingWater`, set by `Entity.updateFluidInteraction` — which
///   `AbstractMinecart.tick` runs AFTER `behavior.tick`, so the FIRST tick in
///   water still uses the dry values (the port models the one-tick lag).
/// PLUS THE WATER CURRENT (observed stock, source-derived): the waterlogged
///   water inside a ramp rail cell has a WESTWARD `getFlow` —
///   `FlowingFluid.getFlow` (59-115): the west neighbour of the cart's rail
///   cell is empty and the block below it (the next ramp rail south-west)
///   holds water at height 8/9, so `distance = 8/9 - (8/9 - 0.8888889) =
///   0.8888889` on stepX -1 → flow `(-1, 0, 0)` after the line-114
///   normalise — and the cart's fluid box (bbox deflated 0.001,
///   `Entity.getFluidInteractionBox` 4518-4528) intersects that cell, so
///   `CurrentAccumulator.applyTo` (254-275) adds `normalize(flow)·0.014 =
///   (-0.014, 0, 0)` EVERY tick (`Entity.updateFluidInteraction`
///   1785-1788; the min-0.003 boost is inert: `|old.x| ≥ 0.003`). The
///   current lands AFTER the behavior's coupling (updateFluidInteraction
///   runs after behavior.tick) and the next tick's behavior reads the motion
///   WITH it. Counter-intuitive stock truth: the downhill current (0.014/tick)
///   is ~1.8× the dry slide term (0.0078125/tick), so the WATERLOGGED cart
///   ends up FASTER in absolute terms than the dry one — the wet rail law
///   (×0.2 slide, 0.2 clamp, 0.9499 slowdown) is still pinned exactly (it is
///   inside the composite path), but the old "far short of the dry distance"
///   bound is FALSE and was replaced (an earlier draft asserted it and the
///   stock cart overtook the dry cart's distance).
/// PATH: the same ASCENDING_EAST staircase with every rail WATERLOGGED (the
///   fixture doc explains why an open source band above the ramp is unusable:
///   its spread changes the flow direction tick by tick), a minecart at rest
///   at (30.5, 72.5625, 0.5), observed 40 ticks — the composite path covers
///   ~6.5 blocks west, ending ~2 blocks clear of the bottom rail (22, 64);
///   the window must stop there because the bottom rail's west gradient is
///   zero (no rail south-west), which would switch the current off.
/// EXPECT: the cart slides west on the ported WET+CURRENT path — x/y reports
///   on the ported surfaces, motions on the composite velocity path (tick 1
///   dry behavior + current, ticks 2+ wet behavior + current) — and it slides
///   ≥ 5 blocks west inside the window (the positive trigger: the current
///   dominates).
/// WHY: 0.2× slideSpeed, the 0.2 water max speed, the 0.949999988079071
///   factor and the 0.014 current are exact source values; the composite path
///   discriminates every one of them (a dry-law, wrong-clamp, missing-
///   slowdown or missing-current implementation diverges from it). Observed
///   stock chain matched exactly: motions -0.0219/-0.0366/-0.0507/... and
///   deltas -32/-96/-156/-214/... (1/4096).
/// DETECTS: a submerged cart on the DRY rail law, a missing ×0.2 slide term,
///   the dry 0.4 move clamp in water, a missing water slowdown, a missing
///   current impulse, a wrong current direction (east would push the cart
///   uphill), and a missing one-tick `wasTouchingWater` lag.
/// LIMITS: the current direction is west by construction (the ramp's
///   south-west water gradient); the zero-flow bottom-rail edge and the
///   run-off past the staircase are outside the window; the splash
///   particles/sounds are not asserted; the cart's fluid box touching TWO
///   water cells mid-slide keeps the same impulse (the accumulator
///   normalises), which the port's constant models.
async fn submerged_ascending_rail_cart_slides_on_the_wet_plus_current_path(b: &Backend) {
    // Same 4-block-south observer placement as the dry slide (a player in the
    // cart's start bbox is a pushable collider for the first slide steps).
    let w = observer(b, "Diver", [X0 + 0.5, 64.0, 4.5]).await;
    staircase(b, &w, true).await;
    let cart = summon(b, &w, "minecart", [X0 + 0.5, Y0 + 0.5625, 0.5], "{}").await;
    b.tick(40).await;
    let ev = w.events_since(0);
    let (xs, ys, vs) = slope_slide(X0 + 0.5, Y0 + 0.5625, 0.0, 40, true, -0.014);
    let reports = track(&ev, cart);
    let matched = assert_axis_on_path("wet slide x", &reports, &xs, 0, &ev);
    assert!(
        matched.len() >= 8,
        "at least eight wet-slide reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>()
    );
    let matched_y = assert_axis_on_path("wet slide y", &reports, &ys, 1, &ev);
    assert!(
        matched_y.len() >= 8,
        "the y reports must ride the rail surface law: {:?}",
        matched_y
    );
    let motions: Vec<[f64; 3]> = vs.iter().map(|&v| [v, 0.0, 0.0]).collect();
    let matched_m = assert_motion_on_path("wet slide motion", &ev, cart, &motions);
    assert!(
        matched_m.len() >= 8,
        "at least eight motion reports expected, got {:?}",
        matched_m
    );
    // Positive trigger: the cart slid west by at least 5 blocks inside the
    // window (the downhill current dominates the slide term — the old "far
    // short of the dry distance" bound is false on stock and was replaced).
    let last = reports.last().unwrap();
    assert!(
        last.pos[0] < X0 + 0.5 - 5.0,
        "the submerged cart must slide ≥ 5 blocks west on the wet+current \
          path, saw x = {}",
        last.pos[0]
    );
    assert!(
        last.pos[0] > X0 - 8.0,
        "the wet+current cart stays on the waterlogged staircase (the bottom \
          rail is at X0 - 8), saw x = {}",
        last.pos[0]
    );
    assert!(
        removed_at(&ev, cart).is_none(),
        "the sliding cart is never removed"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.moveAlongTrack` lines 261-293 (powerTrack):
///   while the cart's rail is a POWERED `powered_rail`, a cart whose horizontal
///   speed is > 0.01 gains `unit·0.06` per tick (the `0.06D` boost); from
///   standstill the EAST_WEST branch kicks `dx = +0.02` when
///   `isRedstoneConductor(pos.west())` or `dx = -0.02` when
///   `isRedstoneConductor(pos.east())`. The kick lands AFTER the move and
///   `applyNaturalSlowdown`, so the recurrence is
///   `v_{k+1} = 0.96·v_k + 0.06` (v₁ = ±0.02, first tick motionless) and the
///   position step clamps at 0.4 (`getMaxSpeed` land).
///   CONDUCTOR vs POWER SOURCE (stock 26.3 source truth): the kick asks
///   `isRedstoneConductor`, whose default is the `isCollisionShapeFullBlock`
///   test (`BlockBehaviour.Properties` line 462) — a redstone block is
///   EXPLICITLY not a conductor (`.isRedstoneConductor(Blocks::never)`,
///   `Blocks.java` line 1022), so it powers the line
///   (`PoweredBlock.ownSignal = 15` → `hasNeighborSignal` →
///   `PoweredRailBlock.updateState`) but can never kick; an earlier draft of
///   this scenario used a redstone block conductor and the cart stood still
///   on a fully powered line (observed). The conductor is therefore a STONE
///   block beside the cart's rail, and the power comes from a redstone torch
///   one block south of the cart's rail — its placement fires the rail's
///   `neighborChanged` → POWERED, and each further rail powers itself from
///   the freshly powered neighbour (a 1-2 hop chain — `findPoweredRailSignal`'s
///   depth-8 limit never binds; the nine-rail runway keeps the 20-tick run
///   (≈6.1 blocks) inside the powered line).
/// PATH: a nine-rail powered east-west line, a STONE conductor one block
///   OUTSIDE the line (west for the east row, east for the west row) and a
///   redstone torch south of the cart's rail; a minecart at rest at
///   (30.5, 64.0625, 0.5), observed 20 ticks.
/// EXPECT: the cart accelerates away from the conductor on the ported path —
///   x reports on `powered_run`, motions on the kick-then-boost path (first
///   motion ±0.02, then 0.96·v + 0.06), y pinned to the rail surface 64.0625,
///   and the cart travels ≥ 5 blocks away from the conductor side.
/// WHY: 0.06/0.02/0.96/0.4 are exact source values; the kick direction is
///   the conductor side (`pos.west()` → +x, `pos.east()` → -x); the
///   conductor/kick split (stone kicks, torch powers, redstone block does
///   NEITHER as a conductor) is pinned by the two rows exercising both
///   branches of the direction matrix. Wire error ≤ 1/8192 / scale/32766.
/// DETECTS: a missing or wrong-signed kick, a missing 0.06 boost, the
///   unpowered `haltTrack` stop on a powered rail, the 0.96-only coast, a
///   redstone-block conductor that powers but never kicks, and a cart that
///   never leaves the conductor side.
/// LIMITS: the stationary-kick branch only fires on the first tick (the cart
///   is past the conductor's rail afterwards); redstone-clock re-activation
///   cadence is out of scope; the unpowered halt is cited from `edge_ride`.
async fn powered_rail_accelerates_a_stationary_cart(b: &Backend, west: bool) {
    // Observer placed mid-line so the whole run stays inside the minecart
    // tracking range (8).
    let obs_x = if west { 26.5 } else { 34.5 };
    let w = observer(b, "Motorman", [obs_x, 64.0, 4.5]).await;
    // KICK GEOMETRY (stock 26.3 source truth): the standstill kick asks
    // `isRedstoneConductor(pos.west()/east())` (OldMinecartBehavior
    // powerTrack 273-279) and `isRedstoneConductor` is the default
    // `isCollisionShapeFullBlock` test (BlockBehaviour.Properties:462) —
    // a REDSTONE BLOCK IS EXPLICITLY *NOT* A CONDUCTOR
    // (`.isRedstoneConductor(Blocks::never)`, Blocks.java:1022), so it can
    // POWER the line (PoweredBlock.ownSignal = 15 → hasNeighborSignal) but
    // can NEVER kick. The conductor beside the cart's rail must therefore be
    // a full-collision block (stone), and the power comes from a redstone
    // torch one block south of the cart's rail: the torch placement fires
    // the rail's `neighborChanged` → `PoweredRailBlock.updateState` →
    // POWERED, and every further rail powers itself from the freshly powered
    // neighbour (1-2 hop chain — the depth-8 limit never binds).
    let rail_xs: Vec<i32> = if west {
        (22..=30).rev().collect()
    } else {
        (30..=38).collect()
    };
    for x in rail_xs {
        setblock(b, &w, [x, 64, 0], "powered_rail[shape=east_west]").await;
    }
    // The stone conductor beside the cart's rail (west for the east row,
    // east for the west row) — the kick direction is the conductor side.
    let cond_x = if west { 31 } else { 29 };
    setblock(b, &w, [cond_x, 64, 0], "stone").await;
    // The power source: a lit torch south of the cart's rail powers it and
    // cascades the whole line.
    setblock(b, &w, [30, 64, -1], "redstone_torch").await;
    b.tick(2).await;
    let cart = summon(b, &w, "minecart", [30.5, 64.0625, 0.5], "{}").await;
    b.tick(20).await;
    let ev = w.events_since(0);
    let kick = if west { -0.02 } else { 0.02 };
    let (xs, vs) = powered_run(30.5, kick, 20);
    let reports = track(&ev, cart);
    let matched = assert_axis_on_path("powered run x", &reports, &xs, 0, &ev);
    assert!(
        matched.len() >= 5,
        "at least five powered-run reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>()
    );
    let motions: Vec<[f64; 3]> = vs.iter().map(|&v| [v, 0.0, 0.0]).collect();
    let matched_m = assert_motion_on_path("powered run motion", &ev, cart, &motions);
    assert!(
        matched_m.len() >= 5,
        "at least five motion reports expected, got {:?}",
        matched_m
    );
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[1] - 64.0625).abs() <= POS_TOL,
            "the cart stays on the rail surface: {r:?}"
        );
    }
    // Positive trigger: the cart accelerated away from the conductor side.
    let last = reports.last().unwrap();
    if west {
        assert!(
            last.pos[0] < 30.5 - 5.0,
            "the east-side conductor must kick the cart WEST, saw x = {}",
            last.pos[0]
        );
    } else {
        assert!(
            last.pos[0] > 30.5 + 5.0,
            "the west-side conductor must kick the cart EAST, saw x = {}",
            last.pos[0]
        );
    }
    assert!(
        removed_at(&ev, cart).is_none(),
        "the accelerating cart is never removed"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.tick` lines 58-71: `applyGravity` runs every
///   tick, and when the block under the cart is not a rail
///   (`BaseRailBlock.isRail`), `AbstractMinecart.comeOffTrack` (lines
///   360-374) takes over: the motion is clamped to ±maxSpeed, halved while
///   `onGround`, applied through `Entity.move`, and scaled by the air drag
///   0.95 (`getAirDrag`) while `!onGround`. The gravity is
///   `AbstractMinecart.getDefaultGravity` = 0.04 (`Entity.applyGravity` adds
///   `-gravity` to the vertical motion). Landing on grass: the move clips y
///   and `Entity.restituteMovementAfterCollisions` zeroes the vertical motion
///   (zero bounciness), so the cart rests pinned at the ground with no further
///   vertical motion.
/// PATH: a minecart summoned mid-air at (20.5, 70.0, 0.5) with no rails
///   anywhere below, observed 30 ticks.
/// EXPECT: the fall follows `y_k = 70 - 0.8k + 15.2·(1-0.95^k)` (the ported
///   recurrence: `w = v-0.04`, `y += w`, `v = w·0.95` in the air), the first
///   motion report is -0.038, the landing on the y 64.0 ground is ported tick
///   20 with the motion zeroed, x/z stay at the summon values, and the cart
///   rests at y 64.0 tracked and unharmed.
/// WHY: 0.04/0.95 are exact source values; the closed form follows from the
///   geometric recurrence; the landing tick is exact double arithmetic. Wire
///   error ≤ 1/8192 (position), scale/32766 (motion).
/// DETECTS: living-style 0.08 gravity or 0.98 drag, a missing air drag, a
///   cart that keeps falling through the ground, phantom horizontal motion,
///   and fall damage/breakage (the cart survives).
/// LIMITS: the drop column is clear air; the exact landing STEP window allows
///   the updateInterval sync phase (the ported TICK is asserted through the
///   path match plus the y-64 onset window).
async fn off_track_minecart_falls_and_lands(b: &Backend) {
    let w = observer(b, "Rigger", [20.5, 64.0, 6.5]).await;
    let cart = summon(b, &w, "minecart", [20.5, 70.0, 0.5], "{}").await;
    b.tick(30).await;
    let ev = w.events_since(0);
    let (ys, vys, landing) = off_track_fall(70.0, 64.0, 30);
    assert_eq!(landing, Some(20), "test design: the ported landing tick");
    let reports = track(&ev, cart);
    let matched = assert_axis_on_path("off-track fall y", &reports, &ys, 1, &ev);
    assert!(
        matched.len() >= 6,
        "at least six fall reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[1]))
            .collect::<Vec<_>>()
    );
    let motions: Vec<[f64; 3]> = vys.iter().map(|&v| [0.0, v, 0.0]).collect();
    let matched_m = assert_motion_on_path("off-track fall motion", &ev, cart, &motions);
    assert!(
        matched_m.len() >= 6,
        "at least six motion reports expected, got {:?}",
        matched_m
    );
    // x/z stay at the summon values (no phantom horizontal motion).
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[0] - 20.5).abs() <= POS_TOL && (r.pos[2] - 0.5).abs() <= POS_TOL,
            "the falling cart has no horizontal motion: {r:?}"
        );
    }
    // Landing onset: the first ground-level report lands within the sync
    // window around the ported tick 20 (updateInterval phase + flush). The
    // harness stamps events with ABSOLUTE game time, so the window anchors
    // to the cart's Add report tick (the fall's tick 0), not to 0.
    let landed = reports
        .iter()
        .filter(|r| r.via != Via::Add)
        .find(|r| (r.pos[1] - 64.0).abs() <= POS_TOL);
    let landed = landed.unwrap_or_else(|| {
        panic!(
            "the cart never reports the y 64.0 ground:\n{}",
            fmt_events(&ev)
        )
    });
    let add_tick = reports
        .iter()
        .find(|r| r.via == Via::Add)
        .map(|r| r.tick)
        .expect("the cart's Add report anchors the fall window");
    assert!(
        (add_tick + 19..=add_tick + 24).contains(&landed.tick),
        "the landing report must sit in the ported tick-20 sync window \
         (Add at {add_tick}), got tick {}",
        landed.tick
    );
    // Rest: every later report stays pinned at the ground.
    for r in reports
        .iter()
        .filter(|r| r.via != Via::Add)
        .filter(|r| r.seq >= landed.seq)
    {
        assert!(
            (r.pos[1] - 64.0).abs() <= POS_TOL,
            "the resting cart stays pinned at the ground: {r:?}"
        );
    }
    assert!(
        removed_at(&ev, cart).is_none(),
        "the minecart survives the fall (no fall damage path)"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

dual! {
    minecart_on_an_ascending_east_rail_slides_downhill_on_the_slide_speed_path / stock_minecart_on_an_ascending_east_rail_slides_downhill_on_the_slide_speed_path => ascending_rail_cart_slides_downhill();
    submerged_minecart_on_an_ascending_rail_slides_on_the_wet_rail_path_plus_the_water_current / stock_submerged_minecart_on_an_ascending_rail_slides_on_the_wet_rail_path_plus_the_water_current => submerged_ascending_rail_cart_slides_on_the_wet_plus_current_path();
    powered_rail_kicks_a_stationary_cart_east_from_a_west_conductor / stock_powered_rail_kicks_a_stationary_cart_east_from_a_west_conductor => powered_rail_accelerates_a_stationary_cart(false);
    powered_rail_kicks_a_stationary_cart_west_from_an_east_conductor / stock_powered_rail_kicks_a_stationary_cart_west_from_an_east_conductor => powered_rail_accelerates_a_stationary_cart(true);
    off_track_minecart_falls_on_the_0_04_gravity_0_95_drag_path_and_lands_at_64 / stock_off_track_minecart_falls_on_the_0_04_gravity_0_95_drag_path_and_lands_at_64 => off_track_minecart_falls_and_lands();
}
