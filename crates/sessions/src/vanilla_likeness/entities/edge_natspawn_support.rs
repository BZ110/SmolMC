//! Shared support for the `entities::edge_natspawn_*` slice — the NATURAL
//! spawn pipeline (Awaiting validation).
//!
//! Every scenario is one `async fn(&Backend)`; [`dual!`] (re-used from
//! `edge_spawn_support`) generates the SmolMC test and an ignored `stock::`
//! witness with the same body. Expected values live in the scenario bodies
//! and come only from `unz/net/minecraft/**` and `unz/data/minecraft/**`;
//! this module drives commands, waits boundedly and decodes packets.
//!
//! # The pipeline under test (source-traced)
//!
//! `server/level/ServerChunkCache.java` `tickChunks` (:377-394): each world
//! tick builds `NaturalSpawner.createState(distanceManager.
//! getNaturalSpawnChunkCount(), ...)` — the GLOBAL capacity formula
//! `max * spawnableChunkCount / 289` lives in `SpawnState.
//! canSpawnForCategoryGlobal` (`world/level/NaturalSpawner.java:503-507`,
//! `MAGIC_NUMBER = 17² = 289` at :64) — then filters the attempted
//! categories (`getFilteredSpawningCategories` :113-127: `(spawnEnemies ||
//! isFriendly) && (spawnPersistent || !isPersistent) && globalCapOk`, with
//! `spawnPersistent = gameTime % 400 == 0` at :388, which gates the
//! `isPersistent` categories CREATURE and MISC, `MobCategory.java:8`), then
//! runs `spawnForChunk` (:129-148) for every collected spawning chunk, each
//! gated per chunk by the PER-PLAYER local cap
//! (`world/level/LocalMobCapCalculator.java:44-60`: a chunk may spawn a
//! category only while some player within Euclidean distance < 128
//! (`server/level/ChunkMap.java:1106-1114`, spectators excluded) has fewer
//! than `getMaxInstancesPerChunk()` of that category, :74-76). Counted mobs
//! are every loaded non-persistence-required `Mob` (`NaturalSpawner.
//! createState` :73-111 — `/summon` with NBT never sets PersistenceRequired,
//! and the NBT is ignored by SmolMC's summon handler anyway).
//!
//! # SmolMC surface reality (the uniform SETUP mask ENT-edge_natspawn-01)
//!
//! SmolMC has NO natural-spawn pipeline: mobs exist only via `/summon` —
//! `replication/mobs.rs:22` `MAX_MOBS = 64`, `:43-58` the six-kind
//! `MobKind` (cow/pig/sheep/zombie/skeleton/creeper), `commands/handlers.
//! rs:854-878` the six non-mob summonables; mob NBT is never applied; the
//! `spawn_mobs` / `spawn_monsters` gamerules (`gamerules.rs:120-121`) are
//! stored values nothing consumes (grep: no `NaturalSpawner` /
//! `tickChunks` / `LocalMobCapCalculator` equivalent anywhere in
//! `replication/`, `commands/`, `world_save/`, `crates/world/`); worldgen
//! spawns no creatures (`crates/world/src/generator.rs`). The whole family
//! is therefore a structure-surface mask, NOT a reachable-path parity
//! failure: every scenario is stock-first (`dual!`), the SmolMC twin panics
//! at [`require_natural_spawn_surface`] with the uniform mask, and the
//! stock witness carries the contract. The two SmolMC-only positive-control
//! tests in `vehicles_villagers.rs` (24-block exclusion zone; dark-night +
//! glowstone + cap 70) are the pre-existing red evidence for exactly this
//! surface (they FAIL on SmolMC — `scratchpad/recovered-entities-run1.log`
//! lines 734-736); this slice does not re-pin them.
//!
//! # Boundaries with other slices (owned contracts, never re-pinned)
//!
//! - `edge_spawn_natural` OWNS the five negative natural-spawn rows
//!   (`spawn_mobs false`, `spawn_monsters false`, noon monster light gate,
//!   Peaceful refusal, and the MONSTER global cap 70 —
//!   `seventy_counted_monsters_cap_natural_monster_spawning`). This slice
//!   cites them and covers the OTHER categories (CREATURE 10, AMBIENT 15),
//!   the two-player local/global cap differential, and the animal geometry.
//! - `vehicles_villagers` OWNS the SmolMC-side 24-block exclusion +
//!   glowstone block-light + live-cap-70 positive controls (red on SmolMC).
//! - `edge_spawn_despawn` OWNS despawn distances (`Mob.checkDespawn`); the
//!   `removeWhenFarAway` leg of `NaturalSpawner.isValidPositionForMob`
//!   (`NaturalSpawner.java:290-292`) is cited, not tested.
//! - `edge_spawn_spawner` (BaseSpawner blocks) and `edge_patrol_*`
//!   (PatrolSpawner/custom spawners) OWN the custom-spawner pipelines;
//!   `ServerChunkCache.tickChunks` also drives `tickCustomSpawners`
//!   (:418-420) — out of scope here.
//! - `world::gamerules_catalog` OWNS the spawn_mobs/spawn_monsters rule
//!   round-trips; this slice only relies on their defaults.
//!
//! # Water-creature column rules: stock-unwitnessable on the flat profile
//!
//! The flat reference world (`level-type=minecraft:flat`) uses
//! `FixedBiomeSource(Biomes.PLAINS)` (`FlatLevelSource.java:38-45`,
//! `FlatLevelGeneratorSettings.java:48` biome fallback PLAINS) and reports
//! `getSeaLevel() = -63` (`FlatLevelSource.java:139-142`). The plains
//! attribute `minecraft:gameplay/natural_mob_spawns`
//! (`unz/data/minecraft/worldgen/biome/plains.json`) lists NO
//! `water_creature` / `water_ambient` / `axolotls` entries, and the only
//! `underground_water_creature` entry (glow squid) needs
//! `pos.getY() <= getSeaLevel() - 33` = -96 (`GlowSquid.java:114-116`) —
//! below the world's -64 floor (`dimension_type/overworld.json` min_y).
//! Squid/dolphin-style surface bands `[seaLevel-13, seaLevel]` = [-76, -63]
//! (`AgeableWaterCreature.java:69-74`, `WaterAnimal.java:76-81`) are
//! bottom-layer-only and still biome-gated out. The column rules are
//! therefore delivered as a source matrix in the area doc, not tests.
//!
//! # Frozen-driver mechanics (source-traced, probe-verified)
//!
//! `tick step N` sets `frozenTicksToRun = N`
//! (`ServerTickRateManager.java:38-47` `stepGameIfPaused`, frozen-only);
//! `TickRateManager.tick()` (`world/TickRateManager.java:64-70`) then sets
//! `runGameElements = !isFrozen || frozenTicksToRun > 0`, so a stepped tick
//! is a FULL world tick: `ServerLevel.tick` (`server/level/ServerLevel.
//! java:334-390`) runs `tickTime` (:464-473, `gameTime + 1`) BEFORE
//! `getChunkSource().tick`, and `ServerChunkCache.tickChunks()`
//! (`server/level/ServerChunkCache.java:344-357`) runs the natural spawn
//! cycle only under `runsNormally()` — true exactly on stepped ticks.
//! Between steps (frozen, `frozenTicksToRun = 0`) no natural spawning runs;
//! `isEntityFrozen` (`TickRateManager.java:72-74`) exempts players but is
//! irrelevant to the spawn cycle itself. The empirical probe (area doc
//! "Frozen-driver probe") confirmed monster AddEntity packets and the
//! CREATURE count convergence under frozen stepping.
use super::edge_spawn_support::{Env, NIGHT, NOON, adds, is_monster_type, removals};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Event, fmt_events};
use crate::vanilla_likeness::vanilla;

/// The scenario environments: natural spawning ON (stock keeps
/// `spawn_mobs`/`spawn_monsters` at their defaults — the scenarios ARE about
/// the natural pipeline), creative operator (hostiles never target it —
/// `Player.canBeSeenAsEnemy`).
pub(super) const NATS_NOON_CREATIVE: Env = Env {
    natural: true,
    time: NOON,
    creative: true,
};
pub(super) const NATS_NIGHT_CREATIVE: Env = Env {
    natural: true,
    time: NIGHT,
    creative: true,
};

/// The uniform SETUP mask of the whole natural-spawn family
/// (ENT-edge_natspawn-01). Every scenario calls this FIRST: on SmolMC it
/// panics with the mask (the documented structure-surface limit — see the
/// module header), on stock it is a no-op and the scenario runs the vanilla
/// contract.
pub(super) fn require_natural_spawn_surface(b: &Backend, what: &str) {
    if !b.is_stock() {
        panic!(
            "SETUP MASK (ENT-edge_natspawn-01): edge_natspawn {what} — \
             SmolMC has no natural-spawn pipeline: mobs exist only via \
             /summon (replication/mobs.rs:22 MAX_MOBS 64, :43-58 six-kind \
             MobKind cow/pig/sheep/zombie/skeleton/creeper; \
             commands/handlers.rs:854-878 six non-mob summonables), mob NBT \
             is never applied, the spawn_mobs/spawn_monsters gamerules \
             (gamerules.rs:120-121) are stored values nothing consumes \
             (grep: no NaturalSpawner/tickChunks/LocalMobCapCalculator \
             equivalent in replication/, commands/, world_save/, \
             crates/world/), and worldgen spawns no creatures \
             (crates/world/src/generator.rs); the vanilla contract asserted \
             below is stock-witnessed only"
        );
    }
}

/// Stock console `/fill <from> <to> <block>` with the vanilla success
/// needle (`commands.fill.success` — the `edge_death2_respawn` precedent).
/// Unreachable on SmolMC (no `/fill`; the scenario's mask fires first).
///
/// TRAP (probes C5/C6/D, natspawn_probe9/11.log): a block change made
/// while the server is frozen reaches the client ONLY through the
/// SECTION_BLOCKS_UPDATE broadcast that rides the NEXT stepped tick
/// (`ClientboundTickingStepPacket`/`SECTION_BLOCKS_UPDATE` id 86 observed
/// across `tick step`); fills made after the last step stay invisible
/// until the next step. The SERVER-side state is immediate (the probe's
/// `execute if block` confirmed stone between steps), so spawn gating is
/// unaffected — but scenarios asserting CLIENT block state must step
/// (>= 1 tick) after their fills and before reading `st().block`
/// (the `pumpkin_carve` fixture pattern).
pub(super) async fn fill_stock(b: &Backend, from: [i32; 3], to: [i32; 3], block: &str) {
    let cmd = format!(
        "fill {} {} {} {} {} {} minecraft:{block}",
        from[0], from[1], from[2], to[0], to[1], to[2]
    );
    match b {
        Backend::Stock(s) => {
            s.run(&cmd, "Successfully filled").await;
            b.quiet().await;
        }
        Backend::SmolMc(_) => {
            panic!(
                "MISSING FUNCTIONALITY: edge_natspawn fill_stock — SmolMC \
                 has no /fill command (the scenario's surface mask fired \
                 first)"
            );
        }
    }
}

/// The six dark pockets carved by [`carve_dark_pocket`]: 20x20 cells with
/// the floor layer placed at y 20, candidate air at y 21-22. The smolmc-flat
/// profile is air y -64..59 / bedrock y 60 / dirt y 61-62 / grass y 63
/// (`scripts/vanilla_likeness/reference_server.py` `SMOLMC_FLAT`), so the
/// pockets sit in the AIR VOID under the bedrock floor: the void is sealed
/// from sky light by the four surface layers (raw brightness 0 — the only
/// dark positions on the flat world), and the placed floor layer is the
/// ONLY tag-legal candidate surface inside it. Every pocket is > 24 and
/// < 128 blocks (Euclidean, horizontally) from HOME and inside the
/// Chebyshev-8-chunk spawn disk (the self-check verifies); being 43 blocks
/// below the player, every pocket position also passes the 24-block spawn
/// gate with its y difference alone (`NaturalSpawner.java:252-254`,
/// d² > 576).
pub(super) const DARK_POCKETS: [[i32; 4]; 6] = [
    [36, 55, -9, 10],     // P1 east
    [-55, -36, 21, 40],   // P2 north-west
    [-9, 10, 46, 65],     // P3 north
    [21, 40, -55, -36],   // P4 south-east
    [-55, -36, -55, -36], // P5 south-west
    [21, 40, 21, 40],     // P6 north-east
];

/// Places one dark pocket floor: the `floor` block layer at y 20 over
/// `DARK_POCKETS[i]`. The candidate cells y 21-22 are ALREADY AIR (the
/// smolmc-flat void under the bedrock floor — an air fill there is a no-op
/// that answers "No blocks were filled", the stock1 failure this replaces),
/// and the void's raw brightness is 0 (no sky through the four surface
/// layers, no block light), so the floor layer alone makes a tag-legal but
/// dark position — the only kind on the flat world where an animal geometry
/// gate can fail while the placement geometry still passes.
pub(super) async fn carve_dark_pocket(b: &Backend, i: usize, floor: &str) {
    let [x0, x1, z0, z1] = DARK_POCKETS[i];
    fill_stock(b, [x0, 20, z0], [x1, 20, z1], floor).await;
}

/// Paves the whole spawn disk (the Chebyshev-8-chunk box around the player
/// at chunk (0,0), blocks x/z -128..=143) at y 63 with stone, splitting
/// into three `/fill` boxes under the 32768-block command limit
/// (272x120 + 272x120 + 272x32). After this, no surface position has an
/// ANIMALS_SPAWNABLE_ON block below it (the tag holds grass_block only,
/// `unz/data/minecraft/tags/block/animals_spawnable_on.json`).
pub(super) async fn pave_spawn_disk(b: &Backend) {
    fill_stock(b, [-128, 63, -128], [143, 63, -9], "stone").await;
    fill_stock(b, [-128, 63, -8], [143, 63, 111], "stone").await;
    fill_stock(b, [-128, 63, 112], [143, 63, 143], "stone").await;
}

/// Runs `ticks` world ticks and returns the AddEntity rows whose type id
/// satisfies `pred`, as `"<name> #<id> at <pos>"`, the raw events, and the
/// formatted event dump for failure messages (same shape as
/// `edge_spawn_natural`'s window, plus the events for follow-up checks).
pub(super) async fn window(
    b: &Backend,
    c: &Client,
    ticks: u64,
    pred: impl Fn(i32) -> bool,
) -> (Vec<String>, Vec<Event>, String) {
    let m = c.mark();
    b.tick_bulk(ticks).await;
    let ev = c.events_since(m);
    let found = adds(&ev)
        .into_iter()
        .filter(|a| pred(a.2))
        .map(|a| format!("{} #{} at {:?}", vanilla::entity_type_name(a.2), a.1, a.3))
        .collect();
    let dump = fmt_events(&ev);
    (found, ev, dump)
}

/// Ticks of RemoveEntities packets listing any of `ids`.
pub(super) fn removed_for_any(ev: &[Event], ids: &[i32]) -> Vec<u64> {
    removals(ev)
        .into_iter()
        .filter_map(|(t, removed)| removed.into_iter().find(|r| ids.contains(r)).map(|_| t))
        .collect()
}

/// Every `MobCategory.CREATURE` type of `world/entity/EntityTypes.java`
/// (lines 157-347: allay, armadillo, bee, camel, cat, chicken, cow,
/// donkey, fox, frog, happy_ghast, goat, horse, llama, mooshroom, mule,
/// ocelot, panda, parrot, pig, polar_bear, rabbit, sheep, skeleton_horse,
/// sniffer, strider, tadpole, trader_llama, turtle, wandering_trader,
/// wolf). The plains biome list (`plains.json`) is a subset — this broader
/// predicate catches any creature-category spawn, not just the biome's.
pub(super) const CREATURES: &[&str] = &[
    "allay",
    "armadillo",
    "bee",
    "camel",
    "cat",
    "chicken",
    "cow",
    "donkey",
    "fox",
    "frog",
    "happy_ghast",
    "goat",
    "horse",
    "llama",
    "mooshroom",
    "mule",
    "ocelot",
    "panda",
    "parrot",
    "pig",
    "polar_bear",
    "rabbit",
    "sheep",
    "skeleton_horse",
    "sniffer",
    "strider",
    "tadpole",
    "trader_llama",
    "turtle",
    "wandering_trader",
    "wolf",
];

/// Every `MobCategory.AMBIENT` type of `world/entity/EntityTypes.java` —
/// exactly the bat (line 169).
pub(super) const AMBIENTS: &[&str] = &["bat"];

pub(super) fn is_creature_type(kind: i32) -> bool {
    CREATURES.iter().any(|m| vanilla::entity_type(m) == kind)
}

pub(super) fn is_ambient_type(kind: i32) -> bool {
    AMBIENTS.iter().any(|m| vanilla::entity_type(m) == kind)
}

/// Monster AddEntity predicate — re-uses `edge_spawn_support`'s MONSTERS
/// list (dedup: the same curated table, not a second source).
pub(super) fn is_hostile_kind(kind: i32) -> bool {
    is_monster_type(kind)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Self-check: the curated tables resolve in the generated entity
    /// table, the plains creature subset holds, and the capacity/geometry
    /// arithmetic used by the scenarios is right (the numbers are derived
    /// from `MobCategory.java:8`, `NaturalSpawner.java:64,503-507`,
    /// `DistanceManager.java:45` and the `ChunkTracker` Chebyshev geometry).
    #[test]
    fn edge_natspawn_support_self_check() {
        for m in CREATURES.iter().chain(AMBIENTS.iter()) {
            let _ = vanilla::entity_type(m);
        }
        assert_eq!(CREATURES.len(), 31);
        assert_eq!(AMBIENTS, &["bat"]);
        // The plains natural creature list is a subset of the category.
        for m in ["sheep", "pig", "chicken", "cow", "horse", "donkey"] {
            assert!(CREATURES.contains(&m), "plains creature {m}");
        }
        // One player: FixedPlayerDistanceChunkTracker(8) keeps Chebyshev
        // distance <= 8 chunks = 17x17 = 289; cap = max * 289 / 289 = max.
        assert_eq!(17 * 17, 289);
        assert_eq!(10 * 289 / 289, 10);
        assert_eq!(15 * 289 / 289, 15);
        assert_eq!(70 * 289 / 289, 70);
        // Two far-apart players: disjoint 289-chunk disks -> 578 -> caps
        // double (70 * 578 / 289 = 140).
        assert_eq!(70 * 578 / 289, 140);
        assert_eq!(10 * 578 / 289, 20);
        assert_eq!(15 * 578 / 289, 30);
        // Every pocket: strictly > 24 and < 128 blocks horizontally from
        // HOME (0.5, ., 0.5) at every corner, and inside the paved disk.
        for [x0, x1, z0, z1] in DARK_POCKETS {
            for (x, z) in [(x0, z0), (x1, z1), (x0, z1), (x1, z0)] {
                let d = (((x as f64) - 0.5).powi(2) + ((z as f64) - 0.5).powi(2)).sqrt();
                assert!(d > 24.0, "pocket corner ({x},{z}) too close: {d}");
                assert!(d < 128.0, "pocket corner ({x},{z}) too far: {d}");
            }
            assert!(x0 >= -128 && x1 <= 143 && z0 >= -128 && z1 <= 143);
        }
        // The spawn-disk pave boxes cover exactly blocks -128..=143 and
        // stay under the 32768-block /fill limit.
        assert!(272 * 120 <= 32768 && 272 * 32 <= 32768);
        assert_eq!(120 + 120 + 32, 272);
    }
}
