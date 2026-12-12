//! `entities::edge_raid_persist` — the raid + raider persistence surface
//! across a same-world server restart (Awaiting validation).
//!
//! Source map (full citations in `edge_raid_support.rs`):
//! - `Raids` is SavedData (`RAID_FILE_ID "raids"`, `Raids.java:35-45`);
//!   `MinecraftServer.stop` saves level data + SavedData, and `Stock::
//!   restart` relaunches the same work directory, so the raid reloads with
//!   `Raid.MAP_CODEC` (:73-98: started, active, ticks_active,
//!   raid_omen_level, groups_spawned, cooldown_ticks, post_raid_ticks,
//!   total_health, group_count, status, center, heroes_of_the_village).
//! - The reloaded raid builds its boss bar in the PRIVATE constructor
//!   (:152-167): a NEW `ServerBossEvent` with a fresh insecure UUID and the
//!   `BossEvent` default progress 1.0F (the public constructor's
//!   `setProgress(0.0F)` at :146 is NOT run). The reloaded raiders rejoin
//!   via `Raider.readAdditionalSaveData` (:218-238: `Wave`, `CanJoinRaid`,
//!   `RaidId` → `addWaveMob(level, wave, this, false)` — health NOT re-added,
//!   `totalHealth` comes from the codec — and `setLeader` for a patrol
//!   leader, re-equipping the banner). `addWaveMob` ends with
//!   `updateBossbar` — with undamaged raiders that is 1.0 == 1.0, silent —
//!   so the post-restart ADD to the rejoining player carries progress 1.0
//!   (unlike a fresh raid's 0.0).
//! - The bar re-ADD itself: mid-wave (raiders alive) the inter-wave block is
//!   skipped, so `updatePlayers` runs from the `ticksActive % 20 == 0` block
//!   (:352-354) — within 20 ticks of the first stepped tick after rejoin.
//! - The village survives the restart: POI records persist WITH their ticket
//!   state (`PoiManager extends SectionStorage<PoiSection, PoiSection.Packed>`,
//!   `PoiManager.java:44-52`; `PoiRecord.pack` :31 carries `freeTickets`),
//!   and `SerializableChunkData.read` re-validates them against the blocks
//!   (:193-214, `checkConsistencyWithBlocks`) — so `isVillage(center)` keeps
//!   holding and the reloaded raid does NOT go to LOSS.
//! - Raider entities reload with their saved UUIDs (entity data), so the
//!   rejoining player sees the SAME uuid set re-Added.
//!
//! SmolMC: the scenario fails at the village fixture's villager summon
//! (`commands.summon.failed`), a uniform SETUP mask — SmolMC has no raid,
//! no villager and no SavedData surface to persist. The stock witness
//! carries the contract.

use super::edge_raid_support::*;
use super::edge_spawn_support::{Env, step_until, uuid_string};
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;
use crate::vanilla_likeness::vanilla;
use std::collections::{HashMap, HashSet};

/// Dual restart scenarios: `$smol` on SmolMC (world-save checkpoint +
/// restart), `$stock` (ignored) on stock vanilla 26.3 with `Stock::restart`.
/// Each scenario is `async fn(&mut RaidRr)`. (The area-local twin of the
/// world slice's `edge_wres_rst_support::dual_rst!` — this slice registers
/// only in its own copy and must not touch the shared harness.)
macro_rules! dual_rst {
    ($($(#[$m:meta])* $smol:ident / $stock:ident => $scenario:ident ( $($arg:expr),* );)*) => {
        $(
            $(#[$m])*
            #[tokio::test(start_paused = true)]
            async fn $smol() {
                let mut r = crate::vanilla_likeness::entities::edge_raid_support::RaidRr::smolmc(
                    stringify!($smol),
                )
                .await;
                $scenario(&mut r $(, $arg)*).await;
            }
        )*
        $(
            $(#[$m])*
            #[tokio::test]
            #[ignore = "requires stock vanilla 26.3"]
            async fn $stock() {
                let mut r = crate::vanilla_likeness::entities::edge_raid_support::RaidRr::stock().await;
                $scenario(&mut r $(, $arg)*).await;
            }
        )*
    };
}

/// VANILLA: a raid mid-wave-1 survives a same-world restart: the rejoining
/// player gets ONE boss-bar ADD for the reloaded raid with a NEW bar UUID
/// (the private constructor builds a fresh `ServerBossEvent`), progress
/// EXACTLY 1.0 (the `BossEvent` default — the reloaded raiders are
/// undamaged, so the reload-time `updateBossbar` is silent), color RED 2,
/// overlay NOTCHED_10 2, flags 0 — and the wave-1 raiders re-appear with
/// IDENTICAL UUIDs and kinds. The bar then stays stable (no REMOVE, no
/// progress packet) through a 10-tick observation window.
/// PATH: village → Bad Omen amp 0 → raid → wave 1 (bulk-stepped to
/// ADD_tick+299) → record the bar UUID + raider uuid/kind map → restart the
/// backend on the same world → rejoin → bounded wait for the re-ADD →
/// full-log scan for the reloaded raiders (their AddEntities ride the join
/// tracking, before the first stepped tick) → 10-tick stability window.
/// EXPECT: as derived.
/// WHY: the persistence sources above; the 1.0 progress distinguishes the
/// reloaded raid's private-ctor bar from a fresh raid's 0.0 bar (a restart
/// that silently re-created the raid would show 0.0 and a 300-tick restart).
/// DETECTS: a raid that does not persist (no re-ADD), a re-ADD with the old
/// progress semantics (0.0), lost raider entities (uuid set mismatch), a
/// reloaded raid that immediately goes to LOSS (REMOVE inside the window),
/// a spurious progress packet on the stable bar.
/// LIMITS: the re-ADD tick is bounded (≤60 — the % 20 phase plus the join
/// tracking), not pinned; the reloaded raiders' health is not wire-observable
/// (the 1.0 progress is its only evidence); this witness needs a full server
/// restart (slow class).
async fn sc_raid_persists_across_restart_with_progress_one(r: &mut RaidRr) {
    // --- pre-restart: village → raid → wave 1 -----------------------------
    let (c, pre_bar_uuid, pre_uuids, pre_kinds) = {
        let b = r.b();
        let c = village(b, "Persist1", Env::NIGHT_CREATIVE).await;
        let (mark, _conv) = start_raid_via_omen(b, &c, 0).await;
        let (a_tick, pre_add) = single_add(&c.events_since(mark));
        b.tick_bulk(299).await;
        b.quiet().await;
        let w1 = raiders_at(&c.events_since(mark), a_tick + 299);
        assert!(
            !w1.is_empty(),
            "PRECONDITION: wave 1 spawned before the restart:\n{}",
            fmt_events(&c.events_since(mark))
        );
        let uuids: HashSet<[u8; 16]> = w1.iter().map(|x| x.uuid).collect();
        let kinds: HashMap<[u8; 16], String> =
            w1.iter().map(|x| (x.uuid, x.kind.clone())).collect();
        (c, pre_add.id, uuids, kinds)
    };
    // --- restart on the same world + rejoin -------------------------------
    let clients = r.restart(vec![c], &["Persist1"]).await;
    let c2 = clients.into_iter().next().expect("rejoined client");
    // The reloaded raiders ride the join tracking (their AddEntities are in
    // the fresh client's log BEFORE the first stepped tick) — scan the whole
    // log, not a window.
    let all = {
        let st = c2.st();
        st.events.clone()
    };
    let want_villager = vanilla::entity_type("villager");
    let villager_back = all
        .iter()
        .any(|e| matches!(e.pkt, Cb::AddEntity { kind, .. } if kind == want_villager));
    assert!(
        villager_back,
        "PRECONDITION: the villager reloaded (the village POI that keeps \
         the raid from going to LOSS):\n{}",
        fmt_events(&all)
    );
    let reloaded = raider_adds(&all, &RAIDER_ORDER);
    let reloaded_uuids: HashSet<[u8; 16]> = reloaded.iter().map(|x| x.uuid).collect();
    assert_eq!(
        reloaded_uuids, pre_uuids,
        "the reloaded wave-1 raiders must carry the IDENTICAL uuid set \
         (pre-restart {:?} vs post-restart {:?})",
        pre_uuids, reloaded_uuids
    );
    let mut kind_mismatch: Vec<String> = Vec::new();
    for x in &reloaded {
        match pre_kinds.get(&x.uuid) {
            Some(k) if *k == x.kind => {}
            other => kind_mismatch.push(format!(
                "{}: {} != {:?}",
                uuid_string(x.uuid),
                x.kind,
                other
            )),
        }
    }
    assert!(
        kind_mismatch.is_empty(),
        "reloaded raider kinds must match the pre-restart kinds:\n{}",
        kind_mismatch.join("\n")
    );
    // --- the re-ADD (bounded: the % 20 phase + join tracking) -------------
    let m = c2.mark();
    let b2 = r.b();
    step_until(
        b2,
        &c2,
        m,
        60,
        "PRECONDITION: the reloaded raid's boss-bar ADD",
        |ev| boss_hits(ev).iter().any(|h| h.op == 0),
    )
    .await;
    let hits = boss_hits(&c2.events_since(m));
    let adds: Vec<&BossHit> = hits.iter().filter(|h| h.op == 0).collect();
    assert_eq!(
        adds.len(),
        1,
        "PRECONDITION: exactly one re-ADD:\n{}",
        fmt_events(&c2.events_since(m))
    );
    let a = adds[0];
    assert_ne!(
        a.id, pre_bar_uuid,
        "the reloaded raid builds a NEW ServerBossEvent (fresh insecure \
         UUID) — the re-ADD must not reuse the pre-restart bar UUID"
    );
    assert_eq!(
        a.name_key.as_deref(),
        Some("event.minecraft.raid"),
        "re-ADD name"
    );
    assert_eq!(
        a.progress,
        Some(1.0),
        "re-ADD progress 1.0: the PRIVATE Raid ctor (Raid.java:152-167) never \
         calls setProgress, so the BossEvent ctor default 1.0F (BossEvent.java \
         :20-26) survives; the reload-time addWaveMob(updateHealth=false) \
         runs updateBossbar per raider read (Raid.java:770) at \
         health/totalHealth = 24N/24N = 1.0 — equal, so silent; a FRESHLY \
         constructed raid would show 0.0 (public ctor setProgress(0.0F), \
         Raid.java:146) — the 1.0 is the reload discriminator"
    );
    assert_eq!(a.color, Some(2), "re-ADD color RED");
    assert_eq!(a.overlay, Some(2), "re-ADD overlay NOTCHED_10");
    assert_eq!(a.flags, Some(0), "re-ADD flags 0");
    // --- stability window: no REMOVE, no progress packet ------------------
    b2.tick(10).await;
    b2.quiet().await;
    let hits = boss_hits(&c2.events_since(m));
    let removes: Vec<&BossHit> = hits.iter().filter(|h| h.op == 1).collect();
    assert!(
        removes.is_empty(),
        "the reloaded raid must survive the observation window (no REMOVE — \
         a LOSS would mean the village POI did not persist):\n{}",
        fmt_events(&c2.events_since(m))
    );
    let progs: Vec<String> = hits
        .iter()
        .filter(|h| h.op == 2)
        .map(|h| format!("op 2 progress {:?} at tick {}", h.progress, h.tick))
        .collect();
    assert!(
        progs.is_empty(),
        "the stable bar sends no progress packets (updateBossbar at 1.0 is \
         equality-suppressed): {}",
        progs.join(", ")
    );
    c2.assert_healthy();
}

dual_rst! {
    raid_persists_across_restart_with_progress_one / stock_raid_persists_across_restart_with_progress_one => sc_raid_persists_across_restart_with_progress_one();
}
