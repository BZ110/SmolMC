//! Per-world environment state: weather, world border and force-loaded
//! chunks, plus the server tick-rate manager (`/tick`).
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - `server/level/ServerLevel.java` `advanceWeatherCycle`, `RAIN_DELAY`,
//!   `RAIN_DURATION`, `THUNDER_DELAY`, `THUNDER_DURATION`;
//!   `world/level/Level.java` `isRaining`, `getRainLevel`, `getThunderLevel`;
//!   `world/level/saveddata/WeatherData.java` (a new world starts with every
//!   timer 0, not raining).
//! - `server/MinecraftServer.java` `setWeatherParameters` (`thunderTime =
//!   rainTime`).
//! - `world/level/border/WorldBorder.java` (`Settings.DEFAULT`,
//!   `StaticBorderExtent`, `MovingBorderExtent`, `isWithinBounds`,
//!   `getDistanceToBorder`), `server/players/PlayerList.java`
//!   `addWorldborderListener` / `sendLevelInfo`.
//! - `server/ServerTickRateManager.java`, `world/TickRateManager.java`.
//!
//! DESIGN: the state of one world lives in a [`WorldEnv`] shared between
//! command handlers (which run between ticks, like vanilla's packet
//! handlers) and the world's replication task, which advances it. Nothing
//! runs per world while it is idle: the replication task asks
//! [`WorldEnv::next_due`] for the next tick that can change anything a
//! client sees (a weather ramp, a timer expiry, a border lerp) and only
//! wakes then; the ticks in between are counted down when it does wake.
//! While a world has no players its environment does not advance
//! (SmolMC's zero-idle rule; vanilla keeps ticking empty levels).
//! The movement path reads the border box through four atomics and never
//! takes the lock.
use smolmc_protocol_777::login::Encoder;
use smolmc_world::WorldId;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::time::Instant;

/// One server tick at the default rate (`TickRateManager`: 20 per second).
pub const TICK: Duration = Duration::from_millis(50);

/// Packet ids (protocol 777, `GameProtocols` clientbound play order).
mod id {
    pub const GAME_EVENT: i32 = 0x27;
    pub const INITIALIZE_BORDER: i32 = 0x2c;
    pub const SET_BORDER_CENTER: i32 = 0x5a;
    pub const SET_BORDER_LERP_SIZE: i32 = 0x5b;
    pub const SET_BORDER_SIZE: i32 = 0x5c;
    pub const SET_BORDER_WARNING_DELAY: i32 = 0x5d;
    pub const SET_BORDER_WARNING_DISTANCE: i32 = 0x5e;
    pub const SET_TIME: i32 = 0x73;
    pub const TICKING_STATE: i32 = 0x82;
    pub const TICKING_STEP: i32 = 0x83;
}

/// `ClientboundGameEventPacket` types.
pub const START_RAINING: u8 = 1;
pub const STOP_RAINING: u8 = 2;
pub const RAIN_LEVEL_CHANGE: u8 = 7;
pub const THUNDER_LEVEL_CHANGE: u8 = 8;

fn varlong(out: &mut Encoder, v: i64) {
    let mut v = v as u64;
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.byte(b);
            break;
        }
        out.byte(b | 0x80);
    }
}

pub fn game_event(event: u8, param: f32) -> Vec<u8> {
    let mut out = Encoder::with_capacity(id::GAME_EVENT, 6);
    out.byte(event);
    out.raw(&param.to_be_bytes());
    out.finish()
}

/// `ClientboundSetTimePacket(gameTime, Map.of())`: the periodic game-time
/// sync of `MinecraftServer.forceGameTimeSynchronization`.
pub fn game_time_sync(game_time: i64) -> Vec<u8> {
    let mut out = Encoder::with_capacity(id::SET_TIME, 10);
    out.raw(&game_time.to_be_bytes());
    out.varint(0);
    out.finish()
}

// ---------------------------------------------------------------------------
// Java formatting
// ---------------------------------------------------------------------------

/// `String.format(Locale.ROOT, "%.{decimals}f", value)`: Java's
/// `Formatter` rounds the shortest decimal representation HALF_UP
/// (`10.25` -> `"10.3"`, `20.5` -> `"21"`). Floats are widened to double
/// first, as `Formatter.print(float)` does.
pub fn java_fixed(value: f64, decimals: usize) -> String {
    if !value.is_finite() {
        return if value.is_nan() {
            "NaN".into()
        } else if value > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    let repr = format!("{}", value.abs());
    let (int, frac) = repr.split_once('.').unwrap_or((&repr, ""));
    let mut digits: Vec<u8> = int.bytes().chain(frac.bytes()).map(|b| b - b'0').collect();
    let int_len = int.len();
    let keep = int_len + decimals;
    if digits.len() > keep {
        let round_up = digits[keep] >= 5;
        digits.truncate(keep);
        if round_up {
            let mut i = keep;
            loop {
                if i == 0 {
                    digits.insert(0, 1);
                    break;
                }
                i -= 1;
                if digits[i] == 9 {
                    digits[i] = 0;
                } else {
                    digits[i] += 1;
                    break;
                }
            }
        }
    } else {
        digits.resize(keep, 0);
    }
    let int_digits = digits.len() - decimals;
    let mut s = String::with_capacity(digits.len() + 2);
    if value.is_sign_negative() && digits.iter().any(|&d| d != 0) {
        s.push('-');
    }
    for (i, d) in digits.iter().enumerate() {
        if i == int_digits {
            s.push('.');
        }
        s.push(char::from(b'0' + d));
    }
    s
}

// ---------------------------------------------------------------------------
// Random source
// ---------------------------------------------------------------------------

/// Per-world random source for the weather timers (`UniformInt.sample`).
/// Vanilla draws from the level's `RandomSource`; only the ranges are
/// protocol-visible.
#[derive(Clone, Debug)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed ^ 0x9e37_79b9_7f4a_7c15 | 1)
    }
    fn next(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }
    /// `UniformInt.of(min, max).sample` (`nextIntBetweenInclusive`).
    pub fn between(&mut self, min: i32, max: i32) -> i32 {
        let span = (i64::from(max) - i64::from(min) + 1) as u64;
        min + ((self.next() >> 11) % span) as i32
    }
}

/// `ServerLevel.RAIN_DELAY`.
pub const RAIN_DELAY: (i32, i32) = (12000, 180000);
/// `ServerLevel.RAIN_DURATION`.
pub const RAIN_DURATION: (i32, i32) = (12000, 24000);
/// `ServerLevel.THUNDER_DELAY`.
pub const THUNDER_DELAY: (i32, i32) = (12000, 180000);
/// `ServerLevel.THUNDER_DURATION`.
pub const THUNDER_DURATION: (i32, i32) = (3600, 15600);

// ---------------------------------------------------------------------------
// Weather
// ---------------------------------------------------------------------------

/// `WeatherData` plus the level's rain and thunder levels.
#[derive(Clone, Debug, Default)]
pub struct Weather {
    pub clear_time: i32,
    pub rain_time: i32,
    pub thunder_time: i32,
    pub raining: bool,
    pub thundering: bool,
    pub rain: f32,
    o_rain: f32,
    pub thunder: f32,
    o_thunder: f32,
}

/// `Mth.lerp(float, float, float)`.
fn lerp_f(a: f32, p0: f32, p1: f32) -> f32 {
    p0 + a * (p1 - p0)
}

impl Weather {
    /// Restores saved state with settled levels (`ServerLevel` constructor
    /// sets both levels to 1.0F when the saved flags are set).
    pub fn restored(
        clear_time: i32,
        rain_time: i32,
        thunder_time: i32,
        raining: bool,
        thundering: bool,
    ) -> Self {
        let rain = if raining { 1.0 } else { 0.0 };
        let thunder = if thundering { 1.0 } else { 0.0 };
        Self {
            clear_time,
            rain_time,
            thunder_time,
            raining,
            thundering,
            rain,
            o_rain: rain,
            thunder,
            o_thunder: thunder,
        }
    }
    /// `Level.getRainLevel(1.0F)`.
    pub fn rain_level(&self) -> f32 {
        lerp_f(1.0, self.o_rain, self.rain)
    }
    /// `Level.getThunderLevel(1.0F)` (scaled by the rain level).
    pub fn thunder_level(&self) -> f32 {
        lerp_f(1.0, self.o_thunder, self.thunder) * self.rain_level()
    }
    /// `Level.isRaining`.
    pub fn is_raining(&self) -> bool {
        f64::from(self.rain_level()) > 0.2
    }
    /// `Level.isThundering`.
    pub fn is_thundering(&self) -> bool {
        f64::from(self.thunder_level()) > 0.9
    }
    /// `MinecraftServer.setWeatherParameters`: the thunder timer always
    /// takes the rain time.
    pub fn set(&mut self, clear_time: i32, rain_time: i32, raining: bool, thundering: bool) {
        self.clear_time = clear_time;
        self.rain_time = rain_time;
        self.thunder_time = rain_time;
        self.raining = raining;
        self.thundering = thundering;
    }
    /// `ServerLevel.resetWeatherCycle` (sleeping through the night).
    pub fn reset_cycle(&mut self) {
        self.rain_time = 0;
        self.raining = false;
        self.thunder_time = 0;
        self.thundering = false;
    }
    /// One `advanceWeatherCycle`; appends the GameEvents it broadcasts.
    pub fn step(&mut self, advance: bool, rng: &mut Rng, out: &mut Vec<Vec<u8>>) {
        let was_raining = self.is_raining();
        if advance {
            if self.clear_time > 0 {
                self.clear_time -= 1;
                self.thunder_time = i32::from(!self.thundering);
                self.rain_time = i32::from(!self.raining);
                self.thundering = false;
                self.raining = false;
            } else {
                if self.thunder_time > 0 {
                    self.thunder_time -= 1;
                    if self.thunder_time == 0 {
                        self.thundering = !self.thundering;
                    }
                } else if self.thundering {
                    self.thunder_time = rng.between(THUNDER_DURATION.0, THUNDER_DURATION.1);
                } else {
                    self.thunder_time = rng.between(THUNDER_DELAY.0, THUNDER_DELAY.1);
                }
                if self.rain_time > 0 {
                    self.rain_time -= 1;
                    if self.rain_time == 0 {
                        self.raining = !self.raining;
                    }
                } else if self.raining {
                    self.rain_time = rng.between(RAIN_DURATION.0, RAIN_DURATION.1);
                } else {
                    self.rain_time = rng.between(RAIN_DELAY.0, RAIN_DELAY.1);
                }
            }
        }
        self.o_thunder = self.thunder;
        self.thunder += if self.thundering { 0.01 } else { -0.01 };
        self.thunder = self.thunder.clamp(0.0, 1.0);
        self.o_rain = self.rain;
        self.rain += if self.raining { 0.01 } else { -0.01 };
        self.rain = self.rain.clamp(0.0, 1.0);
        if self.o_rain != self.rain {
            out.push(game_event(RAIN_LEVEL_CHANGE, self.rain));
        }
        if self.o_thunder != self.thunder {
            out.push(game_event(THUNDER_LEVEL_CHANGE, self.thunder));
        }
        if was_raining != self.is_raining() {
            out.push(game_event(
                if was_raining {
                    STOP_RAINING
                } else {
                    START_RAINING
                },
                0.0,
            ));
            out.push(game_event(RAIN_LEVEL_CHANGE, self.rain));
            out.push(game_event(THUNDER_LEVEL_CHANGE, self.thunder));
        }
    }
    /// Ticks from now that certainly broadcast nothing and flip no flag.
    fn quiet_ticks(&self, advance: bool) -> u64 {
        let moving = |on: bool, level: f32, old: f32| {
            old != level || (on && level < 1.0) || (!on && level > 0.0)
        };
        if moving(self.raining, self.rain, self.o_rain)
            || moving(self.thundering, self.thunder, self.o_thunder)
        {
            return 0;
        }
        if !advance {
            return u64::MAX;
        }
        if self.clear_time > 0 {
            return if self.raining || self.thundering {
                0
            } else {
                self.clear_time as u64
            };
        }
        // A timer at 0 samples on the next tick (silent); recompute then.
        let until = |t: i32| if t > 0 { t as u64 - 1 } else { 1 };
        until(self.rain_time).min(until(self.thunder_time))
    }
    /// `PlayerList.sendLevelInfo` weather packets.
    pub fn join_packets(&self, out: &mut Vec<Vec<u8>>) {
        if self.is_raining() {
            out.push(game_event(START_RAINING, 0.0));
            out.push(game_event(RAIN_LEVEL_CHANGE, self.rain_level()));
            out.push(game_event(THUNDER_LEVEL_CHANGE, self.thunder_level()));
        }
    }
}

// ---------------------------------------------------------------------------
// World border
// ---------------------------------------------------------------------------

/// `WorldBorder.MAX_SIZE`.
pub const MAX_SIZE: f64 = 5.9999968E7;
/// `WorldBorder.MAX_CENTER_COORDINATE`.
pub const MAX_CENTER: f64 = 2.9999984E7;
/// `WorldBorder.absoluteMaxSize`: `max-world-size`
/// (`MinecraftServer.loadLevel` -> `setAbsoluteMaxSize`), default
/// 29999984. Set once at startup; read with relaxed loads.
static ABSOLUTE_MAX: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(29_999_984);

/// Applies `max-world-size` (already clamped to 1..29999984).
pub fn set_absolute_max_size(size: i32) {
    ABSOLUTE_MAX.store(
        size.clamp(1, 29_999_984),
        std::sync::atomic::Ordering::Relaxed,
    );
}

fn absolute_max() -> i32 {
    ABSOLUTE_MAX.load(std::sync::atomic::Ordering::Relaxed)
}

#[derive(Clone, Copy, Debug)]
enum Extent {
    Static(f64),
    /// `MovingBorderExtent`.
    Moving {
        from: f64,
        to: f64,
        duration: f64,
        progress: i64,
        size: f64,
    },
}

/// `WorldBorder` with `Settings.DEFAULT` applied.
#[derive(Clone, Copy, Debug)]
pub struct Border {
    pub center_x: f64,
    pub center_z: f64,
    pub damage_per_block: f64,
    pub safe_zone: f64,
    pub warning_time: i32,
    pub warning_blocks: i32,
    extent: Extent,
}

impl Default for Border {
    fn default() -> Self {
        Self {
            center_x: 0.0,
            center_z: 0.0,
            damage_per_block: 0.2,
            safe_zone: 5.0,
            warning_time: 300,
            warning_blocks: 5,
            extent: Extent::Static(MAX_SIZE),
        }
    }
}

fn clamp_abs(v: f64) -> f64 {
    let max = f64::from(absolute_max());
    v.clamp(-max, max)
}

impl Border {
    pub fn size(&self) -> f64 {
        match self.extent {
            Extent::Static(s) => s,
            Extent::Moving { size, .. } => size,
        }
    }
    pub fn lerp_time(&self) -> i64 {
        match self.extent {
            Extent::Static(_) => 0,
            Extent::Moving { progress, .. } => progress,
        }
    }
    pub fn lerp_target(&self) -> f64 {
        match self.extent {
            Extent::Static(s) => s,
            Extent::Moving { to, .. } => to,
        }
    }
    pub fn moving(&self) -> bool {
        matches!(self.extent, Extent::Moving { .. })
    }
    /// `[min_x, max_x, min_z, max_z]` at partial tick 0.
    pub fn bounds(&self) -> [f64; 4] {
        let half = self.size() / 2.0;
        [
            clamp_abs(self.center_x - half),
            clamp_abs(self.center_x + half),
            clamp_abs(self.center_z - half),
            clamp_abs(self.center_z + half),
        ]
    }
    pub fn set_size(&mut self, size: f64) {
        self.extent = Extent::Static(size);
    }
    /// `lerpSizeBetween`.
    pub fn lerp(&mut self, from: f64, to: f64, ticks: i64) {
        self.extent = if from == to {
            Extent::Static(to)
        } else {
            Extent::Moving {
                from,
                to,
                duration: ticks as f64,
                progress: ticks,
                size: from,
            }
        };
    }
    /// `WorldBorder.tick` -> `MovingBorderExtent.update`: no listener is
    /// notified when the lerp ends.
    pub fn tick(&mut self) {
        if let Extent::Moving {
            from,
            to,
            duration,
            progress,
            size,
        } = &mut self.extent
        {
            *progress -= 1;
            let p = (*duration - *progress as f64) / *duration;
            *size = if p < 1.0 {
                *from + p * (*to - *from)
            } else {
                *to
            };
            if *progress <= 0 {
                self.extent = Extent::Static(*to);
            }
        }
    }
    pub fn initialize_packet(&self) -> Vec<u8> {
        let mut out = Encoder::with_capacity(id::INITIALIZE_BORDER, 48);
        out.raw(&self.center_x.to_be_bytes());
        out.raw(&self.center_z.to_be_bytes());
        out.raw(&self.size().to_be_bytes());
        out.raw(&self.lerp_target().to_be_bytes());
        varlong(&mut out, self.lerp_time());
        out.varint(absolute_max());
        out.varint(self.warning_blocks);
        out.varint(self.warning_time);
        out.finish()
    }
    pub fn size_packet(&self) -> Vec<u8> {
        let mut out = Encoder::with_capacity(id::SET_BORDER_SIZE, 10);
        out.raw(&self.size().to_be_bytes());
        out.finish()
    }
    pub fn lerp_packet(&self) -> Vec<u8> {
        let mut out = Encoder::with_capacity(id::SET_BORDER_LERP_SIZE, 28);
        out.raw(&self.size().to_be_bytes());
        out.raw(&self.lerp_target().to_be_bytes());
        varlong(&mut out, self.lerp_time());
        out.finish()
    }
    pub fn center_packet(&self) -> Vec<u8> {
        let mut out = Encoder::with_capacity(id::SET_BORDER_CENTER, 18);
        out.raw(&self.center_x.to_be_bytes());
        out.raw(&self.center_z.to_be_bytes());
        out.finish()
    }
    pub fn warning_delay_packet(&self) -> Vec<u8> {
        let mut out = Encoder::with_capacity(id::SET_BORDER_WARNING_DELAY, 6);
        out.varint(self.warning_time);
        out.finish()
    }
    pub fn warning_distance_packet(&self) -> Vec<u8> {
        let mut out = Encoder::with_capacity(id::SET_BORDER_WARNING_DISTANCE, 6);
        out.varint(self.warning_blocks);
        out.finish()
    }
}

/// A world clock as saved: `(totalTicks, partialTick, rate, paused)`.
pub type ClockSave = (i64, f64, f32, bool);

/// The clocks a world's replication task last published
/// (`ServerClockManager` state plus the level's game time).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LiveClocks {
    pub game_time: i64,
    /// Instant at which `game_time` and both cells were current.
    pub anchor: Instant,
    pub overworld: crate::replication::ClockCell,
    pub end: Option<crate::replication::ClockCell>,
}

impl LiveClocks {
    /// `(game time, overworld, End)` at `now`; `frozen` is `!advance_time`.
    pub fn at(&self, now: Instant, frozen: bool) -> (i64, ClockSave, Option<ClockSave>) {
        let ticks =
            (now.saturating_duration_since(self.anchor).as_nanos() / TICK.as_nanos()) as i64;
        let cell = |c: &crate::replication::ClockCell| {
            let (t, p) = c.at(now, frozen);
            (t, p, c.rate, c.paused)
        };
        (
            self.game_time.saturating_add(ticks),
            cell(&self.overworld),
            self.end.as_ref().map(cell),
        )
    }
}

/// Level data a checkpoint keeps (`PrimaryLevelData`, `WeatherData`,
/// `WorldBorder.Settings`, `ServerClockManager`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LevelSave {
    pub clear_time: i32,
    pub rain_time: i32,
    pub thunder_time: i32,
    pub raining: bool,
    pub thundering: bool,
    pub center: [f64; 2],
    pub size: f64,
    pub lerp_target: f64,
    pub lerp_time: i64,
    pub damage_per_block: f64,
    pub safe_zone: f64,
    pub warning_time: i32,
    pub warning_blocks: i32,
    /// `(game time, overworld, End)`; `None` while no clock ever ran.
    pub clocks: Option<(i64, ClockSave, Option<ClockSave>)>,
}

/// Lock-free copy of the border for the movement and hazard paths.
#[derive(Default)]
pub struct BorderBox {
    /// False while the border is the default one (no checks needed).
    pub custom: AtomicBool,
    bounds: [AtomicU64; 4],
    damage: AtomicU64,
    safe_zone: AtomicU64,
}

/// A border snapshot (`WorldBorder` geometry and damage settings).
#[derive(Clone, Copy, Debug)]
pub struct BorderView {
    pub min_x: f64,
    pub max_x: f64,
    pub min_z: f64,
    pub max_z: f64,
    pub damage_per_block: f64,
    pub safe_zone: f64,
}

impl BorderBox {
    fn publish(&self, b: &Border) {
        let custom = b.size() < MAX_SIZE || b.center_x != 0.0 || b.center_z != 0.0;
        for (cell, v) in self.bounds.iter().zip(b.bounds()) {
            cell.store(v.to_bits(), Relaxed);
        }
        self.damage.store(b.damage_per_block.to_bits(), Relaxed);
        self.safe_zone.store(b.safe_zone.to_bits(), Relaxed);
        self.custom.store(custom, Relaxed);
    }
    /// The border, or `None` while it is the default one.
    pub fn view(&self) -> Option<BorderView> {
        if !self.custom.load(Relaxed) {
            return None;
        }
        let f = |c: &AtomicU64| f64::from_bits(c.load(Relaxed));
        Some(BorderView {
            min_x: f(&self.bounds[0]),
            max_x: f(&self.bounds[1]),
            min_z: f(&self.bounds[2]),
            max_z: f(&self.bounds[3]),
            damage_per_block: f(&self.damage),
            safe_zone: f(&self.safe_zone),
        })
    }
}

impl BorderView {
    /// `WorldBorder.isWithinBounds(x, z)`.
    pub fn contains(&self, x: f64, z: f64) -> bool {
        x >= self.min_x && x < self.max_x && z >= self.min_z && z < self.max_z
    }
    /// `WorldBorder.isWithinBounds(AABB)` for a player box (half width 0.3).
    pub fn contains_player(&self, x: f64, z: f64) -> bool {
        const EPS: f64 = 9.999_999_747_378_752E-6;
        self.contains(x - 0.3, z - 0.3) && self.contains(x + 0.3 - EPS, z + 0.3 - EPS)
    }
    /// `WorldBorder.getDistanceToBorder`.
    pub fn distance(&self, x: f64, z: f64) -> f64 {
        (x - self.min_x)
            .min(self.max_x - x)
            .min(z - self.min_z)
            .min(self.max_z - z)
    }
    /// `LivingEntity.baseTick` outside-border damage for a player at (x, z).
    pub fn damage_at(&self, x: f64, z: f64) -> Option<f32> {
        if self.contains_player(x, z) {
            return None;
        }
        let dist = self.distance(x, z) + self.safe_zone;
        if dist < 0.0 && self.damage_per_block > 0.0 {
            Some((-dist * self.damage_per_block).floor().max(1.0) as f32)
        } else {
            None
        }
    }
    /// A horizontal player move from `from` to `to` against the border
    /// wall (`Entity.collectAllColliders`: the shape only applies while the
    /// player is inside and close to it, `isInsideCloseToBorder`; the wall
    /// is `floor(min)`..`ceil(max)`). Returns true when the move would be
    /// clipped by more than vanilla's 0.0625 squared-distance tolerance
    /// (`ServerGamePacketListenerImpl.handleMovePlayer` "moved wrongly").
    pub fn blocks_move(&self, from: [f64; 3], to: [f64; 3]) -> bool {
        const HALF: f64 = 0.3;
        // bbMax = max(absMax(0.6, 0.6), 1.0) = 1.0.
        if !(self.distance(from[0], from[2]) < 2.0
            && from[0] >= self.min_x - 1.0
            && from[0] < self.max_x + 1.0
            && from[2] >= self.min_z - 1.0
            && from[2] < self.max_z + 1.0)
        {
            return false;
        }
        let walls = [
            (self.min_x.floor(), self.max_x.ceil()),
            (self.min_z.floor(), self.max_z.ceil()),
        ];
        let mut clipped = to;
        for (axis, (lo, hi)) in [(0usize, walls[0]), (2, walls[1])] {
            let (a, b) = (from[axis], to[axis]);
            if b > a && a + HALF <= hi + 1e-7 && b + HALF > hi {
                clipped[axis] = (hi - HALF).max(a);
            } else if b < a && a - HALF >= lo - 1e-7 && b - HALF < lo {
                clipped[axis] = (lo + HALF).min(a);
            }
        }
        let d: f64 = (0..3).map(|i| (clipped[i] - to[i]).powi(2)).sum();
        d > 0.0625
    }
}

// ---------------------------------------------------------------------------
// Tick-rate manager
// ---------------------------------------------------------------------------

/// `ServerTickRateManager` for the whole server.
pub struct TickManager {
    rate_bits: AtomicU32,
    frozen: AtomicBool,
    /// Offset from `epoch` (nanoseconds) until which frozen worlds still
    /// tick (`frozenTicksToRun`); 0 = not stepping.
    step_end: AtomicU64,
    step_ticks: AtomicI32,
    sprint: Mutex<Option<Sprint>>,
    epoch: Instant,
    /// `MinecraftServer.tickTimesNanos` (`TICK_STATS_SPAN` = 100).
    samples: [AtomicU64; 100],
    sample_at: AtomicU32,
}

#[derive(Clone, Copy, Debug)]
pub struct Sprint {
    pub ticks: u64,
    pub started: Instant,
    pub was_frozen: bool,
}

impl Default for TickManager {
    fn default() -> Self {
        Self {
            rate_bits: AtomicU32::new(20f32.to_bits()),
            frozen: AtomicBool::new(false),
            step_end: AtomicU64::new(0),
            step_ticks: AtomicI32::new(0),
            sprint: Mutex::new(None),
            epoch: Instant::now(),
            samples: std::array::from_fn(|_| AtomicU64::new(0)),
            sample_at: AtomicU32::new(0),
        }
    }
}

impl TickManager {
    pub fn rate(&self) -> f32 {
        f32::from_bits(self.rate_bits.load(Relaxed))
    }
    /// `TickRateManager.setTickRate` (`max(rate, 1)`).
    pub fn set_rate(&self, rate: f32) {
        self.rate_bits.store(rate.max(1.0).to_bits(), Relaxed);
    }
    /// `nanosecondsPerTick`.
    pub fn nanos_per_tick(&self) -> u64 {
        (1_000_000_000f64 / f64::from(self.rate())) as u64
    }
    pub fn frozen(&self) -> bool {
        self.frozen.load(Relaxed)
    }
    pub fn set_frozen(&self, frozen: bool) {
        self.frozen.store(frozen, Relaxed);
    }
    fn offset(&self, at: Instant) -> u64 {
        at.saturating_duration_since(self.epoch).as_nanos() as u64 + 1
    }
    /// `isSteppingForward` at `now`.
    pub fn stepping(&self, now: Instant) -> bool {
        let end = self.step_end.load(Relaxed);
        end != 0 && self.offset(now) <= end
    }
    /// `stepGameIfPaused`: frozen worlds run the ticks due in
    /// `(now, now + ticks]`.
    pub fn step(&self, now: Instant, ticks: i32) -> bool {
        if !self.frozen() {
            return false;
        }
        let end = now + TICK * ticks.max(0) as u32;
        self.step_end.store(self.offset(end), Relaxed);
        self.step_ticks.store(ticks, Relaxed);
        true
    }
    /// `stopStepping`.
    pub fn stop_stepping(&self, now: Instant) -> bool {
        if self.stepping(now) {
            self.step_end.store(0, Relaxed);
            self.step_ticks.store(0, Relaxed);
            true
        } else {
            false
        }
    }
    /// `TickRateManager.runsNormally` for a tick at `at`.
    pub fn runs(&self, at: Instant) -> bool {
        !self.frozen() || self.stepping(at)
    }
    /// The tick instant after which frozen worlds stop again.
    pub fn step_until(&self) -> Option<Instant> {
        let end = self.step_end.load(Relaxed);
        (end != 0).then(|| self.epoch + Duration::from_nanos(end - 1))
    }
    pub fn sprint(&self) -> Option<Sprint> {
        *self.sprint.lock().unwrap()
    }
    /// `requestGameToSprint`: returns the interrupted sprint, if any.
    pub fn start_sprint(&self, now: Instant, ticks: u64) -> Option<Sprint> {
        let mut s = self.sprint.lock().unwrap();
        let old = s.take();
        let was_frozen = old.map_or_else(|| self.frozen(), |o| o.was_frozen);
        *s = Some(Sprint {
            ticks,
            started: now,
            was_frozen,
        });
        self.set_frozen(false);
        old
    }
    /// `stopSprinting` / `finishTickSprint`: returns `(ticks per second,
    /// "%.2f" milliseconds per tick)` for `commands.tick.sprint.report`.
    pub fn stop_sprint(&self, now: Instant) -> Option<(i32, String)> {
        let sprint = self.sprint.lock().unwrap().take()?;
        let elapsed = now.saturating_duration_since(sprint.started);
        let completed = (elapsed.as_nanos() / TICK.as_nanos()).min(u128::from(sprint.ticks)) as u64;
        let ms = (elapsed.as_secs_f64() * 1000.0).max(1.0);
        let tps = (1000.0 * completed as f64 / ms) as i32;
        let mspt = if completed == 0 {
            f64::from(self.nanos_per_tick() as f32 / 1_000_000.0)
        } else {
            ms / completed as f64
        };
        self.set_frozen(sprint.was_frozen);
        Some((tps, java_fixed(mspt, 2)))
    }
    /// Records one world tick's work time (`MinecraftServer.tickTimesNanos`).
    pub fn record(&self, nanos: u64) {
        let i = self.sample_at.fetch_add(1, Relaxed) as usize % self.samples.len();
        self.samples[i].store(nanos, Relaxed);
    }
    /// Tick-time samples (unsorted).
    pub fn samples(&self) -> Vec<u64> {
        self.samples.iter().map(|s| s.load(Relaxed)).collect()
    }
    /// `MinecraftServer.getAverageTickTimeNanos`.
    pub fn average(&self) -> u64 {
        let s = self.samples();
        s.iter().sum::<u64>() / s.len() as u64
    }
    /// `ClientboundTickingStatePacket.from(manager)`.
    pub fn state_packet(&self) -> Vec<u8> {
        let mut out = Encoder::with_capacity(id::TICKING_STATE, 6);
        out.raw(&self.rate().to_be_bytes());
        out.boolean(self.frozen());
        out.finish()
    }
    /// `ClientboundTickingStepPacket.from(manager)`.
    pub fn step_packet(&self, now: Instant) -> Vec<u8> {
        let ticks = match self.step_until() {
            Some(end) if end >= now => {
                (end.saturating_duration_since(now).as_nanos() / TICK.as_nanos()) as i32
            }
            _ => 0,
        };
        let mut out = Encoder::with_capacity(id::TICKING_STEP, 6);
        out.varint(ticks);
        out.finish()
    }
    /// `ClientboundTickingStepPacket(ticks)` right after a step request.
    pub fn step_packet_for(ticks: i32) -> Vec<u8> {
        let mut out = Encoder::with_capacity(id::TICKING_STEP, 6);
        out.varint(ticks);
        out.finish()
    }
}

// ---------------------------------------------------------------------------
// Per-world state
// ---------------------------------------------------------------------------

/// Mutable environment of one world.
pub struct EnvState {
    pub weather: Weather,
    pub border: Border,
    /// `ForcedChunksSavedData` (`ChunkPos.pack`, sorted as Java longs).
    pub forced: BTreeSet<i64>,
    /// `GameRules.ADVANCE_WEATHER`, read from the world's game rules
    /// (`crate::gamerules::of`) with one atomic load per tick.
    rules: Arc<crate::gamerules::GameRules>,
    pub rng: Rng,
    /// Instant of the last processed tick; `None` while nobody is in the
    /// world.
    last: Option<Instant>,
}

/// `ChunkPos.pack`.
pub fn pack_chunk(x: i32, z: i32) -> i64 {
    (i64::from(x) & 0xffff_ffff) | ((i64::from(z) & 0xffff_ffff) << 32)
}
/// `ChunkPos.unpack`.
pub fn unpack_chunk(v: i64) -> (i32, i32) {
    (v as i32, (v >> 32) as i32)
}

/// Upper bound on ticks replayed in one wake-up (one minute); a longer
/// stall skips the rest like vanilla's "Can't keep up" catch-up limit.
const MAX_CATCH_UP: u64 = 1200;

impl EnvState {
    /// `GameRules.ADVANCE_WEATHER` of this world.
    pub fn advance_weather(&self) -> bool {
        self.rules.bool(crate::gamerules::Rule::AdvanceWeather)
    }
    fn new(seed: u64) -> Self {
        Self {
            weather: Weather::default(),
            border: Border::default(),
            forced: BTreeSet::new(),
            rules: Arc::clone(&crate::gamerules::DEFAULT),
            rng: Rng::new(seed),
            last: None,
        }
    }
    /// Advances every tick due by `now`; returns the packets they broadcast
    /// to the world, in order.
    fn advance(&mut self, tick: &TickManager, now: Instant, out: &mut Vec<Vec<u8>>) {
        let Some(last) = self.last else {
            return;
        };
        let elapsed = now.saturating_duration_since(last);
        let due = (elapsed.as_nanos() / TICK.as_nanos()) as u64;
        if due == 0 {
            return;
        }
        let run = due.min(MAX_CATCH_UP);
        let frozen = tick.frozen();
        let mut at = last + TICK * (due - run) as u32;
        for _ in 0..run {
            at += TICK;
            if frozen && !tick.stepping(at) {
                continue;
            }
            // `ServerLevel.tick`: world border, then weather.
            self.border.tick();
            let advance = self.advance_weather();
            self.weather.step(advance, &mut self.rng, out);
        }
        self.last = Some(at);
    }
    /// The next tick that can change anything observable.
    fn next_due(&self, tick: &TickManager, now: Instant) -> Option<Instant> {
        let last = self.last?;
        let mut quiet = if self.border.moving() {
            0
        } else {
            self.weather.quiet_ticks(self.advance_weather())
        };
        if tick.frozen() {
            match tick.step_until() {
                Some(end) if end > last && end > now => quiet = 0,
                _ => return None,
            }
        }
        if quiet == u64::MAX {
            return None;
        }
        let ticks = quiet.saturating_add(1).min(72_000) as u32;
        Some(last + TICK * ticks)
    }
}

/// The environment of one world.
pub struct WorldEnv {
    state: Mutex<EnvState>,
    /// Clocks published by the world's task on every clock change (read
    /// by joins and checkpoints, never per tick).
    clocks: Mutex<Option<LiveClocks>>,
    pub border_box: BorderBox,
    /// `Level.isRaining`, for the entity paths.
    pub raining: AtomicBool,
    pub tick: Arc<TickManager>,
}

impl WorldEnv {
    fn new(world: WorldId, tick: Arc<TickManager>) -> Self {
        let mut state = EnvState::new(world.0.wrapping_mul(0x9e37_79b9) ^ entropy());
        // Game rules are per world in SmolMC (`/gamerule` edits them).
        state.rules = crate::gamerules::of(world);
        let border_box = BorderBox::default();
        border_box.publish(&state.border);
        Self {
            state: Mutex::new(state),
            clocks: Mutex::new(None),
            border_box,
            raining: AtomicBool::new(false),
            tick,
        }
    }
    /// Locks the state after replaying the ticks due by `now` (their
    /// broadcasts are appended to `out`), runs `f`, then republishes the
    /// border.
    pub fn with<R>(
        &self,
        now: Instant,
        out: &mut Vec<Vec<u8>>,
        f: impl FnOnce(&mut EnvState) -> R,
    ) -> R {
        let mut s = self.state.lock().unwrap();
        s.advance(&self.tick, now, out);
        let r = f(&mut s);
        self.border_box.publish(&s.border);
        self.raining.store(s.weather.is_raining(), Relaxed);
        r
    }
    /// Replays due ticks (the world's replication task).
    pub fn advance(&self, now: Instant, out: &mut Vec<Vec<u8>>) {
        let mut s = self.state.lock().unwrap();
        let moving = s.border.moving();
        s.advance(&self.tick, now, out);
        if moving {
            self.border_box.publish(&s.border);
        }
        self.raining.store(s.weather.is_raining(), Relaxed);
    }
    /// The world has players again: ticks resume from `now`.
    pub fn resume(&self, now: Instant) {
        let mut s = self.state.lock().unwrap();
        if s.last.is_none() {
            s.last = Some(now);
        }
    }
    /// `(Level.getRainLevel(1.0F), getThunderLevel(1.0F))` as of the last
    /// processed tick (levels only move during ramps, which are processed
    /// tick by tick).
    pub fn weather_levels(&self) -> (f32, f32) {
        let s = self.state.lock().unwrap();
        (s.weather.rain_level(), s.weather.thunder_level())
    }
    /// `Level.isThundering` as of the last processed tick.
    pub fn is_thundering(&self) -> bool {
        let s = self.state.lock().unwrap();
        s.weather.is_thundering()
    }
    pub(crate) fn publish_clocks(&self, clocks: LiveClocks) {
        *self.clocks.lock().unwrap() = Some(clocks);
    }
    pub(crate) fn clocks(&self) -> Option<LiveClocks> {
        *self.clocks.lock().unwrap()
    }
    /// The level data a checkpoint stores, as of `now`.
    pub fn level_save(&self, now: Instant, frozen: bool) -> LevelSave {
        let clocks = self.clocks().map(|c| c.at(now, frozen));
        let s = self.state.lock().unwrap();
        let w = &s.weather;
        let b = &s.border;
        LevelSave {
            clear_time: w.clear_time,
            rain_time: w.rain_time,
            thunder_time: w.thunder_time,
            raining: w.raining,
            thundering: w.thundering,
            center: [b.center_x, b.center_z],
            size: b.size(),
            lerp_target: b.lerp_target(),
            lerp_time: b.lerp_time(),
            damage_per_block: b.damage_per_block,
            safe_zone: b.safe_zone,
            warning_time: b.warning_time,
            warning_blocks: b.warning_blocks,
            clocks,
        }
    }
    /// Restores a checkpoint's level data (`ServerLevel` constructor:
    /// settled weather levels, `WorldBorder.applySettings`).
    pub fn restore_level(&self, save: &LevelSave, now: Instant) {
        let mut s = self.state.lock().unwrap();
        s.weather = Weather::restored(
            save.clear_time,
            save.rain_time,
            save.thunder_time,
            save.raining,
            save.thundering,
        );
        let b = &mut s.border;
        b.center_x = save.center[0];
        b.center_z = save.center[1];
        b.damage_per_block = save.damage_per_block;
        b.safe_zone = save.safe_zone;
        b.warning_time = save.warning_time;
        b.warning_blocks = save.warning_blocks;
        if save.lerp_time > 0 {
            b.lerp(save.size, save.lerp_target, save.lerp_time);
        } else {
            b.set_size(save.size);
        }
        self.border_box.publish(&s.border);
        self.raining.store(s.weather.is_raining(), Relaxed);
        drop(s);
        if let Some((game_time, ow, end)) = save.clocks {
            let cell = |c: ClockSave| crate::replication::ClockCell {
                total: c.0,
                partial: c.1,
                anchor: now,
                rate: c.2,
                paused: c.3,
            };
            self.publish_clocks(LiveClocks {
                game_time,
                anchor: now,
                overworld: cell(ow),
                end: end.map(cell),
            });
        }
    }
    /// Nobody is left in the world: stop advancing.
    pub fn suspend(&self) {
        self.state.lock().unwrap().last = None;
    }
    pub fn next_due(&self, now: Instant) -> Option<Instant> {
        self.state.lock().unwrap().next_due(&self.tick, now)
    }
    /// `PlayerList.sendLevelInfo` border and weather parts:
    /// `(InitializeBorder, weather GameEvents)`.
    pub fn join_packets(&self, now: Instant) -> (Vec<u8>, Vec<Vec<u8>>) {
        let mut ignored = Vec::new();
        self.with(now, &mut ignored, |s| {
            let mut weather = Vec::new();
            s.weather.join_packets(&mut weather);
            (s.border.initialize_packet(), weather)
        })
    }
    /// `Level.getWorldBorderAdjustedRespawnData`: the spawn column, or the
    /// border centre when the spawn lies outside the border.
    pub fn adjusted_spawn(&self, spawn: [i32; 3]) -> Option<[i32; 2]> {
        let b = self.border_box.view()?;
        if b.contains(f64::from(spawn[0]), f64::from(spawn[2])) {
            return None;
        }
        let s = self.state.lock().unwrap();
        Some([
            s.border.center_x.floor() as i32,
            s.border.center_z.floor() as i32,
        ])
    }
}

fn entropy() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u64(0x5eed);
    h.finish()
}

/// Every world's environment plus the server tick manager.
#[derive(Default)]
pub struct Registry {
    worlds: Mutex<HashMap<WorldId, Arc<WorldEnv>>>,
    pub tick: Arc<TickManager>,
}

impl Registry {
    /// The environment of `world`, created on first use. Callers keep the
    /// `Arc`; the map is only consulted on joins, world switches and
    /// commands.
    pub fn world(&self, world: WorldId) -> Arc<WorldEnv> {
        let mut map = self.worlds.lock().unwrap();
        Arc::clone(
            map.entry(world)
                .or_insert_with(|| Arc::new(WorldEnv::new(world, Arc::clone(&self.tick)))),
        )
    }
    /// Drops the environment of a destroyed world.
    pub fn forget(&self, world: WorldId) {
        self.worlds.lock().unwrap().remove(&world);
    }
}

/// `minecraft:outside_border` in the synchronised `damage_type` registry.
pub fn outside_border_damage_type() -> Option<i32> {
    static ID: std::sync::OnceLock<Option<i32>> = std::sync::OnceLock::new();
    *ID.get_or_init(|| {
        let rows: serde_json::Value =
            serde_json::from_str(include_str!("../data/registry_names.json")).ok()?;
        let entries = rows
            .as_array()?
            .iter()
            .find(|r| r["registry"] == "minecraft:damage_type")?["entries"]
            .as_array()?;
        entries
            .iter()
            .position(|n| n.as_str() == Some("minecraft:outside_border"))
            .map(|i| i as i32)
    })
}

impl crate::Service {
    /// `PlayerList.sendLevelInfo` border and weather packets for `env`.
    pub(crate) fn env_join_packets(&self, env: &WorldEnv) -> (Vec<u8>, Vec<Vec<u8>>) {
        env.join_packets(Instant::now())
    }
    /// The spawn sent in `SetDefaultSpawnPosition`
    /// (`Level.getWorldBorderAdjustedRespawnData`; SmolMC worlds are flat
    /// at the spawn height, so the heightmap column keeps the spawn's y).
    pub(crate) fn advertised_spawn(&self, env: &WorldEnv, spawn: [f64; 3]) -> [i32; 3] {
        let s = spawn.map(|v| v as i32);
        match env.adjusted_spawn(s) {
            Some([x, z]) => [x, s[1], z],
            None => s,
        }
    }
}

/// Registry index of a synchronised `minecraft:world_clock` entry.
pub fn world_clock_id(name: &str) -> Option<i32> {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let rows: serde_json::Value =
            serde_json::from_str(include_str!("../data/registry_names.json")).unwrap_or_default();
        rows.as_array()
            .and_then(|rows| {
                rows.iter()
                    .find(|r| r["registry"] == "minecraft:world_clock")
            })
            .and_then(|r| r["entries"].as_array())
            .map(|e| {
                e.iter()
                    .filter_map(|n| n.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    });
    names.iter().position(|n| n == name).map(|i| i as i32)
}

/// `ServerClockManager.createFullSyncPacket`: every clock as
/// `(totalTicks, partialTick 0, rate)`.
pub fn clock_full_sync(game_time: i64, clocks: &[(i32, i64, f32)]) -> Vec<u8> {
    let mut out = Encoder::with_capacity(id::SET_TIME, 12 + clocks.len() * 16);
    out.raw(&game_time.to_be_bytes());
    out.varint(clocks.len() as i32);
    for &(clock, total, rate) in clocks {
        out.varint(clock);
        varlong(&mut out, total.max(0));
        out.raw(&0f32.to_be_bytes());
        out.raw(&rate.to_be_bytes());
    }
    out.finish()
}

impl crate::Service {
    /// The join `SetTime` (`PlayerList.sendLevelInfo` ->
    /// `createFullSyncPacket`): the overworld and End clocks, which tick
    /// together. A survival world's clock runs (rate 1) from the first
    /// join; other worlds keep the static 6000 at rate 0.
    pub(crate) fn env_clock_sync(
        &self,
        survival: bool,
        world: smolmc_world::WorldHandle,
    ) -> Vec<u8> {
        let (day, paused, _) = if world.id == self.seed {
            *self.world_clock.lock().unwrap()
        } else {
            (6000, false, false)
        };
        // `ServerClockInstance.packNetworkState`: rate 0 while paused or
        // while the world's `advance_time` game rule is false.
        let advancing = crate::gamerules::of(world.id).bool(crate::gamerules::Rule::AdvanceTime);
        let rate = if survival && !paused && advancing {
            1.0
        } else {
            0.0
        };
        if let Some(live) = self.commands.env.world(world.id).clocks() {
            let net = |c: ClockSave| if c.3 || !advancing { 0.0 } else { c.2 };
            let (game_time, ow, end) = live.at(Instant::now(), !advancing);
            let mut clocks = vec![(self.registries.clock_id, ow.0, net(ow))];
            if let Some(id) = world_clock_id("minecraft:the_end") {
                let e = end.unwrap_or(ow);
                clocks.push((id, e.0, net(e)));
            }
            return clock_full_sync(game_time, &clocks);
        }
        let mut clocks = vec![(self.registries.clock_id, day, rate)];
        if let Some(end) = world_clock_id("minecraft:the_end") {
            clocks.push((end, day, rate));
        }
        clock_full_sync(0, &clocks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_half_up_formatting() {
        assert_eq!(java_fixed(10.25, 1), "10.3");
        assert_eq!(java_fixed(20.5, 0), "21");
        assert_eq!(java_fixed(27.5, 0), "28");
        assert_eq!(java_fixed(0.125, 2), "0.13");
        assert_eq!(java_fixed(f64::from(0.2f32), 2), "0.20");
        assert_eq!(java_fixed(5.9999968E7, 0), "59999968");
        assert_eq!(java_fixed(-11.5, 2), "-11.50");
        assert_eq!(java_fixed(9.96, 1), "10.0");
        assert_eq!(java_fixed(0.0, 1), "0.0");
        assert_eq!(java_fixed(1.5, 2), "1.50");
        assert_eq!(java_fixed(f64::from(29_999_984f32), 2), "29999984.00");
    }

    #[test]
    fn rain_100_flips_to_thunder_on_tick_100() {
        let mut w = Weather::default();
        let mut rng = Rng::new(1);
        // Fresh world timers would sample; start from the command state.
        w.set(0, 100, true, false);
        let mut ticks = Vec::new();
        for _ in 0..100 {
            let mut out = Vec::new();
            w.step(true, &mut rng, &mut out);
            ticks.push(out);
        }
        assert_eq!(ticks[0], vec![game_event(RAIN_LEVEL_CHANGE, 0.01)]);
        assert_eq!(ticks[19][1], game_event(START_RAINING, 0.0));
        assert!(!w.raining && w.thundering);
        assert!(ticks[99].contains(&game_event(THUNDER_LEVEL_CHANGE, 0.01)));
    }

    #[test]
    fn quiet_ticks_cover_timers_and_ramps() {
        let mut w = Weather::default();
        w.set(20, 0, false, false);
        assert_eq!(w.quiet_ticks(true), 20);
        w.set(0, 50, false, false);
        assert_eq!(w.quiet_ticks(true), 49);
        assert_eq!(w.quiet_ticks(false), u64::MAX);
        w.set(0, 50, true, false);
        assert_eq!(w.quiet_ticks(true), 0);
    }

    #[test]
    fn border_lerp_and_add_semantics() {
        let mut b = Border::default();
        b.set_size(30.0);
        b.lerp(30.0, 25.0, 20);
        for _ in 0..10 {
            b.tick();
        }
        assert_eq!(b.size(), 27.5);
        assert_eq!(b.lerp_time(), 10);
        for _ in 0..10 {
            b.tick();
        }
        assert!(!b.moving());
        assert_eq!(b.size(), 25.0);
    }

    #[test]
    fn border_damage_and_walls() {
        let mut b = Border::default();
        b.set_size(10.0);
        let bx = BorderBox::default();
        bx.publish(&b);
        let v = bx.view().unwrap();
        // x 10.5: distance -5.5; buffer 5 -> 0.5 * 0.2 -> max(1, 0) = 1.
        assert_eq!(v.damage_at(10.5, 0.5), Some(1.0));
        assert_eq!(v.damage_at(7.5, 0.5), None);
        assert!(v.blocks_move([4.5, 64.0, 0.5], [5.5, 64.0, 0.5]));
        assert!(!v.blocks_move([4.5, 64.0, 0.5], [4.7, 64.0, 0.5]));
        assert!(v.blocks_move([0.5, 64.0, -4.5], [0.5, 64.0, -5.5]));
        // Already outside: free.
        assert!(!v.blocks_move([10.5, 64.0, 0.5], [12.5, 64.0, 0.5]));
    }

    fn median_ns(iters: u32, mut f: impl FnMut()) -> f64 {
        for _ in 0..iters / 10 {
            f();
        }
        let mut runs: Vec<f64> = (0..9)
            .map(|_| {
                let t = std::time::Instant::now();
                for _ in 0..iters {
                    f();
                }
                t.elapsed().as_nanos() as f64 / f64::from(iters)
            })
            .collect();
        runs.sort_by(f64::total_cmp);
        runs[4]
    }

    /// Hot-path costs (ignored; run with `cargo test --release -p
    /// smolmc-sessions --lib env::tests::bench -- --ignored --nocapture`).
    #[test]
    #[ignore = "microbenchmark"]
    fn bench_env_hot_paths() {
        use std::hint::black_box;
        let reg = Registry::default();
        let env = reg.world(WorldId(1));
        let ns = median_ns(1_000_000, || {
            let v = black_box(&env.border_box).view();
            black_box(v.map(|b| b.blocks_move([4.5, 64.0, 0.5], [5.5, 64.0, 0.5])));
        });
        println!("movement border check, default border: {ns:.2} ns");
        let mut out = Vec::new();
        env.with(Instant::now(), &mut out, |s| s.border.set_size(10.0));
        let ns = median_ns(1_000_000, || {
            let v = black_box(&env.border_box).view();
            black_box(v.map(|b| b.blocks_move([4.5, 64.0, 0.5], [5.5, 64.0, 0.5])));
        });
        println!("movement border check, 10-block border: {ns:.2} ns");
        let ns = median_ns(1_000_000, || {
            let v = black_box(&env.border_box).view();
            black_box(v.and_then(|b| b.damage_at(10.5, 0.5)));
        });
        println!("hazard border damage lookup: {ns:.2} ns");
        let mut rng = Rng::new(7);
        let ns = median_ns(1_000_000, || {
            let mut w = Weather::default();
            w.set(0, 1000, true, true);
            let mut out = Vec::with_capacity(8);
            w.step(true, &mut rng, &mut out);
            black_box(out.len());
        });
        println!("weather step during a ramp (2 packets): {ns:.1} ns");
        let ns = median_ns(1_000_000, || {
            let mut w = Weather::default();
            w.set(0, 1000, false, false);
            let mut out = Vec::new();
            w.step(true, &mut rng, &mut out);
            black_box(out.len());
        });
        println!("weather step, settled clear: {ns:.1} ns");
        let now = Instant::now();
        env.resume(now);
        let ns = median_ns(1_000_000, || {
            let mut out = Vec::new();
            env.advance(black_box(now), &mut out);
            black_box(env.next_due(now));
        });
        println!("world wake with nothing due (advance + next_due): {ns:.1} ns");
        println!("WorldEnv size: {} B", std::mem::size_of::<WorldEnv>());
    }

    #[test]
    fn outside_border_damage_type_resolves() {
        assert!(outside_border_damage_type().is_some());
    }
}
