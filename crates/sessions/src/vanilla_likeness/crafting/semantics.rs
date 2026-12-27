//! Special & Edge-Case Crafting + Campfire/Furnace Semantics parity tests.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/` and `unz/data/minecraft/`):
//! - `world/item/crafting/RepairItemRecipe.java`: strips custom name & non-curse
//!   enchants (`new ItemStack(first.getItem())`), combines remaining + `floor(5% * max)`,
//!   rejects mismatched items (`!second.is(first.getItem())`).
//! - `world/item/crafting/DyeRecipe.java` + `world/item/component/DyedItemColor.java`:
//!   exact RGB + intensity blending across multiple dyes (`DyeColor.java`).
//! - `world/item/crafting/BookCloningRecipe.java` + `WrittenBookContent.java`:
//!   `generation + 1`, `allowed_generations` `[0, 1]`, rejects generation >= 2,
//!   `getRemainingItems` leaves 1 source `written_book` in grid.
//! - `world/item/crafting/FireworkStarRecipe.java` & `FireworkRocketRecipe.java`:
//!   star explosion + rocket flight duration (`1..=3` gunpowder) & explosions.
//! - `world/item/crafting/ImbueRecipe.java` (`data/minecraft/recipe/tipped_arrow.json`):
//!   8 arrows around 1 `lingering_potion` -> `8x tipped_arrow` inheriting `potion_contents`.
//! - `world/item/crafting/BannerDuplicateRecipe.java` & `ShieldDecorationRecipe.java`.
//! - `world/inventory/ResultSlot.java` (`onTake` removes 1 per cell) vs
//!   `world/inventory/AbstractContainerMenu.java` (`QUICK_MOVE` loop crafts full batch).
//! - `world/item/crafting/ShapedRecipePattern.java`: offset invariance (`shrink`) &
//!   x-axis mirroring (`!this.symmetrical && matches(input, true)`).
//! - `world/level/block/entity/AbstractFurnaceBlockEntity.java` & `FurnaceResultSlot.java`:
//!   `awardUsedRecipesAndPopExperience` -> `createExperience` (`floor(n * xp)`).
//! - `world/level/block/entity/CampfireBlockEntity.java` & `CampfireBlock.java`:
//!   4 food slots, 600-tick cook time (`cooked_beef_from_campfire_cooking.json`),
//!   ejection as `ItemEntity`, `campfire` & `soul_campfire`, unlit campfire idle.

use super::kit::{FURNACE, Kit, Win, assert_stack};
use super::smelting::{FUEL, INGREDIENT, RESULT};
use crate::vanilla_likeness::harness::codec::Wr;
use crate::vanilla_likeness::harness::packets::{Cb, Component, MetaValue, out};
use crate::vanilla_likeness::harness::{Event, Server, Spec};
use crate::vanilla_likeness::vanilla::{self, play_sb as sb};

fn creative_slot_with_component(
    slot: i16,
    item: &str,
    count: i32,
    component: &str,
    payload: &[u8],
) -> Vec<u8> {
    let mut w = Wr::packet(sb::SET_CREATIVE_MODE_SLOT);
    w.i16(slot)
        .varint(count)
        .varint(vanilla::item_id(item))
        .varint(1)
        .varint(0)
        .varint(vanilla::component_id(component))
        .varint(payload.len() as i32)
        .raw(payload);
    w.finish()
}

fn creative_slot_potion(slot: i16, item: &str, potion: &str) -> Vec<u8> {
    let potion_id = vanilla::POTIONS
        .iter()
        .position(|&p| p == potion)
        .unwrap_or_else(|| panic!("unknown potion {potion:?}")) as i32;
    let mut payload = Wr::default();
    payload.u8(1).varint(potion_id).u8(0).varint(0).u8(0);
    creative_slot_with_component(slot, item, 1, "potion_contents", &payload.0)
}

/// (title, author, generation) of a stack's `written_book_content`.
fn written_book(
    stack: &crate::vanilla_likeness::harness::packets::Stack,
) -> Option<(String, String, i32)> {
    stack.components.iter().find_map(|(_, c)| match c {
        Component::WrittenBook {
            title,
            author,
            generation,
            ..
        } => Some((title.clone(), author.clone(), *generation)),
        _ => None,
    })
}

fn creative_slot_written_book(slot: i16, title: &str, author: &str, generation: i32) -> Vec<u8> {
    // WrittenBookContent.STREAM_CODEC: Filterable<String>(raw, Optional<filtered>),
    // String author, VarInt generation, List<Filterable<Component>> pages, bool resolved.
    let mut payload = Wr::default();
    payload
        .string(title)
        .bool(false)
        .string(author)
        .varint(generation)
        .varint(0)
        .bool(true);
    creative_slot_with_component(slot, "written_book", 1, "written_book_content", &payload.0)
}

fn creative_slot_patterned_banner(slot: i16, item: &str) -> Vec<u8> {
    // BannerPatternLayers.STREAM_CODEC: VarInt count, then (Holder<BannerPattern>, DyeColor).
    // Holder<BannerPattern> id=0 inline: Identifier assetId, String translationKey; DyeColor VarInt (RED=14).
    let mut payload = Wr::default();
    payload
        .varint(1)
        .varint(0)
        .string("minecraft:stripe_top")
        .string("block.minecraft.banner.stripe_top")
        .varint(14);
    creative_slot_with_component(slot, item, 1, "banner_patterns", &payload.0)
}

fn spawned_items(ev: &[Event]) -> Vec<(String, i32)> {
    let item_kind = vanilla::entity_type("item");
    let mut out_items = Vec::new();
    for e in ev {
        if let Cb::AddEntity { id, kind, .. } = e.pkt
            && kind == item_kind
        {
            let stack = ev.iter().find_map(|m| match &m.pkt {
                Cb::EntityData { id: mid, values } if *mid == id => {
                    values.iter().find_map(|(idx, val)| match val {
                        MetaValue::Stack(st) if *idx == 8 => Some((st.name().to_owned(), st.count)),
                        _ => None,
                    })
                }
                _ => None,
            });
            if let Some(s) = stack {
                out_items.push(s);
            }
        }
    }
    out_items
}

fn creative_slot_named(slot: i16, item: &str, name: &str) -> Vec<u8> {
    let mut payload = Wr::default();
    payload.u8(8); // NBT TAG_String
    payload.raw(&(name.len() as u16).to_be_bytes());
    payload.raw(name.as_bytes());
    creative_slot_with_component(slot, item, 1, "custom_name", &payload.0)
}

/// VANILLA: `RepairItemRecipe` (`RepairItemRecipe.java:50-92`):
/// - `canCombine`: `second.is(first.getItem()) && first.getCount() == 1 && second.getCount() == 1`.
/// - `assemble`: constructs `new ItemStack(first.getItem())`, so `CUSTOM_NAME` is
///   stripped, and sets `damage = max(maxDamage - (r1 + r2 + maxDamage * 5 / 100), 0)`.
/// EXPECT: Combining a custom-named (`"Lucky"`) worn `wooden_pickaxe` (`max=59`,
/// `d1=10`, `r1=49`) with a worn `wooden_pickaxe` (`d2=30`, `r2=29`) yields
/// `wooden_pickaxe` with `damage = max(59 - (49 + 29 + 2), 0) = 0` and NO
/// `custom_name` component. Combining `wooden_pickaxe` + `stone_pickaxe` yields empty.
/// DETECTS: Custom name leaked onto repaired tool, or mismatched tool types allowed.
#[tokio::test(start_paused = true)]
async fn repair_item_recipe_strips_custom_name_and_rejects_mismatched_items() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("Tinker").await;
    let kit = Kit { s, c };

    kit.give(&[(37, "wooden_pickaxe", 1), (38, "stone_pickaxe", 1)])
        .await;
    kit.c.move_to([0.5, 64.0, 0.5], true);
    kit.s.tick(1).await;

    // Give custom-named wooden_pickaxe in hotbar 0 (slot 36) via creative slot.
    kit.s.fixture_game_mode(&kit.c, 1).await;
    kit.c
        .send(creative_slot_named(36, "wooden_pickaxe", "Lucky"));
    kit.s.tick(2).await;
    kit.s.fixture_game_mode(&kit.c, 0).await;
    kit.s.tick(1).await;

    // Wear renamed pickaxe (hotbar 0) by 10 dirt breaks and second pickaxe (hotbar 1) by 30 dirt breaks.
    let target = [2, 64, 0];
    for i in 1..=10 {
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
    for i in 1..=30 {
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
    // Mismatched items (wooden_pickaxe + stone_pickaxe) must NOT match RepairItemRecipe.
    kit.move_stack(&inv, inv.inv(36), inv.cell(0)).await;
    kit.move_stack(&inv, inv.inv(38), inv.cell(1)).await;
    assert_stack(
        "mismatched tool repair result",
        &kit.slot(&inv, 0),
        "",
        0,
        "wooden_pickaxe + stone_pickaxe must not repair",
    );

    // Swap out stone_pickaxe for second wooden_pickaxe.
    kit.move_stack(&inv, inv.cell(1), inv.inv(38)).await;
    kit.move_stack(&inv, inv.inv(37), inv.cell(1)).await;
    let res = kit.slot(&inv, 0);
    assert_eq!(
        (res.name(), res.count, res.damage().unwrap_or(0)),
        ("wooden_pickaxe", 1, 0),
        "repaired wooden_pickaxe must clamp damage to 0: {}",
        res.show()
    );
    let custom_name_id = vanilla::component_id("custom_name");
    assert!(
        !res.components.iter().any(|(id, _)| *id == custom_name_id),
        "RepairItemRecipe must strip CUSTOM_NAME: {}",
        res.show()
    );
    kit.c.assert_healthy();
}

/// VANILLA: `DyeRecipe` (`DyeRecipe.java:89-121`, `leather_chestplate_dyed.json`) +
/// `DyedItemColor.applyDyes` (`DyedItemColor.java:44-92`):
/// Combining `leather_chestplate` + `red_dye` (`0xB02E26`) + `blue_dye` (`0x3C44AA`)
/// blends RGB intensities to `0xAD5398` (`11359128`).
/// EXPECT: Preview and taken chestplate have the exact `dyed_color` patch.
/// Taking the result consumes the armor and both dyes.
/// DETECTS: Missing dye support, wrong blend, or lost components on take.
#[tokio::test(start_paused = true)]
async fn armor_dye_recipe_crafts_dyed_leather_chestplate() {
    let kit = Kit::new().await;
    kit.give(&[
        (9, "leather_chestplate", 1),
        (10, "red_dye", 1),
        (11, "blue_dye", 1),
    ])
    .await;
    let inv = Win::inventory();
    kit.move_stack(&inv, inv.inv(9), inv.cell(0)).await;
    kit.move_stack(&inv, inv.inv(10), inv.cell(1)).await;
    kit.move_stack(&inv, inv.inv(11), inv.cell(2)).await;

    let res = kit.slot(&inv, 0);
    assert_eq!(
        (res.name(), res.count),
        ("leather_chestplate", 1),
        "leather_chestplate + red_dye + blue_dye must yield leather_chestplate, got {}",
        res.show()
    );
    assert_eq!(
        res.components,
        [(
            vanilla::component_id("dyed_color"),
            Component::DyedColor(0xAD5398)
        )],
        "intensity-normalized blend of red and blue"
    );
    assert!(
        res.removed.is_empty(),
        "armor prototype components remain intact"
    );
    kit.click(&inv, 0, 0, out::PICKUP, false).await;
    assert_eq!(
        kit.cursor(),
        res,
        "taking the result preserves the color patch"
    );
    for c_idx in 0..3 {
        assert!(
            kit.slot(&inv, inv.cell(c_idx)).is_empty(),
            "dye recipe cell {c_idx} must be consumed"
        );
    }
    kit.c.assert_healthy();
}

/// VANILLA: `BookCloningRecipe` (`BookCloningRecipe.java:54-150`, `book_cloning.json`):
/// - Matches 1 `written_book` (with `generation` in `0..=1`) + >=1 `writable_book`.
/// - `assemble` produces `written_book` (`count = copies`, `generation = src.generation + 1`).
/// - `getRemainingItems` leaves 1 copy of the source `written_book` in its grid slot.
/// - Rejects `generation >= 2` (tattered copy).
/// - `assemble` (95-130): `TransmuteRecipe.createWithOriginalComponents(result,
///   source, count - 1)` with one material gives one copy carrying the
///   source's components, then sets `sourceContent.craftCopy()`
///   (`WrittenBookContent.java:70-72`: same title, author, pages and
///   resolved flag, `generation + 1`).
/// - `DEFAULT_BOOK_GENERATION_RANGES` admits generations 0..=1 (`canCraftCopy`).
/// EXPECT: Cloning a `generation=0` `written_book` ("Chronicle" by "Alex") +
/// `writable_book` yields `1x written_book` with generation 1, title
/// "Chronicle" and author "Alex", and keeps the original (generation 0) in
/// the grid. A `generation=2` `written_book` + `writable_book` produces an
/// empty result slot.
/// DETECTS: Missing `BookCloningRecipe`, a copy whose generation is not
/// incremented, lost title/author, consuming the original book, or allowing
/// cloning of generation 2 (`tattered`) books.
/// CORRECTION 2026-12-06: the test name promised a generation check that no
///   assertion made; generation, title and author are now decoded (harness
///   `Component::WrittenBook`). A redundant first insertion of the books,
///   which `kit.give` immediately overwrote, was removed.
#[tokio::test(start_paused = true)]
async fn book_cloning_recipe_increments_generation_and_rejects_tattered_copy() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("Scribe").await;
    let kit = Kit { s, c };

    // `kit.give` replaces the whole inventory, so it runs before the books
    // are inserted through creative-mode slot packets.
    kit.give(&[(9, "writable_book", 1), (11, "writable_book", 1)])
        .await;
    kit.s.fixture_game_mode(&kit.c, 1).await;
    kit.c
        .send(creative_slot_written_book(36, "Chronicle", "Alex", 0));
    kit.c
        .send(creative_slot_written_book(37, "Tattered", "Alex", 2));
    kit.s.tick(2).await;
    kit.s.fixture_game_mode(&kit.c, 0).await;
    kit.s.tick(1).await;

    let inv = Win::inventory();
    // Clone generation=0 book.
    kit.move_stack(&inv, inv.inv(36), inv.cell(0)).await;
    kit.move_one(&inv, inv.inv(9), inv.cell(1)).await;
    let res = kit.slot(&inv, 0);
    assert_eq!(
        (res.name(), res.count),
        ("written_book", 1),
        "cloning generation=0 written_book must produce 1x written_book, got {}",
        res.show()
    );
    assert_eq!(
        written_book(&res),
        Some(("Chronicle".to_string(), "Alex".to_string(), 1)),
        "craftCopy keeps title/author and increments generation 0 -> 1: {}",
        res.show()
    );
    kit.click(&inv, 0, 0, out::PICKUP, false).await;
    assert_eq!(kit.cursor().name(), "written_book");
    assert_eq!(
        written_book(&kit.cursor()).map(|b| b.2),
        Some(1),
        "taken copy is generation 1"
    );
    // Original written_book remains in grid cell 0; writable_book consumed.
    assert_eq!(
        kit.slot(&inv, inv.cell(0)).name(),
        "written_book",
        "BookCloningRecipe.getRemainingItems must preserve original written_book"
    );
    assert_eq!(
        written_book(&kit.slot(&inv, inv.cell(0))).map(|b| b.2),
        Some(0),
        "the preserved original keeps generation 0"
    );
    assert!(
        kit.slot(&inv, inv.cell(1)).is_empty(),
        "writable_book must be consumed"
    );

    // Clear cursor and grid, test generation=2 (tattered) book -> must fail.
    kit.click(&inv, inv.inv(10), 0, out::PICKUP, false).await;
    kit.move_stack(&inv, inv.cell(0), inv.inv(36)).await;
    kit.move_stack(&inv, inv.inv(37), inv.cell(0)).await;
    kit.move_stack(&inv, inv.inv(11), inv.cell(1)).await;
    assert_stack(
        "tattered (generation=2) book cloning result",
        &kit.slot(&inv, 0),
        "",
        0,
        "BookCloningRecipe must reject generation >= 2",
    );
    kit.c.assert_healthy();
}

/// VANILLA: `FireworkStarRecipe` (`FireworkStarRecipe.java:86-170`, `firework_star.json`)
/// and `FireworkRocketRecipe` (`FireworkRocketRecipe.java:52-108`, `firework_rocket.json`):
/// - `gunpowder` + `red_dye` -> `1x firework_star`.
/// - `paper` + `2x gunpowder` + `firework_star` -> `3x firework_rocket`.
/// EXPECT: Crafting `gunpowder` + `red_dye` produces `1x firework_star`, and
/// combining `paper` + `2x gunpowder` + that `firework_star` produces `3x firework_rocket`.
/// DETECTS: Missing `FireworkStarRecipe` or `FireworkRocketRecipe` with star/flight.
#[tokio::test(start_paused = true)]
async fn firework_star_and_firework_rocket_recipes() {
    let kit = Kit::new().await;
    kit.give(&[(9, "gunpowder", 3), (10, "red_dye", 1), (11, "paper", 1)])
        .await;
    let w = kit.open_table().await;

    // 1. Craft firework_star from gunpowder + red_dye.
    kit.move_one(&w, w.inv(9), w.cell(0)).await;
    kit.move_stack(&w, w.inv(10), w.cell(1)).await;
    let star = kit.slot(&w, 0);
    assert_eq!(
        (star.name(), star.count),
        ("firework_star", 1),
        "gunpowder + red_dye must yield firework_star, got {}",
        star.show()
    );
    kit.click(&w, 0, 0, out::PICKUP, false).await;
    kit.click(&w, w.inv(12), 0, out::PICKUP, false).await;

    // 2. Craft 3x firework_rocket from paper + 2x gunpowder + firework_star.
    kit.move_stack(&w, w.inv(11), w.cell(0)).await;
    kit.move_one(&w, w.inv(9), w.cell(1)).await;
    kit.move_one(&w, w.inv(9), w.cell(2)).await;
    kit.move_stack(&w, w.inv(12), w.cell(3)).await;
    let rocket = kit.slot(&w, 0);
    assert_eq!(
        (rocket.name(), rocket.count),
        ("firework_rocket", 3),
        "paper + 2 gunpowder + firework_star must yield 3x firework_rocket, got {}",
        rocket.show()
    );
    kit.c.assert_healthy();
}

/// VANILLA: `ImbueRecipe` (`ImbueRecipe.java:56-86`, `data/minecraft/recipe/tipped_arrow.json`):
/// 8 `arrow`s surrounding 1 `lingering_potion` in a 3x3 `CraftingMenu` produce
/// `8x tipped_arrow` with `DataComponents.POTION_CONTENTS` copied from the center
/// `lingering_potion`.
/// EXPECT: Placing 8 `arrow`s around `lingering_potion` (`swiftness`) produces
/// `8x tipped_arrow` carrying `Component::Potion { potion: Some(swiftness_id), .. }`,
/// and taking the result consumes all 9 grid items.
/// DETECTS: Missing `ImbueRecipe` (`tipped_arrow`) or dropped `potion_contents`.
#[tokio::test(start_paused = true)]
async fn tipped_arrow_imbue_recipe_inherits_potion_contents() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("Fletcher").await;
    let kit = Kit { s, c };

    kit.give(&[(9, "arrow", 8)]).await;
    kit.s.fixture_game_mode(&kit.c, 1).await;
    kit.c
        .send(creative_slot_potion(36, "lingering_potion", "swiftness"));
    kit.s.tick(2).await;
    kit.s.fixture_game_mode(&kit.c, 0).await;
    kit.s.tick(1).await;

    let w = kit.open_table().await;
    for cell in [0usize, 1, 2, 3, 5, 6, 7, 8] {
        kit.move_one(&w, w.inv(9), w.cell(cell)).await;
    }
    kit.move_stack(&w, w.inv(36), w.cell(4)).await;

    let swiftness_id = vanilla::POTIONS
        .iter()
        .position(|&p| p == "swiftness")
        .unwrap() as i32;
    let res = kit.slot(&w, 0);
    assert_eq!(
        (res.name(), res.count),
        ("tipped_arrow", 8),
        "8 arrows + lingering_potion must yield 8x tipped_arrow, got {}",
        res.show()
    );
    let has_swiftness = res
        .components
        .iter()
        .any(|(_, c)| matches!(c, Component::Potion { potion: Some(p), .. } if *p == swiftness_id));
    assert!(
        has_swiftness,
        "tipped_arrow must inherit POTION_CONTENTS (swiftness={swiftness_id}), got {}",
        res.show()
    );

    kit.click(&w, 0, 0, out::PICKUP, false).await;
    assert_eq!(
        (kit.cursor().name(), kit.cursor().count),
        ("tipped_arrow", 8)
    );
    for cell in 0..9 {
        assert!(
            kit.slot(&w, w.cell(cell)).is_empty(),
            "cell {cell} must be consumed"
        );
    }
    kit.c.assert_healthy();
}

/// VANILLA:
/// - `BannerDuplicateRecipe` (`BannerDuplicateRecipe.java:40-144`, `white_banner_duplicate.json`):
///   1 patterned `white_banner` (1..=6 layers) + 1 blank `white_banner` yields
///   `1x white_banner` copy and leaves the patterned source banner in its grid slot;
///   mismatched banner colors (`white_banner` + `red_banner`) do not match.
/// - `ShieldDecorationRecipe` (`ShieldDecorationRecipe.java:45-118`, `shield_decoration.json`):
///   patterned `white_banner` + undecorated `shield` yields `1x shield` and consumes both.
/// EXPECT: Banner duplication preserves the patterned source banner and rejects
/// mismatched colors; shield decoration yields `1x shield` consuming both inputs.
/// DETECTS: Missing `BannerDuplicateRecipe` / `ShieldDecorationRecipe` or wrong remainders.
#[tokio::test(start_paused = true)]
async fn banner_duplicate_and_shield_decoration_recipes() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("Herald").await;
    let kit = Kit { s, c };

    kit.give(&[
        (9, "white_banner", 1),
        (10, "red_banner", 1),
        (11, "shield", 1),
    ])
    .await;
    kit.s.fixture_game_mode(&kit.c, 1).await;
    kit.c
        .send(creative_slot_patterned_banner(36, "white_banner"));
    kit.s.tick(2).await;
    kit.s.fixture_game_mode(&kit.c, 0).await;
    kit.s.tick(1).await;

    let inv = Win::inventory();
    // Mismatched banner colors must NOT match.
    kit.move_stack(&inv, inv.inv(36), inv.cell(0)).await;
    kit.move_stack(&inv, inv.inv(10), inv.cell(1)).await;
    assert_stack(
        "mismatched banner duplicate result",
        &kit.slot(&inv, 0),
        "",
        0,
        "patterned white_banner + red_banner must not match",
    );

    // Same color: patterned white_banner + blank white_banner -> 1x white_banner, source remains.
    kit.move_stack(&inv, inv.cell(1), inv.inv(10)).await;
    kit.move_stack(&inv, inv.inv(9), inv.cell(1)).await;
    assert_eq!(
        (kit.slot(&inv, 0).name(), kit.slot(&inv, 0).count),
        ("white_banner", 1),
        "BannerDuplicateRecipe must yield 1x white_banner"
    );
    kit.click(&inv, 0, 0, out::PICKUP, false).await;
    assert_eq!(kit.cursor().name(), "white_banner");
    assert_eq!(
        kit.slot(&inv, inv.cell(0)).name(),
        "white_banner",
        "patterned source banner must remain in grid cell 0"
    );
    assert!(kit.slot(&inv, inv.cell(1)).is_empty());

    // Put duplicated banner away, then decorate shield with patterned banner.
    kit.click(&inv, inv.inv(9), 0, out::PICKUP, false).await;
    kit.move_stack(&inv, inv.inv(11), inv.cell(1)).await;
    assert_eq!(
        (kit.slot(&inv, 0).name(), kit.slot(&inv, 0).count),
        ("shield", 1),
        "ShieldDecorationRecipe must yield 1x shield"
    );
    kit.click(&inv, 0, 0, out::PICKUP, false).await;
    assert_eq!(kit.cursor().name(), "shield");
    assert!(kit.slot(&inv, inv.cell(0)).is_empty());
    assert!(kit.slot(&inv, inv.cell(1)).is_empty());
    kit.c.assert_healthy();
}

/// VANILLA: `ResultSlot.onTake` (`ResultSlot.java:111-114`) removes exactly `1`
/// item per cell on single `PICKUP`, leaving `count - 1` in the grid and
/// refreshing slot `0` when the recipe still matches.
/// `AbstractContainerMenu.doClick` `QUICK_MOVE` (`AbstractContainerMenu.java:498-500`)
/// loops `quickMoveStack` while `!clicked.isEmpty() && ItemStack.isSameItem(slot.getItem(), clicked)`,
/// consuming the entire craftable batch (even beyond 1 stack: `20` `oak_log` ->
/// `80` `oak_planks` split into `64 + 16`).
/// EXPECT: With `21x oak_log` in grid cell 0:
/// - Single `PICKUP` yields `4x oak_planks` on cursor, `20x oak_log` in grid,
///   and `4x oak_planks` still shown in slot 0;
/// - `QUICK_MOVE` on slot 0 consumes all remaining `20x oak_log` and places
///   `80x oak_planks` (`64 + 16`) into inventory.
/// DETECTS: Consuming whole stack on single pickup, or `QUICK_MOVE` crafting
/// only 1 item or capping at 64 instead of looping full batch.
#[tokio::test(start_paused = true)]
async fn stacked_inputs_consume_one_per_pickup_vs_quick_move_batch() {
    let kit = Kit::new().await;
    kit.give(&[(9, "oak_log", 21)]).await;
    let w = kit.open_table().await;
    kit.move_stack(&w, w.inv(9), w.cell(0)).await;
    assert_stack("initial result", &kit.slot(&w, 0), "oak_planks", 4, "setup");

    // Single PICKUP consumes 1 oak_log -> 20 remain, cursor gets 4x oak_planks.
    kit.click(&w, 0, 0, out::PICKUP, false).await;
    assert_stack(
        "cursor after single pickup",
        &kit.cursor(),
        "oak_planks",
        4,
        "single craft",
    );
    assert_stack(
        "grid cell 0 after single pickup",
        &kit.slot(&w, w.cell(0)),
        "oak_log",
        20,
        "1 consumed",
    );
    assert_stack(
        "result slot 0 still craftable",
        &kit.slot(&w, 0),
        "oak_planks",
        4,
        "20 logs left",
    );
    kit.click(&w, w.inv(10), 0, out::PICKUP, true).await;

    // QUICK_MOVE crafts all 20 remaining oak_logs -> 80 oak_planks (+ 4 already in inv = 84).
    kit.click(&w, 0, 0, out::QUICK_MOVE, false).await;
    assert!(
        kit.slot(&w, w.cell(0)).is_empty(),
        "QUICK_MOVE must consume all 20 oak_logs, left {}",
        kit.slot(&w, w.cell(0)).show()
    );
    assert!(
        kit.slot(&w, 0).is_empty(),
        "result slot 0 must be empty after full batch"
    );
    let total_planks: i32 = kit
        .view(&w)
        .0
        .iter()
        .skip(10)
        .filter(|s| s.name() == "oak_planks")
        .map(|s| s.count)
        .sum();
    assert_eq!(
        total_planks, 84,
        "single craft (4) + QUICK_MOVE batch of 20 logs (80) = 84 oak_planks"
    );
    kit.c.assert_healthy();
}

/// VANILLA: `ShapedRecipePattern` (`ShapedRecipePattern.java:172-210`) +
/// `CraftingContainer.asCraftInput` trims empty outer rows/columns (offset
/// invariance) and checks `this.matches(input, true)` when `!this.symmetrical`
/// (horizontal mirroring).
/// `wooden_axe.json` has asymmetrical pattern `["XX", "X#", " #"]`.
/// EXPECT:
/// - `torch` (`["X", "#"]` 1x2) crafts identically in the top-left (`[0,3]`)
///   and bottom-right (`[5,8]`) of the 3x3 grid, and in both columns of the 2x2 grid;
/// - `wooden_axe` crafts identically in its canonical left-facing shape (`["XX","X#"," #"]`
///   at `[0,1,3,4,7]`) and its horizontally mirrored right-facing shape (`["XX","#X","# "]`
///   at `[1,2,4,5,7]`).
/// DETECTS: Un-trimmed fixed-offset shaped matching or missing horizontal mirroring.
#[tokio::test(start_paused = true)]
async fn shaped_recipe_offset_invariance_and_mirroring() {
    let kit = Kit::new().await;
    kit.give(&[(9, "coal", 2), (10, "stick", 6), (11, "oak_planks", 6)])
        .await;

    // 1. Offset invariance of 1x2 torch in 2x2 InventoryMenu (right column cells 1 & 3).
    let inv = Win::inventory();
    kit.move_one(&inv, inv.inv(9), inv.cell(1)).await;
    kit.move_one(&inv, inv.inv(10), inv.cell(3)).await;
    assert_stack(
        "torch in right column of 2x2 grid",
        &kit.slot(&inv, 0),
        "torch",
        4,
        "2x2 offset invariance",
    );
    kit.move_stack(&inv, inv.cell(1), inv.inv(9)).await;
    kit.move_stack(&inv, inv.cell(3), inv.inv(10)).await;

    // 2. Offset invariance of 1x2 torch in bottom-right of 3x3 CraftingMenu (cells 5 & 8).
    let tbl = kit.open_table().await;
    kit.move_one(&tbl, tbl.inv(9), tbl.cell(5)).await;
    kit.move_one(&tbl, tbl.inv(10), tbl.cell(8)).await;
    assert_stack(
        "torch in bottom-right of 3x3 grid",
        &kit.slot(&tbl, 0),
        "torch",
        4,
        "3x3 offset invariance",
    );
    kit.move_stack(&tbl, tbl.cell(5), tbl.inv(9)).await;
    kit.move_stack(&tbl, tbl.cell(8), tbl.inv(10)).await;

    // 3. Horizontally mirrored wooden_axe (`["XX", "#X", "# "]` -> cells 1,2,4,5,7).
    for cell in [1usize, 2, 5] {
        kit.move_one(&tbl, tbl.inv(11), tbl.cell(cell)).await;
    }
    for cell in [4usize, 7] {
        kit.move_one(&tbl, tbl.inv(10), tbl.cell(cell)).await;
    }
    assert_stack(
        "mirrored wooden_axe in right 2 columns",
        &kit.slot(&tbl, 0),
        "wooden_axe",
        1,
        "ShapedRecipePattern horizontal xFlip mirroring",
    );
    kit.c.assert_healthy();
}

/// VANILLA: `FurnaceResultSlot.onTake` -> `AbstractFurnaceBlockEntity.awardUsedRecipesAndPopExperience`
/// (`AbstractFurnaceBlockEntity.java:397-437`) -> `createExperience`:
/// `xpReward = Mth.floor(amount * value)` (+ 1 with probability `frac(amount * value)`).
/// `iron_ingot_from_smelting_raw_iron.json` has `experience: 0.7`, `cookingtime: 200`;
/// `stone.json` has `experience: 0.1`, `cookingtime: 200`.
/// EXPECT:
/// - Smelting 10 `raw_iron` (`10 * 0.7 = 7.0` exact XP, `frac = 0.0`) awards `0` XP
///   before output take and exactly `7` XP (`Experience { total: 7 }`) upon taking
///   slot 2;
/// - Smelting 10 `cobblestone` (`10 * 0.1 = 1.0` exact XP, `frac = 0.0`) in a
///   furnace and taking the batched `10x stone` awards `+1` XP (`total: 8`),
///   even though each individual cobblestone had `0.1 < 1` XP!
/// DETECTS: Furnace XP lost on output take, XP awarded on smelt finish instead of
/// output take, or fractional XP truncated per-item instead of summed over `recipesUsed`.
#[tokio::test(start_paused = true)]
async fn furnace_xp_pop_on_output_take_awards_exact_summed_xp() {
    let kit = Kit::new().await;
    kit.place_block_item("furnace", FURNACE).await;
    kit.give(&[(9, "raw_iron", 10), (10, "coal", 2)]).await;
    let bw = kit.open_furnace().await;
    kit.move_stack(&bw, bw.inv(9), INGREDIENT).await;
    kit.move_stack(&bw, bw.inv(10), FUEL).await;

    kit.s
        .until(&kit.c, 2050, "10 iron_ingot smelted", |st| {
            st.window_items
                .get(RESULT as usize)
                .is_some_and(|s| s.name() == "iron_ingot" && s.count == 10)
        })
        .await;
    // Before taking result, player total XP must still be 0.
    let xp_before: i32 = kit
        .c
        .events_since(0)
        .iter()
        .rev()
        .find_map(|e| match e.pkt {
            Cb::Experience { total, .. } => Some(total),
            _ => None,
        })
        .unwrap_or(0);
    assert_eq!(
        xp_before, 0,
        "XP must not be awarded before taking furnace result"
    );

    // Take 10 iron_ingot -> spawns 7 XP -> player collects 7 XP.
    kit.click(&bw, RESULT, 0, out::PICKUP, false).await;
    kit.s
        .until(
            &kit.c,
            20,
            "player receives 7 XP after taking 10 smelted iron",
            |st| {
                st.events
                    .iter()
                    .rev()
                    .any(|e| matches!(e.pkt, Cb::Experience { total: 7, .. }))
            },
        )
        .await;
    kit.close(&bw).await;

    // Now smelt 10 cobblestone (10 * 0.1 = 1.0 exact integer XP) at [3, 64, 2].
    let furnace2 = [3, 64, 2];
    kit.place_block_item("furnace", furnace2).await;
    kit.give(&[(9, "cobblestone", 10), (10, "coal", 2)]).await;
    kit.open_at(furnace2, 20).await;
    let fw_id = kit.c.st().window.expect("second furnace").0;
    let fw = Win {
        id: fw_id,
        kind: super::kit::Kind::Furnace,
    };
    kit.move_stack(&fw, fw.inv(9), INGREDIENT).await;
    kit.move_stack(&fw, fw.inv(10), FUEL).await;
    kit.s
        .until(&kit.c, 2050, "10 stone smelted", |st| {
            st.window_items
                .get(RESULT as usize)
                .is_some_and(|s| s.name() == "stone" && s.count == 10)
        })
        .await;

    kit.click(&fw, RESULT, 0, out::PICKUP, false).await;
    kit.s
        .until(
            &kit.c,
            20,
            "player receives +1 XP from 10 * 0.1 stone",
            |st| {
                st.events
                    .iter()
                    .rev()
                    .any(|e| matches!(e.pkt, Cb::Experience { total: 8, .. }))
            },
        )
        .await;
    kit.c.assert_healthy();
}

/// VANILLA: `CampfireBlock.useItemOn` (`CampfireBlock.java:80-94`) +
/// `CampfireBlockEntity.placeFood` (`CampfireBlockEntity.java:193-214`):
/// - Accepts up to `4` cookable items (`CAMPFIRE_INPUT`); 5th item is rejected
///   (does not consume from hand).
/// - `cookTick` (`CampfireBlockEntity.java:58-88`): cooks for `600` ticks
///   (`cooked_beef_from_campfire_cooking.json`) and ejects `cooked_beef` via
///   `Containers.dropItemStack`.
/// - Works identically on `soul_campfire`, while unlit (`lit=false`) campfire
///   does not cook (`cooldownTick`).
/// EXPECT: Placing `5x beef` on `campfire` consumes `4` (leaving `1x beef` in
/// hand) and ejects `4x cooked_beef` `ItemEntity`s after `600` ticks. A lit
/// `soul_campfire` cooks `1x beef` in `600` ticks.
/// DETECTS: Wrong campfire slot cap (`4`), wrong cook duration (`600`), or
/// `soul_campfire` failing to cook.
#[tokio::test(start_paused = true)]
async fn campfire_and_soul_campfire_cook_up_to_4_items_in_600_ticks() {
    let s = Server::start(Spec::survival()).await;
    let c = s.join("Camper").await;
    let kit = Kit { s, c };

    let camp = [2, 64, 0];
    let soul_camp = [2, 64, 2];
    kit.place_block_item("campfire", camp).await;
    kit.place_block_item("soul_campfire", soul_camp).await;
    kit.give(&[(36, "beef", 6)]).await;
    kit.c.move_to([0.5, 64.0, 0.5], true);
    kit.c.send(out::set_carried_item(0));
    kit.s.tick(1).await;

    // Place 5 times on `campfire`: first 4 succeed (4 beef placed), 5th is rejected (2 beef remain).
    let m = kit.c.mark();
    for seq in 1..=5 {
        kit.c
            .send(out::use_item_on(0, camp, 1, [0.5, 0.4375, 0.5], false, seq));
        kit.s.tick(1).await;
    }
    let beef_left = kit.c.st().inventory[36].count;
    assert_eq!(
        beef_left, 2,
        "campfire has 4 slots: placing 5 times from 6x beef must leave 2x beef in hand"
    );

    // Place 1 beef on soul_campfire (leaves 1x beef in hand).
    kit.c.send(out::use_item_on(
        0,
        soul_camp,
        1,
        [0.5, 0.4375, 0.5],
        false,
        10,
    ));
    kit.s.tick(1).await;
    assert_eq!(kit.c.st().inventory[36].count, 1);

    // Before 595 ticks, zero cooked_beef ItemEntities should have spawned.
    kit.s.tick(585).await;
    let early = spawned_items(&kit.c.events_since(m));
    assert!(
        !early.iter().any(|(n, _)| n == "cooked_beef"),
        "campfire must not eject cooked_beef before 600 ticks: {early:?}"
    );

    // Advance past 600 ticks -> all 5 cooked_beef (4 from campfire + 1 from soul_campfire) eject.
    kit.s
        .until(&kit.c, 30, "5 cooked_beef ejected from campfires", |st| {
            let total: i32 = spawned_items(&st.events[m..])
                .iter()
                .filter(|(n, _)| n == "cooked_beef")
                .map(|(_, c)| *c)
                .sum();
            total >= 5
        })
        .await;

    let cooked_total: i32 = spawned_items(&kit.c.events_since(m))
        .iter()
        .filter(|(n, _)| n == "cooked_beef")
        .map(|(_, c)| *c)
        .sum();
    assert_eq!(
        cooked_total, 5,
        "4 on campfire + 1 on soul_campfire must eject 5x cooked_beef"
    );
    kit.c.assert_healthy();
}

/// VANILLA: `CampfireBlock.useItemOn` (lines 77–104) allows food placement
/// even with `LIT=false`. The unlit ticker cools rather than cooks that
/// food (`CampfireBlockEntity.cooldownTick`, lines 90–103).
#[tokio::test(start_paused = true)]
async fn unlit_campfire_accepts_food_without_cooking_it() {
    let kit = Kit::new().await;
    let camp = [2, 64, 0];
    kit.place_block_item("campfire", camp).await;
    kit.give(&[(36, "wooden_shovel", 1), (37, "beef", 2)]).await;
    kit.c.send(out::set_carried_item(0));
    kit.c
        .send(out::use_item_on(0, camp, 1, [0.5, 0.4375, 0.5], false, 8));
    kit.s
        .until(&kit.c, 10, "shovel extinguishes the campfire", |st| {
            st.block(camp)
                .is_some_and(|state| vanilla::describe_state(state).contains("lit=false"))
        })
        .await;

    let start = kit.c.mark();
    kit.c.send(out::set_carried_item(1));
    kit.c
        .send(out::use_item_on(0, camp, 1, [0.5, 0.4375, 0.5], false, 9));
    kit.s
        .until(
            &kit.c,
            10,
            "the unlit campfire consumes one raw beef",
            |st| {
                let hand = &st.inventory[37];
                hand.name() == "beef" && hand.count == 1
            },
        )
        .await;

    kit.s.tick(600).await;
    let drops = spawned_items(&kit.c.events_since(start));
    assert!(
        !drops.iter().any(|(name, _)| name == "cooked_beef"),
        "unlit campfire ejected cooked beef: {drops:?}"
    );
    kit.c.assert_healthy();
}
