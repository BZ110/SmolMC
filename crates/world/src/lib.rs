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

/// `ChunkMap.setServerViewDistance` bounds (`Mth.clamp(distance, 2, 32)`).
pub const MIN_VIEW_DISTANCE: i32 = 2;
pub const MAX_VIEW_DISTANCE: i32 = 32;
/// Side of the toroidal sent-chunk bitset: the widest tracked square
/// (`ChunkTrackingView.Positioned`: `vd + 1` around the center) at the
/// maximum view distance.
const TORUS: i32 = 2 * (MAX_VIEW_DISTANCE + 1) + 1;
const TORUS_CELLS: usize = (TORUS * TORUS) as usize;
const WORDS: usize = TORUS_CELLS.div_ceil(64);

/// `ChunkTrackingView.isWithinDistance(cx, cz, vd, x, z, includeNeighbors
/// = true)`: the cylindrical tracking set with its one-chunk buffer.
pub fn within_view(center: ChunkPos, distance: i32, pos: ChunkPos) -> bool {
    let dx = (i64::from(pos.x.abs_diff(center.x)) - 2).max(0);
    let dz = (i64::from(pos.z.abs_diff(center.z)) - 2).max(0);
    dx * dx + dz * dz < i64::from(distance) * i64::from(distance)
}

/// Send order: squared distance to the center, ties x-major then z.
static CHUNK_ORDER: std::sync::LazyLock<Box<[(i8, i8)]>> = std::sync::LazyLock::new(|| {
    let r = MAX_VIEW_DISTANCE + 1;
    let mut order: Vec<(i8, i8)> = (-r..=r)
        .flat_map(|x| (-r..=r).map(move |z| (x as i8, z as i8)))
        .collect();
    order.sort_by_key(|&(x, z)| {
        let (x, z) = (i32::from(x), i32::from(z));
        (x * x + z * z, x, z)
    });
    order.into_boxed_slice()
});

/// Fixed-size, allocation-free subscriber state for one player's chunk
/// view (`ChunkTrackingView.Positioned` plus `PlayerChunkSender`'s sent
/// set). Sent chunks are bits of a toroidal grid indexed by absolute chunk
/// coordinates modulo [`TORUS`]; a bit is decoded against `frame`, a
/// center whose tracked square holds every sent chunk. Pending chunks are
/// computed from the center, the distance and the sent bits, so rapid
/// travel cannot grow a mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkView {
    center: ChunkPos,
    distance: i32,
    frame: ChunkPos,
    count: u16,
    departures: u16,
    /// Index into the send order before which nothing is missing.
    cursor: u16,
    sent: [u64; WORDS],
}
impl Default for ChunkView {
    fn default() -> Self {
        Self::new(MIN_VIEW_DISTANCE)
    }
}
impl ChunkView {
    pub fn new(distance: i32) -> Self {
        Self {
            center: ChunkPos::ORIGIN,
            distance: distance.clamp(MIN_VIEW_DISTANCE, MAX_VIEW_DISTANCE),
            frame: ChunkPos::ORIGIN,
            count: 0,
            departures: 0,
            cursor: 0,
            sent: [0; WORDS],
        }
    }
    fn slot(pos: ChunkPos) -> usize {
        (pos.x.rem_euclid(TORUS) * TORUS + pos.z.rem_euclid(TORUS)) as usize
    }
    fn bit(&self, slot: usize) -> bool {
        self.sent[slot / 64] & (1 << (slot % 64)) != 0
    }
    fn decode(&self, slot: usize) -> ChunkPos {
        let axis = |index: i32, frame: i32| {
            let mut d = (index - frame.rem_euclid(TORUS)).rem_euclid(TORUS);
            if d > TORUS / 2 {
                d -= TORUS;
            }
            frame + d
        };
        let slot = slot as i32;
        ChunkPos {
            x: axis(slot / TORUS, self.frame.x),
            z: axis(slot % TORUS, self.frame.z),
        }
    }
    fn sent_slots(&self) -> impl Iterator<Item = usize> + '_ {
        self.sent.iter().enumerate().flat_map(|(w, &word)| {
            let mut bits = word;
            std::iter::from_fn(move || {
                if bits == 0 {
                    return None;
                }
                let b = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                Some(w * 64 + b)
            })
        })
    }
    /// Chunks sent and not yet forgotten (including departures).
    pub fn positions(&self) -> impl Iterator<Item = ChunkPos> + '_ {
        self.sent_slots().map(|slot| self.decode(slot))
    }
    pub fn center(&self) -> ChunkPos {
        self.center
    }
    /// The effective view distance (`getPlayerViewDistance`).
    pub fn distance(&self) -> i32 {
        self.distance
    }
    /// True when `pos` is in the tracked view (sent or pending).
    pub fn in_view(&self, pos: ChunkPos) -> bool {
        within_view(self.center, self.distance, pos)
    }
    fn recount(&mut self) {
        self.cursor = 0;
        self.departures = self
            .positions()
            .filter(|&p| !within_view(self.center, self.distance, p))
            .count() as u16;
        if self.departures == 0 {
            self.frame = self.center;
        }
    }
    pub fn set_center(&mut self, center: ChunkPos) {
        if self.center == center {
            return;
        }
        self.center = center;
        self.recount();
    }
    /// `ChunkMap.updateChunkTracking` with a new player view distance.
    pub fn set_distance(&mut self, distance: i32) {
        let distance = distance.clamp(MIN_VIEW_DISTANCE, MAX_VIEW_DISTANCE);
        if self.distance == distance {
            return;
        }
        self.distance = distance;
        self.recount();
    }
    pub fn loaded(&self) -> usize {
        usize::from(self.count)
    }
    /// True when `pos` was sent and not forgotten.
    pub fn contains(&self, pos: ChunkPos) -> bool {
        let slot = Self::slot(pos);
        self.bit(slot) && self.decode(slot) == pos
    }
    /// Entity tracking: a sent chunk within `distance` chunks of the center
    /// on both axes (`TrackedEntity.updatePlayer` caps the range at
    /// `viewDistance * 16`).
    pub fn tracks(&self, pos: ChunkPos) -> bool {
        pos.x.abs_diff(self.center.x) <= self.distance as u32
            && pos.z.abs_diff(self.center.z) <= self.distance as u32
            && self.contains(pos)
    }
    /// The next sent chunk outside the view, in `ChunkTrackingView.difference`
    /// order (x-major, then z).
    pub fn next_unload(&self) -> Option<ChunkPos> {
        if self.departures == 0 {
            return None;
        }
        self.positions()
            .filter(|&p| !within_view(self.center, self.distance, p))
            .min()
    }
    pub fn remove(&mut self, pos: ChunkPos) {
        if !self.contains(pos) {
            return;
        }
        let slot = Self::slot(pos);
        self.sent[slot / 64] &= !(1 << (slot % 64));
        self.count -= 1;
        if within_view(self.center, self.distance, pos) {
            self.cursor = 0;
        } else {
            self.departures -= 1;
            if self.departures == 0 {
                self.frame = self.center;
            }
        }
    }
    fn missing_from(&self, mut index: usize) -> Option<(usize, ChunkPos)> {
        let limit = 2 * (self.distance + 1) * (self.distance + 1);
        while let Some(&(dx, dz)) = CHUNK_ORDER.get(index) {
            let (dx, dz) = (i32::from(dx), i32::from(dz));
            if dx * dx + dz * dz > limit {
                return None;
            }
            let pos = ChunkPos {
                x: self.center.x + dx,
                z: self.center.z + dz,
            };
            if within_view(self.center, self.distance, pos) && !self.contains(pos) {
                return Some((index, pos));
            }
            index += 1;
        }
        None
    }
    /// The nearest pending chunk (`PlayerChunkSender` sends the closest first).
    pub fn next_missing(&self) -> Option<ChunkPos> {
        self.missing_from(usize::from(self.cursor)).map(|(_, p)| p)
    }
    /// Marks `pos` sent. Refused while forgotten chunks are still pending
    /// (they own the decode frame) or when `pos` is not missing.
    pub fn insert(&mut self, pos: ChunkPos) -> bool {
        let slot = Self::slot(pos);
        if self.departures != 0 || self.bit(slot) || !within_view(self.center, self.distance, pos) {
            return false;
        }
        self.sent[slot / 64] |= 1 << (slot % 64);
        self.count += 1;
        if let Some((index, _)) = self.missing_from(usize::from(self.cursor)) {
            self.cursor = index as u16;
        } else {
            self.cursor = CHUNK_ORDER.len() as u16;
        }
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
        // View distance 2: the vanilla 7x7 tracking square.
        assert_eq!(view.loaded(), 49);
        view.set_center(ChunkPos { x: 1, z: 0 });
        let mut removed = 0;
        while let Some(pos) = view.next_unload() {
            assert_eq!(pos.x, -3);
            view.remove(pos);
            removed += 1;
        }
        assert_eq!(removed, 7);
        let mut added = 0;
        while let Some(pos) = view.next_missing() {
            assert_eq!(pos.x, 4);
            assert!(view.insert(pos));
            added += 1;
        }
        assert_eq!(added, 7);
        assert_eq!(view.loaded(), 49);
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
            assert_eq!(view.loaded(), 49);
        }
        assert!(std::mem::size_of::<ChunkView>() <= 640);
    }
    #[test]
    fn cylindrical_sets_distance_changes_and_far_jumps() {
        let count = |vd| {
            let c = ChunkPos::ORIGIN;
            (-40..=40)
                .flat_map(|x| (-40..=40).map(move |z| ChunkPos { x, z }))
                .filter(|&p| within_view(c, vd, p))
                .count()
        };
        // `ChunkTrackingView.isWithinDistance`, includeNeighbors.
        assert_eq!(count(2), 49);
        assert_eq!(count(8), 329);
        assert!(within_view(ChunkPos::ORIGIN, 8, ChunkPos { x: 9, z: 5 }));
        assert!(!within_view(ChunkPos::ORIGIN, 8, ChunkPos { x: 9, z: 6 }));
        let mut view = ChunkView::new(8);
        while let Some(pos) = view.next_missing() {
            assert!(view.insert(pos));
        }
        assert_eq!(view.loaded(), 329);
        view.set_distance(3);
        while let Some(pos) = view.next_unload() {
            view.remove(pos);
        }
        assert_eq!(view.loaded(), count(3));
        // A jump of exactly one torus width cannot alias old chunks.
        view.set_center(ChunkPos { x: TORUS, z: 0 });
        assert!(view.next_missing().is_some());
        assert!(!view.contains(ChunkPos { x: TORUS, z: 0 }));
        assert!(!view.insert(ChunkPos { x: TORUS, z: 0 }));
        while let Some(pos) = view.next_unload() {
            view.remove(pos);
        }
        assert_eq!(view.loaded(), 0);
        while let Some(pos) = view.next_missing() {
            assert!(view.insert(pos));
        }
        assert_eq!(view.loaded(), count(3));
        assert!(view.tracks(ChunkPos { x: TORUS + 3, z: 0 }));
        assert!(!view.tracks(ChunkPos { x: TORUS + 4, z: 0 }));
    }
    /// Resource profile: a full view load and a chunk-boundary walk at
    /// the vanilla default view distance 10. Prints ns per chunk.
    #[test]
    fn view_costs_at_default_distance() {
        let mut view = ChunkView::new(10);
        let started = std::time::Instant::now();
        let mut sent = 0u32;
        for step in 0..64 {
            view.set_center(ChunkPos { x: step, z: 0 });
            while let Some(pos) = view.next_unload() {
                view.remove(pos);
            }
            while let Some(pos) = view.next_missing() {
                assert!(view.insert(pos));
                sent += 1;
            }
        }
        let per = started.elapsed().as_nanos() / u128::from(sent);
        eprintln!(
            "chunk view: {sent} chunks, {per} ns per sent chunk, {} bytes",
            std::mem::size_of::<ChunkView>()
        );
        assert!(view.loaded() > 400);
    }
}
