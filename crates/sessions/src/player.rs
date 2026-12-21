//! Per-session controls/interest; no terrain authority or fixed-rate simulation.
use smolmc_protocol_777::play::Movement;
use smolmc_world::{ChunkPos, ChunkView, HORIZONTAL_BOUND, SPAWN, SURFACE};
use std::{io, time::Duration};
use tokio::time::Instant;

pub const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(15);
pub const ACK_TIMEOUT: Duration = Duration::from_secs(10);
const CHUNK_TICK: Duration = Duration::from_millis(50);
const MAX_BATCH_WINDOW: u8 = 10;
const TELEPORT_RETRY: Duration = Duration::from_millis(1050);
fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

/// Per-connection chunk quota. Timers wake only for the next useful send or
/// when the peer stops acknowledging. A full or blocked view has no send timer.
pub struct ChunkBatches {
    ack_due: Option<Instant>,
    next_tick: Instant,
    ready_at: Instant,
    quota: f32,
    desired: f32,
    outstanding: u8,
    window: u8,
}
impl ChunkBatches {
    fn new(now: Instant) -> Self {
        Self {
            ack_due: None,
            next_tick: now,
            ready_at: now,
            quota: 0.0,
            desired: 9.0,
            outstanding: 0,
            window: 1,
        }
    }

    pub fn awaiting_ack(&self) -> bool {
        self.outstanding != 0
    }

    fn can_send(&self) -> bool {
        self.outstanding < self.window
    }

    fn following_tick(&self, now: Instant) -> Instant {
        let phase = (now - self.next_tick).subsec_nanos() % CHUNK_TICK.subsec_nanos();
        now + CHUNK_TICK - Duration::from_nanos(u64::from(phase))
    }

    fn accrue(&mut self, now: Instant) {
        if now < self.next_tick {
            return;
        }
        let elapsed = now - self.next_tick;
        // Preserve the tick phase after late wakes without accumulating sends.
        self.next_tick = self.following_tick(now);
        if self.desired >= 1.0 {
            self.quota = self.desired;
        } else {
            for _ in 0..=elapsed.as_millis() / CHUNK_TICK.as_millis() {
                self.quota = (self.quota + self.desired).min(1.0);
                if self.quota == 1.0 {
                    break;
                }
            }
        }
    }

    fn schedule(&mut self) {
        self.ready_at = self.next_tick;
        if self.desired < 1.0 {
            // Use repeated f32 addition for the same rounding as the reference.
            // The rate clamp bounds this calculation to at most 101 additions.
            let mut quota = self.quota + self.desired;
            let mut ticks = 0;
            while quota < 1.0 {
                quota += self.desired;
                ticks += 1;
            }
            self.ready_at += CHUNK_TICK * ticks;
        }
    }

    pub fn sent(&mut self, count: i32, now: Instant) {
        debug_assert!(count > 0 && self.can_send() && self.quota >= count as f32);
        self.quota -= count as f32;
        self.outstanding += 1;
        self.ack_due.get_or_insert(now + ACK_TIMEOUT);
        self.schedule();
    }

    pub fn center_changed(&mut self, now: Instant) {
        if self.can_send() && now >= self.next_tick {
            self.accrue(now);
            self.schedule();
        }
    }

    pub fn acknowledge(&mut self, desired: f32, now: Instant) -> bool {
        let was_blocked = !self.can_send();
        let had_outstanding = self.awaiting_ack();
        self.outstanding = self.outstanding.saturating_sub(1);
        let rate = if desired.is_nan() {
            0.01
        } else {
            desired.clamp(0.01, 64.0)
        };
        if was_blocked && now >= self.next_tick {
            // Packet handling opens the window for the next sender tick.
            self.next_tick = self.following_tick(now);
        }
        if self.outstanding == 0 {
            self.ack_due = None;
            self.quota = 1.0;
        } else {
            self.ack_due = Some(now + ACK_TIMEOUT);
            if !was_blocked && rate != self.desired && now > self.next_tick {
                self.accrue(now - Duration::from_nanos(1));
            }
        }
        self.desired = rate;
        self.window = MAX_BATCH_WINDOW;
        self.schedule();
        had_outstanding
    }
}

pub struct PendingTeleport {
    id: i32,
    deadline: Instant,
    retry: Instant,
}

pub struct Player {
    pub view: ChunkView,
    view_distance: i32,
    pub dead: bool,
    pub corpse_visible: bool,
    pub position: [f64; 3],
    pub rotation: [f32; 2],
    pub flying: bool,
    pub on_ground: bool,
    pub min_y: f64,
    pub crouching: bool,
    pub sprinting: bool,
    pub pending_teleport: Option<PendingTeleport>,
    pub loaded: bool,
    pub chunks: ChunkBatches,
    keepalive_pending: bool,
    pub next_keepalive: Instant,
    last_move: Instant,
    nonce: i64,
    /// `ServerGamePacketListenerImpl.commandSpamThrottler`
    /// (`TickThrottler(20, 20 * command-spam-threshold-seconds)`, default
    /// 10 s): +20 per command, -1 per tick.
    command_spam: f64,
    command_at: Instant,
}
impl Player {
    pub fn new(now: Instant) -> Self {
        Self {
            view: ChunkView::default(),
            view_distance: smolmc_world::MIN_VIEW_DISTANCE,
            dead: false,
            corpse_visible: false,
            position: SPAWN,
            rotation: [0.0; 2],
            flying: false,
            on_ground: false,
            min_y: f64::from(SURFACE) - 0.01,
            crouching: false,
            sprinting: false,
            pending_teleport: Some(PendingTeleport {
                id: 1,
                deadline: now + ACK_TIMEOUT,
                retry: now + TELEPORT_RETRY,
            }),
            loaded: false,
            chunks: ChunkBatches::new(now),
            keepalive_pending: false,
            next_keepalive: now + KEEPALIVE_INTERVAL,
            last_move: now,
            nonce: 0,
            command_spam: 0.0,
            command_at: now,
        }
    }
    /// The effective view distance (`getPlayerViewDistance`).
    pub fn set_view_distance(&mut self, distance: i32) {
        self.view_distance = distance;
        self.view.set_distance(distance);
    }
    pub fn switch_world(&mut self, now: Instant, id: i32) {
        self.dead = false;
        self.corpse_visible = false;
        self.view = ChunkView::new(self.view_distance);
        self.position = SPAWN;
        self.rotation = [0.; 2];
        self.crouching = false;
        self.sprinting = false;
        self.begin_teleport(id, now);
        self.loaded = false;
        self.last_move = now;
        // Keepalive and chat credit belong to the connection, not the world.
    }
    pub fn spawn_at(&mut self, position: [f64; 3]) {
        self.position = position;
        self.view.set_center(
            ChunkPos::from_position(position[0], position[2]).expect("validated spawn"),
        );
    }
    pub fn next_deadline(&self, send_chunks: bool) -> Instant {
        let mut next = self.next_keepalive;
        if let Some(teleport) = &self.pending_teleport {
            next = next.min(teleport.deadline);
        }
        if let Some(due) = self.chunks.ack_due {
            next = next.min(due);
        }
        if send_chunks && self.chunks.can_send() && self.view.next_missing().is_some() {
            next = next.min(self.chunks.ready_at);
        }
        next
    }
    /// `detectCommandRateSpam` after a command: false when the throttler
    /// is at or above its threshold (the caller disconnects non-operators
    /// with `disconnect.spam`).
    pub fn admit_command(&mut self, now: Instant) -> bool {
        let ticks = now.saturating_duration_since(self.command_at).as_millis() / 50;
        self.command_at += Duration::from_millis((ticks * 50) as u64);
        self.command_spam = (self.command_spam - ticks as f64).max(0.0) + 20.0;
        self.command_spam < 200.0
    }
    pub fn check_deadlines(&self, now: Instant) -> io::Result<()> {
        if self
            .pending_teleport
            .as_ref()
            .is_some_and(|t| now >= t.deadline)
            || self.chunks.ack_due.is_some_and(|due| now >= due)
        {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Play acknowledgement deadline exceeded",
            ));
        }
        Ok(())
    }
    pub fn begin_teleport(&mut self, id: i32, now: Instant) {
        self.pending_teleport = Some(PendingTeleport {
            id,
            deadline: now + ACK_TIMEOUT,
            retry: now + TELEPORT_RETRY,
        });
    }

    pub fn retry_teleport(&mut self, next_id: &mut i32, now: Instant) -> io::Result<bool> {
        let Some(pending) = self.pending_teleport.as_mut() else {
            return Ok(false);
        };
        if !self.loaded || now < pending.retry {
            return Ok(false);
        }
        *next_id = next_id
            .checked_add(1)
            .ok_or_else(|| invalid("teleport IDs exhausted"))?;
        pending.id = *next_id;
        pending.retry = now + TELEPORT_RETRY;
        // Retries keep the original acknowledgement deadline.
        Ok(true)
    }

    /// `handleAcceptTeleportPacket` for the awaited id: a missing awaited
    /// position or invalid values (`containsInvalidValues`) are errors;
    /// otherwise the teleport completes and the caller handles the
    /// acknowledged position as a movement.
    pub fn teleport_ack(
        &mut self,
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
    ) -> io::Result<()> {
        if self.pending_teleport.as_ref().map(|t| t.id) != Some(id) {
            return Err(invalid("unexpected teleport acknowledgement"));
        }
        if position.iter().any(|v| v.is_nan()) || !rotation.iter().all(|v| v.is_finite()) {
            return Err(invalid("invalid teleport acknowledgement values"));
        }
        self.pending_teleport = None;
        Ok(())
    }
    pub fn keepalive_due(&self, now: Instant) -> bool {
        now >= self.next_keepalive
    }
    pub fn keepalive_pending(&self) -> bool {
        self.keepalive_pending
    }
    pub fn issue_keepalive(&mut self, now: Instant) -> i64 {
        let late = now
            .saturating_duration_since(self.next_keepalive)
            .as_millis() as i64;
        self.nonce += KEEPALIVE_INTERVAL.as_millis() as i64 + late;
        self.keepalive_pending = true;
        self.next_keepalive = now + KEEPALIVE_INTERVAL;
        self.nonce
    }
    pub fn keepalive_ack(&mut self, id: i64) -> bool {
        if !self.keepalive_pending || self.nonce != id {
            return false;
        }
        self.keepalive_pending = false;
        true
    }
    pub fn next_batch_size(&mut self, now: Instant) -> Option<usize> {
        if !self.chunks.can_send()
            || now < self.chunks.ready_at
            || self.view.next_missing().is_none()
        {
            return None;
        }
        self.chunks.accrue(now);
        Some(self.chunks.quota as usize)
    }
    /// Return true only when authoritative chunk interest changed. Client on-ground
    /// and input flags are never world authority. No collision/physics simulation.
    pub fn movement(&mut self, movement: Movement, now: Instant) -> io::Result<bool> {
        if self.pending_teleport.is_some() || self.dead {
            return Ok(false);
        }
        self.on_ground = movement.flags & 1 != 0;
        if let Some(rotation) = movement.rotation {
            if !rotation.iter().all(|v| v.is_finite()) {
                return Err(invalid("invalid rotation"));
            }
            // `absSnapTo`: wrapped yaw, `setXRot` clamps the pitch.
            self.rotation = [
                crate::movecheck::wrap_degrees(rotation[0]),
                crate::movecheck::wrap_degrees(rotation[1]).clamp(-90.0, 90.0),
            ];
        }
        let Some(position) = movement.position else {
            return Ok(false);
        };
        // `handleMovePlayer`: the finite check and the horizontal bound;
        // vanilla puts no floor on `y` — a player falls into the void and
        // `checkBelowWorld` takes over (the old M1C floor rejected the
        // descent packets the void rows send).
        if !position.iter().all(|v| v.is_finite())
            || position[0].abs() > HORIZONTAL_BOUND
            || position[2].abs() > HORIZONTAL_BOUND
            || position[1] > 512.0
        {
            return Err(invalid("position outside M1C bounds"));
        }
        // Speed is validated by `movecheck` (vanilla's corrective teleport).
        self.last_move = now;
        self.position = position;
        let center = ChunkPos::from_position(position[0], position[2])
            .ok_or_else(|| invalid("invalid interest center"))?;
        let changed = center != self.view.center();
        self.view.set_center(center);
        Ok(changed)
    }
    /// `ServerGamePacketListenerImpl.handleUseItem`: a Use packet's rotation
    /// permanently replaces the player rotation before `gameMode.useItem`
    /// runs — `absSnapRotationTo(wrapDegrees(yRot), wrapDegrees(xRot))`,
    /// with the same wrapped-yaw / wrapped-and-clamped-pitch normalisation
    /// as [`Player::movement`]'s `absSnapTo` branch. The snap persists, so
    /// a later release fires along it (`BowItem.releaseUsing` reads the
    /// player's look). Caller: the connection loop where the packet is
    /// decoded, before `replica_lease.action` publishes `player.replica()`
    /// (the hub cannot reach the connection-local `Player`).
    pub fn apply_use_rotation(&mut self, rotation: [f32; 2]) {
        if !rotation.iter().all(|v| v.is_finite()) {
            return;
        }
        self.rotation = [
            crate::movecheck::wrap_degrees(rotation[0]),
            crate::movecheck::wrap_degrees(rotation[1]).clamp(-90.0, 90.0),
        ];
    }
    pub fn replica(&self) -> super::replication::Replica {
        super::replication::Replica {
            state: smolmc_protocol_777::presence::EntitySnapshot {
                position: self.position,
                rotation: self.rotation,
                on_ground: self.on_ground,
                crouching: self.crouching,
                sprinting: self.sprinting,
            },
            view: self.view,
            ready: self.pending_teleport.is_none() && (!self.dead || self.corpse_visible),
            version: 0,
            #[cfg(test)]
            at: Instant::now(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ack_matching_deadlines_and_no_idle_batch_timer() {
        let now = Instant::now();
        let mut player = Player::new(now);
        assert!(player.teleport_ack(2, SPAWN, [0.0; 2]).is_err());
        assert!(
            player
                .teleport_ack(1, [f64::NAN, 65.0, 8.0], [0.0; 2])
                .is_err()
        );
        player.teleport_ack(1, SPAWN, [0.0; 2]).unwrap();
        assert!(!player.keepalive_ack(1));
        let nonce = player.issue_keepalive(now);
        assert!(!player.keepalive_ack(nonce + 1));
        assert!(player.keepalive_ack(nonce));
        assert_eq!(player.next_batch_size(now), Some(9));
        player.chunks.sent(9, now);
        assert_eq!(player.next_batch_size(now + CHUNK_TICK), None);
        assert!(player.chunks.acknowledge(f32::NAN, now));
        assert_eq!(player.chunks.desired, 0.01);
        assert_eq!(player.next_batch_size(now + CHUNK_TICK), Some(1));
        player.chunks.sent(1, now + CHUNK_TICK);
        assert!(
            player
                .check_deadlines(now + CHUNK_TICK + ACK_TIMEOUT)
                .is_err()
        );
        assert!(player.chunks.acknowledge(0.1, now + CHUNK_TICK));
        while let Some(pos) = player.view.next_missing() {
            assert!(player.view.insert(pos));
        }
        assert_eq!(player.next_deadline(true), player.next_keepalive);
    }
    #[test]
    fn movement_is_finite_bounded_and_requires_confirmation() {
        let now = Instant::now();
        let mut player = Player::new(now);
        let event = Movement {
            position: Some([16.1, 65.0, 8.0]),
            rotation: None,
            flags: 0,
        };
        assert!(!player.movement(event, now).unwrap());
        assert_eq!(player.position, SPAWN);
        player.teleport_ack(1, SPAWN, [0.0; 2]).unwrap();
        assert!(player.movement(event, now).unwrap());
        for pos in [
            [f64::NAN, 65.0, 8.0],
            [16.0, 513.0, 8.0],
            [999_999.0, 65.0, 8.0],
        ] {
            assert!(
                player
                    .movement(
                        Movement {
                            position: Some(pos),
                            ..event
                        },
                        now
                    )
                    .is_err()
            );
        }
        assert!(
            player
                .movement(
                    Movement {
                        position: None,
                        rotation: Some([270.0, 100.0]),
                        flags: 0
                    },
                    now
                )
                .is_ok()
        );
        assert_eq!(player.rotation, [-90.0, 90.0]);
        assert!(
            player
                .movement(
                    Movement {
                        position: None,
                        rotation: Some([f32::INFINITY, 0.0]),
                        flags: 0
                    },
                    now
                )
                .is_err()
        );
    }
}
