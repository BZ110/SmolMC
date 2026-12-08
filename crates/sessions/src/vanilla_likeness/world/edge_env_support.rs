//! Shared setup for the time / weather / sleep / world-border edge cases
//! (`edge_env_*`). Status: **Awaiting validation**.
//!
//! Every scenario runs on both backends (`harness::backend::Backend`): each
//! SmolMC `#[tokio::test]` has an `#[ignore]`d stock witness running the same
//! scenario against unmodified vanilla 26.3 (`dual!`). The stock server is
//! frozen (`tick freeze`) right after start, so level ticks (clocks, weather,
//! world border lerp) only advance through `Backend::tick` / `tick_bulk`.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`)
//! - Commands are handled between ticks: `ServerGamePacketListenerImpl
//!   .handleChatCommand` runs on the server thread through
//!   `PacketUtils.ensureRunningOnSameThread` (outside `tickChildren`), so a
//!   command's effect is visible before the next level tick. `run` therefore
//!   never advances game time.
//! - `commands/CommandSourceStack.java` `sendSuccess` / `sendFailure`
//!   (failure = `Component.empty().append(message)` in red) and
//!   `broadcastToAdmins` (`chat.type.admin`, sent to *other* operators).
//! - `commands/Commands.java` `finishParsing`: a parse error sends the raw
//!   exception message, then a second failure line ending in
//!   `command.context.here`.
//! - `network/chat/contents/TranslatableContents.java` `ARG_CODEC`: Number /
//!   Boolean / String arguments are encoded as primitives; NBT lists of mixed
//!   types wrap each element as `{"": value}`.
//! - `world/clock/ClockNetworkState.java` (`VarLong totalTicks, FLOAT
//!   partialTick, FLOAT rate`), `network/protocol/game/ClientboundSetTimePacket
//!   .java` (`LONG gameTime`, map `Holder<WorldClock>` -> state; the holder is
//!   an index into the synchronised `minecraft:world_clock` registry).

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::{Nbt, Text};
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::{Client, Event, fmt_events, operator_gate_reached};

/// Generates one SmolMC test and one stock witness per scenario call.
/// The stock server is frozen before the scenario starts.
macro_rules! dual {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {$(
        $(#[$m])*
        #[tokio::test(start_paused = true)]
        async fn $smol() {
            let b = Backend::smolmc(Spec::survival()).await;
            $scenario(&b $(, $arg)*).await;
        }
        $(#[$m])*
        #[tokio::test]
        #[ignore = "requires stock vanilla 26.3"]
        async fn $stock() {
            let b = Backend::stock("smolmc-flat").await;
            b.freeze().await;
            $scenario(&b $(, $arg)*).await;
        }
    )*};
}
pub(super) use dual;

// ---------------------------------------------------------------------------
// Players and commands
// ---------------------------------------------------------------------------

/// Joins `name` and grants it vanilla operator status (console `/op` on
/// stock, `Server::grant_operator` on SmolMC), then waits for the grant to be
/// visible over the wire (own `EntityEvent 28`, then `Commands`).
pub(super) async fn op_join(b: &Backend, name: &str) -> Client {
    let c = b.join(name).await;
    match b {
        Backend::SmolMc(s) => s.grant_operator(&c).await,
        Backend::Stock(s) => {
            let mark = c.mark();
            s.op(name).await;
            let entity = c.entity();
            for _ in 0..20 {
                if operator_gate_reached(&c.events_since(mark), entity) {
                    break;
                }
                s.quiet().await;
            }
            assert!(
                operator_gate_reached(&c.events_since(mark), entity),
                "ENV: stock `/op {name}` produced no EntityEvent 28 + Commands"
            );
        }
    }
    c
}

/// Runs a stock console command (fixture only; never the behaviour under
/// test). No-op on SmolMC, which has no console source.
pub(super) async fn stock_console(b: &Backend, cmd: &str, expect: &str) {
    if let Backend::Stock(s) = b {
        s.run(cmd, expect).await;
        s.quiet().await;
    }
}

/// Sends `/command` from `c` without advancing game time and returns every
/// event since it was sent. Waits (bounded) until at least one feedback line
/// (success or failure, not `chat.type.admin`) arrived.
pub(super) async fn run(b: &Backend, c: &Client, command: &str) -> Vec<Event> {
    let mark = c.mark();
    c.send(out::chat_command(command));
    for _ in 0..20 {
        b.quiet().await;
        if !feedback(&c.events_since(mark)).is_empty() {
            break;
        }
    }
    b.quiet().await;
    let ev = c.events_since(mark);
    assert!(
        !feedback(&ev).is_empty(),
        "`/{command}` produced no feedback without a game tick (vanilla handles commands between ticks):\n{}",
        fmt_events(&ev)
    );
    ev
}

/// Runs `/command` and asserts that its first feedback line is exactly
/// `want` (key and arguments). Returns all events.
pub(super) async fn expect_fb(b: &Backend, c: &Client, command: &str, want: Tr) -> Vec<Event> {
    let ev = run(b, c, command).await;
    let fb = feedback(&ev);
    assert_eq!(
        fb.first(),
        Some(&want),
        "`/{command}`: vanilla feedback {want:?}, got {fb:?}"
    );
    ev
}

// ---------------------------------------------------------------------------
// Translated chat
// ---------------------------------------------------------------------------

/// A translation argument: text, or a number (all numeric NBT tags compare
/// by value; the client renders `Integer`/`Long`/`Float`/`Double` with
/// `String.valueOf`, so only the value is protocol-visible).
#[derive(Clone, Debug, PartialEq)]
pub(super) enum A {
    S(String),
    N(f64),
}
pub(super) fn s(v: &str) -> A {
    A::S(v.to_owned())
}
pub(super) fn n(v: f64) -> A {
    A::N(v)
}

/// First translatable component of a chat line: key and arguments.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Tr {
    pub key: String,
    pub args: Vec<A>,
}
pub(super) fn tr(key: &str, args: &[A]) -> Tr {
    Tr {
        key: key.to_owned(),
        args: args.to_vec(),
    }
}

fn find_translate(n: &Nbt) -> Option<&Nbt> {
    if n.get("translate").is_some() {
        return Some(n);
    }
    match n.get("extra") {
        Some(Nbt::List(items)) => items.iter().find_map(find_translate),
        _ => None,
    }
}

fn arg_of(v: &Nbt) -> A {
    match v {
        Nbt::String(t) => A::S(t.clone()),
        Nbt::Byte(x) => A::N(f64::from(*x)),
        Nbt::Short(x) => A::N(f64::from(*x)),
        Nbt::Int(x) => A::N(f64::from(*x)),
        Nbt::Long(x) => A::N(*x as f64),
        Nbt::Float(x) => A::N(f64::from(*x)),
        Nbt::Double(x) => A::N(*x),
        Nbt::Compound(_) => match v.get("") {
            Some(inner) => arg_of(inner),
            None => A::S(Text(v.clone()).plain()),
        },
        other => A::S(format!("{other:?}")),
    }
}

/// The first translation in `text` (root or nested `extra`).
pub(super) fn tr_of(text: &Text) -> Option<Tr> {
    let node = find_translate(&text.0)?;
    let key = node.get("translate")?.as_str()?.to_owned();
    let args = match node.get("with") {
        Some(Nbt::List(a)) => a.iter().map(arg_of).collect(),
        _ => Vec::new(),
    };
    Some(Tr { key, args })
}

/// Non-overlay command feedback lines (`chat.type.admin` echoes of other
/// operators' / the console's commands excluded).
pub(super) fn feedback(ev: &[Event]) -> Vec<Tr> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => tr_of(text),
            _ => None,
        })
        .filter(|t| t.key != "chat.type.admin")
        .collect()
}

/// Overlay (action bar) system messages.
pub(super) fn overlays(ev: &[Event]) -> Vec<Tr> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: true,
            } => tr_of(text),
            _ => None,
        })
        .collect()
}

/// Every non-overlay translation key (admin echoes included).
pub(super) fn chat_keys(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SystemChat {
                text,
                overlay: false,
            } => tr_of(text).map(|t| t.key),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Clocks
// ---------------------------------------------------------------------------

/// Registry index of a `minecraft:world_clock` entry as synchronised to `c`.
pub(super) fn clock_id(c: &Client, name: &str) -> i32 {
    let st = c.st();
    st.registry_index("minecraft:world_clock", name)
        .unwrap_or_else(|| {
            panic!(
                "world_clock registry entry {name} not synchronised (have {:?})",
                st.registries.get("minecraft:world_clock")
            )
        })
}

/// `(game_time, clocks)` of every `SetTime` carrying clock updates.
pub(super) type ClockState = (i32, i64, f32, f32);
pub(super) fn clock_packets(ev: &[Event]) -> Vec<(i64, Vec<ClockState>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::SetTime { game_time, clocks } if !clocks.is_empty() => {
                let mut c = clocks.clone();
                c.sort_by_key(|x| x.0);
                Some((*game_time, c))
            }
            _ => None,
        })
        .collect()
}

/// Latest `SetTime.gameTime` (any packet, periodic included).
pub(super) fn last_game_time(ev: &[Event]) -> Option<i64> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::SetTime { game_time, .. } => Some(*game_time),
        _ => None,
    })
}

// ---------------------------------------------------------------------------
// Weather model (bit-faithful port of ServerLevel.advanceWeatherCycle)
// ---------------------------------------------------------------------------

pub(super) const START_RAINING: u8 = 1;
pub(super) const STOP_RAINING: u8 = 2;
pub(super) const RAIN_LEVEL: u8 = 7;
pub(super) const THUNDER_LEVEL: u8 = 8;

/// Stand-in for a timer `ServerLevel.advanceWeatherCycle` samples from an
/// `IntProvider` (`RAIN_DELAY`/`RAIN_DURATION` >= 12000,
/// `THUNDER_DELAY` >= 12000, `THUNDER_DURATION` >= 3600). Scenarios using
/// the model stay well below 3600 ticks after any sample, so the sampled
/// value never expires inside the window and need not be known.
const SAMPLED: i32 = 1 << 30;

/// `WeatherData` + `Level` rain/thunder levels.
#[derive(Clone, Debug)]
pub(super) struct Wx {
    pub clear: i32,
    pub rain_t: i32,
    pub thunder_t: i32,
    pub raining: bool,
    pub thundering: bool,
    pub rain: f32,
    pub o_rain: f32,
    pub thunder: f32,
    pub o_thunder: f32,
}

/// `Mth.lerp(float, float, float)` = `p0 + a * (p1 - p0)`.
fn lerp_f(a: f32, p0: f32, p1: f32) -> f32 {
    p0 + a * (p1 - p0)
}

impl Wx {
    /// A world that has been clear since creation (levels 0, timers sampled).
    pub fn fresh() -> Self {
        Self {
            clear: 0,
            rain_t: SAMPLED,
            thunder_t: SAMPLED,
            raining: false,
            thundering: false,
            rain: 0.0,
            o_rain: 0.0,
            thunder: 0.0,
            o_thunder: 0.0,
        }
    }
    /// `MinecraftServer.setWeatherParameters(clearTime, rainTime, raining,
    /// thundering)`: note `thunderTime = rainTime`.
    pub fn set(&mut self, clear: i32, rain_t: i32, raining: bool, thundering: bool) {
        self.clear = clear;
        self.rain_t = rain_t;
        self.thunder_t = rain_t;
        self.raining = raining;
        self.thundering = thundering;
    }
    /// `Level.isRaining`: `(double) getRainLevel(1.0F) > 0.2D`.
    pub fn is_raining(&self) -> bool {
        f64::from(lerp_f(1.0, self.o_rain, self.rain)) > 0.2
    }
    /// `Level.getRainLevel(1.0F)`.
    pub fn rain_level(&self) -> f32 {
        lerp_f(1.0, self.o_rain, self.rain)
    }
    /// `Level.getThunderLevel(1.0F)` = `lerp(1, oThunder, thunder) * getRainLevel(1)`.
    pub fn thunder_level(&self) -> f32 {
        lerp_f(1.0, self.o_thunder, self.thunder) * self.rain_level()
    }
    /// One `advanceWeatherCycle`; returns the GameEvent packets it broadcasts
    /// (one player in the level) in send order.
    pub fn step(&mut self, advance_weather: bool) -> Vec<(u8, f32)> {
        let was_raining = self.is_raining();
        if advance_weather {
            let mut clear = self.clear;
            let mut thunder_t = self.thunder_t;
            let mut rain_t = self.rain_t;
            let mut thundering = self.thundering;
            let mut raining = self.raining;
            if clear > 0 {
                clear -= 1;
                thunder_t = if thundering { 0 } else { 1 };
                rain_t = if raining { 0 } else { 1 };
                thundering = false;
                raining = false;
            } else {
                if thunder_t > 0 {
                    thunder_t -= 1;
                    if thunder_t == 0 {
                        thundering = !thundering;
                    }
                } else {
                    thunder_t = SAMPLED;
                }
                if rain_t > 0 {
                    rain_t -= 1;
                    if rain_t == 0 {
                        raining = !raining;
                    }
                } else {
                    rain_t = SAMPLED;
                }
            }
            self.thunder_t = thunder_t;
            self.rain_t = rain_t;
            self.clear = clear;
            self.thundering = thundering;
            self.raining = raining;
        }
        self.o_thunder = self.thunder;
        self.thunder += if self.thundering { 0.01 } else { -0.01 };
        self.thunder = self.thunder.clamp(0.0, 1.0);
        self.o_rain = self.rain;
        self.rain += if self.raining { 0.01 } else { -0.01 };
        self.rain = self.rain.clamp(0.0, 1.0);
        let mut out = Vec::new();
        if self.o_rain != self.rain {
            out.push((RAIN_LEVEL, self.rain));
        }
        if self.o_thunder != self.thunder {
            out.push((THUNDER_LEVEL, self.thunder));
        }
        if was_raining != self.is_raining() {
            out.push((
                if was_raining {
                    STOP_RAINING
                } else {
                    START_RAINING
                },
                0.0,
            ));
            out.push((RAIN_LEVEL, self.rain));
            out.push((THUNDER_LEVEL, self.thunder));
        }
        out
    }
}

/// Weather `GameEvent`s (1, 2, 7, 8) in arrival order.
pub(super) fn weather_events(ev: &[Event]) -> Vec<(u8, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::GameEvent { event, param } if matches!(event, 1 | 2 | 7 | 8) => {
                Some((event, param))
            }
            _ => None,
        })
        .collect()
}

/// Steps `ticks` single ticks and returns each tick's weather packets.
pub(super) async fn weather_per_tick(b: &Backend, c: &Client, ticks: usize) -> Vec<Vec<(u8, f32)>> {
    let mut out = Vec::with_capacity(ticks);
    for _ in 0..ticks {
        let m = c.mark();
        b.tick(1).await;
        out.push(weather_events(&c.events_since(m)));
    }
    out
}

/// Compares observed per-tick weather packets with the model, reporting the
/// first differing tick.
pub(super) fn assert_weather_ticks(what: &str, got: &[Vec<(u8, f32)>], want: &[Vec<(u8, f32)>]) {
    for (i, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(
            g,
            w,
            "{what}: weather packets of tick {} after the command differ (vanilla model first)\nall observed: {got:?}",
            i + 1
        );
    }
    assert_eq!(got.len(), want.len(), "{what}: tick count");
}

// ---------------------------------------------------------------------------
// Entities / metadata
// ---------------------------------------------------------------------------

/// `Entity.DATA_POSE` (index 6) values sent for `entity`.
pub(super) fn poses(ev: &[Event], entity: i32) -> Vec<i32> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == entity => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (6, MetaValue::Pose(p)) => Some(*p),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect()
}

/// `ClientboundDamageEventPacket`s for `entity`.
pub(super) fn damage_events(ev: &[Event], entity: i32) -> usize {
    ev.iter()
        .filter(|e| matches!(e.pkt, Cb::DamageEvent { id, .. } if id == entity))
        .count()
}

/// Server teleports (`ClientboundPlayerPositionPacket`) received.
pub(super) fn teleports(ev: &[Event]) -> Vec<[f64; 3]> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::PlayerPosition { pos, .. } => Some(pos),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Exact player ticks on stock
// ---------------------------------------------------------------------------
//
// `tick freeze` does not freeze players (`TickRateManager.isEntityFrozen`
// is false for players; `ServerPlayer.doTick` runs from
// `ServerGamePacketListenerImpl.tick` every server tick). Player-tick
// mechanics (sleep counter, damage cooldown, border damage) are therefore
// driven with the server loop order instead: inside one tick, levels tick,
// then connections (player ticks), then queued console commands
// (`DedicatedServer.handleConsoleInputs`); client packets are handled between
// ticks. After a console reply arrives the next tick has not started, so
// packets sent then are handled before it and each further console round
// trip completes exactly one tick. The tick rate is lowered to `DRIVER_TPS`
// so a loopback round trip always fits between ticks. (Same method as
// `combat/pvp_support.rs`, re-implemented here because that module is
// private to `combat`.)

const DRIVER_TPS: u32 = 4;
const HALF_PERIOD: std::time::Duration = std::time::Duration::from_millis(500 / DRIVER_TPS as u64);
const SEND_DEADLINE: std::time::Duration =
    std::time::Duration::from_millis(800 / DRIVER_TPS as u64);

thread_local! {
    static LAST_BOUNDARY: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

async fn boundary(s: &crate::vanilla_likeness::harness::stock::Stock) {
    s.run("time query gametime", "The game time is ").await;
    let now = std::time::Instant::now();
    if let Some(previous) = LAST_BOUNDARY.with(|c| c.replace(Some(now))) {
        let gap = now - previous;
        assert!(
            gap >= HALF_PERIOD,
            "INFRA: stock tick boundaries {gap:?} apart (catch-up tick); the exact-tick window is unreliable"
        );
    }
}

/// Enters exact-tick mode (stock: tick rate 4, aligned to a boundary).
pub(super) async fn begin_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run(
                &format!("tick rate {DRIVER_TPS}"),
                "Set the target tick rate to ",
            )
            .await;
            boundary(s).await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Leaves exact-tick mode (tick rate 20).
pub(super) async fn end_exact(b: &Backend) {
    match b {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run("tick rate 20", "Set the target tick rate to ").await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}

/// Sends packets so they are handled before the next player tick.
pub(super) async fn send_exact(b: &Backend, c: &Client, packets: Vec<Vec<u8>>) {
    if b.is_stock()
        && let Some(last) = LAST_BOUNDARY.with(|x| x.get())
    {
        let late = last.elapsed();
        assert!(
            late < SEND_DEADLINE,
            "INFRA: packets sent {late:?} after the tick boundary; the exact-tick window is unreliable"
        );
    }
    c.send_all(packets);
    if let Backend::SmolMc(s) = b {
        s.settle().await;
    }
}

/// Lets exactly `n` server ticks (player ticks included) pass.
pub(super) async fn ticks_exact(b: &Backend, n: u64) {
    match b {
        Backend::Stock(s) => {
            for _ in 0..n {
                boundary(s).await;
            }
        }
        Backend::SmolMc(s) => s.tick(n).await,
    }
}

/// Waits until the packets of the last driven tick arrived.
pub(super) async fn settle_exact(b: &Backend) {
    match b {
        Backend::Stock(_) => tokio::time::sleep(std::time::Duration::from_millis(100)).await,
        Backend::SmolMc(s) => s.settle().await,
    }
}

#[test]
fn edge_env_weather_model_self_check() {
    // /weather rain 100 from a clear world: the rain ramp rises for 99 ticks,
    // then both timers expire together (thunderTime == rainTime).
    let mut w = Wx::fresh();
    w.set(0, 100, true, false);
    let ticks: Vec<_> = (0..101).map(|_| w.step(true)).collect();
    assert_eq!(ticks[0], vec![(RAIN_LEVEL, 0.01)]);
    let start = ticks
        .iter()
        .position(|t| t.iter().any(|p| p.0 == START_RAINING));
    assert!(start.is_some_and(|i| (19..=21).contains(&i)), "{start:?}");
    // Tick 100: rain flips off, thunder flips on.
    assert!(
        ticks[99].contains(&(THUNDER_LEVEL, 0.01)),
        "{:?}",
        ticks[99]
    );
    assert!(!w.raining && w.thundering);
}
