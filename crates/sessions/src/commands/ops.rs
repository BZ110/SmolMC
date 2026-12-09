//! Operators and the online-player directory used by commands.
//!
//! VANILLA: `server/players/PlayerList.java` (`op`, `deop`, `isOp`,
//! `sendPlayerPermissionLevel`), `server/players/ServerOpList.java` /
//! `ServerOpListEntry.java` (`ops.json`: `uuid`, `name`, `level`,
//! `bypassesPlayerLimit`), `MinecraftServer.getProfilePermissions`
//! (an op entry's level, otherwise ALL) and `operatorUserPermissions`
//! (`op-permission-level`, default OWNERS = 4).
//!
//! Locking: one `Mutex` guards the op list and the online directory. It is
//! taken on join/leave, operator changes, selector resolution and admin
//! broadcasts, never on a connection's permission check: each connection
//! keeps its own level, updated through a `watch` channel, and the command
//! path reads that local copy.
use smolmc_protocol_777::text::{Click, Component, Hover};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, watch};

/// Live, lock-free state a connection publishes for selectors.
#[derive(Debug, Default)]
pub struct PlayerCell {
    pos: [AtomicU64; 3],
    rot: [AtomicU32; 2],
    pub world: AtomicU64,
    pub mode: AtomicU8,
    /// The player's team as published by the scoreboard
    /// (`scoreboard::word`): uid, options and rules; 0 without a team.
    pub team: AtomicU64,
    /// The client's address (`ServerPlayer.getIpAddress`), set once.
    pub address: std::sync::OnceLock<std::net::IpAddr>,
}

impl PlayerCell {
    pub fn set_pos(&self, pos: [f64; 3]) {
        for (cell, v) in self.pos.iter().zip(pos) {
            cell.store(v.to_bits(), Relaxed);
        }
    }
    pub fn pos(&self) -> [f64; 3] {
        std::array::from_fn(|i| f64::from_bits(self.pos[i].load(Relaxed)))
    }
    pub fn set_rot(&self, rot: [f32; 2]) {
        for (cell, v) in self.rot.iter().zip(rot) {
            cell.store(v.to_bits(), Relaxed);
        }
    }
    pub fn rot(&self) -> [f32; 2] {
        std::array::from_fn(|i| f32::from_bits(self.rot[i].load(Relaxed)))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpEntry {
    pub name: String,
    pub level: u8,
    pub bypasses_player_limit: bool,
}

struct Online {
    name: Arc<str>,
    entity: i32,
    cell: Arc<PlayerCell>,
    level: watch::Sender<u8>,
    chat: mpsc::Sender<Arc<[u8]>>,
}

/// A snapshot of one online player for command targeting.
#[derive(Clone, Debug)]
pub struct Target {
    pub uuid: [u8; 16],
    pub name: Arc<str>,
    pub entity: i32,
    pub cell: Arc<PlayerCell>,
}

impl Target {
    /// `Player.getDisplayName`: the name with `/tell` suggestion, entity
    /// hover and insertion (`Player.decorateDisplayNameComponent`).
    pub fn display_name(&self) -> Component {
        display_name(&self.name, self.uuid)
    }
}

pub fn display_name(name: &str, uuid: [u8; 16]) -> Component {
    Component::literal(name.to_owned())
        .click(Click::SuggestCommand(format!("/tell {name} ").into()))
        .hover(Hover::ShowEntity {
            id: "minecraft:player".into(),
            uuid,
            name: Some(Box::new(Component::literal(name.to_owned()))),
        })
        .insertion(name.to_owned())
}

#[derive(Default)]
struct State {
    ops: HashMap<[u8; 16], OpEntry>,
    online: HashMap<[u8; 16], Online>,
}

pub struct Operators {
    state: Mutex<State>,
    /// `op-permission-level`: the level `/op` and [`Operators::grant`]
    /// without an explicit level give.
    pub default_level: AtomicU8,
    path: Mutex<Option<PathBuf>>,
    /// Number of operator entries, kept with the list so lock-free readers
    /// (`isUnderSpawnProtection`'s empty-list check) need no lock.
    count: AtomicUsize,
}

impl Default for Operators {
    fn default() -> Self {
        Self {
            state: Mutex::new(State::default()),
            default_level: AtomicU8::new(4),
            path: Mutex::new(None),
            count: AtomicUsize::new(0),
        }
    }
}

/// A connection's registration; dropping it leaves the directory.
pub struct Session {
    ops: Arc<Operators>,
    uuid: [u8; 16],
    pub level: watch::Receiver<u8>,
    pub chat: mpsc::Receiver<Arc<[u8]>>,
    pub cell: Arc<PlayerCell>,
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut s = self.ops.state.lock().unwrap();
        if s.online
            .get(&self.uuid)
            .is_some_and(|o| o.cell.ptr_eq(&self.cell))
        {
            s.online.remove(&self.uuid);
        }
    }
}

trait PtrEq {
    fn ptr_eq(&self, other: &Self) -> bool;
}
impl PtrEq for Arc<PlayerCell> {
    fn ptr_eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(self, other)
    }
}

/// Offline-mode UUID string form (`UUID.toString`).
pub fn uuid_string(u: [u8; 16]) -> String {
    let h: String = u.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

impl Operators {
    /// Loads `ops.json` (vanilla format) and keeps it updated on every
    /// change. A missing file starts an empty list.
    pub fn load(&self, path: PathBuf) -> std::io::Result<()> {
        let mut entries = HashMap::new();
        match std::fs::read(&path) {
            Ok(bytes) => {
                let json: serde_json::Value = serde_json::from_slice(&bytes)
                    .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
                for e in json.as_array().into_iter().flatten() {
                    let uuid = e
                        .get("uuid")
                        .and_then(|v| v.as_str())
                        .and_then(super::selector::parse_uuid);
                    let name = e.get("name").and_then(|v| v.as_str());
                    if let (Some(uuid), Some(name)) = (uuid, name) {
                        let level = e
                            .get("level")
                            .and_then(|v| v.as_u64())
                            .map_or(self.default_level.load(Relaxed), |l| l.min(4) as u8);
                        let bypass = e
                            .get("bypassesPlayerLimit")
                            .and_then(|v| v.as_bool())
                            .unwrap_or(false);
                        entries.insert(
                            uuid,
                            OpEntry {
                                name: name.to_owned(),
                                level,
                                bypasses_player_limit: bypass,
                            },
                        );
                    }
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        self.count.store(entries.len(), Relaxed);
        self.state.lock().unwrap().ops = entries;
        *self.path.lock().unwrap() = Some(path);
        Ok(())
    }

    fn save(&self, s: &State) {
        let Some(path) = self.path.lock().unwrap().clone() else {
            return;
        };
        let mut list: Vec<_> = s.ops.iter().collect();
        list.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        let json = serde_json::Value::Array(
            list.into_iter()
                .map(|(uuid, e)| {
                    serde_json::json!({
                        "uuid": uuid_string(*uuid),
                        "name": e.name,
                        "level": e.level,
                        "bypassesPlayerLimit": e.bypasses_player_limit,
                    })
                })
                .collect(),
        );
        let text = serde_json::to_string_pretty(&json).unwrap_or_default();
        let tmp = path.with_extension("json.tmp");
        if std::fs::write(&tmp, text)
            .and_then(|_| std::fs::rename(&tmp, &path))
            .is_err()
        {
            eprintln!("event=ops_save_failed path={}", path.display());
        }
    }

    /// `MinecraftServer.getProfilePermissions` level.
    pub fn level_of(&self, uuid: [u8; 16]) -> u8 {
        self.state
            .lock()
            .unwrap()
            .ops
            .get(&uuid)
            .map_or(0, |e| e.level)
    }

    pub fn is_op(&self, uuid: [u8; 16]) -> bool {
        self.state.lock().unwrap().ops.contains_key(&uuid)
    }

    /// Number of operator entries (`ServerOpList.isEmpty`), lock-free.
    pub fn count(&self) -> usize {
        self.count.load(Relaxed)
    }

    /// `ServerOpList.canBypassPlayerLimit`: the entry's
    /// `bypassesPlayerLimit`.
    pub fn can_bypass_player_limit(&self, uuid: [u8; 16]) -> bool {
        self.state
            .lock()
            .unwrap()
            .ops
            .get(&uuid)
            .is_some_and(|e| e.bypasses_player_limit)
    }

    pub fn entries(&self) -> Vec<([u8; 16], OpEntry)> {
        let s = self.state.lock().unwrap();
        s.ops.iter().map(|(u, e)| (*u, e.clone())).collect()
    }

    /// Registers a joining player; the session carries the initial level.
    pub fn join(self: &Arc<Self>, uuid: [u8; 16], name: &str, entity: i32) -> Session {
        let mut s = self.state.lock().unwrap();
        let level = s.ops.get(&uuid).map_or(0, |e| e.level);
        let (level_tx, level_rx) = watch::channel(level);
        // Scoreboard start-tracking bursts (one packet per score) share
        // this queue; tokio allocates its blocks lazily, 32 slots at a time.
        let (chat_tx, chat_rx) = mpsc::channel(256);
        let cell = Arc::new(PlayerCell::default());
        s.online.insert(
            uuid,
            Online {
                name: name.into(),
                entity,
                cell: Arc::clone(&cell),
                level: level_tx,
                chat: chat_tx,
            },
        );
        Session {
            ops: Arc::clone(self),
            uuid,
            level: level_rx,
            chat: chat_rx,
            cell,
        }
    }

    /// `PlayerList.op`: adds or replaces the entry and pushes the new level
    /// to the player if online. Returns false when the player was already
    /// an operator at that level.
    pub fn op(&self, uuid: [u8; 16], name: &str, level: Option<u8>) -> bool {
        let level = level
            .unwrap_or_else(|| self.default_level.load(Relaxed))
            .min(4);
        let mut s = self.state.lock().unwrap();
        let bypass = s.ops.get(&uuid).is_some_and(|e| e.bypasses_player_limit);
        let entry = OpEntry {
            name: name.to_owned(),
            level,
            bypasses_player_limit: bypass,
        };
        let changed = s.ops.insert(uuid, entry.clone()) != Some(entry);
        self.count.store(s.ops.len(), Relaxed);
        if let Some(o) = s.online.get(&uuid) {
            // `sendPlayerPermissionLevel` runs on every op, changed or not.
            o.level.send_modify(|l| *l = level);
        }
        self.save(&s);
        changed
    }

    /// `PlayerList.deop`. Returns false when the player was not an operator.
    pub fn deop(&self, uuid: [u8; 16]) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.ops.remove(&uuid).is_none() {
            return false;
        }
        self.count.store(s.ops.len(), Relaxed);
        if let Some(o) = s.online.get(&uuid) {
            o.level.send_modify(|l| *l = 0);
        }
        self.save(&s);
        true
    }

    /// Online players, sorted by name for deterministic selector order.
    pub fn online(&self) -> Vec<Target> {
        let s = self.state.lock().unwrap();
        let mut v: Vec<Target> = s
            .online
            .iter()
            .map(|(uuid, o)| Target {
                uuid: *uuid,
                name: Arc::clone(&o.name),
                entity: o.entity,
                cell: Arc::clone(&o.cell),
            })
            .collect();
        v.sort_by_key(|t| t.entity);
        v
    }

    pub fn online_by_name(&self, name: &str) -> Option<Target> {
        self.online()
            .into_iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
    }

    /// Known profile by name (online players, then op entries), for
    /// `GameProfileArgument` names.
    pub fn profile_by_name(&self, name: &str) -> Option<([u8; 16], String)> {
        if let Some(t) = self.online_by_name(name) {
            return Some((t.uuid, t.name.to_string()));
        }
        let s = self.state.lock().unwrap();
        s.ops
            .iter()
            .find(|(_, e)| e.name.eq_ignore_ascii_case(name))
            .map(|(u, e)| (*u, e.name.clone()))
    }

    /// Queues an already encoded packet for an online player. Drops it
    /// when the player's queue is full (a slow reader), like other bounded
    /// SmolMC notices.
    pub fn send_to(&self, uuid: [u8; 16], packet: Arc<[u8]>) {
        let s = self.state.lock().unwrap();
        if let Some(o) = s.online.get(&uuid) {
            let _ = o.chat.try_send(packet);
        }
    }

    /// Queues `packet` for every online operator except `except`
    /// (`CommandSourceStack.broadcastToAdmins`).
    pub fn send_to_ops(&self, except: Option<[u8; 16]>, packet: &Arc<[u8]>) {
        let s = self.state.lock().unwrap();
        for (uuid, o) in &s.online {
            if Some(*uuid) != except && s.ops.contains_key(uuid) {
                let _ = o.chat.try_send(Arc::clone(packet));
            }
        }
    }

    /// Queues `packets` for every online player except `except`, in order,
    /// taking the directory lock once (`PlayerList.broadcastAll`).
    pub fn send_batch(&self, except: Option<[u8; 16]>, packets: &[Arc<[u8]>]) {
        let s = self.state.lock().unwrap();
        for (uuid, o) in &s.online {
            if Some(*uuid) != except {
                for p in packets {
                    let _ = o.chat.try_send(Arc::clone(p));
                }
            }
        }
    }

    /// The live cell of the online player whose name is exactly `name`.
    pub fn cell_by_name(&self, name: &str) -> Option<Arc<PlayerCell>> {
        let s = self.state.lock().unwrap();
        s.online
            .values()
            .find(|o| &*o.name == name)
            .map(|o| Arc::clone(&o.cell))
    }

    /// Queues `packet` for every online player.
    pub fn send_to_all(&self, packet: &Arc<[u8]>) {
        let s = self.state.lock().unwrap();
        for o in s.online.values() {
            let _ = o.chat.try_send(Arc::clone(packet));
        }
    }

    pub fn online_count(&self) -> usize {
        self.state.lock().unwrap().online.len()
    }
}
