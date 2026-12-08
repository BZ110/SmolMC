//! Support for the `world::edge_wres_perm_*` slice: command trees and
//! permission gates at operator levels 0-4 (`ops.json` levels through
//! `StockOptions::op`), serverbound handler gates and spawn protection.
//! Status: awaiting independent validation.
//!
//! Nothing here computes an expected value; the root-literal lists below are
//! transcriptions of the `requires(...)` calls in
//! `unz/net/minecraft/server/commands/**` and
//! `unz/net/minecraft/gametest/framework/TestCommand.java` (cited per list).
//!
//! PERMISSION MODEL (`server/permissions/LevelBasedPermissionSet.java`
//! `hasPermission`): `Permission.HasCommandLevel(L)` passes iff the
//! player's level `isEqualOrHigherThan(L)`; the atom
//! `Permissions.COMMANDS_ENTITY_SELECTORS` passes iff the level is at least
//! GAMEMASTERS. A player's set is `MinecraftServer.getProfilePermissions`:
//! the `ops.json` entry's level for an operator, `ALL` otherwise.
//! `Commands.LEVEL_MODERATORS` (level 1) is declared in
//! `commands/Commands.java:171` but no command class uses it.
use std::collections::{BTreeMap, BTreeSet};

use super::edge_cmds_support::{OWNER_ROOTS, Tree, last_tree, wait_events};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Text;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

/// Roots registered with `Commands.LEVEL_ADMINS` on a dedicated server:
/// `BanPlayerCommands` ban, `BanIpCommands` ban-ip, `BanListCommands`
/// banlist, `DebugCommand` debug, `DeOpCommands` deop, `KickCommand` kick,
/// `OpCommand` op, `PardonCommand` pardon, `PardonIpCommand` pardon-ip,
/// `SetPlayerIdleTimeoutCommand` setidletimeout, `TickCommand` tick,
/// `TransferCommand` transfer, `WhitelistCommand` whitelist.
pub(super) const ADMIN_ROOTS: &[&str] = &[
    "ban",
    "ban-ip",
    "banlist",
    "debug",
    "deop",
    "kick",
    "op",
    "pardon",
    "pardon-ip",
    "setidletimeout",
    "tick",
    "transfer",
    "whitelist",
];

/// Roots registered with `Commands.LEVEL_OWNERS` on a dedicated server
/// (`PerfCommand`, `SaveAllCommand`, `SaveOffCommand`, `SaveOnCommand`,
/// `StopCommand`). `JfrCommand` jfr is OWNERS too but is registered only if
/// `JvmProfiler.INSTANCE.isAvailable()`; it is excluded everywhere.
pub(super) const OWNER_ONLY_ROOTS: &[&str] = &["perf", "save-all", "save-off", "save-on", "stop"];

/// Sub-nodes with their own `requires` deeper than the root
/// (`DataPackCommand.java:128` create → OWNERS; `DebugCommand.java:62`
/// function → ADMINS, below an ADMINS root; `RandomCommand.java:38,60`
/// reset and `sequence` → GAMEMASTERS below a LEVEL_ALL root).
pub(super) const DATAPACK_CREATE: &[&str] = &["datapack", "create"];

/// Root literals expected at `level` (0..=4) on a dedicated server, `jfr`
/// excluded: level 0 and 1 = `LEVEL0_ROOTS`; level 2 adds every
/// GAMEMASTERS root (`OWNER_ROOTS` minus the admin and owner lists); level
/// 3 adds `ADMIN_ROOTS`; level 4 is `OWNER_ROOTS`.
pub(super) fn roots_at(level: u8) -> BTreeSet<String> {
    let all: BTreeSet<String> = OWNER_ROOTS.iter().map(|s| s.to_string()).collect();
    let l0: BTreeSet<String> = super::edge_cmds_support::LEVEL0_ROOTS
        .iter()
        .map(|s| s.to_string())
        .collect();
    let admin: BTreeSet<String> = ADMIN_ROOTS.iter().map(|s| s.to_string()).collect();
    let owner: BTreeSet<String> = OWNER_ONLY_ROOTS.iter().map(|s| s.to_string()).collect();
    match level {
        0 | 1 => l0,
        2 => all
            .difference(&admin)
            .cloned()
            .collect::<BTreeSet<_>>()
            .difference(&owner)
            .cloned()
            .collect(),
        3 => all.difference(&owner).cloned().collect(),
        _ => all,
    }
}

/// One canonical line per node reachable from the root through child
/// edges: `path|flags|type|props|suggestions|-> redirect path`, with the
/// redirect target named by its own path (`/` = root). Subtrees whose path
/// starts with one of `exclude` are skipped. Node indices and child order
/// (brigadier's, not specified by `unz/`) do not appear, so two trees with
/// the same node set compare equal.
pub(super) fn canon(t: &Tree, exclude: &[&[&str]]) -> BTreeSet<String> {
    let mut path_of: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    path_of.insert(t.root, Vec::new());
    let mut queue = vec![t.root];
    while let Some(at) = queue.pop() {
        let base = path_of[&at].clone();
        for &c in &t.nodes[at].children {
            let mut p = base.clone();
            p.push(t.nodes[c].name.clone().unwrap_or_default());
            if path_of.insert(c, p).is_none() {
                queue.push(c);
            }
        }
    }
    let show = |p: &[String]| {
        if p.is_empty() {
            "/".to_string()
        } else {
            p.join(" ")
        }
    };
    let mut out = BTreeSet::new();
    for (idx, p) in &path_of {
        if *idx == t.root {
            continue;
        }
        if exclude
            .iter()
            .any(|e| p.len() >= e.len() && p.iter().zip(e.iter()).all(|(a, b)| a == b))
        {
            continue;
        }
        let n = &t.nodes[*idx];
        let redirect = n.redirect.map(|r| {
            path_of
                .get(&r)
                .map_or("<unreachable>".into(), |rp| show(rp))
        });
        out.insert(format!(
            "{}|{}|{:?}|{:?}|{:?}|-> {:?}",
            show(p),
            n.flags,
            n.arg_type,
            n.props,
            n.suggestions,
            redirect
        ));
    }
    out
}

/// Difference report of two canonical node sets.
pub(super) fn canon_diff(a: &BTreeSet<String>, b: &BTreeSet<String>) -> String {
    let only_a: Vec<_> = a.difference(b).take(20).collect();
    let only_b: Vec<_> = b.difference(a).take(20).collect();
    format!("only in left: {only_a:#?}\nonly in right: {only_b:#?}")
}

/// Own `ClientboundEntityEventPacket` permission events (24..=28,
/// `world/entity/EntityEvent.java` PERMISSION_LEVEL_ALL..OWNERS), each with
/// whether a Commands packet follows it.
pub(super) fn permission_events(events: &[Event], entity: i32) -> Vec<(i8, bool)> {
    events
        .iter()
        .enumerate()
        .filter_map(|(i, e)| match e.pkt {
            Cb::EntityEvent { id, event } if id == entity && (24..=28).contains(&event) => Some((
                event,
                events[i + 1..]
                    .iter()
                    .any(|f| f.id == vanilla::play_cb::COMMANDS),
            )),
            _ => None,
        })
        .collect()
}

/// Joins `name`, waits for its first PlayerPosition and for the join's
/// permission event and Commands packet (`PlayerList.placeNewPlayer` →
/// `sendPlayerPermissionLevel`), and asserts that the event is
/// `24 + level`.
pub(super) async fn join_at(b: &Backend, name: &str, level: u8) -> Client {
    let c = b.join(name).await;
    b.quiet().await;
    super::edge_session_support::position(b, &c).await;
    let entity = c.entity();
    let ev = wait_events(b, &c, 0, 20, "join permission event + Commands", |ev| {
        permission_events(ev, entity)
            .first()
            .is_some_and(|(_, tree)| *tree)
    })
    .await;
    let got = permission_events(&ev, entity);
    assert_eq!(
        got.first().map(|x| x.0),
        Some(24 + level as i8),
        "{name}: join permission EntityEvent must be 24 + level {level} \
         (PlayerList.sendPlayerPermissionLevel); got {got:?}"
    );
    c
}

/// The join tree of `c` (the last Commands packet received so far).
pub(super) fn tree_of(who: &str, c: &Client) -> Tree {
    match last_tree(&c.events_since(0)) {
        Some(Ok(t)) => t,
        Some(Err(e)) => panic!("{who}: ClientboundCommandsPacket failed vanilla decoding: {e}"),
        None => panic!("{who}: no ClientboundCommandsPacket received"),
    }
}

/// Overlay SystemChat texts (`sendOverlayMessage`) in `ev`.
pub(super) fn overlays(ev: &[Event]) -> Vec<Text> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: true,
            } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Sends `packet` (anything acknowledged with `sequence` through
/// `ackBlockChangesUpTo`) and waits for `BlockChangedAck(>= sequence)`,
/// then a short idle. Returns the events from just before the send.
pub(super) async fn send_acked(
    b: &Backend,
    c: &Client,
    packet: Vec<u8>,
    sequence: i32,
) -> Vec<Event> {
    let m = c.mark();
    c.send(packet);
    wait_events(b, c, m, 20, &format!("BlockChangedAck {sequence}"), |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::BlockChangedAck { sequence: s } if s >= sequence))
    })
    .await;
    super::edge_cmds_support::idle(b, 3).await;
    c.events_since(m)
}

/// States sent for `pos` by BlockUpdate or SectionBlocksUpdate.
pub(super) fn block_updates_at(ev: &[Event], pos: [i32; 3]) -> Vec<i32> {
    let mut out = Vec::new();
    for e in ev {
        match &e.pkt {
            Cb::BlockUpdate { pos: p, state } if *p == pos => out.push(*state),
            Cb::SectionBlocks { updates } => {
                out.extend(updates.iter().filter(|(p, _)| *p == pos).map(|(_, s)| *s))
            }
            _ => {}
        }
    }
    out
}

/// Panics with the recent events when `ok` is false.
pub(super) fn check(ok: bool, what: &str, ev: &[Event]) {
    assert!(ok, "{what}\n{}", fmt_events(ev));
}

#[test]
fn edge_wres_perm_support_self_check() {
    for r in ADMIN_ROOTS.iter().chain(OWNER_ONLY_ROOTS) {
        assert!(OWNER_ROOTS.contains(r), "{r} must be a dedicated root");
    }
    let l2 = roots_at(2);
    for r in ["seed", "version", "gamemode", "execute", "test", "datapack"] {
        assert!(l2.contains(r), "{r} is a GAMEMASTERS root");
    }
    for r in ADMIN_ROOTS.iter().chain(OWNER_ONLY_ROOTS) {
        assert!(!l2.contains(*r), "{r} is not a level-2 root");
    }
    assert!(roots_at(3).is_superset(&l2));
    assert!(roots_at(4).is_superset(&roots_at(3)));
    assert_eq!(roots_at(1), roots_at(0));
    assert_eq!(
        roots_at(4).len() - roots_at(3).len(),
        OWNER_ONLY_ROOTS.len()
    );
    let _ = DATAPACK_CREATE;
}
