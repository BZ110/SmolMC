//! Independent wire primitives for the vanilla-likeness client.
//!
//! Written from the vanilla 26.3 codecs, not from `smolmc_protocol_777`, so the
//! suite never validates the implementation with its own encoder:
//! - VarInt/VarLong: `net/minecraft/network/VarInt.java`, `VarLong.java`
//! - Strings: `FriendlyByteBuf.readUtf` (VarInt byte length, UTF-8)
//! - BlockPos: `core/BlockPos.java` `asLong` (x:26 bits @38, z:26 @12, y:12 @0)
//! - LpVec3: `network/LpVec3.java` (read/write, ported 1:1 below)
//! - NBT: `nbt/NbtIo.readAnyTag` network form (type byte, unnamed root)
//! - Paletted containers: `world/level/chunk/PalettedContainer.read` and
//!   `Strategy.createForBlockStates/createForBiomes` bit-count configuration.
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
pub struct DecodeError(pub String);
impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
pub type R<T> = Result<T, DecodeError>;
fn err<T>(msg: impl Into<String>) -> R<T> {
    Err(DecodeError(msg.into()))
}

pub struct Rd<'a> {
    buf: &'a [u8],
    pos: usize,
}
impl<'a> Rd<'a> {
    pub fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    pub fn remaining(&self) -> usize {
        self.buf.len() - self.pos
    }
    pub fn take(&mut self, n: usize) -> R<&'a [u8]> {
        if self.remaining() < n {
            return err(format!(
                "need {n} bytes at offset {}, {} left",
                self.pos,
                self.remaining()
            ));
        }
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }
    /// The unread bytes, without consuming them.
    pub fn peek_rest(&self) -> &'a [u8] {
        &self.buf[self.pos..]
    }
    pub fn rest(&mut self) -> &'a [u8] {
        let s = &self.buf[self.pos..];
        self.pos = self.buf.len();
        s
    }
    /// Vanilla `PacketDecoder` rejects any packet with unread bytes
    /// ("was larger than I expected, found N bytes extra").
    pub fn finish(&self) -> R<()> {
        if self.remaining() != 0 {
            return err(format!("{} trailing bytes", self.remaining()));
        }
        Ok(())
    }
    pub fn u8(&mut self) -> R<u8> {
        Ok(self.take(1)?[0])
    }
    pub fn i8(&mut self) -> R<i8> {
        Ok(self.u8()? as i8)
    }
    pub fn bool(&mut self) -> R<bool> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            v => err(format!("boolean byte {v}")),
        }
    }
    pub fn i16(&mut self) -> R<i16> {
        Ok(i16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn u16(&mut self) -> R<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    pub fn i32(&mut self) -> R<i32> {
        Ok(i32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn u32(&mut self) -> R<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn i64(&mut self) -> R<i64> {
        Ok(i64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    pub fn f32(&mut self) -> R<f32> {
        Ok(f32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
    pub fn f64(&mut self) -> R<f64> {
        Ok(f64::from_be_bytes(self.take(8)?.try_into().unwrap()))
    }
    /// `VarInt.read`: at most 5 bytes.
    pub fn varint(&mut self) -> R<i32> {
        let mut value = 0u32;
        for i in 0..5 {
            let b = self.u8()?;
            value |= u32::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(value as i32);
            }
        }
        err("VarInt too big")
    }
    /// `VarLong.read`: at most 10 bytes.
    pub fn varlong(&mut self) -> R<i64> {
        let mut value = 0u64;
        for i in 0..10 {
            let b = self.u8()?;
            value |= u64::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(value as i64);
            }
        }
        err("VarLong too big")
    }
    pub fn string(&mut self) -> R<String> {
        let n = self.varint()?;
        if n < 0 {
            return err("negative string length");
        }
        let bytes = self.take(n as usize)?;
        String::from_utf8(bytes.to_vec()).map_err(|e| DecodeError(e.to_string()))
    }
    pub fn uuid(&mut self) -> R<[u8; 16]> {
        Ok(self.take(16)?.try_into().unwrap())
    }
    /// `BlockPos.of(long)`: x = v >> 38, y = v << 52 >> 52, z = v << 26 >> 38.
    pub fn block_pos(&mut self) -> R<[i32; 3]> {
        let v = self.i64()?;
        Ok([
            (v >> 38) as i32,
            ((v << 52) >> 52) as i32,
            ((v << 26) >> 38) as i32,
        ])
    }
    pub fn vec3(&mut self) -> R<[f64; 3]> {
        Ok([self.f64()?, self.f64()?, self.f64()?])
    }
    /// `LpVec3.read`, ported line-for-line.
    pub fn lp_vec3(&mut self) -> R<[f64; 3]> {
        let lowest = u64::from(self.u8()?);
        if lowest == 0 {
            return Ok([0.0; 3]);
        }
        let middle = u64::from(self.u8()?);
        let highest = u64::from(self.u32()?);
        let buffer = (highest << 16) | (middle << 8) | lowest;
        let mut scale = lowest & 3;
        if lowest & 4 == 4 {
            scale |= (u64::from(self.varint()? as u32)) << 2;
        }
        let unpack = |v: u64| ((v & 32767) as f64).min(32766.0) * 2.0 / 32766.0 - 1.0;
        let s = scale as f64;
        Ok([
            unpack(buffer >> 3) * s,
            unpack(buffer >> 18) * s,
            unpack(buffer >> 33) * s,
        ])
    }
    pub fn identifier(&mut self) -> R<String> {
        self.string()
    }
    /// Network NBT (`NbtIo.readAnyTag` with unnamed root, used by
    /// `ByteBufCodecs.TAG` and `ComponentSerialization.TRUSTED_STREAM_CODEC`).
    pub fn nbt(&mut self) -> R<Nbt> {
        let kind = self.u8()?;
        if kind == 0 {
            return Ok(Nbt::End);
        }
        self.nbt_payload(kind, 0)
    }
    fn nbt_payload(&mut self, kind: u8, depth: usize) -> R<Nbt> {
        if depth > 512 {
            return err("NBT depth > 512");
        }
        Ok(match kind {
            1 => Nbt::Byte(self.i8()?),
            2 => Nbt::Short(self.i16()?),
            3 => Nbt::Int(self.i32()?),
            4 => Nbt::Long(self.i64()?),
            5 => Nbt::Float(self.f32()?),
            6 => Nbt::Double(self.f64()?),
            7 => {
                let n = self.i32()?;
                Nbt::ByteArray(self.take(n.max(0) as usize)?.to_vec())
            }
            8 => {
                let n = self.u16()? as usize;
                let b = self.take(n)?;
                // Modified UTF-8; plain ASCII/BMP text decodes identically.
                Nbt::String(String::from_utf8_lossy(b).into_owned())
            }
            9 => {
                let elem = self.u8()?;
                let n = self.i32()?;
                let mut v = Vec::new();
                for _ in 0..n.max(0) {
                    v.push(self.nbt_payload(elem, depth + 1)?);
                }
                Nbt::List(v)
            }
            10 => {
                let mut v = Vec::new();
                loop {
                    let k = self.u8()?;
                    if k == 0 {
                        break;
                    }
                    let n = self.u16()? as usize;
                    let name = String::from_utf8_lossy(self.take(n)?).into_owned();
                    v.push((name, self.nbt_payload(k, depth + 1)?));
                }
                Nbt::Compound(v)
            }
            11 => {
                let n = self.i32()?;
                let mut v = Vec::new();
                for _ in 0..n.max(0) {
                    v.push(self.i32()?);
                }
                Nbt::IntArray(v)
            }
            12 => {
                let n = self.i32()?;
                let mut v = Vec::new();
                for _ in 0..n.max(0) {
                    v.push(self.i64()?);
                }
                Nbt::LongArray(v)
            }
            k => return err(format!("NBT tag type {k}")),
        })
    }
    /// Text component in `TRUSTED_STREAM_CODEC` form.
    pub fn text(&mut self) -> R<Text> {
        Ok(Text(self.nbt()?))
    }
    pub fn optional<T>(&mut self, f: impl FnOnce(&mut Self) -> R<T>) -> R<Option<T>> {
        if self.bool()? {
            Ok(Some(f(self)?))
        } else {
            Ok(None)
        }
    }
    /// `PalettedContainer.read` for block states (`Strategy.createForBlockStates`)
    /// or biomes (`createForBiomes`); returns the 4096 (or 64) global IDs.
    pub fn paletted(&mut self, biomes: bool) -> R<Vec<u32>> {
        let entries = if biomes { 64 } else { 4096 };
        let bits = self.u8()? as usize;
        enum Pal {
            Single(u32),
            List(Vec<u32>),
            Global,
        }
        let (storage_bits, pal) = if bits == 0 {
            (0, Pal::Single(self.varint()? as u32))
        } else if (!biomes && bits <= 8) || (biomes && bits <= 3) {
            let storage = if !biomes && bits <= 4 { 4 } else { bits };
            let n = self.varint()?;
            if n < 0 {
                return err("negative palette size");
            }
            let mut v = Vec::with_capacity(n as usize);
            for _ in 0..n {
                v.push(self.varint()? as u32);
            }
            (storage, Pal::List(v))
        } else {
            (bits, Pal::Global)
        };
        if storage_bits == 0 {
            let Pal::Single(v) = pal else { unreachable!() };
            return Ok(vec![v; entries]);
        }
        let per_long = 64 / storage_bits;
        let longs = entries.div_ceil(per_long);
        let mut raw = Vec::with_capacity(longs);
        for _ in 0..longs {
            raw.push(self.i64()? as u64);
        }
        let mask = (1u64 << storage_bits) - 1;
        let mut out = Vec::with_capacity(entries);
        for i in 0..entries {
            let word = raw[i / per_long];
            let v = ((word >> ((i % per_long) * storage_bits)) & mask) as u32;
            out.push(match &pal {
                Pal::List(p) => *p
                    .get(v as usize)
                    .ok_or_else(|| DecodeError(format!("palette index {v} >= {}", p.len())))?,
                Pal::Global => v,
                Pal::Single(_) => unreachable!(),
            });
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Nbt {
    End,
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(Vec<Nbt>),
    Compound(Vec<(String, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}
impl Nbt {
    pub fn get(&self, key: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(v) => v.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Nbt::String(s) => Some(s),
            _ => None,
        }
    }
}

/// A text component as sent (NBT). `plain()` flattens literal text and
/// renders translations as `key[arg,...]` so assertions can name both the
/// translation key and its arguments exactly.
#[derive(Debug, Clone, PartialEq)]
pub struct Text(pub Nbt);
impl Text {
    pub fn plain(&self) -> String {
        fn walk(n: &Nbt, out: &mut String) {
            match n {
                Nbt::String(s) => out.push_str(s),
                Nbt::List(v) => v.iter().for_each(|c| walk(c, out)),
                Nbt::Compound(_) => {
                    if let Some(t) = n.get("text").and_then(Nbt::as_str) {
                        out.push_str(t);
                    } else if let Some(Nbt::String(t)) = n.get("") {
                        out.push_str(t);
                    }
                    if let Some(k) = n.get("translate").and_then(Nbt::as_str) {
                        out.push_str(k);
                        if let Some(Nbt::List(args)) = n.get("with") {
                            out.push('[');
                            for (i, a) in args.iter().enumerate() {
                                if i > 0 {
                                    out.push(',');
                                }
                                walk(a, out);
                            }
                            out.push(']');
                        }
                    }
                    if let Some(Nbt::List(extra)) = n.get("extra") {
                        extra.iter().for_each(|c| walk(c, out));
                    }
                }
                Nbt::Int(i) => out.push_str(&i.to_string()),
                _ => {}
            }
        }
        let mut s = String::new();
        walk(&self.0, &mut s);
        s
    }
    pub fn translate_key(&self) -> Option<&str> {
        self.0.get("translate").and_then(Nbt::as_str)
    }
}

/// Packet writer (`FriendlyByteBuf` write side).
#[derive(Default, Clone)]
pub struct Wr(pub Vec<u8>);
impl Wr {
    pub fn packet(id: i32) -> Self {
        let mut w = Self(Vec::new());
        w.varint(id);
        w
    }
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    pub fn bool(&mut self, v: bool) -> &mut Self {
        self.u8(u8::from(v))
    }
    pub fn i16(&mut self, v: i16) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i32(&mut self, v: i32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn i64(&mut self, v: i64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn f32(&mut self, v: f32) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.0.extend_from_slice(&v.to_be_bytes());
        self
    }
    pub fn varint(&mut self, v: i32) -> &mut Self {
        let mut v = v as u32;
        loop {
            if v & !0x7f == 0 {
                self.0.push(v as u8);
                return self;
            }
            self.0.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
    }
    pub fn varlong(&mut self, v: i64) -> &mut Self {
        let mut v = v as u64;
        loop {
            if v & !0x7f == 0 {
                self.0.push(v as u8);
                return self;
            }
            self.0.push((v as u8 & 0x7f) | 0x80);
            v >>= 7;
        }
    }
    pub fn string(&mut self, s: &str) -> &mut Self {
        self.varint(s.len() as i32);
        self.0.extend_from_slice(s.as_bytes());
        self
    }
    pub fn raw(&mut self, b: &[u8]) -> &mut Self {
        self.0.extend_from_slice(b);
        self
    }
    /// `BlockPos.asLong`.
    pub fn block_pos(&mut self, p: [i32; 3]) -> &mut Self {
        let v = ((i64::from(p[0]) & 0x3ff_ffff) << 38)
            | ((i64::from(p[2]) & 0x3ff_ffff) << 12)
            | (i64::from(p[1]) & 0xfff);
        self.i64(v)
    }
    /// `LpVec3.write`, ported line-for-line.
    pub fn lp_vec3(&mut self, v: [f64; 3]) -> &mut Self {
        let s = |x: f64| {
            if x.is_nan() {
                0.0
            } else {
                x.clamp(-1.7179869183E10, 1.7179869183E10)
            }
        };
        let (x, y, z) = (s(v[0]), s(v[1]), s(v[2]));
        let m = x.abs().max(y.abs()).max(z.abs());
        if m < 3.051944088384301E-5 {
            return self.u8(0);
        }
        let scale = m.ceil() as i64;
        let partial = (scale & 3) != scale;
        let markers = if partial { (scale & 3) | 4 } else { scale };
        let pack = |v: f64| ((v * 0.5 + 0.5) * 32766.0).round() as i64;
        let buffer = markers
            | (pack(x / scale as f64) << 3)
            | (pack(y / scale as f64) << 18)
            | (pack(z / scale as f64) << 33);
        self.u8(buffer as u8);
        self.u8((buffer >> 8) as u8);
        self.i32((buffer >> 16) as i32);
        if partial {
            self.varint((scale >> 2) as i32);
        }
        self
    }
    pub fn finish(&self) -> Vec<u8> {
        self.0.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Self-check of the independent codec against hand-computed vanilla
    /// encodings (VarInt examples from `VarInt.write`; BlockPos packing from
    /// `BlockPos.asLong`). These guard the harness, not the implementation.
    #[test]
    fn harness_codec_round_trips() {
        for (v, bytes) in [
            (0, vec![0]),
            (1, vec![1]),
            (127, vec![0x7f]),
            (128, vec![0x80, 1]),
            (255, vec![0xff, 1]),
            (25565, vec![0xdd, 0xc7, 1]),
            (2097151, vec![0xff, 0xff, 0x7f]),
            (i32::MAX, vec![0xff, 0xff, 0xff, 0xff, 7]),
            (-1, vec![0xff, 0xff, 0xff, 0xff, 0x0f]),
            (i32::MIN, vec![0x80, 0x80, 0x80, 0x80, 8]),
        ] {
            let mut w = Wr::default();
            w.varint(v);
            assert_eq!(w.0, bytes, "varint {v}");
            assert_eq!(Rd::new(&bytes).varint().unwrap(), v);
        }
        for p in [
            [0, 0, 0],
            [1, 2, 3],
            [-1, -64, -1],
            [33554431, 2047, -33554432],
            [-32, 319, 31],
        ] {
            let mut w = Wr::default();
            w.block_pos(p);
            assert_eq!(Rd::new(&w.0).block_pos().unwrap(), p);
        }
        for v in [
            [0.0, 0.0, 0.0],
            [0.1, -0.2, 0.3],
            [1.5, 0.0, -3.9],
            [12.0, -7.25, 0.5],
        ] {
            let mut w = Wr::default();
            w.lp_vec3(v);
            let back = Rd::new(&w.0).lp_vec3().unwrap();
            let scale = v.iter().fold(0f64, |m, x| m.max(x.abs())).ceil().max(1.0);
            for i in 0..3 {
                // Quantization step is 2*scale/32766.
                assert!(
                    (back[i] - v[i]).abs() <= scale / 32766.0 + 1e-12,
                    "{v:?} -> {back:?}"
                );
            }
        }
    }
}
