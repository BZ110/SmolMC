//! World environment on the world's replication task: the periodic game-time
//! sync, weather and border ticks (`crate::env`), and border damage.
//!
//! VANILLA: `server/MinecraftServer.java` `tickChildren` (every 20th tick,
//! before the levels tick: `forceGameTimeSynchronization`, a
//! `ClientboundSetTimePacket` with an empty clock map),
//! `server/level/ServerLevel.java` `tick` (world border, then weather),
//! `world/entity/LivingEntity.java` `baseTick` (outside-border damage).
//!
//! The world wakes only when something is due: the next sync (once per 20
//! ticks while players are present) or the next environment tick that can
//! change what clients see ([`crate::env::WorldEnv::next_due`]).
use super::*;

/// 20 ticks at 20 ticks per second.
const SYNC_PERIOD: std::time::Duration = std::time::Duration::from_secs(1);

impl InstanceDir {
    pub(super) fn env_attach(&mut self, env: Arc<crate::env::WorldEnv>) {
        let now = Instant::now();
        env.resume(now);
        self.env_due = env.next_due(now);
        self.env = Some(env);
    }

    /// Recomputes the next environment tick after a change made by a
    /// command handler.
    pub(super) fn env_refresh(&mut self, now: Instant) {
        if let Some(env) = &self.env {
            env.resume(now);
            self.env_due = env.next_due(now);
        }
    }

    pub(super) fn env_next_due(&self) -> Option<Instant> {
        if self.members.is_empty() {
            return None;
        }
        Some(
            self.env_due
                .map_or(self.sync_next, |d| d.min(self.sync_next)),
        )
    }

    /// Runs the periodic sync and every environment tick due by `now`, and
    /// broadcasts their packets in tick order.
    pub(super) fn env_tick(&mut self, now: Instant) {
        if self.members.is_empty() {
            return;
        }
        let started = std::time::Instant::now();
        let mut packets = Vec::new();
        if now >= self.sync_next {
            // Vanilla's only periodic time packet: the clocks themselves are
            // sent on join and on change (`ServerClockManager.modifyClock`),
            // never periodically. The running day time is still recorded for
            // saves and later joins.
            if self.time_rate > 0.0 && !self.time_paused && !self.time_frozen {
                self.sync_shared_clock(self.current_day_time(now), false);
            }
            packets.push(crate::env::game_time_sync(self.current_game_time(now)));
            self.sync_next = if now.saturating_duration_since(self.sync_next) < SYNC_PERIOD {
                self.sync_next + SYNC_PERIOD
            } else {
                now + SYNC_PERIOD
            };
        }
        if let Some(env) = &self.env {
            env.advance(now, &mut packets);
            self.env_due = env.next_due(now);
            env.tick.record(started.elapsed().as_nanos() as u64);
        }
        if packets.is_empty() {
            return;
        }
        let packets = Arc::<[Vec<u8>]>::from(packets);
        let members: Vec<i32> = self.members.keys().copied().collect();
        for id in members {
            self.critical(
                id,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets: Arc::clone(&packets),
                    at: now,
                },
            );
        }
    }

    /// `LivingEntity.baseTick` outside-border damage for a player standing
    /// at `position`, if any.
    pub(super) fn border_damage(&self, position: [f64; 3]) -> Option<f32> {
        self.env
            .as_ref()?
            .border_box
            .view()?
            .damage_at(position[0], position[2])
    }
}

impl InstanceDir {
    /// `ServerLevel.mayInteract` (`WorldBorder.isWithinBounds(clicked)`):
    /// `ServerPlayerGameMode.handleBlockBreakAction` and
    /// `ServerGamePacketListenerImpl.handleUseItemOn` refuse clicks outside
    /// the border and resend the clicked block (and, for a placement, the
    /// neighbour the client predicted), then acknowledge the sequence.
    pub(super) fn border_refusal(
        &self,
        action: &pvp::Action,
        clicked: [i32; 3],
        target: [i32; 3],
        sequence: i32,
        game: &mut gameplay::State,
    ) -> Option<Vec<Vec<u8>>> {
        let border = self.env.as_ref()?.border_box.view()?;
        if border.contains(f64::from(clicked[0]), f64::from(clicked[2])) {
            return None;
        }
        let owner = game.blocks.clone()?;
        let mut geometry = game.terrain.clone()?;
        geometry.overlay = owner.terrain.borrow().clone();
        game.block_sequence = game.block_sequence.max(sequence);
        let mut packets = vec![smolmc_protocol_777::play::block_correction(
            clicked,
            geometry.block(clicked).state(),
        )];
        if matches!(action, pvp::Action::Place { .. }) {
            packets.push(smolmc_protocol_777::play::block_correction(
                target,
                geometry.block(target).state(),
            ));
        }
        packets.push(smolmc_protocol_777::play::block_ack(sequence));
        Some(packets)
    }

    /// `DedicatedServer.isUnderSpawnProtection` for `handleUseItemOn`
    /// (any use on the clicked block) and `handleBlockBreakAction`
    /// (START_DESTROY_BLOCK only): the red overlay `build.spawn_protection`
    /// ["x, y, z"]; a use also resends the clicked block and its neighbour
    /// on the clicked face; the sequence is acknowledged. The common case
    /// (no radius or no operators) is two relaxed loads.
    pub(super) fn spawn_protection_refusal(
        &self,
        entity: i32,
        action: &pvp::Action,
        clicked: [i32; 3],
        target: [i32; 3],
        sequence: i32,
        game: &mut gameplay::State,
    ) -> Option<Vec<Vec<u8>>> {
        let guard = self.protection.as_ref()?;
        if matches!(action, pvp::Action::Dig { action, .. } if *action != 0) {
            return None;
        }
        let uuid = self.members.get(&entity)?.profile.uuid;
        if !guard.protects(uuid, clicked) {
            return None;
        }
        use smolmc_protocol_777::text::{Arg, Color, Component};
        let message = Component::translatable(
            "build.spawn_protection",
            vec![Arg::Str(
                format!("{}, {}, {}", clicked[0], clicked[1], clicked[2]).into(),
            )],
        )
        .color(Color::Red);
        let mut packets = vec![smolmc_protocol_777::text::system_chat(&message, true).ok()?];
        game.block_sequence = game.block_sequence.max(sequence);
        if matches!(action, pvp::Action::Place { .. })
            && let (Some(owner), Some(mut geometry)) = (game.blocks.clone(), game.terrain.clone())
        {
            geometry.overlay = owner.terrain.borrow().clone();
            for pos in [clicked, target] {
                packets.push(smolmc_protocol_777::play::block_correction(
                    pos,
                    game.rendered_block(pos, geometry.block(pos)),
                ));
            }
        }
        packets.push(smolmc_protocol_777::play::block_ack(sequence));
        Some(packets)
    }

    /// The world is raining (`Level.isRaining`).
    pub(super) fn env_raining(&self) -> bool {
        self.env
            .as_ref()
            .is_some_and(|e| e.raining.load(std::sync::atomic::Ordering::Relaxed))
    }
}

/// `Level.isRainingAt` for a column cell: open sky and no motion-blocking
/// block at or above it (`Level.precipitationAt`; SmolMC biomes all rain).
pub(super) fn rain_at(terrain: &smolmc_world::collision::TerrainSnapshot, pos: [i32; 3]) -> bool {
    (pos[1]..=terrain.base.bounds.max[1]).all(|y| {
        let m = terrain.block([pos[0], y, pos[2]]);
        m.info().opacity == 0 && !m.solid() && !m.is_fluid()
    })
}

/// `Entity.isInRain`: rain at the feet or at the top of the box.
pub(super) fn entity_in_rain(
    terrain: &smolmc_world::collision::TerrainSnapshot,
    position: [f64; 3],
    height: f64,
) -> bool {
    let feet = position.map(|v| v.floor() as i32);
    rain_at(terrain, feet)
        || rain_at(
            terrain,
            [feet[0], (position[1] + height).floor() as i32, feet[2]],
        )
}
