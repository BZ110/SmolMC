//! Small server commands: `/random`, `/stopwatch`, `/version`,
//! `/transfer` and `/stop`.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `server/commands/RandomCommand.java` (`randomSample`: span checks,
//!   `roll` broadcast to every player, `reset` of named sequences),
//!   `world/RandomSequences.java` (`clear` returns the number removed).
//! - `server/commands/StopwatchCommand.java`, `world/Stopwatch.java`,
//!   `world/Stopwatches.java` (real-time milliseconds).
//! - `server/commands/VersionCommand.java` with `unz/version.json`.
//! - `server/commands/TransferCommand.java` (`ClientboundTransferPacket`,
//!   `CommandResponseTracker` feedback).
//! - `server/commands/StopCommand.java`, `server/players/PlayerList.java`
//!   `removeAll` (`multiplayer.disconnect.server_shutdown`).
//! - `server/commands/PlaySoundCommand.java` (inline variable-range sound,
//!   range `16 * max(volume, 1)`, `minVolume` relocation 2 blocks from the
//!   player), `StopSoundCommand.java`, `sounds/SoundSource.java`.
//!
//! State: one mutex for the named random sequences and the stopwatches;
//! only these commands take it.
use super::args::Value;
use super::{CommandError, Ctx, tr};
use smolmc_protocol_777::text::Arg;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::time::Instant;

type R = Result<i32, CommandError>;

#[derive(Default)]
struct Inner {
    /// `RandomSequences`: the named sequences that exist.
    sequences: BTreeSet<String>,
    /// `Stopwatches`: start instant and the time accumulated before it.
    stopwatches: BTreeMap<String, Instant>,
    rng: u64,
}

/// Server-wide state of these commands.
#[derive(Default)]
pub struct Misc {
    inner: Mutex<Inner>,
    /// `MinecraftServer.halt`: set by `/stop`, awaited by the server.
    pub stop: tokio::sync::Notify,
    pub stopping: std::sync::atomic::AtomicBool,
}

impl Inner {
    /// xorshift64*, seeded from the OS on first use (`level.getRandom()`
    /// is not protocol-visible).
    fn next(&mut self) -> u64 {
        if self.rng == 0 {
            let mut b = [0u8; 8];
            let _ = openssl::rand::rand_bytes(&mut b);
            self.rng = u64::from_ne_bytes(b) | 1;
        }
        let mut x = self.rng;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    /// `Mth.randomBetweenInclusive(random, min, max)`.
    fn between(&mut self, min: i32, max: i32) -> i32 {
        let span = (i64::from(max) - i64::from(min) + 1) as u64;
        (i64::from(min) + ((self.next() >> 11) % span) as i64) as i32
    }
}

fn id_of(ctx: &Ctx<'_>, name: &str) -> String {
    match ctx.arg(name) {
        Some(Value::Id(id)) => id.clone(),
        _ => ctx.raw(name).unwrap_or("").to_owned(),
    }
}

/// `RandomCommand`.
pub fn random(ctx: &mut Ctx<'_>) -> R {
    if ctx.literal("reset") {
        let misc = &ctx.svc.commands.misc;
        if ctx.literal("*") {
            // `RandomSequences.clear` (new defaults with a seed first).
            let count = {
                let mut m = misc.inner.lock().unwrap();
                let n = m.sequences.len() as i32;
                m.sequences.clear();
                n
            };
            ctx.success(
                tr("commands.random.reset.all.success", vec![count.into()]),
                false,
            );
            return Ok(count);
        }
        let id = id_of(ctx, "sequence");
        misc.inner.lock().unwrap().sequences.insert(id.clone());
        ctx.success(
            tr("commands.random.reset.success", vec![id.clone().into()]),
            false,
        );
        return Ok(1);
    }
    let announce = ctx.literal("roll");
    let (lo, hi) = match ctx.arg("range") {
        Some(Value::IntRange(a, b)) => (*a, *b),
        _ => (None, None),
    };
    let min = lo.map_or(i32::MIN, |v| v as i32);
    let max = hi.map_or(i32::MAX, |v| v as i32);
    let span = i64::from(max) - i64::from(min);
    if span == 0 {
        return Err(CommandError::new("commands.random.error.range_too_small"));
    }
    if span >= i64::from(i32::MAX) {
        return Err(CommandError::new("commands.random.error.range_too_large"));
    }
    let value = {
        let mut m = ctx.svc.commands.misc.inner.lock().unwrap();
        if ctx.arg("sequence").is_some() {
            // `getRandomSequence` creates the sequence on first use.
            let id = id_of(ctx, "sequence");
            m.sequences.insert(id);
        }
        m.between(min, max)
    };
    if announce {
        // `PlayerList.broadcastSystemMessage(..., false)`.
        let msg = tr(
            "commands.random.roll",
            vec![
                ctx.src.display_name().into(),
                value.into(),
                min.into(),
                max.into(),
            ],
        );
        let Ok(packet) = smolmc_protocol_777::text::system_chat(&msg, false) else {
            return Err(CommandError::new("command.failed"));
        };
        for t in ctx.svc.commands.ops.online() {
            ctx.send_to(&t, packet.clone());
        }
    } else {
        ctx.success(
            tr("commands.random.sample.success", vec![value.into()]),
            false,
        );
    }
    Ok(value)
}

/// `StopwatchCommand`.
pub fn stopwatch(ctx: &mut Ctx<'_>) -> R {
    let id = id_of(ctx, "id");
    let now = Instant::now();
    let arg = || -> Arg { id.clone().into() };
    let missing = || CommandError::with_args("commands.stopwatch.does_not_exist", vec![arg()]);
    let misc = &ctx.svc.commands.misc;
    if ctx.literal("create") {
        let created = {
            let mut m = misc.inner.lock().unwrap();
            if m.stopwatches.contains_key(&id) {
                false
            } else {
                m.stopwatches.insert(id.clone(), now);
                true
            }
        };
        if !created {
            return Err(CommandError::with_args(
                "commands.stopwatch.already_exists",
                vec![arg()],
            ));
        }
        ctx.success(tr("commands.stopwatch.create.success", vec![arg()]), true);
        return Ok(1);
    }
    if ctx.literal("query") {
        let start = misc.inner.lock().unwrap().stopwatches.get(&id).copied();
        let Some(start) = start else {
            return Err(missing());
        };
        // `Stopwatch.elapsedSeconds`: whole milliseconds / 1000.
        let millis = now.saturating_duration_since(start).as_millis() as i64;
        let seconds = millis as f64 / 1000.0;
        let scale = match ctx.arg("scale") {
            Some(Value::Double(s)) => *s,
            _ => 1.0,
        };
        ctx.success(
            tr("commands.stopwatch.query", vec![arg(), seconds.into()]),
            true,
        );
        return Ok((seconds * scale) as i32);
    }
    if ctx.literal("restart") {
        let found = misc
            .inner
            .lock()
            .unwrap()
            .stopwatches
            .get_mut(&id)
            .map(|s| *s = now)
            .is_some();
        if !found {
            return Err(missing());
        }
        ctx.success(tr("commands.stopwatch.restart.success", vec![arg()]), true);
        return Ok(1);
    }
    let removed = misc.inner.lock().unwrap().stopwatches.remove(&id).is_some();
    if !removed {
        return Err(missing());
    }
    ctx.success(tr("commands.stopwatch.remove.success", vec![arg()]), true);
    Ok(1)
}

/// `VersionCommand` (`SharedConstants.getCurrentVersion()`, `version.json`).
pub fn version(ctx: &mut Ctx<'_>) -> R {
    let line = |key: &'static str, args: Vec<Arg>| tr(key, args);
    // `Date.toString` of 2026-09-15T11:20:48Z (UTC).
    let lines = [
        line("commands.version.header", vec![]),
        line("commands.version.id", vec!["26.3".into()]),
        line("commands.version.name", vec!["26.3".into()]),
        line("commands.version.data", vec![5023i32.into()]),
        line("commands.version.series", vec!["main".into()]),
        line(
            "commands.version.protocol",
            vec![777i32.into(), "0x309".into()],
        ),
        line(
            "commands.version.build_time",
            vec!["Tue Sep 15 11:20:48 UTC 2026".into()],
        ),
        line("commands.version.pack.resource", vec!["97.1".into()]),
        line("commands.version.pack.data", vec!["121.0".into()]),
        line("commands.version.stable.yes", vec![]),
    ];
    for l in lines {
        ctx.system(l);
    }
    Ok(1)
}

/// `TransferCommand`.
pub fn transfer(ctx: &mut Ctx<'_>) -> R {
    let host = ctx.str("hostname").unwrap_or("").to_owned();
    let port = ctx.int("port").unwrap_or(25565);
    let targets = if ctx.arg("players").is_some() {
        ctx.players("players")?
    } else {
        vec![ctx.source_player()?]
    };
    let mut packet = Vec::with_capacity(host.len() + 8);
    smolmc_protocol_777::encode_varint(0x84, &mut packet);
    smolmc_protocol_777::encode_varint(host.len() as i32, &mut packet);
    packet.extend(host.as_bytes());
    smolmc_protocol_777::encode_varint(port, &mut packet);
    for t in &targets {
        ctx.send_to(t, packet.clone());
    }
    let msg = if targets.len() == 1 {
        tr(
            "commands.transfer.success.single",
            vec![
                targets[0].display_name().into(),
                host.clone().into(),
                port.into(),
            ],
        )
    } else {
        tr(
            "commands.transfer.success.multiple",
            vec![
                (targets.len() as i32).into(),
                host.clone().into(),
                port.into(),
            ],
        )
    };
    ctx.success(msg, true);
    Ok(targets.len() as i32)
}

/// `StopCommand`: feedback, then every player is disconnected with
/// `multiplayer.disconnect.server_shutdown` and the server is asked to
/// halt (`--console`/binary: the accept loop ends and saves run).
pub fn stop(ctx: &mut Ctx<'_>) -> R {
    ctx.success(tr("commands.stop.stopping", vec![]), true);
    let reason = tr("multiplayer.disconnect.server_shutdown", vec![]);
    for t in ctx.svc.commands.ops.online() {
        ctx.send_to(&t, crate::social::disconnect(&reason));
    }
    let misc = &ctx.svc.commands.misc;
    misc.stopping
        .store(true, std::sync::atomic::Ordering::Relaxed);
    misc.stop.notify_waiters();
    misc.stop.notify_one();
    Ok(1)
}

/// `SoundSource` names in ordinal order.
const SOUND_SOURCES: [&str; 11] = [
    "master", "music", "record", "weather", "block", "hostile", "neutral", "player", "ambient",
    "voice", "ui",
];

fn sound_source(ctx: &Ctx<'_>) -> Option<usize> {
    SOUND_SOURCES.iter().position(|s| ctx.literal(s))
}

/// `PlaySoundCommand.playSound`.
pub fn playsound(ctx: &mut Ctx<'_>) -> R {
    let sound = id_of(ctx, "sound");
    let source = sound_source(ctx).unwrap_or(0) as i32;
    let targets = if ctx.arg("targets").is_some() {
        ctx.players("targets")?
    } else {
        vec![ctx.source_player()?]
    };
    let pos = ctx.position("pos").unwrap_or(ctx.src.pos);
    let volume = ctx.float("volume").unwrap_or(1.0);
    let pitch = ctx.float("pitch").unwrap_or(1.0);
    let min_volume = ctx.float("minVolume").unwrap_or(0.0);
    // `SoundEvent.getRange` of a variable-range event.
    let range = f64::from(if volume > 1.0 { 16.0 * volume } else { 16.0 });
    let max_dist_sqr = range * range;
    let seed = {
        let mut m = ctx.svc.commands.misc.inner.lock().unwrap();
        m.next() as i64
    };
    let mut played = Vec::new();
    for t in &targets {
        if t.cell.world.load(std::sync::atomic::Ordering::Relaxed) != ctx.src.world.id.0 {
            continue;
        }
        let p = t.cell.pos();
        let d = [pos[0] - p[0], pos[1] - p[1], pos[2] - p[2]];
        let dist_sqr = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
        let (at, vol) = if dist_sqr > max_dist_sqr {
            if min_volume <= 0.0 {
                continue;
            }
            let dist = dist_sqr.sqrt();
            (
                [
                    p[0] + d[0] / dist * 2.0,
                    p[1] + d[1] / dist * 2.0,
                    p[2] + d[2] / dist * 2.0,
                ],
                min_volume,
            )
        } else {
            (pos, volume)
        };
        // `/playsound` sends `Holder.direct` (PlaySoundCommand.java:78) —
        // always the inline wire form, even for built-in names.
        let packet =
            smolmc_protocol_777::pvp::positioned_sound_direct(&sound, at, seed, source, vol, pitch);
        ctx.send_to(t, packet);
        played.push(t.clone());
    }
    match played.len() {
        0 => Err(CommandError::new("commands.playsound.failed")),
        1 => {
            ctx.success(
                tr(
                    "commands.playsound.success.single",
                    vec![sound.clone().into(), played[0].display_name().into()],
                ),
                true,
            );
            Ok(1)
        }
        n => {
            ctx.success(
                tr(
                    "commands.playsound.success.multiple",
                    vec![sound.clone().into(), (n as i32).into()],
                ),
                true,
            );
            Ok(n as i32)
        }
    }
}

/// `StopSoundCommand.stopSound` (`ClientboundStopSoundPacket`: flags 1 =
/// source, 2 = sound).
pub fn stopsound(ctx: &mut Ctx<'_>) -> R {
    let targets = ctx.players("targets")?;
    let source = sound_source(ctx);
    let sound = ctx.arg("sound").is_some().then(|| id_of(ctx, "sound"));
    let mut packet = Vec::with_capacity(48);
    smolmc_protocol_777::encode_varint(0x79, &mut packet);
    packet.push(u8::from(source.is_some()) | (u8::from(sound.is_some()) << 1));
    if let Some(s) = source {
        smolmc_protocol_777::encode_varint(s as i32, &mut packet);
    }
    if let Some(id) = &sound {
        smolmc_protocol_777::encode_varint(id.len() as i32, &mut packet);
        packet.extend(id.as_bytes());
    }
    for t in &targets {
        ctx.send_to(t, packet.clone());
    }
    let msg = match (source, &sound) {
        (Some(s), Some(id)) => tr(
            "commands.stopsound.success.source.sound",
            vec![id.clone().into(), SOUND_SOURCES[s].into()],
        ),
        (Some(s), None) => tr(
            "commands.stopsound.success.source.any",
            vec![SOUND_SOURCES[s].into()],
        ),
        (None, Some(id)) => tr(
            "commands.stopsound.success.sourceless.sound",
            vec![id.clone().into()],
        ),
        (None, None) => tr("commands.stopsound.success.sourceless.any", vec![]),
    };
    ctx.success(msg, true);
    Ok(targets.len() as i32)
}
