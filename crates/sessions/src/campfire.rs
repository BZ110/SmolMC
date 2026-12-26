//! Bounded, world-local campfires — `CampfireBlockEntity`
//! (`unz/net/minecraft/world/level/block/entity/CampfireBlockEntity.java`)
//! driven by the derived campfire cooking recipes
//! (`crafting_db::SMELTING` bench 3, from `campfire_cooking` recipe data).
//!
//! Semantics (source-traced):
//! - 4 slots (`NUM_SLOTS = 4`, `:46`); insertion takes the first empty slot
//!   and requires a `CAMPFIRE_COOKING` recipe for the exact held item
//!   (`placeFood`, `:193-214`), consuming exactly 1 (creative exempt).
//! - `CampfireBlock.getTicker` (`:268-282`): lit → `cookTick` every server
//!   tick; unlit → `cooldownTick`. `cookTick` (`:58-88`) pre-increments
//!   `cookingProgress[slot]`, and at `progress >= cookingTime[slot]`
//!   re-resolves the recipe and ejects the assembled result as an
//!   ItemEntity at the campfire, clearing the slot. `cookingTime` is the
//!   recipe's verbatim `cookingtime` (600 for every vanilla recipe;
//!   `AbstractCookingRecipe.java:42-44` — no difficulty or soul scaling).
//! - `cooldownTick` (`:90-104`): `progress = clamp(progress - 2, 0, time)`
//!   (`BURN_COOL_SPEED = 2`, `:45`).
//! - No take-out interaction, no XP: `getItems()` is only used by
//!   `preRemoveSideEffects` (break drop) and component copy; the recipe
//!   `experience` field is consumed only by furnace paths. Campfire awards
//!   zero XP.
//! - Douse paths (`CampfireBlock.java:97-105,174-192`): shovel use
//!   (`ItemTags.DOUSES_CAMPFIRES`), flowing water, water placement →
//!   `LIT=false`. Re-light: flint & steel / fire charge (not modelled —
//!   see LIMITS).
//!
//! LIMITS: campfires are not persisted across save/reload; the doused
//! state lives in this registry and the client mirror only (the terrain
//! material is not rewritten); water douse and flint-&-steel re-light are
//! not modelled (no test covers them in this wave).
use crate::crafting_db;
use smolmc_world::Material;
use smolmc_protocol_777::pvp::Item;
use std::{collections::BTreeMap, sync::Mutex, time::Duration};
use tokio::time::Instant;

const SLOTS: usize = 4;
const TICK: Duration = Duration::from_millis(50);
/// `BURN_COOL_SPEED` (`CampfireBlockEntity.java:45`).
const COOL_SPEED: u16 = 2;
pub(crate) const MAX_CAMPIRES: usize = 64;

/// The campfire cooking recipe for `item` (bench 3), if any.
fn cook_recipe(item: Item) -> Option<&'static crafting_db::SmeltRecipe> {
    crafting_db::SMELTING
        .iter()
        .find(|r| r.bench == 3 && r.input == item.id())
}

/// A `DOUSES_CAMPFIRES` item (`#minecraft:shovels`, derived in
/// `crafting_db::DOUSES_CAMPFIRES`).
pub fn douses_campfires(item: Item) -> bool {
    crafting_db::DOUSES_CAMPFIRES.contains(&item.id())
}

/// `RecipePropertySet.CAMPFIRE_INPUT` membership: the item has a
/// `campfire_cooking` recipe (`CampfireBlock.useItemOn` gate, `:83`).
pub fn is_campfire_food(item: Item) -> bool {
    cook_recipe(item).is_some()
}

#[derive(Clone, Debug)]
pub(crate) struct Fire {
    pub slots: [Item; SLOTS],
    progress: [u16; SLOTS],
    times: [u16; SLOTS],
    pub lit: bool,
    updated: Instant,
}

impl Fire {
    fn new(now: Instant) -> Self {
        Self {
            slots: [Item::Empty; SLOTS],
            progress: [0; SLOTS],
            times: [0; SLOTS],
            lit: true,
            updated: now,
        }
    }

    /// `placeFood` (`CampfireBlockEntity.java:193-214`): first empty slot,
    /// recipe-gated. Returns the slot index on success.
    fn place_food(&mut self, food: Item) -> Option<usize> {
        let recipe = cook_recipe(food)?;
        let slot = self.slots.iter().position(|s| s.id() == 0)?;
        self.slots[slot] = food.with_count(1);
        self.times[slot] = recipe.cook as u16;
        self.progress[slot] = 0;
        Some(slot)
    }

    /// One server tick of `CampfireBlock.getTicker` (`:268-282`). Returns
    /// the ejected results (`cookTick` completion, `:58-88`).
    fn tick(&mut self, now: Instant) -> Vec<Item> {
        let elapsed = now.saturating_duration_since(self.updated).as_millis() / TICK.as_millis();
        if elapsed == 0 {
            return Vec::new();
        }
        let ticks = elapsed.min(u128::from(u16::MAX)) as u16;
        self.updated = if elapsed > u128::from(u16::MAX) {
            now
        } else {
            self.updated + TICK * u32::from(ticks)
        };
        let mut ejected = Vec::new();
        for _ in 0..ticks {
            if self.lit {
                for slot in 0..SLOTS {
                    if self.slots[slot].id() == 0 {
                        continue;
                    }
                    self.progress[slot] = self.progress[slot].saturating_add(1);
                    if self.progress[slot] >= self.times[slot] {
                        // Re-resolve at completion (`:70-72`): the ingredient
                        // is still in the slot, so the same recipe applies.
                        if let Some(recipe) = cook_recipe(self.slots[slot]) {
                            ejected.push(
                                Item::new(recipe.result, recipe.count as u8, 0)
                                    .expect("campfire result in registry"),
                            );
                        }
                        self.slots[slot] = Item::Empty;
                        self.progress[slot] = 0;
                        self.times[slot] = 0;
                    }
                }
            } else {
                for slot in 0..SLOTS {
                    if self.slots[slot].id() != 0 {
                        self.progress[slot] = self.progress[slot].saturating_sub(COOL_SPEED);
                    }
                }
            }
        }
        ejected
    }
}

struct Entry {
    fire: Fire,
}

#[derive(Default)]
struct State {
    entries: BTreeMap<[i32; 3], Entry>,
}

/// The per-world campfire registry. Lives on the replication instance so
/// the world tick pass (`run_item_pass`) can advance cooking and eject
/// results without any viewer attached.
#[derive(Default)]
pub(crate) struct Campfires {
    state: Mutex<State>,
}

impl Campfires {
    pub fn is_empty(&self) -> bool {
        self.state.lock().unwrap().entries.is_empty()
    }

    /// `CampfireBlock` placement: register a lit campfire. Returns false at
    /// capacity.
    pub fn place(&self, at: [i32; 3], now: Instant) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.entries.len() >= MAX_CAMPIRES && !state.entries.contains_key(&at) {
            return false;
        }
        state.entries.insert(at, Entry { fire: Fire::new(now) });
        true
    }

    /// Break (`preRemoveSideEffects` drops contents): deregister.
    pub fn remove(&self, at: [i32; 3]) {
        self.state.lock().unwrap().entries.remove(&at);
    }

    pub fn contains(&self, at: [i32; 3]) -> bool {
        self.state.lock().unwrap().entries.contains_key(&at)
    }

    /// `CampfireBlock.useItemOn` food placement (`:77-95`). Returns true
    /// when the food entered a slot (the caller then consumes 1 from hand,
    /// creative exempt).
    pub fn insert_food(&self, at: [i32; 3], food: Item, now: Instant) -> bool {
        let mut state = self.state.lock().unwrap();
        let Some(entry) = state.entries.get_mut(&at) else {
            return false;
        };
        entry.fire.updated = now;
        entry.fire.place_food(food).is_some()
    }

    /// Douse (`CampfireBlock.java:97-105`): `LIT=false` + `douse` block
    /// update. Returns true when the campfire was lit and is now doused.
    pub fn douse(&self, at: [i32; 3]) -> bool {
        let mut state = self.state.lock().unwrap();
        let Some(entry) = state.entries.get_mut(&at) else {
            return false;
        };
        if !entry.fire.lit {
            return false;
        }
        entry.fire.lit = false;
        true
    }

    /// One world tick for every registered campfire: returns the
    /// (position, ejected stack) pairs.
    pub fn tick(&self, now: Instant) -> Vec<([i32; 3], Item)> {
        let mut state = self.state.lock().unwrap();
        let mut out = Vec::new();
        for (at, entry) in state.entries.iter_mut() {
            for item in entry.fire.tick(now) {
                out.push((*at, item));
            }
        }
        out
    }
}

/// The doused client state of a campfire (lit=false), used for the
/// block-correction packet after a shovel douse. `Material::parse`
/// requires the full property assignment, so the state is rebuilt from
/// the current material's own `key=value,...` string (the
/// `with_property` pattern, explosion_trigger.rs:133-151).
pub fn doused_state(current: Material) -> i32 {
    let info = current.info();
    let mut parts: Vec<String> = Vec::new();
    let current_props = info.properties.as_str();
    if !current_props.is_empty() {
        for pair in current_props.split(',') {
            if let Some((k, v)) = pair.split_once('=')
                && k != "lit"
            {
                parts.push(format!("{k}={v}"));
            }
        }
    }
    parts.push("lit=false".to_string());
    Material::parse(info.name, Some(&parts.join(",")))
        .map_or(0, |m| m.state())
}