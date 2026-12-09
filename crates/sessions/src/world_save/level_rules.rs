//! Game rules and difficulty lock of a checkpointed world, in a sidecar
//! file next to `world.smol` so the V1-V7 checkpoint formats are
//! unchanged. A save without the sidecar restores vanilla defaults.
//!
//! Layout (big-endian): magic `SMOLGR02` (`SMOLGR01` is still read),
//! protocol version (4), difficulty (1), difficulty locked (1), rule count
//! (2), then per rule the id length (1), id bytes and value (4). `SMOLGR02`
//! then has the level data block (see [`LEVEL_BYTES`]): weather timers and
//! flags, the world border settings with the remaining lerp, and the game
//! time and both world clocks. SHA-256 of everything before it (32).
//! Rules are stored by id, only when they differ from the default.
//!
//! VANILLA: `world/level/storage/PrimaryLevelData.java` keeps game rules,
//! `Difficulty` and `DifficultyLocked` in `level.dat`;
//! `MinecraftServer.loadLevel` calls `DedicatedServer.forceDifficulty`,
//! which resets the difficulty to the `difficulty` property (EASY) on
//! every start, ignoring the lock. Only the lock and the rules survive.
use super::{invalid, regular_or_missing, sync_directory};
use crate::env::LevelSave;
use crate::gamerules::{GameRules, Rule};
use crate::wire::PROTOCOL_VERSION;
use openssl::sha::sha256;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

const MAGIC_V1: &[u8; 8] = b"SMOLGR01";
const MAGIC: &[u8; 8] = b"SMOLGR02";
/// Weather (3 x i32, 2 flags), border (4 x f64, i64, 2 x f64, 2 x i32),
/// clocks flag, game time, overworld clock, End flag, End clock.
const CLOCK_BYTES: usize = 8 + 8 + 4 + 1;
const LEVEL_BYTES: usize = 14 + 32 + 8 + 16 + 8 + 1 + 8 + CLOCK_BYTES + 1 + CLOCK_BYTES;
const FILE: &str = "level.smol";
const STAGING: &str = ".level.next";
const MAX_BYTES: u64 = 8 * 1024;

fn put_clock(out: &mut Vec<u8>, c: crate::env::ClockSave) {
    out.extend(c.0.to_be_bytes());
    out.extend(c.1.to_be_bytes());
    out.extend(c.2.to_be_bytes());
    out.push(u8::from(c.3));
}

fn encode_level(out: &mut Vec<u8>, l: &LevelSave) {
    for v in [l.clear_time, l.rain_time, l.thunder_time] {
        out.extend(v.to_be_bytes());
    }
    out.push(u8::from(l.raining));
    out.push(u8::from(l.thundering));
    for v in [l.center[0], l.center[1], l.size, l.lerp_target] {
        out.extend(v.to_be_bytes());
    }
    out.extend(l.lerp_time.to_be_bytes());
    out.extend(l.damage_per_block.to_be_bytes());
    out.extend(l.safe_zone.to_be_bytes());
    out.extend(l.warning_time.to_be_bytes());
    out.extend(l.warning_blocks.to_be_bytes());
    let (game_time, ow, end) = l.clocks.unwrap_or((0, (0, 0.0, 0.0, false), None));
    out.push(u8::from(l.clocks.is_some()));
    out.extend(game_time.to_be_bytes());
    put_clock(out, ow);
    out.push(u8::from(end.is_some()));
    put_clock(out, end.unwrap_or((0, 0.0, 0.0, false)));
}

struct Rd<'a>(&'a [u8]);
impl Rd<'_> {
    fn take<const N: usize>(&mut self) -> [u8; N] {
        let (a, b) = self.0.split_at(N);
        self.0 = b;
        a.try_into().unwrap()
    }
    fn i32(&mut self) -> i32 {
        i32::from_be_bytes(self.take())
    }
    fn i64(&mut self) -> i64 {
        i64::from_be_bytes(self.take())
    }
    fn f64(&mut self) -> f64 {
        f64::from_be_bytes(self.take())
    }
    fn f32(&mut self) -> f32 {
        f32::from_be_bytes(self.take())
    }
    fn flag(&mut self) -> io::Result<bool> {
        match self.take::<1>()[0] {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(invalid("invalid world save level flag")),
        }
    }
    fn clock(&mut self) -> io::Result<crate::env::ClockSave> {
        Ok((self.i64(), self.f64(), self.f32(), self.flag()?))
    }
}

fn decode_level(bytes: &[u8]) -> io::Result<LevelSave> {
    if bytes.len() != LEVEL_BYTES {
        return Err(invalid("invalid world save level data"));
    }
    let mut r = Rd(bytes);
    let (clear_time, rain_time, thunder_time) = (r.i32(), r.i32(), r.i32());
    let (raining, thundering) = (r.flag()?, r.flag()?);
    let center = [r.f64(), r.f64()];
    let (size, lerp_target, lerp_time) = (r.f64(), r.f64(), r.i64());
    let (damage_per_block, safe_zone) = (r.f64(), r.f64());
    let (warning_time, warning_blocks) = (r.i32(), r.i32());
    let has_clocks = r.flag()?;
    let game_time = r.i64();
    let ow = r.clock()?;
    let has_end = r.flag()?;
    let end = r.clock()?;
    let finite = [
        center[0],
        center[1],
        size,
        lerp_target,
        damage_per_block,
        safe_zone,
    ]
    .iter()
    .all(|v| v.is_finite())
        && ow.1.is_finite()
        && end.1.is_finite()
        && ow.2.is_finite()
        && end.2.is_finite();
    if !finite || lerp_time < 0 || size <= 0.0 {
        return Err(invalid("invalid world save level data"));
    }
    Ok(LevelSave {
        clear_time,
        rain_time,
        thunder_time,
        raining,
        thundering,
        center,
        size,
        lerp_target,
        lerp_time,
        damage_per_block,
        safe_zone,
        warning_time,
        warning_blocks,
        clocks: has_clocks.then_some((game_time, ow, has_end.then_some(end))),
    })
}

pub(super) fn encode(rules: &GameRules, level: Option<&LevelSave>) -> Vec<u8> {
    let changed: Vec<(Rule, i32)> = rules.changed().collect();
    let mut out = Vec::with_capacity(16 + changed.len() * 40 + LEVEL_BYTES + 32);
    out.extend(MAGIC);
    out.extend(PROTOCOL_VERSION.to_be_bytes());
    out.push(rules.difficulty());
    out.push(u8::from(rules.difficulty_locked()));
    out.extend((changed.len() as u16).to_be_bytes());
    for (rule, value) in changed {
        out.push(rule.id().len() as u8);
        out.extend(rule.id().as_bytes());
        out.extend(value.to_be_bytes());
    }
    if let Some(level) = level {
        encode_level(&mut out, level);
    } else {
        // Without level data the v1 layout is written.
        out[..8].copy_from_slice(MAGIC_V1);
    }
    out.extend(sha256(&out));
    out
}

/// Parsed sidecar: the difficulty lock and the non-default rules.
pub(super) struct Saved {
    pub locked: bool,
    pub rules: Vec<(Rule, i32)>,
    pub level: Option<LevelSave>,
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<Saved> {
    let v2 = bytes.len() >= 8 && bytes[..8] == *MAGIC;
    if bytes.len() < 16 + 32 || !(v2 || bytes[..8] == *MAGIC_V1) {
        return Err(invalid("unsupported world save level format"));
    }
    let (body, checksum) = bytes.split_at(bytes.len() - 32);
    if sha256(body) != checksum {
        return Err(invalid("world save level checksum mismatch"));
    }
    if body[8..12] != PROTOCOL_VERSION.to_be_bytes() || body[12] > 3 || body[13] > 1 {
        return Err(invalid("invalid world save level header"));
    }
    let count = usize::from(u16::from_be_bytes([body[14], body[15]]));
    let mut rest = &body[16..];
    let mut rules = Vec::with_capacity(count.min(crate::gamerules::COUNT));
    for _ in 0..count {
        let (&len, tail) = rest
            .split_first()
            .ok_or_else(|| invalid("truncated world save level rules"))?;
        let len = usize::from(len);
        if tail.len() < len + 4 {
            return Err(invalid("truncated world save level rules"));
        }
        let id = std::str::from_utf8(&tail[..len])
            .map_err(|_| invalid("invalid world save level rule id"))?;
        let value = i32::from_be_bytes(tail[len..len + 4].try_into().unwrap());
        rest = &tail[len + 4..];
        // A rule this build does not know, or a value outside its bounds,
        // keeps the default (`GameRules` drops unknown keys the same way).
        if let Some(rule) = Rule::by_id(id)
            && rule.deserialize(&rule.serialize(value)) == Some(value)
        {
            rules.push((rule, value));
        }
    }
    let level = if v2 {
        Some(decode_level(rest)?)
    } else if !rest.is_empty() {
        return Err(invalid("trailing bytes in world save level rules"));
    } else {
        None
    };
    Ok(Saved {
        locked: body[13] == 1,
        rules,
        level,
    })
}

/// Restores the sidecar of `directory` into `rules`, if there is one, and
/// returns its level data.
pub(super) fn restore(directory: &Path, rules: &GameRules) -> io::Result<Option<LevelSave>> {
    let path = directory.join(FILE);
    if !regular_or_missing(&path)? {
        return Ok(None);
    }
    let file = File::open(path)?;
    if file.metadata()?.len() > MAX_BYTES {
        return Err(invalid("world save level file size is outside its budget"));
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    let saved = decode(&bytes)?;
    for (rule, value) in saved.rules {
        rules.set(rule, value);
    }
    rules.set_difficulty_locked(saved.locked);
    Ok(saved.level)
}

/// Writes `bytes` as the sidecar with the checkpoint's staging pattern.
pub(super) fn write(directory: &Path, bytes: &[u8]) -> io::Result<()> {
    let target = directory.join(FILE);
    regular_or_missing(&target)?;
    let staging = directory.join(STAGING);
    if regular_or_missing(&staging)? {
        fs::remove_file(&staging)?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&staging)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&staging, &target)?;
        sync_directory(directory)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&staging);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_rules_round_trip_and_reject_corruption() {
        let rules = GameRules::default();
        rules.set(Rule::FallDamage, 0);
        rules.set(Rule::RandomTickSpeed, 7);
        rules.set_difficulty(3);
        rules.set_difficulty_locked(true);
        let bytes = encode(&rules, None);
        let saved = decode(&bytes).unwrap();
        assert!(saved.locked);
        assert!(saved.level.is_none());
        assert_eq!(
            saved.rules,
            vec![(Rule::FallDamage, 0), (Rule::RandomTickSpeed, 7)]
        );
        let mut bad = bytes.clone();
        bad[20] ^= 1;
        assert!(decode(&bad).is_err());
        assert_eq!(encode(&GameRules::default(), None).len(), 16 + 32);
    }

    #[test]
    fn level_data_round_trips_in_v2() {
        let level = LevelSave {
            clear_time: 0,
            rain_time: 37,
            thunder_time: 37,
            raining: true,
            thundering: true,
            center: [10.5, -20.5],
            size: 87.5,
            lerp_target: 50.0,
            lerp_time: 1234,
            damage_per_block: 0.5,
            safe_zone: 3.0,
            warning_time: 33,
            warning_blocks: 7,
            clocks: Some((4321, (1234, 0.0, 1.0, true), Some((99, 0.5, 0.5, false)))),
        };
        let bytes = encode(&GameRules::default(), Some(&level));
        assert_eq!(&bytes[..8], MAGIC);
        assert_eq!(bytes.len(), 16 + LEVEL_BYTES + 32);
        assert_eq!(decode(&bytes).unwrap().level, Some(level));
        let mut bad = bytes.clone();
        bad[30] ^= 1;
        assert!(decode(&bad).is_err());
    }
}
