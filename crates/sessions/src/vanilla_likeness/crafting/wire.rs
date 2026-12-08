//! Crafting Wire Protocol Contracts parity tests.
//!
//! VANILLA SOURCES (relative to `unz/net/minecraft/`):
//! - `network/protocol/game/GameProtocols.java`: serverbound & clientbound IDs.
//! - `server/network/ServerGamePacketListenerImpl.java`:
//!   - `handleContainerClick` (`2247-2286`): `isValidSlotIndex`, `stateId != menu.getStateId()`
//!     triggers `broadcastFullState()` (`ClientboundContainerSetContentPacket`).
//!   - `handlePlaceRecipe` (`2289-2323`): checks `containerId`, `recipeBook.contains`,
//!     emits `ClientboundPlaceGhostRecipePacket` (`0x40`) on `PLACE_GHOST_RECIPE`.
//!   - `handleRecipeBookChangeSettingsPacket` (`601-604`).
//!   - `handleRecipeBookSeenRecipePacket` (`584-592`): `removeHighlight`.
//!   - `handleRenameItem` (`826-839`): only applies to `AnvilMenu`.
//! - `world/inventory/AbstractContainerMenu.java`: `isValidSlotIndex`, `doClick`
//!   (`CLONE` requires `player.hasInfiniteMaterials()`), `isContainerClickButton`.
//! - `world/inventory/Slot.java`: `safeClone` (`copyWithCount(getMaxStackSize())`).
//! - `network/protocol/game/ServerboundPlaceRecipePacket.java`,
//!   `ServerboundRecipeBookChangeSettingsPacket.java`,
//!   `ServerboundRecipeBookSeenRecipePacket.java`,
//!   `ServerboundRenameItemPacket.java`.

use super::kit::{Kit, assert_stack};
use crate::vanilla_likeness::harness::codec::{R, Rd, Wr};
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{Event, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::{self, play_cb as cb, play_sb as sb};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

static WIRE_SAVE_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempSaveDir(PathBuf);
impl TempSaveDir {
    fn new(tag: &str) -> Self {
        let n = WIRE_SAVE_SEQ.fetch_add(1, Relaxed);
        let dir =
            std::env::temp_dir().join(format!("smolmc_vl_wire_{tag}_{}_{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp save dir");
        Self(dir)
    }
}
impl Drop for TempSaveDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn skip_holder_set(r: &mut Rd<'_>) -> R<()> {
    let count_plus_1 = r.varint()?;
    if count_plus_1 == 0 {
        let _tag = r.identifier()?;
    } else {
        for _ in 0..(count_plus_1 - 1) {
            r.varint()?;
        }
    }
    Ok(())
}

fn decode_slot_display_item(r: &mut Rd<'_>) -> R<Option<String>> {
    let kind_id = r.varint()?;
    let kind = vanilla::SLOT_DISPLAYS
        .get(kind_id as usize)
        .copied()
        .unwrap_or("?");
    match kind {
        "empty" | "any_fuel" => Ok(None),
        "with_any_potion" => decode_slot_display_item(r),
        "only_with_component" => {
            let res = decode_slot_display_item(r)?;
            r.varint()?;
            Ok(res)
        }
        "item" => Ok(Some(vanilla::item_name(r.varint()?).to_owned())),
        "item_stack" => {
            let item_id = r.varint()?;
            let _count = r.varint()?;
            let added = r.varint()?;
            let removed = r.varint()?;
            for _ in 0..added {
                let ty = r.varint()?;
                let name = vanilla::DATA_COMPONENT_TYPES
                    .get(ty as usize)
                    .copied()
                    .unwrap_or("?");
                match name {
                    "max_stack_size"
                    | "max_damage"
                    | "damage"
                    | "repair_cost"
                    | "map_id"
                    | "ominous_bottle_amplifier" => {
                        r.varint()?;
                    }
                    "unbreakable" | "creative_slot_lock" | "intangible_projectile" | "glider" => {}
                    "enchantment_glint_override" => {
                        r.bool()?;
                    }
                    "custom_name" | "item_name" => {
                        r.text()?;
                    }
                    other => {
                        return Err(crate::vanilla_likeness::harness::codec::DecodeError(
                            format!("SlotDisplay item_stack unsupported component {other}"),
                        ));
                    }
                }
            }
            for _ in 0..removed {
                r.varint()?;
            }
            Ok(Some(vanilla::item_name(item_id).to_owned()))
        }
        "tag" => {
            skip_holder_set(r)?;
            Ok(None)
        }
        "dyed" => {
            decode_slot_display_item(r)?;
            decode_slot_display_item(r)
        }
        "with_remainder" => {
            let input = decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            Ok(input)
        }
        "composite" => {
            let n = r.varint()?;
            let mut first = None;
            for i in 0..n {
                let d = decode_slot_display_item(r)?;
                if i == 0 {
                    first = d;
                }
            }
            Ok(first)
        }
        other => Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!("unsupported SlotDisplay {other} ({kind_id})"),
        )),
    }
}

fn decode_recipe_display_item(r: &mut Rd<'_>) -> R<Option<String>> {
    let kind_id = r.varint()?;
    let kind = vanilla::RECIPE_DISPLAYS
        .get(kind_id as usize)
        .copied()
        .unwrap_or("?");
    match kind {
        "crafting_shapeless" => {
            let n = r.varint()?;
            for _ in 0..n {
                decode_slot_display_item(r)?;
            }
            let res = decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            Ok(res)
        }
        "crafting_shaped" => {
            r.varint()?;
            r.varint()?;
            let n = r.varint()?;
            for _ in 0..n {
                decode_slot_display_item(r)?;
            }
            let res = decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            Ok(res)
        }
        "furnace" => {
            decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            let res = decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            r.varint()?;
            r.f32()?;
            Ok(res)
        }
        "stonecutter" => {
            decode_slot_display_item(r)?;
            let res = decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            Ok(res)
        }
        "smithing" => {
            decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            let res = decode_slot_display_item(r)?;
            decode_slot_display_item(r)?;
            Ok(res)
        }
        other => Err(crate::vanilla_likeness::harness::codec::DecodeError(
            format!("unsupported RecipeDisplay {other}"),
        )),
    }
}

fn decode_book_add_entries(ev: &[Event]) -> Vec<(i32, Option<String>, u8, bool)> {
    let mut out_entries = Vec::new();
    for e in ev.iter().filter(|e| e.id == cb::RECIPE_BOOK_ADD) {
        let mut r = Rd::new(&e.raw);
        let n = r.varint().expect("book_add len");
        let mut temp = Vec::with_capacity(n.max(0) as usize);
        for _ in 0..n {
            let id = r.varint().expect("RecipeDisplayId");
            let item = decode_recipe_display_item(&mut r).expect("RecipeDisplay");
            r.varint().expect("group");
            r.varint().expect("category");
            if r.bool().expect("has_req") {
                let m = r.varint().expect("req len");
                for _ in 0..m {
                    skip_holder_set(&mut r).expect("req holderSet");
                }
            }
            let flags = r.u8().expect("flags");
            temp.push((id, item, flags));
        }
        let replace = r.bool().expect("replace");
        r.finish().expect("RECIPE_BOOK_ADD trailing bytes");
        for (id, item, flags) in temp {
            out_entries.push((id, item, flags, replace));
        }
    }
    out_entries
}

fn pkt_recipe_book_seen(recipe_display_id: i32) -> Vec<u8> {
    Wr::packet(sb::RECIPE_BOOK_SEEN_RECIPE)
        .varint(recipe_display_id)
        .finish()
}

fn pkt_recipe_book_change_settings(book_type: i32, open: bool, filtering: bool) -> Vec<u8> {
    Wr::packet(sb::RECIPE_BOOK_CHANGE_SETTINGS)
        .varint(book_type)
        .bool(open)
        .bool(filtering)
        .finish()
}

fn pkt_rename_item(name: &str) -> Vec<u8> {
    Wr::packet(sb::RENAME_ITEM).string(name).finish()
}

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerClick`
/// (`ServerGamePacketListenerImpl.java:2260, 2274-2275`):
/// When `packet.stateId() != menu.getStateId()`, the server sets
/// `fullResyncNeeded = true`, executes `menu.clicked(...)`, and then calls
/// `menu.broadcastFullState()` -> `ClientboundContainerSetContentPacket` (`0x12`)
/// with the authoritative `stateId`, `items`, and `carried`.
/// EXPECT:
/// - Clicking slot `inv(9)` with a stale `stateId` picks `4x oak_planks` onto
///   the cursor AND emits `ContainerContent` for the open window with `carried = 4x oak_planks`
///   and `items[inv(9)] = empty`;
/// - Clicking `-1` with a stale `stateId` leaves slots unchanged and emits `ContainerContent`.
/// DETECTS: Missing `stateId` mismatch resync, or dropping the click when `stateId` is stale.
#[tokio::test(start_paused = true)]
async fn container_click_state_id_mismatch_forces_full_resync() {
    let kit = Kit::new().await;
    kit.give(&[(9, "oak_planks", 4)]).await;
    let w = kit.open_table().await;

    let stale_state = { kit.c.st().window_state.wrapping_add(11) & 0x7fff };
    let m = kit.c.mark();
    kit.c.send(out::container_click(
        w.id,
        stale_state,
        w.inv(9),
        0,
        out::PICKUP,
        &[],
        None,
    ));
    kit.s.tick(2).await;

    let ev = kit.c.events_since(m);
    let content = ev
        .iter()
        .rev()
        .find_map(|e| match &e.pkt {
            Cb::ContainerContent {
                window,
                state,
                items,
                carried,
            } if *window == w.id => Some((*state, items.clone(), carried.clone())),
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "stale stateId must emit ContainerContent full resync:\n{}",
                fmt_events(&ev)
            )
        });
    assert_ne!(
        content.0, stale_state,
        "authoritative stateId must differ from stale"
    );
    assert!(
        content.1[w.inv(9) as usize].is_empty(),
        "slot 9 must be picked up"
    );
    assert_stack(
        "carried after stale click",
        &content.2,
        "oak_planks",
        4,
        "resync carried",
    );

    // Second check: slot -1 with stale stateId forces full resync without altering state.
    let (items, carried) = kit
        .resync(&w)
        .await
        .expect("slot -1 with stale stateId must emit ContainerContent");
    assert_eq!(
        items, content.1,
        "slot -1 must leave all menu slots unchanged"
    );
    assert_eq!(
        carried, content.2,
        "slot -1 must leave the carried stack unchanged"
    );
    kit.c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerClick`
/// (`ServerGamePacketListenerImpl.java:2257-2259`) +
/// `AbstractContainerMenu.isValidSlotIndex` (`AbstractContainerMenu.java:139-141`)
/// & `doClick` (`476, 550, 647-649`):
/// - Slot indices `>= slots.size()` (e.g., `46`, `200`) fail `isValidSlotIndex`
///   and return cleanly without mutating inventory or disconnecting.
/// - Negative slot `-2` in `PICKUP` / `QUICK_MOVE` returns early (`slotIndex < 0`).
/// - Malformed buttons (`PICKUP` with `button = 2`, `SWAP` with `button = 9`)
///   are ignored without mutating inventory or disconnecting.
/// EXPECT: None of these invalid packets mutate inventory/cursor or disconnect the client.
/// DETECTS: Server panic/disconnect on out-of-range slot index or invalid click button.
#[tokio::test(start_paused = true)]
async fn container_click_rejects_out_of_range_slot_and_malformed_button() {
    let kit = Kit::new().await;
    kit.give(&[(9, "diamond", 5), (36, "stick", 3)]).await;
    let w = kit.open_table().await;
    let state = { kit.c.st().window_state };

    // Out-of-range slot indices (>= 46 for CraftingMenu), negative -2, and malformed buttons.
    for (slot, button, input) in [
        (46i16, 0i8, out::PICKUP),
        (200, 0, out::PICKUP),
        (-2, 0, out::PICKUP),
        (-2, 0, out::QUICK_MOVE),
        (w.inv(9), 2, out::PICKUP),
        (w.inv(9), 9, out::SWAP),
        (w.inv(9), 5, out::QUICK_MOVE),
    ] {
        kit.c.send(out::container_click(
            w.id,
            state,
            slot,
            button,
            input,
            &[],
            None,
        ));
    }
    kit.s.tick(2).await;

    let (items, cursor) = kit
        .resync(&w)
        .await
        .expect("resync after invalid container clicks");
    assert!(cursor.is_empty(), "cursor must remain empty");
    assert_stack(
        "slot 9 intact",
        &items[w.inv(9) as usize],
        "diamond",
        5,
        "diamond",
    );
    assert_stack(
        "hotbar 0 intact",
        &items[w.inv(36) as usize],
        "stick",
        3,
        "stick",
    );
    kit.c.assert_healthy();
}

/// VANILLA: `AbstractContainerMenu.doClick` (`AbstractContainerMenu.java:591-595`):
/// `ContainerInput.CLONE` only executes when `player.hasInfiniteMaterials() &&
/// this.getCarried().isEmpty() && slotIndex >= 0`, setting carried to
/// `slot.safeClone(player)` (`item.copyWithCount(item.getMaxStackSize())`,
/// `Slot.java:127-131`).
/// EXPECT:
/// - In survival (`mode=0`), `CLONE` click on `1x diamond` leaves cursor empty.
/// - In creative (`mode=1`), `CLONE` click on `1x diamond` sets cursor to
///   `64x diamond` (`max_stack_size = 64`) while leaving `1x diamond` in the slot.
/// DETECTS: `CLONE` click allowed in survival, or cloning original count (`1`)
/// instead of `max_stack_size` (`64`) in creative.
#[tokio::test(start_paused = true)]
async fn container_click_clone_blocked_in_survival_and_clones_full_stack_in_creative() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    let c = s.join("Cloner").await;
    let kit = Kit { s, c };

    kit.give(&[(36, "diamond", 1)]).await;
    let inv = super::kit::Win::inventory();

    // Survival mode: CLONE must do nothing.
    kit.click(&inv, inv.inv(36), 2, out::CLONE, false).await;
    let (_, cursor_surv) = kit.resync(&inv).await.expect("resync survival");
    assert!(
        cursor_surv.is_empty(),
        "CLONE must be ignored in survival mode, got {}",
        cursor_surv.show()
    );

    // Creative mode: CLONE must place 64x diamond onto cursor.
    kit.s.fixture_game_mode(&kit.c, 1).await;
    kit.s.tick(1).await;
    kit.click(&inv, inv.inv(36), 2, out::CLONE, false).await;
    let (items_cre, cursor_cre) = kit.resync(&inv).await.expect("resync creative");
    assert_stack(
        "cursor after creative CLONE",
        &cursor_cre,
        "diamond",
        64,
        "Slot.safeClone clones maxStackSize (64)",
    );
    assert_stack(
        "source slot unchanged after creative CLONE",
        &items_cre[inv.inv(36) as usize],
        "diamond",
        1,
        "source slot",
    );
    kit.c.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handlePlaceRecipe`
/// (`ServerGamePacketListenerImpl.java:2289-2323`):
/// - `ServerboundPlaceRecipePacket` (`play_sb::PLACE_RECIPE = 0x27`) requires
///   `containerMenu.containerId == packet.containerId()` AND
///   `player.getRecipeBook().contains(recipe.id())`.
/// - When unlocked and ingredients exist, fills the grid from inventory.
/// - When unlocked and ingredients are absent, emits `ClientboundPlaceGhostRecipePacket` (`0x40`).
/// EXPECT:
/// - Sending `PLACE_RECIPE` for locked `stick` does nothing;
/// - After `recipe give`, sending `PLACE_RECIPE` with mismatched `containerId = 0`
///   while `CraftingMenu` is open does nothing;
/// - Sending `PLACE_RECIPE` with matching `tbl.id` places `2` `oak_planks` and
///   yields `4x stick` in slot 0;
/// - Sending `PLACE_RECIPE` with no `oak_planks` emits `PLACE_GHOST_RECIPE` (`0x40`).
/// DETECTS: Missing `containerId` or recipe-book ownership check in `handlePlaceRecipe`,
/// or missing `PLACE_GHOST_RECIPE` wire packet.
#[tokio::test(start_paused = true)]
async fn place_recipe_wire_packet_checks_unlock_and_window_id() {
    let s = Server::start(Spec::survival()).await;
    s.service.enable_control().expect("enable_control");
    // Discover stick's RecipeDisplayId via a temporary command on a probe player, OR grant & revoke!
    let c = s.join("WirePlacer").await;
    let kit = Kit { s, c };
    kit.s.grant_operator(&kit.c).await;

    let m_give = kit.c.mark();
    kit.s
        .command_feedback(
            &kit.c,
            "recipe give WirePlacer minecraft:stick",
            "commands.recipe.give.success.single[",
            5,
        )
        .await;
    kit.s.tick(2).await;
    let stick_id = decode_book_add_entries(&kit.c.events_since(m_give))
        .into_iter()
        .find(|(_, item, _, _)| item.as_deref() == Some("stick"))
        .expect("stick display id")
        .0;

    // Revoke stick to verify locked recipe rejection on wire.
    kit.s
        .command_feedback(
            &kit.c,
            "recipe take WirePlacer minecraft:stick",
            "commands.recipe.take.success.single[",
            5,
        )
        .await;
    kit.s.tick(2).await;

    kit.give(&[(9, "oak_planks", 2)]).await;
    let tbl = kit.open_table().await;
    kit.c.send(out::place_recipe(tbl.id, stick_id, false));
    kit.s.tick(2).await;
    assert!(
        kit.slot(&tbl, 0).is_empty(),
        "handlePlaceRecipe must ignore locked recipe"
    );

    // Re-award stick, then test mismatched containerId (0 instead of tbl.id).
    kit.s
        .command_feedback(
            &kit.c,
            "recipe give WirePlacer minecraft:stick",
            "commands.recipe.give.success.single[",
            5,
        )
        .await;
    kit.s.tick(2).await;
    kit.c.send(out::place_recipe(0, stick_id, false));
    kit.s.tick(2).await;
    assert!(
        kit.slot(&tbl, 0).is_empty(),
        "handlePlaceRecipe must ignore mismatched containerId"
    );

    // Matching containerId places 2 planks -> 4 sticks.
    kit.c.send(out::place_recipe(tbl.id, stick_id, false));
    kit.s.tick(2).await;
    assert_stack(
        "stick result",
        &kit.slot(&tbl, 0),
        "stick",
        4,
        "valid place_recipe",
    );

    // Take sticks, leaving 0 planks -> PLACE_RECIPE emits ClientboundPlaceGhostRecipePacket (0x40).
    kit.click(&tbl, 0, 0, out::PICKUP, false).await;
    let m_ghost = kit.c.mark();
    kit.c.send(out::place_recipe(tbl.id, stick_id, false));
    kit.s.tick(2).await;
    let ev = kit.c.events_since(m_ghost);
    let ghost = ev
        .iter()
        .find(|e| e.id == cb::PLACE_GHOST_RECIPE)
        .unwrap_or_else(|| panic!("expected PLACE_GHOST_RECIPE:\n{}", fmt_events(&ev)));
    let mut r = Rd::new(&ghost.raw);
    assert_eq!(r.varint().unwrap(), tbl.id);
    let item = decode_recipe_display_item(&mut r).expect("ghost display");
    r.finish().expect("ghost trailing bytes");
    assert_eq!(item.as_deref(), Some("stick"));
    kit.c.assert_healthy();
}

/// VANILLA:
/// - `ServerGamePacketListenerImpl.handleRecipeBookSeenRecipePacket`
///   (`ServerGamePacketListenerImpl.java:584-592`): `removeHighlight(entry.parent().id())`
///   clears `FLAG_HIGHLIGHT (2)` on `ServerRecipeBook`, so subsequent
///   `sendInitialRecipeBook` (`ServerRecipeBook.java:136`) sends `flags & 2 == 0`
///   for the seen recipe while unseen recipes retain `flags & 2 != 0`.
/// - `ServerboundRecipeBookChangeSettingsPacket` (`play_sb::RECIPE_BOOK_CHANGE_SETTINGS = 0x2f`)
///   updates `RecipeBookSettings` (`SMOKER=3`, etc.).
/// EXPECT: After awarding `stick` and `torch` (`flags = 3`), sending
/// `RECIPE_BOOK_SEEN_RECIPE(stick)` clears `FLAG_HIGHLIGHT` on `stick` across
/// save/rejoin while `torch` keeps `FLAG_HIGHLIGHT`. The smoker settings persist.
#[tokio::test(start_paused = true)]
async fn recipe_book_seen_recipe_clears_highlight_across_save_and_rejoin() {
    let dir = TempSaveDir::new("seen");
    let (stick_id, torch_id);
    {
        let (s, save) = Server::start_with_save(Spec::survival(), &dir.0).await;
        s.service.enable_control().expect("enable_control");
        let c = s.join("SeenUser").await;
        let kit = Kit { s, c };
        kit.s.grant_operator(&kit.c).await;

        let m_give = kit.c.mark();
        kit.s
            .command_feedback(
                &kit.c,
                "recipe give SeenUser minecraft:stick",
                "commands.recipe.give.success.single[",
                5,
            )
            .await;
        kit.s
            .command_feedback(
                &kit.c,
                "recipe give SeenUser minecraft:torch",
                "commands.recipe.give.success.single[",
                5,
            )
            .await;
        kit.s.tick(2).await;

        let entries = decode_book_add_entries(&kit.c.events_since(m_give));
        stick_id = entries
            .iter()
            .find(|(_, item, _, _)| item.as_deref() == Some("stick"))
            .expect("stick entry")
            .0;
        torch_id = entries
            .iter()
            .find(|(_, item, _, _)| item.as_deref() == Some("torch"))
            .expect("torch entry")
            .0;

        // Mark stick as seen (highlight cleared), leave torch unseen, toggle SMOKER (3) settings.
        kit.c.send(pkt_recipe_book_seen(stick_id));
        kit.c.send(pkt_recipe_book_change_settings(3, true, true));

        kit.s.tick(2).await;
        kit.c.assert_healthy();

        save.checkpoint(&kit.s.service).await.expect("checkpoint");
        drop(kit);
    }

    let (s2, _save2) = Server::start_with_save(Spec::survival(), &dir.0).await;
    let c2 = s2.join("SeenUser").await;
    let ev = c2.events_since(0);
    let entries = decode_book_add_entries(&ev);

    let stick_flags = entries
        .iter()
        .find(|(id, item, _, _)| *id == stick_id || item.as_deref() == Some("stick"))
        .map(|(_, _, flags, _)| *flags)
        .expect("stick in initial RECIPE_BOOK_ADD on rejoin");
    let torch_flags = entries
        .iter()
        .find(|(id, item, _, _)| *id == torch_id || item.as_deref() == Some("torch"))
        .map(|(_, _, flags, _)| *flags)
        .expect("torch in initial RECIPE_BOOK_ADD on rejoin");

    assert_eq!(
        stick_flags & 2,
        0,
        "seen recipe stick must have FLAG_HIGHLIGHT (2) cleared (flags={stick_flags})"
    );
    assert_ne!(
        torch_flags & 2,
        0,
        "unseen recipe torch must retain FLAG_HIGHLIGHT (2) (flags={torch_flags})"
    );

    let settings_raw = ev
        .iter()
        .rev()
        .find(|e| e.id == cb::RECIPE_BOOK_SETTINGS)
        .expect("RECIPE_BOOK_SETTINGS on rejoin")
        .raw
        .clone();
    let mut r = Rd::new(&settings_raw);
    let _crafting = (r.bool().unwrap(), r.bool().unwrap());
    let _furnace = (r.bool().unwrap(), r.bool().unwrap());
    let _blast = (r.bool().unwrap(), r.bool().unwrap());
    let smoker = (r.bool().unwrap(), r.bool().unwrap());
    r.finish().unwrap();
    assert_eq!(
        smoker,
        (true, true),
        "SMOKER (type=3) settings must persist"
    );
    c2.assert_healthy();
    s2.shutdown().await;
}

/// VANILLA: `ServerGamePacketListenerImpl.handleRenameItem` (lines 826–839)
/// applies `ServerboundRenameItemPacket` only when an `AnvilMenu` is open.
#[tokio::test(start_paused = true)]
async fn rename_item_leaves_crafting_menu_stacks_and_components_unchanged() {
    let kit = Kit::new().await;
    kit.give(&[(9, "oak_log", 1)]).await;
    let table = kit.open_table().await;
    kit.move_stack(&table, table.inv(9), table.cell(0)).await;
    let before = kit
        .resync(&table)
        .await
        .expect("crafting menu before rename");
    assert_stack(
        "crafting result",
        &before.0[0],
        "oak_planks",
        4,
        "rename setup",
    );

    let mark = kit.c.mark();
    kit.c.send(pkt_rename_item("BogusName"));
    kit.s.settle().await;
    kit.s.tick(2).await;
    let after = kit.resync(&table).await.unwrap_or_else(|| {
        panic!(
            "crafting menu must still resync after rename:\n{}",
            fmt_events(&kit.c.events_since(mark))
        )
    });
    assert_eq!(
        after, before,
        "rename must leave every stack and component unchanged"
    );
    kit.c.assert_healthy();
}
