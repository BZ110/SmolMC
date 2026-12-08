//! Container synchronisation contract for window 0: stateId, predicted
//! (hashed) contents, full resync, invalid windows/slots.
//!
//! VANILLA: `server/network/ServerGamePacketListenerImpl.java`
//! `handleContainerClick`:
//! 1. ignore the packet unless `containerMenu.containerId == containerId`;
//! 2. ignore invalid slot indices (`isValidSlotIndex`: -1, -999 or < size);
//! 3. `fullResyncNeeded = stateId != menu.getStateId()`;
//! 4. `suppressRemoteUpdates`, perform the click, store every client
//!    prediction as the remote slot state (`setRemoteSlotUnsafe`) and the
//!    predicted carried item (`setRemoteCarried`), `resumeRemoteUpdates`;
//! 5. `broadcastFullState()` (ContainerSetContent with the cursor) if the
//!    stateId was stale, else `broadcastChanges()` (one ContainerSetSlot per
//!    slot whose remote hash does not match, SetCursorItem if the carried
//!    hash does not match).
//! `ServerPlayer.containerSynchronizer`: SetContent and SetSlot each use
//! `container.incrementStateId()` (`(stateId + 1) & 32767`); SetCursorItem
//! carries no stateId.
//! `ServerPlayer.drop(boolean)` calls `containerMenu.setRemoteSlot(slot,
//! selectedItem)` for the selected slot (the client predicted the Q drop),
//! so no slot update follows a Q drop.
use super::*;

fn container_packets(ev: &[Event]) -> Vec<String> {
    ev.iter()
        .filter_map(|e| match &e.pkt {
            Cb::ContainerContent { window, state, .. } => {
                Some(format!("SetContent w{window} s{state}"))
            }
            Cb::ContainerSlot {
                window,
                state,
                slot,
                item,
            } => Some(format!("SetSlot w{window} s{state} {slot}={}", item.show())),
            Cb::CursorItem { item } => Some(format!("SetCursor {}", item.show())),
            Cb::PlayerInventory { slot, item } => {
                Some(format!("SetPlayerInventory {slot}={}", item.show()))
            }
            _ => None,
        })
        .collect()
}

/// VANILLA: with a matching stateId and correct predictions (slot 36 → empty,
/// carried → 10 stone) every remote slot matches after the click, so
/// `broadcastChanges` sends nothing.
/// EXPECT: no ContainerSetContent/SetSlot/SetCursorItem/SetPlayerInventory
/// within 3 ticks.
/// DETECTS: echoing full inventories after every click (bandwidth, and
/// stateId churn that makes later client clicks look stale).
#[tokio::test(start_paused = true)]
async fn sync_correct_prediction_sends_no_container_packets() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let state = a.st().inventory_state;
    let m = a.mark();
    raw_click(&a, state, 36, 0, PICKUP, &[(36, None)], pred("stone", 10));
    s.tick(3).await;
    let got = container_packets(&a.events_since(m));
    assert!(
        got.is_empty(),
        "vanilla sends no container packets after a correctly predicted click; got {got:?}"
    );
    a.assert_healthy();
}

/// VANILLA: stale stateId → the click is still performed and
/// `broadcastFullState` sends one ContainerSetContent (window 0) whose
/// contents/cursor reflect the click.
/// EXPECT: SetContent arrives; cursor 10 stone, slot 36 empty.
/// DETECTS: rejecting clicks on stateId mismatch, missing resync.
#[tokio::test(start_paused = true)]
async fn sync_stale_state_id_applies_click_and_sends_full_content() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let state = a.st().inventory_state;
    let m = a.mark();
    raw_click(
        &a,
        (state + 100) & 32767,
        36,
        0,
        PICKUP,
        &[(36, None)],
        pred("stone", 10),
    );
    s.tick(3).await;
    let ev = a.events_since(m);
    let full: Vec<_> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::ContainerContent {
                window: 0,
                items,
                carried,
                ..
            } => Some((items[36].clone(), carried.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        full.len(),
        1,
        "exactly one ContainerSetContent after a stale click; got {:?}",
        container_packets(&ev)
    );
    assert!(
        full[0].0.is_empty() && full[0].1.name() == "stone" && full[0].1.count == 10,
        "resync must show the applied click: slot 36 {}, cursor {}",
        full[0].0.show(),
        full[0].1.show()
    );
    a.assert_healthy();
}

/// VANILLA: the full resync's stateId is `incrementStateId()` of the server
/// menu, i.e. the last state the client saw + 1 (no other change happened).
/// EXPECT: SetContent stateId == previous inventory stateId + 1.
/// DETECTS: echoing the client's stale stateId, resetting to 0.
#[tokio::test(start_paused = true)]
async fn sync_full_resync_state_id_is_server_state_plus_one() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let state = a.st().inventory_state;
    let m = a.mark();
    raw_click(
        &a,
        (state + 100) & 32767,
        36,
        0,
        PICKUP,
        &[(36, None)],
        pred("stone", 10),
    );
    s.tick(3).await;
    let ev = a.events_since(m);
    let states: Vec<i32> = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::ContainerContent {
                window: 0, state, ..
            } => Some(*state),
            _ => None,
        })
        .collect();
    assert_eq!(
        states,
        vec![(state + 1) & 32767],
        "resync stateId; container packets {:?}",
        container_packets(&ev)
    );
    a.assert_healthy();
}

/// VANILLA: a wrong prediction for an untouched slot (9 predicted as 77
/// bedrock while it holds 3 dirt) with a matching stateId → only a
/// ContainerSetSlot for slot 9 (true contents), no full SetContent; the
/// correctly predicted slot 36 and cursor are not resent.
/// EXPECT: exactly [SetSlot 9 = 3 dirt].
/// DETECTS: ignoring client predictions, over-broad resyncs.
#[tokio::test(start_paused = true)]
async fn sync_wrong_slot_prediction_corrected_by_single_set_slot() {
    let (s, a) = setup(&[(36, "stone", 10), (9, "dirt", 3)]).await;
    let state = a.st().inventory_state;
    let m = a.mark();
    raw_click(
        &a,
        state,
        36,
        0,
        PICKUP,
        &[(36, None), (9, Some(bogus()))],
        pred("stone", 10),
    );
    s.tick(3).await;
    let ev = a.events_since(m);
    let got = container_packets(&ev);
    let want = vec![format!("SetSlot w0 s{} 9=3xdirt", (state + 1) & 32767)];
    assert_eq!(got, want, "vanilla corrects only the mispredicted slot");
    a.assert_healthy();
}

/// VANILLA: a wrong carried prediction → `synchronizeCarriedToRemote` sends
/// SetCursorItem with the true cursor and no slot packets.
/// EXPECT: exactly [SetCursor 10 stone].
/// DETECTS: cursor desync left uncorrected, full resync instead.
#[tokio::test(start_paused = true)]
async fn sync_wrong_carried_prediction_corrected_by_set_cursor() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let state = a.st().inventory_state;
    let m = a.mark();
    raw_click(&a, state, 36, 0, PICKUP, &[(36, None)], None);
    s.tick(3).await;
    let got = container_packets(&a.events_since(m));
    assert_eq!(
        got,
        vec!["SetCursor 10xstone".to_string()],
        "vanilla corrects only the cursor"
    );
    a.assert_healthy();
}

/// VANILLA: `broadcastChanges` iterates slots in index order and each
/// SetSlot takes `incrementStateId()`: mispredicting slots 9, 10, 11 yields
/// SetSlot 9, 10, 11 with stateIds s+1, s+2, s+3.
/// EXPECT: three SetSlot packets in slot order with consecutive stateIds.
/// DETECTS: stateId reuse, unordered corrections.
#[tokio::test(start_paused = true)]
async fn sync_set_slot_state_ids_increment_per_packet() {
    let (s, a) = setup(&[
        (36, "stone", 10),
        (9, "dirt", 1),
        (10, "dirt", 2),
        (11, "dirt", 3),
    ])
    .await;
    let state = a.st().inventory_state;
    let m = a.mark();
    raw_click(
        &a,
        state,
        36,
        0,
        PICKUP,
        &[
            (36, None),
            (9, Some(bogus())),
            (10, Some(bogus())),
            (11, Some(bogus())),
        ],
        pred("stone", 10),
    );
    s.tick(3).await;
    let got = container_packets(&a.events_since(m));
    let want: Vec<String> = (0..3)
        .map(|i| {
            format!(
                "SetSlot w0 s{} {}={}xdirt",
                (state + 1 + i) & 32767,
                9 + i,
                1 + i
            )
        })
        .collect();
    assert_eq!(got, want, "per-slot corrections");
    a.assert_healthy();
}

/// VANILLA: a click for a window that is not open (`containerMenu.containerId
/// != packet.containerId`) is ignored entirely.
/// EXPECT: inventory unchanged (verified by a later window-0 probe click on
/// slot -1), no disconnect.
/// DETECTS: acting on clicks for closed/unknown windows.
#[tokio::test(start_paused = true)]
async fn sync_click_for_other_window_is_ignored() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    click_window(&s, &a, 7, 36, 0, PICKUP).await;
    click(&s, &a, -1, 0, PICKUP).await;
    assert_inv(&a, &[(36, "stone", 10)], None, "click for window 7");
    a.assert_healthy();
}

/// VANILLA: slot 46 is not a valid InventoryMenu index (46 slots) → the
/// packet is ignored (debug log only), no state change, no disconnect.
/// EXPECT: unchanged.
/// DETECTS: out-of-range slots crashing or disconnecting.
#[tokio::test(start_paused = true)]
async fn sync_click_slot_46_is_ignored() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    click(&s, &a, 46, 0, PICKUP).await;
    click(&s, &a, -1, 0, PICKUP).await;
    assert_inv(&a, &[(36, "stone", 10)], None, "click slot 46");
    a.assert_healthy();
}

/// VANILLA: same for a far out-of-range slot (32767).
/// EXPECT: unchanged, connection alive.
/// DETECTS: unchecked indexing.
#[tokio::test(start_paused = true)]
async fn sync_click_slot_32767_is_ignored() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    click(&s, &a, 32767, 0, PICKUP).await;
    click(&s, &a, -1, 0, PICKUP).await;
    assert_inv(&a, &[(36, "stone", 10)], None, "click slot 32767");
    a.assert_healthy();
}

/// VANILLA: an invalid slot is rejected before the stateId check, so not
/// even a resync is sent for an invalid-slot click with a stale stateId.
/// EXPECT: no container packets within 3 ticks.
/// DETECTS: invalid clicks triggering resync traffic.
#[tokio::test(start_paused = true)]
async fn sync_invalid_slot_sends_nothing() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let state = a.st().inventory_state;
    let m = a.mark();
    raw_click(&a, (state + 5) & 32767, 50, 0, PICKUP, &[], None);
    s.tick(3).await;
    let got = container_packets(&a.events_since(m));
    assert!(
        got.is_empty(),
        "vanilla ignores invalid slots silently; got {got:?}"
    );
    a.assert_healthy();
}

/// VANILLA: `ServerPlayer.drop(false)` sets the remote slot to the new
/// selected item, so the client's own prediction stands and no container
/// packet follows a Q drop.
/// EXPECT: no ContainerSetContent/SetSlot/SetPlayerInventory in 3 ticks.
/// DETECTS: full inventory pushes after every drop.
#[tokio::test(start_paused = true)]
async fn sync_drop_item_sends_no_inventory_packets() {
    let (s, a) = setup(&[(36, "stone", 10)]).await;
    let m = a.mark();
    a.send(action(act::DROP_ITEM));
    s.tick(3).await;
    let got: Vec<String> = container_packets(&a.events_since(m))
        .into_iter()
        .filter(|p| !p.starts_with("SetCursor"))
        .collect();
    assert!(
        got.is_empty(),
        "vanilla sends no slot update after a Q drop; got {got:?}"
    );
    a.assert_healthy();
}

/// VANILLA: a pickup changes the inventory server-side; the next
/// `broadcastChanges` (ServerPlayer.tick) sends ContainerSetSlot for the
/// changed slot only (window 0, slot 36 for an empty inventory).
/// EXPECT: a ContainerSetSlot w0 slot 36 with 1 oak_sapling, and no
/// ContainerSetContent.
/// DETECTS: full inventory pushes on pickup.
#[tokio::test(start_paused = true)]
async fn sync_pickup_sends_single_set_slot() {
    let (s, a) = setup(&[]).await;
    let feet = [0, 64, 0];
    a.move_to([0.5, 64.0, 0.5], true);
    s.fixture_block(feet, "oak_sapling", &[]).await;
    s.tick(1).await;
    let m = a.mark();
    a.send(out::player_action(act::START_DESTROY_BLOCK, feet, 1, 1));
    s.until(&a, 40, "pickup of the sapling", |st| {
        st.events[m..]
            .iter()
            .any(|e| matches!(e.pkt, Cb::TakeItem { .. }))
    })
    .await;
    s.tick(2).await;
    let got = container_packets(&a.events_since(m));
    let state_ok = got
        .iter()
        .any(|p| p.starts_with("SetSlot w0") && p.ends_with(" 36=1xoak_sapling"));
    assert!(
        state_ok && !got.iter().any(|p| p.starts_with("SetContent")),
        "vanilla: one SetSlot for slot 36; got {got:?}"
    );
    a.assert_healthy();
}
