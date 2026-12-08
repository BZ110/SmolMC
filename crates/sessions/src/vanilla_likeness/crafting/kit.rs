//! Shared helpers for the crafting area: opening menus, container clicks
//! with the predictions a vanilla client would send, slot numbering and
//! diagnostics. No expectations live here.
//!
//! Slot numbering (vanilla menus):
//! - `InventoryMenu` (window 0): result 0, grid 1-4 (row-major 2x2), armor
//!   5-8, main 9-35, hotbar 36-44, offhand 45.
//! - `CraftingMenu`: result 0, grid 1-9 (`addCraftingGridSlots`: slot index
//!   `x + y * 3`), main 10-36, hotbar 37-45 (`addStandardInventorySlots`).
//! - `AbstractFurnaceMenu`: ingredient 0, fuel 1, result 2, main 3-29,
//!   hotbar 30-38.
use super::generated_recipes::{MAX_STACK, REMAINDERS};
use crate::vanilla_likeness::harness::packets::{Cb, Stack, out};
use crate::vanilla_likeness::harness::{Client, Event, Server, Spec};
use crate::vanilla_likeness::vanilla;

/// Crafting table position: one block east of the default spawn
/// (spawn [0.5, 64, 0.5] on the flat preset; grass at y=63).
pub const TABLE: [i32; 3] = [1, 64, 0];
/// Furnace position (placed by the player onto the grass at y=63).
pub const FURNACE: [i32; 3] = [1, 64, 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Inventory,
    Table,
    Furnace,
}
#[derive(Clone, Copy, Debug)]
pub struct Win {
    pub id: i32,
    pub kind: Kind,
}
impl Win {
    pub fn inventory() -> Self {
        Self {
            id: 0,
            kind: Kind::Inventory,
        }
    }
    pub fn width(&self) -> usize {
        match self.kind {
            Kind::Inventory => 2,
            Kind::Table => 3,
            Kind::Furnace => 0,
        }
    }
    /// Menu slot of grid cell `i` (row-major in a `width()`-wide grid).
    pub fn cell(&self, i: usize) -> i16 {
        assert!(i < self.width() * self.width());
        1 + i as i16
    }
    /// Menu slot of a player-inventory position given in InventoryMenu
    /// numbering (9-35 main, 36-44 hotbar).
    pub fn inv(&self, k: usize) -> i16 {
        assert!((9..45).contains(&k), "inventory slot {k}");
        match self.kind {
            Kind::Inventory => k as i16,
            Kind::Table => k as i16 + 1,
            Kind::Furnace => k as i16 - 6,
        }
    }
    pub fn size(&self) -> usize {
        match self.kind {
            Kind::Inventory => 46,
            Kind::Table => 46,
            Kind::Furnace => 39,
        }
    }
    pub fn is_result(&self, slot: i16) -> bool {
        match self.kind {
            Kind::Inventory | Kind::Table => slot == 0,
            Kind::Furnace => slot == 2,
        }
    }
}

pub fn max_stack(item: &str) -> i32 {
    MAX_STACK
        .iter()
        .find(|(n, _)| *n == item)
        .map_or(64, |(_, m)| *m)
}
pub fn remainder(item: &str) -> Option<&'static str> {
    REMAINDERS.iter().find(|(n, _)| *n == item).map(|(_, r)| *r)
}
pub fn stack(item: &str, count: i32) -> Stack {
    if count <= 0 || item.is_empty() {
        Stack::empty()
    } else {
        Stack {
            count,
            item: vanilla::item_id(item),
            ..Default::default()
        }
    }
}
pub fn show(s: &Stack) -> String {
    s.show()
}
pub fn show_all(v: &[Stack]) -> String {
    v.iter()
        .enumerate()
        .filter(|(_, s)| !s.is_empty())
        .map(|(i, s)| format!("{i}:{}", s.show()))
        .collect::<Vec<_>>()
        .join(" ")
}
/// Container-related events only, for failure messages.
pub fn container_events(ev: &[Event]) -> String {
    ev.iter()
        .filter(|e| {
            matches!(
                e.pkt,
                Cb::ContainerContent { .. }
                    | Cb::ContainerSlot { .. }
                    | Cb::ContainerData { .. }
                    | Cb::ContainerClose { .. }
                    | Cb::OpenScreen { .. }
                    | Cb::CursorItem { .. }
                    | Cb::PlayerInventory { .. }
                    | Cb::BlockUpdate { .. }
                    | Cb::SystemChat { .. }
            ) || matches!(e.pkt, Cb::Other { .. })
        })
        .map(|e| match &e.pkt {
            Cb::ContainerContent {
                window,
                state,
                items,
                carried,
            } => {
                format!(
                    "t{} ContainerContent w{window} s{state} [{}] carried {}",
                    e.tick,
                    show_all(items),
                    carried.show()
                )
            }
            Cb::ContainerSlot {
                window,
                state,
                slot,
                item,
            } => {
                format!(
                    "t{} ContainerSlot w{window} s{state} #{slot} {}",
                    e.tick,
                    item.show()
                )
            }
            Cb::Other { id, len } => format!("t{} Other id={id:#04x} len={len}", e.tick),
            p => format!("t{} {p:?}", e.tick).chars().take(200).collect(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub struct Kit {
    pub s: Server,
    pub c: Client,
}
impl Kit {
    pub async fn new() -> Self {
        let s = Server::start(Spec::survival()).await;
        let c = s.join("Crafter").await;
        Self { s, c }
    }
    pub async fn give(&self, slots: &[(usize, &str, i32)]) {
        self.s.fixture_inventory(&self.c, slots).await;
    }
    /// Current client view of a window's slots and the cursor.
    pub fn view(&self, w: &Win) -> (Vec<Stack>, Stack) {
        let st = self.c.st();
        let slots = if w.id == 0 {
            st.inventory.clone()
        } else {
            st.window_items.clone()
        };
        (slots, st.cursor.clone())
    }
    pub fn slot(&self, w: &Win, i: i16) -> Stack {
        self.view(w).0.get(i as usize).cloned().unwrap_or_default()
    }
    pub fn cursor(&self) -> Stack {
        self.c.st().cursor.clone()
    }
    fn state_of(&self, w: &Win) -> i32 {
        let st = self.c.st();
        if w.id == 0 {
            st.inventory_state
        } else {
            st.window_state
        }
    }
    pub fn events(&self, mark: usize) -> String {
        container_events(&self.c.events_since(mark))
    }

    /// Places a crafting table with the fixture and opens it with
    /// ServerboundUseItemOn on its top face (CraftingTableBlock
    /// `useWithoutItem` → `player.openMenu`). Waits for OpenScreen and the
    /// initial ContainerSetContent (`ServerPlayer.initMenu` →
    /// `sendAllDataToRemote`).
    pub async fn open_table(&self) -> Win {
        self.s.fixture_block(TABLE, "crafting_table", &[]).await;
        self.open_at(TABLE, 1).await;
        let w = self.c.st().window;
        let (id, _) = w.unwrap_or_else(|| panic!("no OpenScreen after using the crafting table"));
        Win {
            id,
            kind: Kind::Table,
        }
    }
    /// Uses the block at `pos` (top face) and waits for a window with its
    /// contents. Returns the ticks waited.
    pub async fn open_at(&self, pos: [i32; 3], seq: i32) -> u64 {
        let m = self.c.mark();
        self.c
            .send(out::use_item_on(0, pos, 1, [0.5, 1.0, 0.5], false, seq));
        self.s
            .until(
                &self.c,
                40,
                "OpenScreen + ContainerSetContent after using the block",
                move |s| {
                    s.events[m..]
                        .iter()
                        .any(|e| matches!(e.pkt, Cb::OpenScreen { .. }))
                        && s.events[m..].iter().any(
                            |e| matches!(e.pkt, Cb::ContainerContent { window, .. } if window != 0),
                        )
                },
            )
            .await
    }
    /// Places a furnace-type block by using `item` from hotbar slot 0 on the
    /// grass below `FURNACE` (the vanilla BlockItem path; the implementation
    /// refuses furnace blocks set through the terrain fixture). Waits for the
    /// BlockUpdate and returns the placed state.
    pub async fn place_block_item(&self, item: &str, at: [i32; 3]) -> i32 {
        self.give(&[(36, item, 1)]).await;
        self.c.send(out::set_carried_item(0));
        self.c.send(out::use_item_on(
            0,
            [at[0], at[1] - 1, at[2]],
            1,
            [0.5, 1.0, 0.5],
            false,
            7,
        ));
        let what = format!("{item} placed at {at:?}");
        let name = item.to_string();
        self.s
            .until(&self.c, 200, &what, move |s| {
                s.block(at).is_some_and(|st| {
                    vanilla::describe_state(st).split('[').next() == Some(name.as_str())
                })
            })
            .await;
        self.c.st().block(at).unwrap()
    }
    /// Opens the furnace-type block at `FURNACE`.
    pub async fn open_furnace(&self) -> Win {
        self.open_at(FURNACE, 8).await;
        let (id, _) = self.c.st().window.expect("furnace window");
        Win {
            id,
            kind: Kind::Furnace,
        }
    }

    /// Sends a ServerboundContainerClick for `w` with the client's current
    /// state id. For PICKUP on a non-result slot the changed slots and
    /// carried item are predicted exactly as the vanilla client's local
    /// `AbstractContainerMenu.doClick` would (and applied to the local view);
    /// for every other click (`predict = false`, result slots, QUICK_MOVE,
    /// SWAP, PICKUP_ALL) nothing is predicted, so a vanilla server reports
    /// every slot the click changed (`handleContainerClick` only updates
    /// remote slots that the packet lists, then `broadcastChanges`).
    pub async fn click(&self, w: &Win, slot: i16, button: i8, input: i32, predict: bool) {
        let state = self.state_of(w);
        let (mut slots, mut cursor) = self.view(w);
        let mut changed: Vec<(i16, Option<out::Predicted>)> = Vec::new();
        let mut carried = pred(&cursor);
        if predict
            && input == out::PICKUP
            && slot >= 0
            && !w.is_result(slot)
            && (slot as usize) < slots.len()
        {
            let before = slots[slot as usize].clone();
            predict_pickup(&mut slots[slot as usize], &mut cursor, button);
            if slots[slot as usize] != before {
                changed.push((slot, pred(&slots[slot as usize])));
            }
            carried = pred(&cursor);
            let mut st = self.c.st();
            if w.id == 0 {
                st.inventory[slot as usize] = slots[slot as usize].clone();
            } else {
                st.window_items[slot as usize] = slots[slot as usize].clone();
            }
            st.cursor = cursor.clone();
        }
        self.c.send(out::container_click(
            w.id, state, slot, button, input, &changed, carried,
        ));
        self.s.tick(1).await;
    }
    /// Moves exactly one item: PICKUP-left the source (whole stack), PICKUP-
    /// right the target (one item), PICKUP-left the source again (rest back).
    pub async fn move_one(&self, w: &Win, from: i16, to: i16) {
        let n = self.slot(w, from).count;
        self.click(w, from, 0, out::PICKUP, true).await;
        if n == 1 {
            self.click(w, to, 0, out::PICKUP, true).await;
        } else {
            self.click(w, to, 1, out::PICKUP, true).await;
            self.click(w, from, 0, out::PICKUP, true).await;
        }
    }
    /// PICKUP-left `from` then PICKUP-left `to` (moves the whole stack).
    pub async fn move_stack(&self, w: &Win, from: i16, to: i16) {
        self.click(w, from, 0, out::PICKUP, true).await;
        self.click(w, to, 0, out::PICKUP, true).await;
    }
    /// Full resynchronisation probe: a click on slot -1 (PICKUP, which
    /// `doClick` ignores for negative slots other than -999) with a stale
    /// state id. `handleContainerClick`: `stateId != menu.getStateId()` →
    /// `broadcastFullState` → ClientboundContainerSetContent. Returns the
    /// content and carried item of that packet.
    pub async fn resync(&self, w: &Win) -> Option<(Vec<Stack>, Stack)> {
        let state = self.state_of(w);
        let m = self.c.mark();
        let cursor = pred(&self.cursor());
        self.c.send(out::container_click(
            w.id,
            state.wrapping_add(7) & 0x7fff,
            -1,
            0,
            out::PICKUP,
            &[],
            cursor,
        ));
        self.s.settle().await;
        self.s.tick(1).await;
        let ev = self.c.events_since(m);
        ev.iter().rev().find_map(|e| match &e.pkt {
            Cb::ContainerContent {
                window,
                items,
                carried,
                ..
            } if *window == w.id => Some((items.clone(), carried.clone())),
            _ => None,
        })
    }
    pub async fn close(&self, w: &Win) {
        self.c.send(out::container_close(w.id));
        self.s.tick(1).await;
    }
}

fn pred(s: &Stack) -> Option<out::Predicted> {
    (!s.is_empty()).then(|| out::Predicted {
        item: s.item,
        count: s.count,
    })
}

/// Client-side `AbstractContainerMenu.doClick` PICKUP for an ordinary slot
/// (`Slot.mayPlace`/`mayPickup` true, `getMaxStackSize` = item max).
pub fn predict_pickup(slot: &mut Stack, cursor: &mut Stack, button: i8) {
    let primary = button == 0;
    if slot.is_empty() {
        if !cursor.is_empty() {
            let n = if primary { cursor.count } else { 1 };
            let max = max_stack(cursor.name());
            let put = n.min(max);
            *slot = Stack {
                count: put,
                ..cursor.clone()
            };
            cursor.count -= put;
            if cursor.count <= 0 {
                *cursor = Stack::empty();
            }
        }
    } else if cursor.is_empty() {
        let n = if primary {
            slot.count
        } else {
            (slot.count + 1) / 2
        };
        *cursor = Stack {
            count: n,
            ..slot.clone()
        };
        slot.count -= n;
        if slot.count <= 0 {
            *slot = Stack::empty();
        }
    } else if slot.item == cursor.item && slot.components == cursor.components {
        let n = if primary { cursor.count } else { 1 };
        let max = max_stack(slot.name());
        let put = n.min(max - slot.count).max(0);
        slot.count += put;
        cursor.count -= put;
        if cursor.count <= 0 {
            *cursor = Stack::empty();
        }
    } else if cursor.count <= max_stack(cursor.name()) {
        std::mem::swap(slot, cursor);
    }
}

/// Asserts a stack is exactly `item` × `count` with no component patch.
pub fn assert_stack(what: &str, got: &Stack, item: &str, count: i32, ctx: &str) {
    let want = stack(item, count);
    assert!(
        got.count == want.count
            && (want.is_empty()
                || (got.item == want.item && got.components.is_empty() && got.removed.is_empty())),
        "{what}: vanilla expects {}, got {}\n{ctx}",
        if want.is_empty() {
            "empty".to_string()
        } else {
            want.show()
        },
        got.show()
    );
}
