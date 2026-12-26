//! Bounded, world-local furnaces. Cooking advances from elapsed time on access,
//! save, lighting reconciliation, or a progress update for the current viewer.
use crate::{
    crafting_db,
    inventory::{Inventory, apply_drag, insert_slots, pickup_all, pickup_stack},
};
use smolmc_protocol_777::pvp::{self, Item};
use smolmc_world::{Material, WorldHandle};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};
use tokio::{sync::watch, time::Instant};

const INPUT: usize = 0;
const FUEL: usize = 1;
const OUTPUT: usize = 2;
const SLOTS: usize = 3;
const MENU_SIZE: usize = SLOTS + 36;
const TICK: Duration = Duration::from_millis(50);
pub(crate) const MAX_FURNACES: usize = 64;
#[cfg(test)]
pub(crate) const LIT_STATE: i32 = 6883;
pub(crate) const LIT_EMISSION: u8 = 13;

/// The recipe-book furnace-input list: every smelting input of the furnace
/// bench (`AbstractFurnaceBlockEntity`'s quickCheck recipe set), sent in the
/// UpdateRecipes packet on join and config changes.
pub(crate) fn furnace_inputs() -> Vec<u8> {
    let mut inputs: Vec<i32> = crafting_db::SMELTING
        .iter()
        .filter(|r| r.bench == 0)
        .map(|r| r.input)
        .collect();
    inputs.sort_unstable();
    inputs.dedup();
    smolmc_protocol_777::recipes::furnace_inputs(&inputs)
}

/// Vanilla `AbstractFurnaceBlockEntity` cooking, driven by the generated
/// recipe/fuel database (`crafting_db`, derived from the vanilla 26.3 data):
/// `product` is `quickCheck.getRecipeFor(SingleRecipeInput)` per bench,
/// `fuel` resolves the `cooking_fuel` component burn time (the fast variant
/// for blast furnace and smoker — `predicate/block/fast_cooking.json`).
fn product(item: Item, bench: u8) -> Option<&'static crafting_db::SmeltRecipe> {
    crafting_db::SMELTING
        .iter()
        .find(|r| r.bench == bench && r.input == item.id())
}

/// `getTotalCookTime`: `ceil(cookingTime / speedMultiplier)` — `fast` is
/// the persisted `speedMultiplier > 1` state (set on every lighting from
/// the block context; smoker and blast furnace resolve the fast value).
/// `createExperience` (`AbstractFurnaceBlockEntity.java:429-436`):
/// `Mth.floor(amount * experience)` per recipesUsed entry, summed. LIMIT:
/// the fractional `+1` chance (level RNG) is not modelled.
fn used_xp(used: &[(u16, u32)]) -> i32 {
    let mut xp = 0;
    for &(idx, count) in used {
        if let Some(recipe) = crafting_db::SMELTING.get(idx as usize) {
            xp += ((count as f32) * recipe.xp) as i32;
        }
    }
    xp
}

fn total_cook(cook: i32, bench: u8, fast: bool) -> u16 {
    let speed = if fast && bench != 0 {
        crafting_db::SPEED_FAST
    } else {
        crafting_db::SPEED_NORMAL
    };
    ((cook as f32 / speed) as f64).ceil() as u16
}

/// `(burn_time, remainder_item_id)` for the fuel stack on this bench.
fn fuel(item: Item, bench: u8) -> (u16, i32) {
    crafting_db::FUELS
        .iter()
        .find(|f| f.item == item.id())
        .map_or((0, 0), |f| {
            (
                (if bench != 0 { f.burn_fast } else { f.burn }) as u16,
                f.remainder,
            )
        })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub slots: [Item; SLOTS],
    pub burn_left: u16,
    pub burn_total: u16,
    /// `cookingTimer` (data 2).
    pub progress: u16,
    /// `cookingTotalTime` (data 3): `setItem` sets it on every input change
    /// (`getTotalCookTime`, defaulting to 200 with no recipe); lighting
    /// rescales it with the bench speed ratio.
    pub cook_total: u16,
    /// 0 furnace, 1 blast_furnace, 2 smoker (`Material::furnace_type`).
    pub bench: u8,
    /// `speedMultiplier > 1`: set on every lighting from the fuel's
    /// `cooking_fuel` speed resolved in the block context (smoker and blast
    /// furnace resolve the fast multiplier); persists until replaced.
    pub speed_fast: bool,
    /// `recipesUsed` (`AbstractFurnaceBlockEntity.java:79`): completed cooks
    /// per smelting recipe index, awarded as experience on result take.
    /// LIMIT: capped at 8 distinct recipes (vanilla's map is unbounded) and
    /// not persisted (vanilla NBT `RecipesUsed`).
    pub used: [(u16, u32); 8],
}

impl Snapshot {
    pub fn valid(&self) -> bool {
        let [input, fuel_stack, output] = self.slots;
        self.bench <= 2
            && self.burn_total <= 20_000 // max fuel burn (lava bucket)
            && self.burn_left <= self.burn_total
            && (self.cook_total == 0 || self.progress <= self.cook_total)
            && (self.progress == 0 || self.ready_product().is_some())
            && (input == Item::Empty || product(input, self.bench).is_some())
            && (fuel_stack == Item::Empty
                || fuel(fuel_stack, self.bench).0 > 0
                || fuel_stack.id() == crafting_db::BUCKET)
            && (output == Item::Empty
                || product(input, self.bench).is_none_or(|r| {
                    let result = Item::new(r.result, r.count as u8, 0)
                        .expect("smelting result in registry");
                    output.compatible(result)
                }))
    }

    fn ready_product(&self) -> Option<Item> {
        let recipe = product(self.slots[INPUT], self.bench)?;
        let result = Item::new(recipe.result, recipe.count as u8, 0)?;
        let output = self.slots[OUTPUT];
        (output == Item::Empty
            || output.compatible(result) && output.count() + result.count() <= 64.min(result.max_count()))
            .then_some(result)
    }

    fn properties(self) -> [i16; 4] {
        [
            self.burn_left as i16,
            self.burn_total as i16,
            self.progress as i16,
            self.cook_total as i16,
        ]
    }

    fn active(&self) -> bool {
        self.burn_left > 0 || self.progress > 0 || self.can_ignite()
    }

    fn can_ignite(&self) -> bool {
        self.ready_product().is_some() && fuel(self.slots[FUEL], self.bench).0 > 0
    }

    /// `AbstractFurnaceBlockEntity.setItem(0, ..)`: a different (or empty)
    /// input stack resets `cookingTotalTime` (recipe lookup at the current
    /// speed, default 200) and zeroes `cookingTimer`.
    fn note_input_set(&mut self, old: Item) {
        let new = self.slots[INPUT];
        let same = new != Item::Empty && old.compatible(new);
        if !same {
            let fast = self.speed_fast;
            self.cook_total = (new.id() == 0)
                .then_some(200)
                .or_else(|| product(new, self.bench).map(|r| total_cook(r.cook, self.bench, fast)))
                .unwrap_or(200);
            self.progress = 0;
        }
    }

    /// `AbstractFurnaceBlockEntity.serverTick`, batched over elapsed ticks.
    /// The lighting tick already counts as cooking tick 1, so an item
    /// completes `cook_total - 1` ticks after the tick `litTimeRemaining`
    /// first turned nonzero.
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
            // `if (litTimeRemaining > 0) { wasLit = true; --litTimeRemaining;
            // isLit = litTimeRemaining > 0; }`
            let mut is_lit = false;
            if self.burn_left > 0 {
                self.burn_left -= 1;
                is_lit = self.burn_left > 0;
            }
            let has_ingredient = self.slots[INPUT].id() != 0;
            let has_fuel = self.slots[FUEL].id() != 0;
            if !is_lit && (!has_fuel || !has_ingredient) {
                if self.progress > 0 {
                    self.progress = self.progress.saturating_sub(2).min(self.cook_total);
                }
                if self.progress == 0 {
                    // Nothing left that any further tick can change before
                    // the next input edit: the remainder is a no-op.
                    break;
                }
                continue;
            }
            if !has_ingredient {
                self.progress = 0;
                continue;
            }
            // `quickCheck.getRecipeFor` — a missing recipe leaves the state
            // untouched (the timer is NOT reset).
            let Some(recipe) = product(self.slots[INPUT], self.bench) else {
                continue;
            };
            // Snapshots assembled outside `setItem` (save migration, direct
            // construction) may lack a total; `getTotalCookTime` falls back
            // to the recipe's own time at the persisted speed.
            if self.cook_total == 0 {
                self.cook_total = total_cook(recipe.cook, self.bench, self.speed_fast);
            }
            let burn_result =
                Item::new(recipe.result, recipe.count as u8, 0).expect("smelting result in registry");
            let output = self.slots[OUTPUT];
            if !(output.id() == 0
                || (output.compatible(burn_result)
                    && output.count() + burn_result.count() <= 64.min(burn_result.max_count())))
            {
                // `canBurn` false: `cookingTimer = 0`.
                self.progress = 0;
                continue;
            }
            if !is_lit {
                let (duration, remainder) = fuel(self.slots[FUEL], self.bench);
                if duration > 0 {
                    // `consumeFuel`: shrink by one; an emptied stack takes
                    // the craftRemainder (lava bucket -> bucket).
                    self.slots[FUEL].take(1);
                    if self.slots[FUEL].id() == 0 && remainder != 0 {
                        self.slots[FUEL] = Item::new(remainder, 1, 0).expect("remainder in registry");
                    }
                    self.burn_total = duration;
                    self.burn_left = duration;
                    // `speedMultiplier = getSpeedMultiplier(level, fuel)`:
                    // the block-context conditional resolves the fast
                    // multiplier on smoker and blast furnace.
                    self.speed_fast = self.bench != 0;
                    is_lit = true;
                    if self.cook_total > 0 && self.progress < self.cook_total {
                        let ratio = self.progress as f32 / self.cook_total as f32;
                        self.cook_total = total_cook(recipe.cook, self.bench, true);
                        self.progress = (ratio * self.cook_total as f32).ceil() as u16;
                    }
                }
            }
            if is_lit {
                self.progress += 1;
                if self.progress >= self.cook_total {
                    self.progress = 0;
                    self.cook_total = total_cook(recipe.cook, self.bench, true);
                    // `burn()`: empty result slot takes the stack, otherwise
                    // it grows by the result count; the input shrinks by one.
                    if self.slots[OUTPUT].id() == 0 {
                        self.slots[OUTPUT] = burn_result;
                    } else {
                        self.slots[OUTPUT] = self.slots[OUTPUT].with_count(
                            self.slots[OUTPUT].count() + burn_result.count(),
                        );
                    }
                    let input = self.slots[INPUT];
                    self.slots[INPUT].take(1);
                    // Wet sponge under a water bucket in the fuel slot.
                    if input.id() == crate::crafting_db::WET_SPONGE
                        && self.slots[FUEL].id() == crate::crafting_db::BUCKET
                    {
                        self.slots[FUEL] = Item::new(crate::crafting_db::WATER_BUCKET, 1, 0)
                            .expect("water_bucket in registry");
                    }
                    // `setRecipeUsed` (`AbstractFurnaceBlockEntity.java:380-387`):
                    // every completed cook accumulates `recipesUsed +1` for
                    // the recipe; `FurnaceResultSlot` awards and clears them
                    // on result take.
                    if let Some(idx) = crafting_db::SMELTING
                        .iter()
                        .position(|r| std::ptr::eq(r, recipe))
                        .filter(|&i| i <= u16::MAX as usize)
                        .map(|i| i as u16)
                    {
                        if let Some(pos) = self.used.iter().position(|(id, _)| *id == idx) {
                            self.used[pos].1 = self.used[pos].1.saturating_add(1);
                        } else if let Some(pos) = self.used.iter().position(|&(_, n)| n == 0) {
                            self.used[pos] = (idx, 1);
                        }
                    }
                }
            } else {
                self.progress = 0;
            }
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SavedSet {
    pub origin: Option<[i32; 3]>,
    pub entries: Vec<([i32; 3], Snapshot)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditError {
    Capacity,
    Busy,
    Unavailable,
}

#[derive(Debug)]
struct Entry {
    items: Snapshot,
    updated: Instant,
    /// Open viewer count (`AbstractFurnaceBlockEntity` is shared by every
    /// open `AbstractFurnaceMenu`; vanilla has no single-viewer lock).
    viewers: u32,
    editing: bool,
}

impl Entry {
    fn new(items: Snapshot, now: Instant) -> Self {
        Self {
            items,
            updated: now,
            viewers: 0,
            editing: false,
        }
    }

    fn advance(&mut self, now: Instant) {
        self.items.advance(&mut self.updated, now);
    }

    fn next_visual_deadline(&self) -> Option<Instant> {
        (self.items.burn_left > 0 || self.items.can_ignite())
            .then(|| self.updated + TICK * u32::from(self.items.burn_left.max(1)))
    }
}

#[derive(Debug)]
struct State {
    entries: BTreeMap<[i32; 3], Entry>,
    placing: BTreeSet<[i32; 3]>,
    published_lit: BTreeSet<[i32; 3]>,
}

pub(crate) type LitReconcile = (Vec<[i32; 3]>, Vec<([i32; 3], u8)>, Option<Instant>);

#[derive(Debug)]
pub(crate) struct Furnaces {
    origin: Option<[i32; 3]>,
    state: Mutex<State>,
    changed: watch::Sender<()>,
    worlds: Mutex<Option<Weak<crate::worlds::Worlds>>>,
}

pub(crate) struct Visual {
    pub lit: BTreeSet<[i32; 3]>,
    pub next: Option<Instant>,
}

impl Furnaces {
    pub fn new(_world: WorldHandle, saved: SavedSet) -> Self {
        let now = Instant::now();
        let mut published_lit = BTreeSet::new();
        let mut entries = BTreeMap::new();
        for (pos, contents) in saved.entries {
            if contents.burn_left > 0 {
                published_lit.insert(pos);
            }
            entries.insert(pos, Entry::new(contents, now));
        }
        Self {
            origin: saved.origin,
            state: Mutex::new(State {
                entries,
                placing: BTreeSet::new(),
                published_lit,
            }),
            changed: watch::channel(()).0,
            worlds: Mutex::new(None),
        }
    }

    pub fn bind_worlds(&self, worlds: &Arc<crate::worlds::Worlds>) {
        *self.worlds.lock().unwrap() = Some(Arc::downgrade(worlds));
    }

    pub fn wake_lighting(&self) {
        if let Some(worlds) = self.worlds.lock().unwrap().as_ref().and_then(Weak::upgrade) {
            worlds.wake_furnace_lighting();
        }
    }

    pub fn notify_changed(&self) {
        self.changed.send_replace(());
    }

    pub fn contains(&self, pos: [i32; 3]) -> bool {
        self.state.lock().unwrap().entries.contains_key(&pos)
    }

    pub fn has_pending_edit(&self) -> bool {
        let state = self.state.lock().unwrap();
        !state.placing.is_empty() || state.entries.values().any(|entry| entry.editing)
    }

    pub fn has_active(&self) -> bool {
        let state = self.state.lock().unwrap();
        state
            .entries
            .values()
            .any(|entry| entry.items.burn_left > 0 || entry.items.can_ignite())
    }

    #[cfg(test)]
    pub fn count(&self) -> usize {
        self.state.lock().unwrap().entries.len()
    }

    pub fn changes(&self) -> watch::Receiver<()> {
        self.changed.subscribe()
    }

    pub fn visuals(&self, now: Instant, mut visible: impl FnMut([i32; 3]) -> bool) -> Visual {
        let mut state = self.state.lock().unwrap();
        let mut lit = BTreeSet::new();
        let mut next: Option<Instant> = None;
        for (&pos, entry) in &mut state.entries {
            if !visible(pos) {
                continue;
            }
            entry.advance(now);
            if entry.items.burn_left > 0 {
                lit.insert(pos);
            }
            if let Some(deadline) = entry.next_visual_deadline() {
                next = Some(next.map_or(deadline, |current| current.min(deadline)));
            }
        }
        Visual { lit, next }
    }

    pub fn rendered_state(&self, position: [i32; 3], material: Material) -> i32 {
        if material.is_furnace() {
            let state = self.state.lock().unwrap();
            if state
                .entries
                .get(&position)
                .is_some_and(|entry| entry.items.burn_left > 0)
            {
                return material.furnace_lit_state();
            }
        }
        material.state()
    }

    pub fn lit_emitters_for(
        &self,
        now: Instant,
        mut is_furnace: impl FnMut([i32; 3]) -> bool,
    ) -> Vec<([i32; 3], u8)> {
        let mut state = self.state.lock().unwrap();
        let mut emitters = Vec::new();
        for (&pos, entry) in &mut state.entries {
            entry.advance(now);
            if entry.items.burn_left > 0 && is_furnace(pos) {
                emitters.push((pos, LIT_EMISSION));
            }
        }
        emitters
    }

    pub fn reconcile_lit(
        &self,
        now: Instant,
        mut is_furnace: impl FnMut([i32; 3]) -> bool,
    ) -> LitReconcile {
        let mut state = self.state.lock().unwrap();
        let mut current = Vec::new();
        let mut next: Option<Instant> = None;
        for (&pos, entry) in &mut state.entries {
            entry.advance(now);
            if !is_furnace(pos) {
                continue;
            }
            if entry.items.burn_left > 0 {
                current.push((pos, LIT_EMISSION));
            }
            if let Some(deadline) = entry.next_visual_deadline() {
                next = Some(next.map_or(deadline, |existing| existing.min(deadline)));
            }
        }
        let mut changed = Vec::new();
        for &(pos, _) in &current {
            if !state.published_lit.contains(&pos) {
                changed.push(pos);
            }
        }
        for &pos in &state.published_lit {
            if current.binary_search_by_key(&pos, |(p, _)| *p).is_err() {
                changed.push(pos);
            }
        }
        (changed, current, next)
    }

    pub fn set_published_lit(&self, emitters: &[([i32; 3], u8)]) {
        let mut state = self.state.lock().unwrap();
        state.published_lit = emitters
            .iter()
            .filter(|(_, lvl)| *lvl > 0)
            .map(|(pos, _)| *pos)
            .collect();
    }

    pub fn save(&self, now: Instant) -> SavedSet {
        let mut state = self.state.lock().unwrap();
        let mut entries = Vec::with_capacity(state.entries.len());
        for (&pos, entry) in &mut state.entries {
            entry.advance(now);
            entries.push((pos, entry.items));
        }
        SavedSet {
            origin: self.origin,
            entries,
        }
    }

    pub fn permits_terrain(&self, edits: &[([i32; 3], Material)], client: bool) -> bool {
        let state = self.state.lock().unwrap();
        edits.iter().all(|&(at, material)| {
            if material.is_furnace() {
                return client && state.placing.contains(&at);
            }
            if let Some(entry) = state.entries.get(&at) {
                return client && material.air() && entry.editing;
            }
            !state.placing.contains(&at)
        })
    }

    pub fn begin_edit(
        self: &Arc<Self>,
        at: [i32; 3],
        placing: bool,
        bench: u8,
        now: Instant,
    ) -> Result<Edit, EditError> {
        let mut state = self.state.lock().unwrap();
        let mut xp = 0;
        let slots = if placing {
            if state.entries.contains_key(&at) || state.placing.contains(&at) {
                return Err(EditError::Busy);
            }
            if state.entries.len() + state.placing.len() >= MAX_FURNACES {
                return Err(EditError::Capacity);
            }
            state.placing.insert(at);
            [Item::Empty; SLOTS]
        } else {
            let Some(entry) = state.entries.get_mut(&at) else {
                return Err(EditError::Unavailable);
            };
            // `AbstractFurnaceBlockEntity.preRemoveSideEffects` runs on break
            // even while viewers have the menu open (they close through
            // `stillValid`/`menu_in_reach`), so open viewers do NOT block the
            // edit; a concurrent terrain edit does.
            if entry.editing {
                return Err(EditError::Busy);
            }
            entry.advance(now);
            entry.editing = true;
            xp = used_xp(&entry.items.used);
            entry.items.slots
        };
        Ok(Edit {
            furnaces: Arc::clone(self),
            position: at,
            placing,
            bench,
            slots,
            xp,
            committed: AtomicBool::new(false),
        })
    }

    pub fn open(self: &Arc<Self>, at: [i32; 3], id: i32, now: Instant) -> Option<Menu> {
        let mut state = self.state.lock().unwrap();
        let entry = state.entries.get_mut(&at)?;
        if entry.editing {
            return None;
        }
        entry.viewers += 1;
        entry.advance(now);
        Some(Menu {
            id,
            furnaces: Arc::clone(self),
            position: at,
            shown: entry.items,
            shown_data: entry.items.properties(),
        })
    }

    fn snapshot_at(&self, at: [i32; 3], now: Instant) -> Option<Snapshot> {
        let mut state = self.state.lock().unwrap();
        let entry = state.entries.get_mut(&at)?;
        entry.advance(now);
        Some(entry.items)
    }
}

#[derive(Debug)]
pub(crate) struct Edit {
    furnaces: Arc<Furnaces>,
    position: [i32; 3],
    placing: bool,
    bench: u8,
    pub slots: [Item; SLOTS],
    /// Stored `recipesUsed` XP at edit start (`preRemoveSideEffects` pops it
    /// as experience orbs when a breaking edit commits).
    xp: i32,
    committed: AtomicBool,
}

impl Edit {
    pub fn xp(&self) -> i32 {
        self.xp
    }
}

impl Edit {
    pub fn commit(&self) {
        if self.committed.swap(true, Relaxed) {
            return;
        }
        let now = Instant::now();
        let mut state = self.furnaces.state.lock().unwrap();
        if self.placing {
            state.placing.remove(&self.position);
            state.entries.insert(
                self.position,
                Entry::new(
                    Snapshot {
                        bench: self.bench,
                        ..Snapshot::default()
                    },
                    now,
                ),
            );
        } else {
            state.entries.remove(&self.position);
            state.published_lit.remove(&self.position);
        }
        drop(state);
        self.furnaces.notify_changed();
        self.furnaces.wake_lighting();
    }
}

impl Drop for Edit {
    fn drop(&mut self) {
        if self.committed.load(Relaxed) {
            return;
        }
        let mut state = self.furnaces.state.lock().unwrap();
        if self.placing {
            state.placing.remove(&self.position);
        } else if let Some(entry) = state.entries.get_mut(&self.position) {
            entry.editing = false;
        }
    }
}

pub(crate) struct Menu {
    pub id: i32,
    furnaces: Arc<Furnaces>,
    position: [i32; 3],
    shown: Snapshot,
    /// The data values the client last received (`ContainerSynchronizer`
    /// baseline): data and contents diffs both broadcast every tick.
    shown_data: [i16; 4],
}

impl Menu {
    pub fn position(&self) -> [i32; 3] {
        self.position
    }

    fn contents_with(&self, player: &Inventory, items: Snapshot) -> Vec<u8> {
        let mut slots = [Item::Empty; MENU_SIZE];
        slots[..SLOTS].copy_from_slice(&items.slots);
        slots[SLOTS..].copy_from_slice(&player.slots[9..45]);
        pvp::menu_contents(self.id, player.revision, &slots, player.cursor)
    }

    pub fn contents(&self, player: &Inventory) -> Vec<u8> {
        let items = self
            .furnaces
            .state
            .lock()
            .unwrap()
            .entries
            .get(&self.position)
            .map_or_else(Snapshot::default, |entry| entry.items);
        self.contents_with(player, items)
    }

    pub fn initial(&self, player: &Inventory) -> Vec<Vec<u8>> {
        // The menu type mirrors the bench block (`MENUS` registry: furnace
        // 14, blast_furnace 10, smoker 22).
        let open = match self.shown.bench {
            1 => pvp::open_blast_furnace(self.id),
            2 => pvp::open_smoker(self.id),
            _ => pvp::open_furnace(self.id),
        };
        let mut packets = vec![open, self.contents_with(player, self.shown)];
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
        let Some(current) = self.furnaces.snapshot_at(self.position, now) else {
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
        // `ServerPlayer.broadcastChanges`: contents diffs broadcast every
        // tick as well, so the result appears on the completion tick.
        if current.slots != self.shown.slots {
            player.changed();
            packets.push(self.contents_with(player, current));
        }
        self.shown = current;
        // An active furnace changes every tick (`ContainerSynchronizer`
        // cadence): wake the viewer loop each tick so data and contents
        // diffs stay tick-exact.
        (current.active().then_some(now + TICK), packets)
    }

    /// Returns the stored `recipesUsed` experience popped by a result-slot
    /// take (`FurnaceResultSlot.onTake`/`onQuickCraft` ->
    /// `awardUsedRecipesAndPopExperience`), for the caller to spawn as
    /// experience orbs at the furnace.
    pub fn click(&mut self, player: &mut Inventory, state: i32, slot: i16, button: u8, kind: u8) -> i32 {
        if state < 0 {
            return 0;
        }
        let mut guard = self.furnaces.state.lock().unwrap();
        let Some(entry) = guard.entries.get_mut(&self.position) else {
            return 0;
        };
        entry.advance(Instant::now());
        let items = &mut entry.items;
        let before = items.slots;
        let bench = items.bench;
        let was_active = items.active();
        let mut took_output = false;
        let changed = if kind == 5 {
            let mut drag = std::mem::take(&mut player.drag);
            let mut cursor = player.cursor;
            let mut access = (&mut items.slots[..], &mut player.slots[9..45]);
            let changed = apply_drag(
                &mut cursor,
                &mut drag,
                slot,
                button,
                &mut access,
                |idx, item| match idx {
                    // `canPlaceItem(0, ..)`: the ingredient slot takes any
                    // item; the recipe check happens in `serverTick`.
                    INPUT => true,
                    // `canPlaceItem(1, ..)`: cooking fuel, or a bucket
                    // (wet-sponge drying).
                    FUEL => fuel(item, bench).0 > 0 || item.id() == crafting_db::BUCKET,
                    OUTPUT => false,
                    _ => true,
                },
            );
            player.drag = drag;
            player.cursor = cursor;
            changed
        } else {
            player.clear_drag();
            if !(0..MENU_SIZE as i16).contains(&slot) {
                return 0;
            }
            let index = slot as usize;
            match (kind, index) {
                (0, OUTPUT) if button <= 1 => {
                    let output = &mut items.slots[OUTPUT];
                    let cursor = player.cursor;
                    if *output != Item::Empty
                        && (cursor == Item::Empty || cursor.compatible(*output))
                    {
                        let taken = output.take(output.max_count() - cursor.count());
                        if taken != Item::Empty {
                            player.cursor = taken.with_count(cursor.count() + taken.count());
                            took_output = true;
                        }
                        taken != Item::Empty
                    } else {
                        false
                    }
                }
                (0, INPUT | FUEL) if button <= 1 => {
                    let cursor = player.cursor;
                    let allowed = cursor == Item::Empty
                        || index == INPUT
                        || fuel(cursor, bench).0 > 0
                        || cursor.id() == crafting_db::BUCKET;
                    allowed
                        && pickup_stack(&mut items.slots[index], &mut player.cursor, button, false)
                }
                (0, SLOTS..) if button <= 1 => pickup_stack(
                    &mut player.slots[9 + index - SLOTS],
                    &mut player.cursor,
                    button,
                    false,
                ),
                (1, 0..SLOTS) if button <= 1 => {
                    let stack = items.slots[index];
                    items.slots[index] = player.insert_range(stack, (9..45).rev());
                    let moved = stack != items.slots[index];
                    took_output |= index == OUTPUT && moved;
                    moved
                }
                (1, SLOTS..) if button <= 1 => {
                    let index = 9 + index - SLOTS;
                    let stack = player.slots[index];
                    let mut rest = stack;
                    // Vanilla quick-move: fuel items take the fuel slot
                    // (`canPlaceItem(1, ..)`); anything else the ingredient
                    // slot, which accepts any item.
                    if fuel(rest, bench).0 > 0 || rest.id() == crafting_db::BUCKET {
                        rest = insert_slots(&mut items.slots, rest, [FUEL]);
                    }
                    if rest == stack {
                        rest = insert_slots(&mut items.slots, rest, [INPUT]);
                    }
                    if rest == stack {
                        rest = player.insert_range(stack, if index < 36 { 36..45 } else { 9..36 });
                    }
                    player.slots[index] = rest;
                    stack != rest
                }
                (2, _) if button <= 8 || button == 40 => {
                    let hotbar = if button == 40 {
                        45
                    } else {
                        36 + button as usize
                    };
                    match index {
                        OUTPUT => {
                            if items.slots[OUTPUT] != Item::Empty
                                && player.slots[hotbar] == Item::Empty
                            {
                                std::mem::swap(&mut items.slots[OUTPUT], &mut player.slots[hotbar]);
                                took_output = true;
                                true
                            } else {
                                false
                            }
                        }
                        INPUT | FUEL => {
                            let held = player.slots[hotbar];
                            let allowed = held == Item::Empty
                                || index == INPUT
                                || fuel(held, bench).0 > 0
                                || held.id() == crafting_db::BUCKET;
                            if allowed && items.slots[index] != held {
                                std::mem::swap(&mut items.slots[index], &mut player.slots[hotbar]);
                                true
                            } else {
                                false
                            }
                        }
                        _ => {
                            let at = 9 + index - SLOTS;
                            if at == hotbar || player.slots[at] == player.slots[hotbar] {
                                false
                            } else {
                                player.slots.swap(at, hotbar);
                                true
                            }
                        }
                    }
                }
                (6, _) if button == 0 => {
                    let mut cursor = player.cursor;
                    let saved_output = items.slots[OUTPUT];
                    // Skip furnace output slot in pickup_all, matching AbstractFurnaceMenu.
                    items.slots[OUTPUT] = Item::Empty;
                    let mut access = (&mut items.slots[..], &mut player.slots[9..45]);
                    let changed = pickup_all(&mut cursor, MENU_SIZE, &mut access);
                    items.slots[OUTPUT] = saved_output;
                    player.cursor = cursor;
                    changed
                }
                _ => false,
            }
        };
        // `FurnaceResultSlot.checkTakeAchievements` ->
        // `awardUsedRecipesAndPopExperience`
        // (`AbstractFurnaceBlockEntity.java:397-410`): a result-slot take
        // pops and clears the stored recipesUsed experience.
        let xp = if took_output {
            let xp = used_xp(&items.used);
            items.used = [(0, 0); 8];
            xp
        } else {
            0
        };
        // `AbstractFurnaceBlockEntity.setItem(0, ..)`: a different input
        // stack resets the recipe total (and the timer).
        items.note_input_set(before[INPUT]);
        let active_now = items.active();
        if changed || self.shown.slots != items.slots || active_now != was_active {
            self.shown.slots = items.slots;
            player.changed();
            drop(guard);
            self.furnaces.notify_changed();
            self.furnaces.wake_lighting();
        } else {
            drop(guard);
        }
        xp
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        if let Some(entry) = self
            .furnaces
            .state
            .lock()
            .unwrap()
            .entries
            .get_mut(&self.position)
        {
            entry.viewers = entry.viewers.saturating_sub(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_face_expires_without_a_menu_viewer() {
        let furnaces = Furnaces::new(
            WorldHandle {
                id: smolmc_world::WorldId(1),
                generation: 1,
            },
            SavedSet {
                origin: Some([10, 64, 8]),
                entries: vec![(
                    [10, 64, 8],
                    Snapshot {
                        burn_left: 100,
                        burn_total: 300,
                        ..Default::default()
                    },
                )],
            },
        );
        let now = Instant::now();
        assert!(furnaces.visuals(now, |_| true).lit.contains(&[10, 64, 8]));
        assert_eq!(
            furnaces.rendered_state([10, 64, 8], Material::Furnace),
            LIT_STATE
        );
        let visual = furnaces.visuals(now + TICK * 100, |_| true);
        assert!(visual.lit.is_empty());
        assert!(visual.next.is_none());
        assert_eq!(
            furnaces.rendered_state([10, 64, 8], Material::Furnace),
            Material::Furnace.state()
        );
    }

    #[test]
    fn elapsed_cooking_respects_output_capacity_and_consumes_only_required_fuel() {
        let now = Instant::now();
        let stack = |id, count| Item::new(id, count, 0).unwrap();
        let mut updated = now;
        let mut items = Snapshot {
            slots: [stack(1017, 4), stack(1060, 6), stack(1018, 63)],
            ..Default::default()
        };
        items.advance(&mut updated, now + TICK * 110);
        assert_eq!(items.progress, 110);
        // Stick burns 100 ticks: lit on tick 1, relit on tick 101
        // (`litTimeRemaining` hits 0, `consumeFuel` refills before the
        // cooking tick of the same serverTick).
        assert_eq!(items.burn_left, 91);
        assert_eq!(items.slots[FUEL], stack(1060, 4));
        items.advance(&mut updated, now + TICK * 3000);
        // One cook completes (output 63 -> 64); the full output then fails
        // `canBurn`, so no further fuel is consumed.
        assert_eq!(
            items.slots,
            [stack(1017, 3), stack(1060, 4), stack(1018, 64)]
        );
        assert_eq!((items.progress, items.burn_left), (0, 0));
        assert!(items.valid());
    }

    #[test]
    fn multiple_furnaces_run_independently_enforce_cap_and_reconcile_light() {
        let world = WorldHandle {
            id: smolmc_world::WorldId(1),
            generation: 1,
        };
        let a = [10, 64, 8];
        let b = [12, 64, 8];
        let stack = |id, count| Item::new(id, count, 0).unwrap();
        let furnaces = Arc::new(Furnaces::new(
            world,
            SavedSet {
                origin: None,
                entries: vec![
                    (
                        a,
                        Snapshot {
                            slots: [stack(1017, 2), stack(1060, 2), Item::Empty],
                            ..Default::default()
                        },
                    ),
                    (b, Snapshot::default()),
                ],
            },
        ));
        let now = Instant::now();
        let _menu_a = furnaces.open(a, 1, now).unwrap();
        // Vanilla shares one `AbstractFurnaceBlockEntity` across every open
        // `AbstractFurnaceMenu` (viewers all get `broadcastChanges`): a
        // second viewer of the same furnace opens — there is no
        // single-viewer lock.
        let _menu_a2 = furnaces.open(a, 2, now).unwrap();
        let menu_b = furnaces.open(b, 3, now).unwrap();
        drop(menu_b);
        drop(_menu_a2);

        // Idle until elapsed >= 1 tick ignites furnace a.
        let (changed, lit, next) = furnaces.reconcile_lit(now + TICK, |_| true);
        assert_eq!(changed, vec![a]);
        assert_eq!(lit, vec![(a, LIT_EMISSION)]);
        assert!(next.is_some());
        furnaces.set_published_lit(&lit);

        // After burn finishes (2 sticks = 200 ticks total), reconcile reports extinguish back to empty.
        let (changed, lit, next) = furnaces.reconcile_lit(now + TICK * 202, |_| true);
        assert_eq!(changed, vec![a]);
        assert!(lit.is_empty());
        assert!(next.is_none());
        furnaces.set_published_lit(&lit);

        // Enforce MAX_FURNACES across committed + in-flight edits, and release aborted edits.
        let mut edits = Vec::new();
        for i in 0..(MAX_FURNACES - 2) {
            edits.push(
                furnaces
                    .begin_edit([20 + i as i32, 64, 8], true, 0, now)
                    .unwrap(),
            );
        }
        assert_eq!(
            furnaces.begin_edit([200, 64, 8], true, 0, now).unwrap_err(),
            EditError::Capacity
        );
        drop(edits.pop());
        let retry = furnaces.begin_edit([200, 64, 8], true, 0, now).unwrap();
        retry.commit();
        for edit in edits {
            edit.commit();
        }
        assert_eq!(furnaces.count(), MAX_FURNACES);
    }

    #[test]
    fn extended_smelting_coal_block_and_directional_lit_state_work() {
        let now = Instant::now();
        let stack = |id, count| Item::new(id, count, 0).unwrap();
        let mut updated = now;
        // Raw gold smelted with a coal block (16000 ticks burn total).
        let mut items = Snapshot {
            slots: [stack(1021, 1), stack(112, 1), Item::Empty],
            ..Default::default()
        };
        items.advance(&mut updated, now + TICK * 200);
        assert_eq!(items.slots, [Item::Empty, Item::Empty, stack(1022, 1)]);
        // Lit on tick 1 (no decrement), 199 decrements through tick 200.
        assert_eq!((items.burn_total, items.burn_left), (16000, 15801));
        assert!(items.valid());

        // Cobblestone -> stone and raw_copper -> copper_ingot.
        assert_eq!(product(stack(62, 1), 0).map(|r| r.result), Some(1));
        assert_eq!(product(stack(1019, 1), 0).map(|r| r.result), Some(1020));

        let east = Material::furnace_facing(3);
        let furnaces = Furnaces::new(
            WorldHandle {
                id: smolmc_world::WorldId(1),
                generation: 1,
            },
            SavedSet {
                origin: None,
                entries: vec![([4, 64, 8], items)],
            },
        );
        assert_eq!(
            furnaces.rendered_state([4, 64, 8], east),
            east.furnace_lit_state()
        );
    }

    #[test]
    fn stale_revision_shift_clicks_log_fuel_fallback_and_drag_work() {
        let handle = WorldHandle {
            id: smolmc_world::WorldId(1),
            generation: 1,
        };
        let furnaces = Arc::new(Furnaces::new(handle, SavedSet::default()));
        let pos = [6, 64, 8];
        let now = Instant::now();
        furnaces.begin_edit(pos, true, 0, now).unwrap().commit();
        let mut menu = furnaces.open(pos, 1, now).unwrap();
        let mut player = Inventory::default();
        let cobble = Item::named("minecraft:cobblestone", 4).unwrap();
        let oak_log = Item::named("minecraft:oak_log", 3).unwrap();
        let stone = Item::named("minecraft:stone", 4).unwrap();
        player.slots[10] = cobble;
        player.slots[11] = oak_log;
        player.slots[12] = stone;
        player.changed(); // revision is 1 while clicks pipeline state = 0

        // Shift-left cobblestone -> INPUT; shift-right dual-role oak_log -> falls back to FUEL!
        menu.click(&mut player, 0, (SLOTS + 1) as i16, 0, 1);
        menu.click(&mut player, 0, (SLOTS + 2) as i16, 1, 1);
        assert_eq!(player.slots[10], Item::Empty);
        assert_eq!(player.slots[11], Item::Empty);

        // Shift-clicking non-smeltable stone moves it to hotbar, not furnace slots.
        menu.click(&mut player, 0, (SLOTS + 3) as i16, 0, 1);
        assert_eq!(player.slots[12], Item::Empty);
        assert!(player.slots[36..45].contains(&stone));

        // Drag oak_log over INPUT/OUTPUT/FUEL skips OUTPUT and INPUT (incompatible), places in FUEL.
        player.cursor = oak_log.with_count(2);
        menu.click(&mut player, 0, -999, 0, 5);
        menu.click(&mut player, 0, INPUT as i16, 1, 5);
        menu.click(&mut player, 0, OUTPUT as i16, 1, 5);
        menu.click(&mut player, 0, FUEL as i16, 1, 5);
        menu.click(&mut player, 0, -999, 2, 5);
        assert_eq!(player.cursor, Item::Empty);
        drop(menu);
        let guard = furnaces.state.lock().unwrap();
        assert_eq!(guard.entries[&pos].items.slots[INPUT], cobble);
        assert_eq!(guard.entries[&pos].items.slots[FUEL], oak_log.with_count(5));
    }
}
