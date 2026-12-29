//! M2C optional authenticated local control plane. No JVM or world-owned worker.
#![cfg(unix)]
mod codec;
use codec::*;
use smolmc_sessions::{
    Service,
    control::{ControlError, ControlEvent},
    extensions::{
        AuditOutcome, CAP_COMMAND_PROVIDE, CAP_FORK_F1, CAP_FORK_F2, CAP_FORK_F3, CAP_FORK_F4,
        CAP_FORK_F5, CAP_FORK_F6, CAP_FORK_F7, CAP_FORK_F8, CAP_FORK_F9, CAP_FORK_F10,
        CAP_FORK_F10B, CAP_FORK_F11, CAP_FORK_F12, CAP_FORK_F13, CAP_FORK_F14, CAP_FORK_F15,
        CAP_FORK_F16, CAP_TERRAIN_INTERCEPT, MAX_NAME_LEN, MAX_VERSION_LEN,
    },
};
use smolmc_world::{Material, WorldError, WorldHandle, WorldProfile};
use std::{
    io,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
    sync::{broadcast, watch},
    task::{JoinHandle, JoinSet},
};
use zeroize::Zeroizing;
const IO_TIMEOUT: Duration = Duration::from_secs(2);
const PEERS: usize = 4;
static NEXT_PEER: AtomicU64 = AtomicU64::new(1);
pub const API_VERSION: &str = "0.9.0";
/// EXT-7 (schema 1.6 known-bit mask): the capability bits this bridge knows
/// how to grant on the minor-6 u16 wire field. Additive-only rule: new bits
/// widen this mask and are never granted before the wire contract documents
/// them. Fail-closed: granted is always `requested & KNOWN_CAPS`, so unknown
/// bits are never granted.
const KNOWN_CAPS: u16 = (CAP_TERRAIN_INTERCEPT | CAP_COMMAND_PROVIDE) as u16;
/// EXT-6h (schema 1.7): the fork capability bits (2..18: F1..F16 then F10b)
/// — exactly the bits that do not fit the minor-6 u16 wire field. Derived
/// from the sessions constants so the layout stays auditable.
const FORK_CAPS: u32 = CAP_FORK_F1
    | CAP_FORK_F2
    | CAP_FORK_F3
    | CAP_FORK_F4
    | CAP_FORK_F5
    | CAP_FORK_F6
    | CAP_FORK_F7
    | CAP_FORK_F8
    | CAP_FORK_F9
    | CAP_FORK_F10
    | CAP_FORK_F11
    | CAP_FORK_F12
    | CAP_FORK_F13
    | CAP_FORK_F14
    | CAP_FORK_F15
    | CAP_FORK_F16
    | CAP_FORK_F10B;
/// EXT-6h: the minor-7 known-bit mask — every documented capability bit
/// (0 terrain, 1 command, 2..17 fork F1..F16, 18 F10b). Bits above 18 are
/// unknown and never granted (fail closed), on both minors.
const KNOWN_CAPS_7: u32 = FORK_CAPS | CAP_TERRAIN_INTERCEPT | CAP_COMMAND_PROVIDE;
/// Schema 1.6: an extension identity a peer declares after the token. This is
/// a declaration bound to the connection, not a registration: no sessions-side
/// state, no Drop unregister, and it dies with the peer. Empty name/version is
/// legal; nothing requires a provider to exist.
#[derive(Clone, Debug)]
struct PeerIdentity {
    owner: u64,
    name: String,
    version: String,
    /// EXT-6h: widened to u32 — minor 6 parses a u16 wire field (losslessly
    /// widened here; the known mask keeps grants within bits 0/1), minor 7
    /// parses the u32 wire field covering all documented bits 0..18.
    requested_caps: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    Observe,
    Control,
}
struct Paths(PathBuf);
impl Drop for Paths {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(self.0.join("socket"));
        let _ = std::fs::remove_file(self.0.join("token"));
        let _ = std::fs::remove_dir(&self.0);
    }
}
struct Rate {
    start: Instant,
    requests: usize,
    edits: usize,
}
impl Rate {
    fn take(&mut self, edits: usize) -> bool {
        if self.start.elapsed() >= Duration::from_secs(1) {
            self.start = Instant::now();
            self.requests = 0;
            self.edits = 0;
        }
        if self.requests >= 2048 || self.edits + edits > 16384 {
            return false;
        }
        self.requests += 1;
        self.edits += edits;
        true
    }
}
struct State {
    service: Arc<Service>,
    token: Zeroizing<[u8; 32]>,
    access: Access,
    rate: Mutex<Rate>,
    /// EXT-7: bridge-local bounded cap-denial counter (saturating; no wire
    /// diagnostics field change). Observable via op 35.
    cap_denied: AtomicU64,
    /// EXT-6h (P2 operator grant policy): the operator allowlist of fork
    /// capability bits (only bits within [`FORK_CAPS`] have any effect).
    /// Default 0 — every fork bit is denied unless explicitly allowed
    /// (fail closed). Base bits 0/1 are never operator-gated (EXT-7
    /// behavior) and bits above 18 are unknown (never granted).
    fork_allow: u32,
}
/// Explicit bridge owner. Shutdown joins/aborts bounded peers and removes its files.
/// Dropping also signals shutdown; call shutdown() to observe complete cleanup.
pub struct Bridge {
    stop: watch::Sender<bool>,
    task: Option<JoinHandle<io::Result<()>>>,
}
impl Bridge {
    /// Default operator policy: no fork capability bit is allowed (fail
    /// closed, EXT-6h P2). Use [`Bridge::start_with_fork_allow`] for an
    /// explicit operator allowlist.
    pub fn start(service: Arc<Service>, directory: &Path, access: Access) -> io::Result<Self> {
        Self::start_with_fork_allow(service, directory, access, 0)
    }
    /// EXT-6h: start the bridge with an explicit operator fork allowlist.
    /// `fork_allow` is the u32 mask of fork capability bits (2..18) the
    /// operator allows; bits outside [`FORK_CAPS`] have no effect (grants
    /// intersect the known mask at negotiation). Default/`start`: 0 — every
    /// fork bit is denied unless explicitly allowed. The allowlist is a
    /// startup-only control-plane decision (no runtime toggle), mirroring
    /// `--bridge-access`.
    pub fn start_with_fork_allow(
        service: Arc<Service>,
        directory: &Path,
        access: Access,
        fork_allow: u32,
    ) -> io::Result<Self> {
        std::fs::DirBuilder::new().mode(0o700).create(directory)?;
        let paths = Paths(directory.to_owned());
        let mut token = Zeroizing::new([0; 32]);
        openssl::rand::rand_bytes(&mut *token).map_err(io::Error::other)?;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(directory.join("token"))?;
        std::io::Write::write_all(&mut file, &*token)?;
        let listener = UnixListener::bind(directory.join("socket"))?;
        std::fs::set_permissions(
            directory.join("socket"),
            std::fs::Permissions::from_mode(0o600),
        )?;
        service.enable_control().map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "bridge must be enabled before Play membership",
            )
        })?;
        let state = Arc::new(State {
            service,
            token,
            access,
            rate: Mutex::new(Rate {
                start: Instant::now(),
                requests: 0,
                edits: 0,
            }),
            cap_denied: AtomicU64::new(0),
            fork_allow,
        });
        let (stop, mut done) = watch::channel(false);
        let task = tokio::spawn(async move {
            let _paths = paths;
            let mut peers = JoinSet::new();
            loop {
                tokio::select! {
                    _=done.changed()=>break,
                    Some(_)=peers.join_next(),if !peers.is_empty()=>{},
                    accepted=listener.accept()=>{
                        let (socket,_)=accepted?;
                        if peers.len()>=PEERS {drop(socket);continue;}
                        let owner=NEXT_PEER.try_update(Relaxed,Relaxed,|id|id.checked_add(1)).map_err(|_|io::Error::other("bridge identities exhausted"))?;
                        let state=Arc::clone(&state);peers.spawn(async move {let _=peer(socket,state,owner).await;});
                    }
                }
            }
            peers.abort_all();
            while peers.join_next().await.is_some() {}
            Ok(())
        });
        Ok(Self {
            stop,
            task: Some(task),
        })
    }
    pub async fn shutdown(mut self) -> io::Result<()> {
        let _ = self.stop.send(true);
        self.task.take().unwrap().await.map_err(io::Error::other)?
    }
}
impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.stop.send(true);
    }
}
struct Registration {
    service: Arc<Service>,
    owner: u64,
}
impl Drop for Registration {
    fn drop(&mut self) {
        self.service.unregister_commands(self.owner, None);
    }
}

// Progress lives outside next() so selecting events cannot discard a partial frame.
#[derive(Default)]
struct Frames {
    prefix: [u8; 4],
    prefix_used: usize,
    body: Vec<u8>,
    used: usize,
    started: Option<tokio::time::Instant>,
}
impl Frames {
    async fn next(&mut self, socket: &mut tokio::net::unix::OwnedReadHalf) -> io::Result<Vec<u8>> {
        while self.prefix_used < 4 {
            let n = if let Some(started) = self.started {
                tokio::time::timeout_at(
                    started + IO_TIMEOUT,
                    socket.read(&mut self.prefix[self.prefix_used..]),
                )
                .await
                .map_err(|_| invalid())??
            } else {
                socket.read(&mut self.prefix[self.prefix_used..]).await?
            };
            self.started.get_or_insert_with(tokio::time::Instant::now);
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.prefix_used += n;
        }
        let len = u32::from_be_bytes(self.prefix) as usize;
        if !(10..=MAX_FRAME).contains(&len) {
            return Err(invalid());
        }
        if self.body.is_empty() {
            self.body.resize(len, 0);
        }
        while self.used < len {
            let n = tokio::time::timeout_at(
                self.started.unwrap() + IO_TIMEOUT,
                socket.read(&mut self.body[self.used..]),
            )
            .await
            .map_err(|_| invalid())??;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.used += n;
        }
        self.prefix_used = 0;
        self.used = 0;
        self.started = None;
        Ok(std::mem::take(&mut self.body))
    }
}
async fn write(socket: &mut tokio::net::unix::OwnedWriteHalf, body: &[u8]) -> io::Result<()> {
    if body.len() > MAX_FRAME {
        return Err(invalid());
    }
    tokio::time::timeout(IO_TIMEOUT, async {
        socket.write_all(&(body.len() as u32).to_be_bytes()).await?;
        socket.write_all(body).await
    })
    .await
    .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))?
}
fn response(id: u64, op: u8, status: u16, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![2];
    u64(&mut out, id);
    out.push(op);
    u16(&mut out, status);
    out.extend(payload);
    out
}
fn status(error: ControlError) -> u16 {
    match error {
        ControlError::InvalidRequest => 1,
        ControlError::PermissionDenied => 3,
        ControlError::Backpressure => 9,
        ControlError::Conflict => 10,
        ControlError::Disabled => 8,
        ControlError::World(e) => match e {
            WorldError::StaleHandle => 4,
            WorldError::Busy => 9,
            WorldError::UnknownInstance
            | WorldError::UnknownPlayer
            | WorldError::UnknownTemplate => 5,
            WorldError::Occupied => 6,
            WorldError::FeatureDisabled | WorldError::UnsupportedFeature => 8,
            WorldError::InstanceNotReady => 11,
            WorldError::ExtensionDenied => 3,
            WorldError::InvalidPosition | WorldError::InvalidBudget | WorldError::BatchTooLarge => {
                1
            }
            WorldError::TemplateConflict => 10,
            _ => 7,
        },
    }
}
fn failure(id: u64, op: u8, code: u16, message: &str) -> Vec<u8> {
    let mut p = Vec::new();
    string(&mut p, message);
    response(id, op, code, &p)
}
/// Schema 1.6 wire contract: the `AuditOutcome` variant declaration order in
/// `crates/sessions/src/extensions.rs` is pinned here — Allowed=0, Denied=1,
/// Rewritten=2, CapabilitySkipped=3, InvalidRewrite=4.
fn outcome_code(outcome: AuditOutcome) -> u8 {
    match outcome {
        AuditOutcome::Allowed => 0,
        AuditOutcome::Denied => 1,
        AuditOutcome::Rewritten { .. } => 2,
        AuditOutcome::CapabilitySkipped => 3,
        AuditOutcome::InvalidRewrite => 4,
    }
}
async fn peer(socket: UnixStream, state: Arc<State>, owner: u64) -> io::Result<()> {
    let (mut input, mut output) = socket.into_split();
    let mut frames = Frames::default();
    let mut hello = Zeroizing::new(
        tokio::time::timeout(IO_TIMEOUT, frames.next(&mut input))
            .await
            .map_err(|_| invalid())??,
    );
    let mut r = Reader(&hello);
    if r.u8()? != 1 {
        return Err(invalid());
    }
    let id = r.u64()?;
    if r.u8()? != 0 || id == 0 {
        return Err(invalid());
    }
    let major = r.u16()?;
    let minor = r.u16()?;
    let token = r.take(32)?;
    // Schema 1.6/1.7 peers append the extension identity declaration after
    // the token; older peers keep their exact strict layout (parsed only for
    // the identity minors so an old peer's trailing bytes stay invalid).
    // EXT-6h: minor 6 keeps its historical u16 requested_caps field; minor 7
    // widens it to u32 so fork bits 2..18 (F15/F16/F10b included) fit.
    let identity = match minor {
        6 => {
            let name = r.string(MAX_NAME_LEN)?.to_owned();
            let version = r.string(MAX_VERSION_LEN)?.to_owned();
            let requested_caps = r.u16()?;
            Some(PeerIdentity {
                owner,
                name,
                version,
                requested_caps: requested_caps as u32,
            })
        }
        7 => {
            let name = r.string(MAX_NAME_LEN)?.to_owned();
            let version = r.string(MAX_VERSION_LEN)?.to_owned();
            let requested_caps = r.u32()?;
            Some(PeerIdentity {
                owner,
                name,
                version,
                requested_caps,
            })
        }
        _ => None,
    };
    r.end()?;
    if !openssl::memcmp::eq(token, &*state.token) {
        write(&mut output, &failure(id, 0, 3, "authentication failed")).await?;
        return Err(invalid());
    }
    if major != 1 || minor > 7 {
        write(
            &mut output,
            &failure(id, 0, 2, "requires bridge schema 1.0 through 1.7"),
        )
        .await?;
        return Err(invalid());
    }
    if let Some(identity) = &identity {
        eprintln!(
            "bridge peer owner={} extension name={} version={} requested_caps={}",
            identity.owner, identity.name, identity.version, identity.requested_caps
        );
    }
    hello.fill(0);
    let mut p = Vec::new();
    p.extend(state.service.server_id());
    u16(&mut p, 1);
    u16(&mut p, minor);
    string(
        &mut p,
        match minor {
            0 => "0.1.0",
            1 => "0.2.0",
            2 => "0.3.0",
            3 => "0.4.0",
            4 => "0.5.0",
            // Old SDKs pin the exact string; minor 5 must keep answering 0.6.0.
            5 => "0.6.0",
            // The 0.8.0 SDK pins the exact string "0.8.0" for schema 1.6
            // (EXT-6h keeps minors 0-6 byte-stable, so this arm is pinned).
            6 => "0.8.0",
            // Minor 7 answers the current SDK version (schema 1.7 / 0.9.0).
            _ => API_VERSION,
        },
    );
    p.push(u8::from(state.access == Access::Control));
    // EXT-7 D1: per-peer gate state. Schema 1.6/1.7 peers carry an identity;
    // they are the only gated peers (D5). ≤5 peers stay exempt and keep
    // their byte-stable handshake (no granted field at all).
    let mut gated = false;
    let mut granted_caps = 0u32;
    if let Some(identity) = &identity {
        gated = true;
        granted_caps = match minor {
            // Fail closed on the historical u16 mask: only bits 0/1 are
            // known for minor 6, and the grant can never exceed the request.
            6 => identity.requested_caps & u32::from(KNOWN_CAPS),
            // EXT-6h P2: granted = requested & known & operator-allowed.
            // Base bits 0/1 keep the EXT-7 behavior (granted when
            // requested); fork bits 2..18 additionally require an explicit
            // operator allowlist entry — the default allowlist is empty, so
            // forks are denied unless explicitly allowed (fail closed).
            // Bits above 18 are unknown and never granted.
            _ => {
                let requested = identity.requested_caps & KNOWN_CAPS_7;
                (requested & !FORK_CAPS) | (requested & state.fork_allow & FORK_CAPS)
            }
        };
        match minor {
            6 => u16(&mut p, granted_caps as u16),
            _ => u32(&mut p, granted_caps),
        }
    }
    write(&mut output, &response(id, 0, 0, &p)).await?;
    let _registration = Registration {
        service: Arc::clone(&state.service),
        owner,
    };
    let mut events = None;
    let mut mask = 0u32;
    let mut last = id;
    loop {
        let body = tokio::select! {
            bytes=frames.next(&mut input)=>bytes?,
            event=next_event(&mut events)=>{
                let event=event?;
                if event.owner.is_none_or(|id|id==owner)&&mask&(1<<event.kind)!=0 {
                    let mut out=vec![3];u64(&mut out,event.sequence);out.push(event.kind);world(&mut out,event.world);out.push(u8::from(event.player.is_some()));if let Some(player)=&event.player {codec::player(&mut out,player);}string(&mut out,&event.text);
                    if let Some(notice)=&event.combat {combat(&mut out,notice.state);out.extend(notice.source.to_be_bytes());out.extend(notice.damage.to_be_bytes());}
                    write(&mut output,&out).await?;
                }
                continue;
            }
        };
        let mut r = Reader(&body);
        if r.u8()? != 1 {
            return Err(invalid());
        }
        let id = r.u64()?;
        let op = r.u8()?;
        if id <= last {
            return Err(invalid());
        }
        last = id;
        if r.take(16)? != state.service.server_id() {
            write(
                &mut output,
                &failure(id, op, 4, "server incarnation expired"),
            )
            .await?;
            continue;
        }
        let request = match Request::parse(op, &mut r) {
            Ok(v) => v,
            Err(_) => {
                write(&mut output, &failure(id, op, 1, "invalid request payload")).await?;
                continue;
            }
        };
        if minor < 6 && op >= 34 {
            write(
                &mut output,
                &failure(id, op, 8, "requires bridge schema 1.6"),
            )
            .await?;
            continue;
        }
        if minor < 5 && op >= 26 {
            write(
                &mut output,
                &failure(id, op, 8, "requires bridge schema 1.5"),
            )
            .await?;
            continue;
        }
        if minor < 4 && op == 25 {
            write(
                &mut output,
                &failure(id, op, 8, "requires bridge schema 1.4"),
            )
            .await?;
            continue;
        }
        if minor < 3 && op == 24 {
            write(
                &mut output,
                &failure(id, op, 8, "requires bridge schema 1.3"),
            )
            .await?;
            continue;
        }
        if minor == 0
            && matches!(
                request,
                Request::Combat(..) | Request::Subscribe(0x800..=u32::MAX)
            )
        {
            write(
                &mut output,
                &failure(id, op, 8, "requires bridge schema 1.1"),
            )
            .await?;
            continue;
        }
        if minor < 2
            && (op >= 20
                || matches!(&request,Request::Create(p) if p.enabled(smolmc_world::Feature::BlockInteractions)))
        {
            write(
                &mut output,
                &failure(id, op, 8, "requires bridge schema 1.2"),
            )
            .await?;
            continue;
        }
        if state.access != Access::Control && request.mutates() {
            write(&mut output, &failure(id, op, 3, "control grant required")).await?;
            continue;
        }
        // EXT-7 D3/D4: single capability funnel, AFTER the schema, op-version
        // and access gates and BEFORE the rate budget and the handler. Only
        // legacy command ops (15/16/17/25) require CAP_COMMAND_PROVIDE;
        // terrain-edit and world-lifecycle ops stay engine authority (D3 open
        // Qs). Only identity peers (schema 1.6) are gated (D5). Ungranted →
        // status 3 + bridge-local bounded counter + failure-path log; no new
        // wire diagnostics fields.
        let required_caps = match &request {
            Request::Register(_)
            | Request::Unregister(_)
            | Request::Invoke(_)
            | Request::RegisterArena(..) => CAP_COMMAND_PROVIDE,
            _ => 0,
        };
        if gated && required_caps != 0 && granted_caps & required_caps == 0 {
            state.cap_denied.fetch_add(1, Relaxed);
            eprintln!(
                "bridge cap-denied owner={} op={} granted={:#010x}",
                owner, op, granted_caps
            );
            write(
                &mut output,
                &failure(id, op, 3, "extension capability not granted"),
            )
            .await?;
            continue;
        }
        if !state.rate.lock().unwrap().take(request.edits()) {
            write(
                &mut output,
                &failure(id, op, 9, "shared bridge work budget exceeded"),
            )
            .await?;
            tokio::time::sleep(Duration::from_millis(1)).await;
            continue;
        }
        let result = match request {
            Request::Subscribe(value) => {
                mask = value;
                events = Some(state.service.control_events().map_err(|_| invalid())?);
                Ok(Vec::new())
            }
            Request::CapDenied => {
                let mut out = Vec::new();
                u64(&mut out, state.cap_denied.load(Relaxed));
                Ok(out)
            }
            Request::TerrainEdit(world, edits) => state
                .service
                .edit_terrain(world, edits)
                .await
                .map(|_| Vec::new())
                .map_err(ControlError::from),
            Request::SendTitle {
                entity,
                uuid,
                title,
                subtitle,
                fade_in,
                stay,
                fade_out,
            } => state
                .service
                .send_title(entity, uuid, title, subtitle, fade_in, stay, fade_out)
                .await
                .map(|_| Vec::new()),
            Request::SendActionBar { entity, uuid, text } => state
                .service
                .send_actionbar(entity, uuid, text)
                .await
                .map(|_| Vec::new()),
            Request::SetScoreboard {
                world,
                title,
                lines,
            } => state
                .service
                .set_scoreboard(world, title, lines)
                .await
                .map(|_| Vec::new()),
            Request::SetBossBar {
                world,
                key,
                title,
                progress,
                color,
                overlay,
                remove,
            } => state
                .service
                .set_bossbar(world, key, title, progress, color, overlay, remove)
                .await
                .map(|_| Vec::new()),
            Request::SetWorldTime {
                world,
                ticks,
                paused,
            } => state
                .service
                .set_world_time(world, ticks, paused)
                .await
                .map(|_| Vec::new()),
            Request::SpawnMob { world, kind, pos } => state
                .service
                .spawn_mob(world, &kind, pos)
                .await
                .map(|eid| eid.to_be_bytes().to_vec()),
            Request::GiveEffect {
                entity,
                uuid,
                effect,
                amplifier,
                duration_ticks,
            } => state
                .service
                .give_effect(entity, uuid, &effect, amplifier, duration_ticks)
                .await
                .map(|_| Vec::new()),
            Request::SetGameMode { entity, uuid, mode } => state
                .service
                .set_game_mode(entity, uuid, mode)
                .await
                .map(|_| Vec::new()),
            Request::Unsubscribe => {
                mask = 0;
                events = None;
                Ok(Vec::new())
            }
            request => request.execute(&state.service, owner),
        };
        let out = match result {
            Ok(p) => response(id, op, 0, &p),
            Err(e) => failure(id, op, status(e), &format!("{e:?}")),
        };
        write(&mut output, &out).await?;
        tokio::task::yield_now().await;
    }
}
async fn next_event(
    events: &mut Option<broadcast::Receiver<Arc<ControlEvent>>>,
) -> io::Result<Arc<ControlEvent>> {
    match events {
        Some(rx) => rx
            .recv()
            .await
            .map_err(|_| io::Error::other("bridge event gap or shutdown; resnapshot required")),
        None => std::future::pending().await,
    }
}
fn combat(out: &mut Vec<u8>, s: smolmc_sessions::control::CombatSnapshot) {
    out.extend(s.health.to_be_bytes());
    out.push(u8::from(s.dead));
    out.push(s.selected);
    out.extend(s.main.to_be_bytes());
    out.extend(s.off.to_be_bytes());
}
enum Request {
    Default,
    Create(WorldProfile),
    Clone(WorldHandle),
    Reset(WorldHandle),
    Destroy(WorldHandle),
    Park(WorldHandle),
    Resources(WorldHandle),
    Edit(WorldHandle, Vec<([i32; 3], Material)>),
    Read(WorldHandle, Vec<[i32; 3]>),
    Players,
    Transfer(i32, [u8; 16], WorldHandle),
    Message(i32, [u8; 16], String),
    Subscribe(u32),
    Unsubscribe,
    Register(String),
    RegisterArena(String, WorldHandle, [u8; 16]),
    Unregister(String),
    Invoke(String),
    Worlds,
    Combat(i32, [u8; 16]),
    Inventory(i32, [u8; 16]),
    TerrainRead(WorldHandle, Vec<[i32; 3]>),
    TerrainEdit(WorldHandle, Vec<([i32; 3], Material)>),
    ExtensionDiagnostics,
    /// EXT-7: read the bridge-local cap-denial counter (op 35; pull-only,
    /// non-mutating, available with observe or control like op 34).
    CapDenied,
    Template,
    State(i32),
    SendTitle {
        entity: i32,
        uuid: [u8; 16],
        title: String,
        subtitle: String,
        fade_in: i32,
        stay: i32,
        fade_out: i32,
    },
    SendActionBar {
        entity: i32,
        uuid: [u8; 16],
        text: String,
    },
    SetScoreboard {
        world: WorldHandle,
        title: String,
        lines: Vec<(String, i32)>,
    },
    SetBossBar {
        world: WorldHandle,
        key: String,
        title: String,
        progress: f32,
        color: i32,
        overlay: i32,
        remove: bool,
    },
    SetWorldTime {
        world: WorldHandle,
        ticks: i64,
        paused: bool,
    },
    SpawnMob {
        world: WorldHandle,
        kind: String,
        pos: [f64; 3],
    },
    GiveEffect {
        entity: i32,
        uuid: [u8; 16],
        effect: String,
        amplifier: u8,
        duration_ticks: i32,
    },
    SetGameMode {
        entity: i32,
        uuid: [u8; 16],
        mode: u8,
    },
}
impl Request {
    fn parse(op: u8, r: &mut Reader<'_>) -> io::Result<Self> {
        let result = match op {
            1 => Self::Default,
            2 => {
                if r.u64()? != 1 {
                    return Err(invalid());
                }
                Self::Create(match r.u8()? {
                    0 => WorldProfile::read_only(),
                    1 => WorldProfile::editable(),
                    2 => WorldProfile::builder(),
                    _ => return Err(invalid()),
                })
            }
            3 => Self::Clone(r.world()?),
            4 => Self::Reset(r.world()?),
            5 => Self::Destroy(r.world()?),
            6 => Self::Park(r.world()?),
            7 => Self::Resources(r.world()?),
            8 => {
                let w = r.world()?;
                let count = r.u16()? as usize;
                if count > 4096 {
                    return Err(invalid());
                }
                let mut edits = Vec::with_capacity(count);
                for _ in 0..count {
                    let p = [r.i32()?, r.i32()?, r.i32()?];
                    let m = match r.u8()? {
                        0 => Material::Air,
                        1 => Material::Stone,
                        _ => return Err(invalid()),
                    };
                    edits.push((p, m));
                }
                Self::Edit(w, edits)
            }
            9 => Self::Read(r.world()?, r.positions()?),
            10 => Self::Players,
            11 | 12 => {
                let id = r.i32()?;
                let uuid = r.take(16)?.try_into().unwrap();
                if op == 11 {
                    Self::Transfer(id, uuid, r.world()?)
                } else {
                    Self::Message(id, uuid, r.string(1024)?.to_owned())
                }
            }
            13 => {
                let mask = r.u32()?;
                if mask & !0x3ffe != 0 {
                    return Err(invalid());
                }
                Self::Subscribe(mask)
            }
            14 => Self::Unsubscribe,
            15 => Self::Register(r.string(32)?.to_owned()),
            16 => Self::Unregister(r.string(32)?.to_owned()),
            17 => Self::Invoke(r.string(256)?.to_owned()),
            18 => Self::Worlds,
            24 => Self::Inventory(r.i32()?, r.take(16)?.try_into().unwrap()),
            25 => Self::RegisterArena(
                r.string(32)?.to_owned(),
                r.world()?,
                r.take(16)?.try_into().unwrap(),
            ),
            19 => Self::Combat(r.i32()?, r.take(16)?.try_into().unwrap()),
            20 => Self::Template,
            21 => Self::State(r.i32()?),
            22 => Self::TerrainRead(r.world()?, r.positions()?),
            23 => {
                let world = r.world()?;
                let n = r.u16()? as usize;
                if n > 4096 {
                    return Err(invalid());
                }
                let mut edits = Vec::with_capacity(n);
                for _ in 0..n {
                    let p = [r.i32()?, r.i32()?, r.i32()?];
                    let m = Material::from_state(r.i32()?).ok_or_else(invalid)?;
                    edits.push((p, m));
                }
                Self::TerrainEdit(world, edits)
            }
            26 => Self::SendTitle {
                entity: r.i32()?,
                uuid: r.take(16)?.try_into().unwrap(),
                title: r.string(256)?.to_owned(),
                subtitle: r.string(256)?.to_owned(),
                fade_in: r.i32()?,
                stay: r.i32()?,
                fade_out: r.i32()?,
            },
            27 => Self::SendActionBar {
                entity: r.i32()?,
                uuid: r.take(16)?.try_into().unwrap(),
                text: r.string(256)?.to_owned(),
            },
            28 => {
                let world = r.world()?;
                let title = r.string(64)?.to_owned();
                let n = r.u16()? as usize;
                if n > 15 {
                    return Err(invalid());
                }
                let mut lines = Vec::with_capacity(n);
                for _ in 0..n {
                    lines.push((r.string(64)?.to_owned(), r.i32()?));
                }
                Self::SetScoreboard {
                    world,
                    title,
                    lines,
                }
            }
            29 => Self::SetBossBar {
                world: r.world()?,
                key: r.string(32)?.to_owned(),
                title: r.string(128)?.to_owned(),
                progress: r.f32()?,
                color: r.i32()?,
                overlay: r.i32()?,
                remove: r.u8()? != 0,
            },
            30 => Self::SetWorldTime {
                world: r.world()?,
                ticks: r.i64()?,
                paused: r.u8()? != 0,
            },
            31 => Self::SpawnMob {
                world: r.world()?,
                kind: r.string(32)?.to_owned(),
                pos: [r.f64()?, r.f64()?, r.f64()?],
            },
            32 => Self::GiveEffect {
                entity: r.i32()?,
                uuid: r.take(16)?.try_into().unwrap(),
                effect: r.string(32)?.to_owned(),
                amplifier: r.u8()?,
                duration_ticks: r.i32()?,
            },
            33 => Self::SetGameMode {
                entity: r.i32()?,
                uuid: r.take(16)?.try_into().unwrap(),
                mode: r.u8()?,
            },
            34 => Self::ExtensionDiagnostics,
            35 => Self::CapDenied,
            _ => return Err(invalid()),
        };
        r.end()?;
        Ok(result)
    }
    fn mutates(&self) -> bool {
        !matches!(
            self,
            Self::Default
                | Self::Resources(_)
                | Self::Read(..)
                | Self::Players
                | Self::Subscribe(_)
                | Self::Unsubscribe
                | Self::Worlds
                | Self::Combat(..)
                | Self::Inventory(..)
                | Self::Template
                | Self::State(..)
                | Self::TerrainRead(..)
                | Self::ExtensionDiagnostics
                | Self::CapDenied
        )
    }
    fn edits(&self) -> usize {
        if let Self::Edit(_, e) | Self::TerrainEdit(_, e) = self {
            e.len()
        } else {
            0
        }
    }
    fn execute(self, s: &Service, owner: u64) -> Result<Vec<u8>, ControlError> {
        let mut out = Vec::new();
        match self {
            Self::Template => {
                u64(&mut out, 1);
                string(
                    &mut out,
                    if s.imported_terrain().is_some() {
                        "imported"
                    } else {
                        "stone_flat"
                    },
                );
            }
            Self::State(id) => {
                let m = Material::from_state(id).ok_or(ControlError::InvalidRequest)?;
                out.extend(id.to_be_bytes());
                string(&mut out, m.info().name);
                string(&mut out, m.properties());
                out.push(u8::from(m.solid()));
            }
            Self::TerrainRead(w, p) => {
                let materials = s.read_blocks(w, &p)?;
                u16(&mut out, materials.len() as u16);
                for m in materials {
                    out.extend(m.state().to_be_bytes());
                }
            }
            Self::TerrainEdit(..) => return Err(ControlError::InvalidRequest),
            Self::ExtensionDiagnostics => {
                let d = s.extension_diagnostics();
                u64(&mut out, d.providers as u64);
                // ExtensionCounters declaration order (sessions EXT-1).
                u64(&mut out, d.counters.consulted);
                u64(&mut out, d.counters.allowed);
                u64(&mut out, d.counters.denied);
                u64(&mut out, d.counters.rewritten);
                u64(&mut out, d.counters.capability_skipped);
                u64(&mut out, d.counters.invalid_rewrite);
                u16(&mut out, d.audit.len() as u16);
                for entry in &d.audit {
                    u64(&mut out, entry.sequence);
                    u64(&mut out, entry.extension.0);
                    u64(&mut out, entry.world.id.0);
                    u64(&mut out, entry.world.generation);
                    out.push(u8::from(entry.client));
                    out.push(outcome_code(entry.outcome));
                    if let AuditOutcome::Rewritten { entries } = entry.outcome {
                        u64(&mut out, entries as u64);
                    }
                    string(&mut out, &entry.detail);
                }
            }
            Self::Combat(entity, uuid) => combat(&mut out, s.combat_snapshot(entity, uuid)?),
            Self::Inventory(entity, uuid) => {
                let inv = s.inventory_snapshot(entity, uuid)?;
                out.extend(inv.revision.to_be_bytes());
                out.push(inv.selected);
                u16(&mut out, 46);
                for item in inv.slots.into_iter().chain(std::iter::once(inv.cursor)) {
                    out.extend(item.id().to_be_bytes());
                    out.push(item.count());
                    u16(&mut out, item.damage());
                    u16(&mut out, item.info().map_or(0, |i| i.max_damage));
                }
                let (armor, toughness) = inv.armor();
                out.extend(armor.to_be_bytes());
                out.extend(toughness.to_be_bytes());
            }
            Self::Default => world(&mut out, s.default_world()?),
            Self::Create(p) => world(&mut out, s.create_world_with_profile(p)?),
            Self::Clone(w) => world(&mut out, s.clone_world(w)?),
            Self::Reset(w) => world(&mut out, s.reset_world(w)?),
            Self::Destroy(w) => s.destroy_world(w)?,
            Self::Park(w) => s.park_world(w)?,
            Self::Resources(w) => {
                let r = s.world_resources(w)?;
                string(&mut out, &format!("{:?}", r.state));
                out.push(u8::from(
                    r.profile.enabled(smolmc_world::Feature::WorldEdits),
                ));
                for n in [
                    r.players,
                    r.edits,
                    r.modified_chunks,
                    r.overlay_charged_bytes,
                    r.owned_tasks,
                    r.owned_timers,
                ] {
                    u64(&mut out, n as u64);
                }
            }
            Self::Edit(w, e) => s.edit_world_batch(w, &e)?,
            Self::Read(w, p) => {
                let m = s.read_blocks(w, &p)?;
                u16(&mut out, m.len() as u16);
                for material in m {
                    out.push(if material == Material::Air {
                        0
                    } else if material == Material::Stone {
                        1
                    } else {
                        return Err(ControlError::Disabled);
                    });
                }
            }
            Self::Players => {
                let players = s.list_players();
                u16(&mut out, players.len() as u16);
                for p in players {
                    codec::player(&mut out, &p);
                }
            }
            Self::Transfer(id, uuid, w) => s.control_player(id, uuid, Some(w), None)?,
            Self::Message(id, uuid, text) => s.control_player(id, uuid, None, Some(text))?,
            Self::Register(name) => s.register_command(owner, &name)?,
            Self::RegisterArena(name, world, player) => {
                s.register_arena_command(owner, &name, world, player)?
            }
            Self::Unregister(name) => s.unregister_commands(owner, Some(&name)),
            Self::Invoke(command) => s.invoke_command(&command)?,
            Self::Worlds => {
                let worlds = s.list_worlds();
                u16(&mut out, worlds.len() as u16);
                for w in worlds {
                    world(&mut out, w);
                }
            }
            Self::SendTitle { .. }
            | Self::SendActionBar { .. }
            | Self::SetScoreboard { .. }
            | Self::SetBossBar { .. }
            | Self::SetWorldTime { .. }
            | Self::GiveEffect { .. }
            | Self::SetGameMode { .. }
            | Self::SpawnMob { .. }
            | Self::Subscribe(_)
            | Self::Unsubscribe
            | Self::CapDenied => unreachable!(),
        };
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn directory(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "smc-{}-{}-{}",
            label,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    async fn connect(
        path: &Path,
    ) -> (
        tokio::net::unix::OwnedReadHalf,
        tokio::net::unix::OwnedWriteHalf,
        Frames,
    ) {
        connect_version(path, 0, "0.1.0").await
    }
    async fn connect_version(
        path: &Path,
        minor: u16,
        sdk: &str,
    ) -> (
        tokio::net::unix::OwnedReadHalf,
        tokio::net::unix::OwnedWriteHalf,
        Frames,
    ) {
        let socket = UnixStream::connect(path.join("socket")).await.unwrap();
        let (mut r, mut w) = socket.into_split();
        let mut hello = vec![1];
        u64(&mut hello, 1);
        hello.push(0);
        u16(&mut hello, 1);
        u16(&mut hello, minor);
        hello.extend(std::fs::read(path.join("token")).unwrap());
        write(&mut w, &hello).await.unwrap();
        let mut f = Frames::default();
        let body = f.next(&mut r).await.unwrap();
        assert_eq!(&body[10..12], &[0, 0]);
        let mut payload = Reader(&body[28..]);
        assert_eq!(payload.u16().unwrap(), 1);
        assert_eq!(payload.u16().unwrap(), minor);
        assert_eq!(payload.string(32).unwrap(), sdk);
        (r, w, f)
    }
    #[test]
    fn shared_work_and_edit_budgets_reject_then_refill() {
        let mut rate = Rate {
            start: Instant::now(),
            requests: 0,
            edits: 0,
        };
        for _ in 0..2048 {
            assert!(rate.take(0));
        }
        assert!(!rate.take(0));
        rate.start = Instant::now() - Duration::from_secs(2);
        assert!(rate.take(4096));
        for _ in 0..3 {
            assert!(rate.take(4096));
        }
        assert!(!rate.take(1));
        rate.start = Instant::now() - Duration::from_secs(2);
        assert!(rate.take(1));
    }
    #[tokio::test]
    async fn peer_ownership_never_reuses_across_bridge_owners() {
        let service = Arc::new(Service::new().unwrap());
        let a = directory("peer-a");
        let b = directory("peer-b");
        let bridge_a = Bridge::start(Arc::clone(&service), &a, Access::Control).unwrap();
        let bridge_b = Bridge::start(Arc::clone(&service), &b, Access::Control).unwrap();
        let (mut r, mut w, mut f) = connect(&a).await;
        let mut register = vec![1];
        u64(&mut register, 2);
        register.push(15);
        register.extend(service.server_id());
        string(&mut register, "kept");
        write(&mut w, &register).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 0]);
        let (r2, w2, _f) = connect(&b).await;
        drop((r2, w2));
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(service.invoke_command("kept").is_ok());
        bridge_a.shutdown().await.unwrap();
        assert_eq!(
            service.invoke_command("kept"),
            Err(ControlError::InvalidRequest)
        );
        bridge_b.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn scoped_registration_requires_schema_and_control_and_expires_with_world() {
        let service = Arc::new(Service::new().unwrap());
        let control_path = directory("scoped-control");
        let observe_path = directory("scoped-observe");
        let control = Bridge::start(Arc::clone(&service), &control_path, Access::Control).unwrap();
        let observe = Bridge::start(Arc::clone(&service), &observe_path, Access::Observe).unwrap();
        let original = service.default_world().unwrap();
        let register = |id, world_handle| {
            let mut body = vec![1];
            u64(&mut body, id);
            body.push(25);
            body.extend(service.server_id());
            string(&mut body, "ready");
            world(&mut body, world_handle);
            body.extend([1; 16]);
            body
        };
        let (mut r, mut w, mut f) = connect_version(&control_path, 3, "0.4.0").await;
        write(&mut w, &register(2, original)).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 8]);
        let (mut r, mut w, mut f) = connect_version(&observe_path, 4, "0.5.0").await;
        write(&mut w, &register(2, original)).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 3]);

        let (mut r, mut w, mut f) = connect_version(&control_path, 4, "0.5.0").await;
        write(&mut w, &register(2, original)).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 0]);
        assert_eq!(
            service.invoke_command("ready"),
            Err(ControlError::PermissionDenied)
        );
        let fresh = service.reset_world(original).unwrap();
        assert_eq!(
            service.invoke_command("ready"),
            Err(ControlError::InvalidRequest)
        );
        write(&mut w, &register(3, original)).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 4]);
        write(&mut w, &register(4, fresh)).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 0]);
        service.destroy_world(fresh).unwrap();
        assert_eq!(
            service.invoke_command("ready"),
            Err(ControlError::InvalidRequest)
        );
        control.shutdown().await.unwrap();
        observe.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn off_has_no_bus_private_paths_exclusive_owner_and_clean_shutdown() {
        let service = Arc::new(Service::new().unwrap());
        assert!(matches!(
            service.control_events(),
            Err(ControlError::Disabled)
        ));
        let path = directory("owner");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Observe).unwrap();
        for (name, mode) in [("", 0o700), ("socket", 0o600), ("token", 0o600)] {
            assert_eq!(
                std::fs::metadata(path.join(name))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                mode
            );
        }
        assert!(Bridge::start(Arc::clone(&service), &path, Access::Control).is_err());
        assert!(path.join("socket").exists());
        let (_r, _w, _f) = connect(&path).await;
        bridge.shutdown().await.unwrap();
        assert!(!path.exists());
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn event_flood_disconnects_gap_and_core_recovers() {
        let service = Arc::new(Service::new().unwrap());
        let path = directory("lag");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        let (mut r, mut w, mut f) = connect(&path).await;
        let mut sub = vec![1];
        u64(&mut sub, 2);
        sub.push(13);
        sub.extend(service.server_id());
        sub.extend(0x7feu32.to_be_bytes());
        write(&mut w, &sub).await.unwrap();
        f.next(&mut r).await.unwrap();
        // No await: more than the bounded ring before the sidecar can consume it.
        let mut world = service.default_world().unwrap();
        for _ in 0..256 {
            world = service.reset_world(world).unwrap();
        }
        assert!(
            tokio::time::timeout(Duration::from_secs(3), f.next(&mut r))
                .await
                .unwrap()
                .is_err()
        );
        let (_r, _w, _f) = connect(&path).await;
        assert_eq!(service.world_resources(world).unwrap().edits, 0);
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn partial_frame_survives_cancel_and_trailing_mutation_is_atomic() {
        let service = Arc::new(Service::new().unwrap());
        let path = directory("partial");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        let (mut r, mut w, mut f) = connect(&path).await;
        let mut body = vec![1];
        u64(&mut body, 2);
        body.push(2);
        body.extend(service.server_id());
        u64(&mut body, 1);
        body.push(1);
        body.push(99);
        let n = (body.len() as u32).to_be_bytes();
        w.write_all(&n[..2]).await.unwrap();
        // Authenticated partial input is bounded and times out independently of core.
        tokio::time::sleep(Duration::from_millis(10)).await;
        w.write_all(&n[2..]).await.unwrap();
        w.write_all(&body).await.unwrap();
        let reply = f.next(&mut r).await.unwrap();
        assert_eq!(&reply[10..12], &[0, 1]);
        assert_eq!(service.list_worlds().len(), 1);
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    use smolmc_sessions::extensions::{
        ExtensionManifest, TerrainContext, TerrainDecision, TerrainProvider,
    };
    fn diag_manifest(name: &str) -> ExtensionManifest {
        ExtensionManifest {
            name: name.to_string(),
            version: "0.1.0".to_string(),
            capabilities: CAP_TERRAIN_INTERCEPT,
        }
    }
    struct DiagnosticsProbe {
        manifest: ExtensionManifest,
        deny: bool,
        rewrite: Option<Vec<([i32; 3], Material)>>,
    }
    impl TerrainProvider for DiagnosticsProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_terrain_submit(&self, _ctx: &TerrainContext<'_>) -> TerrainDecision<'_> {
            if self.deny {
                return TerrainDecision::Deny {
                    reason: "probe denial",
                };
            }
            match &self.rewrite {
                Some(edits) => TerrainDecision::Rewrite {
                    edits: edits.clone(),
                },
                None => TerrainDecision::Allow,
            }
        }
    }
    /// Exact expected handshake response bytes. The SDK string is a literal
    /// per minor (never mirrored from the server's match) so old-peer byte
    /// stability is asserted independently of the implementation.
    fn expected_handshake(
        server_id: &[u8; 16],
        minor: u16,
        sdk: &str,
        control: bool,
        granted: Option<u16>,
    ) -> Vec<u8> {
        let mut out = vec![2];
        u64(&mut out, 1);
        out.push(0);
        u16(&mut out, 0);
        out.extend(server_id);
        u16(&mut out, 1);
        u16(&mut out, minor);
        string(&mut out, sdk);
        out.push(u8::from(control));
        if let Some(granted) = granted {
            u16(&mut out, granted);
        }
        out
    }
    async fn handshake_raw(path: &Path, minor: u16) -> Vec<u8> {
        let socket = UnixStream::connect(path.join("socket")).await.unwrap();
        let (mut r, mut w) = socket.into_split();
        let mut hello = vec![1];
        u64(&mut hello, 1);
        hello.push(0);
        u16(&mut hello, 1);
        u16(&mut hello, minor);
        hello.extend(std::fs::read(path.join("token")).unwrap());
        write(&mut w, &hello).await.unwrap();
        let mut f = Frames::default();
        f.next(&mut r).await.unwrap()
    }
    async fn handshake_raw_identity(path: &Path, name: &str, version: &str, caps: u16) -> Vec<u8> {
        let socket = UnixStream::connect(path.join("socket")).await.unwrap();
        let (mut r, mut w) = socket.into_split();
        let mut hello = vec![1];
        u64(&mut hello, 1);
        hello.push(0);
        u16(&mut hello, 1);
        u16(&mut hello, 6);
        hello.extend(std::fs::read(path.join("token")).unwrap());
        string(&mut hello, name);
        string(&mut hello, version);
        u16(&mut hello, caps);
        write(&mut w, &hello).await.unwrap();
        let mut f = Frames::default();
        f.next(&mut r).await.unwrap()
    }
    async fn connect_identity(
        path: &Path,
        name: &str,
        version: &str,
        caps: u16,
    ) -> (
        tokio::net::unix::OwnedReadHalf,
        tokio::net::unix::OwnedWriteHalf,
        Frames,
    ) {
        let socket = UnixStream::connect(path.join("socket")).await.unwrap();
        let (r, mut w) = socket.into_split();
        let mut hello = vec![1];
        u64(&mut hello, 1);
        hello.push(0);
        u16(&mut hello, 1);
        u16(&mut hello, 6);
        hello.extend(std::fs::read(path.join("token")).unwrap());
        string(&mut hello, name);
        string(&mut hello, version);
        u16(&mut hello, caps);
        write(&mut w, &hello).await.unwrap();
        (r, w, Frames::default())
    }
    async fn identity_handshake_fails(path: &Path, name: Option<&str>, version: &str, caps: u16) {
        let socket = UnixStream::connect(path.join("socket")).await.unwrap();
        let (mut r, mut w) = socket.into_split();
        let mut hello = vec![1];
        u64(&mut hello, 1);
        hello.push(0);
        u16(&mut hello, 1);
        u16(&mut hello, 6);
        hello.extend(std::fs::read(path.join("token")).unwrap());
        if let Some(name) = name {
            string(&mut hello, name);
            string(&mut hello, version);
            u16(&mut hello, caps);
        }
        write(&mut w, &hello).await.unwrap();
        let mut f = Frames::default();
        assert!(
            tokio::time::timeout(Duration::from_secs(2), f.next(&mut r))
                .await
                .unwrap()
                .is_err()
        );
    }
    #[tokio::test]
    async fn old_peer_handshake_bytes_are_stable_for_minors_0_to_5() {
        let service = Arc::new(Service::new().unwrap());
        let path = directory("old-peers");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        for (minor, sdk) in [
            (0u16, "0.1.0"),
            (1, "0.2.0"),
            (2, "0.3.0"),
            (3, "0.4.0"),
            (4, "0.5.0"),
            (5, "0.6.0"),
        ] {
            let body = handshake_raw(&path, minor).await;
            assert_eq!(
                body,
                expected_handshake(&service.server_id(), minor, sdk, true, None),
                "minor {minor} handshake must stay byte-identical"
            );
        }
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn schema_1_6_identity_handshake_grants_known_caps_only() {
        let service = Arc::new(Service::new().unwrap());
        let path = directory("identity-1-6");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        // Known bit granted; unknown bits are never granted (fail closed).
        // EXT-7: the known mask is TERRAIN|COMMAND, so requesting all bits
        // grants exactly both known bits and nothing else.
        let body = handshake_raw_identity(&path, "probe", "1.0.0", 0xFFFF).await;
        assert_eq!(
            body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0003))
        );
        // EXT-7 additive bit: COMMAND alone is now known and granted.
        let body = handshake_raw_identity(&path, "probe", "1.0.0", 0x0002).await;
        assert_eq!(
            body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0002))
        );
        // Unknown-only requests are still never granted.
        let body = handshake_raw_identity(&path, "probe", "1.0.0", 0xFFFC).await;
        assert_eq!(
            body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0000))
        );
        // Empty identity is legal; maximum-length name and version are accepted.
        let body = handshake_raw_identity(&path, "", "", 0).await;
        assert_eq!(
            body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0000))
        );
        let body = handshake_raw_identity(
            &path,
            &"n".repeat(MAX_NAME_LEN),
            &"v".repeat(MAX_VERSION_LEN),
            CAP_TERRAIN_INTERCEPT as u16,
        )
        .await;
        assert_eq!(
            body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0001))
        );
        // EXT-6h: the schema ceiling moved to 1.7 — minor 7 is now accepted
        // (its handshake is witnessed by
        // minor_7_handshake_golden_bytes_and_operator_policy), so the
        // rejection witness moves to minor 8 with status 2.
        let body = handshake_raw(&path, 8).await;
        assert_eq!(&body[10..12], &[0, 2]);
        // A 1.6 peer without the trailing identity block is malformed: close.
        identity_handshake_fails(&path, None, "", 0).await;
        // An over-bounded name is malformed: close.
        identity_handshake_fails(&path, Some(&"n".repeat(MAX_NAME_LEN + 1)), "1", 0).await;
        // An over-bounded version is malformed: close.
        identity_handshake_fails(&path, Some("n"), &"v".repeat(MAX_VERSION_LEN + 1), 0).await;
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    /// EXT-7 witnesses W1–W6: the single capability funnel over legacy command
    /// ops (15/16/17/25) for schema 1.6 identity peers.
    /// EXPECT: granted peers keep the command surface; ungranted identity
    /// peers get status 3 + the exact cap message + the bounded bridge
    /// counter; ≤5 peers stay exempt with byte-stable handshakes; the funnel
    /// sits after the parse/access gates and before the handler (a denied op
    /// never registers); granted never exceeds requested & KNOWN.
    /// DETECTS: a removed gate (status 3 missing), a leaked gate (≤5 denied),
    /// a mis-mapped status, an un-incremented counter, reordered gates.
    #[tokio::test]
    async fn capability_gate_masks_legacy_command_ops_for_identity_peers() {
        // Bounded-wait discipline: every bridge response read in this test
        // fails fast (5s) instead of blocking forever on a desync.
        macro_rules! recv {
            ($f:expr, $r:expr) => {
                tokio::time::timeout(Duration::from_secs(5), $f.next($r))
                    .await
                    .expect("bounded bridge response wait exceeded")
                    .unwrap()
            };
        }
        let service = Arc::new(Service::new().unwrap());
        let path = directory("cap-gate");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        let mut next_id = 2u64;
        let mut next = || {
            next_id += 1;
            next_id - 1
        };
        let cmd = |id: u64, op: u8, name: &str| {
            let mut body = vec![1];
            u64(&mut body, id);
            body.push(op);
            body.extend(service.server_id());
            string(&mut body, name);
            body
        };
        let cap_message = |message: &str| {
            let mut want = Vec::new();
            string(&mut want, message);
            want
        };

        // W3: ≤5 peers are exempt — command ops succeed, handshake bytes stay
        // byte-stable (asserted by the pinned old-peer test), and op 35 still
        // hits its 1.6 floor (status 8) for old peers. connect_version
        // already consumed and asserted the handshake response.
        let (mut r5, mut w5, mut f5) = connect_version(&path, 5, "0.6.0").await;
        write(&mut w5, &cmd(next(), 15, "legacy")).await.unwrap();
        assert_eq!(&recv!(f5, &mut r5)[10..12], &[0, 0]);
        write(&mut w5, &cmd(next(), 17, "legacy")).await.unwrap();
        assert_eq!(&recv!(f5, &mut r5)[10..12], &[0, 0]);
        write(&mut w5, &cmd(next(), 16, "legacy")).await.unwrap();
        assert_eq!(&recv!(f5, &mut r5)[10..12], &[0, 0]);
        let mut op35 = vec![1];
        u64(&mut op35, 100);
        op35.push(35);
        op35.extend(service.server_id());
        write(&mut w5, &op35).await.unwrap();
        assert_eq!(&recv!(f5, &mut r5)[10..12], &[0, 8]);
        drop((r5, w5));

        // W1: a 1.6 peer that requested CAP_COMMAND_PROVIDE keeps the surface.
        let (mut r, mut w, mut f) =
            connect_identity(&path, "granted", "1.0.0", CAP_COMMAND_PROVIDE as u16).await;
        let hello_body = recv!(f, &mut r);
        assert_eq!(
            hello_body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0002))
        );
        write(&mut w, &cmd(next(), 15, "capok")).await.unwrap();
        assert_eq!(&recv!(f, &mut r)[10..12], &[0, 0]);
        // Positive trigger: the registration actually happened.
        assert!(service.invoke_command("capok").is_ok());
        write(&mut w, &cmd(next(), 17, "capok")).await.unwrap();
        assert_eq!(&recv!(f, &mut r)[10..12], &[0, 0]);
        write(&mut w, &cmd(next(), 16, "capok")).await.unwrap();
        assert_eq!(&recv!(f, &mut r)[10..12], &[0, 0]);

        // W2: an identity peer without CAP_COMMAND_PROVIDE is denied on every
        // legacy command op with status 3 + the exact bounded message, and the
        // funnel precedes the handler: nothing was registered.
        let (mut rg, mut wg, mut fg) =
            connect_identity(&path, "terrain-only", "1.0.0", CAP_TERRAIN_INTERCEPT as u16).await;
        let hello_body = recv!(fg, &mut rg);
        assert_eq!(
            hello_body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0001))
        );
        let world_handle = service.default_world().unwrap();
        for (op, body) in [
            (15u8, cmd(next(), 15, "nocap")),
            (16, cmd(next(), 16, "nocap")),
            (17, cmd(next(), 17, "nocap")),
        ] {
            write(&mut wg, &body).await.unwrap();
            let reply = recv!(fg, &mut rg);
            assert_eq!(&reply[10..12], &[0, 3], "op {op} must be capability-denied");
            assert_eq!(
                &reply[12..],
                &cap_message("extension capability not granted")[..],
                "op {op} must carry the exact cap-denial message"
            );
        }
        let mut arena = vec![1];
        u64(&mut arena, next());
        arena.push(25);
        arena.extend(service.server_id());
        string(&mut arena, "nocap");
        world(&mut arena, world_handle);
        arena.extend([7u8; 16]);
        write(&mut wg, &arena).await.unwrap();
        let reply = recv!(fg, &mut rg);
        assert_eq!(&reply[10..12], &[0, 3], "op 25 must be capability-denied");
        assert_eq!(
            &reply[12..],
            &cap_message("extension capability not granted")[..]
        );
        // Positive trigger: the gate ran BEFORE the handler — the denied
        // literal never reached the command registry.
        assert_eq!(
            service.invoke_command("nocap"),
            Err(ControlError::InvalidRequest)
        );

        // W5 ordering: the request-shape (parse) gate precedes the cap funnel,
        // so a malformed command frame from an ungranted peer is status 1.
        let mut malformed = vec![1];
        u64(&mut malformed, next());
        malformed.push(15);
        malformed.extend(service.server_id());
        malformed.extend([0, 5]); // declared 5-byte name, only 3 sent
        malformed.extend(*b"abc");
        write(&mut wg, &malformed).await.unwrap();
        assert_eq!(&recv!(fg, &mut rg)[10..12], &[0, 1]);

        // W6 matrix: granted is exactly requested & KNOWN for every bit class,
        // and ungranted rows are denied while granted rows succeed.
        let mut denials = 4u64; // the three ops + arena above
        for (requested, granted, expect_denied, tag) in [
            (0x0000u16, 0x0000u16, true, "m_none"),
            (0x0001, 0x0001, true, "m_terrain"),
            (0x0002, 0x0002, false, "m_command"),
            (0x0003, 0x0003, false, "m_both"),
            (0xfffc, 0x0000, true, "m_unknown"),
            (0xffff, 0x0003, false, "m_max"),
        ] {
            let (mut rm, mut wm, mut fm) =
                connect_identity(&path, "matrix", "1.0.0", requested).await;
            let hello_body = recv!(fm, &mut rm);
            assert_eq!(
                hello_body,
                expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(granted)),
                "requested {requested:#06x} must grant exactly {granted:#06x}"
            );
            write(&mut wm, &cmd(next(), 15, tag)).await.unwrap();
            let reply = recv!(fm, &mut rm);
            if expect_denied {
                assert_eq!(&reply[10..12], &[0, 3], "requested {requested:#06x}");
                denials += 1;
            } else {
                assert_eq!(&reply[10..12], &[0, 0], "requested {requested:#06x}");
                write(&mut wm, &cmd(next(), 16, tag)).await.unwrap();
                assert_eq!(&recv!(fm, &mut rm)[10..12], &[0, 0]);
            }
            drop((rm, wm));
        }

        // W2 counter leg: op 35 exposes the bridge-local bounded count
        // (u64) exactly; denied ops are the only source. Fresh frame:
        // correlations are strictly increasing per connection.
        let mut counter = vec![1];
        u64(&mut counter, next());
        counter.push(35);
        counter.extend(service.server_id());
        write(&mut w, &counter).await.unwrap();
        let body = recv!(f, &mut r);
        assert_eq!(&body[10..12], &[0, 0]);
        let mut p = Reader(&body[12..]);
        assert_eq!(p.u64().unwrap(), denials);
        p.end().unwrap();

        // W5 ordering: the access gate precedes the cap funnel — an observe
        // peer WITHOUT CAP_COMMAND_PROVIDE gets "control grant required"
        // (the access gate fires first; a cap-first funnel would answer with
        // the cap message and bump the counter), so the cap counter stays 0.
        let observe_path = directory("cap-observe");
        let observe = Bridge::start(Arc::clone(&service), &observe_path, Access::Observe).unwrap();
        let (mut ro, mut wo, mut fo) = connect_identity(
            &observe_path,
            "observer",
            "1.0.0",
            CAP_TERRAIN_INTERCEPT as u16,
        )
        .await;
        let hello_body = recv!(fo, &mut ro);
        assert_eq!(
            hello_body,
            expected_handshake(&service.server_id(), 6, "0.8.0", false, Some(0x0001))
        );
        let mut register = vec![1];
        u64(&mut register, 2);
        register.push(15);
        register.extend(service.server_id());
        string(&mut register, "observed");
        write(&mut wo, &register).await.unwrap();
        let reply = recv!(fo, &mut ro);
        assert_eq!(&reply[10..12], &[0, 3]);
        assert_eq!(
            &reply[12..],
            &cap_message("control grant required")[..],
            "the access gate must fire before the cap funnel"
        );
        let mut counter = vec![1];
        u64(&mut counter, 3);
        counter.push(35);
        counter.extend(service.server_id());
        write(&mut wo, &counter).await.unwrap();
        let body = recv!(fo, &mut ro);
        assert_eq!(&body[10..12], &[0, 0]);
        let mut p = Reader(&body[12..]);
        assert_eq!(
            p.u64().unwrap(),
            0,
            "access-gated denials are not cap denials"
        );
        p.end().unwrap();

        drop((r, w));
        drop((rg, wg));
        drop((ro, wo));
        bridge.shutdown().await.unwrap();
        observe.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn op_34_extension_diagnostics_gate_control_observe_and_denial_remap() {
        let service = Arc::new(Service::new().unwrap());
        let control_path = directory("diag-control");
        let observe_path = directory("diag-observe");
        let control = Bridge::start(Arc::clone(&service), &control_path, Access::Control).unwrap();
        let observe = Bridge::start(Arc::clone(&service), &observe_path, Access::Observe).unwrap();
        let world_handle = service.default_world().unwrap();
        let rewriter = Arc::new(DiagnosticsProbe {
            manifest: diag_manifest("rewriter"),
            deny: false,
            rewrite: Some(vec![([9, 62, 8], Material::Stone)]),
        });
        let denier = Arc::new(DiagnosticsProbe {
            manifest: diag_manifest("denier"),
            deny: true,
            rewrite: None,
        });
        let rewriter_id = service
            .register_terrain_provider(
                diag_manifest("rewriter"),
                Arc::clone(&rewriter) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let denier_id = service
            .register_terrain_provider(
                diag_manifest("denier"),
                Arc::clone(&denier) as Arc<dyn TerrainProvider>,
            )
            .unwrap();

        // Schema gate: op 34 before 1.6 is UnsupportedFeature (status 8).
        let (mut r5, mut w5, mut f5) = connect_version(&control_path, 5, "0.6.0").await;
        let mut op34 = vec![1];
        u64(&mut op34, 2);
        op34.push(34);
        op34.extend(service.server_id());
        write(&mut w5, &op34).await.unwrap();
        assert_eq!(&f5.next(&mut r5).await.unwrap()[10..12], &[0, 8]);
        drop((r5, w5));

        // Control peer: a provider-denied edit maps ExtensionDenied to 3.
        let (mut r, mut w, mut f) = connect_identity(&control_path, "probe", "1.0.0", 1).await;
        let hello_body = f.next(&mut r).await.unwrap();
        assert_eq!(
            hello_body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0001))
        );
        let read_entry = |p: &mut Reader<'_>, seq: u64, ext: u64, outcome: u8, detail: &str| {
            assert_eq!(p.u64().unwrap(), seq);
            assert_eq!(p.u64().unwrap(), ext);
            assert_eq!(p.u64().unwrap(), world_handle.id.0);
            assert_eq!(p.u64().unwrap(), world_handle.generation);
            assert_eq!(p.u8().unwrap(), 0);
            assert_eq!(p.u8().unwrap(), outcome);
            if outcome == 2 {
                assert_eq!(p.u64().unwrap(), 1);
            }
            assert_eq!(p.string(128).unwrap(), detail);
        };
        let mut edit = vec![1];
        u64(&mut edit, 2);
        edit.push(8);
        edit.extend(service.server_id());
        world(&mut edit, world_handle);
        u16(&mut edit, 1);
        edit.extend(0i32.to_be_bytes());
        edit.extend(62i32.to_be_bytes());
        edit.extend(0i32.to_be_bytes());
        edit.push(1);
        write(&mut w, &edit).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 3]);

        // Op 34 on the control peer: counters + audit entries round-trip.
        let mut query = vec![1];
        u64(&mut query, 3);
        query.push(34);
        query.extend(service.server_id());
        write(&mut w, &query).await.unwrap();
        let body = f.next(&mut r).await.unwrap();
        assert_eq!(&body[10..12], &[0, 0]);
        let mut p = Reader(&body[12..]);
        assert_eq!(p.u64().unwrap(), 2);
        assert_eq!(p.u64().unwrap(), 2);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u64().unwrap(), 1);
        assert_eq!(p.u64().unwrap(), 1);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u16().unwrap(), 2);
        // Entry 0: the rewriter ran before the denier (registration order).
        read_entry(&mut p, 1, rewriter_id.0, 2, "");
        // Entry 1: the denier cancelled the batch with its bounded reason.
        read_entry(&mut p, 2, denier_id.0, 1, "probe denial");
        p.end().unwrap();
        drop((r, w));

        // Observe peers may call op 34 (non-mutating); handshake byte-exact.
        let (mut ro, mut wo, mut fo) =
            connect_identity(&observe_path, "observer", "0.1.0", 0).await;
        let hello_body = fo.next(&mut ro).await.unwrap();
        assert_eq!(
            hello_body,
            expected_handshake(&service.server_id(), 6, "0.8.0", false, Some(0x0000))
        );
        let mut query = vec![1];
        u64(&mut query, 2);
        query.push(34);
        query.extend(service.server_id());
        write(&mut wo, &query).await.unwrap();
        let body = fo.next(&mut ro).await.unwrap();
        assert_eq!(&body[10..12], &[0, 0]);
        let mut p = Reader(&body[12..]);
        assert_eq!(p.u64().unwrap(), 2);
        assert_eq!(p.u64().unwrap(), 2);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u64().unwrap(), 1);
        assert_eq!(p.u64().unwrap(), 1);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u16().unwrap(), 2);
        read_entry(&mut p, 1, rewriter_id.0, 2, "");
        read_entry(&mut p, 2, denier_id.0, 1, "probe denial");
        p.end().unwrap();
        drop((ro, wo));

        control.shutdown().await.unwrap();
        observe.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn op_34_audit_ring_is_bounded_over_the_wire() {
        let service = Arc::new(Service::new().unwrap());
        let path = directory("diag-bounded");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        let world_handle = service.default_world().unwrap();
        let allow = Arc::new(DiagnosticsProbe {
            manifest: diag_manifest("allow"),
            deny: false,
            rewrite: None,
        });
        service
            .register_terrain_provider(
                diag_manifest("allow"),
                Arc::clone(&allow) as Arc<dyn TerrainProvider>,
            )
            .unwrap();

        // 130 admitted edits overflow the 128-entry ring; the wire exposes
        // exactly the bounded newest window with fresh sequence numbers.
        let (mut r, mut w, mut f) = connect_identity(&path, "probe", "1.0.0", 1).await;
        let hello_body = f.next(&mut r).await.unwrap();
        assert_eq!(
            hello_body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0001))
        );
        for id in 2..=131u64 {
            let mut edit = vec![1];
            u64(&mut edit, id);
            edit.push(8);
            edit.extend(service.server_id());
            world(&mut edit, world_handle);
            u16(&mut edit, 1);
            edit.extend(0i32.to_be_bytes());
            edit.extend(62i32.to_be_bytes());
            edit.extend(0i32.to_be_bytes());
            edit.push(1);
            write(&mut w, &edit).await.unwrap();
            assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 0]);
        }
        let mut query = vec![1];
        u64(&mut query, 132);
        query.push(34);
        query.extend(service.server_id());
        write(&mut w, &query).await.unwrap();
        let body = f.next(&mut r).await.unwrap();
        assert_eq!(&body[10..12], &[0, 0]);
        let mut p = Reader(&body[12..]);
        assert_eq!(p.u64().unwrap(), 1);
        assert_eq!(p.u64().unwrap(), 130);
        assert_eq!(p.u64().unwrap(), 130);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u16().unwrap(), 128);
        // Oldest entries were dropped; the bounded newest window is exposed
        // oldest-first with fresh monotonic sequence numbers.
        for expected in 3..=130u64 {
            assert_eq!(p.u64().unwrap(), expected);
            assert_eq!(p.u64().unwrap(), 1);
            assert_eq!(p.u64().unwrap(), world_handle.id.0);
            assert_eq!(p.u64().unwrap(), world_handle.generation);
            assert_eq!(p.u8().unwrap(), 0);
            assert_eq!(p.u8().unwrap(), 0);
            assert_eq!(p.string(128).unwrap(), "");
        }
        p.end().unwrap();
        drop((r, w));
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn op_34_counter_slots_are_discriminating_and_all_outcomes_round_trip() {
        // F-1 closure: the denied/rewritten counter slots must DIFFER over
        // the wire (a slot swap is undetectable while they are equal), and
        // audit outcome codes 3 (CapabilitySkipped) and 4 (InvalidRewrite)
        // must round-trip alongside 1 (Denied) and 2 (Rewritten).
        let service = Arc::new(Service::new().unwrap());
        let path = directory("diag-f1");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        let world_handle = service.default_world().unwrap();
        let rewriter = Arc::new(DiagnosticsProbe {
            manifest: diag_manifest("rewriter"),
            deny: false,
            rewrite: Some(vec![([9, 62, 8], Material::Stone)]),
        });
        let invalid = Arc::new(DiagnosticsProbe {
            manifest: diag_manifest("invalid"),
            deny: false,
            rewrite: Some(Vec::new()),
        });
        let ungranted_manifest = {
            let mut m = diag_manifest("ungranted");
            m.capabilities = 0;
            m
        };
        let ungranted = Arc::new(DiagnosticsProbe {
            manifest: ungranted_manifest.clone(),
            deny: false,
            rewrite: None,
        });
        let denier = Arc::new(DiagnosticsProbe {
            manifest: diag_manifest("denier"),
            deny: true,
            rewrite: None,
        });
        // Registration order fixes consultation order: rewriter, invalid,
        // ungranted, denier.
        let rewriter_id = service
            .register_terrain_provider(
                diag_manifest("rewriter"),
                Arc::clone(&rewriter) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let invalid_id = service
            .register_terrain_provider(
                diag_manifest("invalid"),
                Arc::clone(&invalid) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let ungranted_id = service
            .register_terrain_provider(
                ungranted_manifest,
                Arc::clone(&ungranted) as Arc<dyn TerrainProvider>,
            )
            .unwrap();
        let denier_id = service
            .register_terrain_provider(
                diag_manifest("denier"),
                Arc::clone(&denier) as Arc<dyn TerrainProvider>,
            )
            .unwrap();

        let (mut r, mut w, mut f) = connect_identity(&path, "probe", "1.0.0", 1).await;
        let hello_body = f.next(&mut r).await.unwrap();
        assert_eq!(
            hello_body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0001))
        );
        // Edit 1: all four outcomes fire; the denier cancels the batch.
        let mut edit = vec![1];
        u64(&mut edit, 2);
        edit.push(8);
        edit.extend(service.server_id());
        world(&mut edit, world_handle);
        u16(&mut edit, 1);
        edit.extend(0i32.to_be_bytes());
        edit.extend(62i32.to_be_bytes());
        edit.extend(0i32.to_be_bytes());
        edit.push(1);
        write(&mut w, &edit).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 3]);
        // Revoke the denier so edit 2 reaches the registry without the
        // cancel: denied stays 1 while rewritten/capability/invalid each
        // grow to 2 — the slots are now discriminating.
        service.unregister_terrain_provider(denier_id).unwrap();
        let mut edit = vec![1];
        u64(&mut edit, 3);
        edit.push(8);
        edit.extend(service.server_id());
        world(&mut edit, world_handle);
        u16(&mut edit, 1);
        edit.extend(0i32.to_be_bytes());
        edit.extend(62i32.to_be_bytes());
        edit.extend(0i32.to_be_bytes());
        edit.push(1);
        write(&mut w, &edit).await.unwrap();
        assert_eq!(&f.next(&mut r).await.unwrap()[10..12], &[0, 0]);

        let mut query = vec![1];
        u64(&mut query, 4);
        query.push(34);
        query.extend(service.server_id());
        write(&mut w, &query).await.unwrap();
        let body = f.next(&mut r).await.unwrap();
        assert_eq!(&body[10..12], &[0, 0]);
        let mut p = Reader(&body[12..]);
        // providers (denier revoked), then counters in ExtensionCounters
        // declaration order: consulted, allowed, denied, rewritten,
        // capability_skipped, invalid_rewrite.
        assert_eq!(p.u64().unwrap(), 3);
        assert_eq!(p.u64().unwrap(), 7);
        assert_eq!(p.u64().unwrap(), 0);
        assert_eq!(p.u64().unwrap(), 1); // denied slot — swap mutant fails here
        assert_eq!(p.u64().unwrap(), 2); // rewritten slot — swap mutant fails here
        assert_eq!(p.u64().unwrap(), 2);
        assert_eq!(p.u64().unwrap(), 2);
        assert_eq!(p.u16().unwrap(), 7);
        let invalid_detail = "rewrite batch empty or exceeds MAX_PROVIDER_EDITS";
        let read_entry = |p: &mut Reader<'_>, seq: u64, ext: u64, outcome: u8, detail: &str| {
            assert_eq!(p.u64().unwrap(), seq);
            assert_eq!(p.u64().unwrap(), ext);
            assert_eq!(p.u64().unwrap(), world_handle.id.0);
            assert_eq!(p.u64().unwrap(), world_handle.generation);
            assert_eq!(p.u8().unwrap(), 0);
            assert_eq!(p.u8().unwrap(), outcome);
            if outcome == 2 {
                assert_eq!(p.u64().unwrap(), 1);
            }
            assert_eq!(p.string(128).unwrap(), detail);
        };
        // Consultation order: rewriter (2), invalid (4), ungranted (3),
        // denier (1) for edit 1; the same three for edit 2 (denier revoked).
        read_entry(&mut p, 1, rewriter_id.0, 2, "");
        read_entry(&mut p, 2, invalid_id.0, 4, invalid_detail);
        read_entry(&mut p, 3, ungranted_id.0, 3, "");
        read_entry(&mut p, 4, denier_id.0, 1, "probe denial");
        read_entry(&mut p, 5, rewriter_id.0, 2, "");
        read_entry(&mut p, 6, invalid_id.0, 4, invalid_detail);
        read_entry(&mut p, 7, ungranted_id.0, 3, "");
        p.end().unwrap();
        drop((r, w));
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    #[tokio::test]
    async fn schema_1_5_ops_require_1_5_and_preserve_1_4_compatibility() {
        let service = Arc::new(Service::new().unwrap());
        let path = directory("schema-1-5");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        let world_handle = service.default_world().unwrap();

        let mut set_time = vec![1];
        u64(&mut set_time, 10);
        set_time.push(30);
        set_time.extend(service.server_id());
        world(&mut set_time, world_handle);
        set_time.extend(13000i64.to_be_bytes());
        set_time.push(0);

        let (mut r4, mut w4, mut f4) = connect_version(&path, 4, "0.5.0").await;
        write(&mut w4, &set_time).await.unwrap();
        assert_eq!(&f4.next(&mut r4).await.unwrap()[10..12], &[0, 8]);
        drop((r4, w4));

        let (mut r5, mut w5, mut f5) = connect_version(&path, 5, "0.6.0").await;
        write(&mut w5, &set_time).await.unwrap();
        assert_eq!(&f5.next(&mut r5).await.unwrap()[10..12], &[0, 0]);

        let mut set_sb = vec![1];
        u64(&mut set_sb, 11);
        set_sb.push(28);
        set_sb.extend(service.server_id());
        world(&mut set_sb, world_handle);
        string(&mut set_sb, "Test");
        u16(&mut set_sb, 1);
        string(&mut set_sb, "Row");
        set_sb.extend(42i32.to_be_bytes());
        write(&mut w5, &set_sb).await.unwrap();
        assert_eq!(&f5.next(&mut r5).await.unwrap()[10..12], &[0, 0]);

        let mut set_bb = vec![1];
        u64(&mut set_bb, 12);
        set_bb.push(29);
        set_bb.extend(service.server_id());
        world(&mut set_bb, world_handle);
        string(&mut set_bb, "boss");
        string(&mut set_bb, "Boss");
        set_bb.extend(0.5f32.to_be_bytes());
        set_bb.extend(2i32.to_be_bytes());
        set_bb.extend(0i32.to_be_bytes());
        set_bb.push(0);
        write(&mut w5, &set_bb).await.unwrap();
        assert_eq!(&f5.next(&mut r5).await.unwrap()[10..12], &[0, 0]);

        drop((r5, w5));
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }

    /// EXT-6h: exact expected minor-7 handshake response bytes. The SDK
    /// string is a literal (per the per-minor convention) and the granted
    /// field is the widened u32, so the golden bytes are asserted
    /// independently of the implementation's version match.
    fn expected_handshake7(server_id: &[u8; 16], control: bool, granted: u32) -> Vec<u8> {
        let mut out = vec![2];
        u64(&mut out, 1);
        out.push(0);
        u16(&mut out, 0);
        out.extend(server_id);
        u16(&mut out, 1);
        u16(&mut out, 7);
        string(&mut out, "0.9.0");
        out.push(u8::from(control));
        u32(&mut out, granted);
        out
    }
    async fn handshake_raw_minor7(path: &Path, name: &str, version: &str, caps: u32) -> Vec<u8> {
        let socket = UnixStream::connect(path.join("socket")).await.unwrap();
        let (mut r, mut w) = socket.into_split();
        let mut hello = vec![1];
        u64(&mut hello, 1);
        hello.push(0);
        u16(&mut hello, 1);
        u16(&mut hello, 7);
        hello.extend(std::fs::read(path.join("token")).unwrap());
        string(&mut hello, name);
        string(&mut hello, version);
        u32(&mut hello, caps);
        write(&mut w, &hello).await.unwrap();
        let mut f = Frames::default();
        f.next(&mut r).await.unwrap()
    }
    async fn connect_identity7(
        path: &Path,
        name: &str,
        version: &str,
        caps: u32,
    ) -> (
        tokio::net::unix::OwnedReadHalf,
        tokio::net::unix::OwnedWriteHalf,
        Frames,
    ) {
        let socket = UnixStream::connect(path.join("socket")).await.unwrap();
        let (r, mut w) = socket.into_split();
        let mut hello = vec![1];
        u64(&mut hello, 1);
        hello.push(0);
        u16(&mut hello, 1);
        u16(&mut hello, 7);
        hello.extend(std::fs::read(path.join("token")).unwrap());
        string(&mut hello, name);
        string(&mut hello, version);
        u32(&mut hello, caps);
        write(&mut w, &hello).await.unwrap();
        (r, w, Frames::default())
    }
    /// A malformed minor-7 identity must close the peer with no response:
    /// kind 0 = missing identity block, 1 = over-bounded name, 2 =
    /// over-bounded version, 3 = trailing bytes after the caps field.
    async fn identity7_handshake_fails(
        path: &Path,
        kind: u8,
        name: &str,
        version: &str,
        caps: u32,
    ) {
        let socket = UnixStream::connect(path.join("socket")).await.unwrap();
        let (mut r, mut w) = socket.into_split();
        let mut hello = vec![1];
        u64(&mut hello, 1);
        hello.push(0);
        u16(&mut hello, 1);
        u16(&mut hello, 7);
        hello.extend(std::fs::read(path.join("token")).unwrap());
        if kind != 0 {
            string(&mut hello, name);
            string(&mut hello, version);
            u32(&mut hello, caps);
            if kind == 3 {
                hello.extend([0xAA]);
            }
        }
        write(&mut w, &hello).await.unwrap();
        let mut f = Frames::default();
        assert!(
            tokio::time::timeout(Duration::from_secs(2), f.next(&mut r))
                .await
                .unwrap()
                .is_err(),
            "malformed minor-7 identity (kind {kind}) must close the peer"
        );
    }
    /// CONTRACT: M2C_BRIDGE_CONTRACT EXT-6h (schema 1.7): minor 7 widens the
    /// requested/granted capability fields to u32 so the fork bits 2..18
    /// (F1..F16, F10b) fit; the operator grant policy is
    /// granted = requested & known & operator-allowed, with the default
    /// allowlist empty (fork bits denied unless explicitly allowed — fail
    /// closed). Minors 0-6 keep their exact historical bytes (pinned by
    /// old_peer_handshake_bytes_are_stable_for_minors_0_to_5 and the
    /// schema-1.6 tests, unchanged here).
    /// EXPECT: golden handshake bytes per (policy, request); the u16-overflow
    /// bits F15/F16/F10b granted only via the operator allowlist; unknown
    /// bits (>= 19) never granted; base bits 0/1 never operator-gated; minor
    /// 7 answers "0.9.0"; minor 8 is rejected with status 2.
    /// DETECTS: u16 truncation of fork bits, a missing operator gate, a
    /// granted mask exceeding the request, a wrong API-version string.
    #[tokio::test]
    async fn minor_7_handshake_golden_bytes_and_operator_policy() {
        let service = Arc::new(Service::new().unwrap());
        // Default operator policy: every fork bit is denied.
        let path = directory("minor7-default");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        // All bits requested: only base bits 0/1 survive (forks + unknown denied).
        let body = handshake_raw_minor7(&path, "probe", "1.0.0", u32::MAX).await;
        assert_eq!(
            body,
            expected_handshake7(&service.server_id(), true, 0x0000_0003),
            "u32::MAX request must grant exactly the base bits under the default policy"
        );
        // Fork-only requests — including the u16-incompatible bits F15/F16/F10b
        // — grant nothing under the default policy.
        for caps in [
            CAP_FORK_F10B,
            CAP_FORK_F15 | CAP_FORK_F16 | CAP_FORK_F10B,
            CAP_FORK_F1,
        ] {
            let body = handshake_raw_minor7(&path, "probe", "1.0.0", caps).await;
            assert_eq!(
                body,
                expected_handshake7(&service.server_id(), true, 0),
                "fork bits {caps:#010x} must be denied by the default operator policy"
            );
        }
        // Base + fork request: only the base bit is granted (grant <= request).
        let body =
            handshake_raw_minor7(&path, "probe", "1.0.0", CAP_COMMAND_PROVIDE | CAP_FORK_F13).await;
        assert_eq!(
            body,
            expected_handshake7(&service.server_id(), true, 0x0000_0002)
        );
        // Bits above the known mask (19 and 31) are never granted.
        let body = handshake_raw_minor7(&path, "probe", "1.0.0", (1 << 19) | (1 << 31)).await;
        assert_eq!(
            body,
            expected_handshake7(&service.server_id(), true, 0),
            "unknown bits above 18 must never be granted"
        );
        // Minor 8 exceeds the schema ceiling: status 2.
        let body = handshake_raw(&path, 8).await;
        assert_eq!(
            &body[10..12],
            &[0, 2],
            "minor 8 must be rejected with status 2"
        );
        bridge.shutdown().await.unwrap();

        // Explicit operator allowlist: only F10b (bit 18).
        let allow_path = directory("minor7-allow");
        let allow = Bridge::start_with_fork_allow(
            Arc::clone(&service),
            &allow_path,
            Access::Control,
            CAP_FORK_F10B,
        )
        .unwrap();
        // F10b alone: granted — bit 18 on the u32 wire field (the witness for
        // the bits that do not fit u16).
        let body = handshake_raw_minor7(&allow_path, "probe", "1.0.0", CAP_FORK_F10B).await;
        assert_eq!(
            body,
            expected_handshake7(&service.server_id(), true, 0x0004_0000)
        );
        // F10b + F15: F15 is not in the allowlist, so it stays denied.
        let body =
            handshake_raw_minor7(&allow_path, "probe", "1.0.0", CAP_FORK_F10B | CAP_FORK_F15).await;
        assert_eq!(
            body,
            expected_handshake7(&service.server_id(), true, 0x0004_0000),
            "fork bits outside the operator allowlist must stay denied"
        );
        // All bits: base + the allowed fork only; unknown bits still never.
        let body = handshake_raw_minor7(&allow_path, "probe", "1.0.0", u32::MAX).await;
        assert_eq!(
            body,
            expected_handshake7(&service.server_id(), true, 0x0004_0003)
        );
        allow.shutdown().await.unwrap();

        // Observe access: the control byte stays the only grant difference.
        let obs_path = directory("minor7-observe");
        let obs = Bridge::start(Arc::clone(&service), &obs_path, Access::Observe).unwrap();
        let body = handshake_raw_minor7(&obs_path, "probe", "1.0.0", CAP_COMMAND_PROVIDE).await;
        assert_eq!(
            body,
            expected_handshake7(&service.server_id(), false, 0x0000_0002)
        );
        obs.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    /// CONTRACT: the minor-7 identity block is bounded exactly like minor 6
    /// (MAX_NAME_LEN/MAX_VERSION_LEN, strict end-of-frame). EXPECT: a missing
    /// identity, an over-bounded name/version or trailing bytes close the peer
    /// without a response frame. DETECTS: a dropped bound, a lenient tail.
    #[tokio::test]
    async fn minor_7_identity_malformed_closes() {
        let service = Arc::new(Service::new().unwrap());
        let path = directory("minor7-malformed");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        identity7_handshake_fails(&path, 0, "", "", 0).await;
        identity7_handshake_fails(&path, 1, &"n".repeat(MAX_NAME_LEN + 1), "1", 0).await;
        identity7_handshake_fails(&path, 2, "n", &"v".repeat(MAX_VERSION_LEN + 1), 0).await;
        identity7_handshake_fails(&path, 3, "n", "1", 0).await;
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    /// CONTRACT: EXT-7 D3/D5 + EXT-6h — minor-7 identity peers are gated on
    /// the legacy command ops (15/16/17/25) exactly like minor 6, with the
    /// wider u32 mask; op 35 exposes the bridge-local bounded counter with the
    /// wider granted mask in the diagnostic log. The funnel sits after the
    /// parse/access gates and before the handler (a denied op never
    /// registers). Old minors keep their gating: covered unchanged by
    /// capability_gate_masks_legacy_command_ops_for_identity_peers.
    /// EXPECT: fork-only peers denied with status 3 + the exact message and
    /// nothing registered; command-capable peers keep the surface (positive
    /// trigger: the literal invokes); the counter is exact and per-bridge.
    /// DETECTS: a removed/leaked gate for minor 7, an un-incremented counter,
    /// a shared (non bridge-local) counter, a handler reached by a denied op.
    #[tokio::test]
    async fn minor_7_capability_gate_and_op35_wider_mask() {
        // Bounded-wait discipline: every bridge response read fails fast (5s).
        macro_rules! recv {
            ($f:expr, $r:expr) => {
                tokio::time::timeout(Duration::from_secs(5), $f.next($r))
                    .await
                    .expect("bounded bridge response wait exceeded")
                    .unwrap()
            };
        }
        let service = Arc::new(Service::new().unwrap());
        let path = directory("minor7-gate");
        let bridge = Bridge::start(Arc::clone(&service), &path, Access::Control).unwrap();
        let world_handle = service.default_world().unwrap();
        let mut next_id = 2u64;
        let mut next = || {
            next_id += 1;
            next_id - 1
        };
        let cmd = |id: u64, op: u8, name: &str| {
            let mut body = vec![1];
            u64(&mut body, id);
            body.push(op);
            body.extend(service.server_id());
            string(&mut body, name);
            body
        };
        let cap_message = |message: &str| {
            let mut want = Vec::new();
            string(&mut want, message);
            want
        };

        // Fork-only peer (granted 0 under the default policy): every legacy
        // command op is denied, and the funnel precedes the handler.
        let (mut r, mut w, mut f) =
            connect_identity7(&path, "forkonly", "1.0.0", CAP_FORK_F10B).await;
        let hello_body = recv!(f, &mut r);
        assert_eq!(
            hello_body,
            expected_handshake7(&service.server_id(), true, 0)
        );
        for (op, body) in [
            (15u8, cmd(next(), 15, "forkdenied")),
            (16, cmd(next(), 16, "forkdenied")),
            (17, cmd(next(), 17, "forkdenied")),
        ] {
            write(&mut w, &body).await.unwrap();
            let reply = recv!(f, &mut r);
            assert_eq!(&reply[10..12], &[0, 3], "op {op} must be capability-denied");
            assert_eq!(
                &reply[12..],
                &cap_message("extension capability not granted")[..],
                "op {op} must carry the exact cap-denial message"
            );
        }
        let mut arena = vec![1];
        u64(&mut arena, next());
        arena.push(25);
        arena.extend(service.server_id());
        string(&mut arena, "forkdenied");
        world(&mut arena, world_handle);
        arena.extend([7u8; 16]);
        write(&mut w, &arena).await.unwrap();
        let reply = recv!(f, &mut r);
        assert_eq!(&reply[10..12], &[0, 3], "op 25 must be capability-denied");
        // Positive trigger: the denied literal never reached the registry.
        assert_eq!(
            service.invoke_command("forkdenied"),
            Err(ControlError::InvalidRequest)
        );
        // op 35 exposes the exact bridge-local counter (four denials so far).
        let mut counter = vec![1];
        u64(&mut counter, next());
        counter.push(35);
        counter.extend(service.server_id());
        write(&mut w, &counter).await.unwrap();
        let body = recv!(f, &mut r);
        assert_eq!(&body[10..12], &[0, 0]);
        let mut p = Reader(&body[12..]);
        assert_eq!(p.u64().unwrap(), 4);
        p.end().unwrap();
        drop((r, w));

        // Command-capable minor-7 peer keeps the surface (positive trigger).
        let (mut r2, mut w2, mut f2) =
            connect_identity7(&path, "cmd", "1.0.0", CAP_COMMAND_PROVIDE).await;
        let hello_body = recv!(f2, &mut r2);
        assert_eq!(
            hello_body,
            expected_handshake7(&service.server_id(), true, 0x0000_0002)
        );
        write(&mut w2, &cmd(next(), 15, "m7ok")).await.unwrap();
        assert_eq!(&recv!(f2, &mut r2)[10..12], &[0, 0]);
        assert!(service.invoke_command("m7ok").is_ok());
        drop((r2, w2));

        // Allowlisted bridge: F10b granted (the u32 wire field) but no command
        // bit → op 15 denied; the fresh bridge's counter starts at zero.
        let allow_path = directory("minor7-gate-allow");
        let allow = Bridge::start_with_fork_allow(
            Arc::clone(&service),
            &allow_path,
            Access::Control,
            CAP_FORK_F10B,
        )
        .unwrap();
        let (mut r3, mut w3, mut f3) =
            connect_identity7(&allow_path, "forkallow", "1.0.0", CAP_FORK_F10B).await;
        let hello_body = recv!(f3, &mut r3);
        assert_eq!(
            hello_body,
            expected_handshake7(&service.server_id(), true, 0x0004_0000)
        );
        // Correlations are strictly increasing PER connection: this fresh
        // connection's hello took id 1, so its op-15 takes id 2 and op 35
        // takes id 3 (the shared `next` counter belongs to earlier
        // connections and must not leak into this one).
        let mut id3 = 2u64;
        write(&mut w3, &cmd(id3, 15, "allowdenied")).await.unwrap();
        let reply = recv!(f3, &mut r3);
        assert_eq!(&reply[10..12], &[0, 3]);
        id3 += 1;
        let mut counter = vec![1];
        u64(&mut counter, id3);
        counter.push(35);
        counter.extend(service.server_id());
        write(&mut w3, &counter).await.unwrap();
        let body = recv!(f3, &mut r3);
        assert_eq!(&body[10..12], &[0, 0]);
        let mut p = Reader(&body[12..]);
        assert_eq!(
            p.u64().unwrap(),
            1,
            "the allowlisted bridge keeps its own bridge-local counter"
        );
        p.end().unwrap();
        drop((r3, w3));

        bridge.shutdown().await.unwrap();
        allow.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
    /// CONTRACT: the wire layout is additive-per-minor — one bridge serves a
    /// minor-6 peer (u16 granted field, "0.8.0") and a minor-7 peer (u32
    /// granted field, "0.9.0") with independent masks, and the minor-6 bytes
    /// stay byte-identical to the historical layout even with a non-empty
    /// operator fork allowlist (fork bits are unknown on minor 6).
    /// EXPECT: both handshakes succeed on the same bridge with their exact
    /// golden bytes. DETECTS: a layout leak between minors, an allowlist
    /// widening the minor-6 known mask, a shared version string.
    #[tokio::test]
    async fn minor_7_and_minor_6_coexist_with_distinct_masks() {
        let service = Arc::new(Service::new().unwrap());
        let path = directory("minor7-coexist");
        let bridge = Bridge::start_with_fork_allow(
            Arc::clone(&service),
            &path,
            Access::Control,
            CAP_FORK_F1 | CAP_FORK_F10B,
        )
        .unwrap();
        // Minor 6 keeps the historical u16 field: only base bits are known.
        let body = handshake_raw_identity(&path, "six", "1.0.0", 0xFFFF).await;
        assert_eq!(
            body,
            expected_handshake(&service.server_id(), 6, "0.8.0", true, Some(0x0003)),
            "the minor-6 handshake must stay byte-identical with any operator allowlist"
        );
        // Minor 7 on the same bridge: the wider field with the allowlisted forks.
        let body = handshake_raw_minor7(&path, "seven", "1.0.0", CAP_FORK_F1 | CAP_FORK_F10B).await;
        assert_eq!(
            body,
            expected_handshake7(&service.server_id(), true, 0x0004_0004)
        );
        bridge.shutdown().await.unwrap();
        service.shutdown().await.unwrap();
    }
}
