//! Bounded independent single chests (up to 64/world). Each menu holds an exclusive viewing lease
//! so clicks never use another player's stale slots, and placement/breaking remain atomic with terrain receipts.
use crate::inventory::{Inventory, apply_drag, insert_slots, pickup_all, pickup_stack};
use smolmc_protocol_777::pvp::{self, Item};
use smolmc_world::{Material, WorldHandle};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
};
use tokio::sync::watch;

pub(crate) const CHEST_SLOTS: usize = 27;
pub(crate) const MAX_CHESTS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EditError {
    Capacity,
    Busy,
    Unavailable,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SavedSet {
    pub anchor: Option<[i32; 3]>,
    pub entries: Vec<([i32; 3], [Item; CHEST_SLOTS])>,
}

#[derive(Debug)]
struct Entry {
    slots: [Item; CHEST_SLOTS],
    viewing: bool,
    editing: bool,
}

#[derive(Debug)]
struct State {
    entries: BTreeMap<[i32; 3], Entry>,
    placing: BTreeSet<[i32; 3]>,
}

#[derive(Debug)]
pub(crate) struct Chests {
    anchor: Option<[i32; 3]>,
    state: Mutex<State>,
    changed: watch::Sender<u64>,
}

pub(crate) struct Menu {
    chests: Arc<Chests>,
    position: [i32; 3],
    partner: Option<[i32; 3]>,
    pub id: i32,
}

impl Chests {
    pub fn new(_world: WorldHandle, saved: SavedSet) -> Self {
        let mut entries = BTreeMap::new();
        for (pos, slots) in saved.entries {
            entries.insert(
                pos,
                Entry {
                    slots,
                    viewing: false,
                    editing: false,
                },
            );
        }
        Self {
            anchor: saved.anchor,
            state: Mutex::new(State {
                entries,
                placing: BTreeSet::new(),
            }),
            changed: watch::channel(0).0,
        }
    }

    pub fn is_anchor(&self, at: [i32; 3]) -> bool {
        self.anchor == Some(at)
    }

    pub fn contains(&self, at: [i32; 3]) -> bool {
        self.state.lock().unwrap().entries.contains_key(&at)
    }

    pub fn has_pending_edit(&self) -> bool {
        let state = self.state.lock().unwrap();
        !state.placing.is_empty() || state.entries.values().any(|entry| entry.editing)
    }

    pub fn open_positions(&self) -> Vec<[i32; 3]> {
        self.state
            .lock()
            .unwrap()
            .entries
            .iter()
            .filter_map(|(&pos, entry)| entry.viewing.then_some(pos))
            .collect()
    }

    pub fn subscribe(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    fn notify_changed(&self) {
        self.changed.send_modify(|v| *v = v.wrapping_add(1));
    }

    pub fn save(&self) -> SavedSet {
        let state = self.state.lock().unwrap();
        let entries = state
            .entries
            .iter()
            .map(|(&pos, entry)| (pos, entry.slots))
            .collect();
        SavedSet {
            anchor: self.anchor,
            entries,
        }
    }

    pub fn permits_terrain(&self, edits: &[([i32; 3], Material)], client: bool) -> bool {
        let state = self.state.lock().unwrap();
        edits.iter().all(|&(at, material)| {
            if material.is_chest() {
                return client && (state.placing.contains(&at) || state.entries.contains_key(&at));
            }
            if let Some(entry) = state.entries.get(&at) {
                return client && material.air() && entry.editing && self.anchor != Some(at);
            }
            !state.placing.contains(&at)
        })
    }

    pub fn begin_edit(self: &Arc<Self>, at: [i32; 3], placing: bool) -> Result<Edit, EditError> {
        let mut state = self.state.lock().unwrap();
        let slots = if placing {
            if state.entries.contains_key(&at) || state.placing.contains(&at) {
                return Err(EditError::Busy);
            }
            if state.entries.len() + state.placing.len() >= MAX_CHESTS {
                return Err(EditError::Capacity);
            }
            state.placing.insert(at);
            [Item::Empty; CHEST_SLOTS]
        } else {
            if self.anchor == Some(at) {
                return Err(EditError::Unavailable);
            }
            let Some(entry) = state.entries.get_mut(&at) else {
                return Err(EditError::Unavailable);
            };
            if entry.viewing || entry.editing {
                return Err(EditError::Busy);
            }
            entry.editing = true;
            entry.slots
        };
        Ok(Edit {
            chests: Arc::clone(self),
            position: at,
            placing,
            slots,
            committed: AtomicBool::new(false),
        })
    }

    #[cfg(test)]
    pub fn open(self: &Arc<Self>, at: [i32; 3], window: i32) -> Option<Menu> {
        self.open_with_partner(at, None, true, window)
    }

    pub fn open_with_partner(
        self: &Arc<Self>,
        at: [i32; 3],
        partner: Option<[i32; 3]>,
        left_first: bool,
        window: i32,
    ) -> Option<Menu> {
        let (first, second) = match (partner, left_first) {
            (Some(p), false) => (p, Some(at)),
            (Some(p), true) => (at, Some(p)),
            (None, _) => (at, None),
        };
        let mut state = self.state.lock().unwrap();
        let entry = state.entries.get(&first)?;
        if entry.viewing || entry.editing {
            return None;
        }
        if let Some(p) = second {
            let pe = state.entries.get(&p)?;
            if pe.viewing || pe.editing {
                return None;
            }
            state.entries.get_mut(&p)?.viewing = true;
        }
        state.entries.get_mut(&first)?.viewing = true;
        drop(state);
        self.notify_changed();
        Some(Menu {
            chests: Arc::clone(self),
            position: first,
            partner: second,
            id: window,
        })
    }
}

#[derive(Debug)]
pub(crate) struct Edit {
    chests: Arc<Chests>,
    position: [i32; 3],
    placing: bool,
    pub slots: [Item; CHEST_SLOTS],
    committed: AtomicBool,
}

impl Edit {
    pub fn commit(&self) {
        if self.committed.swap(true, Relaxed) {
            return;
        }
        let mut state = self.chests.state.lock().unwrap();
        if self.placing {
            state.placing.remove(&self.position);
            state.entries.insert(
                self.position,
                Entry {
                    slots: [Item::Empty; CHEST_SLOTS],
                    viewing: false,
                    editing: false,
                },
            );
        } else {
            state.entries.remove(&self.position);
        }
        drop(state);
        self.chests.notify_changed();
    }
}

impl Drop for Edit {
    fn drop(&mut self) {
        if self.committed.load(Relaxed) {
            return;
        }
        let mut state = self.chests.state.lock().unwrap();
        if self.placing {
            state.placing.remove(&self.position);
        } else if let Some(entry) = state.entries.get_mut(&self.position) {
            entry.editing = false;
        }
    }
}

impl Menu {
    pub fn position(&self) -> [i32; 3] {
        self.position
    }

    pub fn partner(&self) -> Option<[i32; 3]> {
        self.partner
    }

    pub fn is_double(&self) -> bool {
        self.partner.is_some()
    }

    pub fn in_reach(&self, position: [f64; 3], crouching: bool) -> bool {
        crate::gameplay::menu_block_in_reach(self.position, position, crouching)
            || self
                .partner
                .is_some_and(|p| crate::gameplay::menu_block_in_reach(p, position, crouching))
    }

    pub fn contents(&self, player: &Inventory) -> Vec<u8> {
        let chest_slots = if self.partner.is_some() {
            CHEST_SLOTS * 2
        } else {
            CHEST_SLOTS
        };
        let mut slots = vec![Item::Empty; chest_slots + 36];
        let state = self.chests.state.lock().unwrap();
        if let Some(entry) = state.entries.get(&self.position) {
            slots[..CHEST_SLOTS].copy_from_slice(&entry.slots);
        }
        if let Some(p) = self.partner
            && let Some(entry) = state.entries.get(&p)
        {
            slots[CHEST_SLOTS..chest_slots].copy_from_slice(&entry.slots);
        }
        drop(state);
        slots[chest_slots..].copy_from_slice(&player.slots[9..45]);
        pvp::menu_contents(self.id, player.revision, &slots, player.cursor)
    }

    pub fn click(&self, player: &mut Inventory, state: i32, slot: i16, button: u8, kind: u8) {
        if state < 0 {
            return;
        }
        let mut guard = self.chests.state.lock().unwrap();
        let chest_slots = if self.partner.is_some() {
            CHEST_SLOTS * 2
        } else {
            CHEST_SLOTS
        };
        let mut combined = [Item::Empty; CHEST_SLOTS * 2];
        let Some(e1) = guard.entries.get(&self.position) else {
            return;
        };
        combined[..CHEST_SLOTS].copy_from_slice(&e1.slots);
        if let Some(p) = self.partner {
            let Some(e2) = guard.entries.get(&p) else {
                return;
            };
            combined[CHEST_SLOTS..].copy_from_slice(&e2.slots);
        }
        let buf = &mut combined[..chest_slots];
        if kind == 5 {
            let mut drag = std::mem::take(&mut player.drag);
            let mut cursor = player.cursor;
            let mut access = (buf, &mut player.slots[9..45]);
            let changed = apply_drag(&mut cursor, &mut drag, slot, button, &mut access, |_, _| {
                true
            });
            player.drag = drag;
            player.cursor = cursor;
            if changed {
                guard
                    .entries
                    .get_mut(&self.position)
                    .unwrap()
                    .slots
                    .copy_from_slice(&combined[..CHEST_SLOTS]);
                if let Some(p) = self.partner {
                    guard
                        .entries
                        .get_mut(&p)
                        .unwrap()
                        .slots
                        .copy_from_slice(&combined[CHEST_SLOTS..]);
                }
                player.changed();
            }
            return;
        }
        player.clear_drag();
        if !(0..(chest_slots + 36) as i16).contains(&slot) {
            return;
        }
        let slot = slot as usize;
        let changed = match kind {
            0 if button <= 1 => {
                let dst = if slot < chest_slots {
                    &mut combined[slot]
                } else {
                    &mut player.slots[9 + slot - chest_slots]
                };
                pickup_stack(dst, &mut player.cursor, button, false)
            }
            1 if button <= 1 => {
                let (original, remaining) = if slot < chest_slots {
                    let original = combined[slot];
                    let remaining = player.insert_range(original, (9..45).rev());
                    combined[slot] = remaining;
                    (original, remaining)
                } else {
                    let slot = 9 + slot - chest_slots;
                    let original = player.slots[slot];
                    let remaining =
                        insert_slots(&mut combined[..chest_slots], original, 0..chest_slots);
                    player.slots[slot] = remaining;
                    (original, remaining)
                };
                original != remaining
            }
            2 if button <= 8 || button == 40 => {
                let target = if button == 40 {
                    45
                } else {
                    36 + button as usize
                };
                if slot < chest_slots {
                    let changed = combined[slot] != player.slots[target];
                    std::mem::swap(&mut combined[slot], &mut player.slots[target]);
                    changed
                } else {
                    let at = 9 + slot - chest_slots;
                    if at == target || player.slots[at] == player.slots[target] {
                        false
                    } else {
                        player.slots.swap(at, target);
                        true
                    }
                }
            }
            6 if button == 0 => {
                let mut cursor = player.cursor;
                let mut access = (&mut combined[..chest_slots], &mut player.slots[9..45]);
                let changed = pickup_all(&mut cursor, chest_slots + 36, &mut access);
                player.cursor = cursor;
                changed
            }
            _ => false,
        };
        if changed {
            guard
                .entries
                .get_mut(&self.position)
                .unwrap()
                .slots
                .copy_from_slice(&combined[..CHEST_SLOTS]);
            if let Some(p) = self.partner {
                guard
                    .entries
                    .get_mut(&p)
                    .unwrap()
                    .slots
                    .copy_from_slice(&combined[CHEST_SLOTS..]);
            }
            player.changed();
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        let mut state = self.chests.state.lock().unwrap();
        if let Some(entry) = state.entries.get_mut(&self.position) {
            entry.viewing = false;
        }
        if let Some(p) = self.partner
            && let Some(entry) = state.entries.get_mut(&p)
        {
            entry.viewing = false;
        }
        drop(state);
        self.chests.notify_changed();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use smolmc_world::WorldId;

    fn world() -> WorldHandle {
        WorldHandle {
            id: WorldId(1),
            generation: 1,
        }
    }

    #[test]
    fn independent_chests_isolate_locks_enforce_cap_and_rollback() {
        let anchor = [10, 64, 8];
        let chests = Arc::new(Chests::new(
            world(),
            SavedSet {
                anchor: Some(anchor),
                entries: vec![(anchor, [Item::Empty; CHEST_SLOTS])],
            },
        ));
        assert!(chests.is_anchor(anchor));
        assert_eq!(
            chests.begin_edit(anchor, false).unwrap_err(),
            EditError::Unavailable
        );
        assert!(!chests.permits_terrain(&[(anchor, Material::Air)], true));

        let c1 = [4, 64, 8];
        let e1 = chests.begin_edit(c1, true).unwrap();
        assert!(chests.has_pending_edit());
        assert!(chests.permits_terrain(&[(c1, Material::StorageChest)], true));
        assert!(!chests.permits_terrain(&[(c1, Material::StorageChest)], false));
        e1.commit();

        let c2 = [6, 64, 8];
        let e2 = chests.begin_edit(c2, true).unwrap();
        drop(e2);
        assert!(!chests.contains(c2));
        chests.begin_edit(c2, true).unwrap().commit();

        let menu1 = chests.open(c1, 1).unwrap();
        assert!(chests.open(c1, 2).is_none());
        let menu2 = chests.open(c2, 3).unwrap();
        assert_eq!(chests.open_positions(), vec![c1, c2]);
        assert_eq!(chests.begin_edit(c1, false).unwrap_err(), EditError::Busy);
        drop(menu1);
        assert_eq!(chests.open_positions(), vec![c2]);
        drop(menu2);

        let mut slots = [Item::Empty; CHEST_SLOTS];
        slots[0] = Item::IronSword;
        chests
            .state
            .lock()
            .unwrap()
            .entries
            .get_mut(&c1)
            .unwrap()
            .slots = slots;
        let remove = chests.begin_edit(c1, false).unwrap();
        assert_eq!(remove.slots[0], Item::IronSword);
        remove.commit();
        assert!(!chests.contains(c1));

        for idx in 2..MAX_CHESTS {
            chests
                .begin_edit([idx as i32, 65, 8], true)
                .unwrap()
                .commit();
        }
        assert_eq!(
            chests.begin_edit([99, 65, 8], true).unwrap_err(),
            EditError::Capacity
        );
    }

    #[test]
    fn stale_revision_shift_clicks_drag_and_hotbar_swap_work() {
        let handle = WorldHandle {
            id: smolmc_world::WorldId(1),
            generation: 1,
        };
        let chests = Arc::new(Chests::new(handle, SavedSet::default()));
        let pos = [5, 64, 8];
        chests.begin_edit(pos, true).unwrap().commit();
        let menu = chests.open(pos, 1).unwrap();
        let mut player = Inventory::default();
        let dirt = Item::named("minecraft:dirt", 8).unwrap();
        let stone = Item::named("minecraft:stone", 4).unwrap();
        player.slots[10] = dirt;
        player.slots[11] = stone;
        player.changed(); // revision is now 1, while clicks pipeline with state = 0

        // Negative revisions are still rejected without mutating slots or revision.
        let before_rev = player.revision;
        menu.click(&mut player, -1, 0, 0, 1);
        assert_eq!(player.revision, before_rev);

        // Stale-revision shift-left and shift-right move items into and out of chest slots.
        menu.click(&mut player, 0, (CHEST_SLOTS + 1) as i16, 0, 1);
        menu.click(&mut player, 0, (CHEST_SLOTS + 2) as i16, 1, 1);
        assert_eq!(player.slots[10], Item::Empty);
        assert_eq!(player.slots[11], Item::Empty);
        menu.click(&mut player, 0, 0, 1, 1);
        assert!(player.slots.contains(&dirt));

        // Hotbar swap with chest slot 1 moves chest stone to hotbar slot 36.
        menu.click(&mut player, 0, 1, 0, 2);
        assert_eq!(player.slots[36], stone);

        // Left-drag 5 cobblestone across chest slots 2 and 3.
        let cobble = Item::named("minecraft:cobblestone", 5).unwrap();
        player.cursor = cobble;
        menu.click(&mut player, 0, -999, 0, 5);
        menu.click(&mut player, 0, 2, 1, 5);
        menu.click(&mut player, 0, 3, 1, 5);
        menu.click(&mut player, 0, -999, 2, 5);
        assert_eq!(player.cursor, cobble.with_count(1));
        drop(menu);
        let guard = chests.state.lock().unwrap();
        assert_eq!(guard.entries[&pos].slots[2], cobble.with_count(2));
        assert_eq!(guard.entries[&pos].slots[3], cobble.with_count(2));
    }
}
