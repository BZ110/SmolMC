//! Beds and sleeping on the world's replication task.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/block/AbstractBedBlock.java` `useWithoutItem`: the clicked
//!   half resolves to the head; an occupied bed gives the overlay
//!   `block.minecraft.bed.occupied`; otherwise `startSleepInBed`, and its
//!   problem message as an overlay.
//! - `server/level/ServerPlayer.java` `startSleepInBed` (range, obstruction,
//!   `setRespawnPosition` with `block.minecraft.set_spawn`, `BedRule`, the
//!   monster box unless creative, then sleep, `sleep.not_possible`,
//!   `updateSleepingPlayerList`), `stopSleepInBed` (`Animate(WAKE_UP)` to
//!   self and trackers, then a teleport).
//! - `world/entity/LivingEntity.java` `startSleeping` / `stopSleeping` (bed
//!   `occupied`, pose SLEEPING and `SLEEPING_POS_ID`, position on the bed).
//! - `world/entity/player/Player.java` `tick` (`sleepCounter` capped at 100),
//!   `isSleepingLongEnough`.
//! - `server/players/SleepStatus.java`, `server/level/ServerLevel.java`
//!   `tick` (deep-sleep skip after the weather step), `wakeUpAllPlayers`,
//!   `announceSleepStatus`, `updateSleepingPlayerList`.
//! - `world/attribute/BedRule.java` (`CAN_SLEEP_WHEN_DARK`),
//!   `world/level/Level.java` `updateSkyBrightness`, `isDarkOutside`,
//!   `world/attribute/WeatherAttributes.java`, `data/minecraft/timeline/day.json`
//!   (`gameplay/sky_light_level` track).
//!
//! DESIGN: a sleeping player costs one map entry. The per-tick work is the
//! sleeper validity recheck (`Player.tick` 239-249 daylight/bed-gone wake);
//! the only other scheduled work is the instant the needed number of
//! sleepers reaches vanilla's deep-sleep counter (`since + 101` ticks: the
//! counter reaches 100 during the player phase of tick 100, and the level
//! phase of tick 101 sees it). While sleepers exist but are short of the
//! needed count, `sleep_reschedule` keeps the instance waking every tick so
//! the recheck runs.
use super::*;
use crate::gamerules::Rule;
use smolmc_protocol_777::text::{Component, system_chat};
use smolmc_world::Material;

/// One server tick.
pub(super) const TICK: std::time::Duration = std::time::Duration::from_millis(50);
/// `Player.isSleepingLongEnough`, seen by the level phase one tick later.
const DEEP_SLEEP_TICKS: u32 = 101;

/// A sleeping player.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sleeper {
    /// `LivingEntity.getSleepingPos` (the bed head).
    pub head: [i32; 3],
    /// When `startSleepInBed` ran (`sleepCounter = 0`).
    pub since: Instant,
}

/// `SleepStatus`: the counts of the last `update`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct SleepStatus {
    active: u32,
    sleeping: u32,
}

impl SleepStatus {
    /// `sleepersNeeded`: `max(1, ceil(active * pct / 100F))`.
    fn needed(&self, pct: i32) -> u32 {
        let v = (self.active as f32 * pct as f32 / 100.0).ceil();
        (v as i64).max(1) as u32
    }
    fn enough(&self, pct: i32) -> bool {
        self.sleeping >= self.needed(pct)
    }
}

fn overlay(key: &'static str, args: Vec<smolmc_protocol_777::text::Arg>) -> Vec<u8> {
    system_chat(&Component::translatable(key, args), true).unwrap_or_default()
}

/// `Level.updateSkyBrightness` -> `isDarkOutside` for the overworld at
/// `day_time` with the given weather levels (`Level.getRainLevel(1.0F)`,
/// `getThunderLevel(1.0F)`), in float arithmetic like vanilla.
pub(super) fn dark_outside(day_time: i64, rain: f32, thunder: f32) -> bool {
    fn lerp(a: f32, p0: f32, p1: f32) -> f32 {
        p0 + a * (p1 - p0)
    }
    // `KeyframeTrackSampler.sample` over the `day` timeline track.
    let t = day_time.rem_euclid(24000);
    let low = 0.266_666_68_f32;
    let segs: [(i64, f32, i64, f32); 5] = [
        (-1670, low, 133, 1.0),
        (133, 1.0, 11867, 1.0),
        (11867, 1.0, 13670, low),
        (13670, low, 22330, low),
        (22330, low, 24133, 1.0),
    ];
    let &(a, va, z, vz) = segs.iter().find(|s| t < s.2).unwrap_or(&segs[4]);
    let factor = if t <= a {
        va
    } else if t >= z {
        vz
    } else {
        lerp((t - a) as f32 / (z - a) as f32, va, vz)
    };
    let mut light = 15.0_f32 * factor;
    // `WeatherAttributes.addLayer`: rain, then thunder, each an
    // `ALPHA_BLEND` toward 4.0 lerped by the level.
    let rain_only = rain - thunder;
    if rain_only > 0.0 {
        let target = lerp(0.3125, light, 4.0);
        light = lerp(rain_only, light, target);
    }
    if thunder > 0.0 {
        let target = lerp(0.527_343_75, light, 4.0);
        light = lerp(thunder, light, target);
    }
    (15.0_f32 - light) as i32 >= 4
}

impl InstanceDir {
    fn sleep_pct(&self) -> i32 {
        self.rules.get(Rule::PlayersSleepingPercentage)
    }

    fn member_mode(&self, id: i32) -> i32 {
        self.members
            .get(&id)
            .and_then(|m| m.game.as_ref())
            .map_or(0, |g| g.lock().unwrap().mode)
    }

    fn sleep_overlay_all(&self, packet: Vec<u8>) {
        let packets: Arc<[Vec<u8>]> = Arc::from([packet]);
        let at = Instant::now();
        for &id in self.members.keys() {
            self.critical(
                id,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets: Arc::clone(&packets),
                    at,
                },
            );
        }
    }

    /// `ServerLevel.updateSleepingPlayerList`; `mode` overrides one
    /// member's game mode (a change that the connection applies later).
    pub(super) fn update_sleeping_list(&mut self, mode: Option<(i32, i32)>) {
        if self.members.is_empty() {
            return;
        }
        let old = self.sleep_status;
        if old.sleeping == 0 && self.sleepers.is_empty() {
            // `SleepStatus.update` cannot announce: nobody slept before or now.
            return;
        }
        let mut status = SleepStatus::default();
        for &id in self.members.keys() {
            let m = match mode {
                Some((who, m)) if who == id => m,
                _ => self.member_mode(id),
            };
            if m != 3 {
                status.active += 1;
                if self.sleepers.contains_key(&id) {
                    status.sleeping += 1;
                }
            }
        }
        self.sleep_status = status;
        let changed = old.active != status.active || old.sleeping != status.sleeping;
        if (old.sleeping > 0 || status.sleeping > 0) && changed {
            // `announceSleepStatus`: only while nights can be skipped.
            let pct = self.sleep_pct();
            if pct <= 100 {
                let packet = if status.enough(pct) {
                    overlay("sleep.skipping_night", vec![])
                } else {
                    overlay(
                        "sleep.players_sleeping",
                        vec![
                            (status.sleeping as i32).into(),
                            (status.needed(pct) as i32).into(),
                        ],
                    )
                };
                self.sleep_overlay_all(packet);
            }
        }
        self.sleep_reschedule(Instant::now());
    }

    /// The next instant at which `areEnoughDeepSleeping` can hold.
    fn sleep_reschedule(&mut self, now: Instant) {
        self.sleep_due = None;
        if self.sleepers.is_empty() {
            return;
        }
        let pct = self.sleep_pct();
        let needed = self.sleep_status.needed(pct) as usize;
        let mut since: Vec<Instant> = self.sleepers.values().map(|s| s.since).collect();
        if since.len() < needed {
            // No skip can fire yet, but the per-tick sleeper validity
            // recheck (`Player.tick` 239-249, `LivingEntity.baseTick`
            // 2948-2950) must keep running: keep the instance waking so
            // `sleep_tick` re-evaluates the bed rule every tick until the
            // deep-sleep deadline can be met.
            self.sleep_due = Some(now + TICK);
            return;
        }
        since.sort_unstable();
        let due = since[needed - 1] + TICK * DEEP_SLEEP_TICKS;
        self.sleep_due = Some(if due > now { due } else { now + TICK });
    }

    pub(super) fn sleep_next_due(&self) -> Option<Instant> {
        if self.members.is_empty() && self.portal_edits.is_empty() {
            None
        } else {
            self.sleep_due
        }
    }

    /// `Player.tick` (239-249) + `LivingEntity.baseTick` (2948-2950): every
    /// tick a sleeper wakes when the bed's `BedRule` no longer allows sleep
    /// (daylight: `isDarkOutside` false) or the bed no longer exists
    /// (`checkBedExists`). The wake is `stopSleepInBed(false, true)`: wake
    /// animation to trackers, freed bed, list update, stand-up teleport —
    /// and never touches the clock (the skip in `ServerLevel.tick` is the
    /// only path that does).
    fn sleep_recheck(&mut self, now: Instant) {
        if self.sleepers.is_empty() {
            return;
        }
        let (rain, thunder) = self.env.as_ref().map_or((0.0, 0.0), |e| e.weather_levels());
        let dark = dark_outside(self.current_day_time(now), rain, thunder);
        let terrain = self.world_ctx().map(|c| c.terrain);
        let wake: Vec<i32> = self
            .sleepers
            .iter()
            .filter(|(_, s)| {
                !dark
                    || terrain
                        .as_ref()
                        .is_some_and(|t| t.block(s.head).bed().is_none())
            })
            .map(|(id, _)| *id)
            .collect();
        for id in wake {
            self.stop_sleeping(id, true);
        }
    }

    /// The level phase of a tick: the per-tick sleeper validity recheck
    /// (`Player.tick` 239-249) plus the deep-sleep skip (`ServerLevel.tick`).
    pub(super) fn sleep_tick(&mut self, now: Instant) {
        self.sleep_flush_edits(None);
        self.flush_portal_edits(None);
        self.sleep_recheck(now);
        let Some(due) = self.sleep_due else {
            return;
        };
        if now < due {
            return;
        }
        let pct = self.sleep_pct();
        let deep = self
            .sleepers
            .values()
            .filter(|s| now >= s.since + TICK * DEEP_SLEEP_TICKS)
            .count() as u32;
        if !(self.sleep_status.enough(pct) && deep >= self.sleep_status.needed(pct)) {
            // Re-evaluate next tick, not two: the short branch of
            // `sleep_reschedule` floors at `now + TICK`, so passing the
            // un-advanced `now` keeps the per-tick recheck cadence of
            // `Player.tick` (validator finding B1).
            self.sleep_reschedule(now);
            return;
        }
        // `moveToTimeMarker(WAKE_UP_FROM_SLEEP)` only while time advances.
        if self.rules.bool(Rule::AdvanceTime) {
            let cur = self.current_day_time(now);
            let rem = cur.rem_euclid(24000);
            let next = if rem == 0 { cur } else { cur + 24000 - rem };
            self.set_world_time(self.clock_id, next);
        }
        // `wakeUpAllPlayers`: `stopSleepInBed(false, false)`.
        self.sleep_status.sleeping = 0;
        let ids: Vec<i32> = self.sleepers.keys().copied().collect();
        for id in ids {
            self.stop_sleeping(id, false);
        }
        self.sleep_due = None;
        if self.rules.bool(Rule::AdvanceWeather)
            && let Some(env) = self.env.clone()
        {
            let mut out = Vec::new();
            env.with(now, &mut out, |s| {
                if s.weather.is_raining() {
                    s.weather.reset_cycle();
                }
            });
            self.broadcast_env(out, now);
            self.env_refresh(now);
        }
    }

    fn broadcast_env(&self, out: Vec<Vec<u8>>, at: Instant) {
        if out.is_empty() {
            return;
        }
        let packets: Arc<[Vec<u8>]> = out.into();
        for &id in self.members.keys() {
            self.critical(
                id,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets: Arc::clone(&packets),
                    at,
                },
            );
        }
    }

    /// Queues the bed's `occupied` state change (`setBlockAndUpdate`).
    /// `via` supplies the terrain when the caller holds a member's game
    /// lock (`world_ctx` would lock it again).
    fn sleep_set_occupied(
        &mut self,
        head: [i32; 3],
        occupied: bool,
        via: Option<(
            smolmc_world::collision::TerrainSnapshot,
            gameplay::BlockOwner,
        )>,
    ) {
        self.bed_edits.retain(|e| e.0 != head);
        self.bed_edits.push((head, occupied));
        self.sleep_flush_edits(via);
    }

    /// Commits queued bed edits; a busy terrain pipeline retries next tick.
    fn sleep_flush_edits(
        &mut self,
        via: Option<(
            smolmc_world::collision::TerrainSnapshot,
            gameplay::BlockOwner,
        )>,
    ) {
        if self.bed_edits.is_empty() {
            return;
        }
        let Some((terrain, blocks)) =
            via.or_else(|| self.world_ctx().map(|c| (c.terrain, c.blocks)))
        else {
            self.bed_edits.clear();
            return;
        };
        let edits: Vec<([i32; 3], Material)> = self
            .bed_edits
            .iter()
            .filter_map(|&(pos, occupied)| {
                let m = terrain.block(pos);
                m.bed().map(|_| (pos, m.bed_with_occupied(occupied)))
            })
            .filter(|&(pos, m)| terrain.block(pos) != m)
            .collect();
        if edits.is_empty() {
            self.bed_edits.clear();
            return;
        }
        let (tx, _rx) = oneshot::channel();
        match blocks.worlds.submit_terrain(
            blocks.handle,
            edits,
            false,
            None,
            crate::worlds::lighting::Reply::Control(tx),
        ) {
            Err(smolmc_world::WorldError::Busy) => {
                // Retried by the next sleep tick.
                let now = Instant::now();
                self.sleep_due = Some(self.sleep_due.map_or(now + TICK, |d| d.min(now + TICK)));
            }
            _ => self.bed_edits.clear(),
        }
    }

    /// Commits queued portal edits; a busy terrain pipeline retries next
    /// tick (through the sleep deadline).
    pub(super) fn flush_portal_edits(
        &mut self,
        via: Option<(
            smolmc_world::collision::TerrainSnapshot,
            gameplay::BlockOwner,
        )>,
    ) {
        if self.portal_edits.is_empty() {
            return;
        }
        let Some((_, blocks)) = via.or_else(|| self.world_ctx().map(|c| (c.terrain, c.blocks)))
        else {
            self.portal_edits.clear();
            return;
        };
        let (tx, _rx) = oneshot::channel();
        match blocks.worlds.submit_terrain(
            blocks.handle,
            self.portal_edits.clone(),
            false,
            None,
            crate::worlds::lighting::Reply::Control(tx),
        ) {
            Err(smolmc_world::WorldError::Busy) => {
                let now = Instant::now();
                self.sleep_due = Some(self.sleep_due.map_or(now + TICK, |d| d.min(now + TICK)));
            }
            _ => self.portal_edits.clear(),
        }
    }

    /// `ServerPlayer.stopSleepInBed(forceful = false, updateLevelList)`.
    pub(super) fn stop_sleeping(&mut self, id: i32, update_list: bool) {
        let Some(s) = self.sleepers.remove(&id) else {
            return;
        };
        if let Some(g) = self.members.get(&id).and_then(|m| m.game.as_ref()) {
            g.lock().unwrap().sleeping_pos = None;
        }
        if self.members.contains_key(&id) {
            self.broadcast_critical(
                id,
                vec![pvp::wake_up(id), pvp::sleeping_data(id, None)],
                true,
            );
        }
        self.sleep_set_occupied(s.head, false, None);
        if update_list {
            self.update_sleeping_list(None);
        }
        // `AbstractBedBlock.findStandUpPosition` fallback: above the head.
        let stand = [
            f64::from(s.head[0]) + 0.5,
            f64::from(s.head[1]) + 1.1,
            f64::from(s.head[2]) + 0.5,
        ];
        if self.members.contains_key(&id) {
            self.critical(id, gameplay::Delivery::Teleport(stand));
        }
    }

    /// `ServerGamePacketListenerImpl.handlePlayerCommand` STOP_SLEEPING.
    pub(super) fn leave_bed(&mut self, id: i32) {
        if self.sleepers.contains_key(&id) {
            self.stop_sleeping(id, true);
        }
    }

    /// A member leaves the world: its bed is freed and the status updated.
    pub(super) fn sleep_leave(&mut self, id: i32) {
        if let Some(s) = self.sleepers.remove(&id) {
            if let Some(g) = self.members.get(&id).and_then(|m| m.game.as_ref()) {
                g.lock().unwrap().sleeping_pos = None;
            }
            self.sleep_set_occupied(s.head, false, None);
        }
        // Counted like a spectator: it is no longer in the level.
        self.update_sleeping_list(Some((id, 3)));
    }

    /// `AbstractBedBlock.useWithoutItem` for a bed at `clicked`. Returns the
    /// packets for the clicking player, or `None` when the click is not on
    /// a complete bed (`InteractionResult.CONSUME`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn bed_use(
        &mut self,
        id: i32,
        clicked: [i32; 3],
        terrain: &smolmc_world::collision::TerrainSnapshot,
        game: &mut gameplay::State,
        position: [f64; 3],
        now: Instant,
    ) -> Option<Vec<Vec<u8>>> {
        let state = terrain.block(clicked);
        let (facing, _, head_part) = state.bed()?;
        let toward = if head_part {
            [-facing[0], -facing[1]]
        } else {
            facing
        };
        let other = [clicked[0] + toward[0], clicked[1], clicked[2] + toward[1]];
        let other_state = terrain.block(other);
        if other_state.block().name != state.block().name
            || other_state.bed().is_none_or(|(_, _, h)| h == head_part)
        {
            return None;
        }
        let head = if head_part { clicked } else { other };
        let head_state = terrain.block(head);
        let mut out = Vec::new();
        if head_state.bed().is_some_and(|(_, occupied, _)| occupied) {
            out.push(overlay("block.minecraft.bed.occupied", vec![]));
            return Some(out);
        }
        // `startSleepInBed`.
        if self.sleepers.contains_key(&id) || game.dead {
            return Some(out);
        }
        let reachable = |b: [i32; 3]| {
            (position[0] - (f64::from(b[0]) + 0.5)).abs() <= 3.0
                && (position[1] - f64::from(b[1])).abs() <= 2.0
                && (position[2] - (f64::from(b[2]) + 0.5)).abs() <= 3.0
        };
        let foot = [head[0] - facing[0], head[1], head[2] - facing[1]];
        if !(reachable(head) || reachable(foot)) {
            out.push(overlay("block.minecraft.bed.too_far_away", vec![]));
            return Some(out);
        }
        if terrain.block([head[0], head[1] + 1, head[2]]).suffocating()
            || terrain.block([foot[0], foot[1] + 1, foot[2]]).suffocating()
        {
            out.push(overlay("block.minecraft.bed.obstructed", vec![]));
            return Some(out);
        }
        // `setRespawnPosition(..., true)`: the message only for a new spot.
        // SmolMC keeps the clicked half as the stored respawn block (its
        // respawn path stands the player there), so either half counts as
        // the same bed.
        let foot_or_head = |p: [i32; 3]| p == head || p == foot;
        let same = game
            .respawn_pos
            .is_some_and(|p| foot_or_head(p.map(|v| v.floor() as i32)))
            || game.respawn_pos.is_none() && game.player.spawn.is_some_and(|s| foot_or_head(s.pos));
        if !same {
            out.push(
                system_chat(
                    &Component::translatable("block.minecraft.set_spawn", vec![]),
                    false,
                )
                .unwrap_or_default(),
            );
        }
        game.respawn_pos = Some([
            f64::from(clicked[0]) + 0.5,
            f64::from(clicked[1]) + 0.5625,
            f64::from(clicked[2]) + 0.5,
        ]);
        // `setRespawnPosition(blockpos, getYRot(), true)`: the stand-up side
        // flip and look-at yaw derive from the yaw at use.
        game.respawn_yaw = self
            .members
            .get(&id)
            .map_or(0.0, |m| m.pending.lock().unwrap().latest.state.rotation[0]);
        let (rain, thunder) = self.env.as_ref().map_or((0.0, 0.0), |e| e.weather_levels());
        if !dark_outside(self.current_day_time(now), rain, thunder) {
            out.push(overlay("block.minecraft.bed.no_sleep", vec![]));
            return Some(out);
        }
        if game.mode != 1 {
            let c = [
                f64::from(head[0]) + 0.5,
                f64::from(head[1]),
                f64::from(head[2]) + 0.5,
            ];
            let bed_box = [
                c[0] - 8.0,
                c[1] - 5.0,
                c[2] - 8.0,
                c[0] + 8.0,
                c[1] + 5.0,
                c[2] + 8.0,
            ];
            let unsafe_ = self.mobs.entities.values().any(|m| {
                if !m.kind.is_hostile() || m.health <= 0.0 {
                    return false;
                }
                let (hw, h) = m.kind.dims();
                let p = m.position;
                p[0] - hw < bed_box[3]
                    && p[0] + hw > bed_box[0]
                    && p[1] < bed_box[4]
                    && p[1] + h > bed_box[1]
                    && p[2] - hw < bed_box[5]
                    && p[2] + hw > bed_box[2]
            });
            if unsafe_ {
                out.push(overlay("block.minecraft.bed.not_safe", vec![]));
                return Some(out);
            }
        }
        // `LivingEntity.startSleeping`.
        game.sleeping_pos = Some(head);
        self.sleepers.insert(id, Sleeper { head, since: now });
        let via = game.blocks.clone().map(|b| (terrain.clone(), b));
        self.sleep_set_occupied(head, true, via);
        self.broadcast_critical(id, vec![pvp::sleeping_data(id, Some(head))], true);
        self.critical(
            id,
            gameplay::Delivery::Teleport([
                f64::from(head[0]) + 0.5,
                f64::from(head[1]) + 0.6875,
                f64::from(head[2]) + 0.5,
            ]),
        );
        // `ServerPlayer.startSleepInBed` (1399-1403): a successful sleep
        // fires `CriteriaTriggers.SLEPT_IN_BED.trigger(this)` (the bed can
        // set spawn — always true for standard beds,
        // `BedRule.CAN_SLEEP_WHEN_DARK`); the first completion is announced
        // to every player by `PlayerAdvancements.award` (227-235) while
        // `show_advancement_messages` is on. The grant is not gated by the
        // rule (same split as the arrow criteria).
        if game.advancements.award(crate::advancements::SLEPT_IN_BED) {
            let name = self.members[&id].profile.name.clone();
            self.announce_advancement(&name, crate::advancements::SLEPT_IN_BED_TITLE);
        }
        if self.sleep_pct() > 100 {
            out.push(overlay("sleep.not_possible", vec![]));
        }
        // The clicking member's game is locked by the caller.
        self.update_sleeping_list(Some((id, game.mode)));
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darkness_flips_at_vanilla_ticks() {
        let flips: Vec<(i64, bool)> = (1..24000)
            .filter(|&t| dark_outside(t, 0.0, 0.0) != dark_outside(t - 1, 0.0, 0.0))
            .map(|t| (t, dark_outside(t, 0.0, 0.0)))
            .collect();
        assert_eq!(flips, vec![(12523, true), (23478, false)]);
        // Noon: a full thunderstorm is dark, full rain is not.
        assert!(dark_outside(6000, 1.0, 1.0));
        assert!(!dark_outside(6000, 1.0, 0.0));
    }

    #[test]
    fn sleepers_needed() {
        let s = SleepStatus {
            active: 2,
            sleeping: 1,
        };
        assert_eq!(s.needed(100), 2);
        assert_eq!(s.needed(50), 1);
        assert_eq!(s.needed(0), 1);
        assert!(s.enough(50) && !s.enough(100));
    }
}
