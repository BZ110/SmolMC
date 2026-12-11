//! SmolMC side of the entity save/load round-trip (scout row A4): one rig
//! control and the root-cause MISSING defect report. Status: awaiting
//! independent validation.
//!
//! Why this file is thin and `edge_persist_stock.rs` is thick: SmolMC's
//! `WorldSave` checkpoints "one imported world's committed block overlay"
//! (`crates/sessions/src/world_save.rs:1`) plus player inventories/containers
//! (`world_save/item_section.rs`) and gamerules (`world_save/level_rules.rs`)
//! — there is NO entity section, so no mob survives
//! `checkpoint` → `shutdown` → `start_with_save`. Every per-field SmolMC red
//! (health, age, color, owner, passengers, effects, fire) would fail at the
//! same first observation (the mob is gone), so the field matrix lives on the
//! stock backend where the preconditions are representable, and this file
//! pins the single root cause plus a rig control that attributes the failure
//! correctly. The world area already records the same gap for one named cow
//! (`world/edge_dims_level.rs`, defect WLD-edge_dims-11); this slice reports
//! it from the entities side with the full save/load source trace.

use super::edge_persist_support::Rig;
use super::edge_persist_support::wait;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::vanilla;

const CONTROL: &str = "PersistCtl";
const COW: &str = "PersistCow";

/// VANILLA: n/a directly — this is a rig control, not a parity assertion. It
/// guards the same save/reload contract shape the mob tests below rely on:
/// `world/level/chunk/storage/EntityStorage.java:31` +
/// `world/entity/Entity.java:2325` (saved state returns after a reload),
/// realised on SmolMC through `WorldSave::checkpoint` → `Server::shutdown` →
/// `Server::start_with_save` (the public APIs
/// `world/edge_wres_rst_support::Rr` uses).
/// PATH: join → `Backend::set_block` (stone at [2, 64, 0], on the y=63 grass
///   of the survival arena) → client mirror sees it → restart on the same
///   save dir → rejoin → the chunk batch carries the saved edit.
/// EXPECT: the stone block state is visible in the client's chunk mirror
///   before the restart and still visible after it; the restart reports
///   `window_ticks == 0` (the SmolMC virtual clock only advances when the
///   test advances it, and no tick runs between checkpoint and shutdown).
/// WHY: `world/persistence.rs::placed_and_broken_blocks_persist_across_restart`
///   already establishes block persistence through the same checkpoint API;
///   re-running one block here through THIS rig proves the rig itself works,
///   so the cow red below is attributable to missing entity persistence and
///   not to a broken restart.
/// DETECTS: a rig whose restart silently starts a fresh world (which would
///   fake every MISSING below), checkpoint failures, mirror desync.
/// LIMITS: block persistence coverage proper stays in `world/`; this row is
///   control-only and is not counted as new coverage of that mechanic.
#[tokio::test(start_paused = true)]
async fn rig_control_placed_block_persists_across_smolmc_restart() {
    let mut r = Rig::smolmc("control").await;
    let c = r.join(CONTROL).await;
    let pos = [2, 64, 0];
    r.b().set_block(pos, "stone", &[]).await;
    wait(r.b(), &c, 40, "stone visible before the restart", |st| {
        st.block(pos) == Some(vanilla::default_state("stone"))
    })
    .await;
    let mut restarted = r.restart(vec![c], &[CONTROL]).await;
    assert_eq!(
        restarted.window_ticks, 0,
        "the SmolMC virtual clock has no unattended window across the restart"
    );
    let c = restarted.clients.remove(0);
    wait(
        r.b(),
        &c,
        200,
        "stone block after the restart (control: the rig's checkpoint/reload works)",
        |st| st.block(pos) == Some(vanilla::default_state("stone")),
    )
    .await;
    c.assert_healthy();
}

/// VANILLA: `world/level/entity/PersistentEntitySectionManager.java:35`
/// (the per-level entity manager backed by `EntityPersistentStorage`) +
/// `world/level/chunk/storage/EntityStorage.java:31` (per-chunk `Entities`
/// NBT): `stop` → `MinecraftServer.stopServer` → `saveAllChunks`
/// (`MinecraftServer.java:620,712`) writes every loaded non-player entity
/// through `Entity.saveWithoutId` (`world/entity/Entity.java:2241`), and the
/// next start reloads it (`EntityStorage.loadEntities` →
/// `EntityType.loadEntityRecursive` → `Entity.load`, `Entity.java:2325`) and
/// re-pairs it to tracking players (`ChunkMap.addEntity` →
/// `ServerEntity.sendPairingData`, `ServerEntity.java:331`).
/// PATH: `Backend::summon_mob("cow")` (SmolMC's six-kind spawn surface,
///   `replication/mobs.rs:43-76`; NBT is ignored — LXM-05) → AddEntity +
///   health metadata observed → `WorldSave::checkpoint` → `shutdown` →
///   `start_with_save` on the same dir → rejoin → chunk batches + pairing.
/// EXPECT: after the restart the rejoining client is paired with a cow
///   entity again (its pre-restart AddEntity is positive evidence the summon
///   happened in this same scenario).
/// WHY: the cow's `Pos` and `UUID` are saved verbatim
///   (`Entity.java:2244-2247,2261`) and restored verbatim
///   (`Entity.java:2333-2340,2348-2351`), so a correct implementation must re-add
///   it; on current SmolMC `world_save/` has no entity section, so the cow
///   is gone and the bounded wait below is the defect report.
/// DETECTS: total loss of mobs across a SmolMC save/restart (defect
///   ENT-edge_persist-01), and — via the pre-restart control — a summon that
///   never happened would not masquerade as persistence loss.
/// LIMITS: existence only, not exact position: SmolMC mobs run bounded-RNG
///   wander AI (`replication/mobs.rs` `wander_dir`/`wander_until`) and the
///   rejoin sequence ticks the world, so an exact-position assertion would
///   be ambiguous even for a correct implementation; the exact-position
///   contract is pinned by the NoAI stock witnesses in
///   `edge_persist_stock.rs` (and `world/edge_wres_rst_entity.rs`). The
///   per-field contracts (health, age, color, owner, passengers, effects,
///   fire) are stock-only because SmolMC `/summon` ignores mob NBT and has
///   no mob-targeted effect surface; they share this root cause and are not
///   repeated here as identical reds. This test is never weakened: it turns
///   green only when an entity section actually persists mobs.
#[tokio::test(start_paused = true)]
async fn cow_persists_across_smolmc_save_restart() {
    let mut r = Rig::smolmc("cow").await;
    let c = r.join(COW).await;
    let pos = [2.5, 64.0, 2.5];
    let id = r.b().summon_mob(&c, "cow", pos).await;
    let kind = vanilla::entity_type("cow");
    {
        let ev = c.events_since(0);
        let st = c.st();
        let view = st.entities.get(&id).unwrap_or_else(|| {
            panic!(
                "PRECONDITION: cow #{id} not tracked before the restart:\n{}",
                fmt_events(&ev)
            )
        });
        assert_eq!(
            view.kind, kind,
            "PRECONDITION: summoned entity #{id} is not a cow"
        );
    }
    let mut restarted = r.restart(vec![c], &[COW]).await;
    let c = restarted.clients.remove(0);
    wait(
        r.b(),
        &c,
        200,
        "cow still tracked after the SmolMC save/restart (vanilla: EntityStorage reloads and re-pairs it)",
        |st| st.entities.values().any(|e| e.kind == kind),
    )
    .await;
    c.assert_healthy();
}
