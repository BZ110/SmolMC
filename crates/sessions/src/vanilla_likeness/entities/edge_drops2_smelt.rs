//! `edge_drops2` D15: the `minecraft:furnace_smelt` loot modifier on the
//! VICTIM-fire branch (`is_on_fire`) — the branch the integrated slices do
//! not reach. Awaiting validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `unz/data/minecraft/loot_table/entities/cow.json` pool 1: `beef`
//!   `set_count` uniform [1,3] + `minecraft:looting` [0,1] + the modifier
//!   `minecraft:furnace_smelt` gated on
//!   `any_of[entity_properties(this, predicate.flags.is_on_fire = true),
//!   entity_properties(direct_attacker, predicate.equipment.mainhand has an
//!   enchantment of #minecraft:smelts_loot)]` (the same structure in
//!   `pig.json:7-49`, `chicken.json`, `sheep.json`, ...).
//! - `world/level/storage/loot/functions/SmeltItemFunction.java` `run`:
//!   with `use_input_count` (default TRUE — `MAP_CODEC` optionalFieldOf
//!   default true; no 26.3 entity table overrides it) the result is
//!   `result.copyWithCount(min(input.count * result.count,
//!   result.maxStackSize))`; no smelting recipe -> the input passes through
//!   unchanged (with a warning log).
//! - `unz/data/minecraft/tags/enchantment/smelts_loot.json`: the tag holds
//!   `minecraft:fire_aspect` ONLY.
//! - The victim flag: `Entity.isOnFire()` = `remainingFireTicks > 0`, set
//!   by `/summon ... {Fire:N}` through `Entity.load` (`Entity.java:2342`,
//!   the same save-data path `lifecycle_deep` cites) or by an enchantment
//!   ignite: `unz/data/minecraft/enchantment/fire_aspect.json`
//!   `post_attack` -> `minecraft:ignite` `duration linear(base 4.0,
//!   per_level_above_first 4.0)` SECONDS -> `Ignite.apply`
//!   (`world/item/enchantment/effects/Ignite.java`) ->
//!   `igniteForSeconds(4.0)` = 80 ticks for level I.
//! - The death route: `LivingEntity.die` -> `dropAllDeathLoot` 1649-1659 ->
//!   `shouldDropLoot` (592-594: `!isBaby() && mob_drops`) ->
//!   `dropFromLootTable` 1687-1713 (the loot container; the table oracle is
//!   OWNED by `edge_loot2` — cited, never re-pinned) -> `spawnAtLocation`
//!   (10-tick pickup delay, `Entity.java:2436`).
//!
//! DEDUP (cited, NOT re-asserted):
//! - `combat/edge_enchant_items.rs::fire_aspect_loot` pins the
//!   ATTACKER branch end to end (a killing Fire Aspect blow drops cooked
//!   meat — its own note: the ignite lands AFTER death, so that row's
//!   smelting comes from the `smelts_loot` main-hand branch) and its
//!   no-Fire-Aspect negative ("no smelting without Fire Aspect").
//! - `entities/loot_xp_matrix.rs` + `edge_loot2_scenarios.rs` pin the raw
//!   beef/porkchop/mutton COUNT ranges per kill.
//! - `lifecycle_deep::cow_summoned_with_fire_nbt_burns_for_8_ticks_of_damage`
//!   is the baseline FAILED `Fire:160` burn-damage test (SmolMC drops the
//!   summon NBT, LXM-05 family) — read for the save-data path, NOT re-pinned
//!   and NOT fixed here; the S1 witness below derives its own fire fixture
//!   (`{Fire:160s,UUID:...}` + `/data get entity ... Fire` as a precondition
//!   proof) and asserts only the LOOT consequence.
//! - The pig/chicken/smelt-table structure itself: `edge_loot2_matrix.rs`
//!   rows A2/A8 (generator + independent re-parse) own the table oracle.
use super::edge_drops_support::data_get;
use super::edge_drops2_support::{died, total_of};
use super::edge_loot2_support::{equip_enchanted, sword_kill};
use super::edge_spawn_support::{Env, OP, ok, setup, summon, wait_events};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::fmt_events;
use crate::vanilla_likeness::harness::packets::Cb;

/// The cow at a fixed spot beside the rig home.
const COW: [f64; 3] = [2.5, 64.0, 4.5];

/// The cow died inside `ev` (death EntityEvent 3, or its removal).
fn dead_in(ev: &[crate::vanilla_likeness::harness::Event], id: i32) -> bool {
    died(ev, id)
        || ev
            .iter()
            .any(|e| matches!(&e.pkt, Cb::RemoveEntities { ids } if ids.contains(&id)))
}

/// Read the `Fire` short of the summoned cow as an int ("160s" -> 160).
fn fire_value(plain: &str) -> i32 {
    plain
        .trim_end_matches('s')
        .parse()
        .unwrap_or_else(|_| panic!("unparsable Fire value `{plain}`"))
}

/// VANILLA: module docs (the `this.flags.is_on_fire` arm of the
///   `furnace_smelt` gate; a cow killed while `remainingFireTicks > 0`
///   drops its beef COUNT-for-COUNT as cooked beef: `use_input_count`
///   default true, `1 * count` capped at 64).
/// SETUP: `/summon minecraft:cow` with `{Fire:160s,UUID:<fixed>}`, then a
///   `/data get entity <uuid> Fire` precondition read, then
///   `/kill @e[type=minecraft:cow]` (`genericKill` — the victim branch does
///   not care who kills it).
/// EXPECT: the Fire read is in [140,160] (the tag reached the entity and
///   only the per-tick decrement can lower it inside the bounded command
///   window); the kill drops cooked_beef totaling 1..=3, ZERO raw beef,
///   leather 0..=2 (the ungated pool 0).
/// WHY: `Fire:160` -> 8 burn hits of 1.0 (`Entity.baseTick` 582-592 at
///   remaining 160,140,...,20) = 8 < 10 HP, so the cow is alive and burning
///   at the kill; the frozen rig keeps the value exact on stock.
/// DETECTS: the is_on_fire condition ignored (raw beef instead), the
///   modifier applying when it must not (the S2 negative), the count
///   semantics broken (`use_input_count` misread), the Fire tag dropped at
///   load.
/// LIMITS: SmolMC fails at the `/data get entity <uuid> Fire` precondition
///   with `argument.entity.notfound.entity` (observed 2026-12-13: its
///   `/data` handler cannot resolve the UUID entity argument — the
///   ENT-edge_sync-02 entity-argument family — so the Fire-tag question is
///   never even reached; and the summon NBT is dropped anyway,
///   `commands/handlers.rs` SpawnMob without nbt — LXM-05 family). A
///   documented setup mask; the S3 row below carries the SmolMC-reachable
///   evidence for the same branch through a Fire Aspect ignite fixture.
async fn sc_burning_cow_smelts(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    let uuid = super::edge_drops_support::fixed_uuid(0x5eed, 15, 1, 1);
    let cow = summon(
        b,
        &c,
        "cow",
        COW,
        &format!(
            "{{Fire:160s,UUID:{}}}",
            super::edge_drops_support::uuid_nbt(uuid)
        ),
    )
    .await;
    // Precondition proof: the Fire tag reached the entity.
    let fire = fire_value(&data_get(b, &c, uuid, "Fire").await);
    assert!(
        (140..=160).contains(&fire),
        "PRECONDITION: the summoned cow must carry Fire:160 (Entity.load \
         reads the save-data short, Entity.java:2342); got {fire}"
    );
    let m = c.mark();
    ok(
        b,
        &c,
        "kill @e[type=minecraft:cow]",
        "commands.kill.success.single",
    )
    .await;
    let ev = wait_events(b, &c, m, 10, "the cooked beef of the burning cow", |ev| {
        total_of(ev, "cooked_beef") >= 1
    })
    .await;
    let cooked = total_of(&ev, "cooked_beef");
    let raw = total_of(&ev, "beef");
    let leather = total_of(&ev, "leather");
    assert!(
        (1..=3).contains(&cooked),
        "vanilla: cow.json pool 1 beef uniform [1,3] smelted 1:1 \
         (use_input_count default true, SmeltItemFunction.run) -> cooked \
         beef {cooked} outside [1,3]:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        raw,
        0,
        "vanilla: the furnace_smelt modifier REPLACES the raw stack — no \
         raw beef may drop from a burning cow's kill:\n{}",
        fmt_events(&ev)
    );
    assert!(
        (0..=2).contains(&leather),
        "vanilla: cow.json pool 0 leather uniform [0,2] (ungated) — {leather} \
         outside [0,2]:\n{}",
        fmt_events(&ev)
    );
    // The kill itself must be proven (the loot could not appear without it).
    assert!(
        dead_in(&ev, cow.id),
        "PRECONDITION: the cow must die in this window:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (the condition-false arm: an unburned victim does
///   NOT trigger `furnace_smelt`).
/// SETUP: a plain cow (no Fire tag) killed with the portable charged-sword
///   vehicle (the `@e[type=...]` selector is a KNOWN MISSING SmolMC path,
///   ENT-edge_sync-02/ENT-edge_drops-02 — the sword kill works on BOTH
///   backends); a PLAIN netherite sword (no enchantments: neither the
///   victim-fire nor the attacker-smelt branch may arm).
/// EXPECT: raw beef totaling 1..=3, ZERO cooked beef, leather 0..=2.
/// WHY: the `any_of` gate is false for an unburned victim with no enchanted
///   attacker, so the modifier never runs and the raw stack passes through
///   (`SmeltItemFunction.run` is never reached).
/// DETECTS: unconditional smelting, a modifier that runs with a false
///   condition.
/// LIMITS: this is the complementary positive row — on SmolMC the hardcoded
///   `mobs.rs:144-156` drops raw beef [1,3] for an unburned cow, so the
///   SmolMC side is EXPECTED GREEN (positive complementary evidence, the
///   `edge_loot2` dyed-sheep pattern); the designed red for the SmolMC
///   victim branch would be the S3 row.
async fn sc_unburned_cow_no_smelt(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    super::edge_spawn_support::hold(b, &c, "netherite_sword", 1).await;
    let cow = summon(b, &c, "cow", COW, "{}").await;
    let m = c.mark();
    sword_kill(b, &c, cow.id, 3).await;
    let ev = wait_events(b, &c, m, 10, "the beef of the unburned cow", |ev| {
        total_of(ev, "beef") >= 1
    })
    .await;
    let raw = total_of(&ev, "beef");
    let cooked = total_of(&ev, "cooked_beef");
    let leather = total_of(&ev, "leather");
    assert!(
        (1..=3).contains(&raw),
        "vanilla: cow.json pool 1 beef uniform [1,3] unsmelted — raw {raw} \
         outside [1,3]:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        cooked,
        0,
        "vanilla: no furnace_smelt without the is_on_fire / smelts_loot \
         gate — an unburned cow's kill dropped {cooked} cooked beef:\n{}",
        fmt_events(&ev)
    );
    assert!(
        (0..=2).contains(&leather),
        "vanilla: cow.json pool 0 leather uniform [0,2] — {leather} outside \
         [0,2]:\n{}",
        fmt_events(&ev)
    );
    assert!(
        dead_in(&ev, cow.id),
        "PRECONDITION: the cow must die in this window:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

/// VANILLA: module docs (the SAME victim branch reached without any summon
///   NBT: a Fire Aspect I ignite of `linear(4.0, 4.0)` seconds = 80 ticks
///   (`fire_aspect.json` -> `Ignite.apply` -> `igniteForSeconds(4.0)`),
///   then the cow dies WHILE burning — by the second charged strike or by
///   the burn ticks, both inside the 80-tick window — so `is_on_fire`
///   holds at `dropAllDeathLoot`).
/// SETUP: a Fire Aspect I netherite sword (the portable `/give` path with
///   the slot-36 read-back), a plain cow, then `sword_kill` (charged
///   strikes: the first hit deals 8.0 — attribute 1.0+3.0+4.0 at full
///   charge scale 1.0 — leaving the 10 HP cow at 2 HP and burning; the burn
///   ticks (vanilla: 1.0 every 20 ticks at `remainingFireTicks % 20 == 0`;
///   SmolMC: 1.0 per second, `replication/mobs.rs:264-266`) finish the cow
///   inside the window).
/// EXPECT: cooked_beef totaling 1..=3, ZERO raw beef, leather 0..=2, and
///   the cow's death inside the window.
/// WHY: both kill mechanisms land while `remainingFireTicks > 0` (vanilla:
///   the burn kills at ~2 burn hits = ~21-41 ticks < 80; SmolMC: fire_ticks
///   80 decrements 1/tick, burn death at ~40-45 ticks < 80), so the victim
///   branch of the gate is exercised on BOTH backends without any mob NBT.
/// DETECTS: the victim-fire branch ignored on either backend, the burning
///   state not reaching the loot roll (SmolMC `mobs.rs:740`
///   `drops(rng, on_fire_flag)`), or an ignite that never happens.
/// LIMITS: the strike-2 window is bounded by the 80-tick burn; the burn
///   death (~tick 21 vanilla / ~40-45 SmolMC) lands BEFORE strike 2 could,
///   so the witnessed kill is usually the burn itself — both routes are
///   inside the window and produce the same asserted loot. SmolMC ignores
///   the sword's enchantment only if `/give` component parsing fails —
///   `equip_enchanted` read-backs the slot-36 stack and panics first
///   (that would be an INFRA failure, not a loot one).
async fn sc_fire_aspect_victim_branch(b: &Backend) {
    let c = setup(b, Env::NIGHT_CREATIVE).await;
    equip_enchanted(b, &c, OP, "netherite_sword", &[("fire_aspect", 1)]).await;
    let cow = summon(b, &c, "cow", COW, "{}").await;
    let m = c.mark();
    sword_kill(b, &c, cow.id, 3).await;
    let ev = wait_events(b, &c, m, 10, "the meat of the burn-killed cow", |ev| {
        total_of(ev, "beef") + total_of(ev, "cooked_beef") >= 1
    })
    .await;
    let cooked = total_of(&ev, "cooked_beef");
    let raw = total_of(&ev, "beef");
    let leather = total_of(&ev, "leather");
    assert!(
        (1..=3).contains(&cooked),
        "vanilla: the cow died while is_on_fire (the Fire Aspect I ignite \
         of 80 ticks, fire_aspect.json linear(4.0,4.0) -> Ignite.apply) — \
         cow.json pool 1 must smelt 1:1 -> cooked_beef {cooked} outside \
         [1,3]:\n{}",
        fmt_events(&ev)
    );
    assert_eq!(
        raw,
        0,
        "vanilla: no raw beef may drop from a burn-killed cow's kill:\n{}",
        fmt_events(&ev)
    );
    assert!(
        (0..=2).contains(&leather),
        "vanilla: cow.json pool 0 leather uniform [0,2] — {leather} outside \
         [0,2]:\n{}",
        fmt_events(&ev)
    );
    assert!(
        dead_in(&ev, cow.id),
        "PRECONDITION: the cow must die in this window:\n{}",
        fmt_events(&ev)
    );
    c.assert_healthy();
}

use super::edge_spawn_support::dual;
dual! {
    burning_cow_killed_by_command_drops_cooked_beef => sc_burning_cow_smelts();
    unburned_cow_killed_by_command_drops_raw_beef => sc_unburned_cow_no_smelt();
    fire_aspect_ignite_then_kill_drops_cooked_beef => sc_fire_aspect_victim_branch();
}
