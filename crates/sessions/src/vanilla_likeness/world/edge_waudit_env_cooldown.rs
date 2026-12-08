//! `PortalCooldown` persistence across a logout, made deterministic by the
//! re-arm while standing in the arrival portal (left open by
//! `world-edge_dims.md`). Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `world/entity/Entity.java` `handlePortal` → `processPortalCooldown`
//!   (`--portalCooldown` while > 0) runs in `baseTick`; afterwards
//!   `LivingEntity.aiStep` → `applyEffectsFromBlocks` →
//!   `NetherPortalBlock.entityInside` → `setAsInsidePortal`, which on
//!   cooldown calls `setPortalCooldown()` (players:
//!   `Player.getDimensionChangingDelay` = 10). So a player standing in a
//!   portal ends every tick with cooldown exactly 10; a player outside
//!   counts down to 0 within 10 player ticks.
//! - `Entity.saveWithoutId` always writes `PortalCooldown`; `load` reads it
//!   (`getIntOr("PortalCooldown", 0)`). `server/players/PlayerList.java`
//!   `remove` saves the player (between player ticks) before logout.
//! - `server/level/ServerPlayer.java` `createCommonSpawnInfo` puts
//!   `getPortalCooldown()` into the Login packet of the next join.
//!
//! ENVIRONMENT: the `edge_dims_travel` layout: overworld portal interior
//! (24..25, 64..66, 16) axis x, Nether working area, survival player
//! (`players_nether_portal_default_delay` 80 player ticks) walking in at
//! (24.5, 64, 16.5); with no Nether portal one is created
//! at (3..4, 64..66, 2) and the player arrives inside it at (3.5, 64, 2.5).
//! SmolMC has no Nether (operator gate / missing dimension).

use super::edge_dims_support::{Axis, Rig, arrive, healthy, last_login, lit_portal, nether_area};
use super::edge_waudit_env_support::player_time;
use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Spec};

const NAME: &str = "CoolSaver";
const NETHER: &str = "minecraft:the_nether";
const OVERWORLD: &str = "minecraft:overworld";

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

/// VANILLA: module docs.
/// EXPECT: after a round trip (overworld → Nether, step out, back in →
///   overworld, arriving inside the original portal at (24.5, 64, 16.5)), a
///   player who stays in that portal for 20 player ticks and logs out gets
///   Login portal cooldown 10 on the next join (in the overworld); one who
///   steps out to (24.5, 64, 14.5) and waits 30 player ticks gets 0.
/// DETECTS: `PortalCooldown` not saved or not sent on join, the cooldown
///   not re-armed while standing in a portal, a cooldown that never runs out.
async fn cooldown_persists(r: &mut Rig, stay_inside: bool) {
    let c = r.join(NAME).await;
    lit_portal(r, &c, None, [24, 64, 16], Axis::X, Some(&c)).await;
    nether_area(r, &c).await;
    r.place(&c, NAME, [24.5, 64.0, 14.5], Some((0.0, 0.0)))
        .await;
    r.b().tick(1).await;
    let m = c.mark();
    walk(&c, [24.5, 64.0, 16.5]);
    r.b().quiet().await;
    arrive(r, &c, m, NETHER, [3, 63, 2], 200).await;
    // Back to the overworld (rejoining in the Nether would resend its large
    // chunks faster than the harness reader's inbound budget allows).
    walk(&c, [3.5, 64.0, 4.5]);
    r.b().quiet().await;
    player_time(r.b(), 30).await;
    let m = c.mark();
    walk(&c, [3.5, 64.0, 2.5]);
    r.b().quiet().await;
    arrive(r, &c, m, OVERWORLD, [24, 63, 16], 300).await;
    if !stay_inside {
        walk(&c, [24.5, 64.0, 14.5]);
        r.b().quiet().await;
        player_time(r.b(), 30).await;
    } else {
        player_time(r.b(), 20).await;
    }
    let c = r.rejoin(vec![c], &[NAME]).await.pop().unwrap();
    let info = last_login(&c.events_since(0));
    let want = if stay_inside { 10 } else { 0 };
    assert_eq!(
        (info.dimension.as_str(), info.portal_cooldown),
        (OVERWORLD, want),
        "Login after rejoin (dimension, portal cooldown)"
    );
    healthy(&c);
}

dual! {
    edge_waudit_env_cooldown_saved_10_while_in_portal / edge_waudit_env_cooldown_saved_10_while_in_portal_stock
        => cooldown_persists(true);
    edge_waudit_env_cooldown_saved_0_after_leaving_portal / edge_waudit_env_cooldown_saved_0_after_leaving_portal_stock
        => cooldown_persists(false);
}
