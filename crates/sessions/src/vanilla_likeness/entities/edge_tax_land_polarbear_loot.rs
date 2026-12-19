//! `edge_tax_land_polarbear` LOOT rows — the DROP-LAW slice of the trio
//! (uniform setup mask ENT-edge_polarbear_panda_parrot-01). Status: AWAITING
//! VALIDATION. PB4 polar-bear raw-fish law, PD6 panda bamboo, PR5 parrot
//! feather.
//!
//! The full wire-index inventory (RE-DERIVED chain), the mask class and the
//! shared constants live in `edge_tax_land_polarbear_support`.
//!
//! # XP exclusion (R1 — one-attempt rule applied)
//!
//! NO experience-table datapack exists in `unz/data/` (directory listing: no
//! `*experience*` file; the only hit is a villager-trade item). 26.3 XP is
//! CODE-SIDE: `Mob.xpReward` (`Mob.java:129`, default 0) +
//! `Mob.getBaseExperienceReward` (`Mob.java:346-360`); the trio's
//! registrations carry NO xpReward builder call (`EntityTypes.java:292` —
//! the POLAR_BEAR builder chain ends at `clientTrackingRange(10)`), and
//! `PolarBear.java`/`Parrot.java` contain no `xpReward`/`experience`
//! override. Per the coordinator's R1 discipline the PB4 XP assertion is
//! DROPPED with this mechanism wording — the fish/loot laws carry the row.
//! (No ExperienceOrb assertion ships in EITHER direction: a 0-XP reading is
//! plausible for 26.3 but the value surface is not citable from unz.)

use super::edge_loot2_support::sword_kill;
use super::edge_spawn_support::{ok, summon};
use super::edge_tax_land_polarbear_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::{Client, Spec};
use crate::vanilla_likeness::vanilla;

/// The rig player MUST be named `edge_spawn_support::OP` ("SpawnOp"):
/// the shared `sword_kill` → `charged_strike` → `approach` → `place`
/// teleports that hardcoded name (edge_loot2_support.rs:156) — a different
/// name makes the stock console answer "No entity was found" and the
/// reference-server tp echo wait time out (shard 17o33kcm/1s9oe4vc red
/// form, D15).
const OP_LOOT: &str = "SpawnOp";

/// Give the PLAIN netherite sword the kill design always intended (the
/// module doc: "the kill is by a player sword ... stays unenchanted" —
/// `#minecraft:smelts_loot` is an ENCHANT condition, a plain sword keeps
/// the PB4 furnace_smelt branch FALSE). Damage leg: bare-hand charged
/// strikes (~1-2) leave panda 20 / bear 30 HP ALIVE through 8 strikes
/// (shard nqk5k0ju red form, D16); the sword's ~8-9/hit lands the kill
/// inside the bound. The give fills hotbar slot 0 (the rig inventory is
/// empty; the selected slot stays 0).
async fn give_plain_sword(b: &Backend, a: &Client) {
    ok(
        b,
        a,
        &format!("give {OP_LOOT} minecraft:netherite_sword 1"),
        "commands.give.success.single",
    )
    .await;
    b.refresh_inventory(a).await;
}

/// All ItemEntity adds in `ev` as (tick, id, pos) — the item drop surface.
fn item_adds(ev: &[crate::vanilla_likeness::harness::Event]) -> Vec<(u64, i32, [f64; 3])> {
    added(ev, vanilla::entity_type("item"))
        .into_iter()
        .map(|(t, id, pos, _)| (t, id, pos))
        .collect()
}

/// The dropped (name, count) of item entity `id` in `ev`.
fn dropped(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> Option<(String, i32)> {
    item_data(ev, id)
}

// ---------------------------------------------------------------------------
// PB4 — polar bear: raw fish drop law
// ---------------------------------------------------------------------------

/// VANILLA: `unz/data/minecraft/loot_table/entities/polar_bear.json`: one
///   pool, `rolls: 1`, two weighted entries — `minecraft:cod` weight 3 and
///   `minecraft:salmon` weight 1 (the roll picks EXACTLY ONE entry, 75/25).
///   Each entry's modifier chain: `furnace_smelt` with an `any_of` condition
///   (this-entity `is_on_fire` OR direct_attacker `#minecraft:smelts_loot`
///   enchant) — a BARE-HAND/sword kill satisfies NEITHER term, so fish drop
///   RAW; then `set_count` uniform 0..2 REPLACES the count (the weight no
///   longer scales quantity); then `enchanted_count_increase` looting 0..1
///   (looting level 0 ⇒ +0). Outcome space: NO drop (count rolled 0) OR
///   EXACTLY ONE ItemEntity of cod|salmon with count 1..2 — never two item
///   entities, never bamboo/feather, never cooked fish. The kill is by a
///   player sword (the direct_attacker equipment path stays unenchanted).
///   NoAI (`{NoAI:1b}`) keeps the bear from retaliating during the kill
///   window (the NoAI leg doubles as the MOB_FLAGS 15 probe — PB2 owns the
///   exact assertion; here it is setup). Death surface: EntityEvent 3
///   (`edge_spawn_kill.rs:21,40` proves NoAI mobs still emit it —
///   `sword_kill`'s death detector works).
/// PATH: op player; summon `{NoAI:1b}` bear adjacent; `sword_kill` (bounded,
///   re-places + re-charges per swing); settle 5 ticks (the drop AddEntity
///   packets pump with the death tick); exact item-shape asserts.
/// EXPECT: ≤ 1 ItemEntity add; if present: name ∈ {cod, salmon} EXACTLY,
///   count ∈ 1..=2, position within 3 blocks of the summon spot (knockback
///   slack). NO other item type may appear.
/// WHY: the table is data — the outcome space is closed and finite; the
///   conditional smelt makes RAW the only lawful name set on this path.
/// DETECTS: a cooked-fish name (smelt condition wrongly true), two item
///   entities (pool rolled twice), count outside 1..2 (set_count bypassed),
///   a bamboo/feather cross-drop, the weight law read as two drops.
/// LIMITS: the 75/25 cod-vs-salmon split is RNG — only the union is
///   asserted; the looting +1 leg needs an enchanted sword (out of scope);
///   the XP leg is EXCLUDED per the R1 mechanism note above.
async fn sc_polarbear_raw_fish_drop_law(b: &Backend) {
    require_pbp_surface(b, "polar bear fish drop law");
    b.freeze().await;
    let a = op_player(b, OP_LOOT, [8.5, 64.0, 8.5]).await;
    let pos = [10.0, 64.0, 8.5];
    let bear = summon(b, &a, "polar_bear", pos, "{NoAI:1b}").await;
    give_plain_sword(b, &a).await;
    // D17: `/give` briefly spawns the sword as an ItemEntity at the player
    // position (observed t21, removed t22 (RemoveEntities) — shard jtou4fjw
    // red form: the equip precondition's noise counted as a drop). The
    // drop window opens AFTER the equip settles: the sword's AddEntity
    // falls before `mk`; the kill's drop + its EntityData pairing fall
    // after. XP orbs (a non-Item kind) stay excluded by `item_adds`.
    steps(b, 2).await;
    let mk = a.mark();
    sword_kill(b, &a, bear.id, 8).await;
    steps(b, 5).await;
    let ev = a.events_since(mk);
    let items = item_adds(&ev);
    assert!(
        items.len() <= 1,
        "vanilla: the polar bear pool is rolls:1 — AT MOST ONE ItemEntity may \
         drop (polar_bear.json), got {}:\n{}",
        items.len(),
        fmt_events(&ev)
    );
    if let Some((_, id, ipos)) = items.first() {
        let (name, count) = dropped(&ev, *id)
            .unwrap_or_else(|| panic!("PRECONDITION: item #{id} must pair its stack (ItemEntity DATA_ITEM, edge_drops_support.rs:62-64)"));
        assert!(
            name == "cod" || name == "salmon",
            "vanilla: a bare-sword kill fails BOTH furnace_smelt condition \
             terms (polar_bear.json any_of: is_on_fire / smelts_loot \
             enchant) → the drop must be RAW cod|salmon, got {name} x{count}:\n{}",
            fmt_events(&ev)
        );
        assert!(
            (1..=2).contains(&count),
            "vanilla: set_count uniform 0..2 (polar_bear.json) → count ∈ 1..2 \
             (0 filters the entry out entirely), got {name} x{count}:\n{}",
            fmt_events(&ev)
        );
        let dx = ipos[0] - pos[0];
        let dz = ipos[2] - pos[2];
        assert!(
            (dx * dx + dz * dz).sqrt() <= 3.0,
            "vanilla: the drop spawns at the dying bear ({pos:?}) — got {ipos:?} \
             (> 3 blocks = knockback implausible, the item is from elsewhere)"
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PD6 — panda: bamboo drop law
// ---------------------------------------------------------------------------

/// VANILLA: `unz/data/minecraft/loot_table/entities/panda.json`: one pool,
///   `rolls: 1`, ONE entry `minecraft:bamboo` with `set_count` fixed 1 —
///   a panda death ALWAYS drops exactly one bamboo (no condition, no RNG,
///   no smelt, no looting modifier in the chain).
/// PATH: op player; summon `{NoAI:1b}` panda adjacent; `sword_kill`;
///   settle 5; exact asserts.
/// EXPECT: EXACTLY ONE ItemEntity named bamboo with count 1, within 3
///   blocks of the summon spot; no other item type.
/// WHY: the table has one unconditional entry with a fixed count — the
///   outcome is deterministic, so the assertion is exact (no band).
/// DETECTS: zero drops (entry lost), count ≠ 1 (set_count bypassed), a
///   wrong name, a second item entity.
/// LIMITS: the merge/pickup behaviour is edge_drops territory; here only
///   the death-drop shape is asserted.
async fn sc_panda_bamboo_drop_law(b: &Backend) {
    require_pbp_surface(b, "panda bamboo drop law");
    b.freeze().await;
    let a = op_player(b, OP_LOOT, [8.5, 64.0, 8.5]).await;
    let pos = [10.0, 64.0, 8.5];
    let panda = summon(b, &a, "panda", pos, "{NoAI:1b}").await;
    give_plain_sword(b, &a).await;
    // D17: see the bear test — the give-time sword ItemEntity noise falls
    // outside the post-equip window `mk`.
    steps(b, 2).await;
    let mk = a.mark();
    sword_kill(b, &a, panda.id, 8).await;
    steps(b, 5).await;
    let ev = a.events_since(mk);
    let items = item_adds(&ev);
    assert_eq!(
        items.len(),
        1,
        "vanilla: panda.json is ONE unconditional bamboo entry with set_count \
         1 — EXACTLY one ItemEntity must drop:\n{}",
        fmt_events(&ev)
    );
    let (_, id, ipos) = items[0];
    let (name, count) =
        dropped(&ev, id).unwrap_or_else(|| panic!("PRECONDITION: item #{id} must pair its stack"));
    assert_eq!(
        (name.as_str(), count),
        ("bamboo", 1),
        "vanilla: the panda drop is bamboo x1 EXACTLY (panda.json set_count \
         fixed 1), got {name} x{count}:\n{}",
        fmt_events(&ev)
    );
    let dx = ipos[0] - pos[0];
    let dz = ipos[2] - pos[2];
    assert!(
        (dx * dx + dz * dz).sqrt() <= 3.0,
        "vanilla: the drop spawns at the dying panda ({pos:?}), got {ipos:?}"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// PR5 — parrot: feather drop law
// ---------------------------------------------------------------------------

/// VANILLA: `unz/data/minecraft/loot_table/entities/parrot.json`: one pool,
///   `rolls: 1`, ONE entry `minecraft:feather` with `set_count` uniform
///   1..2, then `enchanted_count_increase` looting 0..1 (level 0 ⇒ +0).
///   Outcome: EXACTLY ONE ItemEntity of feather with count 1..2 (the count
///   can never be 0 — the uniform min is 1).
/// PATH: op player; summon `{NoAI:1b}` parrot adjacent; `sword_kill`
///   (parrot max health 6.0 — `Parrot.java:176` — so ≤ 8 bounded strikes
///   always land the kill); settle 5; exact asserts.
/// EXPECT: EXACTLY ONE ItemEntity named feather with count ∈ 1..=2, within
///   3 blocks of the summon spot; no other item type.
/// WHY: one unconditional entry, uniform count ≥ 1 — the presence is
///   deterministic; only the count bands.
/// DETECTS: zero drops, count 0 or ≥ 3, a wrong name, a second entity.
/// LIMITS: the looting +1 leg needs an enchanted sword (out of scope); the
///   XP leg is EXCLUDED per the R1 mechanism note (module doc).
async fn sc_parrot_feather_drop_law(b: &Backend) {
    require_pbp_surface(b, "parrot feather drop law");
    b.freeze().await;
    let a = op_player(b, OP_LOOT, [8.5, 64.0, 8.5]).await;
    let pos = [10.0, 64.0, 8.5];
    let parrot = summon(b, &a, "parrot", pos, "{NoAI:1b}").await;
    give_plain_sword(b, &a).await;
    // D17: see the bear test — the give-time sword ItemEntity noise falls
    // outside the post-equip window `mk`.
    steps(b, 2).await;
    let mk = a.mark();
    sword_kill(b, &a, parrot.id, 8).await;
    steps(b, 5).await;
    let ev = a.events_since(mk);
    let items = item_adds(&ev);
    assert_eq!(
        items.len(),
        1,
        "vanilla: parrot.json is ONE unconditional feather entry — EXACTLY \
         one ItemEntity must drop:\n{}",
        fmt_events(&ev)
    );
    let (_, id, ipos) = items[0];
    let (name, count) =
        dropped(&ev, id).unwrap_or_else(|| panic!("PRECONDITION: item #{id} must pair its stack"));
    assert_eq!(
        name.as_str(),
        "feather",
        "vanilla: the parrot drop is feather (parrot.json), got {name} x{count}:\n{}",
        fmt_events(&ev)
    );
    assert!(
        (1..=2).contains(&count),
        "vanilla: set_count uniform 1..2 (parrot.json; min 1 — never zero) \
         then looting +0 at level 0, got feather x{count}:\n{}",
        fmt_events(&ev)
    );
    let dx = ipos[0] - pos[0];
    let dz = ipos[2] - pos[2];
    assert!(
        (dx * dx + dz * dz).sqrt() <= 3.0,
        "vanilla: the drop spawns at the dying parrot ({pos:?}), got {ipos:?}"
    );
    a.assert_healthy();
}

dual! {
    polarbear_raw_fish_drop_law / stock_polarbear_raw_fish_drop_law => sc_polarbear_raw_fish_drop_law();
    panda_bamboo_drop_law / stock_panda_bamboo_drop_law => sc_panda_bamboo_drop_law();
    parrot_feather_drop_law / stock_parrot_feather_drop_law => sc_parrot_feather_drop_law();
}
