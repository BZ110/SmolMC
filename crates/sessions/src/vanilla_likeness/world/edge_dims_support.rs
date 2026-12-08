//! Shared helpers for the `edge_dims_*` world slice (persistence across
//! reconnect/restart, first-join spawn, world generation, dimensions).
//! Awaiting independent validation.
//!
//! Nothing here computes an expected value. The helpers trigger mechanics
//! (commands, client packets, restarts) and decode packets the harness
//! leaves untyped, each from the vanilla codec cited.
//!
//! # Rejoin on the two backends
//!
//! `Rig::rejoin` is the "log out, then log back in with the same profile"
//! step every persistence scenario uses:
//!
//! - Stock: the client socket is dropped; vanilla saves the player in
//!   `server/players/PlayerList.java` `remove` → `save` →
//!   `PlayerDataStorage.save`, then the same name logs in again. Offline-mode
//!   profiles have a name-derived UUID, so `PrepareSpawnTask.start` /
//!   `Ready.spawn` load the same `playerdata/<uuid>.dat` through
//!   `PlayerList.loadPlayerData` → `ServerPlayer.load`. This is the reconnect
//!   path; it is the same load a restart uses.
//! - SmolMC: the harness assigns UUIDs by connection order
//!   (`harness::serve_post_login`, `uuid[12..] = n`), so a second
//!   connection on the same server is a different profile and cannot test
//!   reconnect persistence. The SmolMC side therefore checkpoints the world
//!   save while the players are online (the vanilla analogue is
//!   `save-all` + `stop`: `MinecraftServer.stopServer` → `PlayerList.saveAll`),
//!   shuts the server down, restarts it on the same save directory
//!   (`Server::start_with_save`, as `persistence.rs` does) and joins the same
//!   names in the same order, which gives the same UUIDs.
//!
//! # Commands
//!
//! `Rig::admin` runs a gamemaster command: the console on stock, the
//! operator gate plus a real chat command on SmolMC (`MISSING
//! FUNCTIONALITY` there until an operator grant exists; see
//! `harness::Server::grant_operator`). Scenarios use fixtures instead
//! wherever a fixture can set the same precondition on SmolMC.
//!
//! # Exact player ticks
//!
//! `begin_exact` .. `end_exact` are a local copy of the stock exact
//! player-tick driver documented in `combat/pvp_support.rs` (the original
//! is `pub(super)` inside `combat` and not reachable from `world`): the tick
//! rate drops to 4 TPS and each console round trip completes exactly one
//! player tick; packets sent right after a boundary reply are handled
//! before the next player tick. On SmolMC they map to the virtual clock.

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

static SEQ: AtomicU64 = AtomicU64::new(1);

/// A temporary SmolMC save directory, removed on drop.
pub(super) struct SaveDir(pub PathBuf);
impl SaveDir {
    pub fn new(tag: &str) -> Self {
        let n = SEQ.fetch_add(1, Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "smolmc_vl_edge_dims_{tag}_{}_{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp save dir");
        Self(dir)
    }
}
impl Drop for SaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A backend plus what a rejoin needs (the SmolMC save directory).
pub(super) struct Rig {
    b: Option<Backend>,
    spec: Spec,
    save: Option<(Arc<crate::world_save::WorldSave>, SaveDir)>,
}

impl Rig {
    /// SmolMC with a world save, control enabled (fixtures need it before
    /// the first join, see `combat/edge_effects_support.rs`).
    pub async fn smolmc(spec: Spec, tag: &str) -> Self {
        let dir = SaveDir::new(tag);
        let (s, save) = Server::start_with_save(spec.clone(), &dir.0).await;
        s.service.enable_control().expect("enable_control");
        Self {
            b: Some(Backend::SmolMc(s)),
            spec,
            save: Some((save, dir)),
        }
    }

    /// A fresh stock server, frozen (`tick freeze`) so that `tick` steps.
    pub async fn stock(profile: &str) -> Self {
        let b = Backend::stock(profile).await;
        b.freeze().await;
        Self {
            b: Some(b),
            spec: Spec::survival(),
            save: None,
        }
    }

    pub fn b(&self) -> &Backend {
        self.b.as_ref().expect("backend")
    }
    pub fn is_stock(&self) -> bool {
        self.b().is_stock()
    }
    pub fn smol(&self) -> Option<&Server> {
        match self.b() {
            Backend::SmolMc(s) => Some(s),
            Backend::Stock(_) => None,
        }
    }
    pub fn stock_ref(&self) -> Option<&crate::vanilla_likeness::harness::stock::Stock> {
        match self.b() {
            Backend::Stock(s) => Some(s),
            Backend::SmolMc(_) => None,
        }
    }

    /// Joins and waits until the client has sent `ServerboundPlayerLoaded`
    /// (the harness sends it after the first chunk batch); before that
    /// `handleMovePlayer` ignores movement (`hasClientLoaded`).
    pub async fn join(&self, name: &str) -> Client {
        let c = self.b().join(name).await;
        self.wait(&c, 40, "client loaded (first chunk batch)", |st| {
            st.loaded_sent
        })
        .await;
        self.b().quiet().await;
        c
    }

    /// Logs every client out and the same names back in, in order (see the
    /// module documentation). Returns the new clients.
    pub async fn rejoin(&mut self, clients: Vec<Client>, names: &[&str]) -> Vec<Client> {
        assert_eq!(clients.len(), names.len(), "rejoin: one name per client");
        match self.b.take().expect("backend") {
            Backend::SmolMc(s) => {
                let (save, dir) = self.save.take().expect("SmolMC save");
                save.checkpoint(&s.service)
                    .await
                    .expect("PRECONDITION: SmolMC world save checkpoint");
                drop(clients);
                s.shutdown().await;
                drop(save);
                let (s2, save2) = Server::start_with_save(self.spec.clone(), &dir.0).await;
                s2.service.enable_control().expect("enable_control");
                self.save = Some((save2, dir));
                self.b = Some(Backend::SmolMc(s2));
            }
            Backend::Stock(s) => {
                for (c, name) in clients.into_iter().zip(names) {
                    let m = s.mark();
                    c.disconnect().await;
                    // `PlayerList.remove` runs `save` first, then broadcasts
                    // `multiplayer.player.left` ("<name> left the game").
                    s.wait_line(
                        m,
                        |l| l.contains(&format!("{name} left the game")),
                        Duration::from_secs(20),
                        "player logout",
                    )
                    .await;
                }
                self.b = Some(Backend::Stock(s));
            }
        }
        let mut out = Vec::new();
        for name in names {
            out.push(self.join(name).await);
        }
        out
    }

    /// Gamemaster command: console on stock, operator gate + chat command
    /// on SmolMC.
    pub async fn admin(&self, op: &Client, cmd: &str, stock_feedback: &str, key: &str) {
        match self.b() {
            Backend::Stock(s) => {
                s.run(cmd, stock_feedback).await;
            }
            Backend::SmolMc(s) => {
                s.grant_operator(op).await;
                s.command_feedback(op, cmd, key, 10).await;
            }
        }
    }

    /// `/gamerule <rule> <value>` (`commands.gamerule.set`).
    pub async fn gamerule(&self, op: &Client, rule: &str, value: &str) {
        self.admin(
            op,
            &format!("gamerule {rule} {value}"),
            &format!("is now set to {value}"),
            &format!("commands.gamerule.set[{rule},{value}]"),
        )
        .await;
    }

    /// `/gamerule respawn_radius <v>` (stock: only when the query shows
    /// another value, because `/gamerule` with the current value fails;
    /// the reference script already sets 0).
    pub async fn respawn_radius_rule(&self, op: &Client, v: u32) {
        match self.b() {
            Backend::Stock(s) => {
                let q = s
                    .run("gamerule respawn_radius", "is currently set to")
                    .await;
                if !q.contains(&format!("set to {v}")) {
                    s.run(
                        &format!("gamerule respawn_radius {v}"),
                        &format!("is now set to {v}"),
                    )
                    .await;
                }
            }
            Backend::SmolMc(_) => self.gamerule(op, "respawn_radius", &v.to_string()).await,
        }
    }

    /// `/gamemode <mode> <name>`: console on stock, the
    /// `Service::set_game_mode` fixture on SmolMC.
    pub async fn game_mode(&self, c: &Client, name: &str, mode: &str) {
        match self.b() {
            Backend::Stock(s) => {
                s.gamemode(mode, name).await;
                s.step(1).await;
            }
            Backend::SmolMc(s) => {
                let id = match mode {
                    "survival" => 0,
                    "creative" => 1,
                    "adventure" => 2,
                    "spectator" => 3,
                    other => panic!("unknown game mode {other}"),
                };
                s.fixture_game_mode(c, id).await;
                s.tick(1).await;
            }
        }
    }

    /// `fill` in the overworld (`dim = None`) or in another level
    /// (`execute in <dim> run fill ...`). Stock: console, accepting both
    /// `commands.fill.success` and `commands.fill.failed` (already that
    /// block). SmolMC: overworld fills are `fixture_block` per block; other
    /// levels go through the operator gate.
    pub async fn fill(
        &self,
        op: &Client,
        dim: Option<&str>,
        a: [i32; 3],
        z: [i32; 3],
        block: &str,
        props: &[(&str, &str)],
    ) {
        let spec = block_spec(block, props);
        let cmd = format!(
            "{}fill {} {} {} {} {} {} {spec}",
            dim.map(|d| format!("execute in {d} run "))
                .unwrap_or_default(),
            a[0],
            a[1],
            a[2],
            z[0],
            z[1],
            z[2]
        );
        match (self.b(), dim) {
            (Backend::Stock(s), _) => {
                let m = s.mark();
                s.command(&cmd);
                s.wait_line(
                    m,
                    |l| l.contains("Successfully filled") || l.contains("No blocks were filled"),
                    Duration::from_secs(20),
                    &cmd,
                )
                .await;
            }
            (Backend::SmolMc(s), None) => {
                let lo = [a[0].min(z[0]), a[1].min(z[1]), a[2].min(z[2])];
                let hi = [a[0].max(z[0]), a[1].max(z[1]), a[2].max(z[2])];
                let n = (hi[0] - lo[0] + 1) * (hi[1] - lo[1] + 1) * (hi[2] - lo[2] + 1);
                assert!(n <= 4096, "fixture fill of {n} blocks is too large");
                for x in lo[0]..=hi[0] {
                    for y in lo[1]..=hi[1] {
                        for zz in lo[2]..=hi[2] {
                            s.fixture_block([x, y, zz], block, props).await;
                        }
                    }
                }
            }
            (Backend::SmolMc(_), Some(_)) => {
                self.admin(op, &cmd, "", "commands.fill.success").await;
            }
        }
    }

    /// One block, as [`Rig::fill`].
    pub async fn setblock(
        &self,
        op: &Client,
        dim: Option<&str>,
        p: [i32; 3],
        block: &str,
        props: &[(&str, &str)],
    ) {
        match (self.b(), dim) {
            (Backend::Stock(s), _) => {
                let cmd = format!(
                    "{}setblock {} {} {} {}",
                    dim.map(|d| format!("execute in {d} run "))
                        .unwrap_or_default(),
                    p[0],
                    p[1],
                    p[2],
                    block_spec(block, props)
                );
                let m = s.mark();
                s.command(&cmd);
                s.wait_line(
                    m,
                    |l| l.contains("Changed the block at") || l.contains("Could not set the block"),
                    Duration::from_secs(20),
                    &cmd,
                )
                .await;
            }
            (Backend::SmolMc(s), None) => s.fixture_block(p, block, props).await,
            (Backend::SmolMc(_), Some(_)) => self.fill(op, dim, p, p, block, props).await,
        }
    }

    /// Moves/teleports a player (stock `tp`, SmolMC client position + one
    /// tick), see `Backend::move_player`.
    pub async fn place(&self, c: &Client, name: &str, pos: [f64; 3], rot: Option<(f32, f32)>) {
        self.b().move_player(c, name, pos, rot).await;
    }

    /// Advances up to `max` ticks until `pred` holds. Stock steps in bulk
    /// (5 ticks per check) because player ticks run in real time anyway
    /// and only the level needs stepping.
    pub async fn wait(
        &self,
        c: &Client,
        max: u64,
        what: &str,
        pred: impl Fn(&crate::vanilla_likeness::harness::ClientState) -> bool,
    ) {
        match self.b() {
            Backend::SmolMc(s) => {
                s.until(c, max, what, pred).await;
            }
            Backend::Stock(s) => {
                s.quiet().await;
                let mut t = 0;
                loop {
                    if pred(&c.st()) {
                        return;
                    }
                    assert!(
                        t < max,
                        "condition `{what}` not reached within {max} stepped ticks (stock); last events:\n{}",
                        fmt_events(&tail(c, 25))
                    );
                    s.step_bulk(5).await;
                    t += 5;
                }
            }
        }
    }
}

/// `minecraft:<block>[k=v,...]`.
pub(super) fn block_spec(block: &str, props: &[(&str, &str)]) -> String {
    if props.is_empty() {
        format!("minecraft:{block}")
    } else {
        let kv: Vec<String> = props.iter().map(|(k, v)| format!("{k}={v}")).collect();
        format!("minecraft:{block}[{}]", kv.join(","))
    }
}

/// The last `n` events of `c`.
pub(super) fn tail(c: &Client, n: usize) -> Vec<Event> {
    let ev = c.events_since(0);
    ev[ev.len().saturating_sub(n)..].to_vec()
}

// ---- decoders ---------------------------------------------------------

/// Full `CommonPlayerSpawnInfo` (`network/protocol/game/CommonPlayerSpawnInfo.java`
/// `STREAM_CODEC`): dimension type holder VarInt, dimension identifier,
/// hashed seed long, game type VarInt, previous game type
/// `OPTIONAL_VAR_INT` (0 = none, else id + 1), isDebug, isFlat, optional
/// last death location (`GlobalPos`: identifier + BlockPos), portal
/// cooldown VarInt, sea level VarInt.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SpawnInfo {
    pub dimension: String,
    pub game_type: i32,
    pub previous: Option<i32>,
    pub flat: bool,
    pub death: Option<(String, [i32; 3])>,
    pub portal_cooldown: i32,
    pub sea_level: i32,
}
fn read_spawn_info(r: &mut Rd<'_>) -> SpawnInfo {
    r.varint().unwrap();
    let dimension = r.identifier().unwrap();
    r.i64().unwrap();
    let game_type = r.varint().unwrap();
    let previous = match r.varint().unwrap() {
        0 => None,
        n => Some(n - 1),
    };
    r.bool().unwrap();
    let flat = r.bool().unwrap();
    let death = if r.bool().unwrap() {
        Some((r.identifier().unwrap(), r.block_pos().unwrap()))
    } else {
        None
    };
    SpawnInfo {
        dimension,
        game_type,
        previous,
        flat,
        death,
        portal_cooldown: r.varint().unwrap(),
        sea_level: r.varint().unwrap(),
    }
}
/// `ClientboundRespawnPacket`: `CommonPlayerSpawnInfo`, then the
/// `dataToKeep` byte (1 = KEEP_ATTRIBUTE_MODIFIERS, 2 = KEEP_ENTITY_DATA,
/// 3 = KEEP_ALL_DATA).
pub(super) fn respawn_packet(raw: &[u8]) -> (SpawnInfo, i8) {
    let mut r = Rd::new(raw);
    let info = read_spawn_info(&mut r);
    (info, r.i8().unwrap())
}
/// `ClientboundLoginPacket`: entity id int, hardcore bool, level keys
/// (VarInt count + identifiers), max players, chunk radius, simulation
/// distance (VarInts), reduced debug, show death screen, do limited
/// crafting (bools), `CommonPlayerSpawnInfo`.
pub(super) fn login_spawn_info(raw: &[u8]) -> SpawnInfo {
    let mut r = Rd::new(raw);
    r.i32().unwrap();
    r.bool().unwrap();
    for _ in 0..r.varint().unwrap() {
        r.identifier().unwrap();
    }
    r.varint().unwrap();
    r.varint().unwrap();
    r.varint().unwrap();
    r.bool().unwrap();
    r.bool().unwrap();
    r.bool().unwrap();
    read_spawn_info(&mut r)
}
/// The `CommonPlayerSpawnInfo` of the (last) Play Login in `ev`.
pub(super) fn last_login(ev: &[Event]) -> SpawnInfo {
    ev.iter()
        .rev()
        .find(|e| e.id == vanilla::play_cb::LOGIN)
        .map(|e| login_spawn_info(&e.raw))
        .unwrap_or_else(|| panic!("no Play Login:\n{}", fmt_events(ev)))
}
/// Every Respawn in `ev`, decoded.
pub(super) fn respawns(ev: &[Event]) -> Vec<(SpawnInfo, i8, u64)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::RESPAWN)
        .map(|e| {
            let (i, k) = respawn_packet(&e.raw);
            (i, k, e.tick)
        })
        .collect()
}
/// `ClientboundSetDefaultSpawnPositionPacket(LevelData.RespawnData)`:
/// `GlobalPos.STREAM_CODEC` (dimension identifier, BlockPos), yaw float,
/// pitch float.
pub(super) fn default_spawn(raw: &[u8]) -> (String, [i32; 3], f32, f32) {
    let mut r = Rd::new(raw);
    let dim = r.identifier().unwrap();
    let pos = r.block_pos().unwrap();
    (dim, pos, r.f32().unwrap(), r.f32().unwrap())
}
pub(super) fn last_default_spawn(ev: &[Event]) -> Option<(String, [i32; 3], f32, f32)> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::DefaultSpawn { raw } => Some(default_spawn(raw)),
        _ => None,
    })
}
/// `ClientboundPlayerPositionPacket`s in `ev`: (position, yaw, pitch,
/// relative flags). `Relative` bits: X 0, Y 1, Z 2, Y_ROT 3, X_ROT 4,
/// DELTA_X 5, DELTA_Y 6, DELTA_Z 7, ROTATE_DELTA 8.
pub(super) fn positions(ev: &[Event]) -> Vec<([f64; 3], f32, f32, i32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::PlayerPosition {
                pos,
                yaw,
                pitch,
                relatives,
                ..
            } => Some((*pos, *yaw, *pitch, *relatives)),
            _ => None,
        })
        .collect()
}
/// `ClientboundPlayerAbilitiesPacket` flag bytes in `ev` (invulnerable 1,
/// flying 2, can fly 4, instabuild 8).
pub(super) fn ability_flags(ev: &[Event]) -> Vec<u8> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::PlayerAbilities { flags, .. } => Some(*flags),
            _ => None,
        })
        .collect()
}
/// `ClientboundGameEventPacket`s (event id, param) in `ev`.
pub(super) fn game_events(ev: &[Event]) -> Vec<(u8, f32)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::GameEvent { event, param } => Some((*event, *param)),
            _ => None,
        })
        .collect()
}
/// `ClientboundLevelEventPacket`s (type, pos, data, global) in `ev`.
pub(super) fn level_events(ev: &[Event]) -> Vec<(i32, [i32; 3], i32, bool)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::LevelEvent {
                kind,
                pos,
                data,
                global,
            } => Some((*kind, *pos, *data, *global)),
            _ => None,
        })
        .collect()
}
/// `ClientboundSetHealthPacket` values in `ev`.
pub(super) fn healths(ev: &[Event]) -> Vec<(f32, i32, f32)> {
    ev.iter()
        .filter_map(|e| match e.pkt {
            Cb::Health {
                health,
                food,
                saturation,
            } => Some((health, food, saturation)),
            _ => None,
        })
        .collect()
}
/// `ClientboundSetPassengersPacket`: VarInt vehicle id, VarInt array of
/// passenger ids.
pub(super) fn set_passengers(ev: &[Event]) -> Vec<(i32, Vec<i32>)> {
    ev.iter()
        .filter(|e| e.id == vanilla::play_cb::SET_PASSENGERS)
        .map(|e| {
            let mut r = Rd::new(&e.raw);
            let v = r.varint().unwrap();
            let n = r.varint().unwrap();
            (v, (0..n).map(|_| r.varint().unwrap()).collect())
        })
        .collect()
}
/// Shared flags byte (`Entity.DATA_SHARED_FLAGS_ID`, index 0) last sent for
/// the client's own entity.
pub(super) fn own_shared_flags(c: &Client) -> Option<i8> {
    match c.st().self_meta.get(&0) {
        Some(crate::vanilla_likeness::harness::packets::MetaValue::Byte(b)) => Some(*b),
        _ => None,
    }
}

/// `assert_healthy` for a client that changed level: every decode error
/// and any disconnect still fail.
pub(super) fn healthy(c: &Client) {
    c.assert_healthy();
}

// ---- exact player ticks (copy of combat/pvp_support.rs) ---------------

const DRIVER_TPS: u32 = 4;
const HALF_PERIOD: Duration = Duration::from_millis(500 / DRIVER_TPS as u64);
const SEND_DEADLINE: Duration = Duration::from_millis(800 / DRIVER_TPS as u64);
thread_local! {
    static LAST_BOUNDARY: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}
async fn boundary(s: &crate::vanilla_likeness::harness::stock::Stock) {
    s.run("time query gametime", "The game time is ").await;
    let now = Instant::now();
    if let Some(previous) = LAST_BOUNDARY.with(|c| c.replace(Some(now))) {
        let gap = now - previous;
        assert!(
            gap >= HALF_PERIOD,
            "INFRA: stock tick boundaries {gap:?} apart (catch-up tick); the exact-tick window is unreliable"
        );
    }
}
pub(super) async fn begin_exact(r: &Rig) {
    match r.b() {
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
pub(super) async fn end_exact(r: &Rig) {
    match r.b() {
        Backend::Stock(s) => {
            LAST_BOUNDARY.with(|c| c.set(None));
            s.run("tick rate 20", "Set the target tick rate to ").await;
            s.quiet().await;
        }
        Backend::SmolMc(s) => s.settle().await,
    }
}
pub(super) async fn send_exact(r: &Rig, c: &Client, packets: Vec<Vec<u8>>) {
    if r.is_stock()
        && let Some(last) = LAST_BOUNDARY.with(|c| c.get())
    {
        let late = last.elapsed();
        assert!(
            late < SEND_DEADLINE,
            "INFRA: packets sent {late:?} after the tick boundary; the exact-tick window is unreliable"
        );
    }
    c.send_all(packets);
    if let Backend::SmolMc(s) = r.b() {
        s.settle().await;
    }
}
pub(super) async fn ticks_exact(r: &Rig, n: u64) {
    match r.b() {
        Backend::Stock(s) => {
            for _ in 0..n {
                boundary(s).await;
            }
        }
        Backend::SmolMc(s) => s.tick(n).await,
    }
}
/// Waits until the packets of the last driven tick arrived (see
/// `combat/pvp_support.rs` `settle_exact`).
pub(super) async fn settle_exact(r: &Rig) {
    match r.b() {
        Backend::Stock(_) => tokio::time::sleep(Duration::from_millis(100)).await,
        Backend::SmolMc(s) => s.settle().await,
    }
}

// ---- portals ------------------------------------------------------------

/// Axis of a nether portal frame (`NetherPortalBlock.AXIS`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Axis {
    X,
    Z,
}
impl Axis {
    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Z => "z",
        }
    }
    /// Offset of the `i`-th block along the frame.
    pub fn along(self, base: [i32; 3], i: i32, up: i32) -> [i32; 3] {
        match self {
            Axis::X => [base[0] + i, base[1] + up, base[2]],
            Axis::Z => [base[0], base[1] + up, base[2] + i],
        }
    }
}

/// An obsidian frame whose interior's bottom-left block is `inner` (the
/// lowest interior block with the smallest x or z), `w` interior blocks
/// along `axis` and `h` interior blocks high. `corners` adds the four
/// corner blocks, which `PortalShape` never checks.
pub(super) async fn frame(
    r: &Rig,
    op: &Client,
    dim: Option<&str>,
    inner: [i32; 3],
    axis: Axis,
    w: i32,
    h: i32,
    corners: bool,
) {
    let c = i32::from(corners);
    // Bottom and top rows.
    for up in [-1, h] {
        r.fill(
            op,
            dim,
            axis.along(inner, -c, up),
            axis.along(inner, w - 1 + c, up),
            "obsidian",
            &[],
        )
        .await;
    }
    // Side columns.
    for i in [-1, w] {
        r.fill(
            op,
            dim,
            axis.along(inner, i, 0),
            axis.along(inner, i, h - 1),
            "obsidian",
            &[],
        )
        .await;
    }
}

/// Interior positions of a frame built by [`frame`].
pub(super) fn interior(inner: [i32; 3], axis: Axis, w: i32, h: i32) -> Vec<[i32; 3]> {
    let mut v = Vec::new();
    for up in 0..h {
        for i in 0..w {
            v.push(axis.along(inner, i, up));
        }
    }
    v
}

/// `nether_portal[axis=<axis>]` state id.
pub(super) fn portal_state(axis: Axis) -> i32 {
    vanilla::state("nether_portal", &[("axis", axis.name())])
}

/// Uses flint and steel from hotbar slot 0 on the top face of `floor`
/// (`ServerboundUseItemOnPacket`, face UP = 1): `FlintAndSteelItem.useOn`
/// places fire at `floor.above()` when `BaseFireBlock.canBePlacedAt`.
pub(super) async fn flint(r: &Rig, c: &Client, name: &str, floor: [i32; 3], seq: i32) {
    r.b()
        .set_hotbar0(c, name, Some(("flint_and_steel", 1)))
        .await;
    c.send(out::set_carried_item(0));
    r.b().quiet().await;
    c.send(out::use_item_on(0, floor, 1, [0.5, 1.0, 0.5], false, seq));
    r.b().quiet().await;
    r.b().tick(1).await;
}

/// Lit portal fixture: frame + a fire block at the interior's bottom-left
/// (`BaseFireBlock.onPlace` → `PortalShape.findEmptyPortalShape` →
/// `createPortalBlocks`). Asserts the portal exists when the client can
/// see that level (`check`).
pub(super) async fn lit_portal(
    r: &Rig,
    op: &Client,
    dim: Option<&str>,
    inner: [i32; 3],
    axis: Axis,
    check: Option<&Client>,
) {
    frame(r, op, dim, inner, axis, 2, 3, true).await;
    r.setblock(op, dim, inner, "fire", &[]).await;
    if let Some(c) = check {
        let want = portal_state(axis);
        let cells = interior(inner, axis, 2, 3);
        r.wait(c, 20, "PRECONDITION: fixture portal lit", |st| {
            cells.iter().all(|p| st.block(*p) == Some(want))
        })
        .await;
    }
}

/// Forceloads and prepares a flat working area in the Nether: obsidian
/// floor at y = 63 and air from 64 to 72, x -2..30, z -4..8 (stock:
/// console; SmolMC: operator gate, since it has no Nether).
pub(super) async fn nether_area(r: &Rig, op: &Client) {
    const N: Option<&str> = Some("minecraft:the_nether");
    r.admin(
        op,
        "execute in minecraft:the_nether run forceload add -16 -16 47 31",
        "force loaded",
        "commands.forceload.added",
    )
    .await;
    r.fill(op, N, [-2, 63, -4], [30, 63, 8], "obsidian", &[])
        .await;
    r.fill(op, N, [-2, 64, -4], [30, 72, 8], "air", &[]).await;
}

/// The events since `mark` from the first event with id `first` on.
pub(super) fn from_first(ev: &[Event], first: i32) -> Vec<Event> {
    match ev.iter().position(|e| e.id == first) {
        Some(i) => ev[i..].to_vec(),
        None => Vec::new(),
    }
}

/// Waits until `c` has received a Respawn into `dim` since `mark` and the
/// chunk holding `probe` in that level.
pub(super) async fn arrive(r: &Rig, c: &Client, mark: usize, dim: &str, probe: [i32; 3], max: u64) {
    let d = dim.to_owned();
    r.wait(
        c,
        max,
        &format!("Respawn into {dim} and chunk at {probe:?}"),
        move |st| {
            st.events[mark..]
                .iter()
                .any(|e| matches!(&e.pkt, Cb::Respawn { dimension, .. } if *dimension == d))
                && st.dimension.as_deref() == Some(d.as_str())
                && st.block(probe).is_some()
        },
    )
    .await;
}

/// See [`Rig::respawn_radius_rule`].
pub(super) async fn respawn_radius(r: &Rig, op: &Client, v: u32) {
    r.respawn_radius_rule(op, v).await;
}
