//! Stock-only witness: the wandering trader's `DespawnDelay` NBT survives a
//! same-world restart and the countdown resumes from the saved value
//! (Awaiting validation).
//!
//! SmolMC masks (why stock-only): `crates/sessions/src/world_save/` has no
//! entity section (cited in `edge_persist_stock.rs`), and SmolMC `/summon`
//! rejects `wandering_trader` outright
//! (`crates/sessions/src/replication/mobs.rs:44-99` — no trader kind).
//!
//! VANILLA: `world/entity/npc/wanderingtrader/WanderingTrader.java:131-135`
//! (`addAdditionalSaveData`: `putInt("DespawnDelay", despawnDelay)`),
//! `:137-143` (`readAdditionalSaveData`: `getIntOr("DespawnDelay", 0)`),
//! `:199-212` (`maybeDespawn` countdown). Save path: `stop` →
//! `MinecraftServer.stopServer` → `saveAllChunks` → per-chunk entity list
//! with `Entity.saveWithoutId` + `addAdditionalSaveData` (cited in
//! `edge_persist_stock.rs`); load path: chunk load → `EntityType.
//! loadEntityRecursive` → `Entity.load` → `readAdditionalSaveData` →
//! re-pairing.
//!
//! PATH: console `summon minecraft:wandering_trader 8.5 64 0.5
//! {DespawnDelay:60}` → `stop` (save) → restart same world → re-pair →
//! 60 stepped ticks.
//! EXPECT: the trader is re-tracked at the saved position, survives 59
//! ticks and is removed exactly at re-pair tick + 60.
//! WHY: 60 is clearly distinguishable from the load default 0 (which would
//! never despawn) and from short countdowns; the exact tick pins the
//! resumed countdown (`--despawnDelay == 0` on the 60th decrement, first
//! entity tick = re-pair tick + 1).
//! DETECTS: tag loss on save/load (default 0 → never despawns), a wrong
//! default on load, a countdown that does not resume, entity loss.
//! LIMITS: stock only (see masks above); the trader wanders while counting
//! down (no NoAI); position is asserted once, at re-pair time.

use super::edge_drops_support::{added, removed_at, wait as ev_wait};
use super::edge_persist_support::{Rig, added_of_kind, tracked, wait};
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::vanilla;

/// Flat witness spot (grass top y=64, ~8 blocks from world spawn; same as
/// `edge_persist_stock::POS`).
const POS: [f64; 3] = [8.5, 64.0, 0.5];

#[tokio::test(start_paused = true)]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_trader_despawn_delay_survives_a_same_world_restart() {
    let mut r = Rig::stock().await;
    let c = r.join("TraderPersist").await;
    r.stock_ref()
        .summon("minecraft:wandering_trader", POS, Some("{DespawnDelay:60}"))
        .await;
    let kind = vanilla::entity_type("wandering_trader");
    wait(r.b(), &c, 200, "trader tracked before the restart", |st| {
        st.entities.values().any(|e| e.kind == kind)
    })
    .await;
    let pre = added_of_kind(&c.events_since(0), kind)
        .pop()
        .expect("trader AddEntity before the restart");
    let uuid = pre.uuid;
    assert_eq!(
        pre.pos,
        POS,
        "pre-restart trader position:\n{}",
        fmt_events(&c.events_since(0))
    );

    let mut clients = r.restart(vec![c], &["TraderPersist"]).await.clients;
    let c = clients.remove(0);
    wait(
        r.b(),
        &c,
        200,
        "trader re-tracked by its saved UUID after the restart",
        |st| tracked(st, &uuid).is_some(),
    )
    .await;
    {
        let ev = c.events_since(0);
        let st = c.st();
        let view = tracked(&st, &uuid).expect("trader tracked");
        assert_eq!(
            view.pos,
            POS,
            "trader position after the restart (saved spot):\n{}",
            fmt_events(&ev)
        );
    }

    // Re-pairing AddEntity tick T → first entity tick T+1 → removal at
    // T+60. Network ids are re-assigned on reload; only the UUID persists,
    // and the witness world has exactly one trader (doMobSpawning false).
    let ev = c.events_since(0);
    let (t_add, id_after, _pos2, _vel) = added(&ev, kind)
        .into_iter()
        .next()
        .expect("re-paired AddEntity for the saved trader");
    let mark = c.mark();
    r.b().tick(59).await;
    let ev = c.events_since(mark);
    assert_eq!(
        removed_at(&ev, id_after),
        None,
        "trader must survive tick 59 of the resumed countdown:\n{}",
        fmt_events(&ev)
    );
    let ev = ev_wait(
        r.b(),
        &c,
        mark,
        5,
        "removal at the end of the resumed countdown",
        |ev| removed_at(ev, id_after).is_some(),
    )
    .await;
    let at = removed_at(&ev, id_after).expect("wait returned on removal");
    assert_eq!(
        at,
        t_add + 60,
        "vanilla resumes the saved countdown: removal exactly at re-pair \
         tick {t_add} + 60 (WanderingTrader.java:140,207-212); got {at}:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}
