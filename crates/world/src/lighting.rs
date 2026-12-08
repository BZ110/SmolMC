//! Bounded static skylight and furnace block light for supported terrain. Event-driven, never ticking.
use crate::{ChunkPos, HEIGHT, InstanceOverlay, MIN_Y, Material, terrain::ImportedTerrain};
use std::{
    collections::{BTreeMap, VecDeque},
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
fn opacity(m: Material) -> u8 {
    static TABLE: OnceLock<Box<[u8]>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut t = vec![15; 65536];
        for s in crate::STATES {
            t[s.id as usize] = s.opacity;
        }
        t.into_boxed_slice()
    })[m.state() as usize]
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
    recompute_with_emitters(base, overlay, overlay, edits, &[])
}
pub fn recompute_with_emitters(
    base: &ImportedTerrain,
    previous: &InstanceOverlay,
    prepared: &InstanceOverlay,
    edits: &[[i32; 3]],
    emitters: &[([i32; 3], u8)],
) -> io::Result<LightPatch> {
    let sky = if edits.is_empty() {
        BTreeMap::new()
    } else {
        let minx = edits.iter().map(|p| p[0].div_euclid(16) - 1).min().unwrap();
        let maxx = edits.iter().map(|p| p[0].div_euclid(16) + 1).max().unwrap();
        let minz = edits.iter().map(|p| p[2].div_euclid(16) - 1).min().unwrap();
        let maxz = edits.iter().map(|p| p[2].div_euclid(16) + 1).max().unwrap();
        calculate(base, prepared, [minx, minz, maxx, maxz], false, false)?
    };
    let block = recompute_block_light(base, previous, prepared, edits, emitters, false, false)?;
    Ok(LightPatch { sky, block })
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
                emitters.iter().any(|&(e, lvl)| {
                    lvl > 0
                        && (p[0].abs_diff(e[0]) + p[1].abs_diff(e[1]) + p[2].abs_diff(e[2]))
                            <= u32::from(lvl)
                }) || previous
                    .override_at(p)
                    .unwrap_or_else(|| base.material(p))
                    .info()
                    .emission
                    > 0
                    || prepared
                        .override_at(p)
                        .unwrap_or_else(|| base.material(p))
                        .info()
                        .emission
                        > 0
                    || near_existing_block_light(base, previous, p)
            })
            .collect()
    };
    if dirty.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut boxes: Vec<SectionBox> = dirty
        .into_iter()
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
                    let emission = block.info().emission;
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
        if material.info().emission > 0
            || base.material(pos).info().emission > 0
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
                Material::from_state(state).is_some_and(|m| m.info().emission > 0)
            }) {
                continue;
            }
            let sy = MIN_Y + (sec_idx as i32) * 16;
            for local in 0..4096 {
                let state = section.blocks.value(local);
                if Material::from_state(state).is_some_and(|m| m.info().emission > 0) {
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
}
