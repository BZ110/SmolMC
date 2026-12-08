//! Experimental minecarts in a `minecart_improvements` world:
//! `ClientboundMoveMinecartPacket` (MoveMinecartAlongTrack) and the
//! `max_minecart_speed` game rule. Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - World: `server.properties` `initial-enabled-packs=vanilla,
//!   minecart_improvements` (`DedicatedServerProperties` 190); the pack
//!   (`data/minecraft/datapacks/minecart_improvements/pack.mcmeta`) enables
//!   `minecraft:minecart_improvements` (`FeatureFlags.MINECART_IMPROVEMENTS`).
//!   `AbstractMinecart` constructor: `useExperimentalMovement(level)` →
//!   `NewMinecartBehavior`. `GameRules.MAX_MINECART_SPEED` (default 8,
//!   1..1000) requires that feature.
//! - `NewMinecartBehavior.tick` (server): only if `isFirstTick()`:
//!   `adjustToRails(pos, state, instant = true)`; then `applyGravity`
//!   (`deltaMovement.y -= 0.04`) and `moveAlongTrack`. TRAP (stock
//!   confirmed): a minecart summoned WITH NBT never takes the first-tick
//!   branch: `AbstractMinecart.readAdditionalSaveData` sets `firstTick =
//!   input.getBooleanOr("HasTicked", false)`. Instead `moveAlongTrack` sees
//!   `isOnRails()` (false) != rail present and calls `adjustToRails(pos,
//!   state, instant = false)`: on an `east_west` rail x is kept, z snaps to
//!   the block centre, y = block y, then `+ 0.1`; the moved distance (64.1
//!   - 64.0 as a double) is > 0, so a `MinecartStep(position,
//!   deltaMovement, yRot, xRot, (float) distance)` is added with the
//!   gravity-adjusted movement (1, -0.04, 0).
//! - `moveAlongTrack`: per `TrackIteration` (first iteration, then while
//!   `movementLeft > 1e-5`): `calculateTrackSpeed` on the horizontal
//!   movement: plain rail (no slope / halt / boost); first iteration only:
//!   `applyNaturalSlowdown` (`AbstractMinecart`: `multiply(f, 0, f)`,
//!   `getSlowdownFactor` 0.975 without passenger) then `speed = min(length,
//!   getMaxSpeed)` and `normalize().scale(speed)`. `getMaxSpeed` = rule *
//!   1.0 / 20.0 (not in water). `stepAlongTrack` moves towards the rail exit
//!   `atBottomCenterOf(pos) + (0.5, 0.1, 0) + 1e-5 east`; on a level rail at
//!   the snapped z and y the direction is exactly (1, 0, 0), so the stored
//!   movement keeps its length and has y = z = 0. Each iteration that moved
//!   more than 1e-5 adds `MinecartStep(position, deltaMovement, yRot, xRot,
//!   (float) min(stepLength, maxSpeed))`. Later iterations of the same tick
//!   skip slowdown and cap, so every step of the first tick carries the
//!   capped speed; later ticks start from it times 0.975 and only decrease.
//! - `ServerEntity.sendChanges`: for a `NewMinecartBehavior` minecart the
//!   regular branch is replaced by `handleMinecartPosRot`: the collected
//!   `lerpSteps` go out as one `ClientboundMoveMinecartPacket` and are
//!   cleared; no MoveEntity / EntityPositionSync is sent for the cart.
//!   With no collected steps, a changed position, `tickCount % 60 == 0` or
//!   changed motion sends one synthetic `MinecartStep(position,
//!   deltaMovement, yRot, xRot, 1.0F)`. The tracker of a FROZEN stock level
//!   still runs (`tick freeze` stops only the entity tick), so the stock
//!   client gets that synthetic step at the summon position before the
//!   cart's first tick; a server whose first tracker update follows the
//!   first entity tick never sends it. The scenarios therefore allow at most
//!   one step before the rail snap and require it to be exactly that
//!   synthetic step (summon position, Motion (1, 0, 0), weight 1).
//!   TRAP (stock confirmed): `handleMinecartPosRot` never updates
//!   `lastSentMovement`, so once the cart has moved, every tracker update
//!   with no collected steps (here: the frozen level after the stepped
//!   ticks) sends another synthetic weight-1 step with the current position
//!   and movement. Weight bounds therefore exclude weight-1 steps; their
//!   movement is still bounded by the cap.
//!
//! The default-world negative (no MoveMinecartAlongTrack, regular deltas)
//! is `edge_waudit_trk_move::default_minecart_sends_regular_deltas_every_3_ticks_never_move_minecart`.
use super::edge_waudit_trk_support::summon;
use super::edge_wres_feat_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
#[allow(unused_imports)]
use crate::vanilla_likeness::harness::stock::StockOptions;

const RAIL_Z: i32 = 5;
const START: [f64; 3] = [3.5, 64.0, 5.5];

/// Builds an `east_west` rail line x 2..70 at y 64, z 5, optionally sets
/// `max_minecart_speed`, summons a minecart at `START` with Motion (1, 0, 0)
/// and returns every MoveMinecartAlongTrack step for it over 12 level ticks
/// (plus all events since before the summon).
async fn launch(
    b: &Backend,
    rule: Option<i32>,
) -> (
    Vec<Vec<Step>>,
    Vec<crate::vanilla_likeness::harness::Event>,
    i32,
) {
    let c = join_op(b, "CartRider").await;
    b.freeze().await;
    if let Some(v) = rule {
        console(
            b,
            &format!("gamerule max_minecart_speed {v}"),
            &["is now set to"],
        )
        .await;
    }
    console(
        b,
        &format!("fill 2 64 {RAIL_Z} 70 64 {RAIL_Z} minecraft:rail[shape=east_west]"),
        &["Successfully filled"],
    )
    .await;
    b.quiet().await;
    let m = c.mark();
    let cart = summon(b, &c, "minecart", START, "{Motion:[1.0d,0.0d,0.0d]}").await;
    b.tick_bulk(12).await;
    b.quiet().await;
    let ev = c.events_since(m);
    c.assert_healthy();
    (minecart_packets(&ev, cart), ev, cart)
}

/// Shared assertions of the module docs for one launch with speed cap
/// `cap` (= rule / 20.0, or 0.975 when the cap exceeds the slowed launch
/// speed).
fn check(
    packets: &[Vec<Step>],
    ev: &[crate::vanilla_likeness::harness::Event],
    cart: i32,
    cap: f64,
) {
    if packets.is_empty() {
        fail(
            "no ClientboundMoveMinecartPacket for the experimental minecart",
            ev,
        );
    }
    let regular: Vec<_> = ev
        .iter()
        .filter(|e| match e.pkt {
            Cb::MoveEntity { id, .. } | Cb::EntityPositionSync { id, .. } => id == cart,
            _ => false,
        })
        .collect();
    assert!(
        regular.is_empty(),
        "NewMinecartBehavior carts send no MoveEntity / EntityPositionSync: {regular:?}"
    );
    let steps: Vec<Step> = packets.iter().flatten().copied().collect();
    let snap = Step {
        pos: [3.5, 64.0 + 0.1, 5.5],
        movement: [1.0, -0.04, 0.0],
        y_rot: 0,
        x_rot: 0,
        weight: ((64.0f64 + 0.1) - 64.0) as f32,
    };
    let at = steps
        .iter()
        .position(|s| s.pos == snap.pos && s.movement == snap.movement && s.weight == snap.weight)
        .unwrap_or_else(|| panic!("no rail-snap step {snap:?} in {steps:?}"));
    let synthetic = [3.5, 64.0, 5.5];
    assert!(
        at <= 1
            && steps[..at]
                .iter()
                .all(|s| s.pos == synthetic && s.movement == [1.0, 0.0, 0.0] && s.weight == 1.0),
        "before the rail snap only the tracker's synthetic step (summon position, Motion, weight 1) may appear; steps {steps:?}"
    );
    let after = &steps[at..];
    for s in after {
        assert!(
            s.pos[1] == 64.0 + 0.1 && s.pos[2] == 5.5,
            "every step from the rail snap on stays on the rail line y 64.1, z 5.5: {s:?}"
        );
    }
    for w in steps.windows(2) {
        assert!(
            w[1].pos[0] >= w[0].pos[0],
            "steps never move west: {:?} then {:?}",
            w[0],
            w[1]
        );
    }
    let moving: Vec<Step> = after[1..]
        .iter()
        .copied()
        .filter(|s| s.weight > 0.0)
        .collect();
    assert!(!moving.is_empty(), "no moving step: {steps:?}");
    assert_eq!(
        moving[0].movement,
        [cap, 0.0, 0.0],
        "first step after the snap carries the capped speed {cap}; steps {steps:?}"
    );
    let max = moving
        .iter()
        .map(|s| s.movement[0])
        .fold(f64::MIN, f64::max);
    assert_eq!(max, cap, "largest step speed; steps {steps:?}");
    for s in &moving {
        assert!(
            s.movement[1] == 0.0
                && s.movement[2] == 0.0
                && (s.weight <= cap as f32 || s.weight == 1.0),
            "moving step must be (v, 0, 0) with weight <= {cap} (or the synthetic weight 1): {s:?}"
        );
    }
}

/// VANILLA: module docs.
/// EXPECT: with the default rule (8): MoveMinecartAlongTrack packets only
///   (no MoveEntity / EntityPositionSync for the cart); the rail snap step
///   (3.5, 64.1, 5.5), movement (1, -0.04, 0), weight (float) 0.1, preceded
///   at most by the synthetic step (see module docs); every later step at
///   y 64.1, z 5.5, x non-decreasing; the first step after the snap and the
///   fastest step carry movement exactly (0.4, 0, 0).
/// WHY: 0.4 = 8 * 1.0 / 20.0; the slowed launch speed 1.0 * 0.975 exceeds
///   it, so `min` picks the cap; normalising (0.975, 0, 0) gives (1, 0, 0)
///   exactly.
/// DETECTS: regular delta packets for experimental carts, a missing rail
///   snap step, ignoring the default speed cap, packets lost between update
///   ticks.
async fn default_cap(b: &Backend) {
    let (p, ev, cart) = launch(b, None).await;
    check(&p, &ev, cart, 0.4);
}

/// VANILLA: module docs.
/// EXPECT: `max_minecart_speed 19` → fastest / first moving step movement
///   exactly (0.95, 0, 0) (= 19 / 20.0 < 0.975, capped).
/// DETECTS: a rule that is not read, an off-by-one in the cap, a cap
///   applied in blocks per second instead of per tick.
async fn rule_19_caps(b: &Backend) {
    let (p, ev, cart) = launch(b, Some(19)).await;
    check(&p, &ev, cart, 19.0 / 20.0);
}

/// VANILLA: module docs.
/// EXPECT: `max_minecart_speed 20` (cap 1.0) → fastest / first moving step
///   movement exactly (0.975, 0, 0): the slowed launch speed, not the cap.
/// DETECTS: capping at the rule even when the cart is slower, skipping the
///   0.975 natural slowdown before the cap.
async fn rule_20_does_not_cap(b: &Backend) {
    let (p, ev, cart) = launch(b, Some(20)).await;
    check(&p, &ev, cart, 1.0 * 0.975);
}

dual_with! {
    edge_wres_feat_cart_default_rule_caps_first_step_at_0_4 => default_cap()
        [packs("vanilla,minecart_improvements")];
    edge_wres_feat_cart_rule_19_caps_at_0_95 => rule_19_caps()
        [packs("vanilla,minecart_improvements")];
    edge_wres_feat_cart_rule_20_leaves_slowed_speed_0_975 => rule_20_does_not_cap()
        [packs("vanilla,minecart_improvements")];
}
