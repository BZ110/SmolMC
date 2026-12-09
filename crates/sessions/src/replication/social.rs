//! Per-instance player list and chat fanout on the replication task.
//!
//! A SmolMC world instance plays the role of vanilla's `PlayerList` for
//! chat and the tab list, so instances stay isolated (M2A). Packets are
//! queued on each member's bounded chat queue before the roster change that
//! spawns or removes the entity; connections drain that queue before they
//! flush their entity view (`crate::social::drain`).
//!
//! VANILLA: `server/players/PlayerList.java` `placeNewPlayer` (152-219:
//! `multiplayer.player.joined` to the players already listed, the joiner's
//! `createPlayerInitializing(players)`, then
//! `broadcastAll(createPlayerInitializing(List.of(player)))`), `remove`
//! (`ClientboundPlayerInfoRemovePacket` after the entity),
//! `broadcastChatMessage` and `tick` (505-510, latency every 601 ticks);
//! `ServerGamePacketListenerImpl.removePlayerFromWorld` (1703-1710:
//! `multiplayer.player.left` first).
use super::{InstanceDir, Member};
use crate::social::{self, Entry, JoinKind, LeaveKind, action};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

impl InstanceDir {
    /// Listed members (those with a tab-list presence) in `PlayerList`
    /// order: entity ids are assigned in login order.
    fn listed(&self) -> Vec<i32> {
        let mut ids: Vec<i32> = self
            .members
            .iter()
            .filter(|(_, m)| m.presence.is_some())
            .map(|(id, _)| *id)
            .collect();
        ids.sort_unstable();
        ids
    }

    fn entry(member: &Member) -> Entry<'_> {
        let presence = member.presence.as_deref();
        Entry {
            profile: &member.profile,
            mode: member
                .game
                .as_ref()
                .map_or(1, |g| g.lock().unwrap_or_else(|e| e.into_inner()).mode),
            latency: presence.map_or(0, |p| p.latency.load(Relaxed)),
            hat: presence.is_none_or(|p| p.hat.load(Relaxed)),
        }
    }

    /// Delivers `packet` to every listed member except `except`.
    fn to_listed(&self, packet: &Arc<[u8]>, except: Option<i32>) {
        for id in self.listed() {
            if Some(id) != except {
                self.deliver(id, Arc::clone(packet));
            }
        }
    }

    /// List packets for a member that just joined (before its entity is
    /// indexed, so they precede any spawn).
    pub(super) fn announce_join(&mut self, id: i32, kind: JoinKind) {
        let Some(member) = self.members.get(&id) else {
            return;
        };
        if member.presence.is_none() || kind == JoinKind::Respawn {
            return;
        }
        let others: Vec<i32> = self.listed().into_iter().filter(|&o| o != id).collect();
        if kind == JoinKind::Login {
            let joined: Arc<[u8]> = social::announcement(
                "multiplayer.player.joined",
                &member.profile.name,
                member.profile.uuid,
            )
            .into();
            for &o in &others {
                self.deliver(o, Arc::clone(&joined));
            }
        }
        let roster: Vec<Entry<'_>> = others
            .iter()
            .map(|o| Self::entry(&self.members[o]))
            .collect();
        self.deliver(id, social::info_update(action::ALL, &roster).into());
        let own: Arc<[u8]> = social::info_update(action::ALL, &[Self::entry(member)]).into();
        // `broadcastAll` reaches the joiner too, except on a world switch
        // where the client kept its own entry.
        let except = (kind == JoinKind::Switch).then_some(id);
        self.to_listed(&own, except);
    }

    /// `multiplayer.player.left` for a quitting member, before its entity
    /// leaves the view indices.
    pub(super) fn announce_quit(&self, id: i32, kind: LeaveKind) {
        let Some(member) = self.members.get(&id) else {
            return;
        };
        if member.presence.is_none() || kind != LeaveKind::Quit {
            return;
        }
        let left: Arc<[u8]> = social::announcement(
            "multiplayer.player.left",
            &member.profile.name,
            member.profile.uuid,
        )
        .into();
        self.to_listed(&left, Some(id));
    }

    /// The list removal after a listed member left the instance.
    pub(super) fn announce_removed(&self, uuid: [u8; 16], kind: LeaveKind) {
        if kind == LeaveKind::Respawn {
            return;
        }
        let packet: Arc<[u8]> = social::info_remove(&[uuid]).into();
        self.to_listed(&packet, None);
    }

    /// A packet every listed member receives (chat, list updates). Counts
    /// against the directory's shared fanout budget like chat always has.
    pub(super) fn broadcast(&self, packet: Arc<[u8]>) {
        self.to_listed(&packet, None);
        if packet.first() == Some(&social::PLAYER_CHAT) {
            self.metrics.chat_messages.fetch_add(1, Relaxed);
        }
    }

    /// `UPDATE_GAME_MODE` for `id` to every other listed member; the
    /// member's own connection sends its copy with the mode change.
    pub(super) fn announce_mode(&self, id: i32, mode: u8) {
        let Some(member) = self.members.get(&id) else {
            return;
        };
        if member.presence.is_none() {
            return;
        }
        let mut e = Self::entry(member);
        e.mode = i32::from(mode);
        let packet: Arc<[u8]> = social::info_update(action::UPDATE_GAME_MODE, &[e]).into();
        self.to_listed(&packet, Some(id));
    }

    /// `PlayerList.tick`: `UPDATE_LATENCY` for every listed member.
    pub(super) fn broadcast_latency(&self) {
        let ids = self.listed();
        if ids.is_empty() {
            return;
        }
        let entries: Vec<Entry<'_>> = ids
            .iter()
            .map(|id| Self::entry(&self.members[id]))
            .collect();
        let packet: Arc<[u8]> = social::info_update(action::UPDATE_LATENCY, &entries).into();
        self.to_listed(&packet, None);
    }
}

/// The next latency broadcast strictly after `now`, on the 601-tick grid
/// that starts at `epoch` (server start).
pub(super) fn next_latency(
    epoch: tokio::time::Instant,
    now: tokio::time::Instant,
) -> tokio::time::Instant {
    let period = social::LATENCY_PERIOD.as_millis();
    let elapsed = now.saturating_duration_since(epoch).as_millis();
    let k = elapsed / period + 1;
    epoch + std::time::Duration::from_millis((k * period) as u64)
}
