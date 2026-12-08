//! Tool/armor durability, item breaking, RepairItemRecipe, and special processing stations.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/item/ToolMaterial.java`: `durability` (`WOOD=59, STONE=131, COPPER=190,
//!   IRON=250, DIAMOND=1561, GOLD=32, NETHERITE=2031`); `applyToolProperties` sets
//!   `Tool(..., damagePerBlock=1)` and `Weapon(2, disableBlockingSeconds)`;
//!   `applySwordProperties` sets `Tool(..., damagePerBlock=2)` and `Weapon(1)`.
//! - `world/item/Item.java` `mineBlock`: hurts tool by `tool.damagePerBlock()` only
//!   when `state.getDestroySpeed(level, pos) != 0.0F`.
//! - `world/item/ItemStack.java` `hurtAndBreak` / `applyDamage` / `postHurtEnemy`:
//!   when `damage >= maxDamage`, `shrink(1)` + `onEquippedItemBroken` ->
//!   `broadcastEntityEvent(entityEventForEquipmentBreak(slot))` (`MAINHAND=47`,
//!   `HEAD=49`, `CHEST=50`, `LEGS=51`, `FEET=52`).
//! - `world/entity/LivingEntity.java` `doHurtEquipment`: `(int) Math.max(1.0F, damage / 4.0F)`
//!   per worn armor piece; `ArmorMaterials.java` + `ArmorType.java` (`LEATHER=5`,
//!   `HELMET=11` -> `55`).
//! - `world/item/crafting/RepairItemRecipe.java`: `remaining = r1 + r2 + max * 5 / 100`,
//!   `damage = max(max - remaining, 0)`.
//! - `world/inventory/{AnvilMenu,GrindstoneMenu,StonecutterMenu,SmithingMenu,BrewingStandMenu}.java`.
//! - `world/level/block/entity/BrewingStandBlockEntity.java`: `BREWING_TIME_SECONDS = 20`
//!   (`brewTime = 400` ticks at `speedMultiplier = 1.0F`), `VanillaBrewingProvider.java`.
use super::*;
use crate::vanilla_likeness::harness::packets::Component;

const TARGET_POS: [i32; 3] = [2, 64, 0];
const STAND_POS: [f64; 3] = [0.5, 64.0, 0.5];

fn slot_damage(c: &Client, slot: usize) -> Option<i32> {
    let st = c.st();
    let stack = st.inventory.get(slot)?;
    if stack.is_empty() {
        None
    } else {
        Some(stack.damage().unwrap_or(0))
    }
}

fn block_at(c: &Client, pos: [i32; 3]) -> i32 {
    c.st()
        .block(pos)
        .unwrap_or_else(|| panic!("chunk at {pos:?} not loaded"))
}

fn start_dig(c: &Client, pos: [i32; 3], seq: i32) {
    c.send(out::player_action(out::START_DESTROY_BLOCK, pos, 4, seq));
}

fn stop_dig(c: &Client, pos: [i32; 3], seq: i32) {
    c.send(out::player_action(out::STOP_DESTROY_BLOCK, pos, 4, seq));
}

async fn mine_block(s: &Server, c: &Client, block: &str, ticks: u64, seq_base: i32) {
    s.fixture_block(TARGET_POS, block, &[]).await;
    s.tick(1).await;
    start_dig(c, TARGET_POS, seq_base);
    s.settle().await;
    if ticks > 0 {
        s.tick(ticks).await;
    }
    stop_dig(c, TARGET_POS, seq_base + 1);
    s.settle().await;
    s.tick(1).await;
    assert_eq!(
        block_at(c, TARGET_POS),
        vanilla::default_state("air"),
        "precondition: {block} must break after {ticks} ticks"
    );
}

async fn open_station(
    s: &Server,
    c: &Client,
    block: &str,
    menu_name: &str,
    expected_len: usize,
) -> i32 {
    s.fixture_block(TARGET_POS, block, &[]).await;
    s.tick(1).await;
    c.send(out::use_item_on(
        0,
        TARGET_POS,
        4,
        [0.0, 0.5, 0.5],
        false,
        1,
    ));
    let want_menu = vanilla::menu(menu_name);
    s.until(c, 10, &format!("open {menu_name}"), |st| {
        st.window.is_some_and(|(_, m)| m == want_menu) && st.window_items.len() == expected_len
    })
    .await;
    c.st().window.expect("open window").0
}

async fn click_open_window(s: &Server, c: &Client, window: i32, slot: i16, button: i8, input: i32) {
    let (state, len) = {
        let st = c.st();
        (st.window_state, st.window_items.len())
    };
    let preds: Vec<(i16, Option<out::Predicted>)> =
        (0..len as i16).map(|i| (i, Some(bogus()))).collect();
    c.send(out::container_click(
        window,
        state,
        slot,
        button,
        input,
        &preds,
        Some(bogus()),
    ));
    s.tick(2).await;
}

fn rename_item_pkt(name: &str) -> Vec<u8> {
    Wr::packet(sb::RENAME_ITEM).string(name).finish()
}

fn button_click_pkt(window: i32, button: i32) -> Vec<u8> {
    Wr::packet(sb::CONTAINER_BUTTON_CLICK)
        .varint(window)
        .varint(button)
        .finish()
}

/// Kills `n` night-time zombies with Strength II + diamond_sword and walks onto orbs to gain XP.
async fn farm_zombie_xp(s: &Server, a: &Client, zombies: usize) {
    s.fixture_time(18_000, true).await;
    s.fixture_effect(a, "strength", 1, 2000).await;
    s.fixture_inventory(a, &[(36, "diamond_sword", 1)]).await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;
    let mark = a.mark();
    for _ in 0..zombies {
        let zid = s.fixture_mob("zombie", [2.5, 64.0, 0.5]).await;
        s.tick(2).await;
        for _ in 0..4 {
            let alive = a.st().entities.contains_key(&zid);
            if !alive {
                break;
            }
            a.send(out::attack(zid));
            s.tick(14).await;
        }
        s.tick(5).await;
    }
    a.send_all(vec![
        out::move_pos([2.5, 64.0, 0.5], true),
        out::client_tick_end(),
    ]);
    s.tick(15).await;
    a.send_all(vec![out::move_pos(STAND_POS, true), out::client_tick_end()]);
    s.tick(2).await;
    let ev = a.events_since(mark);
    let lvl = ev
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { level, .. } => Some(level),
            _ => None,
        })
        .unwrap_or(0);
    assert!(
        lvl >= 1,
        "expected XP level >= 1 from {zombies} zombies, got {lvl}"
    );
}

// ============================================================================
// 1. Tool mining wear & zero-hardness blocks & sword vs tool hit/mine wear
// ============================================================================

/// VANILLA: `ToolMaterial.applyToolProperties` sets `Tool(..., damagePerBlock = 1)`.
/// `Item.mineBlock` calls `hurtAndBreak(1, owner, MAINHAND)` when `destroySpeed != 0.0F`.
/// EXPECT: wooden/stone/iron/diamond pickaxe (on `stone`), axe (on `oak_log`),
/// and shovel (on `dirt`) each gain exactly `1` durability damage per broken block.
/// DETECTS: missing mining durability wear on any tier or tool class.
#[tokio::test(start_paused = true)]
async fn tool_mining_wear_one_per_hard_block_across_tiers() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Miner").await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;

    let cases = [
        ("wooden_pickaxe", "stone", 15u64),
        ("stone_pickaxe", "stone", 7),
        ("iron_pickaxe", "stone", 5),
        ("diamond_pickaxe", "stone", 3),
        ("wooden_axe", "oak_log", 20),
        ("stone_axe", "oak_log", 10),
        ("iron_axe", "oak_log", 6),
        ("diamond_axe", "oak_log", 5),
        ("wooden_shovel", "dirt", 5),
        ("stone_shovel", "dirt", 2),
        ("iron_shovel", "dirt", 1),
        ("diamond_shovel", "dirt", 1),
    ];

    for (i, &(tool, block, ticks)) in cases.iter().enumerate() {
        s.fixture_inventory(&a, &[(36, tool, 1)]).await;
        s.tick(1).await;
        mine_block(&s, &a, block, ticks, (i as i32) * 10 + 1).await;
        assert_eq!(
            slot_damage(&a, 36),
            Some(1),
            "{tool} breaking {block} must wear by 1"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `Item.mineBlock`: `if (!level.isClientSide() && state.getDestroySpeed(level, pos) != 0.0F && tool.damagePerBlock() > 0)`
/// -> blocks with `destroyTime == 0.0F` (`torch`, `oak_sapling`) cause `0` wear.
/// EXPECT: breaking `torch` and `oak_sapling` leaves `damage == 0` on
/// `diamond_pickaxe`, `iron_axe`, `wooden_shovel`, and `diamond_sword`.
/// DETECTS: wearing tools on zero-hardness instant-break blocks.
#[tokio::test(start_paused = true)]
async fn tool_mining_zero_wear_on_instant_zero_hardness_blocks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Forager").await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;

    let mut seq = 1;
    for tool in [
        "diamond_pickaxe",
        "iron_axe",
        "wooden_shovel",
        "diamond_sword",
    ] {
        for block in ["torch", "oak_sapling"] {
            s.fixture_inventory(&a, &[(36, tool, 1)]).await;
            s.fixture_block(TARGET_POS, block, &[]).await;
            s.tick(1).await;
            start_dig(&a, TARGET_POS, seq);
            seq += 1;
            s.tick(2).await;
            assert_eq!(
                block_at(&a, TARGET_POS),
                vanilla::default_state("air"),
                "{block} must instant-break"
            );
            assert_eq!(
                slot_damage(&a, 36),
                Some(0),
                "{tool} breaking {block} (hardness 0) must take 0 wear"
            );
        }
    }
    a.assert_healthy();
}

/// VANILLA: `ToolMaterial.applyToolProperties` sets `Weapon(2, ...)` while
/// `applySwordProperties` sets `Weapon(1)` (`ItemStack.postHurtEnemy`).
/// EXPECT: hitting a cow wears `wooden_pickaxe`, `iron_axe`, `diamond_shovel`
/// by `2`, and wears `wooden_sword`, `iron_sword`, `diamond_sword` by `1`.
/// DETECTS: tools wearing by 1 on combat hit or swords wearing by 2.
#[tokio::test(start_paused = true)]
async fn tool_entity_hit_wear_two_vs_sword_wear_one() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Herder").await;
    a.send_all(vec![
        out::move_pos_rot(STAND_POS, -90.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(1).await;

    for (tool, expected_wear) in [
        ("wooden_pickaxe", 2),
        ("iron_axe", 2),
        ("diamond_shovel", 2),
        ("wooden_sword", 1),
        ("iron_sword", 1),
        ("diamond_sword", 1),
    ] {
        s.fixture_inventory(&a, &[(36, tool, 1)]).await;
        s.tick(40).await;
        let cow = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
        s.tick(2).await;
        a.send(out::attack(cow));
        s.tick(2).await;
        assert_eq!(
            slot_damage(&a, 36),
            Some(expected_wear),
            "{tool} entity hit wear"
        );
    }
    a.assert_healthy();
}

/// VANILLA: `ToolMaterial.applySwordProperties` sets `Tool(..., 1.0F, 2, false)`
/// (`damagePerBlock = 2`).
/// EXPECT: breaking `dirt` (`hardness 0.5 > 0`) with `wooden_sword` or
/// `diamond_sword` wears the sword by `2`.
/// DETECTS: swords taking 1 wear (or 0 wear) when breaking hard blocks.
#[tokio::test(start_paused = true)]
async fn sword_breaking_hard_block_takes_two_wear() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Digger").await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;

    for (i, sword) in ["wooden_sword", "diamond_sword"].iter().enumerate() {
        s.fixture_inventory(&a, &[(36, sword, 1)]).await;
        s.tick(1).await;
        mine_block(&s, &a, "dirt", 10, (i as i32) * 5 + 1).await;
        assert_eq!(
            slot_damage(&a, 36),
            Some(2),
            "{sword} breaking dirt must take 2 wear"
        );
    }
    a.assert_healthy();
}

// ============================================================================
// 2. Armor wear & item breaking at max_damage
// ============================================================================

/// VANILLA: `LivingEntity.doHurtEquipment` applies `(int) max(1.0F, damage / 4.0F)`
/// per worn armor piece (pre-armor damage). `ArmorMaterials.LEATHER` (`5`) *
/// `ArmorType.HELMET` (`11`) = `55` max durability.
/// With `diamond_axe` (`+8.0` modifier + `1.0` base = `9.0`) + Strength II (`+6.0`)
/// = `15.0` crit (`22.5`), each hit deals `floor(22.5 / 4.0) = 5` durability to
/// `leather_helmet`. On hit 11 (`damage = 55 >= 55`), `ItemStack.applyDamage`
/// shrinks the stack to empty and calls `onEquippedItemBroken(..., HEAD)` -> `EntityEvent(49)`.
/// EXPECT: helmet wears by 5 per hit and breaks on hit 11 (slot 5 empty + EntityEvent 49).
/// DETECTS: wrong wear formula, armor surviving at/past max_damage, missing break event.
#[tokio::test(start_paused = true)]
async fn armor_wear_scales_and_breaks_at_max_damage() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Attacker").await;
    let b = s.join("Wearer").await;
    s.fixture_inventory(&a, &[(36, "diamond_axe", 1)]).await;
    s.fixture_inventory(&b, &[(5, "leather_helmet", 1)]).await;
    s.fixture_effect(&a, "strength", 1, 2000).await;
    s.fixture_effect(&b, "resistance", 3, 2000).await; // 80% post-armor reduction keeps B alive while armor sees pre-armor 22.5
    s.fixture_vitals(&a, 20.0, 17, 0.0, 0.0).await;
    s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
    for _ in 0..2 {
        a.send_all(vec![
            out::move_pos_rot(STAND_POS, -90.0, 0.0, true),
            out::client_tick_end(),
        ]);
        b.send_all(vec![
            out::move_pos_rot([2.5, 64.0, 0.5], 90.0, 0.0, true),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
    }
    s.tick(40).await;

    let mb = b.mark();
    for hit in 1..=11 {
        s.fixture_vitals(&b, 20.0, 17, 0.0, 0.0).await;
        // Crit jump: rise 1.0, fall 0.5, attack while falling.
        a.send_all(vec![
            out::move_pos_rot([0.5, 65.0, 0.5], -90.0, 0.0, false),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
        a.send_all(vec![
            out::move_pos_rot([0.5, 64.5, 0.5], -90.0, 0.0, false),
            out::client_tick_end(),
        ]);
        s.tick(1).await;
        a.send(out::attack(b.entity()));
        s.tick(2).await;
        a.send_all(vec![
            out::move_pos_rot(STAND_POS, -90.0, 0.0, true),
            out::client_tick_end(),
        ]);
        s.tick(20).await;

        if hit < 11 {
            assert_eq!(
                slot_damage(&b, 5),
                Some(hit * 5),
                "leather_helmet wear after hit {hit}"
            );
        }
    }

    assert_eq!(
        slot_damage(&b, 5),
        None,
        "leather_helmet must break and empty slot 5 at 55 wear"
    );
    let ev = b.events_since(mb);
    let bid = b.entity();
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 49 } if id == bid)),
        "expected EntityEvent(49) HEAD break on B:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ToolMaterial.GOLD` durability is `32`. Mining `32` `dirt` blocks
/// with `golden_shovel` increments damage `1..=31`, then on the 32nd block
/// breaks the tool (`slot 36` empty, `EntityEvent(player, 47)` MAINHAND break).
/// EXPECT: slot 36 has `damage == 31` after 31 blocks, then becomes empty on 32nd with EntityEvent 47.
/// DETECTS: tools surviving at 0 remaining durability or missing MAINHAND break event.
#[tokio::test(start_paused = true)]
async fn tool_breaks_at_max_damage_on_block_break() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Digger").await;
    s.fixture_inventory(&a, &[(36, "golden_shovel", 1)]).await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;

    for i in 1..=31 {
        mine_block(&s, &a, "dirt", 0, i * 2).await;
    }
    assert_eq!(slot_damage(&a, 36), Some(31), "after 31 dirt blocks");

    let m = a.mark();
    mine_block(&s, &a, "dirt", 0, 100).await;
    assert_eq!(
        slot_damage(&a, 36),
        None,
        "golden_shovel must break on 32nd block"
    );
    let ev = a.events_since(m);
    let me = a.entity();
    assert!(
        ev.iter()
            .any(|e| matches!(e.pkt, Cb::EntityEvent { id, event: 47 } if id == me)),
        "expected EntityEvent(47) MAINHAND break:\n{}",
        brief(&ev)
    );
    a.assert_healthy();
}

// ============================================================================
// 3. RepairItemRecipe in 2x2 inventory crafting grid
// ============================================================================

/// VANILLA: `RepairItemRecipe`: two damaged items of the same type (`max_damage = 32`
/// for `golden_shovel`) combine to `remaining = r1 + r2 + floor(max * 5 / 100)`,
/// `damage = max(max - remaining, 0)`.
/// With two shovels worn by `20` each (`r1 = 12, r2 = 12`, `floor(32 * 5 / 100) = 1`):
/// `remaining = 25` -> `damage = 7`.
/// EXPECT: result slot `0` shows `golden_shovel` with `damage == 7`; taking it consumes
/// both grid inputs.
/// DETECTS: missing RepairItemRecipe, missing 5% bonus, or lost durability math.
#[tokio::test(start_paused = true)]
async fn crafting_grid_repair_item_recipe_five_percent_bonus() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Tinker").await;
    s.fixture_inventory(&a, &[(36, "golden_shovel", 1), (37, "golden_shovel", 1)])
        .await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;

    // Wear shovel in hotbar 0 by 20 dirt breaks.
    for i in 1..=20 {
        mine_block(&s, &a, "dirt", 0, i * 2).await;
    }
    assert_eq!(slot_damage(&a, 36), Some(20));
    // Switch to hotbar 1 and wear second shovel by 20 dirt breaks.
    a.send(out::set_carried_item(1));
    s.tick(1).await;
    for i in 1..=20 {
        mine_block(&s, &a, "dirt", 0, 100 + i * 2).await;
    }
    assert_eq!(slot_damage(&a, 37), Some(20));

    // Place both in inventory 2x2 grid slots 1 and 2.
    click(&s, &a, 36, 0, PICKUP).await;
    click(&s, &a, 1, 0, PICKUP).await;
    click(&s, &a, 37, 0, PICKUP).await;
    click(&s, &a, 2, 0, PICKUP).await;

    let res = a.st().inventory[0].clone();
    assert_eq!(
        (res.name(), res.count, res.damage().unwrap_or(0)),
        ("golden_shovel", 1, 7),
        "RepairItemRecipe must yield damage 32 - (12 + 12 + 1) = 7: {}",
        res.show()
    );

    click(&s, &a, 0, 0, PICKUP).await;
    click(&s, &a, 36, 0, PICKUP).await;
    assert_eq!(slot_damage(&a, 36), Some(7));
    {
        let st = a.st();
        assert!(st.inventory[1].is_empty() && st.inventory[2].is_empty());
    }
    a.assert_healthy();
}

// ============================================================================
// 4. Special crafting/processing stations: Anvil, Grindstone, Stonecutter, Smithing, Brewing
// ============================================================================

/// VANILLA: `AnvilMenu` (`MenuType.ANVIL`): placing `diamond_sword` in `INPUT_SLOT` (0)
/// and sending `ServerboundRenameItemPacket("Excalibur")` sets `cost = 1`
/// (`ContainerData(0, 1)`) and adds `DataComponents.CUSTOM_NAME`. Taking `RESULT_SLOT` (2)
/// deducts `1` XP level.
/// EXPECT: result has `custom_name` containing `"Excalibur"`, cost data slot is `1`,
/// and XP level decreases by `1` on take.
/// DETECTS: Anvil menu unsupported, `RENAME_ITEM` ignored, missing XP deduction.
#[tokio::test(start_paused = true)]
async fn anvil_menu_renames_item_for_one_xp_level() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Smith").await;
    farm_zombie_xp(&s, &a, 2).await;
    let start_level = a
        .st()
        .events
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { level, .. } => Some(level),
            _ => None,
        })
        .unwrap_or(0);

    s.fixture_inventory(&a, &[(36, "diamond_sword", 1)]).await;
    s.tick(1).await;
    let win = open_station(&s, &a, "anvil", "anvil", 39).await;
    // Hotbar 0 in 39-slot AnvilMenu is slot 30.
    click_open_window(&s, &a, win, 30, 0, PICKUP).await;
    click_open_window(&s, &a, win, 0, 0, PICKUP).await;
    a.send(rename_item_pkt("Excalibur"));
    s.tick(3).await;

    let (cost, res) = {
        let st = a.st();
        (st.window_data.get(&0).copied(), st.window_items[2].clone())
    };
    assert_eq!(cost, Some(1), "anvil rename cost must be 1 XP level");
    assert_eq!(res.name(), "diamond_sword");
    let has_name = res
        .components
        .iter()
        .any(|(_, c)| matches!(c, Component::Text(t) if t.plain().contains("Excalibur")));
    assert!(
        has_name,
        "anvil result missing CUSTOM_NAME 'Excalibur': {}",
        res.show()
    );

    let m = a.mark();
    click_open_window(&s, &a, win, 2, 0, PICKUP).await;
    click_open_window(&s, &a, win, 30, 0, PICKUP).await;
    let ev = a.events_since(m);
    let end_level = ev
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { level, .. } => Some(level),
            _ => None,
        })
        .unwrap_or(start_level);
    assert_eq!(end_level, start_level - 1, "rename must cost 1 XP level");
    a.assert_healthy();
}

/// VANILLA: `AnvilMenu.createResult` item combine:
/// `remaining = (max - d1) + (max - d2) + max * 12 / 100`.
/// With two `golden_shovel`s (`max = 32`, `d1 = d2 = 20` -> `remaining = 12 + 12 + 3 = 27`),
/// `resultDamage = 32 - 27 = 5`, `price = 2` (`COST_REPAIR_SACRIFICE = 2`), XP cost = `2`.
/// EXPECT: result slot 2 shows `golden_shovel` with `damage == 5`, cost == `2`, and
/// taking consumes both inputs and deducts `2` XP levels.
/// DETECTS: Anvil item combine using 5% instead of 12% or skipping XP cost.
#[tokio::test(start_paused = true)]
async fn anvil_menu_combines_two_damaged_tools_with_twelve_percent_bonus() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Forger").await;
    farm_zombie_xp(&s, &a, 4).await; // 20 XP -> level 2
    let start_level = a
        .st()
        .events
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { level, .. } => Some(level),
            _ => None,
        })
        .unwrap_or(0);
    assert!(
        start_level >= 2,
        "precondition: need level >= 2, got {start_level}"
    );

    s.fixture_inventory(&a, &[(36, "golden_shovel", 1), (37, "golden_shovel", 1)])
        .await;
    s.tick(1).await;
    for i in 1..=20 {
        mine_block(&s, &a, "dirt", 0, i * 2).await;
    }
    a.send(out::set_carried_item(1));
    s.tick(1).await;
    for i in 1..=20 {
        mine_block(&s, &a, "dirt", 0, 100 + i * 2).await;
    }

    let win = open_station(&s, &a, "anvil", "anvil", 39).await;
    click_open_window(&s, &a, win, 30, 0, PICKUP).await;
    click_open_window(&s, &a, win, 0, 0, PICKUP).await;
    click_open_window(&s, &a, win, 31, 0, PICKUP).await;
    click_open_window(&s, &a, win, 1, 0, PICKUP).await;

    let (cost, res) = {
        let st = a.st();
        (st.window_data.get(&0).copied(), st.window_items[2].clone())
    };
    assert_eq!(cost, Some(2), "anvil combine sacrifice cost must be 2");
    assert_eq!(
        (res.name(), res.damage().unwrap_or(0)),
        ("golden_shovel", 5),
        "anvil combine must yield 32 - (12 + 12 + 3) = 5 damage: {}",
        res.show()
    );

    let m = a.mark();
    click_open_window(&s, &a, win, 2, 0, PICKUP).await;
    click_open_window(&s, &a, win, 30, 0, PICKUP).await;
    let ev = a.events_since(m);
    let end_level = ev
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { level, .. } => Some(level),
            _ => None,
        })
        .unwrap_or(start_level);
    assert_eq!(
        end_level,
        start_level - 2,
        "anvil combine must deduct 2 XP levels"
    );
    a.assert_healthy();
}

/// VANILLA: `GrindstoneMenu.mergeItems` (`MenuType.GRINDSTONE`):
/// `remaining = (max - d1) + (max - d2) + max * 5 / 100`.
/// Two `golden_shovel`s (`max = 32`, `d1 = d2 = 20`) -> `damage = 32 - (12 + 12 + 1) = 7`.
/// EXPECT: result slot `2` shows `golden_shovel` with `damage == 7`; taking empties inputs.
/// DETECTS: Grindstone menu unsupported or wrong repair bonus.
#[tokio::test(start_paused = true)]
async fn grindstone_menu_repairs_two_damaged_tools_with_five_percent_bonus() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Grinder").await;
    s.fixture_inventory(&a, &[(36, "golden_shovel", 1), (37, "golden_shovel", 1)])
        .await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;

    for i in 1..=20 {
        mine_block(&s, &a, "dirt", 0, i * 2).await;
    }
    a.send(out::set_carried_item(1));
    s.tick(1).await;
    for i in 1..=20 {
        mine_block(&s, &a, "dirt", 0, 100 + i * 2).await;
    }

    let win = open_station(&s, &a, "grindstone", "grindstone", 39).await;
    click_open_window(&s, &a, win, 30, 0, PICKUP).await;
    click_open_window(&s, &a, win, 0, 0, PICKUP).await;
    click_open_window(&s, &a, win, 31, 0, PICKUP).await;
    click_open_window(&s, &a, win, 1, 0, PICKUP).await;

    let res = a.st().window_items[2].clone();
    assert_eq!(
        (res.name(), res.damage().unwrap_or(0)),
        ("golden_shovel", 7),
        "grindstone repair must yield damage 7: {}",
        res.show()
    );

    click_open_window(&s, &a, win, 2, 0, PICKUP).await;
    click_open_window(&s, &a, win, 30, 0, PICKUP).await;
    let st = a.st();
    assert!(st.window_items[0].is_empty() && st.window_items[1].is_empty());
    assert_eq!(
        (
            st.window_items[30].name(),
            st.window_items[30].damage().unwrap_or(0)
        ),
        ("golden_shovel", 7)
    );
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `StonecutterMenu` (`MenuType.STONECUTTER`): 38 slots (`INPUT = 0`, `RESULT = 1`).
/// Clicking a recipe index via `ServerboundContainerButtonClickPacket` selects it;
/// taking `RESULT` consumes `1` input (`stone_bricks_from_stone_stonecutting.json` -> `1`
/// `stone_bricks`; `stone_slab_from_stone_stonecutting.json` -> `2` `stone_slab`).
/// EXPECT: selecting and taking yields `1x stone_bricks` and `2x stone_slab`, consuming `2` `stone`.
/// DETECTS: Stonecutter menu unsupported, recipe button ignored, wrong slab output count.
#[tokio::test(start_paused = true)]
async fn stonecutter_menu_cuts_stone_to_bricks_and_two_slabs() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Mason").await;
    s.fixture_inventory(&a, &[(36, "stone", 2)]).await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;

    let win = open_station(&s, &a, "stonecutter", "stonecutter", 38).await;
    // Hotbar 0 in 38-slot StonecutterMenu is slot 29.
    click_open_window(&s, &a, win, 29, 0, PICKUP).await;
    click_open_window(&s, &a, win, 0, 0, PICKUP).await;

    let mut found_bricks = false;
    for btn in 0..16 {
        a.send(button_click_pkt(win, btn));
        s.tick(2).await;
        let r = a.st().window_items[1].clone();
        if r.name() == "stone_bricks" && r.count == 1 {
            found_bricks = true;
            break;
        }
    }
    assert!(
        found_bricks,
        "stonecutter must offer stone -> 1 stone_bricks"
    );
    click_open_window(&s, &a, win, 1, 0, PICKUP).await;
    click_open_window(&s, &a, win, 29, 0, PICKUP).await;

    let mut found_slabs = false;
    for btn in 0..16 {
        a.send(button_click_pkt(win, btn));
        s.tick(2).await;
        let r = a.st().window_items[1].clone();
        if r.name() == "stone_slab" && r.count == 2 {
            found_slabs = true;
            break;
        }
    }
    assert!(found_slabs, "stonecutter must offer stone -> 2 stone_slab");
    click_open_window(&s, &a, win, 1, 0, PICKUP).await;
    click_open_window(&s, &a, win, 30, 0, PICKUP).await;

    let st = a.st();
    assert!(st.window_items[0].is_empty(), "all 2 input stone consumed");
    assert_eq!(
        (st.window_items[29].name(), st.window_items[29].count),
        ("stone_bricks", 1)
    );
    assert_eq!(
        (st.window_items[30].name(), st.window_items[30].count),
        ("stone_slab", 2)
    );
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `SmithingMenu` (`MenuType.SMITHING`, 40 slots: `TEMPLATE=0, BASE=1,
/// ADDITIONAL=2, RESULT=3`) + `netherite_sword_smithing.json` ->
/// `TransmuteRecipe.createWithOriginalComponents` upgrades `diamond_sword` ->
/// `netherite_sword` while preserving `minecraft:damage` (`1`).
/// EXPECT: `netherite_sword` in result slot 3 carries `damage == 1`; taking consumes 1 of each input.
/// DETECTS: Smithing menu unsupported or stripping damage component on upgrade.
#[tokio::test(start_paused = true)]
async fn smithing_table_upgrades_diamond_sword_preserving_damage() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Blacksmith").await;
    s.fixture_inventory(
        &a,
        &[
            (36, "diamond_sword", 1),
            (37, "netherite_upgrade_smithing_template", 1),
            (38, "netherite_ingot", 1),
        ],
    )
    .await;
    a.send_all(vec![
        out::move_pos_rot(STAND_POS, -90.0, 0.0, true),
        out::client_tick_end(),
    ]);
    s.tick(40).await;

    // Wear diamond_sword by 1 via entity hit.
    let cow = s.fixture_mob("cow", [2.5, 64.0, 0.5]).await;
    s.tick(2).await;
    a.send(out::attack(cow));
    s.tick(2).await;
    assert_eq!(slot_damage(&a, 36), Some(1));

    let win = open_station(&s, &a, "smithing_table", "smithing", 40).await;
    // Hotbar 0..2 in 40-slot SmithingMenu are slots 31..33.
    click_open_window(&s, &a, win, 32, 0, PICKUP).await;
    click_open_window(&s, &a, win, 0, 0, PICKUP).await;
    click_open_window(&s, &a, win, 31, 0, PICKUP).await;
    click_open_window(&s, &a, win, 1, 0, PICKUP).await;
    click_open_window(&s, &a, win, 33, 0, PICKUP).await;
    click_open_window(&s, &a, win, 2, 0, PICKUP).await;

    let res = a.st().window_items[3].clone();
    assert_eq!(
        (res.name(), res.count, res.damage().unwrap_or(0)),
        ("netherite_sword", 1, 1),
        "smithing must produce netherite_sword preserving damage=1: {}",
        res.show()
    );

    click_open_window(&s, &a, win, 3, 0, PICKUP).await;
    click_open_window(&s, &a, win, 31, 0, PICKUP).await;
    let st = a.st();
    assert!(
        st.window_items[0].is_empty()
            && st.window_items[1].is_empty()
            && st.window_items[2].is_empty()
    );
    assert_eq!(
        (
            st.window_items[31].name(),
            st.window_items[31].damage().unwrap_or(0)
        ),
        ("netherite_sword", 1)
    );
    drop(st);
    a.assert_healthy();
}

/// VANILLA: `BrewingStandMenu` (`MenuType.BREWING_STAND`, 41 slots: bottles `0..=2`,
/// ingredient `3`, fuel `4`, hotbar `32..=40`).
/// `BrewingStandBlockEntity`: `BREWING_TIME_SECONDS = 20` (`brewTime = 400` ticks).
/// `VanillaBrewingProvider`: `water` + `nether_wart` -> `awkward`; `awkward` + `sugar` -> `swiftness`.
/// EXPECT: fuel (`blaze_powder`) sets fuel to 20 -> 19, `DATA_BREW_TIME` starts at `400`,
/// not finished at `399` ticks, finishes at `400` ticks into `awkward`, then second
/// `400`-tick brew with `sugar` yields `swiftness`.
/// DETECTS: BrewingStand unsupported, wrong brew duration, missing potion_contents transformation.
#[tokio::test(start_paused = true)]
async fn brewing_stand_brews_water_to_awkward_to_swiftness_in_400_ticks() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let a = s.join("Brewer").await;
    s.fixture_inventory(
        &a,
        &[
            (36, "potion", 1), // potion_kind 0 = minecraft:water
            (37, "nether_wart", 1),
            (38, "sugar", 1),
            (39, "blaze_powder", 1),
        ],
    )
    .await;
    a.move_to(STAND_POS, true);
    s.tick(1).await;

    let win = open_station(&s, &a, "brewing_stand", "brewing_stand", 41).await;
    // Hotbar 0..3 in 41-slot BrewingStandMenu are slots 32..35.
    click_open_window(&s, &a, win, 35, 0, PICKUP).await;
    click_open_window(&s, &a, win, 4, 0, PICKUP).await; // blaze_powder -> fuel slot 4
    click_open_window(&s, &a, win, 32, 0, PICKUP).await;
    click_open_window(&s, &a, win, 0, 0, PICKUP).await; // water bottle -> bottle slot 0
    click_open_window(&s, &a, win, 33, 0, PICKUP).await;
    click_open_window(&s, &a, win, 3, 0, PICKUP).await; // nether_wart -> ingredient slot 3

    // Advance 398 ticks (total 399 since start): still brewing awkward, not yet finished.
    s.tick(397).await;
    let awkward_id = vanilla::POTIONS
        .iter()
        .position(|p| *p == "awkward")
        .unwrap() as i32;
    let swiftness_id = vanilla::POTIONS
        .iter()
        .position(|p| *p == "swiftness")
        .unwrap() as i32;

    let early_potion = a.st().window_items[0].clone();
    let early_is_awkward = early_potion
        .components
        .iter()
        .any(|(_, c)| matches!(c, Component::Potion { potion: Some(p), .. } if *p == awkward_id));
    assert!(
        !early_is_awkward,
        "brew must not finish before 400 ticks: {}",
        early_potion.show()
    );

    s.tick(5).await;
    let mid_potion = a.st().window_items[0].clone();
    let is_awkward = mid_potion
        .components
        .iter()
        .any(|(_, c)| matches!(c, Component::Potion { potion: Some(p), .. } if *p == awkward_id));
    assert!(
        is_awkward,
        "water + nether_wart must brew awkward after 400 ticks: {}",
        mid_potion.show()
    );

    // Step 2: awkward + sugar -> swiftness (400 ticks).
    click_open_window(&s, &a, win, 34, 0, PICKUP).await;
    click_open_window(&s, &a, win, 3, 0, PICKUP).await;
    s.tick(402).await;
    let final_potion = a.st().window_items[0].clone();
    let is_swiftness = final_potion
        .components
        .iter()
        .any(|(_, c)| matches!(c, Component::Potion { potion: Some(p), .. } if *p == swiftness_id));
    assert!(
        is_swiftness,
        "awkward + sugar must brew swiftness after 400 ticks: {}",
        final_potion.show()
    );
    a.assert_healthy();
}
