//! Deterministic in-process harness for the vanilla-likeness suite.
//!
//! # What runs for real
//! A real `Service` (generated flat world, survival profile) is served by the
//! real `smolmc_network::serve_with` listener on loopback TCP. Each client
//! connection runs the real post-authentication path of `Service::handle`:
//! the server sends Login Compression and Login Finished, awaits Login
//! Acknowledged, runs the real `Service::configure`, sends the Play Login
//! packet and enters the real `Service::play`. Only Mojang session
//! verification is replaced, because it needs a signed-in account; the
//! synthetic profile and fixed shared key mirror the existing private probes.
//!
//! # Determinism
//! Tests run on a current-thread runtime with tokio's clock paused. The
//! harness holds one blocking task for the whole test, which (per tokio's
//! `inhibit_auto_advance`) stops the clock from auto-advancing. Virtual time
//! then moves only through [`Server::tick`], exactly 50 ms
//! (`SharedConstants.TICKS_PER_SECOND` = 20) per call. Between steps
//! [`Server::settle`] waits in real time until no client has received a packet
//! for several consecutive polls, so all in-flight loopback traffic is
//! delivered while virtual time is frozen. Every received packet is stamped
//! with the virtual tick at which it arrived, so tick-exact assertions are
//! possible without wall-clock tolerances.
//!
//! # Client independence
//! The client decodes with `harness::codec`/`harness::packets`, written from
//! vanilla codecs, never with `smolmc_protocol_777`. It answers only what the
//! vanilla server *requires* of a client (`ServerGamePacketListenerImpl`
//! `handleAcceptTeleportPacket`, `handleKeepAlive`, `PlayerChunkSender
//! .onChunkBatchReceivedByClient`, `handleAcceptPlayerLoad`). Each automatic
//! reply can be disabled for protocol tests.
//!
//! # Implementation coupling
//! All coupling to crate internals is confined to `Server::start` (service
//! construction), `serve_post_login` (mirrors `Service::handle` after
//! authentication) and the `fixture_*` setup helpers. If concurrent
//! development changes those internals, fix the coupling here; never change
//! a test's vanilla expectation to compensate.
pub mod backend;
pub mod codec;
pub mod packets;
pub mod stock;

use crate::vanilla_likeness::vanilla;
use crate::{Service, gameplay};
use codec::{DecodeError, Rd, Wr};
use packets::{Cb, ChunkLayout, Stack, out};
use smolmc_network::{
    Config as NetConfig, Metrics as NetMetrics, serve_with,
    transport::{ByteBudget, CONTROL_LIMIT, Connection, TcpInbound, TcpOutbound},
};
use smolmc_protocol_777::login;
use std::{
    collections::HashMap,
    io,
    sync::{
        Arc, Mutex,
        atomic::{AtomicI32, AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{net::TcpStream, sync::mpsc, task::JoinHandle, time::Instant};

/// Immutable generated terrain shared by every test in the process.
///
/// `smolmc_world::generate_world(preset, biome)` is a pure function (no RNG,
/// no clock) whose result is wrapped in an `Arc` only after its last
/// mutation (`relight_base`). `ImportedTerrain` has no interior mutability;
/// world edits live in each instance's copy-on-write `InstanceOverlay`, the
/// same mechanism production uses to share one base across instances. So
/// sharing the base changes no observable state between tests. The
/// `harness_selftest` module checks that the cached base encodes
/// byte-identically to a fresh generation and that edits never reach it.
///
/// Everything mutable (`Service`, worlds, overlays, sessions, replication,
/// entity IDs, metrics) is still constructed per test.
pub fn cached_base(
    preset: smolmc_world::BuiltinPreset,
) -> (Arc<smolmc_world::terrain::ImportedTerrain>, [f64; 3]) {
    type Slot = Arc<std::sync::OnceLock<(Arc<smolmc_world::terrain::ImportedTerrain>, [f64; 3])>>;
    static CACHE: std::sync::OnceLock<Mutex<HashMap<&'static str, Slot>>> =
        std::sync::OnceLock::new();
    let slot = Arc::clone(
        CACHE
            .get_or_init(Default::default)
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entry(preset.as_str())
            .or_default(),
    );
    let (base, spawn) = slot.get_or_init(|| fresh_base(preset));
    (Arc::clone(base), *spawn)
}
/// Uncached generation, exactly as `Service::generate_instances` does it.
pub fn fresh_base(
    preset: smolmc_world::BuiltinPreset,
) -> (Arc<smolmc_world::terrain::ImportedTerrain>, [f64; 3]) {
    let biomes = Service::biome_names().expect("biome names");
    let biome = *biomes.get("minecraft:plains").expect("plains biome");
    smolmc_world::generate_world(preset, biome).expect("generate_world")
}

/// Locks a mutex that, on the harness's current-thread runtime, can only be
/// held by the calling task itself (the client pump and server tasks never
/// hold these locks across an `.await`). `WouldBlock` therefore means a
/// re-entrant lock in the same call chain, which would deadlock forever with
/// `lock()`; panic with a diagnostic instead.
pub fn lock_now<'a, T>(m: &'a Mutex<T>, what: &str) -> std::sync::MutexGuard<'a, T> {
    match m.try_lock() {
        Ok(g) => g,
        Err(std::sync::TryLockError::Poisoned(p)) => p.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => panic!(
            "HARNESS DEADLOCK GUARD: {what} is already locked by this call chain \
             (a guard such as `client.st()` is alive while code locks it again; \
             read the value into a local first)"
        ),
    }
}

/// Real-time bound for waits that do not advance virtual time (network
/// reads during login/configuration). The helper thread is released as soon
/// as `fut` finishes, so it never delays runtime shutdown.
pub async fn real_deadline<F: std::future::Future>(
    limit: Duration,
    what: &str,
    fut: F,
) -> F::Output {
    let (done, wait) = std::sync::mpsc::channel::<()>();
    let timer = tokio::task::spawn_blocking(move || {
        matches!(
            wait.recv_timeout(limit),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout)
        )
    });
    tokio::pin!(fut);
    tokio::pin!(timer);
    tokio::select! {
        biased;
        out = &mut fut => { drop(done); out }
        expired = &mut timer => {
            if expired.unwrap_or(false) {
                panic!("HARNESS TIMEOUT: {what} did not complete within {limit:?} of real time");
            }
            fut.await
        }
    }
}

/// Real-time limit for one `settle` call; a server that never stops sending
/// is a failure, not a reason to wait forever.
const SETTLE_LIMIT: Duration = Duration::from_secs(30);
/// Real-time limit for each login/configuration read.
const PHASE_LIMIT: Duration = Duration::from_secs(30);
/// Process-level backstop per test (overridable with VL_TEST_TIMEOUT_SECS).
/// Bounds tests with no observed client traffic (no progress signal to poll);
/// a test whose client traffic is moving is gated by `WATCHDOG_STALL` instead,
/// so a legitimately slow fast-forward is never aborted merely for being slow.
fn watchdog_limit() -> Duration {
    Duration::from_secs(
        std::env::var("VL_TEST_TIMEOUT_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(600),
    )
}

/// A test that has produced client traffic counts as deadlocked only once
/// `activity` (incremented by the client pump on every packet; SetTime alone
/// arrives every 20 ticks) has been frozen this long. Healthy sprints move it
/// every ~20 ticks, so this never trips on a slow-but-progressing test.
const WATCHDOG_STALL: Duration = Duration::from_secs(300);

pub const TICK: Duration = Duration::from_millis(vanilla::TICK_MS);
const SHARED_KEY: [u8; 16] = [7; 16];

/// Server configuration for a test. `survival()` is the most vanilla-like
/// profile the implementation offers: generated flat terrain, `build`
/// profile (survival game mode), crafting, PvP and item drops enabled.
#[derive(Clone, Debug)]
pub struct Spec {
    pub preset: smolmc_world::BuiltinPreset,
    pub pvp: bool,
    pub crafting: bool,
    pub policy: gameplay::InventoryPolicy,
    pub spawn: Option<[f64; 3]>,
    /// `server.properties hardcore` (CMB-edge_death2-08 harness request):
    /// respawns switch to spectator.
    pub hardcore: bool,
}
impl Spec {
    pub fn survival() -> Self {
        Self {
            preset: smolmc_world::BuiltinPreset::Flat,
            pvp: true,
            crafting: true,
            policy: gameplay::InventoryPolicy::ItemsKeep,
            spawn: None,
            hardcore: false,
        }
    }
    pub fn void() -> Self {
        Self {
            preset: smolmc_world::BuiltinPreset::Void,
            ..Self::survival()
        }
    }
    pub fn islands() -> Self {
        Self {
            preset: smolmc_world::BuiltinPreset::Islands,
            ..Self::survival()
        }
    }
    /// `Spec::survival()` with `hardcore=true` (the stock side uses the
    /// `smolmc-flat-hardcore` reference profile).
    pub fn survival_hardcore() -> Self {
        Self {
            hardcore: true,
            ..Self::survival()
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AutoReply {
    pub keep_alive: bool,
    pub teleport: bool,
    pub chunk_batch: bool,
    pub player_loaded: bool,
    /// Answer to a configuration-phase `ClientboundResourcePackPushPacket`:
    /// `Some(action)` sends `ServerboundResourcePackPacket(id, action)`
    /// (`Action` ordinal: SUCCESSFULLY_LOADED 0, DECLINED 1, ...); `None`
    /// (default) ignores it, as before. A server with `resource-pack` set
    /// waits for a terminal answer (`ServerConfigurationPacketListenerImpl
    /// .handleResourcePackResponse`), so such a join needs `Some`.
    pub resource_pack: Option<i32>,
}
impl Default for AutoReply {
    fn default() -> Self {
        Self {
            keep_alive: true,
            teleport: true,
            chunk_batch: true,
            player_loaded: true,
            resource_pack: None,
        }
    }
}

/// One received Play packet, stamped with the virtual tick of arrival.
#[derive(Clone)]
pub struct Event {
    pub tick: u64,
    pub seq: usize,
    pub id: i32,
    pub pkt: Cb,
    /// Packet payload after the ID, for decoding packets the harness does
    /// not type (`Cb::Other`) inside a test module.
    pub raw: Vec<u8>,
}

impl std::fmt::Debug for Event {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Event")
            .field("tick", &self.tick)
            .field("seq", &self.seq)
            .field("id", &self.id)
            .field("pkt", &self.pkt)
            .field("raw_len", &self.raw.len())
            .finish()
    }
}

#[derive(Clone, Debug, Default)]
pub struct EntityView {
    pub kind: i32,
    pub uuid: [u8; 16],
    pub pos: [f64; 3],
    pub vel: [f64; 3],
    pub data: i32,
    pub on_ground: bool,
    pub meta: HashMap<u8, packets::MetaValue>,
    pub spawned_tick: u64,
}

/// The client's reconstruction of server-sent state.
#[derive(Default)]
pub struct ClientState {
    pub name: String,
    pub uuid: [u8; 16],
    pub entity: i32,
    pub events: Vec<Event>,
    pub decode_errors: Vec<String>,
    pub closed: Option<String>,
    pub chunks: HashMap<(i32, i32), Vec<Vec<u32>>>,
    pub entities: HashMap<i32, EntityView>,
    pub inventory: Vec<Stack>,
    pub inventory_state: i32,
    pub cursor: Stack,
    pub held_slot: i32,
    pub window: Option<(i32, i32)>,
    pub window_items: Vec<Stack>,
    pub window_state: i32,
    pub window_data: HashMap<i16, i16>,
    pub health: Option<(f32, i32, f32)>,
    pub position: Option<[f64; 3]>,
    pub rotation: (f32, f32),
    pub pending_teleport: Option<i32>,
    pub teleports: usize,
    pub game_mode: Option<i8>,
    pub registries: HashMap<String, Vec<String>>,
    pub effects: HashMap<i32, (i32, i32, u8)>,
    /// SetEntityData values addressed to the player's own entity.
    pub self_meta: HashMap<u8, packets::MetaValue>,
    pub auto: AutoReply,
    pub loaded_sent: bool,
    /// Raw configuration-phase ResourcePackPush packets (id included).
    pub resource_pack_pushes: Vec<Vec<u8>>,
    pub batches: usize,
    /// Current level key (`CommonPlayerSpawnInfo.dimension`) from the last
    /// Login / Respawn.
    pub dimension: Option<String>,
    /// Vertical layout of the current level (`CommonPlayerSpawnInfo
    /// .dimensionType` resolved through the synchronised `dimension_type`
    /// registry); chunk packets are decoded with it. Overworld until the
    /// Play Login arrives.
    pub layout: ChunkLayout,
    /// `dimension_type` entries whose data the server synchronised
    /// (entries from a known pack carry none; see [`ChunkLayout::vanilla`]).
    pub dimension_type_data: HashMap<String, ChunkLayout>,
}
impl ClientState {
    pub fn block(&self, p: [i32; 3]) -> Option<i32> {
        let c = self
            .chunks
            .get(&(p[0].div_euclid(16), p[2].div_euclid(16)))?;
        let sy = self.layout.section_index(p[1])?;
        let i =
            (p[1].rem_euclid(16) * 256 + p[2].rem_euclid(16) * 16 + p[0].rem_euclid(16)) as usize;
        Some(*c.get(sy)?.get(i)? as i32)
    }
    fn set_block(&mut self, p: [i32; 3], s: i32) {
        let Some(sy) = self.layout.section_index(p[1]) else {
            return;
        };
        if let Some(c) = self
            .chunks
            .get_mut(&(p[0].div_euclid(16), p[2].div_euclid(16)))
            && let Some(sec) = c.get_mut(sy)
        {
            let i = (p[1].rem_euclid(16) * 256 + p[2].rem_euclid(16) * 16 + p[0].rem_euclid(16))
                as usize;
            sec[i] = s as u32;
        }
    }
    /// Registry entry index as synchronised in configuration (data-driven
    /// registries such as damage_type are ordered by the server).
    pub fn registry_index(&self, registry: &str, entry: &str) -> Option<i32> {
        self.registries
            .get(registry)?
            .iter()
            .position(|e| e == entry)
            .map(|i| i as i32)
    }
    /// Records one `ClientboundRegistryDataPacket` (entry names in order,
    /// optional entry data). For `minecraft:dimension_type` the `min_y` /
    /// `height` of entries that carry data are kept for chunk decoding.
    pub fn record_registry(
        &mut self,
        registry: String,
        entries: Vec<(String, Option<codec::Nbt>)>,
    ) {
        if registry == "minecraft:dimension_type" {
            for (name, data) in &entries {
                if let Some(layout) = data.as_ref().and_then(ChunkLayout::from_nbt) {
                    self.dimension_type_data.insert(name.clone(), layout);
                }
            }
        }
        self.registries
            .insert(registry, entries.into_iter().map(|(n, _)| n).collect());
    }
    /// Enters the level of a Play Login / Respawn. `dim_type` is the
    /// `Holder<DimensionType>` id (`DimensionType.STREAM_CODEC` =
    /// `ByteBufCodecs.holderRegistry`: index into the synchronised
    /// `dimension_type` registry). Chunks of a previous level are dropped
    /// when the level key changes, since they do not belong to the new one.
    fn enter_level(&mut self, dim_type: i32, dimension: &str, tick: u64) {
        let name = usize::try_from(dim_type).ok().and_then(|i| {
            self.registries
                .get("minecraft:dimension_type")?
                .get(i)
                .cloned()
        });
        let layout = name.as_deref().and_then(|n| {
            self.dimension_type_data
                .get(n)
                .copied()
                .or_else(|| ChunkLayout::vanilla(n))
        });
        match layout {
            Some(l) => self.layout = l,
            None => self.decode_errors.push(format!(
                "dimension type {dim_type} ({name:?}) at tick {tick}: no min_y/height (not synchronised with data and not a vanilla 26.3 type); chunks decoded with {:?}",
                self.layout
            )),
        }
        if self.dimension.as_deref() != Some(dimension) {
            if self.dimension.is_some() {
                self.chunks.clear();
            }
            self.dimension = Some(dimension.to_owned());
        }
    }
}

/// Decodes one Play packet (ID included) the way the client pump does:
/// with the client's current [`ChunkLayout`], then updates the model and
/// records the event or the decode error. Returns the mandatory replies.
pub fn receive(st: &mut ClientState, packet: &[u8], tick: u64) -> Vec<Vec<u8>> {
    let mut r = Rd::new(packet);
    let id = match r.varint() {
        Ok(id) => id,
        Err(e) => {
            st.decode_errors.push(format!("packet id: {e}"));
            return Vec::new();
        }
    };
    let raw = packet[packet.len() - r.remaining()..].to_vec();
    let decoded = packets::decode_with(id, &mut r, st.layout);
    let mut replies = Vec::new();
    record(st, id, raw, decoded, tick, &mut replies);
    replies
}

/// Applies a decoded Play packet to the model and records it.
fn record(
    st: &mut ClientState,
    id: i32,
    raw: Vec<u8>,
    decoded: codec::R<Cb>,
    tick: u64,
    replies: &mut Vec<Vec<u8>>,
) {
    match decoded {
        Err(DecodeError(e)) => {
            st.decode_errors
                .push(format!("play packet {id:#04x} at tick {tick}: {e}"));
        }
        Ok(pkt) => {
            apply(st, &pkt, tick, replies);
            let seq = st.events.len();
            st.events.push(Event {
                tick,
                seq,
                id,
                pkt,
                raw,
            });
        }
    }
}

struct Shared {
    activity: AtomicU64,
    t0: Mutex<Option<Instant>>,
    player_entities: Mutex<Vec<i32>>,
    /// `u64::MAX`: stamp events from the virtual clock (`t0`). Otherwise the
    /// stock-server backend sets the stepped game time here (see
    /// `stock::Stock::step`), and events are stamped with it.
    fixed_tick: AtomicU64,
}

pub struct Server {
    pub service: Arc<Service>,
    pub address: std::net::SocketAddr,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    task: Option<JoinHandle<io::Result<()>>>,
    _inhibit: std::sync::mpsc::Sender<()>,
    _watchdog: std::sync::mpsc::Sender<()>,
    shared: Arc<Shared>,
    pub spec: Spec,
}

impl Server {
    /// Starts a server. Must be called from a `start_paused = true`,
    /// current-thread tokio test.
    pub async fn start(spec: Spec) -> Self {
        Self::start_inner(spec, None).await.0
    }

    /// Starts a server backed by a `WorldSave` checkpoint directory, restoring
    /// any existing checkpoint before publishing the service.
    pub async fn start_with_save(
        spec: Spec,
        save_dir: &std::path::Path,
    ) -> (Self, Arc<crate::world_save::WorldSave>) {
        let (srv, save) = Self::start_inner(spec, Some(save_dir)).await;
        (srv, save.expect("world save"))
    }

    async fn start_inner(
        spec: Spec,
        save_dir: Option<&std::path::Path>,
    ) -> (Self, Option<Arc<crate::world_save::WorldSave>>) {
        assert!(
            tokio::runtime::Handle::current().runtime_flavor()
                == tokio::runtime::RuntimeFlavor::CurrentThread,
            "vanilla-likeness tests must use #[tokio::test(start_paused = true)]"
        );
        // Same steps as `Service::generate_instances`, except that the
        // immutable generated base terrain is shared across tests (see
        // `cached_base`). All mutable state below is built fresh.
        let (base, default_spawn) = cached_base(spec.preset);
        let mut service = Service::with_terrain_instances(
            1,
            smolmc_world::WorldProfile::builder(),
            base,
            spec.spawn.unwrap_or(default_spawn),
        )
        .expect("with_terrain_instances");
        service.set_hardcore(spec.hardcore);
        // Stock parity: the stock backend runs the vanilla default
        // (`view-distance=10`), so distant summons pair there. The
        // library default (`LIBRARY_VIEW_DISTANCE` = 2) caps entity
        // tracking at 32 blocks — the ender dragon summon at z=40.5
        // would never pair. 3 chunks (48 blocks) covers the farthest
        // harness summon; the harness join cannot stream the 10-chunk
        // volume (441 chunks) within its fixture window.
        service.settings.view_distance = 3;
        service
            .configure_items(gameplay::ItemConfig {
                policy: spec.policy,
                ..Default::default()
            })
            .expect("configure_items");
        service
            .configure_crafting(spec.crafting)
            .expect("configure_crafting");
        let spawn = service.arena_spawn();
        service
            .configure_pvp(gameplay::Config {
                enabled: spec.pvp,
                spawn,
            })
            .expect("configure_pvp");
        let save = save_dir.map(|dir| {
            let (ws, _restored) =
                crate::world_save::WorldSave::open_with_source(&mut service, None, dir, None, None)
                    .expect("WorldSave::open_with_source");
            Arc::new(ws)
        });
        Self::start_tail(service, spec, save).await
    }

    /// Opt-in NON-ARENA start path (suite-owner authorized, additive only;
    /// D6 non-arena action-packet slice).
    ///
    /// Mirrors the SHIPPED DEFAULT server path — `crates/server/src/main.rs`
    /// without `--import-world`/`--generate` (:563-574 `Service::
    /// with_profiled_instances` + `configure_items` + `configure_crafting`,
    /// then :584 `configure_pvp` with `gameplay::Config::default()`, whose
    /// `enabled` is false, `gameplay.rs:23-31`) — so `imported = None` and
    /// `arena = config.enabled || self.imported.is_some()`
    /// (`crates/sessions/src/lib.rs:2582`) is FALSE. The arena gate at
    /// `lib.rs:4224` is then skipped and the gate-exclusive serverbound ids
    /// 0x12/0x1a/0x22/0x42/0x43 fall through to `play::decode` →
    /// `UnexpectedPacket` → bare close (`lib.rs:4282-4290`).
    ///
    /// NO existing path is altered: `Server::start`/`start_with_save` still
    /// run `start_inner` unchanged (imported-terrain base → arena), and the
    /// former `start_inner` tail is a pure code move into [`Self::start_tail`]
    /// (same statements, same order). The world profile is the harness
    /// convention (`WorldProfile::builder()`); the profile bits only gate
    /// build permissions, which this path does not exercise.
    pub async fn start_nonarena() -> Self {
        assert!(
            tokio::runtime::Handle::current().runtime_flavor()
                == tokio::runtime::RuntimeFlavor::CurrentThread,
            "vanilla-likeness tests must use #[tokio::test(start_paused = true)]"
        );
        let mut service =
            Service::with_profiled_instances(1, smolmc_world::WorldProfile::builder())
                .expect("with_profiled_instances");
        service.set_hardcore(false);
        // Same tracking-range convention as `start_inner` (stock parity:
        // distant summons pair there).
        service.settings.view_distance = 3;
        service
            .configure_items(gameplay::ItemConfig::default())
            .expect("configure_items");
        service
            .configure_crafting(false)
            .expect("configure_crafting");
        let spawn = service.arena_spawn();
        service
            .configure_pvp(gameplay::Config {
                enabled: false,
                spawn,
            })
            .expect("configure_pvp");
        let spec = Spec {
            preset: smolmc_world::BuiltinPreset::Flat,
            pvp: false,
            crafting: false,
            policy: gameplay::InventoryPolicy::ArenaKit,
            spawn: None,
            hardcore: false,
        };
        let (s, _) = Self::start_tail(service, spec, None).await;
        s
    }

    /// The post-service-construction tail shared by every start path
    /// (listener, watchdog, settle). PURE EXTRACTION from the former
    /// `start_inner` body: the statements and their order are unchanged, so
    /// every existing start path keeps byte-identical behavior.
    async fn start_tail(
        service: Service,
        spec: Spec,
        save: Option<Arc<crate::world_save::WorldSave>>,
    ) -> (Self, Option<Arc<crate::world_save::WorldSave>>) {
        let service = Arc::new(service);
        service.start_active_furnace_lighting();
        // Freeze virtual time: a running blocking task inhibits auto-advance.
        let (inhibit, held) = std::sync::mpsc::channel::<()>();
        tokio::task::spawn_blocking(move || {
            let _ = held.recv();
        });
        let shared = Arc::new(Shared {
            activity: AtomicU64::new(0),
            t0: Mutex::new(None),
            player_entities: Mutex::new(Vec::new()),
            fixed_tick: AtomicU64::new(u64::MAX),
        });
        *shared.t0.lock().unwrap() = Some(Instant::now());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let (stop, done) = tokio::sync::oneshot::channel::<()>();
        let svc = Arc::clone(&service);
        let next_uuid = Arc::new(AtomicI32::new(1));
        let shared_conn = Arc::clone(&shared);
        let task = tokio::spawn(serve_with(
            listener,
            NetConfig {
                max_connections: 64,
                accepts_per_second: 10_000,
                accepts_per_ip_per_second: 10_000,
                ..NetConfig::default()
            },
            Arc::new(NetMetrics::default()),
            async {
                let _ = done.await;
            },
            move |connection, context| {
                let service = Arc::clone(&svc);
                let n = next_uuid.fetch_add(1, Relaxed);
                let shared = Arc::clone(&shared_conn);
                async move { serve_post_login(service, connection, context, n, shared).await }
            },
        ));
        let test = std::thread::current()
            .name()
            .unwrap_or("<unnamed test>")
            .to_owned();
        let (watchdog, released) = std::sync::mpsc::channel::<()>();
        let limit = watchdog_limit();
        let shared_wd = Arc::clone(&shared);
        std::thread::spawn(move || {
            // Progress-aware backstop. `activity` counts packets the client pump
            // has processed; a connected client receives SetTime every 20 ticks,
            // so a healthy (even very slow) fast-forward keeps moving it. Abort on
            // a frozen counter (server-side deadlock) once traffic was observed,
            // or on the absolute cap while no traffic was ever seen.
            let mut last = shared_wd.activity.load(Relaxed);
            let mut moved = std::time::Instant::now();
            let started = std::time::Instant::now();
            loop {
                match released.recv_timeout(Duration::from_secs(1)) {
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        let now = shared_wd.activity.load(Relaxed);
                        if now != last {
                            last = now;
                            moved = std::time::Instant::now();
                        }
                        if last != 0 {
                            if moved.elapsed() > WATCHDOG_STALL {
                                eprintln!(
                                    "VANILLA-LIKENESS WATCHDOG: test `{test}` made no client-packet progress for {WATCHDOG_STALL:?}; aborting the test process (server-side deadlock outside the harness's bounded waits)"
                                );
                                std::process::abort();
                            }
                        } else if started.elapsed() > limit {
                            eprintln!(
                                "VANILLA-LIKENESS WATCHDOG: test `{test}` exceeded {limit:?} of real time with no client traffic; aborting the test process (unbounded wait outside the harness, e.g. a server-side deadlock)"
                            );
                            std::process::abort();
                        }
                    }
                    // Server dropped (test finished) or channel disconnected: release.
                    _ => return,
                }
            }
        });
        let s = Self {
            service,
            address,
            stop: Some(stop),
            task: Some(task),
            _inhibit: inhibit,
            _watchdog: watchdog,
            shared,
            spec,
        };
        s.settle().await;
        (s, save)
    }

    /// Virtual ticks elapsed since server start.
    pub fn now(&self) -> u64 {
        let t0 = self.shared.t0.lock().unwrap().unwrap();
        (Instant::now() - t0).as_millis() as u64 / vanilla::TICK_MS
    }

    /// True while any player has an async terrain/lighting `spawn_blocking`
    /// commit in flight (`State::pending_commit`). Unlike `pending_block`,
    /// `pending_commit` never waits on virtual-time retry timers, so `settle()`
    /// can safely wait for it while virtual time is frozen.
    fn has_pending_block_commit(&self) -> bool {
        let ids: Vec<i32> = self.shared.player_entities.lock().unwrap().clone();
        ids.into_iter().any(|entity| {
            self.service
                .worlds
                .test_game(entity)
                .is_some_and(|game| game.try_lock().map_or(true, |g| g.pending_commit))
        })
    }

    /// Waits (real time, virtual clock frozen) until no client received a
    /// packet for 3 consecutive 2 ms polls and no async terrain commit is
    /// still running on the blocking pool.
    pub async fn settle(&self) {
        let mut stable = 0;
        let mut last = self.shared.activity.load(Relaxed);
        let started = std::time::Instant::now();
        while stable < 3 {
            if started.elapsed() > SETTLE_LIMIT {
                panic!(
                    "HARNESS TIMEOUT: server traffic never went quiet within {SETTLE_LIMIT:?} of real time at virtual tick {} (unbounded packet stream)",
                    self.now()
                );
            }
            tokio::task::yield_now().await;
            tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(2)))
                .await
                .unwrap();
            let now = self.shared.activity.load(Relaxed);
            // `test_light_pending`: world lighting jobs (e.g. from fluid
            // ticks) run on `spawn_blocking` in real time; SmolMC retries
            // edits while one is in flight, so the tick must not advance
            // until it finishes (VALIDATION, "Full Linux run").
            if now == last
                && !self.has_pending_block_commit()
                && !self.service.worlds.test_light_pending()
            {
                stable += 1;
            } else {
                stable = 0;
                last = now;
            }
        }
    }

    /// Advances exactly `n` server ticks (50 ms of virtual time each),
    /// settling after each.
    pub async fn tick(&self, n: u64) {
        for _ in 0..n {
            tokio::time::advance(TICK).await;
            self.settle().await;
        }
    }

    /// Advances `n` virtual ticks (50 ms each) while draining clientbound packets
    /// in real time (3 x 2 ms quiet window), WITHOUT waiting on `test_light_pending()`
    /// or `has_pending_block_commit()`. Used to detect tick-exact discrepancies
    /// (such as `FLU-01`) that `settle()`'s blocking-pool wait would conceal.
    pub async fn tick_no_light_wait(&self, n: u64) {
        for _ in 0..n {
            tokio::time::advance(TICK).await;
            let mut stable = 0;
            let mut last = self.shared.activity.load(Relaxed);
            let started = std::time::Instant::now();
            while stable < 3 {
                if started.elapsed() > SETTLE_LIMIT {
                    panic!("HARNESS TIMEOUT: traffic never went quiet in tick_no_light_wait");
                }
                tokio::task::yield_now().await;
                tokio::task::spawn_blocking(|| std::thread::sleep(Duration::from_millis(2)))
                    .await
                    .unwrap();
                let now = self.shared.activity.load(Relaxed);
                if now == last {
                    stable += 1;
                } else {
                    stable = 0;
                    last = now;
                }
            }
        }
    }

    /// Advances ticks until `pred` holds for `client`, up to `max` ticks.
    /// Returns the number of ticks advanced (0 if already true).
    pub async fn until(
        &self,
        client: &Client,
        max: u64,
        what: &str,
        pred: impl Fn(&ClientState) -> bool,
    ) -> u64 {
        self.settle().await;
        for t in 0..=max {
            if pred(&lock_now(&client.state, "ClientState (until predicate)")) {
                return t;
            }
            if t < max {
                self.tick(1).await;
            }
        }
        let st = lock_now(&client.state, "ClientState (until diagnostics)");
        panic!(
            "condition `{what}` not reached within {max} ticks for {}; last 25 events: {:#?}; decode errors: {:?}; closed: {:?}",
            st.name,
            st.events.iter().rev().take(25).collect::<Vec<_>>(),
            st.decode_errors,
            st.closed
        );
    }

    /// Connects a client and drives it through login, configuration and
    /// initial world load (Play Login, first teleport, first chunk batch).
    pub async fn join(&self, name: &str) -> Client {
        self.join_with(name, AutoReply::default()).await
    }
    pub async fn join_with(&self, name: &str, auto: AutoReply) -> Client {
        let client = self.connect(name, auto).await;
        self.until(
            &client,
            200,
            "initial join (login, teleport, chunks)",
            |s| {
                s.entity != 0
                    && s.position.is_some()
                    && s.pending_teleport.is_none()
                    && s.batches > 0
            },
        )
        .await;
        client
    }

    /// Finishes configuration without waiting for play handshakes. Tests can
    /// withhold acknowledgments or the loaded signal and observe the result.
    pub async fn connect(&self, name: &str, auto: AutoReply) -> Client {
        Client::connect(self, name, auto).await
    }

    pub async fn shutdown(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }

    // ---- fixtures (setup only; never the behaviour under test) ----------

    /// Replaces the player's whole inventory (46 menu slots, vanilla
    /// `InventoryMenu` numbering) through the implementation's test hook.
    /// Panics if the implementation cannot represent an item: that is
    /// recorded as missing functionality, not skipped.
    pub async fn fixture_inventory(&self, client: &Client, slots: &[(usize, &str, i32)]) {
        // Resolve every item before touching server state: a MISSING
        // FUNCTIONALITY panic while holding the game mutex would poison it
        // and make the session's own teardown panic.
        let items: Vec<(usize, smolmc_protocol_777::pvp::Item)> = slots
            .iter()
            .map(|&(slot, name, count)| {
                let item = smolmc_protocol_777::pvp::Item::new(vanilla::item_id(name), count.clamp(0, 255) as u8, 0)
                    .unwrap_or_else(|| panic!("MISSING FUNCTIONALITY: implementation cannot represent item {name} x{count}"));
                assert!(slot < 46, "fixture slot {slot} outside InventoryMenu's 46 slots");
                (slot, item)
            })
            .collect();
        let game = self
            .service
            .worlds
            .test_game(client.entity())
            .expect("player game state");
        {
            let mut g = lock_now(&game, "player game state (fixture_inventory)");
            for s in g.inventory.slots.iter_mut() {
                *s = smolmc_protocol_777::pvp::Item::Empty;
            }
            for (slot, item) in items {
                g.inventory.slots[slot] = item;
            }
            g.inventory.changed();
        }
        self.push_inventory(client).await;
    }
    /// Asks the server to resend the player's inventory (the replication
    /// directory's `inventory_sync`), using a no-op GiveItem(Empty).
    pub async fn push_inventory(&self, client: &Client) {
        let world = self.service.default_world().unwrap();
        self.service
            .hub()
            .await
            .control_player(
                client.entity(),
                world.id,
                crate::replication::PlayerOp::GiveItem {
                    item: smolmc_protocol_777::pvp::Item::Empty,
                    potion_kind: 0,
                },
            )
            .expect("inventory sync op");
        self.settle().await;
        self.tick(1).await;
    }

    /// Escape hatch for setup the dedicated fixtures do not cover. Tests that
    /// use it must say why in their documentation.
    pub async fn with_game<T>(
        &self,
        client: &Client,
        f: impl FnOnce(&mut gameplay::State) -> T,
    ) -> T {
        let game = self
            .service
            .worlds
            .test_game(client.entity())
            .expect("player game state");
        // Setup closures must not panic while the production mutex is held
        // (it would poison it); run under catch_unwind and re-raise after the
        // guard is released and the poison cleared.
        let out = {
            let mut g = lock_now(&game, "player game state (with_game)");
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(&mut g)))
        };
        let out = match out {
            Ok(v) => v,
            Err(e) => std::panic::resume_unwind(e),
        };
        self.settle().await;
        out
    }
    /// Sets health/food/saturation/exhaustion through the control API and
    /// synchronizes the owner's `SetHealth` packet, then lets one tick settle
    /// the delivery. Exhaustion itself is server-only state.
    pub async fn fixture_vitals(
        &self,
        client: &Client,
        health: f32,
        food: i32,
        saturation: f32,
        exhaustion: f32,
    ) {
        let world = self.service.default_world().unwrap();
        let (reply, confirmed) = tokio::sync::oneshot::channel();
        self.service
            .hub()
            .await
            .control_player(
                client.entity(),
                world.id,
                crate::replication::PlayerOp::SetVitals {
                    health,
                    food,
                    saturation,
                    exhaustion,
                    reply,
                },
            )
            .expect("vitals sync op");
        assert!(
            confirmed.await.expect("vitals sync reply"),
            "vitals control had no game state to update"
        );
        self.settle().await;
        self.tick(1).await;
    }
    /// Spawns a mob through the public control API (`Service::spawn_mob`,
    /// used by the Java bridge `/summon` path). Returns its entity ID.
    pub async fn fixture_mob(&self, kind: &str, pos: [f64; 3]) -> i32 {
        let world = self.service.default_world().unwrap();
        let id = self
            .service
            .spawn_mob(world, kind, pos)
            .await
            .unwrap_or_else(|e| panic!("MISSING FUNCTIONALITY: cannot spawn mob {kind}: {e:?}"));
        self.settle().await;
        id
    }
    /// `Service::spawn_mob_configured` (the `/summon` NBT analogue).
    pub async fn fixture_mob_configured(&self, kind: &str, pos: [f64; 3], nbt: &str) -> i32 {
        let world = self.service.default_world().unwrap();
        let id = self
            .service
            .spawn_mob_configured(world, kind, pos, Some(nbt))
            .await
            .unwrap_or_else(|e| {
                panic!("MISSING FUNCTIONALITY: cannot spawn mob {kind} with NBT {nbt}: {e:?}")
            });
        self.settle().await;
        id
    }
    /// `Service::give_effect` (the `/effect give` analogue).
    pub async fn fixture_effect(&self, client: &Client, effect: &str, amplifier: u8, ticks: i32) {
        let (entity, uuid) = {
            let st = client.st();
            (st.entity, st.uuid)
        };
        self.service
            .give_effect(entity, uuid, effect, amplifier, ticks)
            .await
            .unwrap_or_else(|e| {
                panic!("MISSING FUNCTIONALITY: cannot give effect {effect}: {e:?}")
            });
        self.settle().await;
    }
    /// `Service::set_world_time`.
    pub async fn fixture_time(&self, ticks: i64, paused: bool) {
        let world = self.service.default_world().unwrap();
        self.service
            .set_world_time(world, ticks, paused)
            .await
            .expect("set_world_time");
        self.settle().await;
    }
    /// `Service::set_game_mode` (0 survival, 1 creative, 2 adventure).
    pub async fn fixture_game_mode(&self, client: &Client, mode: u8) {
        let (entity, uuid) = {
            let st = client.st();
            (st.entity, st.uuid)
        };
        self.service
            .set_game_mode(entity, uuid, mode)
            .await
            .expect("set_game_mode");
        self.settle().await;
    }

    // ---- privileged command sources (setup gates) ------------------------
    //
    // `Service::invoke_command` is the Java bridge's callback dispatcher: it
    // only emits a control event for a bridge-registered command name and
    // returns `InvalidRequest` for anything else. It is not a server console
    // and cannot grant operator status, so tests must never use it to run
    // vanilla commands. Use these gates instead.

    /// Grants vanilla operator status to `client`, as the dedicated server
    /// console's `/op <name>` does, and proves the grant over the wire.
    ///
    /// VANILLA: `server/players/PlayerList.java` `op` (591-602) adds an ops
    ///   entry with `MinecraftServer.operatorUserPermissions()`, i.e. the
    ///   `op-permission-level` property whose default is
    ///   `LevelBasedPermissionSet.OWNER`
    ///   (`server/dedicated/DedicatedServerProperties.java:146`), then
    ///   `sendPlayerPermissionLevel` (616-645) sends
    ///   `ClientboundEntityEventPacket(player, 28)`
    ///   (`world/entity/EntityEvent.java` `PERMISSION_LEVEL_OWNERS = 28`)
    ///   followed by `Commands.sendCommands(player)`.
    /// GATE: the grant counts only after the client sees EntityEvent 28 for
    ///   its own entity and a later Commands packet, so the fixture's effect
    ///   is verified independently of how the implementation stores it.
    /// IMPLEMENTATION: `Service::grant_operator(name, 4)` (the SmolMC
    ///   operator list; `ops.json` when configured). It panics with
    ///   `MISSING FUNCTIONALITY` only if the implementation rejects the grant.
    pub async fn grant_operator(&self, client: &Client) {
        let (name, entity) = {
            let st = client.st();
            (st.name.clone(), st.entity)
        };
        let mark = client.mark();
        if let Err(why) = self.operator_grant_path(&name) {
            panic!(
                "MISSING FUNCTIONALITY: cannot grant operator status to {name} \
                 (vanilla console `/op {name}` -> PlayerList.op): {why}"
            );
        }
        self.until(
            client,
            5,
            "operator grant gate: own EntityEvent 28, then Commands",
            |st| operator_gate_reached(&st.events[mark..], entity),
        )
        .await;
    }
    /// The implementation's operator grant: `Service::grant_operator` at
    /// OWNERS (4), the dedicated default `op-permission-level`.
    fn operator_grant_path(&self, name: &str) -> Result<(), &'static str> {
        self.service
            .grant_operator(name, 4)
            .map_err(|_| "Service::grant_operator rejected the player (not online)")
    }

    /// Runs `command` (no leading slash) from vanilla's server console.
    /// Prefer an operator client and [`Server::command_feedback`]; use this
    /// only when the console's own source position or identity is part of
    /// the behaviour under test.
    ///
    /// VANILLA: `server/MinecraftServer.java` `createCommandSourceStack`
    ///   (1836-1840): permission `LevelBasedPermissionSet.OWNER`, position
    ///   `Vec3.atLowerCornerOf(getRespawnData().pos())`, rotation zero, name
    ///   "Server". `DedicatedServer.handleConsoleInputs` runs queued input
    ///   during the server tick. Console feedback is not sent to players, so
    ///   callers must verify the command's effect through a packet.
    /// IMPLEMENTATION: `Service::run_console` (OWNER source "Server" at the
    ///   world spawn lower corner, rotation zero).
    pub async fn console(&self, command: &str) {
        if let Err(why) = self.console_path(command) {
            panic!(
                "MISSING FUNCTIONALITY: cannot run `/{command}` from a server console \
                 source (vanilla MinecraftServer.createCommandSourceStack, OWNER): {why}"
            );
        }
        self.settle().await;
    }
    /// Sets the difficulty with operator `client`'s `/difficulty <name>`
    /// (`server/commands/DifficultyCommand.java:34-56`, gamemaster level).
    /// Takes the operator gate, then requires both the
    /// `commands.difficulty.success` reply and a `ChangeDifficulty(id)`
    /// update (`MinecraftServer.sendDifficultyUpdate`, 1453-1456) before the
    /// caller relies on it. EASY is the dedicated default
    /// (`DedicatedServerProperties.java:125`); `/difficulty easy` would fail
    /// with `commands.difficulty.failure`, so check
    /// [`Client::observed_difficulty`] for EASY instead.
    pub async fn set_difficulty(&self, client: &Client, name: &str, id: u8) {
        self.grant_operator(client).await;
        self.command_feedback(
            client,
            &format!("difficulty {name}"),
            "commands.difficulty.success[",
            5,
        )
        .await;
        assert_eq!(
            client.observed_difficulty(),
            Some(id),
            "setup gate: `/difficulty {name}` must send ChangeDifficulty({id})"
        );
    }

    /// The implementation's console source: `Service::run_console`.
    fn console_path(&self, command: &str) -> Result<(), &'static str> {
        self.service
            .run_console(command)
            .map(|_| ())
            .map_err(|_| "Service::run_console rejected the command")
    }

    /// Sends `/command` from `client` as a real `ServerboundChatCommandPacket`
    /// and waits at most `max_ticks` for a `SystemChat` whose plain text (see
    /// `codec::Text::plain`: translation key, then `[args]`) starts with
    /// `feedback`. Returns every event since the command was sent.
    ///
    /// VANILLA: `commands/CommandSourceStack.java` `sendSuccess` reaches an
    ///   operator player while `send_command_feedback` is true (default), and
    ///   `sendFailure` (325-330) always reaches a player
    ///   (`ServerPlayer.acceptsFailure` returns true). Parse errors come from
    ///   `Commands.finishParsing` and execution errors from
    ///   `CommandSourceStack.handleError`, both as the exception's raw
    ///   message. Use this to prove that a permissioned setup command took
    ///   effect before asserting the behaviour it enables.
    pub async fn command_feedback(
        &self,
        client: &Client,
        command: &str,
        feedback: &str,
        max_ticks: u64,
    ) -> Vec<Event> {
        let mark = client.mark();
        client.send(out::chat_command(command));
        self.settle().await;
        let what = format!("`/{command}` feedback starting with `{feedback}`");
        self.until(client, max_ticks, &what, |st| {
            st.events[mark..]
                .iter()
                .any(|e| system_chat_starts_with(e, feedback))
        })
        .await;
        client.events_since(mark)
    }

    /// Sets a block in the live world through the implementation's terrain
    /// edit API (a test analogue of `/setblock`).
    pub async fn fixture_block(&self, pos: [i32; 3], name: &str, props: &[(&str, &str)]) {
        let state = vanilla::state(name, props);
        let material = smolmc_world::Material::from_state(state).unwrap_or_else(|| {
            panic!(
                "MISSING FUNCTIONALITY: implementation cannot represent block {}",
                vanilla::describe_state(state)
            )
        });
        let world = self.service.default_world().unwrap();
        // Asynchronous lighting jobs in `worlds.light_pending` run on OS worker
        // threads independently of virtual time, so yield briefly if `Busy`.
        for attempt in 0..400 {
            match self
                .service
                .edit_terrain(world, vec![(pos, material)])
                .await
            {
                Ok(()) => break,
                Err(smolmc_world::WorldError::Busy) if attempt + 1 < 400 => {
                    tokio::task::yield_now().await;
                    let (tx, rx) = tokio::sync::oneshot::channel::<()>();
                    tokio::task::spawn_blocking(move || {
                        std::thread::sleep(Duration::from_millis(3));
                        let _ = tx.send(());
                    });
                    let _ = rx.await;
                }
                Err(smolmc_world::WorldError::Busy) => panic!(
                    "edit_terrain({pos:?}, {name}) stayed Busy for 400 attempts: a lighting job never \
                     finished, or the edit would put a collision box inside a live player \
                     (fixture setup error, not a vanilla result)"
                ),
                Err(e) => panic!("edit_terrain: {e:?}"),
            }
        }
        self.settle().await;
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

/// Mirrors `Service::handle` after Mojang verification: compression,
/// Login Finished, configuration, Play Login, play.
async fn serve_post_login(
    service: Arc<Service>,
    mut connection: Connection,
    context: smolmc_network::ConnectionContext,
    n: i32,
    shared: Arc<Shared>,
) -> io::Result<()> {
    connection.enable_encryption(&SHARED_KEY)?;
    // Login Start (username) is read by the real path before authentication.
    let first = connection.inbound.read_packet().await?;
    let (username, _) = login::login_start(&first)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
    let mut uuid = [0u8; 16];
    uuid[0] = 0x7e;
    uuid[12..].copy_from_slice(&n.to_be_bytes());
    let profile = login::Profile {
        uuid,
        name: username.to_owned(),
        properties: Vec::new(),
    };
    let lease = service.registry.claim(profile.uuid)?;
    let entity = service
        .next_entity
        .try_update(Relaxed, Relaxed, |v| (v < 999_999_999).then_some(v + 1))
        .map_err(|_| io::Error::other("entity identifiers exhausted"))?;
    shared.player_entities.lock().unwrap().push(entity);
    connection.outbound.send(&login::compression(256)).await?;
    connection.enable_compression(256)?;
    connection.inbound.set_limit(CONTROL_LIMIT)?;
    connection
        .outbound
        .send(&login::login_finished(&profile, &service.protocol_session))
        .await?;
    login::empty_packet(&connection.inbound.read_packet().await?, 3)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{e:?}")))?;
    let _lease = lease;
    service.configure(&mut connection).await?;
    let instance = service
        .worlds
        .route(service.next_route.fetch_add(1, Relaxed))
        .map_err(|_| io::Error::other("no ready world"))?;
    let handle = service
        .worlds
        .handle(instance)
        .map_err(|_| io::Error::other("unknown world"))?;
    // Mirror `Service::handle`'s `LoginRules`: the game-rule flags come from
    // the routed world's `GameRules` (a fresh joiner observes the current
    // `limited_crafting` etc.). Default rule values keep these bytes
    // identical to the previous `..Default::default()`.
    let rules = crate::gamerules::of(instance);
    connection
        .outbound
        .send(&login::play_login_with_rules(
            entity,
            service.registries.dimension_id,
            service.max_players(),
            service.world_mode(handle),
            None,
            login::LoginRules {
                // CMB-edge_death2-08: the harness join path carries the
                // service's hardcore setting (identical bytes when false).
                reduced_debug_info: rules.bool(crate::gamerules::Rule::ReducedDebugInfo),
                show_death_screen: !rules.bool(crate::gamerules::Rule::ImmediateRespawn),
                limited_crafting: rules.bool(crate::gamerules::Rule::LimitedCrafting),
                hardcore: service.settings().hardcore,
                // `PlayerList.placeNewPlayer` advertises the SERVER's
                // configured view/simulation distance (single source):
                // `ChunkMap.getPlayerViewDistance` clamps the client's
                // request to it. The `..Default::default()` fallback
                // advertised 2 while the service ran 3, so test-side
                // range derivations (32) disagreed with the applied
                // tracking radius (48).
                view_distance: service.settings().view_distance,
                simulation_distance: service.settings().simulation_distance,
                ..Default::default()
            },
        ))
        .await?;
    service
        .play(
            &mut connection,
            &context,
            entity,
            Arc::new(profile),
            instance,
        )
        .await
}

pub struct Client {
    pub state: Arc<Mutex<ClientState>>,
    tx: mpsc::UnboundedSender<Vec<Vec<u8>>>,
    task: Option<JoinHandle<()>>,
}

impl Client {
    async fn connect(server: &Server, name: &str, auto: AutoReply) -> Self {
        let (stream, ack) = client_socket(server.address).await;
        // A respawn resend is 49 chunks of uncompressed 26.3 chunk data
        // (~8.4 MB); on an idle machine the whole burst lands inside one
        // 1-second work window, so the default 8 MiB/s ceiling only
        // tolerated it under full-suite load. Raise this client's ceiling
        // 8x; the flood guard and the 4 MiB memory lease stay.
        let budget = ByteBudget::new(4 << 20);
        budget.set_inbound_work_per_second(64 << 20);
        let mut conn = Connection::new(stream, budget);
        conn.inbound.receive_server_packets().unwrap();
        conn.inbound.set_work_limit(64 << 20).unwrap();
        // Handshake (intent 2 = login) and Login Start are sent in plain
        // text by a vanilla client; the harness skips the encryption
        // exchange and enables the agreed key immediately, as the server
        // side does in `serve_post_login`.
        conn.enable_encryption(&SHARED_KEY).unwrap();
        let mut hello = Wr::packet(vanilla::login_sb::HELLO);
        hello.string(name).raw(&[0; 16]);
        conn.outbound.send(&hello.0).await.unwrap();
        let state = Arc::new(Mutex::new(ClientState {
            name: name.into(),
            auto,
            ..Default::default()
        }));
        // Login: Set Compression, then Login Finished.
        let p = real_deadline(PHASE_LIMIT, "Login Compression", conn.inbound.read_packet())
            .await
            .expect("login compression");
        let mut r = Rd::new(&p);
        assert_eq!(
            r.varint().unwrap(),
            vanilla::login_cb::LOGIN_COMPRESSION,
            "expected Login Compression"
        );
        let threshold = r.varint().unwrap();
        conn.enable_compression(threshold as usize).unwrap();
        let p = real_deadline(PHASE_LIMIT, "Login Finished", conn.inbound.read_packet())
            .await
            .expect("login finished");
        let mut r = Rd::new(&p);
        assert_eq!(r.varint().unwrap(), vanilla::login_cb::LOGIN_FINISHED);
        // ClientboundLoginFinishedPacket: GameProfile (UUID, name, properties).
        lock_now(&state, "ClientState (pump)").uuid = r.uuid().unwrap();
        conn.outbound
            .send(&Wr::packet(vanilla::login_sb::LOGIN_ACKNOWLEDGED).0)
            .await
            .unwrap();
        let mut conn = ClientConn::from(conn);
        configure_client(&mut conn, &state).await;
        let (tx, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(pump(
            conn,
            ack,
            rx,
            Arc::clone(&state),
            Arc::clone(&server.shared),
        ));
        server.settle().await;
        Self {
            state,
            tx,
            task: Some(task),
        }
    }

    pub fn entity(&self) -> i32 {
        self.st().entity
    }
    pub fn send(&self, packet: Vec<u8>) {
        let _ = self.tx.send(vec![packet]);
    }
    pub fn send_all(&self, packets: Vec<Vec<u8>>) {
        let _ = self.tx.send(packets);
    }
    /// Locked client state. Never hold the returned guard while calling
    /// anything else that reads client state; doing so panics (see
    /// `lock_now`) instead of deadlocking.
    pub fn st(&self) -> std::sync::MutexGuard<'_, ClientState> {
        lock_now(&self.state, "ClientState (`client.st()`)")
    }
    /// Index into the event log; use with `events_since`.
    pub fn mark(&self) -> usize {
        self.st().events.len()
    }
    pub fn events_since(&self, mark: usize) -> Vec<Event> {
        self.st().events[mark..].to_vec()
    }
    /// Panics with full diagnostics if any packet failed to decode or the
    /// connection closed unexpectedly. Call at the end of every test.
    pub fn assert_healthy(&self) {
        let st = self.st();
        assert!(
            st.decode_errors.is_empty(),
            "{}: packets failed vanilla decoding: {:#?}",
            st.name,
            st.decode_errors
        );
        assert!(
            st.closed.is_none(),
            "{}: connection closed: {:?}",
            st.name,
            st.closed
        );
    }
    pub fn position(&self) -> [f64; 3] {
        self.st().position.expect("no position yet")
    }
    /// Reports a client position (ServerboundMovePlayerPacket.Pos) and
    /// records it as the client's own position.
    pub fn move_to(&self, pos: [f64; 3], on_ground: bool) {
        self.st().position = Some(pos);
        self.send(out::move_pos(pos, on_ground));
    }
    pub fn uuid(&self) -> [u8; 16] {
        self.st().uuid
    }
    /// The difficulty id from the last `ClientboundChangeDifficultyPacket`
    /// (`Difficulty` id varint, then the locked flag). Vanilla sends it on
    /// join (`PlayerList.java:168`) and to every player on change.
    pub fn observed_difficulty(&self) -> Option<u8> {
        last_difficulty(&self.st().events)
    }
    /// Sends a vanilla Play disconnect-equivalent by dropping the socket.
    pub async fn disconnect(mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        if let Some(t) = self.task.take() {
            t.abort();
        }
    }
}

/// Transport timing of the harness client socket.
///
/// The harness models zero-latency loopback delivery: every tick-stamped
/// observation must depend on server ticks, never on TCP timers.
/// - TCP_NODELAY matches a vanilla client (`network/Connection.java:471`).
///   Without it, Nagle's algorithm held small serverbound packets until an
///   ACK arrived, so they reached the server after `settle()` returned.
/// - SmolMC's server does not set TCP_NODELAY on accepted sockets (vanilla
///   `server/network/ServerConnectionListener.java:75` does; DEFECTS NET-01).
///   With Linux delayed ACKs, its small clientbound packets then waited for
///   the client's ACK for up to tens of milliseconds and were stamped with
///   later ticks. On Linux the client therefore re-arms TCP_QUICKACK after
///   every read so the server's Nagle buffer is released at once. This only
///   changes when the client kernel acknowledges bytes; it sends no packet.
///   Evidence: `world::` matched the macOS run exactly only with both
///   settings (see VALIDATION.md, "Transport timing").
struct AckPolicy {
    #[cfg(target_os = "linux")]
    socket: std::net::TcpStream,
}
impl AckPolicy {
    fn rearm(&self) {
        #[cfg(target_os = "linux")]
        {
            use std::os::linux::net::TcpStreamExt;
            let _ = self.socket.set_quickack(true);
        }
    }
}

async fn client_socket(address: std::net::SocketAddr) -> (TcpStream, AckPolicy) {
    let stream = TcpStream::connect(address)
        .await
        .expect("connect harness client");
    stream
        .set_nodelay(true)
        .expect("TCP_NODELAY on harness client socket");
    #[cfg(target_os = "linux")]
    {
        let std_stream = stream.into_std().expect("harness socket into_std");
        let socket = std_stream.try_clone().expect("clone harness socket handle");
        let stream = TcpStream::from_std(std_stream).expect("harness socket from_std");
        let ack = AckPolicy { socket };
        ack.rearm();
        (stream, ack)
    }
    #[cfg(not(target_os = "linux"))]
    {
        (stream, AckPolicy {})
    }
}

/// The harness client's side of a connection: the network crate's inbound
/// half (default, every existing caller), or the stock-only
/// [`stock::WideInbound`] opted into with
/// `StockOptions::client_inbound_limit` for packets above the network
/// crate's 256 KiB client frame limit (`transport::OUTPUT_LIMIT`).
pub(crate) struct ClientConn {
    pub inbound: ClientInbound,
    pub outbound: TcpOutbound,
}
pub(crate) enum ClientInbound {
    Net(TcpInbound),
    Wide(stock::WideInbound),
}
/// A received packet from either inbound kind.
pub(crate) enum InPacket {
    Net(smolmc_network::transport::Packet),
    Wide(Vec<u8>),
}
impl std::ops::Deref for InPacket {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Self::Net(p) => p,
            Self::Wide(v) => v,
        }
    }
}
impl ClientInbound {
    pub(crate) async fn read_packet(&mut self) -> io::Result<InPacket> {
        match self {
            Self::Net(i) => i.read_packet().await.map(InPacket::Net),
            Self::Wide(i) => i.read_packet().await.map(InPacket::Wide),
        }
    }
}
impl ClientConn {
    pub(crate) fn enable_compression(&mut self, threshold: usize) -> io::Result<()> {
        match &mut self.inbound {
            ClientInbound::Net(i) => i.enable_compression(threshold)?,
            ClientInbound::Wide(i) => i.enable_compression(threshold),
        }
        self.outbound.enable_compression(threshold)
    }
}
impl From<Connection> for ClientConn {
    fn from(c: Connection) -> Self {
        Self {
            inbound: ClientInbound::Net(c.inbound),
            outbound: c.outbound,
        }
    }
}

/// Configuration phase as a vanilla client runs it: ClientInformation first,
/// then answer known packs, record registry data, echo keep-alives, and
/// acknowledge FinishConfiguration. Shared by the SmolMC and stock-server
/// backends.
async fn configure_client(conn: &mut ClientConn, state: &Arc<Mutex<ClientState>>) {
    // Configuration: client information first (vanilla client order).
    let mut info = Wr::packet(vanilla::configuration_sb::CLIENT_INFORMATION);
    // language, viewDistance, chatVisibility FULL(0), colors, skin parts
    // 0x7f, main hand RIGHT(1), text filtering, allow listing,
    // particle status ALL(0).
    info.string("en_us")
        .u8(8)
        .varint(0)
        .bool(true)
        .u8(0x7f)
        .varint(1)
        .bool(false)
        .bool(true)
        .varint(0);
    conn.outbound.send(&info.0).await.unwrap();
    loop {
        let p = real_deadline(
            PHASE_LIMIT,
            "configuration packet",
            conn.inbound.read_packet(),
        )
        .await
        .expect("configuration packet");
        let mut r = Rd::new(&p);
        let id = r.varint().unwrap();
        match id {
            vanilla::configuration_cb::SELECT_KNOWN_PACKS => {
                let mut w = Wr::packet(vanilla::configuration_sb::SELECT_KNOWN_PACKS);
                w.varint(1)
                    .string("minecraft")
                    .string("core")
                    .string("26.3");
                conn.outbound.send(&w.0).await.unwrap();
            }
            vanilla::configuration_cb::REGISTRY_DATA => {
                // `ClientboundRegistryDataPacket`: registry key, list of
                // `RegistrySynchronization.PackedRegistryEntry` (id, optional NBT).
                let reg = r.identifier().unwrap();
                let n = r.varint().unwrap();
                let mut entries = Vec::new();
                for _ in 0..n {
                    let name = r.identifier().unwrap();
                    let data = if r.bool().unwrap() {
                        Some(r.nbt().unwrap())
                    } else {
                        None
                    };
                    entries.push((name, data));
                }
                r.finish().expect("registry data trailing bytes");
                lock_now(&state, "ClientState (pump)").record_registry(reg, entries);
            }
            vanilla::configuration_cb::RESOURCE_PACK_PUSH => {
                let action = {
                    let mut st = lock_now(state, "ClientState (configuration)");
                    st.resource_pack_pushes.push(p.to_vec());
                    st.auto.resource_pack
                };
                if let Some(action) = action {
                    let mut w = Wr::packet(vanilla::configuration_sb::RESOURCE_PACK);
                    w.raw(&r.uuid().unwrap()).varint(action);
                    conn.outbound.send(&w.0).await.unwrap();
                }
            }
            vanilla::configuration_cb::KEEP_ALIVE => {
                let id = r.i64().unwrap();
                let mut w = Wr::packet(vanilla::configuration_sb::KEEP_ALIVE);
                w.i64(id);
                conn.outbound.send(&w.0).await.unwrap();
            }
            vanilla::configuration_cb::FINISH_CONFIGURATION => {
                conn.outbound
                    .send(&Wr::packet(vanilla::configuration_sb::FINISH_CONFIGURATION).0)
                    .await
                    .unwrap();
                break;
            }
            vanilla::configuration_cb::DISCONNECT => {
                panic!("disconnected during configuration: {:?}", r.text());
            }
            _ => {}
        }
    }
}

async fn pump(
    mut conn: ClientConn,
    ack: AckPolicy,
    mut rx: mpsc::UnboundedReceiver<Vec<Vec<u8>>>,
    state: Arc<Mutex<ClientState>>,
    shared: Arc<Shared>,
) {
    // Layout of the client's current level; refreshed after every applied
    // packet so a Login / Respawn takes effect for the next chunk.
    let mut layout = lock_now(&state, "ClientState (pump)").layout;
    loop {
        let packet = tokio::select! {
            biased;
            batch = rx.recv() => {
                let Some(batch) = batch else { return; };
                for p in batch {
                    if let Err(e) = conn.outbound.send(&p).await {
                        lock_now(&state, "ClientState (pump)").closed.get_or_insert(format!("write failed: {e}"));
                        return;
                    }
                }
                continue;
            }
            p = conn.inbound.read_packet() => p,
        };
        ack.rearm();
        let packet = match packet {
            Ok(p) => p,
            Err(e) => {
                lock_now(&state, "ClientState (pump)")
                    .closed
                    .get_or_insert(format!("read: {e} ({:?})", e.kind()));
                shared.activity.fetch_add(1, Relaxed);
                return;
            }
        };
        let tick = match shared.fixed_tick.load(Relaxed) {
            u64::MAX => {
                let t0 = shared.t0.lock().unwrap().unwrap();
                (Instant::now() - t0).as_millis() as u64 / vanilla::TICK_MS
            }
            stepped => stepped,
        };
        let mut r = Rd::new(&packet);
        let id = match r.varint() {
            Ok(id) => id,
            Err(e) => {
                lock_now(&state, "ClientState (pump)")
                    .decode_errors
                    .push(format!("packet id: {e}"));
                continue;
            }
        };
        let raw = packet[packet.len() - r.remaining()..].to_vec();
        let decoded = packets::decode_with(id, &mut r, layout);
        let mut replies: Vec<Vec<u8>> = Vec::new();
        {
            let mut st = lock_now(&state, "ClientState (pump)");
            record(&mut st, id, raw, decoded, tick, &mut replies);
            layout = st.layout;
        }
        for p in replies {
            if conn.outbound.send(&p).await.is_err() {
                lock_now(&state, "ClientState (pump)")
                    .closed
                    .get_or_insert("write failed".into());
                return;
            }
        }
        shared.activity.fetch_add(1, Relaxed);
    }
}

/// Updates the client model and queues mandatory protocol replies.
fn apply(st: &mut ClientState, pkt: &Cb, tick: u64, replies: &mut Vec<Vec<u8>>) {
    match pkt {
        Cb::Login {
            entity,
            game_mode,
            dim_type,
            dimension,
            ..
        } => {
            st.entity = *entity;
            st.game_mode = Some(*game_mode);
            st.enter_level(*dim_type, dimension, tick);
        }
        Cb::KeepAlive { id } if st.auto.keep_alive => replies.push(out::keep_alive(*id)),
        Cb::PlayerPosition {
            teleport,
            pos,
            yaw,
            pitch,
            relatives,
            ..
        } => {
            let old = st.position.unwrap_or([0.0; 3]);
            // Relative bits (world/entity/Relative.java): X 0, Y 1, Z 2, Y_ROT 3, X_ROT 4.
            let mut p = *pos;
            for i in 0..3 {
                if relatives & (1 << i) != 0 {
                    p[i] += old[i];
                }
            }
            let y = if relatives & 8 != 0 {
                st.rotation.0 + yaw
            } else {
                *yaw
            };
            let x = if relatives & 16 != 0 {
                st.rotation.1 + pitch
            } else {
                *pitch
            };
            st.position = Some(p);
            st.rotation = (y, x);
            st.teleports += 1;
            if st.auto.teleport {
                replies.push(out::accept_teleport(*teleport, p, y, x));
                st.pending_teleport = None;
            } else {
                st.pending_teleport = Some(*teleport);
            }
        }
        Cb::ChunkBatchFinished { .. } => {
            st.batches += 1;
            if st.auto.chunk_batch {
                // Any value in PlayerChunkSender's [0.01, 64] clamp is valid.
                replies.push(out::chunk_batch_received(64.0));
            }
            if st.auto.player_loaded && !st.loaded_sent {
                st.loaded_sent = true;
                replies.push(out::player_loaded());
            }
        }
        Cb::Chunk { x, z, sections } => {
            st.chunks.insert((*x, *z), sections.0.clone());
        }
        Cb::ForgetChunk { x, z } => {
            st.chunks.remove(&(*x, *z));
        }
        Cb::BlockUpdate { pos, state } => st.set_block(*pos, *state),
        Cb::SectionBlocks { updates } => {
            for (p, s) in updates {
                st.set_block(*p, *s);
            }
        }
        Cb::AddEntity {
            id,
            uuid,
            kind,
            pos,
            vel,
            data,
            ..
        } => {
            st.entities.insert(
                *id,
                EntityView {
                    kind: *kind,
                    uuid: *uuid,
                    pos: *pos,
                    vel: *vel,
                    data: *data,
                    spawned_tick: tick,
                    ..Default::default()
                },
            );
        }
        Cb::RemoveEntities { ids } => {
            for i in ids {
                st.entities.remove(i);
            }
        }
        Cb::MoveEntity {
            id,
            delta: Some(d),
            on_ground,
            ..
        } => {
            if let Some(e) = st.entities.get_mut(id) {
                // ClientboundMoveEntityPacket deltas are 1/4096 block
                // (VecDeltaCodec.encode: round(v * 4096)).
                for i in 0..3 {
                    e.pos[i] += f64::from(d[i]) / 4096.0;
                }
                e.on_ground = *on_ground;
            }
        }
        Cb::EntityPositionSync {
            id, pos, on_ground, ..
        }
        | Cb::TeleportEntity {
            id, pos, on_ground, ..
        } => {
            if let Some(e) = st.entities.get_mut(id) {
                e.pos = *pos;
                e.on_ground = *on_ground;
            }
        }
        Cb::EntityMotion { id, vel } => {
            if let Some(e) = st.entities.get_mut(id) {
                e.vel = *vel;
            }
        }
        Cb::EntityData { id, values } if *id == st.entity => {
            for (k, v) in values {
                st.self_meta.insert(*k, v.clone());
            }
        }
        Cb::EntityData { id, values } => {
            if let Some(e) = st.entities.get_mut(id) {
                for (k, v) in values {
                    e.meta.insert(*k, v.clone());
                }
            }
        }
        Cb::ContainerContent {
            window,
            state,
            items,
            carried,
        } => {
            if *window == 0 {
                st.inventory = items.clone();
                st.inventory_state = *state;
            } else {
                st.window_items = items.clone();
                st.window_state = *state;
            }
            st.cursor = carried.clone();
        }
        Cb::ContainerSlot {
            window,
            state,
            slot,
            item,
        } => {
            if *window == -1 && *slot == -1 {
                st.cursor = item.clone();
            } else if *window == 0 {
                if let Some(s) = st.inventory.get_mut(*slot as usize) {
                    *s = item.clone();
                }
                st.inventory_state = *state;
            } else {
                if let Some(s) = st.window_items.get_mut(*slot as usize) {
                    *s = item.clone();
                }
                st.window_state = *state;
            }
        }
        Cb::CursorItem { item } => st.cursor = item.clone(),
        Cb::PlayerInventory { slot, item } => {
            // ClientboundSetPlayerInventoryPacket uses Inventory indices:
            // 0-8 hotbar -> menu 36-44, 9-35 main -> same, 40 offhand -> 45,
            // 36-39 armor feet..head -> menu 8..5 (InventoryMenu layout).
            let menu = match *slot {
                0..=8 => Some(36 + *slot as usize),
                9..=35 => Some(*slot as usize),
                36..=39 => Some(8 - (*slot as usize - 36)),
                40 => Some(45),
                _ => None,
            };
            if let Some(m) = menu
                && let Some(s) = st.inventory.get_mut(m)
            {
                *s = item.clone();
            }
        }
        Cb::HeldSlot { slot } => st.held_slot = *slot,
        Cb::OpenScreen { window, menu, .. } => {
            st.window = Some((*window, *menu));
            st.window_items.clear();
            st.window_data.clear();
        }
        Cb::ContainerClose { .. } => st.window = None,
        Cb::ContainerData { prop, value, .. } => {
            st.window_data.insert(*prop, *value);
        }
        Cb::Health {
            health,
            food,
            saturation,
        } => st.health = Some((*health, *food, *saturation)),
        Cb::GameEvent { event: 3, param } => st.game_mode = Some(*param as i8),
        Cb::Respawn {
            game_mode,
            dim_type,
            dimension,
            ..
        } => {
            st.game_mode = Some(*game_mode);
            st.enter_level(*dim_type, dimension, tick);
        }
        Cb::UpdateMobEffect {
            id,
            effect,
            amplifier,
            duration,
            flags,
        } if *id == st.entity => {
            st.effects.insert(*effect, (*amplifier, *duration, *flags));
        }
        Cb::RemoveMobEffect { id, effect } if *id == st.entity => {
            st.effects.remove(effect);
        }
        Cb::Disconnect { reason } => {
            st.closed = Some(format!("disconnect: {}", reason.plain()));
        }
        _ => {}
    }
}

/// Convenience filters over an event slice.
pub trait Events {
    fn of<'a>(&'a self, f: impl Fn(&Cb) -> bool + 'a) -> Vec<&'a Event>;
}
impl Events for [Event] {
    fn of<'a>(&'a self, f: impl Fn(&Cb) -> bool + 'a) -> Vec<&'a Event> {
        self.iter().filter(|e| f(&e.pkt)).collect()
    }
}
impl Events for Vec<Event> {
    fn of<'a>(&'a self, f: impl Fn(&Cb) -> bool + 'a) -> Vec<&'a Event> {
        self.as_slice().of(f)
    }
}

/// True once `events` hold `ClientboundEntityEventPacket(entity, 28)`
/// (`EntityEvent.PERMISSION_LEVEL_OWNERS`) followed later by a Commands
/// packet: the order `PlayerList.sendPlayerPermissionLevel` produces.
pub fn operator_gate_reached(events: &[Event], entity: i32) -> bool {
    events
        .iter()
        .position(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 28 } if id == entity))
        .is_some_and(|i| {
            events[i + 1..]
                .iter()
                .any(|e| e.id == vanilla::play_cb::COMMANDS)
        })
}

/// True if `e` is a SystemChat whose plain text (`codec::Text::plain`)
/// starts with `prefix`.
pub fn system_chat_starts_with(e: &Event, prefix: &str) -> bool {
    matches!(&e.pkt, Cb::SystemChat { text, .. } if text.plain().starts_with(prefix))
}

/// Difficulty id of the last `ClientboundChangeDifficultyPacket` in
/// `events` (its first byte is the `Difficulty` id varint, 0..=3).
pub fn last_difficulty(events: &[Event]) -> Option<u8> {
    events
        .iter()
        .rev()
        .find(|e| e.id == vanilla::play_cb::CHANGE_DIFFICULTY)
        .and_then(|e| e.raw.first().copied())
}

pub fn fmt_events(events: &[Event]) -> String {
    events
        .iter()
        .map(|e| format!("t{} {:?}", e.tick, e.pkt))
        .collect::<Vec<_>>()
        .join("\n")
}
