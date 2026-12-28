//! M1D membership + M2A explicit worlds: one event-driven directory task that hosts
//! many world instances. Each instance owns its own membership, visibility and chat
//! fanout indices; because every member in one `InstanceDir` belongs to a single
//! world, no cross-instance replication is possible even under concurrency. Session
//! tasks retain authoritative controls and all socket I/O; immutable watch snapshots
//! coalesce state/rosters; only chat has a bounded message queue. No simulation/world
//! worker. Keys never recycle while outstanding, and a disabled instance's indices are
//! dropped wholesale rather than reused by another world.
use crate::extensions::{
    ExtensionError, ExtensionManifest, TickContext, TickObserver, TickObserverDiagnostics,
    TickObserverRegistry,
};
use crate::{Metrics, PLAYER_CAPACITY, gameplay, invalid};
use smolmc_protocol_777::pvp;
use smolmc_protocol_777::{
    login::Profile,
    presence::{self, EntitySnapshot},
};
use smolmc_world::{ChunkPos, ChunkView, WorldId};
use std::{
    collections::{HashMap, HashSet},
    io,
    sync::{
        Arc, Mutex as SlotMutex,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
};
use tokio::{
    sync::{Mutex, Notify, mpsc, oneshot, watch},
    task::JoinHandle,
    time::Instant,
};

mod combat;
mod command_blocks;
mod entities;
pub(super) mod entity_specs;
mod environment;
mod explosion_trigger;
mod fluids;
pub(crate) mod items;
mod maps;
pub(super) mod mobs;
mod portal;
mod sleep;
mod social;
pub(crate) mod ui;
mod vibration;

const COMMAND_CAPACITY: usize = PLAYER_CAPACITY * 4;
const CHAT_CAPACITY: usize = 64;

/// Per-lease coalescing slot shared between the lease and its member. Writes are frequent
/// (every movement); the hub resets `queued` after it drains one, so a burst of updates
/// collapses into a single command carrying the latest snapshot.
struct Pending {
    latest: Replica,
    queued: bool,
}
fn pending(replica: Replica) -> Arc<SlotMutex<Pending>> {
    Arc::new(SlotMutex::new(Pending {
        latest: replica,
        queued: false,
    }))
}

#[derive(Clone, Copy)]
pub struct Replica {
    pub state: EntitySnapshot,
    pub view: ChunkView,
    pub ready: bool,
    pub version: u64,
    #[cfg(test)]
    pub at: Instant,
}
/// `EntityType.clientTrackingRange` in chunks (`EntityTypes`): players 32,
/// animals and other mobs 10 (monsters are 8 in vanilla), items 6.
pub(crate) const PLAYER_TRACKING_CHUNKS: i32 = 32;
pub(crate) const MOB_TRACKING_CHUNKS: i32 = 10;
pub(crate) const ITEM_TRACKING_CHUNKS: i32 = 6;
/// `entity-broadcast-range-percentage` (`DedicatedServer
/// .getScaledTrackingDistance`: `percentage * range / 100`), 10..=1000.
pub(crate) static TRACKING_PERCENT: std::sync::atomic::AtomicI32 =
    std::sync::atomic::AtomicI32::new(100);
impl Replica {
    /// `ChunkMap.TrackedEntity.updatePlayer`: the entity's chunk is sent
    /// to this viewer and its horizontal distance is within
    /// `min(range * 16, viewDistance * 16)`.
    pub(crate) fn tracks_entity(&self, at: [f64; 3], range_chunks: i32) -> bool {
        let Some(chunk) = ChunkPos::from_position(at[0], at[2]) else {
            return false;
        };
        if !self.ready || !self.view.tracks(chunk) {
            return false;
        }
        let scaled = TRACKING_PERCENT.load(Relaxed) * (range_chunks * 16) / 100;
        let range = f64::from(scaled.min(self.view.distance() * 16));
        let dx = self.state.position[0] - at[0];
        let dz = self.state.position[2] - at[2];
        dx * dx + dz * dz <= range * range
    }
}
pub struct Peer {
    pub entity: i32,
    pub uuid: [u8; 16],
    pub state: watch::Receiver<Replica>,
    game: Option<gameplay::Shared>,
}
pub struct Inbox {
    pub roster: watch::Receiver<Arc<Vec<Arc<Peer>>>>,
    pub chat: mpsc::Receiver<Arc<[u8]>>,
    pub wake: Arc<Notify>,
    pub closed: watch::Receiver<bool>,
    pub critical: Option<mpsc::Receiver<gameplay::Delivery>>,
}
#[derive(Clone, Copy)]
struct ActionSource {
    state: EntitySnapshot,
    ready: bool,
}
enum Command {
    Join {
        entity: i32,
        instance: WorldId,
        token: u64,
        profile: Arc<Profile>,
        pending: Arc<SlotMutex<Pending>>,
        reply: oneshot::Sender<io::Result<Inbox>>,
        game: Option<gameplay::Shared>,
        social: Option<crate::social::Joining>,
    },
    Update {
        entity: i32,
        instance: WorldId,
        token: u64,
    },
    /// A packet for every listed member of the instance (player chat,
    /// list updates), sent by a member.
    Chat {
        entity: i32,
        instance: WorldId,
        token: u64,
        packet: Arc<[u8]>,
        /// Skip the sending member (it delivers its own copy in line).
        others_only: bool,
    },
    Action {
        entity: i32,
        instance: WorldId,
        token: u64,
        action: pvp::Action,
        source: ActionSource,
        damage_type: i32,
        /// `ServerPlayer.knownMovement` captured when the connection handled
        /// this packet (before any later `ClientTickEnd` zeroing): the hub
        /// applies actions out of packet order, and `Player.attack` must see
        /// the movement as of the attack packet itself.
        movement: [f64; 3],
        at: Instant,
    },
    BlockComplete {
        game: gameplay::Shared,
        instance: WorldId,
        entity: i32,
        token: u64,
        ok: bool,
        outcome: Box<items::Outcome>,
    },
    SurvivalDamage {
        entity: i32,
        instance: WorldId,
        token: u64,
        damage: f32,
        damage_type: i32,
    },
    ControlWorld {
        instance: WorldId,
        op: WorldOp,
    },
    ControlPlayer {
        entity: i32,
        instance: WorldId,
        op: PlayerOp,
    },
    SyncDeadline {
        entity: i32,
        instance: WorldId,
        token: u64,
    },
    Leave(WorldId, i32, u64),
    /// A leave that is not a quit (world switch or respawn).
    LeaveAs(WorldId, i32, u64, crate::social::LeaveKind),
    Stop,
}

/// `/damage … by <entity>`: the causing entity — an online player
/// (resolved at parse time), a mob kind (the hub resolves it to the
/// first living match) or a world-simulated entity kind (`EntityArgument
/// .entity`: any entity; the hub resolves the first match).
pub enum DamageBy {
    Player(Box<crate::damage::Party>),
    Mob(mobs::MobKind),
    /// The entity-type registry path of a world-simulated kind
    /// (`sim.specials`; e.g. `marker`).
    Sim(String),
}

pub enum WorldOp {
    /// `/damage <mob> <amount> <type> by <entity>` (`DamageCommand` on a
    /// non-player target): the hub resolves both mob kinds to entity ids.
    CommandDamageMob {
        target: mobs::MobKind,
        by: Option<DamageBy>,
        amount: f32,
        type_id: i32,
        reply: Option<oneshot::Sender<bool>>,
    },
    SetScoreboard {
        title: String,
        lines: Vec<(String, i32)>,
    },
    SetBossBar {
        key: String,
        title: String,
        progress: f32,
        color: i32,
        overlay: i32,
        remove: bool,
    },
    SetTimeFull {
        clock_id: i32,
        ticks: Option<i64>,
        add: Option<i64>,
        paused: Option<bool>,
        /// `ServerClockManager.setRate`.
        rate: Option<f32>,
    },
    SpawnMob {
        kind: mobs::MobKind,
        pos: [f64; 3],
        equipment: Option<smolmc_protocol_777::pvp::Item>,
        /// `EquipmentSlot.BODY` stack from the summon NBT (`Equipment.body`):
        /// wolf armor, horse/nautilus armor, or a sulfur cube's block.
        body: Option<smolmc_protocol_777::pvp::Item>,
        /// `EquipmentSlot.HEAD` stack from the summon NBT (`Equipment.head`):
        /// the sun-protection helmet `Mob.burnUndead` wears.
        head: Option<smolmc_protocol_777::pvp::Item>,
        /// `Sheep` `Color` summon NBT (byte dye ordinal): the starting wool
        /// colour the wololo spell converts.
        color: Option<i32>,
        /// `ArmorStand` NBT flags (`Invisible`, `Marker`, `Invulnerable`);
        /// ignored by every other kind.
        stand: StandFlags,
        /// `BlockAttachedEntity` NBT flags; ignored by every other kind.
        hang: HangFlags,
        /// `VehicleEntity` NBT flags; ignored by every other kind.
        veh: VehFlags,
        /// `Creeper` NBT flags; ignored by every other kind.
        creeper: CreeperFlags,
        /// `TamableAnimal` owner UUID from `Owner:[I;..]` summon NBT;
        /// resolved to the owner's entity id at spawn (ignored by other
        /// kinds). `None` when the tag carries no owner.
        owner: Option<[u8; 16]>,
        /// `Entity.noAi`: `NoAI:1b` summon NBT — the mob never runs its AI
        /// goals (no chase, attack or wander); it still ticks physics, fire
        /// and damage. Hurting projectiles summoned next to a fixed-UUID
        /// owner use this to keep the owner inert.
        no_ai: bool,
        /// `Entity.noGravity` (`NoGravity:1b`): the mob skips its physics
        /// tick (`setNoGravity` sets `noPhysics`).
        no_gravity: bool,
        /// `Entity.UUID`: a fixed `UUID:[I;..]` summon NBT. Recorded so a
        /// projectile's `Owner` UUID can be resolved back to this entity.
        uuid: Option<[u8; 16]>,
        /// `Entity` `Health:[float]` summon NBT — the spawn health (absent
        /// keeps the `Attributes` max).
        health: Option<f32>,
        /// `NeutralMob.readPersistentAngerSaveData`: `AngerTime` (ticks) +
        /// `angry_at` UUID — a summoned bee arrives angry at that entity.
        anger: Option<([u8; 16], i32)>,
        /// `Axolotl` `Air` summon NBT — the starting air supply.
        air: Option<i32>,
        /// `Entity.readAdditionalSaveData` `Fire` summon NBT
        /// (`getShortOr("Fire", 0)`, Entity.java:2342): the starting
        /// `remainingFireTicks`.
        fire: Option<i32>,
        /// `Dolphin` `Moistness` summon NBT — the starting moistness level.
        moistness: Option<i32>,
        /// `AgeableMob` `Age` summon NBT: `setAge` (`AgeableMob.java:145-154`
        /// via `readAdditionalSaveData` :176-183) — a negative age flips the
        /// baby flag (data index 16), a positive age is a post-breeding
        /// cooldown (`finalizeSpawnChildFromBreeding` `setAge(6000)`).
        age: Option<i32>,
        /// `AgeableMob` `AgeLocked` summon NBT (`readAdditionalSaveData`
        /// :181): the growth lock flag (data index 17).
        age_locked: bool,
        /// `AbstractCubeMob` `Size` summon NBT (`readAdditionalSaveData`
        /// :111): the 0-based tag; cube mobs carry `tag + 1` with `size²`
        /// health. `None` keeps the registry default.
        size: Option<i32>,
        reply: Option<oneshot::Sender<i32>>,
    },
    /// `/kill @e[type=<mob>]`: `Entity.kill` on every mob of `kind`.
    /// `/ride <target> mount <vehicle>` (`RideCommand.mount`): the forced
    /// `startRiding` of `rider` onto `vehicle`; the reply says whether the
    /// mount landed.
    Ride {
        rider: i32,
        vehicle: VehicleRef,
        reply: Option<oneshot::Sender<bool>>,
    },
    /// `/ride <target> dismount`: the reply says whether a vehicle existed.
    Dismount {
        rider: i32,
        reply: Option<oneshot::Sender<bool>>,
    },
    KillMobs {
        kind: mobs::MobKind,
        reply: Option<oneshot::Sender<usize>>,
    },
    /// `/tp @e[type=<mob>,limit=1] <player>` (`TeleportCommand`): moves the
    /// nearest mob of `kind` (from the command source position `from`) onto
    /// the `dest` player; the reply says whether a mob existed.
    TeleportMob {
        kind: mobs::MobKind,
        from: [f64; 3],
        dest: i32,
        reply: Option<oneshot::Sender<bool>>,
    },
    /// `/tp @e[type=experience_orb] <pos>`: moves every world-simulated
    /// orb to `pos` (the selector directory does not resolve non-player
    /// entities yet, so the orb kind is the whole filter); the reply is
    /// the moved count.
    TeleportOrbs {
        pos: [f64; 3],
        reply: Option<oneshot::Sender<usize>>,
    },
    WorldInfo {
        reply: oneshot::Sender<(usize, usize, i64)>,
    },
    /// `/data get entity <sim entity>` and sim-entity selector resolution:
    /// the world's world-simulated (`sim.specials`) entities with their
    /// recorded state. `NbtPredicate.getEntityTagToCompare` saves the whole
    /// entity; SmolMC serializes the fields it models (an interaction's
    /// `attack` `PlayerAction`).
    QuerySim {
        reply: oneshot::Sender<Vec<SimEntityInfo>>,
    },
    /// `/data get entity <uuid>` of a world-simulated item or experience
    /// orb entity: the modeled NBT (`Item` drops: `Age`, `PickupDelay`,
    /// `Item`, `NoGravity`; orbs: `Value`, `Count`, `Age`). `None` when no
    /// live entity carries that fixed UUID.
    QueryDrop {
        uuid: [u8; 16],
        reply: oneshot::Sender<Option<EntitySnap>>,
    },
    /// `/summon` of a world-simulated entity (`replication::entities`).
    Summon {
        what: Summoned,
        pos: [f64; 3],
        reply: oneshot::Sender<bool>,
    },
    /// `/summon` of a world-simulated projectile whose caller needs the
    /// spawned entity id (the hurting-projectile service path). Replies `0`
    /// when the kind is not a projectile or the world is at capacity.
    SummonProjectile {
        what: Summoned,
        pos: [f64; 3],
        reply: oneshot::Sender<i32>,
    },
    /// Current clock of the world (`/time`), read on the world's task.
    QueryClock {
        /// 0 = `minecraft:overworld`, 1 = `minecraft:the_end`.
        clock: u8,
        reply: oneshot::Sender<ClockState>,
    },
    /// The `advance_time` game rule changed (`onGameRuleChanged`).
    AdvanceTime { enabled: bool },
    /// Side effects of a committed `/setblock`, `/fill` or `/clone`:
    /// `Level.destroyBlock` events and drops, then neighbour updates of
    /// non-strict placements.
    CommandBlocks {
        destroyed: Vec<([i32; 3], smolmc_world::Material)>,
        updated: Vec<([i32; 3], smolmc_world::Material)>,
        /// `Items` container data of the non-strict placements that
        /// carried block-entity NBT (`/setblock` only).
        // Shared block-entity `Items` payload across /setblock, /fill, /clone.
        #[allow(clippy::type_complexity)]
        items: Vec<([i32; 3], Vec<(u8, pvp::Item)>)>,
        /// Furnace BE placements with their `RecipesUsed` data and bench
        /// (`/setblock` only).
        #[allow(clippy::type_complexity)]
        furnaces: Vec<([i32; 3], [(u16, u32); 8], u8)>,
    },
    /// The world's environment (`crate::env`) changed outside its task:
    /// recompute when it next needs a tick.
    EnvWake,
    /// Blocks set through `Service::edit_terrain` (`Level.setBlock` with
    /// updates): portal lighting and frame checks.
    PortalUpdate {
        changed: Vec<([i32; 3], smolmc_world::Material)>,
    },
    /// `FallingBlock.onPlace`/`updateShape` scheduling for blocks set through
    /// `Service::edit_terrain` (the fixture analogue of `/setblock`, whose
    /// command path queues the same positions in `command_blocks`).
    GravityQueue { positions: Vec<[i32; 3]> },
}

/// `ArmorStand` NBT flags (`/summon` top-level tags), applied by
/// `WorldOp::SpawnMob` and read by the stand damage paths.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StandFlags {
    /// `Invisible`: refuses every non-bypassing hit; ignites but never burns.
    pub invisible: bool,
    /// `Marker:1b`: zero dimensions, no physics, no block effects.
    pub marker: bool,
    /// `Invulnerable:1b`: refuses non-creative, non-bypassing hits.
    pub invulnerable: bool,
}

/// `Creeper.readAdditionalSaveData` `/summon` NBT SmolMC honours; ignored
/// by every other kind.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CreeperFlags {
    /// `powered`: DATA_IS_POWERED (entity data 17); doubles the blast radius.
    pub powered: bool,
    /// `ignited`: `ignite()` — the creeper starts swelling (swell dir 1).
    pub ignited: bool,
    /// `Fuse` → `maxSwell` (default 30); the explosion comes
    /// `maxSwell - 1` ticks after the primed sound.
    pub fuse: Option<i32>,
    /// `ExplosionRadius` → blast radius (default 3).
    pub radius: Option<f32>,
}

/// `BlockAttachedEntity` `/summon` NBT SmolMC honours (`Fixed`,
/// `Invulnerable`, the frame's `Item` compound and `Facing`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HangFlags {
    /// `Fixed:1b`: only bypassing/creative sources reach the kill path.
    pub fixed: bool,
    /// `Invulnerable:1b`: `isInvulnerableToBase` refuses non-creative hits.
    pub invulnerable: bool,
    /// `Item:{id,count}` — the frame's content (`DATA_ITEM`).
    pub item: Option<smolmc_protocol_777::pvp::Item>,
    /// `Facing` (`Direction.LEGACY_ID_CODEC` 3D data value,
    /// `ItemFrame.java:366-382`); `None` keeps the DOWN default.
    pub facing: Option<i32>,
}

/// `/summon` NBT for `VehicleEntity` kinds: `Motion`, `NoGravity` and
/// `Invulnerable` (the damage model reads the latter two).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VehFlags {
    /// `Motion:[x,y,z]` — initial delta movement (minecart coast).
    pub motion: [f64; 3],
    /// `NoGravity:1b`: the cart never falls.
    pub no_gravity: bool,
    /// `Invulnerable:1b`: `isInvulnerableToBase` refuses non-creative hits.
    pub invulnerable: bool,
}

impl Default for VehFlags {
    fn default() -> Self {
        Self {
            motion: [0.0; 3],
            no_gravity: false,
            invulnerable: false,
        }
    }
}

/// The `vehicle` argument of `/ride ... mount`: a resolved entity id, or
/// the nearest mob of an `@e[type=<mob>]` filter (`EntitySelectorOptions`
/// defaults to nearest-first).
pub enum VehicleRef {
    Entity(i32),
    NearestMob { kind: mobs::MobKind, from: [f64; 3] },
}

/// A non-mob entity `/summon` can create, with the NBT SmolMC honours.
// `Marker { name: Option<String> }` (a `CustomName`) is not `Copy`, so the
// enum is `Clone` only; every consumer moves `what` into a single match.
#[derive(Clone, Debug, PartialEq)]
pub enum Summoned {
    /// `PrimedTnt`: `fuse` (default 80) and `Motion`.
    Tnt {
        fuse: i32,
        motion: [f64; 3],
    },
    /// `LightningBolt`.
    Lightning,
    /// `snowball`, `egg`, `ender_pearl` with `Motion`.
    Snowball {
        motion: [f64; 3],
    },
    Egg {
        motion: [f64; 3],
    },
    EnderPearl {
        motion: [f64; 3],
    },
    /// `arrow` with `Motion` (base damage 2).
    Arrow {
        motion: [f64; 3],
    },
    /// `llama_spit`: straight `Motion`, optional `Owner` UUID (resolved to
    /// the fixed-UUID owner mob at spawn). The hit deals `spit` 1.0 only
    /// when the owner is a living entity.
    LlamaSpit {
        motion: [f64; 3],
        owner: Option<[u8; 16]>,
    },
    /// `small_fireball` (`AbstractHurtingProjectile`): straight `Motion`,
    /// `acceleration_power`, optional `Owner` UUID (resolved to the fixed-UUID
    /// owner mob at spawn). 5.0 `fireball`/`unattributed_fireball` + ignite.
    SmallFireball {
        motion: [f64; 3],
        acceleration_power: f64,
        owner: Option<[u8; 16]>,
    },
    /// `wither_skull`: as `SmallFireball`, but 8.0 `wither_skull`/`magic`,
    /// a `WITHER` effect and a radius-1 explosion on hit.
    WitherSkull {
        motion: [f64; 3],
        acceleration_power: f64,
        owner: Option<[u8; 16]>,
    },
    /// `evoker_fangs` (`EvokerFangs`): stationary; `Warmup` NBT (default 0)
    /// and an optional `Owner` UUID (resolved to the fixed-`UUID` evoker).
    EvokerFangs {
        warmup: i32,
        owner: Option<[u8; 16]>,
    },
    /// `fireball` (ghast): as `SmallFireball`, but redirectable
    /// (`#redirectable_projectile`).
    Fireball {
        motion: [f64; 3],
        owner: Option<[u8; 16]>,
    },
    /// `dragon_fireball`: as `SmallFireball`, NOT redirectable.
    DragonFireball {
        motion: [f64; 3],
        owner: Option<[u8; 16]>,
    },
    /// `wind_charge` with `Motion` (the 5-tick deflection grace starts at
    /// spawn; `WindCharge.tick` decrements it).
    WindCharge {
        motion: [f64; 3],
    },
    /// `breeze_wind_charge` with `Motion`: no grace counter.
    BreezeWindCharge {
        motion: [f64; 3],
    },
    /// `shulker_bullet`: a homing `Projectile`. `Target` = the victim UUID,
    /// `TXD/TYD/TZD` = the homing `targetDelta`, `Owner` = the shulker UUID.
    /// A bullet summoned without `Target` stays stationary (the parity
    /// fixtures punch it); one with a resolved living `Target` homes and
    /// hurts on contact.
    ShulkerBullet {
        target_delta: [f64; 3],
        target: Option<[u8; 16]>,
        owner: Option<[u8; 16]>,
    },
    BlockDisplay,
    ItemDisplay,
    TextDisplay,
    /// `marker`: never sent to clients, but attackable by id. `CustomName`
    /// NBT (`Entity.customName`) is kept for `getDisplayName` (death
    /// messages, `/damage ... by`).
    Marker {
        name: Option<String>,
    },
    /// `interaction`: `response` NBT (default true) decides
    /// `skipAttackInteraction`.
    Interaction {
        response: bool,
    },
    /// `end_crystal`: `Invulnerable` NBT (default false).
    EndCrystal {
        invulnerable: bool,
    },
    /// `experience_orb`: `ExperienceOrb.readAdditionalSaveData` — `Value`
    /// (short, default 0), `Count` (positive int, default 1), `Age`
    /// (short, default 0), `NoGravity`, `UUID`.
    ExperienceOrb {
        value: i32,
        count: i32,
        age: i32,
        no_gravity: bool,
        uuid: Option<[u8; 16]>,
    },
    /// `item`: the `ItemEntity` type constructor (`ItemEntity.java:61-68`)
    /// leaves motion zero without a `Motion` tag. NBT: `Item:{id,count}`,
    /// `NoGravity`, `Age` (short, default 0; `-32768` is the
    /// `INFINITE_LIFETIME` sentinel), `PickupDelay` (short, default 0;
    /// `32767` never counts down), `Owner` and `UUID` int arrays.
    Item {
        stack: smolmc_protocol_777::pvp::Item,
        motion: [f64; 3],
        no_gravity: bool,
        age: i32,
        pickup_delay: i32,
        owner: Option<[u8; 16]>,
        uuid: Option<[u8; 16]>,
    },
}

/// A world-simulated entity as [`WorldOp::QuerySim`] reports it: the
/// registry kind, position and the recorded `Interaction.attack`
/// (`PlayerAction`: attacker UUID + game time).
pub struct SimEntityInfo {
    pub id: i32,
    pub kind: &'static str,
    pub position: [f64; 3],
    pub attack: Option<([u8; 16], i64)>,
}

/// A world-simulated item entity's modeled NBT for `/data get entity
/// <uuid>`: `Age`/`PickupDelay` shorts, the `Item` stack and `NoGravity`.
pub struct DropSnapshot {
    pub age: i32,
    pub pickup_delay: i32,
    pub item_id: String,
    pub count: u8,
    pub no_gravity: bool,
}

/// A world-simulated experience orb's modeled NBT for `/data get entity
/// <uuid>`: `Value` (short), `Count` (int), `Age` (short).
pub struct OrbSnapshot {
    pub value: i32,
    pub count: i32,
    pub age: i32,
}

/// The `/data get entity <uuid>` target: an item drop or an experience
/// orb (bare-UUID routing in `commands/data.rs`).
pub enum EntitySnap {
    Item(DropSnapshot),
    Orb(OrbSnapshot),
}

/// A world's clock as `/time` sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClockState {
    pub day_time: i64,
    pub paused: bool,
    pub game_time: i64,
    /// `ServerClockInstance.rate` (also while paused).
    pub rate: f32,
    /// 0 = `minecraft:overworld`, 1 = `minecraft:the_end`.
    pub clock: u8,
}

/// An independent world clock (`ServerClockManager.ServerClockInstance`):
/// the End clock once a command touched either clock.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ClockCell {
    pub total: i64,
    pub partial: f64,
    pub anchor: Instant,
    pub rate: f32,
    pub paused: bool,
}

impl ClockCell {
    /// `(totalTicks, partialTick)` at `now`; `frozen` is `!advance_time`.
    pub fn at(&self, now: Instant, frozen: bool) -> (i64, f64) {
        if self.paused || frozen || self.rate <= 0.0 {
            return (self.total, self.partial);
        }
        let ticks = (now.saturating_duration_since(self.anchor).as_nanos() / 50_000_000) as f64;
        let v = self.partial + ticks * f64::from(self.rate);
        (self.total.saturating_add(v.floor() as i64), v - v.floor())
    }
    pub fn rebase(&mut self, now: Instant, frozen: bool) {
        (self.total, self.partial) = self.at(now, frozen);
        self.anchor = now;
    }
    /// `packNetworkState` rate.
    pub fn net_rate(&self, frozen: bool) -> f32 {
        if self.paused || frozen {
            0.0
        } else {
            self.rate
        }
    }
}

pub enum PlayerOp {
    SendTitle {
        title: String,
        subtitle: String,
        fade_in: i32,
        stay: i32,
        fade_out: i32,
    },
    SendActionBar(String),
    GiveEffect {
        kind: crate::effects::EffectKind,
        amplifier: u8,
        duration_ticks: i32,
        /// `MobEffectInstance` `showsParticles`/`showIcon` (the `/effect
        /// give` `hideParticles` argument inverts both).
        show_particles: bool,
        show_icon: bool,
    },
    ClearEffects,
    /// Test/control setup analogue of a synchronized `FoodData` change:
    /// store the values and send the owner's `SetHealth` packet.
    #[cfg(all(test, feature = "vanilla-likeness"))]
    SetVitals {
        health: f32,
        food: i32,
        saturation: f32,
        exhaustion: f32,
        /// Resolves after the owner's state and `SetHealth` packet were
        /// produced; `false` means the player had no game state to update.
        reply: oneshot::Sender<bool>,
    },
    SetGameMode(u8),
    TeleportPos([f64; 3]),
    TeleportToPlayer(i32),
    Kill,
    GiveItem {
        item: pvp::Item,
        potion_kind: u8,
    },
    ClearInventory,
    /// `/clear` with an item filter: removes up to `max` matching items
    /// (all when `max` is negative) from the inventory and cursor.
    ClearMatching {
        id: i32,
        max: i32,
    },
    /// `/item replace entity`: puts `item` into inventory-menu `slots`
    /// ([`MAIN_HAND`] for the selected hotbar slot).
    SetSlots {
        slots: Vec<u8>,
        item: pvp::Item,
        potion_kind: u8,
    },
    /// `/enchant`: replaces the main-hand stack when it still is `expect`.
    ReplaceMainHand {
        expect: pvp::Item,
        item: pvp::Item,
    },
    /// `/damage`: `Entity.hurtServer(level, source, amount)`; the reply is
    /// its result (`commands.damage.invulnerable` when false).
    Damage {
        amount: f32,
        cause: Box<crate::damage::Cause>,
        /// `by <mob>` for a player target: the hub resolves the kind to
        /// the first living match and fills `cause.causing`/`direct`
        /// (`EntityArgument.getEntity`).
        by_mob: Option<mobs::MobKind>,
        /// `by <sim entity>` for a player target (`DamageCommand`'s `by`
        /// takes `EntityArgument.entity()`, any entity — a marker is not a
        /// `MobKind`): the entity-type registry path; the hub resolves the
        /// first world-simulated entity of that kind and fills
        /// `cause.causing`/`direct` plus the source position
        /// (`DamageSource.getSourcePosition`).
        by_sim: Option<String>,
        /// `damage ... at <location>`: the source position.
        at: Option<[f64; 3]>,
        /// The command source's level differs from the target's world:
        /// `hurtServer(level)` broadcasts the DamageEvent on the COMMAND
        /// level's ChunkMap (`LivingEntity.hurtServer` →
        /// `ServerLevel.broadcastDamageEvent`), which no longer tracks the
        /// moved player, so no DamageEvent reaches anyone (health still
        /// changes). Computed command-side.
        suppress_event: bool,
        reply: oneshot::Sender<bool>,
    },
    /// `ServerboundPlayerCommandPacket` STOP_SLEEPING.
    StopSleeping,
    /// `/recipe give|take <targets> <key|*>`: `ServerPlayer.awardRecipes`
    /// / `resetRecipes` — display ids to unlock (with FLAG_NOTIFICATION |
    /// FLAG_HIGHLIGHT) or to revoke.
    RecipeBook {
        give: Vec<u16>,
        take: Vec<u16>,
    },
    /// `/attribute <target> <attribute> base set <value>`: replaces the
    /// attribute base value (`AttributeCommand.setBaseValue`); the reply
    /// is whether the target member exists.
    SetAttributeBase {
        attr: i32,
        value: f64,
        reply: oneshot::Sender<bool>,
    },
}
/// [`PlayerOp::SetSlots`] slot for `weapon.mainhand`.
pub const MAIN_HAND: u8 = u8::MAX;
pub struct Hub {
    sender: mpsc::Sender<Command>,
    serial: AtomicU64,
    task: Mutex<Option<JoinHandle<()>>>, // shutdown only, never a hot-path lock
    /// EXT-5 D3: the standalone tick-observer holder, Arc-cloned to the
    /// directory task at spawn. NOT catalog-held: the directory task never
    /// takes the catalog lock; this Arc is its only path to the registry.
    observers: Arc<TickObserverRegistry>,
}
pub struct Lease {
    entity: i32,
    instance: WorldId,
    token: u64,
    sender: mpsc::Sender<Command>,
    leave: Option<mpsc::OwnedPermit<Command>>,
    pending: Arc<SlotMutex<Pending>>,
    /// The member's gameplay state, for packet-time captures in [`Lease::action`]
    /// (the connection loop handles packets in order; the hub must not race
    /// its actions against later packet effects).
    game: Option<gameplay::Shared>,
    leave_kind: crate::social::LeaveKind,
}
impl Drop for Lease {
    fn drop(&mut self) {
        if let Some(permit) = self.leave.take() {
            permit.send(match self.leave_kind {
                crate::social::LeaveKind::Quit => {
                    Command::Leave(self.instance, self.entity, self.token)
                }
                kind => Command::LeaveAs(self.instance, self.entity, self.token, kind),
            });
        }
    }
}
impl Lease {
    /// How dropping this lease leaves the instance's player list.
    pub fn set_leave(&mut self, kind: crate::social::LeaveKind) {
        self.leave_kind = kind;
    }
    pub fn pose(&self, source: Replica) {
        self.pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .latest = source;
    }
    pub fn action(&self, action: pvp::Action, source: Replica, damage_type: i32) -> io::Result<()> {
        // `ServerPlayer.knownMovement` at this packet's handling time: the
        // hub processes the action later, after the connection loop may have
        // already run a following `ClientTickEnd`'s zeroing.
        let movement = self
            .game
            .as_ref()
            .map(|g| g.lock().unwrap_or_else(|e| e.into_inner()).known_movement)
            .unwrap_or([0.; 3]);
        self.sender
            .try_send(Command::Action {
                entity: self.entity,
                instance: self.instance,
                token: self.token,
                action,
                source: ActionSource {
                    state: source.state,
                    ready: source.ready,
                },
                damage_type,
                movement,
                at: Instant::now(),
            })
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "gameplay ingress full/closed"))
    }

    pub fn update(&self, replica: Replica) -> io::Result<()> {
        let mut slot = self.pending.lock().unwrap_or_else(|e| e.into_inner());
        slot.latest = replica;
        if slot.queued {
            // A snapshot is already queued for the hub; it carries this latest value, so no
            // second command is needed. Coalescing keeps a busy member from flooding ingress.
            return Ok(());
        }
        self.sender
            .try_send(Command::Update {
                entity: self.entity,
                instance: self.instance,
                token: self.token,
            })
            .map_err(|_| {
                io::Error::new(io::ErrorKind::WouldBlock, "replication ingress full/closed")
            })?;
        slot.queued = true;
        Ok(())
    }
    /// Queues `packet` for every listed member of this instance.
    pub fn broadcast(&self, packet: Vec<u8>) -> io::Result<()> {
        self.queue_listed(packet, false)
    }
    /// Queues `packet` for every listed member except this one.
    pub fn broadcast_others(&self, packet: Vec<u8>) -> io::Result<()> {
        self.queue_listed(packet, true)
    }
    fn queue_listed(&self, packet: Vec<u8>, others_only: bool) -> io::Result<()> {
        self.sender
            .try_send(Command::Chat {
                entity: self.entity,
                instance: self.instance,
                token: self.token,
                packet: packet.into(),
                others_only,
            })
            .map_err(|_| {
                io::Error::new(io::ErrorKind::WouldBlock, "replication ingress full/closed")
            })?;
        Ok(())
    }
    /// Runs `op` for this member on its world's task.
    pub fn player_op(&self, op: PlayerOp) -> io::Result<()> {
        self.sender
            .try_send(Command::ControlPlayer {
                entity: self.entity,
                instance: self.instance,
                op,
            })
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "gameplay ingress full/closed"))
    }
    pub fn survival_damage(&self, damage: f32, damage_type: i32) -> io::Result<()> {
        self.sender
            .try_send(Command::SurvivalDamage {
                entity: self.entity,
                instance: self.instance,
                token: self.token,
                damage,
                damage_type,
            })
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "gameplay ingress full/closed"))
    }
    pub fn sync_deadline(&self) -> io::Result<()> {
        self.sender
            .try_send(Command::SyncDeadline {
                entity: self.entity,
                instance: self.instance,
                token: self.token,
            })
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "gameplay ingress full/closed"))
    }
}
impl Hub {
    pub fn control_world(&self, instance: WorldId, op: WorldOp) -> io::Result<()> {
        self.sender
            .try_send(Command::ControlWorld { instance, op })
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "gameplay ingress full/closed"))
    }
    pub fn control_player(&self, entity: i32, instance: WorldId, op: PlayerOp) -> io::Result<()> {
        self.sender
            .try_send(Command::ControlPlayer {
                entity,
                instance,
                op,
            })
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "gameplay ingress full/closed"))
    }
    #[cfg(test)]
    pub fn start(metrics: Arc<Metrics>) -> Self {
        let (sender, receiver) = mpsc::channel(COMMAND_CAPACITY);
        // EXT-5 D3: the observer holder is standalone; the directory task
        // gets an Arc clone here (at spawn), never via the catalog.
        let observers = Arc::new(TickObserverRegistry::default());
        let mut directory = Directory::new(Arc::clone(&metrics));
        directory.sender = Some(sender.clone());
        directory.observers = Some(Arc::clone(&observers));
        Self {
            sender,
            serial: AtomicU64::new(1),
            task: Mutex::new(Some(tokio::spawn(directory.run(receiver)))),
            observers,
        }
    }
    pub fn start_with_clock(
        metrics: Arc<Metrics>,
        clock_world: WorldId,
        world_clock: crate::SharedWorldClock,
        epoch: Instant,
        env: Arc<crate::env::Registry>,
        protection: Arc<crate::properties::SpawnProtection>,
    ) -> Self {
        let (sender, receiver) = mpsc::channel(COMMAND_CAPACITY);
        // EXT-5 D3: same standalone holder + Arc clone at spawn as
        // `Hub::start`; the production path wires the identical plumbing.
        let observers = Arc::new(TickObserverRegistry::default());
        let mut directory = Directory::new(Arc::clone(&metrics));
        directory.sender = Some(sender.clone());
        directory.latency_epoch = epoch;
        directory.default_clock = Some((clock_world, world_clock));
        directory.env = Some(env);
        directory.protection = Some(protection);
        directory.observers = Some(Arc::clone(&observers));
        Self {
            sender,
            serial: AtomicU64::new(1),
            task: Mutex::new(Some(tokio::spawn(directory.run(receiver)))),
            observers,
        }
    }
    /// EXT-5 D3: register a trusted tick observer (additive population
    /// facade). The holder is standalone and shared with the directory
    /// task, so the observer sees every executed pass from the next
    /// notify on. Excess fails closed with `ObserverBudget`.
    pub fn register_tick_observer(
        &self,
        manifest: &ExtensionManifest,
        observer: Arc<dyn TickObserver>,
    ) -> Result<(), ExtensionError> {
        self.observers.register(manifest, observer)
    }
    /// EXT-5 D7: bounded observation counters (no wire op).
    pub fn tick_observer_diagnostics(&self) -> TickObserverDiagnostics {
        self.observers.diagnostics()
    }
    #[cfg(test)]
    pub async fn join(
        &self,
        entity: i32,
        instance: WorldId,
        profile: Arc<Profile>,
        replica: Replica,
    ) -> io::Result<(Lease, Inbox)> {
        self.join_game(entity, instance, profile, replica, None, None)
            .await
    }
    pub async fn join_game(
        &self,
        entity: i32,
        instance: WorldId,
        profile: Arc<Profile>,
        replica: Replica,
        game: Option<gameplay::Shared>,
        social: Option<crate::social::Joining>,
    ) -> io::Result<(Lease, Inbox)> {
        let leave = self
            .sender
            .clone()
            .try_reserve_owned()
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "replication capacity"))?;
        let token = self
            .serial
            .try_update(Relaxed, Relaxed, |n| n.checked_add(1))
            .map_err(|_| io::Error::other("replication generation exhausted"))?;
        let pending = pending(replica);
        let lease = Lease {
            entity,
            instance,
            token,
            sender: self.sender.clone(),
            leave: Some(leave),
            pending: Arc::clone(&pending),
            game: game.clone(),
            leave_kind: crate::social::LeaveKind::default(),
        };
        let (reply, answer) = oneshot::channel();
        self.sender
            .try_send(Command::Join {
                entity,
                instance,
                token,
                profile,
                pending,
                reply,
                game,
                social,
            })
            .map_err(|_| io::Error::new(io::ErrorKind::WouldBlock, "replication ingress"))?;
        let inbox = answer
            .await
            .map_err(|_| io::Error::other("replication directory stopped"))??;
        Ok((lease, inbox))
    }
    pub async fn shutdown(&self) -> io::Result<()> {
        let mut task = self.task.lock().await;
        if let Some(join) = task.take() {
            let _ = self.sender.send(Command::Stop).await;
            join.await
                .map_err(|_| io::Error::other("replication directory task failed"))?;
        }
        Ok(())
    }
}

/// One world instance's membership and visibility indices. Every member here belongs to
/// a single instance, so all keys are `ChunkPos` and carry no instance id: an index can
/// never see a peer in another world. The `metrics` Arc is shared with the hub (a clone
/// of one allocation), so counters stay global while index logic stays per-instance.
#[derive(Default)]
struct CriticalEvents {
    bytes: usize,
    events: Vec<gameplay::Delivery>,
}
struct InstanceDir {
    sender: Option<mpsc::Sender<Command>>,
    block_deadlines: std::collections::BTreeSet<(Instant, i32)>,
    block_keys: HashMap<i32, Instant>,
    item_next: Instant,
    /// Epoch of the per-viewer position-wake throttle clock (monotonic
    /// millis; `AtomicU64` millis cannot wrap over an instance lifetime).
    wake_epoch: Instant,
    members: HashMap<i32, Member>,
    occupants: HashMap<ChunkPos, HashSet<i32>>,
    subscribers: HashMap<ChunkPos, HashSet<i32>>,
    /// Per-position sign state (SGN-01..03): the `SignBlockEntity` fields
    /// SmolMC mirrors hub-side — `allowedPlayerEditor` + stored front/back
    /// text (no BE store exists).
    signs: HashMap<[i32; 3], crate::signs::SignState>,
    drops: items::Drops,
    /// Campfire block entities (cooking/cooling tick pass).
    campfires: crate::campfire::Campfires,
    sim: entities::SimEntities,
    /// `MapIndex.getNextMapId:21-34`: starts at -1 and pre-increments, so the
    /// first map of a fresh instance is id 0.
    map_next_id: i32,
    /// `MapItemSavedData` store keyed by map id (`ServerLevel.getFreeMapId`
    /// consumers resolve through the item's `map_id` component).
    maps: HashMap<i32, maps::MapSavedData>,
    /// Framed maps driving the `ServerEntity.sendChanges:109-137` resend
    /// stream, keyed by the frame entity id.
    map_frames: HashMap<i32, maps::MapFrame>,
    /// Shared phase counter for the resend stream (LIMIT: vanilla's
    /// `ServerEntity.tickCount` is per-entity; SmolMC shares one 50-tick
    /// gate — the %10 fire × %5 decoration phase — across frames).
    map_frame_tick: u64,
    fluids: fluids::FluidSim,
    pub(super) mobs: mobs::MobStore,
    /// `VehicleEntity` synched-data batching: `ChunkMap.sendChanges` runs
    /// once per tick and a hit landing in the same tick as the decay
    /// merges into the final value (the `hurtTime`/`damage` sends).
    veh_pending: HashMap<i32, mobs::VehSync>,
    /// Attacks on `VehicleEntity` queued for the next world tick's action
    /// phase: `tickChildren` handles packets after the entity ticks, so
    /// the hit sees the decayed values and joins their tick's flush.
    pending_vehicle_hits: Vec<mobs::PendingVehHit>,
    /// Per-victim `LivingEntity.DATA_ARROW_COUNT` (metadata index 12),
    /// grown by every damaging arrow hit (`AbstractArrow.onHitEntity`).
    arrow_counts: HashMap<i32, i32>,
    /// `EnderDragon` part ids → dragon id: the eight parts are constructed
    /// right after the dragon (ids dragon+1..+8) and are registered
    /// entities (`getEntity` resolves them); attacks redirect through
    /// `EnderDragon.hurt(level, part, source, damage)`.
    dragon_parts: HashMap<i32, i32>,
    /// `(rider, vehicle)` pairs whose `SetPassengers` waits for the next
    /// world tick's flush: a `/ride` command's success feedback precedes
    /// the packet (the fixture reads it after the feedback mark).
    ride_sync_pending: Vec<(i32, i32)>,
    /// `LivingEntity.recentKineticEnemies`: per-wielder stab memory for the
    /// kinetic contact cooldown (`wasRecentlyStabbed`, 10 ticks).
    spear_stabbed: HashMap<(i32, i32), Instant>,
    ui: ui::UiState,
    day_time: i64,
    time_rate: f32,
    time_paused: bool,
    time_anchor: Instant,
    /// `partialTick` of the overworld clock at `time_anchor`.
    time_partial: f64,
    /// The End clock; `None` while it still ticks in step with the
    /// overworld clock (both start together, `ServerClockManager.init`).
    end_clock: Option<ClockCell>,
    game_time: i64,
    clock_id: i32,
    shared_clock: Option<crate::SharedWorldClock>,
    /// This world's game rules (one atomic load per read).
    pub(super) rules: Arc<crate::gamerules::GameRules>,
    /// `advance_time` is false: the clock holds `day_time`.
    time_frozen: bool,
    env: Option<Arc<crate::env::WorldEnv>>,
    /// `spawn-protection` (shared with the command core).
    protection: Option<Arc<crate::properties::SpawnProtection>>,
    env_due: Option<Instant>,
    /// Sleeping members (`replication/sleep.rs`).
    sleepers: HashMap<i32, sleep::Sleeper>,
    sleep_status: sleep::SleepStatus,
    sleep_due: Option<Instant>,
    /// A joining member entered the player set
    /// (`ChunkArea.onTrackingStart`, `ServerLevel.java:2061-2070`): the
    /// sleep-status recount is deferred to the next world pass so the
    /// overlay lands after the joiner becomes visible.
    sleep_join_pending: bool,
    /// Bed `occupied` changes waiting for the terrain pipeline.
    bed_edits: Vec<([i32; 3], bool)>,
    /// Portal blocks lit or broken by command edits, waiting likewise.
    portal_edits: Vec<([i32; 3], smolmc_world::Material)>,
    /// `SculkSensorBlockEntity` listener registry (`replication/vibration.rs`).
    vibration: vibration::VibrationSim,
    /// Dispenser block state of `/setblock`-placed dispensers: the
    /// `TRIGGERED` flag and the `Items` container
    /// (`replication/command_blocks.rs`).
    dispensers: HashMap<[i32; 3], command_blocks::DispenserState>,
    sync_next: Instant,
    item_packets: HashMap<i32, Vec<Vec<u8>>>,
    item_dirty: HashSet<i32>,
    item_equipment: HashSet<i32>,
    item_refill: HashSet<i32>,
    critical_batch: std::cell::RefCell<Option<HashMap<i32, CriticalEvents>>>,
    item_count: Arc<std::sync::atomic::AtomicUsize>,
    reliable_bytes: Arc<std::sync::atomic::AtomicUsize>,
    metrics: Arc<Metrics>,
}

/// Thin per-instance-agnostic orchestrator: a single directory task hosts every world.
/// The `WorldId` in each command selects which `InstanceDir` handles it; a fully empty
/// instance is dropped wholesale so its indices cannot be reused by another world.
struct Directory {
    sender: Option<mpsc::Sender<Command>>,
    fanout_credit: f64,
    fanout_at: Instant,
    instances: HashMap<WorldId, InstanceDir>,
    item_count: Arc<std::sync::atomic::AtomicUsize>,
    reliable_bytes: Arc<std::sync::atomic::AtomicUsize>,
    item_due: std::collections::BTreeSet<(Instant, WorldId)>,
    item_scheduled: HashMap<WorldId, Instant>,
    default_clock: Option<(WorldId, crate::SharedWorldClock)>,
    /// Server start: the `PlayerList.tick` latency broadcast grid.
    latency_epoch: Instant,
    latency_next: Option<Instant>,
    env: Option<Arc<crate::env::Registry>>,
    protection: Option<Arc<crate::properties::SpawnProtection>>,
    metrics: Arc<Metrics>,
    /// EXT-5 D3: Arc clone of the standalone observer holder (set at
    /// spawn). The catalog lock is never taken inside this task; the
    /// holder's own lock is held only for cheap reads, never across a
    /// callback. `None` only for a directory that never received the
    /// clone (not a production path).
    observers: Option<Arc<TickObserverRegistry>>,
}
impl Directory {
    fn new(metrics: Arc<Metrics>) -> Self {
        Self {
            latency_epoch: Instant::now(),
            latency_next: None,
            fanout_credit: 8192.,
            fanout_at: Instant::now(),
            sender: None,
            instances: HashMap::new(),
            item_count: Arc::default(),
            reliable_bytes: Arc::default(),
            item_due: Default::default(),
            item_scheduled: HashMap::new(),
            default_clock: None,
            env: None,
            protection: None,
            metrics,
            observers: None,
        }
    }
    async fn run(mut self, mut receiver: mpsc::Receiver<Command>) {
        // O4a backlog-depth-adaptive drain: two loop-local budget knobs (no new
        // shared state, no ingress atomics). A sustained command backlog saturates
        // the inner drain's cap/window; AIMD grows both together (the cap binds
        // first per O1) toward 128 cmds / 4 ms so drain follows arrival, and an
        // empty queue shrinks them back toward the 32 / 1 ms base. The ceilings
        // are the safety bound; the combat break and yield-per-outer-iteration
        // are unchanged (O4a is not O2 — no priority reordering).
        let mut budget: usize = 32;
        let mut window = std::time::Duration::from_millis(1);
        'commands: loop {
            let due = self.item_due.first().map(|e| e.0);
            // `PlayerList.tick` latency broadcast: scheduled only while
            // someone is online (zero idle work).
            if self.metrics.active_replicas.load(Relaxed) == 0 {
                self.latency_next = None;
            } else if self.latency_next.is_none() {
                self.latency_next = Some(social::next_latency(self.latency_epoch, Instant::now()));
            }
            let latency_due = self.latency_next;
            let command = tokio::select! {
                command=receiver.recv()=>{let Some(c)=command else{break;};c},
                _=async {if let Some(due)=latency_due{tokio::time::sleep_until(due).await}else{std::future::pending::<()>().await}}=>{
                    for index in self.instances.values() {
                        index.broadcast_latency();
                    }
                    self.latency_next = Some(social::next_latency(self.latency_epoch, Instant::now()));
                    continue;
                },
                _=async {if let Some(due)=due{tokio::time::sleep_until(due).await}else{std::future::pending::<()>().await}}=>{
                    let now=Instant::now();
                    if let Some((_,world))=self.item_due.pop_first(){
                        self.run_item_pass(world, now);
                    }
                    tokio::task::yield_now().await;continue;
                }
            };
            let mut combat = matches!(&command, Command::Action { .. });
            if !self.command(command) {
                break;
            }
            let start = Instant::now();
            let mut drained = 0usize;
            // Set only when the inner loop stops on try_recv Err (queue drained
            // empty). A cap/window/natural-exhaustion exit leaves it false and is
            // the saturation signal (a backlog remains).
            let mut ended_by_empty = false;
            for _ in 1..budget {
                // A sweep may produce reliable state for many recipients. Let
                // their existing writers drain before the next gameplay action;
                // retaining movement batching and the same bounded queue sizes.
                if combat || start.elapsed() >= window {
                    break;
                }
                let Ok(command) = receiver.try_recv() else {
                    ended_by_empty = true;
                    break;
                };
                combat = matches!(&command, Command::Action { .. });
                drained += 1;
                if !self.command(command) {
                    break 'commands;
                }
            }
            // AIMD update (o4a memo §(a)): grow on saturation only when the batch
            // was near-full (drained >= budget*3/4); shrink on an empty queue. Cap
            // and window scale together; ceilings 128 / 4 ms, floors 32 / 1 ms.
            if ended_by_empty {
                budget = (budget / 2).max(32);
                window = (window / 2).max(std::time::Duration::from_millis(1));
            } else if drained * 4 >= budget * 3 {
                budget = (budget * 2).min(128);
                window = (window * 2).min(std::time::Duration::from_millis(4));
            }
            tokio::task::yield_now().await;
        }
        self.metrics.active_replicas.store(0, Relaxed);
        self.metrics.visible_edges.store(0, Relaxed);
    }
    /// Runs one due world pass for `world` at virtual instant `now`: the
    /// extracted body of the run loop's deadline branch (block deadlines →
    /// fluids → env → items/sim/mobs/shoulders/vehicles/hazards/vibration →
    /// sleep → flushes), then re-prunes and re-schedules.
    ///
    /// Shared with the `ControlWorld` Summon arm so a `/summon` applied at
    /// instant `T` runs any pass due at `T` BEFORE the entity is added:
    /// vanilla `EntityTickList.add` during `forEach`
    /// (`ServerLevel.tickChildren`, `unz/net/minecraft/world/level/entity/
    /// EntityTickList.java` `ensureActiveIsNotIterated` swaps the maps, so
    /// the in-flight iterator never visits the new entity) proves a freshly
    /// added entity is never ticked by the pass its addition landed in — the
    /// first own-tick is the first pass strictly after the summon. Without
    /// this ordering a catch-up pass at the summon instant ages the entity
    /// one extra tick (e.g. `WindCharge.noDeflectTicks`
    /// `unz/net/minecraft/world/entity/projectile/hurtingprojectile/windcharge/WindCharge.java:29`).
    fn run_item_pass(&mut self, world: WorldId, now: Instant) {
        self.item_scheduled.remove(&world);
        if let Some(index) = self.instances.get_mut(&world) {
            index.critical_batch.replace(Some(HashMap::new()));
            index.process_block_deadlines(now);
            if let Some(ctx) = index.world_ctx() {
                index.sim_tick_fluids(&ctx, now);
            }
            // `ServerLevel.tick` advances the weather (and
            // time/border) BEFORE `tickChildren`, so an
            // entity tick this tick sees the ramp value its
            // own packets carry.
            index.env_tick(now);
            // `CampfireBlock.getTicker` block-entity pass: cooks lit
            // campfire food every tick, cools unlit progress by 2/tick.
            index.campfire_tick(now);
            if now >= index.item_next {
                index.item_tick(now);
                index.sim_tick(now);
                index.sim_tick_spear_use(now);
                index.sim_tick_bundle_use(now);
                if let Some(ctx) = index.world_ctx() {
                    index.sim_tick_mobs(&ctx, now);
                }
                // `Player.hurtServer` → `removeEntitiesOnShoulder`
                // queued by `hurt_phase`: the
                // `timeEntitySatOnShoulder + 20 < gameTime`
                // window is evaluated with the world tick.
                index.sim_tick_shoulders(now);
                // `tickChildren`: packets after the entity
                // ticks, then one `sendChanges` pass for the
                // batched `VehicleEntity` data.
                index.process_pending_vehicle_hits(now);
                index.flush_vehicle_sync();
                index.flush_ride_sync();
                index.tick_ride_state();
                index.sim_tick_hazards(now);
                // `ServerLevel.tickChildren`: the sculk
                // sensors' vibration pass runs with the
                // world tick.
                index.vibration_tick(now);
                // `ChunkMap`/`ServerEntity.sendChanges` frame-path map
                // resends ride the same per-tick pass.
                index.map_frame_tick_pass();
                index.item_next = now + std::time::Duration::from_millis(50);
            }
            index.sleep_tick(now);
            // `ChunkArea.onTrackingStart`: the deferred sleep-status
            // recount of a joining member runs on this pass.
            if std::mem::take(&mut index.sleep_join_pending) {
                index.update_sleeping_list(None);
            }
            index.flush_critical_batch();
            index.flush_items(world);
            // EXT-5 D1/D2: the single settled-state observation site —
            // after the pass's egress flush (`flush_items`) and before
            // `prune_empty` removes the instance identity. Observers get
            // an immutable pre-built snapshot; the standalone holder's
            // lock is never held across a callback and the catalog lock
            // is never taken here (D3). The empty registry is the
            // disabled identity: one len check, zero allocation (D6).
            if let Some(observers) = &self.observers {
                observers.notify(&TickContext {
                    world,
                    instance_present: true,
                    members: index.members.len(),
                    drops_pending: index.drops.entities.len(),
                    sim_empty: index.sim.is_empty(),
                    egress_dispatched: true,
                });
            }
        }
        self.prune_empty(world);
        self.schedule_items(world);
    }
    fn schedule_items(&mut self, world: WorldId) {
        let desired = self.instances.get(&world).and_then(|i| {
            if i.members.is_empty() {
                // Furnace drops wait at rest for players or expiry. No physics
                // or pickup ticks are needed while the instance is empty; a
                // scheduled sensor transition still keeps it ticking.
                let drops = i.drops.next_expiry();
                let vibration = i.vibration.next_due();
                return [drops, vibration].into_iter().flatten().min();
            }
            let items = (!i.drops.entities.is_empty()
                || !i.sim.is_empty()
                || !i.mobs.is_empty()
                || i.has_active_hazards()
                // `SculkSensorBlock.getTicker`: a registered sculk sensor
                // ticks its vibration queue every tick, so the instance
                // keeps ticking while a listener exists.
                || i.vibration.has_sensors()
                // `LivingEntity.updateUsingItem`: a spear in use runs its
                // contact pass every tick, so the instance must keep ticking.
                || i.has_active_spear_use()
                // `LivingEntity.updateUsingItem`: a bundle in use runs its
                // `onUseTick` drop pass every tick (BUN-02).
                || i.has_active_bundle_use()
                // `Player.hurtServer` queued a `removeEntitiesOnShoulder`
                // removal: the 20-tick window is evaluated with the world
                // tick, so the instance keeps ticking even though the
                // sitting parrot is no longer in the mob list.
                || i.has_pending_shoulder_drop())
            .then_some(i.item_next);
            let fluid = i.fluids.next_due();
            let block = i.block_deadlines.first().map(|e| e.0);
            let env = i.env_next_due();
            let sleep = i.sleep_next_due();
            // A sensor's activation travel time or phase deadline keeps the
            // instance ticking (`SculkSensorBlock.scheduleTick`).
            let vibration = i.vibration.next_due();
            [items, fluid, block, env, sleep, vibration]
                .into_iter()
                .flatten()
                .min()
        });
        let old = self.item_scheduled.get(&world).copied();
        if old == desired {
            return;
        }
        if let Some(old) = self.item_scheduled.remove(&world) {
            self.item_due.remove(&(old, world));
        }
        if let Some(due) = desired {
            self.item_due.insert((due, world));
            self.item_scheduled.insert(world, due);
        }
    }
    fn ensure_instance(&mut self, instance: WorldId) -> &mut InstanceDir {
        let default_clock = self.default_clock.clone();
        match self.instances.entry(instance) {
            std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
            std::collections::hash_map::Entry::Vacant(v) => {
                let mut index = InstanceDir::new(Arc::clone(&self.metrics));
                if let Some(env) = &self.env {
                    index.env_attach(env.world(instance));
                }
                index.protection = self.protection.clone();
                index.item_count = Arc::clone(&self.item_count);
                index.reliable_bytes = Arc::clone(&self.reliable_bytes);
                index.sender = self.sender.clone();
                index.rules = crate::gamerules::of(instance);
                index.time_frozen = !index.rules.bool(crate::gamerules::Rule::AdvanceTime);
                if let Some((target_id, clock)) = default_clock
                    && instance == target_id
                {
                    let (day_time, paused, _) = *clock.lock().unwrap();
                    index.day_time = day_time;
                    index.time_paused = paused;
                    index.shared_clock = Some(clock);
                }
                if let Some(live) = index.env.as_ref().and_then(|e| e.clocks()) {
                    let now = Instant::now();
                    let (game_time, ow, end) = live.at(now, index.time_frozen);
                    index.game_time = game_time;
                    index.day_time = ow.0;
                    index.time_partial = ow.1;
                    index.time_rate = ow.2;
                    index.time_paused = ow.3;
                    index.time_anchor = now;
                    index.end_clock = end.map(|e| ClockCell {
                        total: e.0,
                        partial: e.1,
                        anchor: now,
                        rate: e.2,
                        paused: e.3,
                    });
                }
                v.insert(index)
            }
        }
    }
    fn prune_empty(&mut self, world: WorldId) {
        if self.instances.get(&world).is_some_and(|i| {
            i.members.is_empty()
                && !i.drops.keeps_instance()
                && !i.vibration.keeps_instance()
                && i.ui.is_empty()
                && i.mobs.is_empty()
                // Live sim entities (TNT, arrows, falling blocks, ...) survive
                // the zero-idle freeze in memory until a member rejoins; an
                // empty-member instance holding them must not be pruned, or
                // they are lost (entity loss, worse than the freeze). This
                // mirrors the non-empty branch of `schedule_items`, which
                // already treats `!i.sim.is_empty()` as instance-retaining.
                && i.sim.is_empty()
                && i.day_time == 6000
                && !i.time_paused
                && i.end_clock.is_none()
        }) {
            if let Some(env) = self.instances.remove(&world).and_then(|i| i.env) {
                env.suspend();
            }
            if let Some(due) = self.item_scheduled.remove(&world) {
                self.item_due.remove(&(due, world));
            }
        }
    }
    fn command(&mut self, command: Command) -> bool {
        let touched = match &command {
            Command::Join { instance, .. }
            | Command::Update { instance, .. }
            | Command::Chat { instance, .. }
            | Command::Action { instance, .. }
            | Command::BlockComplete { instance, .. }
            | Command::SurvivalDamage { instance, .. }
            | Command::ControlWorld { instance, .. }
            | Command::ControlPlayer { instance, .. }
            | Command::SyncDeadline { instance, .. } => Some(*instance),
            Command::Leave(instance, ..) | Command::LeaveAs(instance, ..) => Some(*instance),
            Command::Stop => None,
        };
        match command {
            Command::Join {
                entity,
                instance,
                token,
                profile,
                pending,
                reply,
                game,
                social,
            } => {
                if self.metrics.active_replicas.load(Relaxed) >= PLAYER_CAPACITY {
                    let _ = reply.send(Err(invalid("global replica capacity")));
                    return true;
                }
                let index = self.ensure_instance(instance);
                let _ =
                    reply.send(index.join_listed(entity, token, profile, pending, game, social));
            }
            Command::Update {
                entity,
                instance,
                token,
            } => {
                if let Some(index) = self.instances.get_mut(&instance) {
                    index.update(entity, token);
                }
            }
            Command::Chat {
                entity,
                instance,
                token,
                packet,
                others_only,
            } => {
                if let Some(index) = self.instances.get_mut(&instance)
                    && index.members.get(&entity).is_some_and(|m| m.token == token)
                {
                    let now = Instant::now();
                    self.fanout_credit = (self.fanout_credit
                        + now.duration_since(self.fanout_at).as_secs_f64() * 8192.)
                        .min(8192.);
                    self.fanout_at = now;
                    if self.fanout_credit >= index.members.len() as f64 {
                        self.fanout_credit -= index.members.len() as f64;
                        index.broadcast(packet, others_only.then_some(entity));
                    }
                }
            }
            Command::Action {
                entity,
                instance,
                token,
                action,
                source,
                damage_type,
                movement,
                at,
            } => {
                #[cfg(test)]
                crate::perf::ACTION_PROCESS.record(at.elapsed().as_micros() as u64);
                #[cfg(not(test))]
                let _ = at;
                if matches!(action, pvp::Action::Drop { .. })
                    && self
                        .instances
                        .get(&instance)
                        .is_some_and(|i| i.members.get(&entity).is_some_and(|m| m.token == token))
                {
                    // The same ordering the ControlWorld Summon arm applies:
                    // `Player.drop` adds the `ItemEntity` outside any level-tick
                    // iteration, so a pass due at the drop instant must run
                    // BEFORE the entity is added — the catch-up pass must not
                    // age it (the first own-tick is the first pass strictly
                    // after the drop; `ItemEntity.tick` `++age`/`age >= 6000`).
                    let now = Instant::now();
                    let due = self
                        .item_due
                        .range(..=(now, instance))
                        .rev()
                        .find(|(_, w)| *w == instance)
                        .copied();
                    let stale = self
                        .instances
                        .get(&instance)
                        .is_some_and(|i| i.item_next <= now);
                    if let Some(entry) = due {
                        self.item_due.remove(&entry);
                    }
                    if due.is_some() || stale {
                        self.run_item_pass(instance, now);
                    }
                }
                if let Some(index) = self.instances.get_mut(&instance)
                    && index.members.get(&entity).is_some_and(|m| m.token == token)
                {
                    index.critical_batch.replace(Some(HashMap::new()));
                    index.action_movement(entity, action, source, damage_type, movement);
                    index.flush_critical_batch();
                }
            }
            Command::BlockComplete {
                instance,
                entity,
                token,
                game,
                ok,
                mut outcome,
            } => {
                if items::complete_inventory(&game, ok, &mut outcome)
                    && let Some(index) = self.instances.get_mut(&instance)
                {
                    let attached = index.members.get(&entity).is_some_and(|m| m.token == token);
                    if attached || outcome.furnace.is_some() || outcome.bucket.is_some() {
                        index.critical_batch.replace(Some(HashMap::new()));
                        index.block_committed(attached.then_some(entity), ok, *outcome);
                        if attached {
                            index.replay_deferred(entity);
                            index.sync_block_deadline(entity);
                        }
                        index.flush_critical_batch();
                    }
                }
            }
            Command::SurvivalDamage {
                entity,
                instance,
                token,
                damage,
                damage_type,
            } => {
                if let Some(index) = self.instances.get_mut(&instance)
                    && index.members.get(&entity).is_some_and(|m| m.token == token)
                {
                    index.critical_batch.replace(Some(HashMap::new()));
                    // `LivingEntity.causeFallDamage` (`LivingEntity.java:1917-1922`):
                    // dmg > 0 → playSound(getFallDamageSound(dmg), 1.0, 1.0) FIRST
                    // (dmg > 4 → big, `LivingEntity.java:1779-1781`) +
                    // playBlockFallSound (grass SoundType, vol 0.5, pitch
                    // 0.75), THEN hurt. Player.playSound excludes the faller —
                    // viewers only.
                    if crate::death::is_fall(damage_type) && damage > 0. {
                        let pos = index.members[&entity]
                            .pending
                            .lock()
                            .unwrap()
                            .latest
                            .state
                            .position;
                        let name = if damage > 4.0 {
                            "entity.player.big_fall"
                        } else {
                            "entity.player.small_fall"
                        };
                        index.voice_with(entity, pos, name, 1.0, 1.0);
                        index.voice_with(entity, pos, "block.grass.fall", 0.5, 0.75);
                    }
                    // Fall damage from a move packet: handled with the
                    // client's packets, before the tick's cooldown decrement.
                    index.apply_damage(
                        entity,
                        damage,
                        gameplay::HitSource::environment(damage_type),
                        false,
                        true,
                        Instant::now(),
                    );
                    index.flush_critical_batch();
                }
            }
            Command::ControlWorld { instance, op } => {
                if matches!(op, WorldOp::Summon { .. } | WorldOp::SpawnMob { .. }) {
                    // `SummonCommand.createEntity` adds the entity outside
                    // any level-tick iteration, and `EntityTickList.add`
                    // during `forEach` (`ensureActiveIsNotIterated` swaps
                    // the maps) is never visited by the in-flight pass: a
                    // pass due at the summon instant must run BEFORE the
                    // entity is added, so the catch-up tick cannot age it.
                    // The first own-tick of a summoned entity is the first
                    // pass strictly after the summon (`WindCharge
                    // .noDeflectTicks`, `unz/net/minecraft/world/entity/projectile/hurtingprojectile/windcharge/WindCharge.java:29`).
                    // Covers both a late deadline entry and a stale
                    // `item_next` left by a zero-idle quiet world (the
                    // epilogue `schedule_items` would otherwise insert the
                    // stale instant and catch up AFTER the spawn).
                    let now = Instant::now();
                    let due = self
                        .item_due
                        .range(..=(now, instance))
                        .rev()
                        .find(|(_, w)| *w == instance)
                        .copied();
                    let stale = self
                        .instances
                        .get(&instance)
                        .is_some_and(|i| i.item_next <= now);
                    if let Some(entry) = due {
                        self.item_due.remove(&entry);
                    }
                    if due.is_some() || stale {
                        self.run_item_pass(instance, now);
                    }
                }
                let index = self.ensure_instance(instance);
                index.critical_batch.replace(Some(HashMap::new()));
                index.handle_world_op(op);
                index.flush_critical_batch();
                self.prune_empty(instance);
            }
            Command::ControlPlayer {
                entity,
                instance,
                op,
            } => {
                if let Some(index) = self.instances.get_mut(&instance) {
                    index.critical_batch.replace(Some(HashMap::new()));
                    index.handle_player_op(entity, op);
                    index.flush_critical_batch();
                }
            }
            Command::SyncDeadline {
                entity,
                instance,
                token,
            } => {
                if let Some(index) = self.instances.get_mut(&instance)
                    && index.members.get(&entity).is_some_and(|m| m.token == token)
                {
                    index.sync_block_deadline(entity);
                }
            }
            Command::Leave(instance, entity, token) => {
                if let Some(index) = self.instances.get_mut(&instance) {
                    index.leave_as(entity, token, crate::social::LeaveKind::Quit);
                }
            }
            Command::LeaveAs(instance, entity, token, kind) => {
                if let Some(index) = self.instances.get_mut(&instance) {
                    index.leave_as(entity, token, kind);
                }
            }
            Command::Stop => return false,
        }
        if let Some(instance) = touched {
            self.prune_empty(instance);
            if let Some(index) = self.instances.get_mut(&instance) {
                index.flush_items(instance);
            }
            self.schedule_items(instance);
        }
        if self.instances.is_empty() {
            self.instances = HashMap::new();
        }
        true
    }
}
struct Member {
    token: u64,
    pending: Arc<SlotMutex<Pending>>,
    profile: Arc<Profile>,
    peer: Arc<Peer>,
    state: watch::Sender<Replica>,
    roster: watch::Sender<Arc<Vec<Arc<Peer>>>>,
    chat: mpsc::Sender<Arc<[u8]>>,
    wake: Arc<Notify>,
    /// Monotonic millis (since `InstanceDir::wake_epoch`) at which the
    /// position-notify loop may next wake this member; 0 = free. Bounds
    /// per-viewer position-wake rate to <= 20/s (storm model:
    /// `.agent-state/agent/runs/perf-b3/hub-cost-fix-designs-scout-memo.md`
    /// item 3). Roster-identity/chat/slow-viewer-close wakes do not
    /// consult this field.
    wake_next: std::sync::atomic::AtomicU64,
    closed: watch::Sender<bool>,
    visible: HashSet<i32>,
    item_visible: HashSet<i32>,
    reliable_bytes: Arc<std::sync::atomic::AtomicUsize>,
    deferred: std::collections::VecDeque<(pvp::Action, ActionSource, i32, Option<[f64; 3]>)>,
    viewers: HashSet<i32>,
    game: Option<gameplay::Shared>,
    critical: Option<mpsc::Sender<gameplay::Delivery>>,
    /// Tab-list state; `None` for members outside the player list.
    presence: Option<Arc<crate::social::Presence>>,
    /// Lava contact at this member's LAST hazard pass (`sim_tick_hazards`),
    /// for the exit-tick re-ignition sweep. Per-pass state: the ingress-side
    /// `sim_player_fluid_contact` flips `game.in_lava` between passes and
    /// must not update this — it would erase the previous pass's observation.
    lava_prev_pass: bool,
    /// Set by `ignite_player` when a 0→>0 `fire_ticks` transition landed in
    /// a tick whose hazard pass already ran for this member
    /// (`hazard_pass_tick` == the ignite's world tick): the next pass must
    /// publish the on-fire flag transition in the marking pass itself
    /// (vanilla flushes the dirty flag in the same tick's `ChunkMap` pass).
    /// Consumed by `sim_tick_hazards`.
    fire_ignite_between_passes: bool,
    /// World tick (`InstanceDir::current_game_time`) of the latest hazard
    /// pass that processed this member; `None` = no pass yet.
    hazard_pass_tick: Option<i64>,
}

impl InstanceDir {
    fn new(metrics: Arc<Metrics>) -> Self {
        Self {
            sender: None,
            block_deadlines: Default::default(),
            block_keys: HashMap::new(),
            item_next: Instant::now() + std::time::Duration::from_millis(50),
            wake_epoch: Instant::now(),
            members: HashMap::new(),
            occupants: HashMap::new(),
            subscribers: HashMap::new(),
            signs: HashMap::new(),
            drops: items::Drops::default(),
            campfires: crate::campfire::Campfires::default(),
            sim: entities::SimEntities::default(),
            map_next_id: -1,
            maps: HashMap::new(),
            map_frames: HashMap::new(),
            map_frame_tick: 0,
            dispensers: HashMap::new(),
            fluids: fluids::FluidSim::default(),
            mobs: mobs::MobStore::default(),
            veh_pending: HashMap::new(),
            pending_vehicle_hits: Vec::new(),
            arrow_counts: HashMap::new(),
            dragon_parts: HashMap::new(),
            ride_sync_pending: Vec::new(),
            spear_stabbed: HashMap::new(),
            ui: ui::UiState::default(),
            day_time: 6000,
            time_rate: 0.0,
            time_paused: false,
            time_anchor: Instant::now(),
            time_partial: 0.0,
            end_clock: None,
            game_time: 0,
            clock_id: 0,
            shared_clock: None,
            rules: Arc::clone(&crate::gamerules::DEFAULT),
            time_frozen: false,
            env: None,
            protection: None,
            env_due: None,
            sleepers: HashMap::new(),
            sleep_status: Default::default(),
            sleep_due: None,
            sleep_join_pending: false,
            bed_edits: Vec::new(),
            portal_edits: Vec::new(),
            vibration: vibration::VibrationSim::new(),
            sync_next: Instant::now() + std::time::Duration::from_secs(1),
            item_packets: HashMap::new(),
            item_dirty: HashSet::new(),
            item_equipment: HashSet::new(),
            item_refill: HashSet::new(),
            critical_batch: std::cell::RefCell::new(None),
            item_count: Arc::default(),
            reliable_bytes: Arc::default(),
            metrics,
        }
    }
    #[cfg(test)]
    fn join_pending(
        &mut self,
        entity: i32,
        token: u64,
        profile: Arc<Profile>,
        pending: Arc<SlotMutex<Pending>>,
    ) -> io::Result<Inbox> {
        self.join_listed(entity, token, profile, pending, None, None)
    }
    #[cfg(test)]
    fn join_with_game(
        &mut self,
        entity: i32,
        token: u64,
        profile: Arc<Profile>,
        pending: Arc<SlotMutex<Pending>>,
        game: Option<gameplay::Shared>,
    ) -> io::Result<Inbox> {
        self.join_listed(entity, token, profile, pending, game, None)
    }
    fn join_listed(
        &mut self,
        entity: i32,
        token: u64,
        profile: Arc<Profile>,
        pending: Arc<SlotMutex<Pending>>,
        game: Option<gameplay::Shared>,
        social: Option<crate::social::Joining>,
    ) -> io::Result<Inbox> {
        if self.members.len() >= PLAYER_CAPACITY || self.members.contains_key(&entity) {
            return Err(invalid("duplicate/capacity replica"));
        }
        let initial = pending.lock().unwrap_or_else(|e| e.into_inner()).latest;
        let (state, state_rx) = watch::channel(initial);
        let peer = Arc::new(Peer {
            entity,
            uuid: profile.uuid,
            state: state_rx,
            game: game.clone(),
        });
        let (roster, roster_rx) = watch::channel(Arc::new(Vec::new()));
        let (chat, chat_rx) = mpsc::channel(CHAT_CAPACITY);
        let wake = Arc::new(Notify::new());
        let (closed, closed_rx) = watch::channel(false);
        let (critical, critical_rx) = if game.is_some() {
            let (tx, rx) = mpsc::channel(gameplay::QUEUE);
            (Some(tx), Some(rx))
        } else {
            (None, None)
        };
        let resume_fluids = self.members.is_empty();
        self.members.insert(
            entity,
            Member {
                token,
                pending,
                profile,
                peer,
                state,
                roster,
                chat,
                wake: Arc::clone(&wake),
                wake_next: std::sync::atomic::AtomicU64::new(0),
                closed,
                visible: HashSet::new(),
                item_visible: HashSet::new(),
                reliable_bytes: Arc::default(),
                deferred: Default::default(),
                viewers: HashSet::new(),
                game,
                critical,
                presence: social.as_ref().map(|s| Arc::clone(&s.presence)),
                lava_prev_pass: false,
                fire_ignite_between_passes: false,
                hazard_pass_tick: None,
            },
        );
        if resume_fluids && let Some(ctx) = self.world_ctx() {
            self.fluids.resume(&ctx.terrain, Instant::now());
        }
        self.metrics.active_replicas.fetch_add(1, Relaxed);
        if let Some((clock_id, survival)) = self
            .members
            .get(&entity)
            .and_then(|m| m.game.as_ref())
            .map(|g| {
                let g = g.lock().unwrap();
                (g.clock_id, g.survival)
            })
        {
            self.clock_id = clock_id;
            if survival && self.time_rate == 0.0 && !self.time_paused {
                let now = Instant::now();
                // SmolMC keeps its static 6000 as the start (vanilla
                // creates levels at 0; see docs/SERVER_PROPERTIES.md).
                self.rebase_overworld_clock(now);
                self.time_rate = 1.0;
                self.publish_clocks(now);
            }
            if self.day_time != 6000 || self.time_rate != 0.0 || self.end_clock.is_some() {
                // `sendLevelInfo`: `createFullSyncPacket` (both clocks).
                let now = Instant::now();
                let pkt = self.clock_full_sync(now);
                self.critical(entity, gameplay::Delivery::packets(None, vec![pkt]));
            }
        }
        if let Some(social) = &social {
            self.announce_join(entity, social.kind);
        }
        self.index_add(entity, initial);
        self.reconcile(entity);
        self.reconcile_target(entity);
        // `ChunkArea.onTrackingStart` (`ServerLevel.java:2061-2070`): the
        // joiner enters `players` and `updateSleepingPlayerList` runs. The
        // recount is deferred to the next world pass so the announcement
        // lands after the joiner becomes visible to the existing members
        // (the join-row window); the content is identical either way. Pull
        // the sleep deadline forward so the pass runs promptly instead of
        // waiting for a deep-sleep deadline that may be 101 ticks out.
        self.sleep_join_pending = true;
        let now = Instant::now();
        let pull = now + sleep::TICK;
        self.sleep_due = Some(self.sleep_due.map_or(pull, |d| d.min(pull)));
        let ui_pkts = self.ui.sync_to_joiner();
        if !ui_pkts.is_empty() {
            self.critical(entity, gameplay::Delivery::packets(None, ui_pkts));
        }
        Ok(Inbox {
            roster: roster_rx,
            chat: chat_rx,
            wake,
            closed: closed_rx,
            critical: critical_rx,
        })
    }
    fn index_add(&mut self, id: i32, r: Replica) {
        if !r.ready {
            return;
        }
        let pos = ChunkPos::from_position(r.state.position[0], r.state.position[2])
            .expect("validated session coordinates");
        self.occupants.entry(pos).or_default().insert(id);
        for pos in r.view.positions() {
            self.subscribers.entry(pos).or_default().insert(id);
        }
    }
    fn index_remove(&mut self, id: i32, r: Replica) {
        if !r.ready {
            return;
        }
        let pos = ChunkPos::from_position(r.state.position[0], r.state.position[2])
            .expect("validated session coordinates");
        remove_index(&mut self.occupants, pos, id);
        for pos in r.view.positions() {
            remove_index(&mut self.subscribers, pos, id);
        }
    }
    fn update(&mut self, id: i32, token: u64) {
        #[cfg(test)]
        let _timer = crate::perf::Timer::new(&crate::perf::DIRECTORY);
        let Some(member) = self.members.get(&id) else {
            return;
        };
        if member.token != token {
            // Stale lease: this Update belongs to a previous generation that re-joined the same entity id.
            // It must not mutate the current member; by construction this InstanceDir holds exactly one world.
            return;
        }
        if *member.closed.borrow() {
            return;
        }
        // Reset the ingress coalescing flag so a later update can be sent once more, and read
        // the latest snapshot that collapsed during the coalescing window. The slot is shared
        // with the lease (a clone of member.pending), so this reset clears the flag future updates consult.
        let mut next = {
            let mut slot = member.pending.lock().unwrap_or_else(|e| e.into_inner());
            slot.queued = false;
            slot.latest
        };
        let old = *member.state.borrow();
        next.version = old.version.wrapping_add(1);
        let old_pos = ChunkPos::from_position(old.state.position[0], old.state.position[2]);
        let new_pos = ChunkPos::from_position(next.state.position[0], next.state.position[2]);
        let changed_view = old.ready != next.ready || old.view != next.view;
        let changed_chunk = old.ready != next.ready || old_pos != new_pos;
        // Remove old memberships before publishing the new snapshot.
        if changed_view || changed_chunk {
            self.index_remove(id, old);
        }
        self.members[&id].state.send_replace(next);
        if changed_view || changed_chunk {
            self.index_add(id, next);
        }
        if changed_view {
            self.item_view(id);
            self.reconcile(id);
        }
        let moved = old.state.position != next.state.position;
        if changed_chunk || moved {
            // Tracking ranges are distances, so any move re-checks the
            // players that hold this chunk, in both directions.
            let mut candidates = HashSet::new();
            for pos in [old_pos, new_pos].into_iter().flatten() {
                if let Some(ids) = self.subscribers.get(&pos) {
                    candidates.extend(ids.iter().copied());
                }
            }
            candidates.extend(self.members[&id].viewers.iter().copied());
            candidates.extend(self.members[&id].visible.iter().copied());
            for other in candidates {
                self.reconcile_pair(other, id);
                if !changed_view {
                    self.reconcile_pair(id, other);
                }
            }
        }
        // Storm model (perf-b3 hub-cost memo item 3): every mover Update
        // notifies ALL its viewers, and post-s81 each consumed wake flushes
        // immediately (O(roster) scan). At 256 dense that is ~553k position
        // wakes/s hub-side and ~2,160 immediate flushes/s/session — the
        // ~100x flush-frequency amplification of the measured 1.394x
        // dense-pps regression. Throttle position wakes per viewer to
        // <= 20/s; the first wake in any window stays immediate. Roster
        // identity (publish_roster), chat and slow-viewer-close wakes are
        // NOT throttled, so s81's joiner-visibility invariant holds.
        const POSITION_WAKE_WINDOW_MS: u64 = 50;
        let now_ms = self.wake_now_ms();
        for viewer in &self.members[&id].viewers {
            let next = &self.members[viewer].wake_next;
            if now_ms >= next.load(Relaxed) {
                next.store(now_ms + POSITION_WAKE_WINDOW_MS, Relaxed);
                self.members[viewer].wake.notify_one();
            }
        }
        if next.ready && (old.state.position != next.state.position || !old.ready) {
            self.sim_player_fluid_contact(id, next.state);
        }
        self.metrics.replica_updates.fetch_add(1, Relaxed);
    }

    /// Monotonic millis since `wake_epoch` for the position-wake throttle.
    /// `tokio::time::Instant` is virtual time under paused test runtimes
    /// (window = one game tick, parity-preserving) and real time in
    /// production; u64 millis cannot wrap over an instance lifetime.
    fn wake_now_ms(&self) -> u64 {
        self.wake_epoch.elapsed().as_millis() as u64
    }

    fn reconcile_target(&mut self, id: i32) {
        let r = *self.members[&id].state.borrow();
        if !r.ready {
            return;
        }
        let pos = ChunkPos::from_position(r.state.position[0], r.state.position[2]).unwrap();
        let candidates: Vec<_> = self
            .subscribers
            .get(&pos)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        for viewer in candidates {
            self.reconcile_pair(viewer, id);
        }
    }
    fn reconcile_pair(&mut self, viewer: i32, target: i32) {
        if viewer == target {
            return;
        }
        let Some(member) = self.members.get(&viewer) else {
            return;
        };
        let view = *member.state.borrow();
        // `ServerPlayer.broadcastToPlayer`: a spectator is never sent to a
        // non-spectator, so a shooter cannot observe a spectator target.
        let spectator_mode = |id: i32| {
            self.members
                .get(&id)
                .and_then(|m| m.game.as_ref())
                .is_some_and(|g| g.lock().unwrap().mode == 3)
        };
        let spectator_hidden = spectator_mode(target) && !spectator_mode(viewer);
        let desired = !spectator_hidden
            && self.members.get(&target).is_some_and(|m| {
                let target = *m.state.borrow();
                target.ready && view.tracks_entity(target.state.position, PLAYER_TRACKING_CHUNKS)
            });
        if member.visible.contains(&target) == desired {
            return;
        }
        if desired {
            self.members
                .get_mut(&viewer)
                .unwrap()
                .visible
                .insert(target);
            self.members
                .get_mut(&target)
                .unwrap()
                .viewers
                .insert(viewer);
            let edges = self.metrics.visible_edges.fetch_add(1, Relaxed) + 1;
            self.metrics.peak_visible_edges.fetch_max(edges, Relaxed);
        } else {
            self.members
                .get_mut(&viewer)
                .unwrap()
                .visible
                .remove(&target);
            if let Some(m) = self.members.get_mut(&target) {
                m.viewers.remove(&viewer);
            }
            self.metrics.visible_edges.fetch_sub(1, Relaxed);
        }
        self.publish_roster(viewer);
    }
    fn publish_roster(&self, id: i32) {
        let mut roster: Vec<_> = self.members[&id]
            .visible
            .iter()
            .map(|peer| Arc::clone(&self.members[peer].peer))
            .collect();
        roster.sort_unstable_by_key(|peer| peer.entity);
        let member = &self.members[&id];
        member.roster.send_replace(Arc::new(roster));
        member.wake.notify_one();
    }
    fn reconcile(&mut self, id: i32) {
        let Some(member) = self.members.get(&id) else {
            return;
        };
        let r = *member.state.borrow();
        let mut desired = HashSet::new();
        if r.ready {
            for pos in r.view.positions().filter(|&p| r.view.tracks(p)) {
                if let Some(occupants) = self.occupants.get(&pos) {
                    desired.extend(occupants.iter().copied().filter(|&peer| {
                        peer != id
                            && self.members.get(&peer).is_some_and(|m| {
                                let target = *m.state.borrow();
                                target.ready
                                    && r.tracks_entity(
                                        target.state.position,
                                        PLAYER_TRACKING_CHUNKS,
                                    )
                            })
                    }));
                }
            }
        }
        if desired == member.visible {
            return;
        }
        let old = std::mem::replace(&mut self.members.get_mut(&id).unwrap().visible, desired);
        let desired = &self.members[&id].visible;
        let removed: Vec<_> = old.difference(desired).copied().collect();
        let added: Vec<_> = desired.difference(&old).copied().collect();
        for peer in removed {
            if let Some(m) = self.members.get_mut(&peer) {
                m.viewers.remove(&id);
            }
            self.metrics.visible_edges.fetch_sub(1, Relaxed);
        }
        for peer in added {
            self.members.get_mut(&peer).unwrap().viewers.insert(id);
            let edges = self.metrics.visible_edges.fetch_add(1, Relaxed) + 1;
            self.metrics.peak_visible_edges.fetch_max(edges, Relaxed);
        }
        self.publish_roster(id);
    }
    #[cfg(test)]
    fn leave(&mut self, id: i32, token: u64) {
        self.leave_as(id, token, crate::social::LeaveKind::Quit);
    }
    fn leave_as(&mut self, id: i32, token: u64, kind: crate::social::LeaveKind) {
        let Some(member) = self.members.get(&id) else {
            return;
        };
        if member.token != token {
            // Stale lease: this Leave belongs to a previous generation that re-joined the same entity id.
            // It must not remove the current member; by construction this InstanceDir holds exactly one world.
            return;
        }
        let listed = member.presence.is_some().then_some(member.profile.uuid);
        self.sleep_leave(id);
        self.announce_quit(id, kind);
        let member = &self.members[&id];
        let old = *member.state.borrow();
        self.index_remove(id, old);
        let member = self.members.remove(&id).unwrap();
        for item in &member.item_visible {
            if let Some(d) = self.drops.entities.get_mut(item) {
                d.viewers.remove(&id);
            }
        }
        self.item_packets.remove(&id);
        self.item_dirty.remove(&id);
        self.item_equipment.remove(&id);
        self.item_refill.remove(&id);
        self.sim.remove_viewer(id);
        self.mobs.remove_viewer(id);
        if let Some(at) = self.block_keys.remove(&id) {
            self.block_deadlines.remove(&(at, id));
        }
        for peer in &member.visible {
            if let Some(m) = self.members.get_mut(peer) {
                m.viewers.remove(&id);
            }
        }
        self.metrics
            .visible_edges
            .fetch_sub(member.visible.len(), Relaxed);
        for viewer in member.viewers {
            self.reconcile_pair(viewer, id);
        }
        self.metrics.active_replicas.fetch_sub(1, Relaxed);
        if let Some(uuid) = listed {
            self.announce_removed(uuid, kind);
        }
        if self.members.is_empty() {
            // Drop hash-table high-water capacity after the last active player.
            self.members = HashMap::new();
            self.occupants = HashMap::new();
            self.subscribers = HashMap::new();
        }
    }

    fn deliver(&self, id: i32, packet: Arc<[u8]>) {
        let member = &self.members[&id];
        if *member.closed.borrow() {
            return;
        }
        match member.chat.try_send(packet) {
            Ok(()) => {
                member.wake.notify_one();
                self.metrics.chat_deliveries.fetch_add(1, Relaxed);
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                if !member.closed.send_replace(true) {
                    self.metrics.slow_viewers.fetch_add(1, Relaxed);
                }
                member.wake.notify_one();
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                member.closed.send_replace(true);
            }
        }
    }
}
fn remove_index(index: &mut HashMap<ChunkPos, HashSet<i32>>, pos: ChunkPos, id: i32) {
    if let Some(ids) = index.get_mut(&pos) {
        ids.remove(&id);
        if ids.is_empty() {
            index.remove(&pos);
        }
    }
}

struct Sent {
    version: u64,
    /// Last seen (crouching, sprinting): pose metadata is sent on change.
    pose: (bool, bool),
    /// Vanilla `ServerEntity` movement state as this viewer has it: the delta
    /// base moves only with a position packet this viewer was sent. SmolMC
    /// viewers coalesce snapshots (a slow viewer skips versions), so the base
    /// is per viewer; one that sees every version gets vanilla's packets.
    tracker: presence::MoveTracker,
}
/// Small packet buffers kept for reuse once flushed, so movement packets are
/// encoded without allocating.
const POOLED_BUFFERS: usize = smolmc_network::transport::BATCH_PACKETS;
#[derive(Default)]
pub struct View {
    sent: HashMap<i32, Sent>,
    removals: Vec<i32>,
    last_roster: Option<Arc<Vec<Arc<Peer>>>>,
    packets: Vec<Vec<u8>>,
    pool: Vec<Vec<u8>>,
    packet_bytes: usize,
    #[cfg(test)]
    ages: Vec<Instant>,
    #[cfg(test)]
    sampled: usize,
}
impl View {
    pub fn contains(&self, id: i32) -> bool {
        self.sent.contains_key(&id)
    }
    async fn flush_packets(
        &mut self,
        output: &mut smolmc_network::transport::TcpOutbound,
    ) -> io::Result<()> {
        if !self.packets.is_empty() {
            output.send_batch(&self.packets).await?;
            for mut buffer in self.packets.drain(..) {
                if self.pool.len() < POOLED_BUFFERS && buffer.capacity() <= 64 {
                    buffer.clear();
                    self.pool.push(buffer);
                }
            }
            self.packet_bytes = 0;
        }
        #[cfg(test)]
        for at in self.ages.drain(..) {
            crate::perf::AGE.record(at.elapsed().as_micros() as u64);
        }
        Ok(())
    }
    /// A cleared buffer for one small packet, reused from earlier flushes.
    fn buffer(&mut self) -> Vec<u8> {
        self.pool
            .pop()
            .unwrap_or_else(|| Vec::with_capacity(presence::MAX_MOVE_PACKET))
    }
    async fn packet(
        &mut self,
        output: &mut smolmc_network::transport::TcpOutbound,
        packet: Vec<u8>,
    ) -> io::Result<()> {
        use smolmc_network::transport::{BATCH_BYTES, BATCH_PACKETS};
        if self.packets.len() == BATCH_PACKETS || self.packet_bytes + packet.len() > BATCH_BYTES {
            self.flush_packets(output).await?;
        }
        if packet.len() > BATCH_BYTES {
            return output.send(&packet).await;
        }
        self.packet_bytes += packet.len();
        self.packets.push(packet);
        Ok(())
    }

    pub async fn clear(
        &mut self,
        output: &mut smolmc_network::transport::TcpOutbound,
    ) -> io::Result<()> {
        self.flush_packets(output).await?;
        self.last_roster = None;
        // List entries belong to the instance's player list, not to the
        // entity view (`crate::social::Link::leave_instance`).
        for (id, _) in self.sent.drain() {
            output.send(&presence::entity_remove(id)).await?;
        }
        Ok(())
    }
    /// Successful return means all staged frames were written. The session owner
    /// closes on error/cancellation, as with its existing five-second write deadline.
    pub async fn flush(
        &mut self,
        output: &mut smolmc_network::transport::TcpOutbound,
        inbox: &Inbox,
    ) -> io::Result<()> {
        #[cfg(test)]
        let _timer = crate::perf::Timer::new(&crate::perf::FLUSH);
        #[cfg(test)]
        let mut fanout = 0;
        #[cfg(test)]
        let mut positions = 0;
        let roster = Arc::clone(&inbox.roster.borrow());
        self.removals.clear();
        if self
            .last_roster
            .as_ref()
            .is_none_or(|old| !Arc::ptr_eq(old, &roster))
        {
            self.removals.extend(
                self.sent
                    .keys()
                    .filter(|&&id| roster.binary_search_by_key(&id, |p| p.entity).is_err())
                    .copied(),
            );
            self.last_roster = Some(Arc::clone(&roster));
        }
        for id in self.removals.drain(..) {
            self.sent.remove(&id);
            output.send(&presence::entity_remove(id)).await?;
        }
        for (index, peer) in roster.iter().enumerate() {
            let r = *peer.state.borrow();
            let id = peer.entity;
            if let Some(sent) = self.sent.get(&id) {
                if sent.version == r.version {
                    continue;
                }
                let old_pose = sent.pose;
                // `ServerEntity.sendChanges` for one update: the movement
                // packet, then `RotateHead` (a player's head yaw is its yaw).
                // No `tickCount % 60` resync: SmolMC has no idle entity tick.
                let mut tracker = sent.tracker;
                let mut buffer = self.buffer();
                if tracker.update(id, r.state, false, &mut buffer) != presence::Move::None {
                    #[cfg(test)]
                    {
                        positions += 1;
                        crate::perf::POSITION_BYTES.fetch_add(buffer.len() as u64, Relaxed);
                    }
                    self.packet(output, buffer).await?;
                    buffer = self.buffer();
                }
                if tracker.head(id, r.state.rotation[0], &mut buffer) {
                    self.packet(output, buffer).await?;
                } else {
                    self.pool.push(buffer);
                }
                let pose = (r.state.crouching, r.state.sprinting);
                if old_pose != pose {
                    let flags = peer
                        .game
                        .as_ref()
                        .map_or(0, |g| g.lock().unwrap().shared_flags());
                    self.packet(
                        output,
                        presence::pose_with_flags(
                            id,
                            r.state,
                            (flags & !10) | presence::pose_flags(r.state),
                        ),
                    )
                    .await?;
                }
                #[cfg(test)]
                {
                    fanout += 1;
                    self.sampled += 1;
                    if self.sampled.is_multiple_of(64) {
                        self.ages.push(r.at);
                    }
                }
                let sent = self.sent.get_mut(&id).unwrap();
                sent.pose = pose;
                sent.version = r.version;
                sent.tracker = tracker;
            } else {
                self.flush_packets(output).await?;
                // `ServerEntity.addPairing:322-329` → `sendPairingData`:
                // AddEntity + data + equipment + SetPassengers ride ONE
                // live bundle; the outbound encoder frames it as
                // `[delimiter, ..., delimiter]` (`BundlerInfo.
                // unbundlePacket:22-33`).
                output
                    .send(&smolmc_protocol_777::play::bundle_delimiter())
                    .await?;
                output
                    .send(&presence::spawn(id, &peer.uuid, r.state))
                    .await?;
                let (flags, sleeping) = peer.game.as_ref().map_or((0, None), |g| {
                    let g = g.lock().unwrap();
                    (g.shared_flags(), g.sleeping_pos)
                });
                output
                    .send(&presence::pose_with_flags(
                        id,
                        r.state,
                        (flags & !10) | presence::pose_flags(r.state),
                    ))
                    .await?;
                if sleeping.is_some() {
                    output.send(&pvp::sleeping_data(id, sleeping)).await?;
                }
                if let Some(game) = &peer.game {
                    let (equipment, health, vehicle_passengers) = {
                        let g = game.lock().unwrap();
                        (
                            g.inventory.equipment(id),
                            pvp::metadata(id, g.health),
                            g.vehicle
                                .filter(|_| !g.vehicle_passengers.is_empty())
                                .map(|v| (v, g.vehicle_passengers.clone())),
                        )
                    };
                    output.send(&equipment).await?;
                    output.send(&health).await?;
                    // `sendPairingData:377-379`: a passenger's pairing
                    // bundles its vehicle's SetPassengers.
                    if let Some((vehicle, passengers)) = vehicle_passengers {
                        output
                            .send(&pvp::set_passengers(vehicle, &passengers))
                            .await?;
                    }
                }
                output
                    .send(&smolmc_protocol_777::play::bundle_delimiter())
                    .await?;
                self.sent.insert(
                    id,
                    Sent {
                        version: r.version,
                        pose: (r.state.crouching, r.state.sprinting),
                        tracker: presence::MoveTracker::new(r.state, r.state.rotation[0]),
                    },
                );
            }
            if index % 8 == 7 {
                tokio::task::yield_now().await;
            }
        }
        self.flush_packets(output).await?;
        #[cfg(test)]
        {
            crate::perf::FANOUT.fetch_add(fanout, Relaxed);
            crate::perf::POSITIONS.fetch_add(positions, Relaxed);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn profile(id: u8) -> Arc<Profile> {
        Arc::new(Profile {
            uuid: [id; 16],
            name: format!("Probe{id}"),
            properties: Vec::new(),
        })
    }
    fn replica(x: f64) -> Replica {
        let mut view = ChunkView::default();
        view.set_center(ChunkPos::from_position(x, 8.).unwrap());
        while let Some(p) = view.next_missing() {
            assert!(view.insert(p));
        }
        Replica {
            state: EntitySnapshot {
                position: [x, 8., 8.],
                rotation: [0f32; 2],
                on_ground: true,
                crouching: false,
                sprinting: false,
            },
            view,
            ready: true,
            version: 0,
            #[cfg(test)]
            at: Instant::now(),
        }
    }
    impl InstanceDir {
        fn test_join(
            &mut self,
            entity: i32,
            token: u64,
            profile: Arc<Profile>,
            replica: Replica,
        ) -> io::Result<Inbox> {
            self.join_pending(entity, token, profile, pending(replica))
        }
        fn test_update(&mut self, entity: i32, replica: Replica) {
            let token = self.members[&entity].token;
            self.members[&entity].pending.lock().unwrap().latest = replica;
            self.update(entity, token);
        }
    }
    #[test]
    fn interest_edges_negative_coordinates_coalescing_and_leave() {
        let metrics = Arc::new(Metrics::default());
        let mut d = InstanceDir::new(Arc::clone(&metrics));
        let mut a = d.test_join(1, 1, profile(1), replica(8.)).unwrap();
        let b = d.test_join(2, 2, profile(2), replica(9.)).unwrap();
        assert_eq!(a.roster.borrow_and_update().len(), 1);
        assert_eq!(b.roster.borrow().len(), 1);
        assert_eq!(metrics.visible_edges.load(Relaxed), 2);
        let mut r = replica(9.);
        r.state.crouching = true;
        for n in 0..1000 {
            r.state.rotation[0] = (n % 360) as f32;
            d.test_update(2, r);
        }
        assert!(!a.roster.has_changed().unwrap()); // no queued roster per movement
        let peer = Arc::clone(&a.roster.borrow()[0]);
        assert_eq!(peer.state.borrow().version, 1000);
        assert!(peer.state.borrow().state.crouching);
        assert!(a.chat.is_empty());
        d.test_update(2, replica(-80.));
        assert!(a.roster.borrow().is_empty());
        assert!(b.roster.borrow().is_empty());
        assert_eq!(metrics.visible_edges.load(Relaxed), 0);
        d.test_update(2, replica(-0.1));
        assert_eq!(metrics.visible_edges.load(Relaxed), 2);
        let weak = Arc::downgrade(&peer);
        drop(peer);
        d.leave(2, 2);
        assert!(a.roster.borrow().is_empty());
        d.leave(1, 1);
        drop(a);
        drop(b);
        assert!(weak.upgrade().is_none());
        assert!(d.members.is_empty() && d.occupants.is_empty() && d.subscribers.is_empty());
        assert_eq!(metrics.visible_edges.load(Relaxed), 0);
        assert_eq!(metrics.active_replicas.load(Relaxed), 0);
    }
    #[test]
    fn pending_teleport_and_unsent_chunks_do_not_expose_entities() {
        let metrics = Arc::new(Metrics::default());
        let mut d = InstanceDir::new(metrics);
        let a = d.test_join(1, 1, profile(1), replica(8.)).unwrap();
        let mut r = replica(9.);
        r.ready = false;
        let b = d.test_join(2, 2, profile(2), r).unwrap();
        assert!(a.roster.borrow().is_empty());
        assert!(b.roster.borrow().is_empty());
        r.ready = true;
        r.view = ChunkView::default();
        d.test_update(2, r);
        assert_eq!(a.roster.borrow().len(), 1);
        assert!(b.roster.borrow().is_empty());
        r.view = replica(9.).view;
        d.test_update(2, r);
        assert_eq!(b.roster.borrow().len(), 1);
    }
    #[test]
    fn slow_chat_reader_is_bounded_and_does_not_close_healthy_reader() {
        let metrics = Arc::new(Metrics::default());
        let mut d = InstanceDir::new(Arc::clone(&metrics));
        let slow = d.test_join(1, 1, profile(1), replica(8.)).unwrap();
        let mut healthy = d.test_join(2, 2, profile(2), replica(9.)).unwrap();
        let packet: Arc<[u8]> = presence::system("[System] test").unwrap().into();
        for _ in 0..1000 {
            d.deliver(1, Arc::clone(&packet));
            d.deliver(2, Arc::clone(&packet));
            healthy.chat.try_recv().unwrap();
        }
        assert_eq!(slow.chat.len(), CHAT_CAPACITY);
        assert!(*slow.closed.borrow());
        assert!(!*healthy.closed.borrow());
        assert_eq!(metrics.slow_viewers.load(Relaxed), 1);
    }
    fn listed(kind: crate::social::JoinKind) -> Option<crate::social::Joining> {
        Some(crate::social::Joining {
            kind,
            presence: Arc::default(),
        })
    }
    #[test]
    fn player_list_rosters_and_chat_reach_listed_members_only() {
        use crate::social::JoinKind::Login;
        let metrics = Arc::new(Metrics::default());
        let mut d = InstanceDir::new(Arc::clone(&metrics));
        let mut a = d
            .join_listed(1, 1, profile(1), pending(replica(8.)), None, listed(Login))
            .unwrap();
        // First player: an empty roster, then its own entry.
        let ids = |i: &mut Inbox| {
            std::iter::from_fn(|| i.chat.try_recv().ok())
                .map(|p| (p[0], p.get(1).copied()))
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&mut a), [(0x47, Some(0xff)), (0x47, Some(0xff))]);
        let mut b = d
            .join_listed(2, 2, profile(2), pending(replica(9.)), None, listed(Login))
            .unwrap();
        let mut unlisted = d.test_join(3, 3, profile(3), replica(9.)).unwrap();
        // A: join message, then B's entry. B: roster [A], then its entry.
        assert_eq!(ids(&mut a), [(0x7c, Some(10)), (0x47, Some(0xff))]);
        assert_eq!(ids(&mut b), [(0x47, Some(0xff)), (0x47, Some(0xff))]);
        let chat = crate::social::player_chat([1; 16], &[8, 0, 1, b'A'], "hello");
        d.broadcast(chat.into(), None);
        assert_eq!(metrics.chat_messages.load(Relaxed), 1);
        assert_eq!(ids(&mut a), [(0x42, Some(0))]);
        assert_eq!(ids(&mut b), [(0x42, Some(0))]);
        assert!(unlisted.chat.try_recv().is_err());
        // Quit: leave message, then the list removal.
        d.leave(1, 1);
        assert_eq!(ids(&mut b), [(0x7c, Some(10)), (0x46, Some(1))]);
    }
    #[tokio::test]
    async fn joined_entities_conflict_within_a_world() {
        let metrics = Arc::new(Metrics::default());
        let hub = Hub::start(Arc::clone(&metrics));
        let (lease, inbox) = hub
            .join(1, WorldId(1), profile(1), replica(8.))
            .await
            .unwrap();
        assert!(
            hub.join(1, WorldId(1), profile(2), replica(8.))
                .await
                .is_err()
        );
        tokio::task::yield_now().await;
        assert_eq!(metrics.active_replicas.load(Relaxed), 1); // rejected join's leave cannot remove original
        while hub
            .sender
            .try_send(Command::Update {
                entity: 999,
                instance: WorldId(1),
                token: 0,
            })
            .is_ok()
        {}
        drop(lease);
        drop(inbox);
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while metrics.active_replicas.load(Relaxed) != 0 {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let (lease, inbox) = hub
            .join(1, WorldId(1), profile(1), replica(8.))
            .await
            .unwrap(); // new generation
        hub.sender
            .try_send(Command::Leave(WorldId(1), 1, 1))
            .unwrap(); // stale lease
        tokio::task::yield_now().await;
        assert_eq!(metrics.active_replicas.load(Relaxed), 1);
        drop(lease);
        drop(inbox);
        hub.shutdown().await.unwrap();
        assert_eq!(metrics.active_replicas.load(Relaxed), 0);
        assert_eq!(metrics.visible_edges.load(Relaxed), 0);
    }
    #[tokio::test]
    async fn cancelled_join_reclaims_its_directory_membership() {
        let metrics = Arc::new(Metrics::default());
        let hub = Arc::new(Hub::start(Arc::clone(&metrics)));
        let cloned = Arc::clone(&hub);
        let task =
            tokio::spawn(async move { cloned.join(1, WorldId(1), profile(1), replica(8.)).await });
        tokio::task::yield_now().await;
        task.abort();
        drop(task.await);
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            loop {
                // FIFO barrier waits for an earlier cancelled Join/Leave pair.
                let pair = hub
                    .join(2, WorldId(1), profile(2), replica(8.))
                    .await
                    .unwrap();
                let active = metrics.active_replicas.load(Relaxed);
                drop(pair);
                if active == 1 {
                    break;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        hub.shutdown().await.unwrap();
        assert_eq!(metrics.active_replicas.load(Relaxed), 0);
    }

    #[tokio::test]
    async fn instances_share_a_directory_but_do_not_see_each_other() {
        let metrics = Arc::new(Metrics::default());
        let hub = Hub::start(Arc::clone(&metrics));
        // Two identical worlds, each with one player at the SAME entity id (1): same
        // content, different instances. Membership must not cross the instance boundary.
        let (lease_a, mut inbox_a) = hub
            .join_game(
                1,
                WorldId(1),
                profile(1),
                replica(8.),
                None,
                listed(crate::social::JoinKind::Login),
            )
            .await
            .unwrap();
        let (lease_b, mut inbox_b) = hub
            .join_game(
                1,
                WorldId(2),
                profile(2),
                replica(8.),
                None,
                listed(crate::social::JoinKind::Login),
            )
            .await
            .unwrap();
        // Each instance's own player list: its roster and entry only.
        for inbox in [&mut inbox_a, &mut inbox_b] {
            assert_eq!(inbox.chat.try_recv().unwrap()[0], 0x47);
            assert_eq!(inbox.chat.try_recv().unwrap()[0], 0x47);
            assert!(inbox.chat.try_recv().is_err());
        }
        tokio::task::yield_now().await;
        assert_eq!(metrics.active_replicas.load(Relaxed), 2);
        // Each instance holds exactly one member, so each presence roster is empty: a player's
        // roster lists OTHER visible entities (never itself), otherwise flush() would spawn the
        // client's own entity. Two members in different worlds must each be invisible to one
        // another, which both rosters being empty proves.
        assert_eq!(inbox_a.roster.borrow().len(), 0);
        assert_eq!(inbox_b.roster.borrow().len(), 0);
        lease_a
            .broadcast(crate::social::player_chat([1; 16], &[8, 0, 1, b'A'], "hi"))
            .unwrap();
        tokio::task::yield_now().await;
        let got_b =
            tokio::time::timeout(std::time::Duration::from_millis(150), inbox_b.chat.recv()).await;
        assert!(
            got_b.is_err(),
            "instance B must not receive instance A chat"
        );
        let got_a =
            tokio::time::timeout(std::time::Duration::from_secs(1), inbox_a.chat.recv()).await;
        assert!(got_a.is_ok(), "instance A should receive its own relay");
        drop(lease_a);
        drop(inbox_a);
        drop(lease_b);
        drop(inbox_b);
        hub.shutdown().await.unwrap();
        assert_eq!(metrics.active_replicas.load(Relaxed), 0);
    }
    #[tokio::test]
    async fn ingress_coalesces_ten_thousand_snapshots_to_latest_state() {
        let metrics = Arc::new(Metrics::default());
        let hub = Hub::start(Arc::clone(&metrics));
        let (lease, inbox) = hub
            .join(1, WorldId(1), profile(1), replica(8.))
            .await
            .unwrap();
        let mut latest = replica(8.);
        for n in 0..10000 {
            latest.state.rotation[0] = (n % 360) as f32;
            lease.update(latest).unwrap();
        }
        let (other, observer) = hub
            .join(2, WorldId(1), profile(2), replica(9.))
            .await
            .unwrap();
        assert_eq!(metrics.replica_updates.load(Relaxed), 1);
        assert_eq!(
            observer.roster.borrow()[0].state.borrow().state.rotation,
            latest.state.rotation
        );
        drop(lease);
        drop(inbox);
        drop(other);
        drop(observer);
        hub.shutdown().await.unwrap();
        assert_eq!(metrics.active_replicas.load(Relaxed), 0);
    }
    #[test]
    fn stale_update_chat_leave_and_global_fanout_do_not_cross_generations() {
        let metrics = Arc::new(Metrics::default());
        let mut d = Directory::new(Arc::clone(&metrics));
        let (reply, _) = oneshot::channel();
        d.command(Command::Join {
            entity: 1,
            instance: WorldId(1),
            token: 2,
            profile: profile(1),
            pending: pending(replica(8.)),
            reply,
            game: None,
            social: None,
        });
        d.command(Command::Update {
            entity: 1,
            instance: WorldId(1),
            token: 1,
        });
        d.command(Command::Chat {
            entity: 1,
            instance: WorldId(1),
            token: 1,
            packet: crate::social::player_chat([1; 16], &[8, 0, 1, b'A'], "stale").into(),
            others_only: false,
        });
        d.command(Command::Leave(WorldId(1), 1, 1));
        assert_eq!(metrics.active_replicas.load(Relaxed), 1);
        assert_eq!(metrics.replica_updates.load(Relaxed), 0);
        assert_eq!(metrics.chat_messages.load(Relaxed), 0);
        d.fanout_credit = 0.;
        d.fanout_at = Instant::now();
        d.command(Command::Chat {
            entity: 1,
            instance: WorldId(1),
            token: 2,
            packet: crate::social::player_chat([1; 16], &[8, 0, 1, b'A'], "bounded").into(),
            others_only: false,
        });
        assert_eq!(metrics.chat_messages.load(Relaxed), 0);
        d.command(Command::Leave(WorldId(1), 1, 2));
        assert!(d.instances.is_empty());
        assert_eq!(metrics.active_replicas.load(Relaxed), 0);
    }
    #[test]
    fn disconnecting_viewer_before_leave_does_not_count_as_slow_viewer() {
        let metrics = Arc::new(Metrics::default());
        let mut d = InstanceDir::new(Arc::clone(&metrics));
        let now = Instant::now();
        let g1 = Arc::new(std::sync::Mutex::new(gameplay::State::new(
            now,
            [8., 64., 8.],
        )));
        let g2 = Arc::new(std::sync::Mutex::new(gameplay::State::new(
            now,
            [9., 64., 8.],
        )));
        let _a = d
            .join_with_game(1, 1, profile(1), pending(replica(8.)), Some(g1))
            .unwrap();
        let b = d
            .join_with_game(2, 2, profile(2), pending(replica(9.)), Some(g2))
            .unwrap();
        drop(b);
        d.deliver(2, presence::system("[System] test").unwrap().into());
        d.critical(2, gameplay::Delivery::packets(None, vec![vec![1]]));
        assert_eq!(metrics.slow_viewers.load(Relaxed), 0);
    }
    /// Robustness guard for the zero-idle freeze: a live sim entity (here a
    /// primed TNT) survives IN MEMORY when the last member leaves, frozen
    /// until a member rejoins — the `schedule_items` rest branch
    /// (replication.rs:1108-1114) reschedules an empty instance only for a
    /// drops expiry or a vibration deadline, never for sim entities.
    /// `prune_empty` must therefore never discard an instance that still
    /// holds live sim entities: that is entity LOSS, strictly worse than the
    /// documented freeze, and it fires in exactly the frozen window.
    /// PATH: Directory::command → Command::Leave → InstanceDir::leave_as
    /// (members empty) → Directory::prune_empty (replication.rs:1394). The
    /// predicate (replication.rs:1204-1211) checks members/drops/vibration/
    /// ui/mobs/day_time/time_paused/end_clock but NOT sim emptiness; the
    /// default InstanceDir state satisfies every term (day_time==6000 at
    /// replication.rs:1448, time_rate 0.0 at 1449 so day_time never advances,
    /// time_paused false at 1450, end_clock none at 1453), so on base bytes
    /// the instance — and its TNT — is dropped.
    /// EXPECT: after the last member leaves, the instance and its primed TNT
    /// remain in memory (frozen), not pruned.
    /// DETECTS: prune_empty discarding an empty-member instance that still
    /// holds live sim entities.
    /// LIMITS: default clock state (no env/shared clock), one member, TNT via
    /// WorldOp::Summon; the fix adds `i.sim.is_empty()` to the predicate.
    #[test]
    fn prune_empty_keeps_instance_holding_live_sim_entities() {
        let metrics = Arc::new(Metrics::default());
        let mut d = Directory::new(Arc::clone(&metrics));
        let (reply, _) = oneshot::channel();
        d.command(Command::Join {
            entity: 1,
            instance: WorldId(1),
            token: 1,
            profile: profile(1),
            pending: pending(replica(8.)),
            reply,
            game: None,
            social: None,
        });
        let (tx, _rx) = oneshot::channel();
        d.command(Command::ControlWorld {
            instance: WorldId(1),
            op: WorldOp::Summon {
                what: Summoned::Tnt {
                    fuse: 80,
                    motion: [0.; 3],
                },
                pos: [8., 8., 8.],
                reply: tx,
            },
        });
        // Precondition (fresh observation): the TNT is really live before the
        // leave, so the survival assertions below cannot pass vacuously.
        assert!(
            !d.instances[&WorldId(1)].sim.tnts.is_empty(),
            "precondition: the primed TNT must be a live sim entity before leave"
        );
        // Last member leaves → prune_empty runs on the Leave path.
        d.command(Command::Leave(WorldId(1), 1, 1));
        // The instance must survive with its frozen TNT; discarding it is the
        // entity-loss bug.
        assert!(
            d.instances.contains_key(&WorldId(1)),
            "prune_empty discarded an instance that still holds a live sim entity (entity loss)"
        );
        assert!(
            !d.instances[&WorldId(1)].sim.tnts.is_empty(),
            "the frozen primed TNT was discarded along with the instance"
        );
    }
    /// Second sim-type witness for prune_empty_keeps_instance_holding_live_sim_entities:
    /// the guard must cover every live sim entity, not just primed TNT. An arrow
    /// (`SimEntities.arrows`) is equally a frozen-surviving entity; a fix narrowed
    /// to `tnts.is_empty()` would still discard it.
    /// DETECTS: a sim-emptiness fix that omits some `SimEntities` fields (arrows).
    #[test]
    fn prune_empty_keeps_instance_holding_live_arrows() {
        let metrics = Arc::new(Metrics::default());
        let mut d = Directory::new(Arc::clone(&metrics));
        let (reply, _) = oneshot::channel();
        d.command(Command::Join {
            entity: 1,
            instance: WorldId(1),
            token: 1,
            profile: profile(1),
            pending: pending(replica(8.)),
            reply,
            game: None,
            social: None,
        });
        let (tx, _rx) = oneshot::channel();
        d.command(Command::ControlWorld {
            instance: WorldId(1),
            op: WorldOp::Summon {
                what: Summoned::Arrow {
                    motion: [0., 1., 0.],
                },
                pos: [8., 8., 8.],
                reply: tx,
            },
        });
        // Precondition (fresh observation): the arrow is really live before the
        // leave, so the survival assertions below cannot pass vacuously.
        assert!(
            !d.instances[&WorldId(1)].sim.arrows.is_empty(),
            "precondition: the arrow must be a live sim entity before leave"
        );
        d.command(Command::Leave(WorldId(1), 1, 1));
        assert!(
            d.instances.contains_key(&WorldId(1)),
            "prune_empty discarded an instance that still holds a live arrow (entity loss)"
        );
        assert!(
            !d.instances[&WorldId(1)].sim.arrows.is_empty(),
            "the frozen arrow was discarded along with the instance"
        );
    }
    /// Negative control for prune_empty_keeps_instance_holding_live_sim_entities:
    /// the new sim-emptiness guard must not over-retain. A truly empty
    /// instance (no members and no sim entities) is still pruned by the
    /// unchanged zero-idle cleanup.
    /// DETECTS: a fix that suppresses pruning entirely (leaks empty instances).
    #[test]
    fn prune_empty_still_prunes_an_instance_without_sim_entities() {
        let metrics = Arc::new(Metrics::default());
        let mut d = Directory::new(Arc::clone(&metrics));
        let (reply, _) = oneshot::channel();
        d.command(Command::Join {
            entity: 1,
            instance: WorldId(1),
            token: 1,
            profile: profile(1),
            pending: pending(replica(8.)),
            reply,
            game: None,
            social: None,
        });
        d.command(Command::Leave(WorldId(1), 1, 1));
        assert!(
            d.instances.is_empty(),
            "a truly empty instance must still be pruned (zero-idle cleanup regressed)"
        );
    }
}

/// EXT-5 (ADR-012): directory-side witnesses for the tick-stage observation
/// hook. W1/W4/W6 drive the real `Hub` task (deadline-branch passes,
/// disabled identity, zero-resource accounting); W2/W3/W7 drive a directly
/// constructed `Directory` (deterministic catch-up and boundary cases via
/// the existing `Command::Action`/`Command::ControlWorld` scaffolding — no
/// production code restructured). Registry-level cap/manifest/disabled
/// witnesses live in `extensions::tick_tests`.
#[cfg(test)]
mod ext5_tests {
    use super::*;
    use crate::extensions::TickObserver;
    use std::sync::Mutex as StdMutex;

    struct TickProbe {
        manifest: ExtensionManifest,
        contexts: StdMutex<Vec<TickContext>>,
    }
    impl TickProbe {
        fn new(name: &str) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities: 0,
                },
                contexts: StdMutex::new(Vec::new()),
            })
        }
        fn contexts(&self) -> Vec<TickContext> {
            self.contexts.lock().unwrap().clone()
        }
    }
    impl TickObserver for TickProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn on_tick(&self, ctx: &TickContext) {
            self.contexts.lock().unwrap().push(*ctx);
        }
    }

    fn profile(id: u8) -> Arc<Profile> {
        Arc::new(Profile {
            uuid: [id; 16],
            name: format!("Probe{id}"),
            properties: Vec::new(),
        })
    }
    fn replica(x: f64) -> Replica {
        let mut view = ChunkView::default();
        view.set_center(ChunkPos::from_position(x, 8.).unwrap());
        while let Some(p) = view.next_missing() {
            assert!(view.insert(p));
        }
        Replica {
            state: EntitySnapshot {
                position: [x, 8., 8.],
                rotation: [0f32; 2],
                on_ground: true,
                crouching: false,
                sprinting: false,
            },
            view,
            ready: true,
            version: 0,
            at: Instant::now(),
        }
    }
    fn manifest(name: &str) -> ExtensionManifest {
        ExtensionManifest {
            name: name.to_string(),
            version: "1".to_string(),
            capabilities: 0,
        }
    }
    fn tnt() -> WorldOp {
        WorldOp::Summon {
            what: Summoned::Tnt {
                fuse: 80,
                motion: [0.; 3],
            },
            pos: [8., 8., 8.],
            reply: oneshot::channel().0,
        }
    }
    fn join_command(d: &mut Directory, entity: i32, instance: WorldId, token: u64) {
        d.command(Command::Join {
            entity,
            instance,
            token,
            profile: profile(entity as u8),
            pending: pending(replica(8.)),
            reply: oneshot::channel().0,
            game: None,
            social: None,
        });
    }
    /// Bounded wait for the first observer fire (the directory task only
    /// advances at await points; the poll yields).
    async fn wait_fires(probe: &TickProbe, at_least: usize) {
        tokio::time::timeout(std::time::Duration::from_secs(2), async {
            while probe.contexts().len() < at_least {
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
    }

    /// W1 — VANILLA (analogue): `ServerLevel.tickChildren` runs every due
    /// world pass; an observer at the settled pass-end sees the state the
    /// packets were flushed from.
    /// EXPECT: the deadline-branch pass fires the observer exactly once per
    /// pass; the snapshot carries the world id, instance presence, member
    /// count and the settled egress-dispatched flag.
    /// DETECTS: a hook that never runs, fires twice per pass, or observes
    /// pre-flush state (egress_dispatched false).
    /// LIMITS: real-time hub task; one member, one summoned TNT for work.
    #[tokio::test]
    async fn ext5_w1_observer_fires_exactly_once_per_deadline_pass() {
        let metrics = Arc::new(Metrics::default());
        let hub = Hub::start(Arc::clone(&metrics));
        let probe = TickProbe::new("w1");
        hub.register_tick_observer(&manifest("w1"), Arc::clone(&probe) as Arc<dyn TickObserver>)
            .unwrap();
        let (lease, inbox) = hub
            .join(1, WorldId(1), profile(1), replica(8.))
            .await
            .unwrap();
        // A member alone only schedules the 1 s env sync; the summoned TNT
        // gives the deadline branch a ~50 ms pass cadence.
        hub.control_world(WorldId(1), tnt()).unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(55)).await;
        wait_fires(&probe, 1).await;
        assert_eq!(
            probe.contexts().len(),
            1,
            "exactly one observer fire per deadline-branch pass"
        );
        let ctx = probe.contexts()[0];
        assert_eq!(
            ctx.world,
            WorldId(1),
            "the snapshot names the passing world"
        );
        assert!(ctx.instance_present);
        assert!(
            ctx.egress_dispatched,
            "the settled site sits after flush_items"
        );
        assert_eq!(ctx.members, 1);
        assert_eq!(ctx.drops_pending, 0);
        assert!(
            !ctx.sim_empty,
            "the summoned TNT is live at the settled site"
        );
        // The next pass (one window later) fires exactly once more.
        wait_fires(&probe, 2).await;
        assert_eq!(probe.contexts().len(), 2);
        drop(lease);
        drop(inbox);
        hub.shutdown().await.unwrap();
    }

    /// W2 — D2 pinned: the Drop/ControlWorld catch-up passes execute and
    /// the observer sees them. Driven through the existing
    /// `Command::Action`/`Command::ControlWorld` scaffolding with the stale
    /// clause forced (the zero-idle quiet-world residue the ControlWorld
    /// arm documents).
    /// EXPECT: a fresh world without an instance fires nothing; a forced
    /// stale `item_next` makes each catch-up command fire exactly once.
    /// DETECTS: a deadline-branch-only hook (catch-up silent), a hook that
    /// double-fires, or a catch-up pass that stops running.
    /// LIMITS: the due-pass-before-insert entity-aging invariant itself is
    /// pinned by the vanilla-likeness catch-up tests; the production code
    /// path is untouched here.
    #[test]
    fn ext5_w2_catchup_passes_fire_observer() {
        let metrics = Arc::new(Metrics::default());
        let mut d = Directory::new(Arc::clone(&metrics));
        let registry = Arc::new(TickObserverRegistry::default());
        let probe = TickProbe::new("w2");
        registry
            .register(&manifest("w2"), Arc::clone(&probe) as Arc<dyn TickObserver>)
            .unwrap();
        d.observers = Some(Arc::clone(&registry));

        // Negative boundary: no instance yet → no due entry, no stale →
        // no catch-up pass, no fire.
        d.command(Command::ControlWorld {
            instance: WorldId(1),
            op: tnt(),
        });
        assert!(
            probe.contexts().is_empty(),
            "a catch-up pass cannot fire without an instance to catch up"
        );

        // ControlWorld catch-up: force the stale clause, then summon.
        d.instances.get_mut(&WorldId(1)).unwrap().item_next =
            Instant::now() - std::time::Duration::from_millis(500);
        d.command(Command::ControlWorld {
            instance: WorldId(1),
            op: tnt(),
        });
        assert_eq!(
            probe.contexts().len(),
            1,
            "the ControlWorld catch-up pass fires the observer"
        );
        let ctx = probe.contexts()[0];
        assert_eq!(ctx.world, WorldId(1));
        assert!(ctx.instance_present && ctx.egress_dispatched);
        assert_eq!(ctx.members, 0, "no member joined this instance");
        assert!(!ctx.sim_empty, "the first summoned TNT is already live");

        // Drop catch-up: a member joins, the stale clause is forced again,
        // and the Drop action's catch-up pass fires.
        join_command(&mut d, 2, WorldId(1), 2);
        d.instances.get_mut(&WorldId(1)).unwrap().item_next =
            Instant::now() - std::time::Duration::from_millis(500);
        d.command(Command::Action {
            entity: 2,
            instance: WorldId(1),
            token: 2,
            action: pvp::Action::Drop { all: false },
            source: ActionSource {
                state: replica(8.).state,
                ready: true,
            },
            damage_type: 0,
            movement: [0.; 3],
            at: Instant::now(),
        });
        assert_eq!(
            probe.contexts().len(),
            2,
            "the Drop catch-up pass fires the observer"
        );
        assert_eq!(probe.contexts()[1].members, 1);
        let diagnostics = registry.diagnostics();
        assert_eq!(diagnostics.passes_observed, 2);
        assert_eq!(diagnostics.consults, vec![2]);
    }

    /// W3 — the quiet guard is inherited: a member-less instance left
    /// without drops/vibration work is pruned with no due entry, so no
    /// pass can run and the observer never fires; and a pass executed for
    /// a world WITHOUT an instance (degenerate direct call) fires nothing —
    /// the observation site sits inside the instance-presence block.
    /// EXPECT: zero fires across the idle iterations; the positive trigger
    /// (instance present → exactly one fire) proves the wiring.
    /// DETECTS: a hook outside the instance-presence block (fires on the
    /// degenerate absent-instance pass), or quiet worlds leaking fires.
    #[test]
    fn ext5_w3_quiet_worlds_and_absent_instances_never_fire() {
        let metrics = Arc::new(Metrics::default());
        let mut d = Directory::new(Arc::clone(&metrics));
        let registry = Arc::new(TickObserverRegistry::default());
        let probe = TickProbe::new("w3");
        registry
            .register(&manifest("w3"), Arc::clone(&probe) as Arc<dyn TickObserver>)
            .unwrap();
        d.observers = Some(Arc::clone(&registry));

        // Leg 1: join + leave → the instance is pruned and no due entry
        // survives; repeated idle scheduling cannot produce a pass.
        join_command(&mut d, 1, WorldId(2), 1);
        d.command(Command::Leave(WorldId(2), 1, 1));
        assert!(!d.instances.contains_key(&WorldId(2)));
        assert!(d.item_due.is_empty());
        for _ in 0..32 {
            d.schedule_items(WorldId(2));
        }
        assert!(
            d.item_due.is_empty(),
            "a quiet empty world must never gain a due entry"
        );
        assert!(probe.contexts().is_empty());
        assert_eq!(registry.diagnostics().passes_observed, 0);

        // Leg 2 (exact boundary, both directions): a pass executed for a
        // world without an instance fires nothing; the same call with the
        // instance present fires exactly once.
        let mut d2 = Directory::new(Arc::clone(&metrics));
        let registry2 = Arc::new(TickObserverRegistry::default());
        let probe2 = TickProbe::new("w3b");
        registry2
            .register(
                &manifest("w3b"),
                Arc::clone(&probe2) as Arc<dyn TickObserver>,
            )
            .unwrap();
        d2.observers = Some(Arc::clone(&registry2));
        d2.run_item_pass(WorldId(9), Instant::now());
        assert!(
            probe2.contexts().is_empty(),
            "an absent instance must not be observed"
        );
        join_command(&mut d2, 1, WorldId(9), 1);
        d2.run_item_pass(WorldId(9), Instant::now());
        assert_eq!(
            probe2.contexts().len(),
            1,
            "the same pass with the instance present fires exactly once"
        );
    }

    /// W4 — D6: with zero observers the passes still run and the counters
    /// stay zero (disabled identity). The late registration is the
    /// positive trigger: the instance keeps ticking, so the very next pass
    /// fires — proving the disabled phase observed live passes.
    /// EXPECT: pre-registration diagnostics are all-zero; post-registration
    /// the first pass counts exactly once.
    /// DETECTS: a disabled path that allocates/counters, or a hook that
    /// stops firing after registration.
    #[tokio::test]
    async fn ext5_w4_disabled_identity_with_late_registration_trigger() {
        let metrics = Arc::new(Metrics::default());
        let hub = Hub::start(Arc::clone(&metrics));
        let (lease, inbox) = hub
            .join(1, WorldId(1), profile(1), replica(8.))
            .await
            .unwrap();
        hub.control_world(WorldId(1), tnt()).unwrap();
        // The first pass window elapses with zero observers registered.
        tokio::time::sleep(std::time::Duration::from_millis(55)).await;
        let diagnostics = hub.tick_observer_diagnostics();
        assert_eq!(diagnostics.observers, 0);
        assert_eq!(
            diagnostics.passes_observed, 0,
            "the disabled identity moves no counters"
        );
        assert!(diagnostics.consults.is_empty());
        // Late registration: the next pass fires and counts.
        let probe = TickProbe::new("w4");
        hub.register_tick_observer(&manifest("w4"), Arc::clone(&probe) as Arc<dyn TickObserver>)
            .unwrap();
        wait_fires(&probe, 1).await;
        assert_eq!(hub.tick_observer_diagnostics().passes_observed, 1);
        assert_eq!(probe.contexts().len(), 1);
        drop(lease);
        drop(inbox);
        hub.shutdown().await.unwrap();
    }

    /// W6 — D8: with an observer registered AND firing, the world-resource
    /// accounting stays zero (no new tasks or timers), and the directory
    /// task keeps serving every world (the observer fires after the
    /// second world joins).
    /// EXPECT: `world_resources` reports owned_tasks + owned_timers == 0
    /// with the observer registered through the facade.
    /// DETECTS: an observer implementation that spawns a task/timer.
    /// LIMITS: leg A witnesses firing at the Hub level; leg B witnesses
    /// the facade registration + zero-resource accounting (the facade's
    /// hub is separate from leg A's test hub).
    #[tokio::test]
    async fn ext5_w6_zero_resource_accounting_with_observer_registered_and_firing() {
        // Leg A: an observer registered and firing on a real hub.
        let metrics = Arc::new(Metrics::default());
        let hub = Hub::start(Arc::clone(&metrics));
        let probe = TickProbe::new("w6");
        hub.register_tick_observer(&manifest("w6"), Arc::clone(&probe) as Arc<dyn TickObserver>)
            .unwrap();
        let (lease, inbox) = hub
            .join(1, WorldId(1), profile(1), replica(8.))
            .await
            .unwrap();
        hub.control_world(WorldId(1), tnt()).unwrap();
        wait_fires(&probe, 1).await;
        assert!(hub.tick_observer_diagnostics().passes_observed >= 1);
        drop(lease);
        drop(inbox);
        hub.shutdown().await.unwrap();

        // Leg B: facade registration + zero-resource accounting.
        let service = crate::Service::new().unwrap();
        let handle = service.create_world().unwrap();
        let facade_probe = TickProbe::new("w6f");
        service
            .register_tick_observer(
                manifest("w6f"),
                facade_probe.clone() as Arc<dyn TickObserver>,
            )
            .await
            .unwrap();
        let resources = service.world_resources(handle).unwrap();
        assert_eq!(
            resources.owned_tasks + resources.owned_timers,
            0,
            "an observer owns no tasks or timers"
        );
        let diagnostics = service.tick_observer_diagnostics();
        assert_eq!(diagnostics.observers, 1);
        assert_eq!(diagnostics.passes_observed, 0);
    }

    /// W7 — D4: the snapshot is immutable and per-pass: two consecutive
    /// passes observe the state change between them (sim entities appear,
    /// then a member joins), each fire carrying its own snapshot, and the
    /// callback (which stores only copies) cannot mutate the instance.
    /// EXPECT: three fires, contexts (sim_empty true→false, members
    /// 1→1→2), no extra fires.
    /// DETECTS: a shared/mutable context, a context built from the wrong
    /// pass state, or extra fires per pass.
    /// LIMITS: the drop-count delta is substituted by the sim/member
    /// deltas (the frozen spec's example; drop construction needs
    /// gameplay inventory state).
    #[test]
    fn ext5_w7_snapshot_isolation_across_consecutive_passes() {
        let metrics = Arc::new(Metrics::default());
        let mut d = Directory::new(Arc::clone(&metrics));
        let registry = Arc::new(TickObserverRegistry::default());
        let probe = TickProbe::new("w7");
        registry
            .register(&manifest("w7"), Arc::clone(&probe) as Arc<dyn TickObserver>)
            .unwrap();
        d.observers = Some(Arc::clone(&registry));

        join_command(&mut d, 1, WorldId(3), 1);
        d.run_item_pass(WorldId(3), Instant::now());
        let first = probe.contexts();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].world, WorldId(3));
        assert!(first[0].instance_present && first[0].egress_dispatched);
        assert_eq!(first[0].members, 1);
        assert_eq!(first[0].drops_pending, 0);
        assert!(first[0].sim_empty);

        // A summoned TNT is a sim entity; the summon lands outside the
        // catch-up window (item_next is in the future), so the next pass
        // observes it.
        d.command(Command::ControlWorld {
            instance: WorldId(3),
            op: tnt(),
        });
        assert_eq!(probe.contexts().len(), 1, "the summon triggered no pass");
        d.run_item_pass(WorldId(3), Instant::now());
        let second = probe.contexts();
        assert_eq!(second.len(), 2);
        assert_eq!(second[1].members, 1);
        assert!(!second[1].sim_empty, "the TNT appears between passes");
        // The recorded snapshots are independent copies: the first did not
        // mutate.
        assert!(first[0].sim_empty);

        // A second member joins: the third pass observes members 2.
        join_command(&mut d, 2, WorldId(3), 2);
        d.run_item_pass(WorldId(3), Instant::now());
        let third = probe.contexts();
        assert_eq!(third.len(), 3, "exactly one fire per executed pass");
        assert_eq!(third[2].members, 2);
        assert!(!third[2].sim_empty);
        assert_eq!(registry.diagnostics().consults, vec![3]);
    }

    /// W8 — the PRODUCTION spawn path (`Hub::start_with_clock`, the only
    /// non-`#[cfg(test)]` spawn used by `Service::hub`) carries the
    /// observer plumbing: an observer registered through the hub fires on
    /// a due pass, exactly like the test-spawn path (W1).
    /// EXPECT: exactly one fire per due pass window; passes_observed and
    /// consults move; settled flags correct.
    /// DETECTS: a `start_with_clock` that forgets the observers Arc clone
    /// (the N6 mutation) — the production path would silently never
    /// observe while every test-spawn witness stayed green.
    /// LIMITS: mirrors W1's real-time timing discipline; one member, one
    /// summoned TNT for the ~50 ms pass cadence.
    #[tokio::test]
    async fn ext5_w8_production_spawn_path_fires() {
        let metrics = Arc::new(Metrics::default());
        let hub = Hub::start_with_clock(
            Arc::clone(&metrics),
            WorldId(1),
            Arc::new(std::sync::Mutex::new((6000i64, false, false))),
            Instant::now(),
            Arc::new(crate::env::Registry::default()),
            Arc::new(crate::properties::SpawnProtection::new(Arc::new(
                crate::commands::ops::Operators::default(),
            ))),
        );
        let probe = TickProbe::new("w8");
        hub.register_tick_observer(&manifest("w8"), Arc::clone(&probe) as Arc<dyn TickObserver>)
            .unwrap();
        let (lease, inbox) = hub
            .join(1, WorldId(1), profile(1), replica(8.))
            .await
            .unwrap();
        // Same work as W1: the summoned TNT gives the deadline branch a
        // ~50 ms pass cadence.
        hub.control_world(WorldId(1), tnt()).unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(55)).await;
        wait_fires(&probe, 1).await;
        assert_eq!(
            probe.contexts().len(),
            1,
            "the production spawn path fires the observer on the due pass"
        );
        let ctx = probe.contexts()[0];
        assert_eq!(ctx.world, WorldId(1));
        assert!(ctx.instance_present && ctx.egress_dispatched);
        assert_eq!(ctx.members, 1);
        assert!(
            !ctx.sim_empty,
            "the summoned TNT is live at the settled site"
        );
        let diagnostics = hub.tick_observer_diagnostics();
        assert_eq!(diagnostics.passes_observed, 1);
        assert_eq!(diagnostics.consults, vec![1]);
        drop(lease);
        drop(inbox);
        hub.shutdown().await.unwrap();
    }
}
