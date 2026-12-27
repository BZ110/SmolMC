//! Bounded, world-local brewing stands — `BrewingStandBlockEntity`
//! (`unz/net/minecraft/world/level/block/entity/BrewingStandBlockEntity.java`)
//! driven by the generated brewing database (`crafting_db::BREWING`, derived
//! from `VanillaBrewingProvider`).
//!
//! Slots: 0-2 bottles, 3 ingredient, 4 fuel (`BREWING_FUEL` = blaze powder,
//! 20 uses). Each brew start consumes one fuel use and runs
//! `ceil(400 / speedMultiplier)` ticks; on completion every bottle whose
//! (container, potion, reagent) has a recipe is assembled, and the
//! ingredient shrinks by one. Data slots: 0 brewTime, 1 fuel uses,
//! 2 totalBrewTime, 3 total fuel uses.
//!
//! LIMITS: stands are not persisted across save/reload (the world-save
//! brewing record is a later wave), and drag-splitting potions into bottle
//! slots does not carry the `potion_kinds` side-table entry (quick-move and
//! click placement do).
use crate::{crafting_db, inventory::Inventory};
use smolmc_protocol_777::{
    components, encode_varint,
    pvp::{self, Item},
};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::time::Instant;

const BOTTLES: usize = 3;
const INGREDIENT: usize = 3;
const FUEL: usize = 4;
const SLOTS: usize = 5;
const MENU_SIZE: usize = SLOTS + 36;
/// `BREWING_TIME_SECONDS * 20` — the base brew duration at speed 1.0.
const BREW_TIME: u16 = 400;
const TICK: Duration = Duration::from_millis(50);

/// `BREWING_FUEL` uses per fuel stack unit (blaze powder: 20).
fn fuel_uses(item: Item) -> u16 {
    crafting_db::BREW_FUELS
        .iter()
        .find(|&&(id, _)| id == item.id())
        .map_or(0, |&(_, uses)| uses as u16)
}

/// `PotionIngredient.isPotionInput`: one of the three potion containers.
fn is_potion_input(item: Item) -> bool {
    matches!(
        item.id(),
        crafting_db::POTION_ITEM
            | crafting_db::SPLASH_POTION_ITEM
            | crafting_db::LINGERING_POTION_ITEM
    )
}

/// A brewing reagent: any ingredient appearing in the recipe database
/// (the `BREWING_REAGENTS` property set is exactly the provider's reagents).
fn is_reagent(item: Item) -> bool {
    crafting_db::BREWING.iter().any(|r| r.reagent == item.id())
}

/// `BrewingRecipe` lookup: container + input potion + reagent.
fn recipe(container: i32, kind: u8, reagent: i32) -> Option<&'static crafting_db::BrewRecipe> {
    crafting_db::BREWING.iter().find(|r| {
        r.container == container && r.input_potion == i32::from(kind) && r.reagent == reagent
    })
}

/// The `potion_contents` patch for an explicit kind (always present, as
/// `BrewingRecipeBuilder.potionOutput` sets the component on every output).
fn kind_patch(kind: u8) -> Option<u16> {
    let mut wire = vec![1u8];
    encode_varint(i32::from(kind), &mut wire);
    wire.push(0); // no custom color
    wire.push(0); // no custom effects
    wire.push(0); // no custom name
    let mut builder = components::Builder::new();
    let _ = builder.set(components::ty::POTION_CONTENTS, wire);
    components::intern(builder.build())
}

/// A bottle stack as the client sees it: the container item with the
/// `potion_contents` patch for its kind.
fn bottle_stack(item: Item, kind: u8) -> Item {
    let Some(patch) = kind_patch(kind) else {
        return item;
    };
    Item::with_components(item.id(), item.count(), item.damage(), patch).unwrap_or(item)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stand {
    pub slots: [Item; SLOTS],
    /// Potion kind per bottle slot (the side-table role `Inventory` plays
    /// for player-held potions).
    pub kinds: [u8; BOTTLES],
    /// `brewTime` remaining (data 0).
    pub brew_time: u16,
    /// Fuel uses left (data 1).
    pub fuel_uses: u16,
    /// `totalBrewTime` (data 2).
    pub total_brew_time: u16,
    /// Total fuel uses of the loaded fuel (data 3).
    pub total_fuel: u16,
    /// `entity.ingredient`: the ingredient item id at brew start.
    pub stored_ingredient: i32,
}

impl Stand {
    fn properties(self) -> [i16; 4] {
        [
            self.brew_time as i16,
            self.fuel_uses as i16,
            self.total_brew_time as i16,
            self.total_fuel as i16,
        ]
    }

    fn active(&self) -> bool {
        self.brew_time > 0 || self.can_start()
    }

    fn can_start(&self) -> bool {
        self.is_brewable() && self.fuel_uses > 0
    }

    /// `isBrewable`: a reagent ingredient and at least one bottle with a
    /// matching recipe.
    fn is_brewable(&self) -> bool {
        let ingredient = self.slots[INGREDIENT];
        ingredient.id() != 0
            && is_reagent(ingredient)
            && (0..BOTTLES).any(|d| {
                self.slots[d].id() != 0
                    && recipe(self.slots[d].id(), self.kinds[d], ingredient.id()).is_some()
            })
    }

    /// `serverTick`, batched over elapsed ticks.
    fn advance(&mut self, updated: &mut Instant, now: Instant) {
        let elapsed = now.saturating_duration_since(*updated).as_millis() / TICK.as_millis();
        if elapsed == 0 {
            return;
        }
        let mut ticks = elapsed.min(u128::from(u16::MAX)) as u16;
        *updated = if elapsed > u128::from(u16::MAX) {
            now
        } else {
            *updated + TICK * u32::from(ticks)
        };
        while ticks > 0 {
            ticks -= 1;
            // Fuel load: unconditional while no uses remain and the fuel
            // slot holds brewing fuel (consumed even when not brewable).
            if self.fuel_uses == 0 {
                let uses = fuel_uses(self.slots[FUEL]);
                if uses > 0 {
                    self.fuel_uses = uses;
                    self.total_fuel = uses;
                    self.slots[FUEL].take(1);
                }
            }
            let brewable = self.is_brewable();
            if self.brew_time > 0 {
                self.brew_time -= 1;
                if self.brew_time == 0 {
                    if brewable {
                        self.do_brew();
                    }
                } else if !brewable || self.slots[INGREDIENT].id() != self.stored_ingredient {
                    self.brew_time = 0;
                }
            } else if brewable && self.fuel_uses > 0 {
                self.fuel_uses -= 1;
                // `ceil(400 / speedMultiplier)`; the blaze-powder speed
                // resolves to 1.0 (no brewing speed provider).
                self.brew_time = BREW_TIME;
                self.total_brew_time = BREW_TIME;
                self.stored_ingredient = self.slots[INGREDIENT].id();
            }
        }
    }

    /// `doBrew`: assemble every bottle with a recipe, shrink the ingredient.
    fn do_brew(&mut self) {
        let ingredient = self.slots[INGREDIENT];
        for d in 0..BOTTLES {
            let bottle = self.slots[d];
            if bottle.id() == 0 {
                continue;
            }
            if let Some(r) = recipe(bottle.id(), self.kinds[d], ingredient.id()) {
                self.slots[d] = Item::new(r.out_container, bottle.count(), bottle.damage())
                    .expect("brewing output container in registry");
                self.kinds[d] = r.out_potion as u8;
            }
        }
        self.slots[INGREDIENT].take(1);
    }
}

struct Entry {
    stand: Stand,
    updated: Instant,
    viewing: bool,
}

impl Entry {
    fn advance(&mut self, now: Instant) {
        self.stand.advance(&mut self.updated, now);
    }
}

#[derive(Default)]
struct State {
    entries: BTreeMap<[i32; 3], Entry>,
}

pub(crate) struct BrewingStands {
    state: Mutex<State>,
}

impl Default for BrewingStands {
    fn default() -> Self {
        Self {
            state: Mutex::new(State::default()),
        }
    }
}

impl BrewingStands {
    pub fn open(self: &Arc<Self>, at: [i32; 3], id: i32, now: Instant) -> Option<Menu> {
        let mut state = self.state.lock().unwrap();
        let entry = state.entries.entry(at).or_insert_with(|| Entry {
            stand: Stand::default(),
            updated: now,
            viewing: false,
        });
        if entry.viewing {
            return None;
        }
        entry.viewing = true;
        entry.advance(now);
        Some(Menu {
            id,
            stands: Arc::clone(self),
            position: at,
            shown: entry.stand,
            shown_data: entry.stand.properties(),
        })
    }

    fn snapshot_at(&self, at: [i32; 3], now: Instant) -> Option<Stand> {
        let mut state = self.state.lock().unwrap();
        let entry = state.entries.get_mut(&at)?;
        entry.advance(now);
        Some(entry.stand)
    }
}

pub(crate) struct Menu {
    pub id: i32,
    stands: Arc<BrewingStands>,
    position: [i32; 3],
    shown: Stand,
    /// The data values the client last received (`ContainerSynchronizer`
    /// baseline): data and contents diffs both broadcast every tick.
    shown_data: [i16; 4],
}

impl Menu {
    pub fn position(&self) -> [i32; 3] {
        self.position
    }

    fn contents_with(&self, player: &Inventory, stand: Stand) -> Vec<u8> {
        let mut slots = [Item::Empty; MENU_SIZE];
        for (d, &item) in stand.slots[..BOTTLES].iter().enumerate() {
            slots[d] = if item.id() == 0 {
                item
            } else {
                bottle_stack(item, stand.kinds[d])
            };
        }
        slots[INGREDIENT] = stand.slots[INGREDIENT];
        slots[FUEL] = stand.slots[FUEL];
        slots[SLOTS..].copy_from_slice(&player.slots[9..45]);
        pvp::menu_contents(self.id, player.revision, &slots, player.cursor)
    }

    pub fn contents(&self, player: &Inventory) -> Vec<u8> {
        let stand = self
            .stands
            .state
            .lock()
            .unwrap()
            .entries
            .get(&self.position)
            .map_or_else(Stand::default, |entry| entry.stand);
        self.contents_with(player, stand)
    }

    pub fn initial(&self, player: &Inventory) -> Vec<Vec<u8>> {
        let mut packets = vec![
            pvp::open_brewing_stand(self.id),
            self.contents_with(player, self.shown),
        ];
        packets.extend(
            self.shown
                .properties()
                .into_iter()
                .enumerate()
                .map(|(i, value)| pvp::menu_property(self.id, i as i16, value)),
        );
        packets
    }

    pub fn update(
        &mut self,
        player: &mut Inventory,
        now: Instant,
    ) -> (Option<Instant>, Vec<Vec<u8>>) {
        let Some(current) = self.stands.snapshot_at(self.position, now) else {
            return (None, Vec::new());
        };
        let mut packets = Vec::new();
        // `ContainerSynchronizer.syncChanges`: data value diffs are
        // broadcast every tick.
        for (i, (now_value, shown_value)) in current
            .properties()
            .into_iter()
            .zip(self.shown_data)
            .enumerate()
        {
            if now_value != shown_value {
                packets.push(pvp::menu_property(self.id, i as i16, now_value));
                self.shown_data[i] = now_value;
            }
        }
        // `ServerPlayer.broadcastChanges`: contents diffs every tick.
        if current.slots != self.shown.slots || current.kinds != self.shown.kinds {
            player.changed();
            packets.push(self.contents_with(player, current));
        }
        self.shown = current;
        (current.active().then_some(now + TICK), packets)
    }

    /// `canPlaceItem`: bottles take potion containers into empty slots,
    /// the ingredient slot takes brewing reagents, the fuel slot takes
    /// brewing fuel.
    fn can_place(stand: &Stand, slot: usize, item: Item) -> bool {
        Self::can_place_at(&stand.slots, slot, item)
    }

    fn can_place_at(slots: &[Item; SLOTS], slot: usize, item: Item) -> bool {
        match slot {
            d @ 0..BOTTLES => is_potion_input(item) && slots[d].id() == 0,
            INGREDIENT => is_reagent(item),
            _ => fuel_uses(item) > 0 && slots[FUEL].id() == 0,
        }
    }

    pub fn click(&mut self, player: &mut Inventory, state: i32, slot: i16, button: u8, kind: u8) {
        if state < 0 {
            return;
        }
        let mut guard = self.stands.state.lock().unwrap();
        let Some(entry) = guard.entries.get_mut(&self.position) else {
            return;
        };
        entry.advance(Instant::now());
        let stand = &mut entry.stand;
        let changed = if kind == 5 {
            // LIMITS: drag-splitting does not carry potion kinds (see the
            // module header); quick-move and click placement do.
            let mut drag = std::mem::take(&mut player.drag);
            let mut cursor = player.cursor;
            // The predicate runs while `access` mutably borrows the slots:
            // check emptiness against the pre-drag snapshot.
            let slots_before = stand.slots;
            let mut access = (&mut stand.slots[..], &mut player.slots[9..45]);
            let changed = crate::inventory::apply_drag(
                &mut cursor,
                &mut drag,
                slot,
                button,
                &mut access,
                |idx, item| {
                    if idx < SLOTS {
                        Self::can_place_at(&slots_before, idx, item)
                    } else {
                        true
                    }
                },
            );
            player.drag = drag;
            player.cursor = cursor;
            changed
        } else {
            player.clear_drag();
            if !(0..MENU_SIZE as i16).contains(&slot) {
                return;
            }
            let index = slot as usize;
            match (kind, index) {
                (0, d) if d < SLOTS && button <= 1 => {
                    let cursor = player.cursor;
                    // Vanilla merges only same-component stacks: potions of
                    // different kinds never merge.
                    let merge_conflict = d < BOTTLES
                        && cursor.id() != 0
                        && stand.slots[d].id() != 0
                        && cursor.compatible(stand.slots[d])
                        && player.potion_kinds[45] != stand.kinds[d];
                    let allowed = !merge_conflict
                        && (cursor == Item::Empty || Self::can_place(stand, d, cursor));
                    if !allowed {
                        false
                    } else {
                        let taken = crate::inventory::pickup_stack(
                            &mut stand.slots[d],
                            &mut player.cursor,
                            button,
                            false,
                        );
                        if taken && d < BOTTLES {
                            // The cursor carries the bottle kind (side
                            // table index 45); the stand slot gave up its
                            // own on the way out.
                            std::mem::swap(&mut player.potion_kinds[45], &mut stand.kinds[d]);
                        }
                        taken
                    }
                }
                (1, d) if d < SLOTS && button <= 1 => {
                    let stack = stand.slots[d];
                    let kind = if d < BOTTLES { stand.kinds[d] } else { 0 };
                    let rest = player.insert_range(stack, (9..45).rev());
                    if d < BOTTLES && rest.id() == 0 && stack.id() != 0 {
                        // Whole-stack move: bridge the kind onto the landing
                        // slot (best effort — see module header).
                        if let Some(s) = (9..45).rev().find(|&s| {
                            player.slots[s].id() != 0 && player.slots[s].compatible(stack)
                        }) {
                            player.potion_kinds[s] = kind;
                            stand.kinds[d] = 0;
                        }
                    }
                    stand.slots[d] = rest;
                    stack != rest
                }
                (1, SLOTS..) if button <= 1 => {
                    let pidx = 9 + index - SLOTS;
                    let stack = player.slots[pidx];
                    let mut rest = stack;
                    if rest.id() != 0 {
                        for d in 0..SLOTS {
                            if !Self::can_place(stand, d, rest) {
                                continue;
                            }
                            let placed =
                                crate::inventory::insert_slots(&mut stand.slots, rest, [d]);
                            if placed != rest {
                                if d < BOTTLES {
                                    stand.kinds[d] = player.potion_kinds[pidx];
                                    player.potion_kinds[pidx] = 0;
                                }
                                rest = placed;
                                break;
                            }
                        }
                    }
                    if rest == stack {
                        rest = player
                            .insert_range(stack, if index - SLOTS < 36 { 36..45 } else { 9..36 });
                    }
                    player.slots[pidx] = rest;
                    stack != rest
                }
                (2, _) if button <= 8 || button == 40 => {
                    let hotbar = if button == 40 {
                        45
                    } else {
                        36 + button as usize
                    };
                    let held = player.slots[hotbar];
                    match index {
                        d if d < SLOTS => {
                            let allowed = held == Item::Empty || Self::can_place(stand, d, held);
                            if allowed && stand.slots[d] != held {
                                std::mem::swap(&mut stand.slots[d], &mut player.slots[hotbar]);
                                if d < BOTTLES {
                                    std::mem::swap(
                                        &mut stand.kinds[d],
                                        &mut player.potion_kinds[hotbar],
                                    );
                                }
                                true
                            } else {
                                false
                            }
                        }
                        _ => false,
                    }
                }
                _ => false,
            }
        };
        if changed || self.shown.slots != stand.slots || self.shown.kinds != stand.kinds {
            self.shown.slots = stand.slots;
            self.shown.kinds = stand.kinds;
            player.changed();
            drop(guard);
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        if let Some(entry) = self
            .stands
            .state
            .lock()
            .unwrap()
            .entries
            .get_mut(&self.position)
        {
            entry.viewing = false;
            entry.updated = Instant::now();
        }
    }
}
