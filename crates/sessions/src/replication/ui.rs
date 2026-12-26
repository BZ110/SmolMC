//! Per-world scoreboard sidebar, bossbar, title, and actionbar UI state.
use super::*;
use smolmc_protocol_777::{presence::{self, EntitySnapshot}, ui as wire};
use std::collections::HashMap;

const SB_OBJECTIVE: &str = "smolmc_sb";

pub(crate) fn clear_sidebar() -> Vec<u8> {
    wire::set_objective(SB_OBJECTIVE, 1, "", 0)
}
const MAX_SCOREBOARD_LINES: usize = 15;
const MAX_BOSSBARS: usize = 8;

#[derive(Clone, Debug)]
struct ScoreboardState {
    title: String,
    lines: Vec<(String, i32)>,
}

#[derive(Clone, Debug)]
struct BossBarState {
    uuid: [u8; 16],
    title: String,
    progress: f32,
    color: i32,
    overlay: i32,
}

#[derive(Default)]
pub(super) struct UiState {
    scoreboard: Option<ScoreboardState>,
    bossbars: HashMap<String, BossBarState>,
}

fn bossbar_uuid(key: &str) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    let mut h1: u64 = 0xcbf2_9ce4_8422_2325;
    let mut h2: u64 = 0x1000_0000_01b3_5555;
    for &b in key.as_bytes() {
        h1 ^= u64::from(b);
        h1 = h1.wrapping_mul(0x0100_0000_01b3);
        h2 ^= u64::from(b).wrapping_mul(31);
        h2 = h2.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    bytes[..8].copy_from_slice(&h1.to_be_bytes());
    bytes[8..].copy_from_slice(&h2.to_be_bytes());
    // Mark RFC 4122 v4-like variant bits so clients always accept the UUID cleanly.
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    bytes
}

impl UiState {
    pub(super) fn is_empty(&self) -> bool {
        self.scoreboard.is_none() && self.bossbars.is_empty()
    }

    pub(super) fn sync_to_joiner(&self) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        if let Some(sb) = &self.scoreboard {
            packets.push(wire::set_objective(SB_OBJECTIVE, 0, &sb.title, 0));
            packets.push(wire::set_display_objective(1, SB_OBJECTIVE));
            for (owner, score) in &sb.lines {
                packets.push(wire::set_score(owner, SB_OBJECTIVE, *score, None));
            }
        }
        for bar in self.bossbars.values() {
            packets.push(wire::boss_event_add(
                &bar.uuid,
                &bar.title,
                bar.progress,
                bar.color,
                bar.overlay,
                0,
            ));
        }
        packets
    }
}

impl InstanceDir {
    fn ui_broadcast(&self, packets: Vec<Vec<u8>>) {
        if packets.is_empty() || self.members.is_empty() {
            return;
        }
        let shared: Arc<[Vec<u8>]> = Arc::from(packets);
        let at = Instant::now();
        for &id in self.members.keys() {
            self.critical(
                id,
                gameplay::Delivery::Packets {
                    entity: None,
                    packets: Arc::clone(&shared),
                    at,
                },
            );
        }
    }

    pub(super) fn ui_set_scoreboard(&mut self, title: String, lines: Vec<(String, i32)>) {
        let mut packets = Vec::new();
        if title.is_empty() {
            if self.ui.scoreboard.take().is_some() {
                packets.push(wire::set_objective(SB_OBJECTIVE, 1, "", 0));
            }
            self.ui_broadcast(packets);
            return;
        }
        let capped: Vec<(String, i32)> = lines.into_iter().take(MAX_SCOREBOARD_LINES).collect();
        if let Some(old) = &self.ui.scoreboard {
            for (old_owner, _) in &old.lines {
                if !capped.iter().any(|(o, _)| o == old_owner) {
                    packets.push(wire::reset_score(old_owner, Some(SB_OBJECTIVE)));
                }
            }
            packets.push(wire::set_objective(SB_OBJECTIVE, 2, &title, 0));
        } else {
            packets.push(wire::set_objective(SB_OBJECTIVE, 0, &title, 0));
            packets.push(wire::set_display_objective(1, SB_OBJECTIVE));
        }
        for (owner, score) in &capped {
            packets.push(wire::set_score(owner, SB_OBJECTIVE, *score, None));
        }
        self.ui.scoreboard = Some(ScoreboardState {
            title,
            lines: capped,
        });
        self.ui_broadcast(packets);
    }

    pub(super) fn ui_set_bossbar(
        &mut self,
        key: String,
        title: String,
        progress: f32,
        color: i32,
        overlay: i32,
        remove: bool,
    ) {
        if remove {
            if let Some(bar) = self.ui.bossbars.remove(&key) {
                self.ui_broadcast(vec![wire::boss_event_remove(&bar.uuid)]);
            }
            return;
        }
        let clamped = progress.clamp(0.0, 1.0);
        if let Some(existing) = self.ui.bossbars.get_mut(&key) {
            let mut pkts = Vec::new();
            if existing.title != title {
                existing.title = title;
                pkts.push(wire::boss_event_name(&existing.uuid, &existing.title));
            }
            if (existing.progress - clamped).abs() > 1e-4 {
                existing.progress = clamped;
                pkts.push(wire::boss_event_progress(&existing.uuid, clamped));
            }
            self.ui_broadcast(pkts);
            return;
        }
        if self.ui.bossbars.len() >= MAX_BOSSBARS {
            return;
        }
        let uuid = bossbar_uuid(&key);
        let pkt = wire::boss_event_add(&uuid, &title, clamped, color, overlay, 0);
        self.ui.bossbars.insert(
            key,
            BossBarState {
                uuid,
                title,
                progress: clamped,
                color,
                overlay,
            },
        );
        self.ui_broadcast(vec![pkt]);
    }

    pub(super) fn ui_send_title(
        &self,
        entity: Option<i32>,
        title: &str,
        subtitle: &str,
        fade_in: i32,
        stay: i32,
        fade_out: i32,
    ) {
        let pkts = if title.is_empty() && subtitle.is_empty() {
            vec![wire::clear_titles(false)]
        } else {
            let mut p = vec![
                wire::set_titles_animation(fade_in, stay, fade_out),
                wire::set_title_text(title),
            ];
            if !subtitle.is_empty() {
                p.push(wire::set_subtitle_text(subtitle));
            }
            p
        };
        if let Some(id) = entity {
            if self.members.contains_key(&id) {
                self.critical(id, gameplay::Delivery::packets(None, pkts));
            }
        } else {
            self.ui_broadcast(pkts);
        }
    }

    pub(super) fn ui_send_actionbar(&self, entity: Option<i32>, text: &str) {
        let pkt = vec![wire::set_action_bar_text(text)];
        if let Some(id) = entity {
            if self.members.contains_key(&id) {
                self.critical(id, gameplay::Delivery::packets(None, pkt));
            }
        } else {
            self.ui_broadcast(pkt);
        }
    }

    pub(super) fn handle_world_op(&mut self, op: WorldOp) {
        match op {
            WorldOp::SetScoreboard { title, lines } => self.ui_set_scoreboard(title, lines),
            WorldOp::SetBossBar {
                key,
                title,
                progress,
                color,
                overlay,
                remove,
            } => self.ui_set_bossbar(key, title, progress, color, overlay, remove),
            WorldOp::SetTimeFull {
                clock_id,
                ticks,
                add,
                paused,
                rate,
            } => {
                let now = Instant::now();
                let frozen = self.time_frozen;
                if Some(clock_id) == crate::env::world_clock_id("minecraft:the_end") {
                    // `ServerClockManager.modifyClock` on the End clock.
                    let c = self.split_end_clock(now);
                    c.rebase(now, frozen);
                    if let Some(p) = paused {
                        c.paused = p;
                        if !p && c.rate <= 0.0 {
                            c.rate = 1.0;
                        }
                    }
                    if let Some(r) = rate {
                        c.rate = r;
                    }
                    if let Some(t) = ticks {
                        c.total = t.max(0);
                        c.partial = 0.0;
                    } else if let Some(delta) = add {
                        c.total = (c.total + delta).max(0);
                    }
                    self.broadcast_end_clock(now);
                    self.publish_clocks(now);
                    return;
                }
                self.split_end_clock(now);
                self.rebase_overworld_clock(now);
                if let Some(p) = paused {
                    self.time_paused = p;
                    // A static arena clock (rate 0) starts at rate 1.
                    if !p && self.time_rate <= 0.0 {
                        self.time_rate = 1.0;
                    }
                    self.sync_shared_clock(self.day_time, true);
                }
                if let Some(r) = rate {
                    self.time_rate = r;
                }
                if ticks.is_none() && add.is_none() {
                    // `modifyClock` broadcasts the clock with its partial tick.
                    let pkt = smolmc_protocol_777::play::set_time_full(
                        self.current_game_time(now),
                        clock_id,
                        self.day_time,
                        self.time_partial as f32,
                        self.overworld_clock().net_rate(frozen),
                    );
                    self.clock_id = clock_id;
                    self.sync_shared_clock(self.day_time, true);
                    self.broadcast_clock_packet(pkt, now);
                    self.publish_clocks(now);
                    return;
                }
                let next = if let Some(t) = ticks {
                    t
                } else {
                    (self.day_time + add.unwrap_or(0)).max(0)
                };
                let partial = if ticks.is_some() {
                    0.0
                } else {
                    self.time_partial
                };
                self.set_world_time(clock_id, next);
                if partial != 0.0 {
                    self.time_partial = partial;
                }
            }
            WorldOp::Summon { what, pos, reply } => {
                let now = Instant::now();
                let ok = match what {
                    super::Summoned::Tnt { fuse, motion } => {
                        self.sim_summon_tnt(pos, motion, fuse, None)
                    }
                    super::Summoned::Lightning => self.sim_summon_lightning(pos),
                    super::Summoned::Snowball { motion } => self.sim_spawn_throwable(
                        0,
                        super::entities::ThrowableKind::Snowball,
                        pos,
                        motion,
                        now,
                    ),
                    super::Summoned::Egg { motion } => self.sim_spawn_throwable(
                        0,
                        super::entities::ThrowableKind::Egg,
                        pos,
                        motion,
                        now,
                    ),
                    super::Summoned::EnderPearl { motion } => self.sim_spawn_throwable(
                        0,
                        super::entities::ThrowableKind::EnderPearl,
                        pos,
                        motion,
                        now,
                    ),
                    super::Summoned::Arrow { motion } => self
                        .sim_spawn_arrow(
                            0,
                            pos,
                            motion,
                            2.0,
                            false,
                            false,
                            0,
                            0,
                            super::entities::ArrowPayload::None,
                            now,
                        )
                        .is_some(),
                    super::Summoned::SmallFireball { motion, owner, .. } => self
                        .sim_spawn_hurting(
                            super::entities::HurtingKind::SmallFireball,
                            pos,
                            motion,
                            owner,
                            now,
                        )
                        .is_some(),
                    super::Summoned::LlamaSpit { motion, owner } => self
                        .sim_spawn_hurting(
                            super::entities::HurtingKind::LlamaSpit,
                            pos,
                            motion,
                            owner,
                            now,
                        )
                        .is_some(),
                    super::Summoned::WitherSkull { motion, owner, .. } => self
                        .sim_spawn_hurting(
                            super::entities::HurtingKind::WitherSkull,
                            pos,
                            motion,
                            owner,
                            now,
                        )
                        .is_some(),
                    super::Summoned::Fireball { motion, owner, .. } => self
                        .sim_spawn_hurting(
                            super::entities::HurtingKind::Fireball,
                            pos,
                            motion,
                            owner,
                            now,
                        )
                        .is_some(),
                    super::Summoned::DragonFireball { motion, owner, .. } => self
                        .sim_spawn_hurting(
                            super::entities::HurtingKind::DragonFireball,
                            pos,
                            motion,
                            owner,
                            now,
                        )
                        .is_some(),
                    super::Summoned::EvokerFangs { warmup, owner } => {
                        self.sim_spawn_fangs(pos, warmup, owner, now).is_some()
                    }
                    super::Summoned::WindCharge { motion } => self.sim_spawn_special(
                        super::entities::SpecialKind::WindCharge,
                        pos,
                        motion,
                        true,
                        None,
                    ),
                    super::Summoned::BreezeWindCharge { motion } => self.sim_spawn_special(
                        super::entities::SpecialKind::BreezeWindCharge,
                        pos,
                        motion,
                        true,
                        None,
                    ),
                    super::Summoned::ShulkerBullet {
                        target_delta,
                        target,
                        owner,
                    } => self.sim_spawn_shulker_bullet(pos, target_delta, target, owner),
                    super::Summoned::BlockDisplay => self.sim_spawn_special(
                        super::entities::SpecialKind::BlockDisplay,
                        pos,
                        [0.; 3],
                        true,
                        None,
                    ),
                    super::Summoned::ItemDisplay => self.sim_spawn_special(
                        super::entities::SpecialKind::ItemDisplay,
                        pos,
                        [0.; 3],
                        true,
                        None,
                    ),
                    super::Summoned::TextDisplay => self.sim_spawn_special(
                        super::entities::SpecialKind::TextDisplay,
                        pos,
                        [0.; 3],
                        true,
                        None,
                    ),
                    super::Summoned::Marker { name } => self.sim_spawn_special(
                        super::entities::SpecialKind::Marker,
                        pos,
                        [0.; 3],
                        true,
                        name,
                    ),
                    super::Summoned::Interaction { response } => self.sim_spawn_special(
                        super::entities::SpecialKind::Interaction,
                        pos,
                        [0.; 3],
                        response,
                        None,
                    ),
                    super::Summoned::EndCrystal { invulnerable } => self.sim_spawn_special(
                        super::entities::SpecialKind::EndCrystal { invulnerable },
                        pos,
                        [0.; 3],
                        true,
                        None,
                    ),
                    super::Summoned::ExperienceOrb {
                        value,
                        count,
                        age,
                        no_gravity,
                        uuid,
                    } => self.sim_spawn_experience_orb(
                        pos,
                        value,
                        count,
                        age,
                        no_gravity,
                        uuid,
                    ),
                    super::Summoned::Item {
                        stack,
                        motion,
                        no_gravity,
                        age,
                        pickup_delay,
                        owner,
                        uuid,
                    } => self.sim_summon_item(
                        pos,
                        stack,
                        motion,
                        no_gravity,
                        age,
                        pickup_delay,
                        owner,
                        uuid,
                    ),
                };
                let _ = reply.send(ok);
            }
            WorldOp::SummonProjectile { what, pos, reply } => {
                let now = Instant::now();
                let id = match what {
                    super::Summoned::SmallFireball { motion, owner, .. } => self.sim_spawn_hurting(
                        super::entities::HurtingKind::SmallFireball,
                        pos,
                        motion,
                        owner,
                        now,
                    ),
                    super::Summoned::WitherSkull { motion, owner, .. } => self.sim_spawn_hurting(
                        super::entities::HurtingKind::WitherSkull,
                        pos,
                        motion,
                        owner,
                        now,
                    ),
                    super::Summoned::EvokerFangs { warmup, owner } => {
                        self.sim_spawn_fangs(pos, warmup, owner, now)
                    }
                    _ => None,
                };
                let _ = reply.send(id.unwrap_or(0));
            }
            WorldOp::SpawnMob {
                kind,
                pos,
                equipment,
                body,
                head,
                color,
                stand,
                hang,
                veh,
                creeper,
                owner,
                no_ai,
                no_gravity,
                uuid,
                health,
                anger,
                air,
                fire,
                moistness,
                age,
                age_locked,
                size,
                reply,
            } => {
                let spawned = self
                    .sim_spawn_mob(kind, pos, equipment, body, Instant::now())
                    .unwrap_or(0);
                if spawned != 0
                    && let Some(mob) = self.mobs.entities.get_mut(&spawned)
                {
                    mob.stand_invisible = stand.invisible;
                    mob.stand_marker = stand.marker;
                    mob.stand_invulnerable = stand.invulnerable;
                    mob.hang_fixed = hang.fixed;
                    mob.hang_invulnerable = hang.invulnerable;
                    mob.hang_item = hang.item;
                    mob.hang_facing = hang.facing;
                    // `VehicleEntity` summon NBT: the motion lands before
                    // the first tick's physics; the spawn motion packet
                    // already went out with zero (LIMIT: the fixture's
                    // assertions read the post-tick state).
                    mob.velocity = veh.motion;
                    mob.veh_no_gravity = veh.no_gravity;
                    mob.veh_invulnerable = veh.invulnerable;
                    // `Entity.setNoGravity` (the generic `NoGravity:1b`
                    // summon NBT).
                    mob.no_gravity = no_gravity;
                    // `Entity.readAdditionalSaveData` (:2342):
                    // `setRemainingFireTicks(getShortOr("Fire", 0))`.
                    if let Some(fire) = fire {
                        mob.fire_ticks = fire.max(0);
                    }
                    // `Equipment.head`: the sun-protection helmet
                    // `Mob.burnUndead` wears.
                    mob.head = head;
                    // `Sheep` `Color` summon NBT: the starting wool colour.
                    if let (Some(color), Some(coat)) = (color, mob.coat.as_mut()) {
                        coat.color = (color & 15) as u8;
                    }
                }
                // `AgeableMob.readAdditionalSaveData` (`AgeableMob.java:176-183`):
                // `Age` flips the baby flag (index 16) for a negative age
                // (the growth countdown mirrors it), `AgeLocked` sets index
                // 17; a positive age is the post-breeding cooldown. LIMIT:
                // the `canBeABaby`/`CANNOT_BE_AGE_LOCKED` gates unmodelled.
                if let Some(age) = age
                    && let Some(mob) = self.mobs.entities.get_mut(&spawned)
                {
                    mob.baby = age < 0;
                    mob.growth = (-age).max(0);
                    mob.breed_cd = age.max(0) as u32;
                    let viewers = mob.viewers.clone();
                    if mob.baby {
                        self.broadcast_mob(&viewers, vec![super::mobs::baby_meta(spawned, true)]);
                    }
                }
                if age_locked
                    && let Some(mob) = self.mobs.entities.get_mut(&spawned)
                {
                    mob.age_locked = true;
                    let viewers = mob.viewers.clone();
                    self.broadcast_mob(&viewers, vec![super::mobs::age_locked_meta(spawned, true)]);
                }
                // `AbstractCubeMob.readAdditionalSaveData` (:111): the
                // `Size` tag is 0-based; the mob carries `tag + 1` with
                // `size²` max health (`setCubeMobHealth`). LIMIT: only the
                // summon tag reshapes health; tag-less summons keep the
                // registry default.
                if let Some(size_tag) = size
                    && spawned != 0
                    && kind.is_cube()
                {
                    let sync = self.mobs.entities.get_mut(&spawned).map(|mob| {
                        let size = (size_tag + 1).clamp(1, 127) as u32;
                        mob.cube_size = size;
                        mob.health = (size * size) as f32;
                        (size, mob.health, mob.viewers.clone())
                    });
                    if let Some((size, health, viewers)) = sync {
                        self.broadcast_mob(
                            &viewers,
                            vec![
                                pvp::metadata(spawned, health),
                                super::mobs::cube_size_meta(spawned, size),
                            ],
                        );
                    }
                }
                // `TamableAnimal` owner: resolve the summon NBT UUID to
                // the owner's entity id via the member roster. `NoAI`,
                // the mob's own fixed `UUID` (a projectile `Owner` resolves
                // back to it) and `Health` land on the spawned mob.
                if spawned != 0
                    && (owner.is_some() || no_ai || uuid.is_some() || health.is_some())
                    && let Some(mob) = self.mobs.entities.get_mut(&spawned)
                {
                    if let Some(owner_uuid) = owner {
                        mob.owner = self
                            .members
                            .iter()
                            .find(|(_, m)| m.profile.uuid == owner_uuid)
                            .map(|(id, _)| *id);
                    }
                    mob.no_ai = no_ai;
                    mob.uuid = uuid;
                    if let Some(h) = health {
                        mob.health = h.max(0.0);
                    }
                }
                // `NeutralMob.readPersistentAngerSaveData`: resolve the
                // `angry_at` UUID to the member; `AngerTime` ticks at 20 TPS.
                if let Some((uuid, ticks)) = anger
                    && spawned != 0
                    && let Some(pid) = self
                        .members
                        .iter()
                        .find(|(_, m)| m.profile.uuid == uuid)
                        .map(|(id, _)| *id)
                    && let Some(mob) = self.mobs.entities.get_mut(&spawned)
                {
                    mob.anger_target = Some((
                        pid,
                        Instant::now() + std::time::Duration::from_millis(ticks.max(0) as u64 * 50),
                    ));
                }
                // `Axolotl`/`Dolphin` water-state summon NBT.
                if spawned != 0 && (air.is_some() || moistness.is_some()) {
                    let Some(mob) = self.mobs.entities.get_mut(&spawned) else {
                        unreachable!()
                    };
                    mob.air = air;
                    mob.moistness = moistness;
                }
                // `Creeper.readAdditionalSaveData`: `powered` →
                // DATA_IS_POWERED (17), `Fuse` → maxSwell, `ExplosionRadius`
                // → blast radius, `ignited` → swell dir 1 from the first
                // tick.
                if spawned != 0 && creeper != CreeperFlags::default() {
                    let Some(mob) = self.mobs.entities.get_mut(&spawned) else {
                        unreachable!()
                    };
                    mob.apply_creeper_nbt(creeper);
                    let viewers = mob.viewers.clone();
                    self.broadcast_mob(
                        &viewers,
                        vec![smolmc_protocol_777::pvp::creeper_meta(
                            spawned,
                            i32::from(creeper.ignited),
                            creeper.powered,
                            creeper.ignited,
                        )],
                    );
                }
                // The spawn packets went out before the NBT flags landed;
                // a frame's content follows as its own `DATA_ITEM` update.
                if spawned != 0
                    && let Some(item) = hang.item
                {
                    let viewers = self.mobs.entities[&spawned].viewers.clone();
                    self.broadcast_mob(
                        &viewers,
                        vec![smolmc_protocol_777::items::metadata_at(spawned, 9, item)],
                    );
                }
                if let Some(tx) = reply {
                    let _ = tx.send(spawned);
                }
            }
            WorldOp::Ride {
                rider,
                vehicle,
                reply,
            } => {
                let veh = match vehicle {
                    super::VehicleRef::Entity(id) => Some(id),
                    super::VehicleRef::NearestMob { kind, from } => self
                        .mobs
                        .entities
                        .iter()
                        .filter(|(_, m)| m.kind == kind)
                        .min_by(|(_, a), (_, b)| {
                            let d2 = |m: &mobs::Mob| {
                                m.position
                                    .iter()
                                    .zip(from)
                                    .map(|(x, y)| (x - y).powi(2))
                                    .sum::<f64>()
                            };
                            d2(a).total_cmp(&d2(b))
                        })
                        .map(|(&id, _)| id),
                };
                let mounted = veh.is_some_and(|v| self.mount_vehicle(rider, v, Instant::now()));
                if let Some(tx) = reply {
                    let _ = tx.send(mounted);
                }
            }
            WorldOp::Dismount { rider, reply } => {
                let veh = self
                    .mobs
                    .entities
                    .iter()
                    .find(|(_, m)| m.passengers.contains(&rider))
                    .map(|(&id, _)| id);
                let had = veh.is_some();
                if let Some(veh) = veh {
                    self.eject_passengers(veh);
                }
                if let Some(tx) = reply {
                    let _ = tx.send(had);
                }
            }
            WorldOp::KillMobs { kind, reply } => {
                let killed = self.kill_mobs_of_kind(kind, Instant::now());
                if let Some(tx) = reply {
                    let _ = tx.send(killed);
                }
            }
            WorldOp::TeleportMob {
                kind,
                from,
                dest,
                reply,
            } => {
                let moved = self.sim_teleport_mob(kind, from, dest);
                if let Some(tx) = reply {
                    let _ = tx.send(moved);
                }
            }
            WorldOp::TeleportOrbs { pos, reply } => {
                let mut moved = 0;
                let ids: Vec<i32> = self.sim.orbs.keys().copied().collect();
                let mut syncs: Vec<(i32, std::collections::HashSet<i32>)> = Vec::new();
                for id in ids {
                    let Some(orb) = self.sim.orbs.get_mut(&id) else {
                        continue;
                    };
                    orb.position = pos;
                    orb.velocity = [0.; 3];
                    moved += 1;
                    syncs.push((id, orb.viewers.clone()));
                }
                for (id, mut viewers) in syncs {
                    let snapshot = EntitySnapshot {
                        position: pos,
                        rotation: [0.; 2],
                        on_ground: true,
                        crouching: false,
                        sprinting: false,
                    };
                    let pkts = vec![presence::position(id, snapshot)];
                    self.sim_sync_viewers(id, pos, &mut viewers, &[], &pkts);
                }
                if let Some(tx) = reply {
                    let _ = tx.send(moved);
                }
            }
            // `ServerClockManager.tick` stops while `advance_time` is
            // false; `onGameRuleChanged` broadcasts a full clock sync.
            WorldOp::AdvanceTime { enabled } => {
                let now = Instant::now();
                if let Some(c) = self.end_clock.as_mut() {
                    c.rebase(now, self.time_frozen);
                }
                self.rebase_overworld_clock(now);
                self.time_frozen = !enabled;
                self.sync_shared_clock(self.day_time, false);
                let pkt = self.clock_full_sync(now);
                self.broadcast_clock_packet(pkt, now);
                self.publish_clocks(now);
            }
            WorldOp::QueryClock { clock, reply } => {
                let now = Instant::now();
                let (day_time, paused, rate) = if clock == 1 {
                    let c = self.end_clock.unwrap_or_else(|| self.overworld_clock());
                    (self.end_clock_state(now).0, c.paused, c.rate)
                } else {
                    (self.current_day_time(now), self.time_paused, self.time_rate)
                };
                let _ = reply.send(super::ClockState {
                    day_time,
                    paused,
                    game_time: self.current_game_time(now),
                    rate,
                    clock,
                });
            }
            WorldOp::CommandBlocks {
                destroyed,
                updated,
                items,
                furnaces,
            } => {
                self.command_blocks(&destroyed, &updated, &items, &furnaces);
            }
            WorldOp::CommandDamageMob {
                target,
                by,
                amount,
                type_id,
                reply,
            } => {
                let hurt =
                    self.apply_command_damage_mob(target, by, amount, type_id, Instant::now());
                if let Some(reply) = reply {
                    let _ = reply.send(hurt);
                }
            }
            WorldOp::EnvWake => self.env_refresh(Instant::now()),
            WorldOp::PortalUpdate { changed } => self.portal_update(&changed, &[]),
            WorldOp::GravityQueue { positions } => {
                for pos in positions {
                    self.sim.queue_gravity(pos);
                }
            }
            WorldOp::WorldInfo { reply } => {
                let now = Instant::now();
                let _ = reply.send((
                    self.members.len(),
                    self.mobs.entities.len(),
                    self.current_day_time(now),
                ));
            }
            WorldOp::QuerySim { reply } => {
                // `NbtPredicate.getEntityTagToCompare` saves the entity;
                // SmolMC reports the modeled state: kind, position and the
                // interaction's recorded `attack` PlayerAction.
                let infos: Vec<super::SimEntityInfo> = self
                    .sim
                    .specials
                    .iter()
                    .map(|(&id, s)| super::SimEntityInfo {
                        id,
                        kind: s.kind.registry_name(),
                        position: s.position,
                        attack: s.attack,
                    })
                    .collect();
                let _ = reply.send(infos);
            }
            WorldOp::QueryDrop { uuid, reply } => {
                // `ItemEntity`/`ExperienceOrb.addAdditionalSaveData` fields
                // for `/data get`.
                let snap = self
                    .drops
                    .entities
                    .values()
                    .find(|item| item.uuid == Some(uuid))
                    .map(|item| {
                        super::EntitySnap::Item(super::DropSnapshot {
                            age: item.age,
                            pickup_delay: item.pickup_delay,
                            item_id: smolmc_protocol_777::items::item_name(
                                item.stack.id() as usize,
                            )
                            .to_owned(),
                            count: item.stack.count().max(0) as u8,
                            no_gravity: item.no_gravity,
                        })
                    })
                    .or_else(|| {
                        self.sim
                            .orbs
                            .values()
                            .find(|orb| orb.uuid == Some(uuid))
                            .map(|orb| {
                                super::EntitySnap::Orb(super::OrbSnapshot {
                                    value: orb.value,
                                    count: orb.count,
                                    age: orb.age,
                                })
                            })
                    });
                let _ = reply.send(snap);
            }
        }
    }

    pub(super) fn handle_player_op(&mut self, entity: i32, op: PlayerOp) {
        if !self.members.contains_key(&entity) {
            #[cfg(all(test, feature = "vanilla-likeness"))]
            if let PlayerOp::SetVitals { reply, .. } = op {
                let _ = reply.send(false);
            }
            return;
        }
        match op {
            PlayerOp::SendTitle {
                title,
                subtitle,
                fade_in,
                stay,
                fade_out,
            } => self.ui_send_title(Some(entity), &title, &subtitle, fade_in, stay, fade_out),
            PlayerOp::SendActionBar(text) => self.ui_send_actionbar(Some(entity), &text),
            PlayerOp::GiveEffect {
                kind,
                amplifier,
                duration_ticks,
                show_particles,
                show_icon,
            } => self.apply_effect(
                entity,
                kind,
                amplifier,
                duration_ticks,
                show_particles,
                show_icon,
                Instant::now(),
            ),
            PlayerOp::ClearEffects => self.clear_effects(entity),
            #[cfg(all(test, feature = "vanilla-likeness"))]
            PlayerOp::SetVitals {
                health,
                food,
                saturation,
                exhaustion,
                reply,
            } => {
                let applied =
                    if let Some(g) = self.members.get(&entity).and_then(|m| m.game.clone()) {
                        let pkt = {
                            let mut game = g.lock().unwrap();
                            game.health = health;
                            game.food = food;
                            game.saturation = saturation;
                            game.exhaustion = exhaustion;
                            game.arm_food_tick(Instant::now());
                            game.health_packet()
                        };
                        self.critical(entity, gameplay::Delivery::packets(None, vec![pkt]));
                        // `FoodData.tick` runs every tick regardless of how
                        // food hit 0 (`ServerPlayer.java:750`), so the armed
                        // food deadline must enter the block-deadline heap
                        // here exactly like the move path's
                        // `sync_deadline()` (lib.rs move handler) — otherwise
                        // an idle player's starvation chain never fires
                        // (`process_block_deadlines` visits registered
                        // entries only).
                        self.sync_block_deadline(entity);
                        true
                    } else {
                        false
                    };
                let _ = reply.send(applied);
            }
            PlayerOp::SetGameMode(mode) => {
                // The connection applies `ServerPlayer.setGameMode` in
                // delivery order: it drops an unchanged mode and sends the
                // whole packet sequence, including the list broadcast.
                self.critical(entity, gameplay::Delivery::GameMode(mode));
                // `changeGameModeForPlayer` -> `updateSleepingPlayerList`.
                self.update_sleeping_list(Some((entity, i32::from(mode))));
            }
            PlayerOp::StopSleeping => self.leave_bed(entity),
            PlayerOp::RecipeBook { give, take } => {
                // `ServerPlayer.awardRecipes` / `resetRecipes`
                // (`RecipeCommand.java`): mutate the `ServerRecipeBook`
                // and notify the owner (ADD flags=3 / REMOVE 0x4c).
                if let Some(g) = self.members.get(&entity).and_then(|m| m.game.clone()) {
                    let mut packets = Vec::new();
                    {
                        let mut game = g.lock().unwrap();
                        let added: Vec<u16> = give
                            .into_iter()
                            .filter(|&id| game.recipe_book.unlock(id))
                            .collect();
                        if !added.is_empty() {
                            packets.push(crate::crafting::book_add(&added));
                        }
                        let removed: Vec<u16> = take
                            .into_iter()
                            .filter(|&id| game.recipe_book.revoke(id))
                            .collect();
                        if !removed.is_empty() {
                            packets.push(crate::crafting::book_remove(&removed));
                        }
                    }
                    if !packets.is_empty() {
                        self.critical(entity, gameplay::Delivery::packets(None, packets));
                    }
                }
            }
            PlayerOp::TeleportPos(pos) => {
                self.critical(entity, gameplay::Delivery::CommandTeleport(pos));
            }
            PlayerOp::TeleportToPlayer(target) => {
                if let Some(m) = self.members.get(&target) {
                    let pos = m.pending.lock().unwrap().latest.state.position;
                    self.critical(entity, gameplay::Delivery::CommandTeleport(pos));
                }
            }
            PlayerOp::Kill => {
                if let Some(g) = self.members.get(&entity).and_then(|m| m.game.clone()) {
                    // `Entity.kill` → `hurtServer(genericKill, Float.MAX_VALUE)`.
                    let dtype = g.lock().unwrap().damage_types.generic_kill;
                    self.apply_survival_damage(entity, 1000.0, dtype, false);
                }
            }
            PlayerOp::GiveItem { item, potion_kind } => {
                if let Some(g) = self.members.get(&entity).and_then(|m| m.game.clone()) {
                    {
                        let mut game = g.lock().unwrap();
                        if potion_kind != 0 {
                            let empty_slot = (36..45)
                                .chain(9..36)
                                .find(|&i| game.inventory.slots[i] == pvp::Item::Empty);
                            if let Some(slot) = empty_slot {
                                game.inventory.slots[slot] = item;
                                game.inventory.potion_kinds[slot] = potion_kind;
                                game.inventory.changed();
                            } else {
                                game.inventory.insert(item);
                            }
                        } else {
                            game.inventory.insert(item);
                        }
                    }
                    self.inventory_sync(entity);
                }
            }
            PlayerOp::ClearMatching { id, max } => {
                if let Some(g) = self.members.get(&entity).and_then(|m| m.game.clone()) {
                    {
                        let mut game = g.lock().unwrap();
                        let mut left = if max < 0 { i32::MAX } else { max };
                        let inv = &mut game.inventory;
                        for slot in inv.slots.iter_mut().chain(std::iter::once(&mut inv.cursor)) {
                            if left == 0 {
                                break;
                            }
                            if *slot != pvp::Item::Empty && slot.id() == id {
                                let take = i32::from(slot.count()).min(left);
                                left -= take;
                                *slot = slot.with_count(slot.count() - take as u8);
                            }
                        }
                        inv.changed();
                    }
                    self.inventory_sync(entity);
                }
            }
            PlayerOp::SetSlots {
                slots,
                item,
                potion_kind,
            } => {
                if let Some(g) = self.members.get(&entity).and_then(|m| m.game.clone()) {
                    {
                        let mut game = g.lock().unwrap();
                        let main = game.inventory.main();
                        for &slot in &slots {
                            let index = if slot == super::MAIN_HAND {
                                36 + usize::from(game.inventory.selected)
                            } else {
                                usize::from(slot)
                            };
                            if index < game.inventory.slots.len() {
                                game.inventory.slots[index] = item;
                                game.inventory.potion_kinds[index] = potion_kind;
                            }
                        }
                        game.inventory.changed();
                        if main != game.inventory.main() {
                            self.main_changed(entity, &mut game, Instant::now(), main);
                        }
                    }
                    self.inventory_sync(entity);
                }
            }
            PlayerOp::ReplaceMainHand { expect, item } => {
                if let Some(g) = self.members.get(&entity).and_then(|m| m.game.clone()) {
                    {
                        let mut game = g.lock().unwrap();
                        let index = 36 + usize::from(game.inventory.selected);
                        if game.inventory.slots[index] != expect {
                            return;
                        }
                        game.inventory.slots[index] = item;
                        game.inventory.changed();
                    }
                    self.inventory_sync(entity);
                }
            }
            PlayerOp::Damage {
                amount,
                cause,
                by_mob,
                by_sim,
                at,
                suppress_event,
                reply,
            } => {
                let mut cause = *cause;
                // `EntityArgument.getEntity` mob cause: the first living
                // match of the selector's type filter — the same
                // resolution the mob-target damage path uses. The mob is
                // direct and causing alike.
                if let Some(kind) = by_mob
                    && let Some((&id, mob)) = self
                        .mobs
                        .entities
                        .iter()
                        .find(|(_, m)| m.kind == kind && m.is_alive())
                {
                    let party = crate::damage::Party {
                        entity: id,
                        name: super::combat::mob_type_name(mob.kind).into(),
                        uuid: [0; 16],
                        held_name: None,
                    };
                    cause.causing = Some(party.clone());
                    cause.direct = Some(party);
                }
                // `EntityArgument.getEntity` non-mob cause (`DamageCommand`
                // `by`/`from` take any entity; a marker is not a `MobKind`):
                // the first world-simulated entity of the kind. It is direct
                // and causing alike; its position is the source position
                // (`DamageSource.getSourcePosition`), carried in `at` when
                // the command gave none. LIMIT: first in `sim.specials`
                // iteration order (one marker in the parity scenario).
                let mut at = at;
                if let Some(name) = by_sim
                    && let Some((&id, s)) = self
                        .sim
                        .specials
                        .iter()
                        .find(|(_, s)| s.kind.registry_name() == name)
                {
                    let party = crate::damage::Party {
                        entity: id,
                        name: s
                            .name
                            .clone()
                            .unwrap_or_else(|| {
                                format!("entity.minecraft.{}", s.kind.registry_name())
                            })
                            .into(),
                        uuid: [0; 16],
                        held_name: None,
                    };
                    cause.causing = Some(party.clone());
                    cause.direct = Some(party);
                    if at.is_none() {
                        at = Some(s.position);
                    }
                }
                let hurt = self.apply_command_damage(
                    entity,
                    amount,
                    cause,
                    at,
                    suppress_event,
                    Instant::now(),
                );
                let _ = reply.send(hurt);
            }
            PlayerOp::SetAttributeBase { attr, value, reply } => {
                let set = self
                    .members
                    .get(&entity)
                    .and_then(|m| m.game.clone())
                    .is_some_and(|g| {
                        g.lock().unwrap().attr_base.insert(attr, value);
                        true
                    });
                let _ = reply.send(set);
            }
            PlayerOp::ClearInventory => {
                if let Some(g) = self.members.get(&entity).and_then(|m| m.game.clone()) {
                    {
                        let mut game = g.lock().unwrap();
                        game.inventory.slots.fill(pvp::Item::Empty);
                        game.inventory.potion_kinds.fill(0);
                        game.inventory.cursor = pvp::Item::Empty;
                        game.inventory.crafting = None;
                        game.inventory.changed();
                    }
                    self.inventory_sync(entity);
                }
            }
        }
    }
}
