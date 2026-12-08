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
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return None,
            Err(std::fs::TryLockError::Error(e)) => panic!("ENV: lock {}: {e}", path.display()),
        }
        if root.join(format!("{profile}-{port}")).exists() {
            return None;
        }
        std::net::TcpListener::bind(("127.0.0.1", port)).ok()?;
        Some(Self { port, _lock: file })
    }
}

pub struct Stock {
    child: Child,
    stdin: Mutex<Option<ChildStdin>>,
    lines: Arc<Mutex<Vec<String>>>,
    pub address: std::net::SocketAddr,
    shared: Arc<Shared>,
    /// Dropped after [`Drop::drop`] has stopped the server.
    _lease: PortLease,
}

impl Stock {
    /// Starts an isolated stock server with `profile` (`smolmc-flat` or
    /// `vanilla-flat`, see `reference_server.py`) on a leased port and a
    /// fresh world. Panics with the reason from [`unavailable`] if the
    /// reference files are missing.
    pub async fn start(profile: &str) -> Self {
        if let Some(why) = unavailable() {
            panic!("ENV: stock reference server unavailable: {why}");
        }
        let mut failures = Vec::new();
        for _ in 0..START_ATTEMPTS {
            let lease = PortLease::acquire(profile);
            let port = lease.port;
            match Self::launch(profile, lease).await {
                Ok(stock) => return stock,
                Err(why) => failures.push(format!("port {port}: {why}")),
            }
        }
        panic!(
            "ENV: reference server did not start in {START_ATTEMPTS} attempts:\n{}",
            failures.join("\n")
        );
    }

    /// One start on `lease.port`. `Err` (the server is already stopped)
    /// when it exits or reports a bind failure before it is ready.
    async fn launch(profile: &str, lease: PortLease) -> Result<Self, String> {
        let port = lease.port;
        let mut child = Command::new("python3")
            .arg(
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../scripts/vanilla_likeness/reference_server.py"),
            )
            .args(["serve", "--port", &port.to_string(), "--profile", profile])
            .current_dir(repo_root())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn reference_server.py");
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let lines = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&lines);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                sink.lock().unwrap().push(line);
            }
        });
        let shared = Arc::new(Shared {
            activity: AtomicU64::new(0),
            t0: Mutex::new(Some(Instant::now())),
            player_entities: Mutex::new(Vec::new()),
            fixed_tick: AtomicU64::new(0),
        });
        let mut stock = Self {
            child,
            stdin: Mutex::new(Some(stdin)),
            lines,
            address: ([127, 0, 0, 1], port).into(),
            shared,
            _lease: lease,
        };
        let end = std::time::Instant::now() + START_LIMIT;
        loop {
            let (ready, bind_failed) = {
                let lines = stock.lines.lock().unwrap();
                (
                    lines.iter().any(|l| l.contains("reference server ready")),
                    lines
                        .iter()
                        .any(|l| l.contains("**** FAILED TO BIND TO PORT!")),
                )
            };
            if ready {
                return Ok(stock);
            }
            if bind_failed {
                return Err("**** FAILED TO BIND TO PORT!".into());
            }
            if let Ok(Some(status)) = stock.child.try_wait() {
                // Let the reader thread drain the last lines.
                tokio::time::sleep(Duration::from_millis(200)).await;
                let lines = stock.lines.lock().unwrap();
                if lines.iter().any(|l| l.contains("reference server ready")) {
                    drop(lines);
                    return Ok(stock);
                }
                let tail = lines[lines.len().saturating_sub(15)..].join("\n");
                return Err(format!(
                    "launcher exited ({status}) before ready; last lines:\n{tail}"
                ));
            }
            if std::time::Instant::now() > end {
                let lines = stock.lines.lock().unwrap();
                let tail = &lines[lines.len().saturating_sub(15)..];
                panic!(
                    "ENV: reference server: no console line for server start within {START_LIMIT:?}; last lines:\n{}",
                    tail.join("\n")
                );
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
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
        let mark = self.mark();
        let (client, local) = Client::connect_stock(
            self.address,
            name,
            AutoReply::default(),
            Arc::clone(&self.shared),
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
        // `stop`, then close the console so the launcher script ends too.
        if let Some(mut stdin) = self.stdin.lock().ok().and_then(|mut g| g.take()) {
            let _ = writeln!(stdin, "stop").and_then(|()| stdin.flush());
        }
        let end = std::time::Instant::now() + Duration::from_secs(60);
        while std::time::Instant::now() < end {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let _ = self.child.kill();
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
    ) -> (Self, std::net::SocketAddr) {
        let (stream, ack) = client_socket(address).await;
        let local = stream.local_addr().expect("harness client local address");
        let mut conn = Connection::new(stream, ByteBudget::new(4 << 20));
        conn.inbound.receive_server_packets().unwrap();
        conn.inbound.set_work_limit(8 << 20).unwrap();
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
            Client::connect_stock(address, "Alex", AutoReply::default(), shared).await;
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
