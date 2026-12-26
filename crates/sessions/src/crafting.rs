//! Authoritative crafting inputs for both vanilla menu sizes. The result is a
//! projection and never owns an item.
use crate::crafting_db::{self, Recipe};
use crate::inventory::{Inventory, SlotAccess, apply_drag, insert_slots, pickup_all, pickup_stack};
use smolmc_protocol_777::{
    pvp::{self, Item},
    recipes::{self, Category, Display},
};

const PLAYER_START: usize = 10;
const SLOT_COUNT: usize = PLAYER_START + 36;
pub(crate) const LOGS: &[i32] = &[163, 178, 190, 203];
pub(crate) const PLANKS: &[i32] = &[63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74, 75];
const OAK_PLANKS: &[i32] = &[63];
const STICKS: &[i32] = &[1060];
const STONE: &[i32] = &[9, 62, 1537];
const IRON: &[i32] = &[1018];
const DIAMOND: &[i32] = &[1012];
const GOLD: &[i32] = &[1022];
const COPPER: &[i32] = &[1020];
const COAL: &[i32] = &[1010, 1011];
const COAL_ONLY: &[i32] = &[1010];
const COAL_BLOCK: &[i32] = &[112];
const IRON_BLOCK: &[i32] = &[119];
const COPPER_BLOCK: &[i32] = &[120];
const GOLD_BLOCK: &[i32] = &[128];
const DIAMOND_BLOCK: &[i32] = &[129];
const COBBLE_ONLY: &[i32] = &[62];
const STONE_ONLY: &[i32] = &[1];
const SAND: &[i32] = &[88, 91];
const TORCH: &[i32] = &[395];
const WHITE_WOOL: &[i32] = &[250];
const STRING: &[i32] = &[1062];
const FLINT: &[i32] = &[1096];
const FEATHER: &[i32] = &[1063];
const GUNPOWDER: &[i32] = &[1064];
const IRON_NUGGET: &[i32] = &[1456];
const WHEAT: &[i32] = &[1066];
const APPLE: &[i32] = &[1007];
const BONE: &[i32] = &[1216];
const EMPTY: &[i32] = &[];

static RECIPES: [Display; 73] = [
    Display {
        width: 1,
        height: 1,
        ingredients: &[LOGS],
        output: 63,
        count: 4,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 1,
        height: 2,
        ingredients: &[PLANKS, PLANKS],
        output: 1060,
        count: 4,
        category: Category::Misc,
    },
    Display {
        width: 2,
        height: 2,
        ingredients: &[PLANKS; 4],
        output: 405,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            STONE, STONE, STONE, EMPTY, STICKS, EMPTY, EMPTY, STICKS, EMPTY,
        ],
        output: 1037,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            PLANKS, PLANKS, PLANKS, EMPTY, STICKS, EMPTY, EMPTY, STICKS, EMPTY,
        ],
        output: 1027,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[IRON, IRON, IRON, EMPTY, STICKS, EMPTY, EMPTY, STICKS, EMPTY],
        output: 1047,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            STONE, STONE, STONE, STONE, EMPTY, STONE, STONE, STONE, STONE,
        ],
        output: 407,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 1,
        height: 2,
        ingredients: &[COAL, STICKS],
        output: 395,
        count: 4,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            PLANKS, PLANKS, PLANKS, PLANKS, EMPTY, PLANKS, PLANKS, PLANKS, PLANKS,
        ],
        output: 404,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[PLANKS, PLANKS, STICKS],
        output: 1025,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[STONE, STONE, STICKS],
        output: 1035,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[IRON, IRON, STICKS],
        output: 1045,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[PLANKS, STICKS, STICKS],
        output: 1026,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[STONE, STICKS, STICKS],
        output: 1036,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[IRON, STICKS, STICKS],
        output: 1046,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[PLANKS, PLANKS, PLANKS, STICKS, EMPTY, STICKS],
        output: 1028,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[STONE, STONE, STONE, STICKS, EMPTY, STICKS],
        output: 1038,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[IRON, IRON, IRON, STICKS, EMPTY, STICKS],
        output: 1048,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[DIAMOND, DIAMOND, STICKS],
        output: 1050,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[DIAMOND, STICKS, STICKS],
        output: 1051,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            DIAMOND, DIAMOND, DIAMOND, EMPTY, STICKS, EMPTY, EMPTY, STICKS, EMPTY,
        ],
        output: 1052,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[DIAMOND, DIAMOND, DIAMOND, STICKS, EMPTY, STICKS],
        output: 1053,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[IRON, IRON, IRON, IRON, EMPTY, IRON],
        output: 1080,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[IRON, EMPTY, IRON, IRON, IRON, IRON, IRON, IRON, IRON],
        output: 1081,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[IRON, IRON, IRON, IRON, EMPTY, IRON, IRON, EMPTY, IRON],
        output: 1082,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[IRON, EMPTY, IRON, IRON, EMPTY, IRON],
        output: 1083,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[DIAMOND, DIAMOND, DIAMOND, DIAMOND, EMPTY, DIAMOND],
        output: 1084,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            DIAMOND, EMPTY, DIAMOND, DIAMOND, DIAMOND, DIAMOND, DIAMOND, DIAMOND, DIAMOND,
        ],
        output: 1085,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            DIAMOND, DIAMOND, DIAMOND, DIAMOND, EMPTY, DIAMOND, DIAMOND, EMPTY, DIAMOND,
        ],
        output: 1086,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[DIAMOND, EMPTY, DIAMOND, DIAMOND, EMPTY, DIAMOND],
        output: 1087,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[OAK_PLANKS; 6],
        output: 889,
        count: 3,
        category: Category::Redstone,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[COAL_ONLY; 9],
        output: 112,
        count: 1,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[COAL_BLOCK],
        output: 1010,
        count: 9,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[IRON; 9],
        output: 119,
        count: 1,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[IRON_BLOCK],
        output: 1018,
        count: 9,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[DIAMOND; 9],
        output: 129,
        count: 1,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[DIAMOND_BLOCK],
        output: 1012,
        count: 9,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[GOLD; 9],
        output: 128,
        count: 1,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[GOLD_BLOCK],
        output: 1022,
        count: 9,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[COPPER; 9],
        output: 120,
        count: 1,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[COPPER_BLOCK],
        output: 1020,
        count: 9,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 1,
        ingredients: &[OAK_PLANKS; 3],
        output: 341,
        count: 6,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 3,
        height: 1,
        ingredients: &[COBBLE_ONLY; 3],
        output: 360,
        count: 6,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 3,
        height: 1,
        ingredients: &[STONE_ONLY; 3],
        output: 355,
        count: 6,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            OAK_PLANKS, EMPTY, EMPTY, OAK_PLANKS, OAK_PLANKS, EMPTY, OAK_PLANKS, OAK_PLANKS,
            OAK_PLANKS,
        ],
        output: 515,
        count: 4,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            COBBLE_ONLY,
            EMPTY,
            EMPTY,
            COBBLE_ONLY,
            COBBLE_ONLY,
            EMPTY,
            COBBLE_ONLY,
            COBBLE_ONLY,
            COBBLE_ONLY,
        ],
        output: 409,
        count: 4,
        category: Category::BuildingBlocks,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[OAK_PLANKS; 6],
        output: 911,
        count: 2,
        category: Category::Redstone,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            STICKS, EMPTY, STICKS, STICKS, STICKS, STICKS, STICKS, EMPTY, STICKS,
        ],
        output: 408,
        count: 3,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[
            OAK_PLANKS, STICKS, OAK_PLANKS, OAK_PLANKS, STICKS, OAK_PLANKS,
        ],
        output: 417,
        count: 3,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[STICKS, OAK_PLANKS, STICKS, STICKS, OAK_PLANKS, STICKS],
        output: 932,
        count: 1,
        category: Category::Redstone,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[WHITE_WOOL, WHITE_WOOL, WHITE_WOOL, PLANKS, PLANKS, PLANKS],
        output: 1219,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[IRON],
        output: 1456,
        count: 9,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[IRON_NUGGET; 9],
        output: 1018,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            IRON_NUGGET,
            IRON_NUGGET,
            IRON_NUGGET,
            IRON_NUGGET,
            TORCH,
            IRON_NUGGET,
            IRON_NUGGET,
            IRON_NUGGET,
            IRON_NUGGET,
        ],
        output: 1515,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            GUNPOWDER, SAND, GUNPOWDER, SAND, GUNPOWDER, SAND, GUNPOWDER, SAND, GUNPOWDER,
        ],
        output: 853,
        count: 1,
        category: Category::Redstone,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            PLANKS, IRON, PLANKS, PLANKS, PLANKS, PLANKS, EMPTY, PLANKS, EMPTY,
        ],
        output: 1446,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            EMPTY, STICKS, STRING, STICKS, EMPTY, STRING, EMPTY, STICKS, STRING,
        ],
        output: 1008,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 3,
        ingredients: &[FLINT, STICKS, FEATHER],
        output: 1009,
        count: 4,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 1,
        ingredients: &[IRON, FLINT],
        output: 1005,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 3,
        height: 1,
        ingredients: &[WHEAT; 3],
        output: 1067,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[GOLD, GOLD, GOLD, GOLD, APPLE, GOLD, GOLD, GOLD, GOLD],
        output: 1100,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 2,
        ingredients: &[IRON, EMPTY, IRON, EMPTY, IRON, EMPTY],
        output: 1128,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 3,
        height: 3,
        ingredients: &[
            EMPTY, EMPTY, STICKS, EMPTY, STICKS, STRING, STICKS, EMPTY, STRING,
        ],
        output: 1186,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[PLANKS, PLANKS, EMPTY, STICKS, EMPTY, STICKS],
        output: 1029,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[STONE, STONE, EMPTY, STICKS, EMPTY, STICKS],
        output: 1039,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[IRON, IRON, EMPTY, STICKS, EMPTY, STICKS],
        output: 1049,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 2,
        height: 3,
        ingredients: &[DIAMOND, DIAMOND, EMPTY, STICKS, EMPTY, STICKS],
        output: 1054,
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[BONE],
        output: 1215,
        count: 3,
        category: Category::Misc,
    },
    Display {
        width: 2,
        height: 2,
        ingredients: &[EMPTY, IRON, IRON, EMPTY],
        output: 1255, // shears
        count: 1,
        category: Category::Equipment,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[&[302]], // poppy
        output: 1213,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[&[298]], // dandelion
        output: 1203,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[&[311]], // cornflower
        output: 1210,
        count: 1,
        category: Category::Misc,
    },
    Display {
        width: 1,
        height: 1,
        ingredients: &[&[1215]], // bone meal
        output: 1199,
        count: 1,
        category: Category::Misc,
    },
];

pub(crate) fn book() -> Vec<u8> {
    recipes::book(&RECIPES)
}

#[derive(Clone, Copy)]
pub(crate) enum Grid {
    Personal,
    Table,
}

impl Grid {
    fn width(self) -> usize {
        match self {
            Self::Personal => 2,
            Self::Table => 3,
        }
    }

    fn cells(self) -> &'static [usize] {
        match self {
            // Use the top-left 2×2 of the existing, checkpointed input store.
            Self::Personal => &[0, 1, 3, 4],
            Self::Table => &[0, 1, 2, 3, 4, 5, 6, 7, 8],
        }
    }

    fn recipe(self, grid: &[Item; 9]) -> Option<&'static Display> {
        let width = self.width();
        let (mut left, mut top, mut right, mut bottom) = (width, width, 0, 0);
        for (i, &cell) in self.cells().iter().enumerate() {
            if grid[cell] != Item::Empty {
                left = left.min(i % width);
                right = right.max(i % width);
                top = top.min(i / width);
                bottom = bottom.max(i / width);
            }
        }
        if left > right || top > bottom {
            return None;
        }
        let recipe_w = right - left + 1;
        let recipe_h = bottom - top + 1;
        RECIPES.iter().find(|recipe| {
            recipe.width == recipe_w
                && recipe.height == recipe_h
                && [false, true].into_iter().any(|mirror| {
                    recipe.ingredients.iter().enumerate().all(|(i, ids)| {
                        let col = if mirror {
                            recipe.width - 1 - (i % recipe.width)
                        } else {
                            i % recipe.width
                        };
                        let cell = self.cells()[(top + i / recipe.width) * width + left + col];
                        if ids.is_empty() {
                            grid[cell] == Item::Empty
                        } else {
                            ids.contains(&grid[cell].id())
                        }
                    })
                })
        })
    }

    pub fn click(self, player: &mut Inventory, state: i32, slot: usize, button: u8, kind: u8) {
        if state < 0 {
            return;
        }
        player.clear_drag();
        if slot == 0 && state != player.revision {
            return;
        }
        let changed = if slot == 0 {
            button <= 1 && matches!(kind, 0 | 1) && take_output(player, self, kind == 1)
        } else if let Some(&cell) = self.cells().get(slot - 1) {
            match kind {
                0 if button <= 1 => {
                    let grid = player
                        .crafting
                        .get_or_insert_with(|| Box::new([Item::Empty; 9]));
                    pickup_stack(&mut grid[cell], &mut player.cursor, button, false)
                }
                1 if button <= 1 => {
                    let stack = player.crafting_grid()[cell];
                    let remaining = player.insert_range(stack, (9..45).rev());
                    if let Some(grid) = player.crafting.as_mut() {
                        grid[cell] = remaining;
                    }
                    stack != remaining
                }
                2 if button <= 8 || button == 40 => {
                    let target = if button == 40 {
                        45
                    } else {
                        36 + button as usize
                    };
                    let current = player.crafting_grid()[cell];
                    let hotbar = player.slots[target];
                    if current == hotbar {
                        false
                    } else {
                        let grid = player
                            .crafting
                            .get_or_insert_with(|| Box::new([Item::Empty; 9]));
                        grid[cell] = hotbar;
                        player.slots[target] = current;
                        true
                    }
                }
                6 if button == 0 => {
                    let mut cursor = player.cursor;
                    let mut access = GridAndPlayer {
                        cells: self.cells(),
                        crafting: &mut player.crafting,
                        slots: &mut player.slots,
                    };
                    let player_slots = match self {
                        Self::Personal => 37,
                        Self::Table => 36,
                    };
                    let changed =
                        pickup_all(&mut cursor, self.cells().len() + player_slots, &mut access);
                    player.cursor = cursor;
                    changed
                }
                _ => false,
            }
        } else {
            false
        };
        if changed {
            player.changed();
        }
    }

    pub fn place_recipe(
        self,
        player: &mut Inventory,
        window: i32,
        id: i32,
        max: bool,
    ) -> Option<Vec<u8>> {
        let recipe = RECIPES.get(id as usize)?;
        if recipe.width > self.width() || recipe.height > self.width() {
            return None;
        }
        let mut slots = player.slots;
        let mut grid = *player.crafting_grid();
        let active_inputs = self.cells().iter().map(|&cell| grid[cell]);
        let count = if self
            .recipe(&grid)
            .is_some_and(|active| std::ptr::eq(active, recipe))
        {
            active_inputs
                .filter(|item| *item != Item::Empty)
                .map(Item::count)
                .min()
                .unwrap()
                + 1
        } else {
            1
        };
        for &cell in self.cells() {
            if insert_slots(&mut slots, grid[cell], (9..45).rev()) != Item::Empty {
                return Some(recipes::ghost(window, recipe));
            }
            grid[cell] = Item::Empty;
        }
        let mut chosen = None;
        if max {
            // A cell can hold at most 64. Feasibility decreases as the requested count rises.
            let (mut low, mut high) = (1, 64);
            while low <= high {
                let mid = (low + high) / 2;
                if let Some(placement) = self.fill(slots, grid, recipe, mid) {
                    chosen = Some(placement);
                    low = mid + 1;
                } else {
                    high = mid - 1;
                }
            }
        } else if count <= 64 {
            chosen = self.fill(slots, grid, recipe, count);
        }
        if let Some((slots, grid)) = chosen {
            if player.slots != slots || *player.crafting_grid() != grid {
                player.slots = slots;
                player.crafting = Some(Box::new(grid));
                player.changed();
            }
            None
        } else if count > 1 {
            None // the already matching grid can still craft
        } else {
            Some(recipes::ghost(window, recipe))
        }
    }

    fn fill(
        self,
        mut slots: [Item; 46],
        mut grid: [Item; 9],
        recipe: &Display,
        count: u8,
    ) -> Option<([Item; 46], [Item; 9])> {
        for (i, ids) in recipe
            .ingredients
            .iter()
            .enumerate()
            .filter(|(_, ids)| !ids.is_empty())
        {
            let id = ids.iter().copied().find(|&id| {
                slots[9..45]
                    .iter()
                    .filter(|item| item.id() == id)
                    .map(|item| u16::from(item.count()))
                    .sum::<u16>()
                    >= u16::from(count)
            })?;
            let mut needed = count;
            for slot in slots[9..45].iter_mut().filter(|item| item.id() == id) {
                needed -= slot.take(needed).count();
                if needed == 0 {
                    break;
                }
            }
            let cell = self.cells()[i / recipe.width * self.width() + i % recipe.width];
            grid[cell] = Item::new(id, count, 0).expect("stackable crafting ingredient");
        }
        Some((slots, grid))
    }
}

/// Vanilla recipe matching over the generated database
/// (`crafting_db::CRAFTING`, derived from `data/minecraft/recipe/*.json`):
/// `CraftingInput.ofPositioned` trims to the non-empty bounding box, then
/// `ShapedRecipePattern.matches` (with xFlip), `ShapelessRecipe.matches`
/// (ingredient count + bipartite assignment) or `TransmuteRecipe.matches`
/// decides. The first match in registry order wins, mirroring
/// `RecipeManager.getRecipeFor` iteration.
fn matched(grid: &[Item; 9], size: Grid) -> Option<&'static Recipe> {
    let w = size.width();
    let cells = size.cells();
    let (mut min_x, mut min_y) = (w, w);
    let (mut max_x, mut max_y) = (0, 0);
    for (i, &cell) in cells.iter().enumerate() {
        if grid[cell].id() != 0 {
            let (x, y) = (i % w, i / w);
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }
    if min_x > max_x {
        return None;
    }
    let tw = max_x - min_x + 1;
    let th = max_y - min_y + 1;
    let at = |x: usize, y: usize| -> i32 { grid[cells[(min_y + y) * w + min_x + x]].id() };
    let mut items: Vec<i32> = Vec::new();
    for y in 0..th {
        for x in 0..tw {
            let id = at(x, y);
            if id != 0 {
                items.push(id);
            }
        }
    }
    crafting_db::CRAFTING
        .iter()
        .find(|r| matches_recipe(r, &items, &at, tw, th))
}

fn matches_recipe(
    r: &Recipe,
    items: &[i32],
    at: &dyn Fn(usize, usize) -> i32,
    tw: usize,
    th: usize,
) -> bool {
    if r.shaped {
        let filled = r.cells.iter().filter(|c| !c.is_empty()).count();
        if items.len() != filled || tw != r.w as usize || th != r.h as usize {
            return false;
        }
        let w = r.w as usize;
        return [true, false].into_iter().any(|flip| {
            (0..th).all(|y| {
                (0..tw).all(|x| {
                    let exp = &r.cells[(if flip { w - x - 1 } else { x }) + y * w];
                    let act = at(x, y);
                    exp.is_empty() == (act == 0) && (exp.is_empty() || exp.contains(&act))
                })
            })
        });
    }
    if r.transmute {
        // TransmuteRecipe.matches: one input item, `material_count` materials.
        let (lo, hi) = r.mc;
        if items.len() < lo as usize + 1 || items.len() > hi as usize + 1 {
            return false;
        }
        let mut found: Option<i32> = None;
        let mut mcount = 0usize;
        for &id in items {
            if r.ings[0].contains(&id) {
                if found.is_some() {
                    return false;
                }
                found = Some(id);
            } else if r.ings[1].contains(&id) {
                mcount += 1;
            } else {
                return false;
            }
        }
        let Some(found) = found else { return false; };
        if mcount < lo as usize || mcount > hi as usize {
            return false;
        }
        let cnt = r.count + if r.add_mc { mcount as i32 } else { 0 };
        // A same-item, count-1 transmute is a no-op and never matches.
        !(cnt == 1 && r.result == found)
    } else {
        items.len() == r.ings.len() && bipartite(items, r.ings)
    }
}

/// `ShapelessRecipe.matches` assignment: every item takes a distinct
/// ingredient that contains it (augmenting-path matching).
fn bipartite(items: &[i32], ings: &[&[i32]]) -> bool {
    let mut mat: Vec<Option<usize>> = vec![None; ings.len()];
    (0..items.len()).all(|i| {
        let mut seen = vec![false; ings.len()];
        augment(i, items, ings, &mut mat, &mut seen)
    })
}

fn augment(
    i: usize,
    items: &[i32],
    ings: &[&[i32]],
    mat: &mut [Option<usize>],
    seen: &mut [bool],
) -> bool {
    for j in 0..ings.len() {
        if ings[j].contains(&items[i]) && !seen[j] {
            seen[j] = true;
            if mat[j].is_none() || augment(mat[j].unwrap(), items, ings, mat, seen) {
                mat[j] = Some(i);
                return true;
            }
        }
    }
    false
}

/// Builds the recipe result stack: `ResultSlot`'s item with the result
/// count, plus the `minecraft:suspicious_stew_effects` component patch when
/// the recipe carries one (`SuspiciousStewEffects.Entry.STREAM_CODEC`:
/// VarInt count, then VarInt effect id + VarInt duration pairs).
fn recipe_output(r: &'static Recipe) -> Item {
    if r.stew.is_empty() {
        return Item::new(r.result, r.count as u8, 0).expect("recipe result in registry");
    }
    let mut v = Vec::with_capacity(1 + 2 * r.stew.len());
    push_varint(&mut v, r.stew.len() as u32);
    for (e, d) in r.stew {
        push_varint(&mut v, *e as u32);
        push_varint(&mut v, *d as u32);
    }
    let patch = {
        use smolmc_protocol_777::components;
        let mut b = components::Builder::new();
        let _ = b.set(components::ty::SUSPICIOUS_STEW_EFFECTS, v);
        components::intern(b.build())
    };
    match patch {
        Some(h) => Item::with_components(r.result, r.count as u8, 0, h)
            .expect("recipe result in registry"),
        None => Item::new(r.result, r.count as u8, 0).expect("recipe result in registry"),
    }
}

fn push_varint(out: &mut Vec<u8>, mut v: u32) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            break;
        }
        out.push(b | 0x80);
    }
}

fn result(grid: &[Item; 9], size: Grid) -> Item {
    matched(grid, size).map_or(Item::Empty, recipe_output)
}

/// The window-0 view the client sees: result + 2×2 grid overlay on
/// `Inventory::slots` (`personal_contents`' item view, extracted for the
/// CUR-01 remote mirror so diff and full sends share one view).
pub(crate) fn personal_view(player: &Inventory) -> [Item; 46] {
    let mut slots = player.slots;
    let grid = player.crafting_grid();
    slots[0] = result(grid, Grid::Personal);
    for (slot, &cell) in slots[1..5].iter_mut().zip(Grid::Personal.cells()) {
        *slot = grid[cell];
    }
    slots
}

pub(crate) fn personal_contents(player: &Inventory) -> Vec<u8> {
    pvp::inventory(player.revision, &personal_view(player), player.cursor)
}

struct GridAndPlayer<'a> {
    cells: &'static [usize],
    crafting: &'a mut Option<Box<[Item; 9]>>,
    slots: &'a mut [Item; 46],
}

impl SlotAccess for GridAndPlayer<'_> {
    fn slot(&self, idx: usize) -> Option<Item> {
        if let Some(&cell) = self.cells.get(idx) {
            Some(self.crafting.as_deref().map_or(Item::Empty, |g| g[cell]))
        } else {
            self.slots.get(9 + idx - self.cells.len()).copied()
        }
    }
    fn slot_mut(&mut self, idx: usize) -> Option<&mut Item> {
        if let Some(&cell) = self.cells.get(idx) {
            let grid = self
                .crafting
                .get_or_insert_with(|| Box::new([Item::Empty; 9]));
            Some(&mut grid[cell])
        } else {
            self.slots.get_mut(9 + idx - self.cells.len())
        }
    }
}

struct TableWindow<'a> {
    crafting: &'a mut Option<Box<[Item; 9]>>,
    slots: &'a mut [Item; 46],
}

impl SlotAccess for TableWindow<'_> {
    fn slot(&self, idx: usize) -> Option<Item> {
        match idx {
            1..PLAYER_START => Some(self.crafting.as_deref().map_or(Item::Empty, |g| g[idx - 1])),
            PLAYER_START..SLOT_COUNT => Some(self.slots[9 + idx - PLAYER_START]),
            _ => None,
        }
    }
    fn slot_mut(&mut self, idx: usize) -> Option<&mut Item> {
        match idx {
            1..PLAYER_START => {
                let grid = self
                    .crafting
                    .get_or_insert_with(|| Box::new([Item::Empty; 9]));
                Some(&mut grid[idx - 1])
            }
            PLAYER_START..SLOT_COUNT => Some(&mut self.slots[9 + idx - PLAYER_START]),
            _ => None,
        }
    }
}

pub(crate) struct Menu {
    pub position: [i32; 3],
    pub id: i32,
}

impl Menu {
    pub fn contents(&self, player: &Inventory) -> Vec<u8> {
        let mut slots = [Item::Empty; SLOT_COUNT];
        let grid = player.crafting_grid();
        slots[0] = result(grid, Grid::Table);
        slots[1..PLAYER_START].copy_from_slice(grid);
        slots[PLAYER_START..].copy_from_slice(&player.slots[9..45]);
        pvp::menu_contents(self.id, player.revision, &slots, player.cursor)
    }

    pub fn click(&self, player: &mut Inventory, state: i32, slot: i16, button: u8, kind: u8) {
        if state < 0 {
            return;
        }
        if kind == 5 {
            let mut drag = std::mem::take(&mut player.drag);
            let mut cursor = player.cursor;
            let mut access = TableWindow {
                crafting: &mut player.crafting,
                slots: &mut player.slots,
            };
            let changed = apply_drag(
                &mut cursor,
                &mut drag,
                slot,
                button,
                &mut access,
                |idx, _| idx >= 1,
            );
            player.drag = drag;
            player.cursor = cursor;
            if changed {
                player.changed();
            }
            return;
        }
        player.clear_drag();
        if !(0..SLOT_COUNT as i16).contains(&slot) {
            return;
        }
        let slot = slot as usize;
        if slot < PLAYER_START {
            Grid::Table.click(player, state, slot, button, kind);
            return;
        }
        let at = 9 + slot - PLAYER_START;
        let changed = match kind {
            0 if button <= 1 => {
                pickup_stack(&mut player.slots[at], &mut player.cursor, button, false)
            }
            1 if button <= 1 => {
                let stack = player.slots[at];
                let mut remaining = stack;
                if stack != Item::Empty {
                    let mut grid = *player.crafting_grid();
                    remaining = insert_slots(&mut grid, stack, 0..9);
                    if remaining != stack {
                        player.crafting = Some(Box::new(grid));
                    }
                }
                if remaining == stack {
                    remaining = player.insert_range(stack, if at < 36 { 36..45 } else { 9..36 });
                }
                player.slots[at] = remaining;
                stack != remaining
            }
            2 if button <= 8 || button == 40 => {
                let target = if button == 40 {
                    45
                } else {
                    36 + button as usize
                };
                if at == target || player.slots[at] == player.slots[target] {
                    false
                } else {
                    player.slots.swap(at, target);
                    true
                }
            }
            6 if button == 0 => {
                let mut cursor = player.cursor;
                let mut access = GridAndPlayer {
                    cells: Grid::Table.cells(),
                    crafting: &mut player.crafting,
                    slots: &mut player.slots,
                };
                let changed = pickup_all(&mut cursor, 9 + 36, &mut access);
                player.cursor = cursor;
                changed
            }
            _ => false,
        };
        if changed {
            player.changed();
        }
    }
}

fn take_output(player: &mut Inventory, size: Grid, shift: bool) -> bool {
    let mut changed = false;
    // Commit only once a complete output fits. The temporary array is fixed size.
    for _ in 0..if shift { 64 } else { 1 } {
        let output = result(player.crafting_grid(), size);
        if output == Item::Empty {
            break;
        }
        if shift {
            let mut updated = player.slots;
            if insert_slots(&mut updated, output, (9..45).rev()) != Item::Empty {
                break;
            }
            player.slots = updated;
        } else {
            let cursor = player.cursor;
            if cursor != Item::Empty
                && (!cursor.compatible(output)
                    || cursor.count() + output.count() > output.max_count())
            {
                break;
            }
            player.cursor = output.with_count(cursor.count() + output.count());
        }
        // ResultSlot.onTake: shrink every non-empty grid cell by one, then
        // each cell that emptied takes its original item's craftRemainder
        // (`Item.Properties.craftRemainder`, generated in crafting_db).
        let grid = player.crafting.as_mut().expect("recipe has inputs");
        let orig: Vec<i32> = size.cells().iter().map(|&c| grid[c].id()).collect();
        for &cell in size.cells() {
            grid[cell].take(1);
        }
        for (&cell, &oid) in size.cells().iter().zip(&orig) {
            if grid[cell].count() == 0 {
                if let Some(&(_, rem)) = crafting_db::REMAINDERS.iter().find(|(i, _)| *i == oid) {
                    grid[cell] = Item::new(rem, 1, 0).expect("craftRemainder in registry");
                }
            }
        }
        changed = true;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, count: u8) -> Item {
        Item::named(name, count).unwrap()
    }

    #[test]
    fn shifted_and_mixed_ingredients_match_only_the_complete_recipe() {
        let mut grid = [Item::Empty; 9];
        grid[8] = item("minecraft:oak_log", 3);
        assert_eq!(result(&grid, Grid::Table), item("minecraft:oak_planks", 4));
        grid[8] = item("minecraft:birch_planks", 1);
        grid[5] = item("minecraft:oak_planks", 2);
        assert_eq!(result(&grid, Grid::Table), item("minecraft:stick", 4));
        grid[4] = item("minecraft:oak_planks", 1);
        grid[7] = item("minecraft:oak_planks", 1);
        assert_eq!(
            result(&grid, Grid::Table),
            item("minecraft:crafting_table", 1)
        );
        grid[0] = item("minecraft:oak_planks", 1);
        assert_eq!(result(&grid, Grid::Table), Item::Empty);
        grid.fill(Item::Empty);
        grid[..3].fill(item("minecraft:cobblestone", 1));
        grid[4] = item("minecraft:stick", 2);
        grid[7] = item("minecraft:stick", 2);
        assert_eq!(result(&grid, Grid::Table), Item::StonePickaxe);
        grid[..3].fill(item("minecraft:birch_planks", 1));
        assert_eq!(result(&grid, Grid::Table), Item::WoodenPickaxe);
        grid[..3].fill(item("minecraft:iron_ingot", 1));
        assert_eq!(result(&grid, Grid::Table), Item::IronPickaxe);
        assert_eq!(result(&grid, Grid::Personal), Item::Empty);
        grid.fill(item("minecraft:cobblestone", 1));
        grid[4] = Item::Empty;
        assert_eq!(result(&grid, Grid::Table), Item::Furnace);
        grid[0] = item("minecraft:blackstone", 1);
        grid[8] = item("minecraft:cobbled_deepslate", 1);
        assert_eq!(result(&grid, Grid::Table), Item::Furnace);
        assert_eq!(result(&grid, Grid::Personal), Item::Empty);

        // Chest, torches (coal & charcoal), swords, shovels, and both axe orientations.
        grid.fill(item("minecraft:birch_planks", 1));
        grid[4] = Item::Empty;
        assert_eq!(result(&grid, Grid::Table), Item::Chest);

        grid.fill(Item::Empty);
        grid[0] = item("minecraft:coal", 1);
        grid[3] = item("minecraft:stick", 1);
        assert_eq!(result(&grid, Grid::Personal), Item::Torch.with_count(4));
        grid[0] = item("minecraft:charcoal", 1);
        assert_eq!(result(&grid, Grid::Personal), Item::Torch.with_count(4));

        grid.fill(Item::Empty);
        grid[1] = item("minecraft:iron_ingot", 1);
        grid[4] = item("minecraft:iron_ingot", 1);
        grid[7] = item("minecraft:stick", 1);
        assert_eq!(result(&grid, Grid::Table), Item::IronSword);

        grid[1] = item("minecraft:cobblestone", 1);
        grid[4] = item("minecraft:stick", 1);
        grid[7] = item("minecraft:stick", 1);
        assert_eq!(result(&grid, Grid::Table), Item::StoneShovel);

        // Standard and horizontally mirrored axes.
        grid.fill(Item::Empty);
        grid[0] = item("minecraft:iron_ingot", 1);
        grid[1] = item("minecraft:iron_ingot", 1);
        grid[3] = item("minecraft:iron_ingot", 1);
        grid[4] = item("minecraft:stick", 1);
        grid[7] = item("minecraft:stick", 1);
        assert_eq!(result(&grid, Grid::Table), Item::IronAxe);
        grid.fill(Item::Empty);
        grid[0] = item("minecraft:iron_ingot", 1);
        grid[1] = item("minecraft:iron_ingot", 1);
        grid[4] = item("minecraft:iron_ingot", 1);
        grid[3] = item("minecraft:stick", 1);
        grid[6] = item("minecraft:stick", 1);
        assert_eq!(result(&grid, Grid::Table), Item::IronAxe);

        // Diamond tools, armor, oak door, and storage-block compacting/unpacking.
        grid.fill(Item::Empty);
        grid[..3].fill(item("minecraft:diamond", 1));
        grid[4] = item("minecraft:stick", 1);
        grid[7] = item("minecraft:stick", 1);
        assert_eq!(result(&grid, Grid::Table), Item::DiamondPickaxe);
        grid.fill(item("minecraft:iron_ingot", 1));
        grid[1] = Item::Empty;
        assert_eq!(result(&grid, Grid::Table), Item::IronChestplate);
        grid.fill(Item::Empty);
        for cell in [0, 2, 3, 5] {
            grid[cell] = item("minecraft:diamond", 1);
        }
        assert_eq!(result(&grid, Grid::Table), Item::DiamondBoots);
        grid.fill(Item::Empty);
        for cell in [0, 1, 3, 4, 6, 7] {
            grid[cell] = item("minecraft:oak_planks", 1);
        }
        assert_eq!(result(&grid, Grid::Table), Item::OakDoor.with_count(3));
        grid[0] = item("minecraft:birch_planks", 1);
        assert_eq!(result(&grid, Grid::Table), Item::Empty);

        grid.fill(item("minecraft:coal", 1));
        assert_eq!(result(&grid, Grid::Table), Item::CoalBlock);
        grid[0] = item("minecraft:charcoal", 1);
        assert_eq!(result(&grid, Grid::Table), Item::Empty);
        grid.fill(Item::Empty);
        grid[0] = Item::CoalBlock;
        assert_eq!(result(&grid, Grid::Personal), item("minecraft:coal", 9));

        // New building, combat/utility, and food recipes.
        grid.fill(Item::Empty);
        grid[0..3].fill(item("minecraft:oak_planks", 1));
        assert_eq!(result(&grid, Grid::Table), Item::OakSlab.with_count(6));
        grid[0] = item("minecraft:stone", 1);
        grid[1] = item("minecraft:stone", 1);
        grid[2] = item("minecraft:stone", 1);
        assert_eq!(result(&grid, Grid::Table), Item::StoneSlab.with_count(6));
        grid[0..3].fill(item("minecraft:wheat", 1));
        assert_eq!(result(&grid, Grid::Table), Item::Bread);
        grid.fill(item("minecraft:oak_planks", 1));
        grid[1] = item("minecraft:iron_ingot", 1);
        grid[6] = Item::Empty;
        grid[8] = Item::Empty;
        assert_eq!(result(&grid, Grid::Table), Item::Shield);
        grid.fill(Item::Empty);
        grid[1] = item("minecraft:stick", 1);
        grid[3] = item("minecraft:stick", 1);
        grid[7] = item("minecraft:stick", 1);
        grid[2] = Item::StringItem;
        grid[5] = Item::StringItem;
        grid[8] = Item::StringItem;
        assert_eq!(result(&grid, Grid::Table), Item::Bow);
        grid.fill(Item::Empty);
        grid[0] = Item::Flint;
        grid[3] = item("minecraft:stick", 1);
        grid[6] = Item::Feather;
        assert_eq!(result(&grid, Grid::Table), Item::Arrow.with_count(4));
        grid.fill(Item::Empty);
        grid[0] = Item::Flint;
        grid[1] = item("minecraft:iron_ingot", 1);
        assert_eq!(result(&grid, Grid::Personal), Item::FlintAndSteel);
    }

    #[test]
    fn output_requires_space_and_a_current_revision_before_consumption() {
        let mut inventory = Inventory::default();
        inventory.slots[9..45].fill(item("minecraft:cobblestone", 64));
        inventory.slots[9] = item("minecraft:oak_planks", 62);
        inventory.cursor = item("minecraft:oak_planks", 62);
        inventory.crafting = Some(Box::new([Item::Empty; 9]));
        inventory.crafting.as_mut().unwrap()[0] = item("minecraft:oak_log", 3);
        let menu = Menu {
            position: [8, 64, 8],
            id: 1,
        };
        // Fresh menu: `revision` starts at 1 (the ContainerSynchronizer
        // stateId role), so a current client sends state 1.
        menu.click(&mut inventory, 1, 0, 0, 0);
        menu.click(&mut inventory, 1, 0, 0, 1);
        assert_eq!(inventory.crafting_grid()[0].count(), 3);
        assert_eq!(inventory.slots[9].count(), 62);
        assert_eq!(inventory.cursor.count(), 62);
        inventory.slots[9] = item("minecraft:oak_planks", 60);
        menu.click(&mut inventory, 1, 0, 0, 1);
        assert_eq!(inventory.slots[9].count(), 64);
        assert_eq!(inventory.crafting_grid()[0].count(), 2);
        inventory.cursor = Item::Empty;
        menu.click(&mut inventory, 0, 0, 0, 0);
        assert_eq!(inventory.cursor, Item::Empty);
        menu.click(&mut inventory, 2, 0, 0, 0);
        assert_eq!(inventory.cursor, item("minecraft:oak_planks", 4));
        inventory.return_crafting();
        assert_eq!(inventory.crafting_grid()[0].count(), 1);
    }

    #[test]
    fn table_shift_clicks_enter_grid_with_stale_revision_and_pickup_all_skips_offhand() {
        let mut inventory = Inventory::default();
        inventory.slots.fill(Item::Empty);
        let logs = item("minecraft:oak_log", 4);
        let sticks = item("minecraft:stick", 2);
        inventory.slots[36] = logs;
        inventory.slots[10] = sticks;
        inventory.slots[45] = item("minecraft:oak_log", 1); // offhand must stay untouched in CraftingMenu
        inventory.changed(); // revision is 1 while clicks pipeline state 0

        let menu = Menu {
            position: [8, 64, 8],
            id: 1,
        };
        // Shift-left (button=0) and shift-right (button=1) from player inventory enter 3x3 grid 1..=9.
        menu.click(&mut inventory, 0, 37, 0, 1);
        menu.click(&mut inventory, 0, 11, 1, 1);
        assert_eq!(inventory.crafting_grid()[0], logs);
        assert_eq!(inventory.crafting_grid()[1], sticks);
        assert_eq!(inventory.slots[36], Item::Empty);
        assert_eq!(inventory.slots[10], Item::Empty);

        // When all 9 grid slots are blocked, shift-click falls back to main inventory <-> hotbar.
        let dirt = item("minecraft:dirt", 3);
        let stone = item("minecraft:stone", 2);
        inventory.slots[37] = dirt;
        for cell in 2..9 {
            inventory.crafting.as_mut().unwrap()[cell] = stone;
        }
        menu.click(&mut inventory, 0, 38, 0, 1);
        assert_eq!(inventory.slots[37], Item::Empty);
        assert!(inventory.slots[9..36].contains(&dirt));

        // PICKUP_ALL (kind=6) on grid/inventory must collect matching grid+main slots but NOT offhand [45].
        inventory.slots[12] = item("minecraft:oak_log", 3);
        inventory.cursor = item("minecraft:oak_log", 1);
        menu.click(&mut inventory, 0, 1, 0, 6);
        assert_eq!(inventory.cursor, item("minecraft:oak_log", 8));
        assert_eq!(inventory.crafting_grid()[0], Item::Empty);
        assert_eq!(inventory.slots[12], Item::Empty);
        assert_eq!(inventory.slots[45], item("minecraft:oak_log", 1));
    }
}

#[cfg(test)]
#[test]
fn shears_and_flower_dyes_craft_in_the_personal_grid() {
    let in_hand = |name| Item::named(name, 1).unwrap();
    let mut grid = [Item::Empty; 9];
    grid[1] = in_hand("minecraft:iron_ingot");
    grid[3] = in_hand("minecraft:iron_ingot");
    assert_eq!(result(&grid, Grid::Personal), Item::Shears);
    grid.swap(0, 1);
    grid.swap(3, 4);
    assert_eq!(result(&grid, Grid::Personal), Item::Shears);
    grid.swap(3, 4);
    assert_eq!(result(&grid, Grid::Personal), Item::Empty);
    for (ingredient, dye) in [
        ("minecraft:poppy", "minecraft:red_dye"),
        ("minecraft:dandelion", "minecraft:yellow_dye"),
        ("minecraft:cornflower", "minecraft:blue_dye"),
        ("minecraft:bone_meal", "minecraft:white_dye"),
    ] {
        grid.fill(Item::Empty);
        grid[4] = in_hand(ingredient);
        assert_eq!(result(&grid, Grid::Personal), in_hand(dye));
    }
}

