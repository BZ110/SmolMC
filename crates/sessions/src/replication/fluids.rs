//! Bounded liquid ticks on the shared instance scheduler.
use super::entities::WorldCtx;
use crate::worlds::lighting::Reply;
use smolmc_protocol_777::pvp::Item;
use smolmc_world::{Material, WorldError, collision::TerrainSnapshot};
use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    time::Duration,
};
use tokio::{sync::oneshot, time::Instant};

type Position = [i32; 3];
type Edit = (Position, Material);

const MAX_FLUID_UPDATES: usize = 2048;
const MAX_FLUID_EDITS: usize = 128;
const RETRY: Duration = Duration::from_millis(50);
const HORIZONTAL: [Position; 4] = [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1]];
const UP: Position = [0, 1, 0];
const DOWN: Position = [0, -1, 0];

fn cooled_lava(lava: Material) -> Material {
    if lava.lava_level() == Some(0) {
        Material::parse("minecraft:obsidian", None).expect("catalog obsidian")
    } else {
        Material::Cobblestone
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Fluid {
    Water,
    Lava,
}

impl Fluid {
    fn at(state: Material) -> Option<Self> {
        if state.is_water() || state.drain_slab().is_some() {
            Some(Self::Water)
        } else if state.is_lava() {
            Some(Self::Lava)
        } else {
            None
        }
    }

    fn level(self, state: Material) -> Option<u8> {
        match self {
            Self::Water => state
                .water_level()
                .or_else(|| state.drain_slab().map(|_| 0)),
            Self::Lava => state.lava_level(),
        }
    }

    fn state(self, level: u8) -> Material {
        match self {
            Self::Water => Material::water(level),
            Self::Lava => Material::lava(level),
        }
    }

    fn delay(self) -> Duration {
        match self {
            Self::Water => Duration::from_millis(250),
            Self::Lava => Duration::from_millis(1500),
        }
    }

    fn drop_off(self) -> u8 {
        match self {
            Self::Water => 1,
            Self::Lava => 2,
        }
    }

    fn slope_radius(self) -> u8 {
        match self {
            Self::Water => 4,
            Self::Lava => 2,
        }
    }
}

fn offset(at: Position, direction: Position) -> Position {
    std::array::from_fn(|i| at[i] + direction[i])
}

#[derive(Default)]
pub(super) struct FluidSim {
    due: BTreeSet<(Instant, Position)>,
    scheduled: HashMap<Position, Instant>,
    pending: Option<FluidBatch>,
}

struct FluidBatch {
    submitted: Instant,
    next_poll: Instant,
    edits: Vec<Edit>,
    ticked: Vec<Position>,
    result: oneshot::Receiver<Result<(), WorldError>>,
    fizz: Vec<Position>,
    drops: Vec<(Position, Item)>,
}

impl FluidSim {
    pub(super) fn next_due(&self) -> Option<Instant> {
        self.pending
            .as_ref()
            .map(|batch| batch.next_poll)
            .or_else(|| self.due.first().map(|entry| entry.0))
    }

    fn schedule(&mut self, pos: Position, at: Instant) {
        if let Some(&prev) = self.scheduled.get(&pos) {
            if prev <= at {
                return;
            }
            self.due.remove(&(prev, pos));
        } else if self.scheduled.len() >= MAX_FLUID_UPDATES {
            return;
        }
        self.due.insert((at, pos));
        self.scheduled.insert(pos, at);
    }

    pub(super) fn resume(&mut self, terrain: &TerrainSnapshot, now: Instant) {
        for (pos, material) in terrain.overlay.edits() {
            if let Some(fluid) = Fluid::at(material) {
                self.schedule(pos, now + fluid.delay());
            }
        }
    }

    pub(super) fn notify_neighbors_from(
        &mut self,
        positions: &[Edit],
        terrain: &TerrainSnapshot,
        now: Instant,
    ) {
        for &(pos, _) in positions {
            for candidate in [[0; 3], UP, DOWN].into_iter().chain(HORIZONTAL) {
                let next = offset(pos, candidate);
                if terrain.base.bounds.contains(next)
                    && let Some(fluid) = Fluid::at(terrain.block(next))
                {
                    let mixing = fluid == Fluid::Lava
                        && HORIZONTAL.into_iter().chain([UP]).any(|dir| {
                            Fluid::Water
                                .level(terrain.block(offset(next, dir)))
                                .is_some()
                        });
                    self.schedule(next, if mixing { now } else { now + fluid.delay() });
                }
            }
        }
    }

    fn retry(&mut self, positions: Vec<Position>, now: Instant) {
        for pos in positions {
            self.schedule(pos, now + RETRY);
        }
    }
}

struct FluidView<'a> {
    terrain: &'a TerrainSnapshot,
    edits: &'a HashMap<Position, Material>,
}

impl FluidView<'_> {
    fn block(&self, pos: Position) -> Material {
        if !self.terrain.base.bounds.contains(pos) {
            return Material::Stone;
        }
        self.edits
            .get(&pos)
            .copied()
            .unwrap_or_else(|| self.terrain.block(pos))
    }

    fn settle(&self, pos: Position, fluid: Fluid, change: Option<Edit>) -> Material {
        let [sources, level] = HORIZONTAL
            .into_iter()
            .fold([0_u8, 8], |[sources, level], dir| {
                let neighbor = offset(pos, dir);
                let adjacent = change
                    .filter(|&(changed, _)| changed == neighbor)
                    .map_or_else(|| self.block(neighbor), |(_, material)| material);
                let Some(near) = fluid.level(adjacent) else {
                    return [sources, level];
                };
                [
                    sources + u8::from(near == 0),
                    level.min(if near >= 8 { 0 } else { near }),
                ]
            });
        let below = self.block(offset(pos, DOWN));
        if fluid == Fluid::Water && sources >= 2 && (below.solid() || fluid.level(below) == Some(0))
        {
            return fluid.state(0);
        }
        let above = self.block(offset(pos, UP));
        if fluid.level(above).is_some() && Self::passes_down(above, self.block(pos)) {
            return fluid.state(8);
        }
        let next = level + fluid.drop_off();
        if next < 8 {
            fluid.state(next)
        } else {
            Material::Air
        }
    }

    fn open_side(&self, pos: Position, fluid: Fluid) -> bool {
        let state = self.block(pos);
        state.air()
            || state.is_fragile_for_fluid()
            || fluid.level(state).is_some_and(|level| level != 0)
    }

    fn passes_down(top: Material, bottom: Material) -> bool {
        !top.slab_kind()
            .is_some_and(|(_, half)| half == smolmc_world::SlabHalf::Bottom)
            && !bottom
                .slab_kind()
                .is_some_and(|(_, half)| half == smolmc_world::SlabHalf::Top)
    }

    fn hole(&self, pos: Position, fluid: Fluid) -> bool {
        let below = self.block(offset(pos, DOWN));
        Self::passes_down(self.block(pos), below)
            && (self.open_side(offset(pos, DOWN), fluid)
                || fluid.level(below) == Some(0)
                || (fluid == Fluid::Lava && below.is_water()))
    }

    fn slope(&self, start: Position, origin: Position, fluid: Fluid) -> u8 {
        if self.hole(start, fluid) {
            return 0;
        }
        let mut queue = VecDeque::from([(start, 0_u8)]);
        let mut visited = vec![origin, start];
        while let Some((pos, distance)) = queue.pop_front() {
            if distance >= fluid.slope_radius() {
                continue;
            }
            for dir in HORIZONTAL {
                let next = offset(pos, dir);
                if visited.contains(&next) || !self.open_side(next, fluid) {
                    continue;
                }
                if self.hole(next, fluid) {
                    return distance + 1;
                }
                visited.push(next);
                queue.push_back((next, distance + 1));
            }
        }
        u8::MAX
    }

    fn spreads_to(&self, pos: Position, before: Material, fluid: Fluid, desired: Material) -> bool {
        let Some(desired_level) = fluid.level(desired) else {
            return false;
        };
        if before.air() || before.is_fragile_for_fluid() {
            return true;
        }
        let Some(old_level) = fluid.level(before) else {
            return false;
        };
        if old_level == 0 || desired == before {
            return false;
        }
        // Strength changes can also be applied by the target's own scheduled tick.
        desired_level == 0
            || (desired_level == 8 && old_level < 8)
            || (desired_level < old_level && old_level < 8 && self.open_side(pos, fluid))
    }

    fn step(&self, pos: Position, changes: &mut Vec<Edit>, fizz: &mut Vec<Position>) {
        self.spread(pos, changes, fizz);
        // A new water cell notifies the lava beside and below it during the same edit.
        let current = changes
            .iter()
            .find(|&&(at, _)| at == pos)
            .map_or_else(|| self.block(pos), |&(_, state)| state);
        let water = changes
            .iter()
            .copied()
            .chain([(pos, current)])
            .filter(|&(_, state)| Fluid::at(state) == Some(Fluid::Water));
        let cooled: BTreeSet<_> = water
            .flat_map(|(at, _)| {
                HORIZONTAL
                    .into_iter()
                    .chain([DOWN])
                    .map(move |dir| offset(at, dir))
            })
            .filter(|&at| self.block(at).is_lava())
            .collect();
        for at in cooled {
            changes.push((at, cooled_lava(self.block(at))));
            fizz.push(at);
        }
    }

    fn spread(&self, pos: Position, changes: &mut Vec<Edit>, fizz: &mut Vec<Position>) {
        let old = self.block(pos);
        let Some(fluid) = Fluid::at(old) else {
            return;
        };
        if fluid == Fluid::Lava
            && HORIZONTAL
                .into_iter()
                .chain([UP])
                .any(|dir| Fluid::Water.level(self.block(offset(pos, dir))).is_some())
        {
            changes.push((pos, cooled_lava(old)));
            fizz.push(pos);
            return;
        }

        let current = if fluid.level(old) == Some(0) {
            old
        } else {
            self.settle(pos, fluid, None)
        };
        if current != old {
            changes.push((pos, current));
        }
        let Some(level) = fluid.level(current) else {
            return;
        };

        let below = offset(pos, DOWN);
        let support = self.block(below);
        let mut spread_down = false;
        let can_drop = Self::passes_down(current, support);
        if can_drop && fluid == Fluid::Lava && support.is_water() {
            changes.push((below, Material::Stone));
            fizz.push(below);
            spread_down = true;
        } else if can_drop && self.spreads_to(below, support, fluid, fluid.state(8)) {
            changes.push((below, fluid.state(8)));
            spread_down = true;
        }
        if spread_down {
            let sources = HORIZONTAL
                .into_iter()
                .filter(|&dir| fluid.level(self.block(offset(pos, dir))) == Some(0))
                .count();
            if sources < 3 {
                return;
            }
        } else if level != 0 && self.hole(pos, fluid) {
            return;
        }

        let out_level = if level == 8 {
            fluid.drop_off()
        } else {
            level + fluid.drop_off()
        };
        if out_level >= 8 {
            return;
        }
        let mut destinations = Vec::with_capacity(4);
        for dir in HORIZONTAL {
            let to = offset(pos, dir);
            if !self.open_side(to, fluid) {
                continue;
            }
            let old = self.block(to);
            let desired = self.settle(to, fluid, Some((pos, current)));
            let fed_by_current = if fluid
                .level(desired)
                .is_some_and(|value| value == 8 || value <= out_level)
            {
                desired
            } else {
                fluid.state(out_level)
            };
            destinations.push((self.slope(to, pos, fluid), to, old, fed_by_current));
        }
        if let Some(nearest) = destinations.iter().map(|(distance, ..)| *distance).min() {
            for (distance, to, old, next) in destinations {
                if distance == nearest && self.spreads_to(to, old, fluid, next) {
                    changes.push((to, next));
                }
            }
        }
    }
}

impl super::InstanceDir {
    pub(super) fn sim_tick_fluids(&mut self, ctx: &WorldCtx, now: Instant) {
        if let Some(mut batch) = self.fluids.pending.take() {
            match batch.result.try_recv() {
                Ok(Ok(())) => {
                    for pos in batch.fizz {
                        self.broadcast_world_sound("minecraft:block.lava.extinguish", pos, 1.0);
                    }
                    for (pos, stack) in batch.drops {
                        if let Some(reservation) = self.reserve_item(ctx.item_config) {
                            self.item_spawn(
                                stack,
                                pos.map(|axis| f64::from(axis) + 0.5),
                                [0.0, 0.15, 0.0],
                                Duration::from_millis(250),
                                reservation,
                            );
                        }
                    }
                    self.fluids
                        .notify_neighbors_from(&batch.edits, &ctx.terrain, batch.submitted);
                }
                Err(oneshot::error::TryRecvError::Empty) => {
                    batch.next_poll = now + RETRY;
                    self.fluids.pending = Some(batch);
                    return;
                }
                Ok(Err(WorldError::Busy)) => self.fluids.retry(batch.ticked, now),
                Ok(Err(_)) | Err(oneshot::error::TryRecvError::Closed) => {}
            }
        }

        let mut edits = HashMap::new();
        let mut ticked = Vec::new();
        let mut fizz = BTreeSet::new();
        let mut next = Vec::with_capacity(6);
        let mut sounds = Vec::with_capacity(3);
        for _ in 0..MAX_FLUID_EDITS {
            let Some(&(due, pos)) = self.fluids.due.first().filter(|(due, _)| *due <= now) else {
                break;
            };
            let view = FluidView {
                terrain: &ctx.terrain,
                edits: &edits,
            };
            view.step(pos, &mut next, &mut sounds);
            if edits.len() + next.len() > MAX_FLUID_EDITS {
                // This tick was not removed, and the in-flight commit gates further work.
                break;
            }
            self.fluids.due.remove(&(due, pos));
            self.fluids.scheduled.remove(&pos);
            ticked.push(pos);
            edits.extend(next.drain(..));
            fizz.extend(sounds.drain(..));
        }
        if edits.is_empty() {
            return;
        }

        let mut edits: Vec<_> = edits.into_iter().collect();
        edits.sort_unstable_by_key(|&(pos, _)| pos);
        let expected: Vec<_> = edits
            .iter()
            .map(|&(pos, _)| ctx.terrain.block(pos))
            .collect();
        let drops = edits
            .iter()
            .zip(&expected)
            .filter_map(|(&(pos, new), &old)| {
                if old == new || !old.is_fragile_for_fluid() {
                    return None;
                }
                let item = super::items::loot(old, Item::Empty);
                (item != Item::Empty).then_some((pos, item))
            })
            .collect();
        let (tx, result) = oneshot::channel();
        match ctx.blocks.worlds.submit_terrain(
            ctx.blocks.handle,
            edits.clone(),
            false,
            Some(expected),
            Reply::Control(tx),
        ) {
            Ok(()) => {
                self.fluids.pending = Some(FluidBatch {
                    submitted: now,
                    next_poll: now + RETRY,
                    edits,
                    ticked,
                    result,
                    fizz: fizz.into_iter().collect(),
                    drops,
                });
            }
            Err(WorldError::Busy) => self.fluids.retry(ticked, now),
            Err(_) => {}
        }
    }

    pub(super) fn broadcast_world_sound(&self, name: &str, pos: [i32; 3], volume: f32) {
        let center = [
            pos[0] as f64 + 0.5,
            pos[1] as f64 + 0.5,
            pos[2] as f64 + 0.5,
        ];
        let mut bytes = [0u8; 8];
        let seed = if openssl::rand::rand_bytes(&mut bytes).is_ok() {
            i64::from_be_bytes(bytes)
        } else {
            1
        };
        let pkt = std::sync::Arc::<[Vec<u8>]>::from([smolmc_protocol_777::pvp::block_sound(
            name, pos, seed, volume,
        )]);
        let at = Instant::now();
        for (&id, member) in &self.members {
            let pose = member.pending.lock().unwrap().latest;
            if pose.ready
                && (0..3)
                    .map(|i| (pose.state.position[i] - center[i]).powi(2))
                    .sum::<f64>()
                    < 256.0
            {
                self.critical(
                    id,
                    crate::gameplay::Delivery::Packets {
                        entity: None,
                        packets: std::sync::Arc::clone(&pkt),
                        at,
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn fluid_step(edits: Vec<Edit>, position: Position) -> (Vec<Edit>, Vec<Position>) {
        let terrain = crate::m1d_probe::terrain_with_edits(edits).await;
        let projected = HashMap::new();
        let view = FluidView {
            terrain: &terrain,
            edits: &projected,
        };
        let mut changes = Vec::new();
        let mut fizz = Vec::new();
        view.step(position, &mut changes, &mut fizz);
        (changes, fizz)
    }

    #[tokio::test]
    async fn water_prefers_the_nearest_drop_and_falls_before_spreading() {
        let source = [8, 64, 8];
        let (changes, _) = fluid_step(
            vec![(source, Material::water(0)), ([10, 63, 8], Material::Air)],
            source,
        )
        .await;
        assert_eq!(changes, vec![([9, 64, 8], Material::water(1))]);

        let high = [8, 65, 8];
        let (changes, _) = fluid_step(vec![(high, Material::water(0))], high).await;
        assert_eq!(changes, vec![(source, Material::water(8))]);
    }

    #[tokio::test]
    async fn water_creates_a_new_source_between_two_supported_sources() {
        let source = [8, 64, 8];
        let (changes, _) = fluid_step(
            vec![
                (source, Material::water(0)),
                ([10, 64, 8], Material::water(0)),
            ],
            source,
        )
        .await;
        assert!(changes.contains(&([9, 64, 8], Material::water(0))));
    }

    #[tokio::test]
    async fn mixing_solidifies_the_lava_beside_or_under_water() {
        let lava = [8, 64, 8];
        let water = [9, 64, 8];
        let obsidian = Material::parse("minecraft:obsidian", None).unwrap();
        let (changes, fizz) = fluid_step(
            vec![(lava, Material::lava(0)), (water, Material::water(0))],
            lava,
        )
        .await;
        assert_eq!(changes, vec![(lava, obsidian)]);
        assert_eq!(fizz, vec![lava]);

        let high = [9, 65, 8];
        let (changes, fizz) = fluid_step(
            vec![(high, Material::lava(0)), (water, Material::water(0))],
            high,
        )
        .await;
        assert_eq!(changes, vec![(water, Material::Stone)]);
        assert_eq!(fizz, vec![water]);
    }

    #[tokio::test]
    async fn flowing_water_cools_a_lava_pool_as_it_crosses() {
        let water = [8, 64, 8];
        let next = [9, 64, 8];
        let obsidian = Material::parse("minecraft:obsidian", None).unwrap();
        let (changes, fizz) = fluid_step(
            vec![
                (water, Material::water(0)),
                ([8, 63, 8], Material::lava(0)),
                ([9, 63, 8], Material::lava(4)),
            ],
            water,
        )
        .await;
        assert!(changes.contains(&(next, Material::water(1))));
        assert!(changes.contains(&([8, 63, 8], obsidian)));
        assert!(changes.contains(&([9, 63, 8], Material::Cobblestone)));
        assert_eq!(fizz, vec![[8, 63, 8], [9, 63, 8]]);
    }
}
