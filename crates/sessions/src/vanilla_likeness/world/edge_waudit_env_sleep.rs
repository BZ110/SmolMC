//! Sleep branches left open by `edge_env_sleep.rs` / `survival/beds.rs`:
//! creative players ignore monsters, `ZombifiedPiglin.isPreventingPlayerRest`
//! (only when angry at the sleeper), spectators are not counted by
//! `SleepStatus`, game-mode changes re-announce the sleep status, and
//! leaving the bed (`ServerboundPlayerCommandPacket` STOP_SLEEPING).
//! Status: **Awaiting validation**.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `server/level/ServerPlayer.java` `startSleepInBed`: after the range,
//!   obstruction and spawn steps, the monster box check runs only
//!   `if (!this.isCreative())`; it collects `Monster`s in `AABB(head bottom
//!   centre ± 8, ± 5, ± 8)` filtered by `isPreventingPlayerRest(level,
//!   this)`.
//! - `world/entity/monster/Monster.java` `isPreventingPlayerRest` = true;
//!   `world/entity/monster/zombie/ZombifiedPiglin.java` overrides it with
//!   `isAngryAt(player, level)`; `world/entity/NeutralMob.java` `isAngryAt`:
//!   `canAttack(player)` and (universal anger, or the persistent anger
//!   target `angry_at` matches the player); `readPersistentAngerSaveData`
//!   reads `anger_end_time` and `angry_at` (UUID) from the summon NBT.
//! - `server/players/SleepStatus.java` `update`: only `!isSpectator()`
//!   players count as active; returns true (announce) iff someone sleeps
//!   now or before and the active or sleeping count changed.
//!   `server/level/ServerLevel.java` `updateSleepingPlayerList` /
//!   `announceSleepStatus` (overlay to every player of the level,
//!   spectators included).
//! - `server/level/ServerPlayerGameMode.java` `changeGameModeForPlayer`
//!   calls `level.updateSleepingPlayerList()` on every real mode change.
//! - `server/network/ServerGamePacketListenerImpl.java`
//!   `handlePlayerCommand` STOP_SLEEPING: only `if (player.isSleeping())`
//!   → `stopSleepInBed(false, true)`; `ServerPlayer.stopSleepInBed`:
//!   `Animate(self, WAKE_UP = 0)` to self and trackers, then
//!   `LivingEntity.stopSleeping` (bed `occupied=false` via
//!   `setBlockAndUpdate`), `Player.stopSleepInBed` →
//!   `updateSleepingPlayerList`, then `connection.teleport`.
//!
//! ENVIRONMENT as `edge_env_sleep.rs`: bed facing north, foot `[2,64,0]`,
//! head `[2,64,-1]`, time 18000, stock `spawn_monsters false`, stock frozen
//! (`tick freeze`): bed clicks and mode changes are handled between ticks.

use super::edge_env_support::*;
use super::edge_social_support::set_mode;
use super::edge_waudit_env_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const FOOT: [i32; 3] = [2, 64, 0];
const HEAD: [i32; 3] = [2, 64, -1];
const POSE_SLEEPING: i32 = 2;
const SURVIVAL: u8 = 0;
const CREATIVE: u8 = 1;
const SPECTATOR: u8 = 3;
/// `ServerboundPlayerCommandPacket.Action.STOP_SLEEPING` ordinal.
const STOP_SLEEPING: i32 = 0;

async fn setup_bed(b: &Backend) {
    stock_console(b, "gamerule spawn_monsters false", "is now set to").await;
    b.set_block(HEAD, "white_bed", &[("facing", "north"), ("part", "head")])
        .await;
    b.set_block(FOOT, "white_bed", &[("facing", "north"), ("part", "foot")])
        .await;
}

/// Clicks the bed foot (`ServerboundUseItemOnPacket`, main hand, face UP)
/// and returns the events of the following 2 ticks.
async fn click(b: &Backend, c: &Client, seq: i32) -> Vec<Event> {
    let m = c.mark();
    c.send(out::use_item_on(0, FOOT, 1, [0.5, 0.5625, 0.5], false, seq));
    b.quiet().await;
    b.tick(2).await;
    c.events_since(m)
}

fn slept(ev: &[Event], c: &Client) -> bool {
    poses(ev, c.entity()).contains(&POSE_SLEEPING)
}

fn sleep_overlays(ev: &[Event]) -> Vec<Tr> {
    overlays(ev)
        .into_iter()
        .filter(|t| t.key.starts_with("sleep."))
        .collect()
}

fn players_sleeping(a: u32, b: u32) -> Tr {
    tr(
        "sleep.players_sleeping",
        &[n(f64::from(a)), n(f64::from(b))],
    )
}

/// VANILLA: `ServerPlayer.startSleepInBed` skips the monster box for
///   `isCreative()` players (the same box rejects a survival player:
///   `edge_env_sleep_zombie_inside_box_not_safe`).
/// EXPECT: a creative player clicking the bed with a NoAI zombie at
///   (10.79, 64, -0.5) (inside the box) sleeps (Pose SLEEPING), gets the
///   `block.minecraft.set_spawn` line and no `block.minecraft.bed.*`
///   overlay.
/// DETECTS: the monster check applied to creative players.
async fn creative_ignores_monster(b: &Backend) {
    b.time_set(18000).await;
    let c = b.join("CreativeSleeper").await;
    setup_bed(b).await;
    set_mode(b, &c, "CreativeSleeper", CREATIVE).await;
    b.summon_mob(&c, "zombie", [10.79, 64.0, -0.5]).await;
    let ev = click(b, &c, 1).await;
    assert!(
        slept(&ev, &c),
        "creative player must sleep next to a monster:\n{}",
        fmt_events(&ev)
    );
    assert!(
        chat_keys(&ev)
            .iter()
            .any(|k| k == "block.minecraft.set_spawn"),
        "sleeping sets the spawn: {:?}",
        chat_keys(&ev)
    );
    let bed: Vec<Tr> = overlays(&ev)
        .into_iter()
        .filter(|t| t.key.starts_with("block.minecraft.bed."))
        .collect();
    assert!(
        bed.is_empty(),
        "no bed problem overlay expected, got {bed:?}"
    );
    c.assert_healthy();
}

/// VANILLA: `ZombifiedPiglin.isPreventingPlayerRest` = `isAngryAt(player)`;
///   `NeutralMob.isAngryAt` is true when the persistent anger target read
///   from `angry_at` is the player (`canAttack`: survival player, EASY).
///   The NOT_SAFE check runs after `setRespawnPosition`.
/// EXPECT: a NoAI zombified piglin at (10.79, 64, -0.5) (inside the box)
///   summoned with `angry_at` = the sleeper's UUID → `set_spawn`, then the
///   overlay `block.minecraft.bed.not_safe`, no sleep; the same piglin
///   without anger NBT → the player sleeps.
/// DETECTS: every monster blocking sleep (calm piglin) or the override
///   ignoring anger (angry piglin allowed).
/// LIMITS: the piglin is summoned with an operator `/summon` (NBT), so
///   SmolMC stops at the operator gate.
async fn zombified_piglin(b: &Backend, angry: bool) {
    b.time_set(18000).await;
    let c = op_join(b, "PiglinSleeper").await;
    setup_bed(b).await;
    let nbt = if angry {
        let u = uuid_ints(c.uuid());
        format!(
            "{{NoAI:1b,anger_end_time:999999999L,angry_at:[I;{},{},{},{}]}}",
            u[0], u[1], u[2], u[3]
        )
    } else {
        "{NoAI:1b}".to_owned()
    };
    let ev = run(
        b,
        &c,
        &format!("summon minecraft:zombified_piglin 10.79 64 -0.5 {nbt}"),
    )
    .await;
    assert_eq!(
        feedback(&ev).first().map(|t| t.key.as_str()),
        Some("commands.summon.success"),
        "PRECONDITION: piglin summoned"
    );
    let ev = click(b, &c, 1).await;
    let spawn = chat_keys(&ev)
        .iter()
        .any(|k| k == "block.minecraft.set_spawn");
    let over: Vec<String> = overlays(&ev).into_iter().map(|t| t.key).collect();
    if angry {
        assert!(
            !slept(&ev, &c),
            "an angry zombified piglin in the box must prevent sleep"
        );
        assert_eq!(
            over.first().map(String::as_str),
            Some("block.minecraft.bed.not_safe"),
            "overlays {over:?}"
        );
        assert!(
            spawn,
            "NOT_SAFE comes after setRespawnPosition (set_spawn expected)"
        );
    } else {
        assert!(
            slept(&ev, &c),
            "a calm zombified piglin must not prevent sleep:\n{}",
            fmt_events(&ev)
        );
        assert!(
            !over.iter().any(|k| k.starts_with("block.minecraft.bed.")),
            "no bed problem overlay expected, got {over:?}"
        );
    }
    c.assert_healthy();
}

/// VANILLA: `SleepStatus.update` counts only non-spectators; with the
///   default `players_sleeping_percentage` 100 and one active player
///   sleeping, `sleepersNeeded` = max(1, ceil(1 * 100 / 100)) = 1 →
///   `sleep.skipping_night` to every player of the level (the spectator
///   too).
/// EXPECT: A sleeps while B is a spectator: both receive exactly one sleep
///   overlay, `sleep.skipping_night`.
/// DETECTS: spectators counted as active (would give
///   `sleep.players_sleeping[1,2]`), or the announcement withheld from
///   spectators.
async fn spectator_not_counted(b: &Backend) {
    b.time_set(18000).await;
    let a = b.join("SpecSleeper").await;
    let s = b.join("SpecWatcher").await;
    setup_bed(b).await;
    set_mode(b, &s, "SpecWatcher", SPECTATOR).await;
    b.tick(1).await;
    let ms = s.mark();
    let ev = click(b, &a, 1).await;
    assert!(slept(&ev, &a), "A sleeps:\n{}", fmt_events(&ev));
    assert_eq!(
        sleep_overlays(&ev),
        vec![tr("sleep.skipping_night", &[])],
        "sleeper overlays"
    );
    assert_eq!(
        sleep_overlays(&s.events_since(ms)),
        vec![tr("sleep.skipping_night", &[])],
        "spectator overlays"
    );
    a.assert_healthy();
    s.assert_healthy();
}

/// VANILLA: `ServerPlayerGameMode.changeGameModeForPlayer` →
///   `updateSleepingPlayerList`; `SleepStatus.update` announces when the
///   active count changes while someone sleeps.
/// EXPECT: A sleeps with B in survival → both `sleep.players_sleeping[1,2]`;
///   B → spectator → both `sleep.skipping_night`; B → survival → both
///   `sleep.players_sleeping[1,2]` again (one overlay per step and player).
/// DETECTS: the sleep status not recomputed on a mode change, or counted
///   with the old mode.
async fn mode_change_reannounces(b: &Backend) {
    b.time_set(18000).await;
    let a = b.join("ModeSleeper").await;
    let o = b.join("ModeSwitcher").await;
    setup_bed(b).await;
    let mo = o.mark();
    let ev = click(b, &a, 1).await;
    assert!(slept(&ev, &a), "A sleeps:\n{}", fmt_events(&ev));
    assert_eq!(
        sleep_overlays(&ev),
        vec![players_sleeping(1, 2)],
        "A: 1 of 2"
    );
    assert_eq!(
        sleep_overlays(&o.events_since(mo)),
        vec![players_sleeping(1, 2)],
        "B: 1 of 2"
    );
    for (mode, want) in [
        (SPECTATOR, tr("sleep.skipping_night", &[])),
        (SURVIVAL, players_sleeping(1, 2)),
    ] {
        let (ma, mo) = (a.mark(), o.mark());
        set_mode(b, &o, "ModeSwitcher", mode).await;
        b.tick(1).await;
        assert_eq!(
            sleep_overlays(&a.events_since(ma)),
            vec![want.clone()],
            "A after B -> mode {mode}"
        );
        assert_eq!(
            sleep_overlays(&o.events_since(mo)),
            vec![want.clone()],
            "B after B -> mode {mode}"
        );
    }
    a.assert_healthy();
    o.assert_healthy();
}

/// VANILLA: `SleepStatus.update` returns false when nobody slept before or
///   after the change (`oldSleeping > 0 || sleeping > 0` fails).
/// EXPECT: with nobody in bed, switching B to spectator sends no `sleep.*`
///   overlay to either player.
/// DETECTS: announcing on every mode change.
async fn mode_change_without_sleepers_silent(b: &Backend) {
    b.time_set(18000).await;
    let a = b.join("QuietAwake").await;
    let o = b.join("QuietSwitcher").await;
    setup_bed(b).await;
    let (ma, mo) = (a.mark(), o.mark());
    set_mode(b, &o, "QuietSwitcher", SPECTATOR).await;
    b.tick(2).await;
    let ea = a.events_since(ma);
    assert!(
        sleep_overlays(&ea).is_empty(),
        "A: {:?}",
        sleep_overlays(&ea)
    );
    let eo = o.events_since(mo);
    assert!(
        sleep_overlays(&eo).is_empty(),
        "B: {:?}",
        sleep_overlays(&eo)
    );
    a.assert_healthy();
    o.assert_healthy();
}

/// VANILLA: module docs (`handlePlayerCommand` STOP_SLEEPING →
///   `ServerPlayer.stopSleepInBed(false, true)`): Animate(A, 0), bed head
///   `occupied=false`, `updateSleepingPlayerList` (sleeping 1 → 0 with 2
///   active: `sleep.players_sleeping[0,2]` to both), then a teleport.
/// EXPECT: after A sleeps (head block `occupied=true`), A's STOP_SLEEPING
///   brings A an `Animate(A, 0)`, a PlayerPosition and a pose other than
///   SLEEPING; both players get exactly `sleep.players_sleeping[0,2]`; the
///   head block becomes `occupied=false`.
/// DETECTS: leave-bed ignored, no wake animation, no status update, the
///   bed left occupied.
async fn leave_bed(b: &Backend) {
    b.time_set(18000).await;
    let a = b.join("LeaveSleeper").await;
    let o = b.join("LeaveAwake").await;
    setup_bed(b).await;
    let ev = click(b, &a, 1).await;
    assert!(
        slept(&ev, &a),
        "PRECONDITION: A sleeps:\n{}",
        fmt_events(&ev)
    );
    let occ = |v: &str| {
        vanilla::state(
            "white_bed",
            &[("facing", "north"), ("part", "head"), ("occupied", v)],
        )
    };
    assert_eq!(
        a.st().block(HEAD),
        Some(occ("true")),
        "sleeping marks the head occupied"
    );
    let (ma, mo) = (a.mark(), o.mark());
    let me = a.entity();
    a.send(out::player_command(me, STOP_SLEEPING, 0));
    b.quiet().await;
    b.tick(2).await;
    let ea = a.events_since(ma);
    assert!(
        ea.iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, action: 0 } if id == me)),
        "Animate(WAKE_UP) expected:\n{}",
        fmt_events(&ea)
    );
    assert!(
        !positions(&ea).is_empty(),
        "stopSleepInBed teleports the player:\n{}",
        fmt_events(&ea)
    );
    assert!(
        poses(&ea, me).last().is_some_and(|p| *p != POSE_SLEEPING),
        "pose after leaving: {:?}",
        poses(&ea, me)
    );
    assert_eq!(
        sleep_overlays(&ea),
        vec![players_sleeping(0, 2)],
        "A overlays"
    );
    assert_eq!(
        sleep_overlays(&o.events_since(mo)),
        vec![players_sleeping(0, 2)],
        "B overlays"
    );
    assert_eq!(
        a.st().block(HEAD),
        Some(occ("false")),
        "leaving frees the bed"
    );
    a.assert_healthy();
    o.assert_healthy();
}

/// VANILLA: `handlePlayerCommand` STOP_SLEEPING does nothing unless
///   `player.isSleeping()`.
/// EXPECT: an awake player's STOP_SLEEPING brings no Animate, no
///   PlayerPosition and no `sleep.*` overlay within 3 ticks.
/// DETECTS: an unconditional wake-up teleport.
async fn leave_bed_while_awake_ignored(b: &Backend) {
    b.time_set(18000).await;
    let a = b.join("AwakeLeaver").await;
    setup_bed(b).await;
    let m = a.mark();
    let me = a.entity();
    a.send(out::player_command(me, STOP_SLEEPING, 0));
    b.quiet().await;
    b.tick(3).await;
    let ev = a.events_since(m);
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, .. } if id == me))
            && positions(&ev).is_empty()
            && sleep_overlays(&ev).is_empty(),
        "nothing expected:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: `ServerLevel.tick`: when enough players sleep long enough,
///   `moveToTimeMarker(WAKE_UP_FROM_SLEEP)` runs only `if (advance_time &&
///   defaultClock.isPresent())`; `wakeUpAllPlayers` runs regardless
///   (`stopSleepInBed(false, false)`: Animate WAKE_UP(0), no
///   `updateSleepingPlayerList`, so no announcement). The deep-sleep check
///   happens in the level phase of tick 101 (see
///   `edge_env_sleep_skip_exactly_on_tick_101`).
/// EXPECT: with `advance_time false`, a lone sleeper is not woken during the
///   first 100 ticks; on tick 101 it gets Animate(self, 0); no SetTime
///   moves the overworld clock to a multiple of 24000; no `sleep.*`
///   overlay arrives with the wake-up.
/// DETECTS: the night skipped although time is frozen, players never woken
///   when time does not advance, a status announcement on the forced
///   wake-up.
async fn sleep_skip_without_advance_time(b: &Backend) {
    b.time_set(18000).await;
    let c = op_join(b, "FrozenSleeper").await;
    setup_bed(b).await;
    let ev = run(b, &c, "gamerule advance_time false").await;
    assert_eq!(
        feedback(&ev).first().map(|t| t.key.as_str()),
        Some("commands.gamerule.set")
    );
    let ow = clock_id(&c, "minecraft:overworld");
    let me = c.entity();
    let woke = |ev: &[Event]| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::Animate { id, action: 0 } if id == me))
    };
    let m = c.mark();
    begin_exact(b).await;
    send_exact(
        b,
        &c,
        vec![out::use_item_on(0, FOOT, 1, [0.5, 0.5625, 0.5], false, 1)],
    )
    .await;
    ticks_exact(b, 100).await;
    settle_exact(b).await;
    let ev100 = c.events_since(m);
    ticks_exact(b, 1).await;
    settle_exact(b).await;
    end_exact(b).await;
    let ev = c.events_since(m);
    assert!(
        slept(&ev, &c),
        "player must have slept:\n{}",
        fmt_events(&ev)
    );
    assert!(
        !woke(&ev100),
        "woken within 100 ticks:\n{}",
        fmt_events(&ev100)
    );
    assert!(
        woke(&ev),
        "Animate WAKE_UP(0) expected on tick 101:\n{}",
        fmt_events(&ev)
    );
    let jumps: Vec<_> = clock_packets(&ev)
        .into_iter()
        .filter(|(_, cl)| cl.iter().any(|x| x.0 == ow && x.1 % 24000 == 0))
        .collect();
    assert!(
        jumps.is_empty(),
        "no time skip with advance_time false, got {jumps:?}"
    );
    let wake_over = sleep_overlays(&ev[ev100.len()..]);
    assert!(
        wake_over.is_empty(),
        "no announcement on the forced wake-up, got {wake_over:?}"
    );
    c.assert_healthy();
}

dual! {
    edge_waudit_env_sleep_creative_ignores_monster / edge_waudit_env_sleep_creative_ignores_monster_stock
        => creative_ignores_monster();
    edge_waudit_env_sleep_angry_zombified_piglin_not_safe / edge_waudit_env_sleep_angry_zombified_piglin_not_safe_stock
        => zombified_piglin(true);
    edge_waudit_env_sleep_calm_zombified_piglin_allows_sleep / edge_waudit_env_sleep_calm_zombified_piglin_allows_sleep_stock
        => zombified_piglin(false);
    edge_waudit_env_sleep_spectator_not_counted / edge_waudit_env_sleep_spectator_not_counted_stock
        => spectator_not_counted();
    edge_waudit_env_sleep_mode_change_reannounces / edge_waudit_env_sleep_mode_change_reannounces_stock
        => mode_change_reannounces();
    edge_waudit_env_sleep_mode_change_without_sleepers_silent / edge_waudit_env_sleep_mode_change_without_sleepers_silent_stock
        => mode_change_without_sleepers_silent();
    edge_waudit_env_sleep_leave_bed / edge_waudit_env_sleep_leave_bed_stock
        => leave_bed();
    edge_waudit_env_sleep_leave_bed_while_awake_ignored / edge_waudit_env_sleep_leave_bed_while_awake_ignored_stock
        => leave_bed_while_awake_ignored();
    edge_waudit_env_sleep_skip_without_advance_time_wakes_only / edge_waudit_env_sleep_skip_without_advance_time_wakes_only_stock
        => sleep_skip_without_advance_time();
}
