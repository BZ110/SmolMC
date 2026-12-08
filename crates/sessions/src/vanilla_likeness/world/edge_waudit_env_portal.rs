//! Nether → overworld exit-portal search square: radius 128 (the
//! overworld-side boundary left open by `edge_dims_travel.rs`, which covers
//! the Nether-side 16/17 pair). Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `world/level/block/NetherPortalBlock.java` `getPortalDestination`:
//!   approximate exit = border-clamped `(x * scale, y, z * scale)` with
//!   scale = nether 8 / overworld 1 = 8 when leaving the Nether;
//!   `getExitPortal` → `PortalForcer.findClosestPortalPosition(exit,
//!   toNether = false, border)`; none → `createPortal(exit, axis)`.
//! - `world/level/portal/PortalForcer.java` `findClosestPortalPosition`:
//!   radius `toNether ? 16 : 128` (`OVERWORLD_PORTAL_RADIUS`),
//!   `PoiManager.getInSquare`: `|x - cx| <= radius && |z - cz| <= radius`
//!   over nether-portal POIs; closest by `distSqr`, then lowest y.
//! - Relative position in the portal (`PortalShape.getRelativePosition`,
//!   `createDimensionTransition`): entering the Nether portal with interior
//!   (3..4, 64..66, 2) at (3.5, 64, 2.5) maps to exit min + (0.5, 0, 0.5)
//!   (`edge_dims_travel` `found_exit` derivation).
//! - `createPortal`: on the flat overworld the origin column hosts a full
//!   frame at distance 0, so the new portal's interior bottom-left is the
//!   origin (as in `edge_dims_travel::created_exit`).
//!
//! ENVIRONMENT: overworld chunks x 144..175, z 0..31 force-loaded; a lit
//! overworld portal whose interior bottom-left is (`inner_x`, 64, 20)
//! (axis x, 2 x 3); the Nether working area of `nether_area` with a lit
//! portal at (3, 64, 2). The creative player (`players_nether_portal_
//! creative_delay` 0) is moved to the Nether with `execute in ... tp` and
//! walks into the portal at (3.5, 64, 2.5): approximate exit (28, 64, 20).
//! SmolMC has no Nether: it stops at the first operator command.

use super::edge_dims_support::{
    Axis, Rig, arrive, from_first, healthy, lit_portal, nether_area, portal_state,
};
use super::edge_waudit_env_support::{player_time, positions};
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const NAME: &str = "Portal128";
const NETHER: &str = "minecraft:the_nether";

macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let mut r = Rig::smolmc(Spec::survival(), stringify!($smol)).await;
            $scenario(&mut r $(, $arg)*).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let mut r = Rig::stock("smolmc-flat").await;
            $scenario(&mut r $(, $arg)*).await;
        }
    )*};
}

fn walk(c: &Client, pos: [f64; 3]) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-9)
}

/// VANILLA: module docs (square radius 128 around (28, 64, 20) when
///   leaving the Nether; inclusive bound).
/// EXPECT: with the only overworld portal at interior x 156..157 (nearest
///   POI dx = 128) the player arrives in it at (156.5, 64.0, 20.5); with
///   it at x 157..158 (nearest dx = 129) it is not found and a new portal
///   is created at the origin: arrival (28.5, 64.0, 20.5) and
///   `nether_portal[axis=x]` at (28..29, 64..66, 20).
/// DETECTS: the Nether radius (16) used for the overworld, an exclusive or
///   Euclidean bound, a radius larger than 128.
async fn search_square(r: &mut Rig, inner_x: i32, found: bool) {
    let c = r.join(NAME).await;
    r.admin(
        &c,
        "forceload add 144 0 175 31",
        "force loaded",
        "commands.forceload.added",
    )
    .await;
    lit_portal(r, &c, None, [inner_x, 64, 20], Axis::X, None).await;
    nether_area(r, &c).await;
    lit_portal(r, &c, Some(NETHER), [3, 64, 2], Axis::X, None).await;
    r.game_mode(&c, NAME, "creative").await;
    let m = c.mark();
    r.admin(
        &c,
        &format!("execute in {NETHER} run tp {NAME} 3.5 64 0.5 0 0"),
        "Teleported",
        "commands.teleport.success.location.single",
    )
    .await;
    arrive(r, &c, m, NETHER, [3, 63, 2], 200).await;
    let st = c.st().block([3, 64, 2]);
    assert_eq!(
        st,
        Some(portal_state(Axis::X)),
        "PRECONDITION: Nether portal lit"
    );
    player_time(r.b(), 20).await;
    let m = c.mark();
    walk(&c, [3.5, 64.0, 2.5]);
    r.b().quiet().await;
    let probe = if found {
        [inner_x, 63, 20]
    } else {
        [28, 63, 20]
    };
    arrive(r, &c, m, "minecraft:overworld", probe, 300).await;
    r.b().tick(2).await;
    let ev = c.events_since(m);
    let after = from_first(&ev, vanilla::play_cb::RESPAWN);
    let arrival = positions(&after)
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no PlayerPosition after the Respawn:\n{}", fmt_events(&ev)));
    if found {
        let want = [f64::from(inner_x) + 0.5, 64.0, 20.5];
        assert!(
            close(arrival.0, want),
            "portal at dx 128 must be reused: arrival {:?}, want {want:?}",
            arrival.0
        );
    } else {
        assert!(
            close(arrival.0, [28.5, 64.0, 20.5]),
            "portal at dx 129 is outside the square: a new portal at (28, 64, 20) expected, arrival {:?}",
            arrival.0
        );
        let portal = portal_state(Axis::X);
        let st = c.st();
        for y in 64..=66 {
            for x in [28, 29] {
                assert_eq!(
                    st.block([x, y, 20]),
                    Some(portal),
                    "new portal block ({x}, {y}, 20)"
                );
            }
        }
    }
    healthy(&c);
}

dual! {
    edge_waudit_env_portal_overworld_square_128_found / edge_waudit_env_portal_overworld_square_128_found_stock
        => search_square(156, true);
    edge_waudit_env_portal_overworld_square_129_creates / edge_waudit_env_portal_overworld_square_129_creates_stock
        => search_square(157, false);
}
