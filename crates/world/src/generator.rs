//! Bounded built-in 26.3 world generators (`flat`, `void`, `islands`) with computed skylight and block light.
use crate::{
    ChunkPos, HEIGHT, MIN_Y, Material, SlabHalf, SlabKind,
    terrain::{ImportBounds, ImportedTerrain, Packed, Section, TerrainChunk},
};
use std::{
    collections::{BTreeMap, HashMap},
    io,
    sync::Arc,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinPreset {
    Flat,
    Void,
    Islands,
}

impl BuiltinPreset {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "flat" => Some(Self::Flat),
            "void" => Some(Self::Void),
            "islands" => Some(Self::Islands),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Void => "void",
            Self::Islands => "islands",
        }
    }
}

struct VoxelBuilder {
    bounds: ImportBounds,
    biome_id: i32,
    sections: HashMap<(ChunkPos, usize), Vec<i32>>,
}

impl VoxelBuilder {
    fn new(bounds: ImportBounds, biome_id: i32) -> Self {
        Self {
            bounds,
            biome_id,
            sections: HashMap::new(),
        }
    }

    fn set(&mut self, p: [i32; 3], mat: Material) {
        if !self.bounds.contains(p) {
            return;
        }
        let chunk = ChunkPos {
            x: p[0].div_euclid(16),
            z: p[2].div_euclid(16),
        };
        let sec_idx = ((p[1] - MIN_Y) / 16) as usize;
        let idx = ((p[1].rem_euclid(16) * 256) + (p[2].rem_euclid(16) * 16) + p[0].rem_euclid(16))
            as usize;
        if mat == Material::Air && !self.sections.contains_key(&(chunk, sec_idx)) {
            return;
        }
        let buf = self
            .sections
            .entry((chunk, sec_idx))
            .or_insert_with(|| vec![0i32; 4096]);
        buf[idx] = mat.state();
    }

    fn fill(&mut self, min: [i32; 3], max: [i32; 3], mat: Material) {
        for x in min[0]..=max[0] {
            for y in min[1]..=max[1] {
                for z in min[2]..=max[2] {
                    self.set([x, y, z], mat);
                }
            }
        }
    }

    fn finish(mut self) -> io::Result<Arc<ImportedTerrain>> {
        let total_sections = (HEIGHT / 16) as usize;
        let mut chunks = BTreeMap::new();
        let mut total_bytes = 0usize;
        for pos in self.bounds.chunks() {
            let mut chunk_sections: Vec<Option<Section>> = Vec::with_capacity(total_sections);
            let mut chunk_bytes = 0usize;
            for sec_idx in 0..total_sections {
                if let Some(blocks_raw) = self.sections.remove(&(pos, sec_idx))
                    && blocks_raw.iter().any(|&s| s != 0)
                {
                    let packed_blocks = pack_blocks(&blocks_raw);
                    let packed_biomes = Packed::singleton(self.biome_id, 64);
                    chunk_bytes += packed_blocks.bytes()
                        + packed_biomes.bytes()
                        + std::mem::size_of::<Option<Section>>();
                    chunk_sections.push(Some(Section {
                        blocks: packed_blocks,
                        biomes: packed_biomes,
                        sky: None,
                        block_light: None,
                    }));
                } else {
                    chunk_bytes += std::mem::size_of::<Option<Section>>();
                    chunk_sections.push(None);
                }
            }
            total_bytes += chunk_bytes;
            chunks.insert(
                pos,
                Arc::new(TerrainChunk {
                    pos,
                    sections: chunk_sections.into_boxed_slice(),
                    light_sections: BTreeMap::new(),
                    bytes: chunk_bytes,
                }),
            );
        }
        let mut terrain = ImportedTerrain {
            bounds: self.bounds,
            chunks,
            bytes: total_bytes,
            input_bytes: 0,
            clipped_blocks: 0,
            source_files: Vec::new(),
            removed_palette_entries: BTreeMap::new(),
        };
        crate::lighting::relight_base(&mut terrain)?;
        Ok(Arc::new(terrain))
    }
}

fn pack_blocks(raw: &[i32]) -> Packed {
    let first = raw[0];
    if raw.iter().all(|&v| v == first) {
        return Packed::singleton(first, 4096);
    }
    let mut palette: Vec<i32> = Vec::new();
    let mut index_map: HashMap<i32, usize> = HashMap::new();
    let mut indices: Vec<usize> = Vec::with_capacity(4096);
    for &state in raw {
        let idx = *index_map.entry(state).or_insert_with(|| {
            let next = palette.len();
            palette.push(state);
            next
        });
        indices.push(idx);
    }
    let bits = 4u8.max((usize::BITS - (palette.len() - 1).leading_zeros()) as u8);
    let per = 64 / bits as usize;
    let mut words = vec![0u64; 4096usize.div_ceil(per)];
    for (i, idx) in indices.into_iter().enumerate() {
        words[i / per] |= (idx as u64) << ((i % per) * bits as usize);
    }
    Packed {
        palette: palette.into_boxed_slice(),
        words: words.into_boxed_slice(),
        bits,
        count: 4096,
    }
}

pub fn generate_world(
    preset: BuiltinPreset,
    biome_id: i32,
) -> io::Result<(Arc<ImportedTerrain>, [f64; 3])> {
    let bounds = ImportBounds {
        min: [-32, -64, -32],
        max: [32, 128, 32],
    }
    .validate()?;
    let mut g = VoxelBuilder::new(bounds, biome_id);
    let bedrock = Material::parse("minecraft:bedrock", None).unwrap_or(Material::Stone);
    let coal_ore = Material::parse("minecraft:coal_ore", None).unwrap_or(Material::Stone);
    let iron_ore = Material::parse("minecraft:iron_ore", None).unwrap_or(Material::Stone);
    let diamond_ore = Material::parse("minecraft:diamond_ore", None).unwrap_or(Material::Stone);

    match preset {
        BuiltinPreset::Flat => {
            g.fill([-32, 60, -32], [31, 60, 31], bedrock);
            g.fill([-32, 61, -32], [31, 62, 31], Material::Dirt);
            g.fill([-32, 63, -32], [31, 63, 31], Material::GrassBlock);
        }
        BuiltinPreset::Void => {
            g.fill([-2, 63, -2], [2, 63, 2], Material::OakPlanks);
        }
        BuiltinPreset::Islands => {
            // Central survival island base (-12..=12, y 60..=63).
            g.fill([-12, 60, -12], [12, 60, 12], bedrock);
            g.fill([-12, 61, -12], [12, 61, 12], Material::Stone);
            g.fill([-12, 62, -12], [12, 62, 12], Material::Dirt);
            g.fill([-12, 63, -12], [12, 63, 12], Material::GrassBlock);

            // Exposed ore veins on island edge.
            g.set([-12, 61, -2], coal_ore);
            g.set([-12, 61, -1], iron_ore);
            g.set([-12, 61, 0], iron_ore);
            g.set([-12, 61, 1], diamond_ore);
            g.set([12, 61, 4], coal_ore);
            g.set([12, 61, 5], iron_ore);

            // Crafting bench + bed + ambient lights (leaving [-2,64,-2] & [-3,64,-2] open for CLI chest/furnace).
            g.set([2, 64, -2], Material::CraftingTable);
            g.set([2, 65, -2], Material::Lantern);
            g.set([-2, 64, 3], Material::white_bed(0, false));
            g.set([-2, 64, 4], Material::white_bed(0, true));

            // Fall-damage test tower (+3 = 0 dmg, +4 = 1 dmg, +8 = 5 dmg) + bed + water pad.
            g.fill([7, 64, -6], [7, 71, -6], Material::OakPlanks);
            for y in 64..=71 {
                g.set([7, y, -7], Material::ladder_facing(2));
            }
            g.set([6, 66, -6], Material::Cobblestone);
            g.set([8, 67, -6], Material::Cobblestone);
            g.set([7, 71, -5], Material::OakPlanks);
            g.set([7, 72, -6], Material::Torch);
            g.set([8, 64, -7], Material::white_bed(2, false));
            g.set([8, 64, -8], Material::white_bed(2, true));
            g.fill([5, 63, -4], [6, 63, -3], Material::water(0));

            // Irrigated farmland with mature wheat + sapling.
            g.set([-7, 63, 7], Material::water(0));
            for x in -9..=-5 {
                for z in 5..=9 {
                    if [x, z] == [-7, 7] {
                        continue;
                    }
                    g.set([x, 63, z], Material::FarmlandWet);
                    g.set([x, 64, z], Material::wheat(7));
                }
            }
            g.set([-4, 64, 5], Material::OakSapling);

            // Safe lava showcase with cobblestone rim.
            g.fill([-11, 63, -11], [-7, 63, -7], Material::Cobblestone);
            g.fill([-10, 63, -10], [-8, 63, -8], Material::lava(0));

            // Oak tree on south-east corner.
            for y in 64..=67 {
                g.set([5, y, 7], Material::OakLog);
            }
            for x in 3..=7 {
                for z in 5..=9 {
                    for y in 67..=68 {
                        if !(x == 5 && z == 7 && y == 67) {
                            g.set([x, y, z], Material::OakLeaves);
                        }
                    }
                }
            }
            g.fill([4, 69, 6], [6, 69, 8], Material::OakLeaves);

            // Showcase building blocks: sand, gravel, glass, TNT, door, trapdoor, fence gate.
            g.fill([-6, 64, -5], [-6, 65, -5], Material::Sand);
            g.fill([-5, 64, -5], [-5, 65, -5], Material::Gravel);
            g.set([-4, 64, -5], Material::Tnt);
            g.set([4, 64, 2], Material::Glass);
            g.set([4, 65, 2], Material::Glass);
            g.set([3, 64, 2], Material::oak_door(2, true, false, false));
            g.set([3, 65, 2], Material::oak_door(2, false, false, false));
            g.set([2, 64, 2], Material::oak_trapdoor(0, false, false));
            g.set([1, 64, 4], Material::oak_fence(false, true, false, false));
            g.set([2, 64, 4], Material::oak_fence_gate(0, false));
            g.set([3, 64, 4], Material::oak_fence(false, false, false, true));

            // Oak slab/plank bridge -> satellite mob/combat island (16..=26, -6..=6).
            for x in 13..=15 {
                g.set(
                    [x, 63, -1],
                    Material::slab_state(SlabKind::Oak, SlabHalf::Top),
                );
                g.set([x, 63, 0], Material::OakPlanks);
                g.set(
                    [x, 63, 1],
                    Material::slab_state(SlabKind::Oak, SlabHalf::Top),
                );
            }
            g.fill([16, 60, -6], [26, 60, 6], bedrock);
            g.fill([16, 61, -6], [26, 61, 6], Material::Stone);
            g.fill([16, 62, -6], [26, 62, 6], Material::Dirt);
            g.fill([16, 63, -6], [26, 63, 6], Material::GrassBlock);
            g.set([21, 64, 0], Material::Torch);

            // West Ender-Pearl / bow target platform (-24..=-16, -4..=4, y = 66).
            g.fill([-24, 65, -4], [-16, 65, 4], Material::Stone);
            g.fill([-24, 66, -4], [-16, 66, 4], Material::OakPlanks);
            g.set([-20, 67, 0], Material::Lantern);
        }
    }
    let terrain = g.finish()?;
    Ok((terrain, [0.5, 64.0, 0.5]))
}
