//! Bounded world-local physics for arrows, gravity blocks, and primed TNT.
use super::*;
use crate::extensions::{
    EMPTY_AIR, EMPTY_CATALOG, EMPTY_DAMAGE, EMPTY_DURABILITY, EMPTY_FALL, EMPTY_FIRE, EMPTY_HAZARD,
    EMPTY_HUNGER, EMPTY_MINING, ForkContext, ForkId, ForkPayload, OrbInput, OrbUpdate,
};
use smolmc_protocol_777::{
    items as wire,
    presence::{self, EntitySnapshot},
    pvp::{self, Item},
};
use smolmc_world::{
    Material,
    collision::{Aabb, TerrainSnapshot},
};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Duration,
};

const MAX_ARROWS: usize = 64;
const MAX_FALLING: usize = 64;
const MAX_TNT: usize = 32;
const MAX_LIGHTNING: usize = 16;
/// `EntityType.LIGHTNING_BOLT` registry id.
const ENTITY_LIGHTNING_BOLT: i32 = 78;
const MAX_THROWABLES: usize = 64;
const MAX_CLOUDS: usize = 64;
const MAX_SPECIALS: usize = 64;
const MAX_BOBBERS: usize = 32;
const MAX_HURTING: usize = 16;
const MAX_FANGS: usize = 16;
const MAX_ORBS: usize = 64;
const MAX_GRAVITY_QUEUE: usize = 256;
const MAX_DISPENSE_QUEUE: usize = 64;

/// Per-world sim entity IDs (`ServerLevel.nextEntityId`): each world's
/// counter starts at 1_500_000_000 and advances by one per simulated
/// entity, so a world's summons see contiguous ids.
impl SimEntities {
    pub(super) fn alloc_sim_id(&self) -> Option<i32> {
        self.next_sim_id
            .try_update(Relaxed, Relaxed, |n| n.checked_add(1))
            .ok()
    }
}

/// `AABB.clip` entry point of the segment `from -> to` through the box
/// (slab method), or None when the segment misses the box.
fn clip_entry(b: ([f64; 3], [f64; 3]), from: [f64; 3], to: [f64; 3]) -> Option<[f64; 3]> {
    let mut t0 = 0.0f64;
    let mut t1 = 1.0f64;
    for i in 0..3 {
        let d = to[i] - from[i];
        if d.abs() < 1e-12 {
            if from[i] < b.0[i] || from[i] > b.1[i] {
                return None;
            }
        } else {
            let mut ta = (b.0[i] - from[i]) / d;
            let mut tb = (b.1[i] - from[i]) / d;
            if ta > tb {
                std::mem::swap(&mut ta, &mut tb);
            }
            t0 = t0.max(ta);
            t1 = t1.min(tb);
            if t0 > t1 {
                return None;
            }
        }
    }
    if t0 <= 0.0 || t0 > 1.0 {
        return None;
    }
    Some([
        from[0] + t0 * (to[0] - from[0]),
        from[1] + t0 * (to[1] - from[1]),
        from[2] + t0 * (to[2] - from[2]),
    ])
}

fn sim_cell(pos: [f64; 3]) -> ChunkPos {
    ChunkPos {
        x: (pos[0].floor() as i32).div_euclid(16),
        z: (pos[2].floor() as i32).div_euclid(16),
    }
}

fn angle_u8(value: f32) -> u8 {
    (f64::from(value).mul_add(256.0 / 360.0, 0.0).floor() as i32) as u8
}

fn dir_angles(v: [f64; 3]) -> (u8, u8) {
    let horiz = (v[0] * v[0] + v[2] * v[2]).sqrt();
    let yaw = (-v[0]).atan2(v[2]).to_degrees() as f32;
    let pitch = (-v[1]).atan2(horiz).to_degrees() as f32;
    (angle_u8(pitch), angle_u8(yaw))
}

pub(super) struct SimEntities {
    /// Per-world entity id counter (`ServerLevel.nextEntityId`), seeded
    /// in `Default` (AtomicI32's derive-default of 0 is not a valid id).
    pub next_sim_id: std::sync::atomic::AtomicI32,
    pub arrows: HashMap<i32, Arrow>,
    pub rockets: HashMap<i32, Rocket>,
    pub falling: HashMap<i32, FallingBlock>,
    pub tnts: HashMap<i32, PrimedTnt>,
    pub throwables: HashMap<i32, Throwable>,
    pub clouds: HashMap<i32, Cloud>,
    pub specials: HashMap<i32, Special>,
    pub bobbers: HashMap<i32, FishingBobber>,
    pub lightning: HashMap<i32, Lightning>,
    pub hurting: HashMap<i32, HurtingProjectile>,
    pub fangs: HashMap<i32, Fangs>,
    /// `ExperienceOrb` entities (`/summon minecraft:experience_orb`):
    /// attraction, gravity and `playerTouch` Mending pickup.
    pub orbs: HashMap<i32, ExperienceOrbSim>,
    /// `FallingBlock.getDelayAfterPlace` scheduling: each position carries
    /// the virtual time its scheduled block tick fires (placed + 2 ticks).
    pub pending_gravity: VecDeque<(Instant, [i32; 3])>,
    /// `DispenserBlock.neighborChanged` scheduling: each dispenser position
    /// carries the virtual time its `TRIGGER_DURATION = 4` scheduled tick
    /// fires (triggered + 4 ticks).
    pub pending_dispense: VecDeque<(Instant, [i32; 3])>,
    pub detaching: HashSet<[i32; 3]>,
    /// `LivingEntity.removeArrowTime` per victim: the synced arrow count
    /// (`arrow_counts`) decays `20 * (30 - count)` player ticks after the
    /// first lodged arrow, one decrement per tick.
    pub arrow_decay: HashMap<i32, i32>,
}

impl Default for SimEntities {
    fn default() -> Self {
        Self {
            next_sim_id: std::sync::atomic::AtomicI32::new(1_500_000_000),
            arrows: HashMap::new(),
            rockets: HashMap::new(),
            falling: HashMap::new(),
            tnts: HashMap::new(),
            throwables: HashMap::new(),
            clouds: HashMap::new(),
            specials: HashMap::new(),
            bobbers: HashMap::new(),
            lightning: HashMap::new(),
            hurting: HashMap::new(),
            fangs: HashMap::new(),
            orbs: HashMap::new(),
            pending_gravity: VecDeque::new(),
            pending_dispense: VecDeque::new(),
            detaching: HashSet::new(),
            arrow_decay: HashMap::new(),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum ThrowableKind {
    EnderPearl,
    Snowball,
    Egg,
    SplashPotion(u8),
    LingeringPotion(u8),
    FireCharge,
    WindCharge,
}

impl ThrowableKind {
    fn entity_type(self) -> i32 {
        match self {
            Self::EnderPearl => pvp::ENTITY_ENDER_PEARL,
            Self::Snowball => pvp::ENTITY_SNOWBALL,
            Self::Egg => pvp::ENTITY_EGG,
            Self::SplashPotion(_) => pvp::ENTITY_SPLASH_POTION,
            Self::LingeringPotion(_) => pvp::ENTITY_LINGERING_POTION,
            Self::FireCharge => pvp::ENTITY_SMALL_FIREBALL,
            Self::WindCharge => pvp::ENTITY_WIND_CHARGE,
        }
    }
    fn item(self) -> Option<Item> {
        match self {
            Self::EnderPearl => Some(Item::EnderPearl),
            Self::Snowball => Some(Item::Snowball),
            Self::Egg => Some(Item::Egg),
            Self::SplashPotion(_) => Some(Item::SplashPotion),
            // `lingering_potion` has no `Item` const; the spawn packet's
            // item meta is optional (like FireCharge/WindCharge).
            Self::LingeringPotion(_) => None,
            Self::FireCharge | Self::WindCharge => None,
        }
    }
}

pub(super) struct Throwable {
    owner: i32,
    kind: ThrowableKind,
    position: [f64; 3],
    velocity: [f64; 3],
    /// `Entity.tickCount` since spawn — drives `ProjectileUtil.computeMargin`
    /// for splash-potion clipping.
    age: u32,
    despawn_at: Instant,
    viewers: HashSet<i32>,
}

/// `AreaEffectCloud` spawned by a lingering potion (`ThrownLingeringPotion
/// .onHitAsPotion`): radius 3, `radiusOnUse` -0.5, duration 600 (per-tick
/// decay -3/600), waitTime 10, applications every 5th tick with a 20-tick
/// reapplication delay per victim; the pending radius (DATA_RADIUS index 8)
/// syncs at the start of the following tick (`ServerEntity.sendChanges`).
pub(super) struct Cloud {
    owner: i32,
    kind: u8,
    position: [f64; 3],
    radius: f32,
    age: u32,
    until: HashMap<i32, u32>,
    dirty: bool,
    viewers: HashSet<i32>,
}

pub(super) struct FishingBobber {
    caster: i32,
    hooked: Option<i32>,
    position: [f64; 3],
    velocity: [f64; 3],
    expires_at: Instant,
    viewers: HashSet<i32>,
}

pub(super) struct Arrow {
    shooter: i32,
    pickup_allowed: bool,
    /// `AbstractArrow` constructor (`Pickup.CREATIVE_ONLY`): an arrow fired
    /// by a creative player or by an Infinity bow (plain `minecraft:arrow`
    /// ammo) keeps `CREATIVE_ONLY`, which `tryPickup` only lets through
    /// `hasInfiniteMaterials()`.
    creative_only: bool,
    position: [f64; 3],
    velocity: [f64; 3],
    damage: f32,
    /// `AbstractArrow.firedFromWeapon`'s `punch.json` level, captured at
    /// launch from the firing bow: `doKnockback` pushes a successful hit
    /// with `level * 0.6 * (1 - KNOCKBACK_RESISTANCE)` along the arrow's
    /// normalized horizontal motion plus 0.1 vertically. Zero for every
    /// non-bow source (`firedFromWeapon` null or punch-less).
    punch: u8,
    /// `ThrownTrident`: fixed 8.0 `minecraft:trident` damage (no velocity
    /// scaling, no crit bonus, own hit sound).
    trident: bool,
    /// `channeling.json` level captured from the thrown trident stack at
    /// release (post-attack: bolt + thunder on a thundering, sky-visible
    /// victim that took the hit).
    pub(super) trident_channeling: u8,
    /// `ThrownTrident.ID_LOYALTY` (entity data index 11), captured from the
    /// thrown stack at release.
    loyalty: u8,
    /// `ThrownTrident.dealtDamage`: set by `onHitEntity` (and by the
    /// in-ground timeout, not modelled). A Loyalty trident starts its
    /// return on the next tick once dealt.
    dealt: bool,
    /// `clientSideReturnTridentTickCount != 0`: the single
    /// `item.trident.return` sound has played.
    return_sound: bool,
    /// `AbstractArrow.pickupItemStack`: the thrown stack with the throw
    /// wear (`TridentItem.releaseUsing` `hurtWithoutBreaking(1)`), handed
    /// to the owner by `player.take` on pickup or dropped at +0.1 y for a
    /// spectator owner.
    pub(super) pickup_item: pvp::Item,
    /// Physics passes completed (`Entity.tickCount`; the outbound hit
    /// margin keys off it).
    age: u32,
    /// Player-fired projectile spawned while a scheduled pass was already
    /// due: that pass (vanilla's connection phase applies the packet AFTER
    /// the level phase) is a no-op physics tick. Spawned with a future
    /// deadline, the first scheduled pass is the true first tick.
    /// Mob/dispenser fire happens inside the pass, already after the
    /// arrow tick phase.
    fresh: bool,
    /// `TippedArrowItem`/`SpectralArrowItem` payload, applied only when the
    /// hit deals damage (`AbstractArrow.doPostHurtEffects`).
    payload: ArrowPayload,
    crit: bool,
    /// `AbstractArrow.pierceLevel` (the crossbow's `piercing.json` level):
    /// the arrow hits `pierceLevel + 1` entities, never lodges or deflects
    /// off them, and is discarded on the last hit.
    pierce_level: u8,
    /// `piercingIgnoreEntityIds`: entities this arrow already hit
    /// (`canHitEntity` excludes them from further collisions).
    pierced: Vec<i32>,
    stuck: bool,
    stuck_pos: [i32; 3],
    /// `AbstractArrow.shakeTime`: `onHitBlock` sets 7 at landing and
    /// `tick` decrements it on every stuck pass; `playerTouch` only takes
    /// the arrow once it reaches 0 (pickup at landing tick + 7 exactly).
    shake: u8,
    despawn_at: Instant,
    viewers: HashSet<i32>,
}

/// The status payload a carried arrow applies on a damaging hit.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum ArrowPayload {
    None,
    /// `TippedArrowItem`: the potion's effects at scale 0.125
    /// (`getPotionDurationScale`), duration `floor(900 * 0.125) = 112`.
    Poison(u8),
    /// `SpectralArrowItem`: `GLOWING` for 200 ticks.
    Spectral,
    /// Flame bow: the arrow burns at launch (`Ignite(100.0F)` on
    /// `PROJECTILE_SPAWNED`) and ignites the victim for 5 s on a hit.
    Flame,
    /// `Bogged.getArrow` (:114-121) / `Stray.getArrow` (:58-66): the
    /// arrow carries a raw `MobEffectInstance` applied at FULL duration
    /// on a damaging hit (`AbstractArrow.doPostHurtEffects` — no potion
    /// scaling).
    MobEffect(crate::effects::EffectKind, u8, i32),
}

/// `SpectralArrowItem.createArrow` spawns the dedicated
/// `EntityTypes.SPECTRAL_ARROW`; plain and tipped arrows spawn
/// `EntityTypes.ARROW`.
fn arrow_entity_type(payload: ArrowPayload) -> i32 {
    if payload == ArrowPayload::Spectral {
        pvp::ENTITY_SPECTRAL_ARROW
    } else {
        pvp::ENTITY_ARROW
    }
}

/// `AbstractHurtingProjectile` (`SmallFireball`, `WitherSkull`): a
/// straight-flying damaging projectile. No gravity, no drag; `acceleration_power`
/// 0 keeps the velocity constant. On an entity hit it deals damage with
/// projectile attribution and applies its effect (ignite 5 s / WITHER + a
/// radius-1 explosion); on a block hit it despawns (the skull explodes first).
/// LIMITS: `acceleration_power` defaults to 0.0 here (vanilla's
/// `AbstractHurtingProjectile` default is 0.1 — a non-zero tag accelerates
/// the flight in vanilla but is ignored); a fireball's block hit does not
/// place a fire block (vanilla `SmallFireball.onHitBlock`); a mob victim of
/// a skull/fireball takes only the base damage (no WITHER effect, no
/// ignition — vanilla applies both to any `LivingEntity` victim); no
/// registered row asserts those combinations.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum HurtingKind {
    SmallFireball,
    WitherSkull,
    /// `fireball` (ghast): as `SmallFireball`, but in the
    /// `#redirectable_projectile` tag.
    Fireball,
    /// `dragon_fireball`: as `SmallFireball`, NOT redirectable.
    DragonFireball,
    /// `llama_spit`: drag 0.99 + gravity 0.06 per tick; the hit deals
    /// `spit` 1.0 only when the owner is a living entity (vanilla
    /// `LlamaSpit.onHitEntity`), and an entity hit never discards it.
    LlamaSpit,
}

impl HurtingKind {
    const fn entity_type(self) -> i32 {
        match self {
            Self::SmallFireball => pvp::ENTITY_SMALL_FIREBALL,
            Self::WitherSkull => pvp::ENTITY_WITHER_SKULL,
            Self::Fireball => pvp::ENTITY_FIREBALL,
            Self::DragonFireball => pvp::ENTITY_DRAGON_FIREBALL,
            Self::LlamaSpit => pvp::ENTITY_LLAMA_SPIT,
        }
    }
    /// `data/minecraft/tags/entity_type/redirectable_projectile.json`:
    /// `fireball`, `wind_charge`, `breeze_wind_charge` — only the ghast
    /// `fireball` of the four hurting projectiles is redirectable.
    pub(super) const fn redirectable(self) -> bool {
        matches!(self, Self::Fireball)
    }
}

pub(super) struct HurtingProjectile {
    pub kind: HurtingKind,
    /// The resolved owner entity id (the fixed-`UUID` blaze/zombie), `None`
    /// when the projectile is unowned.
    pub owner: Option<i32>,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    /// The velocity last published in a SetEntityMotion. `ServerEntity
    /// .sendChanges` only syncs movement when `needsSync` (deflection);
    /// a resting projectile never emits motion packets.
    pub synced: [f64; 3],
    pub viewers: HashSet<i32>,
}

/// Non-living, non-projectile sim entities targeted by `Player.attack`
/// (`edge_targets_special`): end crystals, wind charges, shulker bullets,
/// display entities, markers and interactions.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum SpecialKind {
    EndCrystal {
        invulnerable: bool,
    },
    /// `wind_charge`: `noDeflectTicks` starts at 5, one per own tick;
    /// `WindCharge.deflect` refuses while > 0.
    WindCharge,
    /// `breeze_wind_charge`: no grace counter — deflectable at once.
    BreezeWindCharge,
    ShulkerBullet,
    BlockDisplay,
    ItemDisplay,
    TextDisplay,
    /// `marker`: never sent to clients, but `getEntityOrPart` resolves it.
    Marker,
    Interaction,
}

impl SpecialKind {
    /// The entity-type registry path of the kind (`@e[type=<path>]`
    /// filters, `/data` queries, death-message type names).
    pub(super) const fn registry_name(self) -> &'static str {
        match self {
            Self::EndCrystal { .. } => "end_crystal",
            Self::WindCharge => "wind_charge",
            Self::BreezeWindCharge => "breeze_wind_charge",
            Self::ShulkerBullet => "shulker_bullet",
            Self::BlockDisplay => "block_display",
            Self::ItemDisplay => "item_display",
            Self::TextDisplay => "text_display",
            Self::Marker => "marker",
            Self::Interaction => "interaction",
        }
    }
    const fn entity_type(self) -> i32 {
        match self {
            Self::EndCrystal { .. } => pvp::ENTITY_END_CRYSTAL,
            Self::WindCharge => pvp::ENTITY_WIND_CHARGE,
            Self::BreezeWindCharge => pvp::ENTITY_BREEZE_WIND_CHARGE,
            Self::ShulkerBullet => pvp::ENTITY_SHULKER_BULLET,
            Self::BlockDisplay => pvp::ENTITY_BLOCK_DISPLAY,
            Self::ItemDisplay => pvp::ENTITY_ITEM_DISPLAY,
            Self::TextDisplay => pvp::ENTITY_TEXT_DISPLAY,
            Self::Marker => pvp::ENTITY_MARKER,
            Self::Interaction => pvp::ENTITY_INTERACTION,
        }
    }
    /// `data/minecraft/tags/entity_type/redirectable_projectile.json`.
    pub(super) const fn redirectable(self) -> bool {
        matches!(self, Self::WindCharge | Self::BreezeWindCharge)
    }
    /// The attack bounding box: half width and height (y starts at the
    /// entity position, like `Entity.getDimensions`/`AABB` of the type).
    pub(super) const fn box_size(self) -> (f64, f64) {
        match self {
            // `EndCrystal`: 2×2 (the test's eye-to-box reach anchor).
            Self::EndCrystal { .. } => (1.0, 2.0),
            // `Interaction` defaults to 1.5×1.5; the row summons 1×1.
            Self::Interaction => (0.75, 1.5),
            // Projectiles and the small block-like entities.
            Self::ShulkerBullet => (0.125, 0.125),
            Self::Marker => (0.0, 0.0),
            _ => (0.5, 0.5),
        }
    }
}

pub(super) struct Special {
    pub kind: SpecialKind,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    /// `Entity.customName` from the summon NBT `CustomName` (markers and
    /// other non-sent kinds keep it for `getDisplayName` in death
    /// messages; `None` when summoned without one).
    pub name: Option<String>,
    /// `WindCharge.noDeflectTicks` (5 at spawn, −1 per own tick); 0 for
    /// every other kind.
    pub no_deflect_ticks: i32,
    /// `Interaction.response` (default true): `skipAttackInteraction`
    /// returns `!response`, so a `response:0b` interaction consumes the
    /// attack silently and records it.
    pub response: bool,
    /// `Interaction.attack` (`PlayerAction`): attacker UUID + game time.
    pub attack: Option<([u8; 16], i64)>,
    /// The velocity last published in a SetEntityMotion (deflection sync).
    pub synced: [f64; 3],
    pub viewers: HashSet<i32>,
    /// `ShulkerBullet` homing state — `Some` only for a `shulker_bullet`
    /// summoned with a `Target`.
    pub bullet: Option<BulletState>,
}

/// `ShulkerBullet` flight state: the resolved victim (`Target`), the homing
/// `targetDelta` (`TXD/TYD/TZD`) and the resolved owner (`Owner`).
pub(super) struct BulletState {
    pub target: Option<i32>,
    pub delta: [f64; 3],
    pub owner: Option<i32>,
}

/// `EvokerFangs`: stationary ground spikes. `warmupDelayTicks` decrements
/// every tick; once negative the fangs broadcast entity event 4 (once) and
/// at exactly −8 damage every `LivingEntity` in their bounding box (0.5×0.8)
/// inflated by (0.2, 0, 0.2); `lifeTicks` (22) then counts down to discard.
pub(super) struct Fangs {
    /// The resolved owner entity id (the fixed-`UUID` evoker), `None` when
    /// unowned.
    pub owner: Option<i32>,
    pub warmup: i32,
    pub sent_spike: bool,
    pub life: i32,
    pub position: [f64; 3],
    pub viewers: HashSet<i32>,
}

/// `ExperienceOrb` (`ExperienceOrb.java`): a value-carrying orb that is
/// attracted to the nearest player within 8 blocks
/// (`followNearbyPlayer`) and collected by `Player.aiStep`
/// (`playerTouch` → Mending repair + leftover experience).
#[derive(Clone)]
pub(super) struct ExperienceOrbSim {
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    /// `DATA_VALUE` — the orb's experience value (entity data index 8).
    pub value: i32,
    /// `Count` (`readAdditionalSaveData` positive int, default 1): the
    /// orb is taken `count` times, one per `playerTouch`, discarded at 0.
    pub count: i32,
    /// `age` — `tick` increments once per tick; `>= 6000` discards.
    pub age: i32,
    /// `Entity.noGravity` (`NoGravity` NBT): skips the 0.03 gravity term.
    pub no_gravity: bool,
    /// Fixed UUID for `/data get entity <uuid>` (summon `UUID` tag).
    pub uuid: Option<[u8; 16]>,
    /// `Entity.tickCount`: incremented by `Entity.commonTick` before every
    /// `tick`; `scanForMerges` runs on `tickCount % 20 == 1`.
    pub tick_count: u32,
    /// `followingPlayer` member id cache (`followNearbyPlayer` keeps it
    /// while within 8 blocks).
    pub follower: Option<i32>,
    pub viewers: HashSet<i32>,
}

/// `FireworkRocketEntity`: a `shotAtAngle` crossbow rocket — straight
/// motion, explodes on contact (`onHitEntity`) or when `life > lifetime`
/// (the item constructor: `10 * flightCount + nextInt(6) + nextInt(7)`).
pub(super) struct Rocket {
    shooter: i32,
    /// `Fireworks.explosions` count: 0 deals no damage (`dealExplosionDamage`).
    explosions: usize,
    life: i32,
    lifetime: i32,
    position: [f64; 3],
    velocity: [f64; 3],
    viewers: HashSet<i32>,
}

pub(super) struct FallingBlock {
    material: Material,
    origin: [i32; 3],
    position: [f64; 3],
    velocity: [f64; 3],
    /// `Entity.fallDistance`: accumulated while descending
    /// (`Entity.checkFallDamage` subtracts the float-cast downward move each
    /// tick); consumed by `FallingBlockEntity.causeFallDamage` on landing.
    fall_distance: f64,
    ticks: u16,
    viewers: HashSet<i32>,
}

pub(super) struct PrimedTnt {
    position: [f64; 3],
    velocity: [f64; 3],
    fuse: i32,
    /// `PrimedTnt.owner` (`TntBlock` igniter): the indirect source of the
    /// blast (`Explosion.getIndirectSourceEntity`). Chain reactions and
    /// `/summon` keep `None` (owner inheritance is out of this slice).
    owner: Option<i32>,
    viewers: HashSet<i32>,
}

/// `LightningBolt`: `life` 2, then 1..=3 `flashes` that re-arm `life`.
pub(super) struct Lightning {
    position: [f64; 3],
    life: i32,
    flashes: i32,
    viewers: HashSet<i32>,
}

pub(super) fn random_below(n: u32) -> u32 {
    let mut bytes = [0u8; 4];
    if openssl::rand::rand_bytes(&mut bytes).is_err() {
        return 0;
    }
    u32::from_be_bytes(bytes) % n.max(1)
}

/// `FireBlock.getStateForPlacement`'s support check (the port
/// approximation used by flint-and-steel): an air cell whose below block
/// — or one of the five neighbours — is solid.
fn lightning_fire_supported(terrain: &TerrainSnapshot, pos: [i32; 3]) -> bool {
    if !terrain.block(pos).air() {
        return false;
    }
    let below = [pos[0], pos[1] - 1, pos[2]];
    terrain.block(below).solid()
        || [[0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0], [0, 1, 0]]
            .iter()
            .any(|o| {
                terrain
                    .block([pos[0] + o[0], pos[1] + o[1], pos[2] + o[2]])
                    .solid()
            })
}

pub(super) struct WorldCtx {
    pub(super) terrain: TerrainSnapshot,
    pub(super) blocks: gameplay::BlockOwner,
    pub(super) item_config: gameplay::ItemConfig,
    pub(super) chests: Option<Arc<crate::storage::Chests>>,
    pub(super) furnaces: Option<Arc<crate::furnace::Furnaces>>,
}

impl SimEntities {
    pub(super) fn is_empty(&self) -> bool {
        self.arrows.is_empty()
            && self.rockets.is_empty()
            && self.falling.is_empty()
            && self.tnts.is_empty()
            && self.throwables.is_empty()
            && self.clouds.is_empty()
            && self.specials.is_empty()
            && self.bobbers.is_empty()
            && self.lightning.is_empty()
            && self.hurting.is_empty()
            && self.fangs.is_empty()
            && self.orbs.is_empty()
            && self.pending_gravity.is_empty()
            && self.pending_dispense.is_empty()
            && self.detaching.is_empty()
            && self.arrow_decay.is_empty()
    }

    pub(super) fn queue_gravity(&mut self, pos: [i32; 3]) {
        // `FallingBlock.onPlace`/`updateShape` schedule the block tick 2
        // ticks later (`getDelayAfterPlace`); a virtual tick is 50 ms.
        self.queue_gravity_delay(pos, 2);
    }

    /// `FallingBlock.getDelayAfterPlace` is 2 for the falling-block family
    /// but 5 for `DragonEggBlock` (DragonEggBlock.java:66-68).
    pub(super) fn queue_gravity_delay(&mut self, pos: [i32; 3], delay_ticks: i32) {
        let due = Instant::now() + Duration::from_millis(50 * delay_ticks.max(0) as u64);
        if self.pending_gravity.len() < MAX_GRAVITY_QUEUE
            && !self.pending_gravity.iter().any(|&(_, p)| p == pos)
        {
            self.pending_gravity.push_back((due, pos));
        }
    }

    /// `DispenserBlock.neighborChanged` schedules the dispense 4 ticks
    /// later (`TRIGGER_DURATION`); a virtual tick is 50 ms. No dedupe:
    /// the `TRIGGERED` flag is the vanilla guard against re-scheduling.
    pub(super) fn queue_dispense(&mut self, pos: [i32; 3], now: Instant) {
        let due = now + Duration::from_millis(200);
        if self.pending_dispense.len() < MAX_DISPENSE_QUEUE {
            self.pending_dispense.push_back((due, pos));
        }
    }

    pub(super) fn remove_viewer(&mut self, viewer: i32) {
        for e in self.arrows.values_mut() {
            e.viewers.remove(&viewer);
        }
        for e in self.rockets.values_mut() {
            e.viewers.remove(&viewer);
        }
        for e in self.falling.values_mut() {
            e.viewers.remove(&viewer);
        }
        for e in self.tnts.values_mut() {
            e.viewers.remove(&viewer);
        }
        for e in self.throwables.values_mut() {
            e.viewers.remove(&viewer);
        }
        for e in self.bobbers.values_mut() {
            e.viewers.remove(&viewer);
        }
        for e in self.orbs.values_mut() {
            e.viewers.remove(&viewer);
        }
    }
}

impl InstanceDir {
    pub(super) fn world_ctx(&self) -> Option<WorldCtx> {
        let game = self.members.values().find_map(|m| m.game.as_ref())?;
        let mut g = game.lock().unwrap();
        g.refresh_terrain();
        Some(WorldCtx {
            terrain: g.terrain.clone()?,
            blocks: g.blocks.clone()?,
            item_config: g.item_config,
            chests: g.chests.clone(),
            furnaces: g.furnaces.clone(),
        })
    }

    pub(super) fn sim_sync_viewers(
        &self,
        id: i32,
        pos: [f64; 3],
        viewers: &mut HashSet<i32>,
        spawn_packets: &[Vec<u8>],
        update_packets: &[Vec<u8>],
    ) {
        let cell_pos = sim_cell(pos);
        let mut candidates: Vec<i32> = self
            .subscribers
            .get(&cell_pos)
            .into_iter()
            .flatten()
            .copied()
            .chain(viewers.iter().copied())
            .collect();
        candidates.sort_unstable();
        candidates.dedup();
        for viewer in candidates {
            let Some(member) = self.members.get(&viewer) else {
                viewers.remove(&viewer);
                continue;
            };
            let pose = member.pending.lock().unwrap().latest;
            let visible = pose.tracks_entity(pos, super::MOB_TRACKING_CHUNKS);
            let had = viewers.contains(&viewer);
            if visible && !had {
                viewers.insert(viewer);
                self.critical(
                    viewer,
                    gameplay::Delivery::packets(None, spawn_packets.to_vec()),
                );
            } else if visible && had && !update_packets.is_empty() {
                self.critical(
                    viewer,
                    gameplay::Delivery::packets(None, update_packets.to_vec()),
                );
            } else if !visible && had {
                viewers.remove(&viewer);
                self.critical(
                    viewer,
                    gameplay::Delivery::packets(None, vec![presence::entity_remove(id)]),
                );
            }
        }
    }

    pub(super) fn sim_despawn(&self, id: i32, viewers: HashSet<i32>) {
        if viewers.is_empty() {
            return;
        }
        let pkt = vec![presence::entity_remove(id)];
        for viewer in viewers {
            self.critical(viewer, gameplay::Delivery::packets(None, pkt.clone()));
        }
    }

    pub(super) fn sim_sound_near(&self, center: [f64; 3], name: &str, volume: f32) {
        let mut seed = [0u8; 8];
        let _ = openssl::rand::rand_bytes(&mut seed);
        let block = [
            center[0].floor() as i32,
            center[1].floor() as i32,
            center[2].floor() as i32,
        ];
        let pkt = if (volume - 1.0).abs() < 1e-4 {
            pvp::sound(name, center, i64::from_be_bytes(seed))
        } else {
            pvp::block_sound(name, block, i64::from_be_bytes(seed), volume)
        };
        self.sim_send_sound(center, pkt);
    }

    pub(super) fn sim_mob_sound(&self, center: [f64; 3], name: &str, hostile: bool, pitch: f32) {
        let mut seed = [0u8; 8];
        let _ = openssl::rand::rand_bytes(&mut seed);
        self.sim_send_sound(
            center,
            pvp::mob_sound(name, center, i64::from_be_bytes(seed), hostile, pitch),
        );
    }

    fn sim_send_sound(&self, center: [f64; 3], pkt: Vec<u8>) {
        let packets: Arc<[Vec<u8>]> = Arc::from([pkt]);
        let at = Instant::now();
        for (&viewer, member) in &self.members {
            let pose = member.pending.lock().unwrap().latest;
            let dist_sq: f64 = (0..3)
                .map(|i| (pose.state.position[i] - center[i]).powi(2))
                .sum();
            if pose.ready && dist_sq < 256. {
                self.critical(
                    viewer,
                    gameplay::Delivery::Packets {
                        entity: None,
                        packets: Arc::clone(&packets),
                        at,
                    },
                );
            }
        }
    }

    /// `/summon small_fireball` / `wither_skull`: a straight-flying damaging
    /// projectile. Resolves the `Owner` UUID to the fixed-`UUID` mob (the
    /// inert blaze/zombie owner) and replies with the entity id.
    pub(super) fn sim_spawn_hurting(
        &mut self,
        kind: HurtingKind,
        position: [f64; 3],
        velocity: [f64; 3],
        owner_uuid: Option<[u8; 16]>,
        _now: Instant,
    ) -> Option<i32> {
        if self.sim.hurting.len() >= MAX_HURTING {
            return None;
        }
        let owner = owner_uuid.and_then(|u| {
            self.mobs
                .entities
                .iter()
                .find(|(_, m)| m.uuid == Some(u))
                .map(|(id, _)| *id)
        });
        let id = self.sim.alloc_sim_id()?;
        let (pitch, yaw) = dir_angles(velocity);
        let spawn = vec![pvp::spawn_entity(
            id,
            kind.entity_type(),
            position,
            velocity,
            pitch,
            yaw,
            owner.unwrap_or(0),
        )];
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        self.sim.hurting.insert(
            id,
            HurtingProjectile {
                kind,
                owner,
                position,
                velocity,
                synced: velocity,
                viewers,
            },
        );
        Some(id)
    }

    /// `/summon evoker_fangs`: stationary ground spikes. Resolves the
    /// `Owner` UUID to the fixed-`UUID` evoker and replies with the entity
    /// id.
    pub(super) fn sim_spawn_fangs(
        &mut self,
        position: [f64; 3],
        warmup: i32,
        owner_uuid: Option<[u8; 16]>,
        _now: Instant,
    ) -> Option<i32> {
        if self.sim.fangs.len() >= MAX_FANGS {
            return None;
        }
        let owner = owner_uuid.and_then(|u| {
            self.mobs
                .entities
                .iter()
                .find(|(_, m)| m.uuid == Some(u))
                .map(|(id, _)| *id)
        });
        let id = self.sim.alloc_sim_id()?;
        let spawn = vec![pvp::spawn_entity(
            id,
            pvp::ENTITY_EVOKER_FANGS,
            position,
            [0.; 3],
            0,
            0,
            // `Entity.getAddEntityPacket`: the fangs' wire `data` is 0
            // (the owner is an NBT/entity-reference detail the client
            // never reads for fangs).
            0,
        )];
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        self.sim.fangs.insert(
            id,
            Fangs {
                owner,
                warmup,
                sent_spike: false,
                // `EvokerFangs` constructor: `lifeTicks = 22`.
                life: 22,
                position,
                viewers,
            },
        );
        Some(id)
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn sim_spawn_arrow(
        &mut self,
        shooter: i32,
        position: [f64; 3],
        velocity: [f64; 3],
        damage: f32,
        crit: bool,
        trident: bool,
        loyalty: u8,
        pierce: u8,
        payload: ArrowPayload,
        now: Instant,
    ) -> Option<i32> {
        if self.sim.arrows.len() >= MAX_ARROWS {
            return None;
        }
        let id = self.sim.alloc_sim_id()?;
        // `AbstractArrow` constructor copies `firedFromWeapon`; Power is
        // applied on hit (`EnchantmentHelper.modifyDamage(firedFromWeapon,
        // ...)`, `power.json` add linear(1.0, 0.5)) and the Infinity /
        // creative state sets `Pickup.CREATIVE_ONLY`. Both fold into the
        // stored spawn state here. The shooter's game is read with
        // `try_lock`: the release paths drop their own lock before spawning,
        // and a missing lock must never deadlock the tick.
        let mut damage = damage;
        let mut creative_only = false;
        let mut punch = 0u8;
        if shooter != 0
            && let Some(game) = self
                .members
                .get(&shooter)
                .and_then(|m| m.game.as_ref())
                .and_then(|g| g.try_lock().ok())
        {
            let power_id = smolmc_protocol_777::components::enchantment_id("power");
            let infinity_id = smolmc_protocol_777::components::enchantment_id("infinity");
            let punch_id = smolmc_protocol_777::components::enchantment_id("punch");
            let mut infinity_bow = false;
            for slot in [36 + game.inventory.selected as usize, 45] {
                let item = game.inventory.slots[slot];
                // `firedFromWeapon` is a bow: only bows carry Power /
                // Infinity (the registry name is `minecraft:bow`).
                if !item
                    .info()
                    .is_some_and(|i| i.name.ends_with(":bow") || i.name.ends_with("_bow"))
                {
                    continue;
                }
                let mut power_level = 0;
                for &(ench, level) in item.enchantments() {
                    if Some(ench) == power_id {
                        power_level = power_level.max(level);
                    }
                    if Some(ench) == infinity_id {
                        infinity_bow = true;
                    }
                    // `punch.json`: `max_level` 2, `#arrows` direct
                    // attackers; the level rides the arrow as
                    // `firedFromWeapon`'s enchantment for `doKnockback`.
                    if Some(ench) == punch_id {
                        punch = punch.max(level);
                    }
                }
                if power_level > 0 {
                    damage += 1.0 + 0.5 * (power_level as f32 - 1.0);
                }
            }
            // `ProjectileWeaponItem.useAmmo`: Infinity keeps only the plain
            // `minecraft:arrow` ammo (consumed arrows are not INTANGIBLE);
            // creative (`instabuild`) keeps every arrow.
            if game.mode == 1 || (infinity_bow && payload == ArrowPayload::None) {
                creative_only = true;
            }
        }
        let (pitch, yaw) = dir_angles(velocity);
        let spawn = vec![pvp::spawn_entity(
            id,
            if trident {
                pvp::ENTITY_TRIDENT
            } else if payload == ArrowPayload::Spectral {
                pvp::ENTITY_SPECTRAL_ARROW
            } else {
                pvp::ENTITY_ARROW
            },
            position,
            velocity,
            pitch,
            yaw,
            shooter,
        )];
        let mut viewers = HashSet::new();
        // `ProjectileWeaponItem.createProjectile`: a critical shot sets
        // `setCritArrow(isCrit)` — `AbstractArrow.ID_FLAGS` (index 8)
        // bit 0. A flame arrow spawns burning: `Ignite(100.0F)` on
        // `PROJECTILE_SPAWNED` — `DATA_SHARED_FLAGS_ID` (index 0) bit 0.
        // `sim_sync_viewers` delivers spawn packets only to new viewers,
        // so the flags fold into the spawn delivery.
        let mut initial = spawn;
        let crit_pkt = crit.then(|| pvp::entity_data_byte(id, 8, 1));
        if let Some(pkt) = crit_pkt {
            initial.push(pkt);
        }
        // `ThrownTrident.ID_LOYALTY` (index 11): a Loyalty trident carries
        // its level in the spawn data; the return physics read it back.
        if trident && loyalty > 0 {
            initial.push(pvp::entity_data_byte(id, 11, loyalty));
        }
        if payload == ArrowPayload::Flame {
            initial.push(pvp::entity_shared_flags(id, 1));
        }
        self.sim_sync_viewers(id, position, &mut viewers, &initial, &[]);
        self.sim.arrows.insert(
            id,
            Arrow {
                shooter,
                // `setOwner` upgrades DISALLOWED to ALLOWED for a Player
                // owner; `ArrowItem.asProjectile` sets ALLOWED directly for
                // a dispensed (owner-less) arrow; a mob shot keeps
                // DISALLOWED.
                pickup_allowed: shooter == 0 || self.members.contains_key(&shooter),
                creative_only,
                position,
                velocity,
                damage,
                punch,
                trident,
                trident_channeling: 0,
                loyalty,
                dealt: false,
                return_sound: false,
                pickup_item: pvp::Item::Empty,
                age: 0,
                // Player-fired projectiles spawn between ticks; vanilla
                // applies the packet in the tick's connection phase (AFTER
                // the level phase), so a scheduled pass that is already due
                // (it fires before the next clock advance) must not move
                // the arrow — skip it. When the next deadline is still
                // future, the first scheduled pass is the projectile's true
                // first tick (no skip). Mob/dispenser fire happens inside
                // the pass, already after the arrow tick phase.
                fresh: self.members.contains_key(&shooter) && self.item_next <= now,
                payload,
                crit,
                pierce_level: pierce,
                pierced: Vec::new(),
                stuck: false,
                stuck_pos: [0; 3],
                shake: 0,
                despawn_at: now + Duration::from_secs(60),
                viewers,
            },
        );
        Some(id)
    }

    /// `CrossbowItem.createProjectile`: a `FireworkRocketEntity` from the
    /// loaded rocket — `shotAtAngle` (no upward acceleration), straight
    /// motion at the shooting power.
    pub(super) fn sim_spawn_rocket(
        &mut self,
        shooter: i32,
        position: [f64; 3],
        velocity: [f64; 3],
        explosions: usize,
    ) -> Option<i32> {
        if self.sim.rockets.len() >= MAX_ARROWS {
            return None;
        }
        let id = self.sim.alloc_sim_id()?;
        let (pitch, yaw) = dir_angles(velocity);
        let spawn = vec![pvp::spawn_entity(
            id,
            pvp::ENTITY_FIREWORK_ROCKET,
            position,
            velocity,
            pitch,
            yaw,
            shooter,
        )];
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        // The item constructor: `10 * flightCount + nextInt(6) + nextInt(7)`
        // with `flightCount` 1 (no `flight_duration` in the test item).
        self.sim.rockets.insert(
            id,
            Rocket {
                shooter,
                explosions,
                life: 0,
                lifetime: 10 + random_below(6) as i32 + random_below(7) as i32,
                position,
                velocity,
                viewers,
            },
        );
        Some(id)
    }

    /// `FireworkRocketEntity.tick`: straight `shotAtAngle` motion in four
    /// substeps; a hit on the move vector explodes at the end of the move
    /// that reaches the target (`onHitEntity`), otherwise the rocket
    /// explodes once `life > lifetime`. LIMITS: no block-hit explosion
    /// (`onHitBlock`), no `dealExplosionDamage` LOS clip, players only.
    fn sim_tick_rockets(&mut self, ctx: &WorldCtx, now: Instant) {
        let _ = ctx;
        let ids: Vec<i32> = self.sim.rockets.keys().copied().collect();
        for id in ids {
            let Some(mut rocket) = self.sim.rockets.remove(&id) else {
                continue;
            };
            let mut hit = None;
            for step in 1..=4 {
                let frac = f64::from(step) / 4.0;
                let probe = [
                    rocket.position[0] + rocket.velocity[0] * frac,
                    rocket.position[1] + rocket.velocity[1] * frac,
                    rocket.position[2] + rocket.velocity[2] * frac,
                ];
                // `FireworkRocketEntity` inherits `Projectile.canHitEntity`:
                // no team filter; a spectator is not `isPickable`.
                if self
                    .sim_find_projectile_target(rocket.shooter, probe)
                    .is_some()
                {
                    hit = Some(probe);
                    break;
                }
            }
            match hit {
                // `explode`: entity event 17, the damage pass, discard.
                Some(probe) => {
                    rocket.position = probe;
                    self.explode_firework(id, &rocket, probe, now);
                    self.sim_despawn(id, rocket.viewers);
                }
                None => {
                    rocket.life += 1;
                    if rocket.life > rocket.lifetime {
                        self.explode_firework(id, &rocket, rocket.position, now);
                        self.sim_despawn(id, rocket.viewers);
                        continue;
                    }
                    rocket.position = [
                        rocket.position[0] + rocket.velocity[0],
                        rocket.position[1] + rocket.velocity[1],
                        rocket.position[2] + rocket.velocity[2],
                    ];
                    let snap = EntitySnapshot {
                        position: rocket.position,
                        rotation: [0.; 2],
                        on_ground: true,
                        crouching: false,
                        sprinting: false,
                    };
                    let update = vec![
                        presence::position(id, snap),
                        pvp::velocity(id, rocket.velocity),
                    ];
                    self.sim_sync_viewers(id, rocket.position, &mut rocket.viewers, &[], &update);
                    self.sim.rockets.insert(id, rocket);
                }
            }
        }
    }

    /// `FireworkRocketEntity.explode`: entity event 17, then
    /// `dealExplosionDamage` — every player within 5 blocks takes
    /// `(5 + 2 * explosions) * sqrt((5 - d) / 5)` with the shooter as the
    /// cause and the rocket as the direct entity.
    fn explode_firework(&mut self, id: i32, rocket: &Rocket, pos: [f64; 3], now: Instant) {
        let pkt = pvp::entity_event(id, 17);
        for v in &rocket.viewers {
            self.critical(*v, gameplay::Delivery::packets(None, vec![pkt.clone()]));
        }
        if rocket.explosions == 0 {
            return;
        }
        let amount = 5.0 + 2.0 * rocket.explosions as f32;
        let targets: Vec<(i32, [f64; 3])> = self
            .members
            .iter()
            .filter_map(|(pid, m)| {
                let at = m.pending.lock().unwrap().latest.state.position;
                let d2 =
                    (at[0] - pos[0]).powi(2) + (at[1] - pos[1]).powi(2) + (at[2] - pos[2]).powi(2);
                (d2 <= 25.0).then_some((*pid, at))
            })
            .collect();
        for (target, at) in targets {
            let d =
                ((at[0] - pos[0]).powi(2) + (at[1] - pos[1]).powi(2) + (at[2] - pos[2]).powi(2))
                    .sqrt();
            let dmg = amount * (((5.0 - d).max(0.0)) / 5.0).sqrt() as f32;
            self.apply_firework_damage(rocket.shooter, id, target, pos, rocket.velocity, dmg, now);
        }
    }

    pub(super) fn sim_spawn_tnt(
        &mut self,
        pos: [i32; 3],
        fuse: i32,
        chain: bool,
        owner: Option<i32>,
        _now: Instant,
    ) -> bool {
        let position = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
        let velocity = if chain {
            [0.02, 0.2, -0.02]
        } else {
            [0.02, 0.2, 0.0]
        };
        self.sim_summon_tnt(position, velocity, fuse, owner)
    }

    /// `/summon tnt`: a `PrimedTnt` at `position` with `Motion` and `fuse`.
    pub(super) fn sim_summon_tnt(
        &mut self,
        position: [f64; 3],
        velocity: [f64; 3],
        fuse: i32,
        owner: Option<i32>,
    ) -> bool {
        if self.sim.tnts.len() >= MAX_TNT {
            return false;
        }
        let Some(id) = self.sim.alloc_sim_id() else {
            return false;
        };
        // `PrimedTnt` DATA_FUSE: `setFuse` from a non-default `fuse` NBT
        // dirties the accessor, so the pairing sync AND the first
        // `sendChanges` both carry it (the same value twice). The default
        // 80 equals the data default — `set` does not dirty it and it is
        // never sent before the first tick's decrement.
        let fuse_pkts = if fuse != 80 {
            vec![pvp::tnt_fuse(id, fuse), pvp::tnt_fuse(id, fuse)]
        } else {
            Vec::new()
        };
        let spawn: Vec<Vec<u8>> = std::iter::once(pvp::spawn_entity(
            id,
            pvp::ENTITY_TNT,
            position,
            velocity,
            0,
            0,
            0,
        ))
        .chain(fuse_pkts)
        .collect();
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        self.sim.tnts.insert(
            id,
            PrimedTnt {
                position,
                velocity,
                fuse,
                owner,
                viewers,
            },
        );
        true
    }

    pub(super) fn sim_tick(&mut self, now: Instant) {
        let Some(ctx) = self.world_ctx() else {
            return;
        };
        // `ServerLevel.tick`: the blockTicks phase runs before the entity
        // tick, and a FallingBlockEntity joins the entity tick list
        // immediately — it ticks for the first time in the SAME server
        // tick as its AddEntity (its k-th tick is k − 1 ticks after the
        // AddEntity, per `edge_phys_blocks`). Gravity detach therefore
        // runs BEFORE the falling-entity tick.
        self.sim_process_gravity(&ctx, now);
        self.sim_tick_falling(&ctx, now);
        self.sim_tick_arrows(&ctx, now);
        // `LivingEntity.tick` runs in the player tick, i.e. after the
        // projectile's own tick moved and hit: a hit this tick gets its
        // first decrement in this same tick.
        self.sim_tick_arrow_decay();
        // `DispenserBlock.tick` fires inside the pass, after the arrow
        // tick phase: a dispensed arrow spawns with `fresh = false` and
        // first moves on the next pass (`sim_spawn_arrow`).
        self.sim_process_dispense(&ctx, now);
        self.sim_tick_hurting(&ctx, now);
        self.sim_tick_fangs(now);
        self.sim_tick_rockets(&ctx, now);
        // Clouds tick BEFORE throwables: a cloud spawned by a lingering
        // potion hit first ticks the next one (`ServerLevel` queues
        // mid-tick entities), matching the ported timeline.
        self.sim_tick_clouds(now);
        self.sim_tick_throwables(&ctx, now);
        self.sim_tick_specials(now);
        self.sim_tick_bobbers(&ctx, now);
        self.sim_tick_tnts(&ctx, now);
        self.sim_tick_lightning(now);
        self.sim_tick_experience_orbs(&ctx, now);
    }

    /// `SummonCommand.createEntity` → `ExperienceOrb` constructor: the orb
    /// spawns at the exact position with `Value` from the summon tag
    /// (`readAdditionalSaveData`: `getShortOr("Value", 0)`). LIMIT: the
    /// vanilla constructor adds a small random toss and unsticks
    /// overlapping orbs; this orb starts at rest — attraction and the
    /// pickup window dominate the bounded scenarios.
    pub(super) fn sim_spawn_experience_orb(
        &mut self,
        pos: [f64; 3],
        value: i32,
        count: i32,
        age: i32,
        no_gravity: bool,
        uuid: Option<[u8; 16]>,
    ) -> bool {
        if self.sim.orbs.len() >= MAX_ORBS {
            return false;
        }
        let Some(id) = self.sim.alloc_sim_id() else {
            return false;
        };
        // `EntityTypes.EXPERIENCE_ORB` (id 50): `DATA_VALUE` is entity
        // data index 8 — `Entity` defines the shared flags 0-7 first
        // (`Entity.java:257-271`), matching the player-death orb spawn.
        let spawn = vec![
            pvp::spawn_entity(id, pvp::ENTITY_EXPERIENCE_ORB, pos, [0.; 3], 0, 0, 0),
            pvp::entity_data_int(id, 8, value),
        ];
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, pos, &mut viewers, &spawn, &[]);
        self.sim.orbs.insert(
            id,
            ExperienceOrbSim {
                position: pos,
                velocity: [0.; 3],
                value,
                count,
                age,
                no_gravity,
                uuid,
                tick_count: 0,
                follower: None,
                viewers,
            },
        );
        true
    }

    /// Per-tick pass for every orb: `ExperienceOrb.tick` (age, gravity,
    /// `followNearbyPlayer` attraction, move, drag) then the `Player.aiStep`
    /// collection (`playerTouch` → Mending repair + leftover experience).
    /// LIMIT: `scanForMerges`/`merge` stacking is not modelled (one summon
    /// = one count-1 orb); fluid drag, underwater movement and the lava
    /// kick are not modelled either.
    pub(super) fn sim_tick_experience_orbs(&mut self, ctx: &WorldCtx, now: Instant) {
        let mut ids: Vec<i32> = self.sim.orbs.keys().copied().collect();
        // Entity list order (spawn order): the older orb scans for merges
        // first, so the survivor is always the lower id.
        ids.sort_unstable();
        // EXT-6a F13 — the single fork consult for this pass: after the
        // batch guards (id collection + sort), before the per-orb
        // computation the provider replaces. Empty registry = disabled
        // identity: one len check, zero allocation, no counter movement
        // (the EXT-5 D6 pattern); the snapshot Vec is built ONLY on the
        // non-empty path (P8). The provider callback runs with the
        // registry lock released; Decline / validation failure fall back
        // to the vanilla computation below (P6), and unknown ids in a
        // returned payload are ignored deterministically (P5 boundary).
        let fork_updates: Vec<OrbUpdate> = if self.metrics.forks.is_empty() {
            Vec::new()
        } else {
            let snapshot: Vec<OrbInput> = ids
                .iter()
                .map(|&id| {
                    let orb = &self.sim.orbs[&id];
                    OrbInput {
                        id,
                        position: orb.position,
                        velocity: orb.velocity,
                        lifetime: orb.age,
                    }
                })
                .collect();
            self.metrics
                .forks
                .consult(&ForkContext {
                    fork: ForkId::F13,
                    orbs: &snapshot,
                    // EXT-6b: mechanical context growth only — the F13
                    // pilot's inputs and computation are untouched (the
                    // new per-fork snapshots are empty here; the ext6a
                    // witnesses pin the orb behaviour).
                    thorns: &[],
                    air: &EMPTY_AIR,
                    // EXT-6c: mechanical context growth only — the F13
                    // inputs and computation are untouched (the ext6a
                    // witnesses pin the orb behaviour).
                    fall: &EMPTY_FALL,
                    // EXT-6d: mechanical context growth only — the F13
                    // inputs and computation are untouched (the ext6a
                    // witnesses pin the orb behaviour).
                    fire: &EMPTY_FIRE,
                    // EXT-6e: mechanical context growth only — the F13
                    // inputs and computation are untouched (the ext6a
                    // witnesses pin the orb behaviour).
                    damage: &EMPTY_DAMAGE,
                    // EXT-6f: mechanical context growth only — the F13
                    // inputs and computation are untouched (the ext6a
                    // witnesses pin the orb behaviour).
                    durability: &EMPTY_DURABILITY,
                    mining: &EMPTY_MINING,
                    // EXT-6g: mechanical context growth only — the F13 site's inputs and
                    // computation are untouched (the ext6g/ext6 witnesses pin them).
                    hunger: &EMPTY_HUNGER,
                    catalog: &EMPTY_CATALOG,
                    // EXT-6g2: mechanical context growth only — the
                    // untouched sites' inputs and computation stay pinned by
                    // their own witnesses (the ext6a..ext6g evidence).
                    hazard: &EMPTY_HAZARD,
                })
                .map(|payload| match payload {
                    ForkPayload::OrbUpdates { updates } => updates,
                    // EXT-6b: the payload enum grew additively; a non-orb
                    // payload on an F13 consult deterministically runs the
                    // vanilla computation (no orb replacement).
                    ForkPayload::ThornsProcs { .. } | ForkPayload::Drowning(_) => Vec::new(),
                    // EXT-6c: the payload enum grew additively; a non-orb
                    // payload on an F13 consult deterministically runs the
                    // vanilla computation (no orb replacement).
                    ForkPayload::FallDamage(_) => Vec::new(),
                    // EXT-6d: the payload enum grew additively; a non-orb
                    // payload on an F13 consult deterministically runs the
                    // vanilla computation (no orb replacement).
                    ForkPayload::FireDamage(_) => Vec::new(),
                    // EXT-6e: the payload enum grew additively; a non-orb
                    // payload on an F13 consult deterministically runs the
                    // vanilla computation (no orb replacement).
                    ForkPayload::MeleeDamage(_)
                    | ForkPayload::ArmorAbsorb(_)
                    | ForkPayload::ProtectionAbsorb(_)
                    | ForkPayload::Resistance(_)
                    | ForkPayload::Absorption(_)
                    | ForkPayload::DamageEvent(_)
                    // EXT-6f: the payload enum grew additively; a non-orb
                    // payload on an F13 consult deterministically runs the
                    // vanilla computation (no orb replacement).
                    | ForkPayload::Knockback(_)
                    | ForkPayload::Durability(_)
                    | ForkPayload::MiningSpeed(_)
                    | ForkPayload::Hunger(_)
                    | ForkPayload::DamageType(_) => Vec::new(),
                    | ForkPayload::HazardFireDamage(_) => Vec::new(),
                })
                .unwrap_or_default()
        };
        for id in ids {
            let Some(mut orb) = self.sim.orbs.get(&id).cloned() else {
                continue;
            };
            // `Entity.commonTick` increments `tickCount` before `tick`.
            orb.tick_count += 1;
            // `ExperienceOrb.tick` (lines 153-156): `age` increments once
            // per tick; `age >= 6000` (LIFETIME) discards the orb. The
            // guard runs BEFORE the fork replacement: a consulted payload
            // cannot resurrect an orb that expired this tick.
            orb.age += 1;
            if orb.age >= 6000 {
                self.sim.orbs.remove(&id);
                self.sim_despawn(id, orb.viewers);
                continue;
            }
            // EXT-6a F13: a validated replacement owns this orb's
            // computation for the tick — the vanilla attraction/gravity/
            // move/drag block below is SKIPPED for it. `lifetime`
            // replaces `age` (the vanilla LIFETIME threshold still applies
            // to the stored value on the next tick); `collected` discards
            // the orb through the same despawn path as the lifetime
            // discard (pilot semantics: XP granting stays engine-owned).
            let update = fork_updates.iter().find(|u| u.id == id);
            let mut moved = false;
            let replaced = if let Some(u) = update {
                orb.position = u.position;
                orb.velocity = u.velocity;
                orb.age = u.lifetime;
                if u.collected {
                    self.sim.orbs.remove(&id);
                    self.sim_despawn(id, orb.viewers);
                    continue;
                }
                true
            } else {
                false
            };
            if !replaced {
                // `followNearbyPlayer` (lines 166-185): keep the cached
                // follower while it stays a tracked, non-spectator, alive
                // player within 8 blocks (`distanceToSqr > 64` rescans via
                // `getNearestPlayer(this, 8.0)`); steer toward the player's
                // eye line with `normalize(delta) * power² * 0.1`,
                // `power = 1 - distance / 8`.
                orb.follower = orb
                    .follower
                    .filter(|&f| self.orb_follower_ok(f, orb.position));
                if orb.follower.is_none() {
                    orb.follower = self.orb_nearest_player(orb.position);
                }
                if let Some(f) = orb.follower {
                    let p = self.members[&f]
                        .pending
                        .lock()
                        .unwrap()
                        .latest
                        .state
                        .position;
                    let delta = [
                        p[0] - orb.position[0],
                        p[1] + 0.81 - orb.position[1],
                        p[2] - orb.position[2],
                    ];
                    let len = delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2];
                    if len > 0.0 {
                        let dist = len.sqrt();
                        let power = 1.0 - dist / 8.0;
                        let k = power * power * 0.1 / dist;
                        for (velocity, delta) in orb.velocity.iter_mut().zip(delta) {
                            *velocity += delta * k;
                        }
                    }
                }
                // `tick` (lines 112-148): gravity 0.03 while not colliding
                // (`Entity.applyGravity` + `getDefaultGravity` 0.03, skipped
                // with `NoGravity`), move with ground resolution, then the
                // 0.98 air drag. LIMIT: the ground-friction multiplier and
                // the fall-speed bounce are not modelled.
                if !orb.no_gravity {
                    orb.velocity[1] -= 0.03;
                }
                let b = Aabb {
                    min: [
                        orb.position[0] - 0.25,
                        orb.position[1],
                        orb.position[2] - 0.25,
                    ],
                    max: [
                        orb.position[0] + 0.25,
                        orb.position[1] + 0.5,
                        orb.position[2] + 0.25,
                    ],
                };
                moved = match smolmc_world::collision::resolve_box(b, orb.velocity, false, |p| {
                    ctx.terrain.block(p)
                }) {
                    Some(r) => {
                        let mut moved = false;
                        for axis in 0..3 {
                            orb.position[axis] += r.delta[axis];
                            moved |= r.delta[axis] != 0.0;
                            if (r.delta[axis] - orb.velocity[axis]).abs() > 1e-7 {
                                orb.velocity[axis] = 0.;
                            }
                        }
                        moved
                    }
                    None => false,
                };
                for v in &mut orb.velocity {
                    *v *= 0.98;
                }
            }
            // Persist the tick's state BEFORE the merge scan (the scan
            // mutates the survivor's count/age in place: vanilla
            // increments `age` in `tick`, then `scanForMerges` takes the
            // minimum with the merged orb's age).
            if let Some(stored) = self.sim.orbs.get_mut(&id) {
                stored.position = orb.position;
                stored.velocity = orb.velocity;
                stored.follower = orb.follower;
                stored.tick_count = orb.tick_count;
                stored.age = orb.age;
            }
            // `scanForMerges` (192-204) on `tickCount % 20 == 1`. Engine
            // lifecycle (commonTick/merge scheduling), not part of the
            // replaced computation: a replaced orb's position still
            // participates in the merge scan.
            if orb.tick_count % 20 == 1 {
                self.orb_scan_merges(id);
            }
            // A replaced orb always changed state by fiat: emit the
            // position + velocity packets unconditionally (the vanilla
            // path emits only when the move changed the position).
            if moved || replaced {
                let snapshot = EntitySnapshot {
                    position: orb.position,
                    rotation: [0.; 2],
                    on_ground: orb.velocity == [0.; 3],
                    crouching: false,
                    sprinting: false,
                };
                let pkts = vec![
                    presence::position(id, snapshot),
                    pvp::velocity(id, orb.velocity),
                ];
                self.sim_sync_viewers(id, orb.position, &mut orb.viewers, &[], &pkts);
            }
        }
        // `Player.tick` (229-231) decrements `takeXpDelay` before `aiStep`;
        // the per-player collection pass runs after the orb ticks.
        self.orb_collect(now);
    }

    /// `followNearbyPlayer`'s rescan gate: the cached follower must stay a
    /// tracked, non-spectator, alive player within 8 blocks.
    fn orb_follower_ok(&self, f: i32, pos: [f64; 3]) -> bool {
        let Some(member) = self.members.get(&f) else {
            return false;
        };
        let pose = member.pending.lock().unwrap().latest;
        if !pose.ready {
            return false;
        }
        let Some(shared) = member.game.as_ref() else {
            return false;
        };
        if !shared
            .try_lock()
            .ok()
            .is_some_and(|g| !g.dead && g.mode != 3 && g.health > 0.0)
        {
            return false;
        }
        let p = pose.state.position;
        let d2 = (pos[0] - p[0]) * (pos[0] - p[0])
            + (pos[1] - p[1]) * (pos[1] - p[1])
            + (pos[2] - p[2]) * (pos[2] - p[2]);
        d2 <= 64.0
    }

    /// `Level.getNearestPlayer(this, 8.0)`: the nearest tracked,
    /// non-spectator, alive player within 8 blocks; `None` when nobody is.
    fn orb_nearest_player(&self, pos: [f64; 3]) -> Option<i32> {
        let mut best: Option<(f64, i32)> = None;
        for (&pid, member) in &self.members {
            let pose = member.pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let Some(shared) = member.game.as_ref() else {
                continue;
            };
            if !shared
                .try_lock()
                .ok()
                .is_some_and(|g| !g.dead && g.mode != 3 && g.health > 0.0)
            {
                continue;
            }
            let p = pose.state.position;
            let d2 = (pos[0] - p[0]) * (pos[0] - p[0])
                + (pos[1] - p[1]) * (pos[1] - p[1])
                + (pos[2] - p[2]) * (pos[2] - p[2]);
            if d2 > 64.0 {
                continue;
            }
            if best.is_none_or(|(bd, _)| d2 < bd) {
                best = Some((d2, pid));
            }
        }
        best.map(|(_, pid)| pid)
    }

    /// `scanForMerges` (192-204) + `merge` (248-252): on `tickCount % 20
    /// == 1` every orb whose box meets `inflate(0.5)` with another orb of
    /// the same value and `(other.id - id) % 40 == 0` (Java remainder —
    /// negative differences qualify) merges into the scanner: `count +=
    /// other.count`, `age = min(age)`, the other is discarded. LIMIT: the
    /// box test uses the sim's 0.5-wide orb AABB inflated by 0.5 (strict
    /// intersects: |d| < 1.0 per axis).
    fn orb_scan_merges(&mut self, id: i32) {
        let mut others: Vec<i32> = self.sim.orbs.keys().copied().filter(|&o| o != id).collect();
        others.sort_unstable();
        for other in others {
            let Some(a) = self.sim.orbs.get(&id) else {
                return;
            };
            let Some(b) = self.sim.orbs.get(&other) else {
                continue;
            };
            if (other - id).rem_euclid(40) != 0 || a.value != b.value {
                continue;
            }
            if (a.position[0] - b.position[0]).abs() >= 1.0
                || (a.position[1] - b.position[1]).abs() >= 1.0
                || (a.position[2] - b.position[2]).abs() >= 1.0
            {
                continue;
            }
            let (b_count, b_age, b_viewers) = (b.count, b.age, b.viewers.clone());
            let a = self.sim.orbs.get_mut(&id).unwrap();
            a.count += b_count;
            a.age = a.age.min(b_age);
            self.sim.orbs.remove(&other);
            self.sim_despawn(other, b_viewers);
        }
    }

    /// `Player.aiStep` (458-484) + `ExperienceOrb.playerTouch` (300-318):
    /// every tracked player with `takeXpDelay == 0` touches ONE orb — the
    /// first eligible in id order (vanilla draws one at random per aiStep;
    /// the parity rows pin the count, not the draw) whose box the player's
    /// box inflated by (1.0, 0.5, 1.0) intersects: `take` (TakeItemEntity
    /// amount 1 to the orb's viewers), Mending repair, `giveExperiencePoints`
    /// for the leftover, `--count` (discard at 0), `takeXpDelay = 2`.
    /// `Player.tick` (229-231) decrements the delay BEFORE `aiStep`, so a
    /// collection at tick k lands again at k+2. LIMIT: standing player box
    /// only (the crouching 1.5 height is not modelled).
    fn orb_collect(&mut self, now: Instant) {
        let mut pids: Vec<i32> = self.members.keys().copied().collect();
        pids.sort_unstable();
        for pid in pids {
            let Some(shared) = self.members.get(&pid).and_then(|m| m.game.clone()) else {
                continue;
            };
            let pose = self.members[&pid].pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            {
                let mut g = shared.lock().unwrap();
                if g.dead || g.mode == 3 || g.health <= 0.0 {
                    continue;
                }
                // `Player.tick`: decrement before `aiStep` (fall through —
                // a delay that reaches 0 collects on THIS tick).
                if g.xp_take_delay > 0 {
                    g.xp_take_delay -= 1;
                }
                if g.xp_take_delay != 0 {
                    continue;
                }
            }
            let p = pose.state.position;
            let target = self
                .sim
                .orbs
                .iter()
                .find(|(_, o)| {
                    let pos = o.position;
                    (pos[0] - p[0]).abs() <= 1.55
                        && (pos[2] - p[2]).abs() <= 1.55
                        && !(pos[1] > p[1] + 2.3 || pos[1] + 0.5 < p[1] - 0.5)
                })
                .map(|(oid, _)| *oid);
            let Some(oid) = target else {
                continue;
            };
            let (value, viewers) = {
                let Some(o) = self.sim.orbs.get(&oid) else {
                    continue;
                };
                (o.value, o.viewers.clone())
            };
            // `LivingEntity.take` → `ClientboundTakeItemEntityPacket` to the
            // tracking players (the harness does not decode 0x7f; it is sent
            // like the item-pickup path does).
            for v in viewers {
                self.critical(
                    v,
                    gameplay::Delivery::packets(None, vec![wire::take(oid, pid, 1)]),
                );
            }
            // `playerTouch` (lines 305-309): repair first, then grant the
            // leftover points.
            let remaining = self.orb_repair_items(pid, value);
            let mut xp_pkt = None;
            {
                let mut g = shared.lock().unwrap();
                g.xp_take_delay = 2;
                if remaining > 0 {
                    let tick = g.player.tick(now);
                    // LIMIT: the `giveExperienceLevels` level-up sound is
                    // not played from the orb path (the /xp command path
                    // owns it).
                    let _sound = g.player.xp.give_points(remaining, tick);
                    xp_pkt = g.player.xp.take_packet();
                }
            }
            if let Some(p) = xp_pkt {
                self.critical(pid, gameplay::Delivery::packets(None, vec![p]));
            }
            // The repaired stack must reach the client (the repair changed
            // the slot; `ServerPlayer` resends the inventory on the change).
            self.inventory_sync(pid);
            // `playerTouch` (line 313): `--count`, discard at 0.
            if let Some(o) = self.sim.orbs.get_mut(&oid) {
                o.count -= 1;
                if o.count <= 0 {
                    let viewers = o.viewers.clone();
                    self.sim.orbs.remove(&oid);
                    self.sim_despawn(oid, viewers);
                }
            }
        }
    }

    /// `ExperienceOrb.repairPlayerItems` (lines 320-341): pick a random
    /// damaged item with a `repair_with_xp` enchantment
    /// (`EnchantmentHelper.getRandomItemWith` over `EquipmentSlot.VALUES`
    /// — main hand, off hand, feet, legs, chest, head), repair
    /// `min(value * 2, damage)` durability, return the leftover
    /// `value - repair * value / (value * 2)` (Java integer arithmetic)
    /// and recurse over the remaining amount. `None` candidates return
    /// the full amount. LIMIT: `BODY`/`SADDLE` slots have no player
    /// inventory counterpart; the uniform candidate draw uses
    /// `rand_unit` (no per-orb RNG stream).
    fn orb_repair_items(&mut self, player: i32, amount: i32) -> i32 {
        if amount <= 0 {
            return 0;
        }
        let Some(shared) = self.members.get(&player).and_then(|m| m.game.clone()) else {
            return amount;
        };
        let mut g = shared.lock().unwrap();
        // `EquipmentSlot.VALUES` order: main hand, off hand, feet, legs,
        // chest, head (`EquipmentSlot.java:13`).
        let slots = [36 + usize::from(g.inventory.selected), 45, 8, 7, 6, 5];
        let mut amount = amount;
        // The vanilla recursion re-runs `getRandomItemWith` per leftover;
        // the loop re-scans the same way under one lock (std Mutex is not
        // reentrant).
        loop {
            let mut candidates: Vec<usize> = Vec::new();
            for &slot in &slots {
                let item = g.inventory.slots[slot];
                // `ItemStack.isDamaged` + `matchingSlot` (mending `slots:
                // any`) + the `repair_with_xp` effect component.
                if item.damage() > 0 && item.enchantment_level(crate::enchant::MENDING) > 0 {
                    candidates.push(slot);
                }
            }
            if candidates.is_empty() {
                return amount;
            }
            // `Util.getRandomSafe(items, random)` — uniform over candidates.
            let idx = (crate::enchant::rand_unit() * candidates.len() as f32)
                .floor()
                .clamp(0.0, candidates.len() as f32 - 1.0) as usize;
            let slot = candidates[idx];
            let item = g.inventory.slots[slot];
            // `modifyDurabilityToRepairFromXp` (mending multiply 2.0) then
            // `repair = min(toRepair, damage)`.
            let to_repair = crate::enchant::mending_repair_capacity(item, amount);
            let damage = i32::from(item.damage());
            let repair = to_repair.min(damage);
            if repair > 0 {
                let new_damage = (damage - repair).max(0) as u16;
                g.inventory.slots[slot] =
                    Item::with_components(item.id(), item.count(), new_damage, item.patch_handle())
                        .unwrap_or(item);
                g.inventory.changed();
            }
            if repair > 0 {
                // `remaining = amount - repair * amount / toRepair` (Java
                // integer arithmetic: multiply, then truncate-divide).
                let remaining = amount - repair * amount / to_repair;
                if remaining > 0 {
                    amount = remaining;
                    continue;
                }
            }
            return 0;
        }
    }

    /// `LivingEntity.tick` (`LivingEntity.java:2917-2928`): while the synced
    /// arrow count is positive, `removeArrowTime` is set once to
    /// `20 * (30 - arrowCount)` and decremented every player tick; at zero
    /// the count drops by one. The count-1 metadata of a fresh hit was sent
    /// by the arrow's own tick phase, so the decrement syncs with the same
    /// delivery pattern (`ServerEntity.sendDirtyEntityData`).
    pub(super) fn sim_tick_arrow_decay(&mut self) {
        let targets: Vec<i32> = self
            .arrow_counts
            .iter()
            .filter(|(_, count)| **count > 0)
            .map(|(target, _)| *target)
            .collect();
        for target in targets {
            let count = self.arrow_counts[&target];
            let time = self.sim.arrow_decay.entry(target).or_insert(0);
            if *time <= 0 {
                *time = 20 * (30 - count);
            }
            *time -= 1;
            if *time <= 0 {
                let next = count - 1;
                self.arrow_counts.insert(target, next);
                let pkt = pvp::entity_data_int(target, 12, next);
                self.critical(target, gameplay::Delivery::packets(None, vec![pkt.clone()]));
                let observers: Vec<i32> = self
                    .members
                    .iter()
                    .filter(|(mid, m)| **mid != target && m.visible.contains(&target))
                    .map(|(mid, _)| *mid)
                    .collect();
                for mid in observers {
                    self.critical(mid, gameplay::Delivery::packets(None, vec![pkt.clone()]));
                }
            }
        }
        self.sim
            .arrow_decay
            .retain(|target, _| self.arrow_counts.get(target).copied().unwrap_or(0) > 0);
    }

    /// `/summon lightning_bolt`.
    pub(super) fn sim_summon_lightning(&mut self, position: [f64; 3]) -> bool {
        if self.sim.lightning.len() >= MAX_LIGHTNING {
            return false;
        }
        let Some(id) = self.sim.alloc_sim_id() else {
            return false;
        };
        let spawn = vec![pvp::spawn_entity(
            id,
            ENTITY_LIGHTNING_BOLT,
            position,
            [0.; 3],
            0,
            0,
            0,
        )];
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        self.sim.lightning.insert(
            id,
            Lightning {
                position,
                life: 2,
                flashes: random_below(3) as i32 + 1,
                viewers,
            },
        );
        true
    }

    /// `channeling.json` post_attack (a Channeling trident's successful
    /// hit): thundering weather and a sky-visible victim summon one
    /// `lightning_bolt` at the victim's feet (`SummonEntityEffect.apply`
    /// snaps to the victim) plus `item.trident.thunder` (PLAYERS, 5, 1)
    /// at the victim position (`PlaySoundEffect`). The bolt's `thunderHit`
    /// then runs through the normal hurt path — inside the trident's
    /// 10-tick window the 5 lightning damage is rejected.
    fn channeling_strike(
        &mut self,
        target: i32,
        terrain: &smolmc_world::collision::TerrainSnapshot,
    ) {
        let thundering = self.env.as_ref().is_some_and(|e| e.is_thundering());
        if !thundering {
            return;
        }
        let Some(member) = self.members.get(&target) else {
            return;
        };
        let p = member.pending.lock().unwrap().latest.state.position;
        if !super::mobs::exposed_to_sky(terrain, p) {
            return;
        }
        self.sim_summon_lightning(p);
        let mut seed = [0u8; 8];
        let _ = openssl::rand::rand_bytes(&mut seed);
        self.sim_send_sound(
            p,
            pvp::player_sound(
                "minecraft:item.trident.thunder",
                p,
                i64::from_be_bytes(seed),
                5.0,
                1.0,
            ),
        );
    }

    /// `LightningBolt.tick`: on the first tick (`life == 2`) a NORMAL or
    /// HARD world sets the strike block on fire (`spawnFire(4)`); while
    /// `life >= 0` every player whose box meets
    /// `AABB(x-3, y-3, z-3, x+3, y+9, z+3)` takes `thunderHit` (5
    /// `lightning_bolt` damage); a re-flash sets the strike block on fire
    /// (`spawnFire(0)`). LIMITS: no lightning rods, copper or mob
    /// conversions; `thunderHit`'s fire ticks are not modelled.
    fn sim_tick_lightning(&mut self, now: Instant) {
        if self.sim.lightning.is_empty() {
            return;
        }
        let ids: Vec<i32> = self.sim.lightning.keys().copied().collect();
        let Some(kind) = crate::damage::id("lightning_bolt") else {
            return;
        };
        for id in ids {
            let Some(mut bolt) = self.sim.lightning.remove(&id) else {
                continue;
            };
            if bolt.life == 2 && matches!(self.rules.difficulty(), 2 | 3) {
                self.bolt_spawn_fire(bolt.position, 4);
            }
            bolt.life -= 1;
            if bolt.life < 0 {
                if bolt.flashes == 0 {
                    self.sim_despawn(id, bolt.viewers);
                    continue;
                } else if bolt.life < -(random_below(10) as i32) {
                    bolt.flashes -= 1;
                    bolt.life = 1;
                    self.bolt_spawn_fire(bolt.position, 0);
                }
            }
            if bolt.life >= 0 {
                let p = bolt.position;
                let struck: Vec<i32> = self
                    .members
                    .iter()
                    .filter(|(_, m)| {
                        let s = m.pending.lock().unwrap().latest.state;
                        let height = if s.crouching { 1.5 } else { 1.8 };
                        let q = s.position;
                        q[0] - 0.3 < p[0] + 3.
                            && q[0] + 0.3 > p[0] - 3.
                            && q[1] < p[1] + 9.
                            && q[1] + height > p[1] - 3.
                            && q[2] - 0.3 < p[2] + 3.
                            && q[2] + 0.3 > p[2] - 3.
                    })
                    .map(|(&id, _)| id)
                    .collect();
                for target in struck {
                    let cause = crate::damage::Cause {
                        type_id: kind,
                        causing: None,
                        direct: None,
                    };
                    self.apply_command_damage(target, 5.0, cause, None, false, now);
                }
            }
            self.sim.lightning.insert(id, bolt);
        }
    }

    /// `LightningBolt.spawnFire`: the strike block and up to `additional`
    /// random neighbours (±1 on each axis) catch fire when the cell is air
    /// and a fire state placed there survives (`FireBlock.
    /// getStateForPlacement` support, ported as the flint-and-steel
    /// approximation); `canSpreadFireAround` gates the whole call
    /// (`fire_spread_radius_around_player`, the -1 default: no gate).
    fn bolt_spawn_fire(&mut self, position: [f64; 3], additional: i32) {
        let radius = self
            .rules
            .get(crate::gamerules::Rule::FireSpreadRadiusAroundPlayer);
        if radius != -1 {
            let target = position.map(|v| v.floor());
            let close = self.members.iter().any(|(_, m)| {
                let q = m.pending.lock().unwrap().latest.state.position;
                let d2: f64 = (0..3).map(|i| (q[i] - target[i]).powi(2)).sum();
                d2 <= f64::from(radius) * f64::from(radius)
            });
            if !close {
                return;
            }
        }
        let Some(ctx) = self.world_ctx() else {
            return;
        };
        let strike: [i32; 3] = position.map(|v| v.floor() as i32);
        let mut edits: Vec<([i32; 3], Material)> = Vec::new();
        if lightning_fire_supported(&ctx.terrain, strike) {
            edits.push((strike, Material::Fire));
        }
        for _ in 0..additional.max(0) {
            let near = [
                strike[0] + random_below(3) as i32 - 1,
                strike[1] + random_below(3) as i32 - 1,
                strike[2] + random_below(3) as i32 - 1,
            ];
            if !edits.iter().any(|&(p, _)| p == near)
                && lightning_fire_supported(&ctx.terrain, near)
            {
                edits.push((near, Material::Fire));
            }
        }
        if edits.is_empty() {
            return;
        }
        let (tx, _rx) = oneshot::channel();
        let _ = ctx.blocks.worlds.submit_terrain(
            ctx.blocks.handle,
            edits,
            false,
            None,
            crate::worlds::lighting::Reply::Control(tx),
        );
    }

    pub(super) fn sim_spawn_throwable(
        &mut self,
        owner: i32,
        kind: ThrowableKind,
        position: [f64; 3],
        velocity: [f64; 3],
        now: Instant,
    ) -> bool {
        if self.sim.throwables.len() >= MAX_THROWABLES {
            return false;
        }
        let Some(id) = self.sim.alloc_sim_id() else {
            return false;
        };
        let (pitch, yaw) = dir_angles(velocity);
        let mut spawn = vec![pvp::spawn_entity(
            id,
            kind.entity_type(),
            position,
            velocity,
            pitch,
            yaw,
            owner,
        )];
        if let Some(item) = kind.item() {
            spawn.push(pvp::throwable_item_meta(id, item));
        }
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        self.sim.throwables.insert(
            id,
            Throwable {
                owner,
                kind,
                position,
                velocity,
                age: 0,
                despawn_at: now + Duration::from_secs(30),
                viewers,
            },
        );
        true
    }

    /// `ThrownLingeringPotion.onHitAsPotion`: an `AreaEffectCloud` at the
    /// hit position, owned by the thrower.
    pub(super) fn sim_spawn_cloud(&mut self, owner: i32, kind: u8, position: [f64; 3]) -> bool {
        if self.sim.clouds.len() >= MAX_CLOUDS {
            return false;
        }
        let Some(id) = self.sim.alloc_sim_id() else {
            return false;
        };
        let mut viewers = HashSet::new();
        let initial = vec![pvp::spawn_entity(
            id,
            pvp::ENTITY_AREA_EFFECT_CLOUD,
            position,
            [0., 0., 0.],
            0u8,
            0u8,
            owner,
        )];
        self.sim_sync_viewers(id, position, &mut viewers, &initial, &[]);
        self.sim.clouds.insert(
            id,
            Cloud {
                owner,
                kind,
                position,
                radius: 3.0,
                age: 0,
                until: HashMap::new(),
                dirty: false,
                viewers,
            },
        );
        true
    }

    /// `/summon` of a non-living, non-projectile sim entity
    /// (`edge_targets_special`): end crystal, wind charge, shulker bullet,
    /// displays, marker, interaction. A `marker` is never sent to clients
    /// (`Marker.getAddEntityPacket` throws) but still gets an id and is
    /// attackable.
    pub(super) fn sim_spawn_special(
        &mut self,
        kind: SpecialKind,
        position: [f64; 3],
        velocity: [f64; 3],
        response: bool,
        name: Option<String>,
    ) -> bool {
        if self.sim.specials.len() >= MAX_SPECIALS {
            return false;
        }
        let Some(id) = self.sim.alloc_sim_id() else {
            return false;
        };
        let mut viewers = HashSet::new();
        if kind != SpecialKind::Marker {
            let initial = vec![pvp::spawn_entity(
                id,
                kind.entity_type(),
                position,
                velocity,
                0u8,
                0u8,
                0,
            )];
            self.sim_sync_viewers(id, position, &mut viewers, &initial, &[]);
        }
        self.sim.specials.insert(
            id,
            Special {
                kind,
                position,
                velocity,
                name,
                no_deflect_ticks: if kind == SpecialKind::WindCharge {
                    5
                } else {
                    0
                },
                response,
                attack: None,
                synced: velocity,
                viewers,
                bullet: None,
            },
        );
        true
    }

    /// `/summon shulker_bullet`: resolve the `Target`/`Owner` UUIDs and store
    /// the homing state. A bullet without a resolvable `Target` stays
    /// stationary (the fixtures punch it); one with a living `Target` homes.
    pub(super) fn sim_spawn_shulker_bullet(
        &mut self,
        position: [f64; 3],
        target_delta: [f64; 3],
        target_uuid: Option<[u8; 16]>,
        owner_uuid: Option<[u8; 16]>,
    ) -> bool {
        if self.sim.specials.len() >= MAX_SPECIALS {
            return false;
        }
        let Some(id) = self.sim.alloc_sim_id() else {
            return false;
        };
        let target = target_uuid.and_then(|u| {
            self.members
                .iter()
                .find(|(_, m)| m.profile.uuid == u)
                .map(|(pid, _)| *pid)
        });
        let owner = owner_uuid.and_then(|u| {
            self.mobs
                .entities
                .iter()
                .find(|(_, m)| m.uuid == Some(u))
                .map(|(mid, _)| *mid)
        });
        let mut viewers = HashSet::new();
        let initial = vec![pvp::spawn_entity(
            id,
            SpecialKind::ShulkerBullet.entity_type(),
            position,
            [0.; 3],
            0u8,
            0u8,
            0,
        )];
        self.sim_sync_viewers(id, position, &mut viewers, &initial, &[]);
        self.sim.specials.insert(
            id,
            Special {
                kind: SpecialKind::ShulkerBullet,
                position,
                velocity: [0.; 3],
                // `Summoned::ShulkerBullet` carries no `CustomName`.
                name: None,
                no_deflect_ticks: 0,
                response: true,
                attack: None,
                synced: [0.; 3],
                viewers,
                bullet: Some(BulletState {
                    target,
                    delta: target_delta,
                    owner,
                }),
            },
        );
        true
    }

    /// `WindCharge.tick`: `--noDeflectTicks` once per own tick (the grace
    /// only exists on `wind_charge`; `breeze_wind_charge` never has it).
    /// A deflected wind charge publishes its new motion on the next tick
    /// (`ServerEntity.sendChanges` / `needsSync`).
    fn sim_tick_specials(&mut self, now: Instant) {
        let ids: Vec<i32> = self.sim.specials.keys().copied().collect();
        for id in ids {
            let Some(mut special) = self.sim.specials.remove(&id) else {
                continue;
            };
            if special.kind == SpecialKind::WindCharge && special.no_deflect_ticks > 0 {
                special.no_deflect_ticks -= 1;
            }
            // `ShulkerBullet.tick`: a bullet whose `Target` resolves to a
            // living non-spectator player homes — `targetDelta` accelerates
            // ×1.025 (clamped ±1) and the motion steers 20 % toward it each
            // tick; a dead target drops it into gravity (0.04). An entity
            // hit deals `mob_projectile` 4.0 + levitation 200 and destroys
            // the bullet (`onHit` → `destroy`). A bullet summoned without a
            // resolvable `Target` stays stationary (the punch fixtures).
            // LIMIT: no block collision, no `Dir` path re-selection.
            if let Some(mut bullet) = special.bullet.take() {
                let alive = bullet
                    .target
                    .is_some_and(|pid| self.projectile_target_alive(pid));
                if alive {
                    for i in 0..3 {
                        bullet.delta[i] = (bullet.delta[i] * 1.025).clamp(-1.0, 1.0);
                        special.velocity[i] += (bullet.delta[i] - special.velocity[i]) * 0.2;
                    }
                } else if bullet.target.is_some() {
                    special.velocity[1] -= 0.04;
                }
                if bullet.target.is_some() {
                    // Substep entity collision (mirrors the hurtable path).
                    let shooter = bullet.owner.unwrap_or(0);
                    let mut hit = None;
                    for step in 1..=4 {
                        let frac = f64::from(step) / 4.0;
                        let probe = [
                            special.position[0] + special.velocity[0] * frac,
                            special.position[1] + special.velocity[1] * frac,
                            special.position[2] + special.velocity[2] * frac,
                        ];
                        if let Some(t) = self
                            .sim_find_arrow_target(shooter, probe)
                            .or_else(|| self.sim_find_mob_target(shooter, probe))
                            .filter(|&t| self.player_hit_by_projectile(t))
                        {
                            hit = Some(t);
                            break;
                        }
                    }
                    if let Some(target) = hit {
                        self.apply_shulker_bullet_hit(bullet.owner, id, target, now);
                        self.sim_despawn(id, special.viewers.clone());
                        continue;
                    }
                    for i in 0..3 {
                        special.position[i] += special.velocity[i];
                    }
                }
                special.bullet = Some(bullet);
            }
            if special.velocity != special.synced {
                special.synced = special.velocity;
                let viewers = special.viewers.clone();
                let pkt = pvp::velocity(id, special.velocity);
                for v in viewers {
                    self.critical(v, gameplay::Delivery::packets(None, vec![pkt.clone()]));
                }
            }
            self.sim.specials.insert(id, special);
        }
    }

    /// Casts a bobber if none active for `caster`, otherwise reels it in (returns `true` if hooked entity pulled).
    pub(super) fn sim_toggle_bobber(
        &mut self,
        caster: i32,
        position: [f64; 3],
        velocity: [f64; 3],
        now: Instant,
    ) -> bool {
        let existing_id = self
            .sim
            .bobbers
            .iter()
            .find_map(|(&id, b)| (b.caster == caster).then_some(id));
        if let Some(bid) = existing_id
            && let Some(b) = self.sim.bobbers.remove(&bid)
        {
            // `FishingHook.retrieve`: a hooked entity broadcasts entity
            // event 31 before the discard; `FishingRodItem.use` then wears
            // the rod by the returned damage (5 for a non-item hook — the
            // caller applies it).
            if b.hooked.is_some() {
                let pkt = pvp::entity_event(bid, 31);
                for viewer in &b.viewers {
                    self.critical(
                        *viewer,
                        gameplay::Delivery::packets(None, vec![pkt.clone()]),
                    );
                }
            }
            self.sim_despawn(bid, b.viewers);
            self.sim_sound_near(position, "minecraft:entity.fishing_bobber.retrieve", 1.0);
            if let Some(target) = b.hooked
                && let Some(member) = self.members.get(&target)
            {
                let tpose = member.pending.lock().unwrap().latest;
                if tpose.ready {
                    let tp = tpose.state.position;
                    let dx = position[0] - tp[0];
                    let dy = position[1] - tp[1];
                    let dz = position[2] - tp[2];
                    let dist = (dx * dx + dy * dy + dz * dz).sqrt().max(0.01);
                    let kb = [
                        dx / dist * 1.1,
                        (dy / dist * 0.5 + 0.35).min(1.0),
                        dz / dist * 1.1,
                    ];
                    self.critical(
                        target,
                        gameplay::Delivery::packets(
                            None,
                            vec![pvp::velocity(target, gameplay::classic_velocity(kb))],
                        ),
                    );
                }
                return true;
            }
            return false;
        }
        if self.sim.bobbers.len() >= MAX_BOBBERS {
            return false;
        }
        let Some(id) = self.sim.alloc_sim_id() else {
            return false;
        };
        let (pitch, yaw) = dir_angles(velocity);
        let spawn = vec![pvp::spawn_entity(
            id,
            pvp::ENTITY_FISHING_BOBBER,
            position,
            velocity,
            pitch,
            yaw,
            caster,
        )];
        let mut viewers = HashSet::new();
        self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
        self.sim.bobbers.insert(
            id,
            FishingBobber {
                caster,
                hooked: None,
                position,
                velocity,
                expires_at: now + Duration::from_secs(60),
                viewers,
            },
        );
        self.sim_sound_near(position, "minecraft:entity.fishing_bobber.throw", 1.0);
        false
    }

    fn sim_tick_throwables(&mut self, ctx: &WorldCtx, now: Instant) {
        let ids: Vec<i32> = self.sim.throwables.keys().copied().collect();
        for id in ids {
            let Some(mut t) = self.sim.throwables.remove(&id) else {
                continue;
            };
            if now >= t.despawn_at || t.position[1] < -128.0 {
                self.sim_despawn(id, t.viewers);
                continue;
            }
            // `ThrownEnderpearl.tick`: the owner is found even after death
            // (`findOwnerIncludingDeadPlayer`); a dead owner discards the
            // pearl while `ender_pearls_vanish_on_death` is on.
            if matches!(t.kind, ThrowableKind::EnderPearl)
                && self
                    .rules
                    .bool(crate::gamerules::Rule::EnderPearlsVanishOnDeath)
                && self
                    .members
                    .get(&t.owner)
                    .and_then(|m| m.game.as_ref())
                    .is_some_and(|g| g.lock().unwrap().dead)
            {
                self.sim_despawn(id, t.viewers);
                continue;
            }
            // `Entity.tickCount` advances every server tick; the splash
            // margin reads it at impact.
            t.age += 1;
            // `ThrowableProjectile.tick`: `applyGravity` (0.03) then
            // `applyInertia` (drag 0.99) run before the move, and the hit
            // check reads that same delta; FireCharge has neither.
            if !matches!(t.kind, ThrowableKind::FireCharge) {
                t.velocity[1] -= 0.03;
                for v in &mut t.velocity {
                    *v *= 0.99;
                }
            }
            let mut hit: Option<([f64; 3], [i32; 3], Option<i32>)> = None;
            // `CollisionGetter.clipIncludingBorder`: a projectile leaving the
            // border hits its plane.
            let border = self
                .env
                .as_ref()
                .and_then(|e| e.border_box.view())
                .filter(|b| b.contains(t.position[0], t.position[2]));
            let mut prev_pos = t.position;
            let mut prev_air = [
                t.position[0].floor() as i32,
                t.position[1].floor() as i32,
                t.position[2].floor() as i32,
            ];
            for step in 1..=4 {
                let frac = f64::from(step) / 4.0;
                let probe = [
                    t.position[0] + t.velocity[0] * frac,
                    t.position[1] + t.velocity[1] * frac,
                    t.position[2] + t.velocity[2] * frac,
                ];
                if let Some(target) = self
                    .sim_find_projectile_target(t.owner, probe)
                    .or_else(|| self.sim_find_mob_target(t.owner, probe))
                {
                    hit = Some((probe, prev_air, Some(target)));
                    break;
                }
                let bp = [
                    probe[0].floor() as i32,
                    probe[1].floor() as i32,
                    probe[2].floor() as i32,
                ];
                if border.is_some_and(|b| !b.contains(probe[0], probe[2])) {
                    hit = Some((prev_pos, prev_air, None));
                    break;
                }
                let mat = ctx.terrain.block(bp);
                let rel = [
                    probe[0] - bp[0] as f64,
                    probe[1] - bp[1] as f64,
                    probe[2] - bp[2] as f64,
                ];
                let inside = mat.info().boxes.iter().any(|b| {
                    rel[0] >= b[0]
                        && rel[0] <= b[3]
                        && rel[1] >= b[1]
                        && rel[1] <= b[4]
                        && rel[2] >= b[2]
                        && rel[2] <= b[5]
                });
                if inside {
                    hit = Some((prev_pos, prev_air, None));
                    break;
                }
                prev_pos = probe;
                if ctx.terrain.base.bounds.contains(bp) && mat.info().replaceable {
                    prev_air = bp;
                }
            }
            if let Some((impact, air_cell, target_player)) = hit {
                match t.kind {
                    ThrowableKind::EnderPearl => {
                        // `ThrownEnderpearl.onHit`: the owner teleports to the
                        // pearl's `oldPosition()` — the pre-move position of
                        // the hit tick — via `Relative.ROTATION` (relatives
                        // 24, the `CommandTeleport` encoding), then takes 5
                        // `minecraft:ender_pearl` damage with no cause or
                        // direct entity.
                        let land = t.position;
                        if self.members.contains_key(&t.owner) {
                            let dmg_type = crate::damage::id("minecraft:ender_pearl").unwrap_or(0);
                            self.critical(t.owner, gameplay::Delivery::CommandTeleport(land));
                            self.sim_sound_near(land, "minecraft:entity.player.teleport", 1.0);
                            self.apply_survival_damage(t.owner, 5.0, dmg_type, false);
                        }
                    }
                    ThrowableKind::Snowball | ThrowableKind::Egg => {
                        // `Snowball.onHitEntity`/`ThrownEgg.onHitEntity`:
                        // 0 damage (non-Blaze). A player target returns
                        // before `LivingEntity.hurtServer` (`Player.
                        // hurtServer`: `damage == 0.0F ? false`), so no
                        // DamageEvent, hurt animation, knockback or window;
                        // mobs keep the modelled hurt. `onHit`: entity event
                        // 3, then discard.
                        if let Some(target) = target_player
                            && self.mobs.entities.contains_key(&target)
                        {
                            let horiz = (t.velocity[0].powi(2) + t.velocity[2].powi(2))
                                .sqrt()
                                .max(0.01);
                            let kb = [
                                t.velocity[0] / horiz * 0.4,
                                0.32,
                                t.velocity[2] / horiz * 0.4,
                            ];
                            // `Snowball.onHitEntity` (:58-64):
                            // `int damage = entity instanceof Blaze ? 3
                            // : 0` — a blaze takes exact 3.0; every other
                            // mob keeps the modelled 0.01 hurt window.
                            let dmg = if self.mobs.entities[&target].kind
                                == crate::replication::mobs::MobKind::Blaze
                            {
                                3.0
                            } else {
                                0.01
                            };
                            self.mob_hurt(target, dmg, kb, now);
                        }
                        let pkt = pvp::entity_event(id, 3);
                        for viewer in &t.viewers {
                            // `entity: None` — the projectile is already
                            // out of the sim map, and a `Some` entity is
                            // dropped unless the viewer still tracks it.
                            self.critical(
                                *viewer,
                                gameplay::Delivery::packets(None, vec![pkt.clone()]),
                            );
                        }
                    }
                    ThrowableKind::SplashPotion(kind) => {
                        self.sim_sound_near(impact, "minecraft:entity.splash_potion.break", 1.0);
                        let specs = crate::effects::potion_effects(kind);
                        // `ThrownSplashPotion.onHitAsPotion`: the potion's
                        // box sits at the hit point (x/z centred, y up from
                        // it); an entity hit clips the projectile ray
                        // against the margin-inflated target box
                        // (`ProjectileUtil.computeMargin`, age-driven).
                        let margin = (0.0f32.max(0.3f32.min((t.age as f32 - 2.0) / 20.0))) as f64;
                        let hit_pos = target_player
                            .and_then(|target| {
                                let feet = self
                                    .members
                                    .get(&target)
                                    .map(|m| m.pending.lock().unwrap().latest.state.position)?;
                                splash_ray_entry(
                                    t.position,
                                    [
                                        t.position[0] + t.velocity[0],
                                        t.position[1] + t.velocity[1],
                                        t.position[2] + t.velocity[2],
                                    ],
                                    splash_inflate(splash_player_box(feet), margin, margin, margin),
                                )
                            })
                            .unwrap_or(impact);
                        let potion = (
                            [hit_pos[0] - 0.125, hit_pos[1], hit_pos[2] - 0.125],
                            [hit_pos[0] + 0.125, hit_pos[1] + 0.25, hit_pos[2] + 0.125],
                        );
                        let query = splash_inflate(potion, 4.0, 2.0, 4.0);
                        let candidates: Vec<i32> = self.members.keys().copied().collect();
                        for pid in candidates {
                            let pose = self.members[&pid].pending.lock().unwrap().latest;
                            if !pose.ready {
                                continue;
                            }
                            let body = splash_player_box(pose.state.position);
                            // `Level.getEntitiesOfClass`: the entity's own
                            // box must intersect the inflated query box.
                            if !splash_intersects(query, body) {
                                continue;
                            }
                            let dist_sq = splash_box_dist_sq(
                                potion,
                                splash_inflate(body, margin, margin, margin),
                            );
                            if dist_sq.is_nan() || dist_sq >= 16.0 {
                                continue;
                            }
                            let scale = 1.0 - dist_sq.sqrt() / 4.0;
                            for spec in specs {
                                self.apply_splash_scaled(
                                    pid,
                                    spec.kind,
                                    spec.amplifier,
                                    spec.duration_ticks,
                                    scale,
                                    t.owner,
                                    id,
                                    now,
                                );
                            }
                        }
                        // `getEntitiesOfClass(LivingEntity.class, effectAabb)`:
                        // mobs are potion victims too. `isAffectedByPotions`
                        // (LivingEntity.java:3988 = `!isDeadOrDying`;
                        // ArmorStand.java:637 = false) keeps ArmorStands and
                        // dead/dying mobs out; the vehicles and
                        // `BlockAttachedEntity` kinds are not `LivingEntity`
                        // at all. The same margin-inflated
                        // `potionAabb.distanceToSqr(entityBox.inflate(margin))
                        // < 16` and `scale = 1 − √dist/4` apply.
                        let mob_ids: Vec<i32> = self.mobs.entities.keys().copied().collect();
                        for mob_id in mob_ids {
                            let Some(mob) = self.mobs.entities.get(&mob_id) else {
                                continue;
                            };
                            if !splash_mob_affected(mob.kind, mob.health, mob.dying()) {
                                continue;
                            }
                            let body = mob.aabb();
                            let body_box = (body.min, body.max);
                            if !splash_intersects(query, body_box) {
                                continue;
                            }
                            let dist_sq = splash_box_dist_sq(
                                potion,
                                splash_inflate(body_box, margin, margin, margin),
                            );
                            if dist_sq.is_nan() || dist_sq >= 16.0 {
                                continue;
                            }
                            let scale = 1.0 - dist_sq.sqrt() / 4.0;
                            for spec in specs {
                                self.apply_splash_scaled_mob(
                                    mob_id,
                                    spec.kind,
                                    spec.amplifier,
                                    scale,
                                    t.owner,
                                    id,
                                    now,
                                );
                            }
                        }
                    }
                    ThrowableKind::LingeringPotion(kind) => {
                        // `ThrownLingeringPotion.onHitAsPotion`: the cloud
                        // spawns at the hit entity's position (the potion's
                        // own position otherwise), owned by the thrower.
                        let pos = target_player
                            .and_then(|target| {
                                self.members
                                    .get(&target)
                                    .map(|m| m.pending.lock().unwrap().latest.state.position)
                            })
                            .unwrap_or(t.position);
                        self.sim_spawn_cloud(t.owner, kind, pos);
                    }
                    ThrowableKind::FireCharge => {
                        let mut placed_fire = 0;
                        if ctx.terrain.base.bounds.contains(air_cell)
                            && ctx.terrain.block(air_cell).info().replaceable
                            && ctx
                                .blocks
                                .worlds
                                .try_system_edit(
                                    ctx.blocks.handle,
                                    vec![(air_cell, Material::Fire)],
                                )
                                .is_ok()
                        {
                            placed_fire = 1;
                        }
                        let candidates: Vec<i32> = self.members.keys().copied().collect();
                        for pid in candidates {
                            let pose = self.members[&pid].pending.lock().unwrap().latest;
                            if !pose.ready {
                                continue;
                            }
                            let p = pose.state.position;
                            let dx = p[0] - impact[0];
                            let dy = (p[1] + 0.9) - impact[1];
                            let dz = p[2] - impact[2];
                            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                            if dist <= 32.0 {
                                let kb = if dist <= 2.5 && dist > 1e-6 {
                                    let exposure = 1.0 - dist / 2.5;
                                    let kb = [
                                        dx / dist * exposure * 0.9,
                                        (dy / dist * exposure * 0.5 + 0.35).min(0.9),
                                        dz / dist * exposure * 0.9,
                                    ];
                                    let dtype = self
                                        .members
                                        .get(&pid)
                                        .and_then(|m| m.game.as_ref())
                                        .map_or(0, |g| g.lock().unwrap().damage_types.in_fire);
                                    self.apply_survival_damage(
                                        pid,
                                        (exposure * 4.0) as f32,
                                        dtype,
                                        true,
                                    );
                                    Some(kb)
                                } else {
                                    None
                                };
                                self.critical(
                                    pid,
                                    gameplay::Delivery::packets(
                                        None,
                                        vec![pvp::explode(impact, 2.0, placed_fire, kb)],
                                    ),
                                );
                            }
                        }
                    }
                    ThrowableKind::WindCharge => {
                        // `AbstractWindCharge.onHitEntity`: a direct hit deals
                        // 1.0 `minecraft:wind_charge` damage, then
                        // `WindCharge.explode` bursts with TRIGGER interaction
                        // — knockback (`knockbackMultiplier` 1.22,
                        // radius 1.2), no damage, and TRIGGER block
                        // interaction below (no destruction). LIMIT:
                        // the launch impulse and its `ignoreFallDamageFrom
                        // CurrentImpulse` interaction are not modelled.
                        if let Some(target) = target_player {
                            if self.mobs.entities.contains_key(&target) {
                                self.mob_hurt(target, 1.0, [0.0, 0.35, 0.0], now);
                            } else {
                                // `DamageSource.getEntity` is the causing
                                // entity — the owner — so
                                // `ServerPlayer.hurtServer`'s `canHarmPlayer`
                                // team gate applies; a creative target is
                                // invulnerable (`Player.hurtServer` →
                                // `isInvulnerableTo`). The burst itself is
                                // unconditional and deals no damage.
                                let team_of = |pid: i32| {
                                    self.members
                                        .get(&pid)
                                        .and_then(|m| m.game.as_ref())
                                        .and_then(|g| {
                                            g.lock()
                                                .unwrap()
                                                .team_cell
                                                .as_ref()
                                                .map(|c| c.team.load(Relaxed))
                                        })
                                };
                                let can_harm = team_of(t.owner).is_none_or(|owner| {
                                    crate::commands::scoreboard::word::can_harm(
                                        owner,
                                        team_of(target).unwrap_or(0),
                                    )
                                });
                                let hurttable = self
                                    .members
                                    .get(&target)
                                    .and_then(|m| m.game.as_ref())
                                    .is_some_and(|g| {
                                        let g = g.lock().unwrap();
                                        !g.dead && g.mode != 1
                                    });
                                if can_harm && hurttable {
                                    let dtype = self
                                        .members
                                        .get(&target)
                                        .and_then(|m| m.game.as_ref())
                                        .map_or(0, |g| g.lock().unwrap().damage_types.wind_charge);
                                    self.apply_damage_from(
                                        target,
                                        1.0,
                                        gameplay::HitSource {
                                            damage_type: dtype,
                                            causing: t.owner,
                                            direct: id,
                                            by_player: self.members.contains_key(&t.owner),
                                            living: true,
                                        },
                                        true,
                                    );
                                }
                            }
                        }
                        let candidates: Vec<i32> = self.members.keys().copied().collect();
                        for pid in candidates {
                            let pose = self.members[&pid].pending.lock().unwrap().latest;
                            if !pose.ready {
                                continue;
                            }
                            let p = pose.state.position;
                            let dx = p[0] - impact[0];
                            let dy = (p[1] + 0.9) - impact[1];
                            let dz = p[2] - impact[2];
                            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                            if dist <= 32.0 {
                                let kb = if dist <= 1.2 {
                                    let dir = if dist > 1e-6 {
                                        [dx / dist, dy / dist, dz / dist]
                                    } else {
                                        [0.0, 1.0, 0.0]
                                    };
                                    let exposure = 1.0 - dist / 1.2;
                                    Some([
                                        dir[0] * exposure * 1.22,
                                        dir[1] * exposure * 1.22,
                                        dir[2] * exposure * 1.22,
                                    ])
                                } else {
                                    None
                                };
                                self.critical(
                                    pid,
                                    gameplay::Delivery::packets(
                                        None,
                                        vec![pvp::explode(impact, 1.2, 0, kb)],
                                    ),
                                );
                            }
                        }
                        // `WindCharge.explode` TRIGGER interaction:
                        // `ServerExplosion.interactWithBlocks` ->
                        // `onExplosionHit` on every ray-reachable position
                        // (explosion_trigger.rs). Knockback above is
                        // unchanged; TRIGGER never destroys blocks.
                        super::explosion_trigger::wind_charge_trigger(
                            self, ctx, impact, id, t.age, now,
                        );
                        self.sim_sound_near(impact, "minecraft:entity.wind_charge.wind_burst", 1.0);
                    }
                }
                self.sim_despawn(id, t.viewers);
                continue;
            }
            for i in 0..3 {
                t.position[i] += t.velocity[i];
            }
            let (pitch, yaw) = dir_angles(t.velocity);
            let mut spawn = vec![pvp::spawn_entity(
                id,
                t.kind.entity_type(),
                t.position,
                t.velocity,
                pitch,
                yaw,
                t.owner,
            )];
            if let Some(item) = t.kind.item() {
                spawn.push(pvp::throwable_item_meta(id, item));
            }
            let snap = EntitySnapshot {
                position: t.position,
                rotation: [0.; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            };
            let update = vec![presence::position(id, snap), pvp::velocity(id, t.velocity)];
            self.sim_sync_viewers(id, t.position, &mut t.viewers, &spawn, &update);
            self.sim.throwables.insert(id, t);
        }
    }

    /// `AreaEffectCloud.serverTick`: after the wait time, decay the radius
    /// every tick, apply the potion effects every 5th tick to entities
    /// within the horizontal radius (20-tick reapplication delay per
    /// victim, radius shrinks by `radiusOnUse` per application), discard
    /// below 0.5. The pending radius syncs at the start of the next tick.
    fn sim_tick_clouds(&mut self, now: Instant) {
        let ids: Vec<i32> = self.sim.clouds.keys().copied().collect();
        for id in ids {
            let Some(mut cloud) = self.sim.clouds.remove(&id) else {
                continue;
            };
            // `ServerEntity.sendChanges`: DATA_RADIUS (index 8) syncs at
            // the start of the tick after the change.
            if cloud.dirty {
                cloud.dirty = false;
                let viewers = cloud.viewers.clone();
                let pkt = pvp::metadata_float_at(id, 8, cloud.radius);
                for v in viewers {
                    self.critical(v, gameplay::Delivery::packets(None, vec![pkt.clone()]));
                }
            }
            cloud.age += 1;
            let mut removed = false;
            // `AreaEffectCloud.waitTime`: no decay and no application
            // while waiting.
            if cloud.age >= 10 {
                cloud.radius += -(3.0f32 / 600.0f32);
                if cloud.radius < 0.5 {
                    removed = true;
                } else if cloud.age % 5 == 0 {
                    cloud.until.retain(|_, until| *until > cloud.age);
                    let members: Vec<i32> = self.members.keys().copied().collect();
                    'apply: for pid in members {
                        if cloud.until.contains_key(&pid) {
                            continue;
                        }
                        let pose = self.members[&pid].pending.lock().unwrap().latest;
                        if !pose.ready {
                            continue;
                        }
                        let p = pose.state.position;
                        let dx = p[0] - cloud.position[0];
                        let dz = p[2] - cloud.position[2];
                        if dx * dx + dz * dz > f64::from(cloud.radius * cloud.radius) {
                            continue;
                        }
                        for spec in crate::effects::potion_effects(cloud.kind) {
                            // Instantaneous effects apply at half
                            // strength; lasting effects take the lingering
                            // potion's POTION_DURATION_SCALE (0.25).
                            let scale = if spec.kind.is_instant() { 0.5 } else { 0.25 };
                            self.apply_splash_scaled(
                                pid,
                                spec.kind,
                                spec.amplifier,
                                spec.duration_ticks,
                                scale,
                                cloud.owner,
                                id,
                                now,
                            );
                        }
                        cloud.until.insert(pid, cloud.age + 20);
                        cloud.radius += -0.5;
                        if cloud.radius < 0.5 {
                            removed = true;
                            break 'apply;
                        }
                    }
                    // `getEntitiesOfClass(LivingEntity.class,
                    // this.getBoundingBox())`: mobs are cloud victims too —
                    // the same victims map (mob ids draw from a disjoint
                    // counter range), the horizontal `radius²` check and
                    // `applyInstantaneousEffect(…, 0.5D)`. LIMIT: lasting
                    // effects are not applied to mobs (they carry no effect
                    // state), and `canBeAffected`'s immunity check is a
                    // no-op for the instant specs modelled here.
                    let mob_ids: Vec<i32> = self.mobs.entities.keys().copied().collect();
                    'apply_mobs: for mob_id in mob_ids {
                        if cloud.until.contains_key(&mob_id) {
                            continue;
                        }
                        let Some(mob) = self.mobs.entities.get(&mob_id) else {
                            continue;
                        };
                        if !splash_mob_affected(mob.kind, mob.health, mob.dying()) {
                            continue;
                        }
                        let p = mob.position;
                        let dx = p[0] - cloud.position[0];
                        let dz = p[2] - cloud.position[2];
                        if dx * dx + dz * dz > f64::from(cloud.radius * cloud.radius) {
                            continue;
                        }
                        for spec in crate::effects::potion_effects(cloud.kind) {
                            if spec.kind.is_instant() {
                                self.apply_splash_scaled_mob(
                                    mob_id,
                                    spec.kind,
                                    spec.amplifier,
                                    0.5,
                                    cloud.owner,
                                    id,
                                    now,
                                );
                            }
                        }
                        cloud.until.insert(mob_id, cloud.age + 20);
                        cloud.radius += -0.5;
                        if cloud.radius < 0.5 {
                            removed = true;
                            break 'apply_mobs;
                        }
                    }
                }
                cloud.dirty = true;
            }
            if removed {
                let viewers = std::mem::take(&mut cloud.viewers);
                self.sim_despawn(id, viewers);
            } else {
                self.sim.clouds.insert(id, cloud);
            }
        }
    }

    /// `HealOrHarmMobEffect.applyInstantaneousEffect` on a mob victim
    /// (`ThrownSplashPotion.onHitAsPotion` / `AreaEffectCloud.serverTick`):
    /// undead invert heal and harm (`isInvertedHealAndHarm` —
    /// `#minecraft:undead`, EntityTypeTagsProvider.java:41; the tag's JSON
    /// also lists `minecraft:wither`, which `MobKind::undead` omits), the
    /// amounts round `(int)(scale * amount + 0.5)`, and harm attributes via
    /// `damageSources().indirectMagic(source, owner)` (DamageSources.java:244)
    /// — the thrower causes, the projectile directs, no knockback. Heal caps
    /// at the kind's max health and rebroadcasts the health metadata.
    /// LIMIT: lasting effects are not applied to mobs (they carry no effect
    /// state).
    #[allow(clippy::too_many_arguments)]
    fn apply_splash_scaled_mob(
        &mut self,
        mob_id: i32,
        kind: crate::effects::EffectKind,
        amplifier: u8,
        scale: f64,
        thrower: i32,
        projectile: i32,
        now: Instant,
    ) {
        if !kind.is_instant() {
            return;
        }
        let snapshot = self
            .mobs
            .entities
            .get(&mob_id)
            .map(|m| (m.kind, m.health, m.dying(), m.viewers.clone()));
        let Some((mob_kind, health, dying, viewers)) = snapshot else {
            return;
        };
        if !splash_mob_affected(mob_kind, health, dying) {
            return;
        }
        let (heal, harm) = kind.instant_amounts(amplifier);
        let inverted =
            mob_kind.undead() || mob_kind == crate::replication::mobs::MobKind::WitherBoss;
        let (heal, harm) = if inverted { (harm, heal) } else { (heal, harm) };
        let heal_amt = (f64::from(heal) * scale + 0.5) as i32;
        let harm_amt = (f64::from(harm) * scale + 0.5) as i32;
        let max = mob_kind.max_health();
        if heal_amt > 0 && health < max {
            let new_health = (health + heal_amt as f32).min(max);
            if let Some(mob) = self.mobs.entities.get_mut(&mob_id) {
                mob.health = new_health;
            }
            self.broadcast_mob(&viewers, vec![pvp::metadata(mob_id, new_health)]);
        }
        if harm_amt > 0 {
            let dtype = crate::damage::id("minecraft:indirect_magic").unwrap_or(0);
            self.mob_hurt_attribution(
                mob_id,
                harm_amt as f32,
                [0.0; 3],
                (dtype, thrower, projectile),
                now,
            );
        }
    }

    fn sim_tick_bobbers(&mut self, ctx: &WorldCtx, now: Instant) {
        let ids: Vec<i32> = self.sim.bobbers.keys().copied().collect();
        for id in ids {
            let Some(mut b) = self.sim.bobbers.remove(&id) else {
                continue;
            };
            let Some(caster_member) = self.members.get(&b.caster) else {
                self.sim_despawn(id, b.viewers);
                continue;
            };
            let cpose = caster_member.pending.lock().unwrap().latest;
            let held_rod = caster_member.game.as_ref().is_some_and(|g| {
                let g = g.lock().unwrap();
                !g.dead
                    && (g.inventory.main().id() == Item::FishingRod.id()
                        || g.inventory.off().id() == Item::FishingRod.id())
            });
            if now >= b.expires_at || !held_rod || !cpose.ready {
                self.sim_despawn(id, b.viewers);
                continue;
            }
            let cp = cpose.state.position;
            let dist_sq = (cp[0] - b.position[0]).powi(2)
                + (cp[1] - b.position[1]).powi(2)
                + (cp[2] - b.position[2]).powi(2);
            if dist_sq > 32.0 * 32.0 {
                self.sim_despawn(id, b.viewers);
                continue;
            }
            let mut hook_meta = None;
            if let Some(target) = b.hooked {
                if let Some(tpose) = self
                    .members
                    .get(&target)
                    .map(|m| m.pending.lock().unwrap().latest)
                    .filter(|p| p.ready)
                {
                    b.position = [
                        tpose.state.position[0],
                        tpose.state.position[1] + 0.9,
                        tpose.state.position[2],
                    ];
                    b.velocity = [0.; 3];
                } else {
                    b.hooked = None;
                    hook_meta = Some(pvp::fishing_hook_meta(id, 0));
                }
            } else {
                let bp = [
                    (b.position[0] + b.velocity[0]).floor() as i32,
                    (b.position[1] + b.velocity[1]).floor() as i32,
                    (b.position[2] + b.velocity[2]).floor() as i32,
                ];
                // `FishingHook` inherits `Projectile.canHitEntity`: no
                // team filter, and a spectator is not `isPickable`.
                if let Some(target) = self.sim_find_projectile_target(b.caster, b.position) {
                    b.hooked = Some(target);
                    b.velocity = [0.; 3];
                    hook_meta = Some(pvp::fishing_hook_meta(id, target + 1));
                } else if ctx.terrain.block(bp).solid() {
                    b.velocity = [0.; 3];
                } else {
                    for i in 0..3 {
                        b.position[i] += b.velocity[i];
                        b.velocity[i] *= 0.92;
                    }
                    let cur_cell = [
                        b.position[0].floor() as i32,
                        b.position[1].floor() as i32,
                        b.position[2].floor() as i32,
                    ];
                    if ctx.terrain.block(cur_cell).is_water() {
                        b.velocity[1] += 0.04;
                    } else {
                        b.velocity[1] -= 0.03;
                    }
                }
            }
            let (pitch, yaw) = dir_angles(b.velocity);
            let mut spawn = vec![pvp::spawn_entity(
                id,
                pvp::ENTITY_FISHING_BOBBER,
                b.position,
                b.velocity,
                pitch,
                yaw,
                b.caster,
            )];
            if let Some(target) = b.hooked {
                spawn.push(pvp::fishing_hook_meta(id, target + 1));
            }
            let snap = EntitySnapshot {
                position: b.position,
                rotation: [0.; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            };
            let mut update = vec![presence::position(id, snap), pvp::velocity(id, b.velocity)];
            if let Some(meta) = hook_meta {
                update.push(meta);
            }
            self.sim_sync_viewers(id, b.position, &mut b.viewers, &spawn, &update);
            self.sim.bobbers.insert(id, b);
        }
    }

    fn sim_process_gravity(&mut self, ctx: &WorldCtx, now: Instant) {
        self.sim.detaching.retain(|p| {
            ctx.terrain.base.bounds.contains(*p) && ctx.terrain.block(*p) != Material::Air
        });
        let mut next_tick = Vec::new();
        let mut drained = 0usize;
        while drained < 8 && self.sim.falling.len() < MAX_FALLING {
            // The scheduled block tick fires once the 2-tick
            // `getDelayAfterPlace` elapsed; the queue is FIFO with
            // non-decreasing dues, so a not-yet-due head blocks the drain.
            let Some(&(due, pos)) = self.sim.pending_gravity.front() else {
                break;
            };
            if due > now {
                break;
            }
            self.sim.pending_gravity.pop_front();
            drained += 1;
            if !ctx.terrain.base.bounds.contains(pos) || self.sim.detaching.contains(&pos) {
                continue;
            }
            let mat = ctx.terrain.block(pos);
            if !mat.is_gravity_block() {
                continue;
            }
            let below = [pos[0], pos[1] - 1, pos[2]];
            if !ctx.terrain.base.bounds.contains(below) {
                continue;
            }
            if self.sim.detaching.contains(&below) {
                next_tick.push(pos);
                continue;
            }
            if !ctx.terrain.block(below).info().replaceable {
                continue;
            }
            let mut edits = vec![(pos, Material::Air)];
            let mut popped = Vec::new();
            append_surrounding_updates(&ctx.terrain, &mut edits, &mut popped, true);
            match ctx.blocks.worlds.try_system_edit(ctx.blocks.handle, edits) {
                Ok(()) => {
                    self.sim.detaching.insert(pos);
                    let Some(id) = self.sim.alloc_sim_id() else {
                        break;
                    };
                    let position = [pos[0] as f64 + 0.5, pos[1] as f64, pos[2] as f64 + 0.5];
                    let spawn = vec![pvp::spawn_entity(
                        id,
                        pvp::ENTITY_FALLING_BLOCK,
                        position,
                        [0.; 3],
                        0,
                        0,
                        mat.state(),
                    )];
                    let mut viewers = HashSet::new();
                    self.sim_sync_viewers(id, position, &mut viewers, &spawn, &[]);
                    self.sim.falling.insert(
                        id,
                        FallingBlock {
                            material: mat,
                            origin: pos,
                            position,
                            velocity: [0.; 3],
                            fall_distance: 0.,
                            ticks: 0,
                            viewers,
                        },
                    );
                    next_tick.push([pos[0], pos[1] + 1, pos[2]]);
                    if ctx.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
                        for (drop_pos, drop_item) in popped {
                            if let Some(res) = self.reserve_item(ctx.item_config) {
                                self.item_spawn(
                                    drop_item,
                                    [
                                        drop_pos[0] as f64 + 0.5,
                                        drop_pos[1] as f64 + 0.5,
                                        drop_pos[2] as f64 + 0.5,
                                    ],
                                    [0., 0.15, 0.],
                                    Duration::from_millis(250),
                                    res,
                                );
                            }
                            next_tick.push([drop_pos[0], drop_pos[1] + 1, drop_pos[2]]);
                        }
                    }
                }
                Err(smolmc_world::WorldError::Busy) => {
                    // Requeue at the head, keeping the original due: the
                    // block tick was already scheduled.
                    self.sim.pending_gravity.push_front((due, pos));
                    break;
                }
                Err(_) => {}
            }
        }
        for pos in next_tick {
            // Requeued with the block's own `getDelayAfterPlace`
            // (`DragonEggBlock`: 5 ticks).
            let ticks = if ctx.terrain.block(pos).info().name == "minecraft:dragon_egg" {
                5
            } else {
                2
            };
            self.sim.queue_gravity_delay(pos, ticks);
        }
    }

    /// `ServerLevel.tick`'s `blockTicks` phase for dispensers: every
    /// due `scheduleTick(pos, 4)` runs `DispenserBlock.tick` →
    /// `dispenseFrom` (`replication/command_blocks.rs`). The queue is
    /// FIFO with non-decreasing dues, so a not-yet-due head blocks the
    /// drain (the `sim_process_gravity` pattern).
    fn sim_process_dispense(&mut self, ctx: &WorldCtx, now: Instant) {
        while let Some(&(due, pos)) = self.sim.pending_dispense.front() {
            if due > now {
                break;
            }
            self.sim.pending_dispense.pop_front();
            self.dispense_from(ctx, pos, now);
        }
    }

    fn sim_tick_falling(&mut self, ctx: &WorldCtx, now: Instant) {
        let ids: Vec<i32> = self.sim.falling.keys().copied().collect();
        for id in ids {
            let Some(mut fb) = self.sim.falling.remove(&id) else {
                continue;
            };
            fb.ticks = fb.ticks.saturating_add(1);
            // `applyGravity` runs before `move`; the 0.98 scale lands
            // after the move (`v -= 0.04; y += v; v *= 0.98` — the
            // `drag_fall` model order).
            fb.velocity[1] -= 0.04;
            let next_y = fb.position[1] + fb.velocity[1];
            if next_y < f64::from(ctx.terrain.base.bounds.min[1]) || fb.ticks > 600 {
                self.sim_despawn(id, fb.viewers);
                continue;
            }
            let ix = fb.position[0].floor() as i32;
            let iz = fb.position[2].floor() as i32;
            let start_y = fb.position[1].floor() as i32;
            let end_y = next_y.floor() as i32;
            let mut settled = false;
            let mut retry_busy = false;
            let mut drop_at: Option<[i32; 3]> = None;
            let commit_land = |land: [i32; 3], mat: Material| {
                let mut edits = vec![(land, mat)];
                let mut popped = Vec::new();
                append_surrounding_updates(&ctx.terrain, &mut edits, &mut popped, false);
                ctx.blocks.worlds.try_system_edit(ctx.blocks.handle, edits)
            };
            for y in (end_y..=start_y).rev() {
                let cell = [ix, y, iz];
                let mat = ctx.terrain.block(cell);
                if cell == fb.origin && fb.ticks <= 2 && mat == fb.material {
                    continue;
                }
                if mat != Material::Air {
                    if !mat.solid() {
                        drop_at = Some(cell);
                    } else {
                        let land = [ix, y + 1, iz];
                        if ctx.terrain.block(land) == Material::Air
                            || (land == fb.origin && fb.ticks <= 2)
                        {
                            match commit_land(land, fb.material) {
                                Ok(()) => settled = true,
                                Err(smolmc_world::WorldError::Busy) => retry_busy = true,
                                Err(_) => drop_at = Some(land),
                            }
                        } else {
                            drop_at = Some(land);
                        }
                    }
                    break;
                }
            }
            if !settled && !retry_busy && drop_at.is_none() {
                let at_pos = [ix, end_y, iz];
                let below_pos = [ix, end_y - 1, iz];
                let below_mat = ctx.terrain.block(below_pos);
                let below_detaching =
                    below_pos == fb.origin && fb.ticks <= 2 && below_mat == fb.material;
                if !below_detaching
                    && !below_mat.info().replaceable
                    && next_y <= end_y as f64 + 0.08
                {
                    if !below_mat.solid() {
                        drop_at = Some(at_pos);
                    } else {
                        match commit_land(at_pos, fb.material) {
                            Ok(()) => settled = true,
                            Err(smolmc_world::WorldError::Busy) => retry_busy = true,
                            Err(_) => drop_at = Some(at_pos),
                        }
                    }
                }
            }
            if retry_busy {
                self.sim.falling.insert(id, fb);
                continue;
            }
            // `Entity.checkFallDamage` (Entity.java:1673-1676): descending
            // moves accumulate `fallDistance`. The landing tick counts the
            // move to the pre-collision position (the exact supporting
            // surface is not tracked; the difference is below one velocity
            // step and only reaches `ceil(fd - 1)` near a block boundary).
            if fb.velocity[1] < 0. {
                fb.fall_distance -= fb.velocity[1];
            }
            if settled {
                self.falling_block_land_damage(&fb, now);
                self.sim_despawn(id, fb.viewers);
                continue;
            }
            if let Some(cell) = drop_at {
                self.falling_block_land_damage(&fb, now);
                let drop = items::explosion_loot(fb.material);
                if drop != Item::Empty
                    && let Some(res) = self.reserve_item(ctx.item_config)
                {
                    self.item_spawn(
                        drop,
                        [
                            cell[0] as f64 + 0.5,
                            cell[1] as f64 + 0.5,
                            cell[2] as f64 + 0.5,
                        ],
                        [0., 0.15, 0.],
                        Duration::from_millis(250),
                        res,
                    );
                }
                self.sim_despawn(id, fb.viewers);
                continue;
            }
            fb.position[1] = next_y;
            fb.velocity[1] *= 0.98;
            let snap = EntitySnapshot {
                position: fb.position,
                rotation: [0.; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            };
            let spawn = vec![pvp::spawn_entity(
                id,
                pvp::ENTITY_FALLING_BLOCK,
                fb.position,
                fb.velocity,
                0,
                0,
                fb.material.state(),
            )];
            let update = vec![presence::position(id, snap), pvp::velocity(id, fb.velocity)];
            self.sim_sync_viewers(id, fb.position, &mut fb.viewers, &spawn, &update);
            self.sim.falling.insert(id, fb);
        }
    }

    /// `FallingBlockEntity.causeFallDamage` (FallingBlockEntity.java:288-330)
    /// at landing: only `AnvilBlock.falling` enables `hurtEntities`
    /// (`setHurtsEntities(2.0F, 40)`, AnvilBlock.java:71-74), so only anvils
    /// hurt; `fallDistanceInt = Mth.ceil(fd - 1)` (Mth.java:88, `int`), damage
    /// `min(floor((float)int * 2.0F), 40)` from `AnvilBlock.getFallDamageSource`
    /// → `damageSources().anvil` (`minecraft:falling_anvil`, DamageSources.java:184),
    /// applied to every living, non-creative/spectator entity whose bounding
    /// box intersects the falling entity's box
    /// (`EntitySelector.NO_CREATIVE_OR_SPECTATOR.and(LIVING_ENTITY_STILL_ALIVE)`,
    /// EntitySelector.java:13-34; box `sized(0.98, 0.98)` centred on the
    /// position, EntityTypes.java:223); the anvil degrade roll
    /// (`nextFloat() < 0.05 + int * 0.05`, :317) is not ported (unasserted
    /// RNG branch); a 0-damage hurt is unobservable and skipped.
    fn falling_block_land_damage(&mut self, fb: &FallingBlock, now: Instant) {
        if !fb.material.is_anvil() {
            return;
        }
        let fall_distance_int = (fb.fall_distance - 1.0).ceil() as i64;
        if fall_distance_int < 0 {
            return;
        }
        let damage = ((fall_distance_int as f64 * 2.0).floor() as f32).min(40.0);
        if damage == 0.0 {
            return;
        }
        let Some(type_id) = crate::damage::id("minecraft:falling_anvil") else {
            return;
        };
        let cause = crate::damage::Cause {
            type_id,
            causing: None,
            direct: None,
        };
        let min = [fb.position[0] - 0.49, fb.position[1], fb.position[2] - 0.49];
        let max = [
            fb.position[0] + 0.49,
            fb.position[1] + 0.98,
            fb.position[2] + 0.49,
        ];
        let hits: Vec<i32> = self
            .members
            .iter()
            .filter(|(_, m)| {
                let Some(game) = m.game.as_ref() else {
                    return false;
                };
                {
                    let game = game.lock().unwrap();
                    // `EntitySelector.NO_CREATIVE_OR_SPECTATOR` + alive.
                    if game.dead || game.mode == 1 || game.mode == 3 {
                        return false;
                    }
                }
                let pose = m.pending.lock().unwrap().latest.state;
                let p = pose.position;
                p[0] + 0.3 > min[0]
                    && p[0] - 0.3 < max[0]
                    && p[1] + 1.8 > min[1]
                    && p[1] < max[1]
                    && p[2] + 0.3 > min[2]
                    && p[2] - 0.3 < max[2]
            })
            .map(|(id, _)| *id)
            .collect();
        for target in hits {
            // The DamageSource carries the anvil entity; SmolMC reports the
            // position instead (the sim entity has no `Party` identity), which
            // is the same source position `DamageSource.getSourcePosition`
            // would read from the entity.
            self.apply_command_damage(target, damage, cause.clone(), Some(fb.position), false, now);
        }
        // `EntitySelector.LIVING_ENTITY_STILL_ALIVE` side of the selector:
        // every living mob whose box intersects the anvil's. No knockback
        // (`causeFallDamage` calls plain `hurtServer`); the `falling_anvil`
        // type rides the attribution tuple's DamageEvent.
        let mob_hits: Vec<i32> = self
            .mobs
            .entities
            .iter()
            .filter(|(_, m)| m.is_alive())
            .filter(|(_, m)| {
                let (hw, hh) = m.kind.dims();
                let p = m.position;
                p[0] + hw / 2.0 > min[0]
                    && p[0] - hw / 2.0 < max[0]
                    && p[1] + hh > min[1]
                    && p[1] < max[1]
                    && p[2] + hw / 2.0 > min[2]
                    && p[2] - hw / 2.0 < max[2]
            })
            .map(|(&id, _)| id)
            .collect();
        for target in mob_hits {
            self.hurt_mob(
                target,
                damage,
                false,
                false,
                now,
                Some((type_id, 0, 0)),
                |_, _| ([0.0; 3], Vec::new()),
            );
        }
    }

    fn sim_tick_arrows(&mut self, ctx: &WorldCtx, now: Instant) {
        let ids: Vec<i32> = self.sim.arrows.keys().copied().collect();
        for id in ids {
            let Some(mut arrow) = self.sim.arrows.remove(&id) else {
                continue;
            };
            if now >= arrow.despawn_at || arrow.position[1] < -128.0 {
                self.sim_despawn(id, arrow.viewers);
                continue;
            }
            if arrow.stuck {
                if ctx.terrain.block(arrow.stuck_pos).info().boxes.is_empty() {
                    arrow.stuck = false;
                    arrow.velocity = [0., -0.05, 0.];
                } else {
                    // `AbstractArrow.tick`: `if (shakeTime > 0) --shakeTime`
                    // on every stuck pass. The touch loop runs in the
                    // player's own tick, after this entity phase, and only
                    // takes the arrow once shakeTime reaches 0.
                    if arrow.shake > 0 {
                        arrow.shake -= 1;
                    }
                    if arrow.shake == 0
                        && arrow.pickup_allowed
                        && let Some(picker) = self.sim_try_pickup_arrow(&arrow)
                    {
                        let viewers = std::mem::take(&mut arrow.viewers);
                        for v in &viewers {
                            self.critical(
                                *v,
                                gameplay::Delivery::packets(None, vec![wire::take(id, picker, 1)]),
                            );
                        }
                        self.inventory_sync(picker);
                        self.sim_despawn(id, viewers);
                        continue;
                    }
                    self.sim.arrows.insert(id, arrow);
                    continue;
                }
            }
            // `MinecraftServer.tickChildren`: player packets run in the
            // connection phase AFTER the level phase, so a player-fired
            // projectile's first scheduled pass is a no-op physics tick
            // (the spawn packet lands after this tick's entity iteration).
            if arrow.fresh {
                arrow.fresh = false;
                self.sim.arrows.insert(id, arrow);
                continue;
            }
            arrow.age += 1;
            // `ThrownTrident.tick`: the Loyalty return once the trident
            // dealt damage; `Player.aiStep` picks it up in the same pass.
            if arrow.trident && arrow.loyalty > 0 && arrow.dealt {
                let owner = self.members.get(&arrow.shooter);
                let shared = owner.and_then(|m| m.game.clone());
                let pose = owner.map(|m| m.pending.lock().unwrap().latest);
                let (dead, mode) = shared.as_ref().map_or((true, 0), |g| {
                    let g = g.lock().unwrap();
                    (g.dead, g.mode)
                });
                if shared.is_some() && (dead || mode == 3) {
                    // `isAcceptibleReturnOwner` false (dead or spectator
                    // owner): `spawnAtLocation(level, getPickupItem(),
                    // 0.1F)` at the trident, then `discard()`; no return
                    // sound.
                    let pos = arrow.position;
                    let lift = [pos[0], pos[1] + f64::from(0.1f32), pos[2]];
                    let stack = arrow.pickup_item;
                    let mut pkts = Vec::new();
                    if let Some(nid) = self.sim.alloc_sim_id() {
                        pkts.push(pvp::spawn_entity(
                            nid,
                            pvp::ENTITY_ITEM,
                            lift,
                            [0.0; 3],
                            0,
                            0,
                            0,
                        ));
                        pkts.push(pvp::entity_data_stack(nid, 8, stack));
                    }
                    if !pkts.is_empty() {
                        let recipients: HashSet<i32> = arrow
                            .viewers
                            .iter()
                            .copied()
                            .chain(std::iter::once(arrow.shooter))
                            .collect();
                        for v in recipients {
                            self.critical(v, gameplay::Delivery::packets(None, pkts.clone()));
                        }
                    }
                    self.sim_despawn(id, std::mem::take(&mut arrow.viewers));
                    continue;
                }
                if let (Some(shared), Some(pose)) = (shared, pose) {
                    let feet = pose.state.position;
                    let eye_y = feet[1] + if pose.state.crouching { 1.27 } else { 1.62 };
                    let vec = [
                        feet[0] - arrow.position[0],
                        eye_y - arrow.position[1],
                        feet[2] - arrow.position[2],
                    ];
                    // `setPosRaw(x, y + vec.y * 0.015 * loyalty, z)` then
                    // `setDeltaMovement(delta.scale(0.95) +
                    // normalize(vec) * 0.05 * loyalty)`.
                    arrow.position[1] += vec[1] * 0.015 * f64::from(arrow.loyalty);
                    let len = (vec[0] * vec[0] + vec[1] * vec[1] + vec[2] * vec[2])
                        .sqrt()
                        .max(1e-9);
                    let acc = 0.05 * f64::from(arrow.loyalty);
                    for (velocity, v) in arrow.velocity.iter_mut().zip(vec) {
                        *velocity = *velocity * 0.95 + v / len * acc;
                    }
                    if !arrow.return_sound {
                        arrow.return_sound = true;
                        let mut seed = [0u8; 8];
                        let _ = openssl::rand::rand_bytes(&mut seed);
                        self.sim_send_sound(
                            arrow.position,
                            pvp::positioned_sound(
                                "minecraft:item.trident.return",
                                arrow.position,
                                i64::from_be_bytes(seed),
                                6,
                                10.0,
                                1.0,
                            ),
                        );
                    }
                    // `AbstractArrow.tick` without physics: move, inertia.
                    for i in 0..3 {
                        arrow.position[i] += arrow.velocity[i];
                    }
                    for v in &mut arrow.velocity {
                        *v *= 0.99;
                    }
                    let snap = EntitySnapshot {
                        position: arrow.position,
                        rotation: [0.; 2],
                        on_ground: false,
                        crouching: false,
                        sprinting: false,
                    };
                    let update = vec![
                        presence::position(id, snap),
                        pvp::velocity(id, arrow.velocity),
                    ];
                    self.sim_sync_viewers(id, arrow.position, &mut arrow.viewers, &[], &update);
                    // `Player.aiStep`: the owner's pickup area is its box
                    // inflated (1.0, 0.5, 1.0); the trident box is
                    // ±0.25 wide and 0.5 tall from its position.
                    let area = (
                        [feet[0] - 1.3, feet[1] - 0.5, feet[2] - 1.3],
                        [feet[0] + 1.3, feet[1] + 2.3, feet[2] + 1.3],
                    );
                    let tbox = (
                        [
                            arrow.position[0] - 0.25,
                            arrow.position[1],
                            arrow.position[2] - 0.25,
                        ],
                        [
                            arrow.position[0] + 0.25,
                            arrow.position[1] + 0.5,
                            arrow.position[2] + 0.25,
                        ],
                    );
                    let hit_area = (0..3).all(|i| tbox.0[i] < area.1[i] && tbox.1[i] > area.0[i]);
                    if hit_area {
                        let taken = {
                            let mut g = shared.lock().unwrap();
                            g.inventory.insert(arrow.pickup_item).count() == 0
                        };
                        if taken {
                            // `player.take(this, 1)` + `discard()`.
                            let recipients: HashSet<i32> = arrow
                                .viewers
                                .iter()
                                .copied()
                                .chain(std::iter::once(arrow.shooter))
                                .collect();
                            for v in recipients {
                                self.critical(
                                    v,
                                    gameplay::Delivery::packets(
                                        None,
                                        vec![wire::take(id, arrow.shooter, 1)],
                                    ),
                                );
                            }
                            self.inventory_sync(arrow.shooter);
                            self.sim_despawn(id, std::mem::take(&mut arrow.viewers));
                            continue;
                        }
                    }
                    self.sim.arrows.insert(id, arrow);
                    continue;
                }
            }
            let mut hit_player = None;
            let mut hit_block = None;
            let mut last_out = arrow.position;
            let solid = |p: [f64; 3]| -> bool {
                let bp = [
                    p[0].floor() as i32,
                    p[1].floor() as i32,
                    p[2].floor() as i32,
                ];
                let mat = ctx.terrain.block(bp);
                let rel = [
                    p[0] - bp[0] as f64,
                    p[1] - bp[1] as f64,
                    p[2] - bp[2] as f64,
                ];
                mat.info().boxes.iter().any(|b| {
                    rel[0] >= b[0]
                        && rel[0] <= b[3]
                        && rel[1] >= b[1]
                        && rel[1] <= b[4]
                        && rel[2] >= b[2]
                        && rel[2] <= b[5]
                })
            };
            for step in 1..=4 {
                let frac = f64::from(step) / 4.0;
                let probe = [
                    arrow.position[0] + arrow.velocity[0] * frac,
                    arrow.position[1] + arrow.velocity[1] * frac,
                    arrow.position[2] + arrow.velocity[2] * frac,
                ];
                let found = if arrow.trident && arrow.dealt {
                    // `ThrownTrident.findHitEntity`: a trident that already
                    // dealt damage no longer hits entities — it keeps
                    // flying after its hit.
                    None
                } else {
                    self.sim_find_arrow_target(arrow.shooter, probe)
                        .or_else(|| self.sim_find_mob_target(arrow.shooter, probe))
                        // `Projectile.canHitEntity` → `Entity.canBeHitByProjectile`
                        // → `Player.isPickable`: a spectator is never hit, the
                        // projectile passes through.
                        .filter(|&t| self.player_hit_by_projectile(t))
                };
                if let Some(target) = found {
                    hit_player = Some((target, probe));
                    break;
                }
                if solid(probe) {
                    // `Entity.move` collision stops a projectile at the
                    // block face, not up to one substep inside it: bisect
                    // between the last outside point and this probe.
                    let mut lo = last_out;
                    let mut hi = probe;
                    for _ in 0..16 {
                        let mid = [
                            (lo[0] + hi[0]) / 2.0,
                            (lo[1] + hi[1]) / 2.0,
                            (lo[2] + hi[2]) / 2.0,
                        ];
                        if solid(mid) {
                            hi = mid;
                        } else {
                            lo = mid;
                        }
                    }
                    let bp = [
                        probe[0].floor() as i32,
                        probe[1].floor() as i32,
                        probe[2].floor() as i32,
                    ];
                    hit_block = Some((bp, lo));
                    break;
                }
                last_out = probe;
            }
            if let Some((target, probe)) = hit_player {
                // `ServerPlayer.canHarmPlayer`: while the PvP rule is off,
                // a player-fired arrow passes through a player target — no
                // damage, no side effects, the arrow keeps flying (the
                // `hitTargetOrDeflectSelf` collision-bypass control).
                if !self.rules.bool(crate::gamerules::Rule::Pvp)
                    && self.members.contains_key(&arrow.shooter)
                    && self.members.contains_key(&target)
                {
                    // The move completes: the player is not a collision for
                    // the arrow (`stepMoveAndHit`), so it flies on.
                    for i in 0..3 {
                        arrow.position[i] += arrow.velocity[i];
                        arrow.velocity[i] *= 0.99;
                    }
                    arrow.velocity[1] -= 0.05;
                    self.sim.arrows.insert(id, arrow);
                    continue;
                }
                // `AbstractArrow.canHitEntity`: a piercing arrow never
                // collides with an entity it already hit
                // (`piercingIgnoreEntityIds`).
                if arrow.pierce_level > 0 && arrow.pierced.contains(&target) {
                    for i in 0..3 {
                        arrow.position[i] += arrow.velocity[i];
                        arrow.velocity[i] *= 0.99;
                    }
                    arrow.velocity[1] -= 0.05;
                    self.sim.arrows.insert(id, arrow);
                    continue;
                }
                let spd = (arrow.velocity[0].powi(2)
                    + arrow.velocity[1].powi(2)
                    + arrow.velocity[2].powi(2))
                .sqrt();
                // `ThrownTrident` deals its fixed base damage; arrows scale:
                // `AbstractArrow.onHitEntity` ceils `|v| * baseDamage` and a
                // critical arrow adds `random.nextInt(damage / 2 + 2)`.
                let dmg = if arrow.trident {
                    8.0
                } else {
                    let base = (spd * f64::from(arrow.damage))
                        .clamp(0.0, 2147483647.0)
                        .ceil();
                    let mut dmg = base as f32;
                    if arrow.crit {
                        let span = (base / 2.0) as i32 + 2;
                        dmg += random_below(span as u32) as f32;
                    }
                    dmg
                };
                if self
                    .mobs
                    .entities
                    .get(&target)
                    .is_some_and(|m| m.kind == crate::replication::mobs::MobKind::ArmorStand)
                {
                    // `AbstractArrow.onHitEntity`: `arrow` ∈
                    // `always_kills_armor_stands` → B7d `brokenByPlayer`
                    // (the arrow's damage value is ignored by the stand).
                    if let Some(mob) = self.mobs.entities.remove(&target) {
                        self.break_stand(
                            target,
                            mob.position,
                            mob.viewers,
                            true,
                            true,
                            ctx.item_config,
                        );
                    }
                } else if self.mobs.entities.contains_key(&target) {
                    // `Enderman.hurtServer` (:384-386): the `arrow`
                    // damage type carries IS_PROJECTILE — a projectile
                    // hit on a non-passenger enderman runs
                    // `repeatedlyTryToTeleport` and `return false`:
                    // no damage, no hit sound, the arrow flies on
                    // (`onHitEntity`'s hurt-false branch discards
                    // nothing). LIMIT: the teleport's safe-position
                    // search and the ENDERMAN_DOES_NOT_TELEPORT_TO tag.
                    if self.mobs.entities[&target].kind.is_enderman() {
                        self.enderman_dodge_teleport(target);
                        self.sim.arrows.insert(id, arrow);
                        continue;
                    }
                    let h = (arrow.velocity[0].powi(2) + arrow.velocity[2].powi(2))
                        .sqrt()
                        .max(0.01);
                    let kb = [
                        arrow.velocity[0] / h * 0.4,
                        0.35,
                        arrow.velocity[2] / h * 0.4,
                    ];
                    // `LivingEntity.hurtServer` fires `PLAYER_HURT_ENTITY`
                    // at the END of every resolved hurt, whatever the victim
                    // is: `data/minecraft/advancement/adventure/shoot_arrow.json`
                    // has NO victim condition, so a player shooter earns Take
                    // Aim on a mob too (`PlayerHurtEntityTrigger.TriggerInstance
                    // .matches`: the optional `entity` condition is absent).
                    // Hanging victims are NOT LivingEntities
                    // (`decoration/ItemFrame.java` `hurtServer` →
                    // `BlockAttachedEntity.hurtServer`: kill + drop, no
                    // trigger), so they never award. `mob_hurt` false is a
                    // `hurtServer` early return (dead, damage-cooldown
                    // rejection), which fires no trigger in vanilla either.
                    let hanging = self
                        .mobs
                        .entities
                        .get(&target)
                        .is_some_and(|m| m.kind.is_hanging());
                    let hurt = self.mob_hurt(target, dmg, kb, now);
                    if hurt && !hanging {
                        // `DamageSources.arrow(arrow, owner)`: the shooter
                        // causes it; an owner-less arrow is its own cause and
                        // awards nobody (the arrow id is not a member).
                        self.arrow_advancement_triggers(
                            if arrow.shooter == 0 {
                                id
                            } else {
                                arrow.shooter
                            },
                            target,
                            arrow.trident,
                            false,
                        );
                    }
                    self.sim_sound_near(
                        probe,
                        if arrow.trident {
                            "minecraft:item.trident.hit"
                        } else {
                            "minecraft:entity.arrow.hit"
                        },
                        1.0,
                    );
                    // `AbstractArrow.onHitEntity` + `canHitEntity`: a
                    // piercing arrow passes through the mob and is
                    // discarded once it has hit `pierceLevel + 1`
                    // entities.
                    if arrow.pierce_level > 0 {
                        arrow.pierced.push(target);
                        if (arrow.pierced.len() as u8) > arrow.pierce_level {
                            self.sim_despawn(id, arrow.viewers);
                        } else {
                            self.sim.arrows.insert(id, arrow);
                        }
                        continue;
                    }
                } else {
                    // `DamageSources.arrow(this, owner != null ? owner :
                    // this)`: an owner-less arrow is its own cause. The
                    // arrow id is in neither `members` nor `mobs`, so the
                    // PvP gate, the mob difficulty scaling and the player
                    // hit marker all stay off, exactly as vanilla.
                    let (_blocked, damaged) = self.apply_arrow_hit(
                        if arrow.shooter == 0 {
                            id
                        } else {
                            arrow.shooter
                        },
                        id,
                        target,
                        probe,
                        arrow.velocity,
                        dmg,
                        arrow.trident,
                        arrow.payload,
                        arrow.pierce_level,
                        arrow.punch,
                        now,
                    );
                    // `AbstractArrow.onHitEntity` + `canHitEntity`: a
                    // piercing arrow hits its target (the shield is
                    // bypassed), never lodges or deflects, and is
                    // discarded once it has hit `pierceLevel + 1`
                    // entities.
                    if arrow.pierce_level > 0 {
                        if damaged {
                            self.sim_sound_near(probe, "minecraft:entity.arrow.hit", 1.0);
                        }
                        arrow.pierced.push(target);
                        if (arrow.pierced.len() as u8) > arrow.pierce_level {
                            self.sim_despawn(id, arrow.viewers);
                        } else {
                            self.sim.arrows.insert(id, arrow);
                        }
                        continue;
                    }
                    if !damaged {
                        // `hurtOrSimulate` false (full shield block,
                        // creative player, PvP off, invulnerability
                        // window): the
                        // `projectileReceivesSideEffectsOnHit` else-branch —
                        // REVERSE deflection (power 0.2 → delta × −0.1);
                        // the arrow survives the hit and never passes the
                        // target. A trident's REVERSE powers are
                        // (0.02, 0.2, 0.02) and it counts as dealt
                        // (Loyalty returns) — the trident branch below
                        // handles it.
                        if !arrow.trident {
                            arrow.velocity = [
                                arrow.velocity[0] * -0.1,
                                arrow.velocity[1] * -0.1,
                                arrow.velocity[2] * -0.1,
                            ];
                            self.sim.arrows.insert(id, arrow);
                            continue;
                        }
                    }
                    if arrow.trident {
                        // `ThrownTrident.onHitEntity`: TRIDENT_HIT plays
                        // whether or not the hurt succeeded
                        // (`projectileReceivesSideEffectsOnHit` is true for
                        // players either way).
                        self.sim_sound_near(probe, "minecraft:item.trident.hit", 1.0);
                    } else if damaged {
                        self.sim_sound_near(probe, "minecraft:entity.arrow.hit", 1.0);
                    }
                    if damaged && arrow.trident && arrow.trident_channeling > 0 {
                        // `ThrownTrident.onHitEntity` post-attack effects
                        // (hurt succeeded): `channeling.json`. LIMIT: player
                        // victims only (the audited rows); mob victims take
                        // the trident damage without the bolt.
                        self.channeling_strike(target, &ctx.terrain);
                    }
                }
                if arrow.trident {
                    // `ThrownTrident.onHitEntity`: `dealtDamage` is set on
                    // any entity hit; the REVERSE deflection keeps the
                    // trident flying (no despawn). For a player victim the
                    // hit point is the clip entry through the target box
                    // inflated by the age margin (ported
                    // `getEntityHitResult`), which the return sound and
                    // the spectator drop key off.
                    arrow.dealt = true;
                    if let Some(pose) = self
                        .members
                        .get(&target)
                        .map(|m| m.pending.lock().unwrap().latest)
                    {
                        let m =
                            f64::from(0.0f32.max(0.3f32.min(((arrow.age as f32) - 2.0) / 20.0)));
                        let p = pose.state.position;
                        let box_ = (
                            [p[0] - 0.3 - m, p[1] - m, p[2] - 0.3 - m],
                            [p[0] + 0.3 + m, p[1] + 1.8 + m, p[2] + 0.3 + m],
                        );
                        let from = arrow.position;
                        let to = [
                            from[0] + arrow.velocity[0],
                            from[1] + arrow.velocity[1],
                            from[2] + arrow.velocity[2],
                        ];
                        if let Some(entry) = clip_entry(box_, from, to) {
                            arrow.position = entry;
                        }
                    }
                    let v = arrow.velocity;
                    arrow.velocity = [v[0] * -0.01, v[1] * -0.1, v[2] * -0.01];
                    self.sim.arrows.insert(id, arrow);
                    continue;
                }
                self.sim_despawn(id, arrow.viewers);
                continue;
            }
            if let Some((bp, probe)) = hit_block {
                arrow.position = probe;
                arrow.velocity = [0.; 3];
                arrow.stuck = true;
                arrow.stuck_pos = bp;
                // `AbstractArrow.onHitBlock`: `setInGround(true)`,
                // `shakeTime = 7`, position backed off 0.05 from the face.
                arrow.shake = 7;
                // `AbstractArrow.tickDespawn`: the 1200-tick in-ground count
                // starts at the landing tick, not at launch.
                arrow.despawn_at = now + Duration::from_secs(60);
                self.sim_sound_near(probe, "minecraft:entity.arrow.hit", 1.0);
                let (pitch, yaw) = dir_angles([0., 0., 1.]);
                let spawn = vec![pvp::spawn_entity(
                    id,
                    arrow_entity_type(arrow.payload),
                    arrow.position,
                    arrow.velocity,
                    pitch,
                    yaw,
                    arrow.shooter,
                )];
                let snap = EntitySnapshot {
                    position: arrow.position,
                    rotation: [0.; 2],
                    on_ground: true,
                    crouching: false,
                    sprinting: false,
                };
                let update = vec![
                    presence::position(id, snap),
                    pvp::velocity(id, arrow.velocity),
                    // `IN_GROUND` (index 10, BOOLEAN): `setInGround(true)`
                    // syncs to every tracked viewer.
                    pvp::entity_data_bool(id, 10, true),
                ];
                self.sim_sync_viewers(id, arrow.position, &mut arrow.viewers, &spawn, &update);
                self.sim.arrows.insert(id, arrow);
                continue;
            }
            for i in 0..3 {
                arrow.position[i] += arrow.velocity[i];
                arrow.velocity[i] *= 0.99;
            }
            arrow.velocity[1] -= 0.05;
            let (pitch, yaw) = dir_angles(arrow.velocity);
            let spawn = vec![pvp::spawn_entity(
                id,
                arrow_entity_type(arrow.payload),
                arrow.position,
                arrow.velocity,
                pitch,
                yaw,
                arrow.shooter,
            )];
            let snap = EntitySnapshot {
                position: arrow.position,
                rotation: [0.; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            };
            let update = vec![
                presence::position(id, snap),
                pvp::velocity(id, arrow.velocity),
            ];
            self.sim_sync_viewers(id, arrow.position, &mut arrow.viewers, &spawn, &update);
            self.sim.arrows.insert(id, arrow);
        }
    }

    /// `AbstractHurtingProjectile.tick`: constant-velocity flight (no gravity,
    /// no drag at `acceleration_power` 0) with 4 substeps; an entity hit deals
    /// damage + the kind's effect, a block hit despawns (the skull explodes on
    /// either). Mirrors the arrow substep/collision structure minus stick/pickup.
    fn sim_tick_hurting(&mut self, ctx: &WorldCtx, now: Instant) {
        let ids: Vec<i32> = self.sim.hurting.keys().copied().collect();
        for id in ids {
            let Some(mut proj) = self.sim.hurting.remove(&id) else {
                continue;
            };
            let shooter = proj.owner.unwrap_or(0);
            let mut hit_player = None;
            let mut hit_mob = None;
            let mut hit_block = None;
            let solid = |p: [f64; 3]| -> bool {
                let bp = [
                    p[0].floor() as i32,
                    p[1].floor() as i32,
                    p[2].floor() as i32,
                ];
                let mat = ctx.terrain.block(bp);
                let rel = [
                    p[0] - bp[0] as f64,
                    p[1] - bp[1] as f64,
                    p[2] - bp[2] as f64,
                ];
                mat.info().boxes.iter().any(|b| {
                    rel[0] >= b[0]
                        && rel[0] <= b[3]
                        && rel[1] >= b[1]
                        && rel[1] <= b[4]
                        && rel[2] >= b[2]
                        && rel[2] <= b[5]
                })
            };
            for step in 1..=4 {
                let frac = f64::from(step) / 4.0;
                let probe = [
                    proj.position[0] + proj.velocity[0] * frac,
                    proj.position[1] + proj.velocity[1] * frac,
                    proj.position[2] + proj.velocity[2] * frac,
                ];
                let found = self
                    .sim_find_arrow_target(shooter, probe)
                    .or_else(|| self.sim_find_mob_target(shooter, probe))
                    .filter(|&t| self.player_hit_by_projectile(t));
                if let Some(target) = found {
                    if self.members.contains_key(&target) {
                        hit_player = Some((target, probe));
                    } else {
                        hit_mob = Some((target, probe));
                    }
                    break;
                }
                if solid(probe) {
                    hit_block = Some(probe);
                    break;
                }
            }
            // `WitherSkull.onHit`: the radius-1 explosion lands on any hit
            // (`explode(..., 1.0F, false, MOB)` — it never destroys blocks).
            // Captures only Copy values so `proj` can still move in the
            // no-hit branch below.
            let is_skull = proj.kind == HurtingKind::WitherSkull;
            let explode = |this: &mut Self, at: [f64; 3], owner: Option<i32>| {
                if is_skull {
                    this.sim_explode_center(at, 1.0, false, ctx, now, None, owner.map(|o| (o, id)));
                }
            };
            if let Some((target, probe)) = hit_player {
                self.apply_hurting_projectile_hit(
                    proj.kind,
                    proj.owner,
                    id,
                    target,
                    probe,
                    proj.velocity,
                    now,
                );
                explode(self, probe, proj.owner);
                // `LlamaSpit.onHitEntity` never discards on an entity hit —
                // the spit keeps flying (no removal call in the override).
                if proj.kind != HurtingKind::LlamaSpit {
                    self.sim_despawn(id, proj.viewers);
                    continue;
                }
            }
            if let Some((target, probe)) = hit_mob {
                // `WitherSkull.onHitEntity` / `SmallFireball.onHit` on a
                // mob victim: the same attribution as the player path —
                // the owned shot carries its damage type with the owner
                // as causing, the unowned skull is plain `magic` — and
                // `resolveMobResponsibleForDamage` records the causing
                // mob as the kill credit. The non-player victim takes the
                // unscaled base (difficulty scaling is player-only).
                let skull = proj.kind == HurtingKind::WitherSkull;
                let spit = proj.kind == HurtingKind::LlamaSpit;
                let owned = proj.owner.is_some();
                // `LlamaSpit.onHitEntity`: an owner-less spit hurts nobody
                // (the owner check gates the whole branch).
                if !spit || owned {
                    let base = if skull {
                        8.0f32
                    } else if spit {
                        1.0
                    } else {
                        5.0
                    };
                    let dtype = crate::damage::id(if spit {
                        "minecraft:spit"
                    } else {
                        match (skull, owned) {
                            (true, true) => "wither_skull",
                            (true, false) => "magic",
                            (false, true) => "fireball",
                            (false, false) => "unattributed_fireball",
                        }
                    })
                    .unwrap_or(0);
                    let causing = if owned {
                        proj.owner.unwrap_or(0)
                    } else if skull {
                        0
                    } else {
                        id
                    };
                    let direct = if owned || !skull { id } else { 0 };
                    let h = (proj.velocity[0].powi(2) + proj.velocity[2].powi(2))
                        .sqrt()
                        .max(0.01);
                    let kb = [proj.velocity[0] / h * 0.4, 0.35, proj.velocity[2] / h * 0.4];
                    self.mob_hurt_attribution(target, base, kb, (dtype, causing, direct), now);
                }
                explode(self, probe, proj.owner);
                if !spit {
                    self.sim_despawn(id, proj.viewers);
                    continue;
                }
            }
            if let Some(probe) = hit_block {
                explode(self, probe, proj.owner);
                self.sim_despawn(id, proj.viewers);
                continue;
            }
            // No hit: advance one tick (constant velocity) and sync viewers.
            for i in 0..3 {
                proj.position[i] += proj.velocity[i];
            }
            if proj.kind == HurtingKind::LlamaSpit {
                // `LlamaSpit.tick`: after the move, drag 0.99 then gravity
                // 0.06 (`getDefaultGravity`). LIMIT: the water/no-air
                // discard checks are not modelled (the arena is dry).
                for v in &mut proj.velocity {
                    *v *= 0.99;
                }
                proj.velocity[1] -= 0.06;
            }
            let (pitch, yaw) = dir_angles(proj.velocity);
            let spawn = vec![pvp::spawn_entity(
                id,
                proj.kind.entity_type(),
                proj.position,
                proj.velocity,
                pitch,
                yaw,
                shooter,
            )];
            let snap = EntitySnapshot {
                position: proj.position,
                rotation: [0.; 2],
                on_ground: false,
                crouching: false,
                sprinting: false,
            };
            // `ServerEntity.sendChanges` syncs movement only when the
            // projectile needs it (deflection sets `needsSync`); a resting
            // projectile never emits SetEntityMotion.
            let moved = proj.velocity != proj.synced;
            proj.synced = proj.velocity;
            let mut update = vec![presence::position(id, snap)];
            if moved {
                update.push(pvp::velocity(id, proj.velocity));
            }
            self.sim_sync_viewers(id, proj.position, &mut proj.viewers, &spawn, &update);
            self.sim.hurting.insert(id, proj);
        }
    }

    /// `EvokerFangs.tick` (server): `--warmupDelayTicks`; once negative, at
    /// exactly −8 every `LivingEntity` in the bounding box (0.5×0.8)
    /// inflated by (0.2, 0, 0.2) takes `dealDamageTo`, entity event 4 goes
    /// out once, and `--lifeTicks < 0` discards.
    fn sim_tick_fangs(&mut self, now: Instant) {
        let ids: Vec<i32> = self.sim.fangs.keys().copied().collect();
        for id in ids {
            let Some(mut fangs) = self.sim.fangs.remove(&id) else {
                continue;
            };
            fangs.warmup -= 1;
            if fangs.warmup >= 0 {
                self.sim.fangs.insert(id, fangs);
                continue;
            }
            if fangs.warmup == -8 {
                let owner = fangs.owner;
                // The fangs' box inflated by (0.2, 0, 0.2): 0.25 + 0.2 half
                // extents horizontally, 0.8 tall from the spawn position.
                let x0 = fangs.position[0] - 0.45;
                let x1 = fangs.position[0] + 0.45;
                let z0 = fangs.position[2] - 0.45;
                let z1 = fangs.position[2] + 0.45;
                let y0 = fangs.position[1];
                let y1 = fangs.position[1] + 0.8;
                let players: Vec<i32> = self
                    .members
                    .iter()
                    .filter(|(pid, member)| {
                        let Some(game) = &member.game else {
                            return false;
                        };
                        {
                            let g = game.lock().unwrap();
                            // `dealDamageTo`: `isAlive && !isInvulnerable`
                            // — a creative player is never hit.
                            if g.dead || g.mode == 1 {
                                return false;
                            }
                        }
                        let pose = member.pending.lock().unwrap().latest;
                        if !pose.ready {
                            return false;
                        }
                        let p = pose.state.position;
                        p[0] + 0.35 >= x0
                            && p[0] - 0.35 <= x1
                            && p[2] + 0.35 >= z0
                            && p[2] - 0.35 <= z1
                            && p[1] <= y1
                            && p[1] + 1.8 >= y0
                            && Some(**pid) != owner
                    })
                    .map(|(&pid, _)| pid)
                    .collect();
                for pid in players {
                    self.apply_fangs_hit(fangs.owner, id, pid, now);
                }
                // LIMIT: a mob victim takes the unscaled base 6.0 through
                // the generic mob pipeline; no registered row asserts a
                // fangs hit on a mob (attribution unregistered).
                let mobs = self.sim_mobs_in_box([x0, y0, z0], [x1, y1, z1], owner);
                for mid in mobs {
                    self.mob_hurt(mid, 6.0, [0.; 3], now);
                }
            }
            if !fangs.sent_spike {
                let pkt = pvp::entity_event(id, 4);
                for v in &fangs.viewers {
                    self.critical(*v, gameplay::Delivery::packets(None, vec![pkt.clone()]));
                }
                fangs.sent_spike = true;
            }
            fangs.life -= 1;
            if fangs.life < 0 {
                self.sim_despawn(id, fangs.viewers);
                continue;
            }
            self.sim.fangs.insert(id, fangs);
        }
    }

    /// `Entity.canBeHitByProjectile` → `Player.isPickable`: a spectator is
    /// never hit by a projectile; every other entity is.
    fn player_hit_by_projectile(&self, target: i32) -> bool {
        self.members
            .get(&target)
            .and_then(|m| m.game.as_ref())
            .is_none_or(|g| g.lock().unwrap().mode != 3)
    }

    /// `ShulkerBullet.tick`: the homing `Target` must still be alive and
    /// (for a player) not a spectator.
    fn projectile_target_alive(&self, pid: i32) -> bool {
        self.members
            .get(&pid)
            .and_then(|m| m.game.as_ref())
            .is_some_and(|g| {
                let g = g.lock().unwrap();
                !g.dead && g.mode != 3
            })
    }

    /// `Projectile.canHitEntity`: no PvP or team filter — only
    /// `AbstractArrow.canHitEntity` consults `canHarmPlayer`. A spectator
    /// is not `isPickable`, so throwables pass through.
    fn sim_find_projectile_target(&self, shooter: i32, probe: [f64; 3]) -> Option<i32> {
        for (&pid, member) in &self.members {
            if pid == shooter {
                continue;
            }
            let Some(game) = &member.game else {
                continue;
            };
            let g = game.lock().unwrap();
            if g.dead || g.mode == 3 {
                continue;
            }
            drop(g);
            let pose = member.pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let h = if pose.state.crouching { 1.5 } else { 1.8 };
            let p = pose.state.position;
            if (probe[0] - p[0]).abs() <= 0.35
                && (probe[2] - p[2]).abs() <= 0.35
                && probe[1] >= p[1]
                && probe[1] <= p[1] + h
            {
                return Some(pid);
            }
        }
        None
    }

    fn sim_find_arrow_target(&self, shooter: i32, probe: [f64; 3]) -> Option<i32> {
        let team = |game: &gameplay::Shared| {
            game.lock()
                .unwrap()
                .team_cell
                .as_ref()
                .map(|c| c.team.load(Relaxed))
        };
        // Read lazily: only a geometric hit needs the owner's team.
        let mut owner: Option<Option<u64>> = None;
        for (&pid, member) in &self.members {
            if pid == shooter {
                continue;
            }
            let Some(game) = &member.game else {
                continue;
            };
            if game.lock().unwrap().dead {
                continue;
            }
            let pose = member.pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let h = if pose.state.crouching { 1.5 } else { 1.8 };
            let p = pose.state.position;
            if (probe[0] - p[0]).abs() <= 0.35
                && (probe[2] - p[2]).abs() <= 0.35
                && probe[1] >= p[1]
                && probe[1] <= p[1] + h
            {
                // `AbstractArrow.canHitEntity`: a player the owner cannot
                // harm (same team, no friendly fire) is not hit at all.
                let owner = *owner.get_or_insert_with(|| {
                    self.members
                        .get(&shooter)
                        .and_then(|m| m.game.as_ref())
                        .and_then(team)
                });
                if let Some(owner) = owner
                    && !crate::commands::scoreboard::word::can_harm(owner, team(game).unwrap_or(0))
                {
                    continue;
                }
                return Some(pid);
            }
        }
        None
    }

    /// `Player.aiStep` touch loop into `AbstractArrow.playerTouch`: a stuck
    /// arrow is taken by any player whose pickup query box covers it.
    /// `ThrownTrident.playerTouch` additionally gates by ownership
    /// (`ownedBy(player) || getOwner() == null`), so a bystanding player
    /// can never collect someone else's trident. `tryPickup` hands over
    /// `getPickupItem()` — the captured thrown stack for tridents, a plain
    /// arrow otherwise.
    fn sim_try_pickup_arrow(&self, arrow: &Arrow) -> Option<i32> {
        for (&pid, member) in &self.members {
            if arrow.trident && arrow.shooter != 0 && pid != arrow.shooter {
                continue;
            }
            let Some(game) = &member.game else {
                continue;
            };
            let pose = member.pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let p = pose.state.position;
            if (arrow.position[0] - p[0]).abs() > 1.2
                || (arrow.position[2] - p[2]).abs() > 1.2
                || arrow.position[1] < p[1] - 0.5
                || arrow.position[1] > p[1] + 2.1
            {
                continue;
            }
            let mut g = game.lock().unwrap();
            if g.dead
                || g.pending_block
                || !g.item_active
                || g.item_config.policy == gameplay::InventoryPolicy::ArenaKit
            {
                continue;
            }
            // `AbstractArrow.tryPickup` (CREATIVE_ONLY): only a player with
            // `hasInfiniteMaterials()` may take it; the rejection shakes the
            // arrow in vanilla (not modelled).
            if arrow.creative_only && g.mode != 1 {
                continue;
            }
            let held = if arrow.pickup_item != Item::Empty {
                arrow.pickup_item
            } else {
                Item::Arrow
            };
            if g.inventory.insert(held) == Item::Empty {
                return Some(pid);
            }
        }
        None
    }

    fn sim_tick_tnts(&mut self, ctx: &WorldCtx, now: Instant) {
        let ids: Vec<i32> = self.sim.tnts.keys().copied().collect();
        for id in ids {
            let Some(mut tnt) = self.sim.tnts.remove(&id) else {
                continue;
            };
            tnt.velocity[1] -= 0.04;
            let b = Aabb {
                min: [
                    tnt.position[0] - 0.49,
                    tnt.position[1],
                    tnt.position[2] - 0.49,
                ],
                max: [
                    tnt.position[0] + 0.49,
                    tnt.position[1] + 0.98,
                    tnt.position[2] + 0.49,
                ],
            };
            if let Some(res) = smolmc_world::collision::resolve_box(b, tnt.velocity, false, |p| {
                ctx.terrain.block(p)
            }) {
                for axis in 0..3 {
                    tnt.position[axis] += res.delta[axis];
                    if (res.delta[axis] - tnt.velocity[axis]).abs() > 1e-7 {
                        tnt.velocity[axis] = 0.;
                    }
                }
                if res.grounded {
                    tnt.velocity[0] *= 0.7;
                    tnt.velocity[2] *= 0.7;
                } else {
                    for v in &mut tnt.velocity {
                        *v *= 0.98;
                    }
                }
            }
            tnt.fuse -= 1;
            // `PrimedTnt.explode`: `tnt_explodes` gates the explosion; the
            // entity is discarded either way.
            if tnt.fuse <= 0 && !self.rules.bool(crate::gamerules::Rule::TntExplodes) {
                self.sim_despawn(id, tnt.viewers);
                continue;
            }
            if tnt.fuse <= 0 {
                if !self.sim_explode(tnt.position, id, tnt.owner, ctx, now) {
                    tnt.fuse = 1;
                    self.sim.tnts.insert(id, tnt);
                    continue;
                }
                self.sim_despawn(id, tnt.viewers);
                continue;
            }
            let snap = EntitySnapshot {
                position: tnt.position,
                rotation: [0.; 2],
                on_ground: tnt.velocity[1] == 0.,
                crouching: false,
                sprinting: false,
            };
            let spawn = vec![
                pvp::spawn_entity(id, pvp::ENTITY_TNT, tnt.position, tnt.velocity, 0, 0, 0),
                pvp::tnt_fuse(id, tnt.fuse),
            ];
            let update = vec![
                presence::position(id, snap),
                pvp::velocity(id, tnt.velocity),
                pvp::tnt_fuse(id, tnt.fuse),
            ];
            self.sim_sync_viewers(id, tnt.position, &mut tnt.viewers, &spawn, &update);
            self.sim.tnts.insert(id, tnt);
        }
    }

    fn sim_explode(
        &mut self,
        pos: [f64; 3],
        tnt_id: i32,
        owner: Option<i32>,
        ctx: &WorldCtx,
        now: Instant,
    ) -> bool {
        // `PrimedTnt.explode`: the centre is `getX(), getY(0.0625D),
        // getZ()` = feet + 0.98·0.0625 (`EntityTypes` TNT bounding box);
        // the attribution is the owner when present (`Explosion.
        // getIndirectSourceEntity`).
        let attribution = owner.map(|o| (o, tnt_id));
        self.sim_explode_center(
            // `PrimedTnt.explode` centres via `getY(0.0625D)` =
            // `position.y + (double) getBbHeight() * 0.0625` with the
            // `sized(0.98F, 0.98F)` box (PrimedTnt.java:135, Entity.java:4177)
            // — the float-fuzzy `f64::from(0.98_f32) * 0.0625` IS the
            // source value; the decimal shortcut `0.06125` differs by
            // 4.8e-10 and the edge_phys_blocks fuse rows pin it exactly.
            [pos[0], pos[1] + f64::from(0.98_f32) * 0.0625, pos[2]],
            4.0,
            true,
            ctx,
            now,
            None,
            attribution,
        )
    }

    /// `ServerExplosion.explode`. `break_blocks` is false for
    /// `BlockInteraction.KEEP` (a mob explosion without `mob_griefing`,
    /// `ServerLevel.explode` / `getDestroyType`): the block count is still
    /// reported, nothing is destroyed.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sim_explode_radius(
        &mut self,
        pos: [f64; 3],
        radius: f32,
        break_blocks: bool,
        ctx: &WorldCtx,
        now: Instant,
        dmg_type: Option<i32>,
        attribution: Option<(i32, i32)>,
    ) -> bool {
        // Entity explosions centre on the entity position: creeper blasts
        // use `getX/getY/getZ` verbatim (`Creeper.explodeCreeper` →
        // `ServerLevel.explode` builds `Vec3(x, y, z)`).
        self.sim_explode_center(pos, radius, break_blocks, ctx, now, dmg_type, attribution)
    }

    /// `ServerExplosion.explode` with an explicit centre (`RespawnAnchorBlock.
    /// explode` uses `Vec3.atCenterOf(pos)`); `dmg_type` overrides the
    /// explosion damage type (`None` with attribution keeps
    /// `damage_types.player_explosion`, without it `damage_types.explosion`);
    /// `attribution` is `(causing, direct)` (`Explosion.getIndirectSourceEntity`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sim_explode_center(
        &mut self,
        center: [f64; 3],
        radius: f32,
        break_blocks: bool,
        ctx: &WorldCtx,
        now: Instant,
        dmg_type: Option<i32>,
        attribution: Option<(i32, i32)>,
    ) -> bool {
        let cx = center[0].floor() as i32;
        let cy = center[1].floor() as i32;
        let cz = center[2].floor() as i32;
        let r_i = radius.ceil() as i32;
        let r_sq = (radius - 0.5).powi(2);
        let mut edits = Vec::new();
        let mut broken_mats = Vec::new();
        let mut chain_tnt = Vec::new();
        for dx in -r_i..=r_i {
            for dy in -r_i..=r_i {
                for dz in -r_i..=r_i {
                    if ((dx * dx + dy * dy + dz * dz) as f32) > r_sq {
                        continue;
                    }
                    let bp = [cx + dx, cy + dy, cz + dz];
                    if !ctx.terrain.base.bounds.contains(bp) {
                        continue;
                    }
                    let mat = ctx.terrain.block(bp);
                    if mat == Material::Air
                        || mat.info().hardness < 0.
                        || matches!(
                            mat.info().name,
                            "minecraft:obsidian" | "minecraft:netherite_block"
                        )
                        || ctx.chests.as_ref().is_some_and(|c| c.contains(bp))
                        || ctx.furnaces.as_ref().is_some_and(|f| f.contains(bp))
                    {
                        continue;
                    }
                    if mat == Material::Tnt {
                        chain_tnt.push(bp);
                    } else {
                        broken_mats.push((bp, mat));
                    }
                    edits.push((bp, Material::Air));
                    if mat.is_white_bed()
                        && let Some(off) = mat.white_bed_partner_offset()
                    {
                        let partner = [bp[0] + off[0], bp[1] + off[1], bp[2] + off[2]];
                        if ctx.terrain.base.bounds.contains(partner)
                            && ctx.terrain.block(partner).is_white_bed()
                        {
                            edits.push((partner, Material::Air));
                        }
                    } else if mat.is_oak_door() {
                        let dy = if mat.is_oak_door_lower() { 1 } else { -1 };
                        let partner = [bp[0], bp[1] + dy, bp[2]];
                        if ctx.terrain.base.bounds.contains(partner)
                            && ctx.terrain.block(partner).is_oak_door()
                        {
                            edits.push((partner, Material::Air));
                        }
                    }
                }
            }
        }
        let mut popped_drops = Vec::new();
        append_surrounding_updates(&ctx.terrain, &mut edits, &mut popped_drops, true);
        let crater_count = edits.len() as i32;
        if !break_blocks {
            edits.clear();
            broken_mats.clear();
            chain_tnt.clear();
            popped_drops.clear();
        }
        if !edits.is_empty()
            && let Err(smolmc_world::WorldError::Busy) = ctx
                .blocks
                .worlds
                .try_system_edit(ctx.blocks.handle, edits.clone())
        {
            return false;
        }
        for &(bp, mat) in &edits {
            if mat == Material::Air {
                self.sim.queue_gravity([bp[0], bp[1] + 1, bp[2]]);
            }
        }
        for (idx, bp) in chain_tnt.into_iter().enumerate() {
            let fuse = 15 + (idx as i32 * 3) % 11;
            self.sim_spawn_tnt(bp, fuse, true, None, now);
        }
        if ctx.item_config.policy != gameplay::InventoryPolicy::ArenaKit {
            let mut stacks: Vec<([i32; 3], Item)> = Vec::new();
            let push_drop = |stacks: &mut Vec<([i32; 3], Item)>, bp: [i32; 3], drop: Item| {
                if drop == Item::Empty {
                    return;
                }
                let max = drop.info().map_or(64, |i| i.max_count).min(64);
                let mut left = drop.count();
                for (_, existing) in stacks.iter_mut() {
                    if left == 0 {
                        break;
                    }
                    if existing.id() == drop.id() && existing.damage() == drop.damage() {
                        let space = max.saturating_sub(existing.count());
                        let add = left.min(space);
                        if add > 0 {
                            *existing = existing.with_count(existing.count() + add);
                            left -= add;
                        }
                    }
                }
                if left > 0 && stacks.len() < 64 {
                    stacks.push((bp, drop.with_count(left)));
                }
            };
            // `Block.popResource` drops nothing without `block_drops`.
            if !self.rules.bool(crate::gamerules::Rule::BlockDrops) {
                broken_mats.clear();
                popped_drops.clear();
            }
            for (bp, mat) in broken_mats {
                push_drop(&mut stacks, bp, items::explosion_loot(mat));
            }
            for (bp, drop) in popped_drops {
                push_drop(&mut stacks, bp, drop);
            }
            for (bp, stack) in stacks {
                let Some(res) = self.reserve_item(ctx.item_config) else {
                    break;
                };
                self.item_spawn(
                    stack,
                    [bp[0] as f64 + 0.5, bp[1] as f64 + 0.5, bp[2] as f64 + 0.5],
                    [0., 0.15, 0.],
                    Duration::from_millis(500),
                    res,
                );
            }
        }
        // `ServerLevel.tickChildren`/`EntityTickList.forEach`
        // (`ensureActiveIsNotIterated` swaps the maps): an entity added
        // DURING the pass is never visited by that in-flight pass. The
        // item-damage loop below therefore snapshots the item ids BEFORE
        // any damage pass can spawn drops — a charged-creeper head dropped
        // by the zombie's death inside this same explosion is not damaged
        // by it (the parity rows assert the head survives the blast).
        let item_ids: Vec<i32> = self.drops.entities.keys().copied().collect();
        let members: Vec<i32> = self.members.keys().copied().collect();
        for mid in members {
            let pose = self.members[&mid].pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let p = pose.state.position;
            // `ServerExplosion.hurtEntities`: the distance is feet to
            // centre (`entity.distanceToSqr(center)` on `position`).
            let dx = p[0] - center[0];
            let dy = p[1] - center[1];
            let dz = p[2] - center[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist <= 32.0 {
                let two_r = f64::from(radius) * 2.0;
                // `ExplosionDamageCalculator.getEntityDamageAmount`:
                // `pow = (1 − dist/(2r)) · exposure`,
                // `((pow² + pow)/2) · 7 · 2r + 1`, float-cast at the end.
                // LIMITS: exposure is 1.0 — no `getSeenPercent` ray-cast
                // (the flat open fixtures are fully exposed).
                let dmg = if dist <= two_r {
                    let pow = 1.0 - dist / two_r;
                    (((pow * pow + pow) / 2.0) * 7.0 * two_r + 1.0) as f32
                } else {
                    0.0
                };
                // Knockback model unchanged (not asserted by the parity
                // rows; the vanilla impulse from the eye position is a
                // known delta).
                let mut kb = if dist <= 8.0 && dist > 1e-6 {
                    let exposure = 1.0 - dist / 8.0;
                    Some([
                        dx / dist * exposure * 1.2,
                        (dy / dist * exposure * 0.8 + 0.4).min(1.2),
                        dz / dist * exposure * 1.2,
                    ])
                } else {
                    None
                };
                if dmg > 0.0 {
                    let mut kbv = kb.unwrap_or([0.0; 3]);
                    let blocked = self.apply_explosion_hit(
                        mid,
                        center,
                        dmg,
                        &mut kbv,
                        now,
                        dmg_type,
                        attribution,
                    );
                    if blocked {
                        kbv = [kbv[0] * 0.5, kbv[1] * 0.5, kbv[2] * 0.5];
                    }
                    kb = Some(kbv);
                }
                self.critical(
                    mid,
                    gameplay::Delivery::packets(
                        None,
                        vec![pvp::explode(center, radius, crater_count, kb)],
                    ),
                );
            }
        }
        // `ServerExplosion.hurtEntities` hurts every living entity with the
        // explosion's own `DamageSource` (`Explosion.getDefaultDamageSource`
        // → `damageSources.explosion(direct, indirect)`): mobs get the same
        // type the player loop picks (`dmg_type`, else `player_explosion`
        // with attribution, else `explosion`) and the `(causing, direct)`
        // pair — so `hurt_mob`'s death branch can reach
        // `Creeper.killedEntity` and the death message can name the cause.
        let mob_dtype = dmg_type.unwrap_or(if attribution.is_some() {
            crate::damage::id("minecraft:player_explosion").unwrap_or(0)
        } else {
            crate::damage::id("minecraft:explosion").unwrap_or(0)
        });
        let mob_ids: Vec<i32> = self.mobs.entities.keys().copied().collect();
        for mob_id in mob_ids {
            let Some(m) = self.mobs.entities.get(&mob_id) else {
                continue;
            };
            // `ArmorStand.ignoreExplosion`: an invisible stand ignores a
            // blocklike-affecting explosion.
            if m.kind == crate::replication::mobs::MobKind::ArmorStand && m.stand_invisible {
                continue;
            }
            let mp = m.position;
            let dx = mp[0] - center[0];
            let dy = mp[1] - center[1];
            let dz = mp[2] - center[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            let two_r = f64::from(radius) * 2.0;
            if dist <= two_r && dist > 1e-6 {
                let exposure = 1.0 - dist / two_r;
                let pow = exposure; // exposure 1.0 (LIMITS above)
                let dmg = (((pow * pow + pow) / 2.0) * 7.0 * two_r + 1.0) as f32;
                let kb = [
                    dx / dist * exposure * 1.2,
                    (dy / dist * exposure * 0.8 + 0.4).min(1.2),
                    dz / dist * exposure * 1.2,
                ];
                match attribution {
                    Some((cause, direct)) => {
                        self.mob_hurt_attribution(mob_id, dmg, kb, (mob_dtype, cause, direct), now);
                    }
                    None => {
                        self.mob_hurt(mob_id, dmg, kb, now);
                    }
                }
            }
        }
        // `ServerLevel.explode` hurts every entity in the box — item
        // entities included (`ItemEntity.hurtServer` subtracts the int
        // health 5 and discards at <= 0). LIMIT: no knockback (items are
        // not `LivingEntity`), exposure 1.0 as above. `item_ids` was
        // snapshotted before the damage passes (forEach invariant above).
        for item_id in item_ids {
            let Some(it) = self.drops.entities.get(&item_id) else {
                continue;
            };
            let ip = it.position;
            let dx = ip[0] - center[0];
            let dy = ip[1] - center[1];
            let dz = ip[2] - center[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            let two_r = f64::from(radius) * 2.0;
            if dist > two_r {
                continue;
            }
            let pow = 1.0 - dist / two_r;
            let dmg = (((pow * pow + pow) / 2.0) * 7.0 * two_r + 1.0) as f32;
            self.item_hurt(item_id, dmg, "minecraft:explosion");
        }
        true
    }

    /// `EndCrystal.hurtServer` explosion: `level.explode(this,
    /// damageSources().explosion(this, source.getEntity()), null, x, y, z,
    /// 6.0F, false, BLOCK)`. Damage uses the default calculator
    /// (`getEntityDamageAmount`, feet distance, exposure 1.0) and the
    /// ClientboundExplodePacket knockback is `ServerExplosion.hurtEntities`'
    /// `normalize(eye − center) × (1 − dist/2r) × exposure`. LIMIT: no block
    /// destruction — the parity rows assert the packet, DamageEvent and
    /// health, not terrain.
    pub(super) fn sim_crystal_explode(
        &mut self,
        attacker: i32,
        crystal: i32,
        center: [f64; 3],
        now: Instant,
    ) {
        let radius = 6.0f32;
        let two_r = f64::from(radius) * 2.0;
        let attribution = Some((attacker, crystal));
        let members: Vec<i32> = self.members.keys().copied().collect();
        for mid in members {
            let pose = self.members[&mid].pending.lock().unwrap().latest;
            if !pose.ready {
                continue;
            }
            let p = pose.state.position;
            let dx = p[0] - center[0];
            let dy = p[1] - center[1];
            let dz = p[2] - center[2];
            let dist = (dx * dx + dy * dy + dz * dz).sqrt();
            if dist > two_r || dist > 32.0 {
                continue;
            }
            // `ExplosionDamageCalculator.getEntityDamageAmount` (exposure 1.0).
            let pow = 1.0 - dist / two_r;
            let dmg = (((pow * pow + pow) / 2.0) * 7.0 * two_r + 1.0) as f32;
            // `ServerExplosion.hurtEntities` knockback: eye direction × power.
            let eye = [
                p[0],
                p[1] + f64::from(if pose.state.crouching {
                    1.27f32
                } else {
                    1.62f32
                }),
                p[2],
            ];
            let ex = eye[0] - center[0];
            let ey = eye[1] - center[1];
            let ez = eye[2] - center[2];
            let elen = (ex * ex + ey * ey + ez * ez).sqrt();
            let power = (1.0 - dist / two_r) * 1.0; // exposure × multiplier × (1 − resistance)
            let kb = if elen > 1e-9 {
                [ex / elen * power, ey / elen * power, ez / elen * power]
            } else {
                [0.0; 3]
            };
            if dmg > 0.0 {
                let mut kbv = kb;
                self.apply_explosion_hit(mid, center, dmg, &mut kbv, now, None, attribution);
            }
            self.critical(
                mid,
                gameplay::Delivery::packets(None, vec![pvp::explode(center, radius, 0, Some(kb))]),
            );
        }
    }
}

fn append_surrounding_updates(
    terrain: &TerrainSnapshot,
    edits: &mut Vec<([i32; 3], Material)>,
    popped_drops: &mut Vec<([i32; 3], Item)>,
    pop_attached: bool,
) {
    if pop_attached {
        let initial_air: Vec<[i32; 3]> = edits
            .iter()
            .filter_map(|&(pos, mat)| (mat == Material::Air).then_some(pos))
            .collect();
        for pos in initial_air {
            for offset in [
                [0, 1, 0],
                [0, -1, 0],
                [0, 0, -1],
                [0, 0, 1],
                [-1, 0, 0],
                [1, 0, 0],
            ] {
                let adj = [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]];
                if !terrain.base.bounds.contains(adj) || edits.iter().any(|&(p, _)| p == adj) {
                    continue;
                }
                let adj_mat = terrain.block(adj);
                if adj_mat.attached_offset().is_some_and(|back| {
                    [adj[0] + back[0], adj[1] + back[1], adj[2] + back[2]] == pos
                }) {
                    edits.push((adj, Material::Air));
                    let drop_item = match adj_mat {
                        m if m.is_lantern() => Item::Lantern,
                        m if m.is_ladder() => Item::Ladder,
                        _ => Item::Torch,
                    };
                    popped_drops.push((adj, drop_item));
                }
            }
            let above = [pos[0], pos[1] + 1, pos[2]];
            if terrain.base.bounds.contains(above)
                && !edits.iter().any(|&(p, _)| p == above)
                && terrain.block(above).is_oak_door_lower()
            {
                edits.push((above, Material::Air));
                let above2 = [above[0], above[1] + 1, above[2]];
                if terrain.base.bounds.contains(above2)
                    && !edits.iter().any(|&(p, _)| p == above2)
                    && terrain.block(above2).is_oak_door()
                {
                    edits.push((above2, Material::Air));
                }
                popped_drops.push((above, Item::OakDoor));
            }
        }
    }
    let base_edits = edits.clone();
    for &(ep, _) in &base_edits {
        for offset in [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]] {
            let adj = [ep[0] + offset[0], ep[1] + offset[1], ep[2] + offset[2]];
            if terrain.base.bounds.contains(adj)
                && terrain.block(adj).is_oak_fence()
                && !base_edits.iter().any(|&(p, _)| p == adj)
            {
                edits.push((adj, super::combat::fence_for(terrain, adj, &base_edits)));
            }
        }
    }
    edits.sort_unstable_by_key(|e| e.0);
    edits.dedup_by_key(|e| e.0);
}

// ---------------------------------------------------------------- splash AABB

/// `getEntitiesOfClass(LivingEntity.class, …)` + `isAffectedByPotions`:
/// mobs are splash/lingering-potion victims — the vehicles and
/// `BlockAttachedEntity` kinds are not `LivingEntity` at all,
/// `ArmorStand.isAffectedByPotions` is false (ArmorStand.java:637), and
/// dead/dying entities are out (`LivingEntity.isAffectedByPotions` =
/// `!isDeadOrDying`; LivingEntity.java:3988 + :1245).
fn splash_mob_affected(kind: crate::replication::mobs::MobKind, health: f32, dying: bool) -> bool {
    kind != crate::replication::mobs::MobKind::ArmorStand
        && !kind.is_vehicle()
        && !kind.is_hanging()
        && !dying
        && health > 0.0
}

/// `EntityDimensions.makeBoundingBox` for a standing player at `feet`
/// (0.6 wide, 1.8 tall — the f32-rounded widths the ported geometry uses).
fn splash_player_box(feet: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let half = (0.6f32 / 2.0f32) as f64;
    let height = 1.8f32 as f64;
    (
        [feet[0] - half, feet[1], feet[2] - half],
        [feet[0] + half, feet[1] + height, feet[2] + half],
    )
}

/// `AABB.inflate`.
fn splash_inflate(b: ([f64; 3], [f64; 3]), x: f64, y: f64, z: f64) -> ([f64; 3], [f64; 3]) {
    (
        [b.0[0] - x, b.0[1] - y, b.0[2] - z],
        [b.1[0] + x, b.1[1] + y, b.1[2] + z],
    )
}

/// `AABB.intersects` (strict).
fn splash_intersects(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])) -> bool {
    a.0[0] < b.1[0]
        && a.1[0] > b.0[0]
        && a.0[1] < b.1[1]
        && a.1[1] > b.0[1]
        && a.0[2] < b.1[2]
        && a.1[2] > b.0[2]
}

/// `AABB.distanceToSqr(AABB)`.
fn splash_box_dist_sq(a: ([f64; 3], [f64; 3]), b: ([f64; 3], [f64; 3])) -> f64 {
    let gap = |i: usize| (a.0[i] - b.1[i]).max(b.0[i] - a.1[i]).max(0.0);
    let (x, y, z) = (gap(0), gap(1), gap(2));
    x * x + y * y + z * z
}

/// Entry point of the segment `from -> to` through box `b` (slab method);
/// `None` when the segment misses.
fn splash_ray_entry(from: [f64; 3], to: [f64; 3], b: ([f64; 3], [f64; 3])) -> Option<[f64; 3]> {
    let mut tmin = 0.0f64;
    let mut tmax = 1.0f64;
    for i in 0..3 {
        let d = to[i] - from[i];
        if d.abs() < 1e-12 {
            if from[i] < b.0[i] || from[i] > b.1[i] {
                return None;
            }
        } else {
            let mut t1 = (b.0[i] - from[i]) / d;
            let mut t2 = (b.1[i] - from[i]) / d;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some([
        from[0] + (to[0] - from[0]) * tmin,
        from[1] + (to[1] - from[1]) * tmin,
        from[2] + (to[2] - from[2]) * tmin,
    ])
}

/// EXT-6a site witnesses (F13 pilot): the fork consult inside
/// `sim_tick_experience_orbs` — replacement application, inactive
/// byte-identity, Decline fallback and payload-validation fallback —
/// driven synchronously through the real pass (no async waits).
///
/// VANILLA (analogue): `ExperienceOrb.tick` (`unz/net/minecraft/world/
/// entity/ExperienceOrb.java:107`) — age increments per tick, LIFETIME
/// 6000 discards (:34), gravity 0.03 (`getDefaultGravity` :102),
/// air drag 0.98 (`getAirDrag` :162), `followNearbyPlayer` attraction
/// within 8 blocks (:166). The fork seam REPLACES that computation
/// only behind [`crate::extensions::CAP_FORK_F13`]; the inactive path is
/// pinned by the parity tests (`entities/lifecycle_deep.rs`
/// `experience_orb_discards_after_6000_ticks_when_not_approached` and
/// the orb rows of the known-28 set), which stay green with no
/// registration.
#[cfg(test)]
mod ext6a_site_tests {
    use super::*;
    use crate::extensions::{
        CAP_FORK_F13, ExtensionManifest, ForkAuditOutcome, ForkDecision, ForkPayload, ForkProvider,
        OrbInput, OrbUpdate,
    };
    use smolmc_world::{BuiltinPreset, WorldProfile, collision::TerrainSnapshot, generate_world};
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::AtomicU64;

    /// Configurable F13 probe: records every consult's batch and returns
    /// the configured decision (Replace(updates) / Decline).
    struct ForkProbe {
        manifest: ExtensionManifest,
        calls: AtomicU64,
        batches: StdMutex<Vec<Vec<OrbInput>>>,
        updates: StdMutex<Vec<OrbUpdate>>,
        decline: AtomicU64,
    }
    impl ForkProbe {
        fn new(name: &str, capabilities: u32) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                calls: AtomicU64::new(0),
                batches: StdMutex::new(Vec::new()),
                updates: StdMutex::new(Vec::new()),
                decline: AtomicU64::new(0),
            })
        }
        fn set_updates(&self, updates: Vec<OrbUpdate>) {
            *self.updates.lock().unwrap() = updates;
        }
        fn set_decline(&self) {
            self.decline.store(1, std::sync::atomic::Ordering::Relaxed);
        }
        fn calls(&self) -> u64 {
            self.calls.load(std::sync::atomic::Ordering::Relaxed)
        }
    }
    impl ForkProvider for ForkProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn fork(&self, ctx: &ForkContext<'_>) -> ForkDecision<'_> {
            self.calls
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            self.batches.lock().unwrap().push(ctx.orbs.to_vec());
            if self.decline.load(std::sync::atomic::Ordering::Relaxed) != 0 {
                return ForkDecision::Decline {
                    reason: "site probe decline",
                };
            }
            ForkDecision::Replace(ForkPayload::OrbUpdates {
                updates: self.updates.lock().unwrap().clone(),
            })
        }
    }

    /// The synchronous pass fixture: one flat world, one joined member
    /// with live gameplay state (the `world_ctx` precondition), and the
    /// `Arc<Metrics>` whose fork registry the site consults. Mirrors the
    /// `combat/fluid_tests.rs` construction precedent.
    struct Site {
        index: InstanceDir,
        metrics: Arc<Metrics>,
        _inbox: crate::replication::Inbox,
    }
    impl Site {
        fn new() -> Self {
            let (base, _) = generate_world(BuiltinPreset::Flat, 0).unwrap();
            let now = Instant::now();
            let spawn = [8.5, 64.0, 8.5];
            let service = crate::Service::with_terrain_instances(
                1,
                WorldProfile::builder(),
                base.clone(),
                spawn,
            )
            .unwrap();
            let handle = service.default_world().unwrap();
            let membership = service.worlds.attach(1, handle).unwrap();
            let mut state = gameplay::State::new(now, spawn);
            state.terrain = Some(TerrainSnapshot {
                base,
                overlay: membership.terrain.borrow().clone(),
            });
            state.blocks = Some(gameplay::BlockOwner {
                terrain: membership.terrain.clone(),
                worlds: service.worlds.clone(),
                handle,
            });
            let game: gameplay::Shared = Arc::new(SlotMutex::new(state));
            let metrics = Arc::new(Metrics::default());
            let mut index = InstanceDir::new(Arc::clone(&metrics));
            let mut view = smolmc_world::ChunkView::default();
            while let Some(chunk) = view.next_missing() {
                assert!(view.insert(chunk));
            }
            let pose = EntitySnapshot {
                position: [9.5, 64., 8.5],
                rotation: [0.; 2],
                on_ground: true,
                crouching: false,
                sprinting: false,
            };
            let ingress = pending(Replica {
                state: pose,
                view,
                ready: true,
                version: 0,
                at: now,
            });
            let inbox = index
                .join_with_game(
                    1,
                    1,
                    Arc::new(Profile {
                        uuid: [1; 16],
                        name: "OrbSite".into(),
                        properties: Vec::new(),
                    }),
                    ingress,
                    Some(game),
                )
                .unwrap();
            Self {
                index,
                metrics,
                _inbox: inbox,
            }
        }
        fn spawn_orb(&mut self, pos: [f64; 3]) -> i32 {
            let before: Vec<i32> = self.index.sim.orbs.keys().copied().collect();
            assert!(
                self.index
                    .sim_spawn_experience_orb(pos, 5, 1, 0, false, None)
            );
            let after: Vec<i32> = self.index.sim.orbs.keys().copied().collect();
            after.into_iter().find(|id| !before.contains(id)).unwrap()
        }
        fn tick(&mut self) {
            let ctx = self.index.world_ctx().unwrap();
            self.index.sim_tick_experience_orbs(&ctx, Instant::now());
        }
        fn orb(&self, id: i32) -> ExperienceOrbSim {
            self.index.sim.orbs.get(&id).cloned().unwrap()
        }
        fn diagnostics(&self) -> crate::extensions::ForkDiagnostics {
            self.metrics.forks.diagnostics()
        }
    }

    /// W1 — orb replacement applied with counter/audit exactness. Three
    /// orbs: the first gets a full replacement (position/velocity/lifetime
    /// land exactly; no drag/gravity/attraction runs on it), the second
    /// has no update (vanilla physics still runs — positive trigger that
    /// the replacement is per-orb), the third is `collected` (discarded
    /// through the despawn path). The consult snapshot is the pre-tick
    /// batch in id order.
    /// DETECTS: replacement silently skipped, drag applied to replaced
    /// orbs, per-orb updates leaking into the vanilla path, wrong counter
    /// attribution.
    #[test]
    fn ext6a_w1_orb_replacement_applied_with_counter_and_audit_exactness() {
        let mut site = Site::new();
        let a = site.spawn_orb([8.5, 70., 8.5]);
        let b = site.spawn_orb([12.5, 70., 8.5]);
        let c = site.spawn_orb([16.5, 70., 8.5]);
        let probe = ForkProbe::new("w1", CAP_FORK_F13);
        probe.set_updates(vec![
            OrbUpdate {
                id: a,
                position: [100., 70., 100.],
                velocity: [1., 2., 3.],
                lifetime: 42,
                collected: false,
            },
            OrbUpdate {
                id: c,
                position: [0.; 3],
                velocity: [0.; 3],
                lifetime: 0,
                collected: true,
            },
        ]);
        site.metrics
            .forks
            .register(
                ExtensionManifest {
                    name: "w1".into(),
                    version: "1".into(),
                    capabilities: CAP_FORK_F13,
                },
                Arc::clone(&probe) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        site.tick();
        // Orb a: the provider's values land exactly (no 0.98 drag, no
        // 0.03 gravity, no attraction — the replaced computation never
        // ran); `lifetime` replaced `age` with NO engine increment.
        let orb_a = site.orb(a);
        assert_eq!(orb_a.position, [100., 70., 100.]);
        assert_eq!(orb_a.velocity, [1., 2., 3.]);
        assert_eq!(orb_a.age, 42);
        assert_eq!(orb_a.tick_count, 1, "commonTick bookkeeping still runs");
        // Orb b: no update → vanilla physics ran (positive trigger).
        let orb_b = site.orb(b);
        assert_eq!(orb_b.age, 1);
        assert!(
            orb_b.velocity[1] < -0.03,
            "vanilla gravity+attraction ran on the un-replaced orb: {:?}",
            orb_b.velocity
        );
        // Orb c: collected → discarded through the despawn path.
        assert!(
            !site.index.sim.orbs.contains_key(&c),
            "collected=true discards the orb this tick"
        );
        // Counter/audit exactness: ONE consult per pass, one Replaced
        // entry carrying the payload size; the snapshot was the pre-tick
        // batch (ages 0) in id order.
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.counters.replaced, 1);
        assert_eq!(diagnostics.counters.declined, 0);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(diagnostics.audit[0].sequence, 1);
        assert_eq!(diagnostics.audit[0].provider, 1);
        assert_eq!(diagnostics.audit[0].fork, 13);
        assert_eq!(
            diagnostics.audit[0].outcome,
            ForkAuditOutcome::Replaced { entries: 2 }
        );
        assert_eq!(probe.calls(), 1);
        let batch = probe.batches.lock().unwrap().clone();
        assert_eq!(batch.len(), 1);
        assert_eq!(
            batch[0].iter().map(|o| o.id).collect::<Vec<_>>(),
            vec![a, b, c],
            "the snapshot is the pre-tick batch in id order"
        );
        assert!(batch[0].iter().all(|o| o.lifetime == 0));
        assert_eq!(batch[0][0].position, [8.5, 70., 8.5]);
    }

    /// W2 — inactive byte-identity: with NO registration the pass is the
    /// vanilla computation (exact integers + the exact trajectory), and
    /// the registry stays at the disabled identity (all-zero counters).
    /// The parity oracle for this path is the existing orb test
    /// (`lifecycle_deep.rs:605`), which stays green in the full suite.
    #[test]
    fn ext6a_w2_inactive_registry_runs_the_vanilla_computation() {
        let mut site = Site::new();
        let orb = site.spawn_orb([8.5, 70., 8.5]);
        for _ in 0..5 {
            site.tick();
        }
        let final_state = site.orb(orb);
        // Exact vanilla increments: age 0→5, tick_count 0→5 (no fork ran).
        assert_eq!(final_state.age, 5);
        assert_eq!(final_state.tick_count, 5);
        // Positive trigger: the physics actually ran (free fall from y=70:
        // after 5 ticks the orb is strictly lower and moving down).
        assert!(
            final_state.position[1] < 70.0 && final_state.velocity[1] < 0.0,
            "vanilla gravity ran: pos={:?} vel={:?}",
            final_state.position,
            final_state.velocity
        );
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters, Default::default());
        assert!(diagnostics.audit.is_empty());
        assert!(diagnostics.lifecycle.is_empty());
    }

    /// W3 — Decline fallback + byte-identity: a registered provider that
    /// Declines runs the vanilla computation; the trajectory is EXACTLY
    /// the unregistered baseline (same bits, same order) while the
    /// counters/audit record the decline.
    #[test]
    fn ext6a_w3_decline_falls_back_to_a_byte_identical_vanilla_run() {
        let mut site = Site::new();
        // Baseline: unregistered run (the W2 trajectory, 5 ticks).
        let baseline_id = site.spawn_orb([8.5, 70., 8.5]);
        for _ in 0..5 {
            site.tick();
        }
        let baseline = site.orb(baseline_id);
        // Registered Decline run: a fresh orb at the same spawn must
        // reproduce the baseline bits exactly.
        let probe = ForkProbe::new("w3", CAP_FORK_F13);
        probe.set_decline();
        site.metrics
            .forks
            .register(
                ExtensionManifest {
                    name: "w3".into(),
                    version: "1".into(),
                    capabilities: CAP_FORK_F13,
                },
                Arc::clone(&probe) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        let orb = site.spawn_orb([8.5, 70., 8.5]);
        for _ in 0..5 {
            site.tick();
        }
        let declined = site.orb(orb);
        assert_eq!(declined.position, baseline.position);
        assert_eq!(declined.velocity, baseline.velocity);
        assert_eq!(declined.age, baseline.age);
        assert_eq!(declined.tick_count, baseline.tick_count);
        assert_eq!(probe.calls(), 5, "one consult per pass");
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.consulted, 5);
        assert_eq!(diagnostics.counters.declined, 5);
        assert_eq!(diagnostics.counters.replaced, 0);
        assert!(
            diagnostics
                .audit
                .iter()
                .all(|e| e.outcome == ForkAuditOutcome::Declined
                    && e.detail == "site probe decline"
                    && e.fork == 13)
        );
        assert_eq!(diagnostics.audit.len(), 5);
        // Positive trigger that the Decline payload never touched ANY orb
        // in the batch: the pre-existing elder orb kept the vanilla
        // trajectory (5 + 5 ticks of age, never zero-replaced). A Decline
        // that secretly replaces (N5 mutation) lands here.
        let elder = site.orb(baseline_id);
        assert_eq!(
            elder.age, 10,
            "the elder orb aged vanilla through the decline phase"
        );
        assert!(elder.position != [0.; 3], "no orb was zero-replaced");
    }

    /// W6 (site half) — payload validation fails closed: a NaN velocity
    /// in the payload is declined at the boundary and the orb runs the
    /// vanilla computation. A co-spawned control orb (no update targets
    /// it) pins the exact vanilla continuation in the same passes: the
    /// declined orb's state must be bit-identical to the control's.
    #[test]
    fn ext6a_w6_invalid_payload_falls_back_to_vanilla() {
        let mut site = Site::new();
        let orb_id = site.spawn_orb([8.5, 70., 8.5]);
        let control = site.spawn_orb([8.5, 70., 8.5]);
        for _ in 0..3 {
            site.tick();
        }
        let probe = ForkProbe::new("w6", CAP_FORK_F13);
        probe.set_updates(vec![OrbUpdate {
            id: orb_id,
            position: [0.; 3],
            velocity: [f64::NAN, 0., 0.],
            lifetime: 0,
            collected: false,
        }]);
        site.metrics
            .forks
            .register(
                ExtensionManifest {
                    name: "w6".into(),
                    version: "1".into(),
                    capabilities: CAP_FORK_F13,
                },
                Arc::clone(&probe) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        site.tick();
        let orb = site.orb(orb_id);
        let control_state = site.orb(control);
        // The declined payload never touched the trajectory: the vanilla
        // computation continued (exact bits vs the in-fixture control).
        assert_eq!(orb.position, control_state.position);
        assert_eq!(orb.velocity, control_state.velocity);
        assert_eq!(orb.age, control_state.age);
        assert_eq!(orb.age, 4);
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.declined, 1);
        assert_eq!(diagnostics.counters.replaced, 0);
        assert_eq!(diagnostics.counters.consulted, 1);
        assert_eq!(diagnostics.audit[0].outcome, ForkAuditOutcome::Declined);
        assert_eq!(
            diagnostics.audit[0].detail,
            "payload oversized or non-finite"
        );
    }

    /// W5 (site half) — first-wins + unregister promotion: the first F13
    /// registrant serves; the shadowed second never runs and is not
    /// re-audited per consult; after unregistering the first, the second
    /// becomes effective on the next pass (deterministic promotion).
    #[test]
    fn ext6a_w5_first_wins_and_unregister_promotion() {
        let mut site = Site::new();
        let orb = site.spawn_orb([8.5, 70., 8.5]);
        let first = ForkProbe::new("first", CAP_FORK_F13);
        let second = ForkProbe::new("second", CAP_FORK_F13);
        first.set_updates(vec![OrbUpdate {
            id: orb,
            position: [200., 80., 200.],
            velocity: [0.; 3],
            lifetime: 11,
            collected: false,
        }]);
        second.set_updates(vec![OrbUpdate {
            id: orb,
            position: [300., 90., 300.],
            velocity: [0.; 3],
            lifetime: 22,
            collected: false,
        }]);
        let id1 = site
            .metrics
            .forks
            .register(
                ExtensionManifest {
                    name: "first".into(),
                    version: "1".into(),
                    capabilities: CAP_FORK_F13,
                },
                Arc::clone(&first) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        let id2 = site
            .metrics
            .forks
            .register(
                ExtensionManifest {
                    name: "second".into(),
                    version: "1".into(),
                    capabilities: CAP_FORK_F13,
                },
                Arc::clone(&second) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        site.tick();
        let state = site.orb(orb);
        assert_eq!(state.position, [200., 80., 200.]);
        assert_eq!(state.age, 11);
        assert_eq!(first.calls(), 1);
        assert_eq!(second.calls(), 0, "the shadowed claimant never runs");
        assert_eq!(site.diagnostics().counters.conflicts, 1);
        // The ring holds the one Conflict (registration) + the Replaced
        // (consult) — the conflict is never re-audited per consult.
        let audit = site.diagnostics().audit;
        assert_eq!(audit.len(), 2);
        assert_eq!(audit[0].outcome, ForkAuditOutcome::Conflict);
        assert_eq!(audit[1].outcome, ForkAuditOutcome::Replaced { entries: 1 });
        // Promotion: unregister the first; the second serves next pass.
        site.metrics.forks.unregister(id1).unwrap();
        // Negative with positive trigger: unknown id errors, no new event.
        assert_eq!(
            site.metrics
                .forks
                .unregister(crate::extensions::ExtensionId(u64::MAX)),
            Err(crate::extensions::ExtensionError::UnknownExtension)
        );
        site.tick();
        let state = site.orb(orb);
        assert_eq!(state.position, [300., 90., 300.]);
        assert_eq!(state.age, 22);
        assert_eq!(second.calls(), 1, "the promoted claimant now serves");
        // Revoking the second returns the site to the vanilla computation.
        site.metrics.forks.unregister(id2).unwrap();
        site.tick();
        let state = site.orb(orb);
        assert!(
            state.position != [300., 90., 300.],
            "vanilla ran after full revocation"
        );
        assert!(state.velocity[1] < 0.0);
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.providers, 0);
        assert_eq!(diagnostics.counters.replaced, 2);
        assert_eq!(
            diagnostics.counters.consulted, 2,
            "the empty-registry pass after full revocation consults nothing"
        );
        assert_eq!(
            diagnostics.lifecycle,
            vec![
                crate::extensions::LifecycleEvent {
                    seq: 1,
                    action: crate::extensions::LifecycleAction::Registered,
                    id: id1.0,
                    name: "first".into(),
                },
                crate::extensions::LifecycleEvent {
                    seq: 2,
                    action: crate::extensions::LifecycleAction::Registered,
                    id: id2.0,
                    name: "second".into(),
                },
                crate::extensions::LifecycleEvent {
                    seq: 3,
                    action: crate::extensions::LifecycleAction::Revoked,
                    id: id1.0,
                    name: "first".into(),
                },
                crate::extensions::LifecycleEvent {
                    seq: 4,
                    action: crate::extensions::LifecycleAction::Revoked,
                    id: id2.0,
                    name: "second".into(),
                },
            ]
        );
    }

    /// W7 (site half) — zero-resource + disabled identity: with a provider
    /// registered and firing, the instance adds no tasks/timers (the
    /// facade half — `world_resources` — is pinned in `worlds.rs::
    /// ext6a_tests`), and a capability-less registration never consults
    /// (the skip is audited once per pass, vanilla runs).
    #[test]
    fn ext6a_w7_capability_skip_at_the_site_leaves_vanilla_untouched() {
        let mut site = Site::new();
        let orb = site.spawn_orb([8.5, 70., 8.5]);
        let probe = ForkProbe::new("w7", 0);
        probe.set_updates(vec![OrbUpdate {
            id: orb,
            position: [999.; 3],
            velocity: [9.; 3],
            lifetime: 500,
            collected: false,
        }]);
        site.metrics
            .forks
            .register(
                ExtensionManifest {
                    name: "w7".into(),
                    version: "1".into(),
                    capabilities: 0,
                },
                Arc::clone(&probe) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        site.tick();
        assert_eq!(probe.calls(), 0, "the ungranted provider never runs");
        let state = site.orb(orb);
        assert_eq!(state.age, 1);
        assert!(state.position[1] < 70.0, "vanilla physics ran");
        let diagnostics = site.diagnostics();
        assert_eq!(diagnostics.counters.capability_skipped, 1);
        assert_eq!(diagnostics.counters.consulted, 0);
        assert_eq!(diagnostics.audit.len(), 1);
        assert_eq!(
            diagnostics.audit[0].outcome,
            ForkAuditOutcome::CapabilitySkipped
        );
    }
}
