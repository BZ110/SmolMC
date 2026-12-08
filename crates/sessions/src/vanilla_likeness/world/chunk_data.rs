use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Server, Spec};
use crate::vanilla_likeness::vanilla::{self, OVERWORLD_MIN_Y, OVERWORLD_SECTIONS};

fn spawn_chunk(client: &Client) -> Vec<u8> {
    client
        .st()
        .events
        .iter()
        .find_map(|event| match event.pkt {
            Cb::Chunk { x: 0, z: 0, .. } => Some(event.raw.clone()),
            _ => None,
        })
        .expect("spawn chunk (0, 0)")
}

/// `ClientboundLevelChunkWithLightPacket` begins with x/z, then
/// `ClientboundLevelChunkPacketData`'s heightmap map and section byte array.
fn read_sections<'a>(chunk: &mut Rd<'a>) -> Rd<'a> {
    assert_eq!((chunk.i32().unwrap(), chunk.i32().unwrap()), (0, 0));
    for _ in 0..chunk.varint().unwrap() {
        chunk.varint().unwrap();
        let len = usize::try_from(chunk.varint().unwrap()).unwrap();
        chunk.take(8 * len).unwrap();
    }
    let len = usize::try_from(chunk.varint().unwrap()).unwrap();
    Rd::new(chunk.take(len).unwrap())
}

/// VANILLA: `world/level/chunk/LevelChunkSection.java` `recalcBlockCounts`
/// counts non-air blocks and independently counts those with non-empty fluid
/// states. `write` uses two shorts before the palettes. A waterlogged slab
/// has a water fluid state (`SlabBlock.getFluidState`), a dry slab does not.
/// EXPECT: three non-air blocks and two fluid cells in the initially empty
/// section, with the placed states visible in its palette.
/// DETECTS: zero/missing fluid count, counting only pure liquid blocks, and
/// counting every non-air block as fluid.
#[tokio::test(start_paused = true)]
async fn chunk_section_counts_source_water_and_waterlogged_slab() {
    let server = Server::start(Spec::survival()).await;
    let cases: [([i32; 3], &str, &[(&str, &str)]); 3] = [
        ([3, 68, 3], "water", &[("level", "0")]),
        (
            [6, 68, 6],
            "oak_slab",
            &[("type", "bottom"), ("waterlogged", "true")],
        ),
        (
            [9, 68, 9],
            "oak_slab",
            &[("type", "bottom"), ("waterlogged", "false")],
        ),
    ];
    for (pos, block, props) in cases {
        server.fixture_block(pos, block, props).await;
    }
    let client = server.join("View").await;
    for (pos, block, props) in cases {
        assert_eq!(
            client.st().block(pos),
            Some(vanilla::state(block, props)),
            "fixture block at {pos:?}"
        );
    }
    let payload = spawn_chunk(&client);
    let mut sections = read_sections(&mut Rd::new(&payload));
    let target = ((68 - OVERWORLD_MIN_Y) / 16) as usize;
    for index in 0..OVERWORLD_SECTIONS {
        let counts = (sections.i16().unwrap(), sections.i16().unwrap());
        if index == target {
            assert_eq!(counts, (3, 2), "section non-empty and fluid counts");
        }
        sections.paletted(false).unwrap();
        sections.paletted(true).unwrap();
    }
    sections.finish().unwrap();
    client.assert_healthy();
}

fn read_mask(reader: &mut Rd<'_>) -> u64 {
    // `ByteBufCodecs.BIT_SET` uses Java BitSet.toByteArray/valueOf, a
    // length-prefixed little-endian byte array. Overworld has 26 light bits.
    let bits = OVERWORLD_SECTIONS + 2;
    let length = usize::try_from(reader.varint().unwrap()).unwrap();
    assert!(
        length <= bits.div_ceil(8),
        "invalid overworld light mask length {length}"
    );
    let mut bytes = [0; 8];
    bytes[..length].copy_from_slice(reader.take(length).unwrap());
    let mask = u64::from_le_bytes(bytes);
    assert_eq!(mask >> bits, 0, "light mask includes out-of-range sections");
    mask
}

fn read_layers<'a>(reader: &mut Rd<'a>, mask: u64) -> Vec<&'a [u8]> {
    let count = reader.varint().unwrap();
    assert_eq!(
        count as u32,
        mask.count_ones(),
        "one light array per populated mask bit"
    );
    (0..count)
        .map(|_| {
            assert_eq!(reader.varint().unwrap(), 2048, "DataLayer byte length");
            reader.take(2048).unwrap()
        })
        .collect()
}

fn block_light(layer: &[u8], [x, y, z]: [usize; 3]) -> u8 {
    // `DataLayer.getIndex`: y << 8 | z << 4 | x. Lower nibble first.
    let index = (y << 8) | (z << 4) | x;
    (layer[index / 2] >> (4 * (index % 2))) & 0x0f
}

/// VANILLA: `Blocks.TORCH` emits 14, `BlockLightEngine` propagates through
/// adjacent air with cost 1, and `ClientboundLightUpdatePacketData` sends
/// the populated layers from `getMinLightSection` in increasing bit order.
/// EXPECT: a torch in a clear cell emits 14, its air neighbor is 13, and
/// the next is 12 in the block-light array independently of sky light.
/// DETECTS: no block-light propagation, wrong mask or packing, and wrong
/// attenuation in a chunk sent after the fixture edits.
#[tokio::test(start_paused = true)]
async fn torch_block_light_reaches_late_joiner_with_unit_attenuation() {
    let server = Server::start(Spec::survival()).await;
    server.fixture_block([3, 64, 3], "torch", &[]).await;
    server.tick(3).await;
    let client = server.join("View").await;
    assert_torch_light(&client);
}

/// VANILLA: `BlockItem.place` places the torch in a normal UseItemOn
/// interaction. Its emission drives `BlockLightEngine.checkNode` and the
/// same chunk pairing path as fixture torches. A later viewer should get
/// the placed state and each light layer without replaying the placement.
/// EXPECT: 14→13→12 in the late joiner's first chunk after player placement.
/// DETECTS: live lighting accepted for the first player but lost on pairing.
#[tokio::test(start_paused = true)]
async fn player_placed_torch_has_block_light_in_late_join_chunk() {
    let server = Server::start(Spec::survival()).await;
    let builder = server.join("Builder").await;
    server
        .fixture_inventory(&builder, &[(36, "torch", 1)])
        .await;
    builder.send(out::use_item_on(
        0,
        [3, 63, 3],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    let torch = vanilla::default_state("torch");
    server
        .until(&builder, 8, "placed torch at [3, 64, 3]", |state| {
            state.block([3, 64, 3]) == Some(torch)
        })
        .await;
    let viewer = server.join("Viewer").await;
    assert_torch_light(&viewer);
    builder.assert_healthy();
}

fn assert_torch_light(client: &Client) {
    assert_eq!(
        client.st().block([3, 64, 3]),
        Some(vanilla::default_state("torch"))
    );
    let payload = spawn_chunk(client);
    let mut chunk = Rd::new(&payload);
    read_sections(&mut chunk);
    assert_eq!(
        chunk.varint().unwrap(),
        0,
        "fixture chunk has no block entities"
    );
    let sky = read_mask(&mut chunk);
    let block = read_mask(&mut chunk);
    let empty_sky = read_mask(&mut chunk);
    let empty_block = read_mask(&mut chunk);
    assert_eq!(
        (sky & empty_sky, block & empty_block),
        (0, 0),
        "populated and empty masks are disjoint"
    );
    read_layers(&mut chunk, sky);
    let layers = read_layers(&mut chunk, block);
    chunk.finish().unwrap();

    let section = ((64 - OVERWORLD_MIN_Y) / 16) + 1;
    let bit = 1u64 << section;
    assert_ne!(
        block & bit,
        0,
        "torch's block-light section is absent from mask {block:#x}"
    );
    let layer = layers[(block & (bit - 1)).count_ones() as usize];
    let light = [3, 4, 5].map(|x| block_light(layer, [x, 0, 3]));
    assert_eq!(light, [14, 13, 12], "torch and two eastward air blocks");
    client.assert_healthy();
}
