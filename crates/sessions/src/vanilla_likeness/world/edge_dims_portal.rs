//! Nether portal creation (frame sizes, axis, ignition sources, frame
//! breaking, portal dimensions). Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/item/FlintAndSteelItem.java` `useOn`: fire goes to
//!   `clickedPos.relative(face)` when `BaseFireBlock.canBePlacedAt`
//!   (`setBlock(..., 11)`).
//! - `world/level/block/BaseFireBlock.java` `onPlace`: in the overworld or
//!   the Nether (`inPortalDimension`) a fire that finds an empty portal
//!   shape (`PortalShape.findEmptyPortalShape(level, pos, Axis.X)`, X
//!   first, then Z) calls `createPortalBlocks` instead of staying fire.
//! - `world/level/portal/PortalShape.java`: frame blocks are the
//!   `#nether_portal_frame` tag (obsidian); interior width 2..21
//!   (`getDistanceUntilEdgeAboveFrame` looks at most 21 blocks for the far
//!   side, so a 22-wide interior is width 0), height 3..21
//!   (`getDistanceUntilTop` stops at 21 and `hasTopFrame` needs the frame
//!   right above), every interior block must have frame below (bottom row)
//!   and the side columns; corners are never read. `createPortalBlocks`
//!   sets `nether_portal[axis]` with flags 18 on every interior block.
//! - `world/level/block/NetherPortalBlock.java` `updateShape`: a portal
//!   block whose same-axis or vertical neighbour changes and whose shape
//!   is no longer complete turns into air (the removal cascades).
//!
//! Layout: the frame stands on the `smolmc-flat` ground (its bottom row
//! replaces grass at y = 63), interior bottom-left at (3, 64, 3); the
//! player stays at the spawn (0.5, 64, 0.5) in survival and clicks the top
//! face of the bottom frame block (3, 63, 3).
use super::edge_dims_support::*;
use crate::vanilla_likeness::harness::{Client, Spec};
use crate::vanilla_likeness::vanilla;

const F: &str = "DimsFrame";
const INNER: [i32; 3] = [3, 64, 3];
const FLOOR: [i32; 3] = [3, 63, 3];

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

/// Every interior block of the frame, with what it must hold.
fn assert_interior(c: &Client, axis: Axis, w: i32, h: i32, want: i32, what: &str) {
    let st = c.st();
    let bad: Vec<([i32; 3], String)> = interior(INNER, axis, w, h)
        .into_iter()
        .filter_map(|p| {
            let got = st.block(p).unwrap_or(-1);
            (got != want).then(|| (p, vanilla::describe_state(got)))
        })
        .collect();
    assert!(
        bad.is_empty(),
        "{what}: {} of {} interior blocks are not {}: {bad:?}",
        bad.len(),
        w * h,
        vanilla::describe_state(want)
    );
}

/// VANILLA: module docs.
/// EXPECT: flint and steel on the frame floor of a `w` x `h` interior
///   frame along `axis` (`corners`: corner blocks present) turns every
///   interior block into `nether_portal[axis=<axis>]` when `lights`;
///   otherwise the clicked cell holds a plain fire (`fire` default state:
///   age 0, no sides, `FireBlock.getStateForPlacement` next to
///   non-flammable obsidian) and no interior block is a portal.
/// WHY: boundary pairs 2/1 (width), 3/2 (height), 21/22 (both), both axes,
///   with and without corners.
/// DETECTS: wrong size limits, a portal lit on the wrong axis, corners
///   required, partial portals, a portal lit by an invalid frame.
async fn ignite(r: &mut Rig, axis: Axis, w: i32, h: i32, corners: bool, lights: bool) {
    let c = r.join(F).await;
    frame(r, &c, None, INNER, axis, w, h, corners).await;
    r.b().quiet().await;
    r.b().tick(1).await;
    assert_interior(&c, axis, w, h, 0, "PRECONDITION: empty frame");
    flint(r, &c, F, FLOOR, 1).await;
    if lights {
        let want = portal_state(axis);
        let cells = interior(INNER, axis, w, h);
        r.wait(&c, 5, "portal blocks", move |st| {
            cells.iter().all(|p| st.block(*p) == Some(want))
        })
        .await;
        assert_interior(&c, axis, w, h, want, "lit portal");
    } else {
        let fire = vanilla::default_state("fire");
        r.wait(&c, 5, "fire placed", move |st| {
            st.block(INNER) == Some(fire)
        })
        .await;
        let portal = portal_state(axis);
        let st = c.st();
        let lit: Vec<[i32; 3]> = interior(INNER, axis, w, h)
            .into_iter()
            .filter(|p| st.block(*p) == Some(portal))
            .collect();
        assert!(
            lit.is_empty(),
            "invalid frame produced portal blocks at {lit:?}"
        );
        assert_eq!(
            st.block(INNER),
            Some(fire),
            "plain fire at the clicked cell"
        );
    }
    healthy(&c);
}

/// VANILLA: module docs (`BaseFireBlock.onPlace` runs for any fire
///   placement, here `/setblock ... fire`).
/// EXPECT: a fire block set inside a valid 2 x 3 frame lights the portal
///   (6 `nether_portal[axis=x]`).
/// DETECTS: portals lit only by the flint-and-steel item path.
async fn fire_block_lights(r: &mut Rig) {
    let c = r.join(F).await;
    frame(r, &c, None, INNER, Axis::X, 2, 3, true).await;
    r.setblock(&c, None, INNER, "fire", &[]).await;
    let want = portal_state(Axis::X);
    let cells = interior(INNER, Axis::X, 2, 3);
    r.wait(&c, 5, "portal blocks", move |st| {
        cells.iter().all(|p| st.block(*p) == Some(want))
    })
    .await;
    assert_interior(&c, Axis::X, 2, 3, want, "portal lit by a fire block");
    healthy(&c);
}

/// VANILLA: module docs (`NetherPortalBlock.updateShape`).
/// EXPECT: replacing the left side frame block (2, 65, 3) of a lit 2 x 3
///   portal with air turns all 6 portal blocks into air.
/// DETECTS: portals that survive a broken frame, partial removal.
async fn broken_frame_removes_portal(r: &mut Rig) {
    let c = r.join(F).await;
    frame(r, &c, None, INNER, Axis::X, 2, 3, true).await;
    flint(r, &c, F, FLOOR, 1).await;
    let want = portal_state(Axis::X);
    let cells = interior(INNER, Axis::X, 2, 3);
    let lit = cells.clone();
    r.wait(&c, 5, "PRECONDITION: portal lit", move |st| {
        lit.iter().all(|p| st.block(*p) == Some(want))
    })
    .await;
    r.setblock(&c, None, [2, 65, 3], "air", &[]).await;
    r.wait(&c, 5, "portal removed", move |st| {
        cells.iter().all(|p| st.block(*p) == Some(0))
    })
    .await;
    assert_interior(&c, Axis::X, 2, 3, 0, "portal after breaking the frame");
    healthy(&c);
}

async fn min_2x3(r: &mut Rig) {
    ignite(r, Axis::X, 2, 3, true, true).await;
}
async fn narrow_1x3(r: &mut Rig) {
    ignite(r, Axis::X, 1, 3, true, false).await;
}
async fn short_2x2(r: &mut Rig) {
    ignite(r, Axis::X, 2, 2, true, false).await;
}
async fn max_21x21(r: &mut Rig) {
    ignite(r, Axis::X, 21, 21, true, true).await;
}
async fn wide_22x3(r: &mut Rig) {
    ignite(r, Axis::X, 22, 3, true, false).await;
}
async fn tall_2x22(r: &mut Rig) {
    ignite(r, Axis::X, 2, 22, true, false).await;
}
async fn axis_z(r: &mut Rig) {
    ignite(r, Axis::Z, 2, 3, true, true).await;
}
async fn cornerless(r: &mut Rig) {
    ignite(r, Axis::X, 3, 4, false, true).await;
}

dual! {
    portal_minimum_2x3_interior_lights / stock_portal_minimum_2x3_interior_lights => min_2x3();
    portal_1_wide_interior_places_fire_only / stock_portal_1_wide_interior_places_fire_only => narrow_1x3();
    portal_2_high_interior_places_fire_only / stock_portal_2_high_interior_places_fire_only => short_2x2();
    portal_maximum_21x21_interior_lights / stock_portal_maximum_21x21_interior_lights => max_21x21();
    portal_22_wide_interior_places_fire_only / stock_portal_22_wide_interior_places_fire_only => wide_22x3();
    portal_22_high_interior_places_fire_only / stock_portal_22_high_interior_places_fire_only => tall_2x22();
    portal_z_axis_frame_lights_with_axis_z / stock_portal_z_axis_frame_lights_with_axis_z => axis_z();
    portal_frame_without_corners_lights / stock_portal_frame_without_corners_lights => cornerless();
    portal_lit_by_fire_block_placement / stock_portal_lit_by_fire_block_placement => fire_block_lights();
    portal_frame_break_removes_all_portal_blocks / stock_portal_frame_break_removes_all_portal_blocks => broken_frame_removes_portal();
}
