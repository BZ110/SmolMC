//! Authoritative player menu subset. Client-predicted stacks never enter
//! the authoritative slots; they seed the [`RemoteView`] mirror only
//! (CUR-01, `RemoteSlot.receive`).
use smolmc_protocol_777::pvp::{self, Action, Item};
#[derive(Clone, Debug, Default)]
pub(crate) struct DragState {
    active: bool,
    drag_type: u8,
    slots: Vec<usize>,
}
impl DragState {
    pub(crate) fn clear(&mut self) {
        self.active = false;
        self.slots.clear();
    }
}

/// The server-side mirror of the client's view of window 0 — vanilla's
/// `RemoteSlot` (`RemoteSlot.java:10-67`). PLACEHOLDER always matches
/// until the first authoritative sync; `force` records a sent stack;
/// `receive` records the client's `HashedStack` prediction and promotes
/// to `Synced` when the authoritative stack matches it (`:52-61`).
#[derive(Clone, Copy, Debug)]
pub enum RemoteView {
    /// `RemoteSlot.PLACEHOLDER:10-21` — `matches` is always true.
    Placeholder,
    /// `Synchronized.force` (`:37-40`).
    Synced(Item),
    /// `Synchronized.receive` (`:42-47`): `None` is `HashedStack.EMPTY`
    /// (matches an empty stack, `HashedStack.java:14-23`); `Some((id, count))`
    /// is an `ActualItem` prediction (empty components — a prediction with
    /// no components cannot match a damaged/componentised stack).
    Predicted(Option<(i32, i32)>),
}

impl RemoteView {
    /// `Synchronized.matches` with the match-time promotion (`:52-61`).
    fn matches(&mut self, local: Item) -> bool {
        match *self {
            RemoteView::Placeholder => true,
            RemoteView::Synced(sent) => sent == local,
            RemoteView::Predicted(pred) => {
                let ok = match pred {
                    None => local.count() == 0,
                    Some((id, count)) => {
                        local.id() == id
                            && local.count() as i32 == count
                            && local.damage() == 0
                            && local.patch().is_none()
                    }
                };
                if ok {
                    *self = RemoteView::Synced(local);
                }
                ok
            }
        }
    }
    fn force(&mut self, local: Item) {
        *self = RemoteView::Synced(local);
    }
}
pub(crate) trait SlotAccess {
    fn slot(&self, idx: usize) -> Option<Item>;
    fn slot_mut(&mut self, idx: usize) -> Option<&mut Item>;
    fn single_cap(&self, _idx: usize) -> bool {
        false
    }
}
impl<'a> SlotAccess for (&'a mut [Item], &'a mut [Item]) {
    fn slot(&self, idx: usize) -> Option<Item> {
        if idx < self.0.len() {
            Some(self.0[idx])
        } else {
            self.1.get(idx - self.0.len()).copied()
        }
    }
    fn slot_mut(&mut self, idx: usize) -> Option<&mut Item> {
        if idx < self.0.len() {
            Some(&mut self.0[idx])
        } else {
            self.1.get_mut(idx - self.0.len())
        }
    }
}
struct PersonalSlots<'a> {
    slots: &'a mut [Item; 46],
    crafting: &'a mut Option<Box<[Item; 9]>>,
    allow_crafting: bool,
}
impl SlotAccess for PersonalSlots<'_> {
    fn slot(&self, idx: usize) -> Option<Item> {
        match idx {
            1..=4 if self.allow_crafting => Some(
                self.crafting
                    .as_deref()
                    .map_or(Item::Empty, |g| g[[0, 1, 3, 4][idx - 1]]),
            ),
            5..=45 => Some(self.slots[idx]),
            _ => None,
        }
    }
    fn slot_mut(&mut self, idx: usize) -> Option<&mut Item> {
        match idx {
            1..=4 if self.allow_crafting => {
                let grid = self
                    .crafting
                    .get_or_insert_with(|| Box::new([Item::Empty; 9]));
                Some(&mut grid[[0, 1, 3, 4][idx - 1]])
            }
            5..=45 => Some(&mut self.slots[idx]),
            _ => None,
        }
    }
    fn single_cap(&self, idx: usize) -> bool {
        (5..9).contains(&idx)
    }
}
pub(crate) fn apply_drag(
    cursor: &mut Item,
    drag: &mut DragState,
    slot: i16,
    button: u8,
    access: &mut dyn SlotAccess,
    mut can_place: impl FnMut(usize, Item) -> bool,
) -> bool {
    let header = button & 3;
    let drag_type = (button >> 2) & 3;
    match header {
        0 => {
            drag.clear();
            if *cursor != Item::Empty && drag_type <= 1 {
                drag.active = true;
                drag.drag_type = drag_type;
            }
            false
        }
        1 => {
            if drag.active && *cursor != Item::Empty && slot >= 0 {
                let idx = slot as usize;
                if !drag.slots.contains(&idx)
                    && drag.slots.len() < usize::from(cursor.count())
                    && drag.slots.len() < 64
                    && can_place(idx, *cursor)
                    && access
                        .slot(idx)
                        .is_some_and(|s| s == Item::Empty || s.compatible(*cursor))
                {
                    drag.slots.push(idx);
                }
            }
            false
        }
        2 => {
            let active = drag.active;
            let drag_type = drag.drag_type;
            let slots = std::mem::take(&mut drag.slots);
            drag.active = false;
            if !active || slots.is_empty() || *cursor == Item::Empty {
                return false;
            }
            if slots.len() == 1 {
                let idx = slots[0];
                let single = access.single_cap(idx);
                if can_place(idx, *cursor)
                    && let Some(dst) = access.slot_mut(idx)
                {
                    return pickup_stack(dst, cursor, drag_type, single);
                }
                return false;
            }
            let per_slot = if drag_type == 0 {
                cursor.count() / slots.len() as u8
            } else {
                1
            };
            if per_slot == 0 {
                return false;
            }
            let mut changed = false;
            for idx in slots {
                if *cursor == Item::Empty {
                    break;
                }
                if !can_place(idx, *cursor) {
                    continue;
                }
                let single = access.single_cap(idx);
                if let Some(dst) = access.slot_mut(idx)
                    && (*dst == Item::Empty || dst.compatible(*cursor))
                {
                    let cap = if single { 1 } else { cursor.max_count() };
                    let add = per_slot
                        .min(cap.saturating_sub(dst.count()))
                        .min(cursor.count());
                    if add > 0 {
                        *dst = cursor.with_count(dst.count() + add);
                        *cursor = cursor.with_count(cursor.count() - add);
                        changed = true;
                    }
                }
            }
            changed
        }
        _ => {
            drag.clear();
            false
        }
    }
}
pub(crate) fn pickup_all(
    cursor: &mut Item,
    slot_count: usize,
    access: &mut dyn SlotAccess,
) -> bool {
    if *cursor == Item::Empty || cursor.count() >= cursor.max_count() {
        return false;
    }
    let mut changed = false;
    for full_pass in [false, true] {
        for idx in 0..slot_count {
            if cursor.count() >= cursor.max_count() {
                return changed;
            }
            if let Some(slot) = access.slot_mut(idx)
                && *slot != Item::Empty
                && slot.compatible(*cursor)
                && (full_pass || slot.count() < slot.max_count())
            {
                let n = (cursor.max_count() - cursor.count()).min(slot.count());
                slot.take(n);
                *cursor = cursor.with_count(cursor.count() + n);
                changed = true;
            }
        }
    }
    changed
}
#[derive(Clone)]
pub struct Inventory {
    pub slots: [Item; 46],
    pub potion_kinds: [u8; 46],
    pub cursor: Item,
    pub selected: u8,
    pub revision: i32,
    pub(crate) crafting: Option<Box<[Item; 9]>>,
    pub(crate) drag: DragState,
    /// Equipment slots whose item broke since the last
    /// [`Inventory::take_broken`] (`BROKE_*` bits).
    pub(crate) broken: u8,
    /// Window-0 remote-view mirror (CUR-01): 46 slots + cursor at 46.
    /// PLACEHOLDER until the first authoritative sync marks it.
    pub(crate) remote: [RemoteView; 47],
    /// EXT-6f F11: the fork registry handle the [`Inventory::hurt_equipment`]
    /// durability consult sees. `None` = unwired = disabled identity (P3);
    /// the Service wires the shared registry at join (lib.rs `play_inner`,
    /// next to the `State.forks` wiring). The registry lock is never held
    /// across a provider callback (the [`crate::extensions::ForkRegistry`]
    /// contract).
    pub(crate) forks: Option<std::sync::Arc<crate::extensions::ForkRegistry>>,
}
/// `LivingEntity.onEquippedItemBroken` slots.
pub(crate) const BROKE_MAINHAND: u8 = 1;
pub(crate) const BROKE_OFFHAND: u8 = 2;
const BROKE_ARMOR: [u8; 4] = [4, 8, 16, 32];
/// EXT-6f: manual `Debug` — the `forks` registry handle is not `Debug`
/// (the registry holds `Arc<dyn ForkProvider>`); the field prints as a
/// wired marker only, keeping the derive's shape for every other field.
impl std::fmt::Debug for Inventory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Inventory")
            .field("slots", &self.slots)
            .field("potion_kinds", &self.potion_kinds)
            .field("cursor", &self.cursor)
            .field("selected", &self.selected)
            .field("revision", &self.revision)
            .field("crafting", &self.crafting)
            .field("drag", &self.drag)
            .field("broken", &self.broken)
            .field("remote", &self.remote)
            .field("forks", &self.forks.as_ref().map(|_| "registry"))
            .finish()
    }
}
impl Default for Inventory {
    fn default() -> Self {
        let mut slots = [Item::Empty; 46];
        slots[36] = Item::IronSword;
        slots[9] = Item::DiamondSword;
        Self {
            slots,
            potion_kinds: [0; 46],
            cursor: Item::Empty,
            selected: 0,
            // `ContainerSynchronizer.sendInitialData` → `container
            // .incrementStateId()`: a fresh menu's stateId is 0, so the first
            // full sync carries 1 (`(0 + 1) & 32767`). SmolMC's `revision`
            // plays the stateId role and is sent verbatim, so it starts at 1.
            revision: 1,
            crafting: None,
            drag: DragState::default(),
            broken: 0,
            remote: [RemoteView::Placeholder; 47],
            forks: None,
        }
    }
}
impl Inventory {
    pub fn main(&self) -> Item {
        self.slots[36 + self.selected as usize]
    }
    pub fn off(&self) -> Item {
        self.slots[45]
    }
    pub fn packet(&self) -> Vec<u8> {
        pvp::inventory(self.revision, &self.slots, self.cursor)
    }
    pub fn equipment(&self, id: i32) -> Vec<u8> {
        smolmc_protocol_777::items::equipment(
            id,
            [
                self.main(),
                self.off(),
                self.slots[8],
                self.slots[7],
                self.slots[6],
                self.slots[5],
            ],
        )
    }
    pub fn attributes(&self, id: i32) -> Vec<u8> {
        let (armor, toughness) = self.armor();
        smolmc_protocol_777::items::attributes(id, self.main(), armor, toughness, self.resistance())
    }
    pub fn changed(&mut self) {
        self.revision = (self.revision + 1) & 32767;
    }
    /// Every authoritative full-content send to this owner is a vanilla
    /// `force` on the whole mirror (`sendInitialData:336-343` →
    /// `RemoteSlot.force:37-40`): the client now believes exactly what
    /// the server holds, so the next click diffs from here. `view` is the
    /// window-0 item view the send carried (grid-aware when the personal
    /// crafting grid is active).
    pub fn mark_synced(&mut self, view: &[Item; 46]) {
        for (k, item) in view.iter().enumerate() {
            self.remote[k].force(*item);
        }
        self.remote[46].force(self.cursor);
    }
    /// `handleContainerClick:2264-2272` — seed the mirror from the
    /// client's predictions under `suppressRemoteUpdates`; slot indices
    /// are bounds-checked (`AbstractContainerMenu.java:349-355`).
    pub fn seed_predictions(
        &mut self,
        changed: &[(i16, Option<(i32, i32)>)],
        carried: Option<(i32, i32)>,
    ) {
        for &(slot, pred) in changed {
            if let Ok(i) = usize::try_from(slot)
                && i < 46
            {
                self.remote[i] = RemoteView::Predicted(pred);
            }
        }
        self.remote[46] = RemoteView::Predicted(carried);
    }
    /// `broadcastChanges:225-251` window-0 diffs: per-slot
    /// `synchronizeSlotToRemote:303-315` in index order over the given
    /// view (grid-aware when the personal grid is active), then
    /// `synchronizeCarriedToRemote:331-343`. Each emitted SetSlot
    /// increments the stateId (`ServerPlayer.java:345-348`); the cursor
    /// packet carries no stateId (`:350-353`). Returns the packets and
    /// the number of SetSlot emissions.
    pub fn diff_packets(&mut self, view: &[Item; 46]) -> (Vec<Vec<u8>>, usize) {
        let mut out = Vec::new();
        let mut slots = 0usize;
        for (k, item) in view.iter().enumerate() {
            if !self.remote[k].matches(*item) {
                self.changed();
                out.push(pvp::container_set_slot(0, self.revision, k as i16, *item));
                self.remote[k].force(*item);
                slots += 1;
            }
        }
        if !self.remote[46].matches(self.cursor) {
            out.push(pvp::set_cursor_item(self.cursor));
            self.remote[46].force(self.cursor);
        }
        (out, slots)
    }
    pub(crate) fn clear_drag(&mut self) {
        self.drag.clear();
    }
    pub(crate) fn quick_craft_personal(&mut self, slot: i16, button: u8, crafting: bool) {
        let mut drag = std::mem::take(&mut self.drag);
        let mut cursor = self.cursor;
        let mut access = PersonalSlots {
            slots: &mut self.slots,
            crafting: &mut self.crafting,
            allow_crafting: crafting,
        };
        let changed = apply_drag(
            &mut cursor,
            &mut drag,
            slot,
            button,
            &mut access,
            |idx, item| (crafting && (1..5).contains(&idx)) || Self::accepts(idx, item),
        );
        self.drag = drag;
        self.cursor = cursor;
        if changed {
            self.changed();
        }
    }
    pub(crate) fn crafting_grid(&self) -> &[Item; 9] {
        self.crafting.as_deref().unwrap_or(&[Item::Empty; 9])
    }
    pub(crate) fn return_crafting(&mut self) {
        let Some(mut slots) = self.crafting.take() else {
            return;
        };
        let mut moved = false;
        for stack in slots.iter_mut() {
            let before = *stack;
            *stack = self.insert_range(before, (36..45).chain(9..36));
            moved |= before != *stack;
        }
        if slots.iter().any(|&stack| stack != Item::Empty) {
            self.crafting = Some(slots);
        }
        if moved {
            self.changed();
        }
    }
    /// `Inventory.placeItemBackInInventory` (`Inventory.java:330-352`)
    /// overflow: the grid stacks that did not fit any of the 36 storage
    /// slots after [`Self::return_crafting`] placed what it could. Callers
    /// spawn them as `ItemEntity`s (`player.drop`). Clears the grid.
    pub(crate) fn drain_crafting(&mut self) -> Vec<Item> {
        let Some(slots) = self.crafting.take() else {
            return Vec::new();
        };
        slots
            .into_iter()
            .filter(|stack| *stack != Item::Empty)
            .collect()
    }
    fn accepts(slot: usize, item: Item) -> bool {
        (9..46).contains(&slot)
            || (5..9).contains(&slot) && (item == Item::Empty || item.armor_slot() == Some(slot))
    }
    pub fn insert_range(
        &mut self,
        item: Item,
        range: impl IntoIterator<Item = usize> + Clone,
    ) -> Item {
        insert_slots(&mut self.slots, item, range)
    }
    pub fn insert(&mut self, item: Item) -> Item {
        let left = self.insert_range(item, (36..45).chain(9..36));
        if left.count() != item.count() {
            self.changed();
        }
        left
    }
    pub fn apply(&mut self, a: &Action) -> bool {
        self.transact(a, false).is_some()
    }
    /// Some(empty) is an accepted operation, Some(stack) an atomic drop intent.
    /// Caller reserves world entity capacity BEFORE permitting drop intents.
    pub fn transact(&mut self, a: &Action, drop_allowed: bool) -> Option<Item> {
        let mut dropped = Item::Empty;
        match *a {
            Action::Select(slot) if slot < 9 && slot != self.selected => self.selected = slot,
            Action::Swap => {
                let s = 36 + self.selected as usize;
                self.slots.swap(s, 45);
                self.potion_kinds.swap(s, 45);
            }
            Action::Close => {
                self.drag.clear();
                if self.cursor == Item::Empty {
                    return None;
                }
                self.cursor = self.insert_range(self.cursor, (36..45).chain(9..36));
            }
            Action::Drop { all } if drop_allowed => {
                let slot = &mut self.slots[36 + self.selected as usize];
                dropped = slot.take(if all { slot.count() } else { 1 });
            }
            Action::Click {
                state,
                slot,
                button,
                kind,
                ..
            } => {
                // Vanilla uses a mismatched revision to request a full resync;
                // it still executes the click against authoritative slots.
                if state < 0 {
                    return None;
                }
                if kind == 5 {
                    let mut drag = std::mem::take(&mut self.drag);
                    let mut cursor = self.cursor;
                    let mut access = PersonalSlots {
                        slots: &mut self.slots,
                        crafting: &mut self.crafting,
                        allow_crafting: false,
                    };
                    let changed = apply_drag(
                        &mut cursor,
                        &mut drag,
                        slot,
                        button,
                        &mut access,
                        Self::accepts,
                    );
                    self.drag = drag;
                    self.cursor = cursor;
                    if changed {
                        self.changed();
                        return Some(Item::Empty);
                    }
                    return None;
                }
                self.drag.clear();
                if slot == -999 && kind == 0 && button <= 1 && drop_allowed {
                    dropped = self
                        .cursor
                        .take(if button == 0 { self.cursor.count() } else { 1 });
                } else {
                    if !(5..46).contains(&slot) {
                        return None;
                    }
                    let i = slot as usize;
                    match kind {
                        0 if button <= 1 => {
                            if !Self::accepts(i, self.cursor)
                                || !pickup_stack(
                                    &mut self.slots[i],
                                    &mut self.cursor,
                                    button,
                                    i < 9,
                                )
                            {
                                return None;
                            }
                        }
                        1 if button <= 1 => {
                            let item = self.slots[i];
                            if i >= 9
                                && let Some(target) = item.armor_slot()
                                && self.slots[target] == Item::Empty
                            {
                                self.slots.swap(i, target);
                            } else {
                                self.slots[i] = Item::Empty;
                                let left = if i < 9 || i == 45 {
                                    self.insert_range(item, 9..45)
                                } else if i >= 36 {
                                    self.insert_range(item, 9..36)
                                } else {
                                    self.insert_range(item, 36..45)
                                };
                                self.slots[i] = left;
                            }
                        }
                        2 if button <= 8 || button == 40 => {
                            let target = if button == 40 {
                                45
                            } else {
                                36 + button as usize
                            };
                            if !Self::accepts(i, self.slots[target])
                                || !Self::accepts(target, self.slots[i])
                            {
                                return None;
                            }
                            self.slots.swap(i, target);
                            self.potion_kinds.swap(i, target);
                        }
                        4 if button <= 1 && drop_allowed && self.cursor == Item::Empty => {
                            dropped = self.slots[i].take(if button == 0 {
                                1
                            } else {
                                self.slots[i].count()
                            });
                        }
                        6 if button == 0 && self.cursor != Item::Empty => {
                            for i in 9..46 {
                                if self.slots[i].compatible(self.cursor) {
                                    let n = (self.cursor.max_count() - self.cursor.count())
                                        .min(self.slots[i].count());
                                    self.slots[i].take(n);
                                    self.cursor = self.cursor.with_count(self.cursor.count() + n);
                                }
                            }
                        }
                        _ => return None,
                    }
                }
            }
            _ => return None,
        }
        self.changed();
        Some(dropped)
    }
    pub fn wear_main(&mut self, amount: u16) -> bool {
        let slot = &mut self.slots[36 + self.selected as usize];
        // `ItemStack.hurtAndBreak` → `processDurabilityChange` (Unbreaking
        // `remove_binomial`) before the wear.
        let amount = crate::enchant::process_durability(*slot, amount);
        let old = *slot;
        let broken = slot.wear(amount);
        if old != *slot {
            self.changed();
        }
        if broken {
            self.broken |= BROKE_MAINHAND;
        }
        broken
    }
    /// `LivingEntity.entityEventForEquipmentBreak` codes for every item that
    /// broke since the last call (main hand, off hand, head, chest, legs,
    /// feet).
    pub(crate) fn take_broken(&mut self) -> impl Iterator<Item = u8> {
        let bits = std::mem::take(&mut self.broken);
        [47u8, 48, 49, 50, 51, 52]
            .into_iter()
            .enumerate()
            .filter(move |(i, _)| bits & (1 << i) != 0)
            .map(|(_, code)| code)
    }
    pub fn resistance(&self) -> f64 {
        // `Attributes.KNOCKBACK_RESISTANCE`: worn-item component modifiers
        // (group-matched, replacing the static defaults) plus the static
        // registry values of the armor slots.
        let mut r = 0.0f64;
        for (slot, item) in self.equipment_slots() {
            if crate::item_attrs::has_component(item) {
                r += crate::item_attrs::bonus(
                    &[(slot, item)],
                    crate::item_attrs::ATTR_KNOCKBACK_RESISTANCE,
                );
            } else if slot.index().is_some()
                && let Some(i) = item.info()
            {
                r += i.resistance;
            }
        }
        r.clamp(0., 1.)
    }
    pub fn armor(&self) -> (f32, f32) {
        // `Attributes.ARMOR` / ARMOR_TOUGHNESS: an item with the
        // `attribute_modifiers` component contributes only its component
        // values (`Item.java:650` — the component replaces the defaults);
        // items without it keep the static registry values (armor slots
        // only — a hand item's default groups never match a hand slot).
        let mut a = 0.;
        let mut t = 0.;
        for (slot, item) in self.equipment_slots() {
            if crate::item_attrs::has_component(item) {
                a +=
                    crate::item_attrs::bonus(&[(slot, item)], crate::item_attrs::ATTR_ARMOR) as f32;
                t += crate::item_attrs::bonus(
                    &[(slot, item)],
                    crate::item_attrs::ATTR_ARMOR_TOUGHNESS,
                ) as f32;
            } else if slot.index().is_some()
                && let Some(i) = item.info()
            {
                a += i.armor;
                t += i.toughness;
            }
        }
        (a, t)
    }
    /// The six equipment slots as `(slot kind, item)` pairs, for the
    /// `item_attrs` group-matched modifier resolution.
    pub(crate) fn equipment_slots(&self) -> Vec<(crate::item_attrs::Slot, Item)> {
        [
            (crate::item_attrs::Slot::Head, self.slots[5]),
            (crate::item_attrs::Slot::Chest, self.slots[6]),
            (crate::item_attrs::Slot::Legs, self.slots[7]),
            (crate::item_attrs::Slot::Feet, self.slots[8]),
            (crate::item_attrs::Slot::MainHand, self.main()),
            (crate::item_attrs::Slot::OffHand, self.off()),
        ]
        .to_vec()
    }
    /// Sum of the group-matched ADD_VALUE modifiers for `attr` across all
    /// equipment slots (hand slots depend on the selected hotbar slot).
    pub(crate) fn equipment_bonus(&self, attr: i32) -> f64 {
        crate::item_attrs::bonus(&self.equipment_slots(), attr)
    }
    /// `equipment_bonus` with the main-hand slot resolved from `main` instead
    /// of the live hand: vanilla applies equipment attribute modifiers only
    /// at the tick boundary (`LivingEntity.tick` :2943 →
    /// `detectEquipmentUpdates` :3093 → `collectEquipmentChanges`), so a
    /// main-hand swap handled between two ticks must not change the
    /// resolution until `sync_equip` consumes it (the attribute-deferral
    /// contract). The off-hand slot still reads the live hand: SmolMC has
    /// no off-hand synchronization contract (LIMIT).
    pub(crate) fn equipment_bonus_synced_main(&self, attr: i32, main: Item) -> f64 {
        let slots: Vec<(crate::item_attrs::Slot, Item)> = self
            .equipment_slots()
            .into_iter()
            .map(|(slot, item)| {
                if slot == crate::item_attrs::Slot::MainHand {
                    (slot, main)
                } else {
                    (slot, item)
                }
            })
            .collect();
        crate::item_attrs::bonus(&slots, attr)
    }
    pub fn hurt_armor(&mut self, damage: f32, type_id: i32) {
        self.hurt_equipment(damage, 5..9, type_id);
    }
    /// `LivingEntity.hurtHelmet` (`damages_helmet` damage types).
    pub fn hurt_helmet(&mut self, damage: f32, type_id: i32) {
        self.hurt_equipment(damage, 5..6, type_id);
    }
    /// `LivingEntity.doHurtEquipment` over inventory-menu armor slots:
    /// each piece wears `(int) max(1, damage / 4)` unless
    /// `ItemStack.canBeHurtBy` refuses the damage type's
    /// `damage_resistant` holder set; the wear itself runs through
    /// `processDurabilityChange` (Unbreaking).
    fn hurt_equipment(&mut self, damage: f32, range: std::ops::Range<usize>, type_id: i32) {
        // EXT-6f F11 — the single fork consult for this equipment-wear
        // event: after the existing inputs (the damage/type/slot-count
        // snapshot), before the replaced computation below (the
        // `(int)max(1, damage/4)` cost + `process_durability` Unbreaking
        // wear, `LivingEntity.doHurtEquipment`,
        // `unz/net/minecraft/world/entity/LivingEntity.java:2006-2023`;
        // `ItemStack.hurtAndBreak` → `processDurabilityChange`,
        // `ItemStack.java:458-468`). Empty registry = disabled identity:
        // one len check, zero allocation, no counter movement (the EXT-5
        // D6 pattern); the snapshot is built ONLY on the non-empty path
        // (P8). The provider callback runs with the registry lock released
        // (the ForkProvider contract: immutable snapshot only). Decline /
        // validation failure / a foreign payload fall back to the vanilla
        // computation below (P6). Engine-owned mechanisms stay: the
        // per-slot `damage_on_hurt` + `can_be_hurt_by` gates, the break
        // detection, the `BROKE_ARMOR` bits and the changed notification
        // (the F5 gate / F13 despawn-path precedents). The menu's
        // `enchant.rs:295` citation is the subsumed Unbreaking
        // computation, not a second consult site (the frozen
        // single-consult-per-fork rule); `wear_main` tool wear is a
        // separate event with no shared caller (the EXT-6d F10
        // partial-coverage precedent — documented in the ext-slice13
        // REPORT).
        // EXT-6g2 F-1 parity fix (the frozen user decision of
        // 2026-12-28): vanilla gates the WHOLE wear body on
        // `damage > 0.0F` BEFORE the per-slot loop
        // (`LivingEntity.doHurtEquipment`,
        // `unz/net/minecraft/world/entity/LivingEntity.java:2006-2008`) —
        // a 0-damage hit wears nothing. The port previously applied
        // `(damage/4).max(1)` unconditionally (a pre-existing divergence,
        // identical on main). The gate is engine-owned and precedes the
        // F11 consult below (the consult-after-guards discipline), so it
        // applies regardless of any replacement: at `damage <= 0.` (NaN
        // included — the float compare fails exactly like vanilla's) no
        // wear runs and no consult happens. The fork consult semantics
        // for `damage > 0.` are UNCHANGED (the Replace payload still owns
        // the wear when granted).
        // `damage > 0.` is false for NaN too — the float compare fails
        // exactly like vanilla's `damage > 0.0F` (no partial_cmp needed).
        let vanillagate = damage > 0.;
        if !vanillagate {
            return;
        }
        let fork_wear: Option<u16> = match self.forks.as_ref() {
            Some(forks) if !forks.is_empty() => {
                let input = crate::extensions::DurabilityInput {
                    damage,
                    type_id,
                    slots: range.len(),
                };
                forks
                    .consult(&crate::extensions::ForkContext {
                        fork: crate::extensions::ForkId::F11,
                        orbs: &[],
                        thorns: &[],
                        air: &crate::extensions::EMPTY_AIR,
                        fall: &crate::extensions::EMPTY_FALL,
                        fire: &crate::extensions::EMPTY_FIRE,
                        damage: &crate::extensions::EMPTY_DAMAGE,
                        durability: &input,
                        mining: &crate::extensions::EMPTY_MINING,
                        // EXT-6g: mechanical context growth only — the F11 site's inputs and
                        // computation are untouched (the ext6g/ext6 witnesses pin them).
                        hunger: &crate::extensions::EMPTY_HUNGER,
                        catalog: &crate::extensions::EMPTY_CATALOG,
                        // EXT-6g2: mechanical context growth only — the
                        // untouched sites' inputs and computation stay pinned by
                        // their own witnesses (the ext6a..ext6g evidence).
                        hazard: &crate::extensions::EMPTY_HAZARD,
                    })
                    .and_then(|payload| match payload {
                        crate::extensions::ForkPayload::Durability(update) => {
                            Some(update.wear as u16)
                        }
                        // The payload enum grew additively; a foreign
                        // variant on an F11 consult deterministically runs
                        // the vanilla computation (the site-side P5
                        // boundary, the F13 unknown-id discipline).
                        crate::extensions::ForkPayload::OrbUpdates { .. }
                        | crate::extensions::ForkPayload::ThornsProcs { .. }
                        | crate::extensions::ForkPayload::Drowning(_)
                        | crate::extensions::ForkPayload::FallDamage(_)
                        | crate::extensions::ForkPayload::FireDamage(_)
                        | crate::extensions::ForkPayload::MeleeDamage(_)
                        | crate::extensions::ForkPayload::ArmorAbsorb(_)
                        | crate::extensions::ForkPayload::ProtectionAbsorb(_)
                        | crate::extensions::ForkPayload::Resistance(_)
                        | crate::extensions::ForkPayload::Absorption(_)
                        | crate::extensions::ForkPayload::DamageEvent(_)
                        | crate::extensions::ForkPayload::Knockback(_)
                        | crate::extensions::ForkPayload::MiningSpeed(_)
                        | crate::extensions::ForkPayload::Hunger(_)
                        | crate::extensions::ForkPayload::DamageType(_) => None,
                        crate::extensions::ForkPayload::HazardFireDamage(_) => None,
                    })
            }
            _ => None,
        };
        let cost = (damage / 4.).max(1.) as u16;
        let mut changed = false;
        let first = range.start - 5;
        for (i, slot) in self.slots[range].iter_mut().enumerate() {
            if !slot.info().is_some_and(|i| i.damage_on_hurt) {
                continue;
            }
            if !crate::damage::can_be_hurt_by(*slot, type_id) {
                continue;
            }
            let old = *slot;
            let wear = match fork_wear {
                Some(w) => w,
                None => crate::enchant::process_durability(*slot, cost),
            };
            if slot.wear(wear) {
                self.broken |= BROKE_ARMOR[first + i];
            }
            changed |= old != *slot;
        }
        if changed {
            self.changed();
        }
    }
}

pub(crate) fn insert_slots(
    slots: &mut [Item],
    mut item: Item,
    range: impl IntoIterator<Item = usize> + Clone,
) -> Item {
    for i in range.clone() {
        let slot = &mut slots[i];
        if slot.compatible(item) {
            let n = (slot.max_count() - slot.count()).min(item.count());
            *slot = slot.with_count(slot.count() + n);
            item = item.with_count(item.count() - n);
        }
    }
    for i in range {
        if item == Item::Empty {
            break;
        }
        if slots[i] == Item::Empty {
            slots[i] = item;
            item = Item::Empty;
        }
    }
    item
}

pub(crate) fn pickup_stack(slot: &mut Item, cursor: &mut Item, button: u8, single: bool) -> bool {
    if *slot == Item::Empty && *cursor == Item::Empty {
        return false;
    }
    if *cursor == Item::Empty {
        *cursor = slot.take(if button == 0 {
            slot.count()
        } else {
            slot.count().div_ceil(2)
        });
    } else if *slot == Item::Empty || slot.compatible(*cursor) {
        let cap = if single { 1 } else { cursor.max_count() };
        let n = (cap - slot.count()).min(if button == 0 { cursor.count() } else { 1 });
        *slot = cursor.with_count(slot.count() + n);
        *cursor = cursor.with_count(cursor.count() - n);
    } else {
        std::mem::swap(slot, cursor);
    }
    true
}
pub fn after_armor(damage: f32, armor: f32, toughness: f32) -> f32 {
    damage * (1. - (armor - damage / (2. + toughness / 4.)).clamp(armor * 0.2, 20.) / 25.)
}

/// `CombatRules.getDamageAfterAbsorb` for a hit whose direct entity holds
/// a weapon item (`DamageSource.getWeaponItem`, DamageSource.java:65-67):
/// the weapon's ARMOR_EFFECTIVENESS delta (Breach, `EnchantmentHelper.
/// modifyArmorEffectiveness`) joins the armor fraction and the modified
/// fraction is clamped to [0, 1] (CombatRules.java:29-36). Without breach
/// the delta is 0 and the clamp is a no-op (`realArmor/25` ∈ [0, 0.8]).
pub fn after_armor_breach(damage: f32, armor: f32, toughness: f32, breach: f32) -> f32 {
    let real = (armor - damage / (2. + toughness / 4.)).clamp(armor * 0.2, 20.);
    damage * (1. - (real / 25. + breach).clamp(0., 1.))
}

/// In-process reconnect continuity. Admission reserves a bounded identity entry;
/// no eviction can turn an old damaged kit into a fresh one. No disk persistence.
/// Persisted survival/respawn/effect snapshot alongside inventory across reconnects and checkpoints.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SavedPlayerState {
    pub health: f32,
    pub food: i32,
    pub saturation: f32,
    /// `FoodData.exhaustionLevel` (`foodExhaustionLevel` key,
    /// `FoodData.addAdditionalSaveData`/`readAdditionalSaveData`,
    /// FoodData.java:81-93): persisted with the food fields (V9 record),
    /// restored on join so the `FoodData.tick` drain continues from the
    /// saved level.
    pub exhaustion: f32,
    /// `FoodData.tickTimer` (`foodTickTimer` key, FoodData.java:81-93):
    /// the in-flight regen/starvation timer; restoring it lets a
    /// starvation chain that reached its 80th-tick threshold continue.
    pub food_timer: i32,
    pub respawn_pos: Option<[f64; 3]>,
    /// The player's live pose at save time — `SavedPosition` `Pos`/`Rotation`
    /// (`ServerPlayer.java:2509-2514`, written from the live pose by
    /// `Entity.java:2246,2250` and `ServerPlayer.java:481`, saved on
    /// disconnect/stop via `PlayerList.java:312`/`MinecraftServer.java:679`).
    /// Restored on join by `PrepareSpawnTask`'s `snapTo` (:241) before
    /// `placeNewPlayer`, which delivers it as the first teleport
    /// (`PlayerList.java:188`). V10 record only; `None` keeps the configured
    /// safe spawn (the `PlayerSpawnFinder.findSpawn` fallback).
    pub live_pose: Option<([f64; 3], f32, f32)>,
    pub effects: Vec<(i32, u8, i32)>,
    /// Per-player `ServerRecipeBook` state (known/highlighted display ids
    /// and the four `(open, filtering)` settings). Vanilla persists this
    /// through the advancements NBT; SmolMC saves it directly (V12 record).
    pub recipe_book: crate::crafting::BookState,
    /// Game modes, experience, flight and forced spawn (`commands/player.rs`).
    pub player: crate::commands::player::PlayerSave,
}

impl Default for SavedPlayerState {
    fn default() -> Self {
        Self {
            health: 20.0,
            food: 20,
            saturation: 5.0,
            // Vanilla load defaults (`FoodData.readAdditionalSaveData`,
            // FoodData.java:81-86): `getIntOr("foodTickTimer", 0)` and
            // `getFloatOr("foodExhaustionLevel", 0.0F)`.
            exhaustion: 0.0,
            food_timer: 0,
            respawn_pos: None,
            live_pose: None,
            effects: Vec::new(),
            recipe_book: Default::default(),
            player: crate::commands::player::PlayerSave::default(),
        }
    }
}

impl SavedPlayerState {
    pub fn is_default(&self) -> bool {
        (self.health - 20.0).abs() < 1e-4
            && self.food == 20
            && (self.saturation - 5.0).abs() < 1e-4
            && self.exhaustion == 0.0
            && self.food_timer == 0
            && self.respawn_pos.is_none()
            && self.effects.is_empty()
    }

    /// Whether the V8 player-state record is needed.
    pub fn has_v8_state(&self) -> bool {
        !self.player.is_default()
    }

    /// Whether the V9 record's persisted food fields are needed: the V7/V8
    /// records cannot carry `exhaustion`/`food_timer`, so any non-default
    /// value forces V9 (checked before V8/V7 in `Items::format`).
    pub fn has_v9_state(&self) -> bool {
        self.exhaustion != 0.0 || self.food_timer != 0
    }

    /// Whether the V10 record's saved live pose is needed: the V7–V9 records
    /// cannot carry `live_pose`, so any saved pose forces V10 (checked before
    /// V9/V8/V7 in `Items::format`).
    pub fn has_v10_state(&self) -> bool {
        self.live_pose.is_some()
    }

    /// Whether the V12 record's recipe-book state is needed: the V7–V11
    /// records cannot carry `recipe_book`, so any non-default state forces
    /// V12 (checked before V11..V7 in `Items::format`).
    pub fn has_v12_state(&self) -> bool {
        !self.recipe_book.known.is_empty()
            || !self.recipe_book.highlighted.is_empty()
            || self.recipe_book.settings != [(false, false); 4]
    }

    pub fn valid(&self) -> bool {
        self.health.is_finite()
            && (0.0..=20.0).contains(&self.health)
            && (0..=20).contains(&self.food)
            && self.saturation.is_finite()
            && (0.0..=20.0).contains(&self.saturation)
            // `addExhaustion` caps at 40.0 (`FoodData.java:107-109`); the
            // drain only subtracts a 4.0 chunk above 4.0, so 0.0 is the
            // floor. V7/V8 records always decode the defaults (0.0/0), so
            // these bounds bind V9 records only.
            && self.exhaustion.is_finite()
            && (0.0..=40.0).contains(&self.exhaustion)
            // `FoodData.tick` resets `tickTimer` to 0 at `>= 80` inside the
            // same tick, so 79 is the largest value observable between ticks.
            && (0..=79).contains(&self.food_timer)
            && self
                .respawn_pos
                .is_none_or(|p| p.iter().all(|v| v.is_finite() && v.abs() <= 100_000.0))
            // `Entity.absSnapTo`/`absSnapRotationTo` keep the live pose finite,
            // `xRot` clamped to [-90, 90]; the position bound mirrors
            // `respawn_pos` (world-edge scale guard).
            && self.live_pose.is_none_or(|(p, yaw, pitch)| {
                p.iter().all(|v| v.is_finite() && v.abs() <= 100_000.0)
                    && yaw.is_finite()
                    && pitch.is_finite()
                    && (-90.0..=90.0).contains(&pitch)
            })
            && self.effects.len() <= crate::effects::MAX_EFFECTS
            && self.effects.iter().all(|&(id, amp, ticks)| {
                crate::effects::EffectKind::from_id(id).is_some()
                    && amp <= 10
                    && (1..=72_000).contains(&ticks)
            })
            && self.recipe_book.known.len() <= crate::crafting::RECIPES.len()
            && self.recipe_book.known.iter().all(|&id| (id as usize) < crate::crafting::RECIPES.len())
            && self.recipe_book.highlighted.iter().all(|&id| (id as usize) < crate::crafting::RECIPES.len())
    }

    pub fn from_state(g: &crate::gameplay::State, now: tokio::time::Instant) -> Self {
        Self {
            health: g.health.clamp(0.0, 20.0),
            food: g.food.clamp(0, 20),
            saturation: g.saturation.clamp(0.0, 20.0),
            exhaustion: g.exhaustion.clamp(0.0, 40.0),
            food_timer: g.food_timer.clamp(0, 79),
            respawn_pos: g.respawn_pos,
            // `Entity.addAdditionalSaveData` (:2246 `Pos`, :2250
            // `Rotation = Vec2(getYRot(), getXRot())`) + `ServerPlayer.java:481`
            // (`Dimension`): the server-authoritative pose the movement
            // handler last accepted (`PlayerCell` is updated on every
            // accepted move), i.e. the pose a quit/stop save serialises.
            live_pose: g.team_cell.as_ref().map(|cell| {
                let rot = cell.rot();
                (cell.pos(), rot[0], rot[1])
            }),
            effects: g.effects.snapshot(now),
            recipe_book: g.recipe_book.clone(),
            player: g.player.save(g.mode),
        }
    }
}

pub(crate) type Accounts =
    std::sync::Arc<std::sync::Mutex<std::collections::HashMap<[u8; 16], AccountEntry>>>;
pub(crate) struct AccountEntry {
    pub inventory: Inventory,
    pub pending: bool,
    pub live: Option<std::sync::Weak<std::sync::Mutex<crate::gameplay::State>>>,
    pub survival: SavedPlayerState,
}
pub(crate) struct AccountLease {
    accounts: Accounts,
    uuid: [u8; 16],
    game: crate::gameplay::Shared,
}
impl AccountLease {
    pub(crate) fn attach(
        accounts: Accounts,
        uuid: [u8; 16],
        game: crate::gameplay::Shared,
    ) -> std::io::Result<Self> {
        {
            let mut g = game.lock().unwrap();
            let mut all = accounts.lock().unwrap();
            if let Some(entry) = all.get_mut(&uuid) {
                if entry.pending {
                    return Err(std::io::Error::new(
                        std::io::ErrorKind::WouldBlock,
                        "inventory transaction completing",
                    ));
                }
                g.inventory = entry.inventory.clone();
                g.health = entry.survival.health.clamp(1.0, 20.0);
                g.food = entry.survival.food.clamp(0, 20);
                g.saturation = entry.survival.saturation.clamp(0.0, 20.0);
                // `FoodData.readAdditionalSaveData` (FoodData.java:81-86):
                // the exhaustion level and the in-flight regen/starvation
                // timer restore alongside food/saturation.
                g.exhaustion = entry.survival.exhaustion.clamp(0.0, 40.0);
                g.food_timer = entry.survival.food_timer.clamp(0, 79);
                g.respawn_pos = entry.survival.respawn_pos;
                g.player.restore(&entry.survival.player);
                if let Some(mode) = entry.survival.player.mode {
                    g.mode = i32::from(mode);
                }
                if !entry.survival.effects.is_empty() {
                    let _ =
                        g.effects
                            .restore(0, &entry.survival.effects, tokio::time::Instant::now());
                }
                // `ServerRecipeBook` known/highlight/settings restore (V12).
                g.recipe_book = entry.survival.recipe_book.clone();
                entry.live = Some(std::sync::Arc::downgrade(&game));
            } else if all.len() < 1024 {
                // Vanilla join: a fresh `Player` has an empty `Container`
                // (`placeNewPlayer`'s initial inventory sync carries no
                // items). The factory default kit (`Inventory::default`:
                // iron sword slot 36, diamond sword slot 9) is removed for
                // new non-ArenaKit accounts; only the exact factory stacks
                // are cleared — any placed, damaged or acquired stack is real
                // state and is snapshotted as-is. The separate `build_kit`
                // composition (armor, pickaxe, blocks — `gameplay.rs`) is
                // untouched here: a full kit-clear for fresh accounts is a
                // POLICY decision still open (JOIN-04 stays red until then).
                // ArenaKit worlds never attach an account (the `uses_items`
                // gate in the join path). The revision stays at its initial 1:
                // this is the initial state, and the join send is the first
                // full sync (`revision` starts at 1, `Inventory::default`).
                if g.item_config.policy != crate::gameplay::InventoryPolicy::ArenaKit {
                    let factory = Inventory::default().slots;
                    for slot in [36, 9] {
                        if g.inventory.slots[slot] == factory[slot] {
                            g.inventory.slots[slot] = Item::Empty;
                        }
                    }
                }
                all.insert(
                    uuid,
                    AccountEntry {
                        inventory: g.inventory.clone(),
                        pending: false,
                        live: Some(std::sync::Arc::downgrade(&game)),
                        survival: SavedPlayerState::from_state(&g, tokio::time::Instant::now()),
                    },
                );
            } else {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WouldBlock,
                    "item identity budget full",
                ));
            }
            g.account = Some((accounts.clone(), uuid));
        }
        Ok(Self {
            accounts,
            uuid,
            game,
        })
    }
}
impl Drop for AccountLease {
    fn drop(&mut self) {
        // Match attach/completion's game -> accounts order and keep the snapshot
        // protected until it is stored. A receipt must not be overwritten by an
        // older disconnect snapshot after it finalized the cached inventory.
        let mut g = self.game.lock().unwrap();
        g.close_menu();
        g.item_active = false;
        if !g.pending_commit {
            g.pending_block = false;
            g.delayed_block.clear();
        }
        let survival = SavedPlayerState::from_state(&g, tokio::time::Instant::now());
        let entry = AccountEntry {
            inventory: g.inventory.clone(),
            pending: g.pending_block,
            live: None,
            survival,
        };
        self.accounts.lock().unwrap().insert(self.uuid, entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn block(n: u8) -> Item {
        Item::named("minecraft:cobblestone", n).unwrap()
    }
    fn click(inv: &mut Inventory, slot: i16, button: u8, kind: u8) -> Option<Item> {
        inv.transact(
            &Action::Click {
                state: inv.revision,
                slot,
                button,
                kind,
                changed: vec![],
                carried: None,
            },
            true,
        )
    }
    #[test]
    fn pipelined_armor_clicks_share_a_revision_without_losing_the_cursor() {
        let mut inv = Inventory::default();
        let armor = Item::named("minecraft:iron_chestplate", 1).unwrap();
        inv.slots[6] = armor;
        let revision = inv.revision;
        for slot in [6, 26] {
            assert!(
                inv.transact(
                    &Action::Click {
                        state: revision,
                        slot,
                        button: 0,
                        kind: 0,
                        changed: vec![],
                        carried: None
                    },
                    false
                )
                .is_some()
            );
        }
        assert_eq!(inv.slots[6], Item::Empty);
        assert_eq!(inv.slots[26], armor);
        assert_eq!(inv.cursor, Item::Empty);
        assert_eq!(inv.slots.iter().filter(|&&i| i == armor).count(), 1);
    }
    #[test]
    fn counts_split_merge_capacity_and_partial_pickup_conserve_items() {
        let mut inv = Inventory::default();
        inv.slots.fill(Item::Empty);
        inv.slots[9] = block(63);
        assert!(click(&mut inv, 9, 1, 0).is_some());
        assert_eq!(inv.cursor.count(), 32);
        assert_eq!(inv.slots[9].count(), 31);
        click(&mut inv, 10, 1, 0);
        assert_eq!(inv.slots[10].count(), 1);
        assert_eq!(inv.cursor.count(), 31);
        click(&mut inv, 9, 0, 0);
        assert_eq!(inv.slots[9].count(), 62);
        assert_eq!(inv.cursor, Item::Empty);
        inv.slots[9..45].fill(block(64));
        inv.slots[36] = block(61);
        assert_eq!(inv.insert(block(8)).count(), 5);
        assert_eq!(inv.slots[36].count(), 64);
        assert_eq!(inv.insert(block(8)).count(), 8);
        let dropped = inv.transact(&Action::Drop { all: false }, true).unwrap();
        assert_eq!(dropped.count(), 1);
        assert_eq!(inv.main().count(), 63);
        assert_eq!(
            inv.transact(&Action::Drop { all: true }, true)
                .unwrap()
                .count(),
            63
        );
        assert_eq!(inv.main(), Item::Empty);
    }
    #[test]
    fn armor_clicks_shift_hotbar_and_offhand_preserve_damaged_stacks() {
        let mut inv = Inventory::default();
        let helm = Item::named("minecraft:diamond_helmet", 1).unwrap();
        inv.slots[10] = helm;
        click(&mut inv, 10, 0, 1);
        assert_eq!(inv.slots[5], helm);
        assert_eq!(inv.armor(), (3., 2.));
        assert_eq!(click(&mut inv, 5, 0, 2), None);
        assert_eq!(inv.slots[5], helm);
        click(&mut inv, 5, 0, 0);
        assert_eq!(inv.cursor, helm);
        click(&mut inv, 11, 0, 0);
        assert_eq!(inv.slots[5], Item::Empty);
        inv.slots[36] = Item::new(1045, 1, 249).unwrap();
        assert!(inv.apply(&Action::Swap));
        assert_eq!(inv.off().damage(), 249);
        click(&mut inv, 45, 0, 1);
        assert_eq!(inv.off(), Item::Empty);
        assert!(inv.slots.iter().any(|i| i.damage() == 249));
    }
    #[test]
    fn invalid_and_unsupported_clicks_cannot_forge_repair_or_drop_items() {
        let mut inv = Inventory::default();
        inv.wear_main(17);
        let before = inv.slots;
        assert!(!inv.apply(&Action::Click {
            state: -1,
            slot: 36,
            button: 0,
            kind: 0,
            changed: vec![],
            carried: None
        }));
        for (slot, button, kind) in [
            (0, 0, 0),
            (4, 0, 1),
            (46, 0, 0),
            (36, 9, 2),
            (36, 0, 5),
            (-999, 0, 0),
        ] {
            assert!(!inv.apply(&Action::Click {
                state: inv.revision,
                slot,
                button,
                kind,
                changed: vec![],
                carried: None
            }));
            assert_eq!(inv.slots, before);
        }
        assert!(!inv.apply(&Action::Drop { all: true }));
        assert_eq!(inv.main().damage(), 17);
    }
    #[test]
    fn damage_bounds_tool_weapon_and_armor_breakage() {
        assert!(Item::new(1045, 2, 0).is_none());
        assert!(Item::new(1045, 1, 250).is_none());
        assert!(Item::new(i32::MAX, 1, 0).is_none());
        let mut inv = Inventory::default();
        inv.slots[36] = Item::new(1047, 1, 248).unwrap();
        assert!(!inv.wear_main(1));
        assert_eq!(inv.main().damage(), 249);
        assert!(inv.wear_main(1));
        assert_eq!(inv.main(), Item::Empty);
        let mut sword = Item::new(1050, 1, 1559).unwrap();
        assert!(!sword.wear(1));
        assert!(sword.wear(u16::MAX));
        assert_eq!(sword, Item::Empty);
        let helm = Item::named("minecraft:leather_helmet", 1).unwrap();
        inv.slots[5] = Item::new(helm.id(), 1, 54).unwrap();
        inv.hurt_armor(1., crate::damage::id("player_attack").unwrap());
        assert_eq!(inv.slots[5], Item::Empty);
        assert_eq!(after_armor(6., 0., 0.), 6.);
        assert!(after_armor(6., 20., 8.) < after_armor(6., 20., 0.));
    }
    #[test]
    fn death_respawn_and_reconnect_policies_do_not_refresh_equipment() {
        let now = tokio::time::Instant::now();
        for policy in [
            crate::gameplay::InventoryPolicy::ArenaKit,
            crate::gameplay::InventoryPolicy::ItemsKeep,
            crate::gameplay::InventoryPolicy::ItemsClear,
        ] {
            let mut g = crate::gameplay::State::new(now, [8., 64., 8.]);
            g.item_config.policy = policy;
            g.inventory.wear_main(17);
            g.hurt(40., now, crate::gameplay::HitSource::default());
            g.reset(now, [8., 64., 8.]);
            match policy {
                crate::gameplay::InventoryPolicy::ArenaKit => {
                    assert_eq!(g.inventory.main(), Item::IronSword)
                }
                crate::gameplay::InventoryPolicy::ItemsKeep => {
                    assert_eq!(g.inventory.main().damage(), 17)
                }
                crate::gameplay::InventoryPolicy::ItemsClear => {
                    assert!(g.inventory.slots.iter().all(|i| *i == Item::Empty))
                }
            }
        }
        let accounts = Accounts::default();
        let g = std::sync::Arc::new(std::sync::Mutex::new(crate::gameplay::State::new(
            now,
            [8., 64., 8.],
        )));
        let lease = AccountLease::attach(accounts.clone(), [7; 16], g.clone()).unwrap();
        g.lock().unwrap().inventory.wear_main(91);
        drop(lease);
        assert!(!g.lock().unwrap().item_active);
        let fresh = std::sync::Arc::new(std::sync::Mutex::new(crate::gameplay::State::new(
            now,
            [8., 64., 8.],
        )));
        let _lease = AccountLease::attach(accounts, [7; 16], fresh.clone()).unwrap();
        assert_eq!(fresh.lock().unwrap().inventory.main().damage(), 91);
    }
    #[test]
    fn quick_craft_drag_splits_evenly_places_single_and_clears_on_other_click() {
        let mut inv = Inventory::default();
        inv.slots[9] = Item::Empty;
        let planks = Item::named("minecraft:oak_planks", 5).unwrap();
        let coal = Item::named("minecraft:coal", 3).unwrap();
        inv.cursor = planks;

        // Left-drag 5 planks across personal crafting slots 1 and 2 -> 2 each, 1 remains on cursor.
        inv.quick_craft_personal(-999, 0, true);
        inv.quick_craft_personal(1, 1, true);
        inv.quick_craft_personal(2, 1, true);
        inv.quick_craft_personal(-999, 2, true);
        assert_eq!(inv.crafting_grid()[0].count(), 2);
        assert_eq!(inv.crafting_grid()[1].count(), 2);
        assert_eq!(inv.cursor.count(), 1);

        // Right-drag 3 coal across slots 10 and 11 -> 1 each, 1 remains on cursor.
        inv.cursor = coal;
        inv.quick_craft_personal(-999, 4, true);
        inv.quick_craft_personal(10, 5, true);
        inv.quick_craft_personal(11, 5, true);
        inv.quick_craft_personal(-999, 6, true);
        assert_eq!(inv.slots[10], coal.with_count(1));
        assert_eq!(inv.slots[11], coal.with_count(1));
        assert_eq!(inv.cursor, coal.with_count(1));

        // Any non-drag click clears in-progress drag state so a trailing END is a no-op.
        inv.quick_craft_personal(-999, 0, true);
        inv.quick_craft_personal(12, 1, true);
        inv.apply(&Action::Click {
            state: inv.revision,
            slot: 13,
            button: 0,
            kind: 0,
            changed: vec![],
            carried: None,
        });
        assert_eq!(inv.cursor, Item::Empty);
        assert_eq!(inv.slots[13], coal.with_count(1));
        inv.cursor = coal.with_count(2);
        inv.quick_craft_personal(-999, 2, true);
        assert_eq!(inv.slots[12], Item::Empty);
    }
}

/// EXT-6f site witnesses (F11 equipment durability): the fork consult
/// inside `Inventory::hurt_equipment` (inventory.rs, the menu §B site —
/// `LivingEntity.doHurtEquipment` `(int)max(1, damage/4)` +
/// `canBeHurtBy` + Unbreaking `processDurabilityChange`,
/// `unz/net/minecraft/world/entity/LivingEntity.java:2006-2023`;
/// `ItemStack.hurtAndBreak` → `processDurabilityChange`,
/// `ItemStack.java:458-468`). The INACTIVE path keeps the existing unit
/// pins (inventory.rs `damage_bounds_tool_weapon_and_armor_breakage`:
/// leather helmet damage 54 + `hurt_armor(1.0, player_attack)` → Empty,
/// cost `(1/4).max(1)` = 1). The menu's `enchant.rs:295` citation is the
/// subsumed Unbreaking computation; `wear_main` tool wear is a separate
/// event with no shared caller (the EXT-6d F10 partial-coverage precedent
/// — documented in the ext-slice13 REPORT). Status: Awaiting validation.
#[cfg(test)]
mod ext6f_tests {
    use super::*;
    use crate::extensions::{
        CAP_FORK_F11, CAP_FORK_F12, DurabilityUpdate, ExtensionId, ExtensionManifest,
        FallDamageUpdate, ForkAuditOutcome, ForkContext, ForkCounters, ForkDecision, ForkPayload,
        ForkProvider, ForkRegistry,
    };
    use smolmc_protocol_777::pvp::Item;
    use std::sync::Arc;
    use std::sync::Mutex as StdMutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Configurable F11 probe: records every consult's durability snapshot
    /// and returns the configured decision — `Replace(payload)` for a
    /// valid update (or a foreign-variant boundary check), `Decline` for
    /// `None`.
    struct DurabilityProbe {
        manifest: ExtensionManifest,
        calls: AtomicU64,
        replaces: StdMutex<Option<ForkPayload>>,
        last_durability: StdMutex<Option<crate::extensions::DurabilityInput>>,
    }
    impl DurabilityProbe {
        fn new(name: &str, capabilities: u32, replace: Option<ForkPayload>) -> Arc<Self> {
            Arc::new(Self {
                manifest: ExtensionManifest {
                    name: name.to_string(),
                    version: "0.1.0".to_string(),
                    capabilities,
                },
                calls: AtomicU64::new(0),
                replaces: StdMutex::new(replace),
                last_durability: StdMutex::new(None),
            })
        }
        fn calls(&self) -> u64 {
            self.calls.load(Ordering::Relaxed)
        }
        fn last_durability(&self) -> Option<crate::extensions::DurabilityInput> {
            *self.last_durability.lock().unwrap()
        }
    }
    impl ForkProvider for DurabilityProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn fork(&self, ctx: &ForkContext<'_>) -> ForkDecision<'_> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            *self.last_durability.lock().unwrap() = Some(*ctx.durability);
            match &*self.replaces.lock().unwrap() {
                Some(payload) => ForkDecision::Replace(payload.clone()),
                None => ForkDecision::Decline {
                    reason: "ext6f durability probe decline",
                },
            }
        }
    }

    fn register(registry: &ForkRegistry, probe: &Arc<DurabilityProbe>) -> ExtensionId {
        registry
            .register(
                ExtensionManifest {
                    name: probe.manifest.name.clone(),
                    version: probe.manifest.version.clone(),
                    capabilities: probe.manifest.capabilities,
                },
                Arc::clone(probe) as Arc<dyn ForkProvider>,
            )
            .unwrap()
    }

    fn player_attack() -> i32 {
        crate::damage::id("player_attack").unwrap()
    }
    /// A leather helmet at damage 54 — the existing unit pin
    /// (`damage_bounds_tool_weapon_and_armor_breakage`): vanilla
    /// `hurt_armor(1.0, player_attack)` wears cost `(1/4).max(1)` = 1 →
    /// 54 + 1 ≥ 55 (max) → the stack breaks to Empty.
    fn hurt_helm(inv: &mut Inventory, slot: usize) {
        let helm = Item::named("minecraft:leather_helmet", 1).unwrap();
        inv.slots[slot] = Item::new(helm.id(), 1, 54).unwrap();
    }
    fn wired(forks: Option<Arc<ForkRegistry>>) -> Inventory {
        Inventory {
            forks,
            ..Default::default()
        }
    }

    /// W1 (F11) — replacement applied with counter/audit exactness and an
    /// exact snapshot. The vanilla wear breaks the damage-54 helmet; the
    /// probe replaces the wear with 0 — the positive trigger that the site
    /// consulted AND applied (the stack survives). Engine-owned: the
    /// per-slot gates, the break detection, the `BROKE_ARMOR` bits.
    /// VANILLA: `LivingEntity.doHurtEquipment` (LivingEntity.java:2006-2023).
    /// DETECTS: replacement silently skipped, vanilla computation running
    /// under a replacement, wrong counter attribution, gate loss.
    #[test]
    fn ext6f_w1_f11_replacement_applied_with_counter_and_audit_exactness() {
        let registry = Arc::new(ForkRegistry::default());
        let probe = DurabilityProbe::new(
            "w1",
            CAP_FORK_F11,
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 0 })),
        );
        register(&registry, &probe);
        let mut inv = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv, 5);
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(
            inv.slots[5].damage(),
            54,
            "wear 0 replaces the vanilla break (positive trigger)"
        );
        assert_eq!(probe.calls(), 1);
        let d = registry.diagnostics();
        assert_eq!(
            d.counters,
            ForkCounters {
                consulted: 1,
                replaced: 1,
                ..ForkCounters::default()
            }
        );
        assert_eq!(d.audit.len(), 1);
        assert_eq!(d.audit[0].sequence, 1);
        assert_eq!(d.audit[0].fork, 11);
        assert_eq!(
            d.audit[0].outcome,
            ForkAuditOutcome::Replaced { entries: 1 }
        );
        assert_eq!(d.audit[0].detail, "");
        // Snapshot exactness: the hit damage, the damage type, the 4-slot
        // armor range (`hurt_armor` → 5..9).
        assert_eq!(
            probe.last_durability().unwrap(),
            crate::extensions::DurabilityInput {
                damage: 1.0,
                type_id: player_attack(),
                slots: 4,
            }
        );
    }

    /// W1b (F11) — the replacement applies to EVERY gated slot and the
    /// break path stays engine-owned: a wear above the max breaks the
    /// stack and reports the equipment-break code (the vanilla
    /// `onEquippedItemBroken` surface), not just the numbers.
    #[test]
    fn ext6f_w1b_f11_replacement_breaks_through_the_engine_path() {
        let registry = Arc::new(ForkRegistry::default());
        let probe = DurabilityProbe::new(
            "w1b",
            CAP_FORK_F11,
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 100 })),
        );
        register(&registry, &probe);
        let mut inv = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv, 5);
        hurt_helm(&mut inv, 6);
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(inv.slots[5], Item::Empty, "54 + 100 ≥ 55 breaks");
        assert_eq!(inv.slots[6], Item::Empty, "every gated slot wears");
        // The break codes in the `take_broken` enumeration order (the
        // `BROKE_ARMOR` bits: head → 49, chest → 50) — the engine break
        // path reports EVERY broken slot, not just the first.
        let codes: Vec<u8> = inv.take_broken().collect();
        assert_eq!(
            codes,
            vec![49, 50],
            "the engine break path reports both slots"
        );
    }

    /// W2 (F11) — inactive byte-identity pinning the EXISTING unit pin
    /// (`damage_bounds_tool_weapon_and_armor_breakage`: the damage-54
    /// helmet breaks on `hurt_armor(1.0, player_attack)`). Unwired (None)
    /// AND wired-but-empty registries are both the disabled identity with
    /// zero counter movement. Positive trigger: the same hit under an F11
    /// grant with wear 0 survives. DETECTS: fork code running while
    /// inactive, pin regression, empty-path counter movement.
    #[test]
    fn ext6f_w2_f11_inactive_byte_identity_with_existing_pins() {
        let mut inv = wired(None);
        hurt_helm(&mut inv, 5);
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(inv.slots[5], Item::Empty, "unwired vanilla break");
        let registry = Arc::new(ForkRegistry::default());
        let mut inv2 = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv2, 5);
        inv2.hurt_armor(1.0, player_attack());
        assert_eq!(inv2.slots[5], Item::Empty, "empty-registry vanilla break");
        let d = registry.diagnostics();
        assert_eq!(d.providers, 0);
        assert_eq!(d.counters, ForkCounters::default());
        assert!(d.audit.is_empty());
        assert!(d.lifecycle.is_empty());
        // Positive trigger: wear 0 keeps the helmet.
        let probe = DurabilityProbe::new(
            "w2",
            CAP_FORK_F11,
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 0 })),
        );
        register(&registry, &probe);
        let mut inv3 = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv3, 5);
        inv3.hurt_armor(1.0, player_attack());
        assert_eq!(inv3.slots[5].damage(), 54);
    }

    /// W3 (F11) — Decline fallback: the vanilla computation runs (P6),
    /// the decline is counted + audited with the bounded reason.
    #[test]
    fn ext6f_w3_f11_decline_falls_back_to_vanilla() {
        let registry = Arc::new(ForkRegistry::default());
        let probe = DurabilityProbe::new("w3", CAP_FORK_F11, None);
        register(&registry, &probe);
        let mut inv = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv, 5);
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(inv.slots[5], Item::Empty, "Decline runs the vanilla wear");
        let d = registry.diagnostics();
        assert_eq!(
            d.counters,
            ForkCounters {
                consulted: 1,
                declined: 1,
                ..ForkCounters::default()
            }
        );
        assert_eq!(d.audit[0].outcome, ForkAuditOutcome::Declined);
        assert_eq!(d.audit[0].detail, "ext6f durability probe decline");
    }

    /// W4 (F11) — capability skip: a provider WITHOUT CAP_FORK_F11 is
    /// skipped + audited and the vanilla path runs. Positive trigger: the
    /// F11-granted probe replaces.
    #[test]
    fn ext6f_w4_f11_capability_skip_at_the_site() {
        let registry = Arc::new(ForkRegistry::default());
        let probe = DurabilityProbe::new(
            "w4",
            CAP_FORK_F12,
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 0 })),
        );
        register(&registry, &probe);
        let mut inv = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv, 5);
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(inv.slots[5], Item::Empty, "no grantee → vanilla");
        assert_eq!(probe.calls(), 0);
        let d = registry.diagnostics();
        assert_eq!(d.counters.consulted, 0);
        assert_eq!(d.counters.capability_skipped, 1);
        assert_eq!(d.audit[0].fork, 11);
        assert_eq!(d.audit[0].outcome, ForkAuditOutcome::CapabilitySkipped);
        // Positive trigger: an F11 grantee replaces the same hit.
        let granted = DurabilityProbe::new(
            "w4b",
            CAP_FORK_F11,
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 0 })),
        );
        register(&registry, &granted);
        let mut inv2 = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv2, 5);
        inv2.hurt_armor(1.0, player_attack());
        assert_eq!(inv2.slots[5].damage(), 54);
    }

    /// W5 (F11) — first-wins conflict + unregister promotion (P5).
    #[test]
    fn ext6f_w5_f11_first_wins_and_unregister_promotion() {
        let registry = Arc::new(ForkRegistry::default());
        let first = DurabilityProbe::new(
            "w5-first",
            CAP_FORK_F11,
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 0 })),
        );
        let second = DurabilityProbe::new(
            "w5-second",
            CAP_FORK_F11,
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 100 })),
        );
        let id1 = register(&registry, &first);
        let id2 = register(&registry, &second);
        let d = registry.diagnostics();
        assert_eq!(d.counters.conflicts, 1);
        assert_eq!(d.audit.len(), 1);
        assert_eq!(d.audit[0].outcome, ForkAuditOutcome::Conflict);
        assert_eq!(d.audit[0].provider, id2.0);
        let mut inv = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv, 5);
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(inv.slots[5].damage(), 54, "the first registrant serves");
        registry.unregister(id1).unwrap();
        let mut inv2 = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv2, 5);
        inv2.hurt_armor(1.0, player_attack());
        assert_eq!(inv2.slots[5], Item::Empty, "the shadowed second serves");
        let _ = id2;
    }

    /// W6 (F11) — payload validation fails closed toward vanilla (P7):
    /// negative and oversized (> u16::MAX, the engine wear port domain —
    /// `Item::wear`) wear each Decline + audit; the valid zero applies.
    /// Positive trigger: each invalid case is followed by the valid
    /// replacement applying.
    #[test]
    fn ext6f_w6_f11_invalid_payloads_fall_back_to_vanilla() {
        let registry = Arc::new(ForkRegistry::default());
        let probe = DurabilityProbe::new("w6", CAP_FORK_F11, None);
        register(&registry, &probe);
        for bad in [-1i32, u16::MAX as i32 + 1] {
            *probe.replaces.lock().unwrap() =
                Some(ForkPayload::Durability(DurabilityUpdate { wear: bad }));
            let mut inv = wired(Some(Arc::clone(&registry)));
            hurt_helm(&mut inv, 5);
            inv.hurt_armor(1.0, player_attack());
            assert_eq!(
                inv.slots[5],
                Item::Empty,
                "invalid wear {bad} must fall back to vanilla"
            );
        }
        let d = registry.diagnostics();
        assert_eq!(d.counters.declined, 2);
        assert!(
            d.audit
                .iter()
                .all(|e| e.detail == "payload oversized or non-finite"),
            "validation failures carry the boundary note"
        );
        // Positive trigger: the valid zero applies through the same probe.
        *probe.replaces.lock().unwrap() =
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 0 }));
        let mut inv = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv, 5);
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(inv.slots[5].damage(), 54);
    }

    /// W7 (F11) — zero-resource identity: the empty registry is the
    /// len-check-only disabled identity (no snapshot allocation, no
    /// counter movement); providers own no tasks or timers.
    #[test]
    fn ext6f_w7_f11_zero_resource_identity() {
        let registry = Arc::new(ForkRegistry::default());
        for _ in 0..3 {
            let mut inv = wired(Some(Arc::clone(&registry)));
            hurt_helm(&mut inv, 5);
            inv.hurt_armor(1.0, player_attack());
            assert_eq!(inv.slots[5], Item::Empty);
        }
        let d = registry.diagnostics();
        assert_eq!(d.providers, 0);
        assert_eq!(d.counters, ForkCounters::default());
        assert!(d.audit.is_empty());
        assert!(d.lifecycle.is_empty());
    }

    /// W8 (F11) — a foreign payload variant on an F11 consult
    /// deterministically runs the vanilla computation (the site-side P5
    /// boundary, the F13 unknown-id discipline). The registry validates
    /// and counts the payload; the SITE ignores the foreign variant. The
    /// helmet sits at damage 40 so the vanilla wear (cost 1 → 41) is
    /// OBSERVABLY different from any other applied wear (the mutation
    /// detection needs the distinction — a 54-damage helmet breaks under
    /// both).
    #[test]
    fn ext6f_w8_f11_foreign_payload_variant_runs_vanilla() {
        let registry = Arc::new(ForkRegistry::default());
        let probe = DurabilityProbe::new(
            "w8",
            CAP_FORK_F11,
            Some(ForkPayload::FallDamage(FallDamageUpdate { damage: 5.0 })),
        );
        register(&registry, &probe);
        let mut inv = wired(Some(Arc::clone(&registry)));
        let helm = Item::named("minecraft:leather_helmet", 1).unwrap();
        inv.slots[5] = Item::new(helm.id(), 1, 40).unwrap();
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(
            inv.slots[5].damage(),
            41,
            "a foreign variant runs vanilla (cost (1/4).max(1) = 1)"
        );
        let d = registry.diagnostics();
        assert_eq!(d.counters.replaced, 1, "the registry validated the payload");
    }

    /// W9 (F11) — the helmet-only range: `hurt_helmet` visits ONE slot
    /// (the snapshot reports `slots: 1`) and the replacement applies to
    /// it; `hurt_armor` reports the 4-slot range. Snapshot-shape
    /// exactness for both event legs.
    #[test]
    fn ext6f_w9_f11_slot_range_snapshot_exactness() {
        let registry = Arc::new(ForkRegistry::default());
        let probe = DurabilityProbe::new(
            "w9",
            CAP_FORK_F11,
            Some(ForkPayload::Durability(DurabilityUpdate { wear: 0 })),
        );
        register(&registry, &probe);
        let mut inv = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv, 5);
        inv.hurt_helmet(1.0, player_attack());
        assert_eq!(inv.slots[5].damage(), 54);
        assert_eq!(
            probe.last_durability().unwrap().slots,
            1,
            "hurt_helmet visits the 5..6 range"
        );
        let mut inv2 = wired(Some(Arc::clone(&registry)));
        hurt_helm(&mut inv2, 5);
        inv2.hurt_armor(1.0, player_attack());
        assert_eq!(inv2.slots[5].damage(), 54);
        assert_eq!(
            probe.last_durability().unwrap().slots,
            4,
            "hurt_armor visits the 5..9 range"
        );
    }
}

/// EXT-6g2 Part A site witnesses (the F11 zero-damage wear fix — the
/// frozen user decision of 2026-12-28, validator F-1): the
/// `damage > 0.` gate that vanilla `LivingEntity.doHurtEquipment`
/// applies to the WHOLE wear body BEFORE the per-slot loop
/// (`unz/net/minecraft/world/entity/LivingEntity.java:2006-2008`:
/// `if (damage > 0.0F) { int durabilityDamage = (int) Math.max(1.0F,
/// damage / 4.0F); ... }`). The port previously applied
/// `(damage/4).max(1)` unconditionally — a 0-damage hit wore armor 1
/// (pre-existing divergence, identical on main). The gate is
/// engine-owned, precedes the F11 fork consult (the consult-after-
/// guards discipline) and applies regardless of any replacement. The
/// INACTIVE path keeps the existing unit pin
/// (`damage_bounds_tool_weapon_and_armor_breakage`: the damage-54
/// helmet breaks on `hurt_armor(1.0, player_attack)` — damage > 0,
/// unchanged) and the ext6f witnesses (all damage 1.0). Status:
/// Awaiting validation.
#[cfg(test)]
mod ext6g2_tests {
    use super::*;
    use crate::extensions::{
        CAP_FORK_F11, ExtensionManifest, ForkCounters, ForkDecision, ForkProvider, ForkRegistry,
    };
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU64, Ordering};

    /// Counts consults; always Declines (the gate witnesses must show
    /// the consult NEVER ran at damage <= 0 — a Decline payload cannot
    /// explain the no-wear outcome).
    struct CountingDeclineProbe {
        manifest: ExtensionManifest,
        calls: AtomicU64,
    }
    impl ForkProvider for CountingDeclineProbe {
        fn manifest(&self) -> &ExtensionManifest {
            &self.manifest
        }
        fn fork(&self, _ctx: &crate::extensions::ForkContext<'_>) -> ForkDecision<'_> {
            self.calls.fetch_add(1, Ordering::Relaxed);
            ForkDecision::Decline {
                reason: "ext6g2 gate probe",
            }
        }
    }

    fn wired(forks: Option<Arc<ForkRegistry>>) -> Inventory {
        Inventory {
            forks,
            ..Default::default()
        }
    }
    fn player_attack() -> i32 {
        crate::damage::id("player_attack").unwrap()
    }
    /// A leather helmet at damage 54 (the ext6f fixture: one more point
    /// of wear breaks it — max 55).
    fn helm54(inv: &mut Inventory, slot: usize) {
        let helm = Item::named("minecraft:leather_helmet", 1).unwrap();
        inv.slots[slot] = Item::new(helm.id(), 1, 54).unwrap();
    }

    /// A1 — 0-damage hit: NO wear (the gate). Vanilla: the
    /// `damage > 0.0F` guard at `LivingEntity.java:2007` skips the
    /// whole per-slot loop, so a fully-absorbed / zeroed hit wears
    /// nothing. Positive trigger: the SAME inventory then takes a
    /// 1.0 hit and breaks (cost `(1/4).max(1)` = 1 → 54 + 1 ≥ 55) —
    /// the damage > 0 path is unchanged. DETECTS: gate missing (the
    /// pre-fix wear-1 divergence), gate too broad (damage > 0 also
    /// gated).
    #[test]
    fn ext6g2_a1_zero_damage_does_not_wear() {
        let mut inv = wired(None);
        helm54(&mut inv, 5);
        inv.hurt_armor(0.0, player_attack());
        assert_eq!(
            inv.slots[5].damage(),
            54,
            "0-damage hit must not wear (vanilla LivingEntity.java:2007 gate)"
        );
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(
            inv.slots[5],
            Item::Empty,
            "the damage > 0 path is unchanged (existing break pin)"
        );
    }

    /// A2 — the gate PRECEDES the F11 consult: with a granted F11
    /// registrant, a 0-damage hit neither wears nor consults (the
    /// engine-owned gate applies regardless of replacement; the
    /// consult-after-guards discipline). Positive trigger: a 1.0 hit
    /// on the same wiring consults once and the granted replacement
    /// owns the wear. DETECTS: consult moved before the gate, gate
    /// skipped under a registration.
    #[test]
    fn ext6g2_a2_gate_precedes_the_consult() {
        let registry = Arc::new(ForkRegistry::default());
        let probe = Arc::new(CountingDeclineProbe {
            manifest: ExtensionManifest {
                name: "a2".to_string(),
                version: "0.1.0".to_string(),
                capabilities: CAP_FORK_F11,
            },
            calls: AtomicU64::new(0),
        });
        registry
            .register(
                ExtensionManifest {
                    name: "a2".to_string(),
                    version: "0.1.0".to_string(),
                    capabilities: CAP_FORK_F11,
                },
                Arc::clone(&probe) as Arc<dyn ForkProvider>,
            )
            .unwrap();
        let mut inv = wired(Some(Arc::clone(&registry)));
        helm54(&mut inv, 5);
        inv.hurt_armor(0.0, player_attack());
        assert_eq!(inv.slots[5].damage(), 54, "the gate outranks everything");
        assert_eq!(
            probe.calls.load(Ordering::Relaxed),
            0,
            "no consult at damage 0"
        );
        let d = registry.diagnostics();
        assert_eq!(d.counters, ForkCounters::default(), "zero counter movement");
        assert!(d.audit.is_empty());
        // Positive trigger: damage > 0 consults (and Declines → the
        // vanilla cost runs → 54 + 1 breaks).
        inv.hurt_armor(1.0, player_attack());
        assert_eq!(
            probe.calls.load(Ordering::Relaxed),
            1,
            "the damage > 0 hit consults"
        );
        assert_eq!(inv.slots[5], Item::Empty, "vanilla wear ran on Decline");
        assert_eq!(registry.diagnostics().counters.declined, 1);
    }

    /// A3 — negative and NaN damage: no wear (the float compare
    /// `damage > 0.0F` fails for both, exactly like vanilla —
    /// `LivingEntity.java:2007`; `Float::isNaN` is false in the
    /// comparison). Positive trigger: a positive fractional hit wears
    /// the vanilla `(d/4).max(1)` = 1. DETECTS: gate written as an
    /// equality/positive-only check that lets NaN/negative through.
    #[test]
    fn ext6g2_a3_negative_and_nan_do_not_wear() {
        let mut inv = wired(None);
        helm54(&mut inv, 5);
        inv.hurt_armor(-1.0, player_attack());
        assert_eq!(inv.slots[5].damage(), 54, "negative damage wears nothing");
        helm54(&mut inv, 5);
        inv.hurt_armor(f32::NAN, player_attack());
        assert_eq!(inv.slots[5].damage(), 54, "NaN fails the vanilla compare");
        helm54(&mut inv, 5);
        inv.hurt_armor(0.5, player_attack());
        assert_eq!(
            inv.slots[5],
            Item::Empty,
            "0.5 > 0: cost (0.5/4).max(1) = 1 breaks the 54 stack"
        );
    }
}
