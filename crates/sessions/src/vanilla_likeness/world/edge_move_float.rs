//! Floating ("flying") kick edge cases for players and vehicles. Awaiting
//! independent validation.
//!
//! VANILLA (all cases): `server/network/ServerGamePacketListenerImpl.java`.
//! An accepted position change sets `clientIsFloating = oyDist >= -0.03125
//! && !playerStandsOnSomething && !isSpectator && !server.allowFlight() &&
//! !abilities.mayfly && !hasEffect(LEVITATION) && !isFallFlying &&
//! !isAutoSpinAttack && noBlocksAround(player)`, where
//! `playerStandsOnSomething` is `verticalCollisionBelow` from before the
//! move and `noBlocksAround` requires every block in
//! `getBoundingBox().inflate(0.0625D).expandTowards(0, -0.55D, 0)`
//! (`LevelReader.findBlocksIn`: `BlockPos.containing` of both corners) to be
//! air. `tickPlayer` then, once per player tick while floating (and not
//! sleeping, riding or dead), disconnects with
//! `multiplayer.disconnect.flying` when `++aboveGroundTickCount >
//! getMaximumFlyingTicks(player)` = `ceil(80 * max(0.08 / getGravity(), 1))`
//! (`Integer.MAX_VALUE` below a gravity of 1.0E-5). Vehicles use the same
//! rule in `handleMoveVehicle` (`clientVehicleIsFloating`, no effect or
//! ability exemptions; `isFlyingVehicle` and no-gravity are) with their own
//! gravity (`AbstractBoat.getDefaultGravity` 0.04 → 160 ticks).
//!
//! PATH used by every case: move 1 lifts the player off the ground (its
//! `verticalCollisionBelow` still comes from the grounded tick, so it does
//! not float yet); the next player tick's travel moves the airborne player
//! without a collision below; move 2 at the same position starts floating.
//! No further packets are sent, so the state stays constant and the kick
//! lands on the 81st (resp. `max + 1`-th) player tick after move 2.

use super::edge_move_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Spec};

const MOVER: &str = "Mover";
const FLYING: &str = "multiplayer.disconnect.flying";

#[derive(Clone, Copy, Debug)]
enum Setup {
    Plain,
    SlowFalling,
    Levitation,
    Creative,
    Gravity(f64),
}

async fn apply(b: &Backend, m: &Client, setup: Setup) {
    match setup {
        Setup::Plain => {}
        Setup::SlowFalling => give_effect(b, m, MOVER, "slow_falling", 0, 60).await,
        Setup::Levitation => give_effect(b, m, MOVER, "levitation", 0, 60).await,
        Setup::Creative => set_mode(b, m, MOVER, "creative").await,
        Setup::Gravity(g) => {
            op_setup(
                b,
                m,
                &format!("attribute {MOVER} minecraft:gravity base set {g:?}"),
                "The base value for attribute",
                "commands.attribute.base_value.set.success[",
            )
            .await
        }
    }
    place(b, m, MOVER, BASE).await;
}

/// Lifts the player to `y`, starts floating, and returns the disconnect
/// keys seen after `quiet` ticks and after one more tick.
async fn float_at(
    b: &Backend,
    m: &Client,
    y: f64,
    quiet_ticks: u64,
) -> (Vec<String>, Vec<String>, String) {
    let at = [X0, y, Z0];
    begin_exact(b).await;
    send_exact(b, m, mv(at, false)).await;
    ticks_exact(b, 1).await;
    let mark = m.mark();
    send_exact(b, m, mv(at, false)).await;
    ticks_exact(b, quiet_ticks).await;
    settle_exact(b).await;
    let before = disconnects(&m.events_since(mark));
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    (before, disconnects(&ev), quiet(&ev))
}

/// VANILLA: see module docs.
/// EXPECT: hovering 3 blocks up: still connected after `max` player ticks,
///   `multiplayer.disconnect.flying` on tick `max + 1`; exempt setups are
///   still connected after `max + 1` ticks (`max` = 80 there).
///   Plain and slow falling (only `getEffectiveGravity` changes, not
///   `getGravity`): 80/81. Gravity 0.16: `max(0.5, 1)` keeps 80. Gravity
///   0.04: 160/161. Levitation, creative (`mayfly`) and gravity 0: never.
/// DETECTS: off-by-one kick tick, counting from the first lift, missing or
///   extra exemptions, ignoring the gravity attribute.
async fn hover(b: &Backend, setup: Setup, max: Option<u64>) {
    let m = joined_at(b, MOVER, BASE).await;
    apply(b, &m, setup).await;
    let quiet_ticks = max.unwrap_or(80);
    let (before, after, ctx) = float_at(b, &m, Y0 + 3.0, quiet_ticks).await;
    assert!(
        before.is_empty(),
        "{setup:?}: no kick within {quiet_ticks} floating ticks, got {before:?}:\n{ctx}"
    );
    match max {
        Some(n) => assert_eq!(
            after,
            [FLYING],
            "{setup:?}: vanilla kicks on floating tick {} exactly:\n{ctx}",
            n + 1
        ),
        None => {
            assert!(after.is_empty(), "{setup:?}: vanilla never kicks:\n{ctx}");
            m.assert_healthy();
        }
    }
}

/// `noBlocksAround` lower edge for a player at height `y` above the column
/// (0, *, 0): `((y - 0.0625D) + -0.55D)`, floored by `BlockPos.containing`.
fn box_floor_clear(y: f64) -> bool {
    ((y - 0.0625) + -0.55).floor() >= 64.0
}

/// VANILLA: `noBlocksAround` (see module docs). The grass block at y 63 is
///   inside the inflated, downward-extended box while `floor(y - 0.0625 -
///   0.55) <= 63`.
/// EXPECT: hovering at the first double height where the box clears the
///   grass: kicked on tick 81; one double lower: still connected after 81.
/// WHY: boundary computed with vanilla's double arithmetic.
/// DETECTS: a different proximity margin or rounding.
async fn near_ground(b: &Backend, clear: bool) {
    let m = joined_at(b, MOVER, BASE).await;
    let bound = first_true(64.0, 66.0, box_floor_clear);
    let y = if clear { bound } else { bound.next_down() };
    let (before, after, ctx) = float_at(b, &m, y, 80).await;
    assert!(
        before.is_empty(),
        "no kick within 80 ticks at y {y}:\n{ctx}"
    );
    if clear {
        assert_eq!(
            after,
            [FLYING],
            "box clear of the ground at y {y}: kick on tick 81:\n{ctx}"
        );
    } else {
        assert!(
            after.is_empty(),
            "grass inside the box at y {y}: not floating:\n{ctx}"
        );
        m.assert_healthy();
    }
}

/// VANILLA: `handleMoveVehicle` sets `clientVehicleIsFloating` like the player
///   rule (`vehicleRestsOnSomething` from before the move); `tickPlayer`
///   counts it while the player controls `lastVehicle`
///   (`AbstractBoat.getControllingPassenger` is the first player passenger);
///   `getMaximumFlyingTicks(boat)` = `ceil(80 * 0.08 / 0.04)` = 160. A
///   player-controlled boat is not simulated on the server
///   (`AbstractBoat.tick`: not `isLocalInstanceAuthoritative`), so it stays.
/// EXPECT: a boat lifted 3 blocks: connected after 160 ticks, kicked with
///   `multiplayer.disconnect.flying` on tick 161.
/// DETECTS: no vehicle floating check, the player's 80-tick limit for
///   vehicles, ignoring vehicle gravity.
async fn boat_hover(b: &Backend) {
    let m = joined_at(b, MOVER, BASE).await;
    let boat = summon(b, &m, &m, "oak_boat", [X0, Y0, Z0 + 2.0], "").await;
    b.tick(3).await;
    mount(b, &m, boat).await;
    let at = {
        let p = seen_pos(&m, boat);
        [p[0], p[1] + 3.0, p[2]]
    };
    begin_exact(b).await;
    send_exact(b, &m, vec![move_vehicle(at, 0.0, 0.0, false)]).await;
    ticks_exact(b, 1).await;
    let mark = m.mark();
    send_exact(b, &m, vec![move_vehicle(at, 0.0, 0.0, false)]).await;
    ticks_exact(b, 160).await;
    settle_exact(b).await;
    let before = disconnects(&m.events_since(mark));
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = m.events_since(mark);
    assert!(
        vehicle_corrections(&ev).is_empty(),
        "PRECONDITION: the lifted boat was accepted:\n{}",
        quiet(&ev)
    );
    assert!(
        before.is_empty(),
        "boat: no kick within 160 ticks:\n{}",
        quiet(&ev)
    );
    assert_eq!(
        disconnects(&ev),
        [FLYING],
        "boat floating: kick on tick 161:\n{}",
        quiet(&ev)
    );
}

dual! {
    hovering_player_kicked_on_tick_81_not_80 / stock_hovering_player_kicked_on_tick_81_not_80 => hover(Setup::Plain, Some(80));
    slow_falling_does_not_exempt_from_float_kick / stock_slow_falling_does_not_exempt_from_float_kick => hover(Setup::SlowFalling, Some(80));
    levitation_exempts_from_float_kick / stock_levitation_exempts_from_float_kick => hover(Setup::Levitation, None);
    creative_mayfly_exempts_from_float_kick / stock_creative_mayfly_exempts_from_float_kick => hover(Setup::Creative, None);
    half_gravity_doubles_float_limit_to_160 / stock_half_gravity_doubles_float_limit_to_160 => hover(Setup::Gravity(0.04), Some(160));
    double_gravity_keeps_float_limit_80 / stock_double_gravity_keeps_float_limit_80 => hover(Setup::Gravity(0.16), Some(80));
    zero_gravity_never_float_kicked / stock_zero_gravity_never_float_kicked => hover(Setup::Gravity(0.0), None);
    hover_box_just_clear_of_ground_is_floating / stock_hover_box_just_clear_of_ground_is_floating => near_ground(true);
    hover_box_one_double_lower_touches_ground / stock_hover_box_one_double_lower_touches_ground => near_ground(false);
    lifted_boat_kicked_on_tick_161 / stock_lifted_boat_kicked_on_tick_161 => boat_hover();
}

#[test]
fn edge_move_float_bounds_self_check() {
    let y = first_true(64.0, 66.0, box_floor_clear);
    assert!(box_floor_clear(y) && !box_floor_clear(y.next_down()));
    assert!((y - 64.6125).abs() < 1e-12, "{y}");
}
