//! Original light-update vectors for independent 26.3 reference codec checks.
use smolmc_chunks::light_update_layers;
use smolmc_world::ChunkPos;
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let nz_block = [0xcd_u8; 2048];
    let nz_block_b = [0xab_u8; 2048];
    let nz_sky = [0xff_u8; 2048];
    let zero = [0u8; 2048];
    let pos = ChunkPos { x: 0, z: 0 };
    let packets = [
        light_update_layers(pos, [], [(4, &nz_block[..]), (5, &zero[..])]),
        light_update_layers(
            pos,
            [(4, &nz_sky[..]), (3, &zero[..])],
            [(4, &nz_block_b[..]), (3, &zero[..])],
        ),
        light_update_layers(pos, [], [(4, &zero[..]), (5, &zero[..])]),
    ];
    let name = "ClientboundLightUpdatePacket";
    let mut out = io::stdout().lock();
    for packet in packets {
        out.write_all(&(name.len() as u16).to_be_bytes())?;
        out.write_all(name.as_bytes())?;
        out.write_all(&(packet.len() as u32).to_be_bytes())?;
        out.write_all(&packet)?;
    }
    Ok(())
}
