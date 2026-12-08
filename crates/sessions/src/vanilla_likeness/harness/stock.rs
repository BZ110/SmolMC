//! Stock-server backend for differential runs (Awaiting validation).
//!
//! Runs the unmodified vanilla 26.3 dedicated server through
//! `scripts/vanilla_likeness/reference_server.py` (Java 25 from
//! `.tools/jdk25`, game files from `.tools/mc-26.3`, world in
//! `target/vl-reference/`) and connects the same harness [`Client`] to it.
//! Expected values still come from `unz/`; this backend lets a scenario's
//! expectation be checked against stock behavior, independently of SmolMC.
//!
//! Differences from the SmolMC backend, all deliberate:
//! - Real login path. Handshake (`ClientIntentionPacket`, intent 2), plain
//!   `ServerboundHelloPacket`, then `ServerLoginPacketListenerImpl` in offline
//!   mode: compression (`network-compression-threshold`, default 256) and
//!   `ClientboundLoginFinishedPacket`, no encryption.
//! - Time. The server runs in real time. [`Stock::freeze`] issues
//!   `tick freeze` and [`Stock::step`] issues `tick step 1` per tick
//!   (`TickCommand`, `TickRateManager.stepGameIfPaused`). Events are stamped
//!   with the game time (`time query gametime`) of the step during which
//!   they arrived, instead of the virtual clock.
//! - Fixtures are console commands (`setblock`, `give`, `tp`, `op`). The
//!   console is OWNER level, so every command is available.
//!
//! Port and world isolation (concurrent agents share
//! `VL_REFERENCE_ROOT/target/vl-reference`):
//! - [`PortLease`]: the port is reserved with an exclusive OS file lock on
//!   `target/vl-reference/.port-locks/<port>.lock`, held for the server's
//!   lifetime and released by the OS even if the test process dies.
//! - A port whose work directory `target/vl-reference/<profile>-<port>`
//!   already exists is skipped, so every server starts on a fresh world
//!   (`reference_server.py` reuses that directory, and a reused world
//!   restored stale player data such as a damaged defender's health).
//! - If the server still cannot bind (`DedicatedServer.initServer`:
//!   "**** FAILED TO BIND TO PORT!", the process exits), it is restarted on
//!   another port.
//! - [`Stock::join`] verifies the connected server is this one: its console
//!   must log the join with the client's own local socket address
//!   (`PlayerList.placeNewPlayer`: "{name}[{address}] logged in with entity
//!   id ..."; `Connection.getLoggableAddress`, `log-ips` defaults to true).
//!
//! Optional per-start configuration ([`StockOptions`], [`Stock::start_with`];
//! [`Stock::start`] is `start_with(profile, StockOptions::default())` and
//! runs exactly as before):
//! - Operator levels: `ops.json` entries with a `level` written before start
//!   ([`StockOptions::op`]) and/or `op-permission-level`
//!   ([`StockOptions::op_permission_level`]), which console `op`
//!   ([`Stock::op`]) then grants.
//! - Any other `server.properties` key ([`StockOptions::property`], e.g.
//!   [`StockOptions::view_distance`]).
//! - The JSON-RPC management server ([`StockOptions::management_server`],
//!   [`Stock::rpc`]), the only vanilla path to `PlayerList.setViewDistance` /
//!   `setSimulationDistance` on a running server
//!   ([`Stock::set_view_distance`], [`Stock::set_simulation_distance`]).
//!
//! Same-world restart ([`Stock::restart`], [`Stock::restart_with`]): `stop`
//! (which saves the world), then a new server process on the SAME work
//! directory. This is the one explicit exception to "fresh world per
//! server": the directory belongs to this `Stock`, whose original
//! [`PortLease`] stays held until the `Stock` is dropped, so no other
//! harness process can lease that port or start on that directory in the
//! meantime. If the port cannot be bound again, a second lease is taken with
//! [`PortLease::try_reserve_reusing`] for the same directory.

use super::*;
use std::io::{BufRead, BufReader, Write as _};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};

/// `unz/version.json` `protocol_version`.
pub const PROTOCOL_VERSION: i32 = 777;
const START_LIMIT: Duration = Duration::from_secs(300);
/// Server starts tried before giving up on bind failures.
const START_ATTEMPTS: usize = 4;
const CONSOLE_LIMIT: Duration = Duration::from_secs(20);
/// Real time without client packets that ends a step (stock packets for a
/// tick are flushed at the end of that tick; loopback delivery is far below
/// this).
const STEP_QUIET: Duration = Duration::from_millis(150);

/// Repository root, or `VL_REFERENCE_ROOT` (a stand-in tree for dry runs;
/// `reference_server.py` honours the same variable).
fn repo_root() -> PathBuf {
    std::env::var_os("VL_REFERENCE_ROOT").map_or_else(
        || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        PathBuf::from,
    )
}

/// Why the stock backend cannot run here, if it cannot. Tests that need it
/// are `#[ignore]`d, so this only explains a failed `--ignored` run.
pub fn unavailable() -> Option<String> {
    let root = repo_root();
    let json = root.join(".tools/mc-26.3/versions/26.3/26.3.json");
    if !json.exists() {
        return Some(format!(
            "{} is missing: run scripts/vanilla_likeness/reference_import.sh on a machine with the 26.3 launcher files",
            json.display()
        ));
    }
    let has_jdk = std::env::var_os("VL_JAVA").is_some_and(|p| PathBuf::from(p).exists())
        || (cfg!(target_os = "macos")
            && (PathBuf::from("/opt/homebrew/opt/openjdk@25/bin/java").exists()
                || PathBuf::from("/usr/local/opt/openjdk@25/bin/java").exists()
                || Command::new("/usr/libexec/java_home")
                    .args(["-v", "25"])
                    .status()
                    .is_ok_and(|s| s.success())))
        || std::fs::read_dir(root.join(".tools/jdk25"))
            .ok()
            .and_then(|d| {
                d.filter_map(Result::ok)
                    .find(|e| e.file_name().to_string_lossy().ends_with(".tar.gz"))
            })
            .is_some();
    if !has_jdk {
        return Some(
            "no JDK 25 found (set VL_JAVA, install JDK 25 on macOS, or add .tools/jdk25 tarball)"
                .into(),
        );
    }
    None
}

/// Parses the console line for `commands.time.query.gametime`
/// ("The game time is %s tick(s)").
pub fn parse_game_time(line: &str) -> Option<u64> {
    let rest = line.split("The game time is ").nth(1)?;
    rest.split(' ').next()?.parse().ok()
}

/// Scratch root shared with `reference_server.py` (`<root>/target/vl-reference`).
fn work_root() -> PathBuf {
    repo_root().join("target").join("vl-reference")
}

/// A cross-process reservation of a loopback port for one stock server:
/// an exclusive lock (`File::try_lock`) on
/// `target/vl-reference/.port-locks/<port>.lock`. Every harness process
/// that starts a stock server takes this lock first, so two servers never
/// get the same port and work directory; the OS releases it when the file
/// is closed or the process ends, so a crashed run leaves no stale
/// reservation. The lock files themselves are kept (removing a lock file
/// another process may be opening would break the exclusion).
pub struct PortLease {
    pub port: u16,
    _lock: std::fs::File,
}

impl PortLease {
    /// Reserves a port that is free on 127.0.0.1, not leased by another
    /// harness process, and whose `<profile>-<port>` work directory does
    /// not exist yet (fresh world).
    pub fn acquire(profile: &str) -> Self {
        let root = work_root();
        for _ in 0..512 {
            let port = std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            if let Some(lease) = Self::try_reserve(&root, profile, port) {
                return lease;
            }
        }
        panic!(
            "ENV: no free stock-server port with a fresh work directory under {}",
            root.display()
        );
    }

    /// Reserves `port` under `root` if no other lease holds it, the
    /// `<profile>-<port>` work directory does not exist and the port can
    /// be bound on 127.0.0.1 (checked under the lock, since a probe port
    /// may be taken by anyone once the probe listener is closed).
    pub fn try_reserve(root: &std::path::Path, profile: &str, port: u16) -> Option<Self> {
        let file = Self::lock(root, port)?;
        if root.join(format!("{profile}-{port}")).exists() {
            return None;
        }
        std::net::TcpListener::bind(("127.0.0.1", port)).ok()?;
        Some(Self { port, _lock: file })
    }

    /// Reserves `port` (free, not leased by another holder) for an explicit
    /// restart on `work`, an existing work directory owned by the caller's
    /// own [`Stock`]. Unlike [`PortLease::try_reserve`] this does not require
    /// a fresh `<profile>-<port>` directory; that is the only difference.
    /// Panics if `work` does not exist (nothing to reuse).
    pub fn try_reserve_reusing(
        root: &std::path::Path,
        port: u16,
        work: &std::path::Path,
    ) -> Option<Self> {
        assert!(
            work.is_dir(),
            "ENV: restart work directory {} does not exist",
            work.display()
        );
        let file = Self::lock(root, port)?;
        std::net::TcpListener::bind(("127.0.0.1", port)).ok()?;
        Some(Self { port, _lock: file })
    }

    /// [`PortLease::try_reserve_reusing`] on any free port.
    pub fn acquire_reusing(work: &std::path::Path) -> Self {
        let root = work_root();
        for _ in 0..512 {
            let port = std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            if let Some(lease) = Self::try_reserve_reusing(&root, port, work) {
                return lease;
            }
        }
        panic!(
            "ENV: no free stock-server port to restart {} on",
            work.display()
        );
    }

    /// The exclusive lock on `<root>/.port-locks/<port>.lock`, if no other
    /// holder has it.
    fn lock(root: &std::path::Path, port: u16) -> Option<std::fs::File> {
        let locks = root.join(".port-locks");
        std::fs::create_dir_all(&locks)
            .unwrap_or_else(|e| panic!("ENV: create {}: {e}", locks.display()));
        let path = locks.join(format!("{port}.lock"));
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .unwrap_or_else(|e| panic!("ENV: open {}: {e}", path.display()));
        match file.try_lock() {
            Ok(()) => Some(file),
            Err(std::fs::TryLockError::WouldBlock) => None,
            Err(std::fs::TryLockError::Error(e)) => panic!("ENV: lock {}: {e}", path.display()),
        }
    }
}

/// Optional configuration of one stock server start. `Default` is the plain
/// profile, exactly what [`Stock::start`] runs. Builder style:
/// `StockOptions::default().op("Mod", 1).view_distance(6)`.
#[derive(Clone, Debug, Default)]
pub struct StockOptions {
    /// Extra `server.properties` entries, applied after the profile's own
    /// overrides (a key given twice: the last one wins). Keys are vanilla's
    /// (`server/dedicated/DedicatedServerProperties.java`).
    pub properties: Vec<(String, String)>,
    /// `ops.json` entries `(name, level)` written before start.
    /// `ServerOpListEntry(JsonObject)` reads `level` with
    /// `PermissionLevel.byId` (0 ALL .. 4 OWNERS); on join
    /// `PlayerList.sendPlayerPermissionLevel` sends EntityEvent `24 + level`.
    pub ops: Vec<(String, u8)>,
    /// Enables the JSON-RPC management server (needed by [`Stock::rpc`]).
    pub management: bool,
    /// Opt-in: largest decompressed clientbound packet the harness clients
    /// of this server accept ([`StockOptions::client_inbound_limit`]).
    /// `None` (default): the network crate's client receiver, unchanged.
    pub client_inbound_limit: Option<usize>,
}

impl StockOptions {
    /// Adds a `server.properties` entry.
    pub fn property(mut self, key: &str, value: &str) -> Self {
        assert!(
            !key.is_empty() && !key.contains(['=', '\n', '\r']) && !value.contains(['\n', '\r']),
            "server.properties entry must be a one-line key=value: {key:?}={value:?}"
        );
        self.properties.push((key.into(), value.into()));
        self
    }

    /// Writes `{"uuid": <offline uuid>, "name": name, "level": level,
    /// "bypassesPlayerLimit": false}` to `ops.json` before start, so `name`
    /// joins as an operator at `level` (0..=4). The uuid is the offline-mode
    /// one (`UUIDUtil.createOfflinePlayerUUID`), which the stock server gives
    /// the harness client (`online-mode=false`).
    pub fn op(mut self, name: &str, level: u8) -> Self {
        assert!(level <= 4, "permission level {level} is not 0..=4");
        assert!(
            !name.is_empty() && !name.contains([':', ' ', '\n', '\r']),
            "operator name {name:?}"
        );
        self.ops.push((name.into(), level));
        self
    }

    /// `op-permission-level` (default 4, `DedicatedServerProperties.java:146`):
    /// the level a console `op <name>` ([`Stock::op`]) grants
    /// (`PlayerList.op` with `MinecraftServer.operatorUserPermissions()`).
    pub fn op_permission_level(self, level: u8) -> Self {
        assert!(
            (1..=4).contains(&level),
            "op-permission-level {level} is not 1..=4"
        );
        self.property("op-permission-level", &level.to_string())
    }

    /// `view-distance` (default 10), advertised in the Play Login packet.
    pub fn view_distance(self, chunks: u8) -> Self {
        self.property("view-distance", &chunks.to_string())
    }

    /// `simulation-distance` (default 10), advertised in the Play Login packet.
    pub fn simulation_distance(self, chunks: u8) -> Self {
        self.property("simulation-distance", &chunks.to_string())
    }

    /// Enables the JSON-RPC management server (plain WebSocket on an
    /// ephemeral 127.0.0.1 port, fresh secret; see `reference_server.py`).
    pub fn management_server(mut self) -> Self {
        self.management = true;
        self
    }

    /// Opt-in for scenarios whose server legitimately sends one packet
    /// above the network crate's 256 KiB client frame limit
    /// (`smolmc_network::transport::OUTPUT_LIMIT`, which the default
    /// receiver rejects with "compressed packet exceeds budget"), e.g. the
    /// ~1745-entry (~395 KB) `ClientboundRecipeBookAddPacket` of `/recipe
    /// give @s *` or of the rewards of `advancement grant @s everything`,
    /// or more than the receiver's 8 MiB/s per-connection work budget
    /// ("connection inbound work budget exceeded": a rejoin inside the
    /// Nether sends the whole Nether view at once). Clients joined to this
    /// server ([`Stock::join_with`])
    /// then read Play, login and configuration packets with
    /// [`WideInbound`]: vanilla framing (`Varint21FrameDecoder`, at most
    /// 3-byte lengths) and `CompressionDecoder` checks, decompressed size
    /// at most `bytes` (`1..=8388608`, vanilla's
    /// `CompressionDecoder.MAXIMUM_UNCOMPRESSED_LENGTH`), and no work
    /// budget (the peer is the trusted local reference server). No effect
    /// on the server, on `script_args` or on SmolMC.
    pub fn client_inbound_limit(mut self, bytes: usize) -> Self {
        assert!(
            (1..=WideInbound::VANILLA_MAX_UNCOMPRESSED).contains(&bytes),
            "client_inbound_limit {bytes} is not 1..=8388608"
        );
        self.client_inbound_limit = Some(bytes);
        self
    }

    /// `reference_server.py` arguments. `--op` entries only when `with_ops`
    /// (a plain restart keeps the world's own `ops.json`).
    pub fn script_args(&self, with_ops: bool) -> Vec<String> {
        let mut args = Vec::new();
        for (k, v) in &self.properties {
            args.push("--prop".into());
            args.push(format!("{k}={v}"));
        }
        if with_ops {
            for (name, level) in &self.ops {
                args.push("--op".into());
                args.push(format!("{name}:{level}"));
            }
        }
        if self.management {
            args.push("--management".into());
        }
        args
    }
}

pub struct Stock {
    child: Child,
    stdin: Mutex<Option<ChildStdin>>,
    /// Console log of every process this `Stock` ran (a restart appends), so
    /// [`Stock::mark`] values stay valid across [`Stock::restart`].
    lines: Arc<Mutex<Vec<String>>>,
    pub address: std::net::SocketAddr,
    shared: Arc<Shared>,
    profile: String,
    options: StockOptions,
    /// `target/vl-reference/<profile>-<first port>`, reused by restarts.
    work: PathBuf,
    rpc_seq: AtomicU64,
    /// The first lease owns `work`; a restart that had to change port adds
    /// its own. All are dropped after [`Drop::drop`] has stopped the server.
    _leases: Vec<PortLease>,
}

impl Stock {
    /// Starts an isolated stock server with `profile` (`smolmc-flat` or
    /// `vanilla-flat`, see `reference_server.py`) on a leased port and a
    /// fresh world. Panics with the reason from [`unavailable`] if the
    /// reference files are missing.
    pub async fn start(profile: &str) -> Self {
        Self::start_with(profile, StockOptions::default()).await
    }

    /// [`Stock::start`] with extra [`StockOptions`] (operator levels, server
    /// properties, management server).
    pub async fn start_with(profile: &str, options: StockOptions) -> Self {
        if let Some(why) = unavailable() {
            panic!("ENV: stock reference server unavailable: {why}");
        }
        let lines = Arc::new(Mutex::new(Vec::new()));
        let mut failures = Vec::new();
        for _ in 0..START_ATTEMPTS {
            let lease = PortLease::acquire(profile);
            let port = lease.port;
            match launch(profile, port, None, &options.script_args(true), &lines).await {
                Ok((child, stdin)) => {
                    return Self {
                        child,
                        stdin: Mutex::new(Some(stdin)),
                        lines,
                        address: ([127, 0, 0, 1], port).into(),
                        shared: Arc::new(Shared {
                            activity: AtomicU64::new(0),
                            t0: Mutex::new(Some(Instant::now())),
                            player_entities: Mutex::new(Vec::new()),
                            fixed_tick: AtomicU64::new(0),
                        }),
                        profile: profile.into(),
                        options,
                        work: work_root().join(format!("{profile}-{port}")),
                        rpc_seq: AtomicU64::new(0),
                        _leases: vec![lease],
                    };
                }
                Err(why) => failures.push(format!("port {port}: {why}")),
            }
        }
        panic!(
            "ENV: reference server did not start in {START_ATTEMPTS} attempts:\n{}",
            failures.join("\n")
        );
    }

    /// The server's work directory (`server.properties`, `ops.json`, the
    /// world in `world/`). The same before and after [`Stock::restart`].
    pub fn work_dir(&self) -> &std::path::Path {
        &self.work
    }

    /// Stops the server (`stop`: `MinecraftServer.stopServer` saves players,
    /// levels and level data) and starts it again on the same work
    /// directory, with the same profile and options. The new process skips
    /// `reference_server.py`'s first-start set-up (`setworldspawn`,
    /// `gamerule respawn_radius`), which the world already holds, and keeps
    /// the world's own `ops.json` (so runtime `op`/`deop` persist).
    ///
    /// Every client connected before is disconnected (drop them; their
    /// `assert_healthy` would report the closed connection). The tick state
    /// is not carried over: call [`Stock::freeze`] again. Console marks stay
    /// valid (the log is appended to). [`Stock::address`] may change if the
    /// old port cannot be bound again.
    pub async fn restart(&mut self) {
        let options = self.options.clone();
        self.relaunch(options, false).await;
    }

    /// [`Stock::restart`] with new options, e.g. changed `server.properties`
    /// (`view-distance` etc.). Ops in `options.ops` are written to
    /// `ops.json` (replacing it) only if non-empty.
    pub async fn restart_with(&mut self, options: StockOptions) {
        let write_ops = !options.ops.is_empty();
        self.relaunch(options, write_ops).await;
    }

    async fn relaunch(&mut self, options: StockOptions, write_ops: bool) {
        let mark = self.mark();
        let stdin = self.stdin.lock().unwrap().take();
        if !stop_child(&mut self.child, stdin, Duration::from_secs(90)) {
            let lines = self.lines.lock().unwrap();
            panic!(
                "ENV: stock server did not stop (and save) within 90 s before a restart; last lines:\n{}",
                lines[mark.min(lines.len())..].join("\n")
            );
        }
        let args = options.script_args(write_ops);
        let mut failures = Vec::new();
        let mut port = self.address.port();
        for attempt in 0..START_ATTEMPTS {
            if attempt > 0 {
                let lease = PortLease::acquire_reusing(&self.work);
                port = lease.port;
                self._leases.push(lease);
            }
            match launch(&self.profile, port, Some(&self.work), &args, &self.lines).await {
                Ok((child, stdin)) => {
                    self.child = child;
                    *self.stdin.lock().unwrap() = Some(stdin);
                    self.address = ([127, 0, 0, 1], port).into();
                    self.options = options;
                    return;
                }
                Err(why) => failures.push(format!("port {port}: {why}")),
            }
        }
        panic!(
            "ENV: reference server did not restart on {} in {START_ATTEMPTS} attempts:\n{}",
            self.work.display(),
            failures.join("\n")
        );
    }

    /// Sends one JSON-RPC 2.0 request to the management server (needs
    /// [`StockOptions::management_server`]) and returns its `result`, or the
    /// `error` object. `method` without namespace is `minecraft:`
    /// (`Connection.dispatchIncomingRequest`: `Identifier.tryParse`); `params`
    /// is a one-element array or a by-name object
    /// (`IncomingRpcMethod.Method.apply`). Methods are listed in
    /// `server/jsonrpc/IncomingRpcMethods.java`; most run on the server
    /// thread (`runOnMainThread`), which keeps processing tasks while
    /// `tick freeze` is on.
    pub async fn rpc(
        &self,
        method: &str,
        params: serde_json::Value,
    ) -> Result<serde_json::Value, serde_json::Value> {
        assert!(
            self.options.management,
            "Stock::rpc needs StockOptions::management_server()"
        );
        assert!(!method.contains([' ', '\n']), "rpc method {method:?}");
        let tag = self.rpc_seq.fetch_add(1, Relaxed) + 1;
        let prefix = format!("[rpc] {tag} ");
        let m = self.mark();
        self.command(&format!("!rpc {tag} {method} {params}"));
        let line = self
            .wait_line(m, |l| l.starts_with(&prefix), CONSOLE_LIMIT, method)
            .await;
        let response: serde_json::Value = serde_json::from_str(&line[prefix.len()..])
            .unwrap_or_else(|e| panic!("ENV: unparsable rpc reply `{line}`: {e}"));
        match response.get("result") {
            Some(result) => Ok(result.clone()),
            None => Err(response.get("error").cloned().unwrap_or(response)),
        }
    }

    /// `serversettings/view_distance/set` (`DedicatedServer.setViewDistance`
    /// → `PlayerList.setViewDistance`: `ClientboundSetChunkCacheRadiusPacket`
    /// to every player, then `ChunkMap.setServerViewDistance`, clamped to
    /// 2..=32, re-tracks chunks). Waits for the reply (the method returns
    /// the new distance) and for client traffic to go quiet.
    pub async fn set_view_distance(&self, chunks: i32) {
        let reply = self
            .rpc(
                "serversettings/view_distance/set",
                serde_json::json!([chunks]),
            )
            .await
            .unwrap_or_else(|e| panic!("ENV: serversettings/view_distance/set failed: {e}"));
        assert_eq!(
            reply,
            serde_json::json!(chunks),
            "serversettings/view_distance/set reply"
        );
        self.quiet().await;
    }

    /// `serversettings/simulation_distance/set`
    /// (`PlayerList.setSimulationDistance`:
    /// `ClientboundSetSimulationDistancePacket` to every player). Waits as
    /// [`Stock::set_view_distance`] does.
    pub async fn set_simulation_distance(&self, chunks: i32) {
        let reply = self
            .rpc(
                "serversettings/simulation_distance/set",
                serde_json::json!([chunks]),
            )
            .await
            .unwrap_or_else(|e| panic!("ENV: serversettings/simulation_distance/set failed: {e}"));
        assert_eq!(
            reply,
            serde_json::json!(chunks),
            "serversettings/simulation_distance/set reply"
        );
        self.quiet().await;
    }
    /// Index into the console log; use with [`Stock::wait_line`].
    pub fn mark(&self) -> usize {
        self.lines.lock().unwrap().len()
    }

    /// Sends one console command (no leading slash).
    pub fn command(&self, cmd: &str) {
        let mut guard = self.stdin.lock().unwrap();
        let stdin = guard.as_mut().expect("reference console already closed");
        writeln!(stdin, "{cmd}")
            .and_then(|()| stdin.flush())
            .expect("write to reference console");
    }

    /// Waits for a console line after `from` matching `pred`.
    pub async fn wait_line(
        &self,
        from: usize,
        pred: impl Fn(&str) -> bool,
        limit: Duration,
        what: &str,
    ) -> String {
        let end = std::time::Instant::now() + limit;
        loop {
            {
                let lines = self.lines.lock().unwrap();
                if let Some(l) = lines[from.min(lines.len())..].iter().find(|l| pred(l)) {
                    return l.clone();
                }
            }
            if std::time::Instant::now() > end {
                let lines = self.lines.lock().unwrap();
                let tail = &lines[lines.len().saturating_sub(15)..];
                panic!(
                    "ENV: reference server: no console line for {what} within {limit:?}; last lines:\n{}",
                    tail.join("\n")
                );
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// Runs `cmd` and returns the first console line after it containing
    /// `expect` (the English text of the command's success translation).
    pub async fn run(&self, cmd: &str, expect: &str) -> String {
        let m = self.mark();
        self.command(cmd);
        self.wait_line(m, |l| l.contains(expect), CONSOLE_LIMIT, cmd)
            .await
    }

    pub async fn game_time(&self) -> u64 {
        let line = self.run("time query gametime", "The game time is ").await;
        parse_game_time(&line).unwrap_or_else(|| panic!("unparsable game time line: {line}"))
    }

    /// `tick freeze` (`commands.tick.status.frozen`); events are stamped
    /// with the frozen game time from here on.
    pub async fn freeze(&self) -> u64 {
        self.run("tick freeze", "The game is frozen").await;
        let t = self.game_time().await;
        self.shared.fixed_tick.store(t, Relaxed);
        t
    }

    /// Steps `n` ticks one at a time. Packets that arrive during step k are
    /// stamped with game time k.
    pub async fn step(&self, n: u64) {
        for _ in 0..n {
            let target = self.shared.fixed_tick.load(Relaxed) + 1;
            self.shared.fixed_tick.store(target, Relaxed);
            self.run("tick step 1", "Stepping 1 tick(s)").await;
            let end = std::time::Instant::now() + CONSOLE_LIMIT;
            while self.game_time().await < target {
                assert!(
                    std::time::Instant::now() < end,
                    "ENV: tick step 1 did not reach game time {target}"
                );
            }
            self.quiet().await;
        }
    }

    /// Steps `n` ticks in a single `tick step N` command; packets received
    /// during the batch are stamped with `t + n`. Use [`Stock::step`] when
    /// exact per-tick timestamps are required.
    pub async fn step_bulk(&self, n: u64) {
        if n == 0 {
            return;
        }
        let target = self.shared.fixed_tick.load(Relaxed) + n;
        self.shared.fixed_tick.store(target, Relaxed);
        self.run(&format!("tick step {n}"), &format!("Stepping {n} tick(s)"))
            .await;
        // `tick step N` runs at 20 TPS (50 ms/tick), so scale the deadline with `n`.
        let limit = CONSOLE_LIMIT + Duration::from_millis(n * 75);
        let end = std::time::Instant::now() + limit;
        while self.game_time().await < target {
            assert!(
                std::time::Instant::now() < end,
                "ENV: tick step {n} did not reach game time {target} within {limit:?}"
            );
        }
        self.quiet().await;
    }

    /// Waits until no client has received a packet for [`STEP_QUIET`], bounded
    /// at 600 ms so periodic traffic while frozen (e.g. sleeping players) cannot
    /// stall a step across 100+ wall-clock player ticks.
    pub async fn quiet(&self) {
        let mut last = self.shared.activity.load(Relaxed);
        let deadline = std::time::Instant::now() + Duration::from_millis(600);
        loop {
            tokio::time::sleep(STEP_QUIET).await;
            let now = self.shared.activity.load(Relaxed);
            if now == last || std::time::Instant::now() >= deadline {
                return;
            }
            last = now;
        }
    }

    /// Joins through the real handshake and offline login, then checks that
    /// this server's console logged the join from this client's socket
    /// (`PlayerList.placeNewPlayer`), so a test can never run against
    /// another process's server that answered on the same port.
    pub async fn join(&self, name: &str) -> Client {
        self.join_with(name, AutoReply::default()).await
    }

    /// [`Stock::join`] with explicit automatic replies. With
    /// `AutoReply { player_loaded: false, .. }` the client never sends
    /// `ServerboundPlayerLoadedPacket`, so the server's
    /// `ServerGamePacketListenerImpl.hasClientLoaded()` stays false until the
    /// test sends `out::player_loaded()` itself, or until the 60-tick
    /// `CLIENT_LOADED_TIMEOUT_TIME` expires. That timer counts PLAYER ticks
    /// (`ServerPlayer.tick` → `tickClientLoadTimeout`), and players keep
    /// ticking in real time under `tick freeze`, so on stock the unloaded
    /// window is about 3 s of wall-clock time after the join.
    pub async fn join_with(&self, name: &str, auto: AutoReply) -> Client {
        let mark = self.mark();
        let (client, local) = Client::connect_stock(
            self.address,
            name,
            auto,
            Arc::clone(&self.shared),
            self.options.client_inbound_limit,
        )
        .await;
        let needle = join_log_needle(name, local);
        let end = std::time::Instant::now() + CONSOLE_LIMIT;
        loop {
            if self.lines.lock().unwrap()[mark..]
                .iter()
                .any(|l| l.contains(&needle))
            {
                break;
            }
            assert!(
                std::time::Instant::now() < end,
                "ENV: connected to a foreign server on {}: this reference server's console never logged `{needle}` within {CONSOLE_LIMIT:?}",
                self.address
            );
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        self.quiet().await;
        client
    }

    /// `op <name>` (`commands.op.success`).
    pub async fn op(&self, name: &str) {
        self.run(
            &format!("op {name}"),
            &format!("Made {name} a server operator"),
        )
        .await;
    }

    /// Console `setblock x y z <spec>`. Accepts either `Changed the block at`
    /// or `Could not set the block` (already matching state) so fixtures are
    /// idempotent while still failing on unknown blocks/syntax errors.
    pub async fn setblock(&self, pos: [i32; 3], spec: &str) {
        let m = self.mark();
        let cmd = format!("setblock {} {} {} {spec}", pos[0], pos[1], pos[2]);
        self.command(&cmd);
        self.wait_line(
            m,
            |l| l.contains("Changed the block at") || l.contains("Could not set the block"),
            CONSOLE_LIMIT,
            &cmd,
        )
        .await;
    }

    /// Console `fill x1 y1 z1 x2 y2 z2 <spec>`.
    pub async fn fill(&self, a: [i32; 3], b: [i32; 3], spec: &str) {
        let m = self.mark();
        let cmd = format!(
            "fill {} {} {} {} {} {} {spec}",
            a[0], a[1], a[2], b[0], b[1], b[2]
        );
        self.command(&cmd);
        self.wait_line(
            m,
            |l| l.contains("Successfully filled") || l.contains("No blocks were filled"),
            CONSOLE_LIMIT,
            &cmd,
        )
        .await;
    }

    /// Console `give <player> <item> <count>`.
    pub async fn give(&self, player: &str, item: &str, count: i32) {
        self.run(
            &format!("give {player} {item} {count}"),
            &format!("Gave {count} "),
        )
        .await;
    }

    /// Console `clear <player>`.
    pub async fn clear(&self, player: &str) {
        let m = self.mark();
        let cmd = format!("clear {player}");
        self.command(&cmd);
        self.wait_line(
            m,
            |l| l.contains("Removed ") || l.contains("No items were found"),
            CONSOLE_LIMIT,
            &cmd,
        )
        .await;
    }

    /// Console `tp <target> x y z [yaw pitch]`.
    pub async fn tp(&self, target: &str, pos: [f64; 3], rot: Option<(f32, f32)>) {
        let cmd = match rot {
            Some((yaw, pitch)) => format!(
                "tp {target} {} {} {} {} {}",
                pos[0], pos[1], pos[2], yaw, pitch
            ),
            None => format!("tp {target} {} {} {}", pos[0], pos[1], pos[2]),
        };
        self.run(&cmd, &format!("Teleported {target} to ")).await;
    }

    /// Console `gamemode <mode> <player>`.
    pub async fn gamemode(&self, mode: &str, player: &str) {
        self.run(
            &format!("gamemode {mode} {player}"),
            &format!("Set {player}'s game mode to "),
        )
        .await;
    }

    /// Console `summon <entity> x y z [nbt]`.
    pub async fn summon(&self, entity: &str, pos: [f64; 3], nbt: Option<&str>) {
        let cmd = match nbt {
            Some(n) => format!("summon {entity} {} {} {} {n}", pos[0], pos[1], pos[2]),
            None => format!("summon {entity} {} {} {}", pos[0], pos[1], pos[2]),
        };
        self.run(&cmd, "Summoned new ").await;
    }

    /// Console `difficulty <level>`.
    pub async fn difficulty(&self, level: &str) {
        self.run(
            &format!("difficulty {level}"),
            "The difficulty has been set to ",
        )
        .await;
    }

    /// Console `time set <ticks>`. Vanilla 26.3 prints `Set minecraft:overworld to <n> tick(s)`.
    pub async fn time_set(&self, ticks: u64) {
        let m = self.mark();
        let cmd = format!("time set {ticks}");
        self.command(&cmd);
        self.wait_line(
            m,
            |l| l.contains(&format!("to {ticks} tick(s)")) || l.contains("Set the time to "),
            CONSOLE_LIMIT,
            &cmd,
        )
        .await;
    }
}

/// The part of `PlayerList.placeNewPlayer`'s "{}[{}] logged in with entity
/// id {} at ({}, {}, {})" line that identifies one connection: the player
/// name and `Connection.getLoggableAddress(true)`, i.e. the remote
/// `InetSocketAddress.toString()` "/127.0.0.1:<client port>".
pub fn join_log_needle(name: &str, client: std::net::SocketAddr) -> String {
    format!(
        "{name}[/{}:{}] logged in with entity id ",
        client.ip(),
        client.port()
    )
}

impl Drop for Stock {
    fn drop(&mut self) {
        let stdin = self.stdin.lock().ok().and_then(|mut g| g.take());
        stop_child(&mut self.child, stdin, Duration::from_secs(60));
    }
}
/// Starts `reference_server.py serve` on `port` and waits until it is ready.
/// `restart_work`: start again on that existing work directory
/// (`--work DIR --restart`); `None`: the default fresh
/// `<profile>-<port>` directory. Console lines are appended to `lines`.
/// `Err` (the process is already stopped) when it exits or reports a bind
/// failure before it is ready.
async fn launch(
    profile: &str,
    port: u16,
    restart_work: Option<&std::path::Path>,
    extra: &[String],
    lines: &Arc<Mutex<Vec<String>>>,
) -> Result<(Child, ChildStdin), String> {
    let from = lines.lock().unwrap().len();
    let mut command = Command::new("python3");
    command
        .arg(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../scripts/vanilla_likeness/reference_server.py"),
        )
        .args(["serve", "--port", &port.to_string(), "--profile", profile]);
    if let Some(work) = restart_work {
        command.arg("--work").arg(work).arg("--restart");
    }
    let mut child = command
        .args(extra)
        .current_dir(repo_root())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn reference_server.py");
    let stdin = child.stdin.take().unwrap();
    let stdout = child.stdout.take().unwrap();
    let sink = Arc::clone(lines);
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            sink.lock().unwrap().push(line);
        }
    });
    let mut stdin = Some(stdin);
    let end = std::time::Instant::now() + START_LIMIT;
    loop {
        let (ready, bind_failed) = {
            let lines = lines.lock().unwrap();
            let new = &lines[from.min(lines.len())..];
            (
                new.iter().any(|l| l.contains("reference server ready")),
                new.iter()
                    .any(|l| l.contains("**** FAILED TO BIND TO PORT!")),
            )
        };
        if ready {
            return Ok((child, stdin.take().unwrap()));
        }
        if bind_failed {
            stop_child(&mut child, stdin.take(), Duration::from_secs(60));
            return Err("**** FAILED TO BIND TO PORT!".into());
        }
        if let Ok(Some(status)) = child.try_wait() {
            // Let the reader thread drain the last lines.
            tokio::time::sleep(Duration::from_millis(200)).await;
            let lines = lines.lock().unwrap();
            let new = &lines[from.min(lines.len())..];
            if new.iter().any(|l| l.contains("reference server ready")) {
                drop(lines);
                return Ok((child, stdin.take().unwrap()));
            }
            let tail = new[new.len().saturating_sub(15)..].join("\n");
            return Err(format!(
                "launcher exited ({status}) before ready; last lines:\n{tail}"
            ));
        }
        if std::time::Instant::now() > end {
            stop_child(&mut child, stdin.take(), Duration::from_secs(60));
            let lines = lines.lock().unwrap();
            let new = &lines[from.min(lines.len())..];
            let tail = &new[new.len().saturating_sub(15)..];
            panic!(
                "ENV: reference server: no console line for server start within {START_LIMIT:?}; last lines:\n{}",
                tail.join("\n")
            );
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// `stop`, then closes the console so the launcher script ends too, and
/// waits up to `limit` for the process to exit; kills it after that.
/// Returns whether it exited by itself.
fn stop_child(child: &mut Child, stdin: Option<ChildStdin>, limit: Duration) -> bool {
    if let Some(mut stdin) = stdin {
        let _ = writeln!(stdin, "stop").and_then(|()| stdin.flush());
    }
    let end = std::time::Instant::now() + limit;
    while std::time::Instant::now() < end {
        if let Ok(Some(_)) = child.try_wait() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// Opt-in client receiver for stock servers
/// ([`StockOptions::client_inbound_limit`]). Plain TCP (stock runs offline,
/// no encryption). Frames: VarInt length of at most 3 bytes, as
/// `network/Varint21FrameDecoder.java` reads them. With compression on
/// (`network/CompressionDecoder.java` `decode`): VarInt data length, 0 =
/// uncompressed rest; otherwise the declared size must be at least the
/// threshold and at most the limit (vanilla: `MAXIMUM_UNCOMPRESSED_LENGTH`
/// 8388608), and the zlib stream must inflate to exactly that size.
pub(crate) struct WideInbound {
    io: tokio::io::BufReader<tokio::net::tcp::OwnedReadHalf>,
    limit: usize,
    threshold: Option<usize>,
}

impl WideInbound {
    /// `CompressionDecoder.MAXIMUM_UNCOMPRESSED_LENGTH`.
    pub const VANILLA_MAX_UNCOMPRESSED: usize = 8_388_608;

    fn new(read: tokio::net::tcp::OwnedReadHalf, limit: usize) -> Self {
        Self {
            io: tokio::io::BufReader::new(read),
            limit,
            threshold: None,
        }
    }

    pub(crate) fn enable_compression(&mut self, threshold: usize) {
        self.threshold = Some(threshold);
    }

    pub(crate) async fn read_packet(&mut self) -> std::io::Result<Vec<u8>> {
        Self::decode_next(&mut self.io, self.limit, self.threshold).await
    }

    /// One packet from `io` (frame, then optional decompression).
    async fn decode_next<R: tokio::io::AsyncRead + Unpin>(
        io: &mut R,
        limit: usize,
        threshold: Option<usize>,
    ) -> std::io::Result<Vec<u8>> {
        use tokio::io::AsyncReadExt;
        let bad = |m: &str| std::io::Error::new(std::io::ErrorKind::InvalidData, m.to_string());
        let mut length = 0usize;
        for i in 0..3 {
            let b = io.read_u8().await?;
            length |= usize::from(b & 0x7f) << (7 * i);
            if b & 0x80 == 0 {
                break;
            }
            if i == 2 {
                return Err(bad("frame length exceeds 21 bits"));
            }
        }
        let mut body = vec![0; length];
        io.read_exact(&mut body).await?;
        let Some(threshold) = threshold else {
            return Ok(body);
        };
        let mut r = Rd::new(&body);
        let declared = r.varint().map_err(|_| bad("bad data length"))?;
        let used = body.len() - r.remaining();
        if declared == 0 {
            body.drain(..used);
            return Ok(body);
        }
        let declared = usize::try_from(declared).map_err(|_| bad("negative data length"))?;
        if declared < threshold {
            return Err(bad("badly compressed packet: below threshold"));
        }
        if declared > limit {
            return Err(bad("compressed packet above client_inbound_limit"));
        }
        let mut out = vec![0; declared + 1];
        let mut z = flate2::Decompress::new(true);
        let status = z
            .decompress(&body[used..], &mut out, flate2::FlushDecompress::Finish)
            .map_err(|_| bad("invalid zlib stream"))?;
        if status != flate2::Status::StreamEnd || z.total_out() as usize != declared {
            return Err(bad("zlib length mismatch"));
        }
        out.truncate(declared);
        Ok(out)
    }
}

impl Client {
    /// Connects to a stock server: real handshake and offline login, then
    /// the shared configuration phase and packet pump. Also returns the
    /// client's local socket address (for [`Stock::join`]'s identity check).
    async fn connect_stock(
        address: std::net::SocketAddr,
        name: &str,
        auto: AutoReply,
        shared: Arc<Shared>,
        wide: Option<usize>,
    ) -> (Self, std::net::SocketAddr) {
        let (stream, ack) = client_socket(address).await;
        let local = stream.local_addr().expect("harness client local address");
        let mut conn = match wide {
            None => {
                let mut conn = Connection::new(stream, ByteBudget::new(4 << 20));
                conn.inbound.receive_server_packets().unwrap();
                conn.inbound.set_work_limit(8 << 20).unwrap();
                ClientConn::from(conn)
            }
            Some(limit) => {
                let (read, write) = stream.into_split();
                ClientConn {
                    inbound: ClientInbound::Wide(WideInbound::new(read, limit)),
                    outbound: smolmc_network::transport::Outbound::new(
                        write,
                        ByteBudget::new(4 << 20),
                    ),
                }
            }
        };
        conn.outbound
            .send(&stock_handshake(address.port()))
            .await
            .unwrap();
        let mut hello = Wr::packet(vanilla::login_sb::HELLO);
        hello.string(name).raw(&[0; 16]);
        conn.outbound.send(&hello.0).await.unwrap();
        let state = Arc::new(Mutex::new(ClientState {
            name: name.into(),
            auto,
            ..Default::default()
        }));
        loop {
            let p = real_deadline(PHASE_LIMIT, "login packet", conn.inbound.read_packet())
                .await
                .expect("login packet");
            let mut r = Rd::new(&p);
            match r.varint().unwrap() {
                vanilla::login_cb::LOGIN_COMPRESSION => {
                    let threshold = r.varint().unwrap();
                    if threshold >= 0 {
                        conn.enable_compression(threshold as usize).unwrap();
                    }
                }
                vanilla::login_cb::LOGIN_FINISHED => {
                    lock_now(&state, "ClientState (pump)").uuid = r.uuid().unwrap();
                    break;
                }
                vanilla::login_cb::HELLO => panic!(
                    "ENV: stock server requested encryption; it must run with online-mode=false"
                ),
                vanilla::login_cb::LOGIN_DISCONNECT => {
                    panic!("ENV: stock server refused login: {:?}", r.string())
                }
                other => panic!("unexpected login packet {other:#04x} from stock server"),
            }
        }
        conn.outbound
            .send(&Wr::packet(vanilla::login_sb::LOGIN_ACKNOWLEDGED).0)
            .await
            .unwrap();
        configure_client(&mut conn, &state).await;
        let (tx, rx) = mpsc::unbounded_channel();
        let task = tokio::spawn(pump(conn, ack, rx, Arc::clone(&state), shared));
        (
            Self {
                state,
                tx,
                task: Some(task),
            },
            local,
        )
    }
}

/// `ClientIntentionPacket`: protocol version, host, big-endian port, intent
/// 2 (LOGIN).
pub fn stock_handshake(port: u16) -> Vec<u8> {
    let mut w = Wr::packet(vanilla::handshake_sb::INTENTION);
    w.varint(PROTOCOL_VERSION)
        .string("127.0.0.1")
        .raw(&port.to_be_bytes())
        .varint(2);
    w.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use packets::ChunkLayout;

    /// `ClientIntentionPacket` field order: varint protocol, host string,
    /// unsigned short port (big-endian), varint intent.
    #[test]
    fn stock_handshake_bytes() {
        let mut want = vec![0x00, 0x89, 0x06, 9];
        want.extend_from_slice(b"127.0.0.1");
        want.extend_from_slice(&[0x63, 0xdf, 0x02]);
        assert_eq!(stock_handshake(25567), want);
    }

    /// `PortLease::try_reserve` refuses a port leased by another holder
    /// (exclusive lock on a separate open file, as another process would
    /// hold it), a port whose work directory exists (stale world), and a
    /// port bound by someone else; the lease is released on drop.
    #[test]
    fn port_lease_excludes_leased_stale_and_bound_ports() {
        let root = std::env::temp_dir().join(format!("vl-port-lease-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let free = || {
            std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port()
        };

        let port = free();
        let lease =
            PortLease::try_reserve(&root, "smolmc-flat", port).expect("free port is reserved");
        assert_eq!(lease.port, port);
        assert!(
            PortLease::try_reserve(&root, "smolmc-flat", port).is_none(),
            "leased port reserved twice"
        );
        assert!(
            PortLease::try_reserve(&root, "vanilla-flat", port).is_none(),
            "lease is per port, not per profile"
        );
        let other = std::fs::OpenOptions::new()
            .write(true)
            .open(root.join(format!(".port-locks/{port}.lock")))
            .unwrap();
        assert!(
            matches!(other.try_lock(), Err(std::fs::TryLockError::WouldBlock)),
            "lock file not exclusively locked"
        );
        drop(other);
        drop(lease);
        assert!(
            PortLease::try_reserve(&root, "smolmc-flat", port).is_some(),
            "lease not released on drop"
        );

        let stale = free();
        std::fs::create_dir_all(root.join(format!("smolmc-flat-{stale}"))).unwrap();
        assert!(
            PortLease::try_reserve(&root, "smolmc-flat", stale).is_none(),
            "stale work directory reused"
        );

        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let bound = held.local_addr().unwrap().port();
        assert!(
            PortLease::try_reserve(&root, "smolmc-flat", bound).is_none(),
            "bound port reserved"
        );
        drop(held);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `PortLease::try_reserve_reusing` is the explicit restart exception to
    /// the fresh-world rule: it reserves a new port for an EXISTING work
    /// directory (which `try_reserve` refuses), while the lock still
    /// excludes ports leased by another holder and bound ports, and it
    /// refuses a directory that does not exist.
    #[test]
    fn port_lease_reuses_only_an_existing_own_work_dir() {
        let root = std::env::temp_dir().join(format!("vl-port-reuse-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let free = || {
            std::net::TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port()
        };
        let port = free();
        let first = PortLease::try_reserve(&root, "smolmc-flat", port).expect("fresh port");
        let work = root.join(format!("smolmc-flat-{port}"));
        std::fs::create_dir_all(work.join("world")).unwrap();
        assert!(
            PortLease::try_reserve(&root, "smolmc-flat", port).is_none(),
            "a fresh start must not reuse a leased port"
        );
        assert!(
            PortLease::try_reserve_reusing(&root, port, &work).is_none(),
            "reuse must still respect the lock on the original port"
        );
        let other = free();
        let reuse = PortLease::try_reserve_reusing(&root, other, &work)
            .expect("explicit reuse of the existing work directory on a new port");
        assert_eq!(reuse.port, other);
        assert!(
            PortLease::try_reserve_reusing(&root, other, &work).is_none(),
            "reuse lease is exclusive"
        );
        let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let bound = held.local_addr().unwrap().port();
        assert!(
            PortLease::try_reserve_reusing(&root, bound, &work).is_none(),
            "bound port reserved for reuse"
        );
        drop(held);
        let missing = root.join("never-created");
        let refused = std::panic::catch_unwind(|| {
            PortLease::try_reserve_reusing(&root, free(), &missing).is_some()
        });
        assert!(refused.is_err(), "reuse of a missing directory accepted");
        drop((first, reuse));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// `StockOptions` renders `reference_server.py` arguments in order; ops
    /// only when asked (a plain restart keeps the world's `ops.json`); the
    /// default renders nothing, so `Stock::start` runs unchanged.
    #[test]
    fn stock_options_render_reference_server_arguments() {
        assert!(StockOptions::default().script_args(true).is_empty());
        let o = StockOptions::default()
            .op("VlMod", 1)
            .op_permission_level(2)
            .view_distance(6)
            .simulation_distance(5)
            .property("motd", "a b=c")
            .op("VlOwner", 4)
            .management_server();
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            o.script_args(true),
            s(&[
                "--prop",
                "op-permission-level=2",
                "--prop",
                "view-distance=6",
                "--prop",
                "simulation-distance=5",
                "--prop",
                "motd=a b=c",
                "--op",
                "VlMod:1",
                "--op",
                "VlOwner:4",
                "--management",
            ])
        );
        assert!(!o.script_args(false).iter().any(|a| a == "--op"));
        for bad in [
            std::panic::catch_unwind(|| StockOptions::default().op("X", 5)).is_err(),
            std::panic::catch_unwind(|| StockOptions::default().op("a:b", 1)).is_err(),
            std::panic::catch_unwind(|| StockOptions::default().op_permission_level(0)).is_err(),
            std::panic::catch_unwind(|| StockOptions::default().property("a=b", "c")).is_err(),
            std::panic::catch_unwind(|| StockOptions::default().property("k", "x\ny=z")).is_err(),
        ] {
            assert!(bad, "invalid option accepted");
        }
    }

    /// `client_inbound_limit` is opt-in: the default options carry `None`
    /// (every existing caller keeps the network crate's receiver) and the
    /// option renders no `reference_server.py` argument; out-of-range
    /// limits are refused.
    #[test]
    fn client_inbound_limit_is_opt_in() {
        assert_eq!(StockOptions::default().client_inbound_limit, None);
        let o = StockOptions::default().client_inbound_limit(4 << 20);
        assert_eq!(o.client_inbound_limit, Some(4 << 20));
        assert!(o.script_args(true).is_empty());
        assert!(
            std::panic::catch_unwind(|| StockOptions::default().client_inbound_limit(0)).is_err()
        );
        assert!(
            std::panic::catch_unwind(|| StockOptions::default().client_inbound_limit(8_388_609))
                .is_err()
        );
    }

    /// One compressed frame (`CompressionEncoder` layout: VarInt frame
    /// length, VarInt data length, zlib body).
    fn compressed_frame(payload: &[u8]) -> Vec<u8> {
        use std::io::Write as _;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(payload).unwrap();
        let zipped = z.finish().unwrap();
        let mut inner = Wr(Vec::new());
        inner.varint(payload.len() as i32).raw(&zipped);
        let mut frame = Wr(Vec::new());
        frame.varint(inner.0.len() as i32).raw(&inner.0);
        frame.0
    }

    /// A 300 000-byte packet (above `OUTPUT_LIMIT` 262144): the default
    /// receiver (`receive_server_packets`) rejects it with "compressed
    /// packet exceeds budget" (what closed the client on `/recipe give
    /// @s *`); [`WideInbound`] decodes it byte-exactly, passes uncompressed
    /// frames through, and still rejects a declared size above its limit
    /// or below the threshold.
    #[tokio::test]
    async fn wide_inbound_accepts_what_the_default_receiver_rejects() {
        use tokio::io::AsyncWriteExt;
        let payload: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let frame = compressed_frame(&payload);

        let (mut tx, rx) = tokio::io::duplex(1 << 20);
        let mut net = smolmc_network::transport::Inbound::new(rx, ByteBudget::new(4 << 20));
        net.receive_server_packets().unwrap();
        net.set_work_limit(8 << 20).unwrap();
        net.enable_compression(256).unwrap();
        tx.write_all(&frame).await.unwrap();
        let e = net
            .read_packet()
            .await
            .err()
            .expect("default receiver must reject");
        assert_eq!(e.to_string(), "compressed packet exceeds budget");

        let mut src: &[u8] = &frame;
        let got = WideInbound::decode_next(&mut src, 4 << 20, Some(256))
            .await
            .unwrap();
        assert_eq!(got, payload);

        let mut plain = Wr(Vec::new());
        plain.varint(4).varint(0).raw(&[1, 2, 3]);
        let mut src: &[u8] = &plain.0;
        assert_eq!(
            WideInbound::decode_next(&mut src, 4 << 20, Some(256))
                .await
                .unwrap(),
            vec![1, 2, 3]
        );
        let mut src: &[u8] = &plain.0;
        assert_eq!(
            WideInbound::decode_next(&mut src, 4 << 20, None)
                .await
                .unwrap(),
            vec![0, 1, 2, 3]
        );

        let mut src: &[u8] = &frame;
        assert!(
            WideInbound::decode_next(&mut src, 299_999, Some(256))
                .await
                .is_err()
        );
        let small = compressed_frame(&[7; 100]);
        let mut src: &[u8] = &small;
        assert!(
            WideInbound::decode_next(&mut src, 4 << 20, Some(256))
                .await
                .is_err()
        );
    }

    /// Plays a scripted offline login + configuration against
    /// `connect_stock` with `auto`, then sends `ChunkBatchFinished` and a
    /// keep-alive, and returns every Play packet the client sent up to and
    /// including the keep-alive reply.
    async fn scripted_play_replies(auto: AutoReply) -> Vec<Vec<u8>> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let peer = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut c = Connection::new(socket, ByteBudget::new(1 << 20));
            let read = |p: smolmc_network::transport::Packet| p.to_vec();
            read(c.inbound.read_packet().await.unwrap()); // handshake
            read(c.inbound.read_packet().await.unwrap()); // hello
            let mut w = Wr::packet(vanilla::login_cb::LOGIN_FINISHED);
            w.raw(&[9; 16]).string("Pat").varint(0);
            c.outbound.send(&w.0).await.unwrap();
            read(c.inbound.read_packet().await.unwrap()); // login acknowledged
            read(c.inbound.read_packet().await.unwrap()); // client information
            c.outbound
                .send(&Wr::packet(vanilla::configuration_cb::FINISH_CONFIGURATION).0)
                .await
                .unwrap();
            read(c.inbound.read_packet().await.unwrap()); // finish configuration
            let mut w = Wr::packet(vanilla::play_cb::CHUNK_BATCH_FINISHED);
            w.varint(1);
            c.outbound.send(&w.0).await.unwrap();
            let mut w = Wr::packet(vanilla::play_cb::KEEP_ALIVE);
            w.i64(77);
            c.outbound.send(&w.0).await.unwrap();
            let mut sent = Vec::new();
            loop {
                let p = read(c.inbound.read_packet().await.unwrap());
                let done = p == out::keep_alive(77);
                sent.push(p);
                if done {
                    return sent;
                }
            }
        });
        let shared = Arc::new(Shared {
            activity: AtomicU64::new(0),
            t0: Mutex::new(Some(Instant::now())),
            player_entities: Mutex::new(Vec::new()),
            fixed_tick: AtomicU64::new(0),
        });
        let (_client, _) = Client::connect_stock(address, "Pat", auto, shared, None).await;
        real_deadline(PHASE_LIMIT, "scripted play replies", peer)
            .await
            .unwrap()
    }

    /// `connect_stock` (used by `Stock::join_with`) honours
    /// `AutoReply::player_loaded`: with `false` the first chunk batch is
    /// acknowledged (`ServerboundChunkBatchReceivedPacket`) but no
    /// `ServerboundPlayerLoadedPacket` is sent; with the default both are,
    /// in that order.
    #[tokio::test]
    async fn stock_client_withholds_player_loaded_when_asked() {
        let withheld = scripted_play_replies(AutoReply {
            player_loaded: false,
            ..AutoReply::default()
        })
        .await;
        assert_eq!(
            withheld,
            vec![out::chunk_batch_received(64.0), out::keep_alive(77)],
            "player_loaded=false"
        );
        let default = scripted_play_replies(AutoReply::default()).await;
        assert_eq!(
            default,
            vec![
                out::chunk_batch_received(64.0),
                out::player_loaded(),
                out::keep_alive(77)
            ],
            "default AutoReply"
        );
    }

    /// `PlayerList.placeNewPlayer` logs `{name}[{address}] logged in with
    /// entity id {id} at ({x}, {y}, {z})`, address from
    /// `Connection.getLoggableAddress(true)` (`InetSocketAddress.toString`).
    #[test]
    fn join_log_needle_matches_vanilla_login_line() {
        let line = "[21:26:37] [Server thread/INFO]: PvpDefender[/127.0.0.1:54847] logged in with entity id 2 at (0.5, 64.0, 0.5)";
        assert!(line.contains(&join_log_needle(
            "PvpDefender",
            ([127, 0, 0, 1], 54847).into()
        )));
        assert!(!line.contains(&join_log_needle(
            "PvpDefender",
            ([127, 0, 0, 1], 54848).into()
        )));
        assert!(!line.contains(&join_log_needle(
            "PvpAttacker",
            ([127, 0, 0, 1], 54847).into()
        )));
    }

    #[test]
    fn game_time_line_parses() {
        let line = "[12:00:00] [Server thread/INFO]: The game time is 1234 tick(s)";
        assert_eq!(parse_game_time(line), Some(1234));
        assert_eq!(parse_game_time("[ref] The game is frozen"), None);
    }

    /// Drives `connect_stock` against a scripted peer that follows the
    /// offline `ServerLoginPacketListenerImpl` sequence and a minimal
    /// configuration phase, then checks that the shared pump answers a
    /// keep-alive and stamps events with the stepped game time.
    #[tokio::test]
    async fn stock_client_follows_offline_login_and_stamps_stepped_time() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let peer = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut c = Connection::new(socket, ByteBudget::new(1 << 20));
            let read = |p: smolmc_network::transport::Packet| p.to_vec();
            assert_eq!(
                read(c.inbound.read_packet().await.unwrap()),
                stock_handshake(address.port())
            );
            let hello = read(c.inbound.read_packet().await.unwrap());
            let mut r = Rd::new(&hello);
            assert_eq!(r.varint().unwrap(), vanilla::login_sb::HELLO);
            assert_eq!(r.string().unwrap(), "Alex");
            r.uuid().unwrap();
            r.finish().unwrap();
            let mut w = Wr::packet(vanilla::login_cb::LOGIN_COMPRESSION);
            w.varint(256);
            c.outbound.send(&w.0).await.unwrap();
            c.enable_compression(256).unwrap();
            let mut w = Wr::packet(vanilla::login_cb::LOGIN_FINISHED);
            w.raw(&[7; 16]).string("Alex").varint(0);
            c.outbound.send(&w.0).await.unwrap();
            assert_eq!(
                read(c.inbound.read_packet().await.unwrap()),
                Wr::packet(vanilla::login_sb::LOGIN_ACKNOWLEDGED).0
            );
            let info = read(c.inbound.read_packet().await.unwrap());
            assert_eq!(
                Rd::new(&info).varint().unwrap(),
                vanilla::configuration_sb::CLIENT_INFORMATION
            );
            let mut w = Wr::packet(vanilla::configuration_cb::SELECT_KNOWN_PACKS);
            w.varint(1)
                .string("minecraft")
                .string("core")
                .string("26.3");
            c.outbound.send(&w.0).await.unwrap();
            let packs = read(c.inbound.read_packet().await.unwrap());
            assert_eq!(
                Rd::new(&packs).varint().unwrap(),
                vanilla::configuration_sb::SELECT_KNOWN_PACKS
            );
            c.outbound
                .send(&Wr::packet(vanilla::configuration_cb::FINISH_CONFIGURATION).0)
                .await
                .unwrap();
            let fin = read(c.inbound.read_packet().await.unwrap());
            assert_eq!(
                fin,
                Wr::packet(vanilla::configuration_sb::FINISH_CONFIGURATION).0
            );
            let mut w = Wr::packet(vanilla::play_cb::KEEP_ALIVE);
            w.i64(0x5eed);
            c.outbound.send(&w.0).await.unwrap();
            read(c.inbound.read_packet().await.unwrap())
        });
        let shared = Arc::new(Shared {
            activity: AtomicU64::new(0),
            t0: Mutex::new(Some(Instant::now())),
            player_entities: Mutex::new(Vec::new()),
            fixed_tick: AtomicU64::new(41),
        });
        let (client, local) =
            Client::connect_stock(address, "Alex", AutoReply::default(), shared, None).await;
        assert_eq!(local.ip(), std::net::IpAddr::from([127, 0, 0, 1]));
        assert_ne!(local.port(), address.port());
        let reply = real_deadline(PHASE_LIMIT, "keep-alive reply", peer)
            .await
            .unwrap();
        assert_eq!(reply, out::keep_alive(0x5eed));
        assert_eq!(client.uuid(), [7; 16]);
        let events = client.events_since(0);
        assert!(
            events
                .iter()
                .any(|e| e.tick == 41 && matches!(e.pkt, Cb::KeepAlive { id: 0x5eed })),
            "keep-alive stamped with the stepped game time: {:?}",
            events.iter().map(|e| (e.tick, e.id)).collect::<Vec<_>>()
        );
    }

    /// Real vanilla 26.3 (stock witness for the shared harness):
    /// - `Stock::join` found its own join line (identity check passed).
    /// - `ClientboundLevelChunkWithLightPacket` in the Nether decodes with 16
    ///   sections (`data/minecraft/dimension_type/the_nether.json`: min_y 0,
    ///   height 256) after `execute in minecraft:the_nether run tp`, and a
    ///   block filled there reads back at its own y.
    /// - The vibration a sculk sensor schedules for `/damage` near it
    ///   (`VibrationSystem.Ticker.trySelectAndScheduleVibration`:
    ///   `sendParticles(new VibrationParticleOption(user.getPositionSource(),
    ///   travelTime))`, `SculkSensorBlockEntity` → `BlockPositionSource` of the
    ///   sensor) decodes as a block-destination vibration particle.
    #[tokio::test]
    #[ignore = "requires stock vanilla 26.3"]
    async fn stock_harness_decodes_nether_chunks_and_vibration_particles() {
        let stock = Stock::start("smolmc-flat").await;
        stock.freeze().await;
        let c = stock.join("VlHarness").await;
        stock.step_bulk(20).await;
        assert_eq!(c.st().layout, ChunkLayout::OVERWORLD);

        // Vibration particle (overworld).
        let sensor = [2, 64, 3];
        stock.setblock(sensor, "minecraft:sculk_sensor").await;
        stock.tp("VlHarness", [2.5, 64.0, 0.5], None).await;
        stock.step_bulk(20).await;
        let m = c.mark();
        stock
            .run("damage VlHarness 2 minecraft:generic", "Applied 2")
            .await;
        stock.step(10).await;
        let vibrations: Vec<_> = c
            .events_since(m)
            .iter()
            .filter_map(|e| match &e.pkt {
                Cb::Particles { particle, .. } if particle.name() == "vibration" => {
                    Some(particle.vibration())
                }
                _ => None,
            })
            .collect();
        assert!(
            !vibrations.is_empty(),
            "no vibration particle after /damage next to a sculk sensor"
        );
        for v in &vibrations {
            let v = v.expect("vibration options decode");
            assert_eq!(
                v.destination,
                packets::PositionSource::Block(sensor),
                "{v:?}"
            );
            assert!(v.arrival_ticks >= 0, "{v:?}");
        }

        // Nether chunks.
        stock
            .run(
                "execute in minecraft:the_nether run forceload add 0 0",
                "to be force loaded",
            )
            .await;
        stock
            .run(
                "execute in minecraft:the_nether run fill -2 63 -2 2 63 2 minecraft:obsidian",
                "Successfully filled",
            )
            .await;
        stock
            .run(
                "execute in minecraft:the_nether run fill -2 64 -2 2 67 2 minecraft:air",
                "illed",
            )
            .await;
        let m = c.mark();
        stock
            .run(
                "execute in minecraft:the_nether run tp VlHarness 0.5 64 0.5",
                "Teleported VlHarness",
            )
            .await;
        let mut seen = false;
        for _ in 0..200 {
            stock.step_bulk(5).await;
            let st = c.st();
            if st.events[m..].iter().any(|e| matches!(&e.pkt, Cb::Respawn { dimension, .. } if dimension == "minecraft:the_nether"))
                && st.block([0, 63, 0]).is_some()
            {
                seen = true;
                break;
            }
        }
        let st = c.st();
        assert!(
            seen,
            "nether chunk (0, 0) never arrived; decode errors: {:?}",
            st.decode_errors
        );
        assert_eq!(st.dimension.as_deref(), Some("minecraft:the_nether"));
        assert_eq!(st.layout, ChunkLayout::THE_NETHER);
        assert!(
            st.chunks.values().all(|sec| sec.len() == 16),
            "every nether chunk has 16 sections"
        );
        assert_eq!(
            st.block([0, 63, 0]),
            Some(vanilla::default_state("obsidian"))
        );
        assert_eq!(st.block([0, 64, 0]), Some(0));
        drop(st);
        c.assert_healthy();
    }

    /// Console driver against the stand-in server of
    /// `scripts/vanilla_likeness/standin/dry_run.sh` (sets
    /// `VL_REFERENCE_ROOT`). Exercises start, freeze, exact stepping, game
    /// time parsing and shutdown; no game protocol.
    #[tokio::test]
    #[ignore = "dry run only: scripts/vanilla_likeness/standin/dry_run.sh"]
    async fn stock_console_driver_against_standin() {
        let stock = Stock::start("smolmc-flat").await;
        let t = stock.freeze().await;
        stock.step(5).await;
        assert_eq!(stock.game_time().await, t + 5);
        assert_eq!(stock.shared.fixed_tick.load(Relaxed), t + 5);
        stock.op("Alice").await;
    }
}
