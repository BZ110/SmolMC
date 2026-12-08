//! Empty and filled buckets both run through ServerboundUseItemPacket.
use super::{EntitySnapshot, InstanceDir, gameplay};
use crate::replication::items::{self, BucketExchange, Completion, Outcome};
use crate::worlds::lighting::Reply;
use smolmc_protocol_777::{play, pvp::Item};
use smolmc_world::{ChunkPos, Material, collision::TerrainSnapshot};

pub(super) struct BucketUse {
    pub slot: usize,
    pub sequence: i32,
    pub rotation: [f32; 2],
}

pub(super) fn is_bucket(item: Item) -> bool {
    [
        Item::Bucket.id(),
        Item::WaterBucket.id(),
        Item::LavaBucket.id(),
    ]
    .contains(&item.id())
}

#[derive(Clone, Copy)]
struct Hit {
    block: [i32; 3],
    face: [i32; 3],
}

fn clip(
    origin: [f64; 3],
    direction: [f64; 3],
    reach: f64,
    cell: [i32; 3],
    bounds: [f64; 6],
) -> Option<(f64, [i32; 3])> {
    let mut near = 0.0_f64;
    let mut far = reach;
    let mut face = [0; 3];
    for axis in 0..3 {
        let offset = f64::from(cell[axis]);
        let min = offset + bounds[axis];
        let max = offset + bounds[axis + 3];
        if direction[axis].abs() < 1.0e-9 {
            if origin[axis] < min || origin[axis] > max {
                return None;
            }
            continue;
        }
        let a = (min - origin[axis]) / direction[axis];
        let b = (max - origin[axis]) / direction[axis];
        let (enter, exit) = (a.min(b), a.max(b));
        if enter > near {
            near = enter;
            face = [0; 3];
            face[axis] = if direction[axis] > 0.0 { -1 } else { 1 };
        }
        far = far.min(exit);
        if near > far || far <= 1.0e-7 {
            return None;
        }
    }
    if face == [0; 3] {
        let axis = (0..3)
            .max_by(|&a, &b| direction[a].abs().total_cmp(&direction[b].abs()))
            .unwrap();
        face[axis] = if direction[axis] > 0.0 { -1 } else { 1 };
    }
    Some((near, face))
}

fn bucket_ray(
    terrain: &TerrainSnapshot,
    pose: EntitySnapshot,
    rotation: [f32; 2],
    reach: f64,
    source_only: bool,
) -> Option<Hit> {
    let mut eye = pose.position;
    eye[1] += if pose.crouching { 1.27 } else { 1.62 };
    let yaw = f64::from(rotation[0] % 360.0).to_radians();
    let pitch = f64::from(rotation[1].clamp(-90.0, 90.0)).to_radians();
    let direction = [
        -yaw.sin() * pitch.cos(),
        -pitch.sin(),
        yaw.cos() * pitch.cos(),
    ];
    let end: [f64; 3] = std::array::from_fn(|axis| eye[axis] + reach * direction[axis]);
    let low: [i32; 3] = std::array::from_fn(|axis| eye[axis].min(end[axis]).floor() as i32);
    let high: [i32; 3] = std::array::from_fn(|axis| eye[axis].max(end[axis]).floor() as i32);
    let mut nearest = reach + 1.0;
    let mut hit = None;
    for y in (low[1] - 1)..=high[1] {
        for x in low[0]..=high[0] {
            for z in low[2]..=high[2] {
                let block = [x, y, z];
                let material = terrain.block(block);
                let is_source = material.water_level() == Some(0)
                    || material.lava_level() == Some(0)
                    || material.drain_slab().is_some();
                let surface = if source_only && is_source {
                    gameplay::fluid_surface(terrain, block)
                        .map(|(_, top)| [0., 0., 0., 1., top - f64::from(y), 1.])
                } else {
                    None
                };
                let vegetation = (material.info().boxes.is_empty()
                    && material.is_fragile_for_fluid())
                .then_some([0.125, 0.0, 0.125, 0.875, 0.875, 0.875]);
                for bounds in material
                    .info()
                    .boxes
                    .iter()
                    .copied()
                    .chain(surface)
                    .chain(vegetation)
                {
                    if let Some((distance, face)) = clip(eye, direction, reach, block, bounds)
                        && distance < nearest
                    {
                        nearest = distance;
                        hit = Some(Hit { block, face });
                    }
                }
            }
        }
    }
    hit
}

impl InstanceDir {
    pub(super) fn use_bucket(
        &mut self,
        id: i32,
        game: &mut gameplay::State,
        pose: EntitySnapshot,
        use_item: BucketUse,
    ) {
        if let Some(packets) = self.submit_bucket(id, game, pose, &use_item) {
            self.critical(id, gameplay::Delivery::packets(None, packets));
        }
    }

    fn submit_bucket(
        &mut self,
        id: i32,
        game: &mut gameplay::State,
        pose: EntitySnapshot,
        use_item: &BucketUse,
    ) -> Option<Vec<Vec<u8>>> {
        let BucketUse {
            slot,
            sequence,
            rotation,
        } = *use_item;
        let mut correction = vec![play::block_ack(sequence)];
        if !game.crafting || !matches!(game.mode, 0 | 1) || sequence <= game.block_sequence {
            return Some(correction);
        }
        game.block_sequence = sequence;
        game.refresh_terrain();
        let (Some(owner), Some(terrain), Some(sender)) = (
            game.blocks.as_ref(),
            game.terrain.as_ref(),
            self.members[&id].critical.clone(),
        ) else {
            return Some(correction);
        };
        let held = game.inventory.slots[slot];
        let pickup = held.id() == Item::Bucket.id();
        let reach = if game.mode == 1 { 5.0 } else { 4.5 };
        let Some(hit) = bucket_ray(terrain, pose, rotation, reach, pickup) else {
            return Some(correction);
        };
        let waterlogged = (!pickup && held.id() == Item::WaterBucket.id() && !pose.crouching)
            .then(|| terrain.block(hit.block).waterlog_slab())
            .flatten();
        let pos = if pickup || waterlogged.is_some() {
            hit.block
        } else {
            std::array::from_fn(|axis| hit.block[axis] + hit.face[axis])
        };
        let old = terrain.block(pos);
        correction.insert(0, play::block_correction(pos, old.state()));
        correction.push(game.inventory_packet());
        let view = self.members[&id].pending.lock().unwrap().latest.view;
        if !terrain.base.bounds.contains(pos)
            || !view.contains(ChunkPos {
                x: pos[0].div_euclid(16),
                z: pos[2].div_euclid(16),
            })
        {
            return Some(correction);
        }
        let water = if pickup {
            match (old.water_level(), old.lava_level()) {
                (Some(0), _) => true,
                _ if old.drain_slab().is_some() => true,
                (_, Some(0)) => false,
                _ => return Some(correction),
            }
        } else {
            held.id() == Item::WaterBucket.id()
        };
        if !pickup
            && waterlogged.is_none()
            && !old.air()
            && !old.is_fragile_for_fluid()
            && !old.is_fluid()
        {
            return Some(correction);
        }
        let replacement = if pickup {
            old.drain_slab().unwrap_or(Material::Air)
        } else if water {
            waterlogged.unwrap_or_else(|| Material::water(0))
        } else {
            Material::lava(0)
        };
        let output = if !pickup {
            Item::Bucket
        } else if water {
            Item::WaterBucket
        } else {
            Item::LavaBucket
        };
        let survival = game.mode != 1;
        let overflow = if survival && held.count() > 1 {
            let Some(reservation) = self.reserve_item(game.item_config) else {
                return Some(correction);
            };
            Some(reservation)
        } else {
            None
        };
        let mut extra_drops = Vec::new();
        if !pickup
            && old.is_fragile_for_fluid()
            && !old.air()
            && self.rules.bool(crate::gamerules::Rule::BlockDrops)
        {
            let stack = items::loot(old, Item::Empty);
            if stack != Item::Empty {
                let Some(reservation) = self.reserve_item(game.item_config) else {
                    return Some(correction);
                };
                extra_drops.push((pos, stack, reservation));
            }
        }
        let sound = match (pickup, water) {
            (true, true) => "minecraft:item.bucket.fill",
            (true, false) => "minecraft:item.bucket.fill_lava",
            (false, true) => "minecraft:item.bucket.empty",
            (false, false) => "minecraft:item.bucket.empty_lava",
        };
        let outcome = Outcome {
            pos,
            block_sound: Some((sound, pos)),
            extra_drops,
            bucket: Some(Box::new(BucketExchange {
                hand_slot: survival.then_some((slot, held)),
                result: output,
                overflow,
                drop_pos: pose.position.map(|axis| axis.floor() as i32),
            })),
            notify_fluids: vec![(pos, replacement)],
            ..Default::default()
        };
        let Some(completion) = Completion::reserve(self, owner.handle.id, id, outcome) else {
            return Some(correction);
        };
        let reply = Reply::Client {
            completion: Some(Box::new(completion)),
            sender,
            closed: self.members[&id].closed.clone(),
            wake: std::sync::Arc::clone(&self.members[&id].wake),
            positions: vec![pos],
            sequence,
        };
        if owner
            .worlds
            .submit_terrain(
                owner.handle,
                vec![(pos, replacement)],
                true,
                Some(vec![old]),
                reply,
            )
            .is_ok()
        {
            game.pending_block = true;
            game.pending_commit = true;
            None
        } else {
            Some(correction)
        }
    }
}
