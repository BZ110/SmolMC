//! Bounded world-local physics for arrows, gravity blocks, and primed TNT.
use super::*;
use smolmc_protocol_777::{
    items as wire,
    presence::{self, EntitySnapshot},
    pvp::{self, Item},
};
use smolmc_world::{
    Material,
    collision::{Aabb, TerrainSnapshot},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::atomic::AtomicI32,
    time::Duration,
};

static NEXT_SIM: AtomicI32 = AtomicI32::new(1_500_000_000);
const MAX_ARROWS: usize = 64;
const MAX_FALLING: usize = 64;
const MAX_TNT: usize = 32;
const MAX_GRAVITY_QUEUE: usize = 256;

fn alloc_sim_id() -> Option<i32> {
    NEXT_SIM
        .try_update(Relaxed, Relaxed, |n| n.checked_add(1))
        .ok()
}

fn sim_cell(pos: [f64; 3]) -> ChunkPos {
    ChunkPos {
        x: (pos[0].floor() as i32).div_euclid(16),
        z: (pos[2].floor() as i32).div_euclid(16),
    }
}

fn angle_u8(value: f32) -> u8 {
    (f64::from(value).mul_add(256.0 / 360.0, 0.0).floor() as i32) as u8
}

fn dir_angles(v: [f64; 3]) -> (u8, u8) {
    let horiz = (v[0] * v[0] + v[2] * v[2]).sqrt();
    let yaw = (-v[0]).atan2(v[2]).to_degrees() as f32;
    let pitch = (-v[1]).atan2(horiz).to_degrees() as f32;
    (angle_u8(pitch), angle_u8(yaw))
}

#[derive(Default)]
pub(super) struct SimEntities {
    pub arrows: HashMap<i32, Arrow>,
    pub falling: HashMap<i32, FallingBlock>,
    pub tnts: HashMap<i32, PrimedTnt>,
    pub pending_gravity: VecDeque<[i32; 3]>,
    pub detaching: HashSet<[i32; 3]>,
}

pub(super) struct Arrow {
    shooter: i32,
    position: [f64; 3],
    velocity: [f64; 3],
    damage: f32,
    crit: bool,
    stuck: bool,
    stuck_pos: [i32; 3],
    stuck_at: Instant,
    despawn_at: Instant,
    viewers: HashSet<i32>,
}

pub(super) struct FallingBlock {
    material: Material,
    origin: [i32; 3],
    position: [f64; 3],
    velocity: [f64; 3],
    ticks: u16,
    viewers: HashSet<i32>,
}

pub(super) struct PrimedTnt {
    position: [f64; 3],
    velocity: [f64; 3],
    fuse: i32,
    viewers: HashSet<i32>,
}

struct WorldCtx {
    terrain: TerrainSnapshot,
    blocks: gameplay::BlockOwner,
    item_config: gameplay::ItemConfig,
    chests: Option<Arc<crate::storage::Chests>>,
    furnaces: Option<Arc<crate::furnace::Furnaces>>,
}

impl SimEntities {
    pub(super) fn is_empty(&self) -> bool {
        self.arrows.is_empty()
            && self.falling.is_empty()
            && self.tnts.is_empty()
            && self.pending_gravity.is_empty()
            && self.detaching.is_empty()
    }

    pub(super) fn queue_gravity(&mut self, pos: [i32; 3]) {
        if self.pending_gravity.len() < MAX_GRAVITY_QUEUE && !self.pending_gravity.contains(&pos) {
            self.pending_gravity.push_back(pos);
        }
    }

    pub(super) fn remove_viewer(&mut self, viewer: i32) {
        for e in self.arrows.values_mut() {
            e.viewers.remove(&viewer);
        }
        for e in self.falling.values_mut() {
            e.viewers.remove(&viewer);
        }
        for e in self.tnts.values_mut() {
            e.viewers.remove(&viewer);
        }
    }
}

impl InstanceDir {
    fn world_ctx(&self) -> Option<WorldCtx> {
        let game = self.members.values().find_map(|m| m.game.as_ref())?;
        let mut g = game.lock().unwrap();
        g.refresh_terrain();
        Some(WorldCtx {
            terrain: g.terrain.clone()?,
            blocks: g.blocks.clone()?,
            item_config: g.item_config,
            chests: g.chests.clone(),
            furnaces: g.furnaces.clone(),
        })
    }

    fn sim_sync_viewers(
        &self,
        id: i32,
        pos: [f64; 3],
        viewers: &mut HashSet<i32>,
        spawn_packets: &[Vec<u8>],
        update_packets: &[Vec<u8>],
    ) {
        let cell_pos = sim_cell(pos);
        let mut candidates: Vec<i32> = self
            .subscribers
            .get(&cell_pos)
            .into_iter()
            .flatten()
            .copied()
            .chain(viewers.iter().copied())
            .collect();
        candidates.sort_unstable();
        candidates.dedup();
        for viewer in candidates {
            let Some(member) = self.members.get(&viewer) else {
                viewers.remove(&viewer);
                continue;
            };
            let pose = member.pending.lock().unwrap().latest;
            let visible = pose.ready && pose.view.contains(cell_pos);
            let had = viewers.contains(&viewer);
            if visible && !had {
                viewers.insert(viewer);
                self.critical(
                    viewer,
                    gameplay::Delivery::packets(None, spawn_packets.to_vec()),
                );
            } else if visible && had && !update_packets.is_empty() {
                self.critical(
                    viewer,
                    gameplay::Delivery::packets(None, update_packets.to_vec()),
                );
            } else if !visible && had {
                viewers.remove(&viewer);
                self.critical(
                    viewer,
                    gameplay::Delivery::packets(None, vec![presence::entity_remove(id)]),
                );
            }
        }
    }

    fn sim_despawn(&self, id: i32, viewers: HashSet<i32>) {
        if viewers.is_empty() {
            return;
        }
        let pkt = vec![presence::entity_remove(id)];
        for viewer in viewers {
            self.critical(viewer, gameplay::Delivery::packets(None, pkt.clone()));
        }
    }

    fn sim_sound_near(&self, center: [f64; 3], name: &'static str, volume: f32) {
        let mut seed = [0u8; 8];
        let _ = openssl::rand::rand_bytes(&mut seed);
        let block = [
            center[0].floor() as i32,
            center[1].floor() as i32,
            center[2].floor() as i32,
        ];
        let pkt = if (volume - 1.0).abs() < 1e-4 {
            pvp::sound(name, center, i64::from_be_bytes(seed))
        } else {
            pvp::block_sound(name, block, i64::from_be_bytes(seed), volume)
        };
        let packets: Arc<[Vec<u8>]> = Arc::from([pkt]);
        let at = Instant::now();
        for (&viewer, member) in &self.members {
            let pose = member.pending.lock().unwrap().latest;
            let dist_sq: f64 = (0..3)
                .map(|i| (pose.state.position[i] - center[i]).powi(2))
                .sum();
            if pose.ready && dist_sq < 256. {
                self.critical(
                    viewer,
                    gameplay::Delivery::Packets {
                        entity: None,
                        packets: Arc::clone(&packets),
                        at,
                    },
                );
            }
        }
    }

    pub(super) fn sim_spawn_arrow(
        &mut self,
        shooter: i32,
        position: [f64; 3],
        velocity: [f64; 3],
        damage: f32,
        crit: bool,
        now: Instant,
    ) -> bool {
        if self.sim.arrows.len() >= MAX_ARROWS {
            return false;
        }
        let Some(id) = alloc_sim_id() else {
            return false;
        };
        let (pitch, yaw) = dir_angles(velocity);
        let spawn = vec![pvp::spawn_entity(
            id,
            pvp::ENTITY_ARROW,
            position,
            velocity,
            pitch,
            yaw,
            shooter,
        )];
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        self.sim.arrows.insert(
            id,
            Arrow {
                shooter,
                position,
                velocity,
                damage,
                crit,
                stuck: false,
                stuck_pos: [0; 3],
                stuck_at: now,
                despawn_at: now + Duration::from_secs(60),
                viewers,
            },
        );
        true
    }

    pub(super) fn sim_spawn_tnt(
        &mut self,
        pos: [i32; 3],
        fuse: i32,
        chain: bool,
        _now: Instant,
    ) -> bool {
        if self.sim.tnts.len() >= MAX_TNT {
            return false;
        }
        let Some(id) = alloc_sim_id() else {
            return false;
        };
        let position = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
        let velocity = if chain {
            [0.02, 0.2, -0.02]
        } else {
            [0.02, 0.2, 0.0]
        };
        let spawn = vec![
            pvp::spawn_entity(id, pvp::ENTITY_TNT, position, velocity, 0, 0, 0),
            pvp::tnt_fuse(id, fuse),
        ];
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        self.sim.tnts.insert(
            id,
            PrimedTnt {
                position,
                velocity,
                fuse,
                viewers,
            },
        );
        true
    }

    pub(super) fn sim_tick(&mut self, now: Instant) {
        let Some(ctx) = self.world_ctx() else {
            return;
        };
        // Tick active entities BEFORE detaching new blocks so newly spawned
        // falling blocks wait at least one tick before colliding.
        self.sim_tick_falling(&ctx);
        self.sim_process_gravity(&ctx);
        self.sim_tick_arrows(&ctx, now);
        self.sim_tick_tnts(&ctx, now);
    }

    fn sim_process_gravity(&mut self, ctx: &WorldCtx) {
        self.sim.detaching.retain(|p| {
            ctx.terrain.base.bounds.contains(*p) && ctx.terrain.block(*p) != Material::Air
        });
        let mut next_tick = Vec::new();
        let mut drained = 0usize;
        while drained < 8 && self.sim.falling.len() < MAX_FALLING {
            let Some(pos) = self.sim.pending_gravity.pop_front() else {
                break;
            };
            drained += 1;
            if !ctx.terrain.base.bounds.contains(pos) || self.sim.detaching.contains(&pos) {
                continue;
            }
            let mat = ctx.terrain.block(pos);
            if !mat.is_gravity_block() {
                continue;
            }
            let below = [pos[0], pos[1] - 1, pos[2]];
            if !ctx.terrain.base.bounds.contains(below) {
                continue;
            }
            if self.sim.detaching.contains(&below) {
                next_tick.push(pos);
                continue;
            }
            if !ctx.terrain.block(below).info().replaceable {
                continue;
            }
            let mut edits = vec![(pos, Material::Air)];
            let mut popped = Vec::new();
            append_surrounding_updates(&ctx.terrain, &mut edits, &mut popped, true);
            match ctx.blocks.worlds.try_system_edit(ctx.blocks.handle, edits) {
                Ok(()) => {
                    self.sim.detaching.insert(pos);
                    let Some(id) = alloc_sim_id() else {
                        break;
                    };
                    let position = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
                    let spawn = vec![pvp::spawn_entity(
                        id,
                        pvp::ENTITY_FALLING_BLOCK,
                        position,
                        [0.; 3],
                        0,
                        0,
                        mat.state(),
                    )];
                    let mut viewers = HashSet::new();
                    self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
                    self.sim.falling.insert(
                        id,
                        FallingBlock {
                            material: mat,
                            origin: pos,
                            position,
                            velocity: [0.; 3],
                            ticks: 0,
                            viewers,
                        },
                    );
                    next_tick.push([pos[0], pos[1] + 1, pos[2]]);
                    if ctx.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                        for (drop_pos, drop_item) in popped {
                            if let Some(res) = self.reserve_item(ctx.item_config) {
                                self.item_spawn(
                                    drop_item,
                                    [
                                        drop_pos[0] as f64 + 0.5,
                                        drop_pos[1] as f64 + 0.5,
                                        drop_pos[2] as f64 + 0.5,
                                    ],
                                    [0., 0.15, 0.],
                                    Duration::from_millis(250),
                                    res,
                                );
                            }
                            next_tick.push([drop_pos[0], drop_pos[1] + 1, drop_pos[2]]);
                        }
                    }
                }
                Err(smolmc_world::WorldError::Busy) => {
                    self.sim.pending_gravity.push_front(pos);
                    break;
                }
                Err(_) => {}
            }
        }
        for pos in next_tick {
            self.sim.queue_gravity(pos);
        }
    }

    fn sim_tick_falling(&mut self, ctx: &WorldCtx) {
        let ids: Vec<i32> = self.sim.falling.keys().copied().collect();
        for id in ids {
            let Some(mut fb) = self.sim.falling.remove(&id) else {
                continue;
            };
            fb.ticks = fb.ticks.saturating_add(1);
            fb.velocity[1] = (fb.velocity[1] - 0.04) * 0.98;
            let next_y = fb.position[1] + fb.velocity[1];
            if next_y < f64::from(ctx.terrain.base.bounds.min[1]) || fb.ticks > 600 {
                self.sim_despawn(id, fb.viewers);
                continue;
            }
            let ix = fb.position[0].floor() as i32;
            let iz = fb.position[2].floor() as i32;
            let start_y = fb.position[1].floor() as i32;
            let end_y = next_y.floor() as i32;
            let mut settled = false;
            let mut retry_busy = false;
            let mut drop_at: Option<[i32; 3]> = None;
            let commit_land = |land: [i32; 3], mat: Material| {
                let mut edits = vec![(land, mat)];
                let mut popped = Vec::new();
                append_surrounding_updates(&ctx.terrain, &mut edits, &mut popped, false);
                ctx.blocks.worlds.try_system_edit(ctx.blocks.handle, edits)
            };
            for y in (end_y..=start_y).rev() {
                let cell = [ix, y, iz];
                let mat = ctx.terrain.block(cell);
                if cell == fb.origin && fb.ticks <= 2 && mat == fb.material {
                    continue;
                }
                if mat != Material::Air {
                    if !mat.solid() {
                        drop_at = Some(cell);
                    } else {
                        let land = [ix, y + 1, iz];
                        if ctx.terrain.block(land) == Material::Air
                            || (land == fb.origin && fb.ticks <= 2)
                        {
                            match commit_land(land, fb.material) {
                                Ok(()) => settled = true,
                                Err(smolmc_world::WorldError::Busy) => retry_busy = true,
                                Err(_) => drop_at = Some(land),
                            }
                        } else {
                            drop_at = Some(land);
                        }
                    }
                    break;
                }
            }
            if !settled && !retry_busy && drop_at.is_none() {
                let at_pos = [ix, end_y, iz];
                let below_pos = [ix, end_y - 1, iz];
                let below_mat = ctx.terrain.block(below_pos);
                let below_detaching =
                    below_pos == fb.origin && fb.ticks <= 2 && below_mat == fb.material;
                if !below_detaching
                    && !below_mat.info().replaceable
                    && next_y <= end_y as f64 + 0.08
                {
                    if !below_mat.solid() {
                        drop_at = Some(at_pos);
                    } else {
                        match commit_land(at_pos, fb.material) {
                            Ok(()) => settled = true,
                            Err(smolmc_world::WorldError::Busy) => retry_busy = true,
                            Err(_) => drop_at = Some(at_pos),
                        }
                    }
                }
            }
            if retry_busy {
                self.sim.falling.insert(id, fb);
                continue;
            }
            if settled {
                self.sim_despawn(id, fb.viewers);
                continue;
            }
            if let Some(cell) = drop_at {
                let drop = items::explosion_loot(fb.material);
                if drop != Item::Empty
                    && let Some(res) = self.reserve_item(ctx.item_config)
                {
                    self.item_spawn(
                        drop,
                        [
                            cell[0] as f64 + 0.5,
                            cell[1] as f64 + 0.5,
                            cell[2] as f64 + 0.5,
                        ],
                        [0., 0.15, 0.],
                        Duration::from_millis(250),
                        res,
                    );
                }
                self.sim_despawn(id, fb.viewers);
                continue;
            }
            fb.position[1] = next_y;
            let snap = EntitySnapshot {
                position: fb.position,
                rotation: [0.; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            };
            let spawn = vec![pvp::spawn_entity(
                id,
                pvp::ENTITY_FALLING_BLOCK,
                fb.position,
                fb.velocity,
                0,
                0,
                fb.material.state(),
            )];
            let update = vec![presence::position(id, snap), pvp::velocity(id, fb.velocity)];
            self.sim_sync_viewers(id, fb.position, &mut fb.viewers, &spawn, &update);
            self.sim.falling.insert(id, fb);
        }
    }

    fn sim_tick_arrows(&mut self, ctx: &WorldCtx, now: Instant) {
        let ids: Vec<i32> = self.sim.arrows.keys().copied().collect();
        for id in ids {
            let Some(mut arrow) = self.sim.arrows.remove(&id) else {
                continue;
            };
            if now >= arrow.despawn_at || arrow.position[1] < -128.0 {
                self.sim_despawn(id, arrow.viewers);
                continue;
            }
            if arrow.stuck {
                if ctx.terrain.block(arrow.stuck_pos).info().boxes.is_empty() {
                    arrow.stuck = false;
                    arrow.velocity = [0., -0.05, 0.];
                } else if now >= arrow.stuck_at + Duration::from_millis(500) {
                    if let Some(picker) = self.sim_try_pickup_arrow(arrow.position) {
                        let viewers = std::mem::take(&mut arrow.viewers);
                        for v in &viewers {
                            self.critical(
                                *v,
                                gameplay::Delivery::packets(None, vec![wire::take(id, picker, 1)]),
                            );
                        }
                        self.inventory_sync(picker);
                        self.sim_despawn(id, viewers);
                        continue;
                    }
                    self.sim.arrows.insert(id, arrow);
                    continue;
                } else {
                    self.sim.arrows.insert(id, arrow);
                    continue;
                }
            }
            let mut hit_player = None;
            let mut hit_block = None;
            for step in 1..=4 {
                let frac = f64::from(step) / 4.0;
                let probe = [
                    arrow.position[0] + arrow.velocity[0] * frac,
                    arrow.position[1] + arrow.velocity[1] * frac,
                    arrow.position[2] + arrow.velocity[2] * frac,
                ];
                if let Some(target) = self.sim_find_arrow_target(arrow.shooter, probe) {
                    hit_player = Some((target, probe));
                    break;
                }
                let bp = [
                    probe[0].floor() as i32,
                    probe[1].floor() as i32,
                    probe[2].floor() as i32,
                ];
                let mat = ctx.terrain.block(bp);
                let rel = [
                    probe[0] - bp[0] as f64,
                    probe[1] - bp[1] as f64,
                    probe[2] - bp[2] as f64,
                ];
                let inside = mat.info().boxes.iter().any(|b| {
                    rel[0] >= b[0]
                        && rel[0] <= b[3]
                        && rel[1] >= b[1]
                        && rel[1] <= b[4]
                        && rel[2] >= b[2]
                        && rel[2] <= b[5]
                });
                if inside {
                    hit_block = Some((bp, probe));
                    break;
                }
            }
            if let Some((target, probe)) = hit_player {
                let spd = (arrow.velocity[0].powi(2)
                    + arrow.velocity[1].powi(2)
                    + arrow.velocity[2].powi(2))
                .sqrt();
                let dmg = (spd * f64::from(arrow.damage) + if arrow.crit { 1.0 } else { 0.0 })
                    .max(1.0)
                    .ceil() as f32;
                let blocked =
                    self.apply_arrow_hit(arrow.shooter, target, probe, arrow.velocity, dmg, now);
                if !blocked {
                    self.sim_sound_near(probe, "minecraft:entity.arrow.hit", 1.0);
                }
                self.sim_despawn(id, arrow.viewers);
                continue;
            }
            if let Some((bp, probe)) = hit_block {
                arrow.position = probe;
                arrow.velocity = [0.; 3];
                arrow.stuck = true;
                arrow.stuck_pos = bp;
                arrow.stuck_at = now;
                self.sim_sound_near(probe, "minecraft:entity.arrow.hit", 1.0);
                let (pitch, yaw) = dir_angles([0., 0., 1.]);
                let spawn = vec![pvp::spawn_entity(
                    id,
                    pvp::ENTITY_ARROW,
                    arrow.position,
                    arrow.velocity,
                    pitch,
                    yaw,
                    arrow.shooter,
                )];
                let snap = EntitySnapshot {
                    position: arrow.position,
                    rotation: [0.; 2],
                    on_ground: true,
                    crouching: false,
                    sprinting: false,
                };
                let update = vec![
                    presence::position(id, snap),
                    pvp::velocity(id, arrow.velocity),
                ];
                self.sim_sync_viewers(id, arrow.position, &mut arrow.viewers, &spawn, &update);
                self.sim.arrows.insert(id, arrow);
                continue;
            }
            for i in 0..3 {
                arrow.position[i] += arrow.velocity[i];
                arrow.velocity[i] *= 0.99;
            }
            arrow.velocity[1] -= 0.05;
            let (pitch, yaw) = dir_angles(arrow.velocity);
            let spawn = vec![pvp::spawn_entity(
                id,
                pvp::ENTITY_ARROW,
                arrow.position,
                arrow.velocity,
                pitch,
                yaw,
                arrow.shooter,
            )];
            let snap = EntitySnapshot {
                position: arrow.position,
                rotation: [0.; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            };
            let update = vec![
                presence::position(id, snap),
                pvp::velocity(id, arrow.velocity),
            ];
            self.sim_sync_viewers(id, arrow.position, &mut arrow.viewers, &spawn, &update);
            self.sim.arrows.insert(id, arrow);
        }
    }

    fn sim_find_arrow_target(&self, shooter: i32, probe: [f64; 3]) -> Option<i32> {
        for (&pid, member) in &self.members {
            if pid == shooter {
                continue;
            }
            let Some(game) = &member.game else {
                continue;
            };
            if game.lock().unwrap().dead {
                continue;
            }
            let pose = member.pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let h = if pose.state.crouching { 1.5 } else { 1.8 };
            let p = pose.state.position;
            if (probe[0] - p[0]).abs() <= 0.35
                && (probe[2] - p[2]).abs() <= 0.35
                && probe[1] >= p[1]
                && probe[1] <= p[1] + h
            {
                return Some(pid);
            }
        }
        None
    }

    fn sim_try_pickup_arrow(&self, pos: [f64; 3]) -> Option<i32> {
        for (&pid, member) in &self.members {
            let Some(game) = &member.game else {
                continue;
            };
            let pose = member.pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let p = pose.state.position;
            if (pos[0] - p[0]).abs() > 1.2
                || (pos[2] - p[2]).abs() > 1.2
                || pos[1] < p[1] - 0.5
                || pos[1] > p[1] + 2.1
            {
                continue;
            }
            let mut g = game.lock().unwrap();
            if g.dead
                || g.pending_block
                || !g.item_active
                || g.item_config.policy == gameplay::InventoryPolicy::ArenaKit
            {
                continue;
            }
            if g.inventory.insert(Item::Arrow) == Item::Empty {
                return Some(pid);
            }
        }
        None
    }

    fn sim_tick_tnts(&mut self, ctx: &WorldCtx, now: Instant) {
        let ids: Vec<i32> = self.sim.tnts.keys().copied().collect();
        for id in ids {
            let Some(mut tnt) = self.sim.tnts.remove(&id) else {
                continue;
            };
            tnt.velocity[1] -= 0.04;
            let b = Aabb {
                min: [
                    tnt.position[0] - 0.49,
                    tnt.position[1],
                    tnt.position[2] - 0.49,
                ],
                max: [
                    tnt.position[0] + 0.49,
                    tnt.position[1] + 0.98,
                    tnt.position[2] + 0.49,
                ],
            };
            if let Some(res) = smolmc_world::collision::resolve_box(b, tnt.velocity, false, |p| {
                ctx.terrain.block(p)
            }) {
                for axis in 0..3 {
                    tnt.position[axis] += res.delta[axis];
                    if (res.delta[axis] - tnt.velocity[axis]).abs() > 1e-7 {
                        tnt.velocity[axis] = 0.;
                    }
                }
                if res.grounded {
                    tnt.velocity[0] *= 0.7;
                    tnt.velocity[2] *= 0.7;
                } else {
                    for v in &mut tnt.velocity {
                        *v *= 0.98;
                    }
                }
            }
            tnt.fuse -= 1;
            if tnt.fuse <= 0 {
                if !self.sim_explode(tnt.position, ctx, now) {
                    tnt.fuse = 1;
                    self.sim.tnts.insert(id, tnt);
                    continue;
                }
                self.sim_despawn(id, tnt.viewers);
                continue;
            }
            let snap = EntitySnapshot {
                position: tnt.position,
                rotation: [0.; 2],
                on_ground: tnt.velocity[1] == 0.,
                crouching: false,
                sprinting: false,
            };
            let spawn = vec![
                pvp::spawn_entity(id, pvp::ENTITY_TNT, tnt.position, tnt.velocity, 0, 0, 0),
                pvp::tnt_fuse(id, tnt.fuse),
            ];
            let update = vec![
                presence::position(id, snap),
                pvp::velocity(id, tnt.velocity),
                pvp::tnt_fuse(id, tnt.fuse),
            ];
            self.sim_sync_viewers(id, tnt.position, &mut tnt.viewers, &spawn, &update);
            self.sim.tnts.insert(id, tnt);
        }
    }

    fn sim_explode(&mut self, pos: [f64; 3], ctx: &WorldCtx, now: Instant) -> bool {
        let center = [pos[0], pos[1] + 0.49, pos[2]];
        let cx = center[0].floor() as i32;
        let cy = center[1].floor() as i32;
        let cz = center[2].floor() as i32;
        let mut edits = Vec::new();
        let mut broken_mats = Vec::new();
        let mut chain_tnt = Vec::new();
        for dx in -3..=3 {
            for dy in -3..=3 {
                for dz in -3..=3 {
                    if dx * dx + dy * dy + dz * dz > 9 {
                        continue;
                    }
                    let bp = [cx + dx, cy + dy, cz + dz];
                    if !ctx.terrain.base.bounds.contains(bp) {
                        continue;
                    }
                    let mat = ctx.terrain.block(bp);
                    if mat == Material::Air
                        || mat.info().hardness < 0.
                        || matches!(
                            mat.info().name,
                            "minecraft:obsidian" | "minecraft:netherite_block"
                        )
                        || ctx.chests.as_ref().is_some_and(|c| c.contains(bp))
                        || ctx.furnaces.as_ref().is_some_and(|f| f.contains(bp))
                    {
                        continue;
                    }
                    if mat == Material::Tnt {
                        chain_tnt.push(bp);
                    } else {
                        broken_mats.push((bp, mat));
                    }
                    edits.push((bp, Material::Air));
                    if mat.is_white_bed()
                        && let Some(off) = mat.white_bed_partner_offset()
                    {
                        let partner = [bp[0] + off[0], bp[1] + off[1], bp[2] + off[2]];
                        if ctx.terrain.base.bounds.contains(partner)
                            && ctx.terrain.block(partner).is_white_bed()
                        {
                            edits.push((partner, Material::Air));
                        }
                    } else if mat.is_oak_door() {
                        let dy = if mat.is_oak_door_lower() { 1 } else { -1 };
                        let partner = [bp[0], bp[1] + dy, bp[2]];
                        if ctx.terrain.base.bounds.contains(partner)
                            && ctx.terrain.block(partner).is_oak_door()
                        {
                            edits.push((partner, Material::Air));
                        }
                    }
                }
            }
        }
        let mut popped_drops = Vec::new();
        append_surrounding_updates(&ctx.terrain, &mut edits, &mut popped_drops, true);
        let crater_count = edits.len() as i32;
        if !edits.is_empty()
            && let Err(smolmc_world::WorldError::Busy) = ctx
                .blocks
                .worlds
                .try_system_edit(ctx.blocks.handle, edits.clone())
        {
            return false;
        }
        for &(bp, mat) in &edits {
            if mat == Material::Air {
                self.sim.queue_gravity([bp[0], bp[1] + 1, bp[2]]);
            }
        }
        for (idx, bp) in chain_tnt.into_iter().enumerate() {
            let fuse = 15 + (idx as i32 * 3) % 11;
            self.sim_spawn_tnt(bp, fuse, true, now);
        }
        if ctx.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
            let mut stacks: Vec<([i32; 3], Item)> = Vec::new();
            let push_drop = |stacks: &mut Vec<([i32; 3], Item)>, bp: [i32; 3], drop: Item| {
                if drop == Item::Empty {
                    return;
                }
                let max = drop.info().map_or(64, |i| i.max_count).min(64);
                let mut left = drop.count();
                for (_, existing) in stacks.iter_mut() {
                    if left == 0 {
                        break;
                    }
                    if existing.id() == drop.id() && existing.damage() == drop.damage() {
                        let space = max.saturating_sub(existing.count());
                        let add = left.min(space);
                        if add > 0 {
                            *existing = existing.with_count(existing.count() + add);
                            left -= add;
                        }
                    }
                }
                if left > 0 && stacks.len() < 64 {
                    stacks.push((bp, drop.with_count(left)));
                }
            };
            for (bp, mat) in broken_mats {
                push_drop(&mut stacks, bp, items::explosion_loot(mat));
            }
            for (bp, drop) in popped_drops {
                push_drop(&mut stacks, bp, drop);
            }
            for (bp, stack) in stacks {
                let Some(res) = self.reserve_item(ctx.item_config) else {
                    break;
                };
                self.item_spawn(
                    stack,
                    [bp[0] as f64 + 0.5, bp[1] as f64 + 0.5, bp[2] as f64 + 0.5],
                    [0., 0.15, 0.],
                    Duration::from_millis(500),
                    res,
                );
            }
        }
        self.sim_sound_near(center, "minecraft:entity.generic.explode", 4.0);
        let members: Vec<i32> = self.members.keys().copied().collect();
        for mid in members {
            let pose = self.members[&mid].pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let p = pose.state.position;
            let dx = p[0] - center[0];
            let dy = (p[1] + 0.9) - center[1];
            let dz = p[2] - center[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist <= 32.0 {
                let kb = if dist <= 8.0 && dist > 1e-6 {
                    let exposure = 1.0 - dist / 8.0;
                    let dmg = (exposure * 14.0) as f32;
                    let mut kb = [
                        dx / dist * exposure * 1.2,
                        (dy / dist * exposure * 0.8 + 0.4).min(1.2),
                        dz / dist * exposure * 1.2,
                    ];
                    let blocked = self.apply_explosion_hit(mid, center, dmg, &mut kb, now);
                    if blocked {
                        kb = [kb[0] * 0.5, kb[1] * 0.5, kb[2] * 0.5];
                    }
                    Some(kb)
                } else {
                    None
                };
                self.critical(
                    mid,
                    gameplay::Delivery::packets(
                        None,
                        vec![pvp::explode(center, 4.0, crater_count, kb)],
                    ),
                );
            }
        }
        true
    }
}

fn append_surrounding_updates(
    terrain: &TerrainSnapshot,
    edits: &mut Vec<([i32; 3], Material)>,
    popped_drops: &mut Vec<([i32; 3], Item)>,
    pop_attached: bool,
) {
    if pop_attached {
        let initial_air: Vec<[i32; 3]> = edits
            .iter()
            .filter_map(|&(pos, mat)| (mat == Material::Air).then_some(pos))
            .collect();
        for pos in initial_air {
            for offset in [
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, -1],
                [0, 0, 1],
                [-1, 0, 0],
                [1, 0, 0],
            ] {
                let adj = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
                if !terrain.base.bounds.contains(adj) || edits.iter().any(|&(p, _)| p == adj) {
                    continue;
                }
                let adj_mat = terrain.block(adj);
                if adj_mat.attached_offset().is_some_and(|back| {
                    [adj[0] + back[0], adj[1] + back[1], adj[2] + back[2]] == pos
                }) {
                    edits.push((adj, Material::Air));
                    let drop_item = match adj_mat {
                        m if m.is_lantern() => Item::Lantern,
                        m if m.is_ladder() => Item::Ladder,
                        _ => Item::Torch,
                    };
                    popped_drops.push((adj, drop_item));
                }
            }
            let above = [pos[0], pos[1] + 1, pos[2]];
            if terrain.base.bounds.contains(above)
                && !edits.iter().any(|&(p, _)| p == above)
                && terrain.block(above).is_oak_door_lower()
            {
                edits.push((above, Material::Air));
                let above2 = [above[0], above[1] + 1, above[2]];
                if terrain.base.bounds.contains(above2)
                    && !edits.iter().any(|&(p, _)| p == above2)
                    && terrain.block(above2).is_oak_door()
                {
                    edits.push((above2, Material::Air));
                }
                popped_drops.push((above, Item::OakDoor));
            }
        }
    }
    let base_edits = edits.clone();
    for &(ep, _) in &base_edits {
        for offset in [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]] {
            let adj = [ep[0] + offset[0], ep[1] + offset[1], ep[2] + offset[2]];
            if terrain.base.bounds.contains(adj)
                && terrain.block(adj).is_oak_fence()
                && !base_edits.iter().any(|&(p, _)| p == adj)
            {
                edits.push((adj, super::combat::fence_for(terrain, adj, &base_edits)));
            }
        }
    }
    edits.sort_unstable_by_key(|e| e.0);
    edits.dedup_by_key(|e| e.0);
}
