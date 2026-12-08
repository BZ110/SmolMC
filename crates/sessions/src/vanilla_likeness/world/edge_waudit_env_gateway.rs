//! End gateways (`end_gateway` + `TheEndGatewayBlockEntity`): exact and
//! searched exits, no exit outside the End, the gateway cooldown, the
//! periodic attention beam, and a gateway in the End that creates its own
//! linked exit gateway. Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `world/level/block/EndGatewayBlock.java` `entityInside`: if
//!   `canUsePortal(false)` and the block entity `!isCoolingDown()`:
//!   `entity.setAsInsidePortal(this, pos)` then
//!   `TheEndGatewayBlockEntity.triggerCooldown` (cooldown 40 and
//!   `level.blockEvent(pos, END_GATEWAY, 1, 0)`). `getPortalDestination`:
//!   `getPortalPosition` → `TeleportTransition(currentLevel, pos, ZERO, 0,
//!   0, Relative.union(DELTA, ROTATION), PLACE_PORTAL_TICKET)`; null → no
//!   teleport. `Portal.getPortalTransitionTime` = 0, so `Entity
//!   .handlePortal` teleports in the next player tick (`PortalProcessor`).
//! - `world/level/block/entity/TheEndGatewayBlockEntity.java`:
//!   `loadAdditional` reads `Age` (long), `exit_portal` (`BlockPos.CODEC`,
//!   int array) and `ExactTeleport`; `getPortalPosition`: with no exit and
//!   the level being the End → `findOrCreateValidTeleportPos`, `above(10)`,
//!   `spawnGatewayPortal(.., EndGatewayFeature.knownExit(entry, false))`
//!   and `setExitPosition(pos, exactTeleport)`; then `exactTeleport ?
//!   exitPortal : findExitPosition(exitPortal)` and `Vec3.atBottomCenterOf`;
//!   no exit outside the End → null. `findExitPosition` =
//!   `findTallestBlock(exitPortal + (0, 2, 0), 5, false).above()`:
//!   columns xd, zd in -5..5 except (0, 0), each scanned from `maxY` down
//!   to above the best y so far, first `isCollisionShapeFullBlock` that is
//!   not bedrock wins; nothing found → the start position.
//!   `findExitPortalXZPosTentative`: from `normalize(x, 0, z) * 1024` step
//!   back 16 blocks while the chunk is non-empty (at most 16 times), then
//!   forward while empty (at most 16 times); the exit is then within
//!   `findTallestBlock(.., 16, true)` of that chunk's spawn spot (or of the
//!   island placed at y 75). `portalTick` (every running level tick):
//!   `++age`; cooling down → `--teleportCooldown`, else `age % 2400 == 0` →
//!   `triggerCooldown`.
//! - `server/level/ServerLevel.java` `tick`: `runBlockEvents` (broadcast
//!   `ClientboundBlockEventPacket` within 64 blocks) runs before the
//!   entity and block-entity phases, so a block event queued by a block
//!   entity in tick k is sent in tick k + 1; frozen levels (`tick freeze`)
//!   run neither, while players keep ticking.
//! - TRAP (entry beam is lost): `Entity.checkInsideBlocks` calls
//!   `entityInside` with the position object yielded by
//!   `BlockGetter.forEachBlockIntersectedBetween` (`BlockPos.betweenClosed` /
//!   `betweenCornersInDirection` reuse one `MutableBlockPos`).
//!   `setAsInsidePortal` copies it (`pos.immutable()`), but
//!   `triggerCooldown` → `ServerLevel.blockEvent` stores the mutable object
//!   in `BlockEventData`; it has moved on by the time `runBlockEvents`
//!   checks `getBlockState(pos).is(END_GATEWAY)`, so `doBlockEvent` is false
//!   and no `ClientboundBlockEventPacket` is sent for an entity entering a
//!   gateway (the cooldown is still set). The periodic beam from
//!   `portalTick` passes the block entity's immutable position and is sent.
//!   Stock confirmed: no BlockEvent on entry, the beam arrives.
//! - `world/level/levelgen/feature/EndGatewayFeature.java` `place`:
//!   `end_gateway` at the origin with bedrock above/below in a plus shape.
//!
//! ENVIRONMENT (stock frozen by `Rig::stock`): overworld gateway at `GW`
//! (2, 64, 4) on the grass, player start (2.5, 64, 1.5), moved into the
//! gateway with a single move packet (frozen: no speed check). The
//! `/setblock` with block-entity NBT is an operator command, so SmolMC
//! stops at the operator gate.

use super::edge_dims_support::{Rig, arrive};
use super::edge_waudit_env_support::*;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const GW: [i32; 3] = [2, 64, 4];
const START: [f64; 3] = [2.5, 64.0, 1.5];
const INSIDE: [f64; 3] = [2.5, 64.0, 4.5];
const END: &str = "minecraft:the_end";
/// Bits of `Relative.union(DELTA, ROTATION)`: Y_ROT 3, X_ROT 4, DELTA_X 5,
/// DELTA_Y 6, DELTA_Z 7, ROTATE_DELTA 8.
const PORTAL_RELATIVES: i32 = (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6) | (1 << 7) | (1 << 8);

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

/// One move packet (+ tick end), no tick advanced.
fn walk(c: &Client, pos: [f64; 3]) {
    c.st().position = Some(pos);
    c.send_all(vec![out::move_pos(pos, true), out::client_tick_end()]);
}

/// `/setblock` of an `end_gateway` with block-entity NBT (operator).
async fn gateway(r: &Rig, op: &Client, dim: Option<&str>, p: [i32; 3], nbt: &str) {
    let cmd = format!(
        "{}setblock {} {} {} minecraft:end_gateway{nbt}",
        dim.map(|d| format!("execute in {d} run "))
            .unwrap_or_default(),
        p[0],
        p[1],
        p[2]
    );
    r.admin(
        op,
        &cmd,
        "Changed the block at",
        "commands.setblock.success",
    )
    .await;
}

fn close(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= 1e-9)
}

/// Joins `name` and places it at `START` (fixtures that may step a tick
/// happen before any gateway exists).
async fn setup(r: &Rig, name: &str) -> Client {
    let c = r.join(name).await;
    r.place(&c, name, START, Some((0.0, 0.0))).await;
    c
}

/// Walks `c` into the gateway and returns the gateway teleport (the first
/// PlayerPosition with the portal relative flags).
async fn enter(r: &Rig, c: &Client, to: [f64; 3], what: &str) -> ([f64; 3], f32, f32, i32) {
    let m = c.mark();
    walk(c, to);
    r.b().quiet().await;
    for _ in 0..60 {
        if positions(&c.events_since(m))
            .iter()
            .any(|p| p.3 == PORTAL_RELATIVES)
        {
            break;
        }
        player_time(r.b(), 1).await;
    }
    let ev = c.events_since(m);
    positions(&ev)
        .into_iter()
        .find(|p| p.3 == PORTAL_RELATIVES)
        .unwrap_or_else(|| panic!("{what}: no gateway teleport:\n{}", fmt_events(&ev)))
}

/// VANILLA: module docs (`ExactTeleport` → `atBottomCenterOf(exit_portal)`,
///   relatives DELTA ∪ ROTATION with yaw/pitch 0; the entry block event is
///   lost, see the TRAP in the module docs).
/// EXPECT: walking into a gateway `{exit_portal:[I;10,64,10],
///   ExactTeleport:1b}` gives PlayerPosition (10.5, 64.0, 10.5) (a search
///   would give (5.5, 64, 5.5), the first grass column), yaw 0,
///   pitch 0, relatives = DELTA ∪ ROTATION bits; during 5 stepped ticks
///   after the trip no BlockEvent for the gateway arrives.
/// DETECTS: a searched exit despite `ExactTeleport`, absolute rotation, a
///   beam event on entry that vanilla never delivers.
async fn exact_exit(r: &mut Rig) {
    let c = setup(r, "GateExact").await;
    gateway(
        r,
        &c,
        None,
        GW,
        "{exit_portal:[I;10,64,10],ExactTeleport:1b}",
    )
    .await;
    let m = c.mark();
    let (pos, yaw, pitch, rel) = enter(r, &c, INSIDE, "exact gateway").await;
    assert!(
        close(pos, [10.5, 64.0, 10.5]) && (yaw, pitch, rel) == (0.0, 0.0, PORTAL_RELATIVES),
        "gateway teleport {:?}, want ((10.5, 64, 10.5), 0, 0, {PORTAL_RELATIVES})",
        (pos, yaw, pitch, rel)
    );
    r.b().tick(5).await;
    let be = block_events(&c.events_since(m));
    assert!(
        be.is_empty(),
        "no BlockEvent expected after a gateway entry, got {be:?}"
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`findExitPosition`: tallest non-bedrock full block
///   within 5 of (10, 72, 10), centre column excluded, then `above()`).
/// EXPECT: exit_portal (10, 70, 10) without `ExactTeleport`; a stone
///   column at (10, 64..71, 10) (centre, ignored), a bedrock column at
///   (8, 64..69, 8) (bedrock, ignored), a stone column at (12, 64..66, 9);
///   the flat grass is at y 63 → the player lands at (12.5, 67.0, 9.5).
/// DETECTS: teleporting to the exit block itself, including the centre
///   column or bedrock, a wrong search radius.
async fn searched_exit(r: &mut Rig) {
    let c = setup(r, "GateSearch").await;
    r.fill(&c, None, [10, 64, 10], [10, 71, 10], "stone", &[])
        .await;
    r.fill(&c, None, [8, 64, 8], [8, 69, 8], "bedrock", &[])
        .await;
    r.fill(&c, None, [12, 64, 9], [12, 66, 9], "stone", &[])
        .await;
    gateway(r, &c, None, GW, "{exit_portal:[I;10,70,10]}").await;
    let (pos, ..) = enter(r, &c, INSIDE, "searched gateway").await;
    assert!(
        close(pos, [12.5, 67.0, 9.5]),
        "gateway exit {pos:?}, want (12.5, 67, 9.5)"
    );
    c.assert_healthy();
}

/// VANILLA: module docs (no `exit_portal` and not the End →
///   `getPortalPosition` null → `getPortalDestination` null → no teleport;
///   the entry block event is lost, see the TRAP).
/// EXPECT: standing in an overworld gateway without NBT for 20 player
///   ticks and 3 stepped ticks brings no PlayerPosition and no BlockEvent.
/// DETECTS: teleports from exit-less gateways outside the End (e.g. to the
///   origin or a searched position), a beam on entry.
async fn no_exit_outside_end(r: &mut Rig) {
    let c = setup(r, "GateNoExit").await;
    gateway(r, &c, None, GW, "").await;
    let m = c.mark();
    walk(&c, INSIDE);
    r.b().quiet().await;
    player_time(r.b(), 20).await;
    r.b().tick(3).await;
    let ev = c.events_since(m);
    assert!(
        positions(&ev).is_empty() && block_events(&ev).is_empty(),
        "no teleport and no BlockEvent expected:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (`triggerCooldown` sets 40; `entityInside` ignores
///   entities while cooling down; `portalTick` decrements once per running
///   level tick; frozen levels do not run it).
/// EXPECT: A uses an exact gateway; B then stands in it: no teleport during
///   30 player ticks of a frozen level nor after 39 stepped level ticks;
///   after the 40th B is teleported to (10.5, 64, 10.5).
/// DETECTS: no gateway cooldown, a cooldown counted in player ticks or
///   wall time, an off-by-one cooldown.
async fn cooldown_40(r: &mut Rig) {
    let a = setup(r, "GateFirst").await;
    let b2 = r.join("GateSecond").await;
    r.place(&b2, "GateSecond", [2.5, 64.0, 6.5], Some((0.0, 0.0)))
        .await;
    gateway(
        r,
        &a,
        None,
        GW,
        "{exit_portal:[I;10,64,10],ExactTeleport:1b}",
    )
    .await;
    enter(r, &a, INSIDE, "first player").await;
    let m = b2.mark();
    walk(&b2, INSIDE);
    r.b().quiet().await;
    player_time(r.b(), 30).await;
    r.b().tick_bulk(39).await;
    let ev = b2.events_since(m);
    assert!(
        positions(&ev).is_empty(),
        "second player teleported while the gateway cools down:\n{}",
        fmt_events(&ev)
    );
    r.b().tick_bulk(1).await;
    wait_position(r.b(), &b2, m, 40, "teleport after the 40th level tick").await;
    let p = positions(&b2.events_since(m))[0];
    assert!(
        close(p.0, [10.5, 64.0, 10.5]) && p.3 == PORTAL_RELATIVES,
        "teleport {p:?}"
    );
    a.assert_healthy();
    b2.assert_healthy();
}

/// VANILLA: module docs (`portalTick`: `++age`, then `age % 2400 == 0` →
///   `triggerCooldown` → block event, broadcast by the next tick's
///   `runBlockEvents`).
/// EXPECT: a gateway placed with `Age:2398L` sends nothing in stepped ticks
///   1 and 2 and the BlockEvent (GW, 1, 0) in tick 3.
/// DETECTS: a beam period other than 2400, ignoring the saved age, sending
///   the event in the tick that queued it.
async fn attention_beam(r: &mut Rig) {
    let c = setup(r, "GateBeam").await;
    gateway(r, &c, None, GW, "{Age:2398L}").await;
    r.b().quiet().await;
    let gid = vanilla::block_id("end_gateway");
    let mut per_tick = Vec::new();
    for _ in 0..3 {
        let m = c.mark();
        r.b().tick(1).await;
        per_tick.push(block_events(&c.events_since(m)));
    }
    assert_eq!(
        per_tick,
        vec![vec![], vec![], vec![(GW, 1, 0, gid)]],
        "beam BlockEvents per stepped tick"
    );
    c.assert_healthy();
}

/// VANILLA: module docs (End, no exit: `findOrCreateValidTeleportPos` along
///   +x from (100, 64, 0): tentative x in [768, 1280], z 0; exit portal
///   within 16 of that chunk's spot; arrival within 5 more and + 0.5, so x
///   in [747.5, 1316.5], z in [-20.5, 36.5]; a new `end_gateway` there links
///   back with `knownExit(entry, false)`; the original remembers its exit).
/// EXPECT: (1) the first trip lands inside those bounds with portal
///   relatives; (2) an `end_gateway` exists within 6 blocks horizontally of
///   the arrival; (3) teleported into it, the player returns to
///   `findExitPosition((100, 64, 0))` = (95.5, 64.0, -4.5) (obsidian floor
///   y 63 over x 95..105, z -5..5, air above; first scanned column wins);
///   (4) after the original gateway's 40-tick cooldown the second trip
///   lands exactly where the first did.
/// DETECTS: no exit created in the End, exits not remembered, a return
///   gateway that is not linked back, the wrong direction or distance.
/// LIMITS: the outer-island terrain depends on the world seed, so only the
///   bounds of the first arrival are asserted; the nearest gateway is used
///   if a natural return gateway happens to be close.
async fn end_creates_linked_exit(r: &mut Rig) {
    let name = "GateEnd";
    let c = r.join(name).await;
    let d = Some(END);
    r.admin(
        &c,
        &format!("execute in {END} run forceload add 80 -16 111 15"),
        "force loaded",
        "commands.forceload.added",
    )
    .await;
    r.fill(&c, d, [95, 63, -5], [105, 63, 5], "obsidian", &[])
        .await;
    r.fill(&c, d, [95, 64, -5], [105, 90, 5], "air", &[]).await;
    gateway(r, &c, d, [100, 64, 0], "").await;
    let m = c.mark();
    r.admin(
        &c,
        &format!("execute in {END} run tp {name} 100.5 64 -2.5 0 0"),
        "Teleported",
        "commands.teleport.success.location.single",
    )
    .await;
    arrive(r, &c, m, END, [100, 63, 0], 200).await;
    player_time(r.b(), 5).await;
    let (p1, yaw, pitch, rel) = enter(r, &c, [100.5, 64.0, 0.5], "first End trip").await;
    assert!(
        (747.5..=1316.5).contains(&p1[0])
            && (-20.5..=36.5).contains(&p1[2])
            && (yaw, pitch, rel) == (0.0, 0.0, PORTAL_RELATIVES),
        "first End gateway trip {:?} outside the vanilla bounds",
        (p1, yaw, pitch, rel)
    );
    let probe = [
        p1[0].floor() as i32,
        p1[1].floor() as i32 - 1,
        p1[2].floor() as i32,
    ];
    r.wait(&c, 100, "chunk at the arrival", move |st| {
        st.block(probe).is_some()
    })
    .await;
    let gw_state = vanilla::default_state("end_gateway");
    let found = {
        let st = c.st();
        let mut best: Option<([i32; 3], i32)> = None;
        for x in probe[0] - 6..=probe[0] + 6 {
            for z in probe[2] - 6..=probe[2] + 6 {
                for y in probe[1] - 30..=probe[1] + 30 {
                    if st.block([x, y, z]) == Some(gw_state) {
                        let dist = (x - probe[0]).pow(2) + (z - probe[2]).pow(2);
                        if best.is_none_or(|b| dist < b.1) {
                            best = Some(([x, y, z], dist));
                        }
                    }
                }
            }
        }
        best.map(|b| b.0)
    };
    let g = found.unwrap_or_else(|| panic!("no end_gateway within 6 blocks of the arrival {p1:?}"));
    // Let the 10-tick player portal cooldown run out, then stand in it.
    player_time(r.b(), 30).await;
    let m = c.mark();
    r.admin(
        &c,
        &format!(
            "execute in {END} run tp {name} {} {} {}",
            f64::from(g[0]) + 0.5,
            g[1],
            f64::from(g[2]) + 0.5
        ),
        "Teleported",
        "commands.teleport.success.location.single",
    )
    .await;
    for _ in 0..60 {
        if positions(&c.events_since(m))
            .iter()
            .any(|p| p.3 == PORTAL_RELATIVES)
        {
            break;
        }
        player_time(r.b(), 1).await;
    }
    let back = positions(&c.events_since(m))
        .into_iter()
        .find(|p| p.3 == PORTAL_RELATIVES);
    assert!(
        back.is_some_and(|p| close(p.0, [95.5, 64.0, -4.5])),
        "return trip through the created gateway {back:?}, want (95.5, 64, -4.5)"
    );
    r.b().tick_bulk(40).await;
    player_time(r.b(), 15).await;
    let (p2, ..) = enter(r, &c, [100.5, 64.0, 0.5], "second End trip").await;
    assert!(
        close(p2, p1),
        "second trip {p2:?} differs from the first {p1:?}"
    );
    c.assert_healthy();
}

dual! {
    edge_waudit_env_gateway_exact_exit / edge_waudit_env_gateway_exact_exit_stock
        => exact_exit();
    edge_waudit_env_gateway_searched_exit / edge_waudit_env_gateway_searched_exit_stock
        => searched_exit();
    edge_waudit_env_gateway_no_exit_outside_end / edge_waudit_env_gateway_no_exit_outside_end_stock
        => no_exit_outside_end();
    edge_waudit_env_gateway_cooldown_40 / edge_waudit_env_gateway_cooldown_40_stock
        => cooldown_40();
    edge_waudit_env_gateway_attention_beam / edge_waudit_env_gateway_attention_beam_stock
        => attention_beam();
    edge_waudit_env_gateway_end_creates_linked_exit / edge_waudit_env_gateway_end_creates_linked_exit_stock
        => end_creates_linked_exit();
}
