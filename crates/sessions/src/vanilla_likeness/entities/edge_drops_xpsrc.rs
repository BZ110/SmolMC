//! Experience sources end to end: the orb value split
//! (`getExperienceValue` buckets) through a furnace's stored recipes, real
//! smelting, breeding, and block mining with and without Silk Touch or the
//! correct tool (Awaiting validation).
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `world/entity/ExperienceOrb.java` `awardWithDirection` 210-220: while
//!   amount > 0, spawn one orb of `getExperienceValue(amount)` (357-359:
//!   largest of 2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, else 1) unless
//!   `tryMergeToExisting` (222-238) adds it to an orb of the same value whose
//!   `(id - nextInt(40)) % 40 == 0` (a 1-in-40 random merge, only possible
//!   for a value already spawned). The 4-arg constructor keeps the position
//!   when `roughly` is zero and nothing collides (52-73).
//! - `world/level/block/entity/AbstractFurnaceBlockEntity.java`:
//!   `recipesUsed` is NBT `RecipesUsed` (145, 157); `preRemoveSideEffects`
//!   452-460 awards at `Vec3.atCenterOf(pos)`; `awardUsedRecipesAndPopExperience`
//!   397-410 at `player.position()` when a player takes the result
//!   (`world/inventory/FurnaceResultSlot.java` `onQuickCraft` 40-43 →
//!   `checkTakeAchievements` 46-58); `createExperience` 428-437:
//!   `floor(amount * xp)` plus a random extra point only for a fraction.
//!   `data/minecraft/recipe/gold_ingot_from_smelting_gold_ore.json` and
//!   `..._raw_gold.json`: experience 1.0, cookingtime 200.
//! - `server/commands/SetBlockCommand.java` 46-79: `destroy` mode calls
//!   `level.destroyBlock` (flags 3: block-entity side effects run,
//!   `LevelChunk.setBlockState` 326-334), `replace` uses flag 256 (none).
//! - `world/entity/animal/Animal.java` `finalizeSpawnChildFromBreeding`
//!   238-239: with `mob_drops`, one orb of `nextInt(7) + 1` at the parent's
//!   position (no split).
//! - `world/level/block/Block.java` `tryDropExperience` 608-615 /
//!   `popExperience` 433-438 (needs `block_drops`, orbs at the block
//!   centre); `DropExperienceBlock.spawnAfterBreak` 20-26;
//!   `world/level/block/Blocks.java`: `DIAMOND_ORE` UniformInt(3, 7),
//!   requires the correct tool; `SCULK` (`SculkBlock` 21) ConstantInt(1),
//!   strength 0.2. `data/minecraft/enchantment/silk_touch.json`:
//!   `block_experience` set 0. `server/level/ServerPlayerGameMode.java`
//!   drops (and XP) only with `hasCorrectToolForDrops`; a netherite hoe
//!   (speed 9, `#mineable/hoe` has sculk) breaks sculk instantly
//!   (9 / 0.2 / 30 >= 1).
use super::edge_drops_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Client, Event, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const OP: &str = "XpSrcOp";

async fn rig(b: &Backend) -> Client {
    let a = op_player(b, OP, SPAWN).await;
    b.freeze().await;
    a
}

fn orb_kind() -> i32 {
    vanilla::entity_type("experience_orb")
}

/// Orbs added in `ev`: (tick, id, position, value) in arrival order.
fn orbs(ev: &[Event]) -> Vec<(u64, i32, [f64; 3], i32)> {
    added(ev, orb_kind())
        .into_iter()
        .map(|(t, id, p, _)| {
            let v = orb_value(ev, id)
                .unwrap_or_else(|| panic!("orb {id}: no DATA_VALUE in its pairing data"));
            (t, id, p, v)
        })
        .collect()
}

/// The split invariant that holds for every seed: values in spawn order
/// are `split(amount)` with some repeated values possibly absorbed by an
/// earlier equal orb (each distinct value still present, never more often
/// than in the split, order non-increasing).
fn check_split(values: &[i32], amount: i32) -> Result<(), String> {
    let want = split(amount);
    if values.windows(2).any(|w| w[0] < w[1]) {
        return Err(format!(
            "orb values {values:?} not in award order (vanilla {want:?})"
        ));
    }
    let mut distinct = want.clone();
    distinct.dedup();
    for v in distinct {
        let got = values.iter().filter(|x| **x == v).count();
        let max = want.iter().filter(|x| **x == v).count();
        if got == 0 || got > max {
            return Err(format!(
                "orb values {values:?}: value {v} seen {got} times, vanilla 1..={max} ({want:?})"
            ));
        }
    }
    if values.iter().any(|v| !want.contains(v)) {
        return Err(format!(
            "orb values {values:?} outside vanilla split {want:?}"
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Furnace: value split
// ---------------------------------------------------------------------------

const FURNACE: [i32; 3] = [2, 64, 0];

/// One furnace row: store `amount` uses of a 1.0-XP recipe, destroy the
/// furnace, check the orbs and the collected total. Returns an error text
/// instead of panicking so the stock witness can report every row.
async fn furnace_row(b: &Backend, a: &Client, amount: i32) -> Result<(), String> {
    let before = last_xp(&a.events_since(0)).map_or(0, |x| x.2);
    cmd(
        b,
        a,
        &format!(
            "setblock {} {} {} minecraft:furnace{{RecipesUsed:{{\"minecraft:gold_ingot_from_smelting_gold_ore\":{amount}}}}}",
            FURNACE[0], FURNACE[1], FURNACE[2]
        ),
        "commands.setblock.success",
    )
    .await;
    let m = a.mark();
    cmd(
        b,
        a,
        &format!(
            "setblock {} {} {} minecraft:air destroy",
            FURNACE[0], FURNACE[1], FURNACE[2]
        ),
        "commands.setblock.success",
    )
    .await;
    let ev = a.events_since(m);
    let got = orbs(&ev);
    let centre = [2.5, 64.5, 0.5];
    if let Some(o) = got.iter().find(|o| o.2 != centre) {
        return Err(format!(
            "amount {amount}: orb {} at {:?}, vanilla the block centre {centre:?}",
            o.1, o.2
        ));
    }
    if got.iter().any(|o| o.0 != got[0].0) {
        return Err(format!(
            "amount {amount}: orbs paired over several ticks {got:?}"
        ));
    }
    let values: Vec<i32> = got.iter().map(|o| o.3).collect();
    check_split(&values, amount).map_err(|e| format!("amount {amount}: {e}"))?;
    let ids: Vec<i32> = got.iter().map(|o| o.1).collect();
    let ev = wait(b, a, m, 300, "every orb collected", |ev| {
        ids.iter().all(|id| removed_at(ev, *id).is_some())
            && last_xp(ev).is_some_and(|x| x.2 == before + amount)
    })
    .await;
    let total = last_xp(&ev).map_or(0, |x| x.2) - before;
    if total != amount {
        return Err(format!("amount {amount}: collected {total} XP"));
    }
    Ok(())
}

/// VANILLA: module docs (furnace `preRemoveSideEffects`, `createExperience`,
///   `awardWithDirection`).
/// SETUP: a furnace holding `RecipesUsed` = `amount` uses of
///   gold_ingot_from_smelting_gold_ore (1.0 XP each) at (2, 64, 0),
///   removed with `/setblock ... air destroy`; the player stands 1.5
///   blocks away.
/// EXPECT: orbs paired in one tick at the block centre (2.5, 64.5, 0.5)
///   whose values follow `getExperienceValue` (amount b → one orb of b for
///   every bucket b; b - 1 → the next lower split; 4925 → all 11 buckets),
///   and the player's total grows by exactly `amount`.
/// DETECTS: wrong bucket thresholds, one orb per point, a single orb for
///   the whole amount, lost or duplicated XP, orbs at the block corner.
async fn furnace_split(b: &Backend, amount: i32) {
    let a = rig(b).await;
    place(b, &a, OP, [0.5, 64.0, 0.5]).await;
    if let Err(e) = furnace_row(b, &a, amount).await {
        panic!("{e}");
    }
    a.assert_healthy();
}

const SPLIT_ROWS: [i32; 22] = [
    1, 2, 3, 6, 7, 16, 17, 36, 37, 72, 73, 148, 149, 306, 307, 616, 617, 1236, 1237, 2476, 2477,
    4925,
];

macro_rules! split_rows {
    ($($name:ident = $amount:literal;)*) => {$(
        #[tokio::test(start_paused = true)]
        async fn $name() {
            let b = Backend::smolmc(Spec::survival()).await;
            furnace_split(&b, $amount).await;
        }
    )*};
}
split_rows! {
    furnace_xp_1_is_one_orb_of_1 = 1;
    furnace_xp_2_is_two_orbs_of_1 = 2;
    furnace_xp_3_is_one_orb_of_3 = 3;
    furnace_xp_6_is_two_orbs_of_3 = 6;
    furnace_xp_7_is_one_orb_of_7 = 7;
    furnace_xp_16_splits_below_17 = 16;
    furnace_xp_17_is_one_orb_of_17 = 17;
    furnace_xp_36_splits_below_37 = 36;
    furnace_xp_37_is_one_orb_of_37 = 37;
    furnace_xp_72_splits_below_73 = 72;
    furnace_xp_73_is_one_orb_of_73 = 73;
    furnace_xp_148_splits_below_149 = 148;
    furnace_xp_149_is_one_orb_of_149 = 149;
    furnace_xp_306_splits_below_307 = 306;
    furnace_xp_307_is_one_orb_of_307 = 307;
    furnace_xp_616_splits_below_617 = 616;
    furnace_xp_617_is_one_orb_of_617 = 617;
    furnace_xp_1236_splits_below_1237 = 1236;
    furnace_xp_1237_is_one_orb_of_1237 = 1237;
    furnace_xp_2476_splits_below_2477 = 2476;
    furnace_xp_2477_is_one_orb_of_2477 = 2477;
    furnace_xp_4925_spawns_every_bucket_once = 4925;
}

/// Stock witness for every `split_rows!` case on one server (rows run in
/// sequence; each reports individually).
#[tokio::test]
#[ignore = "requires stock vanilla 26.3"]
async fn stock_furnace_xp_split_all_rows() {
    let b = Backend::stock("smolmc-flat").await;
    let a = rig(&b).await;
    place(&b, &a, OP, [0.5, 64.0, 0.5]).await;
    let mut bad = Vec::new();
    for amount in SPLIT_ROWS {
        if let Err(e) = furnace_row(&b, &a, amount).await {
            bad.push(e);
        }
    }
    assert!(bad.is_empty(), "failing rows: {bad:#?}");
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Real smelting
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`FurnaceResultSlot.onQuickCraft` → award at the
///   player's position; raw gold 1.0 XP, 200 ticks each).
/// SETUP: a north-facing furnace at (0, 64, 2) opened with UseItemOn; 3
///   raw gold and 1 coal shift-clicked in (`AbstractFurnaceMenu
///   .quickMoveStack`: smeltable → slot 0, fuel → slot 1); 610 ticks; the
///   result (slot 2) shift-clicked out.
/// EXPECT: result slot holds gold_ingot x3 before the take; one orb of
///   value 3 is paired at the player's position (0.5, 64, 0.5); the player
///   collects it (TakeItemEntity amount 1) and SetExperience reads
///   (3/7, 0, 3).
/// DETECTS: no XP for smelting, XP at the furnace instead of the player,
///   XP per take instead of per smelted item, a split of 3 into 1+1+1.
async fn smelting(b: &Backend) {
    let a = rig(b).await;
    cmd(
        b,
        &a,
        "setblock 0 64 2 minecraft:furnace[facing=north]",
        "commands.setblock.success",
    )
    .await;
    inventory(b, &a, OP, &[(0, "raw_gold", 3), (1, "coal", 1)]).await;
    let m = a.mark();
    a.send(out::use_item_on(
        0,
        [0, 64, 2],
        2,
        [0.5, 0.5, 0.0],
        false,
        1,
    ));
    let ev = wait(b, &a, m, 5, "furnace menu", |ev| {
        ev.iter().any(|e| matches!(e.pkt, Cb::OpenScreen { .. }))
    })
    .await;
    let window = ev
        .iter()
        .find_map(|e| match e.pkt {
            Cb::OpenScreen { window, .. } => Some(window),
            _ => None,
        })
        .unwrap();
    b.quiet().await;
    for s in [30i16, 31] {
        let state = a.st().window_state;
        a.send(out::container_click(
            window,
            state,
            s,
            0,
            out::QUICK_MOVE,
            &[],
            None,
        ));
        b.quiet().await;
    }
    b.tick_bulk(610).await;
    b.quiet().await;
    let res = a.st().window_items.get(2).cloned().unwrap_or_default();
    assert_eq!(
        (res.name(), res.count),
        ("gold_ingot", 3),
        "PRECONDITION: furnace result after 610 ticks"
    );
    let m2 = a.mark();
    let state = a.st().window_state;
    a.send(out::container_click(
        window,
        state,
        2,
        0,
        out::QUICK_MOVE,
        &[],
        None,
    ));
    let ev = wait(b, &a, m2, 10, "orb collected", |ev| {
        last_xp(ev).is_some_and(|x| x.2 == 3)
    })
    .await;
    let got = orbs(&ev);
    assert_eq!(
        got.iter().map(|o| (o.2, o.3)).collect::<Vec<_>>(),
        vec![(SPAWN, 3)],
        "orbs (position, value) from taking 3 smelted gold ingots:\n{}",
        fmt_events(&ev)
    );
    let me = a.st().entity;
    assert_eq!(
        takes_of(&ev, got[0].1)
            .iter()
            .map(|t| (t.2, t.3))
            .collect::<Vec<_>>(),
        vec![(me, 1)]
    );
    assert_eq!(last_xp(&ev), Some((3.0 / 7.0, 0, 3)), "SetExperience");
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Breeding
// ---------------------------------------------------------------------------

/// VANILLA: module docs (`finalizeSpawnChildFromBreeding`).
/// SETUP: two AI cows in a 2 x 1 pen (x 0..1, z 3, walls two high), fed
///   one wheat each by the player at (0.5, 64, 0.5) (interaction reach 3,
///   no line-of-sight check); `mob_drops` set to `mob_drops`.
/// EXPECT: a baby cow is paired within 400 ticks; with mob_drops true
///   exactly one orb is paired by 5 ticks after it, value in 1..=7, at
///   y 64 inside the pen; with mob_drops false no orb.
/// DETECTS: no breeding XP, a split or several orbs, XP ignoring the
///   mob_drops rule.
async fn breeding(b: &Backend, mob_drops: bool) {
    let a = rig(b).await;
    for y in [64, 65] {
        for p in [
            [0, y, 2],
            [1, y, 2],
            [0, y, 4],
            [1, y, 4],
            [-1, y, 3],
            [2, y, 3],
        ] {
            b.set_block(p, "stone", &[]).await;
        }
    }
    if !mob_drops {
        cmd(b, &a, "gamerule mob_drops false", "commands.gamerule.set").await;
    }
    inventory(b, &a, OP, &[(0, "wheat", 2)]).await;
    let cow = vanilla::entity_type("cow");
    let m = a.mark();
    let (_, c1, _, _) = summon(b, &a, "cow", [0.5, 64.0, 3.5], "{}").await;
    let (_, c2, _, _) = summon(b, &a, "cow", [1.5, 64.0, 3.5], "{}").await;
    for c in [c1, c2] {
        a.send(out::interact(c, 0, [0.0, 0.7, 0.0], false));
        b.quiet().await;
    }
    let mut found = None;
    for _ in 0..20 {
        b.tick_bulk(20).await;
        let ev = a.events_since(m);
        if added(&ev, cow).iter().any(|x| x.1 != c1 && x.1 != c2) {
            found = Some(ev);
            break;
        }
    }
    let ev = found.unwrap_or_else(|| {
        panic!(
            "no baby cow within 400 ticks of feeding two cows:\n{}",
            fmt_events(&a.events_since(m)[a.events_since(m).len().saturating_sub(40)..])
        )
    });
    let _ = ev;
    step(b, 5).await;
    let ev = a.events_since(m);
    let got = orbs(&ev);
    if mob_drops {
        assert_eq!(got.len(), 1, "breeding orbs:\n{}", fmt_events(&ev));
        let (_, _, p, v) = got[0];
        assert!(
            (1..=7).contains(&v),
            "breeding orb value {v}: vanilla 1..=7"
        );
        assert!(
            p[1] == 64.0 && (0.0..=2.0).contains(&p[0]) && (3.0..=4.0).contains(&p[2]),
            "breeding orb at {p:?}: vanilla a parent's position in the pen"
        );
    } else {
        assert!(
            got.is_empty(),
            "mob_drops false: breeding spawned orbs {got:?}"
        );
    }
    a.assert_healthy();
}

// ---------------------------------------------------------------------------
// Mining
// ---------------------------------------------------------------------------

const ORE: [i32; 3] = [2, 64, 0];

/// VANILLA: module docs (`tryDropExperience`, `popExperience`, silk touch,
///   correct tool, block_drops). The measured amount is the player's total
///   XP GAIN DELTA, not the absolute total: a netherite tool also grants the
///   `obtain_netherite_hoe` advancement, whose 100-XP reward
///   (`data/minecraft/advancement/husbandry/obtain_netherite_hoe.json`
///   `rewards.experience`, fired synchronously by
///   `advancements/triggers/InventoryChangeTrigger.java` through
///   `server/level/ServerPlayer.java:383` `slotChanged`) lands in the same
///   connection while the tool is handed out, so on stock the absolute total
///   is reward + drop.
/// SETUP: `block` at (2, 64, 0); the player at (0.5, 64, 0.5) holds `tool`
///   (an item argument); optional `gamerule block_drops false`; START_DESTROY,
///   then (unless instant) STOP_DESTROY after `wait_ticks` ticks.
/// EXPECT: the block becomes air; `xp = Some((lo, hi))` → orbs paired at
///   the block centre (2.5, 64.5, 0.5) whose values follow the split of the
///   XP total the player gains from the break (delta over the setup
///   baseline, which lies in lo..=hi); `None` → no orb within 10
///   ticks of the break.
/// DETECTS: no mining XP, XP with Silk Touch, XP with the wrong tool or
///   with block drops off, orbs at the block corner, unsplit ore XP.
async fn mining(
    b: &Backend,
    block: &str,
    tool: &str,
    rule_off: bool,
    wait_ticks: u64,
    xp: Option<(i32, i32)>,
) {
    let a = rig(b).await;
    if rule_off {
        cmd(b, &a, "gamerule block_drops false", "commands.gamerule.set").await;
    }
    inventory(b, &a, OP, &[(0, tool, 1)]).await;
    // Baseline before the action (same pattern as `furnace_row`): the tool
    // grant above fires `obtain_netherite_hoe` (rewards.experience = 100)
    // synchronously during the `/item replace` tick — before the command
    // reply `inventory()` awaits — so the client total already carries the
    // reward when the block is mined.
    let before = last_xp(&a.events_since(0)).map_or(0, |x| x.2);
    b.set_block(ORE, block, &[]).await;
    let air = vanilla::default_state("air");
    let m = a.mark();
    a.send(out::player_action(out::START_DESTROY_BLOCK, ORE, 1, 1));
    b.quiet().await;
    if wait_ticks > 0 {
        b.tick_bulk(wait_ticks).await;
        a.send(out::player_action(out::STOP_DESTROY_BLOCK, ORE, 1, 2));
        b.quiet().await;
    }
    let ev = wait(b, &a, m, 5, "block broken", |ev| {
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::BlockUpdate { pos, state } if pos == ORE && state == air))
    })
    .await;
    let _ = ev;
    step(b, 10).await;
    let ev = a.events_since(m);
    let got = orbs(&ev);
    match xp {
        None => assert!(got.is_empty(), "no XP expected, orbs {got:?}"),
        Some((lo, hi)) => {
            assert!(
                !got.is_empty(),
                "no orb from mining {block}:\n{}",
                fmt_events(&ev)
            );
            for o in &got {
                assert_eq!(o.2, [2.5, 64.5, 0.5], "orb {} position (block centre)", o.1);
            }
            let ids: Vec<i32> = got.iter().map(|o| o.1).collect();
            let ev = wait(b, &a, m, 60, "orbs collected", |ev| {
                ids.iter().all(|id| removed_at(ev, *id).is_some())
                    && last_xp(ev).is_some_and(|x| (lo..=hi).contains(&(x.2 - before)))
            })
            .await;
            let total = last_xp(&ev).map_or(0, |x| x.2) - before;
            assert!(
                (lo..=hi).contains(&total),
                "mining {block} gave {total} XP, vanilla {lo}..={hi}"
            );
            let values: Vec<i32> = got.iter().map(|o| o.3).collect();
            check_split(&values, total).unwrap_or_else(|e| panic!("{e}"));
        }
    }
    a.assert_healthy();
}

dual! {
    smelting_three_raw_gold_awards_one_orb_of_3_at_player / stock_smelting_three_raw_gold_awards_one_orb_of_3_at_player => smelting();
    breeding_cows_spawns_one_orb_of_1_to_7 / stock_breeding_cows_spawns_one_orb_of_1_to_7 => breeding(true);
    breeding_with_mob_drops_off_spawns_no_orb / stock_breeding_with_mob_drops_off_spawns_no_orb => breeding(false);
    sculk_mined_with_hoe_drops_one_xp_at_block_centre / stock_sculk_mined_with_hoe_drops_one_xp_at_block_centre => mining("sculk", "netherite_hoe", false, 0, Some((1, 1)));
    sculk_mined_with_silk_touch_drops_no_xp / stock_sculk_mined_with_silk_touch_drops_no_xp => mining("sculk", "netherite_hoe[enchantments={silk_touch:1}]", false, 0, None);
    sculk_mined_with_block_drops_off_drops_no_xp / stock_sculk_mined_with_block_drops_off_drops_no_xp => mining("sculk", "netherite_hoe", true, 0, None);
    diamond_ore_mined_with_iron_pickaxe_drops_3_to_7_xp / stock_diamond_ore_mined_with_iron_pickaxe_drops_3_to_7_xp => mining("diamond_ore", "iron_pickaxe", false, 20, Some((3, 7)));
    diamond_ore_mined_with_stone_pickaxe_drops_no_xp / stock_diamond_ore_mined_with_stone_pickaxe_drops_no_xp => mining("diamond_ore", "stone_pickaxe", false, 60, None);
}

#[test]
fn edge_drops_xpsrc_split_check() {
    assert!(check_split(&[3, 1, 1], 5).is_ok());
    assert!(check_split(&[3, 1], 5).is_ok());
    assert!(check_split(&[1, 3, 1], 5).is_err());
    assert!(check_split(&[1, 1, 1, 1, 1], 5).is_err());
    assert!(check_split(&[2477, 1237, 617, 307, 149, 73, 37, 17, 7, 3, 1], 4925).is_ok());
}
