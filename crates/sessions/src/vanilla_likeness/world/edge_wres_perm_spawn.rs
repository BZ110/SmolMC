//! Spawn protection (`spawn-protection` > 0) for placement and breaking,
//! the operator bypass and the empty-operator-list exemption. Closes the
//! audit's "Spawn protection: NEEDS HARNESS" row (`handleUseItemOn`).
//! Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/dedicated/DedicatedServer.java` `isUnderSpawnProtection`
//!   (566-584): false if the level is not the respawn dimension, if the
//!   operator list is EMPTY, if the player `isOp` (any `ops.json` entry,
//!   whatever its level), or if the radius is <= 0; otherwise
//!   `max(|x - spawnX|, |z - spawnZ|) <= spawnProtectionRadius()`
//!   (Chebyshev distance, y ignored). Radius = `spawn-protection`
//!   (`DedicatedServerProperties.java:145`, default 16).
//! - `server/network/ServerGamePacketListenerImpl.java` `handleUseItemOn`
//!   (1555-1625): the check uses the CLICKED position `blockHit.getBlockPos()`;
//!   protected → `sendSpawnProtectionMessage(pos)` and no use; in both cases
//!   BlockUpdate(pos) and BlockUpdate(pos.relative(direction)) follow, and
//!   the sequence is acknowledged. `BlockItem.place` performs no
//!   spawn-protection check of the placement position.
//! - `server/level/ServerPlayerGameMode.java` `handleBlockBreakAction`
//!   (189-205): START_DESTROY_BLOCK under protection →
//!   `sendSpawnProtectionMessage(pos)`, return; a creative player otherwise
//!   destroys at once (`destroyAndAck`).
//! - `server/level/ServerPlayer.java` `sendSpawnProtectionMessage` (1997):
//!   overlay `build.spawn_protection` [`pos.toShortString()` = "x, y, z"],
//!   RED.
//! - `scripts/vanilla_likeness/reference_server.py` runs `setworldspawn 0 64
//!   0` on the smolmc-flat profile (setup only); the flat floor's top block
//!   is grass at y = 63.
use super::edge_cmds_support::{console, idle};
use super::edge_social_support::{args, place, set_mode};
use super::edge_wres_perm_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::sync::atomic::{AtomicI32, Ordering};

static SEQ: AtomicI32 = AtomicI32::new(100);

const UP: i32 = 1;
const WEST: i32 = 4;

/// UseItemOn with the held stone on `face` of `pos`; returns whether the
/// spawn-protection message for `pos` arrived and the events.
async fn use_on(
    b: &Backend,
    c: &Client,
    pos: [i32; 3],
    face: i32,
) -> (bool, Vec<crate::vanilla_likeness::harness::Event>) {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let cursor = if face == UP {
        [0.5, 1.0, 0.5]
    } else {
        [0.0, 0.5, 0.5]
    };
    let ev = send_acked(
        b,
        c,
        out::use_item_on(0, pos, face, cursor, false, seq),
        seq,
    )
    .await;
    (protection_message(&ev, pos), ev)
}

/// START_DESTROY_BLOCK on the top face of `pos`.
async fn start_break(
    b: &Backend,
    c: &Client,
    pos: [i32; 3],
) -> (bool, Vec<crate::vanilla_likeness::harness::Event>) {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let ev = send_acked(
        b,
        c,
        out::player_action(out::START_DESTROY_BLOCK, pos, 1, seq),
        seq,
    )
    .await;
    (protection_message(&ev, pos), ev)
}

fn protection_message(ev: &[crate::vanilla_likeness::harness::Event], pos: [i32; 3]) -> bool {
    let want = format!("{}, {}, {}", pos[0], pos[1], pos[2]);
    let o = overlays(ev);
    o.iter()
        .any(|t| t.translate_key() == Some("build.spawn_protection") && args(t) == [want.clone()])
}

/// Asserts the outcome of one interaction.
fn expect(
    c: &Client,
    what: &str,
    got: (bool, Vec<crate::vanilla_likeness::harness::Event>),
    protected: bool,
    probe: [i32; 3],
    want_state: i32,
) {
    let (msg, ev) = got;
    assert_eq!(
        msg,
        protected,
        "{what}: spawn-protection overlay present = {msg}, vanilla expects {protected}\n{}",
        fmt_events(&ev)
    );
    let state = c.st().block(probe);
    assert_eq!(
        state,
        Some(want_state),
        "{what}: block at {probe:?} after the interaction\n{}",
        fmt_events(&ev)
    );
}

/// VANILLA: module docs.
/// EXPECT (radius 4, world spawn 0 64 0, the non-operator in creative at
///   (2.5, 64, 2.5), an `ops.json` entry `SpOp0` at level 0):
///   placing (click UP) on (4,63,0) → overlay `build.spawn_protection`
///   ["4, 63, 0"], (4,64,0) stays air; on (5,63,0) → no overlay, stone at
///   (5,64,0); on (4,63,4) → protected (Chebyshev 4); on (4,63,5) → placed;
///   clicking the WEST face of the new stone at (5,64,0) places stone at
///   (4,64,0) inside the radius (only the clicked position is checked);
///   breaking (4,63,1) → overlay, grass stays; breaking (5,63,1) → air.
///   The level-0 operator entry bypasses: places at (3,64,0) and breaks
///   (3,63,1). After `deop SpOp0` (operator list empty) the non-operator
///   places at (2,64,0) and breaks (2,63,1) without a message.
/// DETECTS: Euclidean or off-by-one radius, protection keyed on the placed
///   instead of the clicked position, operator bypass requiring a level,
///   protection applied while no operator exists.
async fn spawn_protection_radius_bypass_and_empty_op_list(b: &Backend) {
    let plain = join_at(b, "SpPlain", 0).await;
    let op0 = join_at(b, "SpOp0", 0).await;
    for (c, name) in [(&plain, "SpPlain"), (&op0, "SpOp0")] {
        set_mode(b, c, name, 1).await;
        console(b, &format!("give {name} minecraft:stone 64"), "Gave 64 ").await;
        place(b, c, name, [2.5, 64.0, 2.5], true).await;
    }
    idle(b, 3).await;
    let stone = vanilla::default_state("stone");
    let grass = vanilla::default_state("grass_block");
    let air = 0;

    expect(
        &plain,
        "place on (4,63,0)",
        use_on(b, &plain, [4, 63, 0], UP).await,
        true,
        [4, 64, 0],
        air,
    );
    expect(
        &plain,
        "place on (5,63,0)",
        use_on(b, &plain, [5, 63, 0], UP).await,
        false,
        [5, 64, 0],
        stone,
    );
    expect(
        &plain,
        "place on (4,63,4)",
        use_on(b, &plain, [4, 63, 4], UP).await,
        true,
        [4, 64, 4],
        air,
    );
    expect(
        &plain,
        "place on (4,63,5)",
        use_on(b, &plain, [4, 63, 5], UP).await,
        false,
        [4, 64, 5],
        stone,
    );
    expect(
        &plain,
        "WEST face of (5,64,0) → (4,64,0)",
        use_on(b, &plain, [5, 64, 0], WEST).await,
        false,
        [4, 64, 0],
        stone,
    );
    expect(
        &plain,
        "break (4,63,1)",
        start_break(b, &plain, [4, 63, 1]).await,
        true,
        [4, 63, 1],
        grass,
    );
    expect(
        &plain,
        "break (5,63,1)",
        start_break(b, &plain, [5, 63, 1]).await,
        false,
        [5, 63, 1],
        air,
    );

    expect(
        &op0,
        "operator places on (3,63,0)",
        use_on(b, &op0, [3, 63, 0], UP).await,
        false,
        [3, 64, 0],
        stone,
    );
    expect(
        &op0,
        "operator breaks (3,63,1)",
        start_break(b, &op0, [3, 63, 1]).await,
        false,
        [3, 63, 1],
        air,
    );

    console(b, "deop SpOp0", "no longer a server operator").await;
    idle(b, 3).await;
    expect(
        &plain,
        "empty op list: place on (2,63,0)",
        use_on(b, &plain, [2, 63, 0], UP).await,
        false,
        [2, 64, 0],
        stone,
    );
    expect(
        &plain,
        "empty op list: break (2,63,1)",
        start_break(b, &plain, [2, 63, 1]).await,
        false,
        [2, 63, 1],
        air,
    );
    plain.assert_healthy();
    op0.assert_healthy();
}

dual_with! {
    spawn_protection_radius_4_chebyshev_op_bypass_and_empty_op_list => spawn_protection_radius_bypass_and_empty_op_list()
        [StockOptions::default().property("spawn-protection", "4").op("SpOp0", 0)];
}
