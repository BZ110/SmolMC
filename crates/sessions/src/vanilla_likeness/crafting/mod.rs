//! Crafting, smelting and recipe-book parity.
//!
//! VANILLA SOURCE (paths relative to `unz/net/minecraft/`)
//! - Menus: `world/inventory/CraftingMenu.java`, `InventoryMenu.java`,
//!   `AbstractCraftingMenu.java`, `ResultSlot.java`, `AbstractContainerMenu.java`
//!   (`doClick`, `broadcastChanges`, `broadcastFullState`),
//!   `server/network/ServerGamePacketListenerImpl.java` (`handleContainerClick`,
//!   `handlePlaceRecipe`), `server/level/ServerPlayer.java` (`openMenu`,
//!   `nextContainerCounter`, `doCloseContainer`, `containerSynchronizer`).
//! - Matching: `world/item/crafting/ShapedRecipePattern.java`,
//!   `ShapedRecipe.java`, `ShapelessRecipe.java`, `TransmuteRecipe.java`,
//!   `CraftingInput.java`, `Ingredient.java`.
//! - Furnaces: `world/level/block/entity/AbstractFurnaceBlockEntity.java`,
//!   `world/inventory/AbstractFurnaceMenu.java`, `FurnaceFuelSlot.java`,
//!   `FurnaceResultSlot.java`; fuel burn times are the item component
//!   `cooking_fuel` (`world/item/Items.java` `.cookingFuel(...)`) resolved from
//!   `data/minecraft/context_int_provider/cooking/*.json`.
//! - Data: `data/minecraft/recipe/*.json`, `data/minecraft/tags/item/*.json`,
//!   reduced by `scripts/vanilla_likeness/crafting_derive.py` into
//!   `generated_recipes.rs`.
//!
//! Status: every test here is NEWLY AUTHORED and AWAITING INDEPENDENT
//! VALIDATION. See `docs/vanilla-likeness/areas/crafting.md`.

/// One generated crafting case: a vanilla recipe file, a grid width (3 =
/// crafting table, 2 = player inventory grid) and the exact items placed
/// row-major from the top-left cell.
#[derive(Debug)]
pub struct CraftCase {
    pub recipe: &'static str,
    pub variant: &'static str,
    pub width: usize,
    pub grid: &'static [&'static str],
    pub result: &'static str,
    pub count: i32,
    /// `Item.craftRemainder` of each grid cell's item ("" = none).
    pub remainders: &'static [&'static str],
    /// The result vanilla shows after the take, when the remainders alone
    /// match a recipe (None = empty result slot).
    pub after: Option<(&'static str, i32)>,
    /// Data component types the recipe result patch carries.
    pub components: &'static [&'static str],
}
#[derive(Debug)]
pub struct SmeltCase {
    pub recipe: &'static str,
    pub block: &'static str,
    pub input: &'static str,
    pub result: &'static str,
    pub count: i32,
    pub cook: i32,
    pub xp: f32,
}
#[derive(Debug)]
pub struct FuelCase {
    pub item: &'static str,
    pub provider: &'static str,
    pub burn: i32,
    pub burn_fast: i32,
    pub remainder: Option<&'static str>,
}

/// Per-recipe crafting tests generated from `data/minecraft/recipe/*.json`.
///
/// VANILLA: `CraftingMenu.slotChangedCraftingGrid` (and the same function for
///   `InventoryMenu.slotsChanged`) looks the trimmed `CraftingInput` up with
///   `RecipeManager.getRecipeFor(RecipeType.CRAFTING, ...)` and sends
///   `ClientboundContainerSetSlotPacket(containerId, stateId, 0, result)`
///   after every grid change; `ResultSlot.onTake` removes one item from every
///   non-empty grid cell and puts `Item.craftRemainder` back
///   (`CraftingRecipe.defaultCraftingReminder`).
/// PATH: fixture inventory (one item per source slot) → crafting table placed
///   by fixture and opened with ServerboundUseItemOn (variants `table`,
///   `table_alt`) or the open player inventory (variant `inv`, window 0) →
///   per cell: PICKUP left on the source slot, PICKUP left on the grid slot
///   (predictions sent as the vanilla client computes them) → result slot →
///   PICKUP left on slot 0 with *no* predicted slots, so a vanilla server
///   must report every slot the take changed.
/// EXPECT: result slot = recipe `result.id` × `result.count` (default 1),
///   with no component patch unless the recipe result declares components;
///   after the take the cursor holds exactly that stack, every grid cell is
///   empty or its craft remainder, every source slot is empty and slot 0
///   shows `after` (empty unless the remainders form a recipe).
/// WHY: per case the source is the recipe file named in the test
///   (`<variant>_<recipe id>`): `table` uses the first item of each
///   ingredient/tag, `table_alt` the last, `inv` the first in the 2x2 grid.
/// DETECTS: unsupported recipes/items (MISSING), wrong result item/count,
///   tag ingredients only matching some members, results that ignore the
///   2x2 grid, wrong consumption, missing bucket/bottle remainders.
/// LIMITS: inputs that also match another recipe with a different result
///   are not generated (none found by the generator besides `map_cloning`);
///   special recipes are not generated (see the area document).
macro_rules! craft_tests {
    ($($name:ident => $idx:expr;)*) => {
        $(
            #[tokio::test(start_paused = true)]
            async fn $name() {
                crate::vanilla_likeness::crafting::recipes::run_craft(&crate::vanilla_likeness::crafting::generated_recipes::CRAFT[$idx]).await;
            }
        )*
    };
}
/// Per-recipe furnace tests generated from the smelting/blasting/smoking
/// recipe files.
///
/// VANILLA: `AbstractFurnaceBlockEntity.setItem(0, ..)` sets
///   `cookingTotalTime = getTotalCookTime` (`ceil(cookingtime /
///   speedMultiplier)`; speed 1.0 before any fuel burned); `serverTick`
///   lights on fuel, increments `cookingTimer` each lit tick and at
///   `cookingTimer >= cookingTotalTime` moves `result` into slot 2 and
///   shrinks the input (`burn`). Data slots (AbstractFurnaceBlockEntity
///   `dataAccess`): 0 litTimeRemaining, 1 litTotalTime, 2 cookingTimer,
///   3 cookingTotalTime, sent as ClientboundContainerSetData by
///   `broadcastChanges`.
/// PATH: furnace item placed by the player (ServerboundUseItemOn on the
///   ground) → opened → input then coal moved into slots 0 and 1 with PICKUP
///   clicks → ticks.
/// EXPECT: data 3 = cookingtime right after the input is inserted (furnace:
///   speed 1.0; fast blocks see `cookingtime` until the first fuel is lit);
///   the result `result.id` × `result.count` appears in slot 2 exactly
///   `cookingTotalTime - 1` ticks after the tick data 0 first became nonzero
///   (the lighting tick already counts as cooking tick 1); input count
///   drops by one.
/// WHY: per case the recipe file is named in the test; the furnace type is
///   the recipe type's block (smelting → furnace, blasting → blast_furnace,
///   smoking → smoker). For fast blocks lighting rescales the total to
///   `ceil(cookingtime / 2.0)` (speed_default.json → fast_speed_multiplier
///   2.0) with `cookingTimer = ceil(0/total) = 0` before the increment.
/// DETECTS: unsupported recipes/furnace types, wrong cook times, results,
///   counts, off-by-one cook completion.
/// LIMITS: both tick stamps are observed through the same per-tick
///   broadcast, so a constant delivery offset cancels out.
macro_rules! smelt_tests {
    ($($name:ident => $idx:expr;)*) => {
        $(
            #[tokio::test(start_paused = true)]
            async fn $name() {
                crate::vanilla_likeness::crafting::smelting::run_smelt(&crate::vanilla_likeness::crafting::generated_recipes::SMELT[$idx]).await;
            }
        )*
    };
}
/// Per-fuel furnace tests generated from every `.cookingFuel(...)` item in
/// `world/item/Items.java`.
///
/// VANILLA: `AbstractFurnaceBlockEntity.serverTick` (not lit, ingredient
///   with a burnable recipe, fuel present): `litTimeRemaining = litTotalTime
///   = getBurnDuration(fuel)` (`cooking_fuel.burn_time` resolved in the
///   furnace's loot context), then `consumeFuel`: shrink by one and, when the
///   stack empties, replace it with `craftRemainder` (lava bucket → bucket).
/// PATH: furnace placed by the player, opened, cobblestone (recipe
///   `stone.json`, smelting) into slot 0 (blast furnace: raw_iron,
///   `iron_ingot_from_blasting_raw_iron.json`; smoker: beef,
///   `cooked_beef_from_smoking.json`), one fuel item into slot 1.
/// EXPECT: the first nonzero ContainerSetData 1 (litTotalTime) and the first
///   nonzero data 0 equal the burn time; afterwards the fuel slot is empty, or
///   holds the remainder.
/// WHY: burn time = `div(left, conditional(block/fast_cooking ? 2 : 1))`
///   (context_int_provider/cooking/<provider>.json, Java int division); the
///   provider file is named per case. `predicate/block/fast_cooking.json`
///   lists smoker and blast_furnace.
/// DETECTS: missing fuels, wrong burn times, missing bucket remainder,
///   fuel not consumed.
macro_rules! fuel_tests {
    ($($name:ident => $idx:expr, $block:expr;)*) => {
        $(
            #[tokio::test(start_paused = true)]
            async fn $name() {
                crate::vanilla_likeness::crafting::smelting::run_fuel(&crate::vanilla_likeness::crafting::generated_recipes::FUELS[$idx], $block).await;
            }
        )*
    };
}
pub(crate) use {craft_tests, fuel_tests, smelt_tests};

pub mod generated_recipes;
pub mod kit;
pub mod wire;

mod book;
mod brewing_catalog;
mod dye_catalog;
mod furnace;
mod menus;
mod recipes;
mod semantics;
mod smelting;
