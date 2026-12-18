//! Bounded static skylight and furnace block light for supported terrain. Event-driven, never ticking.
use crate::{ChunkPos, HEIGHT, InstanceOverlay, MIN_Y, Material, terrain::ImportedTerrain};
use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    io,
    sync::{Arc, OnceLock},
};
pub type LightKey = (ChunkPos, i32);
pub type LightSections = BTreeMap<LightKey, Arc<[u8]>>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LightPatch {
    pub sky: LightSections,
    pub block: LightSections,
}
fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
#[inline]
fn opacity(m: Material) -> u8 {
    m.opacity()
}
pub fn uniform(value: u8) -> Arc<[u8]> {
    static ZERO: OnceLock<Arc<[u8]>> = OnceLock::new();
    static FULL: OnceLock<Arc<[u8]>> = OnceLock::new();
    if value == 0 {
        ZERO.get_or_init(|| Arc::from([0; 2048])).clone()
    } else {
        FULL.get_or_init(|| Arc::from([255; 2048])).clone()
    }
}
pub fn base_sky(base: &ImportedTerrain, p: [i32; 3]) -> u8 {
    if p[1] >= MIN_Y + HEIGHT {
        return 15;
    }
    if p[1] < MIN_Y {
        return 0;
    }
    let c = ChunkPos {
        x: p[0].div_euclid(16),
        z: p[2].div_euclid(16),
    };
    let Some(chunk) = base.chunks.get(&c) else {
        return 15;
    };
    let Some((Some(data), _)) = chunk.light_sections.get(&p[1].div_euclid(16)) else {
        return 0;
    };
    let i = (p[1].rem_euclid(16) * 256 + p[2].rem_euclid(16) * 16 + p[0].rem_euclid(16)) as usize;
    (data[i / 2] >> ((i % 2) * 4)) & 15
}
pub fn sky(base: &ImportedTerrain, overlay: &InstanceOverlay, p: [i32; 3]) -> u8 {
    if let Some(data) = overlay.sky_section((
        ChunkPos {
            x: p[0].div_euclid(16),
            z: p[2].div_euclid(16),
        },
        p[1].div_euclid(16),
    )) {
        let i =
            (p[1].rem_euclid(16) * 256 + p[2].rem_euclid(16) * 16 + p[0].rem_euclid(16)) as usize;
        (data[i / 2] >> ((i % 2) * 4)) & 15
    } else {
        base_sky(base, p)
    }
}
pub fn base_block_light(base: &ImportedTerrain, p: [i32; 3]) -> u8 {
    if !(MIN_Y..MIN_Y + HEIGHT).contains(&p[1]) {
        return 0;
    }
    let c = ChunkPos {
        x: p[0].div_euclid(16),
        z: p[2].div_euclid(16),
    };
    let Some(chunk) = base.chunks.get(&c) else {
        return 0;
    };
    let Some((_, Some(data))) = chunk.light_sections.get(&p[1].div_euclid(16)) else {
        return 0;
    };
    let i = (p[1].rem_euclid(16) * 256 + p[2].rem_euclid(16) * 16 + p[0].rem_euclid(16)) as usize;
    (data[i / 2] >> ((i % 2) * 4)) & 15
}
pub fn block_light(base: &ImportedTerrain, overlay: &InstanceOverlay, p: [i32; 3]) -> u8 {
    if !(MIN_Y..MIN_Y + HEIGHT).contains(&p[1]) {
        return 0;
    }
    if let Some(data) = overlay.block_section((
        ChunkPos {
            x: p[0].div_euclid(16),
            z: p[2].div_euclid(16),
        },
        p[1].div_euclid(16),
    )) {
        let i =
            (p[1].rem_euclid(16) * 256 + p[2].rem_euclid(16) * 16 + p[0].rem_euclid(16)) as usize;
        (data[i / 2] >> ((i % 2) * 4)) & 15
    } else {
        base_block_light(base, p)
    }
}
pub fn recompute(
    base: &ImportedTerrain,
    overlay: &InstanceOverlay,
    edits: &[[i32; 3]],
) -> io::Result<LightPatch> {
    if edits.is_empty() {
        return Ok(LightPatch::default());
    }
    let r = [
        edits.iter().map(|p| p[0].div_euclid(16) - 1).min().unwrap(),
        edits.iter().map(|p| p[2].div_euclid(16) - 1).min().unwrap(),
        edits.iter().map(|p| p[0].div_euclid(16) + 1).max().unwrap(),
        edits.iter().map(|p| p[2].div_euclid(16) + 1).max().unwrap(),
    ];
    Ok(LightPatch {
        sky: calculate(base, overlay, r, false, false)?,
        block: recompute_block_light(base, overlay, overlay, edits, &[], true, false)?,
    })
}
/// Quick check whether an edit batch can affect any sky or block light.
pub fn needs_recompute(
    base: &ImportedTerrain,
    previous: &InstanceOverlay,
    prepared: &InstanceOverlay,
    edits: &[[i32; 3]],
    emitters: &[([i32; 3], u8)],
) -> bool {
    edits.iter().any(|&p| {
        let old_m = previous.override_at(p).unwrap_or_else(|| base.material(p));
        let new_m = prepared.override_at(p).unwrap_or_else(|| base.material(p));
        opacity(old_m) != opacity(new_m)
            || old_m.emission() != new_m.emission()
            || emitters.iter().any(|&(e, lvl)| lvl > 0 && e == p)
            || (opacity(old_m) >= 15 && block_light(base, previous, p) > 0)
    })
}

pub fn recompute_with_emitters(
    base: &ImportedTerrain,
    previous: &InstanceOverlay,
    prepared: &InstanceOverlay,
    edits: &[[i32; 3]],
    emitters: &[([i32; 3], u8)],
) -> io::Result<LightPatch> {
    let sky = recompute_sky_incremental(base, previous, prepared, edits)?;
    let block = recompute_block_light(base, previous, prepared, edits, emitters, false, false)?;
    Ok(LightPatch { sky, block })
}

#[inline]
fn light_key(p: [i32; 3]) -> LightKey {
    (
        ChunkPos {
            x: p[0].div_euclid(16),
            z: p[2].div_euclid(16),
        },
        p[1].div_euclid(16),
    )
}

#[inline]
fn nibble_index(p: [i32; 3]) -> usize {
    (p[1].rem_euclid(16) * 256 + p[2].rem_euclid(16) * 16 + p[0].rem_euclid(16)) as usize
}

#[inline]
fn get_nibble(data: &[u8], idx: usize) -> u8 {
    (data[idx / 2] >> ((idx % 2) * 4)) & 15
}

#[inline]
fn set_nibble(data: &mut [u8; 2048], idx: usize, val: u8) {
    let byte = &mut data[idx / 2];
    let shift = (idx % 2) * 4;
    *byte = (*byte & !(0x0F << shift)) | ((val & 0x0F) << shift);
}

struct LightGrid<'a> {
    base: &'a ImportedTerrain,
    previous: &'a InstanceOverlay,
    prepared: &'a InstanceOverlay,
    chunks: HashMap<ChunkPos, Option<&'a crate::terrain::TerrainChunk>>,
    dirty: HashMap<LightKey, [u8; 2048]>,
}

impl<'a> LightGrid<'a> {
    fn new(
        base: &'a ImportedTerrain,
        previous: &'a InstanceOverlay,
        prepared: &'a InstanceOverlay,
    ) -> Self {
        Self {
            base,
            previous,
            prepared,
            chunks: HashMap::new(),
            dirty: HashMap::new(),
        }
    }

    fn base_chunk(&mut self, cp: ChunkPos) -> Option<&'a crate::terrain::TerrainChunk> {
        *self
            .chunks
            .entry(cp)
            .or_insert_with(|| self.base.chunks.get(&cp).map(Arc::as_ref))
    }

    fn material_in(&mut self, overlay: &InstanceOverlay, p: [i32; 3]) -> Material {
        if let Some(m) = overlay.override_at(p) {
            return m;
        }
        if !self.base.bounds.contains(p) {
            return Material::Air;
        }
        let cp = ChunkPos {
            x: p[0].div_euclid(16),
            z: p[2].div_euclid(16),
        };
        self.base_chunk(cp).map_or(Material::Air, |c| c.material(p))
    }

    fn get_op(&mut self, p: [i32; 3]) -> u8 {
        opacity(self.material_in(self.prepared, p))
    }

    fn get_sky(&mut self, p: [i32; 3]) -> u8 {
        if p[1] >= MIN_Y + HEIGHT {
            return 15;
        }
        if p[1] < MIN_Y {
            return 0;
        }
        let key = light_key(p);
        let idx = nibble_index(p);
        if let Some(data) = self.dirty.get(&key) {
            return get_nibble(data, idx);
        }
        if let Some(data) = self.previous.sky_section(key) {
            return get_nibble(data, idx);
        }
        let Some(chunk) = self.base_chunk(key.0) else {
            return 15;
        };
        let Some((Some(data), _)) = chunk.light_sections.get(&key.1) else {
            return 0;
        };
        get_nibble(data, idx)
    }

    fn set_sky(&mut self, p: [i32; 3], val: u8) {
        let key = light_key(p);
        let idx = nibble_index(p);
        if !self.dirty.contains_key(&key) {
            let mut buf = [0u8; 2048];
            if let Some(prev) = self.previous.sky_section(key) {
                buf.copy_from_slice(prev);
            } else if let Some(chunk) = self.base_chunk(key.0) {
                if let Some((Some(d), _)) = chunk.light_sections.get(&key.1) {
                    buf.copy_from_slice(d);
                }
            } else {
                buf.fill(255);
            }
            self.dirty.insert(key, buf);
        }
        set_nibble(self.dirty.get_mut(&key).unwrap(), idx, val);
    }

    fn get_block(&mut self, p: [i32; 3]) -> u8 {
        if !(MIN_Y..MIN_Y + HEIGHT).contains(&p[1]) {
            return 0;
        }
        let key = light_key(p);
        let idx = nibble_index(p);
        if let Some(data) = self.dirty.get(&key) {
            return get_nibble(data, idx);
        }
        if let Some(data) = self.previous.block_section(key) {
            return get_nibble(data, idx);
        }
        let Some(chunk) = self.base_chunk(key.0) else {
            return 0;
        };
        let Some((_, Some(data))) = chunk.light_sections.get(&key.1) else {
            return 0;
        };
        get_nibble(data, idx)
    }

    fn set_block(&mut self, p: [i32; 3], val: u8) {
        let key = light_key(p);
        let idx = nibble_index(p);
        if !self.dirty.contains_key(&key) {
            let mut buf = [0u8; 2048];
            if let Some(prev) = self.previous.block_section(key) {
                buf.copy_from_slice(prev);
            } else if let Some(chunk) = self.base_chunk(key.0)
                && let Some((_, Some(d))) = chunk.light_sections.get(&key.1)
            {
                buf.copy_from_slice(d);
            }
            self.dirty.insert(key, buf);
        }
        set_nibble(self.dirty.get_mut(&key).unwrap(), idx, val);
    }
}

const NEIGHBORS_6: [[i32; 3]; 6] = [
    [-1, 0, 0],
    [1, 0, 0],
    [0, -1, 0],
    [0, 1, 0],
    [0, 0, -1],
    [0, 0, 1],
];

const INCREMENTAL_WORK_LIMIT: usize = 200_000;

fn has_complete_base_sky(base: &ImportedTerrain, r: [i32; 4]) -> bool {
    for cz in r[1]..=r[3] {
        for cx in r[0]..=r[2] {
            if let Some(chunk) = base.chunks.get(&ChunkPos { x: cx, z: cz })
                && (chunk.light_sections.len() != 24
                    || chunk.light_sections.values().any(|v| v.0.is_none()))
            {
                return false;
            }
        }
    }
    true
}

fn recompute_sky_incremental(
    base: &ImportedTerrain,
    previous: &InstanceOverlay,
    prepared: &InstanceOverlay,
    edits: &[[i32; 3]],
) -> io::Result<LightSections> {
    if edits.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut grid = LightGrid::new(base, previous, prepared);
    let mut unique_edits: Vec<[i32; 3]> = edits.to_vec();
    unique_edits.sort_unstable();
    unique_edits.dedup();

    let mut opacity_changes: Vec<([i32; 3], u8, u8)> = Vec::new();
    for &p in &unique_edits {
        if !(MIN_Y..MIN_Y + HEIGHT).contains(&p[1]) {
            continue;
        }
        let old_op = opacity(grid.material_in(previous, p));
        let new_op = opacity(grid.material_in(prepared, p));
        if old_op != new_op {
            opacity_changes.push((p, old_op, new_op));
        }
    }
    if opacity_changes.is_empty() {
        return Ok(BTreeMap::new());
    }

    let r = [
        edits.iter().map(|p| p[0].div_euclid(16) - 1).min().unwrap(),
        edits.iter().map(|p| p[2].div_euclid(16) - 1).min().unwrap(),
        edits.iter().map(|p| p[0].div_euclid(16) + 1).max().unwrap(),
        edits.iter().map(|p| p[2].div_euclid(16) + 1).max().unwrap(),
    ];
    let chunk_area = (r[2] - r[0] + 1) * (r[3] - r[1] + 1);
    if !has_complete_base_sky(base, r) || opacity_changes.len() > 64 || chunk_area > 25 {
        return calculate(base, prepared, r, false, false);
    }

    let bx0 = r[0] * 16;
    let bx1 = (r[2] + 1) * 16 - 1;
    let bz0 = r[1] * 16;
    let bz1 = (r[3] + 1) * 16 - 1;

    let mut dark_queue: VecDeque<([i32; 3], u8)> = VecDeque::new();
    let mut bright_queue: VecDeque<[i32; 3]> = VecDeque::new();
    let mut direct_seeds: Vec<([i32; 3], u8)> = Vec::new();
    let mut work = 0usize;

    // Phase 1: remove sky light that could have depended on opacity increases.
    for &(p, old_op, new_op) in &opacity_changes {
        if new_op > old_op {
            let old_val = grid.get_sky(p);
            if old_val > 0 {
                grid.set_sky(p, 0);
                dark_queue.push_back((p, old_val));
            }
        }
    }
    while let Some((u, old_u)) = dark_queue.pop_front() {
        work += 1;
        if work > INCREMENTAL_WORK_LIMIT {
            return calculate(base, prepared, r, false, false);
        }
        let op_u = grid.get_op(u);
        if u[1] == MIN_Y + HEIGHT - 1 && op_u < 15 {
            direct_seeds.push((u, 15u8.saturating_sub(op_u)));
        }
        for [dx, dy, dz] in NEIGHBORS_6 {
            let v = [u[0] + dx, u[1] + dy, u[2] + dz];
            if !(MIN_Y..MIN_Y + HEIGHT).contains(&v[1]) {
                continue;
            }
            if v[0] < bx0 || v[0] > bx1 || v[2] < bz0 || v[2] > bz1 {
                if op_u < 15 {
                    let outside = sky(base, prepared, v);
                    let next = outside.saturating_sub(op_u.max(1));
                    if next > 0 {
                        direct_seeds.push((u, next));
                    }
                }
                continue;
            }
            let cur_v = grid.get_sky(v);
            if cur_v == 0 {
                continue;
            }
            let op_v = grid.get_op(v);
            let depends = (dy == -1 && old_u == 15 && op_v == 0 && cur_v == 15) || (cur_v < old_u);
            if depends {
                grid.set_sky(v, 0);
                dark_queue.push_back((v, cur_v));
            } else if op_u < 15 && cur_v >= 2 {
                bright_queue.push_back(v);
            }
        }
    }

    // Phase 2: re-seed boundary/top survivors and opacity decreases.
    for (u, val) in direct_seeds {
        if val > grid.get_sky(u) {
            grid.set_sky(u, val);
            bright_queue.push_back(u);
        }
    }
    for &(p, old_op, new_op) in &opacity_changes {
        if new_op < old_op {
            let mut best = if p[1] == MIN_Y + HEIGHT - 1 {
                15u8.saturating_sub(new_op)
            } else {
                0
            };
            for [dx, dy, dz] in NEIGHBORS_6 {
                let nb = [p[0] + dx, p[1] + dy, p[2] + dz];
                if nb[1] < MIN_Y || nb[1] >= MIN_Y + HEIGHT {
                    continue;
                }
                let nb_val = if nb[0] < bx0 || nb[0] > bx1 || nb[2] < bz0 || nb[2] > bz1 {
                    sky(base, prepared, nb)
                } else {
                    grid.get_sky(nb)
                };
                let loss = if dy == 1 && nb_val == 15 && new_op == 0 {
                    0
                } else {
                    new_op.max(1)
                };
                best = best.max(nb_val.saturating_sub(loss));
            }
            if best > grid.get_sky(p) {
                grid.set_sky(p, best);
                bright_queue.push_back(p);
            }
        }
    }

    // Phase 3: propagate surviving/newly opened sky light.
    while let Some(u) = bright_queue.pop_front() {
        work += 1;
        if work > INCREMENTAL_WORK_LIMIT {
            return calculate(base, prepared, r, false, false);
        }
        let val = grid.get_sky(u);
        if val < 2 {
            continue;
        }
        for [dx, dy, dz] in NEIGHBORS_6 {
            let v = [u[0] + dx, u[1] + dy, u[2] + dz];
            if !(MIN_Y..MIN_Y + HEIGHT).contains(&v[1])
                || v[0] < bx0
                || v[0] > bx1
                || v[2] < bz0
                || v[2] > bz1
            {
                continue;
            }
            let op_v = grid.get_op(v);
            if op_v >= 15 {
                continue;
            }
            let loss = if dy == -1 && val == 15 && op_v == 0 {
                0
            } else {
                op_v.max(1)
            };
            let next = val.saturating_sub(loss);
            if next > grid.get_sky(v) {
                grid.set_sky(v, next);
                bright_queue.push_back(v);
            }
        }
    }

    // Phase 4: emit only sections that differ from previous/base.
    let mut patch = BTreeMap::new();
    for (key, data) in grid.dirty {
        let prev = previous.sky_section(key).or_else(|| {
            base.chunks
                .get(&key.0)
                .and_then(|c| c.light_sections.get(&key.1))
                .and_then(|v| v.0.as_deref())
        });
        let unchanged = match prev {
            Some(p) => p == &data[..],
            None => data.iter().all(|&b| b == 255),
        };
        if !unchanged {
            let bytes = if data.iter().all(|&b| b == 0) {
                uniform(0)
            } else if data.iter().all(|&b| b == 255) {
                uniform(255)
            } else {
                Arc::from(data)
            };
            patch.insert(key, bytes);
        }
    }
    Ok(patch)
}

#[derive(Clone, Copy)]
struct SectionBox {
    cx0: i32,
    cx1: i32,
    sy0: i32,
    sy1: i32,
    cz0: i32,
    cz1: i32,
}

impl SectionBox {
    fn touches_or_overlaps(self, other: Self) -> bool {
        self.cx0 <= other.cx1 + 1
            && other.cx0 <= self.cx1 + 1
            && self.sy0 <= other.sy1 + 1
            && other.sy0 <= self.sy1 + 1
            && self.cz0 <= other.cz1 + 1
            && other.cz0 <= self.cz1 + 1
    }

    fn union(self, other: Self) -> Self {
        Self {
            cx0: self.cx0.min(other.cx0),
            cx1: self.cx1.max(other.cx1),
            sy0: self.sy0.min(other.sy0),
            sy1: self.sy1.max(other.sy1),
            cz0: self.cz0.min(other.cz0),
            cz1: self.cz1.max(other.cz1),
        }
    }
}

fn near_existing_block_light(
    base: &ImportedTerrain,
    previous: &InstanceOverlay,
    p: [i32; 3],
) -> bool {
    if block_light(base, previous, p) > 0 {
        return true;
    }
    [
        [-1, 0, 0],
        [1, 0, 0],
        [0, -1, 0],
        [0, 1, 0],
        [0, 0, -1],
        [0, 0, 1],
    ]
    .into_iter()
    .any(|d| block_light(base, previous, [p[0] + d[0], p[1] + d[1], p[2] + d[2]]) > 0)
}

pub fn recompute_block_light(
    base: &ImportedTerrain,
    previous: &InstanceOverlay,
    prepared: &InstanceOverlay,
    changed: &[[i32; 3]],
    emitters: &[([i32; 3], u8)],
    force_dirty: bool,
    full_crop: bool,
) -> io::Result<LightSections> {
    let dirty: Vec<[i32; 3]> = if force_dirty {
        changed.to_vec()
    } else {
        changed
            .iter()
            .copied()
            .filter(|&p| {
                let old_m = previous.override_at(p).unwrap_or_else(|| base.material(p));
                let new_m = prepared.override_at(p).unwrap_or_else(|| base.material(p));
                let op_changed = opacity(old_m) != opacity(new_m);
                let em_changed = old_m.emission() != new_m.emission();
                let is_emitter = emitters.iter().any(|&(e, lvl)| lvl > 0 && e == p);
                let was_dynamic_opaque_emitter =
                    opacity(old_m) >= 15 && block_light(base, previous, p) > 0;
                if !op_changed && !em_changed && !is_emitter && !was_dynamic_opaque_emitter {
                    return false;
                }
                emitters.iter().any(|&(e, lvl)| {
                    lvl > 0
                        && (p[0].abs_diff(e[0]) + p[1].abs_diff(e[1]) + p[2].abs_diff(e[2]))
                            <= u32::from(lvl)
                }) || old_m.emission() > 0
                    || new_m.emission() > 0
                    || near_existing_block_light(base, previous, p)
            })
            .collect()
    };
    if dirty.is_empty() {
        return Ok(BTreeMap::new());
    }
    if !full_crop && dirty.len() <= 64 {
        return recompute_block_incremental(
            base,
            previous,
            prepared,
            &dirty,
            emitters,
            force_dirty,
        );
    }
    recompute_block_light_dense(base, previous, prepared, &dirty, emitters, full_crop)
}

fn effective_block_emission(
    grid: &mut LightGrid<'_>,
    p: [i32; 3],
    emitters: &[([i32; 3], u8)],
) -> u8 {
    let m = grid.material_in(grid.prepared, p);
    let op = opacity(m);
    let mut level = if op >= 15 { 0 } else { m.emission() };
    for &(ep, elvl) in emitters {
        if elvl > 0 && ep == p {
            level = level.max(elvl);
        }
    }
    level
}

fn recompute_block_incremental(
    base: &ImportedTerrain,
    previous: &InstanceOverlay,
    prepared: &InstanceOverlay,
    dirty: &[[i32; 3]],
    emitters: &[([i32; 3], u8)],
    force_dirty: bool,
) -> io::Result<LightSections> {
    let mut grid = LightGrid::new(base, previous, prepared);
    let mut unique: Vec<[i32; 3]> = dirty.to_vec();
    unique.sort_unstable();
    unique.dedup();

    let mut dark_queue: VecDeque<([i32; 3], u8)> = VecDeque::new();
    let mut bright_queue: VecDeque<[i32; 3]> = VecDeque::new();
    let mut emitter_reseed: Vec<[i32; 3]> = Vec::new();
    let mut work = 0usize;

    // Phase 1: clear block light that could have depended on blocked paths or removed emitters.
    for &p in &unique {
        if !(MIN_Y..MIN_Y + HEIGHT).contains(&p[1]) {
            continue;
        }
        let old_op = opacity(grid.material_in(previous, p));
        let new_op = opacity(grid.material_in(prepared, p));
        let old_val = grid.get_block(p);
        let new_em = effective_block_emission(&mut grid, p, emitters);
        if old_val > 0 && (new_op > old_op || new_em < old_val || force_dirty) {
            grid.set_block(p, 0);
            dark_queue.push_back((p, old_val));
            if new_em > 0 {
                emitter_reseed.push(p);
            }
        }
    }
    while let Some((u, old_u)) = dark_queue.pop_front() {
        work += 1;
        if work > INCREMENTAL_WORK_LIMIT {
            return recompute_block_light_dense(base, previous, prepared, dirty, emitters, false);
        }
        for [dx, dy, dz] in NEIGHBORS_6 {
            let v = [u[0] + dx, u[1] + dy, u[2] + dz];
            if !(MIN_Y..MIN_Y + HEIGHT).contains(&v[1]) {
                continue;
            }
            let cur_v = grid.get_block(v);
            if cur_v == 0 {
                continue;
            }
            if cur_v < old_u {
                grid.set_block(v, 0);
                dark_queue.push_back((v, cur_v));
                if effective_block_emission(&mut grid, v, emitters) > 0 {
                    emitter_reseed.push(v);
                }
            } else if cur_v >= 2 {
                bright_queue.push_back(v);
            }
        }
    }

    // Phase 2: seed surviving/new emitters and newly opened transparent blocks.
    for u in emitter_reseed {
        let em = effective_block_emission(&mut grid, u, emitters);
        if em > grid.get_block(u) {
            grid.set_block(u, em);
            bright_queue.push_back(u);
        }
    }
    for &p in &unique {
        if !(MIN_Y..MIN_Y + HEIGHT).contains(&p[1]) {
            continue;
        }
        let em = effective_block_emission(&mut grid, p, emitters);
        if em > grid.get_block(p) {
            grid.set_block(p, em);
            bright_queue.push_back(p);
        }
        let old_op = opacity(grid.material_in(previous, p));
        let new_op = opacity(grid.material_in(prepared, p));
        if (new_op < old_op || force_dirty) && new_op < 15 {
            let mut best = 0u8;
            for [dx, dy, dz] in NEIGHBORS_6 {
                let nb = [p[0] + dx, p[1] + dy, p[2] + dz];
                if !(MIN_Y..MIN_Y + HEIGHT).contains(&nb[1]) {
                    continue;
                }
                let nb_val = grid.get_block(nb);
                best = best.max(nb_val.saturating_sub(new_op.max(1)));
            }
            if best > grid.get_block(p) {
                grid.set_block(p, best);
                bright_queue.push_back(p);
            }
        }
    }

    // Phase 3: propagate block light forward.
    while let Some(u) = bright_queue.pop_front() {
        work += 1;
        if work > INCREMENTAL_WORK_LIMIT {
            return recompute_block_light_dense(base, previous, prepared, dirty, emitters, false);
        }
        let val = grid.get_block(u);
        if val < 2 {
            continue;
        }
        for [dx, dy, dz] in NEIGHBORS_6 {
            let v = [u[0] + dx, u[1] + dy, u[2] + dz];
            if !(MIN_Y..MIN_Y + HEIGHT).contains(&v[1]) {
                continue;
            }
            let op_v = grid.get_op(v);
            if op_v >= 15 {
                continue;
            }
            let next = val.saturating_sub(op_v.max(1));
            if next > grid.get_block(v) {
                grid.set_block(v, next);
                bright_queue.push_back(v);
            }
        }
    }

    // Phase 4: emit only sections that differ from previous/base.
    let mut patch = BTreeMap::new();
    for (key, data) in grid.dirty {
        let prev = previous.block_section(key).or_else(|| {
            base.chunks
                .get(&key.0)
                .and_then(|c| c.light_sections.get(&key.1))
                .and_then(|v| v.1.as_deref())
        });
        let unchanged = match prev {
            Some(p) => p == &data[..],
            None => data.iter().all(|&b| b == 0),
        };
        if !unchanged {
            let bytes = if data.iter().all(|&b| b == 0) {
                uniform(0)
            } else {
                Arc::from(data)
            };
            patch.insert(key, bytes);
        }
    }
    Ok(patch)
}

fn recompute_block_light_dense(
    base: &ImportedTerrain,
    previous: &InstanceOverlay,
    prepared: &InstanceOverlay,
    dirty: &[[i32; 3]],
    emitters: &[([i32; 3], u8)],
    full_crop: bool,
) -> io::Result<LightSections> {
    let mut boxes: Vec<SectionBox> = dirty
        .iter()
        .copied()
        .map(|d| SectionBox {
            cx0: (d[0] - 14).div_euclid(16),
            cx1: (d[0] + 14).div_euclid(16),
            sy0: (d[1] - 14).div_euclid(16).clamp(-4, 19),
            sy1: (d[1] + 14).div_euclid(16).clamp(-4, 19),
            cz0: (d[2] - 14).div_euclid(16),
            cz1: (d[2] + 14).div_euclid(16),
        })
        .collect();
    let mut merged = true;
    while merged {
        merged = false;
        'outer: for i in 0..boxes.len() {
            for j in (i + 1)..boxes.len() {
                if boxes[i].touches_or_overlaps(boxes[j]) {
                    let combined = boxes[i].union(boxes[j]);
                    boxes[i] = combined;
                    boxes.swap_remove(j);
                    merged = true;
                    break 'outer;
                }
            }
        }
    }
    let mut patch = BTreeMap::new();
    for region in boxes {
        let wx0 = region.cx0 * 16 - 14;
        let wx1 = (region.cx1 + 1) * 16 - 1 + 14;
        let wz0 = region.cz0 * 16 - 14;
        let wz1 = (region.cz1 + 1) * 16 - 1 + 14;
        let wy0 = (MIN_Y + (region.sy0 + 4) * 16 - 14).max(MIN_Y);
        let wy1 = (MIN_Y + (region.sy1 + 5) * 16 - 1 + 14).min(MIN_Y + HEIGHT - 1);
        let nx = (wx1 - wx0 + 1) as usize;
        let nz = (wz1 - wz0 + 1) as usize;
        let ny = (wy1 - wy0 + 1) as usize;
        let n = nx
            .checked_mul(nz)
            .and_then(|v| v.checked_mul(ny))
            .ok_or_else(|| invalid("block light extent overflow"))?;
        if n > if full_crop {
            256 * 256 * 384
        } else {
            2 * 1024 * 1024
        } {
            return Err(invalid("block lighting work extent budget"));
        }
        let index = |x: usize, y: usize, z: usize| (y * nz + z) * nx + x;
        let mut blocks = vec![0u8; n];
        let mut values = vec![0u8; n];
        for y in 0..ny {
            let py = wy0 + y as i32;
            let border_y = y == 0 || y + 1 == ny;
            for z in 0..nz {
                let pz = wz0 + z as i32;
                let border_yz = border_y || z == 0 || z + 1 == nz;
                for x in 0..nx {
                    let p = [wx0 + x as i32, py, pz];
                    let block = prepared.override_at(p).unwrap_or_else(|| base.material(p));
                    let at = index(x, y, z);
                    let op = opacity(block);
                    blocks[at] = op;
                    let emission = block.emission();
                    values[at] = if op >= 15 {
                        0
                    } else if emission > 0 {
                        emission
                    } else if border_yz || x == 0 || x + 1 == nx {
                        base_block_light(base, p)
                    } else {
                        0
                    };
                }
            }
        }
        for &(pos, level) in emitters {
            if level > 0
                && (wx0..=wx1).contains(&pos[0])
                && (wy0..=wy1).contains(&pos[1])
                && (wz0..=wz1).contains(&pos[2])
            {
                let at = index(
                    (pos[0] - wx0) as usize,
                    (pos[1] - wy0) as usize,
                    (pos[2] - wz0) as usize,
                );
                values[at] = values[at].max(level);
            }
        }
        let neighbors = |at: usize| {
            let x = at % nx;
            let z = (at / nx) % nz;
            let y = at / (nx * nz);
            [
                (x > 0).then(|| at - 1),
                (x + 1 < nx).then(|| at + 1),
                (z > 0).then(|| at - nx),
                (z + 1 < nz).then(|| at + nx),
                (y > 0).then(|| at - nx * nz),
                (y + 1 < ny).then(|| at + nx * nz),
            ]
        };
        let mut queue: VecDeque<u32> = VecDeque::new();
        for (at, &value) in values.iter().enumerate() {
            if value >= 2 {
                queue.push_back(at as u32);
                if queue.len() > 1_048_576 {
                    return Err(invalid("block light frontier budget"));
                }
            }
        }
        let mut work = 0usize;
        while let Some(at) = queue.pop_front() {
            let at = at as usize;
            let value = values[at];
            if value < 2 {
                continue;
            }
            for other in neighbors(at).into_iter().flatten() {
                work += 1;
                if work > 200_000_000 {
                    return Err(invalid("block light relaxation budget"));
                }
                let next = value.saturating_sub(blocks[other].max(1));
                if next > values[other] {
                    values[other] = next;
                    queue.push_back(other as u32);
                    if queue.len() > 1_048_576 {
                        return Err(invalid("block light frontier budget"));
                    }
                }
            }
        }
        for cz in region.cz0..=region.cz1 {
            for cx in region.cx0..=region.cx1 {
                for sy in region.sy0..=region.sy1 {
                    let mut data = [0u8; 2048];
                    for y in 0..16 {
                        let py = MIN_Y + (sy + 4) * 16 + y as i32;
                        for z in 0..16 {
                            let pz = cz * 16 + z as i32;
                            for x in 0..16 {
                                let px = cx * 16 + x as i32;
                                let local = y * 256 + z * 16 + x;
                                let at = index(
                                    (px - wx0) as usize,
                                    (py - wy0) as usize,
                                    (pz - wz0) as usize,
                                );
                                data[local / 2] |= values[at] << ((local % 2) * 4);
                            }
                        }
                    }
                    let key = (ChunkPos { x: cx, z: cz }, sy);
                    let prev = previous.block_section(key).or_else(|| {
                        base.chunks
                            .get(&key.0)
                            .and_then(|c| c.light_sections.get(&sy))
                            .and_then(|v| v.1.as_deref())
                    });
                    let unchanged = match prev {
                        Some(p) => p == &data[..],
                        None => data.iter().all(|&b| b == 0),
                    };
                    if !unchanged {
                        let bytes = if data.iter().all(|&b| b == 0) {
                            uniform(0)
                        } else {
                            Arc::from(data)
                        };
                        patch.insert(key, bytes);
                    }
                }
            }
        }
    }
    Ok(patch)
}

fn crop(base: &ImportedTerrain) -> [i32; 4] {
    let b = base.bounds;
    [
        b.min[0].div_euclid(16),
        b.min[2].div_euclid(16),
        (b.max[0] - 1).div_euclid(16),
        (b.max[2] - 1).div_euclid(16),
    ]
}

/// At startup every edited column is known, so rebuild skylight over the whole
/// bounded crop with open sky beyond it. Keep only differences from the base.
pub(crate) fn relight_restored(
    base: &ImportedTerrain,
    overlay: &InstanceOverlay,
    emitters: &[([i32; 3], u8)],
) -> io::Result<LightPatch> {
    let sky = if overlay.edit_count() > 0 {
        calculate(base, overlay, crop(base), true, false)?
    } else {
        BTreeMap::new()
    };
    let mut dirty: Vec<[i32; 3]> = emitters.iter().map(|&(pos, _)| pos).collect();
    for (pos, material) in overlay.edits() {
        if material.emission() > 0
            || base.material(pos).emission() > 0
            || near_existing_block_light(base, overlay, pos)
        {
            dirty.push(pos);
        }
    }
    let block = if dirty.is_empty() {
        BTreeMap::new()
    } else {
        recompute_block_light(base, overlay, overlay, &dirty, emitters, true, true)?
    };
    Ok(LightPatch { sky, block })
}

pub fn relight_base(base: &mut ImportedTerrain) -> io::Result<()> {
    let patch = calculate(base, &InstanceOverlay::new(), crop(base), true, true)?;
    let mut base_emitters = Vec::new();
    for (&chunk_pos, chunk) in &base.chunks {
        for (sec_idx, section) in chunk.sections.iter().enumerate() {
            let Some(section) = section else { continue };
            if !section.blocks.palette_contains(|state| {
                Material::from_state(state).is_some_and(|m| m.emission() > 0)
            }) {
                continue;
            }
            let sy = MIN_Y + (sec_idx as i32) * 16;
            for local in 0..4096 {
                let state = section.blocks.value(local);
                if Material::from_state(state).is_some_and(|m| m.emission() > 0) {
                    let ly = (local / 256) as i32;
                    let lz = ((local / 16) % 16) as i32;
                    let lx = (local % 16) as i32;
                    base_emitters.push([chunk_pos.x * 16 + lx, sy + ly, chunk_pos.z * 16 + lz]);
                }
            }
        }
    }
    let block_patch = if base_emitters.is_empty() {
        BTreeMap::new()
    } else {
        recompute_block_light(
            base,
            &InstanceOverlay::new(),
            &InstanceOverlay::new(),
            &base_emitters,
            &[],
            true,
            true,
        )?
    };
    let mut added = 0usize;
    for ((pos, sy), data) in patch {
        if let Some(chunk) = base.chunks.get_mut(&pos) {
            let chunk = Arc::get_mut(chunk)
                .ok_or_else(|| invalid("base terrain must be unique during import"))?;
            let old = chunk
                .light_sections
                .get(&sy)
                .and_then(|p| p.0.as_ref())
                .map_or(0, |p| p.len());
            let old_block = chunk
                .light_sections
                .get(&sy)
                .and_then(|p| p.1.as_ref())
                .map_or(0, |p| p.len());
            let next_block = block_patch
                .get(&(pos, sy))
                .cloned()
                .or_else(|| chunk.light_sections.get(&sy).and_then(|p| p.1.clone()));
            let new_block = next_block.as_ref().map_or(0, |p| p.len());
            chunk.light_sections.insert(sy, (Some(data), next_block));
            added = added
                .saturating_add(2048usize.saturating_sub(old))
                .saturating_add(new_block.saturating_sub(old_block));
        }
    }
    base.bytes = base
        .bytes
        .checked_add(added)
        .ok_or_else(|| invalid("lighting byte overflow"))?;
    if base.bytes > crate::terrain::MAX_TEMPLATE_BYTES {
        return Err(invalid("retained lighting budget"));
    }
    Ok(())
}
/// Fill the dense light work region with one base and overlay lookup per
/// chunk. The base's clipped edges still behave as air, as in material().
fn sky_opacities(
    base: &ImportedTerrain,
    overlay: &InstanceOverlay,
    r: [i32; 4],
    nx: usize,
    nz: usize,
) -> Vec<u8> {
    let plane = nx * nz;
    let mut blocks = vec![0; plane * HEIGHT as usize];
    let min_y = base.bounds.min[1] - MIN_Y;
    let max_y = base.bounds.max[1] - MIN_Y;
    for cz in r[1]..=r[3] {
        let z0 = (cz - r[1]) as usize * 16;
        for cx in r[0]..=r[2] {
            let pos = ChunkPos { x: cx, z: cz };
            let x0 = (cx - r[0]) as usize * 16;
            if let Some(chunk) = base.chunks.get(&pos) {
                let bx = cx * 16;
                let bz = cz * 16;
                let x_start = (base.bounds.min[0] - bx).clamp(0, 16) as usize;
                let x_end = (base.bounds.max[0] - bx).clamp(0, 16) as usize;
                let z_start = (base.bounds.min[2] - bz).clamp(0, 16) as usize;
                let z_end = (base.bounds.max[2] - bz).clamp(0, 16) as usize;
                for (sy, section) in chunk.sections.iter().enumerate() {
                    let Some(section) = section else { continue };
                    let y0 = sy * 16;
                    let y_start = min_y.max(y0 as i32) as usize;
                    let y_end = max_y.min(y0 as i32 + 16) as usize;
                    let packed = &section.blocks;
                    let uniform = (packed.palette.len() == 1)
                        .then(|| opacity(Material::known(packed.palette[0])));
                    if uniform == Some(0) || x_start >= x_end {
                        continue;
                    }
                    for y in y_start..y_end {
                        for z in z_start..z_end {
                            let start = y * plane + (z0 + z) * nx + x0 + x_start;
                            let row = &mut blocks[start..start + x_end - x_start];
                            if let Some(opacity) = uniform {
                                row.fill(opacity);
                            } else {
                                let local = (y - y0) * 256 + z * 16 + x_start;
                                for (x, dst) in row.iter_mut().enumerate() {
                                    *dst = opacity(Material::known(packed.value(local + x)));
                                }
                            }
                        }
                    }
                }
            }
            for ([x, y, z], material) in overlay.chunk_edits(pos) {
                if !(MIN_Y..MIN_Y + HEIGHT).contains(&y) {
                    continue;
                }
                let at = (y - MIN_Y) as usize * plane
                    + (z0 + z.rem_euclid(16) as usize) * nx
                    + x0
                    + x.rem_euclid(16) as usize;
                blocks[at] = opacity(material);
            }
        }
    }
    blocks
}

fn calculate(
    base: &ImportedTerrain,
    overlay: &InstanceOverlay,
    r: [i32; 4],
    full_crop: bool,
    include_unchanged: bool,
) -> io::Result<LightSections> {
    let nx = ((r[2] - r[0] + 1) * 16) as usize;
    let nz = ((r[3] - r[1] + 1) * 16) as usize;
    let ny = HEIGHT as usize;
    let n = nx
        .checked_mul(nz)
        .and_then(|n| n.checked_mul(ny))
        .ok_or_else(|| invalid("light extent overflow"))?;
    if n > if full_crop {
        256 * 256 * 384
    } else {
        2 * 1024 * 1024
    } {
        return Err(invalid("lighting work extent budget"));
    }
    let x0 = r[0] * 16;
    let z0 = r[1] * 16;
    let index = |x: usize, y: usize, z: usize| (y * nz + z) * nx + x;
    let blocks = sky_opacities(base, overlay, r, nx, nz);
    let plane = nx * nz;
    // Above the highest opacity, every column is already at 15. Only the
    // bottommost such layer can improve a neighbor of lower light.
    let first_clear_layer = blocks
        .chunks_exact(plane)
        .rposition(|layer| layer.iter().any(|&opacity| opacity != 0))
        .map_or(0, |y| y + 1);
    let seed_layers = (first_clear_layer + 1).min(ny);
    let mut values = vec![15u8; n];
    for y in (0..first_clear_layer).rev() {
        let (below, above) = values.split_at_mut((y + 1) * plane);
        let row = &mut below[y * plane..];
        let opacities = &blocks[y * plane..(y + 1) * plane];
        if above.is_empty() {
            for (light, &opacity) in row.iter_mut().zip(opacities) {
                *light = 15u8.saturating_sub(opacity);
            }
        } else {
            for ((light, &opacity), &incoming) in row.iter_mut().zip(opacities).zip(above.iter()) {
                *light = if incoming == 15 && opacity == 0 {
                    15
                } else {
                    incoming.saturating_sub(opacity.max(1))
                };
            }
        }
    }
    let mut queue: VecDeque<u32> = VecDeque::new();
    let neighbors = |at: usize| {
        let x = at % nx;
        let z = (at / nx) % nz;
        let y = at / (nx * nz);
        [
            (x > 0).then(|| at - 1),
            (x + 1 < nx).then(|| at + 1),
            (z > 0).then(|| at - nx),
            (z + 1 < nz).then(|| at + nx),
            (y > 0).then(|| at - nx * nz),
            (y + 1 < ny).then(|| at + nx * nz),
        ]
    };
    // Fixed boundary data is outside the edited column's 15-block influence. Full map boundaries are open sky.
    for y in 0..first_clear_layer {
        for z in 0..nz {
            for x in 0..nx {
                if x != 0 && x + 1 != nx && z != 0 && z + 1 != nz {
                    continue;
                }
                let at = index(x, y, z);
                let p = [x0 + x as i32, MIN_Y + y as i32, z0 + z as i32];
                for (edge, offset) in [
                    (x == 0, [-1, 0, 0]),
                    (x + 1 == nx, [1, 0, 0]),
                    (z == 0, [0, 0, -1]),
                    (z + 1 == nz, [0, 0, 1]),
                ] {
                    if edge {
                        let outside = if full_crop {
                            15
                        } else {
                            sky(base, overlay, std::array::from_fn(|i| p[i] + offset[i]))
                        };
                        values[at] = values[at].max(outside.saturating_sub(blocks[at].max(1)));
                    }
                }
            }
        }
    }
    for at in 0..seed_layers * plane {
        let value = values[at];
        if value < 2 {
            continue;
        }
        for other in neighbors(at).into_iter().flatten() {
            let loss = if other + nx * nz == at && value == 15 && blocks[other] == 0 {
                0
            } else {
                blocks[other].max(1)
            };
            let next = value.saturating_sub(loss);
            if next > values[other] {
                values[other] = next;
                queue.push_back(other as u32);
                if queue.len() > 1_048_576 {
                    return Err(invalid("light frontier budget"));
                }
            }
        }
    }
    let mut work = 0usize;
    while let Some(at) = queue.pop_front() {
        let at = at as usize;
        let value = values[at];
        for other in neighbors(at).into_iter().flatten() {
            work += 1;
            if work > 200_000_000 {
                return Err(invalid("light relaxation budget"));
            }
            let loss = if other + nx * nz == at && value == 15 && blocks[other] == 0 {
                0
            } else {
                blocks[other].max(1)
            };
            let next = value.saturating_sub(loss);
            if next > values[other] {
                values[other] = next;
                queue.push_back(other as u32);
                if queue.len() > 1_048_576 {
                    return Err(invalid("light frontier budget"));
                }
            }
        }
    }
    let mut patch = BTreeMap::new();
    for cz in r[1]..=r[3] {
        for cx in r[0]..=r[2] {
            for sy in -4..20 {
                let mut data = [0u8; 2048];
                for y in 0..16 {
                    for z in 0..16 {
                        for x in 0..16 {
                            let local = y * 256 + z * 16 + x;
                            let at = index(
                                ((cx - r[0]) * 16) as usize + x,
                                ((sy + 4) * 16) as usize + y,
                                ((cz - r[1]) * 16) as usize + z,
                            );
                            data[local / 2] |= values[at] << ((local % 2) * 4);
                        }
                    }
                }
                let key = (ChunkPos { x: cx, z: cz }, sy);
                let previous = overlay.sky_section(key).or_else(|| {
                    base.chunks
                        .get(&key.0)
                        .and_then(|c| c.light_sections.get(&sy))
                        .and_then(|v| v.0.as_ref())
                        .map(AsRef::as_ref)
                });
                if include_unchanged || previous != Some(&data[..]) {
                    let bytes = if data.iter().all(|v| *v == 0) {
                        uniform(0)
                    } else if data.iter().all(|v| *v == 255) {
                        uniform(255)
                    } else {
                        Arc::from(data)
                    };
                    patch.insert(key, bytes);
                }
            }
        }
    }
    Ok(patch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        OverlayBudget, WorldLimits,
        terrain::{ImportBounds, ImportedTerrain, TerrainChunk},
    };

    fn empty_terrain() -> ImportedTerrain {
        let mut chunks = BTreeMap::new();
        for x in 0..=1 {
            let pos = ChunkPos { x, z: 0 };
            chunks.insert(
                pos,
                Arc::new(TerrainChunk {
                    pos,
                    sections: (0..24).map(|_| None).collect(),
                    light_sections: Default::default(),
                    bytes: 0,
                }),
            );
        }
        ImportedTerrain {
            bounds: ImportBounds {
                min: [0, 48, 0],
                max: [32, 96, 16],
            },
            chunks,
            bytes: 0,
            input_bytes: 0,
            clipped_blocks: 0,
            source_files: Vec::new(),
            removed_palette_entries: Default::default(),
        }
    }

    #[test]
    fn dense_skylight_opacity_matches_clipped_and_edited_terrain() {
        use crate::terrain::{Packed, Section};

        let mut base = empty_terrain();
        base.bounds.min = [3, 63, 5];
        base.bounds.max = [19, 78, 13];
        let section = |blocks| {
            Some(Section {
                blocks,
                biomes: Packed::singleton(0, 64),
                sky: None,
                block_light: None,
            })
        };
        let chunk = Arc::get_mut(base.chunks.get_mut(&ChunkPos::ORIGIN).unwrap()).unwrap();
        chunk.sections[7] = section(Packed::singleton(Material::Stone.state(), 4096));
        chunk.sections[8] = section(Packed {
            palette: [Material::Air.state(), Material::Stone.state()].into(),
            words: vec![0x1010_1010_1010_1010; 256].into(),
            bits: 4,
            count: 4096,
        });
        let overlay = InstanceOverlay::new()
            .apply(
                &[
                    ([3, 63, 5], Some(Material::Air)),
                    ([18, 66, 8], Some(Material::Stone)),
                ],
                WorldLimits::default(),
                &OverlayBudget::new(1024 * 1024),
            )
            .unwrap();
        let (nx, nz) = (48, 16);
        let actual = sky_opacities(&base, &overlay, [-1, 0, 1, 0], nx, nz);
        for (i, &value) in actual.iter().enumerate() {
            let position = [
                (i % nx) as i32 - 16,
                MIN_Y + (i / (nx * nz)) as i32,
                ((i / nx) % nz) as i32,
            ];
            let material = overlay
                .override_at(position)
                .unwrap_or_else(|| base.material(position));
            assert_eq!(value, opacity(material), "{position:?}");
        }
    }

    #[test]
    fn furnace_block_light_propagates_across_chunks_shadows_walls_and_clears_to_zero() {
        let base = empty_terrain();
        let budget = OverlayBudget::new(1024 * 1024);
        let limits = WorldLimits::default();
        let f1 = [15, 64, 8];
        let f2 = [18, 64, 8];
        let wall = [16, 64, 8];

        let with_f1 = InstanceOverlay::new()
            .apply(&[(f1, Some(Material::Furnace))], limits, &budget)
            .unwrap();
        let patch =
            recompute_with_emitters(&base, &InstanceOverlay::new(), &with_f1, &[f1], &[(f1, 13)])
                .unwrap();
        let lit1 = with_f1
            .with_lighting(&base, patch, limits, &budget)
            .unwrap();
        assert_eq!(block_light(&base, &lit1, f1), 13);
        assert_eq!(block_light(&base, &lit1, [16, 64, 8]), 12);
        assert_eq!(block_light(&base, &lit1, [27, 64, 8]), 1);
        assert_eq!(block_light(&base, &lit1, [28, 64, 8]), 0);

        // Add opaque wall between f1 and [17, 64, 8]; [17, 64, 8] must go around via y+1 or z+-1 (distance 4 => 9).
        let walled_blocks = lit1
            .apply(&[(wall, Some(Material::Stone))], limits, &budget)
            .unwrap();
        let patch =
            recompute_with_emitters(&base, &lit1, &walled_blocks, &[wall], &[(f1, 13)]).unwrap();
        let walled = walled_blocks
            .with_lighting(&base, patch, limits, &budget)
            .unwrap();
        assert_eq!(block_light(&base, &walled, wall), 0);
        assert_eq!(block_light(&base, &walled, [17, 64, 8]), 9);

        // Ignite a second furnace at f2 while keeping f1 lit -> f2 side rises to 13 / 12.
        let both_blocks = walled
            .apply(&[(f2, Some(Material::Furnace))], limits, &budget)
            .unwrap();
        let patch =
            recompute_with_emitters(&base, &walled, &both_blocks, &[f2], &[(f1, 13), (f2, 13)])
                .unwrap();
        let both = both_blocks
            .with_lighting(&base, patch, limits, &budget)
            .unwrap();
        assert_eq!(block_light(&base, &both, [17, 64, 8]), 12);

        // Extinguish f1 while f2 stays lit -> [14, 64, 8] (distance 4 from f2 around wall) drops from 12 to 7, f2 side stays lit.
        let patch =
            recompute_block_light(&base, &both, &both, &[f1], &[(f2, 13)], true, false).unwrap();
        let only_f2 = both
            .with_lighting(
                &base,
                LightPatch {
                    sky: BTreeMap::new(),
                    block: patch,
                },
                limits,
                &budget,
            )
            .unwrap();
        assert_eq!(block_light(&base, &only_f2, [17, 64, 8]), 12);
        assert_eq!(block_light(&base, &only_f2, [14, 64, 8]), 7);

        // Extinguish f2 -> all block light clears back to 0 and overlay block_light_sections empties.
        let patch =
            recompute_block_light(&base, &only_f2, &only_f2, &[f2], &[], true, false).unwrap();
        let dark = only_f2
            .with_lighting(
                &base,
                LightPatch {
                    sky: BTreeMap::new(),
                    block: patch,
                },
                limits,
                &budget,
            )
            .unwrap();
        assert_eq!(block_light(&base, &dark, [17, 64, 8]), 0);
        assert_eq!(dark.block_light_sections().count(), 0);
        assert!(base.chunks.values().all(|c| c.light_sections.is_empty()));
    }

    #[test]
    fn static_torch_and_wall_torch_emit_14_combine_with_furnace_and_clear_on_break() {
        let base = empty_terrain();
        let budget = OverlayBudget::new(1024 * 1024);
        let limits = WorldLimits::default();
        let t1 = [15, 64, 8];
        let t2 = [18, 64, 8];
        let f1 = [19, 64, 8];

        let with_t1 = InstanceOverlay::new()
            .apply(&[(t1, Some(Material::Torch))], limits, &budget)
            .unwrap();
        let patch =
            recompute_with_emitters(&base, &InstanceOverlay::new(), &with_t1, &[t1], &[]).unwrap();
        let lit = with_t1
            .with_lighting(&base, patch, limits, &budget)
            .unwrap();
        assert_eq!(block_light(&base, &lit, t1), 14);
        assert_eq!(block_light(&base, &lit, [16, 64, 8]), 13);
        assert_eq!(block_light(&base, &lit, [28, 64, 8]), 1);
        assert_eq!(block_light(&base, &lit, [29, 64, 8]), 0);

        let with_wall_and_furnace = lit
            .apply(
                &[
                    (t2, Some(Material::WallTorchEast)),
                    (f1, Some(Material::Furnace)),
                ],
                limits,
                &budget,
            )
            .unwrap();
        let patch =
            recompute_with_emitters(&base, &lit, &with_wall_and_furnace, &[t2, f1], &[(f1, 13)])
                .unwrap();
        let combined = with_wall_and_furnace
            .with_lighting(&base, patch, limits, &budget)
            .unwrap();
        assert_eq!(block_light(&base, &combined, t2), 14);
        assert_eq!(block_light(&base, &combined, [20, 64, 8]), 12);

        let cleared_blocks = combined
            .apply(
                &[(t1, Some(Material::Air)), (t2, Some(Material::Air))],
                limits,
                &budget,
            )
            .unwrap();
        let patch =
            recompute_with_emitters(&base, &combined, &cleared_blocks, &[t1, t2], &[]).unwrap();
        let cleared = cleared_blocks
            .with_lighting(&base, patch, limits, &budget)
            .unwrap();
        assert_eq!(block_light(&base, &cleared, [16, 64, 8]), 0);
        assert_eq!(block_light(&base, &cleared, [20, 64, 8]), 0);
        assert_eq!(cleared.block_light_sections().count(), 0);
    }

    fn assert_matches_reference(
        base: &ImportedTerrain,
        overlay: &InstanceOverlay,
        emitters: &[([i32; 3], u8)],
        label: &str,
    ) {
        let ref_sky = calculate(base, overlay, crop(base), true, true).unwrap();
        let ref_overlay_sky = InstanceOverlay::new();
        let mut ref_dirty: Vec<[i32; 3]> = emitters.iter().map(|&(p, _)| p).collect();
        for (p, m) in overlay.edits() {
            if m.emission() > 0
                || base.material(p).emission() > 0
                || opacity(m) != opacity(base.material(p))
            {
                ref_dirty.push(p);
            }
        }
        let ref_block = if ref_dirty.is_empty() {
            BTreeMap::new()
        } else {
            recompute_block_light_dense(base, &ref_overlay_sky, overlay, &ref_dirty, emitters, true)
                .unwrap()
        };
        let b = base.bounds;
        for z in b.min[2]..b.max[2] {
            for y in (b.min[1] - 2).max(MIN_Y)..(b.max[1] + 2).min(MIN_Y + HEIGHT) {
                for x in b.min[0]..b.max[0] {
                    let p = [x, y, z];
                    let got_sky = sky(base, overlay, p);
                    let key = light_key(p);
                    let want_sky = ref_sky
                        .get(&key)
                        .map(|d| get_nibble(d, nibble_index(p)))
                        .unwrap_or_else(|| base_sky(base, p));
                    assert_eq!(got_sky, want_sky, "{label}: sky mismatch at {p:?}");

                    let got_blk = block_light(base, overlay, p);
                    let want_blk = ref_block
                        .get(&key)
                        .map(|d| get_nibble(d, nibble_index(p)))
                        .unwrap_or_else(|| base_block_light(base, p));
                    assert_eq!(got_blk, want_blk, "{label}: block light mismatch at {p:?}");
                }
            }
        }
    }

    #[test]
    fn incremental_lighting_matches_full_reference_across_spam_edits() {
        let (base, _) = crate::generator::generate_world(crate::BuiltinPreset::Flat, 0).unwrap();
        let bedrock = Material::parse("minecraft:bedrock", None).unwrap();
        let budget = OverlayBudget::new(4 * 1024 * 1024);
        let limits = WorldLimits::default();
        let mut overlay = InstanceOverlay::new();
        let mut emitters: Vec<([i32; 3], u8)> = Vec::new();

        let apply_step = |overlay: &mut InstanceOverlay,
                          edits: &[([i32; 3], Material)],
                          emitters: &[([i32; 3], u8)],
                          label: &str| {
            let changes: Vec<_> = edits
                .iter()
                .map(|&(p, m)| (p, if m == base.material(p) { None } else { Some(m) }))
                .collect();
            let prepared = overlay.apply(&changes, limits, &budget).unwrap();
            let pos: Vec<[i32; 3]> = edits.iter().map(|&(p, _)| p).collect();
            let next = if needs_recompute(&base, overlay, &prepared, &pos, emitters) {
                let patch =
                    recompute_with_emitters(&base, overlay, &prepared, &pos, emitters).unwrap();
                prepared
                    .with_lighting(&base, patch, limits, &budget)
                    .unwrap()
            } else {
                prepared
            };
            *overlay = next;
            assert_matches_reference(&base, overlay, emitters, label);
        };

        // 1. Spam-place a 20-block tower across chunk boundary x=15..16, z=15..16, then wall & roof.
        let mut seq = Vec::new();
        for y in 64..74 {
            seq.push(([15, y, 15], Material::Stone));
        }
        for x in 13..=18 {
            for z in 13..=18 {
                if (x == 13 || x == 18 || z == 13 || z == 18) && (x != 15 || z != 13) {
                    seq.push(([x, 64, z], Material::Stone));
                    seq.push(([x, 65, z], Material::Stone));
                }
                seq.push(([x, 66, z], Material::Stone));
            }
        }
        for (idx, edit) in seq.iter().enumerate() {
            apply_step(&mut overlay, &[*edit], &emitters, &format!("spam-{idx}"));
        }

        // 2. Open roof hole, place water/leaves/glass, close roof hole, swap stone->cobble (no recompute).
        apply_step(
            &mut overlay,
            &[([15, 66, 16], Material::Air)],
            &emitters,
            "open-roof",
        );
        apply_step(
            &mut overlay,
            &[([15, 66, 16], Material::water(0))],
            &emitters,
            "water-hole",
        );
        apply_step(
            &mut overlay,
            &[([15, 66, 16], Material::Glass)],
            &emitters,
            "glass-hole",
        );
        apply_step(
            &mut overlay,
            &[([15, 66, 16], Material::OakLeaves)],
            &emitters,
            "leaves-hole",
        );
        apply_step(
            &mut overlay,
            &[([15, 66, 16], Material::Stone)],
            &emitters,
            "close-roof",
        );
        assert!(!needs_recompute(
            &base,
            &overlay,
            &overlay,
            &[[15, 64, 15]],
            &emitters
        ));

        // 3. Place torches & lit furnace inside room, place dividing wall, then break torches.
        apply_step(
            &mut overlay,
            &[([14, 64, 15], Material::Torch)],
            &emitters,
            "torch-1",
        );
        apply_step(
            &mut overlay,
            &[([17, 64, 16], Material::WallTorchEast)],
            &emitters,
            "torch-2",
        );
        emitters.push(([16, 64, 17], 13));
        apply_step(
            &mut overlay,
            &[([16, 64, 17], Material::Furnace)],
            &emitters,
            "furnace-lit",
        );
        apply_step(
            &mut overlay,
            &[([16, 64, 15], Material::Stone)],
            &emitters,
            "divide-wall",
        );
        apply_step(
            &mut overlay,
            &[([14, 64, 15], Material::Air), ([16, 64, 15], Material::Air)],
            &emitters,
            "mixed-break-batch",
        );

        // 4. Bounds top (y = max_y - 1) and world bottom (y = -64) edits.
        let top_y = base.bounds.max[1] - 1;
        apply_step(
            &mut overlay,
            &[([0, top_y, 0], Material::Stone)],
            &emitters,
            "world-top-place",
        );
        apply_step(
            &mut overlay,
            &[([0, top_y, 0], Material::Air)],
            &emitters,
            "world-top-break",
        );
        apply_step(
            &mut overlay,
            &[([0, -64, 0], Material::Stone)],
            &emitters,
            "world-bot-place",
        );
        apply_step(
            &mut overlay,
            &[([0, -64, 0], bedrock)],
            &emitters,
            "world-bot-bedrock",
        );
        apply_step(
            &mut overlay,
            &[([0, -64, 0], Material::Air)],
            &emitters,
            "world-bot-restore",
        );

        // 5. Replace lit furnace directly with stone (dynamic opaque emitter -> opaque non-emitter),
        //    then place another lit furnace, extinguish it to air, and break remaining torch.
        emitters.clear();
        assert!(needs_recompute(
            &base,
            &overlay,
            &overlay
                .apply(&[([16, 64, 17], Some(Material::Stone))], limits, &budget)
                .unwrap(),
            &[[16, 64, 17]],
            &emitters
        ));
        apply_step(
            &mut overlay,
            &[([16, 64, 17], Material::Stone)],
            &emitters,
            "furnace-replaced-by-stone",
        );
        emitters.push(([16, 64, 17], 13));
        apply_step(
            &mut overlay,
            &[([16, 64, 17], Material::Furnace)],
            &emitters,
            "furnace-re-lit",
        );
        emitters.clear();
        apply_step(
            &mut overlay,
            &[([16, 64, 17], Material::Air)],
            &emitters,
            "furnace-break",
        );
        apply_step(
            &mut overlay,
            &[([17, 64, 16], Material::Air)],
            &emitters,
            "torch2-break",
        );

        // 6. Verify single-overlay `recompute(&base, &ov, &[p])` matches full reference.
        let ov = overlay
            .apply(
                &[
                    ([14, 64, 15], Some(Material::Torch)),
                    ([15, 64, 15], Some(Material::Stone)),
                ],
                limits,
                &budget,
            )
            .unwrap();
        let ov = ov
            .with_lighting(
                &base,
                recompute(&base, &ov, &[[14, 64, 15], [15, 64, 15]]).unwrap(),
                limits,
                &budget,
            )
            .unwrap();
        assert_matches_reference(&base, &ov, &[], "single-overlay-place");
        let ov_open = ov.apply(&[([15, 64, 15], None)], limits, &budget).unwrap();
        let ov_open = ov_open
            .with_lighting(
                &base,
                recompute(&base, &ov_open, &[[15, 64, 15]]).unwrap(),
                limits,
                &budget,
            )
            .unwrap();
        assert_matches_reference(&base, &ov_open, &[], "single-overlay-open");
    }

    #[test]
    #[ignore = "explicit release microbenchmark for incremental lighting vs dense reference"]
    fn bench_incremental_vs_dense_lighting() {
        let (base, _) = crate::generator::generate_world(crate::BuiltinPreset::Flat, 0).unwrap();
        let budget = OverlayBudget::new(16 * 1024 * 1024);
        let limits = WorldLimits::default();

        // Seed 2000 edits across chunks to simulate an active build world.
        let mut seed_changes = Vec::new();
        for i in 0..2000i32 {
            let x = -28 + (i % 56);
            let z = -28 + ((i / 56) % 56);
            let y = 64 + (i / 3136);
            seed_changes.push(([x, y, z], Some(Material::Cobblestone)));
        }
        let base_overlay = InstanceOverlay::new()
            .apply(&seed_changes, limits, &budget)
            .unwrap();
        let p_stone = [8, 65, 8];
        let p_torch = [9, 65, 8];
        let with_stone = base_overlay
            .apply(&[(p_stone, Some(Material::Stone))], limits, &budget)
            .unwrap();
        let with_torch = with_stone
            .apply(&[(p_torch, Some(Material::Torch))], limits, &budget)
            .unwrap();

        let trials = 20;
        let t0 = std::time::Instant::now();
        for _ in 0..trials {
            let r = [
                p_stone[0].div_euclid(16) - 1,
                p_stone[2].div_euclid(16) - 1,
                p_stone[0].div_euclid(16) + 1,
                p_stone[2].div_euclid(16) + 1,
            ];
            let _ = std::hint::black_box(calculate(&base, &with_stone, r, false, false).unwrap());
        }
        let dense_sky_us = t0.elapsed().as_secs_f64() * 1e6 / trials as f64;

        let t1 = std::time::Instant::now();
        for _ in 0..trials {
            let _ = std::hint::black_box(
                recompute_with_emitters(&base, &base_overlay, &with_stone, &[p_stone], &[])
                    .unwrap(),
            );
        }
        let inc_sky_us = t1.elapsed().as_secs_f64() * 1e6 / trials as f64;

        let t2 = std::time::Instant::now();
        for _ in 0..trials {
            let _ = std::hint::black_box(
                recompute_block_light_dense(
                    &base,
                    &with_stone,
                    &with_torch,
                    &[p_torch],
                    &[],
                    false,
                )
                .unwrap(),
            );
        }
        let dense_blk_us = t2.elapsed().as_secs_f64() * 1e6 / trials as f64;

        let t3 = std::time::Instant::now();
        for _ in 0..trials {
            let _ = std::hint::black_box(
                recompute_with_emitters(&base, &with_stone, &with_torch, &[p_torch], &[]).unwrap(),
            );
        }
        let inc_blk_us = t3.elapsed().as_secs_f64() * 1e6 / trials as f64;

        let t4 = std::time::Instant::now();
        for _ in 0..1000 {
            let mut count = 0usize;
            base_overlay.diff_blocks_in_chunks(&with_stone, |_| true, |_, _| count += 1);
            base_overlay.diff_light_sections(&with_stone, false, |_| true, |_, _, _| count += 1);
            base_overlay.diff_light_sections(&with_stone, true, |_| true, |_, _, _| count += 1);
            let _ = std::hint::black_box(count);
        }
        let cow_diff_us = t4.elapsed().as_secs_f64() * 1e6 / 1000.0;

        println!(
            "BENCH dense_sky={dense_sky_us:.1}us inc_sky={inc_sky_us:.1}us ({:.1}x) | dense_blk={dense_blk_us:.1}us inc_blk={inc_blk_us:.1}us ({:.1}x) | cow_diff_2000_edits={cow_diff_us:.2}us",
            dense_sky_us / inc_sky_us.max(0.01),
            dense_blk_us / inc_blk_us.max(0.01),
        );
    }
}
