//! Narrow protocol-777 PvP codecs. Provenance: docs/M3_PROTOCOL_EVIDENCE.md.
use crate::{ProtocolError as E, Reader, login::Encoder};

/// Generated built-in sound registry table (scripts/vanilla_likeness/derive_sound_ids.py
/// from the 26.3 datagen `registries.json`): name -> runtime id in bootstrap order.
#[path = "sound_ids.rs"]
pub mod sound_ids;

/// Sound-event holder for `ClientboundSoundPacket`/`ClientboundSoundEntityPacket`.
///
/// VANILLA: `SoundEvent.STREAM_CODEC = ByteBufCodecs.holder(Registries.SOUND_EVENT,
/// DIRECT_STREAM_CODEC)` (unz sounds/SoundEvent.java:22). The holder codec writes
/// `VarInt(runtimeId + 1)` for a REFERENCE holder and `VarInt 0` + inline value for
/// a DIRECT holder (unz network/codec/ByteBufCodecs.java:738-744). Built-in
/// `SoundEvents` are REFERENCE holders (unz sounds/SoundEvents.java:1952-1954
/// `Registry.register`), and `minecraft:sound_event` is not synchronized, so the
/// client resolves ids locally in the same bootstrap order (unz
/// resources/RegistryDataLoader.java:101). Unknown (non-vanilla) names keep the
/// inline DIRECT fallback: tag 0 + identifier + no fixed range (built-ins are
/// variable-range, `createVariableRangeEvent`).
fn write_sound_holder(o: &mut Encoder, name: &str) {
    match sound_ids::sound_event_id(name) {
        Some(id) => o.varint(id + 1),
        None => {
            o.varint(0);
            o.string(name);
            o.boolean(false);
        }
    }
}

/// Holder for the `/playsound` command path ONLY. Vanilla
/// `PlaySoundCommand.playSound` builds `Holder.direct(SoundEvent.
/// createVariableRangeEvent(id))` for ANY requested identifier
/// (unz server/commands/PlaySoundCommand.java:78) and sends it through
/// `ClientboundSoundPacket`, so the wire form is always DIRECT: `VarInt 0` +
/// inline identifier + no fixed range — even for built-in names. Gameplay
/// paths differ: `Level.playSound` wraps the built-in registry holder
/// (`BuiltInRegistries.SOUND_EVENT.wrapAsHolder`, unz world/level/Level.java
/// :370-372) which encodes as `VarInt(runtimeId + 1)` (see
/// [`write_sound_holder`]).
pub fn positioned_sound_direct(
    name: &str,
    position: [f64; 3],
    seed: i64,
    source: i32,
    volume: f32,
    pitch: f32,
) -> Vec<u8> {
    let mut o = Encoder::new(0x77);
    o.varint(0);
    o.string(name);
    o.boolean(false);
    o.varint(source);
    for v in position {
        o.raw(&((v * 8.) as i32).to_be_bytes());
    }
    o.raw(&volume.to_be_bytes());
    o.raw(&pitch.to_be_bytes());
    o.raw(&seed.to_be_bytes());
    o.finish()
}
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Attack(i32),
    Dig {
        pos: [i32; 3],
        face: u8,
        action: u8,
        sequence: i32,
    },
    Place {
        pos: [i32; 3],
        face: u8,
        hand: u8,
        cursor: [f32; 3],
        sequence: i32,
    },
    Punch,
    Select(u8),
    Swap,
    Drop {
        all: bool,
    },
    Close,
    CloseMenu(i32),
    Release,
    Click {
        state: i32,
        slot: i16,
        button: u8,
        kind: u8,
        /// Client-predicted slot contents (`changedSlots`), for the
        /// `RemoteSlot.receive` mirror seed (`handleContainerClick:2264-2270`).
        changed: Vec<(i16, Option<(i32, i32)>)>,
        /// Client-predicted cursor (`carriedItem`, `:2272`).
        carried: Option<(i32, i32)>,
    },
    MenuClick {
        window: i32,
        state: i32,
        slot: i16,
        button: u8,
        kind: u8,
        changed: Vec<(i16, Option<(i32, i32)>)>,
        carried: Option<(i32, i32)>,
    },
    PlaceRecipe {
        window: i32,
        recipe: i32,
        max: bool,
    },
    /// `ServerboundRecipeBookChangeSettingsPacket`: the `RecipeBookType`
    /// varint plus the open/filtering flags (`handleRecipeBookChangeSettings`
    /// `ServerGamePacketListenerImpl.java:594-604`).
    RecipeBookSettings {
        book: i32,
        open: bool,
        filtering: bool,
    },
    /// `ServerboundSeenRecipePacket`: the display id whose highlight is
    /// cleared (`handleSeenRecipePacket` `:584-592`).
    RecipeBookSeen(i32),
    Respawn,
    ClientCommand,
    CreativeSlot {
        slot: i16,
        item: Option<Item>,
    },
    Interact {
        entity: i32,
        hand: u8,
        location: [f64; 3],
    },
    Use {
        hand: u8,
        sequence: i32,
        rotation: [f32; 2],
    },
    /// `ServerboundPlayerActionPacket.Action.STAB` (piercing weapons).
    Stab,
    /// `ServerboundMoveVehiclePacket`: PositionAndRotation then onGround.
    MoveVehicle {
        pos: [f64; 3],
        yaw: f32,
        pitch: f32,
        on_ground: bool,
    },
    /// `ServerboundSignUpdatePacket`: BlockPos, four lines (each
    /// `stringUtf8(384)`, fixed-size list — no length prefix), then the
    /// `SignTextSlot` id varint (BACK 0 / FRONT 1).
    SignUpdate {
        pos: [i32; 3],
        lines: [String; 4],
        slot: u8,
    },
    /// `ServerboundEditBookPacket`: raw inventory slot, the page list and
    /// the optional title. Pages are validated and consumed but not
    /// carried — SmolMC stacks carry no book-content components, so the
    /// item-id transmute is the full observable (BOK-02/03;
    /// `handleEditBook`:1108-1127).
    EditBook {
        slot: i32,
        title: Option<String>,
    },
}
fn bounded(r: &mut Reader<'_>, max: i32) -> Result<i32, E> {
    let n = r.varint()?;
    if (0..=max).contains(&n) {
        Ok(n)
    } else {
        Err(E::InvalidLength)
    }
}
fn finite(r: &mut Reader<'_>) -> Result<f32, E> {
    let v = f32::from_be_bytes(r.take(4)?.try_into().unwrap());
    if v.is_finite() {
        Ok(v)
    } else {
        Err(E::UnexpectedPacket)
    }
}
/// `HashedStack` decode: bounded, and the prediction is CAPTURED
/// (item id, count) for the `RemoteSlot.receive` mirror (CUR-01;
/// `RemoteSlot.java:44-47`). The patch-map/set payloads stay consumed.
fn hashed(r: &mut Reader<'_>) -> Result<Option<(i32, i32)>, E> {
    if r.boolean()? {
        let item = bounded(r, 65535)?;
        let count = bounded(r, 99)?;
        let n = bounded(r, 256)?;
        for _ in 0..n {
            bounded(r, 65535)?;
            r.take(4)?;
        }
        let n = bounded(r, 256)?;
        for _ in 0..n {
            bounded(r, 65535)?;
        }
        return Ok(Some((item, count)));
    }
    Ok(None)
}
pub fn decode(bytes: &[u8]) -> Result<Option<Action>, E> {
    let mut r = Reader::new(bytes);
    let id = r.varint()?;
    let a = match id {
        1 => Action::Attack(bounded(&mut r, i32::MAX)?),
        0x2e => Action::Punch,
        0x22 => {
            // `ServerboundMoveVehiclePacket`: three doubles, two floats,
            // the onGround boolean.
            let pos = [
                f64::from_be_bytes(r.take(8)?.try_into().unwrap()),
                f64::from_be_bytes(r.take(8)?.try_into().unwrap()),
                f64::from_be_bytes(r.take(8)?.try_into().unwrap()),
            ];
            let yaw = f32::from_be_bytes(r.take(4)?.try_into().unwrap());
            let pitch = f32::from_be_bytes(r.take(4)?.try_into().unwrap());
            let on_ground = r.boolean()?;
            Action::MoveVehicle {
                pos,
                yaw,
                pitch,
                on_ground,
            }
        }
        0x36 => {
            let v = i16::from_be_bytes(r.take(2)?.try_into().unwrap());
            // `handleSetCarriedItem` logs and ignores a slot outside 0..9.
            if !(0..9).contains(&v) {
                r.finish()?;
                return Ok(None);
            }
            Action::Select(v as u8)
        }
        0x0c => match bounded(&mut r, 2)? {
            0 => Action::Respawn,
            _ => Action::ClientCommand,
        },
        0x39 => {
            let slot = i16::from_be_bytes(r.take(2)?.try_into().unwrap());
            let count = r.varint()?;
            let item = if count <= 0 {
                Some(Item::Empty)
            } else {
                let item_id = bounded(&mut r, i32::MAX)?;
                let added = bounded(&mut r, 256)?;
                let removed = bounded(&mut r, 256)?;
                // `DataComponentPatch.DELIMITED_STREAM_CODEC`: each value is
                // length-prefixed. Values SmolMC cannot validate make the
                // whole stack unsupported (the slot is resynced).
                let mut supported = true;
                let mut damage = None;
                let mut patch = crate::components::Builder::new();
                for _ in 0..added {
                    let component = bounded(&mut r, i32::MAX)?;
                    let len = bounded(&mut r, i32::MAX)? as usize;
                    let payload = r.take(len)?;
                    if component == crate::items::DAMAGE_COMPONENT && damage.is_none() {
                        let mut value = Reader::new(payload);
                        damage = Some(bounded(&mut value, u16::MAX as i32)? as u16);
                        value.finish()?;
                    } else if supported {
                        supported = u16::try_from(component).is_ok_and(|t| {
                            patch.get(t).is_none() && patch.set(t, payload.to_vec()).is_ok()
                        });
                    }
                }
                for _ in 0..removed {
                    let component = bounded(&mut r, i32::MAX)?;
                    if supported {
                        supported = u16::try_from(component)
                            .is_ok_and(|t| patch.get(t).is_none() && patch.remove(t).is_ok());
                    }
                }
                let handle = if supported {
                    crate::components::intern(patch.build())
                } else {
                    None
                };
                handle.and_then(|handle| {
                    u8::try_from(count).ok().and_then(|count| {
                        Item::with_components(item_id, count, damage.unwrap_or_default(), handle)
                    })
                })
            };
            Action::CreativeSlot { slot, item }
        }
        0x13 => match bounded(&mut r, i32::MAX)? {
            0 => Action::Close,
            window => Action::CloseMenu(window),
        },
        0x27 => Action::PlaceRecipe {
            window: bounded(&mut r, i32::MAX)?,
            recipe: bounded(&mut r, i32::MAX)?,
            max: r.boolean()?,
        },
        0x12 => {
            let window = bounded(&mut r, i32::MAX)?;
            let state = bounded(&mut r, i32::MAX)?;
            let slot = i16::from_be_bytes(r.take(2)?.try_into().unwrap());
            let button = r.byte()?;
            let kind = bounded(&mut r, 6)? as u8;
            let n = bounded(&mut r, 128)?;
            let mut changed = Vec::with_capacity(n as usize);
            for _ in 0..n {
                let s = i16::from_be_bytes(r.take(2)?.try_into().unwrap());
                changed.push((s, hashed(&mut r)?));
            }
            let carried = hashed(&mut r)?;
            if window == 0 {
                Action::Click {
                    state,
                    slot,
                    button,
                    kind,
                    changed,
                    carried,
                }
            } else {
                Action::MenuClick {
                    window,
                    state,
                    slot,
                    button,
                    kind,
                    changed,
                    carried,
                }
            }
        }
        0x1a => {
            let entity = bounded(&mut r, i32::MAX)?;
            let hand = bounded(&mut r, 1)? as u8;
            let location = read_lp(&mut r)?;
            r.boolean()?;
            Action::Interact {
                entity,
                hand,
                location,
            }
        }
        0x42 => {
            // `InteractionHand.STREAM_CODEC` BY_ID uses
            // `OutOfBoundsStrategy.ZERO`: out-of-range hands coerce to
            // MAIN_HAND instead of faulting.
            let hand = {
                let h = r.varint()?;
                if (0..=1).contains(&h) { h } else { 0 }
            } as u8;
            let pos =
                crate::play::unpack_block_pos(u64::from_be_bytes(r.take(8)?.try_into().unwrap()));
            // `BlockHitResult` decodes `Direction.BY_3D_DATA` via
            // `Mth.floorMod(idx, 6)`: any signed VarInt face wraps instead
            // of faulting (`-1` -> EAST).
            let face = r.varint()?.rem_euclid(6) as u8;
            let mut cursor = [0.0f32; 3];
            for v in &mut cursor {
                *v = finite(&mut r)?;
                if !(-0.001..=1.001).contains(v) {
                    return Err(E::UnexpectedPacket);
                }
            }
            r.boolean()?;
            r.boolean()?;
            let sequence = bounded(&mut r, i32::MAX)?;
            Action::Place {
                pos,
                face,
                hand,
                cursor,
                sequence,
            }
        }
        0x43 => {
            let hand = bounded(&mut r, 1)? as u8;
            let sequence = bounded(&mut r, i32::MAX)?;
            let rotation = [finite(&mut r)?, finite(&mut r)?];
            Action::Use {
                hand,
                sequence,
                rotation,
            }
        }
        0x29 => {
            let action = bounded(&mut r, 8)?;
            let pos =
                crate::play::unpack_block_pos(u64::from_be_bytes(r.take(8)?.try_into().unwrap()));
            // `Direction.from3DDataValue` indexes `BY_3D_DATA[abs(data % 6)]`
            // and the handler has no face gate: any byte wraps.
            let face = r.byte()? % 6;
            let sequence = bounded(&mut r, i32::MAX)?;
            match action {
                0..=3 => Action::Dig {
                    pos,
                    face,
                    action: action as u8,
                    sequence,
                },
                7 => Action::Swap,
                4 | 5 => Action::Drop { all: action == 4 },
                6 => Action::Release,
                8 => Action::Stab,
                _ => return Ok(None),
            }
        }
        0x3e => {
            // `ServerboundSignUpdatePacket.STREAM_CODEC`
            // (`ServerboundSignUpdatePacket.java:15`): BlockPos, then
            // `stringUtf8(384).apply(fixedSizeList(4))` — exactly four
            // varint-length-prefixed UTF-8 strings, no list length
            // (`ByteBufCodecs.java:565`), then the `SignTextSlot`
            // id-mapper varint (`SignTextSlot.java:17`). An out-of-range
            // slot faults the codec (unknown IdMapper id), as in vanilla.
            let pos =
                crate::play::unpack_block_pos(u64::from_be_bytes(r.take(8)?.try_into().unwrap()));
            let mut lines = std::array::from_fn(|_| String::new());
            for line in &mut lines {
                *line = r.string(384)?.to_owned();
            }
            let slot = bounded(&mut r, 1)? as u8;
            Action::SignUpdate { pos, lines, slot }
        }
        0x18 => {
            // `ServerboundEditBookPacket.STREAM_CODEC`
            // (`ServerboundEditBookPacket.java:12-26`): VAR_INT slot (any
            // int — the handler's gate, not the codec, rejects out-of-range
            // slots), `stringUtf8(1024).apply(list(100))` pages (VarInt
            // count then each length-prefixed UTF-8; an over-large count
            // faults the codec as in vanilla), then the optional
            // `stringUtf8(32)` title (present flag + string iff present;
            // `ByteBufCodecs.java:441-457`).
            let slot = r.varint()?;
            let pages = bounded(&mut r, 100)?;
            for _ in 0..pages {
                r.string(1024)?;
            }
            let title = if r.boolean()? {
                Some(r.string(32)?.to_owned())
            } else {
                None
            };
            Action::EditBook { slot, title }
        }
        0x2f => Action::RecipeBookSettings {
            book: bounded(&mut r, i32::MAX)?,
            open: r.boolean()?,
            filtering: r.boolean()?,
        },
        0x30 => Action::RecipeBookSeen(bounded(&mut r, i32::MAX)?),
        _ => return Ok(None),
    };
    r.finish()?;
    Ok(Some(a))
}
// LP vector has two little-endian low bytes and a big-endian high u32.
pub fn read_lp(r: &mut Reader<'_>) -> Result<[f64; 3], E> {
    let low = r.byte()?;
    if low == 0 {
        return Ok([0.; 3]);
    }
    let mid = r.byte()?;
    let hi = u32::from_be_bytes(r.take(4)?.try_into().unwrap());
    let bits = (hi as u64) << 16 | (mid as u64) << 8 | low as u64;
    let mut scale = (low & 3) as u64;
    if low & 4 != 0 {
        scale |= (r.varint()? as u32 as u64) << 2;
    }
    let mut v = [0.; 3];
    for (i, shift) in [3, 18, 33].into_iter().enumerate() {
        v[i] = (((bits >> shift) & 32767).min(32766) as f64 * 2. / 32766. - 1.) * scale as f64;
    }
    Ok(v)
}
pub fn write_lp(out: &mut Encoder, v: [f64; 3]) {
    let max = v.iter().map(|x| x.abs()).fold(0., f64::max);
    if max < 1. / 32766. {
        out.byte(0);
        return;
    }
    let scale = max.ceil() as u64;
    let mut bits = scale & 3;
    if scale > 3 {
        bits |= 4;
    }
    for (i, shift) in [3, 18, 33].into_iter().enumerate() {
        let q = ((v[i] / scale as f64 * 0.5 + 0.5) * 32766.).round() as u64;
        bits |= q << shift;
    }
    out.byte(bits as u8);
    out.byte((bits >> 8) as u8);
    out.raw(&((bits >> 16) as u32).to_be_bytes());
    if scale > 3 {
        out.varint((scale >> 2) as i32);
    }
}
pub use crate::items::{Item, stack};
pub fn inventory(state: i32, slots: &[Item; 46], cursor: Item) -> Vec<u8> {
    menu_contents(0, state, slots, cursor)
}
pub fn menu_contents(window: i32, state: i32, slots: &[Item], cursor: Item) -> Vec<u8> {
    let mut o = Encoder::new(0x12);
    o.varint(window);
    o.varint(state);
    o.varint(slots.len() as i32);
    for item in slots {
        stack(&mut o, *item);
    }
    stack(&mut o, cursor);
    o.finish()
}

/// `ClientboundSetCursorItemPacket` (0x62): a single OPTIONAL `ItemStack`
/// (`ClientboundSetCursorItemPacket.java:9-21`, `ItemStack.java:143-168` —
/// empty encodes as one VarInt 0). No stateId and no increment
/// (`ServerPlayer.java:350-353` is the sole send site). CUR-01.
pub fn set_cursor_item(item: Item) -> Vec<u8> {
    let mut o = Encoder::new(0x62);
    stack(&mut o, item);
    o.finish()
}

/// `ClientboundContainerSetSlotPacket` (0x14): window, stateId VarInt,
/// slot Short, OPTIONAL stack (`ClientboundContainerSetSlotPacket.java:26-35`).
/// Each diff emission increments the menu stateId
/// (`ServerPlayer.java:345-348`). CUR-01.
pub fn container_set_slot(window: i32, state: i32, slot: i16, item: Item) -> Vec<u8> {
    let mut o = Encoder::new(0x14);
    o.varint(window);
    o.varint(state);
    o.raw(&(slot as u16).to_be_bytes());
    stack(&mut o, item);
    o.finish()
}
pub fn open_chest(window: i32) -> Vec<u8> {
    open_menu(window, 2, b"Chest")
}
pub fn open_double_chest(window: i32) -> Vec<u8> {
    open_menu(window, 5, b"Large Chest")
}
pub fn open_crafting_table(window: i32) -> Vec<u8> {
    open_menu(window, 12, b"Crafting")
}
pub fn open_furnace(window: i32) -> Vec<u8> {
    open_menu(window, 14, b"Furnace")
}
pub fn open_blast_furnace(window: i32) -> Vec<u8> {
    open_menu(window, 10, b"Blast Furnace")
}
pub fn open_smoker(window: i32) -> Vec<u8> {
    open_menu(window, 22, b"Smoker")
}
pub fn open_brewing_stand(window: i32) -> Vec<u8> {
    open_menu(window, 11, b"Brewing Stand")
}
pub fn menu_property(window: i32, property: i16, value: i16) -> Vec<u8> {
    let mut out = Encoder::new(0x13);
    out.varint(window);
    out.raw(&property.to_be_bytes());
    out.raw(&value.to_be_bytes());
    out.finish()
}
fn open_menu(window: i32, kind: i32, title: &[u8]) -> Vec<u8> {
    let mut out = Encoder::new(0x3c);
    out.varint(window);
    out.varint(kind);
    out.byte(8); // anonymous NBT string component with an ASCII title
    out.raw(&(title.len() as u16).to_be_bytes());
    out.raw(title);
    out.finish()
}
pub fn close_menu(window: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x11);
    out.varint(window);
    out.finish()
}
pub fn equipment(id: i32, main: Item, off: Item) -> Vec<u8> {
    let mut o = Encoder::new(0x68);
    o.varint(id);
    o.byte(128);
    stack(&mut o, main);
    o.byte(1);
    stack(&mut o, off);
    o.finish()
}
/// `ClientboundSetEquipmentPacket` for a single slot (`EquipmentSlot`
/// ordinal: BODY = 6) — used for wolf/horse armor wear updates.
pub fn equipment_slot(id: i32, slot: u8, item: Item) -> Vec<u8> {
    let mut o = Encoder::new(0x68);
    o.varint(id);
    o.byte(slot);
    stack(&mut o, item);
    o.finish()
}
pub fn swing(id: i32, hand: u8) -> Vec<u8> {
    let mut o = Encoder::new(0x7b);
    o.varint(id);
    o.varint(hand as i32);
    o.varint(1);
    o.varint(6);
    o.finish()
}
pub const ENTITY_ARMOR_STAND: i32 = 5;
pub const ENTITY_ARROW: i32 = 6;
/// `EntityTypes.FIREWORK_ROCKET` (index 54).
pub const ENTITY_FIREWORK_ROCKET: i32 = 54;
/// `EntityTypes.SPECTRAL_ARROW` (index 126): spectral arrows carry their
/// own entity type (tipped arrows do not — they spawn `ENTITY_ARROW`).
pub const ENTITY_SPECTRAL_ARROW: i32 = 126;
/// `EntityTypes.GLOW_ITEM_FRAME` (registry order: index 61).
pub const ENTITY_GLOW_ITEM_FRAME: i32 = 61;
/// `EntityTypes.ITEM_FRAME` (index 74).
pub const ENTITY_ITEM_FRAME: i32 = 74;
/// `EntityTypes.LEASH_KNOT` (index 77).
pub const ENTITY_LEASH_KNOT: i32 = 77;
/// `EntityTypes.PAINTING` (index 94).
pub const ENTITY_PAINTING: i32 = 94;
/// `EntityTypes.MINECART` (index 86).
pub const ENTITY_MINECART: i32 = 86;
/// `EntityTypes.OAK_BOAT` (index 90).
pub const ENTITY_OAK_BOAT: i32 = 90;
/// `minecraft:trident` network id (harness `ENTITY_TYPES` index 139).
pub const ENTITY_TRIDENT: i32 = 139;
/// `minecraft:wind_charge` network id (harness `ENTITY_TYPES` index 147).
pub const ENTITY_WIND_CHARGE: i32 = 147;
/// `EntityType` registry indices for the player death drops — generated,
/// consistent across `vanilla_likeness::generated::ids::ENTITY_TYPES` and
/// `commands::registries::ENTITY_TYPES` (both list item at 72 and
/// experience_orb at 50).
pub const ENTITY_ITEM: i32 = 72;
pub const ENTITY_EXPERIENCE_ORB: i32 = 50;
pub const ENTITY_COW: i32 = 30;
pub const ENTITY_CREEPER: i32 = 32;
pub const ENTITY_EGG: i32 = 40;
pub const ENTITY_ENDER_PEARL: i32 = 45;
pub const ENTITY_FALLING_BLOCK: i32 = 52;
pub const ENTITY_FIREBALL: i32 = 53;
pub const ENTITY_PIG: i32 = 101;
pub const ENTITY_SPLASH_POTION: i32 = 108;
/// `area_effect_cloud` — generated ENTITY_TYPES index (verified against
/// `vanilla_likeness::generated::ids`).
pub const ENTITY_AREA_EFFECT_CLOUD: i32 = 3;
/// `lingering_potion` — generated ENTITY_TYPES index.
pub const ENTITY_LINGERING_POTION: i32 = 109;
/// `dragon_fireball` — generated ENTITY_TYPES index.
pub const ENTITY_DRAGON_FIREBALL: i32 = 38;
/// `breeze_wind_charge` — generated ENTITY_TYPES index.
pub const ENTITY_BREEZE_WIND_CHARGE: i32 = 18;
/// `shulker_bullet` — generated ENTITY_TYPES index.
pub const ENTITY_SHULKER_BULLET: i32 = 116;
/// `llama` — generated ENTITY_TYPES index.
pub const ENTITY_LLAMA: i32 = 79;
/// `llama_spit` — generated ENTITY_TYPES index.
pub const ENTITY_LLAMA_SPIT: i32 = 80;
/// `shulker` — generated ENTITY_TYPES index.
pub const ENTITY_SHULKER: i32 = 115;
/// `goat` — generated ENTITY_TYPES index.
pub const ENTITY_GOAT: i32 = 63;
/// `bee` — generated ENTITY_TYPES index.
pub const ENTITY_BEE: i32 = 11;
/// `axolotl` — generated ENTITY_TYPES index.
pub const ENTITY_AXOLOTL: i32 = 7;
/// `dolphin` — generated ENTITY_TYPES index.
pub const ENTITY_DOLPHIN: i32 = 36;
/// `warden` — generated ENTITY_TYPES index.
pub const ENTITY_WARDEN: i32 = 146;
/// `block_display` — generated ENTITY_TYPES index.
pub const ENTITY_BLOCK_DISPLAY: i32 = 15;
/// `item_display` — generated ENTITY_TYPES index.
pub const ENTITY_ITEM_DISPLAY: i32 = 73;
/// `text_display` — generated ENTITY_TYPES index.
pub const ENTITY_TEXT_DISPLAY: i32 = 135;
/// `marker` — generated ENTITY_TYPES index. Markers are never sent to
/// clients (`Marker.getAddEntityPacket` throws) but `getEntityOrPart`
/// resolves them by id.
pub const ENTITY_MARKER: i32 = 85;
/// `interaction` — generated ENTITY_TYPES index.
pub const ENTITY_INTERACTION: i32 = 70;
/// `end_crystal` — generated ENTITY_TYPES index.
pub const ENTITY_END_CRYSTAL: i32 = 46;
/// `ParticleTypes.CRIT` — generated PARTICLE_TYPES index.
pub const PARTICLE_CRIT: i32 = 13;
pub const ENTITY_SHEEP: i32 = 114;
pub const ENTITY_SKELETON: i32 = 118;
pub const ENTITY_SMALL_FIREBALL: i32 = 121;
pub const ENTITY_SNOWBALL: i32 = 123;
pub const ENTITY_TNT: i32 = 136;
pub const ENTITY_ZOMBIE: i32 = 154;
/// `EntityTypes.HUSK` (generated ENTITY_TYPES index 68).
pub const ENTITY_HUSK: i32 = 68;
/// `EntityTypes.GUARDIAN` (generated ENTITY_TYPES index 64).
pub const ENTITY_GUARDIAN: i32 = 64;
/// `EntityTypes.IRON_GOLEM` (generated ENTITY_TYPES index 71).
pub const ENTITY_IRON_GOLEM: i32 = 71;
/// `EntityTypes.DROWNED` (generated ENTITY_TYPES index 39).
pub const ENTITY_DROWNED: i32 = 39;
/// `EntityTypes.WOLF` (generated ENTITY_TYPES index 152).
pub const ENTITY_WOLF: i32 = 152;
/// `EntityTypes.WITHER_SKULL` (generated ENTITY_TYPES index 151).
pub const ENTITY_WITHER_SKULL: i32 = 151;
/// `EntityTypes.EVOKER` (generated ENTITY_TYPES index 47).
pub const ENTITY_EVOKER: i32 = 47;
/// `EntityTypes.EVOKER_FANGS` (generated ENTITY_TYPES index 48).
pub const ENTITY_EVOKER_FANGS: i32 = 48;
/// `EntityTypes.ELDER_GUARDIAN` (generated ENTITY_TYPES index 41).
pub const ENTITY_ELDER_GUARDIAN: i32 = 41;
/// `EntityTypes.CHICKEN` (generated ENTITY_TYPES index 26).
pub const ENTITY_CHICKEN: i32 = 26;
/// `EntityTypes.WITHER` (generated ENTITY_TYPES index 149).
pub const ENTITY_WITHER: i32 = 149;
/// `EntityTypes.WITCH` (generated ENTITY_TYPES index 148).
pub const ENTITY_WITCH: i32 = 148;
/// `EntityTypes.SULFUR_CUBE` (generated ENTITY_TYPES index 133).
pub const ENTITY_SULFUR_CUBE: i32 = 133;
/// `EntityTypes.HORSE` (generated ENTITY_TYPES index 67).
pub const ENTITY_HORSE: i32 = 67;
/// `EntityTypes.NAUTILUS` (generated ENTITY_TYPES index 89).
pub const ENTITY_NAUTILUS: i32 = 89;
/// `EntityTypes.ENDER_DRAGON` (generated ENTITY_TYPES index 44).
pub const ENTITY_ENDER_DRAGON: i32 = 44;
/// `EntityTypes.STRAY` (generated ENTITY_TYPES index 131).
pub const ENTITY_STRAY: i32 = 131;
/// `EntityTypes.STRIDER` (generated ENTITY_TYPES index 132).
pub const ENTITY_STRIDER: i32 = 132;
pub const ENTITY_VINDICATOR: i32 = 144;
/// `minecraft:blaze` network id (harness `ENTITY_TYPES` index 14).
pub const ENTITY_BLAZE: i32 = 14;
/// `minecraft:wither_skeleton` network id (harness `ENTITY_TYPES` index 150).
pub const ENTITY_WITHER_SKELETON: i32 = 150;
pub const ENTITY_FISHING_BOBBER: i32 = 160;
/// `EntityTypes.PARROT` (generated ENTITY_TYPES index 99, verified against
/// `vanilla_likeness::generated::ids::ENTITY_TYPES`).
pub const ENTITY_PARROT: i32 = 99;

pub const EFFECT_SPEED: i32 = 0;
pub const EFFECT_SLOWNESS: i32 = 1;
pub const EFFECT_HASTE: i32 = 2;
pub const EFFECT_STRENGTH: i32 = 4;
pub const EFFECT_INSTANT_HEALTH: i32 = 5;
pub const EFFECT_INSTANT_DAMAGE: i32 = 6;
pub const EFFECT_JUMP_BOOST: i32 = 7;
pub const EFFECT_REGENERATION: i32 = 9;
pub const EFFECT_RESISTANCE: i32 = 10;
pub const EFFECT_FIRE_RESISTANCE: i32 = 11;
pub const EFFECT_WATER_BREATHING: i32 = 12;
pub const EFFECT_INVISIBILITY: i32 = 13;
pub const EFFECT_NIGHT_VISION: i32 = 15;
pub const EFFECT_HUNGER: i32 = 16;
pub const EFFECT_WEAKNESS: i32 = 17;
pub const EFFECT_POISON: i32 = 18;
pub const EFFECT_WITHER: i32 = 19;
pub const EFFECT_ABSORPTION: i32 = 21;
pub const EFFECT_SATURATION: i32 = 22;

pub fn health(value: f32) -> Vec<u8> {
    health_full(value, 20, 5.)
}
pub fn health_full(value: f32, food: i32, saturation: f32) -> Vec<u8> {
    let mut o = Encoder::new(0x6a);
    o.raw(&value.to_be_bytes());
    o.varint(food);
    o.raw(&saturation.to_be_bytes());
    o.finish()
}
pub fn metadata(id: i32, value: f32) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(9);
    o.varint(3);
    o.raw(&value.to_be_bytes());
    o.byte(255);
    o.finish()
}
/// `LivingEntity.DATA_EFFECT_PARTICLES` (index 10, `PARTICLES`) as
/// `entity_effect` colour particles, and `DATA_EFFECT_AMBIENCE_ID`
/// (index 11, BOOLEAN): `LivingEntity.updateSynchronizedMobEffectParticles`
/// (`LivingEntity.java:935-940`) sets both — index 11 from
/// `areAllEffectsAmbient` (`LivingEntity.java:1001-1015`: true when every
/// active effect is invisible or ambient; an empty set is true, but the
/// empty branch of `updateInvisibilityStatus` does not refresh index 11).
pub fn effect_particles(id: i32, colors: &[u32], ambient: bool) -> Vec<u8> {
    /// `ParticleTypes.ENTITY_EFFECT` registry id.
    const ENTITY_EFFECT: i32 = 28;
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(10);
    o.varint(17);
    o.varint(colors.len() as i32);
    for color in colors {
        o.varint(ENTITY_EFFECT);
        o.raw(&color.to_be_bytes());
    }
    o.byte(11);
    o.varint(8);
    o.boolean(ambient);
    o.byte(255);
    o.finish()
}
pub fn entity_shared_flags(id: i32, flags: u8) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(0);
    o.varint(0);
    o.byte(flags);
    o.byte(255);
    o.finish()
}
pub fn entity_air_supply(id: i32, air: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(1);
    o.varint(1);
    o.varint(air);
    o.byte(255);
    o.finish()
}
/// INT metadata entry at an arbitrary index (`Entity.ticksFrozen` is index
/// 7; serializer 1 = `EntityDataSerializers.INT`).
pub fn entity_data_int(id: i32, index: u8, value: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(index);
    o.varint(1);
    o.varint(value);
    o.byte(255);
    o.finish()
}
/// BYTE metadata entry at an arbitrary index (serializer 0):
/// `AbstractArrow.ID_FLAGS` (index 8, critical bit 0) is the user.
pub fn entity_data_byte(id: i32, index: u8, value: u8) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(index);
    o.varint(0);
    o.byte(value);
    o.byte(255);
    o.finish()
}
/// BOOLEAN metadata entry at an arbitrary index (serializer 8,
/// `EntityDataSerializers.BOOLEAN`): `AbstractArrow.IN_GROUND` (index 10,
/// set by `onHitBlock`) is the user.
pub fn entity_data_bool(id: i32, index: u8, value: bool) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(index);
    o.varint(8);
    o.byte(u8::from(value));
    o.byte(255);
    o.finish()
}
/// ITEM_STACK metadata entry at an arbitrary index (serializer 7,
/// `EntityDataSerializers.ITEM_STACK`): `ItemEntity.DATA_ITEM` (index 8,
/// the dropped stack) is the user.
pub fn entity_data_stack(id: i32, index: u8, item: Item) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(index);
    o.varint(7);
    stack(&mut o, item);
    o.byte(255);
    o.finish()
}
/// `ClientboundGameEventPacket` (0x27): byte event id + float param
/// (`PLAY_ARROW_HIT_SOUND` = 6).
pub fn game_event(event: u8, param: f32) -> Vec<u8> {
    let mut o = Encoder::new(0x27);
    o.byte(event);
    o.raw(&param.to_be_bytes());
    o.finish()
}
/// Arbitrary-index FLOAT entity data (serializer 3): `VehicleEntity`
/// `DATA_ID_DAMAGE` (index 10) and `AreaEffectCloud.DATA_RADIUS` (index 8).
pub fn metadata_float_at(id: i32, index: u8, value: f32) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(index);
    o.varint(3);
    o.raw(&value.to_be_bytes());
    o.byte(255);
    o.finish()
}
/// `ClientboundSetPassengersPacket`: varint vehicle + varint array of
/// passenger ids (an empty list ejects the rider client-side).
pub fn set_passengers(vehicle: i32, passengers: &[i32]) -> Vec<u8> {
    let mut o = Encoder::new(0x6d);
    o.varint(vehicle);
    o.varint(passengers.len() as i32);
    for &p in passengers {
        o.varint(p);
    }
    o.finish()
}
pub fn player_absorption(id: i32, amount: f32) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(17);
    o.varint(3);
    o.raw(&amount.to_be_bytes());
    o.byte(255);
    o.finish()
}
pub fn creeper_meta(id: i32, swell_dir: i32, powered: bool, ignited: bool) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(16);
    o.varint(1);
    o.varint(swell_dir);
    o.byte(17);
    o.varint(8);
    o.boolean(powered);
    o.byte(18);
    o.varint(8);
    o.boolean(ignited);
    o.byte(255);
    o.finish()
}
pub fn fishing_hook_meta(id: i32, hooked_plus_one: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(8);
    o.varint(1);
    o.varint(hooked_plus_one);
    o.byte(255);
    o.finish()
}
pub fn throwable_item_meta(id: i32, item: Item) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(8);
    o.varint(7);
    stack(&mut o, item);
    o.byte(255);
    o.finish()
}
pub fn living_flags(id: i32, flags: u8) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(8);
    o.varint(0);
    o.byte(flags);
    o.byte(255);
    o.finish()
}
pub fn mob_aggressive(id: i32, aggressive: bool) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(15);
    o.varint(0);
    o.byte(if aggressive { 4 } else { 0 });
    o.byte(255);
    o.finish()
}
/// Sheep's protocol-777 byte metadata. Its low nibble is the DyeColor ID.
pub fn sheep_coat(id: i32, color: u8, shorn: bool) -> Vec<u8> {
    let mut out = Encoder::new(0x65);
    out.varint(id);
    out.byte(18);
    out.varint(0);
    out.byte((color & 15) | (u8::from(shorn) << 4));
    out.byte(255);
    out.finish()
}
pub fn tnt_fuse(id: i32, fuse: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x65);
    o.varint(id);
    o.byte(8);
    o.varint(1);
    o.varint(fuse);
    o.byte(255);
    o.finish()
}
pub fn spawn_entity(
    id: i32,
    kind: i32,
    position: [f64; 3],
    velocity: [f64; 3],
    pitch: u8,
    yaw: u8,
    data: i32,
) -> Vec<u8> {
    let mut out = Encoder::new(1);
    out.varint(id);
    out.raw(&[0x53, 0x4d, 0x4f, 0x4c, 0x4d, 0x43, 0x40, 0, 0x80, 0, 0, 0]);
    out.raw(&id.to_be_bytes());
    out.varint(kind);
    for v in position {
        out.raw(&v.to_be_bytes());
    }
    write_lp(&mut out, velocity);
    out.raw(&[pitch, yaw, yaw]);
    out.varint(data);
    out.finish()
}
pub fn finish_using_item(id: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x22);
    o.raw(&id.to_be_bytes());
    o.byte(9);
    o.finish()
}
pub fn cooldown(item: &str, ticks: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x16);
    o.string(item);
    o.varint(ticks);
    o.finish()
}
pub fn explode(
    center: [f64; 3],
    radius: f32,
    block_count: i32,
    knockback: Option<[f64; 3]>,
) -> Vec<u8> {
    explode_with_particle_sound(
        center,
        radius,
        block_count,
        knockback,
        0x1d,
        GENERIC_EXPLODE_SOUND,
    )
}
/// Wind Burst explosion visual: `ParticleTypes.GUST_EMITTER_LARGE` (id 33)
/// and the ExplodeEffect sound `SoundEvents.WIND_CHARGE_BURST`
/// (`Enchantments.java:187` + `SoundEvents.java:1755`), delivered through
/// `ClientboundExplodePacket` (`ServerLevel.java:1314`).
pub fn explode_gust(center: [f64; 3], radius: f32, knockback: Option<[f64; 3]>) -> Vec<u8> {
    explode_with_particle_sound(
        center,
        radius,
        0,
        knockback,
        33,
        "minecraft:entity.wind_charge.wind_burst",
    )
}
/// `SoundEvents.GENERIC_EXPLODE` — the sound every generic explosion
/// (TNT, beds, respawning anchors) sends.
const GENERIC_EXPLODE_SOUND: &str = "minecraft:entity.generic.explode";
fn explode_with_particle_sound(
    center: [f64; 3],
    radius: f32,
    block_count: i32,
    knockback: Option<[f64; 3]>,
    particle: i32,
    sound: &str,
) -> Vec<u8> {
    let mut o = Encoder::new(0x24);
    for v in center {
        o.raw(&v.to_be_bytes());
    }
    o.raw(&radius.to_be_bytes());
    o.raw(&block_count.to_be_bytes());
    match knockback {
        Some(v) => {
            o.boolean(true);
            for c in v {
                o.raw(&c.to_be_bytes());
            }
        }
        None => o.boolean(false),
    }
    o.varint(particle);
    o.varint(0); // inline SoundEvent holder
    o.string(sound);
    o.boolean(false);
    o.varint(0); // empty WeightedList<ExplosionParticleInfo>
    o.boolean(true); // Let the client play the explosion's sound once.
    o.finish()
}
/// `ClientboundDamageEventPacket` with the same causing and direct entity;
/// `source <= 0` is no entity (encoded as 0).
pub fn damage(id: i32, source: i32, damage_type: i32) -> Vec<u8> {
    damage_from(id, damage_type, source, source)
}
/// `ClientboundDamageEventPacket`: entity ids are sent plus one, 0 for none.
pub fn damage_from(id: i32, damage_type: i32, causing: i32, direct: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x19);
    o.varint(id);
    o.varint(damage_type);
    o.varint(if causing > 0 { causing + 1 } else { 0 });
    o.varint(if direct > 0 { direct + 1 } else { 0 });
    o.boolean(false);
    o.finish()
}
/// `ClientboundDamageEventPacket`: entity, damage type, causing and
/// direct entity ids (each `id + 1`, 0 for none) and the optional source
/// position.
pub fn damage_event(
    id: i32,
    damage_type: i32,
    causing: Option<i32>,
    direct: Option<i32>,
    position: Option<[f64; 3]>,
) -> Vec<u8> {
    let mut o = Encoder::new(0x19);
    o.varint(id);
    o.varint(damage_type);
    o.varint(causing.map_or(0, |c| c + 1));
    o.varint(direct.map_or(0, |d| d + 1));
    o.boolean(position.is_some());
    if let Some(p) = position {
        for v in p {
            o.raw(&v.to_be_bytes());
        }
    }
    o.finish()
}
/// `ClientboundPlayerCombatEndPacket`: the combat duration in ticks.
pub fn combat_end(duration: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x43);
    o.varint(duration);
    o.finish()
}
/// `ClientboundPlayerCombatEnterPacket` (no fields).
pub fn combat_enter() -> Vec<u8> {
    Encoder::new(0x44).finish()
}
pub fn hurt(id: i32, yaw: f32) -> Vec<u8> {
    let mut o = Encoder::new(0x2b);
    o.varint(id);
    o.raw(&yaw.to_be_bytes());
    o.finish()
}
pub fn velocity(id: i32, v: [f64; 3]) -> Vec<u8> {
    let mut o = Encoder::new(0x67);
    o.varint(id);
    write_lp(&mut o, v);
    o.finish()
}
pub fn death(id: i32) -> Vec<u8> {
    entity_event(id, 3)
}
pub fn sheep_grazing(id: i32) -> Vec<u8> {
    entity_event(id, 10)
}
pub fn block_break_effect(pos: [i32; 3], state: i32) -> Vec<u8> {
    level_event(2001, pos, state)
}
/// `ServerLevel.levelEvent` → `ClientboundLevelEventPacket(id, pos, data, false)`:
/// the i32 event id, the packed block position, the i32 data and the
/// `global` flag (always `false` from the server).
pub fn level_event(event: i32, pos: [i32; 3], data: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x2f);
    out.raw(&event.to_be_bytes());
    out.raw(&crate::play::pack_block_pos(pos).to_be_bytes());
    out.raw(&data.to_be_bytes());
    out.boolean(false);
    out.finish()
}
/// `ClientboundBlockUpdatePacket` (0x08): the packed block position and
/// the global block-state id (varint). `Level.sendBlockUpdated`.
pub fn block_update(pos: [i32; 3], state: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x08);
    out.raw(&crate::play::pack_block_pos(pos).to_be_bytes());
    out.varint(state);
    out.finish()
}
pub fn entity_event(id: i32, event: u8) -> Vec<u8> {
    let mut out = Encoder::new(0x22);
    out.raw(&id.to_be_bytes());
    out.byte(event);
    out.finish()
}
/// `ClientboundAwardStatsPacket` (0x03): varint count, then per stat
/// `(type, stat, value)` varints (`ServerStatsCounter.sendStats`).
pub fn award_stats(stats: &[(i32, i32, i32)]) -> Vec<u8> {
    let mut out = Encoder::new(0x03);
    out.varint(stats.len() as i32);
    for (kind, id, value) in stats {
        out.varint(*kind);
        out.varint(*id);
        out.varint(*value);
    }
    out.finish()
}
/// `ClientboundMoveEntityPacket` (0x36): entity id, props byte (bit 0 =
/// onGround; `props >> 1` = 0 steps → a single 1/4096 delta), three i16s.
pub fn move_entity_pos(id: i32, delta: [i16; 3], on_ground: bool) -> Vec<u8> {
    let mut out = Encoder::new(0x36);
    out.varint(id);
    out.varint(if on_ground { 1 } else { 0 });
    for component in delta {
        out.raw(&component.to_be_bytes());
    }
    out.finish()
}
pub fn killed(id: i32) -> Vec<u8> {
    killed_message(id, "You were defeated in the arena.")
}
/// `ClientboundPlayerCombatKillPacket` with a text component message.
pub fn killed_component(id: i32, message: &crate::text::Component) -> Vec<u8> {
    let mut o = Encoder::new(0x45);
    o.varint(id);
    let mut body = Vec::with_capacity(96);
    message.write_nbt(&mut body);
    o.raw(&body);
    o.finish()
}
/// `ClientboundPlayerCombatKillPacket` with a plain-text message (an NBT
/// string tag; `""` is `CommonComponents.EMPTY`).
pub fn killed_message(id: i32, text: &str) -> Vec<u8> {
    let mut o = Encoder::new(0x45);
    o.varint(id);
    o.byte(8);
    let text = &text.as_bytes()[..text.len().min(u16::MAX as usize)];
    o.raw(&(text.len() as u16).to_be_bytes());
    o.raw(text);
    o.finish()
}
pub fn respawn(dimension: i32, mode: i32) -> Vec<u8> {
    respawn_with_previous(dimension, mode, None, None)
}
/// `ClientboundRespawnPacket` with the previous game mode
/// (`GameType.OPTIONAL_STREAM_CODEC`: 0 absent, otherwise id + 1) and the
/// last death location (`Optional<GlobalPos>`: dimension id + block pos).
pub fn respawn_with_previous(
    dimension: i32,
    mode: i32,
    previous: Option<i32>,
    death_loc: Option<[i32; 3]>,
) -> Vec<u8> {
    respawn_packet(
        dimension,
        "smolmc:bootstrap",
        "smolmc:bootstrap",
        mode,
        previous,
        death_loc,
        0,
    )
}
/// `ClientboundRespawnPacket` for a specific level
/// (`ServerPlayer.teleport` other-level branch → `createCommonSpawnInfo`):
/// `dimension_type` is the synchronised `dimension_type` holder id,
/// `dimension` the `ResourceKey<Level>` the client resolves, `death_dim` the
/// death-location dimension key, `keep` the `dataToKeep` mask (vanilla sends
/// `KEEP_ALL_DATA` = 3 on a dimension change). Field order is
/// `CommonPlayerSpawnInfo.STREAM_CODEC` (dimensionType, dimension, seed,
/// gameType, previousGameType, isDebug, isFlat, lastDeathLocation,
/// portalCooldown, seaLevel) then `ClientboundRespawnPacket` dataToKeep.
#[allow(clippy::too_many_arguments)]
pub fn respawn_packet(
    dimension_type: i32,
    dimension: &str,
    death_dim: &str,
    mode: i32,
    previous: Option<i32>,
    death_loc: Option<[i32; 3]>,
    keep: u8,
) -> Vec<u8> {
    let mut o = Encoder::new(0x54);
    o.varint(dimension_type);
    o.string(dimension);
    o.raw(&0i64.to_be_bytes());
    o.varint(mode);
    o.varint(previous.map_or(0, |m| m + 1));
    o.boolean(false);
    o.boolean(false);
    o.boolean(death_loc.is_some());
    if let Some(loc) = death_loc {
        o.string(death_dim);
        o.raw(&(crate::play::pack_block_pos(loc) as i64).to_be_bytes());
    }
    o.varint(0);
    o.varint(63);
    o.byte(keep);
    o.finish()
}
pub fn abilities() -> Vec<u8> {
    let mut o = Encoder::new(0x41);
    o.byte(0);
    o.raw(&0.05f32.to_be_bytes());
    o.raw(&0.1f32.to_be_bytes());
    o.finish()
}

/// Vanilla sword & speed modifiers synchronize attack cooldown and movement speed.
pub fn attributes(id: i32, main: Item) -> Vec<u8> {
    attributes_with_speed(id, main, 0.1f64)
}
/// `ClientboundUpdateAttributesPacket` (0x86) with explicit per-attribute
/// snapshots. `ClientboundUpdateAttributesPacket.STREAM_CODEC`: VarInt entity
/// id, then `AttributeSnapshot.STREAM_CODEC.apply(ByteBufCodecs.list(128))`;
/// each snapshot is `Attribute.STREAM_CODEC` (the attribute registry VarInt
/// id), `ByteBufCodecs.DOUBLE` base, then the modifier collection
/// (`MODIFIER_STREAM_CODEC`: Identifier, DOUBLE amount, `Operation.STREAM_CODEC`
/// VarInt id — ADD_VALUE 0, ADD_MULTIPLIED_BASE 1, ADD_MULTIPLIED_TOTAL 2).
/// The server builds the collection from `AttributeMap.getAttributesToSync`
/// (`ServerEntity.sendDirtyEntityData`), carrying each instance's base value
/// and its full modifier set (`AttributeInstance.getModifiers`).
/// One `AttributeSnapshot` row: attribute registry id, base value, and the
/// instance's modifiers as `(name, amount, operation id)`.
pub type AttributeSync<'a> = (i32, f64, Vec<(&'a str, f64, i32)>);
pub fn attributes_snapshot(id: i32, snapshots: &[AttributeSync<'_>]) -> Vec<u8> {
    let mut o = Encoder::new(0x86);
    o.varint(id);
    o.varint(snapshots.len() as i32);
    for (attribute, base, modifiers) in snapshots {
        o.varint(*attribute);
        o.raw(&base.to_be_bytes());
        o.varint(modifiers.len() as i32);
        for (name, amount, op) in modifiers {
            o.string(name);
            o.raw(&amount.to_be_bytes());
            o.varint(*op);
        }
    }
    o.finish()
}
pub fn attributes_with_speed(id: i32, main: Item, move_speed: f64) -> Vec<u8> {
    let mut o = Encoder::new(0x86);
    o.varint(id);
    o.varint(2);
    o.varint(5);
    o.raw(&4f64.to_be_bytes());
    if let Some(modifier) = main.speed_modifier() {
        o.varint(1);
        o.string("minecraft:base_attack_speed");
        o.raw(&(modifier as f64).to_be_bytes());
        o.varint(0);
    } else {
        o.varint(0);
    }
    o.varint(26); // Attributes.MOVEMENT_SPEED
    o.raw(&move_speed.to_be_bytes());
    o.varint(0);
    o.finish()
}
/// `ClientboundAnimatePacket(entity, WAKE_UP = 0)`.
pub fn wake_up(id: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x02);
    o.varint(id);
    o.byte(0);
    o.finish()
}
/// `ClientboundSetEntityDataPacket` for `LivingEntity.startSleeping` /
/// `stopSleeping`: `DATA_POSE` (index 6, POSE serializer 20; SLEEPING = 2,
/// STANDING = 0) and `SLEEPING_POS_ID` (index 14, OPTIONAL_BLOCK_POS
/// serializer 11).
pub fn sleeping_data(id: i32, bed: Option<[i32; 3]>) -> Vec<u8> {
    let mut o = Encoder::with_capacity(0x65, 24);
    o.varint(id);
    o.byte(6);
    o.varint(20);
    o.varint(if bed.is_some() { 2 } else { 0 });
    o.byte(14);
    o.varint(11);
    o.boolean(bed.is_some());
    if let Some(pos) = bed {
        o.raw(&crate::play::pack_block_pos(pos).to_be_bytes());
    }
    o.byte(255);
    o.finish()
}
pub fn critical(id: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x02);
    o.varint(id);
    o.byte(1);
    o.finish()
}
/// `ClientboundLevelParticlesPacket` for `ArmorStand.showBreakingParticles`:
/// BLOCK particle (registry id 1) of `state`, `count` instances at `pos`,
/// zero offset/speed.
pub fn block_particles(pos: [f64; 3], state: i32, count: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x30);
    o.varint(1); // `ParticleTypes.BLOCK`
    o.varint(state);
    o.boolean(false); // longDistance
    o.boolean(false); // overrideLimiter
    for v in pos {
        o.raw(&v.to_be_bytes());
    }
    for _ in 0..3 {
        o.raw(&0f32.to_be_bytes()); // dist
        o.raw(&0f32.to_be_bytes()); // speed
    }
    o.varint(count);
    o.varint(0); // randomization
    o.finish()
}
/// `ClientboundAnimatePacket` `MAGIC_CRITICAL_HIT` (2).
pub fn magic_critical(id: i32) -> Vec<u8> {
    let mut o = Encoder::new(0x02);
    o.varint(id);
    o.byte(2);
    o.finish()
}

/// Default volume/pitch 1.0 positioned sound; the holder encoding follows
/// vanilla (`write_sound_holder`: registry reference for built-ins).
pub fn sound(name: &str, position: [f64; 3], seed: i64) -> Vec<u8> {
    player_sound(name, position, seed, 1., 1.)
}
pub fn player_sound(name: &str, position: [f64; 3], seed: i64, volume: f32, pitch: f32) -> Vec<u8> {
    positioned_sound(name, position, seed, 7, volume, pitch)
}
pub fn mob_sound(name: &str, position: [f64; 3], seed: i64, hostile: bool, pitch: f32) -> Vec<u8> {
    let source = if hostile { 5 } else { 6 };
    positioned_sound(name, position, seed, source, 1.0, pitch)
}
pub fn chest_sound(open: bool, position: [i32; 3], seed: i64) -> Vec<u8> {
    let name = if open {
        "minecraft:block.chest.open"
    } else {
        "minecraft:block.chest.close"
    };
    positioned_sound(
        name,
        position.map(|coord| f64::from(coord) + 0.5),
        seed,
        4,
        0.5,
        1.0,
    )
}
pub fn door_sound(open: bool, position: [i32; 3], seed: i64) -> Vec<u8> {
    let name = if open {
        "minecraft:block.wooden_door.open"
    } else {
        "minecraft:block.wooden_door.close"
    };
    block_sound(name, position, seed, 1.)
}
pub fn block_sound(name: &str, position: [i32; 3], seed: i64, volume: f32) -> Vec<u8> {
    positioned_sound(
        name,
        position.map(|coord| f64::from(coord) + 0.5),
        seed,
        4,
        volume,
        1.0,
    )
}
pub fn positioned_sound(
    name: &str,
    position: [f64; 3],
    seed: i64,
    source: i32,
    volume: f32,
    pitch: f32,
) -> Vec<u8> {
    let mut o = Encoder::new(0x77);
    write_sound_holder(&mut o, name);
    o.varint(source);
    for v in position {
        o.raw(&((v * 8.) as i32).to_be_bytes());
    }
    o.raw(&volume.to_be_bytes());
    o.raw(&pitch.to_be_bytes());
    o.raw(&seed.to_be_bytes());
    o.finish()
}
/// `ClientboundSoundEntityPacket` (0x76): an entity-targeted sound with the
/// emitter as the entity id instead of a position (`TridentItem.releaseUsing`
/// plays the throw at the trident).
pub fn sound_entity(
    name: &str,
    entity: i32,
    seed: i64,
    source: i32,
    volume: f32,
    pitch: f32,
) -> Vec<u8> {
    let mut o = Encoder::new(0x76);
    write_sound_holder(&mut o, name);
    o.varint(source);
    o.varint(entity);
    o.raw(&volume.to_be_bytes());
    o.raw(&pitch.to_be_bytes());
    o.raw(&seed.to_be_bytes());
    o.finish()
}
pub const PARTICLE_SMOKE: i32 = 72;

pub fn particles(
    kind: i32,
    position: [f64; 3],
    spread: [f32; 3],
    speed: f32,
    count: i32,
) -> Vec<u8> {
    let mut o = Encoder::new(0x30);
    o.varint(kind);
    o.boolean(false);
    o.boolean(false);
    for v in position {
        o.raw(&v.to_be_bytes());
    }
    for v in spread {
        o.raw(&v.to_be_bytes());
    }
    for _ in 0..3 {
        o.raw(&speed.to_be_bytes());
    }
    o.varint(count);
    o.varint(0);
    o.finish()
}
/// Protocol 777 block destruction animation (actual reference class checked).
pub fn block_destruction(entity: i32, pos: [i32; 3], stage: i32) -> Vec<u8> {
    let mut out = Encoder::new(5);
    out.varint(entity);
    out.raw(&crate::play::pack_block_pos(pos).to_be_bytes());
    out.byte(stage as u8);
    out.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_attacks_punch_slots_respawn_and_offhand() {
        for (packet, a) in [
            (vec![1, 5], Action::Attack(5)),
            (vec![0x2e], Action::Punch),
            (vec![0x36, 0, 8], Action::Select(8)),
            (vec![0xc, 0], Action::Respawn),
            (vec![0x29, 7, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], Action::Swap),
        ] {
            assert_eq!(decode(&packet).unwrap(), Some(a));
            for n in 1..packet.len() {
                assert!(decode(&packet[..n]).is_err());
            }
            let mut trailing = packet;
            trailing.push(0);
            assert!(decode(&trailing).is_err());
        }
        // Out-of-range carried-item slots are ignored, not rejected.
        for packet in [[0x36, 0, 9], [0x36, 0xff, 0xff], [0x36, 0x7f, 0xff]] {
            assert_eq!(decode(&packet).unwrap(), None);
            assert!(decode(&packet[..2]).is_err());
            assert!(decode(&[packet[0], packet[1], packet[2], 0]).is_err());
        }
        for packet in [
            &[1, 255, 255, 255, 255, 15][..],
            &[0x43, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            &[0x12, 0, 0, 0, 36, 0, 0, 129, 1],
        ] {
            assert!(decode(packet).is_err());
        }
    }
    #[test]
    fn hashed_click_predictions_are_bounded_captured_and_exact() {
        let mut p = Encoder::new(0x12);
        p.varint(0);
        p.varint(3);
        p.raw(&36i16.to_be_bytes());
        p.byte(0);
        p.varint(0);
        p.varint(1);
        p.raw(&36i16.to_be_bytes());
        p.boolean(false);
        p.boolean(true);
        p.varint(1045);
        p.varint(1);
        p.varint(0);
        p.varint(0);
        // CUR-01: predictions are CAPTURED for the RemoteSlot mirror seed
        // (`RemoteSlot.java:44-47`), not discarded.
        assert_eq!(
            decode(&p.finish()).unwrap(),
            Some(Action::Click {
                state: 3,
                slot: 36,
                button: 0,
                kind: 0,
                changed: vec![(36, None)],
                carried: Some((1045, 1)),
            })
        );
    }
    #[test]
    fn lp_vectors_match_wire_layout_and_bounded_quantization() {
        for vector in [[0.; 3], [0.4, 0.4, -0.4], [4.5, -2.1, 0.00002]] {
            let mut p = Encoder::new(0);
            write_lp(&mut p, vector);
            let bytes = p.finish();
            let decoded = read_lp(&mut Reader::new(&bytes[1..])).unwrap();
            for i in 0..3 {
                assert!((decoded[i] - vector[i]).abs() < 0.0002);
            }
        }
        assert_eq!(velocity(7, [0.; 3]), [0x67, 7, 0]);
        assert_eq!(swing(7, 1), [0x7b, 7, 1, 1, 6]);
        assert_eq!(metadata(7, 0.), [0x65, 7, 9, 3, 0, 0, 0, 0, 255]);
    }
}

#[cfg(test)]
#[test]
fn sheep_feedback_matches_the_vanilla_777_codec_vectors() {
    assert_eq!(sheep_coat(13, 14, true), [0x65, 13, 18, 0, 30, 255]);
    assert_eq!(sheep_grazing(13), [0x22, 0, 0, 0, 13, 10]);
    assert_eq!(
        block_break_effect([0; 3], 9),
        [0x2f, 0, 0, 7, 209, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9, 0]
    );
}

#[cfg(test)]
#[test]
fn sound_holder_wire_forms_match_the_vanilla_codec() {
    // `SoundEvent.STREAM_CODEC` holder: REFERENCE -> VarInt(runtimeId + 1).
    // entity.player.hurt has runtime id 1316 in the 26.3 sound_event registry
    // (datagen registries.json via derive_sound_ids.py); varint(1317) = A5 0A.
    let hurt = positioned_sound("entity.player.hurt", [0.5, 64.0, 0.5], 0, 7, 1.0, 1.0);
    let mut expect = vec![0x77, 0xa5, 0x0a, 0x07];
    // (int)(coord * 8): x/z = 4, y = 512.
    expect.extend_from_slice(&[0, 0, 0, 4]);
    expect.extend_from_slice(&[0, 0, 2, 0]);
    expect.extend_from_slice(&[0, 0, 0, 4]);
    expect.extend_from_slice(&1.0f32.to_be_bytes());
    expect.extend_from_slice(&1.0f32.to_be_bytes());
    expect.extend_from_slice(&0i64.to_be_bytes());
    assert_eq!(hurt, expect);
    // Namespaced call-site form resolves through the same table.
    assert_eq!(
        positioned_sound(
            "minecraft:entity.player.hurt",
            [0.5, 64.0, 0.5],
            0,
            7,
            1.0,
            1.0
        ),
        hurt
    );
    // sound_entity uses the same holder prefix (0x76 packet).
    let ent = sound_entity("entity.player.hurt", 9, 0, 7, 1.0, 1.0);
    assert_eq!(&ent[..3], &[0x76, 0xa5, 0x0a]);
    // Unknown names keep the inline DIRECT fallback: tag 0 + identifier +
    // no fixed range (boolean false).
    let custom = positioned_sound("smolmc:custom", [0.5, 64.0, 0.5], 0, 7, 1.0, 1.0);
    assert_eq!(&custom[..2], &[0x77, 0x00]);
    assert_eq!(custom[2], 13);
    assert_eq!(&custom[3..16], b"smolmc:custom");
    assert_eq!(custom[16], 0);
    // `/playsound` command path is always DIRECT (`Holder.direct`,
    // PlaySoundCommand.java:78), even for built-in names.
    let direct = positioned_sound_direct("entity.player.hurt", [0.5, 64.0, 0.5], 0, 7, 1.0, 1.0);
    assert_eq!(&direct[..2], &[0x77, 0x00]);
    assert_eq!(direct[2], 18);
    assert_eq!(&direct[3..21], b"entity.player.hurt");
    assert_eq!(direct[21], 0);
}
