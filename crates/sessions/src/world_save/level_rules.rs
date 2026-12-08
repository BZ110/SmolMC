//! Game rules and difficulty lock of a checkpointed world, in a sidecar
//! file next to `world.smol` so the V1-V7 checkpoint formats are
//! unchanged. A save without the sidecar restores vanilla defaults.
//!
//! Layout (big-endian): magic `SMOLGR01`, protocol version (4), difficulty
//! (1), difficulty locked (1), rule count (2), then per rule the id length
//! (1), id bytes and value (4); SHA-256 of everything before it (32).
//! Rules are stored by id, only when they differ from the default.
//!
//! VANILLA: `world/level/storage/PrimaryLevelData.java` keeps game rules,
//! `Difficulty` and `DifficultyLocked` in `level.dat`;
//! `MinecraftServer.loadLevel` calls `DedicatedServer.forceDifficulty`,
//! which resets the difficulty to the `difficulty` property (EASY) on
//! every start, ignoring the lock. Only the lock and the rules survive.
use super::{invalid, regular_or_missing, sync_directory};
use crate::gamerules::{GameRules, Rule};
use crate::wire::PROTOCOL_VERSION;
use openssl::sha::sha256;
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
};

const MAGIC: &[u8; 8] = b"SMOLGR01";
const FILE: &str = "level.smol";
const STAGING: &str = ".level.next";
const MAX_BYTES: u64 = 8 * 1024;

pub(super) fn encode(rules: &GameRules) -> Vec<u8> {
    let changed: Vec<(Rule, i32)> = rules.changed().collect();
    let mut out = Vec::with_capacity(16 + changed.len() * 40 + 32);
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
    out.extend(sha256(&out));
    out
}

/// Parsed sidecar: the difficulty lock and the non-default rules.
pub(super) struct Saved {
    pub locked: bool,
    pub rules: Vec<(Rule, i32)>,
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<Saved> {
    if bytes.len() < 16 + 32 || bytes[..8] != *MAGIC {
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
    if !rest.is_empty() {
        return Err(invalid("trailing bytes in world save level rules"));
    }
    Ok(Saved {
        locked: body[13] == 1,
        rules,
    })
}

/// Restores the sidecar of `directory` into `rules`, if there is one.
pub(super) fn restore(directory: &Path, rules: &GameRules) -> io::Result<()> {
    let path = directory.join(FILE);
    if !regular_or_missing(&path)? {
        return Ok(());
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
    Ok(())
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
        let bytes = encode(&rules);
        let saved = decode(&bytes).unwrap();
        assert!(saved.locked);
        assert_eq!(
            saved.rules,
            vec![(Rule::FallDamage, 0), (Rule::RandomTickSpeed, 7)]
        );
        let mut bad = bytes.clone();
        bad[20] ^= 1;
        assert!(decode(&bad).is_err());
        assert_eq!(encode(&GameRules::default()).len(), 16 + 32);
    }
}
