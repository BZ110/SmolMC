//! Sparse immutable chunk snapshots. Clone shares all data; a write copies only
//! the chunk index and touched sparse chunks. Empty overlays allocate nothing.
use crate::{ChunkPos, Material, WorldError, WorldLimits};
use std::{
    mem::size_of,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};
const ARC_HEADER: usize = 2 * size_of::<usize>();
pub const MAX_EDIT_BATCH: usize = 4096;
pub const DEFAULT_OVERLAY_BUDGET: usize = 64 * 1024 * 1024;
#[derive(Debug)]
pub struct OverlayBudget {
    limit: usize,
    used: AtomicUsize,
    peak: AtomicUsize,
}
impl OverlayBudget {
    pub fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            limit,
            used: AtomicUsize::new(0),
            peak: AtomicUsize::new(0),
        })
    }
    pub fn snapshot(&self) -> OverlayMemory {
        OverlayMemory {
            limit: self.limit,
            charged_bytes: self.used.load(Relaxed),
            peak_charged_bytes: self.peak.load(Relaxed),
        }
    }
    pub(crate) fn reserve(self: &Arc<Self>, bytes: usize) -> Result<Charge, WorldError> {
        let old = self
            .used
            .try_update(Relaxed, Relaxed, |n| {
                n.checked_add(bytes).filter(|n| *n <= self.limit)
            })
            .map_err(|_| WorldError::GlobalOverlayBudgetExceeded)?;
        self.peak.fetch_max(old + bytes, Relaxed);
        Ok(Charge {
            budget: Arc::clone(self),
            bytes,
        })
    }
}
/// Known Arc headers, structs and boxed payload lengths. Excludes allocator
/// metadata/rounding, temporary mutation buffers and OS/runtime memory; not RSS.
#[derive(Clone, Copy, Debug, Default)]
pub struct OverlayMemory {
    pub limit: usize,
    pub charged_bytes: usize,
    pub peak_charged_bytes: usize,
}
#[derive(Debug)]
pub(crate) struct Charge {
    budget: Arc<OverlayBudget>,
    bytes: usize,
}
impl Drop for Charge {
    fn drop(&mut self) {
        self.budget.used.fetch_sub(self.bytes, Relaxed);
    }
}
#[derive(Debug)]
struct EditedChunk {
    pos: ChunkPos,
    entries: Box<[(u32, Material)]>,
    charge: Charge,
}
#[derive(Debug)]
struct Index {
    chunks: Box<[Arc<EditedChunk>]>,
    count: usize,
    logical_bytes: usize,
    _charge: Charge,
}
#[derive(Clone, Debug, Default)]
pub struct InstanceOverlay {
    index: Option<Arc<Index>>,
    lights: Option<Arc<LightIndex>>,
    block_lights: Option<Arc<LightIndex>>,
}
#[derive(Debug)]
struct LightSection {
    data: Arc<[u8]>,
    _charge: Charge,
}
#[derive(Debug)]
struct LightIndex {
    entries: Box<[(crate::lighting::LightKey, Arc<LightSection>)]>,
    bytes: usize,
    _charge: Charge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstanceError {
    CapacityExceeded,
}
fn local(pos: [i32; 3]) -> (ChunkPos, u32) {
    (
        ChunkPos {
            x: pos[0].div_euclid(16),
            z: pos[2].div_euclid(16),
        },
        (((pos[1] - crate::MIN_Y) as u32) << 8)
            | ((pos[2].rem_euclid(16) as u32) << 4)
            | pos[0].rem_euclid(16) as u32,
    )
}
fn absolute(chunk: ChunkPos, key: u32) -> [i32; 3] {
    [
        chunk.x * 16 + (key & 15) as i32,
        crate::MIN_Y + (key >> 8) as i32,
        chunk.z * 16 + ((key >> 4) & 15) as i32,
    ]
}
fn same_light_index(a: &Option<Arc<LightIndex>>, b: &Option<Arc<LightIndex>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    }
}
fn diff_chunk_entries(
    chunk: ChunkPos,
    old: &[(u32, Material)],
    new: &[(u32, Material)],
    on_change: &mut impl FnMut([i32; 3], Option<Material>),
) {
    let (mut i, mut j) = (0, 0);
    while i < old.len() && j < new.len() {
        match old[i].0.cmp(&new[j].0) {
            std::cmp::Ordering::Less => {
                on_change(absolute(chunk, old[i].0), None);
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                on_change(absolute(chunk, new[j].0), Some(new[j].1));
                j += 1;
            }
            std::cmp::Ordering::Equal => {
                if old[i].1 != new[j].1 {
                    on_change(absolute(chunk, new[j].0), Some(new[j].1));
                }
                i += 1;
                j += 1;
            }
        }
    }
    while i < old.len() {
        on_change(absolute(chunk, old[i].0), None);
        i += 1;
    }
    while j < new.len() {
        on_change(absolute(chunk, new[j].0), Some(new[j].1));
        j += 1;
    }
}

fn light_section(index: &Option<Arc<LightIndex>>, key: crate::lighting::LightKey) -> Option<&[u8]> {
    let l = index.as_ref()?;
    l.entries
        .binary_search_by_key(&key, |e| e.0)
        .ok()
        .map(|i| l.entries[i].1.data.as_ref())
}
fn chunk_light_sections(
    index: &Option<Arc<LightIndex>>,
    chunk: ChunkPos,
) -> impl Iterator<Item = (i32, &[u8])> {
    let entries = index.as_ref().map_or(&[][..], |l| l.entries.as_ref());
    let start = entries.partition_point(|entry| entry.0.0 < chunk);
    entries[start..]
        .iter()
        .take_while(move |entry| entry.0.0 == chunk)
        .map(|((_, y), section)| (*y, section.data.as_ref()))
}
fn update_light_index(
    current: &Option<Arc<LightIndex>>,
    base: &crate::terrain::ImportedTerrain,
    patch: crate::lighting::LightSections,
    block_layer: bool,
    budget: &Arc<OverlayBudget>,
) -> Result<Option<Arc<LightIndex>>, WorldError> {
    if patch.is_empty() {
        return Ok(current.clone());
    }
    let mut entries = current
        .as_ref()
        .map_or_else(Vec::new, |l| l.entries.to_vec());
    let mut changed = false;
    let default_fill = if block_layer { 0 } else { 255 };
    for (key, data) in patch {
        let base_data = base
            .chunks
            .get(&key.0)
            .and_then(|c| c.light_sections.get(&key.1))
            .and_then(|l| {
                if block_layer {
                    l.1.as_ref()
                } else {
                    l.0.as_ref()
                }
            });
        let found = entries.binary_search_by_key(&key, |e| e.0);
        if base_data.map(AsRef::as_ref) == Some(data.as_ref())
            || (base_data.is_none() && data.iter().all(|b| *b == default_fill))
        {
            if let Ok(i) = found {
                entries.remove(i);
                changed = true;
            }
            continue;
        }
        if found.is_ok_and(|i| entries[i].1.data.as_ref() == data.as_ref()) {
            continue;
        }
        let bytes = ARC_HEADER + size_of::<LightSection>() + data.len();
        let node = Arc::new(LightSection {
            data,
            _charge: budget.reserve(bytes)?,
        });
        match found {
            Ok(i) => entries[i].1 = node,
            Err(i) => entries.insert(i, (key, node)),
        }
        changed = true;
    }
    if !changed {
        return Ok(current.clone());
    }
    if entries.is_empty() {
        return Ok(None);
    }
    let root = ARC_HEADER
        + size_of::<LightIndex>()
        + entries.len() * size_of::<(crate::lighting::LightKey, Arc<LightSection>)>();
    let bytes = root + entries.iter().map(|(_, s)| s._charge.bytes).sum::<usize>();
    Ok(Some(Arc::new(LightIndex {
        entries: entries.into_boxed_slice(),
        bytes,
        _charge: budget.reserve(root)?,
    })))
}
impl InstanceOverlay {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn same_snapshot(&self, other: &Self) -> bool {
        self.same_blocks(other)
            && same_light_index(&self.lights, &other.lights)
            && same_light_index(&self.block_lights, &other.block_lights)
    }
    pub fn same_blocks(&self, other: &Self) -> bool {
        match (&self.index, &other.index) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
    pub fn shares_chunk(&self, other: &Self, pos: ChunkPos) -> bool {
        match (self.chunk(pos), other.chunk(pos)) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
    fn chunks(&self) -> &[Arc<EditedChunk>] {
        self.index.as_ref().map_or(&[], |i| &i.chunks)
    }
    fn chunk(&self, pos: ChunkPos) -> Option<&Arc<EditedChunk>> {
        self.chunks()
            .binary_search_by_key(&pos, |c| c.pos)
            .ok()
            .map(|i| &self.chunks()[i])
    }
    pub fn override_at(&self, pos: [i32; 3]) -> Option<Material> {
        if !(crate::MIN_Y..crate::MIN_Y + crate::HEIGHT).contains(&pos[1]) {
            return None;
        }
        let (chunk, key) = local(pos);
        let entries = &self.chunk(chunk)?.entries;
        entries
            .binary_search_by_key(&key, |e| e.0)
            .ok()
            .map(|i| entries[i].1)
    }
    pub fn get_block(&self, pos: [i32; 3], base: impl Fn(i32) -> Material) -> Material {
        self.override_at(pos).unwrap_or_else(|| base(pos[1]))
    }
    pub fn edits(&self) -> impl Iterator<Item = ([i32; 3], Material)> + '_ {
        self.chunks().iter().flat_map(|c| {
            c.entries
                .iter()
                .map(move |&(key, m)| (absolute(c.pos, key), m))
        })
    }
    pub fn chunk_edits(&self, pos: ChunkPos) -> impl Iterator<Item = ([i32; 3], Material)> + '_ {
        self.chunk(pos).into_iter().flat_map(move |c| {
            c.entries
                .iter()
                .map(move |&(key, m)| (absolute(pos, key), m))
        })
    }
    pub fn edit_count(&self) -> usize {
        self.index.as_ref().map_or(0, |i| i.count)
    }
    pub fn modified_chunks(&self) -> usize {
        self.chunks().len()
    }
    pub fn logical_bytes(&self) -> usize {
        self.index.as_ref().map_or(0, |i| i.logical_bytes)
            + self.lights.as_ref().map_or(0, |l| l.bytes)
            + self.block_lights.as_ref().map_or(0, |l| l.bytes)
    }
    /// Transactional: all positions must be validated by the world owner first.
    /// None removes an override; duplicates apply in input order (last wins).
    pub(crate) fn apply(
        &self,
        changes: &[([i32; 3], Option<Material>)],
        limits: WorldLimits,
        budget: &Arc<OverlayBudget>,
    ) -> Result<Self, WorldError> {
        // Live input is capped by the manager before it reaches this layer.
        // Startup restore can supply the complete, already-validated overlay.
        let mut sorted: Vec<_> = changes
            .iter()
            .enumerate()
            .map(|(ordinal, (pos, m))| {
                let (c, k) = local(*pos);
                (c, k, ordinal, *m)
            })
            .collect();
        sorted.sort_unstable_by_key(|e| (e.0, e.1, e.2));
        let mut chunks = self.chunks().to_vec();
        let mut at = 0;
        while at < sorted.len() {
            let pos = sorted[at].0;
            let found = chunks.binary_search_by_key(&pos, |c| c.pos);
            let mut entries = found
                .as_ref()
                .ok()
                .map_or_else(Vec::new, |&i| chunks[i].entries.to_vec());
            while at < sorted.len() && sorted[at].0 == pos {
                let (_, key, _, m) = sorted[at];
                match (entries.binary_search_by_key(&key, |e| e.0), m) {
                    (Ok(i), Some(m)) => entries[i].1 = m,
                    (Ok(i), None) => {
                        entries.remove(i);
                    }
                    (Err(i), Some(m)) => entries.insert(i, (key, m)),
                    (Err(_), None) => {}
                }
                at += 1;
            }
            if let Ok(i) = found
                && chunks[i].entries.as_ref() == entries.as_slice()
            {
                continue;
            }
            if entries.is_empty() {
                if let Ok(i) = found {
                    chunks.remove(i);
                }
                continue;
            }
            let bytes = ARC_HEADER
                + size_of::<EditedChunk>()
                + entries.len() * size_of::<(u32, Material)>();
            let chunk = Arc::new(EditedChunk {
                pos,
                entries: entries.into_boxed_slice(),
                charge: budget.reserve(bytes)?,
            });
            match found {
                Ok(i) => chunks[i] = chunk,
                Err(i) => chunks.insert(i, chunk),
            }
        }
        if chunks.is_empty() {
            return Ok(Self {
                index: None,
                lights: self.lights.clone(),
                block_lights: self.block_lights.clone(),
            });
        }
        if chunks.len() == self.chunks().len()
            && chunks
                .iter()
                .zip(self.chunks())
                .all(|(a, b)| Arc::ptr_eq(a, b))
        {
            return Ok(self.clone());
        }
        let count = chunks.iter().map(|c| c.entries.len()).sum();
        let index_bytes =
            ARC_HEADER + size_of::<Index>() + chunks.len() * size_of::<Arc<EditedChunk>>();
        let logical_bytes = index_bytes + chunks.iter().map(|c| c.charge.bytes).sum::<usize>();
        if count > limits.max_edits {
            return Err(WorldError::OverlayCapacityExceeded);
        }
        let light_bytes = self.lights.as_ref().map_or(0, |l| l.bytes)
            + self.block_lights.as_ref().map_or(0, |l| l.bytes);
        if chunks.len() > limits.max_modified_chunks
            || logical_bytes + light_bytes > limits.max_overlay_bytes
        {
            return Err(WorldError::WorldBudgetExceeded);
        }
        Ok(Self {
            lights: self.lights.clone(),
            block_lights: self.block_lights.clone(),
            index: Some(Arc::new(Index {
                chunks: chunks.into_boxed_slice(),
                count,
                logical_bytes,
                _charge: budget.reserve(index_bytes)?,
            })),
        })
    }
    pub fn sky_section(&self, key: crate::lighting::LightKey) -> Option<&[u8]> {
        light_section(&self.lights, key)
    }
    pub fn block_section(&self, key: crate::lighting::LightKey) -> Option<&[u8]> {
        light_section(&self.block_lights, key)
    }
    pub fn chunk_sky_light(&self, chunk: ChunkPos) -> impl Iterator<Item = (i32, &[u8])> {
        chunk_light_sections(&self.lights, chunk)
    }
    pub fn chunk_block_light(&self, chunk: ChunkPos) -> impl Iterator<Item = (i32, &[u8])> {
        chunk_light_sections(&self.block_lights, chunk)
    }
    pub fn light_sections(&self) -> impl Iterator<Item = (crate::lighting::LightKey, &[u8])> {
        self.lights
            .iter()
            .flat_map(|l| l.entries.iter().map(|(key, s)| (*key, s.data.as_ref())))
    }
    pub fn block_light_sections(&self) -> impl Iterator<Item = (crate::lighting::LightKey, &[u8])> {
        self.block_lights
            .iter()
            .flat_map(|l| l.entries.iter().map(|(key, s)| (*key, s.data.as_ref())))
    }
    /// Stream block differences between `self` (older) and `newer` inside chunks
    /// selected by `in_view`, skipping pointer-shared chunks in O(1).
    pub fn diff_blocks_in_chunks(
        &self,
        newer: &Self,
        mut in_view: impl FnMut(ChunkPos) -> bool,
        mut on_change: impl FnMut([i32; 3], Option<Material>),
    ) {
        if self.same_blocks(newer) {
            return;
        }
        let old = self.chunks();
        let new = newer.chunks();
        let (mut i, mut j) = (0, 0);
        while i < old.len() && j < new.len() {
            match old[i].pos.cmp(&new[j].pos) {
                std::cmp::Ordering::Less => {
                    if in_view(old[i].pos) {
                        for &(key, _) in old[i].entries.iter() {
                            on_change(absolute(old[i].pos, key), None);
                        }
                    }
                    i += 1;
                }
                std::cmp::Ordering::Greater => {
                    if in_view(new[j].pos) {
                        for &(key, mat) in new[j].entries.iter() {
                            on_change(absolute(new[j].pos, key), Some(mat));
                        }
                    }
                    j += 1;
                }
                std::cmp::Ordering::Equal => {
                    if !Arc::ptr_eq(&old[i], &new[j]) && in_view(new[j].pos) {
                        diff_chunk_entries(
                            new[j].pos,
                            &old[i].entries,
                            &new[j].entries,
                            &mut on_change,
                        );
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
        while i < old.len() {
            if in_view(old[i].pos) {
                for &(key, _) in old[i].entries.iter() {
                    on_change(absolute(old[i].pos, key), None);
                }
            }
            i += 1;
        }
        while j < new.len() {
            if in_view(new[j].pos) {
                for &(key, mat) in new[j].entries.iter() {
                    on_change(absolute(new[j].pos, key), Some(mat));
                }
            }
            j += 1;
        }
    }
    /// Stream sky (`block_layer = false`) or block (`block_layer = true`) light
    /// section differences inside chunks selected by `in_view`, skipping
    /// pointer-shared `Arc<LightSection>` entries in O(1).
    pub fn diff_light_sections(
        &self,
        newer: &Self,
        block_layer: bool,
        mut in_view: impl FnMut(ChunkPos) -> bool,
        mut on_change: impl FnMut(ChunkPos, i32, Option<&[u8]>),
    ) {
        let (old_idx, new_idx) = if block_layer {
            (&self.block_lights, &newer.block_lights)
        } else {
            (&self.lights, &newer.lights)
        };
        if same_light_index(old_idx, new_idx) {
            return;
        }
        let old = old_idx.as_ref().map_or(&[][..], |l| l.entries.as_ref());
        let new = new_idx.as_ref().map_or(&[][..], |l| l.entries.as_ref());
        let (mut i, mut j) = (0, 0);
        while i < old.len() && j < new.len() {
            match old[i].0.cmp(&new[j].0) {
                std::cmp::Ordering::Less => {
                    let (chunk, sy) = old[i].0;
                    if in_view(chunk) {
                        on_change(chunk, sy, None);
                    }
                    i += 1;
                }
                std::cmp::Ordering::Greater => {
                    let (chunk, sy) = new[j].0;
                    if in_view(chunk) {
                        on_change(chunk, sy, Some(new[j].1.data.as_ref()));
                    }
                    j += 1;
                }
                std::cmp::Ordering::Equal => {
                    if !Arc::ptr_eq(&old[i].1, &new[j].1) {
                        let (chunk, sy) = new[j].0;
                        if in_view(chunk) && old[i].1.data.as_ref() != new[j].1.data.as_ref() {
                            on_change(chunk, sy, Some(new[j].1.data.as_ref()));
                        }
                    }
                    i += 1;
                    j += 1;
                }
            }
        }
        while i < old.len() {
            let (chunk, sy) = old[i].0;
            if in_view(chunk) {
                on_change(chunk, sy, None);
            }
            i += 1;
        }
        while j < new.len() {
            let (chunk, sy) = new[j].0;
            if in_view(chunk) {
                on_change(chunk, sy, Some(new[j].1.data.as_ref()));
            }
            j += 1;
        }
    }
    pub(crate) fn with_lighting(
        &self,
        base: &crate::terrain::ImportedTerrain,
        patch: crate::lighting::LightPatch,
        limits: WorldLimits,
        budget: &Arc<OverlayBudget>,
    ) -> Result<Self, WorldError> {
        let lights = update_light_index(&self.lights, base, patch.sky, false, budget)?;
        let block_lights = update_light_index(&self.block_lights, base, patch.block, true, budget)?;
        let total_bytes = self.index.as_ref().map_or(0, |i| i.logical_bytes)
            + lights.as_ref().map_or(0, |l| l.bytes)
            + block_lights.as_ref().map_or(0, |l| l.bytes);
        if total_bytes > limits.max_overlay_bytes {
            return Err(WorldError::WorldBudgetExceeded);
        }
        Ok(Self {
            index: self.index.clone(),
            lights,
            block_lights,
        })
    }
    // Legacy standalone helper; managed worlds always use their shared budget.
    pub fn set_block(&mut self, pos: [i32; 3], m: Material) -> Result<(), InstanceError> {
        if !(crate::MIN_Y..crate::MIN_Y + crate::HEIGHT).contains(&pos[1]) {
            return Err(InstanceError::CapacityExceeded);
        }
        let budget = self.index.as_ref().map_or_else(
            || OverlayBudget::new(DEFAULT_OVERLAY_BUDGET),
            |i| Arc::clone(&i._charge.budget),
        );
        *self = self
            .apply(&[(pos, Some(m))], WorldLimits::default(), &budget)
            .map_err(|_| InstanceError::CapacityExceeded)?;
        Ok(())
    }
    pub fn remove_block(&mut self, pos: [i32; 3]) -> Option<Material> {
        let old = self.override_at(pos)?;
        let budget = Arc::clone(&self.index.as_ref()?._charge.budget);
        *self = self
            .apply(&[(pos, None)], WorldLimits::default(), &budget)
            .ok()?;
        Some(old)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cow_shares_untouched_chunks_and_tracks_pinned_versions() {
        let budget = OverlayBudget::new(64 * 1024);
        let limits = WorldLimits::default();
        let a = InstanceOverlay::new()
            .apply(
                &[
                    ([0, 0, 0], Some(Material::Air)),
                    ([-17, 0, -1], Some(Material::Air)),
                ],
                limits,
                &budget,
            )
            .unwrap();
        let b = a.clone();
        assert!(a.same_snapshot(&b));
        let used = budget.snapshot().charged_bytes;
        let c = b.apply(&[([0, 0, 0], None)], limits, &budget).unwrap();
        assert!(a.shares_chunk(&c, ChunkPos { x: -2, z: -1 }));
        assert_eq!(a.override_at([0, 0, 0]), Some(Material::Air));
        assert_eq!(c.override_at([0, 0, 0]), None);
        assert!(budget.snapshot().charged_bytes > used);
        drop(a);
        drop(b);
        assert_eq!(budget.snapshot().charged_bytes, c.logical_bytes());
        drop(c);
        assert_eq!(budget.snapshot().charged_bytes, 0);
    }
    #[test]
    fn failed_budget_transaction_frees_all_new_nodes() {
        let budget = OverlayBudget::new(512);
        let limits = WorldLimits::default();
        let a = InstanceOverlay::new()
            .apply(&[([0, 0, 0], Some(Material::Air))], limits, &budget)
            .unwrap();
        let before = budget.snapshot().charged_bytes;
        let huge: Vec<_> = (0..200).map(|x| ([x, 0, 0], Some(Material::Air))).collect();
        assert!(matches!(
            a.apply(&huge, limits, &budget),
            Err(WorldError::GlobalOverlayBudgetExceeded)
        ));
        assert_eq!(budget.snapshot().charged_bytes, before);
        assert_eq!(a.edit_count(), 1);
        drop(a);
        assert_eq!(budget.snapshot().charged_bytes, 0);
    }
    #[test]
    fn duplicate_order_revert_and_chunk_boundaries_are_exact() {
        let budget = OverlayBudget::new(64 * 1024);
        let limits = WorldLimits::default();
        let a = InstanceOverlay::new()
            .apply(
                &[
                    ([-1, -64, -17], Some(Material::Air)),
                    ([1, 62, 1], Some(Material::Stone)),
                    ([1, 62, 1], None),
                ],
                limits,
                &budget,
            )
            .unwrap();
        assert_eq!(
            a.edits().collect::<Vec<_>>(),
            vec![([-1, -64, -17], Material::Air)]
        );
        assert_eq!(a.chunk_edits(ChunkPos { x: -1, z: -2 }).count(), 1);
        let b = a.apply(&[([-1, -64, -17], None)], limits, &budget).unwrap();
        assert_eq!(b.logical_bytes(), 0);
    }
    #[test]
    fn block_light_charges_budget_and_releases_when_extinguished() {
        use crate::terrain::{ImportBounds, ImportedTerrain, TerrainChunk};
        let pos = ChunkPos::ORIGIN;
        let base = ImportedTerrain {
            bounds: ImportBounds {
                min: [0, 48, 0],
                max: [16, 96, 16],
            },
            chunks: [(
                pos,
                Arc::new(TerrainChunk {
                    pos,
                    sections: (0..24).map(|_| None).collect(),
                    light_sections: Default::default(),
                    bytes: 0,
                }),
            )]
            .into(),
            bytes: 0,
            input_bytes: 0,
            clipped_blocks: 0,
            source_files: Vec::new(),
            removed_palette_entries: Default::default(),
        };
        let budget = OverlayBudget::new(64 * 1024);
        let limits = WorldLimits::default();
        let f = [8, 64, 8];
        let a = InstanceOverlay::new()
            .apply(&[(f, Some(Material::Furnace))], limits, &budget)
            .unwrap();
        let unlit_patch = crate::lighting::recompute(&base, &a, &[f]).unwrap();
        let unlit = a
            .with_lighting(&base, unlit_patch, limits, &budget)
            .unwrap();
        let lit_block = crate::lighting::recompute_block_light(
            &base,
            &unlit,
            &unlit,
            &[f],
            &[(f, 13)],
            true,
            false,
        )
        .unwrap();
        let lit = unlit
            .with_lighting(
                &base,
                crate::lighting::LightPatch {
                    sky: Default::default(),
                    block: lit_block,
                },
                limits,
                &budget,
            )
            .unwrap();
        assert!(lit.block_light_sections().count() > 0);
        assert!(lit.logical_bytes() > unlit.logical_bytes());
        let clone = lit.clone();
        assert!(lit.same_snapshot(&clone));
        let off_patch =
            crate::lighting::recompute_block_light(&base, &lit, &lit, &[f], &[], true, false)
                .unwrap();
        let dark = lit
            .with_lighting(
                &base,
                crate::lighting::LightPatch {
                    sky: Default::default(),
                    block: off_patch,
                },
                limits,
                &budget,
            )
            .unwrap();
        assert_eq!(dark.block_light_sections().count(), 0);
        assert_eq!(dark.logical_bytes(), unlit.logical_bytes());
        drop(a);
        drop(unlit);
        drop(lit);
        drop(clone);
        drop(dark);
        assert_eq!(budget.snapshot().charged_bytes, 0);
    }

    #[test]
    fn cow_diff_matches_naive_scan_across_chunks_and_light_sections() {
        let (base, _) = crate::generator::generate_world(crate::BuiltinPreset::Flat, 0).unwrap();
        let budget = OverlayBudget::new(1024 * 1024);
        let limits = WorldLimits::default();

        let a = InstanceOverlay::new()
            .apply(
                &[
                    ([1, 64, 1], Some(Material::Stone)),
                    ([17, 64, 1], Some(Material::Torch)),
                    ([-5, 64, -5], Some(Material::OakPlanks)),
                ],
                limits,
                &budget,
            )
            .unwrap();
        let patch_a = crate::lighting::recompute_with_emitters(
            &base,
            &InstanceOverlay::new(),
            &a,
            &[[1, 64, 1], [17, 64, 1], [-5, 64, -5]],
            &[],
        )
        .unwrap();
        let a = a.with_lighting(&base, patch_a, limits, &budget).unwrap();

        let b = a
            .apply(
                &[
                    ([1, 64, 1], None),
                    ([2, 64, 1], Some(Material::Cobblestone)),
                    ([33, 64, 1], Some(Material::Glass)),
                ],
                limits,
                &budget,
            )
            .unwrap();
        let patch_b = crate::lighting::recompute_with_emitters(
            &base,
            &a,
            &b,
            &[[1, 64, 1], [2, 64, 1], [33, 64, 1]],
            &[],
        )
        .unwrap();
        let b = b.with_lighting(&base, patch_b, limits, &budget).unwrap();

        let in_view = |c: ChunkPos| c.x >= 0 && c.x <= 2 && c.z == 0;
        let mut got_blocks = std::collections::BTreeMap::new();
        a.diff_blocks_in_chunks(&b, in_view, |pos, mat| {
            got_blocks.insert(pos, mat);
        });
        let expected_blocks: std::collections::BTreeMap<[i32; 3], Option<Material>> = [
            ([1, 64, 1], None),
            ([2, 64, 1], Some(Material::Cobblestone)),
            ([33, 64, 1], Some(Material::Glass)),
        ]
        .into_iter()
        .collect();
        assert_eq!(got_blocks, expected_blocks);

        for block_layer in [false, true] {
            let mut got_light = std::collections::BTreeMap::new();
            a.diff_light_sections(&b, block_layer, in_view, |chunk, sy, data| {
                got_light.insert((chunk, sy), data.map(|d| d.to_vec()));
            });
            let mut expected_light = std::collections::BTreeMap::new();
            for cx in 0..=2 {
                let c = ChunkPos { x: cx, z: 0 };
                for sy in -4..20 {
                    let old_s = if block_layer {
                        a.block_section((c, sy))
                    } else {
                        a.sky_section((c, sy))
                    };
                    let new_s = if block_layer {
                        b.block_section((c, sy))
                    } else {
                        b.sky_section((c, sy))
                    };
                    if old_s != new_s {
                        expected_light.insert((c, sy), new_s.map(|d| d.to_vec()));
                    }
                }
            }
            assert_eq!(got_light, expected_light, "block_layer={block_layer}");
        }
    }
}
