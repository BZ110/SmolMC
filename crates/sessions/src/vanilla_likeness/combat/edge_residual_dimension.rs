//! The `combat-edge_audit` open question: why `/damage` on a player who
//! moved to the Nether applied damage but sent no DamageEvent. Awaiting
//! independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`), traced:
//! - `server/commands/DamageCommand.java` `damage`:
//!   `target.hurtServer(stack.getLevel(), source, amount)`: the level is
//!   the COMMAND SOURCE's level (the console's is the overworld;
//!   `/execute in <dim> run damage ...` changes it), not the target's.
//! - `world/entity/LivingEntity.java` `hurtServer(level, ...)`: on a full
//!   hit `level.broadcastDamageEvent(this, source)` on that same level
//!   parameter; `actuallyHurt` changes the health regardless.
//! - `server/level/ServerLevel.java` `broadcastDamageEvent` →
//!   `ServerChunkCache.sendToTrackingPlayersAndSelf` →
//!   `ChunkMap.sendToTrackingPlayersAndSelf`: looks the entity up in THAT
//!   level's `entityMap`; without a `TrackedEntity` there it sends nothing,
//!   not even to the player itself.
//! - `server/level/ServerPlayer.java` `teleport` (other level):
//!   `oldLevel.removePlayerImmediately` (the old ChunkMap drops the
//!   TrackedEntity), `newLevel.addDuringTeleport` → `addPlayer` →
//!   `PersistentEntitySectionManager.addNewEntity`: players are
//!   `isAlwaysTicking` (`Player.java`), so tracking starts at once
//!   (`ChunkMap.addEntity`) in the new level. `lastSentHealth = -1`
//!   forces a fresh SetHealth.
//! So the answer is: the moved player IS tracked in the Nether at once;
//! the console `/damage` broadcast the event on the overworld's ChunkMap,
//! which no longer tracks the player. The same command run in the
//! player's dimension sends the DamageEvent, and a command run in another
//! dimension suppresses it even for a player who never moved.
//!
//! Setup (as `edge_audit_events`): force-loaded obsidian floor at
//! (0, 63, 0) in the Nether with air above; the defender is moved with
//! `/execute in minecraft:the_nether run tp PvpDefender 0.5 64 0.5` and
//! accepts the teleport (harness auto-reply), which clears
//! `isChangingDimension` (`handleAcceptTeleportPacket` →
//! `hasChangedDimension`), then waits 10 ticks.
use super::edge_death_common::{DEFENDER, duelists};
use super::edge_defense_support::health_values;
use super::edge_mobs_support::dual;
use super::pvp_support::op_command;
use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

async fn to_nether(b: &Backend, a: &Client, d: &Client) {
    for cmd in [
        "execute in minecraft:the_nether run forceload add 0 0",
        "execute in minecraft:the_nether run fill -2 63 -2 2 63 2 minecraft:obsidian",
        "execute in minecraft:the_nether run fill -2 64 -2 2 67 2 minecraft:air",
    ] {
        let fb = if cmd.contains("forceload") {
            "force loaded"
        } else {
            "illed"
        };
        op_command(b, a, cmd, fb, "commands.").await;
    }
    let m = d.mark();
    op_command(
        b,
        a,
        &format!("execute in minecraft:the_nether run tp {DEFENDER} 0.5 64 0.5"),
        "Teleported ",
        "commands.teleport.success",
    )
    .await;
    b.until(d, 20, "PRECONDITION: Respawn into the Nether", move |st| {
        st.events[m..].iter().any(|e| matches!(&e.pkt, Cb::Respawn { dimension, .. } if dimension == "minecraft:the_nether"))
    })
    .await;
    b.tick_bulk(10).await;
    assert!(
        d.st().pending_teleport.is_none(),
        "PRECONDITION: the teleport was accepted"
    );
}

/// VANILLA: module docs. `nether`: the defender is in the Nether; `run_in`
///   the level the damage command runs in (`None`: console default, the
///   overworld). `/damage PvpDefender 2 minecraft:generic`.
/// EXPECT: the defender always gets exactly one SetHealth 18.0; it (and,
///   in the overworld rows, the tracking attacker) gets a `generic`
///   DamageEvent exactly when the command's level is the defender's level:
///   Nether + console: none (the audit observation); Nether + `execute in
///   the_nether`: one; overworld + `execute in the_nether`: none (for both
///   players); overworld + console: one (both players).
/// DETECTS: a DamageEvent routed by the victim's level instead of the
///   command source's level (a SmolMC that "fixes" this differs from
///   vanilla), or no DamageEvent after a dimension change at all.
async fn command_level(b: &Backend, nether: bool, run_in_nether: bool) {
    let (a, d) = duelists(b, &[], &[]).await;
    if nether {
        to_nether(b, &a, &d).await;
    }
    let (am, dm) = (a.mark(), d.mark());
    let cmd = format!(
        "{}damage {DEFENDER} 2 minecraft:generic",
        if run_in_nether {
            "execute in minecraft:the_nether run "
        } else {
            ""
        }
    );
    op_command(b, &a, &cmd, "Applied ", "commands.damage.success[").await;
    b.tick_bulk(3).await;
    let (aev, dev) = (a.events_since(am), d.events_since(dm));
    assert_eq!(
        health_values(&dev),
        vec![18.0],
        "damage applies in every row:\n{}",
        quiet(&dev)
    );
    let want = usize::from(nether == run_in_nether);
    let generic = d
        .st()
        .registry_index("minecraft:damage_type", "minecraft:generic")
        .expect("generic damage type");
    let seen: Vec<i32> = damage_events(&dev, d.entity())
        .into_iter()
        .map(|e| e.0)
        .collect();
    assert_eq!(
        seen,
        vec![generic; want],
        "defender's DamageEvents (nether {nether}, command in nether {run_in_nether}):\n{}",
        quiet(&dev)
    );
    if !nether {
        assert_eq!(
            damage_events(&aev, d.entity()).len(),
            want,
            "tracking attacker's DamageEvents:\n{}",
            quiet(&aev)
        );
    }
    a.assert_healthy();
    super::edge_death2_support::assert_healthy_except_dimension_chunks(&d);
}
async fn nether_console(b: &Backend) {
    command_level(b, true, false).await;
}
async fn nether_in_nether(b: &Backend) {
    command_level(b, true, true).await;
}
async fn overworld_in_nether(b: &Backend) {
    command_level(b, false, true).await;
}
async fn overworld_console(b: &Backend) {
    command_level(b, false, false).await;
}

dual! {
    console_damage_after_nether_move_sends_no_damage_event / stock_console_damage_after_nether_move_sends_no_damage_event => nether_console();
    nether_damage_command_reaches_player_in_nether / stock_nether_damage_command_reaches_player_in_nether => nether_in_nether();
    nether_damage_command_on_overworld_player_sends_no_damage_event / stock_nether_damage_command_on_overworld_player_sends_no_damage_event => overworld_in_nether();
    overworld_damage_command_on_overworld_player_sends_damage_event / stock_overworld_damage_command_on_overworld_player_sends_damage_event => overworld_console();
}
