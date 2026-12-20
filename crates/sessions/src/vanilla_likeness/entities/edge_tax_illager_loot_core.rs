//! `edge_tax_illager_loot_core` — the ILLAGER LOOT slice scenarios
//! (`entities::edge_tax_illager_loot_*`). Wave 3/3 of the illager family
//! (R9 of `SCOUT_ILLAGER_MAP.md` §6): the vindicator emerald kill-source row.
//! Status: AWAITING VALIDATION (every case). UNMASK U2 (2026-12-20,
//! coordinator OP-3): the R9a mask ENT-edge_illager-01 is RETIRED for this
//! row — the vindicator IS in the current MobKind roster (replication/
//! mobs.rs Vindicator :72, from_name :187); the family mask survives ONLY
//! for the still-absent kinds (illusioner/vex/ravager/pillager; corrected
//! mechanism wording at `require_illager_surface`). The stock witnesses
//! carry the contract. SmolMC vindicator death loot = `vec![]` —
//! replication/mobs.rs ("no illager loot table yet") — a DISCREPANCY
//! candidate recorded in the area doc, NEVER a vanilla expectation asserted
//! here (the row's positive leg is count-law-on-what-spawns by design).
//!
//! The pillager captain bottle row (R9b) was EXCLUDED from
//! `edge_tax_monsters_pillager_core.rs` (genuine quirk: the stock witness
//! dropped banner+XP but no bottle — mechanism in that file's header + area
//! doc D-ledger). The loot family prefix stays for the vindicator row per
//! the map §6 naming.
//!
//! All expectations come from `unz/data/minecraft/loot_table/entities/
//! vindicator.json` (full read) + `world/entity/monster/Monster.java` +
//! `server/commands/DamageCommand.java`; the derivation lives in the
//! `edge_tax_illagers_support.rs` WAVE-3 header.
//!
//! Excluded (traced, mechanism stated — area doc): equipment drop chances
//! 0.085 (edge_spawn_nbt/edge_drops2 own the axe/crossbow drops), loot-table
//! DATA structure (edge_loot2_rows.rs:2309-2339/:3981-4012 — data-only),
//! the evoker/ravager loot rows (wave-1/wave-2 owned).

use super::edge_drops_support::{added, cmd, item_data, op_player};
use super::edge_spawn_support::{summon, uuid_string};
use super::edge_tax_illagers_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Event, Spec, fmt_events};

const OP: &str = "TaxVndL";

dual!(
    sc_vindicator_loot_emerald_kill_source /
    stock_vindicator_loot_emerald_kill_source =>
        vindicator_loot_emerald();
);

/// The R9a scene cells: the bare vindicator at [10.5,64,10.5], the op 4.0
/// away (the kill source — retention irrelevant; the row is a kill witness).
const VIND_R9A: [f64; 3] = [10.5, 64.0, 10.5];
const OP_R9A: [f64; 3] = [14.5, 64.0, 10.5];

/// VANILLA: unz/data/minecraft/loot_table/entities/vindicator.json:5-33 (ONE
/// pool, condition `killed_by_player` (:5-7) → minecraft:emerald, set_count
/// uniform(0..1) (:13-19) + enchanted_count_increase looting uniform(0..1)
/// (:20-28); NO oak log, NO unconditional pool): a vindicator killed by a
/// player drops 0 or 1 emeralds (looting 0 here — the op holds no weapon);
/// a `/kill` (genericKill — no source entity) drops NOTHING from the table.
/// PATH: `/damage <uuid> 100 minecraft:generic by <op>` (edge_raid_waves.rs:
/// 578-588 hero-of-village precedent) → die → LootTable → ItemEntity AddEntity
/// (DATA_ITEM stack) — vs `/kill <uuid>` (genericKill, no entity source).
/// EXPECT: the player-kill window carries an emerald ItemEntity with count
/// EXACTLY 1 IF present (set_count uniform(0..1) — a 0 roll spawns nothing:
/// the presence is DISJUNCTIVE, the count is exact); the `/kill` window
/// carries NO emerald ItemEntity.
/// WHY: killed_by_player is satisfied by the `by <op>` source; the condition
/// fails for genericKill (source entity null); set_count 0..1 makes the
/// presence RNG-bounded but the count exact.
/// DETECTS: a loot table that ignores killed_by_player (emerald on /kill), a
/// wrong count, an unconditional pool (the map's confirmed gap — no oak log).
/// LIMITS: the emerald presence is RNG (P(0) = 1/2 per kill — the negative
/// row is the deterministic half; the positive row asserts the count law on
/// whatever spawns, never a guaranteed spawn); the equipment drop 0.085 is
/// owned by edge_spawn_nbt/edge_drops2 (the bare summon's axe is NOT this
/// row's subject — the emerald NAME filter isolates the loot table).
async fn vindicator_loot_emerald(b: &Backend) {
    b.freeze().await;
    let a = op_player(b, OP, OP_R9A).await;
    let emerald = |ev: &[Event]| -> Vec<(u64, i32)> {
        let item_kind = crate::vanilla_likeness::vanilla::entity_type("item");
        added(ev, item_kind)
            .into_iter()
            .filter_map(|(t, id, ..)| {
                item_data(ev, id).and_then(|(n, c)| n.contains("emerald").then_some((t, c)))
            })
            .collect()
    };
    // Positive: the player-source kill (the count law is exact on whatever
    // spawns; the presence is the disjunctive half).
    let m1 = a.mark();
    let v1 = summon(b, &a, "vindicator", VIND_R9A, "").await;
    cmd(
        b,
        &a,
        &format!(
            "damage {} 100 minecraft:generic by {}",
            uuid_string(v1.uuid),
            OP
        ),
        "commands.damage.success",
    )
    .await;
    b.tick(4).await;
    b.quiet().await;
    let pos = emerald(&a.events_since(m1));
    for (_, c) in &pos {
        assert_eq!(
            *c, 1,
            "vanilla: the emerald count is EXACTLY 1 when present (set_count \
             uniform(0..1) — a 0 roll spawns NOTHING; vindicator.json:13-19): \
             {pos:?}"
        );
    }
    // Negative: /kill (genericKill — no source entity → killed_by_player
    // false → NOTHING from the table).
    let m2 = a.mark();
    let v2 = summon(b, &a, "vindicator", VIND_R9A, "").await;
    super::edge_raid_support::kill_uuid(b, &a, v2.uuid).await;
    b.tick(4).await;
    b.quiet().await;
    let neg = emerald(&a.events_since(m2));
    assert!(
        neg.is_empty(),
        "vanilla: a /kill (genericKill — no source entity) drops NO emerald \
         (killed_by_player condition — vindicator.json:5-7): {neg:?}\n{}",
        fmt_events(&a.events_since(m2))
    );
    a.assert_healthy();
}
