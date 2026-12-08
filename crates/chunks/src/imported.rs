//! Shared protocol-777 chunk suffixes for a bounded immutable imported map.
use smolmc_protocol_777::{encode_varint, login::Encoder};
use smolmc_world::{
    ChunkPos, HEIGHT, MIN_Y, Material,
    terrain::{ImportedTerrain, Packed, TerrainChunk},
};
use std::{collections::BTreeMap, io, sync::Arc};
pub struct ImportedChunks {
    chunks: BTreeMap<ChunkPos, Arc<[u8]>>,
    fluid_count_offsets: BTreeMap<ChunkPos, Box<[usize]>>,
    empty: Arc<[u8]>,
    bytes: usize,
}
impl ImportedChunks {
    pub fn new(
        terrain: &ImportedTerrain,
        default_biome: i32,
        biome_count: usize,
    ) -> io::Result<Self> {
        let mut chunks = BTreeMap::new();
        let mut bytes = 0;
        let mut fluid_count_offsets = BTreeMap::new();
        for (&pos, c) in &terrain.chunks {
            let (suffix, mut offsets) =
                encode_with_fluid_offsets(Some(c), default_biome, biome_count);
            bytes += suffix.len() + 9;
            if bytes > 32 * 1024 * 1024 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "encoded template budget",
                ));
            }
            let mut packet = Vec::with_capacity(suffix.len() + 9);
            packet.push(super::CHUNK_PACKET_ID as u8);
            packet.extend(pos.x.to_be_bytes());
            packet.extend(pos.z.to_be_bytes());
            if !offsets.is_empty() {
                for offset in &mut offsets {
                    *offset += packet.len();
                }
                fluid_count_offsets.insert(pos, offsets.into_boxed_slice());
            }
            packet.extend(suffix);
            chunks.insert(pos, Arc::from(packet));
        }
        let empty = Arc::from(encode_suffix(None, default_biome, biome_count));
        Ok(Self {
            chunks,
            fluid_count_offsets,
            empty,
            bytes,
        })
    }
    pub fn packet(&self, pos: ChunkPos) -> Option<&[u8]> {
        self.chunks.get(&pos).map(AsRef::as_ref)
    }
    /// V1–V7 fingerprints include the historical zero fluid counters.
    /// Normalize those derived fields while hashing the exact blocks and lighting.
    pub fn fingerprint_packet<'a>(
        &'a self,
        pos: ChunkPos,
        scratch: &'a mut Vec<u8>,
    ) -> Option<&'a [u8]> {
        let packet = self.packet(pos)?;
        let Some(offsets) = self.fluid_count_offsets.get(&pos) else {
            return Some(packet);
        };
        scratch.clear();
        scratch.extend_from_slice(packet);
        for &offset in offsets {
            scratch[offset..offset + 2].fill(0);
        }
        Some(scratch.as_slice())
    }
    pub fn encode(&self, pos: ChunkPos, out: &mut Vec<u8>) {
        out.clear();
        if let Some(packet) = self.packet(pos) {
            out.extend_from_slice(packet);
            return;
        }
        out.push(super::CHUNK_PACKET_ID as u8);
        out.extend(pos.x.to_be_bytes());
        out.extend(pos.z.to_be_bytes());
        out.extend_from_slice(&self.empty);
    }
    pub fn bytes(&self) -> usize {
        self.bytes + self.empty.len()
    }
}
fn palette(out: &mut Vec<u8>, p: &Packed, min_bits: u8, max_local: u8, global_bits: u8) {
    let bits = if p.palette.len() == 1 {
        0
    } else {
        min_bits.max((usize::BITS - (p.palette.len() - 1).leading_zeros()) as u8)
    };
    let indirect = bits <= max_local;
    let wire_bits = if indirect { bits } else { global_bits };
    out.push(wire_bits);
    if bits == 0 {
        encode_varint(p.palette[0], out);
        return;
    }
    if indirect {
        encode_varint(p.palette.len() as i32, out);
        for &id in &p.palette {
            encode_varint(id, out)
        }
    }
    if indirect && wire_bits == p.bits {
        for word in &p.words {
            out.extend(word.to_be_bytes())
        }
        return;
    }
    let per = 64 / wire_bits as usize;
    let mut values = Vec::with_capacity(p.count);
    for i in 0..p.count {
        values.push(if indirect {
            p.palette.iter().position(|v| *v == p.value(i)).unwrap() as u64
        } else {
            p.value(i) as u64
        })
    }
    for chunk in values.chunks(per) {
        let word = chunk
            .iter()
            .enumerate()
            .fold(0u64, |v, (i, n)| v | (n << (i * wire_bits as usize)));
        out.extend(word.to_be_bytes());
    }
}
fn bitset(out: &mut Encoder, mask: u32) {
    let b = mask.to_le_bytes();
    let n = b.iter().rposition(|&v| v != 0).map_or(0, |n| n + 1);
    out.array(&b[..n]);
}
pub fn encode_suffix(chunk: Option<&TerrainChunk>, biome: i32, biome_count: usize) -> Vec<u8> {
    encode_with_fluid_offsets(chunk, biome, biome_count).0
}

fn encode_with_fluid_offsets(
    chunk: Option<&TerrainChunk>,
    biome: i32,
    biome_count: usize,
) -> (Vec<u8>, Vec<usize>) {
    let mut out = Encoder::new(3);
    let mut surface = [0u16; 256];
    let mut motion = [0u16; 256];
    if let Some(c) = chunk {
        for z in 0..16 {
            for x in 0..16 {
                for y in (MIN_Y..MIN_Y + HEIGHT).rev() {
                    let m = c.material([c.pos.x * 16 + x, y, c.pos.z * 16 + z]);
                    let at = (z * 16 + x) as usize;
                    if surface[at] == 0 && !m.air() {
                        surface[at] = (y - MIN_Y + 1) as u16
                    }
                    if motion[at] == 0 && !m.info().boxes.is_empty() {
                        motion[at] = (y - MIN_Y + 1) as u16
                    }
                    if surface[at] != 0 && motion[at] != 0 {
                        break;
                    }
                }
            }
        }
    }
    for (kind, heights) in [(1, &surface), (4, &motion), (5, &motion)] {
        out.varint(kind);
        out.varint(37);
        for values in heights.chunks(7) {
            let word = values
                .iter()
                .enumerate()
                .fold(0u64, |v, (i, n)| v | ((*n as u64) << (i * 9)));
            out.raw(&word.to_be_bytes());
        }
    }
    let mut sections = Vec::new();
    let mut fluid_count_offsets = Vec::new();
    let air = Packed::singleton(0, 4096);
    let plain = Packed::singleton(biome, 64);
    let biome_bits = (usize::BITS - (biome_count.max(2) - 1).leading_zeros()) as u8;
    for at in 0..24 {
        let section = chunk.and_then(|c| c.sections[at].as_ref());
        let b = section.map_or(&air, |s| &s.blocks);
        let mut blocks = 0u16;
        let mut fluids = 0u16;
        for i in 0..4096 {
            let state = Material::from_state(b.value(i)).expect("supported block");
            blocks += u16::from(!state.air());
            fluids += u16::from(state.has_fluid_state());
        }
        sections.extend(blocks.to_be_bytes());
        if fluids != 0 {
            fluid_count_offsets.push(sections.len());
        }
        sections.extend(fluids.to_be_bytes());
        palette(&mut sections, b, 4, 8, 16);
        palette(
            &mut sections,
            section.map_or(&plain, |s| &s.biomes),
            1,
            3,
            biome_bits,
        );
    }
    out.array(&sections);
    let section_start = out.position() - sections.len();
    for offset in &mut fluid_count_offsets {
        *offset += section_start;
    }
    out.varint(0);
    let mut sky_data = Vec::new();
    let mut block_data = Vec::new();
    let (mut sky_mask, mut block_mask, mut empty_sky, mut empty_block) = (0u32, 0u32, 0u32, 0u32);
    for bit in 0..26 {
        let sy = bit - 5;
        let source = chunk.and_then(|c| c.light_sections.get(&sy));
        let sky = source.and_then(|s| s.0.as_deref());
        let block = source.and_then(|s| s.1.as_deref());
        if let Some(light) = sky {
            sky_mask |= 1 << bit;
            sky_data.push(light.to_vec())
        } else if chunk.is_none() || sy >= 12 {
            sky_mask |= 1 << bit;
            sky_data.push(vec![255; 2048])
        } else {
            empty_sky |= 1 << bit
        }
        if let Some(light) = block {
            block_mask |= 1 << bit;
            block_data.push(light.to_vec())
        } else {
            empty_block |= 1 << bit
        }
    }
    for mask in [sky_mask, block_mask, empty_sky, empty_block] {
        bitset(&mut out, mask)
    }
    out.varint(sky_data.len() as i32);
    for b in sky_data {
        out.array(&b)
    }
    out.varint(block_data.len() as i32);
    for b in block_data {
        out.array(&b)
    }
    (out.finish(), fluid_count_offsets)
}
/// Protocol 777 LIGHT_UPDATE (ID independently checked against GameProtocols).
pub fn light_update<'a>(
    pos: ChunkPos,
    sections: impl IntoIterator<Item = (i32, &'a [u8])>,
) -> Vec<u8> {
    light_update_layers(pos, sections, std::iter::empty())
}

pub fn light_update_layers<'a>(
    pos: ChunkPos,
    sky_sections: impl IntoIterator<Item = (i32, &'a [u8])>,
    block_sections: impl IntoIterator<Item = (i32, &'a [u8])>,
) -> Vec<u8> {
    let sky = LightLayer::new(sky_sections);
    let block = LightLayer::new(block_sections);
    let bytes = ((sky.present.count_ones() + block.present.count_ones()) as usize) * (2048 + 2);
    let mut out = Encoder::with_capacity(0x31, 64 + bytes);
    out.varint(pos.x);
    out.varint(pos.z);
    for m in [sky.present, block.present, sky.empty, block.empty] {
        bitset(&mut out, m)
    }
    sky.encode(&mut out);
    block.encode(&mut out);
    out.finish()
}

struct LightLayer<'a> {
    present: u32,
    empty: u32,
    sections: [Option<&'a [u8]>; 26],
}
impl<'a> LightLayer<'a> {
    fn new(sections: impl IntoIterator<Item = (i32, &'a [u8])>) -> Self {
        let mut layer = Self {
            present: 0,
            empty: 0,
            sections: [None; 26],
        };
        for (y, data) in sections {
            assert!((-5..=20).contains(&y) && data.len() == 2048);
            let index = (y + 5) as usize;
            let bit = 1 << index;
            assert!(
                (layer.present | layer.empty) & bit == 0,
                "duplicate light section {y}"
            );
            if data.iter().all(|v| *v == 0) {
                layer.empty |= bit;
            } else {
                layer.present |= bit;
                layer.sections[index] = Some(data);
            }
        }
        layer
    }

    fn encode(&self, out: &mut Encoder) {
        out.varint(self.present.count_ones() as i32);
        let mut remaining = self.present;
        while remaining != 0 {
            let index = remaining.trailing_zeros() as usize;
            out.array(self.sections[index].unwrap());
            remaining &= remaining - 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smolmc_world::terrain::{ImportBounds, Section};

    #[test]
    fn fluid_sections_send_counts_and_keep_the_old_save_fingerprint_bytes() {
        let pos = ChunkPos { x: 0, z: 0 };
        let mut sections: Vec<Option<Section>> = (0..24).map(|_| None).collect();
        sections[0] = Some(Section {
            blocks: Packed::singleton(Material::water(0).state(), 4096),
            biomes: Packed::singleton(0, 64),
            sky: None,
            block_light: None,
        });
        let terrain = ImportedTerrain {
            bounds: ImportBounds {
                min: [0, MIN_Y, 0],
                max: [16, MIN_Y + 16, 16],
            },
            chunks: BTreeMap::from([(
                pos,
                Arc::new(TerrainChunk {
                    pos,
                    sections: sections.into_boxed_slice(),
                    light_sections: BTreeMap::new(),
                    bytes: 0,
                }),
            )]),
            bytes: 0,
            input_bytes: 0,
            clipped_blocks: 0,
            source_files: Vec::new(),
            removed_palette_entries: BTreeMap::new(),
        };
        let chunks = ImportedChunks::new(&terrain, 0, 1).unwrap();
        let packet = chunks.packet(pos).unwrap();
        let mut reader = smolmc_protocol_777::Reader::new(&packet[9..]);
        let heightmaps = reader.varint().unwrap();
        for _ in 0..heightmaps {
            reader.varint().unwrap();
            let longs = reader.varint().unwrap() as usize;
            reader.take(longs * 8).unwrap();
        }
        reader.varint().unwrap();
        let offset = packet.len() - reader.remaining().len() + 2;
        assert_eq!(&packet[offset..offset + 2], &4096_u16.to_be_bytes());
        let mut scratch = Vec::new();
        let checkpoint = chunks.fingerprint_packet(pos, &mut scratch).unwrap();
        assert_eq!(&checkpoint[..offset], &packet[..offset]);
        assert_eq!(&checkpoint[offset..offset + 2], &[0, 0]);
        assert_eq!(&checkpoint[offset + 2..], &packet[offset + 2..]);
    }
}
