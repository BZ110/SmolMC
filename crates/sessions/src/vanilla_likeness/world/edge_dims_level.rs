//! Level data across a server restart (SmolMC: checkpoint + restart on
//! the same save, `edge_dims_support::Rig::rejoin`). Closes gaps in
//! `persistence.rs` / `persistence_deep.rs` (blocks, containers, day time).
//! Awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/level/storage/PrimaryLevelData.java` `setTagData` /
//!   `parse`: `level.dat` stores the game time (`Time`), weather
//!   (`raining`, `rainTime`, `thundering`, ...), difficulty, the world
//!   border (`WorldBorder.Settings`) and game rules; `MinecraftServer
//!   .saveEverything` / `stopServer` write it, `loadLevel` reads it.
//! - Entities: `world/level/chunk/storage/EntityStorage` saves non-player
//!   entities per chunk; a `Cow` (`Animal`) is not removed when far away,
//!   so it is saved and reloaded with its UUID.
//! - On join, `PlayerList.placeNewPlayer` sends ChangeDifficulty and
//!   `sendLevelInfo` (InitializeBorder, the clock full sync SetTime,
//!   START_RAINING + levels when raining).
//!
//! LIMITS (whole file): the stock harness cannot restart a server on the
//! same world (`harness::stock::PortLease` always takes a fresh work
//! directory), so these are SmolMC-only tests without stock witnesses.
use super::edge_dims_support::*;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::harness::{Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const P: &str = "DimsLvl";

/// VANILLA: module docs (`Time` in `level.dat`, advanced by one per level
///   tick in `ServerLevel.tickTime`; `sendLevelInfo` →
///   `clockManager.createFullSyncPacket` carries the game time).
/// EXPECT: after 100 ticks, a restart and a rejoin, the first SetTime
///   game time is at least 100.
/// DETECTS: game time (not day time) reset to 0 by a restart.
#[tokio::test(start_paused = true)]
async fn game_time_persists_across_restart() {
    let mut r = Rig::smolmc(Spec::survival(), "lvl_gametime").await;
    let c = r.join(P).await;
    r.b().tick(100).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let ev = c.events_since(0);
    let after = ev.iter().find_map(|e| match e.pkt {
        Cb::SetTime { game_time, .. } => Some(game_time),
        _ => None,
    });
    assert!(
        after.is_some_and(|t| t >= 100),
        "first SetTime game time after the restart {after:?} < 100:\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// VANILLA: module docs (`raining` persisted; `sendLevelInfo` sends
///   GameEvent START_RAINING (1) when `level.isRaining()`).
/// EXPECT: after `/weather rain` and a restart, the rejoining player gets
///   GameEvent 1.
/// DETECTS: weather reset to clear by a restart.
#[tokio::test(start_paused = true)]
async fn rain_persists_across_restart() {
    let mut r = Rig::smolmc(Spec::survival(), "lvl_rain").await;
    let c = r.join(P).await;
    r.admin(&c, "weather rain", "", "commands.weather.set.rain")
        .await;
    r.b().tick(5).await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let ev = c.events_since(0);
    assert!(
        game_events(&ev).iter().any(|g| g.0 == 1),
        "START_RAINING after the restart:\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// `ClientboundInitializeBorderPacket.write`: center x, center z (double),
/// old size, new size (double), lerp time VarLong, absolute max size,
/// warning blocks, warning time (VarInt).
fn border(raw: &[u8]) -> ([f64; 2], f64, f64) {
    let mut r = Rd::new(raw);
    let x = r.f64().unwrap();
    let z = r.f64().unwrap();
    let old = r.f64().unwrap();
    let new = r.f64().unwrap();
    ([x, z], old, new)
}

/// VANILLA: module docs (`WorldBorder.Settings` persisted;
///   `sendLevelInfo` → `ClientboundInitializeBorderPacket`).
/// EXPECT: after `/worldborder set 100` and a restart, the rejoining
///   player's InitializeBorder has old and new size 100.
/// DETECTS: the border reset to its default 59999968 by a restart.
#[tokio::test(start_paused = true)]
async fn world_border_size_persists_across_restart() {
    let mut r = Rig::smolmc(Spec::survival(), "lvl_border").await;
    let c = r.join(P).await;
    r.admin(
        &c,
        "worldborder set 100",
        "",
        "commands.worldborder.set.immediate",
    )
    .await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    let ev = c.events_since(0);
    let b = ev
        .iter()
        .find(|e| e.id == vanilla::play_cb::INITIALIZE_BORDER)
        .map(|e| border(&e.raw));
    assert_eq!(
        b.map(|b| (b.1, b.2)),
        Some((100.0, 100.0)),
        "InitializeBorder after the restart:\n{}",
        fmt_events(&ev)
    );
    healthy(&c);
}

/// VANILLA: module docs (game rules persisted; `GameRuleCommand` query
///   replies `commands.gamerule.query[<rule>,<value>]`).
/// EXPECT: after `/gamerule fall_damage false` and a restart, `/gamerule
///   fall_damage` reports false.
/// DETECTS: game rules reset to defaults by a restart.
#[tokio::test(start_paused = true)]
async fn gamerule_value_persists_across_restart() {
    let mut r = Rig::smolmc(Spec::survival(), "lvl_gamerule").await;
    let c = r.join(P).await;
    r.gamerule(&c, "fall_damage", "false").await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    r.admin(
        &c,
        "gamerule fall_damage",
        "",
        "commands.gamerule.query[fall_damage,false]",
    )
    .await;
    healthy(&c);
}

/// VANILLA: module docs (difficulty persisted in `level.dat`;
///   `placeNewPlayer` sends `ClientboundChangeDifficultyPacket`).
/// EXPECT: after `/difficulty hard` and a restart, the rejoining player's
///   ChangeDifficulty carries 3 (HARD).
/// DETECTS: difficulty reset to the server default by a restart.
#[tokio::test(start_paused = true)]
async fn difficulty_persists_across_restart() {
    let mut r = Rig::smolmc(Spec::survival(), "lvl_difficulty").await;
    let c = r.join(P).await;
    r.smol()
        .expect("SmolMC")
        .set_difficulty(&c, "hard", 3)
        .await;
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    assert_eq!(
        c.observed_difficulty(),
        Some(3),
        "difficulty after the restart"
    );
    healthy(&c);
}

/// VANILLA: module docs (entities saved per chunk; `Cow` persists).
/// EXPECT: a cow spawned at (3.5, 64, 2.5) before the restart is added for
///   the rejoining player with the same UUID, within 0.5 blocks of where it
///   was last seen.
/// DETECTS: entities lost (or regenerated with new UUIDs) by a restart.
#[tokio::test(start_paused = true)]
async fn cow_persists_with_uuid_across_restart() {
    let mut r = Rig::smolmc(Spec::survival(), "lvl_cow").await;
    let c = r.join(P).await;
    let id = r.b().summon_mob(&c, "cow", [3.5, 64.0, 2.5]).await;
    r.b().tick(2).await;
    let (uuid, pos) = {
        let st = c.st();
        let e = st.entities.get(&id).expect("cow tracked");
        (e.uuid, e.pos)
    };
    let c = r.rejoin(vec![c], &[P]).await.remove(0);
    r.b().tick(2).await;
    let cow = vanilla::entity_type("cow");
    let found: Vec<[f64; 3]> = c
        .st()
        .entities
        .values()
        .filter(|e| e.kind == cow && e.uuid == uuid)
        .map(|e| e.pos)
        .collect();
    assert_eq!(found.len(), 1, "the cow with its UUID after the restart");
    let d = ((found[0][0] - pos[0]).powi(2) + (found[0][2] - pos[2]).powi(2)).sqrt();
    assert!(
        d <= 0.5,
        "cow moved {d} blocks across the restart: {pos:?} -> {:?}",
        found[0]
    );
    healthy(&c);
}
