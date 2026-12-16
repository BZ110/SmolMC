//! Third stock-witness batch for the committed ENT slice
//! (`entities/loot_xp_matrix.rs`, `lifecycle_deep.rs`), covering the
//! tier-2 residuals after `ent_stock_witness.rs` / `ent_stock_witness2.rs` /
//! `ent_stock_witness_arrows.rs` (those files stay byte-identical).
//!
//! Stock-only (`#[ignore = "requires stock vanilla 26.3"]`, run with
//! `-- --ignored`); each witness cites the committed SmolMC test it pins in
//! its `PINNED:` doc line. Expected values come only from
//! `unz/net/minecraft/**` and `unz/data/minecraft/**` (re-verified per
//! witness); a stock failure means the witness expectation or setup is wrong
//! — reconstruct from `unz/`, never accept, skip, or weaken.
//!
//! Status: AWAITING VALIDATION.
//!
//! Shared stock observation facts reused here (traced in the sibling witness
//! files and re-confirmed against `unz/` for this batch):
//! - Item drops are read from the event stream: `AddEntity(item)` +
//!   `EntityData` index 8 (`MetaValue::Stack`) — `ItemEntity` declares its
//!   stack accessor after `Entity`'s eight base accessors
//!   (`Entity.java:257-271`; `ItemEntity.java:109-111`), the same wire
//!   position the committed `loot_xp_matrix.rs::item_drops` reader uses.
//!   Drop packets precede any pickup, so reading the stream (the committed
//!   `ent_stock_witness2.rs` cow-row pattern, stock-proven) needs no
//!   move-away fixture.
//! - Mob synched-data index provenance: ids come from the static DECLARATION
//!   order per class in the hierarchy (`ClassTreeIdRegistry.define`,
//!   `util/ClassTreeIdRegistry.java:41-47` — sequential per superclass), NOT
//!   the `defineSynchedData` order: `Entity`'s eight base accessors
//!   (`Entity.java:257-271`, indices 0-7), `LivingEntity`'s seven
//!   (`LivingEntity.java:184-190`, indices 8-14, health at index 9 — the
//!   second declaration), `Mob`'s one (`Mob.java:103`, index 15),
//!   `AgeableMob`'s two (`AgeableMob.java:30-31`, baby at index 16,
//!   AGE_LOCKED at index 17).
//! - `Entity.DATA_CUSTOM_NAME` is index 2 (`Entity.java:257-271` declaration
//!   order), decoded by the harness as `MetaValue::OptText`.
//! - Melee charge: the diamond sword delay is 12.5 ticks
//!   (`sword(ToolMaterial.DIAMOND, 3.0F, -2.4F)`, `Items.java:1322`;
//!   attack speed 4.0 − 2.4, `Attributes.java` / `ToolMaterial.java:26,50-52`),
//!   full damage at scale 1.0 needs ticker ≥ 12
//!   (`getAttackStrengthScale`, `Player.java:1801-1803`); every kill loop
//!   charges 14 ticks after the sword fixture and swings every 14 ticks
//!   (step(1) re-approach + step(13) recharge = 14 ≥ 12.5 delay, so full
//!   charge still holds; the committed `ent_stock_witness2.rs` cow-row
//!   cadence, stock-proven).
//! - Raw sword damage: player base ATTACK_DAMAGE 1.0 (`Player.java:210`)
//!   + sword modifier 3.0 + DIAMOND bonus 3.0 = 7.0
//!   (`ToolMaterial.java:26,50-52`); zombie ARMOR 2.0 with toughness 0 gives
//!   `7 × (1 − 0.4/25) = 6.888` (`CombatRules.java:20-46`,
//!   `Zombie.java:135-137`).
//! - Stock time model: `step(n)` is n console `tick step 1` commands (exact
//!   per-tick stamps); `step_bulk(n)` advances n ticks in one command (all
//!   packets stamped t+n) — per-tick stepping whenever a stamp-relative
//!   bound matters, bulk for long persistence windows (chunk ≤ 330, the
//!   largest bulk used by existing stock tests).

use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::{Cb, MetaValue, out};
use crate::vanilla_likeness::harness::stock::Stock;
use crate::vanilla_likeness::vanilla;
use std::collections::BTreeMap;

/// Item drop counts (name -> total) from `item` AddEntity + EntityData
/// index 8 stack packets in `ev` — the same reader the committed
/// `loot_xp_matrix.rs::item_drops` and `ent_stock_witness2.rs` use.
fn drop_counts(
    ev: &[crate::vanilla_likeness::harness::Event],
    item_kind: i32,
) -> BTreeMap<String, i32> {
    let mut counts: BTreeMap<String, i32> = BTreeMap::new();
    for e in ev {
        if let Cb::AddEntity { id: eid, kind, .. } = e.pkt
            && kind == item_kind
            && let Some((name, n)) = ev.iter().find_map(|d| match &d.pkt {
                Cb::EntityData { id: did, values } if *did == eid => {
                    values.iter().find_map(|(k, v)| match (k, v) {
                        (8, MetaValue::Stack(st)) => Some((st.name().to_string(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            })
        {
            *counts.entry(name).or_default() += n;
        }
    }
    counts
}

/// Newest BOOLEAN synched-data value for index `idx` of entity `target`
/// across `ev` (oldest first, newest wins).
fn latest_meta_bool(
    ev: &[crate::vanilla_likeness::harness::Event],
    target: i32,
    idx: u8,
) -> Option<bool> {
    ev.iter().rev().find_map(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == target => {
            values.iter().find_map(|(k, v)| match (k, v) {
                (k, MetaValue::Bool(b)) if *k == idx => Some(*b),
                _ => None,
            })
        }
        _ => None,
    })
}

/// All FLOAT health (index 9, `LivingEntity.java:331` DATA_HEALTH_ID after
/// `Entity`'s eight base accessors) updates for `target` in `ev`, oldest
/// first.
fn health_updates(ev: &[crate::vanilla_likeness::harness::Event], target: i32) -> Vec<f32> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::EntityData { id, values } if *id == target => {
                values.iter().find_map(|(k, v)| match (k, v) {
                    (9, MetaValue::Float(h)) => Some(*h),
                    _ => None,
                })
            }
            _ => None,
        })
        .collect()
}

/// Index-9 health values for `target` in `ev` that differ from `baseline`
/// (the spawn-sync health), oldest first, deduplicated — the
/// damage-trajectory reader. Synched data is only re-sent when the stored
/// value changes (`SynchedEntityData.set` dirty-flag), so an identical value
/// is never a new observation; anything else is a health change.
fn health_changes_from(
    ev: &[crate::vanilla_likeness::harness::Event],
    target: i32,
    baseline: f32,
) -> Vec<f32> {
    let mut out = Vec::new();
    let mut last: Option<f32> = None;
    for e in ev {
        if let Cb::EntityData { id, values } = &e.pkt
            && *id == target
        {
            for (k, v) in values {
                if let (9, MetaValue::Float(h)) = (k, v) {
                    if *h != baseline && last.map_or(true, |l| *h != l) {
                        out.push(*h);
                    }
                    last = Some(*h);
                }
            }
        }
    }
    out
}

/// Count of `DamageEvent` packets for victim `target` with damage type `ty`.
fn count_damage_events(
    ev: &[crate::vanilla_likeness::harness::Event],
    target: i32,
    ty: i32,
) -> usize {
    ev.iter()
        .filter(|e| {
            matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, .. } if *id == target && *source_type == ty
            )
        })
        .count()
}

/// Shared body of the loot-matrix rows: summon `mob` at [2.5, 64.0, 0.5]
/// at night, kill it with an unenchanted diamond sword using only
/// full-damage swings (creative: the killer is never a mob target, so no
/// retaliation/fuse confound — the loot gates are unaffected by the
/// killer's gamemode), then check every dropped item against the vanilla
/// loot-table ranges in `allowed` (name, min, max) and require every
/// `min > 0` entry. Mirrors the committed `loot_xp_matrix.rs::
/// loot_matrix_row` contract shape and the stock-proven
/// `ent_stock_witness2.rs` cow-row mechanics (mark before summon: the
/// console `summon` can flush the spawn-sync AddEntity before the command
/// feedback returns).
async fn loot_row(
    mob: &str,
    name: &str,
    hits: u32,
    allowed: &[(&str, i32, i32)],
    creative: bool,
    nbt: Option<&str>,
    color_gate: bool,
) {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join(name).await;
    stock.freeze().await;
    // Night so zombie/skeleton do not burn (burning would smelt drops and
    // change the loot outcome via the furnace_smelt modifiers).
    stock.time_set(18_000).await;
    if creative {
        stock.gamemode("creative", name).await;
    }
    stock
        .run(
            &format!("item replace entity {name} hotbar.0 with minecraft:diamond_sword 1"),
            "Replaced ",
        )
        .await;
    stock.tp(name, [0.5, 64.0, 0.5], None).await;
    stock.step(1).await;
    // Charge the first swing to full damage (module doc: charge citation).
    stock.step(14).await;

    // Mark BEFORE the summon (spawn-sync flush race, ent_stock_witness2
    // cow-row note).
    let mark = a.mark();
    stock
        .summon(&format!("minecraft:{mob}"), [2.5, 64.0, 0.5], nbt)
        .await;
    stock.step(2).await;
    let mob_kind = vanilla::entity_type(mob);
    let id = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == mob_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: {mob} AddEntity after /summon:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert!(
        a.st().entities.contains_key(&id),
        "PRECONDITION: {mob} #{id} tracked after summon"
    );
    if color_gate {
        // Fixture precondition evidence (sheep rows): the sheep must be
        // white. White (0) is the DEFINED default (`Sheep.java:117`
        // `define(DATA_WOOL_ID, (byte)0)`), and synched data only broadcasts
        // changes — a white sheep's spawn sync carries NO index-18 packet
        // (`Sheep.DATA_WOOL_ID`, index 18 — the first Sheep accessor after
        // Entity 8 + LivingEntity 7 + Mob 1 + AgeableMob 2), while a
        // non-white one broadcasts Byte(n≠0) (the round-2 gray spawn carried
        // (18, Byte(7))). So the gate is: no non-zero index-18 color
        // broadcast for this sheep before the kill loop. Without it the
        // white_wool expectation could pass for the wrong reason (or fail
        // on a random-color spawn — `Sheep.finalizeSpawn` randomizes via
        // `getRandomSheepColor`, `Sheep.java:305-307`; an NBT summon skips
        // finalizeSpawn entirely, `SummonCommand.java:45-47,70-76`).
        let nonwhite = a.events_since(mark).iter().any(|e| match &e.pkt {
            Cb::EntityData { id: did, values } if *did == id => values
                .iter()
                .any(|(k, v)| matches!((k, v), (18, MetaValue::Byte(b)) if *b != 0)),
            _ => false,
        });
        assert!(
            !nonwhite,
            "PRECONDITION: the sheep #{id} must be white (no non-zero index-18 \
             color broadcast; white = defined default (byte)0, \
             Sheep.java:117; {{Color:0}} NBT summon):\n{}",
            fmt_events(&a.events_since(mark))
        );
    }

    // Kill loop (bounded by `hits` full-damage swings): re-approach before
    // each swing (knockback/AI drift), attack, wait 13 ticks to recharge.
    let died = |a: &crate::vanilla_likeness::harness::Client| {
        a.events_since(mark)
            .iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id: eid, event: 3 } if eid == id))
    };
    for _ in 0..hits {
        if died(&a) {
            break;
        }
        let pos = {
            let st = a.st();
            st.entities.get(&id).map(|e| e.pos)
        };
        let Some(p) = pos else { break };
        stock.tp(name, [p[0] - 1.0, p[1], p[2]], None).await;
        stock.step(1).await;
        a.send(out::attack(id));
        stock.step(13).await;
    }
    stock.step(25).await;
    let ev = a.events_since(mark);
    let saw_death = died(&a)
        || ev
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)));
    assert!(
        saw_death,
        "{mob} #{id} did not die after up to {hits} full-damage sword hits — \
         the loot row cannot be evaluated:\n{}",
        fmt_events(&ev)
    );
    if creative {
        assert!(
            !ev.iter().any(|e| matches!(e.pkt, Cb::Explode { .. })),
            "a creative player is never a mob target (Player.canBeSeenAsEnemy \
             false via abilities.invulnerable), so the creeper must not swell \
             or explode; an Explode packet means it targeted an invulnerable \
             player:\n{}",
            fmt_events(&ev)
        );
    }
    let item_kind = vanilla::entity_type("item");
    let counts = drop_counts(&ev, item_kind);
    for (item, n) in &counts {
        let bounds = allowed
            .iter()
            .find(|(k, _, _)| *k == item.as_str())
            .unwrap_or_else(|| {
                panic!(
                    "{mob} dropped unexpected item {item} x{n}; the vanilla loot table \
                 allows only {:?}\ngot drops {counts:?}\n{}",
                    allowed.iter().map(|a| a.0).collect::<Vec<_>>(),
                    fmt_events(&ev)
                )
            });
        assert!(
            *n >= bounds.1 && *n <= bounds.2,
            "{mob} drop {item} x{n} outside the vanilla loot-table range \
             [{}, {}]; got {counts:?}",
            bounds.1,
            bounds.2
        );
    }
    for (item, min, _) in allowed {
        if *min > 0 {
            let got = counts.get(*item).copied().unwrap_or(0);
            assert!(
                got >= *min,
                "{mob} must drop at least {min} {item} on a player kill; \
                 got {counts:?}\n{}",
                fmt_events(&ev)
            );
        }
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Loot-matrix residual rows (loot_xp_matrix.rs §1): pig, sheep, chicken,
// zombie, skeleton, creeper, spider. Cow is already pinned by
// ent_stock_witness2.rs::stock_cow_killed_by_a_player_drops_leather_0_to_2_and_beef_1_to_3.
// ---------------------------------------------------------------------------

/// VANILLA: `unz/data/minecraft/loot_table/entities/pig.json` pool 0
///   `minecraft:porkchop`, count uniform [1..3] (rolls=1; the `furnace_smelt`
///   modifier's condition — victim on fire or smelting attacker — is false
///   here, and the looting `enchanted_count_increase` is inert for an
///   unenchanted sword). `pig.json` itself carries no `killed_by_player`
///   condition; the scenario kills with a sword (player-attributed), so
///   `dropExperience`'s `lastHurtByPlayerMemoryTime>0` XP gate is satisfied
///   (`LivingEntity.java:1663-1668`) even though this row only pins loot.
///   Pig max health 10 (`Pig.java:97-99`): 2 full 7.0 hits kill.
/// PATH: /summon pig -> charged creative sword hits -> death ->
///   dropAllDeathLoot -> ItemEntity AddEntity + SetEntityData index 8 (stack).
/// EXPECT: a player-killed pig drops porkchop 1..=3 and nothing else; death
///   is evidenced by EntityEvent(3) (or removal) before any drop assertion.
/// WHY: the range is the table's own uniform (re-derived from pig.json
///   above); min=1 makes at least 1 porkchop mandatory, and the committed
///   row's `("porkchop", 1, 3)` bound is asserted identically. Zero-drop
///   outcomes are illegal here (min 1), unlike the zero-legal rows.
/// DETECTS: wrong drop id, out-of-range counts, missing guaranteed porkchop,
///   loot from a non-player kill leaking in.
/// LIMITS: creative player (never a mob target, no retaliation confound; the
///   loot gates are unaffected by the killer's gamemode — the stock-proven
///   ent_stock_witness2 cow row uses the same shape); night not needed for
///   pigs but set for matrix uniformity (no burning anyway); unenchanted
///   sword; no fire (no smelt modifier); single roll per run bounds ranges,
///   not distributions. Stock wall-time estimate: ~30-45 s.
/// PINNED: `entities::loot_xp_matrix::loot_matrix_pig_player_kill_drops_porkchop_1_to_3`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_pig_killed_by_a_player_drops_porkchop_1_to_3() {
    loot_row(
        "pig",
        "PigLooter",
        4,
        &[("porkchop", 1, 3)],
        true,
        None,
        false,
    )
    .await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/sheep.json`: pool 0
///   `minecraft:mutton`, count uniform [1..2] (rolls=1); pool 1 is an
///   `alternatives` selector whose first child conditions on the victim's
///   `minecraft:sheep/color` component == `white` AND type-specific
///   `sheared == false`, selecting `entities/sheep/white`
///   (`unz/data/minecraft/loot_table/entities/sheep/white.json`: one
///   `minecraft:white_wool`, rolls=1, no count modifier -> exactly 1). A
///   plain /summoned sheep is NOT deterministically white:
///   `Sheep.finalizeSpawn` randomizes the color via `getRandomSheepColor`
///   (`Sheep.java:305-307`, `:269-273`; `EntityType.create` runs
///   finalizeSpawn at `EntityType.java:179`), so the fixture must establish
///   the committed row's white + unsheared precondition. It does so through
///   the vanilla save-data path: `/summon` WITH NBT skips finalizeSpawn
///   entirely (`SummonCommand.java:45-47` NBT overload passes
///   finalize=false; `:70-76` gates finalizeSpawn on it), and
///   `readAdditionalSaveData` reads `"Color"` via `DyeColor.LEGACY_ID_CODEC`
///   with `orElse(DEFAULT_COLOR = WHITE)` (`Sheep.java:193-200`, `:65`), so
///   `{Color:0}` deterministically yields DyeColor.WHITE (`DyeColor.java:33`;
///   GRAY is 7 — the round-2 gray_wool failure mode). The synched wool color
///   (index 18, `Sheep.DATA_WOOL_ID` — the first Sheep accessor after
///   Entity 8 + LivingEntity 7 + Mob 1 + AgeableMob 2) is gated before the
///   kill loop: white (0) is the DEFINED default (`Sheep.java:117`) and only
///   changes broadcast, so a white sheep carries NO index-18 packet (the
///   round-2 gray spawn carried (18, Byte(7))) — the gate is the absence of
///   any non-zero index-18 broadcast. Summoned sheep is unsheared by default
///   (committed-row LIMITS), so the white child is the one that matches.
///   Sheep max health 8 (`Sheep.java:110-112`): 2 full 7.0 hits kill.
/// PATH: /summon sheep {Color:0} (white gate: no non-zero index-18 color
///   broadcast) -> charged creative sword hits -> death -> dropAllDeathLoot ->
///   pool 0 (mutton) + pool 1 alternatives -> white sub-table -> ItemEntity
///   AddEntity + index-8 stacks.
/// EXPECT: a player-killed fresh white sheep drops mutton 1..=2 and exactly
///   1 `white_wool`, and nothing else; death is evidenced by EntityEvent(3)
///   (or removal) before any drop assertion.
/// WHY: both ranges are the tables' own (mutton uniform [1..2]; white_wool
///   no count modifier -> base stack size 1, asserted as min=max=1 like the
///   committed row). The wool pool is a separate rolled pool, so it is
///   independent of the mutton draw.
/// DETECTS: missing wool pool, wrong mutton range, unexpected items (e.g.
///   dyed wool from a non-white child), a sheared-white-sheep confusion.
/// LIMITS: summoned sheep forced white via `{Color:0}` (the alternatives
///   predicate needs white + unsheared; vanilla randomizes color in
///   finalizeSpawn and the NBT summon skips it); unsheared by default;
///   creative killer; unenchanted sword; single roll per run. Stock wall-time:
///   ~30-45 s.
/// PINNED: `entities::loot_xp_matrix::loot_matrix_sheep_player_kill_drops_mutton_1_to_2_and_one_white_wool`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_sheep_killed_by_a_player_drops_mutton_1_to_2_and_one_white_wool() {
    loot_row(
        "sheep",
        "WoolLooter",
        4,
        &[("mutton", 1, 2), ("white_wool", 1, 1)],
        true,
        Some("{Color:0}"),
        true,
    )
    .await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/chicken.json`: pool 0
///   `minecraft:feather`, count uniform [0..2] (rolls=1); pool 1
///   `minecraft:chicken` with NO `set_count` modifier (base stack size 1 ->
///   exactly 1 raw chicken; the `furnace_smelt` modifier's condition is
///   false here and the looting bonus is inert) — re-derived from the JSON:
///   the committed task hint "0-1?" resolves to exactly 1 because the pool
///   rolls once with a count-1 item entry. Chicken max health 4
///   (`Chicken.java:112-114`): 1 full 7.0 hit kills.
/// PATH: /summon chicken -> one charged creative sword hit -> death ->
///   dropAllDeathLoot -> pool 0 + pool 1 -> ItemEntity AddEntity + index-8
///   stacks.
/// EXPECT: a player-killed chicken drops exactly 1 raw `chicken` plus
///   feather 0..=2, and nothing else; death is evidenced by EntityEvent(3)
///   (or removal) before any drop assertion.
/// WHY: pool 1 has no count modifier, so the drop is exactly 1 (the
///   committed row's `("chicken", 1, 1)`); feathers are the table's uniform
///   [0..2] and zero is legal vanilla.
/// DETECTS: missing guaranteed chicken drop, cooked chicken instead of raw
///   (a smelt modifier leaking in), out-of-range feathers.
/// LIMITS: creative killer; unenchanted sword; single roll per run bounds
///   ranges, not distributions. Stock wall-time: ~30-45 s.
/// PINNED: `entities::loot_xp_matrix::loot_matrix_chicken_player_kill_drops_one_raw_chicken_and_feathers_0_to_2`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_chicken_killed_by_a_player_drops_one_raw_chicken_and_feathers_0_to_2() {
    loot_row(
        "chicken",
        "BirdLooter",
        4,
        &[("feather", 0, 2), ("chicken", 1, 1)],
        true,
        None,
        false,
    )
    .await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/zombie.json`: pool 0
///   `minecraft:rotten_flesh`, count uniform [0..2] (rolls=1); pool 2
///   (iron_ingot/carrot/potato) is conditioned on `minecraft:killed_by_player`
///   + `random_chance_with_enchanted_bonus` (unenchanted 0.025), yielding one
///   item with no count modifier (count 1 each); pools 1 (zombie_horse
///   vehicle) and 3 (baby chicken-jockey disc) cannot match a /summoned
///   adult zombie. Zombie max health 20, ARMOR 2.0 (`Zombie.java:135-137`):
///   3 full armor-reduced 6.888 hits kill (committed-row hit bound 5).
/// PATH: /summon zombie (night) -> charged creative sword hits -> death ->
///   dropAllDeathLoot -> pool 0 (+ rare pool 2 at p = 2.5%) -> ItemEntity
///   AddEntity + index-8 stacks.
/// EXPECT: a player-killed zombie drops only rotten_flesh 0..=2 plus at most
///   one rare item each in 0..=1 (2.5% gate, usually absent), and nothing
///   else; death is evidenced by EntityEvent(3) (or removal) before any drop
///   assertion.
/// WHY: zero drops is legal vanilla (rotten_flesh min is 0), so this row
///   detects wrong items/counts, not absence — identical to the committed
///   row's bounds. The rare pool's 2.5% gate means iron_ingot/carrot/potato
///   appear at most once and usually not at all; any appearance is asserted
///   in 0..=1.
/// DETECTS: wrong drop ids, out-of-range counts, a rare pool ignoring its
///   gate, XP-side confusion (the zombie XP split is pinned separately by
///   ent_stock_witness2.rs).
/// LIMITS: creative killer; night (`time set 18000`) so the zombie does not
///   burn (burning would smelt drops); unenchanted sword; single roll per
///   run. Stock wall-time: ~45-60 s.
/// PINNED: `entities::loot_xp_matrix::loot_matrix_zombie_player_kill_drops_rotten_flesh_0_to_2`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_zombie_killed_by_a_player_drops_rotten_flesh_0_to_2() {
    loot_row(
        "zombie",
        "FleshLooter",
        5,
        &[
            ("rotten_flesh", 0, 2),
            ("iron_ingot", 0, 1),
            ("carrot", 0, 1),
            ("potato", 0, 1),
        ],
        true,
        None,
        false,
    )
    .await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/skeleton.json`: pool 0
///   `minecraft:arrow`, count uniform [0..2] (rolls=1); pool 1
///   `minecraft:bone`, count uniform [0..2] (rolls=1); both with inert
///   furnace_smelt/looting modifiers here. Skeleton max health 20 (default
///   `Attributes.MAX_HEALTH` 20.0, `Attributes.java:34`; no species override
///   in `Skeleton.java`): 3 full 7.0 hits kill (committed-row hit bound 5).
/// PATH: /summon skeleton (night) -> charged creative sword hits -> death ->
///   dropAllDeathLoot -> pools 0+1 -> ItemEntity AddEntity + index-8 stacks.
/// EXPECT: a player-killed skeleton drops only arrow and bone, each 0..=2,
///   and nothing else; death is evidenced by EntityEvent(3) (or removal)
///   before any drop assertion.
/// WHY: zero drops is legal vanilla for both pools (min 0), so the row
///   detects wrong items/counts, not absence — identical to the committed
///   row's bounds. The arrows are the dropped ITEM `minecraft:arrow`
///   (ItemEntity), not fired projectiles.
/// DETECTS: wrong drop ids, out-of-range counts, unexpected items.
/// LIMITS: creative killer; night so the skeleton does not burn (burning
///   would smelt nothing here but keeps the matrix uniform); unenchanted
///   sword; single roll per run. Stock wall-time: ~45-60 s.
/// PINNED: `entities::loot_xp_matrix::loot_matrix_skeleton_player_kill_drops_arrow_and_bone_0_to_2`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_skeleton_killed_by_a_player_drops_arrow_and_bone_0_to_2() {
    loot_row(
        "skeleton",
        "BoneLooter",
        5,
        &[("arrow", 0, 2), ("bone", 0, 2)],
        true,
        None,
        false,
    )
    .await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/creeper.json`: pool 0
///   `minecraft:gunpowder`, count uniform [0..2] (rolls=1); pool 1 (one item
///   of tag `#minecraft:creeper_drop_music_discs`) is conditioned on the loot
///   `attacker` having entity type `#minecraft:skeletons` — a player attacker
///   fails that predicate, so no music disc can drop (p = 0). Creeper max
///   health 20 (`Monster.createMonsterAttributes`, no MAX_HEALTH override in
///   `Creeper.java:79-81`): 3 full 7.0 hits kill (committed-row hit bound 5).
/// PATH: /summon creeper (night, creative killer) -> charged sword hits ->
///   death -> dropAllDeathLoot -> pool 0 -> ItemEntity AddEntity + index-8
///   stack. The creative killer is never a mob target (`Player.canBeSeenAsEnemy`
///   false via abilities.invulnerable), so SwellGoal never starts and no
///   Explode packet may appear.
/// EXPECT: a player-killed creeper drops only gunpowder 0..=2, never a music
///   disc (any unexpected item panics the range check), no explosion occurs,
///   and death is evidenced by EntityEvent(3) (or removal) before any drop
///   assertion.
/// WHY: zero gunpowder is legal vanilla (min 0); the disc pool's skeleton-
///   attacker condition is deterministic-false for a player, so its absence
///   is a negative with p = 0, not a chance observation.
/// DETECTS: wrong drop ids, ungated music-disc pool, creeper swelling at an
///   invulnerable player, out-of-range counts.
/// LIMITS: creative mode so the 30-tick fuse cannot confound the loot
///   outcome; night; unenchanted sword; single roll per run. Stock wall-time:
///   ~45-60 s.
/// PINNED: `entities::loot_xp_matrix::loot_matrix_creeper_player_kill_drops_gunpowder_0_to_2`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_creeper_killed_by_a_player_drops_gunpowder_0_to_2() {
    loot_row(
        "creeper",
        "PowderLooter",
        5,
        &[("gunpowder", 0, 2)],
        true,
        None,
        false,
    )
    .await;
}

/// VANILLA: `unz/data/minecraft/loot_table/entities/spider.json`: pool 0
///   `minecraft:string`, count uniform [0..2] (rolls=1); pool 1
///   `minecraft:spider_eye` is conditioned on `minecraft:killed_by_player`
///   with count uniform [-1..1] (`Mth.nextInt` inclusive, `util/Mth.java:140-142`;
///   only count 1 materialises as an item). Spider max health 16
///   (`Spider.java:93-95`): 3 full 7.0 hits kill (committed-row hit bound 5).
///   The melee kill sets `lastHurtByPlayerMemoryTime` (100 ticks,
///   `LivingEntity.java:1480-1497`), satisfying the `killed_by_player` gate.
/// PATH: /summon spider (night, creative killer) -> charged sword hits ->
///   death -> dropAllDeathLoot -> pools 0 (+ gated 1) -> ItemEntity
///   AddEntity + index-8 stacks.
/// EXPECT: a player-killed spider drops string 0..=2 and spider_eye 0 or 1,
///   and nothing else; death is evidenced by EntityEvent(3) (or removal)
///   before any drop assertion.
/// WHY: both pools are min-0-legal per run (eye count -1/0/1 each p = 1/3),
///   so this row detects wrong items/counts, not absence — identical to the
///   committed row's bounds. The gated eye pool IS reachable here (player
///   kill), unlike the environmental-death negatives already pinned by
///   ent_stock_witness2.rs.
/// DETECTS: wrong drop ids, out-of-range counts, ungated eye pool on a
///   non-player kill (already pinned elsewhere), retaliation confounds.
/// LIMITS: creative killer (night spiders are hostile but never target an
///   invulnerable player); night so the spider does not burn; unenchanted
///   sword; single roll per run. Stock wall-time: ~45-60 s.
/// PINNED: `entities::loot_xp_matrix::loot_matrix_spider_player_kill_drops_string_0_to_2_and_maybe_eye`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_spider_killed_by_a_player_drops_string_0_to_2_and_maybe_eye() {
    loot_row(
        "spider",
        "EyeLooter",
        5,
        &[("string", 0, 2), ("spider_eye", 0, 1)],
        true,
        None,
        false,
    )
    .await;
}

// ---------------------------------------------------------------------------
// 8. Named-despawn split for non-MobKind fish entities (cod).
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/MobCategory.java:8`: WATER_AMBIENT (the COD
///   category, `EntityTypes.java:194`) has `despawnDistance = 64`;
///   `Mob.checkDespawn` (`Mob.java:754-780`, called every entity tick from
///   `ServerLevel.java:413-417`) instant branch discards when
///   `!isPersistent && distSqr > 64² && removeWhenFarAway(distSqr)`;
///   `world/entity/animal/fish/AbstractFish.java:55-57`:
///   `removeWhenFarAway = !fromBucket && !hasCustomName`, so an unnamed cod
///   beyond 64 blocks despawns while a named one never does (both the instant
///   and the `noActionTime > 600 && nextInt(800) == 0` random branches call
///   `removeWhenFarAway`). The name enters through the vanilla save-data
///   path: `Entity.loadAdditionalSaveData` reads `CustomName` via
///   `ComponentSerialization.CODEC` (`Entity.java:2356`; a plain SNBT string
///   decodes to `Component.literal`, `ComponentSerialization.java:98-118`),
///   so `/summon minecraft:cod … {CustomName:"PersistentCod"}` produces the
///   same `hasCustomName() == true` state the committed test's name-tag
///   interact path produces (`NameTagItem` -> `setCustomName`). Note the
///   cod's `clientTrackingRange(4)` (`EntityTypes.java:194`) = 64 blocks:
///   the 73-block trip also untracks the cod, and `ServerEntity.removePairing`
///   (`ServerEntity.java:319`) sends a RemoveEntities per untracked player —
///   a *tracking* removal, not a despawn; the named cod re-syncs with the
///   same UUID on return, the discarded one never does.
/// PATH: console /summon cod -> player teleports beyond 64 blocks ->
///   checkDespawn instant branch -> discard (RemoveEntities, no re-sync on
///   return); named cod: same trip -> removeWhenFarAway false -> both
///   despawn branches closed -> any tracking RemoveEntities is followed by a
///   same-UUID AddEntity re-sync after the return.
/// EXPECT: an unnamed cod summoned at [0.5, 64, 0.5] is removed by
///   RemoveEntities within 5 stepped ticks after the player teleports to
///   [70.5, 64, 0.5] (distSqr ~4900 > 4096 = 64²) and stays gone on return
///   (no re-sync); a second cod summoned with `{CustomName:"PersistentCod"}`
///   — evidenced in the same window by its synched index-2
///   (`DATA_CUSTOM_NAME`, `Entity.java:257-271` define order) `OptText(Some)`
///   update, while the first cod never shows one — is still tracked after the
///   identical trip (the committed contract), and if a tracking
///   RemoveEntities arrives inside the window it is re-synced with the same
///   id after the return.
/// WHY: the despawn distance is exactly 64 (WATER_AMBIENT), 4096 squared;
///   70 blocks gives distSqr ~4900, far past it, and the discard fires on
///   the first checkDespawn after the teleport, so a 5-tick bound is
///   generous. The named half is a deterministic negative: `removeWhenFarAway`
///   is false for a named fish for every seed and every duration.
/// DETECTS: wrong WATER_AMBIENT despawn distance (e.g. reusing 128),
///   ignoring the custom-name persistence check, or a name that never loads.
/// LIMITS: dry terrain (smolmc-flat) — the committed test summons the cod on
///   dry ground too; despawning is distance-only here (the fish is never
///   hurt, so flee behaviour cannot interfere); cod is NOT in SmolMC's
///   `MobKind`, so this witness observes it like the sibling files observe
///   projectile entities (AddEntity kind via `vanilla::entity_type`, tracked
///   view + event stream). Stock wall-time estimate: ~30-45 s.
/// PINNED: `entities::lifecycle_deep::unnamed_cod_despawns_beyond_64_blocks_but_named_persists`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_unnamed_cod_despawns_beyond_64_blocks_but_named_persists() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("FishWatcher").await;
    stock.freeze().await;
    stock.tp("FishWatcher", [2.5, 64.0, 0.5], None).await;
    stock.step(1).await;

    let cod_kind = vanilla::entity_type("cod");

    // Unnamed cod: vanilla command path (SummonCommand.java:47-78).
    let mark = a.mark();
    stock.summon("minecraft:cod", [0.5, 64.0, 0.5], None).await;
    stock.step(2).await;
    let cod1 = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cod_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: cod AddEntity after /summon:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert!(
        a.st().entities.contains_key(&cod1),
        "PRECONDITION: cod #{cod1} tracked near the player before the trip"
    );
    // The first cod must never carry a synched name (index 2 OptText Some).
    let named1 = a.events_since(mark).iter().any(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == cod1 => values
            .iter()
            .any(|(k, v)| *k == 2 && matches!(v, MetaValue::OptText(Some(_)))),
        _ => false,
    });
    assert!(
        !named1,
        "PRECONDITION: the unnamed cod #{cod1} must never show a synched \
         custom name (index 2 OptText Some):\n{}",
        fmt_events(&a.events_since(mark))
    );

    // Teleport beyond the 64-block WATER_AMBIENT despawn distance.
    let tp_mark = a.mark();
    stock.tp("FishWatcher", [70.5, 64.0, 0.5], None).await;
    let mut removed: Option<u64> = None;
    for _ in 0..5 {
        stock.step(1).await;
        removed = a.events_since(tp_mark).iter().find_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&cod1) => Some(e.tick),
            _ => None,
        });
        if removed.is_some() {
            break;
        }
    }
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "unnamed cod #{cod1} must be discarded once the player is ~70 \
             blocks away (distSqr ~4900 > 64² = 4096; MobCategory.java:8 \
             WATER_AMBIENT despawnDistance, Mob.java:763-768 instant branch, \
             AbstractFish.java:55-57 removeWhenFarAway):\n{}",
            fmt_events(&a.events_since(tp_mark))
        )
    });

    // Return: the discarded cod must not reappear.
    stock.tp("FishWatcher", [2.5, 64.0, 0.5], None).await;
    stock.step(5).await;
    assert!(
        !a.st().entities.contains_key(&cod1),
        "the discarded unnamed cod #{cod1} (removed at {removed}) must not \
         reappear after the player returns"
    );

    // Named cod: identical trip, persistence required.
    let mark2 = a.mark();
    stock
        .summon(
            "minecraft:cod",
            [-2.5, 64.0, 0.5],
            Some("{CustomName:\"PersistentCod\"}"),
        )
        .await;
    stock.step(2).await;
    let cod2 = a
        .events_since(mark2)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cod_kind && id != cod1 => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: named cod AddEntity after /summon with \
                 CustomName NBT:\n{}",
                fmt_events(&a.events_since(mark2))
            )
        });
    // Positive trigger evidence for the named half: the synched custom name
    // (Entity.DATA_CUSTOM_NAME, index 2) arrives as OptText(Some) — without
    // it the persistence assertion below could pass for the wrong reason.
    let named2 = a.events_since(mark2).iter().any(|e| match &e.pkt {
        Cb::EntityData { id, values } if *id == cod2 => values
            .iter()
            .any(|(k, v)| *k == 2 && matches!(v, MetaValue::OptText(Some(_)))),
        _ => false,
    });
    assert!(
        named2,
        "PRECONDITION: the summoned cod #{cod2} must carry a synched custom \
         name (index 2 OptText Some; Entity.java:2356 CustomName load, \
         :257-271 define order) — otherwise the trip below tests an unnamed \
         fish:\n{}",
        fmt_events(&a.events_since(mark2))
    );

    stock.tp("FishWatcher", [70.5, 64.0, 0.5], None).await;
    stock.step(5).await;
    stock.tp("FishWatcher", [-2.5, 64.0, 0.5], None).await;
    stock.step(10).await;
    let ev = a.events_since(mark2);
    let removed2 = ev.iter().find_map(|e| match &e.pkt {
        Cb::RemoveEntities { ids } if ids.contains(&cod2) => Some(e.tick),
        _ => None,
    });
    let adds2: Vec<u64> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::AddEntity { id, kind, .. } if *id == cod2 && *kind == cod_kind => Some(e.tick),
            _ => None,
        })
        .collect();
    let tracked = a.st().entities.contains_key(&cod2);
    assert!(
        tracked,
        "the NAMED cod #{cod2} must persist beyond 64 blocks (committed \
         contract: still tracked after the trip): \
         AbstractFish.removeWhenFarAway is false for a named fish \
         (AbstractFish.java:55-57), closing both checkDespawn discard \
         branches (Mob.java:763-777); tracked={tracked}, \
         RemoveEntities={removed2:?}, AddEntity ticks={adds2:?}:\n{}",
        fmt_events(&ev)
    );
    // Stock-only strengthening, source-backed: the cod's clientTrackingRange
    // is 4 chunks = 64 blocks (EntityTypes.java:194) and the trip moves the
    // player 73 blocks away, so a RemoveEntities inside the far-away window
    // is a *tracking* removal (ServerEntity.removePairing sends
    // ClientboundRemoveEntitiesPacket, ServerEntity.java:319), not a despawn.
    // In that case the cod must re-sync with the same id after the return; a
    // discarded entity never re-syncs (contrast the unnamed cod1 above).
    if removed2.is_some() {
        let rm = removed2.unwrap();
        assert!(
            adds2.len() >= 2 && adds2[1] > rm,
            "the named cod #{cod2} was tracking-removed at {rm} \
             (clientTrackingRange 4 chunks = 64 blocks, EntityTypes.java:194; \
             removePairing, ServerEntity.java:319) but never re-synced after \
             the player returned — a discarded entity never re-syncs; \
             AddEntity ticks={adds2:?}:\n{}",
            fmt_events(&ev)
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 9. XP orb lifetime discard (6000 ticks, unapproached).
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/ExperienceOrb.java:34,153-156`: every server tick
///   does `++age` and `age >= LIFETIME (6000)` discards the orb;
///   `followNearbyPlayer` (:166-176) only pulls an orb toward a player within
///   `getNearestPlayer(this, 8.0)` — 8 blocks (`MAX_FOLLOW_DIST = 8`, :37).
///   An orb summoned 12 blocks away and never approached is neither attracted
///   nor picked up, so its only possible end is the lifetime discard. The orb
///   tracks at `clientTrackingRange(6)` chunks (`EntityTypes.java:221`), so
///   the client observes it at 12 blocks.
/// PATH: console /summon experience_orb -> per-tick `++age` -> age reaches
///   6000 -> discard -> RemoveEntities broadcast.
/// EXPECT: the untouched orb is still tracked at every bulk boundary up to
///   ~t0+5940 (t0 = AddEntity tick) and is removed by `RemoveEntities` at a
///   tick in [t0+5995, t0+6010] (the committed test's ±window absorbing
///   first-tick ambiguity of the AddEntity stamp).
/// WHY: vanilla discards on the 6000th age increment; the orb's age starts
///   at 0 when summoned. The window mirrors the committed
///   `experience_orb_discards_after_6000_ticks_when_not_approached` exactly
///   (no new tolerance). Bulk chunks (≤ 330 ticks, the largest existing
///   stock bulk) keep the run bounded while each boundary gives a fresh
///   tracked observation; the final ~100 ticks step one-by-one so the
///   removal stamp is exact.
/// DETECTS: missing lifetime discard, wrong LIFETIME (600/3000/12000 visible
///   as an out-of-window removal or a boundary tracked=false), orbs being
///   collected/despawned early, a magnet/pickup confound (the player never
///   moves and the orb has no velocity).
/// LIMITS: single observer, player stationary at [0.5, 64, 0.5], orb at
///   [12.5, 64, 0.5] (12 blocks > the 8-block magnet radius); dry terrain;
///   single orb (no merge partners). Stock wall-time estimate: ~4-6 min
///   (5940 bulk ticks + ~100 per-tick steps) — run with --test-threads=1.
/// PINNED: `entities::lifecycle_deep::experience_orb_discards_after_6000_ticks_when_not_approached`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_experience_orb_discards_6000_ticks_after_summon_when_not_approached() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("OrbWatcher").await;
    stock.freeze().await;
    stock.tp("OrbWatcher", [0.5, 64.0, 0.5], None).await;
    stock.step(1).await;

    let orb_kind = vanilla::entity_type("experience_orb");
    let mark = a.mark();
    stock
        .summon("minecraft:experience_orb", [12.5, 64.0, 0.5], None)
        .await;
    stock.step(2).await;
    let (orb, t0) = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == orb_kind => Some((id, e.tick)),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: experience_orb AddEntity after /summon:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert!(
        a.st().entities.contains_key(&orb),
        "PRECONDITION: orb #{orb} tracked after summon"
    );

    // Bulk phase: 18 x 330 = 5940 ticks from the mark (t0 >= mark+1, so the
    // clock reaches at most t0+5941, below the window start t0+5995), with a
    // fresh tracked observation at every boundary — an early/wrong lifetime
    // discard fails here.
    for chunk in 0..18 {
        stock.step_bulk(330).await;
        let tracked = a.st().entities.contains_key(&orb);
        assert!(
            tracked,
            "orb #{orb} stopped being tracked during persistence chunk \
             {chunk}/18 (mark+{} bulk ticks; t0 = {t0}): vanilla discards an \
             unapproached orb only at age >= 6000 \
             (ExperienceOrb.java:34,153-156; magnet radius 8.0, :166-176; \
             summon distance 12 blocks, player never moves):\n{}",
            (chunk + 1) * 330,
            fmt_events(&a.events_since(mark))
        );
    }

    // Per-tick tail: exact stamps across the committed window.
    let mut removed: Option<u64> = None;
    for _ in 0..100 {
        stock.step(1).await;
        removed = a.events_since(mark).iter().find_map(|e| match &e.pkt {
            Cb::RemoveEntities { ids } if ids.contains(&orb) => Some(e.tick),
            _ => None,
        });
        if removed.is_some() {
            break;
        }
    }
    let removed = removed.unwrap_or_else(|| {
        panic!(
            "the untouched orb #{orb} (t0 = {t0}) must be discarded by \
             t0+6010 (LIFETIME = 6000, ExperienceOrb.java:34,153-156; the \
             100 per-tick steps after the 18 bulk chunks reach the window):\n{}",
            fmt_events(&a.events_since(mark))
        )
    });
    assert!(
        removed >= t0 + 5995 && removed <= t0 + 6010,
        "orb #{orb} removal at {removed} is outside the committed window \
         [t0+5995, t0+6010] = [{}..={}] (t0 = {t0}) — vanilla discards on \
         the 6000th age increment (ExperienceOrb.java:153-156):\n{}",
        t0 + 5995,
        t0 + 6010,
        fmt_events(&a.events_since(mark))
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 10. Residual damage window (damageCooldownTime / lastHurt) on a zombie.
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/LivingEntity.java:1291-1310` (`hurtServer`): while
///   `(float)damageCooldownTime > 10` and the type is not in the EMPTY
///   `bypasses_cooldown` tag (`unz/data/minecraft/tags/damage_type/
///   bypasses_cooldown.json`: `"values": []`), a hit with
///   `damage <= lastHurt` returns false — no health change, and because
///   `broadcastDamageEvent`/knockback only run under `tookFullDamage`
///   (:1311-1330), no DamageEvent either; the full branch sets
///   `lastHurt = damage`, `damageCooldownTime = 20`. The cooldown decrements
///   once per tick for non-players (:472-474). Damage amounts: a fully
///   charged diamond sword hit deals ATTACK_DAMAGE = 1.0 (player base,
///   `Player.java:210`) + 6.0 (sword: 3.0 baseline + 3.0 DIAMOND bonus,
///   `Items.java:1322`, `ToolMaterial.java:26,50-52`) = 7.0 before armor;
///   the zombie's ARMOR 2.0 (`Zombie.java:135-137`) with toughness 0 gives
///   `realArmor = clamp(2 - 7/2, 0.4, 20) = 0.4` -> `damage = 7 × (1 - 0.4/25)
///   = 6.888` (`CombatRules.java:20-46`; `player_attack` is not in
///   `bypasses_armor.json`). Charge state matters for the FINAL hit only:
///   `baseDamageScaleFactor = 0.2 + s²·0.8` (`Player.java:1167-1171`) with
///   `s = (ticker+0.5)/12.5` (`Player.java:1801-1803`; delay = 20/(4.0-2.4)),
///   and every attack attempt resets the ticker via `onAttack`
///   (`Player.java:928,1815-1822`); suppressed hits still deal ≤ 7.0 ≤
///   lastHurt so they stay suppressed at any charge.
/// PATH: attack packets -> handleAttack -> player.attack ->
///   zombie.hurtServer -> cooldown branch (suppress) vs full branch
///   (health index 9 + DamageEvent).
/// EXPECT: hit 1 at T (fully charged): health 20 → 13.112 (±0.01 f32 wire
///   rounding of 6.888) + exactly 1 DamageEvent(player_attack). Hits sent at
///   ~T+4 and ~T+6 (server-side processing lands by T+9 under either
///   in-tick ordering): fully suppressed — no index-9 update, no DamageEvent.
///   Hit at ≥T+23 (ticker recharged ≥13 ticks after the last attempt,
///   cooldown expired at T+20): health → 6.224 (±0.01) + exactly 1
///   DamageEvent. Total: 2 DamageEvents, index-9 trajectory [13.112, 6.224].
///   Before EACH suppressed attack, the zombie's TRACKED position is
///   re-verified within the attack-range gate (d2 < 9.0 — a CONSERVATIVE
///   SUBSET of the true eye-to-AABB gate of 6.0 blocks / d2 <= 36:
///   `Player.java:1990-1992` -> `AttackRange.java:96-107` defaultFor,
///   maxReach = ENTITY_INTERACTION_RANGE 3.0 (`Attributes.java:24`) +
///   3.0 buffer; the W13 distance-reverification pattern) — a tp alone does
///   not prove the attacks are not silently dropped by the range check
///   (`ServerGamePacketListenerImpl.java:2091` drops out-of-range attacks
///   with the same observable as suppression).
/// WHY: the suppression boundary itself (cooldown exactly 10 at T+10)
///   depends on whether the per-tick decrement runs before or after hurt
///   checks in one tick, so hits 2/3 are sent with ≥2 ticks of margin; any
///   hit *processed* by T+9 is suppressed under both orderings (the
///   committed test's argument, re-derived from LivingEntity.java:472-474
///   + 1291-1310).
/// DETECTS: missing invulnerability window, suppression that still
///   broadcasts health or DamageEvents, cooldown never expiring, armor/charge
///   math diverging from vanilla, or a range-vacuous negative (out-of-range
///   attacks silently dropped by `ServerGamePacketListenerImpl.java:2091` —
///   excluded by the tracked-position precondition).
/// LIMITS: creative killer (no zombie retaliation confound; the cooldown
///   contract is independent of gamemode), night (`time set 18000`) so the
///   zombie does not burn; single zombie adjacent to the player; stock
///   `step(1)` per hit window keeps the stamps exact. Stock wall-time:
///   ~60-90 s.
/// PINNED: `entities::lifecycle_deep::zombie_damage_cooldown_suppresses_identical_hits_within_10_ticks`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_zombie_damage_cooldown_suppresses_identical_hits_within_10_ticks() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("CooldownTester").await;
    stock.freeze().await;
    stock.time_set(18_000).await;
    stock.gamemode("creative", "CooldownTester").await;
    stock
        .run(
            "item replace entity CooldownTester hotbar.0 with minecraft:diamond_sword 1",
            "Replaced ",
        )
        .await;
    stock.tp("CooldownTester", [0.5, 64.0, 0.5], None).await;
    stock.step(1).await;
    // Charge the attack ticker: delay is 12.5 ticks, so ≥13 idle ticks
    // guarantee s = 1 (module doc citation).
    stock.step(14).await;

    let mark = a.mark();
    stock
        .summon("minecraft:zombie", [2.5, 64.0, 0.5], None)
        .await;
    stock.step(2).await;
    let zombie_kind = vanilla::entity_type("zombie");
    let zid = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == zombie_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: zombie AddEntity after /summon:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    let player_attack = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:player_attack")
        .unwrap_or_else(|| {
            panic!("synced minecraft:damage_type registry missing minecraft:player_attack")
        });
    // Spawn-health precondition gate: the zombie's default MAX_HEALTH is
    // 20.0 (Attributes.java:34, no zombie override), broadcast in the spawn
    // sync; the damage-trajectory reader below compares against it.
    let baseline = health_updates(&a.events_since(mark), zid)
        .first()
        .copied()
        .unwrap_or_else(|| panic!("PRECONDITION: zombie #{zid} spawn health broadcast missing"));
    assert!(
        (baseline - 20.0).abs() <= 0.001,
        "PRECONDITION: zombie spawn health must be 20.0 (Attributes.MAX_HEALTH \
         default, Attributes.java:34; no zombie override): got {baseline}"
    );

    // Hit 1 at T (full charge): 7.0 raw -> 6.888 after armor -> health
    // 13.112 + exactly 1 DamageEvent.
    a.send(out::attack(zid));
    stock.step(4).await;
    let ev1 = a.events_since(mark);
    let h1 = health_changes_from(&ev1, zid, baseline);
    assert_eq!(
        h1.len(),
        1,
        "vanilla: the first fully charged hit must produce exactly one \
         index-9 health change from the spawn baseline {baseline} (synched \
         data is only re-sent on value change):\n{}",
        fmt_events(&ev1)
    );
    assert!(
        (h1[0] - 13.112).abs() <= 0.01,
        "vanilla: 20 HP zombie minus 7×(1-0.4/25)=6.888 armor-reduced \
         damage = 13.112 (CombatRules.java:20-46, Zombie.java:135-137); got {}",
        h1[0]
    );
    assert_eq!(
        count_damage_events(&ev1, zid, player_attack),
        1,
        "vanilla: broadcastDamageEvent runs under tookFullDamage \
         (LivingEntity.java:1311-1325):\n{}",
        fmt_events(&ev1)
    );
    let t_hit = ev1
        .iter()
        .find(|e| {
            matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, .. } if *id == zid && *source_type == player_attack
            )
        })
        .map(|e| e.tick)
        .expect("DamageEvent tick anchor");

    // Hits 2 and 3 at ~T+5 and ~T+6: one tp re-anchor next to the zombie,
    // then BOTH attacks sent before a single 2-tick window — the server
    // processes hit 2 at T+6 (cooldown 20-6 = 14 > 10) and hit 3 at T+7
    // (cooldown 13 > 10), the committed test's ≥2-tick suppression margin.
    // Damage ≤ lastHurt=7.0 at any charge level -> both suppressed.
    //
    // Range precondition (additive strengthening): the tp alone does NOT
    // prove the attacks cannot be silently dropped by the range check —
    // ServerGamePacketListenerImpl.java:2091 gates on
    // isWithinAttackRange(mainHandItem, targetBounds, 3.0D) and SILENTLY
    // DROPS out-of-range attacks, the same observable as cooldown
    // suppression (no index-9 change, no DamageEvent). Hit 1 applied
    // knockback (LivingEntity.java:1327) and the post-knockback position
    // is never otherwise read — re-verify the zombie's TRACKED position is
    // within a conservative attack-range subset (d2 < 9.0 of the true
    // eye-to-AABB 6.0-block / d2 <= 36 gate) before EACH suppressed attack
    // (the W13 distance-reverification pattern).
    let assert_in_attack_range = || {
        let (ppos, zpos) = {
            let st = a.st();
            (st.position, st.entities.get(&zid).map(|e| e.pos))
        };
        let (Some(p), Some(z)) = (ppos, zpos) else {
            panic!("range precondition: player or zombie position missing");
        };
        let d2 = (p[0] - z[0]).powi(2) + (p[2] - z[2]).powi(2);
        assert!(
            d2 < 9.0,
            "range precondition broken: zombie #{zid} tracked position is \
             {d2} squared-blocks from the player (>= 9.0, the conservative \
             subset of the true eye-to-AABB attack-range gate — \
             AttackRange.java:96-107 defaultFor, maxReach 3.0 + 3.0 buffer \
             = 6.0 blocks; gate call \
             ServerGamePacketListenerImpl.java:2091) — an out-of-range \
             attack is SILENTLY DROPPED with the same observable as cooldown \
             suppression, so the negative below would be range-vacuous"
        );
    };
    stock.tp("CooldownTester", [1.5, 64.0, 0.5], None).await;
    stock.step(1).await;
    assert_in_attack_range();
    let m2 = a.mark();
    a.send(out::attack(zid));
    assert_in_attack_range();
    let m3 = a.mark();
    a.send(out::attack(zid));
    stock.step(2).await;
    let ev2 = a.events_since(m2);
    assert!(
        health_updates(&ev2, zid).is_empty(),
        "vanilla: damage <= lastHurt returns false before any health change \
         (LivingEntity.java:1296-1299); hit 1's DamageEvent anchored at \
         T={t_hit}, hit 2 was sent ~1 tick after the T+4 window closed:\n{}",
        fmt_events(&ev2)
    );
    assert_eq!(
        count_damage_events(&ev2, zid, player_attack),
        0,
        "vanilla: a suppressed hit broadcasts no DamageEvent (tookFullDamage \
         stays false, LivingEntity.java:1311-1325):\n{}",
        fmt_events(&ev2)
    );
    let ev3 = a.events_since(m3);
    assert!(
        health_updates(&ev3, zid).is_empty(),
        "vanilla: near the end of the window (cooldown still > 10) the hit \
         must be suppressed:\n{}",
        fmt_events(&ev3)
    );
    assert_eq!(
        count_damage_events(&ev3, zid, player_attack),
        0,
        "vanilla: no DamageEvent for a suppressed hit near the window edge:\n{}",
        fmt_events(&ev3)
    );

    // Hit 4 at ≥T+23: the ticker was reset by the last attempt's onAttack
    // (Player.java:928,1815-1822), so ≥13 more ticks restore full charge;
    // the cooldown (set to 20 at T, decremented per tick) expired at T+20.
    // Full 7.0 raw -> 6.888 -> health 6.224 + DamageEvent.
    for _ in 0..14 {
        stock.step(1).await;
    }
    stock
        .tp("CooldownTester", [2.5 - 1.0, 64.0, 0.5], None)
        .await;
    stock.step(1).await;
    let m4 = a.mark();
    a.send(out::attack(zid));
    stock.step(4).await;
    let ev4 = a.events_since(m4);
    let h4 = health_changes_from(&ev4, zid, baseline);
    assert_eq!(
        h4.len(),
        1,
        "vanilla: once the cooldown expires the hit lands in full — exactly \
         one index-9 update:\n{}",
        fmt_events(&ev4)
    );
    assert!(
        (h4[0] - 6.224).abs() <= 0.01,
        "vanilla: 13.112 - 6.888 = 6.224 after the second full armor-reduced \
         hit; got {}",
        h4[0]
    );
    assert_eq!(
        count_damage_events(&ev4, zid, player_attack),
        1,
        "vanilla: the expired-cooldown hit broadcasts \
         DamageEvent(player_attack):\n{}",
        fmt_events(&ev4)
    );

    // Whole-window invariants: exactly two health updates and two
    // DamageEvents.
    let all = a.events_since(mark);
    let traj = health_changes_from(&all, zid, baseline);
    assert_eq!(
        traj.len(),
        2,
        "vanilla: only the two full-damage hits may change index-9 health; \
         got {traj:?}:\n{}",
        fmt_events(&all)
    );
    assert_eq!(
        count_damage_events(&all, zid, player_attack),
        2,
        "vanilla: exactly two DamageEvents (the suppressed hits broadcast \
         nothing):\n{}",
        fmt_events(&all)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 11. Burn ticks from the Fire NBT (Entity.baseTick fire damage).
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/Entity.java:582-591` (`baseTick`): while
///   `remainingFireTicks > 0` and not fire immune, at
///   `remainingFireTicks % 20 == 0` (and not in lava) the entity takes
///   `hurtServer(damageSources().onFire(), 1.0F)` (`DamageSources.java:52`
///   -> `DamageTypes.ON_FIRE` = `minecraft:on_fire`), then the counter
///   decrements by 1 every tick. `Fire:160` therefore damages at remaining =
///   160, 140, …, 20 — exactly 8 hits of 1.0 (the cow has no armor modifier
///   and `minecraft:on_fire` is in `unz/data/minecraft/tags/damage_type/
///   bypasses_armor.json`) — leaving the 10 HP cow (`AbstractCow.java:59-61`)
///   at health 2.0, with the fire out after ~160 ticks. The 20-tick spacing
///   also keeps every hit outside the residual damage window (cooldown ≤ 1 by
///   the next hit, `LivingEntity.java:472-474`), so all 8 are full hits with
///   DamageEvents. The Fire value enters through the vanilla save-data path:
///   `Entity.load` reads `getShortOr("Fire", 0)` (`Entity.java:2342`,
///   `TAG_FIRE = "Fire"` at `:182`) via `/summon … {Fire:160}`
///   (`SummonCommand.java:47-78`).
/// PATH: console /summon cow {Fire:160} -> Entity.load parses Fire ->
///   baseTick per-tick burn (FLAG_ONFIRE synched flag index 0 bit 0x01,
///   `Entity.java:602-604`) -> hurtServer(onFire, 1.0) at %20==0 ->
///   DamageEvent + health index 9.
/// EXPECT: exactly 8 DamageEvents with source `minecraft:on_fire` for the
///   cow, consecutive hits 18..=22 ticks apart (the committed test's ±2
///   tick-boundary window), a health update to 2.0 (±0.001 f32), and no
///   on_fire damage after the 8th hit (+145 ticks).
/// WHY: 8 = floor(160/20) hit moments at remaining 160,140,…,20; 1.0 damage
///   bypasses armor (on_fire tag) and the cow has none -> 10 - 8 = 2.0. The
///   ±2 spacing window mirrors the committed test exactly (no new tolerance).
/// DETECTS: Fire NBT ignored at summon (then zero events and health stays
///   10.0 — the AddEntity/flag stream shows whether the fire state ever
///   existed), missing burn-tick logic, wrong spacing/damage, or fire damage
///   leaking into the invulnerability window.
/// LIMITS: fresh world (no rain to extinguish; the cow is under open sky and
///   fire is not weather-extinguishable anyway); player stationary ≥ 12
///   blocks away (no contact damage confound); single cow. Stock wall-time:
///   ~60-90 s (170 per-tick steps keep the DamageEvent stamps exact).
/// PINNED: `entities::lifecycle_deep::cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("BurnTester").await;
    stock.freeze().await;
    stock.tp("BurnTester", [0.5, 64.0, 0.5], None).await;
    stock.step(1).await;

    let on_fire = a
        .st()
        .registry_index("minecraft:damage_type", "minecraft:on_fire")
        .unwrap_or_else(|| {
            panic!("synced minecraft:damage_type registry missing minecraft:on_fire")
        });
    let mark = a.mark();

    stock
        .summon("minecraft:cow", [2.5, 64.0, 0.5], Some("{Fire:160}"))
        .await;
    stock.step(2).await;
    let cow_kind = vanilla::entity_type("cow");
    let cid = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cow_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: cow AddEntity after /summon {{Fire:160}}:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert!(
        a.st().entities.contains_key(&cid),
        "PRECONDITION: the summoned cow #{cid} must be tracked"
    );

    // 8 hits span remaining=160..20 -> ~140 ticks; watch 170 to also see the
    // fire end. Per-tick stepping keeps every DamageEvent stamp exact.
    stock.step(170).await;
    let ev = a.events_since(mark);

    let fires: Vec<&crate::vanilla_likeness::harness::Event> = ev
        .iter()
        .filter(|e| {
            matches!(
                &e.pkt,
                Cb::DamageEvent { id, source_type, .. } if *id == cid && *source_type == on_fire
            )
        })
        .collect();

    assert_eq!(
        fires.len(),
        8,
        "vanilla: Fire:160 damages at remaining%20==0 -> remaining \
         160,140,…,20 = exactly 8 on_fire hits of 1.0 (Entity.java:582-591); \
         got {} — if 0, either the summon ignored the Fire NBT \
         (Entity.java:2342) or burn ticks are not implemented:\n{}",
        fires.len(),
        fmt_events(&ev)
    );

    // Spacing: consecutive hits ~20 ticks apart (the committed ±2 window for
    // tick-boundary alignment).
    for w in fires.windows(2) {
        let gap = w[1].tick as i64 - w[0].tick as i64;
        assert!(
            (18..=22).contains(&gap),
            "vanilla: burn hits fire every 20 ticks (Entity.java:586-590); \
             gap {gap} between ticks {} and {}:\n{}",
            w[0].tick,
            w[1].tick,
            fmt_events(&ev)
        );
    }

    let healths = health_updates(&ev, cid);
    assert!(
        healths.iter().any(|h| (*h - 2.0).abs() <= 0.001),
        "vanilla: 8 hits of 1.0 leave the 10 HP cow at 2.0 \
         (Entity.java:586-589; AbstractCow.java:59-61); health updates \
         {healths:?}:\n{}",
        fmt_events(&ev)
    );

    // Fire ends: no on_fire damage after the 8th hit (~first + 140 ticks).
    let fires_after_window = fires
        .iter()
        .filter(|e| e.tick as i64 > fires[0].tick as i64 + 145)
        .count();
    assert_eq!(
        fires_after_window, 0,
        "vanilla: after remainingFireTicks reaches 0 the burn stops \
         (Entity.java:582-591)"
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 12. Golden dandelion age lock (baby cow).
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/AgeableMob.java:66-99`: `mobInteract` with
///   GOLDEN_DANDELION on a baby whose `ageLockParticleTimer == 0` and which
///   is not in `#minecraft:cannot_be_age_locked`
///   (`unz/data/minecraft/tags/entity_type/cannot_be_age_locked.json` lists
///   only zombie_horse, skeleton_horse, villager — cows qualify;
///   `canUseGoldenDandelion`, :88-90) calls `setAgeLockedData` (:91-95):
///   toggles AGE_LOCKED (index 17 — the second `AgeableMob` accessor after
///   `Entity`'s eight, `LivingEntity`'s seven and `Mob`'s one, define order),
///   resets age to `BABY_START_AGE = -24000` (:32) and sets
///   `ageLockParticleTimer = 40`; `setAgeLocked` (:97-108) consumes 1 item
///   and `setPersistenceRequired()`s the locked mob.
///   `makeAgeLockedParticle` (:229-243) then emits one PAUSE_MOB_GROWTH
///   particle per tick while `% 2 == 0`, decrementing after each check:
///   timers 40, 38, …, 2 emit — exactly 20 particles over the next 40 server
///   ticks. The baby flag (index 16) stays true because the age reset is to
///   BABY_START_AGE (negative).
/// PATH: interact packet -> AgeableMob.mobInteract -> canUseGoldenDandelion
///   -> setAgeLockedData (AGE_LOCKED idx 17 + age reset + timer 40) +
///   consume 1 -> per-tick PAUSE_MOB_GROWTH particles ->
///   ClientboundLevelParticlesPacket.
/// EXPECT: a golden dandelion used on a freshly summoned calf
///   ({Age:-24000}, baby flag index 16 true at summon) consumes exactly 1
///   dandelion, sets index 17 true, emits exactly 20 `pause_mob_growth`
///   particles within 45 ticks, and index 16 stays true.
/// WHY: the particle cadence is exact (20 = timers 40,38,…,2 at %2==0 then
///   decrement); consumption is exact (setAgeLocked :97-108); the baby flag
///   is exact (age reset to -24000 < 0). All bounds mirror the committed
///   test (45-tick window covers the 40-tick timer plus packet granularity).
/// DETECTS: missing golden-dandelion interaction, wrong AGE_LOCKED index,
///   wrong particle cadence/count, growth continuing while locked, or the
///   dandelion not being consumed.
/// LIMITS: single observer adjacent to the calf (wheat/golden dandelion in
///   hotbar.0 is the selected hand); fresh calf (ageLockParticleTimer == 0
///   precondition); stock wall-time: ~40-60 s.
/// PINNED: `entities::lifecycle_deep::golden_dandelion_on_baby_cow_locks_age_and_emits_20_pause_particles`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_golden_dandelion_on_baby_cow_locks_age_and_emits_20_pause_particles() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("AgeLocker").await;
    stock.freeze().await;
    stock
        .give("AgeLocker", "minecraft:golden_dandelion", 4)
        .await;
    let mark = a.mark();
    stock
        .summon("minecraft:cow", [2.5, 64.0, 0.5], Some("{Age:-24000}"))
        .await;
    stock.step(2).await;
    let cow_kind = vanilla::entity_type("cow");
    let calf = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == cow_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: calf AddEntity after /summon {{Age:-24000}}:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert_eq!(
        latest_meta_bool(&a.events_since(mark), calf, 16),
        Some(true),
        "setup gate: the summoned calf must be flagged baby (index 16, \
         AgeableMob.java:30,145-154 define order) before age locking"
    );

    // Stand adjacent (hotbar.0 = selected hand holds the dandelion) and lock.
    stock
        .tp("AgeLocker", [2.5, 64.0, 1.5], Some((180.0, 0.0)))
        .await;
    stock.step(1).await;
    let before = a.st().inventory[36].count;
    let feed_mark = a.mark();
    a.send(out::interact(calf, 0, [0.0, 0.4, 0.0], false));
    stock.step(45).await;
    let ev = a.events_since(feed_mark);

    assert_eq!(
        a.st().inventory[36].count,
        before - 1,
        "vanilla: AgeableMob.setAgeLocked consumes the dandelion \
         (AgeableMob.java:97-108, itemInHand.consume(1))"
    );
    assert_eq!(
        latest_meta_bool(&ev, calf, 17),
        Some(true),
        "vanilla: setAgeLockedData toggles AGE_LOCKED (index 17) to true \
         (AgeableMob.java:91-95,156-158):\n{}",
        fmt_events(&ev)
    );
    let pause = ev
        .iter()
        .filter(|e| matches!(&e.pkt, Cb::Particles { particle, .. } if particle.name() == "pause_mob_growth"))
        .count();
    assert_eq!(
        pause,
        20,
        "vanilla: ageLockParticleTimer=40 emits PAUSE_MOB_GROWTH at %2==0 \
         then decrements (AgeableMob.java:229-243) — timers 40,38,…,2 give \
         exactly 20 particles over 40 ticks; got {pause} within 45 ticks:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        latest_meta_bool(&a.events_since(0), calf, 16),
        Some(true),
        "vanilla: setAgeLockedData resets age to BABY_START_AGE=-24000 \
         (AgeableMob.java:32,93); the calf must still be baby (index 16 \
         true) after locking:\n{}",
        fmt_events(&ev)
    );
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// 13. Penned-mob persistence (5000-tick window).
// ---------------------------------------------------------------------------

/// VANILLA: `world/entity/Mob.java:754-780` (`checkDespawn`, called every
///   entity tick from `ServerLevel.java:413-417`): the instant branch needs
///   `!isPersistent && distSqr > despawnDistance²` (128² for MONSTER,
///   `MobCategory.java:8`) AND `removeWhenFarAway`; the random branch needs
///   `noActionTime > 600 && random.nextInt(800) == 0 && distSqr >
///   noDespawnDistance²` (32, `MobCategory.java:16`); while
///   `distSqr < 32²` the else-branch resets `noActionTime` every tick
///   (:773-777). A zombie walled into a stone pen with the player ~4 blocks
///   away can satisfy neither distance condition, for any seed and any
///   duration — the random branch also dies on `nextInt(800) == 0` never
///   mattering, since the distance gate alone excludes it.
/// PATH: console /summon zombie inside a stone pen -> player ~4 blocks away
///   -> per-tick checkDespawn -> both discard branches unreachable ->
///   no RemoveEntities/EntityEvent(3) for any duration.
/// EXPECT: after 5000 stepped ticks (15 bulk chunks of 330 + a 50-tick
///   tail, the committed contract's full window) no `RemoveEntities` and no
///   `EntityEvent(3)` for the penned zombie, and the zombie is still tracked
///   at the end; the distance precondition (player within the 32-block
///   noDespawnDistance, distSqr < 1024) is re-verified in-scenario.
/// WHY: deterministic negative — every vanilla discard branch is gated on
///   distances the pen fixture makes impossible, so the expected outcome
///   holds for all seeds (the committed test's argument, re-derived from
///   Mob.java:754-780 + MobCategory.java:8,16). 5000 is the committed
///   window, executed in full (bounded bulk chunks, not shortened).
/// DETECTS: an always-despawn implementation, despawn ignoring the distance
///   gates, a pen leak (the zombie wandering out would restore the random
///   branch's reachability), or death-by-other-causes inside the window.
/// LIMITS: creative player (no retaliation damage over the long window; the
///   despawn contract is gamemode-independent — `isPersistenceRequired`
///   defaults false for a /summoned zombie and the distance gates are what
///   the witness pins); night (`time set 18000`) so the zombie does not burn
///   (a burn death would surface as EntityEvent(3) and fail the window);
///   flat terrain pen (stone ring |x|==2 or |z|==2, y 64..=66). Stock
///   wall-time estimate: ~4-5 min (5000 bulk ticks) — run with
///   --test-threads=1.
/// PINNED: `entities::lifecycle_deep::zombie_penned_near_player_never_despawns_over_5000_ticks`
///   (committed ENT-batch test; this witness pins the vanilla side only).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_zombie_penned_near_player_never_despawns_over_5000_ticks() {
    let stock = Stock::start("smolmc-flat").await;
    let a = stock.join("PenWatcher").await;
    stock.freeze().await;
    stock.time_set(18_000).await;
    stock.gamemode("creative", "PenWatcher").await;
    stock.tp("PenWatcher", [4.5, 64.0, 0.5], None).await;
    stock.step(1).await;

    // Stone pen: ring of |x|==2 or |z|==2 columns, y 64..=66, around the
    // zombie spot (the committed fixture geometry).
    for x in -2i32..=2 {
        for z in -2i32..=2 {
            if x.abs() == 2 || z.abs() == 2 {
                for y in 0..3 {
                    stock.setblock([x, 64 + y, z], "minecraft:stone").await;
                }
            }
        }
    }

    let mark = a.mark();
    stock
        .summon("minecraft:zombie", [0.5, 64.0, 0.5], None)
        .await;
    stock.step(2).await;
    let zombie_kind = vanilla::entity_type("zombie");
    let zid = a
        .events_since(mark)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::AddEntity { id, kind, .. } if kind == zombie_kind => Some(id),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "PRECONDITION: zombie AddEntity after /summon in the pen:\n{}",
                fmt_events(&a.events_since(mark))
            )
        });
    assert!(
        a.st().entities.contains_key(&zid),
        "setup gate: the penned zombie #{zid} must be tracked"
    );

    // The committed 5000-tick window: 15 x 330 = 4950 bulk ticks + a
    // 50-tick per-tick tail, with a fresh tracked observation at every
    // chunk boundary.
    for chunk in 0..15 {
        stock.step_bulk(330).await;
        let tracked = a.st().entities.contains_key(&zid);
        assert!(
            tracked,
            "penned zombie #{zid} stopped being tracked during persistence \
             chunk {chunk}/15 (mark+{} bulk ticks): with the player ~4 blocks \
             away (distSqr < 32² = noDespawnDistance², Mob.java:773-777) and \
             far below the 128² instant-despawn distance (MobCategory.java:8), \
             vanilla never discards it:\n{}",
            (chunk + 1) * 330,
            fmt_events(&a.events_since(mark))
        );
    }
    stock.step(50).await;

    let ev = a.events_since(mark);
    let removed = ev.iter().any(|e| {
        matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&zid))
            || matches!(&e.pkt, Cb::EntityEvent { id, event: 3 } if *id == zid)
    });
    let tracked = a.st().entities.contains_key(&zid);
    assert!(
        !removed && tracked,
        "vanilla: with the player ~4 blocks away (distSqr < 32² = \
         noDespawnDistance², Mob.java:773-777) and far below the 128² \
         instant-despawn distance (MobCategory.java:8), a penned zombie must \
         never be discarded over 5000 ticks: removed={removed}, tracked={tracked}:\n{}",
        fmt_events(&ev)
    );

    // Distance precondition re-verified in-scenario (positive trigger
    // evidence for the negative assertion): the player is still within the
    // 32-block noDespawnDistance of the pen.
    let (ppos, zpos) = {
        let st = a.st();
        (st.position, st.entities.get(&zid).map(|e| e.pos))
    };
    let (Some(p), Some(z)) = (ppos, zpos) else {
        panic!("distance precondition: player or zombie position missing");
    };
    let d2 = (p[0] - z[0]).powi(2) + (p[2] - z[2]).powi(2);
    assert!(
        d2 < 1024.0,
        "distance precondition broken: player-zombie distanceToSqr {d2} >= \
         32² — the random despawn branch's distance gate would be reachable \
         and the negative below would no longer pin the contract \
         (Mob.java:769-777)"
    );
    a.assert_healthy();
}
