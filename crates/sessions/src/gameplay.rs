//! Optional arena combat/inventory. Mutations are serialized by the directory;
//! shared state locks are per session and never cover IO or Java callbacks.
use smolmc_protocol_777::{presence::EntitySnapshot, pvp::Item};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::Instant;
pub type Shared = Arc<Mutex<State>>;
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InventoryPolicy {
    #[default]
    ArenaKit,
    ItemsKeep,
    ItemsClear,
}
#[derive(Clone, Copy, Debug)]
pub struct ItemConfig {
    pub policy: InventoryPolicy,
    pub per_world: usize,
    pub shared: usize,
}
impl Default for ItemConfig {
    fn default() -> Self {
        Self {
            policy: InventoryPolicy::ArenaKit,
            per_world: 1024,
            shared: 8192,
        }
    }
}
/// `DamageSource`: type, causing and direct entity (0 = none).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HitSource {
    pub damage_type: i32,
    pub causing: i32,
    pub direct: i32,
    /// The causing entity is a player (`resolvePlayerResponsibleForDamage`).
    pub by_player: bool,
    /// The causing entity is living (`shouldEnterCombat`, `lastHurtByMob`).
    pub living: bool,
}
impl HitSource {
    pub fn environment(damage_type: i32) -> Self {
        Self {
            damage_type,
            ..Self::default()
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct DamageTypes {
    pub player_attack: i32,
    pub fall: i32,
    pub arrow: i32,
    pub explosion: i32,
    /// `minecraft:player_explosion` (`DamageSources.explosion`: chosen when
    /// the direct and causing entities are both non-null — creeper blasts
    /// and player-owned TNT).
    pub player_explosion: i32,
    /// `minecraft:bad_respawn_point` (`RespawnAnchorBlock.explode`,
    /// `damageSources().badRespawnPointExplosion`).
    pub bad_respawn_point: i32,
    pub starve: i32,
    pub drown: i32,
    pub in_fire: i32,
    pub on_fire: i32,
    pub lava: i32,
    pub magic: i32,
    pub wither: i32,
    pub mob_attack: i32,
    pub thrown: i32,
    /// `minecraft:trident` (`ThrownTrident` base damage 8.0, no velocity
    /// scaling).
    pub trident: i32,
    /// `minecraft:wind_charge` (`AbstractWindCharge.onHitEntity` direct
    /// hit, 1.0 damage).
    pub wind_charge: i32,
    /// `minecraft:fireworks` (`FireworkRocketEntity.dealExplosionDamage`).
    pub fireworks: i32,
    /// `minecraft:thorns` (`Guardian.hurtServer` reflection damage).
    pub thorns: i32,
    /// `minecraft:wither_skull` (`WitherSkull.onHitEntity` direct hit).
    pub wither_skull: i32,
    /// `minecraft:fireball` (`SmallFireball` with an owner).
    pub fireball: i32,
    /// `minecraft:unattributed_fireball` (`SmallFireball` without one).
    pub unattributed_fireball: i32,
    /// `minecraft:indirect_magic` (owner-attributed magic damage).
    pub indirect_magic: i32,
    /// `minecraft:cactus` (`CactusBlock.entityInside`).
    pub cactus: i32,
    /// `minecraft:hot_floor` (`MagmaBlock.stepOn`; IS_FIRE class).
    pub hot_floor: i32,
    /// `minecraft:in_wall` (`LivingEntity.baseTick` eye check; bypasses armor).
    pub in_wall: i32,
    /// `minecraft:freeze` (`LivingEntity.aiStep` powder-snow cadence;
    /// Freezing class).
    pub freeze: i32,
    /// `minecraft:sweet_berry_bush` (`SweetBerryBushBlock.entityInside`).
    pub sweet_berry_bush: i32,
    /// `minecraft:campfire` (`CampfireBlock.entityInside`, lit only).
    pub campfire: i32,
    /// `minecraft:cramming` (`LivingEntity.pushEntities`).
    pub cramming: i32,
    /// `minecraft:mace_smash` (`MaceItem.getItemDamageSource`, emitted only
    /// when `canSmashAttack`: fall distance > 1.5).
    pub mace_smash: i32,
    /// `minecraft:generic_kill` (`/kill`, `DamageSources.genericKill`).
    pub generic_kill: i32,
}
impl DamageTypes {
    /// The game-rule damage tag of a damage type SmolMC deals
    /// (`is_fall`, `is_fire`, `is_drowning`).
    pub(crate) fn class(&self, id: i32) -> crate::gamerules::DamageClass {
        use crate::gamerules::DamageClass;
        if id == self.fall {
            DamageClass::Fall
        } else if id == self.drown {
            DamageClass::Drowning
        } else if id == self.in_fire
            || id == self.on_fire
            || id == self.lava
            || id == self.hot_floor
        {
            DamageClass::Fire
        } else if id == self.freeze {
            DamageClass::Freezing
        } else {
            DamageClass::Other
        }
    }
}
/// Damage type tags that change `LivingEntity.hurtServer` /
/// `actuallyHurt` (`DamageTypeTags`), plus `DamageType.exhaustion`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Hurt {
    pub bypass_armor: bool,
    pub bypass_effects: bool,
    pub bypass_resistance: bool,
    pub bypass_cooldown: bool,
    /// The attacker's main-hand item for a melee hit: vanilla's
    /// `CombatRules.getDamageAfterAbsorb` reads `source.getWeaponItem()`
    /// (DamageSource.java:65-67) for ARMOR_EFFECTIVENESS (Breach).
    /// `None` for every non-melee hit.
    pub weapon: Option<Item>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseKind {
    Eat,
    Block,
    DrawBow,
    Crossbow,
    Trident,
    /// `KineticWeapon` (the spears): the use tick runs the windup and the
    /// contact conditions (`damageEntities`).
    Spear,
    /// `BundleItem`: a 200-tick use whose `onUseTick:260-271` drops the
    /// contents one template at a time.
    Bundle,
}
#[derive(Clone, Copy, Debug)]
pub struct ActiveUse {
    pub hand: u8,
    pub item: Item,
    pub kind: UseKind,
    pub started: Instant,
    pub finish_at: Option<Instant>,
    /// `Consumable.shouldEmitParticlesAndSounds`: the next per-use-tick
    /// chewing-sound deadline (`started + (k-1) * 50 ms`, advancing every 4
    /// ticks while `k <= consumeTicks - 1`); `None` for non-consumable uses.
    pub chew_at: Option<Instant>,
}
#[derive(Clone, Copy, Debug)]
pub struct Config {
    pub enabled: bool,
    pub spawn: [f64; 3],
}
impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: false,
            spawn: smolmc_world::SPAWN,
        }
    }
}
pub use crate::inventory::Inventory;
pub use crate::inventory::after_armor;
pub(crate) struct Notices {
    pub worlds: Arc<crate::worlds::Worlds>,
    pub world: smolmc_world::WorldHandle,
}
impl Clone for Notices {
    fn clone(&self) -> Self {
        Self {
            worlds: Arc::clone(&self.worlds),
            world: self.world,
        }
    }
}
#[derive(Clone)]
pub(crate) struct BlockOwner {
    pub terrain: tokio::sync::watch::Receiver<smolmc_world::InstanceOverlay>,
    pub worlds: Arc<crate::worlds::Worlds>,
    pub handle: smolmc_world::WorldHandle,
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mining {
    pub pos: [i32; 3],
    pub material: smolmc_world::Material,
    pub item: Item,
    pub start: u64,
    pub last_stage: i32,
    pub face: u8,
    pub feedback_at: Option<Instant>,
    pub feedback_count: u8,
}
/// Vanilla `BlockStateBase.getDestroyProgress` for the held item's `Tool` component
/// (rules over the block's tool-set membership bits), with the
/// `Player.getDestroySpeed` effect multipliers and the airborne penalty.
/// `Player.getDestroySpeed` (`Player.java:591-619`) adds the Efficiency
/// `MINING_EFFICIENCY` attribute (`levels_squared`) only while the item's
/// own speed is above `1.0F`; `MobEffectUtil.hasDigSpeed` (`MobEffectUtil.java:29-47`:
/// HASTE or CONDUIT_POWER, amplifier `max(a, b)`) multiplies by
/// `1.0F + (float)(amp + 1) * 0.2F` (`Player.java:598-600`); MINING_FATIGUE
/// multiplies by `(float) Math.pow(0.3D, (double)(amp + 1))`
/// (`Player.java:602-607`). LIMIT: the `BLOCK_BREAK_SPEED`/`SUBMERGED_MINING_SPEED`
/// attribute terms use their vanilla defaults (1.0/0.2, `Attributes.java:18,45`) —
/// SmolMC's `/attribute` whitelist does not reach them and the eye-in-fluid
/// state is not plumbed here.
pub fn mining_progress(
    material: smolmc_world::Material,
    item: Item,
    grounded: bool,
    effects: &crate::effects::ActiveEffects,
) -> f32 {
    let info = material.info();
    if info.hardness < 0. {
        return 0.;
    }
    let mut speed = item.tool().map_or(1., |tool| tool.speed(info.tools));
    if speed > 1.0 {
        speed += crate::enchant::mining_efficiency(item);
    }
    if let Some(amp) = effects
        .amplifier(crate::effects::EffectKind::Haste)
        .max(effects.amplifier(crate::effects::EffectKind::ConduitPower))
    {
        speed *= 1.0f32 + (i32::from(amp) + 1) as f32 * 0.2f32;
    }
    if let Some(amp) = effects.amplifier(crate::effects::EffectKind::MiningFatigue) {
        speed *= 0.3f64.powf(f64::from(i32::from(amp) + 1)) as f32;
    }
    if !grounded {
        speed /= 5.;
    }
    let correct = correct_tool(material, item);
    speed / info.hardness / if correct { 30. } else { 100. }
}

/// Vanilla `Player.hasCorrectToolForDrops`: blocks that do not require a tool always
/// drop; otherwise the first matching `correct_for_drops` rule decides.
pub(crate) fn correct_tool(material: smolmc_world::Material, item: Item) -> bool {
    let block = material.info();
    !block.requires_tool
        || item
            .tool()
            .is_some_and(|tool| tool.correct_for_drops(block.tools))
}

#[derive(Clone, Debug)]
pub(crate) struct DelayedBlock {
    pub at: Instant,
    pub action: smolmc_protocol_777::pvp::Action,
    pub retries: u8,
    pub mining: Option<Mining>,
}
/// The projectile a charged crossbow holds (`CrossbowItem`'s
/// `CHARGED_PROJECTILES`): the consumed stack's item id, its potion kind
/// (sidecar tag), and the `minecraft:fireworks` explosion count.
#[derive(Clone, Copy)]
pub struct CrossbowLoad {
    pub item: i32,
    pub potion_kind: u8,
    pub explosions: usize,
}
pub struct State {
    pub(crate) delayed_block: Vec<DelayedBlock>,
    pub(crate) account: Option<(crate::inventory::Accounts, [u8; 16])>,
    pub(crate) item_active: bool,
    pub item_config: ItemConfig,
    pub(crate) pending_block: bool,
    pub(crate) pending_commit: bool,
    pub(crate) mining: Option<Mining>,
    pub(crate) blocks: Option<BlockOwner>,
    pub(crate) chests: Option<Arc<crate::storage::Chests>>,
    pub(crate) furnaces: Option<Arc<crate::furnace::Furnaces>>,
    pub(crate) brewing: Option<Arc<crate::brewing::BrewingStands>>,
    pub(crate) menu: Option<OpenMenu>,
    pub(crate) crafting: bool,
    /// Per-player `ServerRecipeBook` state (known/highlight/settings).
    pub(crate) recipe_book: crate::crafting::BookState,
    next_window: i32,
    pub(crate) block_sequence: i32,
    pub(crate) combat_enabled: bool,
    pub(crate) survival: bool,
    pub(crate) clock_id: i32,
    pub(crate) damage_types: DamageTypes,
    /// Holder id of `minecraft:the_nether` in the synchronised
    /// `dimension_type` order (`RegistrySet.nether_dimension_id`): the
    /// `RESPAWN_ANCHOR_WORKS` dimension check (`RespawnAnchorBlock.canSetSpawn`)
    /// and the respawn packet's dimension.
    pub nether_dim_key: i32,
    /// Game rules of the player's current world.
    pub(crate) rules: Arc<crate::gamerules::GameRules>,
    pub(crate) mode: i32,
    pub terrain: Option<smolmc_world::collision::TerrainSnapshot>,
    pub(crate) notices: Option<Notices>,
    /// The player's scoreboard team word (`commands::scoreboard::word`)
    /// and the server scoreboard, for the PvP team gate and criteria.
    pub(crate) team_cell: Option<Arc<crate::commands::ops::PlayerCell>>,
    pub(crate) scores: Option<Arc<crate::commands::scoreboard::Board>>,
    pub(crate) vitals: crate::commands::scoreboard::VitalRecord,
    pub(crate) trace: bool,
    pub inventory: Inventory,
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    pub exhaustion: f32,
    /// `FoodData.tickTimer`: incremented only inside the active heal /
    /// starvation branch, reset to 0 otherwise (`world/food/FoodData.java`).
    pub(crate) food_timer: i32,
    /// Next per-tick `FoodData.tick` deadline (`ServerPlayer.doTick`:
    /// `foodData.tick(this)` runs every tick), armed while the player is a
    /// surviving survival player.
    pub(crate) food_tick_at: Option<Instant>,
    /// Set when `arm_food_tick` armed a deadline the deadline heap does not
    /// know about yet; consumed (read + cleared) by the move handler, which
    /// is the only path that arms deadlines without re-registering them.
    pub(crate) food_move_armed: bool,
    /// `ServerPlayer.doTick`'s last-sent SetHealth comparison state
    /// (`lastSentHealth` / `lastSentFood` / `lastFoodSaturationZero`).
    pub(crate) last_sent_health: f32,
    pub(crate) last_sent_food: i32,
    pub(crate) last_sent_sat_zero: bool,
    pub(crate) active_use: Option<ActiveUse>,
    /// `BundleContents.Mutable.selectedItem` (-1 = NO_SELECTED_ITEM_INDEX,
    /// `BundleContents.java:40,58`): the bundle selection toggled by
    /// `ServerboundSelectBundleItemPacket` and consumed (cleared) by the
    /// next throw's `removeOne:285-297`. Not wire-serialized.
    pub(crate) bundle_selected: i32,
    /// Mirror of the ridden vehicle's passenger list, updated at
    /// mount/unmount so the pairing pump (`ServerEntity.sendPairingData:
    /// 377-379` bundles a passenger's vehicle SetPassengers) can frame it
    /// without hub access. LIMIT: rebuilt at mount events, not fresh per
    /// pairing.
    pub(crate) vehicle_passengers: Vec<i32>,
    pub(crate) shield_cooldown_until: Option<Instant>,
    pub(crate) respawn_pos: Option<[f64; 3]>,
    /// Dimension index into `commands::exec::DIMENSIONS` (0 overworld,
    /// 1 nether) of the non-forced config: `ServerPlayer.RespawnConfig`'s
    /// `RespawnData.dimension` (`LevelData.RespawnData.of(level.dimension(),
    /// pos, 0, 0)` from `RespawnAnchorBlock.useWithoutItem`).
    pub(crate) respawn_dim: u8,
    /// `RespawnData.yRot` stored with `respawn_pos` (bed use records the
    /// player's yaw; the stand-up search flips the side by it).
    pub(crate) respawn_yaw: f32,
    /// `LivingEntity.getSleepingPos` while in a bed (`replication/sleep.rs`).
    pub(crate) sleeping_pos: Option<[i32; 3]>,
    /// Player-state family: experience, previous game mode, forced spawn
    /// point (`commands/player.rs`).
    pub player: crate::commands::player::PlayerState,
    pub air_supply: i32,
    pub last_synced_air: i32,
    pub fire_ticks: i32,
    pub drown_tick: u8,
    pub in_lava: bool,
    pub pose_flags: u8,
    pub on_fire_flag: bool,
    /// `Player.takeXpDelay` (`ExperienceOrb.playerTouch` sets 2,
    /// `Player.tick` decrements every tick before `aiStep`): integer
    /// virtual ticks until the player may collect another experience orb.
    pub xp_take_delay: i32,
    /// `LivingEntity.isFallFlying` (shared flag 7, `Entity.FLAG_FALL_FLYING`):
    /// set by `Player.startFallFlying` on a successful
    /// `tryToStartFallFlying`, cleared by `stopFallFlying`, by
    /// `updateFallFlying` when `!canGlide`, and by landing. The wire update
    /// rides the connection loop's `entity_shared_flags` broadcast.
    pub fall_flying: bool,
    /// `Entity.data()` dirty mark for the shared flags: the wire update
    /// rides the next tick's pass, never this one.
    pub fire_flag_pending: Option<bool>,
    /// `Entity.ticksFrozen` (DATA index 7): powder-snow freezing counter.
    pub ticks_frozen: i32,
    pub last_synced_frozen: i32,
    /// `LivingEntity.isInPowderSnow`.
    pub is_in_powder_snow: bool,
    /// Per-member hazard sweep counter (`LivingEntity.aiStep` cadence base).
    pub hazard_tick: u64,
    /// Previous sweep position (`oldPosition()` for the sweet-berry bush).
    pub hazard_prev_pos: Option<[f64; 3]>,
    pub effects: crate::effects::ActiveEffects,
    pub last_synced_absorption: f32,
    /// Next tick boundary at which an effect-driven absorption change is
    /// broadcast (entity data is sent by the tracker on the following tick).
    pub absorption_sync_at: Option<Instant>,
    /// Health before the last accepted hit (`hurt_with_armor`): SetHealth
    /// and the health entity data only go out when it changed.
    pub health_before_hit: f32,
    /// A totem pop deferred its SetHealth (`ServerPlayer.doTick` sends the
    /// changed value on the next tick, after effects ran): the health the
    /// pop left behind, or `None` when no pop health is pending.
    pub pending_pop_health: Option<f32>,
    /// Next tick boundary at which a deferred pop health is compared and
    /// sent (`ServerPlayer.doTick`'s `lastSentHealth` compare), or `None`.
    pub pending_pop_health_at: Option<Instant>,
    /// `LivingEntity.stopUsingItem` (called from `completeUsingItem` in the
    /// completion doTick) clears the using flag; the tracker broadcasts
    /// entity-data changes on the FOLLOWING tick (`ServerEntity.sendChanges`).
    /// Next tick boundary at which the deferred flag-0 broadcast goes out,
    /// or `None`.
    pub(crate) use_clear_flags_at: Option<Instant>,
    /// `ServerPlayer.isChangingDimension`: set by the cross-level teleport
    /// (`teleport` other-level branch) and cleared only by the matching
    /// teleport acknowledgement (`handleAcceptTeleportPacket` →
    /// `hasChangedDimension`). While set, `isInvulnerableTo` rejects every
    /// damage source except `minecraft:ender_pearl`.
    pub(crate) changing_dimension: bool,
    /// `CombatTracker` (entries only while taking damage).
    pub combat: crate::death::Tracker,
    /// Combat enter/end packets the owner has not been sent yet.
    pub combat_change: crate::death::Change,
    /// `lastHurtByPlayer` and `lastHurtByMob`: entity and the
    /// damage-cooldown clock position of the hit.
    pub last_hurt_by_player: Option<(i32, u64)>,
    pub last_hurt_by_mob: Option<(i32, u64)>,
    /// `lastHurtMob` (`LivingEntity.java:668-676`, set by
    /// `doHitUnlocked` :2897): the living entity this player last hit —
    /// polled once per hit by `OwnerHurtTargetGoal`.
    pub last_hurt_mob: Option<(i32, u64)>,
    /// Damage-cooldown clock position of the last accepted hit.
    pub last_hit_pos: u64,
    /// `lastClimbablePos`, as the fall location of its block.
    pub last_climbable: Option<crate::death::FallLocation>,
    /// `isInWater` at the last reported position.
    pub in_water: bool,
    /// Fall distance and location of a landing whose fall damage has not
    /// been recorded yet (`checkFallDamage` records before resetting).
    pending_fall: Option<(f32, Option<crate::death::FallLocation>)>,
    /// Tick of the last client-reported fall-distance change.
    fall_tick: u64,
    pub ender_pearl_cooldown_until: Option<Instant>,
    /// `CrossbowItem` charged state. LIMIT: per-player, not per-stack —
    /// fixtures hold a single crossbow, and the fixture drops data-component
    /// patches (vanilla keys `charged` on the stack).
    pub crossbow_charged: bool,
    /// The projectile a charged crossbow holds (`ChargedProjectiles`): the
    /// consumed stack's item id, potion kind, and firework explosion count.
    pub crossbow_loaded: Option<CrossbowLoad>,
    pub dead: bool,
    /// Block position of the last death (`RespawnData`'s last death
    /// location), carried in the Respawn packet; cleared by `reset`.
    pub death_loc: Option<[i32; 3]>,
    /// `ServerStatsCounter` subset for `REQUEST_STATS`
    /// (`ServerPlayer.tick`/`die`/`startSleeping`): death count plus the
    /// reset instants of `time_since_death` (only counted while alive)
    /// and `time_since_rest` (counted also while dead). The two time
    /// stats change every tick (alive / not-sleeping gating), so the
    /// emitter always includes them; `deaths` is emitted on change
    /// against [`Self::stats_sent_deaths`].
    ///
    /// Both reset instants are DRIVEN-TICK GRID samples: the connection
    /// loop stamps them with a fresh `Instant::now()` at the point of use,
    /// never the loop-top cached `now` (which can lag the virtual clock by
    /// one 50 ms boundary when an iteration sampled it before a harness
    /// advance released the delivery). The virtual clock only moves in
    /// exact 50 ms steps, so a fresh read is always on the grid and
    /// [`Self::stats_ticks`] counts exact tick boundaries: vanilla grants
    /// `TIME_SINCE_REST` on every dead/awake tick from the reset tick
    /// INCLUSIVE (`ServerPlayer.die` resets, then `ServerPlayer.tick`
    /// `awardStat` per tick), and `REQUEST_STATS` in the packet phase
    /// observes the pre-grant state of its own tick.
    pub stats_deaths: u32,
    pub stats_rest_at: Instant,
    pub stats_alive_at: Option<Instant>,
    /// `ServerStatsCounter` damage-stat values in vanilla's tenths units,
    /// keyed `(stat type id, stat id)`: DAMAGE_DEALT (8,25) on the
    /// attacking player (`Player.damageStatsAndHearts`), DAMAGE_TAKEN
    /// (8,28) / DAMAGE_BLOCKED_BY_SHIELD (8,29) / DAMAGE_ABSORBED (8,30)
    /// / DAMAGE_RESISTED (8,31) on a player victim
    /// (`Player.actuallyHurt`, `LivingEntity.hurtServer` /
    /// `.getDamageAfterMagicAbsorb`), and ENTITY_KILLED_BY (7, killer
    /// entity type) on the death victim (`ServerPlayer.die`). The
    /// attacker-side DAMAGE_DEALT_ABSORBED/RESISTED (8,26)/(8,27) are
    /// never recorded for a player victim (`LivingEntity.java`
    /// :2052-2053/:2096-2100 non-player branches only).
    pub stats_values: std::collections::BTreeMap<(i32, i32), i32>,
    /// `ServerStatsCounter.dirty` (`setValue` marks, `getDirty` snapshots
    /// and clears): `sendStats` transmits exactly these entries with their
    /// cumulative values.
    pub stats_dirty: std::collections::BTreeSet<(i32, i32)>,
    /// Last transmitted persistent DEATHS / PLAYER_KILLS values
    /// (`ServerStatsCounter.sendStats` dirty comparison; `None` = never
    /// sent, the `placeNewPlayer` `markAllDirty` analogue).
    pub stats_sent_deaths: Option<i32>,
    pub stats_sent_kills: Option<i32>,
    /// The source of the last damage taken when its causing player held a
    /// named item (`/damage ... by`), read by the death message (`.item`).
    /// Any other damage clears it.
    pub(crate) last_cause: Option<Box<crate::damage::Cause>>,
    origin: Instant,
    last_attack: u64,
    /// `Player.lastItemInMainHand` + `LivingEntity.lastEquipmentItems` main
    /// hand: the stack the attack-strength delay and the main-hand attack
    /// attribute were last synchronized to. Vanilla swaps the hand's
    /// attribute modifiers (`detectEquipmentUpdates`) and compares the hand
    /// (`Player.tick`) only once per `Player.tick`, so a `SetCarriedItem` or
    /// offhand swap handled between two ticks attacks with the PREVIOUS
    /// hand's attributes and strength scale while `getWeaponItem()` (sweep,
    /// wear) already sees the new stack. This lags `inventory.main()` by one
    /// tick boundary until [`State::sync_equip`] consumes the change.
    equip_hand: Item,
    /// False until the first [`State::sync_equip`] arms [`Self::equip_hand`]
    /// with the live hand (join/respawn): the initial charge is credited by
    /// `charge_origin`/`charge_floor`, so arming never resets.
    equip_armed: bool,
    /// Tick at which the current unsynchronized main-hand change was first
    /// observed (`None` = none pending). The reset is attributed to the first
    /// tick boundary after it (see [`State::sync_equip`]).
    equip_change_tick: Option<u64>,
    /// Tick of the entity's creation (join or respawn): the attack strength
    /// ticker's start until the first attack.
    charge_origin: u64,
    /// `Service::configure_join_attack_charge` (vanilla 0).
    pub(crate) charge_floor: u64,
    last_hurt: u64,
    last_damage: f32,
    /// A hit was ever accepted (the damage cooldown has a reference).
    hurt_once: bool,
    /// `/attribute ... base set`: the replaced attribute base values
    /// (`AttributeCommand.setBaseValue`; empty = every base at its default).
    pub attr_base: std::collections::HashMap<i32, f64>,
    /// `Player.startAutoSpinAttack`: the Riptide spin state — remaining
    /// player ticks and the contact damage (8). The spin anchors on the
    /// client-reported pose.
    pub auto_spin_ticks: u32,
    pub auto_spin_dmg: f32,
    /// A spin that reached 0 publishes its flag clear on the NEXT tick
    /// (`sendChanges` lags the entityData value change by one tick).
    pub spin_clear_pending: bool,
    pub velocity: [f64; 3],
    motion_tick: u64,
    motion_y: f64,
    motion_ground: bool,
    pub respawn_requested: bool,
    /// `ServerGamePacketListenerImpl.waitingForRespawn`: set by
    /// `markClientUnloadedAfterDeath` (`ServerPlayer.die`), cleared by
    /// `restartClientLoadTimerAfterRespawn`.
    pub waiting_respawn: bool,
    /// The virtual time at which `clientLoadTimeoutTimer` reaches 0: joining
    /// and respawning restart it at 60 ticks (`hasClientLoaded`).
    pub load_ready_at: Instant,
    pub fall_distance: f64,
    previous_y: f64,
    pub known_movement: [f64; 3],
    moved_this_tick: bool,
    action_credit: f64,
    action_at: Instant,
    menu_credit: f64,
    menu_at: Instant,
    block_credit: f64,
    block_at: Instant,
    known_position: [f64; 3],
    /// `gameEvent(GameEvent.ENTITY_DAMAGE)`: vibration origins queued for
    /// the world directory's sculk-sensor pass. `Player.actuallyHurt` /
    /// `LivingEntity.actuallyHurt` emit only when the post-absorption
    /// damage is non-zero, so the queue is fed from `hurt_phase`'s
    /// `remaining != 0.` branch (the port's `actuallyHurt` gate).
    pub damage_vibrations: std::collections::VecDeque<([f64; 3], Instant)>,
    /// `ServerPlayer.getShoulderEntityLeft/Right` (minimal single-side
    /// storage): the sitting `ShoulderRidingEntity`, if any.
    pub shoulder: Option<Shoulder>,
    /// `Player.hurtServer` → `removeEntitiesOnShoulder`, queued by
    /// `hurt_phase` for the world tick's `sim_tick_shoulders` pass.
    pub shoulder_drop_pending: bool,
    /// The entity this player rides (`Entity.isPassenger`): the vehicle id.
    pub vehicle: Option<i32>,
    /// When the ride started: `Player.tick` clears `onGround` for passengers
    /// from the first completed player tick on, so a hit in the packet gap
    /// right after the mount still stands on ground.
    pub mounted_at: Option<Instant>,
    /// `ServerPlayer.getKnownMovement` of a passenger whose vehicle it does
    /// not control: the vehicle's delta movement (the sweep speed source).
    pub vehicle_motion: [f64; 3],
    /// `PlayerAdvancements.progress` subset for the combat-trigger criteria
    /// (`advancements.rs`): each completed once and announced while
    /// `show_advancement_messages` is on. The state survives death and
    /// respawn (vanilla keeps `PlayerAdvancements` across respawns).
    pub(crate) advancements: crate::advancements::Progress,
}

/// `ServerPlayer` shoulder storage (minimal: one side — `setShoulderEntity-
/// Left/Right` hold the entity tag, `timeEntitySatOnShoulder` the sit game
/// time). `respawnEntityOnShoulder` needs the kind for its `AddEntity`.
#[derive(Clone, Copy)]
pub struct Shoulder {
    /// The sitting mob's entity id.
    pub mob: i32,
    /// `ShoulderRidingEntity` kind recorded at sit time.
    pub kind: crate::replication::mobs::MobKind,
    /// `timeEntitySatOnShoulder`: `level().getGameTime()` at
    /// `setEntityOnShoulder`.
    pub sat_tick: u64,
}

pub(crate) enum OpenMenu {
    Chest(crate::storage::Menu),
    Crafting(crate::crafting::Menu),
    Furnace(crate::furnace::Menu),
    Brewing(crate::brewing::Menu),
}
impl OpenMenu {
    pub fn id(&self) -> i32 {
        match self {
            Self::Chest(menu) => menu.id,
            Self::Crafting(menu) => menu.id,
            Self::Furnace(menu) => menu.id,
            Self::Brewing(menu) => menu.id,
        }
    }
    fn contents(&self, inventory: &Inventory, limited: bool, known: &[u16]) -> Vec<u8> {
        match self {
            Self::Chest(menu) => menu.contents(inventory),
            Self::Crafting(menu) => menu.contents(inventory, limited, known),
            Self::Furnace(menu) => menu.contents(inventory),
            Self::Brewing(menu) => menu.contents(inventory),
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn click(
        &mut self,
        inventory: &mut Inventory,
        state: i32,
        slot: i16,
        button: u8,
        kind: u8,
        limited: bool,
        known: &[u16],
    ) -> (i32, Option<u16>) {
        match self {
            Self::Chest(menu) => {
                menu.click(inventory, state, slot, button, kind);
                (0, None)
            }
            Self::Crafting(menu) => {
                let award = menu.click(inventory, state, slot, button, kind, limited, known);
                (0, award)
            }
            Self::Furnace(menu) => (menu.click(inventory, state, slot, button, kind), None),
            Self::Brewing(menu) => {
                menu.click(inventory, state, slot, button, kind);
                (0, None)
            }
        }
    }
}

pub(crate) fn block_in_reach(block: [i32; 3], position: [f64; 3], crouching: bool) -> bool {
    block_block_distance_sq(block, position, crouching) < 30.25
}

/// `AbstractContainerMenu.stillValid` -> `Player.isWithinBlockInteractionRange
/// (pos, 4.0)`: the squared eye-to-block-AABB distance must stay under
/// `(4.0 + BLOCK_INTERACTION_RANGE 4.5)^2 = 72.25` (`Attributes.java:19`).
pub(crate) fn menu_block_in_reach(block: [i32; 3], position: [f64; 3], crouching: bool) -> bool {
    block_block_distance_sq(block, position, crouching) < 72.25
}

fn block_block_distance_sq(block: [i32; 3], position: [f64; 3], crouching: bool) -> f64 {
    let eye = [
        position[0],
        position[1] + if crouching { 1.27 } else { 1.62 },
        position[2],
    ];
    block
        .into_iter()
        .zip(eye)
        .map(|(block, eye)| {
            let lower = f64::from(block);
            (eye - eye.clamp(lower, lower + 1.)).powi(2)
        })
        .sum::<f64>()
}
impl State {
    pub fn snapshot(&self) -> crate::control::CombatSnapshot {
        crate::control::CombatSnapshot {
            health: self.health,
            dead: self.dead,
            selected: self.inventory.selected,
            main: self.inventory.main().id(),
            off: self.inventory.off().id(),
        }
    }

    pub fn new(now: Instant, spawn: [f64; 3]) -> Self {
        Self {
            delayed_block: Vec::new(),
            pending_commit: false,
            account: None,
            item_active: true,
            item_config: ItemConfig::default(),
            pending_block: false,
            blocks: None,
            chests: None,
            furnaces: None,
            brewing: None,
            menu: None,
            crafting: false,
            recipe_book: Default::default(),
            next_window: 1,
            mining: None,
            block_sequence: -1,
            combat_enabled: true,
            survival: false,
            clock_id: 0,
            damage_types: DamageTypes::default(),
            nether_dim_key: -1,
            rules: Arc::clone(&crate::gamerules::DEFAULT),
            mode: 2,
            terrain: None,
            notices: None,
            team_cell: None,
            scores: None,
            vitals: Default::default(),
            trace: false,
            inventory: Inventory::default(),
            health: 20.,
            food: 20,
            saturation: 5.,
            exhaustion: 0.,
            food_timer: 0,
            food_tick_at: None,
            food_move_armed: false,
            last_sent_health: f32::NEG_INFINITY,
            last_sent_food: i32::MIN,
            last_sent_sat_zero: true,
            active_use: None,
            bundle_selected: -1,
            vehicle_passengers: Vec::new(),
            shield_cooldown_until: None,
            respawn_pos: None,
            respawn_dim: 0,
            respawn_yaw: 0.0,
            sleeping_pos: None,
            player: crate::commands::player::PlayerState::new(now),
            air_supply: 300,
            last_synced_air: 300,
            fire_ticks: 0,
            drown_tick: 0,
            in_lava: false,
            pose_flags: 0,
            on_fire_flag: false,
            xp_take_delay: 0,
            fall_flying: false,
            fire_flag_pending: None,
            ticks_frozen: 0,
            last_synced_frozen: 0,
            is_in_powder_snow: false,
            hazard_tick: 0,
            hazard_prev_pos: None,
            effects: crate::effects::ActiveEffects::default(),
            last_synced_absorption: 0.,
            absorption_sync_at: None,
            health_before_hit: 20.,
            pending_pop_health: None,
            pending_pop_health_at: None,
            use_clear_flags_at: None,
            changing_dimension: false,
            combat: crate::death::Tracker::default(),
            combat_change: crate::death::Change::default(),
            last_hurt_by_player: None,
            last_hurt_by_mob: None,
            last_hurt_mob: None,
            last_hit_pos: 0,
            last_climbable: None,
            in_water: false,
            pending_fall: None,
            fall_tick: 0,
            ender_pearl_cooldown_until: None,
            crossbow_charged: false,
            crossbow_loaded: None,
            dead: false,
            death_loc: None,
            stats_deaths: 0,
            stats_rest_at: now,
            stats_alive_at: Some(now),
            stats_values: std::collections::BTreeMap::new(),
            stats_dirty: std::collections::BTreeSet::new(),
            stats_sent_deaths: None,
            stats_sent_kills: None,
            last_cause: None,
            origin: now,
            last_attack: 0,
            equip_hand: Item::Empty,
            equip_armed: false,
            equip_change_tick: None,
            charge_origin: 0,
            // The service sets every joining player's floor from
            // `--join-attack-charge` (vanilla 0); a bare state keeps the
            // M3 arena's always-charged first attack.
            charge_floor: 20,
            last_hurt: 0,
            last_damage: 0.,
            hurt_once: false,
            attr_base: std::collections::HashMap::new(),
            auto_spin_ticks: 0,
            auto_spin_dmg: 0.,
            spin_clear_pending: false,
            velocity: [0.; 3],
            motion_tick: 0,
            motion_y: spawn[1],
            motion_ground: spawn[1] <= 64.01,
            respawn_requested: false,
            waiting_respawn: false,
            // `ServerGamePacketListenerImpl` constructor:
            // `restartClientLoadTimerAfterRespawn` (timer 60 ticks).
            load_ready_at: now + Duration::from_secs(3),
            fall_distance: 0.,
            previous_y: spawn[1],
            known_movement: [0.; 3],
            moved_this_tick: false,
            action_credit: 8.,
            action_at: now,
            menu_credit: 48.,
            menu_at: now,
            block_credit: 16.,
            block_at: now,
            known_position: spawn,
            damage_vibrations: std::collections::VecDeque::new(),
            shoulder: None,
            shoulder_drop_pending: false,
            vehicle: None,
            mounted_at: None,
            vehicle_motion: [0.; 3],
            advancements: crate::advancements::Progress::default(),
        }
    }
    pub(crate) fn refresh_terrain(&mut self) {
        if let (Some(owner), Some(terrain)) = (&self.blocks, &mut self.terrain) {
            terrain.overlay = owner.terrain.borrow().clone();
        }
        // `Entity.baseTick` keeps `wasTouchingWater` fresh every tick; the
        // port refreshes it wherever the terrain snapshot is refreshed, so
        // non-movement damage (`/damage`, environment, lightning) records
        // the live water fall-location
        // (`FallLocation.getCurrentFallLocation`).
        if let Some(t) = &self.terrain {
            let feet = [
                self.known_position[0].floor() as i32,
                self.known_position[1].floor() as i32,
                self.known_position[2].floor() as i32,
            ];
            self.in_water = t.block(feet).is_water();
        }
    }
    pub fn build_kit(&mut self) {
        self.inventory.slots[37] = Item::IronPickaxe;
        for (slot, name) in [
            (38, "minecraft:stone"),
            (39, "minecraft:oak_planks"),
            (40, "minecraft:cobblestone"),
            (41, "minecraft:white_wool"),
        ] {
            if let Some(m) = smolmc_world::Material::parse(name, None) {
                self.inventory.slots[slot] = Item::new(m.info().item, 1, 0).unwrap();
            }
        }
        if self.item_config.policy != InventoryPolicy::ArenaKit {
            if self.crafting {
                self.inventory.slots[43] = Item::named("minecraft:oak_log", 4).unwrap();
            }
            for (start, material) in [
                (10, "leather"),
                (14, "iron"),
                (18, "diamond"),
                (22, "netherite"),
            ] {
                for (offset, part) in ["helmet", "chestplate", "leggings", "boots"]
                    .into_iter()
                    .enumerate()
                {
                    self.inventory.slots[start + offset] =
                        Item::named(&format!("minecraft:{material}_{part}"), 1).unwrap();
                }
            }
            #[cfg(test)]
            if std::env::var("SMOLMC_PROBE_ARMOR").as_deref() == Ok("1") {
                for (slot, name) in [
                    (5, "helmet"),
                    (6, "chestplate"),
                    (7, "leggings"),
                    (8, "boots"),
                ] {
                    self.inventory.slots[slot] =
                        Item::named(&format!("minecraft:iron_{name}"), 1).unwrap();
                }
            }
        }
    }
    pub(crate) fn admit_build_action(&mut self, now: Instant) -> bool {
        self.block_credit = (self.block_credit
            + now.saturating_duration_since(self.block_at).as_secs_f64() * 64.)
            .min(16.);
        self.block_at = now;
        if self.block_credit < 1. {
            false
        } else {
            self.block_credit -= 1.;
            true
        }
    }
    pub fn admit_action(&mut self, now: Instant) -> bool {
        self.action_credit = (self.action_credit
            + now.saturating_duration_since(self.action_at).as_secs_f64() * 32.)
            .min(8.);
        self.action_at = now;
        if self.action_credit < 1. {
            false
        } else {
            self.action_credit -= 1.;
            true
        }
    }
    pub(crate) fn admit_menu_action(&mut self, now: Instant) -> bool {
        self.menu_credit = (self.menu_credit
            + now.saturating_duration_since(self.menu_at).as_secs_f64() * 64.)
            .min(48.);
        self.menu_at = now;
        if self.menu_credit < 1. {
            false
        } else {
            self.menu_credit -= 1.;
            true
        }
    }
    pub(crate) fn align_clock(&mut self, epoch: Instant) {
        self.origin = epoch;
        self.motion_tick = self.tick(Instant::now());
        self.charge_origin = self.motion_tick;
    }
    pub fn tick(&self, now: Instant) -> u64 {
        (now.saturating_duration_since(self.origin).as_nanos() / 50_000_000) as u64
    }
    /// Start of instance tick `tick`, the boundary at which `tick(now)`
    /// reaches `tick`. Players share the service epoch (`align_clock`), so
    /// these boundaries are the instance's tick phase. A packet handled
    /// between two boundaries sees the count of the last one, as vanilla
    /// packets handled between server ticks see
    /// `ServerPlayerGameMode.gameTicks` (incremented once in `tick()`).
    pub(crate) fn tick_deadline(&self, tick: u64) -> Instant {
        self.origin + std::time::Duration::from_millis(tick.saturating_mul(50))
    }

    pub fn attack_strength(&self, now: Instant) -> f32 {
        let (elapsed, delay) = self.charge(now);
        ((elapsed as f32 + 0.5) / delay).clamp(0., 1.)
    }
    /// `Player.cannotAttackWithItem(item, tolerance)` for an item with a
    /// `minimum_attack_charge` of 1 (spears).
    pub fn below_full_charge(&self, now: Instant, tolerance: u64) -> bool {
        let (elapsed, delay) = self.charge(now);
        ((elapsed + tolerance) as f32 / delay) < 1.0
    }
    /// The attack strength ticker and the item's attack strength delay.
    /// The hand the attack-strength delay and the main-hand attack attribute
    /// read. Once [`State::sync_equip`] has armed it this is the synchronized
    /// `equip_hand` (lags `inventory.main()` by one tick boundary); before
    /// the first sync (unit-test states, pre-action) it is the live hand, so
    /// the un-synced behavior is unchanged.
    fn attack_hand(&self) -> Item {
        if self.equip_armed {
            self.equip_hand
        } else {
            self.inventory.main()
        }
    }
    fn charge(&self, now: Instant) -> (u64, f32) {
        // `Player.getCurrentItemAttackStrengthDelay`: `1 / attack_speed * 20`,
        // with Haste and Mining Fatigue multiplying the total and the
        // attribute clamped at 0. ATTACK_SPEED comes from the equipment's
        // `attribute_modifiers` components (a component REPLACES the item's
        // static registry defaults — `Item.java:650`). The delay reads the
        // synchronized hand (`equip_hand`), not the live `inventory.main()`:
        // `Player.tick` swaps the attribute modifiers and compares the hand
        // only once per tick, so a switch handled between two ticks still
        // attacks with the previous hand's delay (`detectEquipmentUpdates`).
        let hand = self.attack_hand();
        // The component contribution resolves the synchronized hand too:
        // vanilla swaps item attribute modifiers only at the tick boundary
        // (`detectEquipmentUpdates`), so a mid-gap swap must not change the
        // delay's modifier sum until `sync_equip` consumes it.
        let comp = self
            .inventory
            .equipment_bonus_synced_main(crate::item_attrs::ATTR_ATTACK_SPEED, hand);
        let speed_mod = if crate::item_attrs::has_component(hand) {
            comp
        } else {
            hand.speed_modifier().map_or(0., f64::from) + comp
        };
        let speed = ((4.0 + speed_mod) * self.effects.attack_speed_factor()).clamp(0.0, 1024.0);
        let delay = (1.0 / speed * 20.0) as f32;
        let ticks = self.tick(now);
        // `Player.attackStrengthTicker` counts from the entity's creation
        // (join or respawn) until the first attack or main-hand change.
        // `charge_floor` (`--join-attack-charge`, vanilla 0) credits extra
        // ticks before the first attack.
        let elapsed = if self.last_attack == 0 {
            ticks
                .saturating_sub(self.charge_origin)
                .max(self.charge_floor)
        } else {
            ticks.saturating_sub(self.last_attack - 1)
        };
        (elapsed, delay)
    }
    /// `/attribute ... base set` replacement for an attribute base value
    /// (`AttributeInstance.getBaseValue`; 0 = the default base for the
    /// combat attributes SmolMC reads).
    pub fn attribute_base(&self, attr: i32) -> f64 {
        self.attr_base.get(&attr).copied().unwrap_or(0.)
    }
    /// `Attributes.ATTACK_DAMAGE` before the attack-strength scale. An
    /// item carrying the `attribute_modifiers` component replaces its
    /// static default (base 1 + the component's modifier); items without
    /// it keep the static registry value.
    pub fn attack_attribute(&self) -> f32 {
        // The base AND the component contribution read the synchronized
        // hand (`equip_hand`): vanilla swaps the main-hand attribute
        // modifiers in `LivingEntity.tick` (`detectEquipmentUpdates`), so a
        // switch handled between two ticks still attacks with the previous
        // hand's ATTACK_DAMAGE.
        let main = self.attack_hand();
        let base = if crate::item_attrs::has_component(main) {
            1.0
        } else {
            f64::from(main.info().map_or(1., |i| i.attack))
        };
        (base
            + self
                .inventory
                .equipment_bonus_synced_main(crate::item_attrs::ATTR_ATTACK_DAMAGE, main)
            + f64::from(self.effects.melee_bonus()))
        .max(0.) as f32
    }
    /// `Player.cannotAttackWithItem(item, tolerance)`: the main-hand
    /// item's `minimum_attack_charge` gates the attack while
    /// `(ticker + tolerance) / delay < minimum` (spears and component
    /// fixtures).
    pub fn cannot_attack_with_item(&self, now: Instant, tolerance: u64) -> bool {
        let min = crate::item_attrs::minimum_attack_charge(self.inventory.main());
        if min <= 0.0 {
            return false;
        }
        let (elapsed, delay) = self.charge(now);
        ((elapsed + tolerance) as f32 / delay) < min
    }
    pub fn attack_damage(&mut self, now: Instant) -> f32 {
        let ticks = self.tick(now);
        let scale = self.attack_strength(now);
        self.last_attack = ticks + 1;
        self.attack_attribute() * (0.2 + scale * scale * 0.8)
    }
    pub fn reset_motion_at(&mut self, pos: [f64; 3]) {
        self.fall_distance = 0.;
        self.previous_y = pos[1];
        self.motion_y = pos[1];
        self.known_position = pos;
        // `Entity.teleportTo` -> `teleportSetPosition` zeroes the delta
        // movement, and the lazy replay must not cross the teleport: a
        // victim lifted into the air starts from rest with a fresh motion
        // clock, so the ack-synthesized Move's `advance_motion` cannot
        // accumulate free-fall from the pre-teleport state.
        self.velocity = [0.; 3];
        self.motion_tick = self.tick(Instant::now());
    }
    pub fn reset_charge(&mut self, now: Instant) {
        self.last_attack = self.tick(now) + 1;
    }
    /// `Player.tick` main-hand synchronization. Vanilla compares the live
    /// hand with `lastItemInMainHand` only once per tick and resets the
    /// attack ticker only when the two are not `ItemStack.isSameItem`; the
    /// reset consumes that tick's `++attackStrengthTicker` (the comparison
    /// runs after the increment), so a switch observed at tick `T` zeroes the
    /// ticker at boundary `T + 1`: an attack `k` ticks after the switch sees
    /// ticker `k - 1` (`getAttackStrengthScale(0.5F)` reads `(ticker + 0.5) /
    /// delay`). An attack in the SAME packet gap as the switch (k = 0) runs
    /// before any comparison, so it keeps the previous hand's carried ticker
    /// and attributes while `getWeaponItem()` (sweep, wear) already reads the
    /// new stack; `equip_hand` holds that previous hand until the boundary is
    /// consumed here. Away-and-back inside one gap leaves `ItemStack.matches`
    /// true at the next tick, so no reset fires. LIMIT: a change observed at
    /// tick `T` is consumed by the next packet processed at `> T`, which the
    /// hub's out-of-order application can place one boundary later than
    /// vanilla's strict per-tick comparison.
    pub fn sync_equip(&mut self, now: Instant) {
        let t = self.tick(now);
        let main = self.inventory.main();
        if !self.equip_armed {
            // Join/respawn: arm the snapshot with the live hand. The initial
            // ticker is credited by `charge_origin`/`charge_floor`, so
            // arming must not reset.
            self.equip_hand = main;
            self.equip_armed = true;
            self.equip_change_tick = None;
            return;
        }
        if let Some(change_tick) = self.equip_change_tick {
            if t > change_tick {
                // A tick boundary passed since the pending change: vanilla's
                // `Player.tick` has compared the hand by now.
                if main.id() != self.equip_hand.id() {
                    // Different item (`!ItemStack.isSameItem`): reset,
                    // attributed to boundary `change_tick + 1` (the `+2`
                    // baseline makes `charge` report `k - 1` elapsed ticks).
                    self.last_attack = change_tick + 2;
                }
                self.equip_hand = main;
                self.equip_change_tick = None;
            }
            // `t == change_tick`: the same packet gap — hold the previous hand.
        } else {
            // No pending change: follow the live hand. Inventory written
            // outside the action path (fixtures, `/item replace`, loot) never
            // records a change, so the synchronized hand must track it or it
            // would read stale.
            self.equip_hand = main;
        }
    }
    /// Records a main-hand change observed at `now` for the deferred
    /// `Player.tick` comparison ([`State::sync_equip`]). Keeps the FIRST
    /// change's tick of the current window so the reset is attributed to the
    /// first boundary after it; a later change in the same gap (away-and-back)
    /// must not re-anchor.
    pub fn note_main_hand_change(&mut self, now: Instant) {
        if self.equip_change_tick.is_none() {
            self.equip_change_tick = Some(self.tick(now));
        }
    }
    /// `ServerGamePacketListenerImpl.hasClientLoaded`:
    /// `!waitingForRespawn && clientLoadTimeoutTimer <= 0`.
    pub fn client_loaded(&self, now: Instant) -> bool {
        !self.waiting_respawn && now >= self.load_ready_at
    }
    /// `markClientLoaded` (`ServerboundPlayerLoadedPacket`): the timer is 0,
    /// so the player is loaded from this instant on (unless waiting for a
    /// respawn).
    pub fn mark_client_loaded(&mut self, now: Instant) {
        self.load_ready_at = now;
    }
    /// `markClientUnloadedAfterDeath` (`ServerPlayer.die`): the player waits
    /// for the respawn before becoming loaded again. `now` must be a fresh
    /// (grid-aligned) clock read at the point of use — see the
    /// [`Self::stats_rest_at`] contract.
    pub fn mark_client_unloaded_after_death(&mut self, now: Instant) {
        self.waiting_respawn = true;
        // `ServerPlayer.die`: `awardStat(DEATHS)` and reset both custom
        // timers (`resetStat(TIME_SINCE_DEATH/TIME_SINCE_REST)`).
        self.stats_deaths = self.stats_deaths.saturating_add(1);
        self.stats_rest_at = now;
        self.stats_alive_at = None;
    }
    /// The alive timer restarts at the respawn (`TIME_SINCE_DEATH` only
    /// counts while alive; `TIME_SINCE_REST` keeps its death/sleep reset).
    /// `now` must be a fresh (grid-aligned) clock read at the point of use —
    /// see the [`Self::stats_rest_at`] contract.
    pub fn stats_respawn(&mut self, now: Instant) {
        self.stats_alive_at = Some(now);
    }
    /// 50 ms tick deltas, the shared `Service::tick_index` phase (the epoch
    /// cancels in the subtraction).
    pub fn stats_ticks(&self, from: Instant, now: Instant) -> i32 {
        (now.saturating_duration_since(from).as_nanos() / 50_000_000).min(i32::MAX as u128) as i32
    }
    /// `StatsCounter.increment` → `ServerStatsCounter.setValue`
    /// (`ServerStatsCounter.java:142-145`): the cumulative value and the
    /// dirty mark. Vanilla tenths units (`Math.round(amount * 10.0F)`).
    pub fn award_stat(&mut self, stat: (i32, i32), count: i32) {
        *self.stats_values.entry(stat).or_insert(0) += count;
        self.stats_dirty.insert(stat);
    }
    /// `ServerStatsCounter.getDirty` (`:147-152`): snapshot + clear, with
    /// the cumulative value of every dirty stat (`sendStats` `:175-186`).
    pub fn take_dirty_stats(&mut self) -> Vec<((i32, i32), i32)> {
        std::mem::take(&mut self.stats_dirty)
            .into_iter()
            .map(|key| {
                let value = self.stats_values.get(&key).copied().unwrap_or(0);
                (key, value)
            })
            .collect()
    }
    /// `restartClientLoadTimerAfterRespawn`: the timer restarts at 60 ticks
    /// and the respawn wait clears.
    pub fn restart_client_load(&mut self, now: Instant) {
        self.waiting_respawn = false;
        self.load_ready_at = now + Duration::from_secs(3);
    }
    pub fn shared_flags(&self) -> u8 {
        self.pose_flags
            // The client-known on-fire state (`on_fire_flag`): transitions
            // are deferred one tick (`fire_flag_pending`), like the
            // `ChunkMap` dirty flush.
            | u8::from(self.on_fire_flag)
            // `Player.startAutoSpinAttack` living flag 4: the entityData
            // byte carries the spin bit on every sync while the spin lasts.
            | (if self.auto_spin_ticks > 0 { 0x04 } else { 0x00 })
            | (if self.effects.is_invisible() {
                0x20
            } else {
                0x00
            })
            | (if self.effects.is_glowing() {
                0x40
            } else {
                0x00
            })
            // `Entity.FLAG_FALL_FLYING` = 7 (shared-flag bit `1 << 7`):
            // `LivingEntity.isFallFlying`, set/cleared by the elytra state.
            | (if self.fall_flying { 0x80 } else { 0x00 })
    }
    /// `Attributes.MAX_HEALTH`: 20 plus Health Boost.
    pub fn max_health(&self) -> f32 {
        20.0 + self.effects.health_boost()
    }
    /// Schedules the absorption entity-data broadcast for the next tick.
    pub fn defer_absorption_sync(&mut self, now: Instant) {
        if self.absorption_sync_at.is_none() {
            self.absorption_sync_at = Some(now + Duration::from_millis(50));
        }
    }
    /// Fall distance used by a hit at `now`: Slow Falling and Levitation
    /// reset it at every server tick (`LivingEntity.travel`), so only a
    /// fall reported since the last tick boundary counts.
    pub fn effective_fall_distance(&self, now: Instant) -> f64 {
        if self.effects.resets_fall_distance() && self.tick(now) != self.fall_tick {
            0.
        } else {
            self.fall_distance
        }
    }
    /// `MobEffects` attribute registrations whose attribute is client-syncable
    /// (`MobEffects.java:16-42`; syncable = `Attributes.java`
    /// `setSyncable(true)` — `AttributeMap.onAttributeModified` only adds the
    /// instance to `attributesToSync` when `isClientSyncable`). Fields: effect
    /// kind, attribute registry id (`Attributes.java` registration order),
    /// modifier id, base amount, operation id (`AttributeModifier.Operation`:
    /// ADD_VALUE 0, ADD_MULTIPLIED_BASE 1, ADD_MULTIPLIED_TOTAL 2), attribute
    /// base value. The unsynced registrations (STRENGTH/WEAKNESS →
    /// attack_damage, INVISIBILITY → waypoint_transmit_range) are absent on
    /// purpose: their modifiers never appear in
    /// `ClientboundUpdateAttributesPacket`.
    const EFFECT_ATTRS: &[(crate::effects::EffectKind, i32, &'static str, f64, i32, f64)] = &[
        // `Attributes.MOVEMENT_SPEED` id 26; player base `(double) 0.1F` =
        // 0.10000000149011612 (`Player.createAttributes`, `Player.java:210`).
        (
            crate::effects::EffectKind::Speed,
            26,
            "minecraft:effect.speed",
            0.20000000298023224,
            2,
            0.10000000149011612,
        ),
        (
            crate::effects::EffectKind::Slowness,
            26,
            "minecraft:effect.slowness",
            -0.15000000596046448,
            2,
            0.10000000149011612,
        ),
        // `Attributes.ATTACK_SPEED` id 5, base 4.0 (`Attributes.java:16`,
        // `Attributes.DEFAULT_ATTACK_SPEED`).
        (
            crate::effects::EffectKind::Haste,
            5,
            "minecraft:effect.haste",
            0.10000000149011612,
            2,
            4.0,
        ),
        (
            crate::effects::EffectKind::MiningFatigue,
            5,
            "minecraft:effect.mining_fatigue",
            -0.10000000149011612,
            2,
            4.0,
        ),
        // `Attributes.SAFE_FALL_DISTANCE` id 29, base 3.0 (`Attributes.java:40`).
        (
            crate::effects::EffectKind::JumpBoost,
            29,
            "minecraft:effect.jump_boost",
            1.0,
            0,
            3.0,
        ),
        // `Attributes.MAX_HEALTH` id 23, base 20.0 (`Attributes.java:34`).
        (
            crate::effects::EffectKind::HealthBoost,
            23,
            "minecraft:effect.health_boost",
            4.0,
            0,
            20.0,
        ),
        // `Attributes.MAX_ABSORPTION` id 22, base 0.0 (`Attributes.java:33`).
        (
            crate::effects::EffectKind::Absorption,
            22,
            "minecraft:effect.absorption",
            4.0,
            0,
            0.0,
        ),
        // `Attributes.LUCK` id 21, base 0.0 (`Attributes.java:32`).
        (
            crate::effects::EffectKind::Luck,
            21,
            "minecraft:effect.luck",
            1.0,
            0,
            0.0,
        ),
        (
            crate::effects::EffectKind::Unluck,
            21,
            "minecraft:effect.unluck",
            -1.0,
            0,
            0.0,
        ),
    ];
    /// Change signature for `ClientboundUpdateAttributesPacket` emission:
    /// sorted `(effect registry id, amplifier)` over the active effects that
    /// carry a syncable attribute modifier. Vanilla syncs an attribute only
    /// while its instance is dirty (`AttributeMap.getAttributesToSync`); an
    /// effect add/update/removal dirties exactly its registered attributes
    /// (`LivingEntity.onEffectAdded`/`onEffectUpdated`/`onEffectsRemoved` →
    /// `MobEffect.addAttributeModifiers`/`removeAttributeModifiers`), and a
    /// no-change re-application does not (`MobEffectInstance.update` false →
    /// no `onEffectUpdated` refresh).
    pub fn effect_attr_signature(&self) -> Vec<(i32, i32)> {
        let mut sig: Vec<(i32, i32)> = self
            .effects
            .entries
            .iter()
            .filter(|e| Self::EFFECT_ATTRS.iter().any(|(k, ..)| *k == e.kind))
            .map(|e| (e.kind.id(), i32::from(e.amplifier)))
            .collect();
        sig.sort_unstable();
        sig
    }
    /// `ClientboundUpdateAttributesPacket` for the attributes touched by
    /// `pre` (the signature captured before a change) and the current effect
    /// state: one snapshot per attribute — registry id, base value
    /// (`/attribute ... base set` override, else the vanilla default), and
    /// the instance's full modifier set: the main-hand equipment modifier
    /// first when the attribute is ATTACK_SPEED (`LivingEntity
    /// .collectEquipmentChanges` adds the item's `base_attack_speed` as a
    /// transient modifier — `ToolMaterial.java:41-51`, `Item.java:129` —
    /// and `AttributeInstance.getModifiers` returns every modifier), then
    /// the active effects' modifiers in application order, each scaled by
    /// `amount × (amplifier + 1)` (`MobEffect.AttributeTemplate.create`,
    /// `MobEffect.java:214-218`). `None` when nothing is affected — vanilla
    /// sends no packet when `attributesToSync` is empty
    /// (`ServerEntity.sendDirtyEntityData`, `ServerEntity.java:421-428`).
    pub fn effect_attributes_packet(&self, id: i32, pre: &[(i32, i32)]) -> Option<Vec<u8>> {
        let mut attrs: Vec<i32> = Vec::new();
        for &(kind_id, _) in pre {
            for (k, attr, ..) in Self::EFFECT_ATTRS {
                if k.id() == kind_id && !attrs.contains(attr) {
                    attrs.push(*attr);
                }
            }
        }
        for e in &self.effects.entries {
            for (k, attr, ..) in Self::EFFECT_ATTRS {
                if *k == e.kind && !attrs.contains(attr) {
                    attrs.push(*attr);
                }
            }
        }
        if attrs.is_empty() {
            return None;
        }
        attrs.sort_unstable();
        let equipment = self.inventory.main().speed_modifier();
        let mut snapshots: Vec<smolmc_protocol_777::pvp::AttributeSync<'_>> = Vec::new();
        for &attr in &attrs {
            let default_base = Self::EFFECT_ATTRS
                .iter()
                .find(|(_, a, ..)| *a == attr)
                .map(|(_, _, _, _, _, b)| *b)
                .unwrap_or(0.0);
            let base = self.attr_base.get(&attr).copied().unwrap_or(default_base);
            let mut mods: Vec<(&str, f64, i32)> = Vec::new();
            if attr == crate::item_attrs::ATTR_ATTACK_SPEED
                && let Some(v) = equipment
            {
                mods.push(("minecraft:base_attack_speed", v as f64, 0));
            }
            for e in &self.effects.entries {
                if let Some((_, ea, mid, amount, op, _)) =
                    Self::EFFECT_ATTRS.iter().find(|(k, ..)| *k == e.kind)
                    && *ea == attr
                {
                    mods.push((mid, *amount * (f64::from(e.amplifier) + 1.0), *op));
                }
            }
            snapshots.push((attr, base, mods));
        }
        Some(smolmc_protocol_777::pvp::attributes_snapshot(
            id, &snapshots,
        ))
    }
    /// The current affected-attribute `UpdateAttributes` packet; an empty
    /// `Vec` when no active effect touches a syncable attribute. The resume
    /// path only calls this when the movement speed differs from the base,
    /// so the packet is non-empty there.
    pub fn speed_packet(&self, id: i32) -> Vec<u8> {
        self.effect_attributes_packet(id, &self.effect_attr_signature())
            .unwrap_or_default()
    }
    /// A hit from a client packet (melee): vanilla handles packets at the
    /// start of the tick, before `baseTick` decrements the damage cooldown.
    pub fn hurt(&mut self, damage: f32, now: Instant, source: HitSource) -> Option<(f32, bool)> {
        self.hurt_phase(damage, now, Hurt::default(), true, source)
    }
    /// A melee hit from `Player.attack`: the attacker's main-hand item
    /// reaches `CombatRules.getDamageAfterAbsorb` as `source.getWeaponItem()`
    /// (Breach ARMOR_EFFECTIVENESS, CombatRules.java:29-36).
    pub fn hurt_melee(
        &mut self,
        damage: f32,
        now: Instant,
        source: HitSource,
        weapon: Option<Item>,
    ) -> Option<(f32, bool)> {
        self.hurt_phase(
            damage,
            now,
            Hurt {
                weapon,
                ..Hurt::default()
            },
            true,
            source,
        )
    }
    /// A hit from the server tick (effects, hazards, projectiles), after
    /// that tick's damage-cooldown decrement.
    pub fn hurt_with_armor(
        &mut self,
        damage: f32,
        now: Instant,
        use_armor: bool,
        source: HitSource,
    ) -> Option<(f32, bool)> {
        self.hurt_phase(
            damage,
            now,
            Hurt {
                bypass_armor: !use_armor,
                ..Hurt::default()
            },
            false,
            source,
        )
    }
    /// `LivingEntity.hurtServer` from the cooldown check through
    /// `actuallyHurt`, with the damage type's tags in `spec`. Returns the
    /// damage after armor and effects, and whether it was a fresh hit
    /// (`tookFullDamage`); `None` when the hurt cooldown rejects it.
    pub fn hurt_by(
        &mut self,
        damage: f32,
        now: Instant,
        spec: Hurt,
        source: HitSource,
    ) -> Option<(f32, bool)> {
        self.hurt_phase(damage, now, spec, false, source)
    }
    /// A hit in a chosen phase (`packet_phase`: handled with the client's
    /// packets, before the tick's damage-cooldown decrement).
    pub fn hurt_in_phase(
        &mut self,
        damage: f32,
        now: Instant,
        use_armor: bool,
        packet_phase: bool,
        source: HitSource,
    ) -> Option<(f32, bool)> {
        // A `#bypasses_armor` type skips the armor reduction regardless of
        // the caller's `use_armor` gate (`Entity.getDamageAfterAbsorb`);
        // a `#bypasses_effects` type returns the damage unchanged from
        // `LivingEntity.getDamageAfterMagicAbsorb` (`LivingEntity.java:2034-2037`:
        // the `BYPASSES_EFFECTS` early return skips BOTH the Resistance
        // mitigation and the enchantment protection — `minecraft:starve` is
        // the only member, `tags/damage_type/bypasses_effects.json`);
        // a `#bypasses_resistance` type skips `MobEffects.RESISTANCE`
        // (`LivingEntity.calcHurtAmount`).
        let bypass_armor = !use_armor
            || crate::damage::info(source.damage_type)
                .is_some_and(|t| t.is(crate::damage::TAG_BYPASSES_ARMOR));
        let bypass_effects = crate::damage::info(source.damage_type)
            .is_some_and(|t| t.is(crate::damage::TAG_BYPASSES_EFFECTS));
        let bypass_resistance = crate::damage::info(source.damage_type)
            .is_some_and(|t| t.is(crate::damage::TAG_BYPASSES_RESISTANCE));
        self.hurt_phase(
            damage,
            now,
            Hurt {
                bypass_armor,
                bypass_effects,
                bypass_resistance,
                ..Hurt::default()
            },
            packet_phase,
            source,
        )
    }
    /// `FallLocation.getCurrentFallLocation`.
    pub fn fall_location(&self) -> Option<crate::death::FallLocation> {
        self.last_climbable
            .or(self.in_water.then_some(crate::death::FallLocation::Water))
    }
    /// `getKillCredit` as seen at cooldown-clock position `pos`: the
    /// player memory lasts 100 ticks, as does the mob reference.
    pub fn kill_credit(&self, pos: u64) -> Option<i32> {
        let live = |r: Option<(i32, u64)>| {
            r.filter(|&(_, at)| pos.saturating_sub(at) <= 100)
                .map(|(e, _)| e)
        };
        live(self.last_hurt_by_player).or_else(|| live(self.last_hurt_by_mob))
    }
    /// Tick of the next periodic combat-status recheck that changes state.
    pub fn combat_recheck_at(&self) -> Option<Instant> {
        self.combat
            .next_recheck(self.charge_origin)
            .map(|t| self.tick_deadline(t))
    }
    /// Position of `now` on the damage-cooldown clock: a packet-phase hit at
    /// tick `t` sees the cooldown before tick `t`'s decrement.
    fn cooldown_tick(&self, now: Instant, packet_phase: bool) -> u64 {
        self.tick(now) + u64::from(!packet_phase)
    }
    fn hurt_phase(
        &mut self,
        damage: f32,
        now: Instant,
        spec: Hurt,
        packet_phase: bool,
        source: HitSource,
    ) -> Option<(f32, bool)> {
        if self.dead {
            return None;
        }
        // `Player.hurtServer`: `removeEntitiesOnShoulder()` runs for every
        // hit that passes the invulnerability and death checks, before
        // difficulty scaling and the hurt-cooldown window (even a
        // cooldown-rejected hit drops the shoulder entities). The world
        // tick's `sim_tick_shoulders` applies the
        // `timeEntitySatOnShoulder + 20 < gameTime` rule. LIMIT: the
        // blocked/zero-damage paths (`hurt_zero`, `blocked_hit`) do not
        // pass through `hurt_phase`, where vanilla's `hurtServer` would
        // still run the shoulder removal.
        if self.shoulder.is_some() {
            self.shoulder_drop_pending = true;
        }
        if !damage.is_finite() || damage <= 0. {
            return None;
        }
        let tick = self.cooldown_tick(now, packet_phase);
        let fresh =
            spec.bypass_cooldown || !self.hurt_once || tick.saturating_sub(self.last_hurt) >= 10;
        self.hurt_once = true;
        let applied = if fresh {
            self.last_hurt = tick;
            damage
        } else {
            if damage <= self.last_damage {
                return None;
            }
            damage - self.last_damage
        };
        self.last_damage = damage;
        self.last_cause = None;
        self.health_before_hit = self.health;
        let applied = if !spec.bypass_armor && self.item_config.policy != InventoryPolicy::ArenaKit
        {
            // Vanilla wears armor before reading attributes, so a broken piece
            // no longer mitigates this hit. Raw iframe comparison stays intact.
            self.inventory.hurt_armor(applied, source.damage_type);
            // `LivingEntity.getArmorValue` (LivingEntity.java:1998-2000):
            // `Mth.floor(ARMOR)` — the `/attribute` base replacement adds to
            // the equipment contribution. `getDamageAfterArmorAbsorb`
            // (:2025-2032) passes the raw, unfloored ARMOR_TOUGHNESS.
            let (equip_armor, equip_toughness) = self.inventory.armor();
            let armor =
                (equip_armor + self.attribute_base(crate::item_attrs::ATTR_ARMOR) as f32).floor();
            let toughness = equip_toughness
                + self.attribute_base(crate::item_attrs::ATTR_ARMOR_TOUGHNESS) as f32;
            match spec.weapon {
                // `CombatRules.getDamageAfterAbsorb` (:20-44) weapon branch:
                // the ARMOR_EFFECTIVENESS delta joins the fraction, clamped
                // to [0, 1] (Breach).
                Some(weapon) => crate::inventory::after_armor_breach(
                    applied,
                    armor,
                    toughness,
                    crate::enchant::armor_effectiveness(weapon),
                ),
                None => crate::inventory::after_armor(applied, armor, toughness),
            }
        } else {
            applied
        };
        let (applied, resisted) = if spec.bypass_effects || spec.bypass_resistance {
            (applied, 0.)
        } else {
            let after = self.effects.after_resistance(applied);
            (after, applied - after)
        };
        // `LivingEntity.getDamageAfterMagicAbsorb` (:2048-2052): a player
        // victim records DAMAGE_RESISTED for the Resistance reduction in
        // vanilla's tenths. The attacker-side DAMAGE_DEALT_RESISTED
        // (8,27) branch (:2052-2053) only runs for NON-player victims, so
        // (8,27) is never recorded against a player (PvP exclusion).
        if resisted > 0. && resisted < f32::MAX {
            self.award_stat((8, 31), (resisted * 10.).round() as i32);
        }
        // `getDamageAfterMagicAbsorb`: enchantment protection
        // (`CombatRules.getDamageAfterMagicAbsorb`) unless the type bypasses
        // effects or enchantments.
        let applied = match crate::damage::info(source.damage_type) {
            Some(t)
                if applied > 0.
                    && !spec.bypass_effects
                    && !t.is(crate::damage::TAG_BYPASSES_EFFECTS)
                    && !t.is(crate::damage::TAG_BYPASSES_ENCHANTMENTS)
                    && self.item_config.policy != InventoryPolicy::ArenaKit =>
            {
                let epf = crate::enchant::damage_protection(
                    &self.inventory.slots[5..9],
                    source.damage_type,
                );
                if epf > 0. {
                    applied * (1. - epf.clamp(0., 20.) / 25.)
                } else {
                    applied
                }
            }
            _ => applied,
        };
        let absorbed = applied.min(self.effects.absorption);
        self.effects.absorption = (self.effects.absorption - absorbed).max(0.);
        if absorbed > 0. {
            self.effects.absorption_spent(now);
        }
        // `Player.actuallyHurt` (:749-753): DAMAGE_ABSORBED for the
        // absorption-paid part of the post-mitigation damage (the
        // attacker-side DAMAGE_DEALT_ABSORBED (8,26) branch in
        // `LivingEntity.actuallyHurt` :2096-2100 only runs for NON-player
        // victims, so (8,26) is never recorded against a player).
        if absorbed > 0. && absorbed < f32::MAX {
            self.award_stat((8, 30), (absorbed * 10.).round() as i32);
        }
        let remaining = (applied - absorbed).max(0.);
        self.last_hit_pos = tick;
        if remaining != 0. {
            // `Player.actuallyHurt` (:755-761): DAMAGE_TAKEN for the final
            // post-absorption damage in vanilla's tenths — NO overkill
            // clamp (a lethal 7-damage strike against 6 health records 70).
            if remaining < f32::MAX {
                self.award_stat((8, 28), (remaining * 10.).round() as i32);
            }
            // `Player.actuallyHurt`'s `gameEvent(GameEvent.ENTITY_DAMAGE)`:
            // the vibration origin is the entity's position, emitted only
            // for a non-zero post-absorption hit. Bounded: the directory
            // drains it every tick; a burst beyond the cap drops the
            // oldest (the sensor processes one vibration at a time).
            if self.damage_vibrations.len() >= 8 {
                self.damage_vibrations.pop_front();
            }
            self.damage_vibrations.push_back((self.known_position, now));
            // `Player.actuallyHurt`: `causeFoodExhaustion(type.exhaustion)`.
            let exhaustion = crate::damage::info(source.damage_type).map_or(0., |t| t.exhaustion);
            if exhaustion > 0. {
                self.add_exhaustion_drain(exhaustion, now);
            }
            // `CombatTracker.recordDamage` runs before `setHealth`.
            let (fall_distance, fall_location) = self
                .pending_fall
                .take()
                .filter(|_| crate::death::is_fall(source.damage_type))
                .unwrap_or((self.fall_distance as f32, self.fall_location()));
            let entry = crate::death::Entry {
                damage_type: source.damage_type,
                causing: source.causing,
                direct: source.direct,
                damage: remaining,
                fall_distance,
                fall_location,
            };
            let change = self
                .combat
                .record(entry, self.tick(now), true, source.living);
            self.combat_change.entered |= change.entered;
            if change.ended.is_some() {
                self.combat_change.ended = change.ended;
            }
        }
        // `resolvePlayerResponsibleForDamage` / `resolveMobResponsibleForDamage`.
        if source.causing != 0 && source.living {
            self.last_hurt_by_mob = Some((source.causing, tick));
            if source.by_player {
                self.last_hurt_by_player = Some((source.causing, tick));
            }
        }
        self.health = (self.health - remaining).max(0.);
        self.dead = self.health == 0.;
        if self.dead {
            self.death_loc = Some([
                self.known_position[0].floor() as i32,
                self.known_position[1].floor() as i32,
                self.known_position[2].floor() as i32,
            ]);
            self.mining = None;
            self.active_use = None;
            if !self.pending_commit {
                self.pending_block = false;
            }
            self.delayed_block.clear();
        }
        if self.dead && self.item_config.policy == InventoryPolicy::ItemsClear {
            self.inventory.slots.fill(Item::Empty);
            self.inventory.cursor = Item::Empty;
            self.inventory.crafting = None;
            self.inventory.changed();
        }
        Some((applied, fresh))
    }
    /// `LivingEntity.hurtServer` with an amount clamped to 0 (a negative
    /// Instant Damage): outside the damage cooldown it is a full-damage hit
    /// that changes no health; inside it, `0 <= lastHurt` rejects it.
    pub fn hurt_zero(&mut self, now: Instant) -> bool {
        if self.dead {
            return false;
        }
        let tick = self.cooldown_tick(now, false);
        self.zero_hit(tick)
    }
    /// A hit fully blocked by a shield (`hurtServer` with the blocked
    /// amount 0): outside the damage cooldown it takes full damage of 0
    /// (`lastHurt = 0`, the shield's `onBlocked` runs); inside it is
    /// rejected. `packet_phase` as in [`State::hurt_in_phase`].
    pub fn blocked_hit(&mut self, now: Instant, packet_phase: bool) -> bool {
        if self.dead {
            return false;
        }
        let tick = self.cooldown_tick(now, packet_phase);
        self.zero_hit(tick)
    }
    fn zero_hit(&mut self, tick: u64) -> bool {
        if !self.hurt_once || tick.saturating_sub(self.last_hurt) >= 10 {
            self.hurt_once = true;
            self.last_hurt = tick;
            self.last_damage = 0.;
            true
        } else {
            false
        }
    }
    /// The `ClientboundSetHealthPacket` builder. Every call site sends the
    /// packet it returns, so this is also the choke point recording
    /// `ServerPlayer.doTick`'s last-sent comparison state.
    pub fn health_packet(&mut self) -> Vec<u8> {
        self.last_sent_health = self.health;
        self.last_sent_food = self.food;
        self.last_sent_sat_zero = self.saturation == 0.0;
        // Vanilla's sole SetHealth send site (ServerPlayer.java:774-779 doTick)
        // is not mode-gated and carries the real food/saturation values; the
        // fabricated non-survival shape (food 20 / sat 5.0) would never match.
        smolmc_protocol_777::pvp::health_full(self.health, self.food, self.saturation)
    }
    pub fn is_blocking(&self, now: Instant) -> bool {
        let Some(u) = self.active_use else {
            return false;
        };
        if u.kind != UseKind::Block {
            return false;
        }
        // `BlocksAttacks.blockDelayTicks`: `Math.round(seconds × 20)`
        // ticks; a real shield carries 0.25s (5 ticks = 250ms).
        let delay = u
            .item
            .patch()
            .and_then(|p| {
                p.get(smolmc_protocol_777::components::ty::BLOCKS_ATTACKS)
                    .filter(|b| b.len() >= 4)
                    .map(|b| f32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            })
            .map_or(Duration::from_millis(250), |s| {
                Duration::from_millis(((s * 20.0f32).round() as u64) * 50)
            });
        now.saturating_duration_since(u.started) >= delay
            && self.shield_cooldown_until.is_none_or(|until| now >= until)
    }
    pub fn cancel_use(&mut self, id: i32) -> Option<Vec<u8>> {
        self.active_use
            .take()
            .map(|_| smolmc_protocol_777::pvp::living_flags(id, 0))
    }
    /// Arms the next per-tick `FoodData.tick` deadline (`ServerPlayer.doTick`
    /// ticks the food model every server tick for a surviving player).
    pub fn arm_food_tick(&mut self, now: Instant) {
        if !self.survival || self.dead {
            return;
        }
        let at = self.tick_deadline(self.tick(now) + 1);
        self.food_tick_at = Some(self.food_tick_at.map_or(at, |t| t.min(at)));
        // Tell the move handler the deadline heap still needs this entry
        // registered (`sync_block_deadline`); damage/effect sites re-register
        // themselves, so a stale flag only causes an idempotent re-registration.
        self.food_move_armed = true;
    }
    /// One `FoodData.tick` (`world/food/FoodData.java`, run from
    /// `ServerPlayer.doTick` after `super.tick()` → `Player.aiStep` →
    /// `tickRegeneration`), including the Peaceful passive regen
    /// (`ServerPlayer.tickRegeneration`) that vanilla runs just before it.
    /// Returns the starvation damage to apply (0.0 when none): EASY deals it
    /// above 10 HP, NORMAL above 1, HARD unconditionally; Peaceful cannot
    /// starve (the drain branch never lowers food there).
    pub fn food_tick(&mut self, now: Instant) -> f32 {
        // `ServerPlayer.tickRegeneration` (Player.aiStep): Peaceful heals
        // +1.0 and +1.0 saturation every 20 ticks, restores +1 food every 10.
        let diff = self.rules.difficulty();
        if diff == 0 && self.natural_regeneration() {
            let count = self.tick(now);
            if count.is_multiple_of(20) {
                if self.health < self.max_health() && self.health > 0. {
                    self.health = (self.health + 1.0).min(self.max_health());
                }
                if self.saturation < 20.0 {
                    self.saturation += 1.0;
                }
            }
            if count.is_multiple_of(10) && self.food < 20 {
                self.food += 1;
            }
        }
        // The strict `> 4.0` drain runs at most one 4.0 chunk per tick,
        // spending saturation first; Peaceful never loses food here.
        self.drain_exhaustion_chunk();
        let mut starve = 0.0f32;
        let hurt = self.health > 0.0 && self.health < self.max_health();
        if self.natural_regeneration() && self.saturation > 0.0 && hurt && self.food >= 20 {
            self.food_timer += 1;
            if self.food_timer >= 10 {
                let spent = self.saturation.min(6.0);
                if self.health > 0.0 {
                    self.health = (self.health + spent / 6.0).min(self.max_health());
                }
                self.exhaustion = (self.exhaustion + spent).min(40.0);
                self.food_timer = 0;
            }
        } else if self.natural_regeneration() && self.food >= 18 && hurt {
            self.food_timer += 1;
            if self.food_timer >= 80 {
                if self.health > 0.0 {
                    self.health = (self.health + 1.0).min(self.max_health());
                }
                self.exhaustion = (self.exhaustion + 6.0).min(40.0);
                self.food_timer = 0;
            }
        } else if self.food <= 0 {
            self.food_timer += 1;
            if self.food_timer >= 80 {
                if self.health > 10.0 || diff == 3 || (self.health > 1.0 && diff == 2) {
                    starve = 1.0;
                }
                self.food_timer = 0;
            }
        } else {
            self.food_timer = 0;
        }
        starve
    }
    /// `ServerPlayer.doTick`'s SetHealth condition: send iff health or food
    /// changed, or the saturation-zero-ness flipped, carrying the values
    /// after `FoodData.tick`. The packet builder records the new last-sent
    /// state.
    ///
    /// A pending totem pop defers its SetHealth to the pop's +50ms sync
    /// (`checkTotemDeathProtection`, `LivingEntity.java:1540-1542`, sends no
    /// SetHealth; `ServerPlayer.doTick`, `ServerPlayer.java:741-778`, runs
    /// the effect tick — the Regeneration heal — BEFORE its single compare).
    /// While the pop is unresolved (`pending_pop_health_at` set and health
    /// still the pop value), a food-tick compare that runs before that sync
    /// must behave as if the pop has not happened: the pre-heal post-pop
    /// health is never sendable, so the delta is suppressed and the
    /// effects/pending-pop branch carries that doTick's health sync (its
    /// `health_packet` also carries the current food/saturation, so no
    /// food-only delta is lost). With no pending pop, food-only deltas
    /// (starvation/saturation flips) still emit.
    pub fn food_sync(&mut self) -> Option<Vec<u8>> {
        let sat_zero = self.saturation == 0.0;
        let pop_unresolved =
            self.pending_pop_health_at.is_some() && self.pending_pop_health == Some(self.health);
        if !pop_unresolved
            && (self.health != self.last_sent_health
                || self.food != self.last_sent_food
                || sat_zero != self.last_sent_sat_zero)
        {
            Some(self.health_packet())
        } else {
            None
        }
    }
    /// `GameRules.NATURAL_HEALTH_REGENERATION` of the current world.
    pub(crate) fn natural_regeneration(&self) -> bool {
        self.rules
            .bool(crate::gamerules::Rule::NaturalHealthRegeneration)
    }
    pub fn add_exhaustion(&mut self, amount: f32, now: Instant) -> bool {
        if !self.survival || self.dead || !amount.is_finite() || amount <= 0. {
            return false;
        }
        // `FoodData.addExhaustion`: pure accumulation capped at 40; the
        // strict `> 4.0` drain happens once per tick in `food_tick`, so
        // nothing syncs here (vanilla sends no SetHealth from these sites).
        self.exhaustion = (self.exhaustion + amount).min(40.);
        self.arm_food_tick(now);
        false
    }
    /// `Player.actuallyHurt`'s `causeFoodExhaustion(type.exhaustion)`
    /// followed by the SAME tick's `FoodData.tick` drain: the damage's own
    /// SetHealth (sent right after) must carry the post-drain values, as
    /// vanilla's single doTick packet does. One strict `> 4.0` chunk only;
    /// further chunks drain on following food ticks.
    pub fn add_exhaustion_drain(&mut self, amount: f32, now: Instant) {
        if !self.survival || self.dead || !amount.is_finite() || amount <= 0. {
            return;
        }
        self.exhaustion = (self.exhaustion + amount).min(40.);
        if self.exhaustion > 4.0 {
            self.exhaustion -= 4.0;
            if self.saturation > 0.0 {
                self.saturation = (self.saturation - 1.0).max(0.0);
            } else if self.rules.difficulty() != 0 {
                self.food = (self.food - 1).max(0);
            }
        }
        self.arm_food_tick(now);
    }
    /// The `FoodData.tick` exhaustion-drain half: one strict `> 4.0` chunk,
    /// saturation first, food only outside Peaceful. Returns whether the
    /// drain changed food/saturation (the `ServerPlayer.doTick` SetHealth
    /// condition also covers health and the saturation-zero flag, so the
    /// caller compares against the last-sent state via `food_sync`).
    fn drain_exhaustion_chunk(&mut self) -> bool {
        if self.exhaustion <= 4.0 {
            return false;
        }
        self.exhaustion -= 4.0;
        if self.saturation > 0.0 {
            self.saturation = (self.saturation - 1.0).max(0.0);
            return true;
        }
        if self.rules.difficulty() != 0 {
            self.food = (self.food - 1).max(0);
            return true;
        }
        false
    }
    pub fn next_survival_deadline(&self) -> Option<Instant> {
        let eat = self.active_use.and_then(|u| u.finish_at);
        let chew = self.active_use.and_then(|u| u.chew_at);
        [
            eat,
            chew,
            self.use_clear_flags_at,
            self.food_tick_at,
            self.effects.next_due(),
            self.shield_cooldown_until,
            self.absorption_sync_at,
            self.pending_pop_health_at,
            self.combat_recheck_at(),
        ]
        .into_iter()
        .flatten()
        .min()
    }
    pub fn reset(&mut self, now: Instant, spawn: [f64; 3]) {
        self.close_menu();
        let chests = self.chests.clone();
        let furnaces = self.furnaces.clone();
        let crafting = self.crafting;
        let next_window = self.next_window;
        let notices = self.notices.clone();
        let terrain = self.terrain.clone();
        let blocks = self.blocks.clone();
        let combat_enabled = self.combat_enabled;
        let survival = self.survival;
        let clock_id = self.clock_id;
        let damage_types = self.damage_types;
        let rules = Arc::clone(&self.rules);
        let respawn_pos = self.respawn_pos;
        let respawn_dim = self.respawn_dim;
        let respawn_yaw = self.respawn_yaw;
        let mode = self.mode;
        let trace = self.trace;
        let charge_floor = self.charge_floor;
        let epoch = self.origin;
        let item_config = self.item_config;
        let account = self.account.clone();
        let inventory = self.inventory.clone();
        let stats_deaths = self.stats_deaths;
        let stats_rest_at = self.stats_rest_at;
        let stats_alive_at = self.stats_alive_at;
        let stats_values = std::mem::take(&mut self.stats_values);
        let stats_dirty = std::mem::take(&mut self.stats_dirty);
        let stats_sent_deaths = self.stats_sent_deaths;
        let stats_sent_kills = self.stats_sent_kills;
        let player = self.player.respawned(now, self.mode == 3);
        *self = Self::new(now, spawn);
        self.player = player;
        self.chests = chests;
        self.furnaces = furnaces;
        self.crafting = crafting;
        self.next_window = next_window;
        self.notices = notices;
        self.terrain = terrain;
        self.blocks = blocks;
        self.combat_enabled = combat_enabled;
        self.survival = survival;
        self.clock_id = clock_id;
        self.damage_types = damage_types;
        // `ServerStatsCounter` lives on the player across the respawn:
        // deaths and both custom timers survive (`restoreFrom`). The
        // recorded damage stats and their dirty set survive too (the
        // counter object is not replaced).
        self.stats_deaths = stats_deaths;
        self.stats_rest_at = stats_rest_at;
        self.stats_alive_at = stats_alive_at;
        self.stats_values = stats_values;
        self.stats_dirty = stats_dirty;
        self.stats_sent_deaths = stats_sent_deaths;
        self.stats_sent_kills = stats_sent_kills;
        // `ServerPlayer.restoreFrom`: `keep_inventory` keeps the inventory
        // whatever the configured death policy.
        let keep = item_config.policy != InventoryPolicy::ArenaKit
            && rules.bool(crate::gamerules::Rule::KeepInventory);
        self.rules = rules;
        self.respawn_pos = respawn_pos;
        self.respawn_dim = respawn_dim;
        self.respawn_yaw = respawn_yaw;
        self.mode = mode;
        self.item_config = item_config;
        self.account = account;
        if item_config.policy == InventoryPolicy::ItemsKeep || keep {
            self.inventory = inventory;
        } else if item_config.policy == InventoryPolicy::ItemsClear {
            self.inventory.slots.fill(Item::Empty);
        } else if self.blocks.is_some() {
            self.build_kit();
        }
        self.trace = trace;
        self.charge_floor = charge_floor;
        self.origin = epoch;
        self.motion_tick = self.tick(now);
        self.charge_origin = self.motion_tick;
        // Respawn keeps the survival flag; a fresh `FoodData` still ticks
        // every server tick (`ServerPlayer.doTick`).
        self.arm_food_tick(now);
    }

    pub(crate) fn open_chest_with(
        &mut self,
        at: [i32; 3],
        partner: Option<[i32; 3]>,
        left_first: bool,
    ) -> Option<Vec<Vec<u8>>> {
        if self.menu.is_some() {
            return None;
        }
        let next_window = self.next_window.checked_add(1)?;
        let menu =
            self.chests
                .as_ref()?
                .open_with_partner(at, partner, left_first, self.next_window)?;
        self.next_window = next_window;
        self.inventory.clear_drag();
        self.inventory.changed();
        let header = if menu.is_double() {
            smolmc_protocol_777::pvp::open_double_chest(menu.id)
        } else {
            smolmc_protocol_777::pvp::open_chest(menu.id)
        };
        let packets = vec![header, menu.contents(&self.inventory)];
        self.menu = Some(OpenMenu::Chest(menu));
        Some(packets)
    }

    pub(crate) fn open_crafting(&mut self, position: [i32; 3]) -> Option<Vec<Vec<u8>>> {
        if self.menu.is_some() {
            return None;
        }
        let id = self.next_window;
        self.next_window = id.checked_add(1)?;
        let menu = OpenMenu::Crafting(crate::crafting::Menu { position, id });
        self.inventory.clear_drag();
        self.inventory.changed();
        let (limited, known) = self.book_gate();
        let packets = vec![
            smolmc_protocol_777::pvp::open_crafting_table(id),
            menu.contents(&self.inventory, limited, known),
        ];
        self.menu = Some(menu);
        Some(packets)
    }

    pub(crate) fn close_menu(&mut self) -> Option<i32> {
        let menu = self.menu.take();
        self.inventory.clear_drag();
        if menu.is_some() || self.crafting {
            self.inventory
                .apply(&smolmc_protocol_777::pvp::Action::Close);
        }
        if self.crafting && matches!(menu, None | Some(OpenMenu::Crafting(_))) {
            self.inventory.return_crafting();
        }
        menu.map(|menu| menu.id())
    }

    pub(crate) fn open_furnace(&mut self, at: [i32; 3], now: Instant) -> Option<Vec<Vec<u8>>> {
        if self.menu.is_some() {
            return None;
        }
        let next = self.next_window.checked_add(1)?;
        let menu = self.furnaces.as_ref()?.open(at, self.next_window, now)?;
        self.next_window = next;
        self.inventory.clear_drag();
        self.inventory.changed();
        let packets = menu.initial(&self.inventory);
        self.menu = Some(OpenMenu::Furnace(menu));
        Some(packets)
    }

    pub(crate) fn furnace_updates(&mut self, now: Instant) -> (Option<Instant>, Vec<Vec<u8>>) {
        // `AbstractContainerMenu.stillValid` / `ServerPlayer.closeContainer`:
        // when the furnace block entity is removed (broken) the menu closes
        // for every open viewer (`AbstractFurnaceBlockEntity` is gone; the
        // viewers' menus can no longer resolve their container).
        if let Some(OpenMenu::Furnace(menu)) = &self.menu
            && !self
                .furnaces
                .as_ref()
                .is_some_and(|furnaces| furnaces.contains(menu.position()))
            && let Some(window) = self.close_menu()
        {
            return (
                None,
                vec![
                    smolmc_protocol_777::pvp::close_menu(window),
                    self.inventory_packet(),
                ],
            );
        }
        match &mut self.menu {
            Some(OpenMenu::Furnace(menu)) => menu.update(&mut self.inventory, now),
            Some(OpenMenu::Brewing(menu)) => menu.update(&mut self.inventory, now),
            _ => (None, Vec::new()),
        }
    }

    pub(crate) fn open_brewing(&mut self, at: [i32; 3], now: Instant) -> Option<Vec<Vec<u8>>> {
        if self.menu.is_some() {
            return None;
        }
        let next = self.next_window.checked_add(1)?;
        if self.brewing.is_none() {
            self.brewing = Some(Arc::new(crate::brewing::BrewingStands::default()));
        }
        let menu = Arc::clone(self.brewing.as_ref()?).open(at, self.next_window, now)?;
        self.next_window = next;
        self.inventory.clear_drag();
        self.inventory.changed();
        let packets = menu.initial(&self.inventory);
        self.menu = Some(OpenMenu::Brewing(menu));
        Some(packets)
    }

    pub(crate) fn inventory_packet(&self) -> Vec<u8> {
        let (limited, known) = self.book_gate();
        self.menu.as_ref().map_or_else(
            || {
                if self.crafting {
                    crate::crafting::personal_contents(&self.inventory, limited, known)
                } else {
                    self.inventory.packet()
                }
            },
            |menu| menu.contents(&self.inventory, limited, known),
        )
    }

    /// `(LIMITED_CRAFTING, known display ids)` for the crafting result gate
    /// (`RecipeCraftingHolder.setRecipeUsed`).
    pub(crate) fn book_gate(&self) -> (bool, &[u16]) {
        (
            self.rules.bool(crate::gamerules::Rule::LimitedCrafting),
            &self.recipe_book.known,
        )
    }

    pub(crate) fn storage_position(&self) -> [f64; 3] {
        self.known_position
    }
    pub(crate) fn rendered_block(&self, at: [i32; 3], material: smolmc_world::Material) -> i32 {
        self.furnaces.as_ref().map_or_else(
            || material.state(),
            |furnaces| furnaces.rendered_state(at, material),
        )
    }
    pub(crate) fn menu_in_reach(&self, crouching: bool) -> bool {
        match &self.menu {
            Some(OpenMenu::Chest(menu)) => {
                let pos = menu.position();
                menu.in_reach(self.known_position, crouching)
                    && self.chests.as_ref().is_some_and(|c| {
                        c.contains(pos) && menu.partner().is_none_or(|p| c.contains(p))
                    })
                    && self.terrain.as_ref().is_none_or(|t| {
                        !t.block([pos[0], pos[1] + 1, pos[2]]).solid()
                            && menu
                                .partner()
                                .is_none_or(|p| !t.block([p[0], p[1] + 1, p[2]]).solid())
                    })
            }
            Some(OpenMenu::Crafting(menu)) => {
                menu_block_in_reach(menu.position, self.known_position, crouching)
                    && self.terrain.as_ref().is_some_and(|terrain| {
                        terrain.block(menu.position) == smolmc_world::Material::CraftingTable
                    })
            }
            Some(OpenMenu::Furnace(menu)) => {
                menu_block_in_reach(menu.position(), self.known_position, crouching)
                    && self
                        .furnaces
                        .as_ref()
                        .is_some_and(|furnaces| furnaces.contains(menu.position()))
            }
            Some(OpenMenu::Brewing(menu)) => {
                menu_block_in_reach(menu.position(), self.known_position, crouching)
                    && self.terrain.as_ref().is_some_and(|terrain| {
                        terrain.block(menu.position()).info().name == "minecraft:brewing_stand"
                    })
            }
            None => false,
        }
    }

    pub(crate) fn close_expired_menu(&mut self, crouching: bool) -> Option<[Vec<u8>; 2]> {
        if self.menu.is_some() && !self.menu_in_reach(crouching) {
            self.close_menu().map(|window| {
                [
                    smolmc_protocol_777::pvp::close_menu(window),
                    self.inventory_packet(),
                ]
            })
        } else {
            None
        }
    }
    pub fn can_crit(&self, pose: EntitySnapshot, now: Instant) -> bool {
        self.attack_strength(now) > 0.9
            && self.effective_fall_distance(now) > 0.
            && !pose.on_ground
            && !pose.sprinting
            && (self.terrain.is_some() || pose.position[1] > 64.01)
    }
    pub fn finish_tick(&mut self) {
        if !self.moved_this_tick {
            self.known_movement = [0.; 3];
        }
        self.moved_this_tick = false;
    }
    /// `Player.tick` clears `onGround` for passengers: one full player tick
    /// into the ride, the player is never on ground (a hit in the packet gap
    /// right after the mount still stands).
    pub fn ride_cleared_ground(&self, now: Instant) -> bool {
        self.vehicle.is_some()
            && self
                .mounted_at
                .is_some_and(|t| now.duration_since(t) >= Duration::from_millis(100))
    }
    pub fn classify(&self, pose: EntitySnapshot, now: Instant) -> AttackKind {
        self.classify_with(pose, now, self.known_movement)
    }
    /// [`classify`] with the known movement captured at the attack packet's
    /// own handling time. The hub applies actions after the connection loop
    /// has already run the packet's `ClientTickEnd` zeroing, so the live
    /// field can be newer than the packet; vanilla handles packets strictly
    /// in order (`ServerGamePacketListenerImpl.handleClientTickEnd`).
    pub fn classify_with(
        &self,
        pose: EntitySnapshot,
        now: Instant,
        packet_known: [f64; 3],
    ) -> AttackKind {
        if self.attack_strength(now) <= 0.9 {
            return AttackKind::Weak;
        }
        if pose.sprinting {
            return AttackKind::Knockback;
        }
        // `canCriticalAttack`: a passenger never crits (`!isPassenger()`).
        if self.vehicle.is_none() && self.can_crit(pose, now) {
            return AttackKind::Critical;
        }
        let limit = self.sweep_speed_limit();
        // `ServerPlayer.getKnownMovement`: a passenger whose vehicle it does
        // not control uses the vehicle's delta movement.
        let known = if self.vehicle.is_some() {
            self.vehicle_motion
        } else {
            packet_known
        };
        if pose.on_ground
            && known[0].powi(2) + known[2].powi(2) < limit * limit
            && self.inventory.main().sword()
        {
            return AttackKind::Sweep;
        }
        AttackKind::Strong
    }
    /// `Player.isSweepAttack`'s `Mth.square((double) getSpeed() * 2.5D)`
    /// speed: the MOVEMENT_SPEED attribute base (`Player.createAttributes`)
    /// times the Speed/Slowness `ADD_MULTIPLIED_TOTAL` modifiers
    /// (`MobEffect.AttributeTemplate.create`: amount × (amplifier + 1)),
    /// then the `(float)` cast `getSpeed()` applies before the ×2.5.
    fn sweep_speed_limit(&self) -> f64 {
        let mut v = 0.10000000149011612_f64;
        if let Some(amp) = self.effects.amplifier(crate::effects::EffectKind::Speed) {
            v *= 1. + 0.20000000298023224 * (f64::from(amp) + 1.);
        }
        if let Some(amp) = self.effects.amplifier(crate::effects::EffectKind::Slowness) {
            v *= 1. - 0.15000000596046448 * (f64::from(amp) + 1.);
        }
        (v as f32) as f64 * 2.5
    }
    pub fn pose(&mut self, pose: EntitySnapshot, now: Instant) {
        let position = pose.position;
        let moved_up = position[1] > self.previous_y;
        // `handlePlayerPositionChange` reads `player.onGround()` — the
        // ground state the PREVIOUS packet's `setOnGroundWithMovement`
        // stored. Capture it before `advance_motion` re-derives
        // `motion_ground` from the terrain probe (an airborne rise would
        // otherwise read false and silently kill the jump branch).
        let ground_before = self.motion_ground;
        self.known_movement = std::array::from_fn(|i| position[i] - self.known_position[i]);
        self.known_position = position;
        self.moved_this_tick = true;
        let tick = self.tick(now);
        if self.effects.resets_fall_distance() && tick != self.fall_tick {
            self.fall_distance = 0.;
        }
        self.fall_tick = tick;
        // `Entity.checkFallDamage`: a downward move adds to the fall
        // distance; the move packet's own `onGround` flag resets it
        // (`doCheckFallDamage` → `checkFallDamage`), and an upward move
        // resets via `resetFallDistance` (`handlePlayerPositionChange`).
        // The terrain probe never gates a server player's fall:
        // `canCriticalAttack` reads the same packet flag through
        // `onGround()`, which `setOnGroundWithMovement` sets from the
        // packet.
        if pose.on_ground {
            self.fall_distance = 0.;
        } else if position[1] < self.previous_y {
            self.fall_distance += self.previous_y - position[1];
        } else if position[1] > self.previous_y {
            self.fall_distance = 0.;
        }
        self.previous_y = position[1];
        self.advance_motion(now);
        // Server movement handling invokes jumpFromGround on a rising departure.
        // Client displacement is known movement, never the server motion vector.
        if ground_before && !pose.on_ground && moved_up {
            // `LivingEntity.aiStep` → `ServerPlayer.jumpFromGround`:
            // `causeFoodExhaustion(isSprinting() ? 0.2 : 0.05)`.
            self.add_exhaustion(if pose.sprinting { 0.2 } else { 0.05 }, now);
            self.velocity[1] = self.velocity[1].max(0.42_f32 as f64);
            if pose.sprinting {
                let axes = yaw_axes(pose.rotation[0]);
                self.velocity[0] += axes[0] * 0.2;
                self.velocity[2] += axes[1] * 0.2;
            }
        }
        self.motion_y = position[1];
        // `setOnGroundWithMovement` (handlePlayerPositionChange): the move
        // packet's `onGround` flag is the server's ground state —
        // `canCriticalAttack`/`isSweepAttack` read it, never the terrain
        // probe. The connection mirror's probe-based flag must not
        // override it (classification reads `motion_state().2`).
        self.motion_ground = pose.on_ground;
        // Classic arena policy: settle contact before a same-phase hit. An
        // airborne falling vector must not survive a confirmed roof landing.
        // This is the ordinary post-contact vanilla gravity/drag value; the
        // knockback equation itself and airborne Y handling stay unchanged.
        let resting_y = -0.08 * 0.98_f32 as f64;
        if self.motion_ground && self.velocity[1] < resting_y {
            self.velocity[1] = resting_y;
        }
    }
    /// `packet_on_ground` is the move packet's `onGround` flag
    /// (`ServerboundMovePlayerPacket.Pos`): `handlePlayerPositionChange`
    /// gates `onClimbable()` on it and `doCheckFallDamage` clears
    /// `lastClimbablePos` with it, independent of the terrain probe.
    pub fn pose_survival(
        &mut self,
        pose: EntitySnapshot,
        now: Instant,
        packet_on_ground: bool,
    ) -> (f32, bool) {
        // Consume any flag left by a non-move armer (fixture op, game-mode
        // change, damage path) so only THIS packet's own exhaustion hooks
        // trigger the move-path drain/sync.
        self.food_move_armed = false;
        let prev_pos = self.known_position;
        let prev_fall = self.fall_distance;
        // `setOnGroundWithMovement` (handlePlayerPositionChange): the
        // packet's own `onGround` flag is the ground state `pose`/
        // `canCriticalAttack`/`isSweepAttack` consume; the connection
        // mirror's terrain-probe flag in the replica snapshot must not
        // override it.
        let mut pose = pose;
        pose.on_ground = packet_on_ground;
        self.pose(pose, now);
        let in_climbable_or_water = self.terrain.as_ref().is_some_and(|t| {
            let bx = pose.position[0].floor() as i32;
            let bz = pose.position[2].floor() as i32;
            let by0 = pose.position[1].floor() as i32;
            let by1 = (pose.position[1] + 0.9).floor() as i32;
            t.block([bx, by0, bz]).is_ladder()
                || t.block([bx, by1, bz]).is_ladder()
                || t.block([bx, by0, bz]).is_water()
                || t.block([bx, by1, bz]).is_water()
        });
        if let Some(t) = &self.terrain {
            let feet = [
                pose.position[0].floor() as i32,
                pose.position[1].floor() as i32,
                pose.position[2].floor() as i32,
            ];
            // `ServerGamePacketListenerImpl.handleMovePlayer` evaluates
            // `onClimbable` for a packet that is not on the ground (the
            // packet's flag, not the terrain probe).
            if !packet_on_ground && let Some(location) = climbable_location(t, feet) {
                self.last_climbable = Some(location);
            }
            self.in_water = t.block(feet).is_water();
        }
        if in_climbable_or_water {
            self.fall_distance = 0.;
        }
        if !self.survival || self.dead {
            return (0., false);
        }
        let supported = self
            .terrain
            .as_ref()
            .map_or(pose.position[1] <= 64.01, |t| {
                t.grounded(pose.position, pose.crouching)
            });
        let mut fall_damage = 0.;
        let landed_fall = prev_fall + (prev_pos[1] - pose.position[1]).max(0.);
        // `Entity.checkFallDamage` (`Entity.java:1673-1689`): damage applies
        // only when the PACKET reports onGround=true (the client flag, never
        // the terrain probe — a position resting on terrain while reporting
        // off-ground keeps its fallDistance); the landing block's `fallOn`
        // then modifies the fall (HayBlock 0.2, SlimeBlock 0.0, BED
        // `fallDistanceReduction(0.5F)` pre-multiplies fd), and the packet's
        // own reset above clears the distance.
        if packet_on_ground && landed_fall > 0. && !in_climbable_or_water {
            let mut effective_fall = landed_fall;
            let mut dmg_mod = 1.0_f64;
            if let Some(t) = &self.terrain {
                let bx = pose.position[0].floor() as i32;
                let bz = pose.position[2].floor() as i32;
                let feet = t.block([bx, pose.position[1].floor() as i32, bz]);
                // `Entity.getOnPosLegacy` (`Entity.java:1125-1127`): the
                // landing-block probe is floor(y − 0.2), not floor(y − 0.05)
                // (frac(y) ∈ [0.05, 0.2) would miss the block below).
                let under = t.block([bx, (pose.position[1] - 0.2).floor() as i32, bz]);
                if feet.is_hay_block() || under.is_hay_block() {
                    dmg_mod = 0.2;
                } else if feet.is_slime_block() || under.is_slime_block() {
                    dmg_mod = 0.0;
                } else if feet.is_bed() || under.is_bed() {
                    effective_fall *= 0.5;
                }
            }
            // `LivingEntity.calculateFallDamage` (`LivingEntity.java:1962-1970`):
            // floor(power × modifier × FALL_DAMAGE_MULTIPLIER) with power =
            // max(0, fd + 1e-6 − SAFE_FALL_DISTANCE); the base 3.0 carries
            // JUMP_BOOST's ADD_VALUE `1.0 × (amp + 1)`.
            // FALL_DAMAGE_MULTIPLIER stays 1.0 (no effect modifies it here).
            let safe = self.effects.safe_fall_distance();
            let power = ((effective_fall + 1.0e-6) - safe).max(0.);
            fall_damage = (power * dmg_mod).floor() as i32 as f32;
            if fall_damage > 0. {
                self.pending_fall = Some((landed_fall as f32, self.fall_location()));
            }
        }
        // `checkFallDamage` clears `lastClimbablePos` on the ground, after
        // the fall damage. The ground flag is the packet's `onGround`
        // (`handlePlayerPositionChange` → `doCheckFallDamage`) or a
        // descending move that collided (`Entity.move`'s
        // `verticalCollisionBelow`), never the terrain probe alone: a
        // horizontal packet keeps the client's flag, so a position resting
        // on terrain while reporting off-ground keeps its climbable.
        if packet_on_ground || (pose.position[1] < prev_pos[1] && supported) {
            self.last_climbable = None;
        }
        let dx = pose.position[0] - prev_pos[0];
        let dy = pose.position[1] - prev_pos[1];
        let dz = pose.position[2] - prev_pos[2];
        // `ServerPlayer.checkMovementStatistics` (the on-foot move-packet
        // caller, `ServerGamePacketListenerImpl:1363`): branch order
        // isSwimming → eye-in-water → in-water → onClimbable → onGround,
        // gated `!isPassenger() && !didNotMove` (all deltas exactly 0).
        // SmolMC has no swimming input flag, so the swim branch falls
        // through to the eye/feet water probes. Exhaustion accrues without
        // an immediate SetHealth (vanilla syncs only at the next
        // `FoodData.tick`).
        if self.vehicle.is_none() && !(dx == 0. && dy == 0. && dz == 0.) {
            let probe = |pos: [f64; 3]| -> bool {
                self.terrain.as_ref().is_some_and(|t| {
                    t.block([
                        pos[0].floor() as i32,
                        pos[1].floor() as i32,
                        pos[2].floor() as i32,
                    ])
                    .is_water()
                })
            };
            let eye_y = pose.position[1] + if pose.crouching { 1.27 } else { 1.62 };
            let eye_in_water = probe([pose.position[0], eye_y, pose.position[2]]);
            if eye_in_water || self.in_water {
                // Swim / water-walking: `0.01 * round(cm) * 0.01`.
                let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                let cm = (dist as f32 * 100.0f32).round() as i32;
                if cm > 0 {
                    self.add_exhaustion(0.01f32 * cm as f32 * 0.01f32, now);
                }
            } else if packet_on_ground {
                // Ground: sprint `0.1 * cm * 0.01`, walk/crouch 0.0.
                if pose.sprinting {
                    let dist = (dx * dx + dz * dz).sqrt();
                    let cm = (dist as f32 * 100.0f32).round() as i32;
                    if cm > 0 {
                        self.add_exhaustion(0.1f32 * cm as f32 * 0.01f32, now);
                    }
                }
            }
        }
        (fall_damage, false)
    }
    pub fn motion_state(&self) -> ([f64; 3], f64, bool) {
        (self.velocity, self.motion_y, self.motion_ground)
    }
    pub fn reposition(&mut self, now: Instant, spawn: [f64; 3]) {
        self.mining = None;
        self.delayed_block.clear();
        self.velocity = [0.; 3];
        self.motion_y = spawn[1];
        self.motion_ground = self
            .terrain
            .as_ref()
            .map_or(spawn[1] <= 64.01, |t| t.grounded(spawn, false));
        self.motion_tick = self.tick(now);
        self.previous_y = spawn[1];
        self.known_position = spawn;
        self.known_movement = [0.; 3];
        self.fall_distance = 0.;
        self.moved_this_tick = false;
    }
    /// Lazy flat-stone subset of LivingEntity.travelInAir. No player/world timer.
    pub fn advance_motion(&mut self, now: Instant) {
        let tick = self.tick(now);
        let elapsed = tick.saturating_sub(self.motion_tick);
        self.motion_tick = tick;
        // At the supported height/speed bounds 256 ticks suffice to land and
        // settle below vanilla's zero thresholds; bound work after long idles.
        for _ in 0..elapsed.min(256) {
            if self.velocity[0].powi(2) + self.velocity[2].powi(2) < 9e-6 {
                self.velocity[0] = 0.;
                self.velocity[2] = 0.;
            }
            if self.velocity[1].abs() < 0.003 {
                self.velocity[1] = 0.;
            }
            let friction = if self.motion_ground {
                (0.6_f32 * 0.91_f32) as f64
            } else {
                0.91_f32 as f64
            };
            if let Some(terrain) = &self.terrain {
                let [water, lava] = fluid_depths(terrain, self.known_position, 0.3, 1.8);
                if let Some(resolved) = smolmc_world::collision::resolve(
                    self.known_position,
                    self.velocity,
                    false,
                    false,
                    |p| terrain.block(p),
                ) {
                    for axis in 0..3 {
                        if (resolved.delta[axis] - self.velocity[axis]).abs() > 1e-7 {
                            self.velocity[axis] = 0.;
                        }
                    }
                    // Classify from confirmed contact, not predicted next-step collision.
                    self.motion_ground = terrain.grounded(self.known_position, false);
                }
                let (horizontal, vertical, gravity) = if water > 0.0 {
                    let drag = if self.pose_flags & 8 != 0 { 0.9 } else { 0.8 };
                    (drag, 0.8, 0.005)
                } else if lava > 0.0 {
                    (0.5, if lava > 0.4 { 0.5 } else { 0.8 }, 0.02)
                } else {
                    (friction, f64::from(0.98_f32), 0.0)
                };
                self.velocity[0] *= horizontal;
                self.velocity[2] *= horizontal;
                self.velocity[1] = if water > 0.0 || lava > 0.0 {
                    self.velocity[1] * vertical - gravity
                } else {
                    (self.velocity[1] - 0.08) * f64::from(0.98_f32)
                };
                continue;
            }
            let accepted_y = self.motion_y;
            let next_y = accepted_y + self.velocity[1];
            if next_y < 64. {
                self.motion_y = 64.;
                self.motion_ground = true;
                self.velocity[1] = 0.;
            } else {
                self.motion_y = next_y;
                if self.velocity[1] != 0. {
                    self.motion_ground = false;
                }
            }
            // ServerGamePacketListenerImpl.tickPlayer restores the accepted
            // position after doTick, while retaining motion/collision results.
            self.motion_y = accepted_y;
            self.velocity[0] *= friction;
            self.velocity[2] *= friction;
            self.velocity[1] = (self.velocity[1] - 0.08) * 0.98_f32 as f64;
        }
    }
}
/// `LivingEntity.onClimbable` for the feet block: a `#climbable` block, or
/// an open trapdoor over a ladder facing the same way.
fn climbable_location(
    t: &smolmc_world::collision::TerrainSnapshot,
    feet: [i32; 3],
) -> Option<crate::death::FallLocation> {
    let block = t.block(feet);
    let name = block.block().name;
    if name.ends_with("_trapdoor") {
        let below = t.block([feet[0], feet[1] - 1, feet[2]]);
        return (block.property("open") == Some("true")
            && below.block().name == "minecraft:ladder"
            && below.property("facing") == block.property("facing"))
        .then_some(crate::death::FallLocation::Ladder);
    }
    crate::death::FallLocation::of_block(name)
}
pub(crate) fn fluid_surface(
    terrain: &smolmc_world::collision::TerrainSnapshot,
    pos: [i32; 3],
) -> Option<(bool, f64)> {
    let block = terrain.block(pos);
    let (lava, level) = if let Some(level) = block.lava_level() {
        (true, level)
    } else if let Some(level) = block.water_level() {
        (false, level)
    } else if block.has_fluid_state() {
        (false, 0)
    } else {
        return None;
    };
    let above = terrain.block([pos[0], pos[1] + 1, pos[2]]);
    let full = if lava {
        above.is_lava()
    } else {
        above.has_fluid_state() && !above.is_lava()
    };
    let amount = if level >= 8 { 8 } else { 8 - level };
    Some((
        lava,
        f64::from(pos[1]) + if full { 1.0 } else { f64::from(amount) / 9.0 },
    ))
}

pub(crate) fn fluid_depths(
    terrain: &smolmc_world::collision::TerrainSnapshot,
    position: [f64; 3],
    half_width: f64,
    height: f64,
) -> [f64; 2] {
    let [x, y, z] = position;
    let mut depths = [0.0_f64; 2];
    for bx in ((x - half_width + 0.001).floor() as i32)..=((x + half_width - 0.001).floor() as i32)
    {
        for by in ((y + 0.001).floor() as i32)..=((y + height - 0.001).floor() as i32) {
            for bz in ((z - half_width + 0.001).floor() as i32)
                ..=((z + half_width - 0.001).floor() as i32)
            {
                if let Some((lava, top)) = fluid_surface(terrain, [bx, by, bz]) {
                    let depth = &mut depths[usize::from(lava)];
                    *depth = depth.max(top - y);
                }
            }
        }
    }
    depths
}

pub fn in_reach(a: EntitySnapshot, b: EntitySnapshot) -> bool {
    in_attack_range(a, b, 3.0)
}
/// `Player.isWithinAttackRange(item, box, 3.0)` with the default
/// `AttackRange` (`entity_interaction_range`: 3, creative 5): the eye
/// (float eye height) to the target box, `sqrt(d²) <= range + 3`.
/// LIMIT: the box half-width `0.6F / 2` and the heights are Java floats
/// widened to double (`EntityDimensions.makeBoundingBox`: 0.30000001192
/// / 1.7999999523 / 1.5), not the nearest doubles 0.3 / 1.8 — the exact
/// 6.0 survival boundary depends on the widening.
pub fn in_attack_range(a: EntitySnapshot, b: EntitySnapshot, interaction_range: f64) -> bool {
    let eye = [
        a.position[0],
        a.position[1] + f64::from(if a.crouching { 1.27f32 } else { 1.62f32 }),
        a.position[2],
    ];
    let w = f64::from(0.6f32 / 2.0);
    let h = f64::from(if b.crouching { 1.5f32 } else { 1.8f32 });
    let min = [b.position[0] - w, b.position[1], b.position[2] - w];
    let max = [b.position[0] + w, b.position[1] + h, b.position[2] + w];
    eye.into_iter()
        .enumerate()
        .map(|(i, v)| (v - v.clamp(min[i], max[i])).powi(2))
        .sum::<f64>()
        .sqrt()
        <= interaction_range + 3.0
}
/// 1.19.4 Mth uses float multiplication/indexing for its 65536-entry table.
/// Compute only the selected entries, avoiding a retained 256 KiB table.
pub fn yaw_axes(yaw: f32) -> [f64; 2] {
    let radians = yaw * 0.017453292_f32;
    let sin = ((radians * 10430.378_f32) as i32 & 65535) as f64;
    let cos = ((radians * 10430.378_f32 + 16384_f32) as i32 & 65535) as f64;
    let entry = |index: f64| (index * std::f64::consts::PI * 2. / 65536.).sin() as f32 as f64;
    [-entry(sin), entry(cos)]
}
/// `LivingEntity.computeModifiedFriction` with modifier 1.0F (float math).
fn modified_friction(f: f32) -> f32 {
    (1.0f32 - (1.0f32 - f) * 1.0f32).clamp(0.0, 1.0)
}
/// `Mth.sin(double)`: `SIN[(int)((long)(i * 10430.378350470453D) & 65535L)]`,
/// computing only the selected table entry.
pub fn mth_sin(v: f64) -> f32 {
    let i = ((v * 10430.378350470453) as i64) & 65535;
    ((i as f64) / 10430.378350470453).sin() as f32
}
/// `Mth.cos(double)`: the sin table at `+16384` indices.
pub fn mth_cos(v: f64) -> f32 {
    let i = ((v * 10430.378350470453 + 16384.0) as i64) & 65535;
    ((i as f64) / 10430.378350470453).sin() as f32
}
/// `yRot * 0.017453292F` (float multiply), widened to double.
pub fn yaw_rad(yaw: f32) -> f64 {
    f64::from(yaw * 0.017453292f32)
}
/// One server-side travel step of a grounded, input-less victim on grass
/// (`aiStep` zeroing, then `travelInAir`). LIMIT: fixed grass friction; no
/// block/modifier friction yet.
pub fn grounded_player_travel(m: [f64; 3]) -> [f64; 3] {
    let mut m = m;
    if m[0] * m[0] + m[2] * m[2] < 9.0E-6 {
        m[0] = 0.0;
        m[2] = 0.0;
    }
    if m[1].abs() < 0.003 {
        m[1] = 0.0;
    }
    let friction = f64::from(modified_friction(0.6f32) * modified_friction(0.91f32));
    let vertical = f64::from(modified_friction(0.98f32));
    [m[0] * friction, (m[1] - 0.08) * vertical, m[2] * friction]
}
/// Preserve classic 1.19.4 packet precision inside the current LP-vector wire
/// envelope. Security/framing/encryption still use protocol 777 unchanged.
pub fn classic_velocity(v: [f64; 3]) -> [f64; 3] {
    v.map(|n| ((n.clamp(-3.9, 3.9) * 8000.) as i32) as f64 / 8000.)
}
pub fn directed_knockback(v: [f64; 3], mut away: [f64; 2], ground: bool, power: f64) -> [f64; 3] {
    // `LivingEntity.knockback`: the resistance-scaled power guards the
    // whole impulse — at power 0 the motion is left untouched (no
    // halving either).
    if power <= 0.0 {
        return v;
    }
    if away[0] * away[0] + away[1] * away[1] < 9.999999747378752E-6 {
        // Same bounded provider RNG already used by authentication, not bespoke
        // cryptography. Rare coincident positions use vanilla's triangular offsets.
        for _ in 0..16 {
            let mut bytes = [0u8; 32];
            if openssl::rand::rand_bytes(&mut bytes).is_err() {
                break;
            }
            let unit = |i: usize| {
                ((u64::from_be_bytes(bytes[i..i + 8].try_into().unwrap()) >> 11) as f64)
                    / (1u64 << 53) as f64
            };
            away = [(unit(0) - unit(8)) * 0.01, (unit(16) - unit(24)) * 0.01];
            if away[0] * away[0] + away[1] * away[1] >= 9.999999747378752E-6 {
                break;
            }
        }
        if away[0] * away[0] + away[1] * away[1] < 9.999999747378752E-6 {
            away = [1., 0.];
        }
    }
    let length = (away[0] * away[0] + away[1] * away[1]).sqrt();
    [
        v[0] / 2. + away[0] / length * power,
        if ground {
            (v[1] / 2. + power).min(0.4)
        } else {
            v[1]
        },
        v[2] / 2. + away[1] / length * power,
    ]
}
pub fn knockback(v: [f64; 3], a: EntitySnapshot, b: EntitySnapshot, power: f64) -> [f64; 3] {
    directed_knockback(
        v,
        [b.position[0] - a.position[0], b.position[2] - a.position[2]],
        b.on_ground,
        power,
    )
}
pub fn in_sweep(attacker: EntitySnapshot, primary: EntitySnapshot, other: EntitySnapshot) -> bool {
    let ph = if primary.crouching { 1.5 } else { 1.8 };
    let oh = if other.crouching { 1.5 } else { 1.8 };
    (0..3)
        .map(|i| (attacker.position[i] - other.position[i]).powi(2))
        .sum::<f64>()
        < 9.
        && (primary.position[0] - other.position[0]).abs() < 1.6
        && (primary.position[2] - other.position[2]).abs() < 1.6
        && other.position[1] < primary.position[1] + ph + 0.25
        && other.position[1] + oh > primary.position[1] - 0.25
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackKind {
    Weak,
    Strong,
    Critical,
    Sweep,
    Knockback,
}
impl AttackKind {
    pub fn sound(self) -> &'static str {
        match self {
            Self::Weak => "minecraft:entity.player.attack.weak",
            Self::Strong => "minecraft:entity.player.attack.strong",
            Self::Critical => "minecraft:entity.player.attack.crit",
            Self::Sweep => "minecraft:entity.player.attack.sweep",
            Self::Knockback => "minecraft:entity.player.attack.knockback",
        }
    }
}
#[derive(Debug)]
pub enum Delivery {
    Charged {
        payload: Box<Delivery>,
        charge: PacketCharge,
    },
    Batch(Vec<Delivery>),
    Items {
        world: smolmc_world::WorldId,
        visible: Arc<[i32]>,
        packets: Arc<[Vec<u8>]>,
    },
    TerrainCommitted {
        at: Instant,
        world: smolmc_world::WorldHandle,
        packets: Arc<[Vec<u8>]>,
    },
    Packets {
        entity: Option<i32>,
        packets: Arc<[Vec<u8>]>,
        at: Instant,
    },
    Died,
    SprintStopped,
    Respawn,
    Teleport([f64; 3]),
    /// `/teleport` to a location: rotation unchanged (relative Y_ROT and
    /// X_ROT flags, `TeleportCommand.performTeleport` without rotation).
    CommandTeleport([f64; 3]),
    GameMode(u8),
}
impl Delivery {
    pub fn packets(entity: Option<i32>, packets: Vec<Vec<u8>>) -> Self {
        Self::Packets {
            entity,
            packets: packets.into(),
            at: Instant::now(),
        }
    }
}
pub const QUEUE: usize = 32;
#[derive(Debug)]
pub struct PacketCharge {
    local: Arc<std::sync::atomic::AtomicUsize>,
    shared: Arc<std::sync::atomic::AtomicUsize>,
    bytes: usize,
}
impl PacketCharge {
    pub(crate) fn reserve(
        local: Arc<std::sync::atomic::AtomicUsize>,
        shared: Arc<std::sync::atomic::AtomicUsize>,
        bytes: usize,
    ) -> Option<Self> {
        use std::sync::atomic::Ordering::Relaxed;
        local
            .try_update(Relaxed, Relaxed, |n| {
                n.checked_add(bytes).filter(|n| *n <= 128 * 1024)
            })
            .ok()?;
        if shared
            .try_update(Relaxed, Relaxed, |n| {
                n.checked_add(bytes).filter(|n| *n <= 8 * 1024 * 1024)
            })
            .is_err()
        {
            local.fetch_sub(bytes, Relaxed);
            return None;
        }
        Some(Self {
            local,
            shared,
            bytes,
        })
    }
}
impl Drop for PacketCharge {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::Relaxed;
        self.local.fetch_sub(self.bytes, Relaxed);
        self.shared.fetch_sub(self.bytes, Relaxed);
    }
}
pub const ACTION_WINDOW: Duration = Duration::from_millis(50);

#[cfg(test)]
mod tests {
    use super::*;
    use smolmc_protocol_777::pvp::Action;
    #[test]
    fn combat_sender_budget_has_bounded_burst_and_refills_without_a_timer() {
        let now = Instant::now();
        let mut g = State::new(now, [0., 64., 0.]);
        for _ in 0..8 {
            assert!(g.admit_action(now));
        }
        assert!(!g.admit_action(now));
        assert!(g.admit_action(now + Duration::from_millis(32)));
    }
    #[test]
    fn sword_attack_classes_and_vanilla_knockback_equations() {
        let now = Instant::now();
        let mut g = State::new(now, [0., 64., 0.]);
        let mut pose = EntitySnapshot {
            position: [0., 64., 0.],
            rotation: [0.; 2],
            on_ground: true,
            crouching: false,
            sprinting: false,
        };
        assert_eq!(g.classify(pose, now), AttackKind::Sweep);
        g.known_movement = [0.3, 0., 0.];
        assert_eq!(g.classify(pose, now), AttackKind::Strong);
        pose.sprinting = true;
        assert_eq!(g.classify(pose, now), AttackKind::Knockback);
        pose.sprinting = false;
        pose.on_ground = false;
        pose.position[1] = 64.9;
        g.fall_distance = 0.1;
        assert_eq!(g.classify(pose, now), AttackKind::Critical);
        g.reset_charge(now);
        assert_eq!(g.classify(pose, now), AttackKind::Weak);
        let base = directed_knockback([0.2, -0.1, -0.3], [0., 1.], true, 0.4);
        for (a, b) in base.into_iter().zip([0.1, 0.35, 0.25]) {
            assert!((a - b).abs() < 1e-12);
        }
        let sprint = directed_knockback(base, yaw_axes(90.), true, 0.5);
        assert!((sprint[0] + 0.45).abs() < 1e-12);
        assert_eq!(sprint[1], 0.4);
        assert!((sprint[2] - 0.125).abs() < 1e-12);
        let airborne = directed_knockback([0.2, -0.1, -0.3], [0., 1.], false, 0.4);
        assert_eq!(airborne[1], -0.1);
        let mut target = pose;
        target.position = [0., 64., 1.];
        let mut near = target;
        near.position = [1., 64., 1.];
        assert!(in_sweep(pose, target, near));
        near.position = [3., 64., 1.];
        assert!(!in_sweep(pose, target, near));
    }
    #[test]
    fn charged_falling_critical_requires_descent_and_excludes_sprinting_or_ground() {
        let now = Instant::now();
        let mut g = State::new(now, [0., 64., 0.]);
        let mut pose = EntitySnapshot {
            position: [0., 65., 0.],
            rotation: [0.; 2],
            on_ground: false,
            crouching: false,
            sprinting: false,
        };
        g.pose(pose, now + Duration::from_millis(50));
        assert!(!g.can_crit(pose, now + Duration::from_millis(50)));
        pose.position[1] = 64.9;
        g.pose(pose, now + Duration::from_millis(100));
        assert!(g.can_crit(pose, now + Duration::from_millis(100)));
        assert_eq!(g.attack_damage(now + Duration::from_millis(100)) * 1.5, 9.);
        assert!(!g.can_crit(pose, now + Duration::from_millis(150)));
        pose.sprinting = true;
        assert!(!g.can_crit(pose, now + Duration::from_secs(1)));
        pose.sprinting = false;
        pose.on_ground = true;
        assert!(!g.can_crit(pose, now + Duration::from_secs(1)));
        pose.position = [0., 64., 0.];
        g.pose(pose, now + Duration::from_secs(1));
        assert_eq!(g.fall_distance, 0.);
    }
    #[test]
    fn flat_motion_is_separate_from_displacement_and_consecutive_hits_preserve_air_y() {
        let now = Instant::now();
        let mut g = State::new(now, [0., 64., 0.]);
        g.advance_motion(now + Duration::from_millis(50));
        assert!((g.velocity[1] - -0.0784000015258789).abs() < 1e-14);
        let ground = directed_knockback(g.velocity, [0., 1.], true, 0.4000000059604645);
        assert!((ground[1] - 0.36080000519752503).abs() < 1e-14);
        let pose = EntitySnapshot {
            position: [0., 64.42, 0.],
            rotation: [0.; 2],
            on_ground: false,
            crouching: false,
            sprinting: false,
        };
        g.pose(pose, now + Duration::from_millis(50));
        assert_eq!(g.velocity[1], 0.42_f32 as f64);
        g.advance_motion(now + Duration::from_millis(100));
        assert!((g.velocity[1] - 0.33319999363422365).abs() < 1e-14);
        let air = directed_knockback(g.velocity, [0., 1.], false, 0.4000000059604645);
        assert_eq!(air[1], g.velocity[1]);
        // Receiving client positions neither overwrites motion with measured
        // delta nor gives every consecutive airborne hit another vertical jump.
        g.pose(
            EntitySnapshot {
                position: [0., 64.7532, 0.],
                ..pose
            },
            now + Duration::from_millis(100),
        );
        assert_eq!(g.velocity[1], air[1]);
        g.advance_motion(now + Duration::from_secs(300));
        assert_eq!(g.motion_y, 64.7532);
        assert!(g.velocity[1].is_finite());
    }
    #[test]
    fn server_landing_changes_knockback_even_before_the_next_client_position() {
        let now = Instant::now();
        let mut g = State::new(now, [8., 64.05, 8.]);
        g.velocity = [0., -0.2, 0.];
        g.advance_motion(now + Duration::from_millis(50));
        let (velocity, y, ground) = g.motion_state();
        assert_eq!(y, 64.05);
        assert!(ground);
        let resolved = directed_knockback(velocity, [0., 1.], ground, 0.4000000059604645);
        assert!((resolved[1] - 0.36080000519752503).abs() < 1e-14);
        assert!(directed_knockback(velocity, [0., 1.], false, 0.4000000059604645)[1] < 0.);
    }
    #[test]
    fn classic_ground_contact_prevents_marked_consecutive_hit_height_dip() {
        let now = Instant::now();
        let mut g = State::new(now, [0., 64.12, 0.]);
        g.velocity = [0., -0.30153472366278034, 0.];
        let pose = EntitySnapshot {
            position: [0., 64., 0.],
            rotation: [0.; 2],
            on_ground: true,
            crouching: false,
            sprinting: false,
        };
        g.pose(pose, now);
        let impulse = directed_knockback(g.velocity, [0., 1.], true, 0.4000000059604645);
        assert!((impulse[1] - 0.36080000519752503).abs() < 1e-14);
        assert_eq!(classic_velocity(impulse)[1], 0.36075);
        let mut air = State::new(now, [0., 65., 0.]);
        air.velocity = [0., -0.30153472366278034, 0.];
        air.pose(
            EntitySnapshot {
                position: [0., 64.12, 0.],
                on_ground: false,
                ..pose
            },
            now,
        );
        assert_eq!(
            directed_knockback(air.velocity, [0., 1.], false, 0.4)[1],
            -0.30153472366278034
        );
    }
    #[test]
    fn authoritative_inventory_pickup_shift_swap_and_invalid_revision_rejection() {
        let mut inv = Inventory::default();
        assert_eq!(inv.main(), Item::IronSword);
        assert_eq!(inv.off(), Item::Empty);
        assert!(inv.apply(&Action::Swap));
        assert_eq!(inv.main(), Item::Empty);
        assert_eq!(inv.off(), Item::IronSword);
        let before = inv.slots;
        assert!(!inv.apply(&Action::Click {
            state: -1,
            slot: 9,
            button: 0,
            kind: 0,
            changed: vec![],
            carried: None
        }));
        assert_eq!(inv.slots, before);
        assert!(inv.apply(&Action::Click {
            state: 1,
            slot: 9,
            button: 0,
            kind: 0,
            changed: vec![],
            carried: None
        }));
        assert_eq!(inv.cursor, Item::DiamondSword);
        assert!(inv.apply(&Action::Click {
            state: 2,
            slot: 36,
            button: 1,
            kind: 0,
            changed: vec![],
            carried: None
        }));
        assert_eq!(inv.main(), Item::DiamondSword);
        assert_eq!(inv.cursor, Item::Empty);
        assert!(!inv.apply(&Action::Click {
            state: 3,
            slot: 5,
            button: 0,
            kind: 0,
            changed: vec![],
            carried: None
        }));
        assert!(!inv.apply(&Action::Select(10)));
        let count = inv.slots.iter().filter(|i| **i != Item::Empty).count();
        for n in 0..100 {
            let revision = inv.revision;
            inv.apply(&Action::Click {
                state: revision,
                slot: 36,
                button: (n % 2) as u8,
                kind: 1,
                changed: vec![],
                carried: None,
            });
        }
        assert_eq!(
            inv.slots.iter().filter(|i| **i != Item::Empty).count(),
            count
        );
    }
    #[test]
    fn cooldown_quantized_ticks_and_hurt_difference_window() {
        let now = Instant::now();
        let mut g = State::new(now, [8., 65., 8.]);
        assert_eq!(g.attack_damage(now), 6.);
        assert!((g.attack_damage(now) - 1.20768).abs() < 0.0001);
        assert_eq!(g.attack_damage(now + Duration::from_millis(650)), 6.);
        assert_eq!(g.hurt(6., now, HitSource::default()), Some((6., true)));
        assert_eq!(
            g.hurt(6., now + Duration::from_millis(499), HitSource::default()),
            None
        );
        assert_eq!(
            g.hurt(7., now + Duration::from_millis(499), HitSource::default()),
            Some((1., false))
        );
        assert_eq!(g.health, 13.);
        assert_eq!(
            g.hurt(7., now + Duration::from_millis(500), HitSource::default()),
            Some((7., true))
        );
        assert_eq!(g.hurt(f32::NAN, now, HitSource::default()), None);
        g.hurt(20., now + Duration::from_secs(1), HitSource::default());
        assert!(g.dead);
        assert_eq!(g.health, 0.);
        assert_eq!(
            g.hurt(1., now + Duration::from_secs(2), HitSource::default()),
            None
        );
        g.reset(now + Duration::from_secs(3), [16., 65., 16.]);
        assert_eq!(g.health, 20.);
        assert!(!g.dead);
        assert_eq!(g.inventory.main(), Item::IronSword);
    }
    #[test]
    fn reach_uses_eye_to_aabb_and_knockback_is_finite() {
        let a = EntitySnapshot {
            position: [0., 64., 0.],
            rotation: [0.; 2],
            on_ground: true,
            crouching: false,
            sprinting: false,
        };
        let mut b = a;
        b.position = [0., 64., 3.];
        assert!(in_reach(a, b));
        b.position[2] = 6.31;
        assert!(!in_reach(a, b));
        b.position = [0., 64., 1.];
        assert_eq!(knockback([0.; 3], a, b, 0.4), [0., 0.4, 0.4]);
        assert!(knockback([0.; 3], a, a, 0.4).iter().all(|v| v.is_finite()));
    }
}
