//! Natural spawning, limited to the bounds vanilla guarantees for every
//! seed: the `spawn_mobs` / `spawn_monsters` game rules, the monster light
//! rule at noon, Peaceful (per type, not per category), and the MONSTER
//! category cap (Awaiting
//! validation). Positive spawns are random and never asserted.
//!
//! VANILLA (shared): `server/level/ServerChunkCache.java` `tickChunks`:
//! natural spawning only while the tick rate runs normally; with
//! `spawn_mobs` false the category list is empty (no `spawnForChunk`, no
//! custom spawners). `NaturalSpawner.getFilteredSpawningCategories` skips
//! MONSTER when `!spawnEnemies` (`MinecraftServer.updateMobSpawningFlags`:
//! `ServerLevel.isSpawningMonsters` = spawn_mobs && spawn_monsters; the
//! difficulty is not part of it) and any category whose global count is not below
//! `max * spawnableChunkCount / 289` (`SpawnState.canSpawnForCategoryGlobal`;
//! one player: 289 chunks, MONSTER max 70). Counted mobs: every loaded
//! non-persistent `Mob` (`NaturalSpawner.createState`). Monster placement:
//! `Monster.checkMonsterSpawnRules` → `isDarkEnoughToSpawn`: raw brightness
//! (15 at time 6000 on the open grass) must be <= a sample of the overworld
//! `monster_spawn_light_level` uniform [0, 7]
//! (`unz/data/minecraft/dimension_type/overworld.json`). In the stock
//! smolmc-flat world (plains, grass at y 63, air below the bedrock) the
//! only spawn positions with solid ground are on the grass.
use super::edge_spawn_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, fmt_events};
use crate::vanilla_likeness::vanilla;

const WINDOW: u64 = 300;

/// Non-mob entities a quiet window may legitimately create (lightning
/// during a thunderstorm; nothing drops items here).
fn incidental(kind: i32) -> bool {
    ["lightning_bolt", "item", "experience_orb"]
        .iter()
        .any(|n| vanilla::entity_type(n) == kind)
}

/// Lets `WINDOW` ticks run and returns the AddEntity rows matching `pred`.
async fn window(b: &Backend, c: &Client, pred: impl Fn(i32) -> bool) -> (Vec<String>, String) {
    let m = c.mark();
    b.tick_bulk(WINDOW).await;
    let ev = c.events_since(m);
    let found = adds(&ev)
        .into_iter()
        .filter(|a| pred(a.2))
        .map(|a| format!("{} #{} at {:?}", vanilla::entity_type_name(a.2), a.1, a.3))
        .collect();
    (found, fmt_events(&ev))
}

const NATURAL_NIGHT: Env = Env {
    natural: true,
    time: NIGHT,
    creative: true,
};

/// EXPECT: after `/gamerule spawn_mobs false` (`commands.gamerule.set`) at
///   night, no mob of any type is added in 300 ticks.
/// DETECTS: natural or custom spawners ignoring spawn_mobs.
async fn spawn_mobs_false_spawns_nothing(b: &Backend) {
    let c = setup(b, NATURAL_NIGHT).await;
    ok(b, &c, "gamerule spawn_mobs false", "commands.gamerule.set").await;
    let (found, ev) = window(b, &c, |k| !incidental(k)).await;
    assert!(
        found.is_empty(),
        "spawn_mobs false: no mob in {WINDOW} ticks; got {found:?}\n{ev}"
    );
    c.assert_healthy();
}

/// EXPECT: after `/gamerule spawn_monsters false` at night, no
///   MONSTER-category entity is added in 300 ticks (other categories may).
/// DETECTS: spawn_monsters ignored.
async fn spawn_monsters_false_spawns_no_monster(b: &Backend) {
    let c = setup(b, NATURAL_NIGHT).await;
    ok(
        b,
        &c,
        "gamerule spawn_monsters false",
        "commands.gamerule.set",
    )
    .await;
    let (found, ev) = window(b, &c, is_monster_type).await;
    assert!(
        found.is_empty(),
        "spawn_monsters false: no monster in {WINDOW} ticks; got {found:?}\n{ev}"
    );
    c.assert_healthy();
}

/// EXPECT: at time 6000 (noon) with both rules on, no MONSTER-category
///   entity is added in 300 ticks (raw brightness 15 > 7 on every spawnable
///   position).
/// DETECTS: monsters spawning in full daylight.
async fn noon_spawns_no_monster(b: &Backend) {
    let c = setup(
        b,
        Env {
            natural: true,
            time: NOON,
            creative: true,
        },
    )
    .await;
    let (found, ev) = window(b, &c, is_monster_type).await;
    assert!(
        found.is_empty(),
        "noon light: no monster in {WINDOW} ticks; got {found:?}\n{ev}"
    );
    c.assert_healthy();
}

/// VANILLA: `MinecraftServer.updateMobSpawningFlags` →
///   `setSpawnSettings(level.isSpawningMonsters())` (= spawn_mobs &&
///   spawn_monsters, independent of difficulty), so on PEACEFUL the
///   MONSTER category is still attempted; each type is then rejected by
///   `SpawnPlacements.checkSpawnRules` (`!isAllowedInPeaceful() && PEACEFUL`
///   → false). The plains monster list (`BiomeDefaultFeatures.monsters`)
///   includes `zombie_horse`, which is allowed in Peaceful.
/// EXPECT: after `/difficulty peaceful` at night, no entity of a
///   `notInPeaceful` type is added in 300 ticks.
/// DETECTS: natural spawning of Peaceful-forbidden monsters.
/// LIMITS: zombie horses may spawn (random); neither presence nor absence
///   is asserted.
async fn peaceful_spawns_no_monster(b: &Backend) {
    let c = setup(b, NATURAL_NIGHT).await;
    ok(b, &c, "difficulty peaceful", "commands.difficulty.success").await;
    let (found, ev) = window(b, &c, is_not_in_peaceful_type).await;
    assert!(
        found.is_empty(),
        "peaceful: no not-in-peaceful monster in {WINDOW} ticks; got {found:?}\n{ev}"
    );
    c.assert_healthy();
}

/// EXPECT: with 70 non-persistent NoAI zombies (`/summon` with NBT never
///   sets PersistenceRequired) loaded within 20 blocks of the only player
///   at night, no further MONSTER-category entity is added in 300 ticks
///   (global count 70 is not below 70 · 289 / 289).
/// DETECTS: a missing or per-chunk-only category cap, persistent counting
///   rules applied to summoned mobs.
/// LIMITS: the partner row (69 zombies → spawning possible) is random and
///   not asserted. The zombies stay within 32 blocks, so none despawns.
async fn monster_cap_blocks_natural_monsters(b: &Backend) {
    let c = setup(b, NATURAL_NIGHT).await;
    let positions: Vec<[f64; 3]> = (0..70)
        .map(|i| {
            [
                -6.5 + 2.0 * (i % 7) as f64,
                64.0,
                3.5 + 2.0 * (i / 7) as f64,
            ]
        })
        .collect();
    let ids = summon_batch(b, &c, "zombie", &positions, "{NoAI:1b}").await;
    assert_eq!(ids.len(), 70, "PRECONDITION: 70 zombies paired");
    let (found, ev) = window(b, &c, |k| is_monster_type(k)).await;
    assert!(
        found.is_empty(),
        "monster cap reached: no natural monster in {WINDOW} ticks; got {found:?}\n{ev}"
    );
    c.assert_healthy();
}

dual! {
    spawn_mobs_false_spawns_no_mob_at_night => spawn_mobs_false_spawns_nothing();
    spawn_monsters_false_spawns_no_monster_at_night => spawn_monsters_false_spawns_no_monster();
    noon_light_spawns_no_monster_on_the_surface => noon_spawns_no_monster();
    peaceful_spawns_no_monster_at_night => peaceful_spawns_no_monster();
    seventy_counted_monsters_cap_natural_monster_spawning => monster_cap_blocks_natural_monsters();
}
