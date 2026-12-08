//! Immutable M1C content/geometry, independent of sessions and protocol. No live
//! simulation jobs, timers or persistence. M2A adds an explicit world-instance and
//! template model with per-instance overlays; the immutable materials and geometry
//! below remain read-only and shared. No world simulation, Java bridge or survival.
mod block;
pub mod collision;
pub mod generator;
pub mod lighting;
mod nbt;
pub mod terrain;
pub use block::{
    BLOCK_COUNT, BLOCKS, BlockRow, Material, Properties, STATE_COUNT, SlabHalf, SlabKind,
    StateInfo, TOOL_SETS, block_index, tool_set,
};
pub use generator::{BuiltinPreset, generate_world};
mod instance;
mod overlay;
mod profile;
pub use instance::{
    Dimension, TemplateId, TemplateSignature, WorldError, WorldHandle, WorldId, WorldInstance,
    WorldManager, WorldMetrics, WorldState, WorldTemplate,
};
pub use overlay::{
    DEFAULT_OVERLAY_BUDGET, InstanceError, InstanceOverlay, MAX_EDIT_BATCH, OverlayBudget,
    OverlayMemory,
};
pub use profile::{Feature, WorldLimits, WorldProfile};

pub const MIN_Y: i32 = -64;
pub const HEIGHT: i32 = 384;
pub const SURFACE: i32 = 64; // first air layer; stone ends at 63
pub const VIEW_RADIUS: i32 = 2;
pub const VIEW_CAPACITY: usize = 25;
pub const SPAWN: [f64; 3] = [8.0, 65.0, 8.0];
pub const HORIZONTAL_BOUND: f64 = 100_000.0;

#[derive(Debug, Default)]
pub struct VirtualStone;
impl VirtualStone {
    pub fn block(&self, y: i32) -> Material {
        if (MIN_Y..SURFACE).contains(&y) {
            Material::Stone
        } else {
            Material::Air
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}
impl ChunkPos {
    pub const ORIGIN: Self = Self { x: 0, z: 0 };
    pub fn from_position(x: f64, z: f64) -> Option<Self> {
        if !x.is_finite()
            || !z.is_finite()
            || x.abs() > HORIZONTAL_BOUND
            || z.abs() > HORIZONTAL_BOUND
        {
            return None;
        }
        Some(Self {
            x: (x / 16.0).floor() as i32,
            z: (z / 16.0).floor() as i32,
        })
    }
    pub fn contains(self, other: Self) -> bool {
        self.x.abs_diff(other.x) <= VIEW_RADIUS as u32
            && self.z.abs_diff(other.z) <= VIEW_RADIUS as u32
    }
}

const VIEW_WIDTH: usize = (2 * VIEW_RADIUS + 1) as usize;
const VIEW_MASK: u32 = (1 << VIEW_CAPACITY) - 1;

// Stable ties in x-major order. Only squared distance determines send priority.
const CHUNK_ORDER: [(i32, i32); VIEW_CAPACITY] = {
    let mut offsets = [(0, 0); VIEW_CAPACITY];
    let (mut distance, mut index) = (0, 0);
    while distance <= 2 * VIEW_RADIUS * VIEW_RADIUS {
        let mut x = -VIEW_RADIUS;
        while x <= VIEW_RADIUS {
            let mut z = -VIEW_RADIUS;
            while z <= VIEW_RADIUS {
                if x * x + z * z == distance {
                    offsets[index] = (x, z);
                    index += 1;
                }
                z += 1;
            }
            x += 1;
        }
        distance += 1;
    }
    offsets
};
const CHUNK_BITS: [u32; VIEW_CAPACITY] = {
    let mut bits = [0; VIEW_CAPACITY];
    let mut i = 0;
    while i < VIEW_CAPACITY {
        let (x, z) = CHUNK_ORDER[i];
        bits[(x + VIEW_RADIUS) as usize * VIEW_WIDTH + (z + VIEW_RADIUS) as usize] = 1 << i;
        i += 1;
    }
    bits
};

/// Fixed-capacity, allocation-free subscriber state. Pending chunks are computed
/// from desired center and sent entries, so rapid travel cannot grow a mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkView {
    center: ChunkPos,
    sent: [ChunkPos; VIEW_CAPACITY],
    occupied: u32,
    departures: u32,
    missing: u32,
}
impl Default for ChunkView {
    fn default() -> Self {
        Self {
            center: ChunkPos::ORIGIN,
            sent: [ChunkPos::ORIGIN; VIEW_CAPACITY],
            occupied: 0,
            departures: 0,
            missing: VIEW_MASK,
        }
    }
}
impl ChunkView {
    fn chunk_bit(&self, pos: ChunkPos) -> u32 {
        if !self.center.contains(pos) {
            return 0;
        }
        let x = (pos.x - self.center.x + VIEW_RADIUS) as usize;
        let z = (pos.z - self.center.z + VIEW_RADIUS) as usize;
        CHUNK_BITS[x * VIEW_WIDTH + z]
    }

    fn slots(mut mask: u32) -> impl Iterator<Item = usize> {
        std::iter::from_fn(move || {
            let slot = mask.trailing_zeros();
            if mask == 0 {
                return None;
            }
            mask &= mask - 1;
            Some(slot as usize)
        })
    }

    pub fn positions(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        Self::slots(self.occupied).map(|slot| self.sent[slot])
    }
    pub fn center(&self) -> ChunkPos {
        self.center
    }
    pub fn set_center(&mut self, center: ChunkPos) {
        if self.center == center {
            return;
        }
        self.center = center;
        self.missing = VIEW_MASK;
        self.departures = 0;
        for slot in Self::slots(self.occupied) {
            let bit = self.chunk_bit(self.sent[slot]);
            if bit == 0 {
                self.departures |= 1 << slot;
            } else {
                self.missing &= !bit;
            }
        }
    }
    pub fn loaded(&self) -> usize {
        self.occupied.count_ones() as usize
    }
    pub fn contains(&self, pos: ChunkPos) -> bool {
        let bit = self.chunk_bit(pos);
        if bit != 0 {
            return self.missing & bit == 0;
        }
        Self::slots(self.departures).any(|slot| self.sent[slot] == pos)
    }
    pub fn next_unload(&self) -> Option<ChunkPos> {
        Self::slots(self.departures)
            .map(|slot| self.sent[slot])
            .min()
    }
    pub fn remove(&mut self, pos: ChunkPos) {
        let bit = self.chunk_bit(pos);
        if bit & self.missing != 0 {
            return;
        }
        let candidates = if bit == 0 {
            self.departures
        } else {
            self.occupied & !self.departures
        };
        if let Some(slot) = Self::slots(candidates).find(|&slot| self.sent[slot] == pos) {
            self.occupied &= !(1 << slot);
            self.departures &= !(1 << slot);
            self.missing |= bit;
            self.sent[slot] = ChunkPos::ORIGIN;
        }
    }
    pub fn next_missing(&self) -> Option<ChunkPos> {
        let &(x, z) = CHUNK_ORDER.get(self.missing.trailing_zeros() as usize)?;
        Some(ChunkPos {
            x: self.center.x + x,
            z: self.center.z + z,
        })
    }
    pub fn insert(&mut self, pos: ChunkPos) -> bool {
        let bit = self.chunk_bit(pos);
        let free = VIEW_MASK & !self.occupied;
        if self.missing & bit == 0 || free == 0 {
            return false;
        }
        let slot = free.trailing_zeros();
        self.sent[slot as usize] = pos;
        self.occupied |= 1 << slot;
        self.missing &= !bit;
        true
    }
}

/// Fixed M2A live-world safety cap, not a capacity promise.
pub const fn instance_limit() -> usize {
    instance::MAX_INSTANCES
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn virtual_material_and_negative_coordinates() {
        let world = VirtualStone;
        assert_eq!(world.block(-65), Material::Air);
        assert_eq!(world.block(-64), Material::Stone);
        assert_eq!(world.block(63), Material::Stone);
        assert_eq!(world.block(64), Material::Air);
        for (x, chunk) in [
            (-16.01, -2),
            (-16.0, -1),
            (-0.01, -1),
            (0.0, 0),
            (15.99, 0),
            (16.0, 1),
        ] {
            assert_eq!(
                ChunkPos::from_position(x, x),
                Some(ChunkPos { x: chunk, z: chunk })
            );
        }
        assert!(ChunkPos::from_position(f64::NAN, 0.0).is_none());
    }
    #[test]
    fn walking_edges_unloads_only_departures_and_retains_overlap() {
        let mut view = ChunkView::default();
        while let Some(pos) = view.next_missing() {
            assert!(view.insert(pos));
        }
        assert_eq!(view.loaded(), 25);
        view.set_center(ChunkPos { x: 1, z: 0 });
        let mut removed = 0;
        while let Some(pos) = view.next_unload() {
            assert_eq!(pos.x, -2);
            view.remove(pos);
            removed += 1;
        }
        assert_eq!(removed, 5);
        let mut added = 0;
        while let Some(pos) = view.next_missing() {
            assert_eq!(pos.x, 3);
            assert!(view.insert(pos));
            added += 1;
        }
        assert_eq!(added, 5);
        assert_eq!(view.loaded(), 25);
    }
    #[test]
    fn churn_stays_fixed_size_and_deduplicated() {
        let mut view = ChunkView::default();
        for x in -100..100 {
            view.set_center(ChunkPos { x, z: -x });
            while let Some(pos) = view.next_unload() {
                view.remove(pos);
            }
            while let Some(pos) = view.next_missing() {
                assert!(view.insert(pos));
                assert!(!view.insert(pos));
            }
            assert_eq!(view.loaded(), 25);
        }
        assert!(std::mem::size_of::<ChunkView>() <= 512);
    }
}
