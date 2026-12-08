//! Hotbar selection, Q / Ctrl+Q drops, offhand swap, equipment broadcast,
//! creative-only inventory actions.
//!
//! VANILLA:
//! - `ServerGamePacketListenerImpl.handleSetCarriedItem`: accepts 0..8
//!   (`Inventory.getSelectionSize()` = 9), otherwise logs a warning and
//!   ignores the packet; no reply packet.
//! - `handlePlayerAction` DROP_ITEM → `ServerPlayer.drop(false)`, DROP_ALL_ITEMS
//!   → `drop(true)`: `Inventory.removeFromSelected(all)` (1 or the whole
//!   selected stack; EMPTY if the slot is empty → `LivingEntity.drop` returns
//!   null for an empty stack).
//! - SWAP_ITEM_WITH_OFFHAND: exchanges `getItemInHand(OFF_HAND)` and
//!   `MAIN_HAND` (not for spectators).
//! - `LivingEntity.detectEquipmentUpdates`/`handleEquipmentChanges`: changed
//!   equipment slots are sent with `sendToTrackingPlayers` (others only) as
//!   ClientboundSetEquipmentPacket; slot byte = `EquipmentSlot.ordinal()`
//!   (MAINHAND 0, OFFHAND 1, FEET 2, LEGS 3, CHEST 4, HEAD 5).
//! - `handleSetCreativeModeSlot`: only with `hasInfiniteMaterials()`;
//!   valid slots 1..45; slot < 0 drops.
//! - `doClick` CLONE: only with `hasInfiniteMaterials()` and an empty cursor:
//!   cursor = `slot.safeClone` = copy with max stack size.
use super::*;

/// Probe click (slot -1 is a valid no-op) to refresh the client model.
async fn refresh(s: &Server, a: &Client) {
    click(s, a, -1, 0, PICKUP).await;
}
fn equipment_for(ev: &[Event], entity: i32) -> Vec<Vec<(u8, String, i32)>> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::Equipment { id, slots } if *id == entity => Some(
                slots
                    .iter()
                    .map(|(k, s)| (*k, s.name().to_string(), s.count))
                    .collect(),
            ),
            _ => None,
        })
        .collect()
}
fn spawned_items(ev: &[Event]) -> Vec<(String, i32)> {
    item_spawns(ev)
        .iter()
        .map(|sp| {
            ev.iter()
                .find_map(|e| match &e.pkt {
                    Cb::EntityData { id, values } if *id == sp.1 => {
                        values.iter().find_map(|(k, v)| match v {
                            MetaValue::Stack(s) if *k == ITEM_DATA_INDEX => {
                                Some((s.name().to_string(), s.count))
                            }
                            _ => None,
                        })
                    }
                    _ => None,
                })
                .unwrap_or(("<no DATA_ITEM>".into(), 0))
        })
        .collect()
}

// ---- drop actions -----------------------------------------------------------

/// VANILLA: DROP_ITEM removes exactly one item from the selected slot
/// (selected 0 = menu 36) and spawns it.
/// EXPECT: 36 = 9; one spawned entity with 1 stone.
/// DETECTS: dropping the stack, dropping from the wrong slot.
#[tokio::test(start_paused = true)]
async fn drop_item_drops_one_from_selected_slot() {
    let (s, a) = setup(&[(36, "stone", 10), (37, "dirt", 5)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(
        &a,
        &[(36, "stone", 9), (37, "dirt", 5)],
        None,
        "after DROP_ITEM",
    );
    assert_eq!(
        spawned_items(&a.events_since(m)),
        vec![("stone".to_string(), 1)]
    );
    a.assert_healthy();
}
/// VANILLA: DROP_ALL_ITEMS drops the whole selected stack as one entity.
/// EXPECT: 36 empty; one entity with 10 stone.
/// DETECTS: dropping one, dropping many entities.
#[tokio::test(start_paused = true)]
async fn drop_all_items_drops_whole_selected_stack() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ALL_ITEMS));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(&a, &[], None, "after DROP_ALL_ITEMS");
    assert_eq!(
        spawned_items(&a.events_since(m)),
        vec![("stone".to_string(), 10)]
    );
    a.assert_healthy();
}
/// VANILLA: DROP_ITEM of a 1-item stack (sword) empties the slot.
/// EXPECT: 36 empty; sword entity.
/// DETECTS: unstackables not droppable.
#[tokio::test(start_paused = true)]
async fn drop_item_of_sword_empties_slot() {
    let (s, a) = setup(&[(36, "diamond_sword", 1)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(&a, &[], None, "after dropping the sword");
    assert_eq!(
        spawned_items(&a.events_since(m)),
        vec![("diamond_sword".to_string(), 1)]
    );
    a.assert_healthy();
}
/// VANILLA: dropping from an empty selected slot: `removeFromSelected`
/// returns EMPTY → `drop(EMPTY)` returns null; no entity.
/// EXPECT: no AddEntity; other slots unchanged.
/// DETECTS: empty item entities, dropping from other slots.
#[tokio::test(start_paused = true)]
async fn drop_item_from_empty_selected_slot_spawns_nothing() {
    let (s, a) = setup(&[(37, "stone", 10)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    a.send(action(act::DROP_ALL_ITEMS));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(
        &a,
        &[(37, "stone", 10)],
        None,
        "after dropping from an empty slot",
    );
    assert!(
        item_spawns(&a.events_since(m)).is_empty(),
        "no item entity expected"
    );
    a.assert_healthy();
}
/// VANILLA: ten DROP_ITEM actions drop ten single items; the slot empties.
/// EXPECT: 10 spawns of 1 stone; slot 36 empty.
/// DETECTS: throttled or coalesced drops.
#[tokio::test(start_paused = true)]
async fn drop_item_ten_times_empties_ten_stack() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    for _ in 0..10 {
        a.send(action(act::DROP_ITEM));
        s.tick(1).await;
    }
    s.tick(2).await;
    refresh(&s, &a).await;
    assert_inv(&a, &[], None, "after ten drops");
    assert_eq!(
        spawned_items(&a.events_since(m)),
        vec![("stone".to_string(), 1); 10]
    );
    a.assert_healthy();
}

// ---- hotbar selection ---------------------------------------------------------

/// VANILLA: SetCarriedItem(3) selects Inventory 3 = menu 39; a following
/// DROP_ITEM drops from it.
/// EXPECT: 39 = 4 dirt; one dirt dropped.
/// DETECTS: selection not applied server-side.
#[tokio::test(start_paused = true)]
async fn select_slot_3_then_drop_uses_slot_39() {
    let (s, a) = setup(&[(36, "stone", 10), (39, "dirt", 5)]).await;
    a.send(out::set_carried_item(3));
    s.tick(1).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(
        &a,
        &[(36, "stone", 10), (39, "dirt", 4)],
        None,
        "drop after selecting 3",
    );
    assert_eq!(
        spawned_items(&a.events_since(m)),
        vec![("dirt".to_string(), 1)]
    );
    a.assert_healthy();
}
/// VANILLA: slot 8 is the last valid selection (menu 44).
/// EXPECT: drop comes from 44.
/// DETECTS: off-by-one upper bound.
#[tokio::test(start_paused = true)]
async fn select_slot_8_then_drop_uses_slot_44() {
    let (s, a) = setup(&[(36, "stone", 10), (44, "dirt", 5)]).await;
    a.send(out::set_carried_item(8));
    s.tick(1).await;
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(
        &a,
        &[(36, "stone", 10), (44, "dirt", 4)],
        None,
        "drop after selecting 8",
    );
    a.assert_healthy();
}
/// VANILLA: SetCarriedItem(9) is out of range → ignored; selection stays 2.
/// EXPECT: drop still comes from menu 38; connection stays open.
/// DETECTS: selecting main slot 9, wrap-around, disconnects.
#[tokio::test(start_paused = true)]
async fn select_slot_9_is_ignored() {
    let (s, a) = setup(&[(38, "dirt", 5), (9, "stone", 10), (36, "stone", 3)]).await;
    a.send(out::set_carried_item(2));
    s.tick(1).await;
    a.send(out::set_carried_item(9));
    s.tick(1).await;
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(
        &a,
        &[(38, "dirt", 4), (9, "stone", 10), (36, "stone", 3)],
        None,
        "drop after invalid selection 9",
    );
    a.assert_healthy();
}
/// VANILLA: SetCarriedItem(-1) → ignored.
/// EXPECT: selection stays 1 (menu 37).
/// DETECTS: negative index handling.
#[tokio::test(start_paused = true)]
async fn select_negative_slot_is_ignored() {
    let (s, a) = setup(&[(37, "dirt", 5), (36, "stone", 3)]).await;
    a.send(out::set_carried_item(1));
    s.tick(1).await;
    a.send(out::set_carried_item(-1));
    s.tick(1).await;
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(
        &a,
        &[(37, "dirt", 4), (36, "stone", 3)],
        None,
        "drop after invalid selection -1",
    );
    a.assert_healthy();
}
/// VANILLA: `handleSetCarriedItem` sends no packet back (no
/// ClientboundSetHeldSlot echo).
/// EXPECT: no SetHeldSlot within 3 ticks of selecting slot 4.
/// DETECTS: server echoing the selection (fights client prediction).
#[tokio::test(start_paused = true)]
async fn select_slot_is_not_echoed() {
    let (s, a) = setup(&[]).await;
    let m = a.mark();
    a.send(out::set_carried_item(4));
    s.tick(3).await;
    let echoes: Vec<i32> = a
        .events_since(m)
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::HeldSlot { slot } => Some(slot),
            _ => None,
        })
        .collect();
    assert!(echoes.is_empty(), "unexpected SetHeldSlot {echoes:?}");
    a.assert_healthy();
}

// ---- offhand swap -------------------------------------------------------------

async fn offhand_case(init: &[Slot3], select: Option<i16>, expected: &[Slot3], ctx: &str) {
    let (s, a) = setup(init).await;
    if let Some(sel) = select {
        a.send(out::set_carried_item(sel));
        s.tick(1).await;
    }
    a.send(action(act::SWAP_ITEM_WITH_OFFHAND));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(&a, expected, None, ctx);
    a.assert_healthy();
}
/// VANILLA: SWAP_ITEM_WITH_OFFHAND moves the main-hand stack to the empty offhand.
/// EXPECT: 45 = 10 stone, 36 empty.
/// DETECTS: F-key swap missing.
#[tokio::test(start_paused = true)]
async fn offhand_swap_moves_main_to_empty_offhand() {
    offhand_case(
        &[(36, "stone", 10)],
        None,
        &[(45, "stone", 10)],
        "swap to empty offhand",
    )
    .await;
}
/// VANILLA: both hands filled → exchange.
/// EXPECT: 36 dirt, 45 stone.
/// DETECTS: one-way swaps, merges.
#[tokio::test(start_paused = true)]
async fn offhand_swap_exchanges_both_hands() {
    offhand_case(
        &[(36, "stone", 10), (45, "dirt", 3)],
        None,
        &[(36, "dirt", 3), (45, "stone", 10)],
        "swap both hands",
    )
    .await;
}
/// VANILLA: empty main hand, filled offhand → offhand item to main hand.
/// EXPECT: 36 dirt, 45 empty.
/// DETECTS: swap refusing an empty main hand.
#[tokio::test(start_paused = true)]
async fn offhand_swap_moves_offhand_to_empty_main() {
    offhand_case(
        &[(45, "dirt", 3)],
        None,
        &[(36, "dirt", 3)],
        "swap from offhand",
    )
    .await;
}
/// VANILLA: the main hand is the selected slot: with slot 4 selected the
/// swap uses menu 40.
/// EXPECT: 40 dirt, 45 stone; 36 untouched.
/// DETECTS: swap always using hotbar slot 0.
#[tokio::test(start_paused = true)]
async fn offhand_swap_uses_selected_slot() {
    offhand_case(
        &[(36, "iron_ingot", 1), (40, "stone", 10), (45, "dirt", 3)],
        Some(4),
        &[(36, "iron_ingot", 1), (40, "dirt", 3), (45, "stone", 10)],
        "swap with slot 4 selected",
    )
    .await;
}
/// VANILLA: same items are exchanged, not merged.
/// EXPECT: 36 = 5, 45 = 10.
/// DETECTS: merging on swap.
#[tokio::test(start_paused = true)]
async fn offhand_swap_same_items_exchange() {
    offhand_case(
        &[(36, "stone", 10), (45, "stone", 5)],
        None,
        &[(36, "stone", 5), (45, "stone", 10)],
        "swap same items",
    )
    .await;
}
/// VANILLA: swapping twice restores the original layout.
/// EXPECT: unchanged after two swaps.
/// DETECTS: lossy swap.
#[tokio::test(start_paused = true)]
async fn offhand_swap_twice_restores() {
    let (s, a) = setup(&[(36, "stone", 10), (45, "diamond_sword", 1)]).await;
    a.send(action(act::SWAP_ITEM_WITH_OFFHAND));
    s.tick(2).await;
    a.send(action(act::SWAP_ITEM_WITH_OFFHAND));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(
        &a,
        &[(36, "stone", 10), (45, "diamond_sword", 1)],
        None,
        "double swap",
    );
    a.assert_healthy();
}

// ---- equipment broadcast --------------------------------------------------------

async fn two_players(slots: &[Slot3]) -> (Server, Client, Client) {
    let (s, a) = setup(slots).await;
    let b = s.join("Bob").await;
    let p = b.position();
    b.move_to(p, true);
    s.tick(5).await;
    (s, a, b)
}
/// VANILLA: selecting a hotbar slot holding stone changes Alice's MAINHAND;
/// trackers (Bob) receive SetEquipment with slot MAINHAND (0) = stone.
/// EXPECT: Bob gets a SetEquipment for Alice containing (0, stone x10).
/// DETECTS: held items invisible to other players.
#[tokio::test(start_paused = true)]
async fn equipment_selection_change_broadcast_to_tracker() {
    let (s, a, b) = two_players(&[(37, "stone", 10)]).await;
    let m = b.mark();
    a.send(out::set_carried_item(1));
    s.tick(3).await;
    let eq = equipment_for(&b.events_since(m), a.entity());
    assert!(
        eq.iter().any(|v| v.contains(&(0, "stone".into(), 10))),
        "Bob's SetEquipment for Alice: {eq:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}
/// VANILLA: only changed slots are included (`collectEquipmentChanges`):
/// a selection change affects MAINHAND only.
/// EXPECT: no OFFHAND/armor entries in Bob's SetEquipment after the change.
/// DETECTS: full-equipment rebroadcasts.
#[tokio::test(start_paused = true)]
async fn equipment_selection_change_sends_only_mainhand() {
    let (s, a, b) = two_players(&[(37, "stone", 10), (45, "dirt", 1)]).await;
    let m = b.mark();
    a.send(out::set_carried_item(1));
    s.tick(3).await;
    let eq = equipment_for(&b.events_since(m), a.entity());
    assert!(
        !eq.is_empty() && eq.iter().all(|v| v.iter().all(|e| e.0 == 0)),
        "expected MAINHAND-only updates, got {eq:?}"
    );
    a.assert_healthy();
}
/// VANILLA: `sendToTrackingPlayers` excludes the entity itself: Alice does
/// not receive SetEquipment about her own entity.
/// EXPECT: no SetEquipment for Alice's ID in Alice's stream.
/// DETECTS: self-equipment packets.
#[tokio::test(start_paused = true)]
async fn equipment_not_sent_to_self() {
    let (s, a, _b) = two_players(&[(37, "stone", 10)]).await;
    let m = a.mark();
    a.send(out::set_carried_item(1));
    s.tick(3).await;
    let eq = equipment_for(&a.events_since(m), a.entity());
    assert!(eq.is_empty(), "self SetEquipment: {eq:?}");
    a.assert_healthy();
}
/// VANILLA: `LivingEntity.handleHandSwap` (`LivingEntity.java:3166-3178`) sends
/// `EntityEvent.SWAP_HANDS` (`55`) and removes `MAINHAND`/`OFFHAND` from `SetEquipment`,
/// whereas editing offhand directly via inventory slot 45 broadcasts `SetEquipment` (slot 1).
/// EXPECT: `SWAP_ITEM_WITH_OFFHAND` emits `EntityEvent(55)` without `SetEquipment`, and
/// clicking a stone stack into offhand slot 45 broadcasts `SetEquipment` `(1, stone x3)`.
/// DETECTS: offhand changes or hand-swap event omitted/misencoded.
#[tokio::test(start_paused = true)]
async fn equipment_offhand_swap_and_offhand_slot_broadcast() {
    let (s, a, b) = two_players(&[(36, "stone", 10), (45, "dirt", 3), (9, "cobblestone", 4)]).await;
    let m = b.mark();
    a.send(action(act::SWAP_ITEM_WITH_OFFHAND));
    s.tick(3).await;
    let swap_events = b.events_since(m);
    assert!(
        swap_events.iter().any(|e| matches!(
            e.pkt,
            crate::vanilla_likeness::harness::packets::Cb::EntityEvent { id, event: 55 } if id == a.entity()
        )),
        "expected EntityEvent.SWAP_HANDS (55) for Alice:\n{}",
        crate::vanilla_likeness::harness::fmt_events(&swap_events)
    );
    let m2 = b.mark();
    click(
        &s,
        &a,
        9,
        0,
        crate::vanilla_likeness::harness::packets::out::PICKUP,
    )
    .await;
    click(
        &s,
        &a,
        45,
        0,
        crate::vanilla_likeness::harness::packets::out::PICKUP,
    )
    .await;
    s.tick(2).await;
    let all: Vec<(u8, String, i32)> = equipment_for(&b.events_since(m2), a.entity())
        .into_iter()
        .flatten()
        .collect();
    assert!(
        all.contains(&(1, "cobblestone".into(), 4)),
        "Bob's SetEquipment OFFHAND entries for Alice: {all:?}"
    );
    b.assert_healthy();
}
/// VANILLA: equipping a helmet by click changes HEAD (ordinal 5).
/// EXPECT: Bob sees (5, iron_helmet x1) for Alice.
/// DETECTS: armor changes not broadcast, wrong slot ordinal.
#[tokio::test(start_paused = true)]
async fn equipment_helmet_click_broadcasts_head() {
    let (s, a, b) = two_players(&[(9, "iron_helmet", 1)]).await;
    let m = b.mark();
    click(&s, &a, 9, 0, QUICK_MOVE).await;
    s.tick(2).await;
    let all: Vec<(u8, String, i32)> = equipment_for(&b.events_since(m), a.entity())
        .into_iter()
        .flatten()
        .collect();
    assert!(
        all.contains(&(5, "iron_helmet".into(), 1)),
        "Bob's SetEquipment entries for Alice: {all:?}"
    );
    b.assert_healthy();
}
/// VANILLA: dropping the last held item changes MAINHAND to empty.
/// EXPECT: Bob sees (0, empty) for Alice after DROP_ALL_ITEMS.
/// DETECTS: stale held item shown to others.
#[tokio::test(start_paused = true)]
async fn equipment_drop_all_broadcasts_empty_mainhand() {
    let (s, a, b) = two_players(&[(36, "stone", 10)]).await;
    s.tick(2).await;
    let m = b.mark();
    a.send(action(act::DROP_ALL_ITEMS));
    s.tick(3).await;
    let all: Vec<(u8, String, i32)> = equipment_for(&b.events_since(m), a.entity())
        .into_iter()
        .flatten()
        .collect();
    assert!(
        all.contains(&(0, "air".into(), 0)),
        "Bob's SetEquipment entries for Alice: {all:?}"
    );
    b.assert_healthy();
}
/// VANILLA: `LivingEntity.drop` calls `swing(MAIN_HAND, ..., prediction !=
/// PREDICTED)`; a Q drop is PREDICTED → `sendToTrackingPlayers` only:
/// Bob receives ClientboundSwingAnimation for Alice.
/// EXPECT: a SwingAnimation packet with Alice's entity ID in Bob's stream.
/// DETECTS: missing drop arm swing for observers.
#[tokio::test(start_paused = true)]
async fn drop_swings_arm_for_trackers() {
    let (s, a, b) = two_players(&[(36, "stone", 10)]).await;
    let m = b.mark();
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    let swings: Vec<i32> = b.events_since(m).iter().filter_map(swing_entity).collect();
    assert!(
        swings.contains(&a.entity()),
        "SwingAnimation entity IDs seen by Bob: {swings:?}"
    );
    b.assert_healthy();
}
/// VANILLA: same call with `sendToSwingingEntity = false` → the dropper
/// does not receive its own swing (its client already animated).
/// EXPECT: the drop happens (an item entity is added and slot 36 goes from
///   10 to 9 stone), Bob receives Alice's SwingAnimation, and Alice's own
///   stream has no SwingAnimation for Alice.
/// DETECTS: double animation for the dropper.
/// CORRECTION 2026-12-06 (authorized change to an approved contract, Awaiting validation):
///   the only assertion was negative, so the test also passed if the drop or the
///   swing never happened. The self-exclusion requirement is unchanged;
///   positive evidence of the drop and of the broadcast swing is now required.
///   Also calls `refresh(&s, &a)` before checking slot 36 because vanilla
///   `ServerPlayer.drop` (line 2262) updates `remoteSlots` without pushing a
///   slot packet back to the predicting client (confirmed on stock 26.3).
#[tokio::test(start_paused = true)]
async fn drop_does_not_swing_for_self() {
    let (s, a, b) = two_players(&[(36, "stone", 10)]).await;
    let m = a.mark();
    let mb = b.mark();
    a.send(action(act::DROP_ITEM));
    await_item_spawn(&s, &a, m, 5, "dropped stone item entity").await;
    s.tick(3).await;
    refresh(&s, &a).await;
    let slot36 = a.st().inventory[36].clone();
    assert_eq!(
        (slot36.name(), slot36.count),
        ("stone", 9),
        "precondition: one stone dropped from slot 36"
    );
    let seen_by_bob: Vec<i32> = b.events_since(mb).iter().filter_map(swing_entity).collect();
    assert!(
        seen_by_bob.contains(&a.entity()),
        "precondition: Bob must see Alice's swing: {seen_by_bob:?}"
    );
    let swings: Vec<i32> = a.events_since(m).iter().filter_map(swing_entity).collect();
    assert!(
        !swings.contains(&a.entity()),
        "self swing packets: {swings:?}"
    );
    a.assert_healthy();
    b.assert_healthy();
}

// ---- creative-only actions ------------------------------------------------------

/// VANILLA: SetCreativeModeSlot requires `hasInfiniteMaterials()`; ignored in survival.
/// EXPECT: slot 36 stays empty.
/// DETECTS: survival players spawning items.
#[tokio::test(start_paused = true)]
async fn creative_set_slot_ignored_in_survival() {
    let (s, a) = setup(&[]).await;
    a.send(creative_slot(36, "diamond_sword", 1));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(&a, &[], None, "creative slot in survival");
    a.assert_healthy();
}
/// VANILLA: creative drop (slot < 0) is also gated → no entity in survival.
/// EXPECT: no item entity.
/// DETECTS: survival item spawning by creative drop.
#[tokio::test(start_paused = true)]
async fn creative_drop_ignored_in_survival() {
    let (s, a) = setup(&[]).await;
    let m = a.mark();
    a.send(creative_slot(-1, "stone", 64));
    s.tick(3).await;
    assert!(
        item_spawns(&a.events_since(m)).is_empty(),
        "item spawned by survival creative drop:\n{}",
        brief(&a.events_since(m))
    );
    a.assert_healthy();
}
/// VANILLA: in creative, slot 36 (valid 1..45) is set.
/// EXPECT: slot 36 = 64 stone.
/// DETECTS: creative inventory not working (positive control for the survival case).
#[tokio::test(start_paused = true)]
async fn creative_set_slot_works_in_creative() {
    let (s, a) = setup(&[]).await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    a.send(creative_slot(36, "stone", 64));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(&a, &[(36, "stone", 64)], None, "creative set slot");
    a.assert_healthy();
}
/// VANILLA: slot 0 (crafting result) is outside the valid 1..45 range →
/// not set; the slot number is >= 0 so it is not a drop either.
/// EXPECT: inventory empty, no item entity.
/// DETECTS: writing into the crafting output.
#[tokio::test(start_paused = true)]
async fn creative_set_slot_0_rejected() {
    let (s, a) = setup(&[]).await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(creative_slot(0, "stone", 64));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(&a, &[], None, "creative set slot 0");
    assert!(
        item_spawns(&a.events_since(m)).is_empty(),
        "no drop expected"
    );
    a.assert_healthy();
}
/// VANILLA: count above the item max (`validData` false) → rejected.
/// EXPECT: slot 36 stays empty for 17 ender pearls (max 16).
/// DETECTS: oversized stacks via creative packets.
#[tokio::test(start_paused = true)]
async fn creative_set_slot_oversized_stack_rejected() {
    let (s, a) = setup(&[]).await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    a.send(creative_slot(36, "ender_pearl", 17));
    s.tick(3).await;
    refresh(&s, &a).await;
    assert_inv(&a, &[], None, "creative set slot with 17 pearls");
    a.assert_healthy();
}
/// VANILLA: CLONE without infinite materials does nothing.
/// EXPECT: cursor empty, slot unchanged.
/// DETECTS: survival duplication by middle click.
#[tokio::test(start_paused = true)]
async fn clone_does_nothing_in_survival() {
    run_clicks(
        &[(36, "stone", 5)],
        &[(36, 2, CLONE)],
        &[(36, "stone", 5)],
        None,
        "CLONE in survival",
    )
    .await;
}
/// VANILLA: CLONE in creative with an empty cursor: cursor = slot item with
/// count = max stack size (64), slot unchanged.
/// EXPECT: cursor 64 stone, slot 36 = 5.
/// DETECTS: clone copying the slot count, removing from the slot.
#[tokio::test(start_paused = true)]
async fn clone_in_creative_gives_full_stack() {
    let (s, a) = setup(&[(36, "stone", 5)]).await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    click(&s, &a, 36, 2, CLONE).await;
    assert_inv(
        &a,
        &[(36, "stone", 5)],
        Some(("stone", 64)),
        "CLONE in creative",
    );
    a.assert_healthy();
}
/// VANILLA: CLONE in creative needs an empty cursor; with a cursor nothing happens.
/// EXPECT: cursor keeps 3 dirt.
/// DETECTS: clone replacing the cursor.
#[tokio::test(start_paused = true)]
async fn clone_in_creative_with_cursor_does_nothing() {
    let (s, a) = setup(&[(36, "stone", 5), (9, "dirt", 3)]).await;
    s.fixture_game_mode(&a, 1).await;
    s.tick(1).await;
    click(&s, &a, 9, 0, PICKUP).await;
    click(&s, &a, 36, 2, CLONE).await;
    assert_inv(
        &a,
        &[(36, "stone", 5)],
        Some(("dirt", 3)),
        "CLONE with cursor",
    );
    a.assert_healthy();
}
