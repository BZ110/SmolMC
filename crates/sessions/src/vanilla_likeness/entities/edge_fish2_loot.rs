//! Fishing loot-category invariants: the three category tables, the
//! open-water treasure gate, the biome-gated junk entry and the deterministic
//! Luck-of-the-Sea weight thresholds (scout row E4; Awaiting validation).
//!
//! Source matrix (all paths relative to `unz/`):
//! - `data/minecraft/loot_table/gameplay/fishing.json` (datagen:
//!   `data/loot/packs/VanillaFishingLoot.java:53`): ONE pool, rolls=1
//!   (`ContextIntProviders.exactly(1)`), bonus_rolls default 0.0; three
//!   nested `minecraft:loot_table` entries — junk (weight 10, quality -2),
//!   treasure (weight 5, quality +2, conditioned on
//!   `entity_properties this -> type_specific/fishing_hook
//!   {in_open_water: true}`), fish (weight 85, quality -1).
//! - `world/level/storage/loot/LootPool.java` `addRandomItem:57-101`: an
//!   entry participates only with `getWeight(luck) > 0`; the pick is
//!   `random.nextInt(totalWeight)` walked by per-entry weight.
//!   `addRandomItems:104-114`: roll count = `rolls.getInt +
//!   floor(bonus_rolls.getFloat * luck)` = 1 + 0 = EXACTLY ONE stack per
//!   retrieve, at every luck level.
//! - `world/level/storage/loot/entries/UniformContainerBase.java:88-90`:
//!   `getWeight(luck) = max(floor(weight + quality * luck), 0)` — the whole
//!   Luck-of-the-Sea mechanism. With luck L: junk `max(floor(10-2L),0)`
//!   (ZERO at L >= 5), treasure `max(floor(5+2L),0)`, fish `max(floor(85-L),0)`
//!   (ZERO at L >= 85).
//! - `world/entity/projectile/FishingHook.java` `retrieve:469`: luck =
//!   rod bonus (captured at cast, `:81`) + `owner.getLuck()`;
//!   `Enchantments.java:175` LUCK_OF_THE_SEA = `AddValue(perLevel(1.0))`
//!   -> +1/level (max 3); `MobEffects.java:41` +
//!   `MobEffect.AttributeTemplate.create:216-217` LUCK effect = +1 per
//!   amplifier level (`Player.getLuck`, `Player.java:1834`).
//! - The open-water gate: `FishingHookPredicate.java:25-32` compares
//!   `in_open_water` with `hook.isOpenWaterFishing()`; the `openWater` flag
//!   is maintained by `FishingHook.tick:221-225` + `calculateOpenWater:402-427`
//!   (5x5 area, layers y -1..2, uniform per layer, INVALID kills it);
//!   `LootPoolEntryContainer.expand:48-51` tests the entry condition before
//!   the entry can contribute weight.
//! - The category tables: `fishing/fish.json` (4 entries),
//!   `fishing/junk.json` (13 entries; bamboo biome-gated to jungle),
//!   `fishing/treasure.json` (6 entries, default weight 1).
//!
//! RNG policy (AUTHORING.md §3): which category and which item inside it is
//! seeded RNG — only for-every-seed invariants are asserted: set membership,
//! the bamboo biome exclusion, the closed-water treasure absence, and the
//! hard weight-zero thresholds at total luck 5 (junk) and 85 (fish). The
//! exact 10/5/85 distribution needs unbounded sampling and is NOT asserted.
//!
//! Already covered elsewhere and NOT repeated: exactly-one-item + one-orb +
//! wear 1 for a single nibble retrieve (`fishing_deep.rs::
//! retrieving_biting_bobber_wears_rod_by_one_and_spawns_loot_and_orb`), the
//! bite window / splash / nibble timing (`fishing_deep.rs::
//! water_bobber_bites_in_window_with_splash_and_clears_nibble`), retrieve
//! wear 0/2 and sounds (`fishing.rs`). These tests add the CATEGORY,
//! GATE, BIOME and LUCK dimensions across repeated catches.

use super::edge_drops_support::dual;
use super::edge_drops_support::{SPAWN, op_player};
use super::edge_fish2_support::{
    Catch, JUNK_BIOME_GATED, JUNK_ITEMS, TREASURE_ITEMS, TREASURE_ONLY_WIRE, TREASURE_WIRE_ITEMS,
    cast_rod, clear_weather, equip_enchanted_rod, give_luck, is_catchable, is_junk_only,
    is_treasure_only, is_treasure_wire, one_deep_puddle, open_water_pool, retrieve_and_collect,
    rod_damage, wait_bite_chunked,
};
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::{Client, Spec, fmt_events};

/// Cast, wait (bounded, chunked) for the bite, assert the vanilla lower
/// bound, retrieve during the nibble and collect what hit the wire.
/// `lower` is the minimum ticks after the AddEntity tick that vanilla can
/// set `DATA_BITING` (120 for a lure-less rod: `FishingHook.java:395,392,364`
/// + `Mth.java:140-141` inclusive ranges, first catching-fish tick >=
/// spawn+2, minus the 3-tick observation slack `fishing_deep.rs` T2 uses).
async fn cast_bite_retrieve(
    b: &Backend,
    a: &Client,
    cast_seq: i32,
    retrieve_seq: i32,
    lower: u64,
) -> (u64, Catch) {
    let (spawn_tick, hook) = cast_rod(b, a, cast_seq, 80.0).await;
    let mark = a.mark();
    let ev = wait_bite_chunked(b, a, hook, mark, 800, 10).await;
    let bite = super::edge_fish2_support::bite_tick(&ev, hook)
        .expect("wait_bite_chunked returned: the biting event is present");
    assert!(
        bite >= spawn_tick + lower,
        "DATA_BITING arrived at {bite}, only {} ticks after the spawn at {spawn_tick}; \
         vanilla cannot set it before spawn+{} (timeUntilLured >= 100 then \
         timeUntilHooked >= 20, both inclusive: FishingHook.java:395,392,364; \
         Mth.java:140-141):\n{}",
        bite - spawn_tick,
        lower,
        fmt_events(&ev[ev.len().saturating_sub(30)..])
    );
    let rmark = a.mark();
    let catch = retrieve_and_collect(b, a, hook, rmark, retrieve_seq).await;
    (bite, catch)
}

/// The invariants every nibble retrieve in this slice must satisfy,
/// independent of the category under test: the hook is discarded
/// (`FishingHook.java:499`), the retrieve sound plays
/// (`FishingRodItem.java:34`), and exactly one item plus one orb appeared
/// (`LootPool.addRandomItems:104-114` rolls exactly 1;
/// `FishingHook.java:478-486` spawns one ItemEntity + one orb per stack).
fn assert_single_stack(c: &Catch, ordinal: usize) {
    assert!(
        c.hook_removed,
        "catch #{ordinal}: the retrieved hook must be discarded \
         (FishingHook.java:499)"
    );
    assert!(
        c.retrieve_sound,
        "catch #{ordinal}: entity.fishing_bobber.retrieve must play \
         (FishingRodItem.java:34)"
    );
    assert_eq!(
        c.item_count, 1,
        "catch #{ordinal}: rolls=1 + bonus_rolls=0 means EXACTLY one ItemEntity \
         per retrieve at any luck (LootPool.java:104-114, FishingHook.java:478-485)"
    );
    assert_eq!(
        c.orb_count, 1,
        "catch #{ordinal}: exactly one ExperienceOrb per rolled stack \
         (FishingHook.java:486)"
    );
    if let Some(v) = c.orb_value {
        assert!(
            (1..=6).contains(&v),
            "catch #{ordinal}: orb value {v} outside nextInt(6)+1 = [1,6] \
             (FishingHook.java:486)"
        );
    } else {
        panic!("catch #{ordinal}: the orb DATA_VALUE never synced");
    }
}

/// VANILLA: module docs — a nibble retrieve rolls `minecraft:gameplay/fishing`
///   once: the pool's three nested tables (fish w85 q-1, junk w10 q-2,
///   treasure w5 q+2 behind the open-water gate) pick a CATEGORY, and the
///   chosen table rolls one item. In an open-water flat world (the pool keeps
///   `calculateOpenWater` true through the nibble, `FishingHook.java:221-225,
///   402-427`) all three categories are live, and outside the jungle biomes
///   the junk table's bamboo entry is condition-excluded
///   (`junk.json` `location_check`).
/// PATH: FishingRodItem.use -> FishingHook.retrieve:469-471 ->
///   LootTable.getRandomItems -> LootPool.addRandomItem (weight>0 filter,
///   nextInt(totalWeight) walk) -> ItemEntity + ExperienceOrb.
/// EXPECT: across 3 caught retrieves in the open-water pool, every dropped
///   item is one of the 21 distinct catchable names (4 fish + 12 junk +
///   6 treasure-wire, `fishing_rod` shared by junk and treasure; the
///   treasure `book` entry drops as `enchanted_book`,
///   `EnchantmentHelper.enchantItem:611-613`), never `bamboo`; an `ink_sac`
///   drop carries exactly 10 (`junk.json` `set_count` 10); each retrieve
///   drops exactly one item and one orb worth [1,6]; the rod wears 1 or 2
///   per catch (nibble 1, `FishingHook.java:492`; onGround override 2,
///   `:495-496`).
/// WHY: set membership, the bamboo exclusion and the ink_sac count hold for
///   EVERY seed (the gate and the condition are deterministic); the
///   85/10/5 split itself is seeded RNG and deliberately not asserted. The
///   wear delta is a vanilla-guaranteed range, not an exact value: a
///   bobbing hook can report onGround (shallow-water nibble dip /
///   REFERENCE.md finding #3 oscillation analogue).
/// DETECTS: an item outside the three tables (wrong table wired, or a
///   category leak), bamboo dropping outside the jungle, an ink_sac without
///   its set_count, extra/missing drops per roll, or retrieve wear outside
///   {1, 2}.
/// LIMITS: the pool must keep the bobber's `blockPosition` in open water for
///   the whole nibble; SmolMC's bobber currently rests above the water
///   surface (the ENT-batch water-height finding), so on SmolMC every catch
///   stops at the bite wait — a valid MISSING defect report. One pool, no
///   fish entities to hook (`hookedIn` stays null, `FishingHook.java:463`).
async fn open_water_catch_set(b: &Backend) {
    let a = op_player(b, "LootAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "LootAngler", &[(0, "fishing_rod", 1)]).await;
    clear_weather(b, &a, "LootAngler").await;
    open_water_pool(b).await;

    for i in 1..=3usize {
        let before = rod_damage(&a);
        let (_bite, c) = cast_bite_retrieve(b, &a, i as i32, 100 + i as i32, 120).await;
        assert_single_stack(&c, i);
        let delta = rod_damage(&a) - before;
        assert!(
            (1..=2).contains(&delta),
            "catch #{i}: a nibble retrieve wears the rod by 1 (FishingHook.java:492) \
             or 2 when the hook reports onGround (:495-496); observed {delta}"
        );
        let stack = c
            .item
            .as_ref()
            .unwrap_or_else(|| panic!("catch #{i}: the item stack never resolved"));
        let name = stack.name().to_owned();
        assert!(
            is_catchable(&name),
            "catch #{i}: dropped `{name}` — a nibble retrieve in open water can \
             only produce the 21 distinct names of \
             gameplay/fishing/{{fish,junk,treasure}}.json \
             (fish: cod/salmon/tropical_fish/pufferfish; junk: {JUNK_ITEMS:?}; \
             treasure-wire: {TREASURE_WIRE_ITEMS:?} — the base treasure table \
             {TREASURE_ITEMS:?} drops its `book` entry as `enchanted_book` per \
             EnchantmentHelper.enchantItem:611-613)"
        );
        assert_ne!(
            name, JUNK_BIOME_GATED,
            "catch #{i}: `bamboo` is condition-gated to the jungle biomes \
             (junk.json location_check) and must never drop in a flat world"
        );
        if name == "ink_sac" {
            assert_eq!(
                stack.count, 10,
                "catch #{i}: the junk ink_sac carries the set_count 10 modifier \
                 (junk.json)"
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: the treasure entry of `gameplay/fishing.json` carries the
///   condition `entity_properties this -> type_specific/fishing_hook
///   {in_open_water: true}`; `LootItemEntityPropertyCondition.test` resolves
///   THIS_ENTITY (the hook, passed at `FishingHook.java:469`) and
///   `FishingHookPredicate.matches:25-32` requires
///   `hook.isOpenWaterFishing() == true`. In a ONE-LAYER puddle the
///   `calculateOpenWater` y = -1 layer is the dirt below the water
///   (`getOpenWaterTypeForBlock:435-445`: not air, not lily pad, fluid state
///   not water -> INVALID; layer loop `:419-420` returns false), so
///   `openWater` is false at retrieve and the treasure entry never
///   contributes weight (`LootPoolEntryContainer.expand:48-51`,
///   `LootPool.addRandomItem:63-73`).
/// PATH: bobber bobs in the puddle -> nibble -> retrieve -> loot roll with
///   the gate closed -> fish/junk categories only.
/// EXPECT: across 3 caught retrieves in the one-layer puddle, no dropped
///   item is a treasure-only name (name_tag, saddle, bow, enchanted_book,
///   nautilus_shell — `fishing_rod` is exempt because the junk table also
///   contains it); every item is still one of the 21 catchable names; one
///   item + one orb [1,6] per catch; nibble wear 1 or 2 per catch.
/// WHY: the gate is deterministic given the static pool — "no treasure in
///   closed water" holds for EVERY seed, so a fixed small N is a sound
///   falsification test (any treasure drop fails it); absence cannot be
///   quantified statistically beyond that.
/// DETECTS: an ungated treasure entry, an inverted `in_open_water` predicate,
///   or a gate that ignores `calculateOpenWater`.
/// LIMITS: same bite-machine mask as the open-water test on SmolMC; the
///   width/depth boundary variants of `calculateOpenWater` (4-wide vs 5-wide,
///   water-above-air) are source-traced in the area doc but not each run
///   end-to-end here (they produce the same observable as this test).
async fn closed_water_no_treasure(b: &Backend) {
    let a = op_player(b, "PuddleAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "PuddleAngler", &[(0, "fishing_rod", 1)]).await;
    clear_weather(b, &a, "PuddleAngler").await;
    one_deep_puddle(b).await;

    for i in 1..=3usize {
        let before = rod_damage(&a);
        let (_bite, c) = cast_bite_retrieve(b, &a, i as i32, 100 + i as i32, 120).await;
        assert_single_stack(&c, i);
        let delta = rod_damage(&a) - before;
        assert!(
            (1..=2).contains(&delta),
            "catch #{i}: nibble retrieve wear must be 1 (FishingHook.java:492) \
             or 2 on the onGround override (:495-496); observed {delta}"
        );
        let stack = c
            .item
            .as_ref()
            .unwrap_or_else(|| panic!("catch #{i}: the item stack never resolved"));
        let name = stack.name().to_owned();
        assert!(
            is_catchable(&name),
            "catch #{i}: dropped `{name}` outside all three tables"
        );
        assert!(
            !is_treasure_only(&name),
            "catch #{i}: `{name}` is a treasure-only item (one of \
             {TREASURE_ONLY_WIRE:?}), but the bobber fished a ONE-LAYER puddle \
             where calculateOpenWater fails at the y=-1 layer \
             (FishingHook.java:402-427,435-445) — the treasure entry is gated \
             out and can never be picked (fishing.json entity_properties \
             in_open_water condition). `fishing_rod` is NOT asserted here: \
             the junk table also contains it (junk.json w2)."
        );
    }
    a.assert_healthy();
}

/// VANILLA: total loot luck = rod bonus + `owner.getLuck()`
///   (`FishingHook.java:469,81`). The LUCK effect contributes
///   `amplifier + 1` (`MobEffects.java:41`,
///   `MobEffect.AttributeTemplate.create:216-217`, `Player.java:1834`). At
///   total luck L the junk category weight is `max(floor(10 - 2L), 0)`
///   (`UniformContainerBase.java:88-90` with junk quality -2): at L = 5 the
///   weight is ZERO and `LootPool.addRandomItem:66-72` skips every
///   non-positive-weight entry — junk becomes impossible for EVERY seed.
/// PATH: `/effect give ... luck` -> Player LUCK attribute -> retrieve loot
///   context luck -> pool weight filter.
/// EXPECT: with luck amplifier 4 (attribute 5) and a plain rod, across 3
///   caught retrieves in open water no dropped item is a junk-table-only
///   item (the 12 junk names minus `fishing_rod`, which the treasure table
///   also contains); fish/treasure remain possible; one item + one orb
///   [1,6] per catch; nibble wear 1 or 2 per catch.
/// WHY: `floor(10 - 2*5) = 0` is exact integer arithmetic on the wire values;
///   the exclusion is a per-seed invariant, not a probability claim.
/// DETECTS: luck ignored in the loot context, the quality sign flipped, or
///   the weight filter missing (junk still droppable at L >= 5).
/// LIMITS: same bite-machine mask on SmolMC; amplifier 4 is the smallest
///   level that zeroes junk — the L=4 boundary (junk weight 2, still
///   possible) is not assertable as a positive (RNG).
async fn luck_amp4_no_junk(b: &Backend) {
    let a = op_player(b, "LuckyAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "LuckyAngler", &[(0, "fishing_rod", 1)]).await;
    clear_weather(b, &a, "LuckyAngler").await;
    give_luck(b, &a, "LuckyAngler", 4).await;
    open_water_pool(b).await;

    for i in 1..=3usize {
        let before = rod_damage(&a);
        let (_bite, c) = cast_bite_retrieve(b, &a, i as i32, 100 + i as i32, 120).await;
        assert_single_stack(&c, i);
        let delta = rod_damage(&a) - before;
        assert!(
            (1..=2).contains(&delta),
            "catch #{i}: nibble retrieve wear must be 1 (FishingHook.java:492) \
             or 2 on the onGround override (:495-496); observed {delta}"
        );
        let stack = c
            .item
            .as_ref()
            .unwrap_or_else(|| panic!("catch #{i}: the item stack never resolved"));
        let name = stack.name().to_owned();
        assert!(
            !is_junk_only(&name) && name != JUNK_BIOME_GATED,
            "catch #{i}: `{name}` is a junk-table-only item, but total loot luck \
             is 5 (LUCK effect amplifier 4 -> attribute 5, MobEffects.java:41 + \
             AttributeTemplate.create:216-217), and the junk weight is \
             max(floor(10 - 2*5), 0) = 0 (UniformContainerBase.java:88-90 with \
             junk quality -2, fishing.json) — a zero-weight entry is skipped \
             (LootPool.java:66-72) for EVERY seed. `fishing_rod` is exempt: \
             the treasure table also contains it (treasure.json, with \
             enchant_with_levels 30)."
        );
    }
    a.assert_healthy();
}

/// VANILLA: the rod's LUCK_OF_THE_SEA bonus is captured at cast time
///   (`FishingRodItem.java:41` `EnchantmentHelper.getFishingLuckBonus` ->
///   `Enchantments.java:175` `AddValue(LevelBasedValue.perLevel(1.0F))` ->
///   `LevelBasedValue.Linear.calculate:base + perLevelAboveFirst*(level-1)`
///   = +1/level; `FishingHook.java:81` clamps to >= 0 and `:469` adds
///   `owner.getLuck()`). Lure-less rod => lureSpeed 0, so the bite window is
///   the unenchanted one. Luck of the Sea III (3) + LUCK effect amplifier 1
///   (attribute 2) => total luck 5 => junk weight zero, exactly as the
///   effect-only path — proving BOTH summands feed the same luck value.
/// PATH: `/give` component (via `equip_enchanted_rod` — the
///   ENT-edge_fish2-03 workaround: SmolMC cannot resolve `/item replace`'s
///   target argument) -> rod enchantments -> cast captures luck -> retrieve
///   sums rod + attribute -> pool weight filter.
/// EXPECT: across 2 caught retrieves, no junk item drops; one item + one orb
///   [1,6] per catch; nibble wear 1 or 2 per catch (cumulative not exact —
///   the onGround override, `FishingHook.java:495-496`, can make a catch
///   wear 2).
/// WHY: 3 + 2 = 5 hits the same exact zero threshold
///   `floor(10 - 2*5) = 0`; the PRECONDITION in `equip_enchanted_rod` proves
///   the enchantment is on the rod over the wire before the behaviour runs.
/// DETECTS: the rod enchantment path ignored (only the effect counted), or
///   the two summands not added.
/// LIMITS: same bite-machine mask on SmolMC; the enchantment read-back is
///   the setup proof, the category exclusion is the behaviour.
async fn los3_plus_luck2_no_junk(b: &Backend) {
    let a = op_player(b, "EnchAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "EnchAngler", &[(0, "fishing_rod", 1)]).await;
    clear_weather(b, &a, "EnchAngler").await;
    equip_enchanted_rod(b, &a, "EnchAngler", "luck_of_the_sea", 3).await;
    give_luck(b, &a, "EnchAngler", 1).await;
    open_water_pool(b).await;

    for i in 1..=2usize {
        let before = rod_damage(&a);
        let (_bite, c) = cast_bite_retrieve(b, &a, i as i32, 100 + i as i32, 120).await;
        assert_single_stack(&c, i);
        let delta = rod_damage(&a) - before;
        assert!(
            (1..=2).contains(&delta),
            "catch #{i}: nibble retrieve wear must be 1 (FishingHook.java:492) \
             or 2 on the onGround override (:495-496); observed {delta}"
        );
        let stack = c
            .item
            .as_ref()
            .unwrap_or_else(|| panic!("catch #{i}: the item stack never resolved"));
        let name = stack.name().to_owned();
        assert!(
            !is_junk_only(&name) && name != JUNK_BIOME_GATED,
            "catch #{i}: `{name}` is a junk-table-only item, but Luck of the \
             Sea III (rod, +3) plus LUCK amplifier 1 (attribute +2) give total \
             luck 5; junk weight max(floor(10 - 2*5), 0) = 0 \
             (UniformContainerBase.java:88-90, Enchantments.java:175, \
             FishingHook.java:81,469). `fishing_rod` is exempt: the treasure \
             table also contains it."
        );
    }
    a.assert_healthy();
}

/// VANILLA: at total luck L >= 85 the FISH weight is
///   `max(floor(85 - L), 0) = 0` (fish quality -1, `fishing.json` +
///   `UniformContainerBase.java:88-90`) and junk is long zero; the gated
///   treasure category keeps `max(floor(5 + 2L), 0) > 0`. With fish and junk
///   both skipped (`LootPool.addRandomItem:66-72` weight > 0 filter), the
///   only surviving entry is treasure — for EVERY seed, in open water, every
///   retrieve drops exactly one of the 6 treasure items.
/// PATH: LUCK effect amplifier 84 -> attribute 85 (`Player.getLuck`) ->
///   retrieve luck 85 -> pool: only the treasure entry has weight > 0.
/// EXPECT: across 2 caught retrieves in the open-water pool at luck 85, each
///   drops exactly one item from {name_tag, saddle, bow, fishing_rod,
///   enchanted_book, nautilus_shell} — the treasure table's `book` entry
///   drops as `enchanted_book` (`EnchantmentHelper.enchantItem:611-613`) —
///   plus one orb [1,6]; nibble wear 1 or 2 per catch (cumulative not exact:
///   the onGround override, `FishingHook.java:495-496`, can make a catch
///   wear 2).
/// WHY: `floor(85 - 85) = 0` exactly; the treasure item identity is stable
///   under its `enchant_with_levels` modifiers with ONE wire transform: the
///   function runs `EnchantmentHelper.enchantItem`, which replaces a `book`
///   stack with `enchanted_book` before enchanting (`:611-613`);
///   bow/fishing_rod keep their base item id and the modifiers only add
///   enchantments/damage (`selectEnchantment:626-638` may return empty, so
///   zero enchantments are possible).
/// DETECTS: fish/junk weights surviving at L >= 85, a quality sign error, or
///   luck never reaching the loot context.
/// LIMITS: same bite-machine mask on SmolMC; which of the 6 treasure items
///   drops is seeded RNG (each has default weight 1) and is not asserted.
async fn luck85_open_all_treasure(b: &Backend) {
    let a = op_player(b, "TreasureAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "TreasureAngler", &[(0, "fishing_rod", 1)]).await;
    clear_weather(b, &a, "TreasureAngler").await;
    give_luck(b, &a, "TreasureAngler", 84).await;
    open_water_pool(b).await;

    for i in 1..=2usize {
        let before = rod_damage(&a);
        let (_bite, c) = cast_bite_retrieve(b, &a, i as i32, 100 + i as i32, 120).await;
        assert_single_stack(&c, i);
        let delta = rod_damage(&a) - before;
        assert!(
            (1..=2).contains(&delta),
            "catch #{i}: nibble retrieve wear must be 1 (FishingHook.java:492) \
             or 2 on the onGround override (:495-496); observed {delta}"
        );
        let stack = c
            .item
            .as_ref()
            .unwrap_or_else(|| panic!("catch #{i}: the item stack never resolved"));
        assert!(
            is_treasure_wire(stack.name()),
            "catch #{i}: dropped `{}` but at total luck 85 (LUCK amplifier 84 \
             -> attribute 85, Player.java:1834) the fish weight is \
             max(floor(85 - 85), 0) = 0 and junk is 0, so the ONLY entry with \
             weight > 0 is the gated treasure table (fishing.json qualities \
             -1/-2/+2, UniformContainerBase.java:88-90, \
             LootPool.java:66-72) — every catch must be one of \
             {{name_tag, saddle, bow, fishing_rod, enchanted_book, \
             nautilus_shell}} (treasure.json; the `book` entry drops as \
             enchanted_book per EnchantmentHelper.enchantItem:611-613)",
            stack.name()
        );
    }
    a.assert_healthy();
}

/// VANILLA: the same luck-85 angler over a ONE-LAYER puddle: fish and junk
///   weights are 0 and the treasure entry's `in_open_water` condition fails
///   (`LootItemEntityPropertyCondition.test` -> `FishingHookPredicate` ->
///   `isOpenWaterFishing()` false, the y=-1 layer is dirt:
///   `FishingHook.java:402-427,435-445`). No entry survives
///   (`LootPool.addRandomItem:80-83`: `totalWeight != 0 && entryCount != 0`
///   fails), so the roll yields NO stacks: `retrieve` still discards the
///   hook and returns damage 1 (nibble > 0 path, `FishingHook.java:468-492`)
///   but spawns NO ItemEntity and NO ExperienceOrb (`:474-490` loops over an
///   empty list).
/// PATH: closed gate + zero weights -> empty loot list -> only removal +
///   wear + retrieve sound on the wire.
/// EXPECT: one caught retrieve in the puddle at luck 85: `DATA_BITING` was
///   observed (the positive trigger — the nibble>0 loot path ran), the hook
///   is removed, the retrieve sound plays, rod damage is 1 (or 2 on the
///   onGround override, `FishingHook.java:495-496`), and the event window
///   contains NO `item` and NO `experience_orb` AddEntity.
/// WHY: `max(floor(10-170),0) = 0`, `max(floor(85-85),0) = 0`, treasure
///   condition false — the empty-roll branch is exact, per-seed arithmetic.
/// DETECTS: an ungated treasure entry (would drop a treasure item), luck or
///   quality ignored (would drop fish/junk), or a retrieve that fabricates
///   drops from an empty roll.
/// LIMITS: same bite-machine mask on SmolMC; the absence assertions are only
///   meaningful because the bite (the loot trigger) was observed first —
///   AUTHORING.md §10 positive-evidence rule.
async fn luck85_closed_nothing(b: &Backend) {
    let a = op_player(b, "EmptyAngler", SPAWN).await;
    b.freeze().await;
    super::edge_drops_support::inventory(b, &a, "EmptyAngler", &[(0, "fishing_rod", 1)]).await;
    clear_weather(b, &a, "EmptyAngler").await;
    give_luck(b, &a, "EmptyAngler", 84).await;
    one_deep_puddle(b).await;

    let (bite, c) = cast_bite_retrieve(b, &a, 1, 101, 120).await;
    assert!(
        c.hook_removed,
        "the retrieve discards the hook even when the roll is empty \
         (FishingHook.java:492,499), bite at {bite}"
    );
    assert!(
        c.retrieve_sound,
        "the retrieve sound plays regardless of loot (FishingRodItem.java:34)"
    );
    assert_eq!(
        c.item_count, 0,
        "at luck 85 over closed water every category weight is 0 or gated \
         out, so the roll is EMPTY: no ItemEntity may spawn \
         (LootPool.java:80-83, FishingHook.java:474-490)"
    );
    assert_eq!(
        c.orb_count, 0,
        "no rolled stack means no ExperienceOrb either (FishingHook.java:486 \
         runs once per stack)"
    );
    let delta = rod_damage(&a);
    assert!(
        (1..=2).contains(&delta),
        "the nibble>0 retrieve path returns damage 1 even with an empty loot \
         list (FishingHook.java:492), or 2 on the onGround override \
         (:495-496); observed {delta}"
    );
    a.assert_healthy();
}

dual! {
    loot_open_water_catch_is_from_the_fishing_tables / stock_loot_open_water_catch_is_from_the_fishing_tables => open_water_catch_set();
    loot_closed_water_never_yields_treasure / stock_loot_closed_water_never_yields_treasure => closed_water_no_treasure();
    loot_luck_five_zeroes_the_junk_weight / stock_loot_luck_five_zeroes_the_junk_weight => luck_amp4_no_junk();
    loot_luck_of_the_sea_three_plus_luck_two_zeroes_junk / stock_loot_luck_of_the_sea_three_plus_luck_two_zeroes_junk => los3_plus_luck2_no_junk();
    loot_luck_85_open_water_every_catch_is_treasure / stock_loot_luck_85_open_water_every_catch_is_treasure => luck85_open_all_treasure();
    loot_luck_85_closed_water_retrieve_yields_nothing / stock_loot_luck_85_closed_water_retrieve_yields_nothing => luck85_closed_nothing();
}
