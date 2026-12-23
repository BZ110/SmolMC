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
    let mut out = Encoder::new(0x4b);
    out.varint(recipes.len() as i32);
    for (id, recipe) in recipes.iter().enumerate() {
        out.varint(id as i32);
        recipe.encode(&mut out);
        out.boolean(false); // group absent
        out.varint(recipe.category as i32);
        out.boolean(true); // crafting requirements present
        let ingredients = recipe.ingredients.iter().filter(|ids| !ids.is_empty());
        out.varint(ingredients.clone().count() as i32);
        for ids in ingredients {
            item_set(&mut out, ids);
        }
        out.byte(0); // neither highlight nor notify
    }
    out.boolean(true); // replace the recipe book
    out.finish()
}

/// `ClientboundRecipeBookSettingsPacket` (`ServerRecipeBook
/// .sendInitialRecipeBook`, sent right before `ClientboundRecipeBookAddPacket`):
/// `RecipeBookSettings.STREAM_CODEC` composes four `TypeSettings` (crafting,
/// furnace, blast furnace, smoker), each `TypeSettings.STREAM_CODEC` = two
/// booleans (open, filtering). A fresh joiner has every book closed and
/// unfiltered (`TypeSettings.DEFAULT`).
pub fn recipe_book_settings() -> Vec<u8> {
    let mut out = Encoder::new(0x4d);
    for _ in 0..4 {
        out.boolean(false); // open
        out.boolean(false); // filtering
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
