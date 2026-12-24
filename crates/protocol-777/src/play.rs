//! Protocol-777 M1C packet layouts; see the version-specific evidence ledger.
use crate::{
    ProtocolError, Reader,
    login::{self, Encoder},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Movement {
    pub position: Option<[f64; 3]>,
    pub rotation: Option<[f32; 2]>,
    pub flags: u8,
}
#[derive(Debug, PartialEq)]
pub enum Event {
    Loaded,
    Teleport {
        id: i32,
        position: [f64; 3],
        rotation: [f32; 2],
    },
    KeepAlive(i64),
    Batch(f32),
    Move(Movement),
    Flying(bool),
    PlayerCommand {
        entity: i32,
        action: i32,
    },
    ReadOnlyAction {
        pos: [i32; 3],
        sequence: i32,
    },
    Input(u8),
    Chat(String),
    Command(String),
    /// `ServerboundChatCommandSignedPacket`: wire body only; the
    /// last-seen validation, illegal-char gate and signature mismatch
    /// are session-layer responsibilities (`handleSignedChatCommand`,
    /// SGPLI:1782-1791).
    SignedCommand {
        command: String,
        /// `ArgumentSignatures` entry count (list(8) bound).
        signatures: u8,
        /// `LastSeenMessages.Update`: VAR_INT offset, fixedBitSet(20)
        /// (3 raw bytes), BYTE checksum.
        offset: i32,
        acknowledged: [u8; 3],
        checksum: u8,
    },
    /// `ServerboundChangeDifficultyPacket` (`Difficulty.STREAM_CODEC`:
    /// `ByIdMap.continuous(..., WRAP)` over ids 0-3).
    ChangeDifficulty(u8),
    /// `ServerboundLockDifficultyPacket`.
    LockDifficulty(bool),
    /// `ServerboundSetGameRulePacket`: (rule identifier, value) entries.
    SetGameRules(Vec<(String, String)>),
    Ignored,
}
fn double(r: &mut Reader<'_>, require_finite: bool) -> Result<f64, ProtocolError> {
    let value = f64::from_be_bytes(
        r.take(8)?
            .try_into()
            .map_err(|_| ProtocolError::Truncated)?,
    );
    if !require_finite || value.is_finite() {
        Ok(value)
    } else {
        Err(ProtocolError::InvalidMovement)
    }
}
fn float(r: &mut Reader<'_>, require_finite: bool) -> Result<f32, ProtocolError> {
    let value = f32::from_be_bytes(
        r.take(4)?
            .try_into()
            .map_err(|_| ProtocolError::Truncated)?,
    );
    if !require_finite || value.is_finite() {
        Ok(value)
    } else {
        Err(ProtocolError::InvalidMovement)
    }
}
fn long(r: &mut Reader<'_>) -> Result<i64, ProtocolError> {
    Ok(i64::from_be_bytes(
        r.take(8)?
            .try_into()
            .map_err(|_| ProtocolError::Truncated)?,
    ))
}

/// `ClientboundPongResponsePacket` (id 0x3f): the play-phase ping echo —
/// the timestamp rides verbatim (`ServerGamePacketListenerImpl.java:2074-2077`).
pub fn ping_response(nonce: i64) -> Vec<u8> {
    let mut out = Encoder::new(0x3f);
    out.raw(&nonce.to_be_bytes());
    out.finish()
}

/// `ClientboundOpenBookPacket` (id 0x3b): the `InteractionHand` VarInt
/// (`ClientboundOpenBookPacket.java:8-19` + `InteractionHand.java:11-17`;
/// 0 = MAIN_HAND, 1 = OFF_HAND). Sole send site is
/// `ServerPlayer.openItemGui:1582-1590` — the acting player's connection
/// only, never watchers.
pub fn open_book(hand: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x3b);
    out.varint(hand);
    out.finish()
}

/// `ClientboundBundleDelimiterPacket` (id 0x00): zero payload. Every live
/// `ClientboundBundlePacket` expands outbound to
/// `[delimiter, sub-packets..., delimiter]` (`BundlerInfo.
/// unbundlePacket:22-33` via `PacketBundleUnpacker.java:14-28`); the live
/// bundle type itself has no wire id.
pub fn bundle_delimiter() -> Vec<u8> {
    Encoder::new(0x00).finish()
}

pub fn decode(bytes: &[u8]) -> Result<Event, ProtocolError> {
    let mut r = Reader::new(bytes);
    let id = r.varint()?;
    let event = match id {
        0x01 => {
            if r.varint()? < 0 {
                return Err(ProtocolError::UnexpectedPacket);
            }
            Event::Ignored // attack has no effect in the M1D read-only profile
        }
        0x07 => {
            // `ServerboundChatCommandPacket`: `readUtf()` — vanilla's
            // `FriendlyByteBuf.readUtf(32767)` caps the encoded length at
            // `32767 * 4` bytes and does not recount characters after
            // decoding, so a 70000-byte ASCII command is accepted.
            let length = r.varint()?;
            if length < 0 || length as usize > 32767 * 4 {
                return Err(ProtocolError::StringTooLong);
            }
            let command = std::str::from_utf8(r.take(length as usize)?)
                .map_err(|_| ProtocolError::InvalidUtf8)?;
            crate::presence::validate_chat_characters(command)?;
            Event::Command(command.to_owned())
        }
        0x08 => {
            // `ServerboundChatCommandSignedPacket` composite order:
            // STRING_UTF8 command, INSTANT, LONG salt,
            // `ArgumentSignatures` (list(8) of stringUtf8(16) name +
            // 256-byte MessageSignature), `LastSeenMessages.Update`.
            let length = r.varint()?;
            if length < 0 || length as usize > 32767 * 4 {
                return Err(ProtocolError::StringTooLong);
            }
            let command = std::str::from_utf8(r.take(length as usize)?)
                .map_err(|_| ProtocolError::InvalidUtf8)?
                .to_owned();
            r.take(8)?; // timeStamp INSTANT (LONG millis)
            r.take(8)?; // salt LONG
            let count = r.varint()?;
            if count < 0 || count as usize > 8 {
                return Err(ProtocolError::UnexpectedPacket);
            }
            for _ in 0..count {
                // stringUtf8(16) argument name (the signature-material
                // depth is out of the witness scope).
                let name = r.varint()?;
                if name < 0 || name as usize > 48 {
                    return Err(ProtocolError::StringTooLong);
                }
                r.take(name as usize)?;
                r.take(256)?;
            }
            let offset = r.varint()?;
            let acknowledged: [u8; 3] = r.take(3)?.try_into().unwrap();
            let checksum = r.byte()?;
            Event::SignedCommand {
                command,
                signatures: count as u8,
                offset,
                acknowledged,
                checksum,
            }
        }
        0x09 => return crate::presence::chat(bytes).map(Event::Chat),
        0x06 => {
            if r.varint()? != 0 {
                return Err(ProtocolError::UnexpectedPacket);
            }
            Event::Ignored
        }
        0x00 => Event::Teleport {
            id: r.varint()?,
            // The listener checks the ID before validating the reported pose.
            position: [
                double(&mut r, false)?,
                double(&mut r, false)?,
                double(&mut r, false)?,
            ],
            rotation: [float(&mut r, false)?, float(&mut r, false)?],
        },
        0x1c => Event::KeepAlive(long(&mut r)?),
        // PlayerChunkSender clamps the entire wire f32 range, including NaN.
        0x0b => Event::Batch(f32::from_be_bytes(r.take(4)?.try_into().unwrap())),
        0x1e..=0x21 => {
            // `containsInvalidValues`: only NaN coordinates are invalid;
            // infinities are clamped by the listener.
            let position = if id == 0x1e || id == 0x1f {
                let p = [
                    double(&mut r, false)?,
                    double(&mut r, false)?,
                    double(&mut r, false)?,
                ];
                if p.iter().any(|v| v.is_nan()) {
                    return Err(ProtocolError::InvalidMovement);
                }
                Some(p)
            } else {
                None
            };
            let rotation = if id == 0x1f || id == 0x20 {
                Some([float(&mut r, true)?, float(&mut r, true)?])
            } else {
                None
            };
            let flags = r.byte()?;
            if flags & !3 != 0 {
                return Err(ProtocolError::UnexpectedPacket);
            }
            Event::Move(Movement {
                position,
                rotation,
                flags,
            })
        }
        0x28 => {
            // `ServerboundPlayerAbilitiesPacket`: one byte,
            // `isFlying = (bitfield & 2) != 0`; bits 0 and 2-7 are
            // ignored without validation.
            let flags = r.byte()?;
            Event::Flying(flags & 2 != 0)
        }
        0x2a => {
            let entity = r.varint()?;
            let action = r.varint()?;
            let data = r.varint()?;
            if !(0..=6).contains(&action) || data < 0 {
                return Err(ProtocolError::UnexpectedPacket);
            }
            Event::PlayerCommand { entity, action }
        }
        0x29 => {
            let action = r.varint()?;
            let pos = unpack_block_pos(long(&mut r)? as u64);
            // `Direction.from3DDataValue` wraps any byte; the handler has
            // no face gate (PAF-01). The read-only profile discards the
            // direction, so the consumed byte is not otherwise used.
            r.byte()?;
            let sequence = r.varint()?;
            if !(0..=8).contains(&action) || sequence < 0 {
                return Err(ProtocolError::UnexpectedPacket);
            }
            Event::ReadOnlyAction { pos, sequence }
        }
        0x2b => {
            let flags = r.byte()?;
            if flags & 0x80 != 0 {
                return Err(ProtocolError::UnexpectedPacket);
            }
            Event::Input(flags)
        }
        0x36 => {
            // `handleSetCarriedItem` logs and ignores a slot outside 0..9.
            r.take(2)?;
            Event::Ignored
        }
        0x13 => {
            r.varint()?;
            Event::Ignored
        } // container ID is VarInt in protocol 777
        0x0c | 0x27 | 0x39 => {
            crate::pvp::decode(bytes)?;
            return Ok(Event::Ignored);
        }
        // Gate-failure no-ops keep the connection (handlers cited per id
        // in `vanilla_likeness::protocol::packet_sb_ignore_paths*` and
        // `packet_sb_ignore_paths_ext`). Each arm parses the FULL vanilla
        // body so truncated or out-of-range frames still fault faithfully
        // through the shared play fault path.
        0x02 => {
            // `ServerboundBlockEntityTagQueryPacket`: transactionId +
            // ONE packed BlockPos long (`BlockPos.of(readLong)`).
            r.varint()?;
            r.take(8)?;
            Event::Ignored
        }
        0x11 => {
            // `ServerboundContainerButtonClickPacket`: CONTAINER_ID +
            // buttonId (both plain VarInts).
            r.varint()?;
            r.varint()?;
            Event::Ignored
        }
        0x14 => {
            // `ServerboundContainerSlotStateChangedPacket`: slotId first,
            // then containerId, then the state boolean.
            r.varint()?;
            r.varint()?;
            r.boolean()?;
            Event::Ignored
        }
        0x17 => {
            // `ServerboundDebugSubscriptionRequestPacket`: VarInt count +
            // per-entry VarInt registry ids (store-only handler).
            let count = r.varint()?;
            for _ in 0..count.max(0) {
                r.varint()?;
            }
            Event::Ignored
        }
        0x19 => {
            // `ServerboundEntityTagQueryPacket`: two VarInts.
            r.varint()?;
            r.varint()?;
            Event::Ignored
        }
        0x23 => {
            // `ServerboundPaddleBoatPacket`: left + right booleans.
            r.boolean()?;
            r.boolean()?;
            Event::Ignored
        }
        0x31 => {
            // `ServerboundRenameItemPacket`: readUtf() with the vanilla
            // `32767 * 4`-byte encoded cap.
            let length = r.varint()?;
            if length < 0 || length as usize > 32767 * 4 {
                return Err(ProtocolError::StringTooLong);
            }
            r.take(length as usize)?;
            Event::Ignored
        }
        0x32 => {
            // `ServerboundResourcePackPacket`: UUID (two longs) + action
            // enum; DECLINED without a required pack is a silent no-op.
            r.take(16)?;
            r.varint()?;
            Event::Ignored
        }
        0x33 => {
            // `ServerboundSeenAdvancementsPacket`: Action enum (VarInt
            // ordinal); only OPENED_TAB (0) carries a tab identifier.
            match r.varint()? {
                0 => {
                    let length = r.varint()?;
                    if length < 0 || length as usize > 32767 * 4 {
                        return Err(ProtocolError::StringTooLong);
                    }
                    r.take(length as usize)?;
                }
                1 => {}
                _ => return Err(ProtocolError::UnexpectedPacket),
            }
            Event::Ignored
        }
        0x34 => {
            // `ServerboundSelectTradePacket`: one VarInt (MerchantMenu
            // gate — silent with any other menu).
            r.varint()?;
            Event::Ignored
        }
        0x35 => {
            // `ServerboundSetBeaconPacket`: two optional effects, each a
            // presence flag + VarInt id; the id is bounds-checked against
            // the mob-effect registry so an out-of-range id faults like
            // vanilla's `readEnum`.
            for _ in 0..2 {
                if r.boolean()? {
                    let id = r.varint()?;
                    if !(0..crate::components::MOB_EFFECT_COUNT).contains(&id) {
                        return Err(ProtocolError::UnexpectedPacket);
                    }
                }
            }
            Event::Ignored
        }
        0x3f => {
            // `ServerboundSpectatorActionPacket`: OPTIONAL_VAR_INT —
            // VarInt 0 IS the absent encoding (`[0x3f][0x00]`).
            r.varint()?;
            Event::Ignored
        }
        0x40 => {
            // `ServerboundTeleportToEntityPacket`: UUID (16 bytes).
            r.take(16)?;
            Event::Ignored
        }
        0x44 => {
            // `ServerboundCustomClickActionPacket`: Identifier (varint
            // length + UTF-8) + optional NBT (varint length; NO flag byte
            // — a TAG_End 0x00 payload is absent).
            let length = r.varint()?;
            if length < 0 || length as usize > 32767 * 4 {
                return Err(ProtocolError::StringTooLong);
            }
            r.take(length as usize)?;
            let nbt = r.varint()?;
            if nbt > 0 {
                r.take(nbt as usize)?;
            }
            Event::Ignored
        }
        0x2f => {
            if !(0..4).contains(&r.varint()?) {
                return Err(ProtocolError::UnexpectedPacket);
            }
            r.boolean()?;
            r.boolean()?;
            Event::Ignored // recipe book preferences are client-local
        }
        0x30 => {
            if r.varint()? < 0 {
                return Err(ProtocolError::UnexpectedPacket);
            }
            Event::Ignored // the scoped recipe book sends no highlights
        }
        0x2c => Event::Loaded,
        0x04 => Event::ChangeDifficulty(r.varint()?.rem_euclid(4) as u8),
        0x1d => Event::LockDifficulty(r.boolean()?),
        0x3a => {
            let count = r.varint()?;
            // Each entry needs at least two bytes; a larger count cannot
            // fit the frame.
            if count < 0 || count as usize > r.remaining().len() / 2 {
                return Err(ProtocolError::InvalidLength);
            }
            let mut entries = Vec::with_capacity(count as usize);
            for _ in 0..count {
                let key = r.string(32767)?.to_owned();
                let value = r.string(32767)?.to_owned();
                entries.push((key, value));
            }
            Event::SetGameRules(entries)
        }
        0x0d | 0x2e => Event::Ignored,
        0x0a => {
            login::discard_chat_session(bytes)?;
            return Ok(Event::Ignored);
        }
        0x0e => {
            let _ = login::client_information(bytes, id)?;
            return Ok(Event::Ignored);
        }
        0x16 => {
            login::custom_payload(bytes, id)?;
            return Ok(Event::Ignored);
        }
        _ => return Err(ProtocolError::UnexpectedPacket),
    };
    r.finish()?;
    Ok(event)
}

pub fn pack_block_pos(pos: [i32; 3]) -> u64 {
    ((pos[0] as u64 & 0x3ffffff) << 38)
        | ((pos[2] as u64 & 0x3ffffff) << 12)
        | (pos[1] as u64 & 0xfff)
}
pub fn unpack_block_pos(value: u64) -> [i32; 3] {
    [
        (value as i64 >> 38) as i32,
        ((value << 52) as i64 >> 52) as i32,
        ((value << 26) as i64 >> 38) as i32,
    ]
}
pub fn center(x: i32, z: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x60);
    out.varint(x);
    out.varint(z);
    out.finish()
}
pub fn unload(x: i32, z: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x26);
    out.raw(&z.to_be_bytes());
    out.raw(&x.to_be_bytes());
    out.finish()
}
pub fn batch_start() -> Vec<u8> {
    vec![0x0c]
}
pub fn batch_finished(size: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x0b);
    out.varint(size);
    out.finish()
}
pub fn abilities(flying: bool) -> Vec<u8> {
    let mut out = Encoder::new(0x41);
    out.byte(0x0d | if flying { 2 } else { 0 });
    out.raw(&0.05f32.to_be_bytes());
    out.raw(&0.1f32.to_be_bytes());
    out.finish()
}
pub fn position(id: i32, pos: [f64; 3], rotation: [f32; 2]) -> Vec<u8> {
    let mut out = Encoder::new(0x49);
    out.varint(id);
    for value in pos {
        out.raw(&value.to_be_bytes());
    }
    for _ in 0..3 {
        out.raw(&0f64.to_be_bytes());
    }
    for value in rotation {
        out.raw(&value.to_be_bytes());
    }
    out.raw(&0i32.to_be_bytes());
    out.finish() // no relative flags
}
/// `ClientboundPlayerPositionPacket` with relative Y_ROT|X_ROT (bits 3, 4)
/// and zero rotation deltas: the client keeps its rotation.
pub fn position_keep_rotation(id: i32, pos: [f64; 3]) -> Vec<u8> {
    let mut out = position(id, pos, [0.0, 0.0]);
    let n = out.len();
    out[n - 4..].copy_from_slice(&24i32.to_be_bytes());
    out
}
pub fn default_spawn(pos: [i32; 3]) -> Vec<u8> {
    let mut out = Encoder::new(0x63);
    // `LevelData.RespawnData`: GlobalPos dimension key (`Level.OVERWORLD`
    // from `createCommonSpawnInfo`) + packed position + yaw/pitch floats.
    out.string("minecraft:overworld");
    out.raw(&pack_block_pos(pos).to_be_bytes());
    out.raw(&0f32.to_be_bytes());
    out.raw(&0f32.to_be_bytes());
    out.finish()
}
pub fn game_mode(mode: i32) -> Vec<u8> {
    let mut out = Encoder::new(0x27);
    out.byte(3);
    out.raw(&(mode as f32).to_be_bytes());
    out.finish()
}
/// `ClientboundPostEffectsPacket` (`ServerPlayer.sendPostEffects`, always sent
/// during `placeNewPlayer`): the list of effect identifiers to re-apply after
/// a reload. A new player has none — `ByteBufCodecs.list()` writes a VarInt
/// count of 0.
pub fn post_effects() -> Vec<u8> {
    let mut out = Encoder::new(0x53);
    out.varint(0);
    out.finish()
}
/// Network id of `minecraft:sign` in the `minecraft:block_entity_type`
/// registry (datagen table mirrored by the harness at
/// `vanilla_likeness/generated/ids.rs` `BLOCK_ENTITY_TYPES`, index 7).
pub const BLOCK_ENTITY_SIGN: i32 = 7;
/// `ClientboundOpenSignEditorPacket` (0x3d): `BlockPos.STREAM_CODEC` then
/// the `SignTextSlot` id-mapper varint (`ClientboundOpenSignEditorPacket.java:12`,
/// `SignTextSlot.java:17`). Sent to the interacting player only
/// (`ServerPlayer.openTextEdit`, `ServerPlayer.java:1506-1509`).
pub fn open_sign_editor(pos: [i32; 3], slot: u8) -> Vec<u8> {
    let mut out = Encoder::new(0x3d);
    out.raw(&pack_block_pos(pos).to_be_bytes());
    out.varint(slot as i32);
    out.finish()
}
/// `ClientboundBlockEntityDataPacket` (0x06): `BlockPos`, the block-entity
/// type id varint, then the raw NBT — a NAMELESS root compound (the harness
/// decoder and the `TRUSTED_STREAM_CODEC` path read entries directly after
/// the root tag byte). Sign payload shape per `SignBlockEntity.saveAdditional`
/// (`SignBlockEntity.java:111-120`): `front_text`/`back_text`
/// (`SignText.CODEC`: `messages` list of four components; `filtered_messages`
/// omitted while equal, `SignText.java:115-117`; `color`/`has_glowing_text`
/// omitted at defaults) + `is_waxed`.
pub fn block_entity_data(pos: [i32; 3], kind: i32, nbt: &[u8]) -> Vec<u8> {
    let mut out = Encoder::new(0x06);
    out.raw(&pack_block_pos(pos).to_be_bytes());
    out.varint(kind);
    out.raw(nbt);
    out.finish()
}
pub fn start_loading() -> Vec<u8> {
    let mut out = Encoder::new(0x27);
    out.byte(13);
    out.raw(&0f32.to_be_bytes());
    out.finish()
}
pub fn keep_alive(nonce: i64) -> Vec<u8> {
    let mut out = Encoder::new(0x2d);
    out.raw(&nonce.to_be_bytes());
    out.finish()
}

pub enum Disconnect {
    KeepAlive,
    Movement,
    Chat,
    Spam,
    Flying,
}

pub fn disconnect(reason: Disconnect) -> Vec<u8> {
    let key = match reason {
        Disconnect::KeepAlive => "disconnect.timeout",
        Disconnect::Movement => "multiplayer.disconnect.invalid_player_movement",
        Disconnect::Chat => "multiplayer.disconnect.illegal_characters",
        Disconnect::Spam => "disconnect.spam",
        Disconnect::Flying => "multiplayer.disconnect.flying",
    };
    let mut out = Encoder::with_capacity(0x20, key.len() + 16);
    // Anonymous TAG_Compound with one TAG_String named "translate".
    out.raw(b"\x0a\x08\x00\x09translate");
    out.raw(&(key.len() as u16).to_be_bytes());
    out.raw(key.as_bytes());
    out.byte(0);
    out.finish()
}
pub fn static_time(clock_id: i32) -> Vec<u8> {
    set_time_full(0, clock_id, 6000, 0.0, 0.0)
}
pub fn set_time(clock_id: i32, ticks: i64, rate: f32) -> Vec<u8> {
    set_time_full(ticks.max(0), clock_id, ticks, 0.0, rate)
}
pub fn set_time_full(
    game_time: i64,
    clock_id: i32,
    total_ticks: i64,
    partial_tick: f32,
    rate: f32,
) -> Vec<u8> {
    let mut out = Encoder::new(0x73);
    out.raw(&game_time.to_be_bytes());
    out.varint(1);
    out.varint(clock_id);
    let mut v = total_ticks.max(0) as u64;
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.byte(b);
            break;
        }
        out.byte(b | 0x80);
    }
    out.raw(&partial_tick.to_be_bytes());
    out.raw(&rate.to_be_bytes());
    out.finish()
}
pub fn block_correction(pos: [i32; 3], state: i32) -> Vec<u8> {
    let mut out = Encoder::new(8);
    out.raw(&pack_block_pos(pos).to_be_bytes());
    out.varint(state);
    out.finish()
}

/// Vanilla 26.3 block-hit level events resolve sound and fragments from the
/// client's current block state and the mined face.
pub fn mining_hit(pos: [i32; 3], face: u8, audible: bool) -> Vec<u8> {
    let mut out = Encoder::new(0x2f);
    let event = if audible { 2020i32 } else { 2019i32 };
    out.raw(&event.to_be_bytes());
    out.raw(&pack_block_pos(pos).to_be_bytes());
    out.raw(&i32::from(face).to_be_bytes());
    out.boolean(false);
    out.finish()
}

pub fn chest_lid(pos: [i32; 3], open: bool) -> Vec<u8> {
    let mut out = Encoder::new(0x07);
    out.raw(&pack_block_pos(pos).to_be_bytes());
    out.byte(1);
    out.byte(u8::from(open));
    out.varint(245); // minecraft:chest in the block registry (not a block state)
    out.finish()
}
pub fn block_ack(sequence: i32) -> Vec<u8> {
    let mut out = Encoder::new(4);
    out.varint(sequence);
    out.finish()
}

/// Bounded literal commands with optional greedy plain-text arguments. No signed
/// argument, suggestion provider, permissions framework or vanilla command API.
/// Provenance: docs/M2C_BRIDGE_CONTRACT.md.
pub fn commands(names: &[String]) -> Vec<u8> {
    let mut out = Encoder::new(0x10);
    out.varint((1 + names.len() * 2) as i32);
    out.byte(0);
    out.varint(names.len() as i32);
    for i in 0..names.len() {
        out.varint((1 + i * 2) as i32);
    }
    for (i, name) in names.iter().enumerate() {
        out.byte(5);
        out.varint(1);
        out.varint((2 + i * 2) as i32);
        out.string(name);
        out.byte(6);
        out.varint(0);
        out.string("args");
        out.varint(5);
        out.varint(2);
    }
    out.varint(0);
    out.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unsigned_command_is_bounded_exact_and_signed_is_unsupported() {
        let mut p = Encoder::new(7);
        p.string("arena b");
        assert_eq!(
            decode(&p.finish()).unwrap(),
            Event::Command("arena b".into())
        );
        // `readUtf()`: vanilla caps the encoded length at `32767 * 4` bytes
        // and does not recount after decoding (see the `0x07` arm above).
        let mut p = Encoder::new(7);
        p.string(&"a".repeat(32767));
        assert!(decode(&p.finish()).is_ok());
        let mut p = Encoder::new(7);
        p.string(&"a".repeat(32767 * 4));
        assert!(decode(&p.finish()).is_ok());
        let mut p = Encoder::new(7);
        p.string(&"a".repeat(32767 * 4 + 1));
        assert!(decode(&p.finish()).is_err());
        assert!(decode(&[7, 1, b'a', 0]).is_err());
        assert!(decode(&[8, 0]).is_err());
        assert_eq!(commands(&[]), [16, 1, 0, 0, 0]);
        assert_eq!(
            commands(&["arena".into()]),
            [
                16, 3, 0, 1, 1, 5, 1, 2, 5, b'a', b'r', b'e', b'n', b'a', 6, 0, 4, b'a', b'r',
                b'g', b's', 5, 2, 0
            ]
        );
    }
    #[test]
    fn movement_fields_and_invalid_floats() {
        let mut b = vec![0x1f];
        for v in [1f64, 65.0, -1.0] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        for v in [90f32, -45.0] {
            b.extend_from_slice(&v.to_be_bytes());
        }
        b.push(3);
        assert_eq!(
            decode(&b).unwrap(),
            Event::Move(Movement {
                position: Some([1.0, 65.0, -1.0]),
                rotation: Some([90.0, -45.0]),
                flags: 3
            })
        );
        for end in 0..b.len() {
            assert!(decode(&b[..end]).is_err());
        }
        b[1..9].copy_from_slice(&f64::NAN.to_be_bytes());
        assert!(decode(&b).is_err());
        assert!(decode(&[0x21, 4]).is_err());
        // `ServerboundPlayerAbilitiesPacket` ignores bits outside bit 1:
        // flag byte 4 decodes as Flying(false), not a fault.
        assert!(decode(&[0x28, 4]).is_ok());
    }
    #[test]
    fn coordinate_and_control_wire_fixtures() {
        for pos in [[0, 64, 0], [-1, -64, -16], [100000, 319, -100000]] {
            assert_eq!(unpack_block_pos(pack_block_pos(pos)), pos);
        }
        assert_eq!(unload(1, -2), [0x26, 0xff, 0xff, 0xff, 0xfe, 0, 0, 0, 1]);
        assert_eq!(center(-1, 0), [0x60, 0xff, 0xff, 0xff, 0xff, 0x0f, 0]);
        let mut teleport = vec![0, 1];
        for value in [8f64, 65.0, 8.0] {
            teleport.extend_from_slice(&value.to_be_bytes());
        }
        teleport.extend_from_slice(&[0; 8]);
        assert_eq!(
            decode(&teleport).unwrap(),
            Event::Teleport {
                id: 1,
                position: [8.0, 65.0, 8.0],
                rotation: [0.0; 2]
            }
        );
        for end in 0..teleport.len() {
            assert!(decode(&teleport[..end]).is_err());
        }
        assert_eq!(
            decode(&[0x1c, 0, 0, 0, 0, 0, 0, 0, 5]).unwrap(),
            Event::KeepAlive(5)
        );
        let mut batch = vec![0x0b];
        batch.extend_from_slice(&0f32.to_be_bytes());
        for rate in [f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.0, 4.5, f32::NAN] {
            batch[1..].copy_from_slice(&rate.to_be_bytes());
            let Event::Batch(decoded) = decode(&batch).unwrap() else {
                panic!("expected chunk batch acknowledgement");
            };
            assert_eq!(decoded.to_bits(), rate.to_bits());
        }
        assert!(decode(&batch[..4]).is_err());
    }
}
