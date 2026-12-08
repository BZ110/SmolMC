//! Spectator chunk generation (`spectators_generate_chunks`) and the riptide
//! spin-attack pose as seen by a watcher — audit slice `edge_waudit`
//! (Awaiting validation).

use super::edge_chunks_support::{
    begin_exact, drive, dual, end_exact, fmt_ticks, send_exact, settle_load,
};
use super::edge_cmds_support::idle;
use super::edge_waudit_trk_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Event, Spec};

fn chunks_after(ev: &[Event]) -> Vec<(i32, i32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Chunk { x, z, .. } => Some((x, z)),
            _ => None,
        })
        .collect()
}

/// VANILLA: `server/level/ChunkMap.java` `skipPlayer`: `isSpectator() &&
///   !spectators_generate_chunks`; `move(player)` (run by every accepted move
///   packet and teleport acknowledgement) re-evaluates it: an ignored player is
///   removed from (never added to) `DistanceManager` player tickets, but its
///   `ChunkTrackingView` still follows it (`updateChunkTracking`), so only
///   chunks some other ticket loaded are sent; un-ignoring adds the player
///   ticket and the view's chunks load and are sent
///   (`PlayerChunkSender.markChunkPendingToSend` on `onChunkReadyToSend`).
/// PATH: A becomes a spectator with the rule false, moves, is teleported to
///   (1000.5, 64, 8.5) (chunk (62, 0), far from every other ticket); later the
///   rule is set true and A sends a move packet.
/// EXPECT: while ignored, no chunk farther than one chunk (Chebyshev) from
///   (62, 0) arrives within 30 quiet windows (at most the chunks the
///   spectator's own block queries load, see LIMITS); after the rule is true
///   and A moves, chunk (66, 0) (4 chunks away, inside view distance 8) arrives.
/// DETECTS: spectators generating chunks while the rule is false, the rule not
///   re-applied on movement, spectators never receiving chunks.
/// LIMITS: `Level.getBlockState` on an unloaded position loads that one chunk
///   (`ServerChunkCache.getChunk` with an UNKNOWN ticket at FULL level only),
///   so the spectator's own chunk may be sent; the assertion excludes it.
async fn spectators_generate_chunks_rule(b: &Backend) {
    let a = b.join("A").await;
    settle_load(b, &a).await;
    setup(
        b,
        "gamerule spectators_generate_chunks false",
        "spectators_generate_chunks",
    )
    .await;
    setup(b, "gamemode spectator A", "Set A's game mode to ").await;
    nudge(&a);
    idle(b, 3).await;
    let mark = a.mark();
    setup(b, "tp A 1000.5 64.0 8.5", "Teleported A to ").await;
    idle(b, 90).await;
    let far: Vec<(i32, i32)> = chunks_after(&a.events_since(mark))
        .into_iter()
        .filter(|(x, z)| (x - 62).abs().max(z.abs()) > 1)
        .collect();
    assert!(
        far.is_empty(),
        "ignored spectator: no generated chunk beyond its own neighbourhood, got {far:?}"
    );
    let mark = a.mark();
    setup(
        b,
        "gamerule spectators_generate_chunks true",
        "spectators_generate_chunks",
    )
    .await;
    nudge(&a);
    wait(
        b,
        &a,
        mark,
        60,
        "chunk (66, 0) after the rule is true",
        |ev| chunks_after(ev).contains(&(66, 0)),
    )
    .await;
    a.assert_healthy();
}

fn meta(ev: &[Event], who: i32, index: u8) -> Option<MetaValue> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == who => values
            .iter()
            .rev()
            .find(|(i, _)| *i == index)
            .map(|(_, v)| v.clone()),
        _ => None,
    })
}

/// VANILLA: `world/item/TridentItem.java` `releaseUsing` (riptide, in water,
///   used ≥ 10 ticks) → `Player.startAutoSpinAttack(20, 8.0F, stack)`:
///   `autoSpinAttackTicks = 20`, `setLivingEntityFlag(4, true)` (LivingEntity
///   flags, data index 8; `stopUsingItem` clears flag 1);
///   `LivingEntity.aiStep` decrements it and `checkAutoSpinAttack` clears flag
///   4 when it reaches 0 (no entity touched, no horizontal collision);
///   `Player.tick` → `updatePlayerPose` after `super.tick()`: `getDesiredPose`
///   = `SPIN_ATTACK` (4, data index 6) while `isAutoSpinAttack()` (not
///   sleeping/swimming/fall flying). Order per server tick
///   (`MinecraftServer.tickChildren`): packets are handled between ticks,
///   `level.tick` (→ `ChunkMap.tick` sends dirty data) runs before
///   `tickConnection` (→ `ServerPlayer.doTick`).
/// PATH: A stands in a two-block water column looking straight up with a
///   Riptide I trident, uses it, releases after > 10 ticks; watcher W 5 blocks
///   away; 26 exact ticks.
/// EXPECT: W's flags for A become 4 in driven tick t (release handled before
///   it), the pose becomes 4 one tick later (t + 1), and in tick t + 20 one
///   update returns flags 0 and pose 0 (spin of 20 player ticks).
/// DETECTS: a missing SPIN_ATTACK pose, pose without the flag, a spin of the
///   wrong length, pose not restored.
async fn riptide_spin_pose_lasts_20_ticks(b: &Backend) {
    let a = op_player(b, "A").await;
    let w = b.join("W").await;
    settle_load(b, &a).await;
    for y in [64, 65] {
        b.set_block([0, y, 0], "water", &[("level", "0")]).await;
    }
    setup(b, "tp W 5.5 64.0 0.5", "Teleported W to ").await;
    setup(b, "tp A 0.5 64.0 0.5 0.0 -90.0", "Teleported A to ").await;
    setup(
        b,
        "item replace entity A weapon.mainhand with minecraft:trident[enchantments={\"minecraft:riptide\":1}]",
        "Replaced ",
    )
    .await;
    idle(b, 6).await;
    a.send_all(vec![
        out::use_item(0, 1, 0.0, -90.0),
        out::client_tick_end(),
    ]);
    idle(b, 30).await;
    let who = a.entity();
    assert_eq!(
        meta(&w.events_since(0), who, 8),
        Some(MetaValue::Byte(1)),
        "PRECONDITION: W sees A using the trident (flag 1)"
    );
    begin_exact(b).await;
    send_exact(
        b,
        &a,
        vec![
            out::player_action(6, [0, 0, 0], 0, 2),
            out::client_tick_end(),
        ],
    )
    .await;
    let per = drive(b, &[&w], 26).await.remove(0);
    end_exact(b).await;
    let tick_of = |index: u8, v: MetaValue| {
        per.iter()
            .position(|ev| meta(ev, who, index) == Some(v.clone()))
    };
    let flag_on = tick_of(8, MetaValue::Byte(4))
        .unwrap_or_else(|| panic!("flags 4 never seen\n{}", fmt_ticks(&per)));
    let pose_on = tick_of(6, MetaValue::Pose(4))
        .unwrap_or_else(|| panic!("SPIN_ATTACK pose never seen\n{}", fmt_ticks(&per)));
    assert_eq!(
        pose_on,
        flag_on + 1,
        "pose follows the flag by one tick\n{}",
        fmt_ticks(&per)
    );
    let off = per[flag_on + 1..]
        .iter()
        .position(|ev| meta(ev, who, 8) == Some(MetaValue::Byte(0)))
        .map(|i| i + flag_on + 1);
    assert_eq!(
        off,
        Some(flag_on + 20),
        "flag 4 clears 20 ticks after it was set\n{}",
        fmt_ticks(&per)
    );
    assert_eq!(
        meta(&per[flag_on + 20], who, 6),
        Some(MetaValue::Pose(0)),
        "pose STANDING in the same update"
    );
    let between: Vec<usize> = (pose_on..flag_on + 20)
        .filter(|t| meta(&per[*t], who, 6).is_some_and(|p| p != MetaValue::Pose(4)))
        .collect();
    assert!(
        between.is_empty(),
        "pose stays SPIN_ATTACK during the spin (changed in ticks {between:?})"
    );
    a.assert_healthy();
    w.assert_healthy();
}

dual! {
    spectators_generate_chunks_false_sends_no_new_chunks_until_enabled: spectators_generate_chunks_rule();
    riptide_spin_attack_pose_and_flag_last_20_ticks: riptide_spin_pose_lasts_20_ticks();
}
