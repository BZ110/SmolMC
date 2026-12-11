//! Save/load round-trip rig and wire readers for `entities::edge_persist_*`
//! (Awaiting validation).
//!
//! Nothing here computes an expected value; every expectation is derived in
//! the scenario modules from `unz/net/minecraft/**` (cited there).
//!
//! # Restart on the two backends
//!
//! - Stock: [`Stock::restart`](crate::vanilla_likeness::harness::stock::Stock::restart)
//!   sends `stop` (`MinecraftServer.stopServer` → `saveAllChunks` →
//!   `world/level/chunk/storage/EntityStorage.java:31` writes each loaded
//!   chunk's `Entities` list through `Entity.saveWithoutId`,
//!   `world/entity/Entity.java:2241`), then starts a new server process on
//!   the SAME work directory. Clients connected before are dropped first.
//!   The new process starts unfrozen; [`Rig::restart`] re-freezes it before
//!   any player joins, so the only level ticks the world runs unattended are
//!   the ones between "Done" and `tick freeze`. [`Restarted::window_ticks`]
//!   measures exactly that span (`time query gametime` before the stop minus
//!   the re-freeze result after it). The window does NOT change entity
//!   state: with no player online no chunk holds a simulation ticket
//!   (`SimulationChunkTracker.java:19` — untracked chunks report level 33),
//!   and `ServerLevel.java:419` ticks an entity only when it is a player or
//!   inside the entity-ticking range (`ChunkLevel.java:64-66`: level 33 >
//!   31), so fire ticks and effect durations (`Entity.baseTick`,
//!   `LivingEntity.tickEffects`) keep their saved values until a client
//!   rejoins and stepping resumes.
//! - SmolMC: `Server::start_with_save` + `WorldSave::checkpoint` +
//!   `Server::shutdown` — the same public APIs `world/edge_wres_rst_support::Rr`
//!   uses. That rig is `pub(super)` to `world/`, so the pattern is
//!   re-implemented here; no shared-harness change was needed. Note
//!   `crates/sessions/src/world_save/` holds only `item_section.rs` (block
//!   overlay containers + player inventories + time) and `level_rules.rs`
//!   (gamerules): `WorldSave` is documented as "checkpoints of one imported
//!   world's committed block overlay" (`world_save.rs:1`) — there is no
//!   entity section, which is the MISSING this slice reports.
//!
//! # Synched-data indices
//!
//! `SynchedEntityData.defineId` ids come from `util/ClassTreeIdRegistry.java`
//! in static-initialization (declaration) order per class, superclasses
//! first. Counting the `defineId` declarations of this build gives, for the
//! types in this slice:
//!
//! | index | accessor | source |
//! | --- | --- | --- |
//! | 0 | `Entity.DATA_SHARED_FLAGS_ID` (BYTE) | `Entity.java:257` (first `defineId`) |
//! | 1 | `DATA_AIR_SUPPLY_ID` (INT) | `Entity.java:265` |
//! | 2 | `DATA_CUSTOM_NAME` (OPTIONAL_COMPONENT) | `Entity.java:266` |
//! | 3 | `DATA_CUSTOM_NAME_VISIBLE` (BOOLEAN) | `Entity.java:267` |
//! | 6 | `DATA_POSE` (POSE) | `Entity.java:270` |
//! | 9 | `LivingEntity.DATA_HEALTH_ID` (FLOAT) | `LivingEntity.java:185` |
//! | 16 | `AgeableMob.DATA_BABY_ID` (BOOLEAN) | `AgeableMob.java:30` |
//! | 18 | `TamableAnimal.DATA_FLAGS_ID` (BYTE) / `Sheep.DATA_WOOL_ID` (BYTE) | `TamableAnimal.java:42` / `Sheep.java:64` |
//! | 19 | `TamableAnimal.DATA_OWNERUUID_ID` (OPTIONAL_LIVING_ENTITY_REFERENCE) | `TamableAnimal.java:43` |
//!
//! (Entity declares eight accessors `Entity.java:257-271`; LivingEntity
//! declares `DATA_HEALTH_ID` second, `LivingEntity.java:184-190`; Mob adds
//! only `DATA_MOB_FLAGS_ID` = 15; AgeableMob adds baby = 16, age-locked =
//! 17; Animal, PathfinderMob and Monster declare none.)

use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue};
use crate::vanilla_likeness::harness::stock::{Stock, StockOptions};
use crate::vanilla_likeness::harness::{
    Client, ClientState, EntityView, Event, Server, Spec, fmt_events,
};
use crate::vanilla_likeness::vanilla;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static PERSIST_SEQ: AtomicU64 = AtomicU64::new(1);

/// A fresh temporary SmolMC save directory, removed on drop (the
/// `world/persistence.rs::TempSaveDir` pattern).
pub(super) struct SaveDir(PathBuf);

impl SaveDir {
    fn new(tag: &str) -> Self {
        let n = PERSIST_SEQ.fetch_add(1, Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "smolmc_vl_ent_persist_{tag}_{}_{}",
            std::process::id(),
            n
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

/// The result of a same-world restart.
pub(super) struct Restarted {
    /// The rejoined clients, in `names` order.
    pub clients: Vec<Client>,
    /// Stock: the level ticks the NEW server ran between "Done" and the
    /// re-freeze, measured as `game_time(at re-freeze) - game_time(before
    /// the stop)`. SmolMC: always 0 (its virtual clock only advances when
    /// the test advances it, and no tick runs between checkpoint and
    /// shutdown). Kept for the failure diagnostics of the cadence witnesses:
    /// the window CANNOT change entity state — with no player online no
    /// chunk holds a simulation ticket (`SimulationChunkTracker.java:19`
    /// reports level 33 for untracked chunks), and an entity only ticks
    /// when it is a player or inside the entity-ticking range
    /// (`ServerLevel.java:419`, `ChunkLevel.java:64-66`: level 33 > 31) —
    /// so fire ticks and effect durations are exactly their saved values at
    /// the first stepped tick, whatever this number is.
    pub window_ticks: u64,
}

/// A backend that can be restarted on the same world (the
/// `world/edge_wres_rst_support::Rr` pattern, re-implemented for `entities/`).
pub(super) struct Rig {
    b: Option<Backend>,
    save: Option<(Arc<crate::world_save::WorldSave>, SaveDir)>,
}

impl Rig {
    /// SmolMC with a world save; control enabled before the first join.
    pub async fn smolmc(tag: &str) -> Self {
        let dir = SaveDir::new(tag);
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        s.service.enable_control().expect("enable_control");
        Self {
            b: Some(Backend::SmolMc(s)),
            save: Some((save, dir)),
        }
    }

    /// A fresh stock server (`smolmc-flat`), natural spawning disabled and
    /// frozen. `doMobSpawning false` keeps the witness world free of natural
    /// spawns so entity selectors like `@e[type=minecraft:cow,limit=1]` can
    /// only match the summoned specimen (the rule itself persists across the
    /// restart, as `world/edge_wres_rst_level` covers).
    pub async fn stock() -> Self {
        let b = Backend::stock_with("smolmc-flat", StockOptions::default()).await;
        let stock = match &b {
            Backend::Stock(s) => s,
            Backend::SmolMc(_) => unreachable!("stock rig"),
        };
        stock
            .run("gamerule doMobSpawning false", "doMobSpawning")
            .await;
        b.freeze().await;
        Self {
            b: Some(b),
            save: None,
        }
    }

    pub fn b(&self) -> &Backend {
        self.b.as_ref().expect("backend")
    }

    /// The inner stock server (`&Stock` for console commands; panics on the
    /// SmolMC backend).
    pub fn stock_ref(&self) -> &Stock {
        match self.b.as_ref().expect("backend") {
            Backend::Stock(s) => s,
            Backend::SmolMc(_) => panic!("rig is not a stock backend"),
        }
    }

    /// Joins `name` and waits until it has sent `ServerboundPlayerLoaded`
    /// (the first chunk batch arrived).
    pub async fn join(&self, name: &str) -> Client {
        let c = self.b().join(name).await;
        wait(
            self.b(),
            &c,
            200,
            "client loaded (first chunk batch)",
            |st| st.loaded_sent,
        )
        .await;
        c
    }

    /// Restarts the server on the same world and joins `names` again in
    /// order. `clients` are dropped first (stock closes their connections
    /// during `stop`). See the module docs for the two backends.
    pub async fn restart(&mut self, clients: Vec<Client>, names: &[&str]) -> Restarted {
        let window_ticks = match self.b.as_mut().expect("backend") {
            Backend::Stock(s) => {
                let t_before = s.game_time().await;
                drop(clients);
                s.restart().await;
                let t_after = s.freeze().await;
                assert!(
                    t_after >= t_before,
                    "game time went back across the restart: {before} -> {after}",
                    before = t_before,
                    after = t_after,
                );
                t_after - t_before
            }
            Backend::SmolMc(_) => {
                let Some(Backend::SmolMc(s)) = self.b.take() else {
                    unreachable!()
                };
                let (save, dir) = self.save.take().expect("SmolMC save");
                save.checkpoint(&s.service)
                    .await
                    .expect("PRECONDITION: SmolMC world save checkpoint");
                drop(clients);
                s.shutdown().await;
                drop(save);
                let (s2, save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
                s2.service.enable_control().expect("enable_control");
                self.save = Some((save2, dir));
                self.b = Some(Backend::SmolMc(s2));
                0
            }
        };
        let mut out = Vec::new();
        for name in names {
            out.push(self.join(name).await);
        }
        Restarted {
            clients: out,
            window_ticks,
        }
    }
}

/// Bounded REAL-time yield: `spawn_blocking` + `thread::sleep` (the harness
/// `settle` pattern). Under `#[tokio::test(start_paused = true)]` a virtual
/// `tokio::time::sleep` resolves via clock auto-advance in near-zero real
/// time, so it cannot bound a wait against the real-time stock server.
async fn yield_real(ms: u64) {
    tokio::task::spawn_blocking(move || {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    })
    .await
    .expect("real-time yield");
}

/// Waits (bounded) until `pred(client state)` holds (`pred` must not call
/// any other client accessor: the state lock is held while it runs):
/// SmolMC up to `max` virtual ticks; stock up to `max` real-time yield
/// periods of 50 ms each (a hard wall-clock cap of ~`max * 50 ms`).
///
/// The stock branch must yield REAL time: the stock server is a real-time
/// process, and under `#[tokio::test(start_paused = true)]` a virtual
/// `sleep` resolves near-instantly, so a `Stock::quiet()`-based loop can
/// spin past the server's real-time chunk sends without the pump ever
/// seeing them (observed: every witness failing `client loaded` with an
/// empty event mirror). It never steps the level, so the frozen state a
/// cadence witness computed (fire ticks, effect durations) stays exact
/// across the wait.
///
/// When the predicate becomes true on Stock, `wait` additionally drains
/// 150 ms of real time: the client pump yields between packets of one
/// server flush (e.g. the `SetEntityData` right after an `AddEntity`, the
/// pairing `SetPassengers`), so a predicate that just turned true may not
/// yet have seen the packets that follow it in the same flush. The drain
/// never steps the level, so the cadence math is unaffected.
pub(super) async fn wait(
    b: &Backend,
    c: &Client,
    max: u64,
    what: &str,
    pred: impl Fn(&ClientState) -> bool,
) {
    for _ in 0..=max {
        if pred(&c.st()) {
            if matches!(b, Backend::Stock(_)) {
                yield_real(150).await;
            }
            return;
        }
        match b {
            Backend::SmolMc(s) => s.tick(1).await,
            Backend::Stock(_) => yield_real(50).await,
        }
    }
    let ev = c.events_since(0);
    panic!(
        "`{what}` not reached within {max} ticks/real-time yield periods; last events:\n{}",
        fmt_events(&ev[ev.len().saturating_sub(25)..])
    );
}

// ---------------------------------------------------------------------------
// Wire readers
// ---------------------------------------------------------------------------

/// `Entity.DATA_SHARED_FLAGS_ID` (`Entity.java:257`): bit 0 = on fire
/// (`Entity.setSharedFlagOnFire`, `Entity.java:626-627`, set from
/// `remainingFireTicks` in `baseTick`, `Entity.java:603`), bit 6 = glowing
/// (`LivingEntity.updateGlowingStatus`, `LivingEntity.java:941-948`).
pub(super) const META_SHARED_FLAGS: u8 = 0;
/// `LivingEntity.DATA_HEALTH_ID` (`LivingEntity.java:185`), FLOAT
/// (`EntityDataSerializers.FLOAT` = raw `ByteBufCodecs.FLOAT`).
pub(super) const META_HEALTH: u8 = 9;
/// `AgeableMob.DATA_BABY_ID` (`AgeableMob.java:30`), BOOLEAN; set by
/// `AgeableMob.setAge` when the age crosses 0 (`AgeableMob.java:145-153`).
pub(super) const META_BABY: u8 = 16;
/// `TamableAnimal.DATA_FLAGS_ID` (`TamableAnimal.java:42`): bit 4 = tamed
/// (`isTame`/`setTame`, `TamableAnimal.java:122-137`), bit 1 = sitting
/// (`isInSittingPose`/`setInSittingPose`, `TamableAnimal.java:151-166`).
pub(super) const META_TAME_FLAGS: u8 = 18;
/// `Sheep.DATA_WOOL_ID` (`animal/sheep/Sheep.java:64`): low nibble =
/// `DyeColor` id (`Sheep.setColor`, `Sheep.java:227-231`), bit 4 = sheared
/// (`Sheep.java:255-265`).
pub(super) const META_WOOL: u8 = 18;
/// `TamableAnimal.DATA_OWNERUUID_ID` (`TamableAnimal.java:43`),
/// OPTIONAL_LIVING_ENTITY_REFERENCE: the owner UUID
/// (`TamableAnimal.readAdditionalSaveData`, `TamableAnimal.java:69-79`).
pub(super) const META_OWNER_UUID: u8 = 19;

/// The tracked entity with this UUID, if the client has seen its AddEntity.
pub(super) fn tracked<'a>(st: &'a ClientState, uuid: &[u8; 16]) -> Option<&'a EntityView> {
    st.entities.values().find(|e| e.uuid == *uuid)
}

/// The metadata value at `index` for the tracked entity with this UUID.
pub(super) fn meta<'a>(st: &'a ClientState, uuid: &[u8; 16], index: u8) -> Option<&'a MetaValue> {
    tracked(st, uuid)?.meta.get(&index)
}

/// The current-health float (index 9) of the tracked entity, if paired with
/// a health value.
pub(super) fn health(st: &ClientState, uuid: &[u8; 16]) -> Option<f32> {
    match meta(st, uuid, META_HEALTH)? {
        MetaValue::Float(h) => Some(*h),
        _ => None,
    }
}

/// A BYTE metadata value (exact) of the tracked entity.
pub(super) fn byte_meta(st: &ClientState, uuid: &[u8; 16], index: u8) -> Option<i8> {
    match meta(st, uuid, index)? {
        MetaValue::Byte(b) => Some(*b),
        _ => None,
    }
}

/// A BOOLEAN metadata value (exact) of the tracked entity.
pub(super) fn bool_meta(st: &ClientState, uuid: &[u8; 16], index: u8) -> Option<bool> {
    match meta(st, uuid, index)? {
        MetaValue::Bool(b) => Some(*b),
        _ => None,
    }
}

/// An OPTIONAL_LIVING_ENTITY_REFERENCE metadata value of the tracked entity:
/// `Some(Some(uuid))` present, `Some(None)` explicitly absent, `None` when
/// the index was never sent (pairing only sends non-default values,
/// `ServerEntity` constructor `trackedDataValues =
/// entity.getEntityData().getNonDefaultValues()`).
pub(super) fn opt_uuid_meta(
    st: &ClientState,
    uuid: &[u8; 16],
    index: u8,
) -> Option<Option<[u8; 16]>> {
    match meta(st, uuid, index)? {
        MetaValue::OptUuid(u) => Some(*u),
        _ => None,
    }
}

/// One AddEntity packet's identity, for matching the same entity across a
/// restart (its UUID persists: `Entity.saveWithoutId` stores `UUID`,
/// `Entity.java:2261`, and `Entity.load` restores it, `Entity.java:2348-2351`).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Added {
    pub id: i32,
    pub uuid: [u8; 16],
    pub pos: [f64; 3],
}

/// Every AddEntity of `kind` in `ev`, in arrival order.
pub(super) fn added_of_kind(ev: &[Event], kind: i32) -> Vec<Added> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity {
                id,
                uuid,
                kind: k,
                pos,
                ..
            } if *k == kind => Some(Added {
                id: *id,
                uuid: *uuid,
                pos: *pos,
            }),
            _ => None,
        })
        .collect()
}

/// `ClientboundSetPassengersPacket` decoded from the untyped `Cb::Other`
/// stream: `network/protocol/game/ClientboundSetPassengersPacket.java:33-38`
/// writes a varint vehicle id then a varint passenger-id array; the packet
/// id is `play_cb::SET_PASSENGERS` (0x6d) from the same-build datagen report
/// (`generated/ids.rs:185`). Same layout as
/// `entities/edge_ride_support::set_passengers_events`. Returns
/// `(tick, vehicle, passengers)`.
pub(super) fn set_passengers_events(ev: &[Event]) -> Vec<(u64, i32, Vec<i32>)> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Other { id, .. } if *id == vanilla::play_cb::SET_PASSENGERS => {
                let mut r = Rd::new(&e.raw);
                let vehicle = r.varint().expect("SetPassengers vehicle varint");
                let count = r.varint().expect("SetPassengers count varint");
                let mut passengers = Vec::with_capacity(count.max(0) as usize);
                for _ in 0..count {
                    passengers.push(r.varint().expect("SetPassengers passenger varint"));
                }
                r.finish().expect("SetPassengers trailing bytes");
                Some((e.tick, vehicle, passengers))
            }
            _ => None,
        })
        .collect()
}

/// `UUIDUtil.uuidToIntArray` (`core/UUIDUtil.java:68-77`):
/// `[msb >> 32, msb, lsb >> 32, lsb]` over the UUID's big-endian bytes —
/// the `[I;a,b,c,d]` NBT form `UUIDUtil.CODEC` (and therefore
/// `EntityReference.store`, `EntityReference.java:104-106`) reads and
/// writes.
pub(super) fn uuid_to_int_array(uuid: &[u8; 16]) -> [i32; 4] {
    let msb = u64::from_be_bytes(uuid[0..8].try_into().unwrap());
    let lsb = u64::from_be_bytes(uuid[8..16].try_into().unwrap());
    [
        (msb >> 32) as i32,
        msb as i32,
        (lsb >> 32) as i32,
        lsb as i32,
    ]
}

/// The `[I;a,b,c,d]` SNBT literal for `uuid_to_int_array` (SNBT integers
/// are signed decimal, `SnbtGrammar.java:412-446`).
pub(super) fn int_array_snbt(a: &[i32; 4]) -> String {
    format!("[I;{}, {}, {}, {}]", a[0], a[1], a[2], a[3])
}
