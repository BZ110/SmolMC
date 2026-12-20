//! `entities::edge_tax_boss_wither_loot` — the Wither death drops: the
//! custom nether-star ItemEntity (empty loot table — the star is purely
//! custom) and the 50-XP split into four orbs (37/7/3/3) gated on
//! player-credited damage. Status: **Awaiting validation**. Full source
//! map in `edge_tax_boss_wither_support.rs` (module header).
//!
//! SmolMC (U10, 2026-12-20): the roster premise is STALE — WitherBoss IS
//! rostered (mobs.rs:145/:191), `/summon minecraft:wither` succeeds, and
//! both rows EXECUTE (their reds are genuine defect reports: no nether-star
//! drop — mobs.rs:690 WitherBoss drops `vec![]`; no mob XP orbs); the stock
//! witnesses carry the contract.

use super::edge_phys_support::dual;
use super::edge_spawn_support::step_until;
use super::edge_tax_boss_wither_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;

/// VANILLA: the Wither's loot table `entities/wither` has EMPTY pools
/// (`unz/data/minecraft/loot_table/entities/wither.json`; the file fact is
/// already pinned by `edge_loot2_rows.rs`) — the only death drop is the
/// CUSTOM one: `dropCustomDeathLoot` (:495-503) spawns exactly ONE
/// `Items.NETHER_STAR` ItemEntity via `spawnAtLocation(level, ItemLike)`
/// (`Entity.java:2422-2424`: offset 0.0 → EXACTLY at the Wither's position)
/// with `setExtendedLifetime()` (`ItemEntity.java:443-445`: age −6000 →
/// 12000-tick lifetime). The stack rides the synched `DATA_ITEM`
/// (`ItemEntity.java:45,109-110`) → EntityData Stack meta.
/// PATH: setup(NIGHT_CREATIVE) → summon → mark → `/damage <w> 1000000
/// minecraft:generic by @s` (success reply; player credit) → wait
/// RemoveEntities → inspect the log.
/// EXPECT: ≥1 ItemEntity AddEntity within 1.5 blocks of the Wither whose
/// EntityData carries a Stack of `nether_star` count 1; NO other `item`
/// AddEntity in the window (empty loot table); the star survives (its
/// 12000-tick lifetime is not observable here — LIMITS).
/// WHY: the single-item drop, the exact spawn offset and the stack sync
/// are literal source values.
/// DETECTS: a missing star, extra loot-table items, a star dropped away
/// from the Wither, a count other than 1.
/// LIMITS: the Wither may hover between summon and death (1.5-block
/// tolerance on the position); the extended lifetime (12000 ticks) and the
/// star's pickup are not asserted.
async fn sc_wither_death_drops_nether_star_at_its_position(b: &Backend) {
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    let w = summon_wither(b, &c, [4.5, 65.0, 4.5]).await;
    let mark = c.mark();
    damage_wither_by_player(b, &c, 1_000_000.0, "commands.damage.success").await;
    step_until(
        b,
        &c,
        mark,
        40,
        "wither RemoveEntities (death sweep)",
        |ev| remove_ticks(ev, w.id).first().copied().is_some(),
    )
    .await;
    let ev = c.events_since(mark);
    let items = added(&ev, "item");
    assert!(
        !items.is_empty(),
        "PRECONDITION: an ItemEntity AddEntity for the star drop:\n{}",
        fmt_events(&ev)
    );
    // Exactly one item entity: the loot table is empty, so any second
    // `item` would be a spurious drop.
    assert_eq!(
        items.len(),
        1,
        "PRECONDITION: exactly one ItemEntity (empty loot table — the star \
         is the ONLY drop):\n{}",
        fmt_events(&ev)
    );
    let (it, iid, _, ipos) = items[0];
    let d = ((ipos[0] - w.pos[0]).powi(2)
        + (ipos[1] - w.pos[1]).powi(2)
        + (ipos[2] - w.pos[2]).powi(2))
    .sqrt();
    assert!(
        d < 1.5 && it >= w.tick,
        "star ItemEntity at {:?} (tick {it}) not at the Wither {:?} (tick \
         {}) within 1.5:\n{}",
        ipos,
        w.pos,
        w.tick,
        fmt_events(&ev)
    );
    let stacks = item_stacks(&ev, iid);
    assert!(
        stacks
            .iter()
            .any(|(_, s)| s.name() == "nether_star" && s.count == 1),
        "PRECONDITION: the ItemEntity stack is one nether_star (DATA_ITEM \
         sync):\n{}\nstacks: {:?}",
        fmt_events(&ev),
        stacks
    );
    // No kill cleanup: the Wither is already dead (a console `kill` of a
    // dead entity answers "No entity was found", not "Killed").
    c.assert_healthy();
}

/// VANILLA: XP drop is gated on player-credited damage:
/// `dropExperience` (`LivingEntity.java:1663-1668`) requires
/// `lastHurtByPlayerMemoryTime > 0` — set to 100 by
/// `resolvePlayerResponsibleForDamage` (:1480-1484) when the damage source
/// carries the player (`/damage ... by @s`) — plus `shouldDropExperience()`
/// (!isBaby, :588-590) and `MOB_DROPS` (default true). Amount:
/// `xpReward = 50` (`WitherBoss.java:92`) → `Mob.getBaseExperienceReward`
/// (`Mob.java:346-367`: no equipment → exactly 50) →
/// `processMobExperience` (unchanged for an unenchanted killer) →
/// `ExperienceOrb.award` (:206-220) splits by `getExperienceValue`
/// (:357-359): 50 → 37 + 7 + 3 + 3 → FOUR orbs (sequential spawn ids rule
/// out merging — `canMerge` needs an id diff % 40 == 0, :244-246). Orb
/// values ride the synched INT `DATA_VALUE` (`ExperienceOrb.java:33,97-99`).
/// A CONSOLE kill (no source entity) sets no player memory → NO orbs, but
/// the custom star still drops (`dropCustomDeathLoot` is independent).
/// PATH: setup(NIGHT_CREATIVE) → summon A → `/damage 1000000 ... by @s` →
/// wait removal → assert orbs; summon B → console `kill` → wait removal →
/// assert no orbs, star present.
/// EXPECT: kill A: exactly 4 `experience_orb` AddEntities with EntityData
/// Int multiset {37, 7, 3, 3} (sum 50) and the star ItemEntity; kill B:
/// zero `experience_orb` AddEntities, star present.
/// WHY: the split ladder, the gating chain and the merge gate are literal
/// source values; the events are a cumulative log, so later orb pickup/
/// merging cannot erase the spawn rows.
/// DETECTS: orbs without player credit, a wrong split (e.g. 5 orbs of 10,
/// or a single 50 orb), a missing star on the console kill, orbs on a
/// console kill.
/// LIMITS: orb flight/pickup after spawn is not asserted; the exact orb
/// ADD tick within the death window is not pinned (pairing timing); the
/// player's own XP total (pickup-dependent) is not asserted.
async fn sc_wither_death_splits_50_xp_into_four_orbs(b: &Backend) {
    let c = wither_setup(b, super::edge_spawn_support::Env::NIGHT_CREATIVE).await;
    // Leg 1: player-credited kill → 4 orbs (37/7/3/3) + star.
    let w = summon_wither(b, &c, [4.5, 65.0, 4.5]).await;
    let mark = c.mark();
    damage_wither_by_player(b, &c, 1_000_000.0, "commands.damage.success").await;
    step_until(b, &c, mark, 40, "wither A RemoveEntities", |ev| {
        remove_ticks(ev, w.id).first().copied().is_some()
    })
    .await;
    let ev = c.events_since(mark);
    let orbs = added(&ev, "experience_orb");
    assert_eq!(
        orbs.len(),
        4,
        "PRECONDITION: exactly 4 experience_orb AddEntities (50 = 37+7+3+3):\n{}",
        fmt_events(&ev)
    );
    let mut values: Vec<i32> = Vec::new();
    for (_, oid, _, _) in &orbs {
        let ints: Vec<i32> = entity_data_ints(&ev, *oid)
            .into_iter()
            .map(|(_, _, v)| v)
            .collect();
        assert!(
            !ints.is_empty(),
            "PRECONDITION: orb {oid} carries its DATA_VALUE entity data:\n{}",
            fmt_events(&ev)
        );
        // The server may send the SAME value more than once (initial sync
        // + re-sync); the orb's value is the single distinct INT.
        let mut distinct = ints.clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(
            distinct.len(),
            1,
            "orb {oid} must carry exactly one distinct DATA_VALUE, got {ints:?}"
        );
        values.push(distinct[0]);
    }
    values.sort_unstable();
    assert_eq!(
        values,
        vec![3, 3, 7, 37],
        "XP orb value multiset (expected the getExperienceValue split of \
         50: 37+7+3+3)"
    );
    assert_eq!(
        values.iter().sum::<i32>(),
        50,
        "orb values must sum to xpReward 50"
    );
    // The star drops on the player-credited kill too.
    let items = added(&ev, "item");
    assert_eq!(
        items.len(),
        1,
        "PRECONDITION: exactly one ItemEntity (the star):\n{}",
        fmt_events(&ev)
    );
    let stacks = item_stacks(&ev, items[0].1);
    assert!(
        stacks.iter().any(|(_, s)| s.name() == "nether_star"),
        "PRECONDITION: the single ItemEntity is the nether_star:\n{}",
        fmt_events(&ev)
    );
    // Leg 2: console kill (no player credit) → NO orbs, star still drops.
    let w2 = summon_wither(b, &c, [8.5, 65.0, 8.5]).await;
    let mark2 = c.mark();
    kill_wither(b, &c, w2.uuid).await;
    step_until(b, &c, mark2, 40, "wither B RemoveEntities", |ev| {
        remove_ticks(ev, w2.id).first().copied().is_some()
    })
    .await;
    let ev2 = c.events_since(mark2);
    let orbs2 = added(&ev2, "experience_orb");
    assert!(
        orbs2.is_empty(),
        "console kill dropped {} XP orbs (no player credit → \
         lastHurtByPlayerMemoryTime = 0 → dropExperience skipped):\n{}",
        orbs2.len(),
        fmt_events(&ev2)
    );
    let items2 = added(&ev2, "item");
    assert_eq!(
        items2.len(),
        1,
        "PRECONDITION: the custom star drops regardless of XP gating:\n{}",
        fmt_events(&ev2)
    );
    let stacks2 = item_stacks(&ev2, items2[0].1);
    assert!(
        stacks2.iter().any(|(_, s)| s.name() == "nether_star"),
        "PRECONDITION: leg-2 ItemEntity is the nether_star:\n{}",
        fmt_events(&ev2)
    );
    c.assert_healthy();
}

dual! {
    wither_death_drops_nether_star_at_its_position / stock_wither_death_drops_nether_star_at_its_position => sc_wither_death_drops_nether_star_at_its_position();
    wither_death_splits_50_xp_into_four_orbs / stock_wither_death_splits_50_xp_into_four_orbs => sc_wither_death_splits_50_xp_into_four_orbs();
}
