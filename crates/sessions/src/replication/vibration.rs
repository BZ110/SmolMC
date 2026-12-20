//! Sculk-sensor vibration listening: the `ENTITY_DAMAGE` game event.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/LivingEntity.java` `actuallyHurt` (and the
//!   `world/entity/player/Player.java` override): after absorption
//!   subtraction, `if (dmg != 0.0F) { ...; this.gameEvent(GameEvent.ENTITY_DAMAGE); }`
//!   — the vibration origin is the hurting entity's position.
//! - `world/level/gameevent/vibrations/VibrationSystem.java`:
//!   `ENTITY_DAMAGE` frequency 7 (non-zero, so a sensor receives it);
//!   `User.calculateTravelTimeInTicks` = `Mth.floor(distance)`;
//!   `Listener.scheduleVibration` queues a candidate with
//!   `origin.distanceTo(dest)` (entity position → listener source);
//!   `Ticker.tick` selects one candidate per tick and receives it when the
//!   travel time reaches 0, passing
//!   `distanceBetweenInBlocks(origin, dest)` = `sqrt(distSqr)` of the block
//!   positions.
//! - `world/level/gameevent/EuclideanGameEventListenerRegistry.java`
//!   `getPostableListenerPosition`: a listener only sees a vibration when
//!   `BlockPos.containing(listenerPos).distSqr(BlockPos.containing(source))
//!   <= radius * radius` — `SculkSensorBlockEntity.VibrationUser` has
//!   `LISTENER_RANGE = 8`.
//! - `SculkSensorBlockEntity.VibrationUser.canReceiveVibration`: only the
//!   INACTIVE phase receives (`SculkSensorBlock.canActivate`); a listener
//!   with an in-flight vibration rejects new ones
//!   (`Listener.handleGameEvent`: `getCurrentVibration() != null`).
//! - `SculkSensorBlockEntity.VibrationUser.onReceiveVibration` →
//!   `SculkSensorBlock.activate`: phase ACTIVE + POWER =
//!   `VibrationSystem.getRedstoneStrengthForDistance` =
//!   `max(1, 15 - floor(15.0/8.0 * distance))`, `setBlockAndUpdate`,
//!   `scheduleTick(ACTIVE_TICKS = 30)`; `tick` on ACTIVE →
//!   `deactivate` (phase COOLDOWN, POWER 0, `scheduleTick(COOLDOWN_TICKS
//!   = 10)`); the cooldown tick sets phase INACTIVE (power kept).
//!
//! LIMITS: the vibration-occlusion raycast
//! (`Listener.isOccluded`, `#occludes_vibration_signals`), the sneaking /
//! warden / `dampensVibrations` source filters (`isValidVibration`) and the
//! multi-candidate selection queue (`Data.SelectionStrategy` processes one
//! candidate at a time) are not ported: one pending vibration per sensor,
//! accepted from any in-range source while the phase is INACTIVE. Sensors
//! are discovered through `Service::edit_terrain` / `/setblock` notifications
//! (`WorldOp::PortalUpdate`, `command_blocks`); a sensor present since world
//! creation without an edit is not registered.
use super::*;
use smolmc_world::Material;
use std::time::Duration;

/// `SculkSensorBlockEntity.VibrationUser.LISTENER_RANGE`.
const LISTENER_RANGE: i32 = 8;
/// `SculkSensorBlock.ACTIVE_TICKS` (20 ticks/s).
const ACTIVE_TICKS: Duration = Duration::from_millis(30 * 50);
/// `SculkSensorBlock.COOLDOWN_TICKS`.
const COOLDOWN_TICKS: Duration = Duration::from_millis(10 * 50);
/// One virtual tick (`SharedConstants.TICKS_PER_SECOND`).
const TICK: Duration = Duration::from_millis(50);
/// Bounded listener registry: a flood of sensor placements cannot grow the
/// map without limit (vanilla is unbounded; the port caps the work).
const MAX_SENSORS: usize = 256;

/// `SculkSensorBlock.PHASE` (`SculkSensorPhase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Inactive,
    Active,
    Cooldown,
}

/// One tracked `SculkSensorBlockEntity`.
#[derive(Clone, Copy)]
pub(super) struct Sensor {
    /// `SculkSensorBlock.getPhase(state)`.
    phase: Phase,
    /// The in-flight vibration (`VibrationSystem.Data.currentVibration`):
    /// when its travel time reaches zero and the
    /// `distanceBetweenInBlocks` receiving distance feeding `activate`'s
    /// redstone power. `None` while no vibration travels
    /// (`Listener.handleGameEvent` rejects a new one then).
    pending: Option<(Instant, f32)>,
    /// `SculkSensorBlock.scheduleTick` deadline: ACTIVE → COOLDOWN
    /// (`deactivate`) and COOLDOWN → INACTIVE.
    transition: Option<Instant>,
    /// The state the sensor was placed with (phase/power/waterlogged source
    /// for the computed variants).
    placed: Material,
}

/// Per-world sculk-sensor listener registry.
pub(super) struct VibrationSim {
    sensors: HashMap<[i32; 3], Sensor>,
    /// Phase-change terrain edits (`setBlockAndUpdate`) waiting for the
    /// world pipeline.
    edits: Vec<([i32; 3], Material)>,
    /// Retry deadline while `submit_terrain` is busy.
    due: Option<Instant>,
}

impl VibrationSim {
    pub(super) fn new() -> Self {
        Self {
            sensors: HashMap::new(),
            edits: Vec::new(),
            due: None,
        }
    }
    /// `Level.setBlock` registration: a sensor edit registers (or refreshes
    /// the placed state of) the listener at `pos`; any other material
    /// removes it (`affectNeighborsAfterRemoval` drops the block entity).
    fn track(&mut self, pos: [i32; 3], material: Material) {
        if material.block().name != "minecraft:sculk_sensor" {
            self.sensors.remove(&pos);
            return;
        }
        let phase = match material.property("sculk_sensor_phase") {
            Some("active") => Phase::Active,
            Some("cooldown") => Phase::Cooldown,
            _ => Phase::Inactive,
        };
        let vacant = !self.sensors.contains_key(&pos);
        if vacant && self.sensors.len() >= MAX_SENSORS {
            return;
        }
        match self.sensors.entry(pos) {
            // An edit over a tracked sensor keeps its in-flight cycle: the
            // block entity survives the replacement state.
            std::collections::hash_map::Entry::Occupied(mut e) => {
                e.get_mut().placed = material;
            }
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(Sensor {
                    phase,
                    pending: None,
                    transition: None,
                    placed: material,
                });
            }
        }
    }
    /// `gameEvent(GameEvent.ENTITY_DAMAGE)` dispatch to the in-range
    /// listeners: `EuclideanGameEventListenerRegistry`'s block-distance
    /// radius check, then one queued vibration per sensor
    /// (`Listener.scheduleVibration` + `calculateTravelTimeInTicks`).
    pub(super) fn emit(&mut self, origin: [f64; 3], at: Instant) {
        let vib_block = [
            origin[0].floor() as i32,
            origin[1].floor() as i32,
            origin[2].floor() as i32,
        ];
        for (pos, sensor) in self.sensors.iter_mut() {
            if sensor.phase != Phase::Inactive || sensor.pending.is_some() {
                continue;
            }
            // `getPostableListenerPosition`: squared block distance ≤ radius².
            let dist_sqr: i64 = (0..3)
                .map(|i| i64::from(vib_block[i] - pos[i]))
                .map(|d| d * d)
                .sum();
            if dist_sqr > i64::from(LISTENER_RANGE) * i64::from(LISTENER_RANGE) {
                continue;
            }
            // `calculateTravelTimeInTicks(origin.distanceTo(dest))`: the
            // entity position to the listener source (the block centre).
            let center = [
                f64::from(pos[0]) + 0.5,
                f64::from(pos[1]) + 0.5,
                f64::from(pos[2]) + 0.5,
            ];
            let travel: f64 = (0..3)
                .map(|i| (origin[i] - center[i]).powi(2))
                .sum::<f64>()
                .sqrt();
            // `distanceBetweenInBlocks` receiving distance for the power.
            let receiving = (dist_sqr as f64).sqrt() as f32;
            sensor.pending = Some((at + TICK * (travel.floor() as u32), receiving));
        }
    }
    /// The scheduled transitions due at `now`: `activate` (travel time over)
    /// → `deactivate` → the inactive tick. Returns the `(pos, state)` rows
    /// for the `setBlockAndUpdate` broadcast and terrain edit.
    fn take_transitions(&mut self, now: Instant) -> Vec<([i32; 3], Material)> {
        let mut out = Vec::new();
        for (pos, sensor) in self.sensors.iter_mut() {
            let waterlogged = sensor.placed.property("waterlogged").unwrap_or("false");
            let variant = |phase: &str, power: &str| {
                Material::parse(
                    "minecraft:sculk_sensor",
                    Some(&format!(
                        "power={power},sculk_sensor_phase={phase},waterlogged={waterlogged}"
                    )),
                )
            };
            if sensor.phase == Phase::Inactive
                && sensor.pending.as_ref().is_some_and(|(due, _)| *due <= now)
            {
                // `SculkSensorBlock.activate`: PHASE ACTIVE, POWER =
                // `getRedstoneStrengthForDistance`, `scheduleTick(30)`.
                let (_, receiving) = sensor.pending.take().unwrap();
                let power = 15i32
                    .saturating_sub(((15.0f64 / 8.0) * f64::from(receiving)).floor() as i32)
                    .max(1);
                if let Some(active) = variant("active", &power.to_string()) {
                    sensor.phase = Phase::Active;
                    sensor.transition = Some(now + ACTIVE_TICKS);
                    out.push((*pos, active));
                }
            } else if sensor.phase == Phase::Active && sensor.transition.is_some_and(|t| t <= now) {
                // `deactivate`: PHASE COOLDOWN, POWER 0, `scheduleTick(10)`.
                if let Some(cooldown) = variant("cooldown", "0") {
                    sensor.phase = Phase::Cooldown;
                    sensor.transition = Some(now + COOLDOWN_TICKS);
                    out.push((*pos, cooldown));
                }
            } else if sensor.phase == Phase::Cooldown && sensor.transition.is_some_and(|t| t <= now)
            {
                // The cooldown tick: PHASE INACTIVE (the deactivated power
                // stays 0).
                if let Some(inactive) = variant("inactive", "0") {
                    sensor.phase = Phase::Inactive;
                    sensor.transition = None;
                    out.push((*pos, inactive));
                }
            }
        }
        out
    }
    /// The earliest pending sensor deadline (zero-idle scheduling).
    pub(super) fn next_due(&self) -> Option<Instant> {
        let mut due = self.due;
        for sensor in self.sensors.values() {
            for candidate in [sensor.pending.map(|(d, _)| d), sensor.transition]
                .into_iter()
                .flatten()
            {
                due = Some(due.map_or(candidate, |d| d.min(candidate)));
            }
        }
        due
    }
    pub(super) fn keeps_instance(&self) -> bool {
        !self.sensors.is_empty() || !self.edits.is_empty()
    }
    /// `SculkSensorBlock.getTicker`: a loaded sensor's `VibrationSystem.Ticker`
    /// runs every tick, so the instance keeps ticking while a listener is
    /// registered.
    pub(super) fn has_sensors(&self) -> bool {
        !self.sensors.is_empty()
    }
}

impl InstanceDir {
    /// Registration pass of a committed terrain edit set: the material of
    /// every changed position re-registers the listener there (`track`
    /// removes non-sensor positions). `removed` positions carry no material
    /// (a destruction), so their current terrain state decides.
    pub(super) fn vibration_track(
        &mut self,
        placed: &[([i32; 3], Material)],
        removed: &[[i32; 3]],
        terrain: &smolmc_world::collision::TerrainSnapshot,
    ) {
        for &(pos, material) in placed {
            self.vibration.track(pos, material);
        }
        for &pos in removed {
            let material = terrain.block(pos);
            self.vibration.track(pos, material);
        }
    }
    /// The world tick's sensor pass: drain the queued `ENTITY_DAMAGE`
    /// vibrations, run the due phase transitions, broadcast the
    /// `setBlockAndUpdate` rows and commit their terrain edits.
    pub(super) fn vibration_tick(&mut self, now: Instant) {
        if self.vibration.sensors.is_empty() {
            return;
        }
        // `gameEvent(ENTITY_DAMAGE)` origins queued by `hurt_phase`
        // (`remaining != 0.`), drained for every member.
        let ids: Vec<i32> = self.members.keys().copied().collect();
        for id in ids {
            let Some(shared) = self.members.get(&id).and_then(|m| m.game.clone()) else {
                continue;
            };
            let origins: Vec<([f64; 3], Instant)> = {
                let mut game = shared.lock().unwrap();
                if game.damage_vibrations.is_empty() {
                    continue;
                }
                game.damage_vibrations.drain(..).collect()
            };
            for (origin, at) in origins {
                self.vibration.emit(origin, at);
            }
        }
        let changes = self.vibration.take_transitions(now);
        if changes.is_empty() {
            self.flush_vibration_edits(now);
            return;
        }
        // `Level.sendBlockUpdated`: the chunk trackers of the changed
        // position receive the `ClientboundBlockUpdatePacket`.
        if let Some(_ctx) = self.world_ctx() {
            let mut by_pos: HashMap<[i32; 3], Vec<Vec<u8>>> = HashMap::new();
            for (pos, material) in &changes {
                by_pos
                    .entry(*pos)
                    .or_default()
                    .push(pvp::block_update(*pos, material.state()));
            }
            for (pos, packets) in by_pos {
                let center = [
                    f64::from(pos[0]) + 0.5,
                    f64::from(pos[1]) + 0.5,
                    f64::from(pos[2]) + 0.5,
                ];
                let packets: Arc<[Vec<u8>]> = Arc::from(packets);
                let recipients: Vec<i32> = self
                    .members
                    .iter()
                    .filter(|(_, member)| {
                        let pose = member.pending.lock().unwrap().latest;
                        pose.ready && pose.tracks_entity(center, super::PLAYER_TRACKING_CHUNKS)
                    })
                    .map(|(&id, _)| id)
                    .collect();
                for viewer in recipients {
                    self.critical(
                        viewer,
                        gameplay::Delivery::Packets {
                            entity: None,
                            packets: Arc::clone(&packets),
                            at: now,
                        },
                    );
                }
            }
            self.vibration.edits.extend(changes);
        }
        self.flush_vibration_edits(now);
    }
    /// Commits the queued phase-change terrain edits; a busy pipeline
    /// retries next tick (through `next_due`).
    fn flush_vibration_edits(&mut self, now: Instant) {
        if self.vibration.edits.is_empty() {
            return;
        }
        let Some(ctx) = self.world_ctx() else {
            self.vibration.due = Some(now + TICK);
            return;
        };
        let (tx, _rx) = oneshot::channel();
        let edits = self.vibration.edits.clone();
        match ctx.blocks.worlds.submit_terrain(
            ctx.blocks.handle,
            edits,
            false,
            None,
            crate::worlds::lighting::Reply::Control(tx),
        ) {
            Err(smolmc_world::WorldError::Busy) => {
                self.vibration.due = Some(now + TICK);
            }
            _ => self.vibration.edits.clear(),
        }
    }
}
