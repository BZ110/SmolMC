//! Recipe book display packets checked with the installed 26.3 codecs.
use crate::{login::Encoder, pvp::Item};

#[derive(Clone, Copy)]
pub enum Category {
    BuildingBlocks = 0,
    Redstone = 1,
    Equipment = 2,
    Misc = 3,
}

pub struct Display {
    pub width: usize,
    pub height: usize,
    pub ingredients: &'static [&'static [i32]],
    pub output: i32,
    pub count: u8,
    pub category: Category,
}

impl Display {
    pub fn result(&self) -> Item {
        Item::new(self.output, self.count, 0).expect("supported recipe result")
    }

    fn encode(&self, out: &mut Encoder) {
        if self.ingredients.len() == 1 {
            out.varint(0); // shapeless display
        } else {
            out.varint(1); // shaped display
            out.varint(self.width as i32);
            out.varint(self.height as i32);
        }
        out.varint(self.ingredients.len() as i32);
        for items in self.ingredients {
            match *items {
                [] => out.varint(0), // empty slot display
                [id] => item_display(out, *id),
                _ => {
                    out.varint(6); // item set slot display
                    item_set(out, items);
                }
            }
        }
        out.varint(5); // item stack template display: ID, count, component patch
        out.varint(self.output);
        out.varint(i32::from(self.count));
        out.raw(&[0, 0]);
        item_display(out, 405); // crafting table station
    }
}

fn item_display(out: &mut Encoder, item: i32) {
    out.varint(4);
    out.varint(item);
}

fn item_set(out: &mut Encoder, items: &[i32]) {
    out.varint(1 + items.len() as i32); // direct holder set, with zero reserved for a tag
    for &item in items {
        out.varint(item);
    }
}

pub fn book(recipes: &[Display]) -> Vec<u8> {
    let flags = vec![0u8; recipes.len()];
    book_flags(recipes, &flags, true)
}

fn book_entry(out: &mut Encoder, id: i32, recipe: &Display, flags: u8) {
    out.varint(id);
    recipe.encode(out);
    out.boolean(false); // group absent
    out.varint(recipe.category as i32);
    out.boolean(true); // crafting requirements present
    let ingredients = recipe.ingredients.iter().filter(|ids| !ids.is_empty());
    out.varint(ingredients.clone().count() as i32);
    for ids in ingredients {
        item_set(out, ids);
    }
    out.byte(flags);
}

/// `ClientboundRecipeBookAddPacket` (`ServerRecipeBook.sendInitialRecipeBook`
/// :126-141): every entry with a per-entry flags byte (`FLAG_HIGHLIGHT` when
/// the recipe is unseen), `replace` as given.
pub fn book_flags(recipes: &[Display], flags: &[u8], replace: bool) -> Vec<u8> {
    let mut out = Encoder::new(0x4b);
    out.varint(recipes.len() as i32);
    for (id, recipe) in recipes.iter().enumerate() {
        book_entry(&mut out, id as i32, recipe, flags[id]);
    }
    out.boolean(replace);
    out.finish()
}

/// `ClientboundRecipeBookAddPacket` with a per-entry flags byte and the
/// given `replace` flag. `ServerRecipeBook.addRecipes`
/// (`ServerRecipeBook.java:64-87`) builds `Entry(display,
/// recipe.value().showNotification(), true)` -> flags = (notify ? 1 : 0) |
/// 2 per entry; `sendInitialRecipeBook` uses (highlight ? 2 : 0) with
/// `replace = true`.
pub fn book_add_per_entry(
    recipes: &[Display],
    ids: &[i32],
    flags: &[u8],
    replace: bool,
) -> Vec<u8> {
    let mut out = Encoder::new(0x4b);
    out.varint(ids.len() as i32);
    for (n, &id) in ids.iter().enumerate() {
        if let Some(recipe) = recipes.get(id.unsigned_abs() as usize) {
            book_entry(&mut out, id, recipe, flags[n]);
        }
    }
    out.boolean(replace);
    out.finish()
}

/// `ClientboundRecipeBookRemovePacket` (`ServerRecipeBook.removeRecipes`):
/// the varint-counted display ids to forget.
pub fn book_remove(ids: &[i32]) -> Vec<u8> {
    let mut out = Encoder::new(0x4c);
    out.varint(ids.len() as i32);
    for &id in ids {
        out.varint(id);
    }
    out.finish()
}

/// `ClientboundRecipeBookSettingsPacket` (`ServerRecipeBook
/// .sendInitialRecipeBook`, sent right before `ClientboundRecipeBookAddPacket`):
/// `RecipeBookSettings.STREAM_CODEC` composes four `TypeSettings` (crafting,
/// furnace, blast furnace, smoker), each `TypeSettings.STREAM_CODEC` = two
/// booleans (open, filtering). A fresh joiner has every book closed and
/// unfiltered (`TypeSettings.DEFAULT`).
pub fn recipe_book_settings() -> Vec<u8> {
    recipe_book_settings_with(&[(false, false); 4])
}

/// `RecipeBookSettings.STREAM_CODEC` for a player's stored settings (the
/// `handleRecipeBookChangeSettings` state; `TypeSettings` order: crafting,
/// furnace, blast furnace, smoker).
pub fn recipe_book_settings_with(settings: &[(bool, bool); 4]) -> Vec<u8> {
    let mut out = Encoder::new(0x4d);
    for &(open, filtering) in settings {
        out.boolean(open); // open
        out.boolean(filtering); // filtering
    }
    out.finish()
}

pub fn ghost(window: i32, recipe: &Display) -> Vec<u8> {
    let mut out = Encoder::new(0x40);
    out.varint(window);
    recipe.encode(&mut out);
    out.finish()
}

/// Property set packet (`ClientboundUpdateRecipesPacket`, `0x88`) so the stock 26.3
/// client recognizes smeltable items during furnace shift-click prediction.
pub fn furnace_inputs(items: &[i32]) -> Vec<u8> {
    let mut out = Encoder::new(0x88);
    out.varint(1);
    out.string("minecraft:furnace_input");
    out.varint(items.len() as i32);
    for &item in items {
        out.varint(item);
    }
    out.varint(0);
    out.finish()
}
