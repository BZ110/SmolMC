//! Non-default values of the player nether-portal delay game rules (World
//! audit, residual slice). Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/gamerules/GameRules.java` 59-60:
//!   `players_nether_portal_creative_delay` (default 0, min 0) and
//!   `players_nether_portal_default_delay` (default 80, min 0).
//! - `world/level/block/NetherPortalBlock.java` `getPortalTransitionTime`
//!   103-109: for a player `Math.max(0, rule)` where the rule is the
//!   creative one when `player.getAbilities().invulnerable`, else the
//!   default one; other entities 0.
//! - `Entity.handlePortal` → `PortalProcessor.processPortalTeleportation`
//!   (`portalTime++ >= getPortalTransitionTime`), entry detected by the
//!   player's `aiStep` after `baseTick`: the player teleports in player tick
//!   `delay + 2` counted from the tick that handles the entry move (trap
//!   settled by `edge_dims_travel::{creative,survival}_player_portal_delay_*`
//!   with the defaults 0 / 80, both stock-witnessed).
//!
//! Layout and fixture are those of `edge_dims_travel` (overworld portal
//! interior (24..25, 64..66, 16), axis x; the player starts at
//! (24.5, 64, 14.5) and walks to (24.5, 64, 16.5)). SmolMC has no Nether, so
//! its side stops at the operator gate or the portal fixture (MISSING).
use super::edge_dims_support::*;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};

const T: &str = "ResPortal";
const NETHER: &str = "minecraft:the_nether";
const OW_INNER: [i32; 3] = [24, 64, 16];
const START: [f64; 3] = [24.5, 64.0, 14.5];
const INSIDE: [f64; 3] = [24.5, 64.0, 16.5];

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

/// Joins `T`, builds and lights the overworld portal, prepares the Nether
/// area and places the player at `START` in `mode`.
async fn setup(r: &Rig, mode: &str) -> Client {
    let c = r.join(T).await;
    lit_portal(r, &c, None, OW_INNER, Axis::X, Some(&c)).await;
    nether_area(r, &c).await;
    if mode != "survival" {
        r.game_mode(&c, T, mode).await;
    }
    r.place(&c, T, START, Some((0.0, 0.0))).await;
    r.b().tick(1).await;
    c
}

/// VANILLA: module docs (`getPortalTransitionTime` selects the rule by
///   `abilities.invulnerable`; teleport in player tick `delay + 2`).
/// EXPECT: after `/gamerule <rule> <value>`, with the exact player-tick
///   driver, no Respawn arrives during the first `delay + 1` player ticks
///   after the move into the portal and exactly one Respawn into the
///   Nether arrives in tick `delay + 2`:
///   - survival, `players_nether_portal_default_delay 5` → tick 7 (the
///     creative rule, still 0, would give tick 2);
///   - survival, `players_nether_portal_default_delay 0` → tick 2 (lowest
///     value);
///   - creative, `players_nether_portal_creative_delay 3` → tick 5 (the
///     default rule, still 80, would give tick 82).
/// DETECTS: hard-coded 80 / 0 delays ignoring the rules, the rule chosen by
///   game mode name instead of invulnerability being swapped, off-by-one
///   counting of the configured delay.
async fn delay_rule(r: &mut Rig, mode: &str, rule: &str, value: u64) {
    let c = setup(r, mode).await;
    r.gamerule(&c, rule, &value.to_string()).await;
    r.b().tick(1).await;
    begin_exact(r).await;
    let m = c.mark();
    c.st().position = Some(INSIDE);
    send_exact(
        r,
        &c,
        vec![out::move_pos(INSIDE, true), out::client_tick_end()],
    )
    .await;
    ticks_exact(r, value + 1).await;
    settle_exact(r).await;
    let early = respawns(&c.events_since(m));
    ticks_exact(r, 1).await;
    settle_exact(r).await;
    let ev = c.events_since(m);
    end_exact(r).await;
    assert!(
        early.is_empty(),
        "{mode}, {rule} {value}: Respawn before player tick {}: {early:?}",
        value + 2
    );
    let rs = respawns(&ev);
    assert_eq!(
        rs.iter()
            .map(|x| x.0.dimension.as_str())
            .collect::<Vec<_>>(),
        vec![NETHER],
        "{mode}, {rule} {value}: one Respawn into the Nether in player tick {}:\n{}",
        value + 2,
        fmt_events(&ev)
    );
    healthy(&c);
}
async fn survival_default_delay_5(r: &mut Rig) {
    delay_rule(r, "survival", "players_nether_portal_default_delay", 5).await;
}
async fn survival_default_delay_0(r: &mut Rig) {
    delay_rule(r, "survival", "players_nether_portal_default_delay", 0).await;
}
async fn creative_delay_3(r: &mut Rig) {
    delay_rule(r, "creative", "players_nether_portal_creative_delay", 3).await;
}

dual! {
    survival_portal_default_delay_rule_5_teleports_in_tick_7 / stock_survival_portal_default_delay_rule_5_teleports_in_tick_7 => survival_default_delay_5();
    survival_portal_default_delay_rule_0_teleports_in_tick_2 / stock_survival_portal_default_delay_rule_0_teleports_in_tick_2 => survival_default_delay_0();
    creative_portal_creative_delay_rule_3_teleports_in_tick_5 / stock_creative_portal_creative_delay_rule_3_teleports_in_tick_5 => creative_delay_3();
}
