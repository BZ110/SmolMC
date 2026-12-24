//! Map saved data and the `ClientboundMapItemDataPacket` (0x34) emitter —
//! MAP-01.
//!
//! VANILLA SOURCES (paths relative to `unz/net/minecraft/`):
//! - `world/item/EmptyMapItem.java:20-41` `use`: consume the held empty map;
//!   when the stack empties, `MapItem.create(serverLevel, blockX, blockZ,
//!   (byte) 0, true, false)` → `applyNewSavedData` → `createNewSavedData`
//!   (`MapItem.java:45-74`) assigns `ServerLevel.getFreeMapId`
//!   (`ServerLevel.java:1536-1538`) = `MapIndex.getNextMapId`
//!   (`MapIndex.java:21-34`: starts at -1, pre-increments → the FIRST map of
//!   a fresh world is id 0); `ServerPlayerGameMode.useItem:353-368` puts the
//!   transformed stack (filled_map + `DataComponents.MAP_ID`,
//!   `MapItem.java:55`) in the hand.
//! - `world/level/saveddata/maps/MapItemSavedData.java`:
//!   - `createFresh:135-143`: size = 128 << scale; areaX = floor((originX +
//!     64) / size); centerX = areaX * size + size/2 - 64 (= areaX * 128 for
//!     scale 0); colors all zero; locked = false.
//!   - `HoldingPlayer` ctor `:500-508`: `dirtyData` starts over the FULL
//!     0..127 range + `dirtyDecorations`, `tick = 0`; `createPatch:510-524`
//!     copies `colors[startX + x + (startY + y) * 128]` → the first packet
//!     of a holder/frame viewer carries the whole 128x128 patch.
//!   - `nextUpdatePacket:526-546`: patch when `dirtyData`, decorations when
//!     `dirtyDecorations && tick++ % 5 == 0`, null when both null (not modelled
//!     — SmolMC emits the first packet only; a static world has no repaint
//!     source, which is the convergence invariant the witnesses assert).
//!   - Decoration geometry: `addDecoration:269-294` scaling = 1 << scale,
//!     xDelta = (float)(xPos - centerX) / scaling; `clampMapCoordinate:344-348`
//!     (<= -63 → -128, >= 63 → 127, else (byte)(int)((delta * 2.0F) + 0.5D));
//!     `calculateRotation:319-329` non-nether
//!     (byte)(int)((yRot < 0 ? yRot - 8 : yRot + 8) * 16.0 / 360.0);
//!     `MapDecoration.java:21-23` masks rot & 15; `isInsideMap:331-334` =
//!     |d| <= 63 inclusive; `calculateDecorationLocationAndType:296-307`
//!     drops non-PLAYER decorations outside the map.
//!   - `MapDecorationTypes.java:12-13`: PLAYER = registry index 0, FRAME = 1
//!     (raw ids on the wire; holder registry VAR_INT).
//!
//! Wire form (`network/protocol/game/ClientboundMapItemDataPacket.java:17-19`
//! and `MapId.java:21` + `MapDecoration.java:15` +
//! `MapItemSavedData.java:575-590`): mapId VAR_INT, scale BYTE, locked BOOL,
//! decorations optional (BOOL presence + VAR_INT count + per entry VAR_INT
//! type / BYTE x / BYTE y / BYTE rot / optional name), colorPatch (width BYTE
//! with 0 = absent, else height/startX/startY BYTEs + varint-length color
//! bytes). Harness id `play_cb::MAP_ITEM_DATA` = 0x34.
//!
//! Recipients: holder-self `ServerPlayer.synchronizeSpecialItemUpdates:829-841`
//! (holder only); frame path `ServerEntity.sendChanges:109-137` (every
//! registered frame holder, every player of the level, insertion order, no
//! tracking filter).

use smolmc_protocol_777::{components, login::Encoder, pvp::Item};

/// `MapItemSavedData` as far as MAP-01 models it: a fresh scale-0 unlocked
/// map. The color buffer stays all-zero (`new byte[16384]`,
/// `MapItemSavedData.java:94`); the terrain fill (`MapItem.update:76-201`)
/// is not modelled — the convergence witnesses only require that a static
/// world stops emitting, which the first-packet-only emitter satisfies.
#[derive(Clone, Copy, Debug)]
pub struct MapSavedData {
    pub scale: u8,
    pub locked: bool,
    pub center: [i64; 2],
}

impl MapSavedData {
    /// `MapItemSavedData.createFresh:135-143` for scale 0 at the player's
    /// block position (`EmptyMapItem.java:27` passes `player.getBlockX/Z`).
    pub fn fresh(pos: [f64; 3]) -> Self {
        let origin = [pos[0].floor() as i64, pos[2].floor() as i64];
        Self {
            scale: 0,
            locked: false,
            center: [center_for(origin[0]), center_for(origin[1])],
        }
    }
}

/// `createFresh:135-143`: size = 128 << scale; area = floor((origin + 64) /
/// size); center = area * size + size/2 - 64 (= area * 128 for scale 0).
fn center_for(origin: i64) -> i64 {
    let size = 128i64;
    let area = ((origin + 64) as f64 / size as f64).floor();
    (area as i64) * size + size / 2 - 64
}

/// One wire decoration entry (name always absent for server-added markers:
/// `addDecoration:269-294` passes `null`).
#[derive(Clone, Copy, Debug)]
pub struct Deco {
    pub kind: i32,
    pub x: i8,
    pub y: i8,
    pub rot: i8,
}

/// `clampMapCoordinate:344-348`: <= -63 → -128, >= 63 → 127, else Java
/// truncation of `(delta * 2.0F) + 0.5D`.
pub fn clamp_map_coordinate(delta: f32) -> i8 {
    if delta <= -63.0 {
        -128
    } else if delta >= 63.0 {
        127
    } else {
        let v = (delta * 2.0f32) as f64 + 0.5;
        v.trunc() as i32 as i8
    }
}

/// `calculateRotation:319-329` non-nether branch + the `MapDecoration` ctor's
/// `rot & 15` mask (`MapDecoration.java:21-23`).
pub fn decoration_rot(yaw: f64) -> i8 {
    let adjusted = if yaw < 0.0 { yaw - 8.0 } else { yaw + 8.0 };
    let v = (adjusted * 16.0 / 360.0).trunc() as i32;
    (v as i8) & 15
}

/// `isInsideMap:331-334`: inclusive |delta| <= 63 bound.
pub fn is_inside_map(delta: f32) -> bool {
    delta.abs() <= 63.0
}

/// `Direction.java:31` `data2d` / `get2DDataValue:183-185` from the legacy
/// 3D id (`Direction.LEGACY_ID_CODEC`, `ItemFrame.java:378`): SOUTH=3 → 0,
/// WEST=4 → 1, NORTH=2 → 2, EAST=5 → 3, DOWN/UP → -1.
pub fn data2d(legacy: i32) -> i32 {
    match legacy {
        3 => 0,
        4 => 1,
        2 => 2,
        5 => 3,
        _ => -1,
    }
}

/// The `map_id` component value of a stack (`MapItem.getSavedData:58-66`:
/// absent component → no saved data).
pub fn map_id_of(item: Item) -> Option<i32> {
    let bytes = item.patch()?.get(components::ty::MAP_ID)?;
    let mut r = crate::Reader::new(bytes);
    let id = r.varint().ok()?;
    r.finish().ok()?;
    Some(id)
}

/// A filled_map stack carrying `map_id` (`MapItem.java:55`).
pub fn filled_map_item(map_id: i32) -> Option<Item> {
    let mut value = Vec::new();
    smolmc_protocol_777::encode_varint(map_id, &mut value);
    let mut builder = components::Builder::new();
    builder.set(components::ty::MAP_ID, value).ok()?;
    let handle = components::intern(builder.build())?;
    Item::with_components(
        smolmc_protocol_777::items::item_id("minecraft:filled_map")?,
        1,
        0,
        handle,
    )
}

/// Encode one `ClientboundMapItemDataPacket` frame following the decoder
/// contract above exactly (whole-frame consumption is asserted by the
/// witnesses). `patch` selects the full first patch (fresh `HoldingPlayer`
/// ctor) vs a decoration-only resend (`width = 0` = absent,
/// `MapItemSavedData.java:577-590`).
fn packet(map_id: i32, data: &MapSavedData, decos: &[Deco], patch: bool) -> Vec<u8> {
    let mut out = Encoder::new(0x34);
    out.varint(map_id);
    out.byte(data.scale);
    out.boolean(data.locked);
    // The witnesses' first packets always carry the decoration list (fresh
    // `HoldingPlayer` ctor `dirtyDecorations`, tick 0 % 5 == 0); every
    // frame-path resend carries it too (`removeDecoration:258` re-dirties
    // on each fire).
    out.boolean(true);
    out.varint(decos.len() as i32);
    for d in decos {
        out.varint(d.kind);
        out.byte(d.x as u8);
        out.byte(d.y as u8);
        out.byte((d.rot & 15) as u8);
        out.boolean(false);
    }
    if patch {
        // Full first patch: width/height 128, start 0/0, 16384 zero colors.
        out.byte(128);
        out.byte(128);
        out.byte(0);
        out.byte(0);
        out.array(&vec![0u8; 128 * 128]);
    } else {
        out.byte(0);
    }
    out.finish()
}

/// The holder-self first packet: `[PLAYER (type 0)]` at the clamped holder
/// position with the formula rotation (`tickCarriedBy:190-193` adds the
/// marker while `trackingPosition`).
pub fn holder_packet(map_id: i32, data: &MapSavedData, pos: [f64; 3], yaw: f64) -> Vec<u8> {
    let scaling = (1i32 << data.scale) as f32;
    let dx = ((pos[0] - data.center[0] as f64) as f32) / scaling;
    let dz = ((pos[2] - data.center[1] as f64) as f32) / scaling;
    packet(
        map_id,
        data,
        &[Deco {
            kind: 0,
            x: clamp_map_coordinate(dx),
            y: clamp_map_coordinate(dz),
            rot: decoration_rot(yaw),
        }],
        true,
    )
}

/// The frame-path decoration for a placed map: `tickCarriedBy:205-221` adds
/// the FRAME marker (`addDecoration:216-217`, rotation
/// `get2DDataValue() * 90`); a non-PLAYER location outside the map is dropped
/// before storage (`calculateDecorationLocationAndType:305`).
pub fn frame_decos(data: &MapSavedData, frame_pos: [f64; 3], facing: Option<i32>) -> Vec<Deco> {
    let scaling = (1i32 << data.scale) as f32;
    let dx = ((frame_pos[0] - data.center[0] as f64) as f32) / scaling;
    let dz = ((frame_pos[2] - data.center[1] as f64) as f32) / scaling;
    if !is_inside_map(dx) || !is_inside_map(dz) {
        return Vec::new();
    }
    let dir2d = data2d(facing.unwrap_or(0));
    vec![Deco {
        kind: 1,
        x: clamp_map_coordinate(dx),
        y: clamp_map_coordinate(dz),
        rot: decoration_rot(dir2d as f64 * 90.0),
    }]
}

/// The frame-path packet for one level player (`ServerEntity.sendChanges:125-126`
/// → `getUpdatePacket`): fresh per-viewer `HoldingPlayer` → full first patch;
/// a framed map carries NO player markers (`tickCarriedBy:190-193`).
pub fn frame_packet(
    map_id: i32,
    data: &MapSavedData,
    frame_pos: [f64; 3],
    facing: Option<i32>,
) -> Vec<u8> {
    packet(map_id, data, &frame_decos(data, frame_pos, facing), true)
}

/// The frame-path resend (`nextUpdatePacket:526-546`): every fire
/// re-dirties decorations (`tickCarriedBy:179-181` removes the ticking
/// player's marker unconditionally → `removeDecoration:258`), so the list
/// rides along; colors never re-dirty once framed (`MapItem.update:192`
/// repaints HAND-slot copies, and a framed map is in no inventory), so the
/// patch is absent.
pub fn frame_resend_packet(
    map_id: i32,
    data: &MapSavedData,
    frame_pos: [f64; 3],
    facing: Option<i32>,
) -> Vec<u8> {
    packet(map_id, data, &frame_decos(data, frame_pos, facing), false)
}

/// A framed map registered for the resend stream (`ServerEntity.sendChanges:
/// 109-137` re-fires per registered frame holder).
#[derive(Clone, Copy, Debug)]
pub struct MapFrame {
    pub map_id: i32,
    pub pos: [f64; 3],
    pub facing: Option<i32>,
}
