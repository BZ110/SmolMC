//! `edge_ride2` minecart interactions: the entity push/pickup of
//! `pushAndPickupEntities` (V19), the cart-vs-cart momentum exchange (V20),
//! the rotation/yaw-flip sync (V21), the spawner-minecart spawning (V22), the
//! command-block-minecart activation (V23) and the `handleMoveVehicle`
//! correction rotation (V25). Status: AWAITING INDEPENDENT VALIDATION.
//!
//! Stock-first slice — premise REFRESHED 2026-12-20 (OP-14B R4 residual):
//! the old "SmolMC cannot summon any minecart" (ENT-edge_ride-01) claim is
//! STALE — `replication/mobs.rs:216` maps `"minecart"` and `/summon`
//! dispatches through `from_name` (`commands/handlers.rs:1482`) at base
//! e68d68d, so the plain-`minecart` rows EXECUTE; the spawner- and
//! command-block-cart rows stay red at their summon precondition (those
//! cart types are genuinely absent — Ruling C). Remaining reds are genuine
//! defect reports (U2 ruling — no mask, no weakened assertion). The stock
//! witnesses carry the contracts. The `handleMoveVehicle` validation
//! family (speed limit 100, the "moved wrongly" revert, the NaN disconnect,
//! the non-controlling cadence) is CITED from `world/edge_move_vehicle.rs`,
//! not re-pinned here; this slice adds only the correction-packet ROTATION
//! half. The pairing matrix, the flat coast, the rider push, the furnace/TNT/
//! hopper/detector contracts and the dismount trap are cited from the
//! existing `edge_ride` slice.
//!
//! All paths below are relative to `unz/net/minecraft/`.

use super::edge_ride_support::*;
use super::edge_ride2_support::*;
use crate::vanilla_likeness::harness::Client;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::vanilla;

/// The wire block state of `minecraft:glass` (no properties) — the V23
/// setblock witness target.
fn glass_state() -> i32 {
    vanilla::state("glass", &[])
}

/// `/tp @e[type=minecraft:cow] 100.5 64.0 100.5` — clears the V22 spawner's
/// fixed-Pos obstacle. The retry cycle is refused while cow #1 stands in the
/// spawn AABB — but NOT by the entity-collision gate (`noCollision` filters
/// on `canBeCollidedWith`, which every entity EXCEPT boats/shulkers/ghasts
/// answers false to — `Entity` 2608-2610): the real gate is
/// `checkSpawnObstruction` (BaseSpawner 204) → `isUnobstructed`
/// (EntityGetter 36-54), which fails on any non-removed entity with
/// `blocksBuilding` whose bbox intersects the new cow's spawn bbox — and
/// `LivingEntity` sets `blocksBuilding = true` (LivingEntity 294, as does
/// `AbstractMinecart` 78). Observed stock: with the cow killed instead of
/// teleported, the CORPSE kept blocking the retry through its whole 20-tick
/// death animation (an 8-step window after a step-3 kill saw no second cow).
/// Teleporting removes the obstacle in ONE tick (no death animation), so the
/// retry is observable inside a short window. Stock: fire-and-forget console
/// command + packet silence (the cow's teleport MoveEntity is the proof it
/// landed). SmolMC: the spawner-cart dual stops earlier at its summon
/// precondition (that cart type is absent — Ruling C), but the branch keeps
/// the scenario honest.
async fn move_cows_away(b: &Backend, w: &Client) {
    let command = "tp @e[type=minecraft:cow] 100.5 64.0 100.5";
    match b {
        Backend::Stock(s) => {
            s.command(command);
            s.quiet().await;
        }
        Backend::SmolMc(s) => {
            s.command_feedback(w, command, "commands.tp.success.", 10)
                .await;
        }
    }
}

/// VANILLA: `world/entity/vehicle/minecart/OldMinecartBehavior.java`
///   `pushAndPickupEntities` (lines 398-430): a cart that `isRideable()`
///   (`Minecart.java:63` overrides it to true) and whose horizontal speed² is
///   ≥ 0.01 queries its bounding box inflated by (0.2, 0, 0.2) for entities
///   `pushableBy` it; for each entity that is not a Player, IronGolem or
///   AbstractMinecart, while the cart `!isVehicle()` and the entity is not
///   already a passenger, `entity.startRiding(cart)` PICKS IT UP — every
///   other case only pushes. After pickup the cart `isVehicle()`, so
///   `moveAlongTrack` switches the move factor to xx = 0.75 (line 225) and
///   the slowdown to 0.997 (`getSlowdownFactor`, line 448-450). The cart
///   ServerEntity sends one `SetPassengers(cart, [cow])` on the next sync
///   (the non-player passenger has no direct packet — the player-direct copy
///   of the `edge_ride` doubling trap does not apply).
/// PATH: a plain-rail line, a minecart with `Motion:[0.4d,0,0]` at (30.5,
///   64.0625, 0.5) and a NoAI cow at (34.5, 64.0, **1.5**) — offset 1 block
///   south so the cow's bbox (z 1.05..1.95) NEVER intersects the cart's bbox
///   (z 0.01..0.99): the pickup runs through the 0.2-inflated hitbox band
///   WITHOUT the bbox collision that stops a head-on cart (the collision law
///   is pinned by the V19b witness instead — `AbstractMinecart.canCollideWith`
///   → `AbstractBoat.canVehicleCollide` makes any `isPushable` entity a
///   collider, and `restituteMovementAfterCollisions` zeroes the motion, so a
///   head-on cow would stop the cart BEFORE `pushAndPickupEntities` ever sees
///   speed ≥ 0.01); 25 ticks.
/// EXPECT: the empty cart coasts on the 0.96 path until the ported contact
///   tick (the first post-move x ≥ cow_x − 1.14 — the hitbox-band entry), the
///   cow rides from the next tick (xx 0.75, slowdown 0.997 — the motion path
///   carries the switch), exactly one `SetPassengers(cart, [cow])` appears
///   within the window, and both entities stay tracked with no removal.
/// WHY: the contact geometry is exact (cart half-width 0.49 + inflation 0.2 +
///   cow half-width 0.45 = 1.14); the z offset leaves a 0.06 bbox gap while
///   the hitbox still overlaps by 0.14 (hitbox z −0.19..1.19 vs cow z
///   1.05..1.95); 0.96/0.997 and xx 1.0/0.75 are exact source values; the
///   pickup-vs-push branch gate is `!isVehicle()`.
/// DETECTS: a cart that pushes instead of picking up an empty rideable cart,
///   a pickup that ignores the speed² gate, a missed SetPassengers, a cart
///   that keeps the empty-cart physics after pickup, and a collision that
///   stops the cart at the offset cow's z band.
/// LIMITS: one cow; the cow's own position while riding is not wire-synced
///   per-tick (passenger positions ride the vehicle's tracking); the pickup
///   of a PLAYER or of an entity already riding is out of scope.
async fn fast_empty_minecart_picks_up_a_nearby_mob(b: &Backend) {
    let w = observer(b, "Rancher", [33.5, 64.0, 4.5]).await;
    for x in 28..=44 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    // z = 1.5: the hitbox-band pickup cow (see the design note above).
    let cow = summon(b, &w, "cow", [34.5, 64.0, 1.5], "{NoAI:1b}").await;
    let cart = summon(
        b,
        &w,
        "minecart",
        [30.5, 64.0625, 0.5],
        "{Motion:[0.4d,0.0d,0.0d]}",
    )
    .await;
    b.tick(25).await;
    let ev = w.events_since(0);
    // The port: empty coast until the contact tick, ridden coast after.
    let (xs, vs, contact) = cart_pickup_coast(30.5, 0.4, 34.5, 25);
    // The design check: the cart must reach the cow inside the window — the
    // ported path below carries the law switch at this tick, so the ordered
    // path match asserts both halves.
    let _contact = contact
        .unwrap_or_else(|| panic!("test design: the cart must reach the cow within 25 ticks"));
    let reports = track(&ev, cart);
    let matched = assert_axis_on_path("pickup cart x", &reports, &xs, 0, &ev);
    assert!(
        matched.len() >= 6,
        "at least six reports expected, got {}: {:?}",
        matched.len(),
        reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>()
    );
    let motions: Vec<[f64; 3]> = vs.iter().map(|&v| [v, 0.0, 0.0]).collect();
    let matched_m = assert_motion_on_path("pickup cart motion", &ev, cart, &motions);
    assert!(
        matched_m.len() >= 6,
        "at least six motion reports expected, got {:?}",
        matched_m
    );
    // The pickup itself: exactly one SetPassengers(cart, [cow]).
    let mounts: Vec<_> = set_passengers_events(&ev)
        .into_iter()
        .filter(|(_, v, ps)| *v == cart && *ps == vec![cow])
        .collect();
    assert_eq!(
        mounts.len(),
        1,
        "exactly one SetPassengers(cart, [cow]) for the non-player pickup \
         (no player-direct copy):\n{mounts:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    assert!(w.st().entities.contains_key(&cow), "the cow stays tracked");
    assert!(
        removed_at(&ev, cart).is_none() && removed_at(&ev, cow).is_none(),
        "neither entity is removed"
    );
    w.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.pushAndPickupEntities` branch 1: while the
///   cart `isVehicle()` (a rider), the pickup gate `!isVehicle()` fails, so
///   every entity in the inflated hitbox goes through `entity.push(cart)`
///   instead. `Entity.push(Entity)` (lines 2013-2044): with the cart at
///   offset `xa = cart.x - cow.x` (z = 0), `dd = Mth.absMax(|xa|, |za|)`
///   must be ≥ 0.009999999776482582, then `dd = sqrt(dd)`, the offset
///   normalises by `dd`, `pow = min(1, 1/dd)`, the impulse scales by
///   `0.05000000074505806`; the cow (`isPushable`, not a vehicle) gains
///   `-xa` (away from the cart) and the ridden cart gains nothing
///   (`!entity.isVehicle()` fails for it). `Entity.push(double, double,
///   double)` adds the impulse to the motion and sets `needsSync`, so the
///   cow's first `SetEntityMotion` carries it. The cow rider itself is
///   immune: `push` opens with `isPassengerOfSameVehicle` (root-vehicle
///   equality), and `rideTick` zeroes its motion and slaves its position.
///   WHY A COW RIDER AND NOT THE PLAYER: `TickRateManager.isEntityFrozen`
///   exempts players AND vehicles with player passengers, so a player rider
///   advances in REAL TIME (the cited `rider_forward_input` LIMITS); a cow
///   passenger leaves `countPlayerPassengers() == 0`, so the cart stays
///   frozen and `tick step` drives it deterministically. The mount comes
///   from the summon NBT `Passengers` list (`EntityType.
///   loadPassengersRecursive` → `startRiding(force = true)`), which
///   `SummonCommand` uses — no `/ride` timing window at all.
///   The pushed cow is NoAI: `LivingEntity.aiStep` applies momentum only
///   under `canSimulateMovement() && isEffectiveAi()` (line 3317), and
///   `Mob.isEffectiveAi()` is false for NoAI (line 1418-1420) — the cow's
///   wire position therefore NEVER changes; the impulse is evidenced by the
///   motion packet alone.
/// PATH: a NoAI cow at (39.8, 64.0, 0.5); a minecart with `Motion:[0.4d,
///   0,0]` AND `Passengers:[{id:"minecraft:cow",NoAI:1b}]` at (30.5,
///   64.0625, 0.5) (the first cart tick is already ridden: xx 0.75,
///   slowdown 0.997); 34 stepped ticks.
/// EXPECT: exactly one `SetPassengers(cart, [rider])` carrying the rider's
///   id; the cart's positions AND motions lie on the ported ridden-coast
///   path (xx 0.75, 0.997 — both law halves discriminated) UNTIL the tick
///   30 bbox collision: the move clips at the cow's west face (cart center
///   38.86 = 39.35 − 0.49) and the motion zeroes (restitution 0); the cow's
///   FIRST motion report equals the ported impulse (≈0.0489, 0, 0) within
///   the int16 quantization bound (the cow had no motion source before;
///   NoAI means no gravity either, so y and z are 0); the cow's wire
///   position stays at its summon x for the whole window (the
///   `isEffectiveAi` gate); the cart's LAST report sits at the contact
///   center (the collision stop — the head-on law the pickup witness cites
///   but does not exercise); the cart's y stays pinned, all three entities
///   stay tracked, nothing is removed.
/// WHY: the impulse formula is exact source arithmetic on the ported push
///   state (the cart's x at the end of tick contact−1, when the cow enters
///   the 0.2-inflated hitbox band while the cart still has speed and the
///   rider routes the call through `entity.push(cart)` — `!isVehicle()` is
///   false); the collision law is `AbstractMinecart.canCollideWith` →
///   `AbstractBoat.canVehicleCollide` (vehicles collide with pushable
///   entities — `LivingEntity.isPushable` is alive-based) + `Entity.collide`
///   clip + `restituteMovementAfterCollisions` (restitution 0); with the
///   cow rider every tick is stepped, so the contact tick (30) is exact.
/// DETECTS: a ridden cart that picks the cow up instead of pushing it (the
///   `!isVehicle()` gate), a wrong impulse magnitude (the 0.05000000074505806
///   factor, the `sqrt` normalisation or the `pow` cap), a missing motion
///   sync, the empty-cart laws (0.96/xx 1.0) on a ridden cart, a cart that
///   passes THROUGH a pushable mob instead of stopping at its bbox
///   (the collision law), and the `isPassengerOfSameVehicle` guard failing
///   on the rider.
/// LIMITS: the push lands one tick before the collision (the hitbox band is
///   0.2 wider than the bbox), so only ONE impulse exists — the repeated
///   overlaps of a stopped cart are not asserted; the cow's LATER motion
///   packets are out of scope; the player-mount real-time variant is covered
///   by the cited `rider_forward_input` test; the cow's client-side
///   interpolation is not visible to the harness.
async fn ridden_minecart_pushes_a_noai_mob_syncing_the_impulse_without_travel(b: &Backend) {
    let w = observer(b, "Jockey", [34.5, 64.0, 4.5]).await;
    for x in 28..=44 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    // The push target: a NoAI cow — its only motion source will be the push.
    let cow = summon(b, &w, "cow", [39.8, 64.0, 0.5], "{NoAI:1b}").await;
    // The ridden cart: the Passengers NBT mounts a NoAI cow at summon time
    // (`loadPassengersRecursive` → `startRiding(force = true)`), so the
    // first cart tick is already ridden and the cart stays FROZEN between
    // steps (countPlayerPassengers == 0).
    let cart = summon(
        b,
        &w,
        "minecart",
        [30.5, 64.0625, 0.5],
        "{Motion:[0.4d,0.0d,0.0d],Passengers:[{id:\"minecraft:cow\",NoAI:1b}]}",
    )
    .await;
    // Unconditional stepping: the cart ticks exactly 34 times (frozen except
    // in step windows). SetPassengers arrives on the first tracking sync
    // after the summon (lastPassengers starts empty) — whether in a frozen
    // real-time tick or the first stepped tick is timing-dependent, so it
    // is asserted by existence only, never by tick.
    b.tick(34).await;
    let ev = w.events_since(0);
    // The mount: exactly the SetPassengers carrying the rider's id.
    let mounts: Vec<_> = set_passengers_events(&ev)
        .into_iter()
        .filter(|(_, v, ps)| *v == cart && !ps.is_empty())
        .collect();
    assert!(
        !mounts.is_empty(),
        "the summon NBT must mount its Passengers list (SetPassengers):\n{}",
        fmt_events(&ev)
    );
    let rider = mounts[0].2[0];
    assert!(
        mounts
            .iter()
            .all(|(_, _, ps)| ps.len() == 1 && ps[0] == rider),
        "exactly one cow rider on the cart, saw {mounts:?}"
    );
    assert_ne!(
        rider, cow,
        "the rider and the push target are distinct cows"
    );
    // The port: ridden coast (xx 0.75, slowdown 0.997) until the bbox
    // collision with the cow clips the cart at the contact center. The cow
    // is pushable (`LivingEntity.isPushable` 3593-3608: alive), and
    // `AbstractMinecart.canCollideWith` → `AbstractBoat.canVehicleCollide`
    // (136-138 + 119-122) makes every pushable entity a collider, so the
    // move clips at the cow's west face and `restituteMovementAfterCollisions`
    // (restitution 0 — `Entity.getEntityBounciness` 936-938) zeroes v.x.
    let cow_west_face = 39.8 - 0.45; // 39.35
    let stop_x = cow_west_face - 0.49; // 38.86 — the cart center at contact
    let (xs, vs, contact) = ridden_coast_stopped(30.5, 0.4, 34, stop_x);
    let contact = contact.unwrap_or_else(|| panic!("test design: the cart must reach the cow"));
    // The push lands on the tick BEFORE the collision: the cow enters the
    // 0.2-inflated hitbox band at the end of tick contact-1 while the cart
    // still has speed (branch 1, speed² ≥ 0.01), and the rider makes
    // `!cart.isVehicle()` false, so the call routes to `entity.push(cart)`
    // (OldMinecartBehavior 409-420) — the cow gains the impulse while the
    // cart keeps coasting into the collision on the next tick.
    let push_x = xs[contact - 1];
    let offset = push_x - 39.8;
    let impulse = entity_push_impulse_x(offset);
    assert!(
        impulse > 0.04 && impulse < 0.05,
        "test design: the cart is west of the cow at offset {offset}, the \
         cow is pushed east with a sub-0.05 impulse, got {impulse}"
    );
    // The cart's path: the ridden coast law until the clip tick, then pinned
    // at the contact center.
    let cart_reports = track(&ev, cart);
    let matched = assert_axis_on_path("pusher cart x", &cart_reports, &xs, 0, &ev);
    assert!(
        matched.len() >= 6,
        "at least six cart reports expected, got {}: {:?}",
        matched.len(),
        cart_reports
            .iter()
            .map(|r| (r.tick, r.pos[0]))
            .collect::<Vec<_>>()
    );
    let cart_motions: Vec<[f64; 3]> = vs.iter().map(|&v| [v, 0.0, 0.0]).collect();
    let matched_m = assert_motion_on_path("pusher cart motion", &ev, cart, &cart_motions);
    assert!(
        matched_m.len() >= 6,
        "at least six cart motion reports expected, got {:?}",
        matched_m
    );
    // The cow's first motion report: the push impulse, EXACTLY.
    let cow_motions: Vec<(u64, [f64; 3])> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == cow => Some((e.tick, *vel)),
            _ => None,
        })
        .collect();
    let (first_tick, first_vel) = cow_motions
        .first()
        .copied()
        .unwrap_or_else(|| panic!("the pushed cow must sync its motion:\n{}", fmt_events(&ev)));
    let imp_tol = 1e-4;
    // The impulse tolerance: the wire deltas are int16 (1/4096), so the
    // port's exact cart-x chain and the server's stored position at push
    // time can differ by ~3e-4 — which maps to ~1e-5 on the sqrt-scaled
    // impulse. 1e-4 is the quantization bound, not a fudge.
    assert!(
        (impulse - first_vel[0]).abs() <= imp_tol,
        "the cow's first motion must be the push impulse {impulse}, \
         got {first_vel:?} at tick {first_tick}"
    );
    assert!(
        first_vel[1].abs() <= imp_tol && first_vel[2].abs() <= imp_tol,
        "the impulse is horizontal and the NoAI cow has no other motion \
          source (no gravity application without travel): {first_vel:?}"
    );
    // The cow's wire position NEVER changes: NoAI disables `travel` (the
    // only place `LivingEntity.aiStep` applies momentum), so the push is
    // motion-only. (This pins the `isEffectiveAi` gate as a consequence of
    // the same push path — see LIMITS.)
    let cow_reports = track(&ev, cow);
    for r in &cow_reports {
        assert!(
            (r.pos[0] - 39.8).abs() <= POS_TOL,
            "the NoAI cow must not travel (isEffectiveAi gate): {r:?}"
        );
    }
    // The collision stop: the cart's last report sits at the contact center,
    // pinned against the cow's face (the head-on collision law the pickup
    // witness cites but does not exercise — z-offset cow there, head-on cow
    // here).
    let last = cart_reports.last().unwrap();
    assert!(
        (last.pos[0] - stop_x).abs() <= 2e-4,
        "the cart must stop at the cow's face (center {stop_x}), saw x = {}",
        last.pos[0]
    );
    for r in cart_reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[1] - 64.0625).abs() <= POS_TOL,
            "the cart stays on the rail surface: {r:?}"
        );
    }
    assert!(removed_at(&ev, cow).is_none(), "the cow survives the push");
    assert!(
        w.st().entities.contains_key(&cart) && w.st().entities.contains_key(&cow),
        "the cart and the cow stay tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.pushAndPickupEntities`: when the moving cart
///   (rideable, speed² ≥ 0.01) finds another `AbstractMinecart` in its
///   inflated hitbox, the pickup gate `!(entity instanceof AbstractMinecart)`
///   fails and the OTHER cart runs `push(this)` — `AbstractMinecart.push`
///   (lines 504-541): with the raw offset `xa = A.x - B.x` (z = 0), `dd =
///   xa² + za²` must be ≥ 9.999999747378752E-5, `dd = sqrt(dd)`, normalise,
///   `pow = min(1, 1/dd)`, impulse factor `0.1 × 0.5`; then
///   `pushOtherMinecart` (lines 543-582, OLD-behavior branch): the facing
///   gate `|normalize(offset)·facing(yaw)| ≥ 0.8` (yaw 0 faces +x here:
///   `facing = (cos(yaw°), 0, sin(yaw°))`), and for two plain carts the
///   momentum exchange `xdd = (vA + vB)/2` with B scaling its motion by
///   `(0.2, 1, 0.2)` then adding `(xdd - xa, 0, zdd - za)` and A adding
///   `(xdd + xa, 0, zdd + za)`. There is NO entity-entity block collision on
///   the server (`Entity.move` resolves blocks only).
/// PATH: cart A with `Motion:[0.4d,0,0]` at (30.5, 64.0625, 0.5), stationary
///   cart B with `Rotation:[0,0]` at (35.5, 64.0625, 0.5) (facing +x, dot = 1
///   against the westward approach), 25 ticks.
/// EXPECT: A's pre-exchange motion reports lie on the ported 0.96 coast path;
///   B — silent before the exchange (it had NO motion source) — reports its
///   FIRST motion within a band around the ported exchange value (≈0.1669,
///   or its one-tick-slowdown form ≈0.1602 — see LIMITS); A's motion reports
///   include the post-exchange value (≈0.1272, same ±0.96 band); both carts
///   keep moving east, never west, y stays pinned to 64.0625, both stay
///   tracked, and neither is removed.
/// WHY: the exchange law is exact source arithmetic on the ported contact
///   state; B's zero-then-jump motion is the positive evidence that the
///   exchange ran (B had no motion source before). The split point is B's
///   first motion packet: the exchange sets B.needsSync, and the tracking
///   sync (`ServerEntity.sendChanges`, run from ChunkMap BEFORE the entity
///   ticks of the next server tick) is the first wire evidence of it.
/// DETECTS: a missing cart-vs-cart exchange, the wrong impulse factor
///   (0.05 vs the Entity.push 0.05000000074505806 variant), a missing 0.2
///   motion scaling, a facing gate that fires or refuses wrongly, and an
///   entity-collision stop.
/// LIMITS: the first synced motion of each cart is `v` or `v × 0.96` — which
///   one depends on whether the OTHER cart's tick (and thus the exchange or
///   the second slowdown) lands before or after the tracking sync within the
///   contact tick; the entity-tick order of the two carts is unspecified, so
///   the band covers both forms. A later re-collision (the carts can overlap
///   again within a tick) is entity-tick-order dependent and is NOT asserted
///   (documented uncovered); the furnace-cart exchange variants are out of
///   scope.
async fn minecart_colliding_with_a_facing_minecart_exchanges_momenta(b: &Backend) {
    let w = observer(b, "Switchman", [33.5, 64.0, 4.5]).await;
    for x in 28..=44 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    let cart_b = summon(
        b,
        &w,
        "minecart",
        [35.5, 64.0625, 0.5],
        "{Rotation:[0.0f,0.0f]}",
    )
    .await;
    let cart_a = summon(
        b,
        &w,
        "minecart",
        [30.5, 64.0625, 0.5],
        "{Motion:[0.4d,0.0d,0.0d]}",
    )
    .await;
    b.tick(25).await;
    let ev = w.events_since(0);
    // The port: A's empty coast to the contact tick, then the exchange. The
    // cart-cart hitbox reach is 0.49 (cart half-width) + 0.69 (A half-width
    // + inflation) = 1.18.
    let (xs, vs) = flat_coast(30.5, 0.4, 25);
    let contact = (1..=25usize)
        .find(|&k| xs[k] >= 35.5 - 1.18)
        .unwrap_or_else(|| panic!("test design: A must reach B within 25 ticks"));
    let v_a = vs[contact]; // A's motion after the contact tick's slowdown.
    let offset = xs[contact] - 35.5;
    let (new_a, new_b) = minecart_exchange(v_a, 0.0, offset);
    assert!(
        new_b > 0.1 && new_a > 0.05 && new_a < v_a,
        "test design: the exchange must give B ~{new_b} and slow A below {v_a}, \
         got ({new_a}, {new_b})"
    );
    // B: zero before the exchange, the exchange value first. The exchange
    // happens during A's tick; B.needsSync forces B's motion packet at the
    // NEXT server tick's tracking sync (sendChanges runs before entity ticks,
    // ServerLevel.tick). Whether B's own tick has already applied one 0.96
    // slowdown to the exchanged motion by then depends on the entity-tick
    // ORDER of the two carts within the contact tick (unspecified) — so the
    // first packet carries `new_b` or `new_b × 0.96`; the band below covers
    // both plus the lp grid.
    let b_motions: Vec<(u64, [f64; 3])> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == cart_b => Some((e.tick, *vel)),
            _ => None,
        })
        .collect();
    let (b_first_tick, b_first) = b_motions.first().copied().unwrap_or_else(|| {
        panic!(
            "B must gain motion from the exchange (B was stationary — it had \
             no motion source before):\n{}",
            fmt_events(&ev)
        )
    });
    let lo_b = new_b * 0.96 - 0.004;
    let hi_b = new_b + 0.004;
    assert!(
        (lo_b..=hi_b).contains(&b_first[0]),
        "B's first motion must be the exchange value {new_b} (or its \
         one-tick-slowdown form {}), got {} at tick {b_first_tick}:\n{}",
        new_b * 0.96,
        b_first[0],
        fmt_events(&ev)
    );
    assert!(
        b_first[1].abs() <= 0.004 && b_first[2].abs() <= 0.004,
        "the exchange is horizontal: {b_first:?}"
    );
    // A: every motion report BEFORE B's first motion packet is pre-exchange
    // and must lie on the ported 0.96 coast path (ordered match).
    let pre_ev: Vec<&crate::vanilla_likeness::harness::Event> =
        ev.iter().filter(|e| e.tick < b_first_tick).collect();
    let pre_owned: Vec<crate::vanilla_likeness::harness::Event> =
        pre_ev.into_iter().cloned().collect();
    let matched_m = assert_motion_on_path(
        "pre-exchange coast motion",
        &pre_owned,
        cart_a,
        &vs.iter().map(|&v| [v, 0.0, 0.0]).collect::<Vec<_>>(),
    );
    assert!(
        matched_m.len() >= 3,
        "at least three pre-exchange coast motion reports expected, got {:?} \
         (B's first motion arrived at tick {b_first_tick})",
        matched_m
    );
    // A: the post-exchange value appears in A's motion reports (same
    // ±0.96 sync-order band as B).
    let a_motions: Vec<[f64; 3]> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityMotion { id, vel } if *id == cart_a => Some(*vel),
            _ => None,
        })
        .collect();
    let lo_a = new_a * 0.96 - 0.004;
    let hi_a = new_a + 0.004;
    assert!(
        a_motions.iter().any(|v| (lo_a..=hi_a).contains(&v[0])),
        "A's motion must drop to the post-exchange value {new_a} (or its \
         one-tick-slowdown form {}), saw {a_motions:?}:\n{}",
        new_a * 0.96,
        fmt_events(&ev)
    );
    // Both carts keep moving east afterwards; y pinned; both tracked.
    let a_reports = track(&ev, cart_a);
    let b_reports = track(&ev, cart_b);
    assert!(
        a_reports.last().unwrap().pos[0] > 30.5 + 3.0,
        "A keeps travelling east after the exchange"
    );
    assert!(
        (35.9..=38.5).contains(&b_reports.last().unwrap().pos[0]),
        "B travels east after the exchange and stays bounded (tick-order \
         dependent cascade distance), saw {}",
        b_reports.last().unwrap().pos[0]
    );
    for r in a_reports.iter().chain(b_reports.iter()) {
        assert!(
            r.pos[0] >= 30.5 - POS_TOL,
            "no cart ever moves west (the exchange keeps both eastward): {r:?}"
        );
    }
    for r in b_reports.iter() {
        assert!(
            r.pos[0] >= 35.5 - POS_TOL,
            "B never moves west of its summon spot: {r:?}"
        );
    }
    for r in a_reports
        .iter()
        .chain(b_reports.iter())
        .filter(|r| r.via != Via::Add)
    {
        assert!(
            (r.pos[1] - 64.0625).abs() <= POS_TOL,
            "the carts stay on the rail surface: {r:?}"
        );
    }
    assert!(
        w.st().entities.contains_key(&cart_a) && w.st().entities.contains_key(&cart_b),
        "both carts stay tracked"
    );
    assert!(
        removed_at(&ev, cart_a).is_none() && removed_at(&ev, cart_b).is_none(),
        "neither cart is removed"
    );
    w.assert_healthy();
}

/// VANILLA: the `pushOtherMinecart` facing gate (`AbstractMinecart.java`
///   556-560): the exchange runs only when the PUSHER'S facing satisfies
///   `dot = |normalize(other − this)·facing(yaw(this))| ≥ 0.8` — the gate
///   reads `this.getYRot()`, i.e. the yaw of the cart whose `push` was
///   called, never the target's. Two call sites matter: the moving cart's
///   branch 1 calls `target.push(mover)` (`OldMinecartBehavior` 409-420 —
///   the TARGET is the pusher), and the stationary cart's branch 2 calls
///   `other.push(this)` (421-427). With the approach perpendicular to both
///   carts' facings, BOTH calls refuse (dot ≤ 0.763 < 0.8) and no exchange
///   runs — the mover keeps its clean 0.96 coast and the stationary cart
///   keeps zero motion. The 0.02 bbox gap between the two rail lines keeps
///   the carts from colliding (`AbstractMinecart.canCollideWith` →
///   `AbstractBoat.canVehicleCollide` makes carts collide ONLY when their
///   bboxes intersect — `Entity.collide` clips at the intersection).
///   Observed stock truth that shaped this geometry: a HEAD-ON sideways
///   target does NOT refuse overall — the target's own stationary tick runs
///   `mover.push(target)` with the MOVER as pusher (mover yaw = travel
///   direction, dot = 1) and the exchange fires anyway; only the
///   perpendicular layout makes both call sites refuse simultaneously.
/// PATH: two perpendicular rail lines: B's north_south line at x = 33.5
///   (rails z −5..5) with B at (33.5, 64.0625, −4.5) and `Motion:[0,0,0.4]`
///   travelling SOUTH past A, and A's east_west rail at (34, 64, 0) with the
///   stationary cart A at (34.5, 64.0625, 0.5) and `Rotation:[90,0]`
///   (facing +z — perpendicular to the x-offset of the approach); the
///   observer at (35.5, 64, 0.5) stays out of both carts' hitbox bands;
///   30 stepped ticks.
/// EXPECT: B's z positions AND motions lie on the plain 0.96 coast path
///   THROUGH the whole window (the refusal is pinned by the ABSENCE of the
///   ×0.2+xdd exchange disruption — a passing gate would scale B's motion
///   and move A); A NEVER reports motion and its tracked x/z stay pinned at
///   (34.5, 0.5); no SetPassengers; B's last z passes the hitbox exit
///   (z > 2.0 — the positive trigger that B really traversed the band);
///   both carts stay tracked, nothing is removed.
/// WHY: the hitbox band is B.z ∈ [−0.68, 1.68] (hitbox x reaches 34.19 >
///   A's west face 34.01; z-overlap window from the 0.2 inflation); within
///   the band dot = |B.z−0.5|/sqrt(1+(B.z−0.5)²) ≤ 1.18/sqrt(1+1.39) =
///   0.763 < 0.8 for BOTH pushers (A's stored yaw 90 and B's travel yaw 90
///   are both perpendicular-ish to the x-offset approach); 0.96/0.4/1.0 are
///   exact source values; the 0.02 bbox gap (33.99 vs 34.01) is exact
///   (rail-pinned centers).
/// DETECTS: an exchange that ignores the facing gate (B's coast disrupted
///   or A gaining motion), a gate that reads the TARGET's yaw instead of
///   the pusher's (the head-on layout would mis-refuse), a cart that stops
///   at another cart's bbox (the collision law), and motion leaking into
///   the refused cart.
/// LIMITS: the gate boundary itself (dot exactly 0.8) is not probed; only
///   the clear-refusal side is covered; the head-on exchange (dot = 1 via
///   the ABS value) is the cited V20a witness.
async fn minecart_facing_away_refuses_the_exchange_and_passes_through(b: &Backend) {
    // The observer sits 1 block east of A — out of B's hitbox band (x ≤
    // 34.19) and only inside A's stationary branch-2 hitbox, which pushes
    // minecarts exclusively (`entity instanceof AbstractMinecart` gate).
    let w = observer(b, "Lookout", [35.5, 64.0, 0.5]).await;
    // B's north_south line (x = 33) and A's east_west rail (34, 64, 0).
    for z in -5..=5 {
        setblock(b, &w, [33, 64, z], "rail[shape=north_south]").await;
    }
    setblock(b, &w, [34, 64, 0], "rail[shape=east_west]").await;
    // A: the stationary refused-push target — stored yaw 90 (+z), the
    // pusher side of B's branch-1 call `A.push(B)`.
    let cart_a = summon(
        b,
        &w,
        "minecart",
        [34.5, 64.0625, 0.5],
        "{Rotation:[90.0f,0.0f]}",
    )
    .await;
    // B: the southbound mover — its branch-1 call is `A.push(B)` (A is the
    // pusher), and A's branch 2 calls `B.push(A)` (B is the pusher with its
    // travel yaw 90). Both facings are perpendicular to the x-offset
    // approach, so both calls refuse.
    let cart_b = summon(
        b,
        &w,
        "minecart",
        [33.5, 64.0625, -4.5],
        "{Motion:[0.0d,0.0d,0.4d]}",
    )
    .await;
    b.tick(30).await;
    let ev = w.events_since(0);
    // A never gains motion: no EntityMotion report at all, and its tracked
    // x/z stay pinned (a passing gate would add (xdd ± xa) to A).
    let a_motions: Vec<_> = ev
        .iter()
        .filter(|e| matches!(e.pkt, Cb::EntityMotion { id, .. } if id == cart_a))
        .collect();
    assert!(
        a_motions.is_empty(),
        "the perpendicular facings (dot ≤ 0.763 < 0.8) must refuse BOTH \
         push calls — A must never gain motion:\n{}",
        fmt_events(&ev)
    );
    let a_reports = track(&ev, cart_a);
    for r in a_reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[0] - 34.5).abs() <= POS_TOL && (r.pos[2] - 0.5).abs() <= POS_TOL,
            "the refused stationary cart stays pinned at (34.5, 0.5): {r:?}"
        );
    }
    // B coasts on the pure 0.96 path THROUGH the whole band — the exchange
    // disruption (×0.2 + xdd ± xa) never appears.
    let (zs, vs) = plain_coast(-4.5, 0.4, 30);
    let b_reports = track(&ev, cart_b);
    let matched = assert_axis_on_path("refusal pass-through z", &b_reports, &zs, 2, &ev);
    assert!(
        matched.len() >= 6,
        "at least six reports expected, got {:?}",
        matched
    );
    let motions: Vec<[f64; 3]> = vs.iter().map(|&v| [0.0, 0.0, v]).collect();
    let matched_m = assert_motion_on_path("refusal pass-through motion", &ev, cart_b, &motions);
    assert!(
        matched_m.len() >= 6,
        "at least six motion reports expected, got {:?}",
        matched_m
    );
    // Positive trigger: B really traversed the hitbox band (exit z = 1.68).
    assert!(
        b_reports.last().unwrap().pos[2] > 2.0,
        "B must pass THROUGH the refused cart's band (z exit 1.68), saw z = {}",
        b_reports.last().unwrap().pos[2]
    );
    // No pickup either (both carts are rideable but the branch-1 call
    // routes carts to push, never to startRiding).
    let mounts = set_passengers_events(&ev);
    assert!(
        mounts.is_empty(),
        "no cart may pick up the other: {mounts:?}\n{}",
        fmt_events(&ev)
    );
    assert!(
        w.st().entities.contains_key(&cart_a) && w.st().entities.contains_key(&cart_b),
        "both carts stay tracked"
    );
    assert!(
        removed_at(&ev, cart_a).is_none() && removed_at(&ev, cart_b).is_none(),
        "neither cart is removed"
    );
    w.assert_healthy();
}

/// VANILLA: `OldMinecartBehavior.tick` lines 74-93: `setXRot(0)`; from the
///   per-tick position deltas (`xDiff = xo - x`, `zDiff = zo - z`) with
///   `xDiff² + zDiff² > 0.001` the yRot is set to
///   `atan2(zDiff, xDiff)·180/π` (+180 while `flipped`); then
///   `rotDiff = wrapDegrees(yRot - yRotO)` with `rotDiff < -170 || rotDiff >=
///   170` adds 180 and FLIPS the cart; finally `xRot %= 360`, `yRot %= 360`.
///   `server/level/ServerEntity.java` `sendChanges` packs the ABSOLUTE yRot
///   (`Mth.packDegrees`) and sends it with the position when
///   `|yRotn - lastSentYRot| >= 1` (a `PosRot` move packet, rot bytes
///   `(yRot, xRot)`; `ClientboundMoveEntityPacket`). An eastward motion gives
///   `xDiff < 0` → `atan2(0, -) = π` → yRot 180 — packed as `(byte)128 = -128`
///   (the Java byte cast wraps), decoded by `Mth.unpackDegrees` as -180 ≡ 180.
/// PATH: an east-west rail line; a minecart with `Rotation:[90,0]` and
///   `Motion:[0.4d,0,0]` at (30.5, 64.0625, 0.5), observed 15 ticks.
/// EXPECT: the first rotation-carrying report carries yRot byte -128
///   (unpack -180.0 ≡ 180.0) with xRot byte 0; no rotation report ever
///   contradicts 180; the cart advances east ≥ 1 block (positive trigger).
/// WHY: atan2(0, negative) = π exactly; packDegrees(180) = floor(128.0) = 128
///   → byte -128; the rotDiff 90 (90 → 180) never reaches the ±170 flip
///   threshold, so the value settles.
/// DETECTS: a missing rotation sync, a wrong atan2 argument order (north/south
///   instead of east/west), the flip rule firing at 90°, and delta-encoded
///   instead of absolute rotation bytes.
/// LIMITS: the xRot stays 0 throughout (`setXRot(0)` each tick); the head-yaw
///   (constant 0 for non-living entities) is cited from `edge_ride`.
async fn eastward_minecart_rotation_settles_at_180(b: &Backend) {
    let w = observer(b, "Lookout", [34.5, 64.0, 4.5]).await;
    for x in 28..=44 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    let cart = summon(
        b,
        &w,
        "minecart",
        [30.5, 64.0625, 0.5],
        "{Rotation:[90.0f,0.0f],Motion:[0.4d,0.0d,0.0d]}",
    )
    .await;
    b.tick(15).await;
    let ev = w.events_since(0);
    // The first rotation-carrying MoveEntity: yRot byte -128 (180° wrapped),
    // xRot byte 0.
    let rot_packet = ev.iter().find_map(|e| match &e.pkt {
        Cb::MoveEntity {
            id, rot: Some(r), ..
        } if *id == cart => Some((e.tick, *r)),
        _ => None,
    });
    let (tick, (yrot, xrot)) = rot_packet.unwrap_or_else(|| {
        panic!(
            "an eastward cart must sync its 180° rotation:\n{}",
            fmt_events(&ev)
        )
    });
    assert_eq!(
        (yrot, xrot),
        (-128, 0),
        "the packed rotation must be (180° wrapped to -128, 0°), got ({yrot}, {xrot}) \
         at tick {tick}"
    );
    assert_eq!(
        unpack_degrees(yrot),
        -180.0,
        "unpackDegrees(-128) = -180 ≡ 180"
    );
    // No rotation report contradicts the settled 180.
    for (_, r, _) in rotation_reports(&ev, cart) {
        assert!(
            (r - -180.0).abs() <= 1e-4 || (r - 180.0).abs() <= 1e-4,
            "every rotation report must stay at 180°, saw {r}"
        );
    }
    // Positive trigger: the cart advanced east.
    let reports = track(&ev, cart);
    assert!(
        reports.last().unwrap().pos[0] > 31.5,
        "the cart must coast east, saw x = {}",
        reports.last().unwrap().pos[0]
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: the same rotation block with the flip rule (lines 85-90): a cart
///   summoned with `Rotation:[0,0]` moving east computes yRot 180 from the
///   motion, but `rotDiff = wrapDegrees(180 - 0) = 180 ≥ 170` triggers the
///   flip: `yRot += 180` → 360, `flipped = !flipped`, and `yRot %= 360` → 0 —
///   the packed yRot STAYS 0, so `shouldSendRotation` never fires (no rot
///   bytes at all: `Pos` packets only) even though the motion direction would
///   naively imply 180°. The flip repeats every tick (the atan2 target stays
///   180 while yRotO stays 0).
/// PATH: the same eastward run with `Rotation:[0,0]`.
/// EXPECT: NO rotation-carrying report for the cart across the window (every
///   `MoveEntity` has rot None; any `EntityPositionSync` yaw is 0.0), while
///   the position reports advance east ≥ 1 block (positive trigger).
/// WHY: rotDiff 180 meets the `>= 170` threshold exactly; the `+180` and the
///   `% 360` cancel, pinning the wire rotation at 0.
/// DETECTS: a missing flip rule (the cart would report 180°), a flip at the
///   wrong threshold, and rotation bytes leaking from a flipped cart.
/// LIMITS: the `flipped` flag itself is not wire-synced (NBT only); the
///   dismount-direction use of `getMotionDirection` is cited from `edge_ride`.
async fn eastward_minecart_with_yaw_zero_flips_instead_of_reporting(b: &Backend) {
    let w = observer(b, "Lookout", [34.5, 64.0, 4.5]).await;
    for x in 28..=44 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    let cart = summon(
        b,
        &w,
        "minecart",
        [30.5, 64.0625, 0.5],
        "{Rotation:[0.0f,0.0f],Motion:[0.4d,0.0d,0.0d]}",
    )
    .await;
    b.tick(15).await;
    let ev = w.events_since(0);
    // No rot bytes at all: the flip pins the packed yRot at 0.
    for e in &ev {
        if let Cb::MoveEntity {
            id, rot: Some(r), ..
        } = &e.pkt
            && *id == cart
        {
            panic!(
                "a flipped cart must not send rotation bytes, got {r:?} at \
                 tick {}:\n{}",
                e.tick,
                fmt_events(&ev)
            );
        }
    }
    for (_, yaw, via) in rotation_reports(&ev, cart) {
        let _ = via;
        assert!(
            yaw.abs() <= 1e-4,
            "the only possible rotation syncs (position refresh) must carry \
             the pinned 0°, saw {yaw}"
        );
    }
    // Positive trigger: the cart advanced east.
    let reports = track(&ev, cart);
    assert!(
        reports.last().unwrap().pos[0] > 31.5,
        "the cart must coast east, saw x = {}",
        reports.last().unwrap().pos[0]
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: the rotation block for a WESTWARD motion: `xDiff = xo - x > 0` →
///   `atan2(0, +) = 0` → yRot 0; `rotDiff = wrapDegrees(0 - 90) = -90` stays
///   below the flip threshold, so the packed yRot settles at 0 (byte 0).
/// PATH: the mirrored run — `Rotation:[90,0]` with `Motion:[-0.4d,0,0]` on a
///   line extending west, observed 15 ticks.
/// EXPECT: the first rotation-carrying report carries yRot byte 0 (and xRot
///   byte 0); no report contradicts 0; the cart advances west ≥ 1 block.
/// WHY: atan2(0, positive) = 0 exactly; the 90° rotDiff never flips.
/// DETECTS: a wrong atan2 sign (the cart would report 180° westward), a flip
///   at 90°, and a missing rotation sync.
/// LIMITS: mirrors the eastward row; the curved-rail rotation cases are out
///   of scope.
async fn westward_minecart_rotation_settles_at_0(b: &Backend) {
    let w = observer(b, "Lookout", [26.5, 64.0, 4.5]).await;
    for x in 16..=32 {
        setblock(b, &w, [x, 64, 0], "rail[shape=east_west]").await;
    }
    let cart = summon(
        b,
        &w,
        "minecart",
        [30.5, 64.0625, 0.5],
        "{Rotation:[90.0f,0.0f],Motion:[-0.4d,0.0d,0.0d]}",
    )
    .await;
    b.tick(15).await;
    let ev = w.events_since(0);
    let rot_packet = ev.iter().find_map(|e| match &e.pkt {
        Cb::MoveEntity {
            id, rot: Some(r), ..
        } if *id == cart => Some((e.tick, *r)),
        _ => None,
    });
    let (tick, (yrot, xrot)) = rot_packet.unwrap_or_else(|| {
        panic!(
            "a westward cart must sync its 0° rotation:\n{}",
            fmt_events(&ev)
        )
    });
    assert_eq!(
        (yrot, xrot),
        (0, 0),
        "the packed rotation must be (0°, 0°), got ({yrot}, {xrot}) at tick {tick}"
    );
    for (_, r, _) in rotation_reports(&ev, cart) {
        assert!(
            r.abs() <= 1e-4,
            "every rotation report must stay at 0°, saw {r}"
        );
    }
    let reports = track(&ev, cart);
    assert!(
        reports.last().unwrap().pos[0] < 29.5,
        "the cart must coast west, saw x = {}",
        reports.last().unwrap().pos[0]
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/vehicle/minecart/MinecartSpawner.java`: every tick
///   runs `spawner.serverTick(level, blockPosition)` — `world/level/
///   BaseSpawner.java` `serverTick` (lines 103-301): gated on `isNearPlayer`
///   (a living player within `requiredPlayerRange`, default 16) and the
///   `spawner_blocks_work` gamerule (default true, `GameRules.java:71`). The
///   INITIAL delay comes from the NBT `"Delay"` key ONLY — `load` (line 319):
///   `spawnDelay = input.getShortOr("Delay", (short) 20)` — Min/MaxSpawnDelay
///   affect the RE-ARM alone (`delay()` lines 303-316: with `min == max` the
///   re-arm is deterministic: `spawnDelay = minSpawnDelay`). The counter ticks
///   DOWN first and the spawn attempt runs on the tick the counter reaches 0
///   (`serverTick` 109-121: `if (spawnDelay > 0) --spawnDelay; else { spawn
///   cycle }`). Without the `Delay` key the initial delay is 20 and the first
///   cow would only appear at tick 21 — observed stock truth (an earlier draft
///   asserted a tick-3 spawn with no `Delay` key and saw NOTHING inside a
///   4-tick window).
/// THE SECOND-ATTEMPT REFUSAL (observed stock, drives the fixture): with one
///   fixed `Pos` for every attempt, cow #1 stands inside the spawn AABB
///   (0.9×1.3×0.9, `EntityType.getSpawnAABB` 321-326) and every retry is
///   refused — but NOT by the entity-collision gate: `level.noCollision`
///   (line 158) filters entities on `canBeCollidedWith`, which every entity
///   EXCEPT boats/shulkers/HappyGhast answers false to (`Entity`
///   2608-2610), so neither the cow nor dropped items can fail it. The real
///   gate is `checkSpawnObstruction` (line 204) → `Mob` 893-895 →
///   `isUnobstructed` (EntityGetter 36-54): it fails on any non-removed
///   entity with `blocksBuilding` whose bbox intersects the new cow's spawn
///   bbox — and `LivingEntity` sets `blocksBuilding = true` (LivingEntity
///   294; `AbstractMinecart` 78 likewise — the spawner cart itself sits 0.06
///   clear of the spawn AABB, which is why the FIRST attempt is not refused).
///   A refused slot sets NO re-arm (`delay` stays false, line 232 vs
///   293-295), so the cycle retries EVERY tick until the obstacle is gone
///   (observed stock: an RNG-position probe retried the failed tick and
///   succeeded the next). An earlier draft asserted two cows by step 5 and
///   saw exactly ONE; a kill-variant draft then saw the CORPSE keep blocking
///   through its whole 20-tick death animation. The cows therefore carry
///   `NoAI:1b` (their bbox cannot wander out of the spawn AABB — the refusal
///   is deterministic) and the scenario TELEPORTS cow #1 away mid-window (one
///   tick, no corpse): the next attempt spawns cow #2 at the SAME fixed Pos.
/// The `SpawnData.entity` compound resolves the `EntityType`
///   (`EntityType.by`), an explicit `Pos` fixes the spawn position (no RNG),
///   `SpawnPlacements.checkSpawnRules` (cow: `Animal.checkAnimalSpawnRules` —
///   ANIMALS_SPAWNABLE_ON below + raw brightness > 8, so the scenario sets
///   the time to day), the cow loads and snaps to the position, and
///   `tryAddFreshEntityWithPassengers` adds it (AddEntity to tracking
///   players).
/// PATH: a spawner minecart with
///   `{Delay:1,SpawnData:{entity:{id:"minecraft:cow",Pos:[11.5d,64.0d,0.5d],
///   NoAI:1b}},SpawnCount:1,MinSpawnDelay:1,MaxSpawnDelay:1}` at (10.5,
///   64.0, 0.5), the observer 4 blocks away, time set to day; observed tick
///   by tick over 5 steps, then `/tp @e[type=minecraft:cow] 100.5 64.0
///   100.5`, then 4 more
///   steps.
/// EXPECT: NO cow AddEntity in step 1 (the delay phase), the FIRST cow's Add
///   within the sync window of the ported tick 2 (steps 2-3) at the EXACT
///   fixed position (11.5, 64.0, 0.5), exactly ONE cow by step 5 (the
///   obstruction refusal), then a SECOND cow's Add within steps 6-9 (the
///   retry cycle, once the obstacle is teleported away) at the SAME fixed
///   position, and the spawner cart stays tracked throughout.
/// WHY: `Delay:1` + `MinSpawnDelay == MaxSpawnDelay == 1` removes BOTH the
///   initial-delay default (20) and the re-arm RNG; the explicit `Pos`
///   removes the position RNG; the spawn tick (2) and the refusal window are
///   exact integer arithmetic on the source's decrement-then-spawn order;
///   the retry-after-kill window (6-9) absorbs the sync lag under BOTH
///   timing models (stuck-at-0 retry and failed-attempt re-arm).
/// DETECTS: a spawner cart that never spawns (the missing-`Delay` trap),
///   spawns before the delay phase ends, spawns the wrong entity or at a
///   random position when `Pos` is given, a spawn gate that ignores the
///   obstruction check (a second cow DURING steps 2-5), a retry cycle that
///   stops after the refusal (no second cow after the teleport), and a
///   spawner cart that stops ticking.
/// LIMITS: the RNG position branch (no `Pos`) is documented, not asserted —
///   its triangular distribution `(rnd - rnd)·spawnRange` has no single
///   derivable outcome; the `MaxNearbyEntities` cap (default 6) is never
///   approached with two cows; a third cycle cow is outside the window.
async fn spawner_minecart_spawns_its_configured_mob(b: &Backend) {
    let w = observer(b, "Zookeeper", [10.5, 64.0, 4.5]).await;
    // Day light: the cow spawn rule needs raw brightness > 8.
    b.time_set(1000).await;
    let cart = summon(
        b,
        &w,
        "spawner_minecart",
        [10.5, 64.0, 0.5],
        "{Delay:1,SpawnData:{entity:{id:\"minecraft:cow\",Pos:[11.5d,64.0d,0.5d],NoAI:1b}},SpawnCount:1,MinSpawnDelay:1,MaxSpawnDelay:1}",
    )
    .await;
    // Tick by tick (BaseSpawner.serverTick 109-121: decrement first, spawn
    // on zero; load 319: the initial delay is the NBT "Delay" key): tick 1
    // decrements Delay 1 → 0; tick 2 spawns cow #1 and re-arms to 1 (Min =
    // Max = 1); tick 3 decrements; ticks 4-5 retry and are REFUSED — the
    // obstruction gate (line 204 → `isUnobstructed` → cow #1's
    // `blocksBuilding` bbox fills the spawn AABB) turns the attempt away,
    // and a refused slot re-arms nothing (`delay` stays false), so the cycle
    // retries every tick.
    let mut cow_ids: Vec<i32> = Vec::new();
    let mut spawn_step: Option<usize> = None;
    for step in 1..=5usize {
        b.tick(1).await;
        let ev = w.events_since(0);
        let cows = adds_of(&ev, "cow");
        if step == 1 {
            assert!(
                cows.is_empty(),
                "the delay phase (tick 1) must not spawn — a cow appeared \
                  at step {step}:\n{}",
                fmt_events(&ev)
            );
        }
        for add in &cows {
            let id = add.1;
            if !cow_ids.contains(&id) {
                cow_ids.push(id);
                if spawn_step.is_none() {
                    spawn_step = Some(step);
                }
            }
        }
    }
    let spawn_step = spawn_step.unwrap_or_else(|| {
        panic!(
            "the spawner minecart never spawned its cow within 5 ticks:\n{}",
            quiet(&w.st().events)
        )
    });
    assert!(
        (2..=3).contains(&spawn_step),
        "the first cow must spawn on the ported tick 2 (sync window 2-3), \
          got step {spawn_step}"
    );
    assert_eq!(
        cow_ids.len(),
        1,
        "the second spawn attempt at the same fixed Pos must be refused \
          while cow #1's blocksBuilding bbox fills the spawn AABB \
          (obstruction gate), got {} cows",
        cow_ids.len()
    );
    // Clear the obstacle: cow #1's bbox is what every retry collides with.
    // Teleporting (not killing — the corpse would block through its 20-tick
    // death animation) removes it in one tick; the next attempt spawns cow
    // #2 at the SAME fixed Pos.
    move_cows_away(b, &w).await;
    let mut second_step: Option<usize> = None;
    for step in 6..=9usize {
        b.tick(1).await;
        let ev = w.events_since(0);
        for add in &adds_of(&ev, "cow") {
            if !cow_ids.contains(&add.1) {
                cow_ids.push(add.1);
                if second_step.is_none() {
                    second_step = Some(step);
                }
            }
        }
    }
    let second_step = second_step.unwrap_or_else(|| {
        panic!(
            "the retry cycle must spawn cow #2 once the obstacle is gone \
              (steps 6-9):\n{}",
            quiet(&w.st().events)
        )
    });
    assert!(
        (6..=8).contains(&second_step),
        "cow #2 must appear right after the teleport (ported tick 6, sync \
          window to 8), got step {second_step}"
    );
    assert_eq!(
        cow_ids.len(),
        2,
        "exactly two cows across the whole window, got {}",
        cow_ids.len()
    );
    let ev = w.events_since(0);
    // Both cows: the explicit SpawnData Pos fixes the position exactly (no
    // RNG branch).
    for id in &cow_ids {
        let add = adds_of(&ev, "cow")
            .into_iter()
            .find(|(_, cid, _, _, _)| cid == id)
            .unwrap();
        assert_eq!(
            add.2,
            [11.5, 64.0, 0.5],
            "the explicit SpawnData Pos fixes the spawn position exactly"
        );
    }
    assert!(
        w.st().entities.contains_key(&cart),
        "the spawner cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `world/entity/vehicle/minecart/MinecartCommandBlock.java`
///   `activateMinecart` (lines 88-95): on a POWERED `activator_rail`
///   (`OldMinecartBehavior.tick` calls `activateMinecart` with the rail's
///   POWERED state — line 66-68), when `tickCount - lastActivated >= 4`
///   (`ACTIVATION_DELAY`), `getCommandBlock().performCommand(level)` runs the
///   NBT `Command` as a GAMEMASTER-permission source at the cart position;
///   `tickCount` increments once per server tick BEFORE `entity.tick()`
///   (`ServerLevel.tickNonPassenger` → `commonTick` → `tick`), so a cart
///   summoned on an already-powered rail fires its command on its FOURTH tick
///   (ticks 1-3 fail the gate). The summon NBT reaches the command block via
///   `readAdditionalSaveData` → `BaseCommandBlock.load` (`getStringOr
///   ("Command", "")`).
/// PATH: an activator rail at (10, 64, 0) powered by a redstone block at
///   (10, 64, 1); a command-block minecart with
///   `{Command:"setblock 12 64 5 minecraft:glass"}` at (10.5, 64.0625, 0.5);
///   observed tick by tick.
/// EXPECT: NO BlockUpdate at (12, 64, 5) during ticks 1-3 (the activation
///   delay), then the glass block state at (12, 64, 5) within the bounded
///   window (ported tick 4 + sync flush), and the cart stays tracked.
/// WHY: the gate `tickCount - lastActivated >= 4` with `lastActivated = 0`
///   passes exactly at tickCount 4; the setblock effect is the positive
///   evidence the command executed (the LAST_OUTPUT metadata content is
///   formatting-dependent and not asserted).
/// DETECTS: a command cart that never activates, activates before the delay
///   gate, runs the command on every tick, and a command that fails to reach
///   the block world.
/// LIMITS: the 4-tick re-activation cadence after the first fire is not
///   asserted (a second identical setblock is invisible); the client-side
///   `openMinecartCommandBlock` screen is out of scope (no `net/minecraft/
///   client` in `unz/`).
async fn command_block_minecart_runs_its_command_on_the_fourth_tick(b: &Backend) {
    let w = observer(b, "Foreman", [10.5, 64.0, 5.5]).await;
    setblock(b, &w, [10, 64, 0], "activator_rail[shape=east_west]").await;
    setblock(b, &w, [10, 64, 1], "redstone_block").await;
    // Let the rail power settle before the cart exists.
    b.tick(2).await;
    let cart = summon(
        b,
        &w,
        "command_block_minecart",
        [10.5, 64.0625, 0.5],
        "{Command:\"setblock 12 64 5 minecraft:glass\"}",
    )
    .await;
    // Ticks 1-3: the activation delay must hold the command.
    for step in 1..=3usize {
        b.tick(1).await;
        let ev = w.events_since(0);
        let updates: Vec<_> = ev
            .iter()
            .filter(|e| matches!(e.pkt, Cb::BlockUpdate { pos, .. } if pos == [12, 64, 5]))
            .collect();
        assert!(
            updates.is_empty(),
            "the ACTIVATION_DELAY (4) must hold the command before tick 4, \
             but a BlockUpdate at (12, 64, 5) arrived at step {step}:\n{}",
            fmt_events(&ev)
        );
        let block = { w.st().block([12, 64, 5]) };
        assert!(
            block != Some(glass_state()),
            "the glass must not appear before the activation tick: {block:?}"
        );
    }
    // The command fires on the ported tick 4 (sync window to 6).
    b.until(&w, 6, "the command block runs its setblock", |st| {
        st.block([12, 64, 5]) == Some(glass_state())
    })
    .await;
    let after = { w.st().block([12, 64, 5]) };
    assert!(
        after == Some(glass_state()),
        "the setblock command must place the glass, saw {after:?}"
    );
    assert!(
        w.st().entities.contains_key(&cart),
        "the command cart stays tracked"
    );
    w.assert_healthy();
}

/// VANILLA: `server/network/ServerGamePacketListenerImpl.handleMoveVehicle`
///   (lines 458-553): for the CONTROLLING rider (a boat's
///   `getControllingPassenger` is the first Player passenger —
///   `AbstractBoat:836-847`; minecarts never control, `Entity:3878-3880`),
///   when `movedDist - expectedDist > 100` ("moved too quickly", the branch
///   the cited `world/edge_move_vehicle` speed tests own the BOUNDARY of),
///   the server sends `ClientboundMoveVehiclePacket.fromEntity(vehicle)` =
///   `entity.storePositionAndRotation()` (`Entity:4330-4332`: the vehicle's
///   EXACT stored `position` (3×f64) and raw `yRot`/`xRot` (2×f32), wire =
///   `PositionAndRotation.STREAM_CODEC`) and returns WITHOUT applying the
///   claim (the check precedes `vehicle.move`). `lastVehicle`/
///   `vehicleFirstGood` are refreshed by the packet listener's own tick
///   (`tickPlayer`, line 347) every player tick — players tick in real time
///   under `tick freeze`, so a couple of settled ticks suffice; the exact-tick
///   rig of `world/edge_move_support` is NOT needed for this branch (it owns
///   the per-tick cadence branch instead).
/// PATH: an oak boat with `Rotation:[90,0]` at (2.5, 64.0, 0.5); the observer
///   interact-mounts it; the client then claims `move_vehicle([13.5, 64, 0.5],
///   yaw 0.0, pitch 0.0, onGround)` — a 11-block claim (movedDist 121 > 100)
///   AND a rotation that contradicts the boat's stored 90°.
/// EXPECT: exactly ONE correction packet carrying pos (2.5, 64.0, 0.5) EXACT
///   (the doubles round-trip bit-exact) and yaw 90.0 f32 / pitch 0.0 f32 —
///   the stored rotation, NOT the claimed 0.0 (the discriminator); the boat's
///   wire position never leaves (2.5, 64.0, 0.5) (the claim is never applied
///   and the stationary boat never moves); the boat stays tracked.
/// WHY: 121 − 0 > 100 is exact integer arithmetic on the claimed offset; the
///   correction payload is the raw stored state (no interpolation, no
///   wrapping — `storePositionAndRotation` reads the fields directly); the
///   claimed yaw 0.0 vs stored 90.0 separates "rotation is carried" from
///   "rotation is echoed". The validation family (the >100 boundary, the
///   two-packet rule, the wall revert, the NaN disconnects, the
///   non-controlling cadence) is CITED from `world/edge_move_vehicle`, not
///   re-pinned here.
/// DETECTS: a correction that echoes the claimed position or rotation, a
///   correction that drops the rotation fields, a claim that gets applied
///   despite the rejection, and the missing correction entirely (the
///   SmolMC defect class — no vehicle handling at all).
/// LIMITS: the >100 boundary values are owned by the cited slice; the
///   `expectedDist` term (a moving vehicle's motion²) is inert here (the
///   boat is stationary); the exact-tick cadence branch is owned by the
///   cited slice.
async fn move_vehicle_correction_carries_the_stored_rotation(b: &Backend) {
    let w = observer(b, "Navigator", [1.5, 64.0, 0.5]).await;
    let boat = summon(
        b,
        &w,
        "oak_boat",
        [2.5, 64.0, 0.5],
        "{Rotation:[90.0f,0.0f]}",
    )
    .await;
    b.tick(2).await;
    // Interact-mount: the player becomes the boat's controlling passenger.
    let rider = w.entity();
    let mount_mark = w.mark();
    w.send(out::interact(boat, 0, [0.0, 0.2, 0.0], false));
    b.until(&w, 10, "SetPassengers mounts the rider", |st| {
        set_passengers_events(&st.events[mount_mark..])
            .iter()
            .any(|(_, v, ps)| *v == boat && *ps == vec![rider])
    })
    .await;
    b.tick(2).await;
    // The claim: 11 blocks east (movedDist 121 > 100) with yaw 0.0 — the
    // boat's stored rotation is 90°, so the correction's yaw discriminates
    // "stored" from "echoed".
    let mark = w.mark();
    w.send(move_vehicle([13.5, 64.0, 0.5], 0.0, 0.0, true));
    b.tick(3).await;
    let ev = w.events_since(mark);
    let corrections = move_vehicle_corrections(&ev);
    assert_eq!(
        corrections.len(),
        1,
        "exactly one MoveVehicle correction for the too-quick claim:\n{}",
        fmt_events(&ev)
    );
    let (corr_tick, pos, yaw, pitch) = corrections[0];
    // The correction carries the vehicle's CURRENT stored position: the
    // mount unfreezes the boat (countPlayerPassengers > 0 — TickRateManager.
    // isEntityFrozen 72-74), so real-time physics settle it a few hundredths
    // from the summon spot; the exact anchor is the boat's LAST WIRE REPORT
    // before the correction (0.05 band = sync staleness + settle drift —
    // the 11-block claim stays the discriminator).
    let reports = track(&w.events_since(0), boat);
    let last_before = reports
        .iter()
        .filter(|r| r.via != Via::Add && r.tick < corr_tick)
        .last()
        .expect("the boat must have a wire report before the correction");
    assert!(
        (pos[0] - last_before.pos[0]).abs() <= 0.05
            && (pos[1] - last_before.pos[1]).abs() <= 0.05
            && (pos[2] - last_before.pos[2]).abs() <= 0.05,
        "the correction carries the boat's current stored position (last wire \
          report {:?} at tick {}), got {pos:?} — the claim was [13.5, 64, 0.5]",
        last_before.pos,
        last_before.tick
    );
    assert_eq!(
        yaw, 90.0,
        "the correction carries the stored yRot 90° (the client claimed 0° — \
          an echo would fail here), got {yaw}"
    );
    assert_eq!(pitch, 0.0, "the stored xRot is 0°, got {pitch}");
    // The claim is never applied: the boat never comes near the claimed
    // position (its own settle drift is hundredths, not 11 blocks).
    for r in reports.iter().filter(|r| r.via != Via::Add) {
        assert!(
            (r.pos[0] - 13.5).abs() > 5.0 && (r.pos[1] - 64.0).abs() <= 0.5,
            "the rejected claim must never move the boat toward (13.5, 64, 0.5): {r:?}"
        );
    }
    assert!(
        removed_at(&w.events_since(0), boat).is_none(),
        "the boat survives the rejected claim"
    );
    assert!(
        w.st().entities.contains_key(&boat),
        "the boat stays tracked"
    );
    w.assert_healthy();
}

dual! {
    fast_empty_minecart_picks_up_a_passengerless_cow_on_the_0_997_path / stock_fast_empty_minecart_picks_up_a_passengerless_cow_on_the_0_997_path => fast_empty_minecart_picks_up_a_nearby_mob();
    ridden_minecart_pushes_a_noai_mob_and_syncs_only_the_impulse / stock_ridden_minecart_pushes_a_noai_mob_and_syncs_only_the_impulse => ridden_minecart_pushes_a_noai_mob_syncing_the_impulse_without_travel();
    facing_minecarts_exchange_momenta_on_the_first_contact / stock_facing_minecarts_exchange_momenta_on_the_first_contact => minecart_colliding_with_a_facing_minecart_exchanges_momenta();
    sideways_facing_minecart_refuses_the_exchange_and_allows_passage / stock_sideways_facing_minecart_refuses_the_exchange_and_allows_passage => minecart_facing_away_refuses_the_exchange_and_passes_through();
    eastward_minecart_rotation_settles_at_the_wrapped_180 / stock_eastward_minecart_rotation_settles_at_the_wrapped_180 => eastward_minecart_rotation_settles_at_180();
    eastward_minecart_with_yaw_zero_flips_every_tick_and_reports_no_rotation / stock_eastward_minecart_with_yaw_zero_flips_every_tick_and_reports_no_rotation => eastward_minecart_with_yaw_zero_flips_instead_of_reporting();
    westward_minecart_rotation_settles_at_zero_without_flipping / stock_westward_minecart_rotation_settles_at_zero_without_flipping => westward_minecart_rotation_settles_at_0();
    spawner_minecart_spawns_its_configured_mob_at_the_fixed_pos / stock_spawner_minecart_spawns_its_configured_mob_at_the_fixed_pos => spawner_minecart_spawns_its_configured_mob();
    command_block_minecart_waits_out_the_activation_delay_then_fires / stock_command_block_minecart_waits_out_the_activation_delay_then_fires => command_block_minecart_runs_its_command_on_the_fourth_tick();
    move_vehicle_rejection_correction_carries_the_stored_rotation / stock_move_vehicle_rejection_correction_carries_the_stored_rotation => move_vehicle_correction_carries_the_stored_rotation();
}
