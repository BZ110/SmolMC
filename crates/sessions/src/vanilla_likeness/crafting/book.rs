//! Vanilla Recipe Book, `LIMITED_CRAFTING`, `/recipe`, and `ServerPlaceRecipe` parity.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `stats/ServerRecipeBook.java`: `sendInitialRecipeBook`, `addRecipes`, `removeRecipes`,
//!   `removeHighlight`, `RecipeBookSettings.java`.
//! - `recipebook/ServerPlaceRecipe.java` & `PlaceRecipeHelper.java`.
//! - `server/level/ServerPlayer.java` (`awardRecipes`, `resetRecipes`),
//!   `server/players/PlayerList.java` (`placeNewPlayer`, `respawn`).
//! - `world/level/gamerules/GameRules.java`: `LIMITED_CRAFTING` (`"limited_crafting"`),
//!   `ClientboundGameEventPacket.LIMITED_CRAFTING` (event `12`).
//! - `world/inventory/RecipeCraftingHolder.java` (`setRecipeUsed` checks `!recipe.isSpecial()`
//!   and `GameRules.LIMITED_CRAFTING` and `player.getRecipeBook().contains(recipe.id())`).
//! - `server/commands/RecipeCommand.java` (`recipe give`, `recipe take`, `*`).
//! - `data/minecraft/advancement/recipes/building_blocks/oak_planks.json`.

use super::kit::{Kit, Win, assert_stack};
use crate::vanilla_likeness::harness::codec::{R, Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb, play_sb as sb};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static BOOK_SAVE_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempSaveDir(PathBuf);
impl TempSaveDir {
    fn new(tag: &str) -> Self {
        let n = BOOK_SAVE_SEQ.fetch_add(1, Relaxed);
        let dir =
            std::env::temp_dir().join(format!("smolmc_vl_book_{tag}_{}_{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp save dir");
        Self(dir)
    }
}
impl Drop for TempSaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BookAddEntry {
    display_id: i32,
    result_item: Option<String>,
    result_count: Option<i32>,
    flags: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct BookAddPacket {
    entries: Vec<BookAddEntry>,
    replace: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BookSettings {
    crafting: (bool, bool),
    furnace: (bool, bool),
    blast_furnace: (bool, bool),
    smoker: (bool, bool),
}

fn skip_holder_set(r: &mut Rd<'_>) -> R<()> {
    let count_plus_1 = r.varint()?;
    if count_plus_1 == 0 {
        let _tag = r.identifier()?;
    } else {
        for _ in 0..(count_plus_1 - 1) {
            r.varint()?;
        }
    }
    Ok(())
}

fn decode_slot_display(r: &mut Rd<'_>) -> R<(Option<String>, Option<i32>)> {
    let kind_id = r.varint()?;
    let kind = vanilla::SLOT_DISPLAYS
        .get(kind_id as usize)
        .copied()
        .unwrap_or("?");
    match kind {
        "empty" | "any_fuel" => Ok((None, None)),
        "with_any_potion" => decode_slot_display(r),
        "only_with_component" => {
            let res = decode_slot_display(r)?;
            r.varint()?; // DataComponentType
            Ok(res)
        }
        "item" => {
            let item_id = r.varint()?;
            Ok((Some(vanilla::item_name(item_id).to_owned()), Some(1)))
        }
        "item_stack" => {
            let item_id = r.varint()?;
            let count = r.varint()?;
            let added = r.varint()?;
            let removed = r.varint()?;
            // Read DataComponentPatch if any (mirror harness::packets::read_component subset).
            for _ in 0..added {
                let ty = r.varint()?;
                let name = vanilla::DATA_COMPONENT_TYPES
                    .get(ty as usize)
                    .copied()
                    .unwrap_or("?");
                match name {
                    "max_stack_size"
                    | "max_damage"
                    | "damage"
                    | "repair_cost"
                    | "map_id"
                    | "ominous_bottle_amplifier" => {
                        r.varint()?;
                    }
                    "unbreakable" | "creative_slot_lock" | "intangible_projectile" | "glider" => {}
                    "enchantment_glint_override" => {
                        r.bool()?;
                    }
                    "custom_name" | "item_name" => {
                        r.text()?;
                    }
                    other => {
                        return Err(crate::vanilla_likeness::harness::codec::DecodeError(
                            format!("SlotDisplay item_stack unsupported component {other}"),
                        ));
                    }
                }
            }
            for _ in 0..removed {
                r.varint()?;
            }
            Ok((Some(vanilla::item_name(item_id).to_owned()), Some(count)))
        }
        "tag" => {
            skip_holder_set(r)?;
            Ok((None, None))
        }
        "dyed" => {
            let _dye = decode_slot_display(r)?;
            decode_slot_display(r)
        }
        "with_remainder" => {
            let input = decode_slot_display(r)?;
            let _rem = decode_slot_display(r)?;
            Ok(input)
        }
        "composite" => {
            let n = r.varint()?;
            let mut first = (None, None);
            for i in 0..n {
                let d = decode_slot_display(r)?;
                if i == 0 {
                    first = d;
                }
            }
            Ok(first)
        }
        other => Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!("unsupported SlotDisplay {other} ({kind_id})"),
        )),
    }
}

fn decode_recipe_display(r: &mut Rd<'_>) -> R<(Option<String>, Option<i32>)> {
    let kind_id = r.varint()?;
    let kind = vanilla::RECIPE_DISPLAYS
        .get(kind_id as usize)
        .copied()
        .unwrap_or("?");
    match kind {
        "crafting_shapeless" => {
            let n = r.varint()?;
            for _ in 0..n {
                decode_slot_display(r)?;
            }
            let result = decode_slot_display(r)?;
            decode_slot_display(r)?; // craftingStation
            Ok(result)
        }
        "crafting_shaped" => {
            let _w = r.varint()?;
            let _h = r.varint()?;
            let n = r.varint()?;
            for _ in 0..n {
                decode_slot_display(r)?;
            }
            let result = decode_slot_display(r)?;
            decode_slot_display(r)?; // craftingStation
            Ok(result)
        }
        "furnace" => {
            decode_slot_display(r)?; // ingredient
            decode_slot_display(r)?; // fuel
            let result = decode_slot_display(r)?;
            decode_slot_display(r)?; // craftingStation
            r.varint()?; // duration
            r.f32()?; // experience
            Ok(result)
        }
        "stonecutter" => {
            decode_slot_display(r)?; // input
            let result = decode_slot_display(r)?;
            decode_slot_display(r)?; // craftingStation
            Ok(result)
        }
        "smithing" => {
            decode_slot_display(r)?; // template
            decode_slot_display(r)?; // base
            decode_slot_display(r)?; // addition
            let result = decode_slot_display(r)?;
            decode_slot_display(r)?; // craftingStation
            Ok(result)
        }
        other => Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!("unsupported RecipeDisplay {other} ({kind_id})"),
        )),
    }
}

fn decode_book_add(raw: &[u8]) -> BookAddPacket {
    let mut r = Rd::new(raw);
    let n = r.varint().expect("book_add count");
    let mut entries = Vec::with_capacity(n.max(0) as usize);
    for _ in 0..n {
        let display_id = r.varint().expect("RecipeDisplayId");
        let (result_item, result_count) =
            decode_recipe_display(&mut r).expect("RecipeDisplay in ClientboundRecipeBookAddPacket");
        let _group = r.varint().expect("optional group");
        let _category = r.varint().expect("category");
        if r.bool().expect("has craftingRequirements") {
            let m = r.varint().expect("ingredients count");
            for _ in 0..m {
                skip_holder_set(&mut r).expect("ingredient holderSet");
            }
        }
        let flags = r.u8().expect("entry flags");
        entries.push(BookAddEntry {
            display_id,
            result_item,
            result_count,
            flags,
        });
    }
    let replace = r.bool().expect("replace flag");
    r.finish()
        .expect("ClientboundRecipeBookAddPacket trailing bytes");
    BookAddPacket { entries, replace }
}

fn decode_book_remove(raw: &[u8]) -> Vec<i32> {
    let mut r = Rd::new(raw);
    let n = r.varint().expect("remove count");
    let ids = (0..n)
        .map(|_| r.varint().expect("RecipeDisplayId"))
        .collect();
    r.finish()
        .expect("ClientboundRecipeBookRemovePacket trailing bytes");
    ids
}

fn decode_book_settings(raw: &[u8]) -> BookSettings {
    let mut r = Rd::new(raw);
    let s = BookSettings {
        crafting: (r.bool().unwrap(), r.bool().unwrap()),
        furnace: (r.bool().unwrap(), r.bool().unwrap()),
        blast_furnace: (r.bool().unwrap(), r.bool().unwrap()),
        smoker: (r.bool().unwrap(), r.bool().unwrap()),
    };
    r.finish()
        .expect("ClientboundRecipeBookSettingsPacket trailing bytes");
    s
}

fn recipe_book_adds(ev: &[Event]) -> Vec<BookAddPacket> {
    ev.iter()
        .filter(|e| e.id == cb::RECIPE_BOOK_ADD)
        .map(|e| decode_book_add(&e.raw))
        .collect()
}

fn pkt_recipe_book_change_settings(book_type: i32, is_open: bool, is_filtering: bool) -> Vec<u8> {
    let mut w = Wr::packet(sb::RECIPE_BOOK_CHANGE_SETTINGS);
    w.varint(book_type).bool(is_open).bool(is_filtering);
    w.finish()
}

/// VANILLA: `PlayerList.placeNewPlayer` (`PlayerList.java:165-176`) sends
/// `ClientboundLoginPacket` (`doLimitedCrafting = false` by default per
/// `GameRules.LIMITED_CRAFTING`), `ClientboundUpdateRecipesPacket` (`0x88`),
/// and `ServerRecipeBook.sendInitialRecipeBook` (`ServerRecipeBook.java:127-141`),
/// which sends `ClientboundRecipeBookSettingsPacket` (`0x4d`, all 4 types
/// `[open=false, filtering=false]`) followed by `ClientboundRecipeBookAddPacket`
/// (`0x4b`, `replace = true`).
/// EXPECT: On initial join, client receives `Login { limited_crafting: false }`,
/// `UPDATE_RECIPES`, `RECIPE_BOOK_SETTINGS` (all false), and `RECIPE_BOOK_ADD`
/// with `replace == true`.
/// DETECTS: Missing initial recipe book sync packets, non-zero default settings,
/// or `replace = false` on initial sync.
#[tokio::test(start_paused = true)]
async fn join_emits_recipe_book_settings_and_initial_add() {
    let s = Server::start(Spec::survival()).await;
    let c = s.join("BookJoiner").await;
    let ev = c.events_since(0);

    let login = ev
        .iter()
        .find_map(|e| match &e.pkt {
            Cb::Login {
                limited_crafting, ..
            } => Some(*limited_crafting),
            _ => None,
        })
        .expect("ClientboundLoginPacket");
    assert!(
        !login,
        "GameRules.LIMITED_CRAFTING must default to false on join"
    );

    assert!(
        ev.iter().any(|e| e.id == cb::UPDATE_RECIPES),
        "expected ClientboundUpdateRecipesPacket (0x88) on join:\n{}",
        fmt_events(&ev)
    );

    let settings_pos = ev
        .iter()
        .position(|e| e.id == cb::RECIPE_BOOK_SETTINGS)
        .expect("expected ClientboundRecipeBookSettingsPacket (0x4d) on join");
    let settings = decode_book_settings(&ev[settings_pos].raw);
    assert_eq!(
        settings,
        BookSettings {
            crafting: (false, false),
            furnace: (false, false),
            blast_furnace: (false, false),
            smoker: (false, false),
        },
        "default RecipeBookSettings must all be (open=false, filtering=false)"
    );

    let add_pos = ev
        .iter()
        .position(|e| e.id == cb::RECIPE_BOOK_ADD)
        .expect("expected ClientboundRecipeBookAddPacket (0x4b) on join");
    assert!(
        settings_pos < add_pos,
        "ServerRecipeBook.sendInitialRecipeBook sends Settings before Add"
    );
    let add = decode_book_add(&ev[add_pos].raw);
    assert!(
        add.replace,
        "initial ClientboundRecipeBookAddPacket must have replace = true"
    );
    c.assert_healthy();
}

/// VANILLA: `ItemEntity.playerTouch` (`ItemEntity.java:356-374`) ->
/// `CriteriaTriggers.INVENTORY_CHANGED` ->
/// `data/minecraft/advancement/recipes/building_blocks/oak_planks.json` ->
/// `ServerRecipeBook.addRecipes` (`ServerRecipeBook.java:64-87`), emitting
/// `ClientboundRecipeBookAddPacket` (`0x4b`, `replace = false`) with
/// `FLAG_NOTIFICATION (1) | FLAG_HIGHLIGHT (2) = 3`.
/// EXPECT: Picking up a dropped `oak_log` unlocks `oak_planks` in the recipe
/// book and emits `RECIPE_BOOK_ADD` (`replace = false`, `flags = 3`) for
/// `oak_planks`.
/// DETECTS: Missing recipe-unlock trigger on item pickup or missing
/// `ClientboundRecipeBookAddPacket` notification/highlight flags.
#[tokio::test(start_paused = true)]
async fn item_pickup_unlocks_recipe_in_recipe_book() {
    let s = Server::start(Spec::survival()).await;
    let picker = s.join("Picker").await;
    let dropper = s.join("Dropper").await;

    s.fixture_inventory(&dropper, &[(36, "oak_log", 1)]).await;
    let [x, y, z] = picker.position();
    dropper.move_to([x + 2.0, y, z], true);
    dropper.send(out::move_rot(0.0, 90.0, true));
    s.tick(1).await;

    // Track the dropped item. LivingEntity.createItemStackToDrop gives
    // discarded items an initial velocity and a 40-tick pickup delay.
    let mark = picker.mark();
    dropper.send(out::set_carried_item(0));
    dropper.send(out::player_action(out::DROP_ITEM, [0, 0, 0], 0, 1));
    let item_type = vanilla::entity_type("item");
    s.until(&picker, 10, "oak log item entity spawns", |st| {
        st.events[mark..]
            .iter()
            .any(|event| matches!(event.pkt, Cb::AddEntity { kind, .. } if kind == item_type))
    })
    .await;
    let dropped_item = picker
        .events_since(mark)
        .iter()
        .find_map(|event| match event.pkt {
            Cb::AddEntity { id, kind, .. } if kind == item_type => Some(id),
            _ => None,
        })
        .expect("dropped log entity ID");
    dropper.move_to([x + 5.0, y, z], true);
    s.tick(45).await;

    let [drop_x, _, drop_z] = picker
        .st()
        .entities
        .get(&dropped_item)
        .expect("dropped log still present after pickup delay")
        .pos;
    picker.move_to([drop_x, y, drop_z], true);
    s.until(&picker, 20, "picker receives the dropped oak log", |st| {
        st.inventory
            .iter()
            .any(|stack| stack.name() == "oak_log" && stack.count == 1)
    })
    .await;

    let adds = recipe_book_adds(&picker.events_since(mark));
    let planks_entry = adds
        .iter()
        .filter(|p| !p.replace)
        .flat_map(|p| p.entries.iter())
        .find(|e| e.result_item.as_deref() == Some("oak_planks"))
        .unwrap_or_else(|| {
            panic!("expected RECIPE_BOOK_ADD (replace=false) with oak_planks, got {adds:?}")
        });
    assert_eq!(
        planks_entry.flags, 3,
        "newly unlocked recipe must have FLAG_NOTIFICATION(1) | FLAG_HIGHLIGHT(2) = 3"
    );
    assert_eq!(
        planks_entry.result_count,
        Some(4),
        "oak planks recipe display count"
    );
    picker.assert_healthy();
    dropper.assert_healthy();
}

/// VANILLA: `GameRules.LIMITED_CRAFTING` (`"limited_crafting"`, `GameRules.java:45`)
/// emits `ClientboundGameEventPacket(LIMITED_CRAFTING = 12, 1.0F)` when enabled
/// (`MinecraftServer.java:2409-2413`) and sets `Login.limited_crafting = true`
/// (`PlayerList.java:165-167`). `RecipeCraftingHolder.setRecipeUsed`
/// (`RecipeCraftingHolder.java:32-38`) blocks non-special recipes in both
/// `InventoryMenu` and `CraftingMenu` unless unlocked in `ServerRecipeBook`.
/// EXPECT: With `limited_crafting true`, revoked `oak_planks` (2x2) and
/// `wooden_pickaxe` (3x3) yield empty result slot `0`; after `recipe give`
/// for `minecraft:oak_planks`, `oak_planks` crafts normally while
/// `wooden_pickaxe` remains blocked until awarded.
/// DETECTS: `limited_crafting` ignored in crafting grid, wrong gamerule ID,
/// missing `GameEvent(12)`, or `recipe give` not unlocking crafting.
#[tokio::test(start_paused = true)]
async fn limited_crafting_blocks_locked_recipe_until_awarded() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("Crafter").await;
    let kit = Kit { s, c };
    kit.s.grant_operator(&kit.c).await;

    let mark_rule = kit.c.mark();
    kit.s
        .command_feedback(
            &kit.c,
            "gamerule limited_crafting true",
            "commands.gamerule.set[limited_crafting,true]",
            5,
        )
        .await;
    kit.s.tick(2).await;

    let rule_ev = kit.c.events_since(mark_rule);
    assert!(
        rule_ev.iter().any(|e| matches!(
            e.pkt,
            Cb::GameEvent { event: 12, param } if (param - 1.0).abs() < 1e-6
        )),
        "enabling limited_crafting must broadcast GameEvent(12, 1.0):\n{}",
        fmt_events(&rule_ev)
    );

    // Late joiner must observe limited_crafting = true in Login.
    let late = kit.s.join("LateJoiner").await;
    let late_login = late
        .events_since(0)
        .iter()
        .find_map(|e| match e.pkt {
            Cb::Login {
                limited_crafting, ..
            } => Some(limited_crafting),
            _ => None,
        })
        .expect("late Login");
    assert!(
        late_login,
        "Login packet must carry limited_crafting = true when gamerule is enabled"
    );

    // Awarding a recipe completes its recipe_unlocked advancement criterion.
    // Revoking it afterward keeps the advancement completed so loading the
    // ingredients cannot unlock it through the inventory_changed criterion.
    for recipe in ["oak_planks", "wooden_pickaxe"] {
        kit.s
            .command_feedback(
                &kit.c,
                &format!("recipe give Crafter minecraft:{recipe}"),
                "commands.recipe.give.success.single[",
                5,
            )
            .await;
        kit.s
            .command_feedback(
                &kit.c,
                &format!("recipe take Crafter minecraft:{recipe}"),
                "commands.recipe.take.success.single[",
                5,
            )
            .await;
    }
    kit.s.tick(2).await;

    // 1. InventoryMenu (2x2): oak_log -> oak_planks is blocked while locked.
    kit.give(&[(9, "oak_log", 1)]).await;
    let inv = Win::inventory();
    kit.move_stack(&inv, inv.inv(9), inv.cell(0)).await;
    assert_stack(
        "locked oak_planks in 2x2 InventoryMenu",
        &kit.slot(&inv, 0),
        "",
        0,
        "limited_crafting=true must block un-unlocked oak_planks",
    );

    // Unlock oak_planks via `/recipe give`.
    let mark_give = kit.c.mark();
    kit.s
        .command_feedback(
            &kit.c,
            "recipe give Crafter minecraft:oak_planks",
            "commands.recipe.give.success.single[",
            5,
        )
        .await;
    kit.s.tick(2).await;
    let adds = recipe_book_adds(&kit.c.events_since(mark_give));
    assert!(
        adds.iter()
            .flat_map(|p| p.entries.iter())
            .any(|e| e.result_item.as_deref() == Some("oak_planks")),
        "recipe give must emit RECIPE_BOOK_ADD for oak_planks: {adds:?}"
    );

    // Re-trigger grid evaluation by taking and re-placing the oak_log.
    kit.move_stack(&inv, inv.cell(0), inv.inv(9)).await;
    kit.move_stack(&inv, inv.inv(9), inv.cell(0)).await;
    assert_stack(
        "unlocked oak_planks in 2x2 InventoryMenu",
        &kit.slot(&inv, 0),
        "oak_planks",
        4,
        "after recipe give, oak_planks must craft",
    );
    kit.click(&inv, 0, 0, out::PICKUP, false).await;
    assert_stack(
        "cursor after crafting unlocked oak_planks",
        &kit.cursor(),
        "oak_planks",
        4,
        "cursor",
    );
    kit.click(&inv, inv.inv(9), 0, out::PICKUP, true).await;

    // 2. CraftingMenu (3x3): wooden_pickaxe remains blocked until awarded.
    kit.give(&[(9, "oak_planks", 3), (10, "stick", 2)]).await;
    let tbl = kit.open_table().await;
    for c_idx in [0usize, 1, 2] {
        kit.move_one(&tbl, tbl.inv(9), tbl.cell(c_idx)).await;
    }
    kit.move_one(&tbl, tbl.inv(10), tbl.cell(4)).await;
    kit.move_one(&tbl, tbl.inv(10), tbl.cell(7)).await;
    assert_stack(
        "locked wooden_pickaxe in 3x3 CraftingMenu",
        &kit.slot(&tbl, 0),
        "",
        0,
        "limited_crafting=true must block un-unlocked wooden_pickaxe",
    );

    kit.s
        .command_feedback(
            &kit.c,
            "recipe give Crafter minecraft:wooden_pickaxe",
            "commands.recipe.give.success.single[",
            5,
        )
        .await;
    kit.s.tick(2).await;
    kit.move_stack(&tbl, tbl.cell(0), tbl.inv(9)).await;
    kit.move_stack(&tbl, tbl.inv(9), tbl.cell(0)).await;
    assert_stack(
        "unlocked wooden_pickaxe in 3x3 CraftingMenu",
        &kit.slot(&tbl, 0),
        "wooden_pickaxe",
        1,
        "after recipe give, wooden_pickaxe must craft",
    );

    kit.c.assert_healthy();
    late.assert_healthy();
}

/// VANILLA: `RecipeCraftingHolder.setRecipeUsed` (`RecipeCraftingHolder.java:33`)
/// only enforces `LIMITED_CRAFTING` when `!recipe.value().isSpecial()`.
/// Special recipes (`RepairItemRecipe`, `isSpecial() == true`) remain craftable
/// even with `limited_crafting = true` and an empty recipe book.
/// EXPECT: With `limited_crafting true` and no unlocked recipes, repairing two
/// damaged `golden_shovel`s in the 2x2 inventory grid still yields the repaired
/// `golden_shovel` (`damage = 7`).
/// DETECTS: `LIMITED_CRAFTING` erroneously blocking `isSpecial()` crafting recipes.
#[tokio::test(start_paused = true)]
async fn limited_crafting_allows_special_recipes_even_without_unlock() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("SpecialCrafter").await;
    let kit = Kit { s, c };
    kit.s.grant_operator(&kit.c).await;
    kit.s
        .command_feedback(
            &kit.c,
            "gamerule limited_crafting true",
            "commands.gamerule.set[limited_crafting,true]",
            5,
        )
        .await;

    kit.give(&[(36, "golden_shovel", 1), (37, "golden_shovel", 1)])
        .await;
    kit.c.move_to([0.5, 64.0, 0.5], true);
    kit.s.tick(1).await;

    // Wear both shovels by 20 dirt breaks each (`max = 32`, `r1 = r2 = 12`, bonus = `1`, `damage = 7`).
    let target = [2, 64, 0];
    for i in 1..=20 {
        kit.s.fixture_block(target, "dirt", &[]).await;
        kit.s.tick(1).await;
        kit.c.send(out::player_action(
            out::START_DESTROY_BLOCK,
            target,
            4,
            i * 2,
        ));
        kit.s.tick(1).await;
        kit.c.send(out::player_action(
            out::STOP_DESTROY_BLOCK,
            target,
            4,
            i * 2 + 1,
        ));
        kit.s.tick(1).await;
    }
    kit.c.send(out::set_carried_item(1));
    kit.s.tick(1).await;
    for i in 1..=20 {
        kit.s.fixture_block(target, "dirt", &[]).await;
        kit.s.tick(1).await;
        kit.c.send(out::player_action(
            out::START_DESTROY_BLOCK,
            target,
            4,
            100 + i * 2,
        ));
        kit.s.tick(1).await;
        kit.c.send(out::player_action(
            out::STOP_DESTROY_BLOCK,
            target,
            4,
            100 + i * 2 + 1,
        ));
        kit.s.tick(1).await;
    }

    let inv = Win::inventory();
    kit.move_stack(&inv, inv.inv(36), inv.cell(0)).await;
    kit.move_stack(&inv, inv.inv(37), inv.cell(1)).await;
    let res = kit.slot(&inv, 0);
    assert_eq!(
        (res.name(), res.count, res.damage()),
        ("golden_shovel", 1, Some(7)),
        "special RepairItemRecipe must bypass limited_crafting: {}",
        res.show()
    );
    kit.c.assert_healthy();
}

/// VANILLA: `RecipeCommand` (`/recipe give <player> *` and
/// `/recipe take <player> <recipe>`, `RecipeCommand.java:42-48`) delegates to
/// `ServerRecipeBook.addRecipes` / `removeRecipes`, emitting
/// `ClientboundRecipeBookRemovePacket` (`0x4c`) and blocking revoked recipes
/// again under `LIMITED_CRAFTING`.
/// EXPECT: `/recipe give *` unlocks `oak_planks` and `stick`; `/recipe take
/// <player> minecraft:oak_planks` emits `RECIPE_BOOK_REMOVE` (`0x4c`) with
/// the `oak_planks` display ID and blocks `oak_planks` crafting again while
/// leaving `stick` craftable.
/// DETECTS: Missing `/recipe give *` or `/recipe take`, missing
/// `ClientboundRecipeBookRemovePacket`, or `resetRecipes` failing to remove
/// from `known`.
#[tokio::test(start_paused = true)]
async fn recipe_take_revokes_recipe_and_blocks_limited_crafting() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("Revoked").await;
    let kit = Kit { s, c };
    kit.s.grant_operator(&kit.c).await;
    kit.s
        .command_feedback(
            &kit.c,
            "gamerule limited_crafting true",
            "commands.gamerule.set[limited_crafting,true]",
            5,
        )
        .await;

    let mark_all = kit.c.mark();
    kit.s
        .command_feedback(
            &kit.c,
            "recipe give Revoked *",
            "commands.recipe.give.success.single[",
            5,
        )
        .await;
    kit.s.tick(2).await;

    let adds = recipe_book_adds(&kit.c.events_since(mark_all));
    let oak_planks_id = adds
        .iter()
        .flat_map(|p| p.entries.iter())
        .find(|e| e.result_item.as_deref() == Some("oak_planks"))
        .expect("oak_planks in recipe give *")
        .display_id;

    let mark_take = kit.c.mark();
    kit.s
        .command_feedback(
            &kit.c,
            "recipe take Revoked minecraft:oak_planks",
            "commands.recipe.take.success.single[",
            5,
        )
        .await;
    kit.s.tick(2).await;

    let removed_ids: Vec<i32> = kit
        .c
        .events_since(mark_take)
        .iter()
        .filter(|e| e.id == cb::RECIPE_BOOK_REMOVE)
        .flat_map(|e| decode_book_remove(&e.raw))
        .collect();
    assert!(
        removed_ids.contains(&oak_planks_id),
        "expected RECIPE_BOOK_REMOVE containing oak_planks display id {oak_planks_id}, got {removed_ids:?}"
    );

    // oak_planks is blocked again, while stick (still known) crafts.
    kit.give(&[(9, "oak_log", 1), (10, "oak_planks", 2)]).await;
    let inv = Win::inventory();
    kit.move_stack(&inv, inv.inv(9), inv.cell(0)).await;
    assert_stack(
        "revoked oak_planks under limited_crafting",
        &kit.slot(&inv, 0),
        "",
        0,
        "after /recipe take, oak_planks must be blocked",
    );
    kit.move_stack(&inv, inv.cell(0), inv.inv(9)).await;
    kit.move_one(&inv, inv.inv(10), inv.cell(0)).await;
    kit.move_one(&inv, inv.inv(10), inv.cell(2)).await;
    assert_stack(
        "still-unlocked stick under limited_crafting",
        &kit.slot(&inv, 0),
        "stick",
        4,
        "unrevoked stick must still craft",
    );
    kit.c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleRecipeBookChangeSettingsPacket`
/// (`ServerGamePacketListenerImpl.java:601-604`) updates `ServerRecipeBook`'s
/// `RecipeBookSettings` (`RecipeBookSettings.java:36-122`) for `CRAFTING(0)`,
/// `FURNACE(1)`, `BLAST_FURNACE(2)`, `SMOKER(3)`. `ServerRecipeBook.sendInitialRecipeBook`
/// re-emits `ClientboundRecipeBookSettingsPacket` (`0x4d`) on respawn and
/// rejoin (`PlayerList.java:176, 964`).
/// EXPECT: Changing `CRAFTING` to `(open=true, filtering=true)` and `FURNACE`
/// to `(open=true, filtering=false)` persists across world save/restart and is
/// reported in `RECIPE_BOOK_SETTINGS` on rejoin.
/// DETECTS: Ignored `RECIPE_BOOK_CHANGE_SETTINGS` packet or lost persistence.
#[tokio::test(start_paused = true)]
async fn recipe_book_change_settings_persists_across_save_and_rejoin() {
    let dir = TempSaveDir::new("settings");
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        let c = s.join("SettingsUser").await;
        // RecipeBookType ordinals: CRAFTING=0, FURNACE=1, BLAST_FURNACE=2, SMOKER=3.
        c.send(pkt_recipe_book_change_settings(0, true, true));
        c.send(pkt_recipe_book_change_settings(1, true, false));
        s.tick(2).await;
        save.checkpoint(&s.service).await.expect("checkpoint");
        drop(c);
        s.shutdown().await;
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let c2 = s2.join("SettingsUser").await;
    let settings = c2
        .events_since(0)
        .iter()
        .rev()
        .find(|e| e.id == cb::RECIPE_BOOK_SETTINGS)
        .map(|e| decode_book_settings(&e.raw))
        .expect("RECIPE_BOOK_SETTINGS on rejoin");
    assert_eq!(
        settings,
        BookSettings {
            crafting: (true, true),
            furnace: (true, false),
            blast_furnace: (false, false),
            smoker: (false, false),
        },
        "RecipeBookSettings must persist across save/restart"
    );
    c2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlaceRecipe`
/// (`ServerGamePacketListenerImpl.java:2289-2323`) + `ServerPlaceRecipe`
/// (`ServerPlaceRecipe.java:57-171`):
/// - `useMaxItems = false`: places 1 item per recipe ingredient slot from
///   inventory and updates result slot `0`;
/// - `useMaxItems = true`: places `biggestCraftableStack` items per slot;
/// - When ingredients are missing from inventory+grid: clears the grid back
///   into inventory and sends `ClientboundPlaceGhostRecipePacket` (`0x40`).
/// EXPECT: Placing unlocked `stick` with `4x oak_planks` places `1+1` when
/// `max=false`, `2+2` when `max=true`, and emits `PLACE_GHOST_RECIPE` (`0x40`)
/// when `oak_planks` are absent.
/// DETECTS: Broken `ServerPlaceRecipe` single/max placement or missing ghost
/// recipe packet when ingredients are insufficient.
#[tokio::test(start_paused = true)]
async fn place_recipe_single_vs_max_and_ghost_recipe_with_server_place_recipe() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("Placer").await;
    let kit = Kit { s, c };
    kit.s.grant_operator(&kit.c).await;

    let mark_give = kit.c.mark();
    kit.s
        .command_feedback(
            &kit.c,
            "recipe give Placer minecraft:stick",
            "commands.recipe.give.success.single[",
            5,
        )
        .await;
    kit.s.tick(2).await;

    let stick_display_id = recipe_book_adds(&kit.c.events_since(mark_give))
        .iter()
        .flat_map(|p| p.entries.iter())
        .find(|e| e.result_item.as_deref() == Some("stick"))
        .expect("stick display id in RECIPE_BOOK_ADD")
        .display_id;

    // Case 1: useMaxItems = false places 1 plank per stick slot (2 total).
    kit.give(&[(9, "oak_planks", 4)]).await;
    let tbl = kit.open_table().await;
    kit.c
        .send(out::place_recipe(tbl.id, stick_display_id, false));
    kit.s.tick(2).await;

    let (slots, _) = kit.view(&tbl);
    let grid_total: i32 = (1..=9)
        .filter(|&i| slots[i].name() == "oak_planks")
        .map(|i| slots[i].count)
        .sum();
    assert_eq!(grid_total, 2, "useMaxItems=false must place 2 planks (1+1)");
    assert_stack(
        "result after place_recipe(max=false)",
        &slots[0],
        "stick",
        4,
        "stick result",
    );
    assert_stack(
        "remaining planks in inventory after place_recipe(max=false)",
        &slots[tbl.inv(9) as usize],
        "oak_planks",
        2,
        "remaining inventory",
    );

    // Case 2: useMaxItems = true places all 4 planks (2+2).
    kit.c
        .send(out::place_recipe(tbl.id, stick_display_id, true));
    kit.s.tick(2).await;
    let (slots2, _) = kit.view(&tbl);
    let grid_total2: i32 = (1..=9)
        .filter(|&i| slots2[i].name() == "oak_planks")
        .map(|i| slots2[i].count)
        .sum();
    assert_eq!(
        grid_total2, 4,
        "useMaxItems=true must place all 4 planks (2+2)"
    );
    assert!(
        slots2[tbl.inv(9) as usize].is_empty(),
        "all 4 planks moved to grid"
    );

    // Case 3: Missing ingredients clears grid and emits ClientboundPlaceGhostRecipePacket (0x40).
    kit.close(&tbl).await;
    kit.give(&[(9, "dirt", 1)]).await;
    let tbl2 = kit.open_table().await;
    kit.move_stack(&tbl2, tbl2.inv(9), tbl2.cell(0)).await;
    let mark_ghost = kit.c.mark();
    kit.c
        .send(out::place_recipe(tbl2.id, stick_display_id, false));
    kit.s.tick(2).await;

    let ghost_ev = kit.c.events_since(mark_ghost);
    let ghost = ghost_ev
        .iter()
        .find(|e| e.id == cb::PLACE_GHOST_RECIPE)
        .unwrap_or_else(|| {
            panic!(
                "expected ClientboundPlaceGhostRecipePacket (0x40):\n{}",
                fmt_events(&ghost_ev)
            )
        });
    let mut r = Rd::new(&ghost.raw);
    assert_eq!(
        r.varint().expect("ghost containerId"),
        tbl2.id,
        "ghost recipe containerId must match open window"
    );
    let (ghost_item, _) = decode_recipe_display(&mut r).expect("ghost RecipeDisplay");
    r.finish()
        .expect("ClientboundPlaceGhostRecipePacket trailing bytes");
    assert_eq!(ghost_item.as_deref(), Some("stick"));
    assert!(
        kit.slot(&tbl2, tbl2.cell(0)).is_empty(),
        "failed place_recipe must clear grid back to inventory"
    );
    assert_stack(
        "dirt returned to inventory on ghost recipe",
        &kit.slot(&tbl2, tbl2.inv(9)),
        "dirt",
        1,
        "returned item",
    );
    kit.c.assert_healthy();
}
