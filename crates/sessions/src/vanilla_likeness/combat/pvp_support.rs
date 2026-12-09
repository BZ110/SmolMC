//! Shared helpers for the PvP continuation modules (Awaiting validation).
//!
//! Two pieces live here:
//!
//! 1. An exact player-tick driver for the stock backend.
//! 2. An equipment fixture that can express item components.
//!
//! # Exact player ticks on stock
//!
//! `tick freeze` does not freeze players: `TickRateManager.isEntityFrozen`
//! returns false for every `Player`, and `ServerPlayer.doTick` is driven by
//! `ServerGamePacketListenerImpl.tick`, which runs on every server tick
//! whether or not the game is frozen. While frozen, players therefore keep
//! ticking at the server's tick rate in real time, and `tick step` cannot
//! bound how many player ticks pass between two client packets.
//!
//! The driver uses the server loop order instead
//! (`server/MinecraftServer.java` `tickServer`/`tickChildren`/
//! `waitUntilNextTick`, `server/dedicated/DedicatedServer.java`
//! `tickConnection`/`handleConsoleInputs`):
//!
//! - Inside one server tick, levels tick, then `tickConnection` ticks every
//!   player connection (`ServerPlayer.doTick`), and only then does
//!   `DedicatedServer.tickConnection` run the queued console commands.
//! - Client packets are not handled during a tick. Netty hands them to the
//!   server executor (`PacketUtils.ensureRunningOnSameThread`), which runs
//!   them in `waitUntilNextTick`, between ticks.
//!
//! So after the reply to a console command arrives, the next player tick has
//! not happened yet. Packets sent at that moment are handled before it, and
//! each later console round trip completes exactly one more player tick. The
//! driver lowers the tick rate to [`DRIVER_TPS`] so that a loopback round
//! trip always fits inside the gap between ticks, and restores 20 afterwards.
//! It never calls [`Backend::quiet`], whose 150 ms sleeps could straddle a
//! tick boundary.
//!
//! A server that falls behind schedule runs its next tick without waiting
//! (`MinecraftServer.runServer` catch-up), which closes the gap. The driver
//! therefore times every boundary. It panics with `INFRA:` when two boundary
//! replies arrive less than half a period apart, or when packets are sent
//! more than 80% of a period after the last reply. An unreliable window is
//! reported as an environment failure, never as a vanilla verdict.
//!
//! On SmolMC the same calls map to the virtual clock: packets are delivered
//! and settled without advancing time, and `ticks(n)` is `Server::tick(n)`.

use super::*;
use crate::vanilla_likeness::harness::backend::Backend;

/// Server tick rate while the driver runs (`/tick rate`, `TickCommand`).
/// One tick every 250 ms leaves a wide margin for a loopback round trip.
pub const DRIVER_TPS: u32 = 4;

/// Puts the stock server in driver mode and aligns to a tick boundary.
/// Must be paired with [`end_exact`].
pub(super) async fn begin_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run(
                &format!("tick rate {DRIVER_TPS}"),
                "Set the target tick rate to ",
            )
            .await;
            // The reply to this command is printed at the end of a tick,
            // after that tick's player updates.
            boundary(s).await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Restores the normal tick rate.
pub(super) async fn end_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run("tick rate 20", "Set the target tick rate to ").await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Half the driver tick period: the shortest acceptable gap between two
/// boundary replies.
const HALF_PERIOD: std::time::Duration = std::time::Duration::from_millis(500 / DRIVER_TPS as u64);
/// Latest moment after a boundary reply to send packets: 80% of the period,
/// leaving loopback delivery time before the next tick.
const SEND_DEADLINE: std::time::Duration =
    std::time::Duration::from_millis(800 / DRIVER_TPS as u64);

thread_local! {
    /// Wall time of the last boundary reply on this test's thread
    /// (`#[tokio::test]` runs each test on its own current-thread runtime).
    static LAST_BOUNDARY: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

async fn boundary(s: &crate::vanilla_likeness::harness::stock::Stock) {
    s.run("time query gametime", "The game time is ").await;
    let now = std::time::Instant::now();
    if let Some(previous) = LAST_BOUNDARY.with(|c| c.replace(Some(now))) {
        let gap = now - previous;
        assert!(
            gap >= HALF_PERIOD,
            "INFRA: stock tick boundaries {gap:?} apart (catch-up tick); the exact-tick window is unreliable"
        );
    }
}

/// Sends packets so they are handled before the next player tick, without
/// advancing it.
pub(super) async fn send_exact(b: &Backend, client: &Client, packets: Vec<Vec<u8>>) {
    if b.is_stock()
        && let Some(last) = LAST_BOUNDARY.with(|c| c.get())
    {
        let late = last.elapsed();
        assert!(
            late < SEND_DEADLINE,
            "INFRA: packets sent {late:?} after the tick boundary; the exact-tick window is unreliable"
        );
    }
    client.send_all(packets);
    if let Backend::SmolMc(s) = b {
        s.settle().await;
    }
}

/// Lets exactly `n` player ticks pass.
pub(super) async fn ticks_exact(b: &Backend, n: u64) {
    match b {
        Backend::Stock(s) => {
            for _ in 0..n {
                boundary(s).await;
            }
        }
        Backend::SmolMc(s) => s.tick(n).await,
    }
}

/// Waits until the packets of the last driven tick have arrived.
///
/// `MinecraftServer.tickChildren` suspends flushing for every connection at
/// the start of a tick and resumes it at the end, after the console replies
/// were printed. On stock this sleeps 100 ms, well inside the 250 ms tick
/// period, so the observed state then reflects exactly the ticks driven so
/// far. Entity data a player tick changes is sent by the following tick's
/// `ServerEntity.sendChanges` (`ChunkMap.tick` runs before player ticks), so
/// a change made during driven tick `k` is visible after tick `k + 1`.
pub(super) async fn settle_exact(b: &Backend) {
    match b {
        Backend::Stock(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// `item replace` slot names for inventory menu slots.
fn slot_name(slot: usize) -> &'static str {
    match slot {
        HEAD => "armor.head",
        CHEST => "armor.chest",
        LEGS => "armor.legs",
        FEET => "armor.feet",
        36..=44 => [
            "hotbar.0", "hotbar.1", "hotbar.2", "hotbar.3", "hotbar.4", "hotbar.5", "hotbar.6",
            "hotbar.7", "hotbar.8",
        ][slot - 36],
        OFFHAND => "weapon.offhand",
        9..=35 => [
            "inventory.0",
            "inventory.1",
            "inventory.2",
            "inventory.3",
            "inventory.4",
            "inventory.5",
            "inventory.6",
            "inventory.7",
            "inventory.8",
            "inventory.9",
            "inventory.10",
            "inventory.11",
            "inventory.12",
            "inventory.13",
            "inventory.14",
            "inventory.15",
            "inventory.16",
            "inventory.17",
            "inventory.18",
            "inventory.19",
            "inventory.20",
            "inventory.21",
            "inventory.22",
            "inventory.23",
            "inventory.24",
            "inventory.25",
            "inventory.26",
        ][slot - 9],
        _ => panic!("unsupported fixture slot {slot}"),
    }
}

/// The item ID in an item argument such as `trident[damage=249]`.
pub(super) fn item_name(spec: &str) -> &str {
    spec.split('[').next().unwrap()
}

/// Replaces `name`'s inventory with `items`. Each entry is an inventory menu
/// slot, an item argument (`ItemArgument`: ID plus optional `[components]`),
/// and a count.
///
/// Stock uses console `clear` and `item replace`. On SmolMC, plain items use
/// `fixture_inventory`. Component-bearing items need the vanilla command path
/// (`ItemCommands`, gamemaster permission), so SmolMC takes the operator gate
/// and the real `/item replace` command. Neither path stands in for the
/// behavior under test.
pub(super) async fn equip(b: &Backend, c: &Client, name: &str, items: &[(usize, &str, i32)]) {
    match b {
        Backend::Stock(s) => {
            s.clear(name).await;
            for &(slot, spec, count) in items {
                s.run(
                    &format!(
                        "item replace entity {name} {} with minecraft:{spec} {count}",
                        slot_name(slot)
                    ),
                    "Replaced ",
                )
                .await;
            }
        }
        Backend::SmolMc(s) => {
            if items.iter().any(|(_, spec, _)| spec.contains('[')) {
                s.grant_operator(c).await;
                s.fixture_inventory(c, &[]).await;
                for &(slot, spec, count) in items {
                    s.command_feedback(
                        c,
                        &format!(
                            "item replace entity {name} {} with minecraft:{spec} {count}",
                            slot_name(slot)
                        ),
                        "commands.item.entity.replace.success.single",
                        10,
                    )
                    .await;
                }
            } else {
                s.fixture_inventory(c, items).await;
            }
        }
    }
    b.tick_bulk(2).await;
    b.refresh_inventory(c).await;
    let st = c.st();
    for &(slot, spec, count) in items {
        let stack = &st.inventory[slot];
        assert_eq!(
            (stack.name(), stack.count),
            (item_name(spec), count),
            "PRECONDITION equipped {spec} in slot {slot}: {}",
            stack.show()
        );
    }
}

/// Runs a command that needs operator permission: console on stock, the
/// operator gate plus a real chat command on SmolMC.
pub(super) async fn op_command(
    b: &Backend,
    operator: &Client,
    cmd: &str,
    stock_feedback: &str,
    key: &str,
) {
    match b {
        Backend::Stock(s) => {
            s.run(cmd, stock_feedback).await;
        }
        Backend::SmolMc(s) => {
            s.grant_operator(operator).await;
            s.command_feedback(operator, cmd, key, 10).await;
        }
    }
}

/// `LivingEntity.DATA_LIVING_ENTITY_FLAGS` (index 8) of a tracked entity.
pub(super) fn living_flags(observer: &Client, id: i32) -> i8 {
    match observer.st().entities.get(&id).and_then(|e| e.meta.get(&8)) {
        Some(MetaValue::Byte(flags)) => *flags,
        None => 0,
        other => panic!("unexpected LivingEntity flags {other:?}"),
    }
}

/// `UpdateMobEffect` packets for `id` in `events`: (effect, amplifier, duration).
pub(super) fn effect_updates(events: &[Event], id: i32) -> Vec<(i32, i32, i32)> {
    events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::UpdateMobEffect {
                id: target,
                effect,
                amplifier,
                duration,
                ..
            } if target == id => Some((effect, amplifier, duration)),
            _ => None,
        })
        .collect()
}

/// Entities of a type added in `events`: (id, owner data, velocity).
pub(super) fn added(events: &[Event], kind: &str) -> Vec<(i32, i32, [f64; 3])> {
    let want = vanilla::entity_type(kind);
    events
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::AddEntity {
                id,
                kind,
                data,
                vel,
                ..
            } if kind == want => Some((id, data, vel)),
            _ => None,
        })
        .collect()
}

/// `SystemChat` texts (plain form) whose translation key is `key`.
pub(super) fn chat_with_key(events: &[Event], key: &str) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } if text.translate_key() == Some(key) => Some(text.plain()),
            _ => None,
        })
        .collect()
}

/// `PlayerCombatKill` texts (plain form) in `events`.
pub(super) fn combat_kills(events: &[Event]) -> Vec<(i32, String)> {
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::PlayerCombatKill { id, message } => Some((*id, message.plain())),
            _ => None,
        })
        .collect()
}

/// `ClientboundSoundEntityPacket`s for `entity` whose sound is `name`
/// (registry reference or inline identifier): (source, volume, pitch).
pub(super) fn entity_sounds(events: &[Event], entity: i32, name: &str) -> Vec<(i32, f32, f32)> {
    let id = vanilla::sound(name);
    let inline_name = format!("minecraft:{name}");
    events
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::SoundEntity {
                sound,
                inline,
                source,
                id: target,
                volume,
                pitch,
                ..
            } if *target == entity
                && inline.as_deref().map_or(*sound == id, |n| n == inline_name) =>
            {
                Some((*source, *volume, *pitch))
            }
            _ => None,
        })
        .collect()
}
