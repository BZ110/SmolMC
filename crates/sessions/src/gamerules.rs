//! Per-world game rules, difficulty and default game mode.
//!
//! VANILLA: `unz/net/minecraft/world/level/gamerules/GameRules.java` (ids,
//! types, defaults and integer bounds of every rule; `max_minecart_speed`
//! needs the experimental `minecart_improvements` feature flag and is
//! therefore absent: 58 of the 59 registered rules are available), `GameRule.java` (`serialize` is
//! `toString`, `getCommandResult` is `b ? 1 : 0` or the integer itself,
//! `deserialize` parses with the rule's brigadier argument),
//! `world/Difficulty.java` (ids 0-3, `options.difficulty.<name>`) and
//! `server/dedicated/DedicatedServerProperties.java` (`difficulty` EASY).
//!
//! Storage is one fixed array of atomics per world, indexed by [`Rule`]:
//! a read is one relaxed load, with no lock and no allocation, so hot
//! paths (damage, regeneration, drops, the world clock) read rules
//! directly. Holders keep the world's `Arc` (a connection's gameplay
//! state, a replication instance); the registry below is only consulted
//! when a world is joined, switched or commanded.
use smolmc_world::WorldId;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering::Relaxed};
use std::sync::{Arc, LazyLock, RwLock};

/// Value domain of a rule (`GameRuleType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Bool,
    /// `IntegerArgumentType.integer(min, max)`.
    Int {
        min: i32,
        max: i32,
    },
}

/// One rule of `GameRules.java`.
#[derive(Debug)]
pub struct Def {
    pub id: &'static str,
    pub kind: Kind,
    pub default: i32,
}

const fn b(id: &'static str, default: bool) -> Def {
    Def {
        id,
        kind: Kind::Bool,
        default: default as i32,
    }
}
const fn i(id: &'static str, default: i32, min: i32, max: i32) -> Def {
    Def {
        id,
        kind: Kind::Int { min, max },
        default,
    }
}
const MAX: i32 = i32::MAX;

macro_rules! rules {
    ($($name:ident = $def:expr;)*) => {
        /// Rule ids: indexes into [`DEFS`] and every store, sorted by id
        /// string so that [`Rule::by_id`] is a binary search.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum Rule { $($name,)* }
        /// The 58 available rules, in [`Rule`] order.
        pub static DEFS: &[Def] = &[$($def,)*];
        impl Rule {
            pub const ALL: &[Rule] = &[$(Rule::$name,)*];
        }
    };
}

// `GameRules.java` lines 25-83 (`registerBoolean` / `registerInteger`).
rules! {
    AdvanceTime = b("advance_time", true);
    AdvanceWeather = b("advance_weather", true);
    AllowEnteringNetherUsingPortals = b("allow_entering_nether_using_portals", true);
    BlockDrops = b("block_drops", true);
    BlockExplosionDropDecay = b("block_explosion_drop_decay", true);
    CommandBlockOutput = b("command_block_output", true);
    CommandBlocksWork = b("command_blocks_work", true);
    DrowningDamage = b("drowning_damage", true);
    ElytraMovementCheck = b("elytra_movement_check", true);
    EnderPearlsVanishOnDeath = b("ender_pearls_vanish_on_death", true);
    EntityDrops = b("entity_drops", true);
    FallDamage = b("fall_damage", true);
    FireDamage = b("fire_damage", true);
    FireSpreadRadiusAroundPlayer = i("fire_spread_radius_around_player", 128, -1, MAX);
    ForgiveDeadPlayers = b("forgive_dead_players", true);
    FreezeDamage = b("freeze_damage", true);
    GlobalSoundEvents = b("global_sound_events", true);
    ImmediateRespawn = b("immediate_respawn", false);
    KeepInventory = b("keep_inventory", false);
    LavaSourceConversion = b("lava_source_conversion", false);
    LimitedCrafting = b("limited_crafting", false);
    LocatorBar = b("locator_bar", true);
    LogAdminCommands = b("log_admin_commands", true);
    MaxBlockModifications = i("max_block_modifications", 32768, 1, MAX);
    MaxCommandForks = i("max_command_forks", 65536, 0, MAX);
    MaxCommandSequenceLength = i("max_command_sequence_length", 65536, 0, MAX);
    MaxEntityCramming = i("max_entity_cramming", 24, 0, MAX);
    MaxSnowAccumulationHeight = i("max_snow_accumulation_height", 1, 0, 8);
    MobDrops = b("mob_drops", true);
    MobExplosionDropDecay = b("mob_explosion_drop_decay", true);
    MobGriefing = b("mob_griefing", true);
    NaturalHealthRegeneration = b("natural_health_regeneration", true);
    PlayerMovementCheck = b("player_movement_check", true);
    PlayersNetherPortalCreativeDelay = i("players_nether_portal_creative_delay", 0, 0, MAX);
    PlayersNetherPortalDefaultDelay = i("players_nether_portal_default_delay", 80, 0, MAX);
    PlayersSleepingPercentage = i("players_sleeping_percentage", 100, 0, MAX);
    ProjectilesCanBreakBlocks = b("projectiles_can_break_blocks", true);
    Pvp = b("pvp", true);
    Raids = b("raids", true);
    RandomTickSpeed = i("random_tick_speed", 3, 0, MAX);
    ReducedDebugInfo = b("reduced_debug_info", false);
    RespawnRadius = i("respawn_radius", 10, 0, MAX);
    SendCommandFeedback = b("send_command_feedback", true);
    ShowAdvancementMessages = b("show_advancement_messages", true);
    ShowDeathMessages = b("show_death_messages", true);
    SpawnMobs = b("spawn_mobs", true);
    SpawnMonsters = b("spawn_monsters", true);
    SpawnPatrols = b("spawn_patrols", true);
    SpawnPhantoms = b("spawn_phantoms", true);
    SpawnWanderingTraders = b("spawn_wandering_traders", true);
    SpawnWardens = b("spawn_wardens", true);
    SpawnerBlocksWork = b("spawner_blocks_work", true);
    SpectatorsGenerateChunks = b("spectators_generate_chunks", true);
    SpreadVines = b("spread_vines", true);
    TntExplodes = b("tnt_explodes", true);
    TntExplosionDropDecay = b("tnt_explosion_drop_decay", false);
    UniversalAnger = b("universal_anger", false);
    WaterSourceConversion = b("water_source_conversion", true);
}

pub const COUNT: usize = Rule::ALL.len();

impl Rule {
    pub fn def(self) -> &'static Def {
        &DEFS[self as usize]
    }
    pub fn id(self) -> &'static str {
        self.def().id
    }
    /// Looks up a short id (`pvp`) or a `minecraft:` identifier
    /// (`BuiltInRegistries.GAME_RULE`).
    pub fn by_id(id: &str) -> Option<Rule> {
        let short = id.strip_prefix("minecraft:").unwrap_or(id);
        DEFS.binary_search_by(|d| d.id.cmp(short))
            .ok()
            .map(|n| Rule::ALL[n])
    }
    /// `GameRule.serialize`: `Boolean.toString` / `Integer.toString`.
    pub fn serialize(self, value: i32) -> String {
        match self.def().kind {
            Kind::Bool => if value != 0 { "true" } else { "false" }.to_owned(),
            Kind::Int { .. } => value.to_string(),
        }
    }
    /// `GameRule.deserialize`: the rule's brigadier argument over the whole
    /// string (`BoolArgumentType` accepts exactly `true`/`false`;
    /// `IntegerArgumentType` a 32-bit integer inside the bounds).
    pub fn deserialize(self, text: &str) -> Option<i32> {
        match self.def().kind {
            Kind::Bool => match text {
                "true" => Some(1),
                "false" => Some(0),
                _ => None,
            },
            Kind::Int { min, max } => {
                // `StringReader.readInt`: `[0-9.-]` characters, then
                // `Integer.parseInt` (no `+`).
                if text.starts_with('+') {
                    return None;
                }
                let v: i32 = text.parse().ok()?;
                (min..=max).contains(&v).then_some(v)
            }
        }
    }
}

/// `Difficulty` ids and names.
pub const DIFFICULTIES: [&str; 4] = ["peaceful", "easy", "normal", "hard"];
/// `DedicatedServerProperties.difficulty` default.
pub const DEFAULT_DIFFICULTY: u8 = 1;
const NO_MODE: u8 = u8::MAX;

/// One world's rules and level settings.
pub struct GameRules {
    values: [AtomicI32; COUNT],
    difficulty: AtomicU8,
    difficulty_locked: AtomicBool,
    default_mode: AtomicU8,
}

impl Default for GameRules {
    fn default() -> Self {
        Self {
            values: std::array::from_fn(|n| AtomicI32::new(DEFS[n].default)),
            difficulty: AtomicU8::new(DEFAULT_DIFFICULTY),
            difficulty_locked: AtomicBool::new(false),
            default_mode: AtomicU8::new(NO_MODE),
        }
    }
}

impl GameRules {
    #[inline]
    pub fn get(&self, rule: Rule) -> i32 {
        self.values[rule as usize].load(Relaxed)
    }
    #[inline]
    pub fn bool(&self, rule: Rule) -> bool {
        self.get(rule) != 0
    }
    /// Stores `value` (already validated by the caller) and returns the
    /// previous value.
    pub fn set(&self, rule: Rule, value: i32) -> i32 {
        self.values[rule as usize].swap(value, Relaxed)
    }
    pub fn difficulty(&self) -> u8 {
        self.difficulty.load(Relaxed)
    }
    pub fn set_difficulty(&self, id: u8) {
        self.difficulty.store(id.min(3), Relaxed);
    }
    pub fn difficulty_locked(&self) -> bool {
        self.difficulty_locked.load(Relaxed)
    }
    pub fn set_difficulty_locked(&self, locked: bool) {
        self.difficulty_locked.store(locked, Relaxed);
    }
    /// `/defaultgamemode`: the game type new players get, if set.
    pub fn default_mode(&self) -> Option<u8> {
        let m = self.default_mode.load(Relaxed);
        (m != NO_MODE).then_some(m)
    }
    pub fn set_default_mode(&self, mode: u8) {
        self.default_mode.store(mode, Relaxed);
    }
    /// `ClientboundChangeDifficultyPacket(difficulty, locked)`: VarInt id
    /// (always one byte) and a boolean.
    pub fn difficulty_packet(&self) -> Vec<u8> {
        vec![0x0a, self.difficulty(), u8::from(self.difficulty_locked())]
    }
    /// `Player.hurtServer` difficulty scaling of a source that
    /// `scalesWithDifficulty` (float arithmetic in vanilla's order).
    /// Peaceful yields 0, which the caller treats as no hurt.
    pub fn scale_damage(&self, damage: f32) -> f32 {
        match self.difficulty() {
            0 => 0.0,
            1 => (damage / 2.0 + 1.0).min(damage),
            3 => damage * 3.0 / 2.0,
            _ => damage,
        }
    }
    /// Values that differ from the defaults, for persistence.
    pub fn changed(&self) -> impl Iterator<Item = (Rule, i32)> + '_ {
        Rule::ALL
            .iter()
            .map(|&r| (r, self.get(r)))
            .filter(|&(r, v)| v != r.def().default)
    }
    /// `Player.isInvulnerableTo` game-rule part for the damage types
    /// SmolMC deals: `IS_DROWNING` / `drowning_damage`, `IS_FIRE` /
    /// `fire_damage`, `IS_FALL` / `fall_damage`, `IS_FREEZING` /
    /// `freeze_damage`.
    pub fn blocks_damage(&self, class: DamageClass) -> bool {
        match class {
            DamageClass::Drowning => !self.bool(Rule::DrowningDamage),
            DamageClass::Fire => !self.bool(Rule::FireDamage),
            DamageClass::Fall => !self.bool(Rule::FallDamage),
            DamageClass::Freezing => !self.bool(Rule::FreezeDamage),
            DamageClass::Other => false,
        }
    }
}

/// The damage-type tags game rules consult (`data/minecraft/tags/
/// damage_type/{is_drowning,is_fire,is_fall,is_freezing}.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DamageClass {
    Drowning,
    Fire,
    Fall,
    Freezing,
    Other,
}

/// Rules of worlds that have none yet: a shared default, so building a
/// gameplay state allocates nothing.
pub static DEFAULT: LazyLock<Arc<GameRules>> = LazyLock::new(Arc::default);

static REGISTRY: LazyLock<RwLock<HashMap<WorldId, Arc<GameRules>>>> =
    LazyLock::new(RwLock::default);

/// The rules of `world` (created with vanilla defaults on first use).
/// World ids are process-unique, so the registry never confuses two
/// servers or a destroyed world with a new one.
pub fn of(world: WorldId) -> Arc<GameRules> {
    if let Some(r) = REGISTRY.read().unwrap().get(&world) {
        return Arc::clone(r);
    }
    Arc::clone(REGISTRY.write().unwrap().entry(world).or_default())
}

/// Drops a destroyed world's rules.
pub fn forget(world: WorldId) {
    REGISTRY.write().unwrap().remove(&world);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_is_sorted_complete_and_round_trips() {
        // 59 registered, minus the feature-gated `max_minecart_speed`.
        assert_eq!(COUNT, 58);
        assert!(DEFS.windows(2).all(|w| w[0].id < w[1].id));
        for &r in Rule::ALL {
            assert_eq!(Rule::by_id(r.id()), Some(r));
            assert_eq!(Rule::by_id(&format!("minecraft:{}", r.id())), Some(r));
            let d = r.def().default;
            assert_eq!(r.deserialize(&r.serialize(d)), Some(d));
        }
        assert_eq!(Rule::by_id("max_minecart_speed"), None);
        assert_eq!(Rule::MaxSnowAccumulationHeight.deserialize("9"), None);
        assert_eq!(Rule::RandomTickSpeed.deserialize("-1"), None);
        assert_eq!(Rule::Pvp.deserialize("maybe"), None);
        let rules = GameRules::default();
        assert_eq!(rules.difficulty_packet(), [0x0a, 1, 0]);
        assert_eq!(rules.changed().count(), 0);
        assert_eq!(rules.scale_damage(3.0), 2.5);
        rules.set_difficulty(3);
        assert_eq!(rules.scale_damage(3.0), 4.5);
        rules.set_difficulty(0);
        assert_eq!(rules.scale_damage(3.0), 0.0);
    }

    /// Microbenchmark (ignored; `cargo test --release -p smolmc-sessions
    /// --lib gamerules::tests::bench -- --ignored --nocapture`). Medians of
    /// 9 timed runs on the host; CPU-time estimates, not targets.
    #[test]
    #[ignore = "microbenchmark"]
    fn bench_rule_reads() {
        use std::hint::black_box;
        use std::time::Instant;
        fn median_ns(iters: u32, mut f: impl FnMut()) -> f64 {
            let mut runs: Vec<f64> = (0..9)
                .map(|_| {
                    let t = Instant::now();
                    for _ in 0..iters {
                        f();
                    }
                    t.elapsed().as_nanos() as f64 / f64::from(iters)
                })
                .collect();
            runs.sort_by(f64::total_cmp);
            runs[4]
        }
        let rules = of(WorldId(u64::MAX - 1));
        let ns = median_ns(10_000_000, || {
            black_box(black_box(&rules).bool(black_box(Rule::FallDamage)));
        });
        println!("hot-path rule read (one relaxed load): {ns:.2} ns");
        let ns = median_ns(1_000_000, || {
            black_box(black_box(&rules).scale_damage(black_box(3.0)));
        });
        println!("difficulty damage scaling: {ns:.2} ns");
        let ns = median_ns(1_000_000, || {
            black_box(of(black_box(WorldId(u64::MAX - 1))));
        });
        println!("registry lookup (join/switch/command only): {ns:.1} ns");
        let ns = median_ns(1_000_000, || {
            black_box(Rule::by_id(black_box(
                "minecraft:spectators_generate_chunks",
            )));
        });
        println!("rule id lookup (binary search, commands/packets only): {ns:.1} ns");
        println!(
            "store size: {} B per world",
            std::mem::size_of::<GameRules>()
        );
        forget(WorldId(u64::MAX - 1));
    }
}
