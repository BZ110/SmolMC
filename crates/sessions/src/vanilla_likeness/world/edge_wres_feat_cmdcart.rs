//! Command block minecart executing on an activator rail. Status: awaiting
//! independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/vehicle/minecart/OldMinecartBehavior.java` `tick`
//!   (default world): on a rail, after `moveAlongTrack`, an
//!   `ACTIVATOR_RAIL` calls `minecart.activateMinecart(level, x, y, z,
//!   state.getValue(POWERED))` every tick.
//! - `world/entity/vehicle/minecart/MinecartCommandBlock.java`
//!   `activateMinecart`: `state && tickCount - lastActivated >= 4`
//!   (`ACTIVATION_DELAY`) → `getCommandBlock().performCommand(level)`,
//!   `lastActivated = tickCount`. `lastActivated` starts at 0 and is not
//!   saved.
//! - `server/level/ServerLevel.tickNonPassenger`: `entity.commonTick()`
//!   (`++tickCount`) before `entity.tick()`, so the k-th tick after the
//!   summon sees `tickCount == k`: executions on ticks 4, 8, 12, ...
//! - `world/level/BaseCommandBlock.java` `performCommand`: runs the stored
//!   `Command` (`load`: key "Command") only if
//!   `ServerLevel.isCommandBlockEnabled()` (`command_blocks_work`), at most
//!   once per game time; the minecart source has GAMEMASTERS permission.
//! - `world/level/block/PoweredRailBlock.java`: an activator rail on a
//!   `redstone_block` is powered (`hasNeighborSignal`) when placed
//!   (`BaseRailBlock.onPlace` → `updateState`); on plain ground it stays
//!   unpowered.
//! - Observation: the command is `scoreboard players add #c n 1` with `n`
//!   on the sidebar; `ServerScoreboard.onScoreChanged` broadcasts a
//!   `ClientboundSetScorePacket` immediately, so each execution arrives in
//!   the level tick that ran it. The level is frozen (`tick freeze`) and
//!   advanced one tick at a time.
use super::edge_waudit_trk_support::summon;
use super::edge_wres_feat_support::*;
use super::edge_wres_support::dual_with;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::Cb;
#[allow(unused_imports)]
use crate::vanilla_likeness::harness::stock::StockOptions;
use crate::vanilla_likeness::vanilla;

const RAIL: [i32; 3] = [6, 64, 9];

/// Places the rail (powered or not), optionally disables command blocks,
/// summons the command minecart on it and returns (tick after summon,
/// score) for every SetScore of `#c` / `n` over 13 single ticks.
async fn run(b: &Backend, powered: bool, blocks_work: bool) -> Vec<(u64, i32)> {
    let c = join_op(b, "CmdCartOp").await;
    b.freeze().await;
    console(
        b,
        "scoreboard objectives add n dummy",
        &["Created new objective"],
    )
    .await;
    console(
        b,
        "scoreboard objectives setdisplay sidebar n",
        &["Set display slot"],
    )
    .await;
    if powered {
        console(
            b,
            &format!(
                "setblock {} {} {} minecraft:redstone_block",
                RAIL[0],
                RAIL[1] - 1,
                RAIL[2]
            ),
            &["Changed the block"],
        )
        .await;
    }
    console(
        b,
        &format!(
            "setblock {} {} {} minecraft:activator_rail",
            RAIL[0], RAIL[1], RAIL[2]
        ),
        &["Changed the block"],
    )
    .await;
    if !blocks_work {
        console(b, "gamerule command_blocks_work false", &["is now set to"]).await;
    }
    let want_rail = vanilla::state(
        "activator_rail",
        &[("powered", if powered { "true" } else { "false" })],
    );
    let m = c.mark();
    wait_state(b, &c, 40, "activator rail state", |st| {
        st.block(RAIL) == Some(want_rail)
    })
    .await;
    let rail = c.st().block(RAIL);
    if rail != Some(want_rail) {
        fail(
            &format!(
                "PRECONDITION: activator rail state {rail:?}, want {want_rail} (powered={powered})"
            ),
            &c.events_since(m),
        );
    }
    summon(
        b,
        &c,
        "command_block_minecart",
        [6.5, 64.0, 9.5],
        "{Command:\"scoreboard players add #c n 1\"}",
    )
    .await;
    let mut out = Vec::new();
    for k in 1..=13u64 {
        let m = c.mark();
        b.tick(1).await;
        for e in c.events_since(m) {
            if let Cb::SetScore {
                owner,
                objective,
                score,
            } = &e.pkt
                && owner == "#c"
                && objective == "n"
            {
                out.push((k, *score));
            }
        }
    }
    c.assert_healthy();
    out
}

/// VANILLA: module docs.
/// EXPECT: on a powered activator rail the command runs in ticks 4, 8 and
///   12 after the summon: SetScore `#c`/`n` = 1, 2, 3 exactly then, and in
///   no other tick of 1..=13.
/// DETECTS: executing every tick, a delay other than 4, a first execution
///   at tick 1 (counting from `lastActivated = -4`) or tick 5 (tickCount
///   incremented after the behaviour tick).
async fn powered_runs_every_4_ticks(b: &Backend) {
    let got = run(b, true, true).await;
    assert_eq!(
        got,
        vec![(4, 1), (8, 2), (12, 3)],
        "(tick after summon, score) of the command minecart's executions"
    );
}

/// VANILLA: module docs (`activateMinecart` needs `state` true).
/// EXPECT: on an unpowered activator rail, no execution in 13 ticks.
/// DETECTS: running the command whenever the cart is on any activator rail.
async fn unpowered_never_runs(b: &Backend) {
    let got = run(b, false, true).await;
    assert_eq!(got, vec![], "unpowered rail: no execution");
}

/// VANILLA: module docs (`performCommand` checks
///   `isCommandBlockEnabled`).
/// EXPECT: with `command_blocks_work false`, no execution in 13 ticks on a
///   powered rail.
/// DETECTS: command minecarts ignoring the game rule.
async fn rule_off_never_runs(b: &Backend) {
    let got = run(b, true, false).await;
    assert_eq!(got, vec![], "command_blocks_work false: no execution");
}

dual_with! {
    edge_wres_feat_cmdcart_powered_activator_runs_ticks_4_8_12 => powered_runs_every_4_ticks()
        [StockOptions::default()];
    edge_wres_feat_cmdcart_unpowered_activator_never_runs => unpowered_never_runs()
        [StockOptions::default()];
    edge_wres_feat_cmdcart_command_blocks_work_false_never_runs => rule_off_never_runs()
        [StockOptions::default()];
}
