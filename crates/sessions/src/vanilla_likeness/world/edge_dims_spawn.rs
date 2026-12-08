//! First-join spawn placement. Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/network/config/PrepareSpawnTask.java` `start`: a player with
//!   no saved position spawns at `PlayerSpawnFinder.findSpawn(level,
//!   respawnData.pos())` with angle `(respawnData.yaw(), respawnData.pitch())`.
//! - `server/level/PlayerSpawnFinder.java`: radius = `max(0,
//!   respawn_radius)` (default 10, `GameRules.RESPAWN_RADIUS`), clipped to
//!   the distance to the world border; candidates are the
//!   `(2r + 1)^2` columns around the suggestion (at most 1024), visited
//!   from a random offset with a coprime stride. A candidate column is
//!   valid when `getLevelRespawnPos` finds, scanning down from
//!   `MOTION_BLOCKING + 1`, a block with a full top face before any fluid,
//!   not under a fluid surface (`WORLD_SURFACE <= MOTION_BLOCKING` and
//!   `WORLD_SURFACE > OCEAN_FLOOR` rejects the column), and the player box
//!   there is free of collisions and liquid. The suggestion's own y is not
//!   used for a valid column. When no candidate is valid, the last try is
//!   `fixupSpawnHeight(suggestion)`: move up while the box collides or
//!   touches liquid, then down while it is free, then one up.
//!   Results are `Vec3.atBottomCenterOf` (block centre, feet on the block).
//! - `server/commands/SetWorldSpawnCommand.java`: `setworldspawn <pos>
//!   <yaw pitch>` stores `LevelData.RespawnData.of` (yaw
//!   `Mth.wrapDegrees`, pitch clamped to [-90, 90]); `PlayerList
//!   .sendLevelInfo` sends it as `ClientboundSetDefaultSpawnPositionPacket`.
//!
//! The scenarios use the `smolmc-flat` surface (grass at y = 63) and check
//! it as a precondition.
use super::edge_dims_support::*;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "DimsOp";
const NEW: &str = "DimsNew";

macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident;)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let mut r = Rig::smolmc(Spec::survival(), stringify!($smol)).await;
            $scenario(&mut r).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let mut r = Rig::stock("smolmc-flat").await;
            $scenario(&mut r).await;
        }
    )*};
}

async fn setworldspawn(r: &Rig, op: &Client, pos: [i32; 3], rot: (f32, f32)) {
    r.admin(
        op,
        &format!(
            "setworldspawn {} {} {} {} {}",
            pos[0], pos[1], pos[2], rot.0, rot.1
        ),
        "Set the world spawn point to",
        "commands.setworldspawn.success",
    )
    .await;
}

/// PRECONDITION: the `smolmc-flat` column at (x, z): grass at 63, air above.
fn flat_column(op: &Client, x: i32, z: i32) {
    let st = op.st();
    assert_eq!(
        st.block([x, 63, z]),
        Some(vanilla::default_state("grass_block")),
        "PRECONDITION: grass at ({x}, 63, {z})"
    );
    for y in 64..=67 {
        assert_eq!(
            st.block([x, y, z]),
            Some(0),
            "PRECONDITION: air at ({x}, {y}, {z})"
        );
    }
}

/// The new player's first PlayerPosition and the DefaultSpawn it got.
fn first_join(c: &Client) -> (([f64; 3], f32, f32, i32), (String, [i32; 3], f32, f32)) {
    let ev = c.events_since(0);
    let pos = positions(&ev)
        .first()
        .copied()
        .unwrap_or_else(|| panic!("no PlayerPosition:\n{}", fmt_events(&ev)));
    let spawn = last_default_spawn(&ev)
        .unwrap_or_else(|| panic!("no SetDefaultSpawnPosition:\n{}", fmt_events(&ev)));
    (pos, spawn)
}

/// VANILLA: module docs. Radius 0: the only candidate is the suggestion's
///   column (3, -2); `getLevelRespawnPos` returns the block above the grass
///   (y = 64) whatever the suggestion's y (80); the angle is the
///   `RespawnData` yaw `wrapDegrees(270) = -90` and pitch 30.
/// EXPECT: `/setworldspawn 3 80 -2 270 30`, then a new player's first
///   PlayerPosition is exactly (3.5, 64.0, -1.5), yaw -90, pitch 30,
///   absolute; its SetDefaultSpawnPosition is (overworld, (3, 80, -2),
///   -90, 30).
/// DETECTS: spawning at the suggestion's y (in the air), off-centre
///   spawns, the world spawn angle ignored or unwrapped.
async fn radius_zero_surface_and_angle(r: &mut Rig) {
    let op = r.join(OP).await;
    flat_column(&op, 3, -2);
    respawn_radius(r, &op, 0).await;
    setworldspawn(r, &op, [3, 80, -2], (270.0, 30.0)).await;
    let c = r.join(NEW).await;
    let (pos, spawn) = first_join(&c);
    assert_eq!(
        pos,
        ([3.5, 64.0, -1.5], -90.0, 30.0, 0),
        "first-join position and rotation"
    );
    assert_eq!(
        spawn,
        ("minecraft:overworld".to_owned(), [3, 80, -2], -90.0, 30.0),
        "SetDefaultSpawnPosition"
    );
    healthy(&c);
}

/// VANILLA: module docs. A 2-block stone pillar at (3, 64..65, -2) raises
///   `MOTION_BLOCKING` to 66; the scan from 67 down finds the stone's full
///   top face at 65, so the spawn is y = 66 (box free above).
/// EXPECT: radius 0, world spawn (3, 64, -2), pillar: the new player's first
///   PlayerPosition is (3.5, 66.0, -1.5).
/// DETECTS: spawning inside the pillar or beside it.
async fn radius_zero_on_pillar(r: &mut Rig) {
    let op = r.join(OP).await;
    flat_column(&op, 3, -2);
    respawn_radius(r, &op, 0).await;
    setworldspawn(r, &op, [3, 64, -2], (0.0, 0.0)).await;
    r.fill(&op, None, [3, 64, -2], [3, 65, -2], "stone", &[])
        .await;
    let c = r.join(NEW).await;
    let (pos, _) = first_join(&c);
    assert_eq!(pos.0, [3.5, 66.0, -1.5], "spawn on top of the pillar");
    healthy(&c);
}

/// VANILLA: module docs. A water source at (3, 64, -2): `MOTION_BLOCKING`
///   counts fluids (65), `WORLD_SURFACE` is 65 and `OCEAN_FLOOR` (no
///   fluids) 64, so the column is rejected; with radius 0 the fallback
///   `fixupSpawnHeight((3, 80, -2))` moves down through air until the box
///   touches the water at 64, then one up.
/// EXPECT: the new player's first PlayerPosition is (3.5, 65.0, -1.5).
/// DETECTS: spawning inside the water, at the suggestion's y, or below the
///   surface.
async fn radius_zero_over_water(r: &mut Rig) {
    let op = r.join(OP).await;
    flat_column(&op, 3, -2);
    respawn_radius(r, &op, 0).await;
    setworldspawn(r, &op, [3, 80, -2], (0.0, 0.0)).await;
    r.setblock(&op, None, [3, 64, -2], "water", &[]).await;
    let c = r.join(NEW).await;
    let (pos, _) = first_join(&c);
    assert_eq!(pos.0, [3.5, 65.0, -1.5], "spawn above the water surface");
    healthy(&c);
}

/// VANILLA: module docs, default `respawn_radius` 10: candidates are the
///   21 x 21 columns around the world spawn (0, 64, 0); every flat column
///   is valid, so the first (random) candidate is used.
/// EXPECT: a new player spawns at (x + 0.5, 64.0, z + 0.5) with integer x,
///   z in [-10, 10]; SetDefaultSpawnPosition is (overworld, (0, 64, 0), 0,
///   0).
/// WHY: the random offset only picks which column; the bounds hold for
///   every seed.
/// DETECTS: a search radius beyond 10, off-centre (non block-centred)
///   coordinates, spawning above or below the surface. (Always using the
///   exact spawn column is inside the bounds and not detected here.)
/// LIMITS: stock: the reference script sets the radius to 0, so the
///   scenario restores the vanilla default 10; SmolMC runs with its
///   default.
async fn default_radius_bounds(r: &mut Rig) {
    let op = r.join(OP).await;
    if r.is_stock() {
        respawn_radius(r, &op, 10).await;
    }
    let c = r.join(NEW).await;
    let (pos, spawn) = first_join(&c);
    let [x, y, z] = pos.0;
    let ok = |v: f64| (v - 0.5).fract() == 0.0 && (-10.0..=10.0).contains(&(v - 0.5));
    assert!(
        ok(x) && ok(z) && y == 64.0,
        "first-join position {:?} outside the radius-10 square around (0, 64, 0)",
        pos.0
    );
    assert_eq!(
        spawn,
        ("minecraft:overworld".to_owned(), [0, 64, 0], 0.0, 0.0),
        "SetDefaultSpawnPosition"
    );
    healthy(&c);
}

dual! {
    first_join_radius_zero_uses_surface_and_world_spawn_angle / stock_first_join_radius_zero_uses_surface_and_world_spawn_angle => radius_zero_surface_and_angle;
    first_join_radius_zero_lands_on_top_of_pillar / stock_first_join_radius_zero_lands_on_top_of_pillar => radius_zero_on_pillar;
    first_join_radius_zero_over_water_uses_fixup_height / stock_first_join_radius_zero_over_water_uses_fixup_height => radius_zero_over_water;
    first_join_default_radius_stays_in_21_square / stock_first_join_default_radius_stays_in_21_square => default_radius_bounds;
}
