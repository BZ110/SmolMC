//! M1D-only protocol-777 fields. Evidence: docs/M1D_PROTOCOL_EVIDENCE.md.
use crate::{
    ProtocolError, Reader,
    login::{Encoder, Profile},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntitySnapshot {
    pub position: [f64; 3],
    pub rotation: [f32; 2], // yaw, pitch
    pub on_ground: bool,
    pub crouching: bool,
    pub sprinting: bool,
}

pub(crate) fn validate_chat_characters(text: &str) -> Result<(), ProtocolError> {
    if text.chars().any(|c| c < ' ' || c == '\u{7f}' || c == '§') {
        return Err(ProtocolError::IllegalChatCharacters);
    }
    Ok(())
}

pub fn chat(bytes: &[u8]) -> Result<String, ProtocolError> {
    let mut r = Reader::new(bytes);
    if r.varint()? != 0x09 {
        return Err(ProtocolError::UnexpectedPacket);
    }
    let text = r.string(256)?;
    validate_chat_characters(text)?;
    if text.trim().is_empty() {
        return Err(ProtocolError::UnexpectedPacket);
    }
    r.take(8)?; // epoch milliseconds; not a secure-chat validation claim
    r.take(8)?; // salt
    if r.boolean()? {
        r.take(256)?;
    } // fixed signature, never relayed as trusted
    // We send no signed player chat, so there are no signatures to acknowledge.
    if r.varint()? != 0 || r.take(3)? != [0, 0, 0] {
        return Err(ProtocolError::UnexpectedPacket);
    }
    r.byte()?; // last-seen checksum; no signed chain advertised
    r.finish()?;
    Ok(text.to_owned())
}

pub fn player_info(profile: &Profile) -> Vec<u8> {
    player_info_mode(profile, 1)
}
pub fn player_info_mode(profile: &Profile, mode: i32) -> Vec<u8> {
    let mut e = Encoder::new(0x47);
    e.byte(0x8f); // ADD, INITIALIZE_CHAT, GAME_MODE, LISTED, HAT; fixed 8-bit enum set
    e.varint(1);
    e.raw(&profile.uuid);
    e.string(&profile.name);
    e.varint(profile.properties.len() as i32);
    for p in &profile.properties {
        e.string(&p.name);
        e.string(&p.value);
        e.boolean(p.signature.is_some());
        if let Some(s) = &p.signature {
            e.string(s);
        }
    }
    e.boolean(false); // no remote signed-chat session/key
    e.varint(mode); // protocol GameType
    e.boolean(true); // listed
    e.boolean(true); // hat
    e.finish()
}
pub fn player_remove(uuid: &[u8; 16]) -> Vec<u8> {
    let mut e = Encoder::new(0x46);
    e.varint(1);
    e.raw(uuid);
    e.finish()
}
pub fn entity_remove(id: i32) -> Vec<u8> {
    let mut e = Encoder::new(0x4e);
    e.varint(1);
    e.varint(id);
    e.finish()
}
fn angle(value: f32) -> u8 {
    (f64::from(value).mul_add(256.0 / 360.0, 0.0).floor() as i32) as u8
}
pub fn spawn(id: i32, uuid: &[u8; 16], state: EntitySnapshot) -> Vec<u8> {
    let mut e = Encoder::new(0x01);
    e.varint(id);
    e.raw(uuid);
    e.varint(159);
    for v in state.position {
        e.raw(&v.to_be_bytes());
    }
    e.byte(0); // LPVec3 ZERO, not three legacy velocity shorts
    e.byte(angle(state.rotation[1]));
    e.byte(angle(state.rotation[0]));
    e.byte(angle(state.rotation[0]));
    e.varint(0);
    e.finish()
}
pub fn position(id: i32, state: EntitySnapshot) -> Vec<u8> {
    let mut e = Encoder::with_capacity(0x23, 40);
    e.varint(id);
    e.varint(0); // PositionPath.LINEAR
    for v in state.position {
        e.raw(&v.to_be_bytes());
    }
    for v in state.rotation {
        e.raw(&v.to_be_bytes());
    }
    e.boolean(state.on_ground);
    e.finish()
}
pub fn head(id: i32, yaw: f32) -> Vec<u8> {
    let mut e = Encoder::with_capacity(0x55, 7);
    e.varint(id);
    e.byte(angle(yaw));
    e.finish()
}
/// `ClientboundEntityPositionSyncPacket` id (absolute position).
pub const ENTITY_POSITION_SYNC: i32 = 0x23;
/// `ClientboundMoveEntityPacket.Pos` id.
pub const MOVE_ENTITY_POS: i32 = 0x36;
/// `ClientboundMoveEntityPacket.PosRot` id.
pub const MOVE_ENTITY_POS_ROT: i32 = 0x37;
/// `ClientboundMoveEntityPacket.Rot` id.
pub const MOVE_ENTITY_ROT: i32 = 0x39;
/// `ClientboundRotateHeadPacket` id.
pub const ROTATE_HEAD: i32 = 0x55;
/// `ServerEntity.TOLERANCE_LEVEL_POSITION`: squared distance from the codec
/// base below which a position counts as unchanged.
pub const POSITION_TOLERANCE_SQR: f64 = 7.62939453125E-6;
/// `ServerEntity.FORCED_TELEPORT_PERIOD`: update opportunities after which a
/// full `EntityPositionSync` is forced.
pub const FORCED_TELEPORT_PERIOD: u16 = 400;
/// `ServerEntity.FORCED_POS_UPDATE_PERIOD` (ticks).
pub const FORCED_POS_UPDATE_PERIOD: u32 = 60;
/// Largest movement packet `MoveTracker::update` writes (a position sync for a
/// five-byte entity id); callers size reusable buffers with it.
pub const MAX_MOVE_PACKET: usize = 1 + 5 + 1 + 24 + 8 + 1;

/// `Mth.packDegrees`: `(byte) floor(angle * 256F / 360F)`, in float arithmetic.
pub fn pack_degrees(angle: f32) -> u8 {
    (angle * 256.0f32 / 360.0f32).floor() as i32 as u8
}

/// `VecDeltaCodec.encode`: `Math.round(v * 4096)` (round half up).
fn encode_coordinate(v: f64) -> i64 {
    let scaled = v * 4096.0;
    let floor = scaled.floor();
    (if scaled - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }) as i64
}

/// What `MoveTracker::update` wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// Nothing changed beyond tolerance; no packet.
    None,
    /// `ClientboundMoveEntityPacket.Pos` with this 1/4096-block delta.
    Pos([i16; 3]),
    /// `ClientboundMoveEntityPacket.PosRot`.
    PosRot([i16; 3]),
    /// `ClientboundMoveEntityPacket.Rot`.
    Rot,
    /// `ClientboundEntityPositionSyncPacket` (absolute).
    Sync,
}

/// Vanilla `ServerEntity` movement state for one tracked entity: the
/// `VecDeltaCodec` base (moved only when a position-carrying packet is sent),
/// the last sent packed body and head rotations, `wasOnGround` and
/// `teleportDelay`. Plain `Copy` data; encoding writes into a caller buffer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveTracker {
    base: [f64; 3],
    yaw: u8,
    pitch: u8,
    head: u8,
    was_on_ground: bool,
    teleport_delay: u16,
}

impl MoveTracker {
    /// The `ServerEntity` constructor: base, rotations and ground state from
    /// the entity as it is paired (what the spawn packet carried).
    pub fn new(state: EntitySnapshot, head_yaw: f32) -> Self {
        Self {
            base: state.position,
            yaw: pack_degrees(state.rotation[0]),
            pitch: pack_degrees(state.rotation[1]),
            head: pack_degrees(head_yaw),
            was_on_ground: state.on_ground,
            teleport_delay: 0,
        }
    }
    /// `ServerEntity.getPositionBase`: where viewers currently have the entity.
    pub fn base(&self) -> [f64; 3] {
        self.base
    }
    /// One update opportunity of `ServerEntity.sendChanges` for an entity that
    /// is not a passenger, arrow or new-behaviour minecart, decided as
    /// `createMovePacket` does. `force_position` is the `tickCount % 60 == 0`
    /// rule. Writes the packet (id first) into `out`, which is cleared first,
    /// and returns what was written. With `MAX_MOVE_PACKET` capacity in `out`
    /// it never allocates.
    pub fn update(
        &mut self,
        id: i32,
        state: EntitySnapshot,
        force_position: bool,
        out: &mut Vec<u8>,
    ) -> Move {
        out.clear();
        let yaw = pack_degrees(state.rotation[0]);
        let pitch = pack_degrees(state.rotation[1]);
        let send_rotation = yaw != self.yaw || pitch != self.pitch;
        self.teleport_delay = self.teleport_delay.saturating_add(1);
        let p = state.position;
        let offset = [
            p[0] - self.base[0],
            p[1] - self.base[1],
            p[2] - self.base[2],
        ];
        let changed = offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2]
            >= POSITION_TOLERANCE_SQR;
        let send_position = changed || force_position;
        let kind = if self.teleport_delay <= FORCED_TELEPORT_PERIOD
            && self.was_on_ground == state.on_ground
        {
            if send_position {
                match self.delta(p) {
                    Some(d) if send_rotation => Move::PosRot(d),
                    Some(d) => Move::Pos(d),
                    None => Move::Sync,
                }
            } else if send_rotation {
                Move::Rot
            } else {
                return Move::None;
            }
        } else {
            self.was_on_ground = state.on_ground;
            self.teleport_delay = 0;
            Move::Sync
        };
        let ground = u8::from(state.on_ground);
        match kind {
            Move::Pos(d) | Move::PosRot(d) => {
                let rot = matches!(kind, Move::PosRot(_));
                crate::encode_varint(
                    if rot {
                        MOVE_ENTITY_POS_ROT
                    } else {
                        MOVE_ENTITY_POS
                    },
                    out,
                );
                crate::encode_varint(id, out);
                // `packProperties(onGround, stepCount)`: a linear path has no steps.
                out.push(ground);
                for v in d {
                    out.extend_from_slice(&v.to_be_bytes());
                }
                if rot {
                    out.extend_from_slice(&[yaw, pitch]);
                }
            }
            Move::Rot => {
                crate::encode_varint(MOVE_ENTITY_ROT, out);
                crate::encode_varint(id, out);
                out.extend_from_slice(&[ground, yaw, pitch]);
            }
            Move::Sync | Move::None => write_position_sync(out, id, state),
        }
        // `packet.hasPosition()` moves the codec base; `hasRotation()` the
        // last sent rotation (a position sync carries both).
        if kind != Move::Rot {
            self.base = p;
        }
        if !matches!(kind, Move::Pos(_)) {
            self.yaw = yaw;
            self.pitch = pitch;
        }
        kind
    }
    /// `VecDeltaCodec.tryEncode`: per-axis `round(v*4096) - round(base*4096)`,
    /// or `None` when an axis leaves the short range (`isDeltaTooBig`).
    fn delta(&self, p: [f64; 3]) -> Option<[i16; 3]> {
        let mut d = [0i16; 3];
        for (i, out) in d.iter_mut().enumerate() {
            *out = i16::try_from(encode_coordinate(p[i]) - encode_coordinate(self.base[i])).ok()?;
        }
        Some(d)
    }
    /// The `ClientboundRotateHeadPacket` step of `sendChanges`: written into
    /// `out` (cleared first) when the packed head yaw changed.
    pub fn head(&mut self, id: i32, head_yaw: f32, out: &mut Vec<u8>) -> bool {
        out.clear();
        let head = pack_degrees(head_yaw);
        if head == self.head {
            return false;
        }
        self.head = head;
        crate::encode_varint(ROTATE_HEAD, out);
        crate::encode_varint(id, out);
        out.push(head);
        true
    }
}

fn write_position_sync(out: &mut Vec<u8>, id: i32, state: EntitySnapshot) {
    crate::encode_varint(ENTITY_POSITION_SYNC, out);
    crate::encode_varint(id, out);
    out.push(0); // PositionPath.LINEAR
    for v in state.position {
        out.extend_from_slice(&v.to_be_bytes());
    }
    for v in state.rotation {
        out.extend_from_slice(&v.to_be_bytes());
    }
    out.push(u8::from(state.on_ground));
}
pub fn pose_flags(state: EntitySnapshot) -> u8 {
    (u8::from(state.crouching) << 1) | (u8::from(state.sprinting) << 3)
}
pub fn pose(id: i32, state: EntitySnapshot) -> Vec<u8> {
    pose_with_flags(id, state, pose_flags(state))
}
pub fn pose_with_flags(id: i32, state: EntitySnapshot, flags: u8) -> Vec<u8> {
    let mut e = Encoder::with_capacity(0x65, 16);
    e.varint(id);
    e.byte(0);
    e.varint(0);
    e.byte(flags);
    e.byte(6);
    e.varint(20);
    e.varint(if state.crouching { 5 } else { 0 });
    e.byte(255);
    e.finish()
}

/// Encode Modified UTF-8 string bytes wrapped in an anonymous NBT `TAG_String` (`0x08`).
pub(crate) fn write_mutf8_nbt(out: &mut Encoder, text: &str) -> Result<(), ProtocolError> {
    let mut bytes = Vec::with_capacity(text.len());
    for u in text.encode_utf16() {
        match u {
            1..=0x7f => bytes.push(u as u8),
            0..=0x7ff => {
                bytes.push(0xc0 | (u >> 6) as u8);
                bytes.push(0x80 | (u & 63) as u8);
            }
            _ => {
                bytes.push(0xe0 | (u >> 12) as u8);
                bytes.push(0x80 | ((u >> 6) & 63) as u8);
                bytes.push(0x80 | (u & 63) as u8);
            }
        }
    }
    let len = u16::try_from(bytes.len()).map_err(|_| ProtocolError::StringTooLong)?;
    out.byte(8);
    out.raw(&len.to_be_bytes());
    out.raw(&bytes);
    Ok(())
}

/// Anonymous NBT TAG_String. Java NBT uses modified UTF-8 over UTF-16 code units,
/// including surrogate pairs, rather than the packet String's UTF-8 encoding.
pub fn system(text: &str) -> Result<Vec<u8>, ProtocolError> {
    let mut e = Encoder::new(0x7c);
    write_mutf8_nbt(&mut e, text)?;
    e.boolean(false);
    Ok(e.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_adversarial_play_inputs_never_panic() {
        let mut state = 0x98a5_1132u32;
        for n in 0..20000 {
            let len = n % 1024;
            let mut bytes = Vec::with_capacity(len);
            for _ in 0..len {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                bytes.push((state >> 24) as u8);
            }
            let _ = crate::play::decode(&bytes);
        }
        assert_eq!(
            crate::play::decode(&[1, 7]),
            Ok(crate::play::Event::Ignored)
        );
        assert!(crate::play::decode(&[1]).is_err());
        assert!(crate::play::decode(&[1, 0xff, 0xff, 0xff, 0xff, 15]).is_err());
        assert!(crate::play::decode(&[1, 7, 0]).is_err());
    }
    fn packet(text: &str, signed: bool) -> Vec<u8> {
        let mut e = Encoder::new(9);
        e.string(text);
        e.raw(&[0; 16]);
        e.boolean(signed);
        if signed {
            e.raw(&[7; 256]);
        }
        e.varint(0);
        e.raw(&[0; 3]);
        e.byte(1);
        e.finish()
    }
    #[test]
    fn chat_bounds_complete_fields_and_malformed_cases() {
        for signed in [false, true] {
            let b = packet("hello 😀", signed);
            assert_eq!(chat(&b).unwrap(), "hello 😀");
            for n in 0..b.len() {
                assert!(chat(&b[..n]).is_err());
            }
            let mut trailing = b;
            trailing.push(0);
            assert!(chat(&trailing).is_err());
        }
        for text in ["", " ", "fake\nname", "§aGreen"] {
            assert!(chat(&packet(text, false)).is_err());
        }
        assert!(chat(&packet(&"a".repeat(257), false)).is_err());
        let mut b = packet("ok", false);
        let n = b.len();
        b[n - 5] = 1;
        assert!(chat(&b).is_err());
    }
    #[test]
    fn java_modified_utf8_literal_and_wire_controls() {
        assert_eq!(
            system("A\0😀").unwrap(),
            [
                0x7c, 8, 0, 9, 65, 0xc0, 0x80, 0xed, 0xa0, 0xbd, 0xed, 0xb8, 0x80, 0
            ]
        );
        let state = EntitySnapshot {
            position: [1., 65., -2.],
            rotation: [90., -45.],
            on_ground: true,
            crouching: true,
            sprinting: false,
        };
        let b = spawn(7, &[1; 16], state);
        assert_eq!(&b[18..20], &[0x9f, 1]);
        assert_eq!(&b[b.len() - 5..], &[0, 224, 64, 64, 0]);
        let b = position(7, state);
        assert_eq!(&b[..3], &[0x23, 7, 0]);
        assert_eq!(b.len(), 36);
        assert_eq!(head(7, -90.), [0x55, 7, 192]);
        assert_eq!(pose(7, state), [0x65, 7, 0, 0, 2, 6, 20, 5, 255]);
        assert_eq!(entity_remove(7), [0x4e, 1, 7]);
    }
    fn snap(position: [f64; 3], rotation: [f32; 2], on_ground: bool) -> EntitySnapshot {
        EntitySnapshot {
            position,
            rotation,
            on_ground,
            crouching: false,
            sprinting: false,
        }
    }
    #[test]
    fn move_tracker_follows_server_entity_create_move_packet() {
        let start = snap([0.5, 64.0, 0.5], [0.0, 0.0], true);
        let mut t = MoveTracker::new(start, 0.0);
        let mut out = Vec::with_capacity(MAX_MOVE_PACKET);
        let cap = out.capacity();
        // Unchanged (or within tolerance): nothing.
        assert_eq!(t.update(7, start, false, &mut out), Move::None);
        assert!(out.is_empty());
        assert_eq!(
            t.update(
                7,
                snap([0.5, 64.0, 0.501], [0.0, 0.0], true),
                false,
                &mut out
            ),
            Move::None
        );
        // `tickCount % 60` forces a zero-delta Pos.
        assert_eq!(t.update(7, start, true, &mut out), Move::Pos([0, 0, 0]));
        assert_eq!(out, [0x36, 7, 1, 0, 0, 0, 0, 0, 0]);
        // A 0.2-block step: Pos with round(v * 4096) deltas.
        let step = snap([0.5, 64.0, 0.7], [0.0, 0.0], true);
        assert_eq!(t.update(7, step, false, &mut out), Move::Pos([0, 0, 819]));
        assert_eq!(out, [0x36, 7, 1, 0, 0, 0, 0, 0x03, 0x33]);
        assert_eq!(t.base(), [0.5, 64.0, 0.7]);
        // Rotation only (packs to 1): Rot, base unchanged.
        let turned = snap([0.5, 64.0, 0.7], [1.40625, 0.0], true);
        assert_eq!(t.update(7, turned, false, &mut out), Move::Rot);
        assert_eq!(out, [0x39, 7, 1, 1, 0]);
        // 1.5 still packs to 1: nothing.
        assert_eq!(
            t.update(7, snap([0.5, 64.0, 0.7], [1.5, 0.0], true), false, &mut out),
            Move::None
        );
        // Position and rotation together: PosRot.
        let both = snap([0.5, 64.0, 0.5], [0.0, 45.0], true);
        assert_eq!(
            t.update(7, both, false, &mut out),
            Move::PosRot([0, 0, -819])
        );
        assert_eq!(out[out.len() - 2..], [0, 32]);
        // Exactly 32767 units fits; 32768 switches to a position sync.
        let far = snap([0.5 + 32767.0 / 4096.0, 64.0, 0.5], [0.0, 45.0], true);
        assert_eq!(t.update(7, far, false, &mut out), Move::Pos([32767, 0, 0]));
        let too_far = snap([0.5 + 32767.0 / 4096.0 + 8.0, 64.0, 0.5], [0.0, 45.0], true);
        assert_eq!(t.update(7, too_far, false, &mut out), Move::Sync);
        assert_eq!(out[..3], [0x23, 7, 0]);
        assert_eq!(out.len(), 36);
        assert_eq!(t.base(), too_far.position);
        // A ground change is a full sync even without movement; later
        // airborne moves are deltas again.
        let air = snap(too_far.position, [0.0, 45.0], false);
        assert_eq!(t.update(7, air, false, &mut out), Move::Sync);
        assert_eq!(*out.last().unwrap(), 0);
        let mut up = air;
        up.position[1] += 0.5;
        assert_eq!(t.update(7, up, false, &mut out), Move::Pos([0, 2048, 0]));
        assert_eq!(out[2], 0);
        // Every 401st opportunity forces a sync (`teleportDelay > 400`).
        let mut syncs = 0;
        for _ in 0..801 {
            if t.update(7, up, false, &mut out) == Move::Sync {
                syncs += 1;
            }
        }
        assert_eq!(syncs, 2);
        assert_eq!(out.capacity(), cap, "encoding never reallocates");
        // Head rotation only when the packed head yaw changes.
        assert!(!t.head(7, 1.40, &mut out));
        assert!(t.head(7, 1.40625, &mut out));
        assert_eq!(out, [0x55, 7, 1]);
        assert!(!t.head(7, 1.5, &mut out));
    }
    #[test]
    fn delta_coordinates_round_half_up_like_java() {
        // `Math.round(-0.5) == 0`, `Math.round(0.5) == 1`.
        assert_eq!(encode_coordinate(-0.5 / 4096.0), 0);
        assert_eq!(encode_coordinate(0.5 / 4096.0), 1);
        assert_eq!(encode_coordinate(-1.5 / 4096.0), -1);
        assert_eq!(encode_coordinate(-30_000_000.0), -30_000_000 * 4096);
        assert_eq!(pack_degrees(-90.0), 192);
        assert_eq!(pack_degrees(359.9), 255);
        assert_eq!(pack_degrees(360.0), 0);
    }
}
