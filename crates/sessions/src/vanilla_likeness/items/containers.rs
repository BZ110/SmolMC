use crate::vanilla_likeness::harness::packets::out;
use crate::vanilla_likeness::harness::{Client, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla;

const CHEST: [i32; 3] = [2, 64, 0];

async fn open_chest(server: &Server, client: &Client, sequence: i32) {
    client.send(out::use_item_on(
        0,
        CHEST,
        4,
        [0.0, 0.5, 0.5],
        false,
        sequence,
    ));
    server
        .until(
            client,
            8,
            "single chest menu with 27 chest and 36 inventory slots",
            |state| {
                state
                    .window
                    .is_some_and(|(_, menu)| menu == vanilla::menu("generic_9x3"))
                    && state.window_items.len() == 63
            },
        )
        .await;
}

fn click_chest(client: &Client, slot: i16) {
    let (window, state) = {
        let model = client.st();
        (model.window.expect("chest window").0, model.window_state)
    };
    // Leave local predictions empty so the assertions observe authoritative
    // changes. The vanilla click handler applies the action, then reconciles
    // its remote slot/cache view with the client's predictions.
    client.send(out::container_click(
        window,
        state,
        slot,
        0,
        out::PICKUP,
        &[],
        None,
    ));
}

async fn two_open_chest() -> (Server, Client, Client) {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("Depositor").await;
    let b = server.join("OtherViewer").await;
    server
        .fixture_inventory(&a, &[(36, "chest", 1), (9, "stone", 5)])
        .await;
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    server
        .until(&a, 8, "placed single chest", |state| {
            state
                .block(CHEST)
                .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
        })
        .await;
    open_chest(&server, &a, 2).await;
    open_chest(&server, &b, 1).await;
    (server, a, b)
}

async fn deposit(server: &Server, client: &Client) {
    // ChestMenu adds 27 chest slots before the standard inventory. The
    // first main-inventory slot is therefore chest-menu slot 27.
    click_chest(client, 27);
    server.settle().await;
    server.tick(1).await;
    assert_eq!(
        client.st().cursor.count,
        5,
        "depositor has five stone on the cursor"
    );
    click_chest(client, 0);
    server.settle().await;
    server.tick(2).await;
}

/// VANILLA: `ChestBlockEntity.createMenu` passes the same Container to
/// each `ChestMenu`. `AbstractContainerMenu.doClick` writes the shared slot,
/// `ServerPlayer.tick` calls each open menu's `broadcastChanges`.
/// EXPECT: viewer B sees A's five stone in slot 0 while B's cursor stays
/// empty. Both menus stay open and match the single server container.
/// DETECTS: per-player chest copies, missing peer sync and cross-player cursor leaks.
#[tokio::test(start_paused = true)]
async fn chest_deposit_replicates_to_other_open_menu() {
    let (server, a, b) = two_open_chest().await;
    let mark = b.mark();
    deposit(&server, &a).await;
    for client in [&a, &b] {
        let model = client.st();
        assert!(
            model.window.is_some(),
            "chest still open for {}",
            model.name
        );
        let slot = &model.window_items[0];
        assert_eq!(
            (slot.name(), slot.count),
            ("stone", 5),
            "shared slot in {}'s menu",
            model.name
        );
        assert!(
            model.cursor.is_empty(),
            "unexpected carried stack for {}",
            model.name
        );
    }
    assert!(
        !b.events_since(mark).is_empty(),
        "other viewer did not receive updates"
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ServerGamePacketListenerImpl.handleContainerClick` runs menu
/// mutations on the same level thread and always uses its current contents.
/// `ChestMenu` slots share the same underlying Container. On receiving two
/// left clicks on the same populated slot with empty cursors, the first
/// takes the stack and the second sees the now-empty slot.
/// EXPECT: after simultaneous requests, exactly one cursor has five stone
/// and each menu sees an empty slot. The TCP session order is immaterial.
/// DETECTS: duplication, item loss and stale inventory views after a race.
#[tokio::test(start_paused = true)]
async fn contested_chest_pickup_has_one_winner_and_no_lost_items() {
    let (server, a, b) = two_open_chest().await;
    deposit(&server, &a).await;
    let marks = (a.mark(), b.mark());
    for client in [&a, &b] {
        let model = client.st();
        assert_eq!(
            model.window_items[0].count, 5,
            "both viewers saw the same stock before contention"
        );
        assert!(model.cursor.is_empty());
    }
    click_chest(&a, 0);
    click_chest(&b, 0);
    server.settle().await;
    server.tick(3).await;
    let mut cursor_counts = [&a, &b].map(|client| {
        let model = client.st();
        assert!(
            model.window.is_some() && model.window_items[0].is_empty(),
            "shared slot should be empty for {}",
            model.name
        );
        if !model.cursor.is_empty() {
            assert_eq!(model.cursor.name(), "stone");
        }
        model.cursor.count
    });
    cursor_counts.sort_unstable();
    assert_eq!(
        cursor_counts,
        [0, 5],
        "contested click results\nA:\n{}\nB:\n{}",
        fmt_events(&a.events_since(marks.0)),
        fmt_events(&b.events_since(marks.1))
    );
    a.assert_healthy();
    b.assert_healthy();
}

/// VANILLA: `ChestBlock.getStateForPlacement` connects an adjacent chest along
/// the perpendicular axis (`type=left`/`type=right`), and
/// `ChestBlock.MENU_PROVIDER_COMBINER.acceptDouble` opens `ChestMenu.sixRows`
/// (`MenuType.GENERIC_9x6`, 54 container slots + 36 player inventory slots = 90)
/// sharing both halves across slots `0..54`.
/// EXPECT: placing two adjacent chests connects them into left/right halves,
/// opening one gives `generic_9x6` with 90 slots, and placing/reading slot 53
/// replicates to a second viewer opening the opposite half.
/// DETECTS: non-connecting chests, wrong menu type/slot count on double chest,
/// and split-half inventory desync.
#[tokio::test(start_paused = true)]
async fn double_chest_opens_generic_9x6_with_90_slots() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("OpenerA").await;
    let b = server.join("OpenerB").await;
    server
        .fixture_inventory(&a, &[(36, "chest", 2), (9, "stone", 4)])
        .await;
    a.send(out::move_pos_rot([2.5, 64.0, 2.5], 180.0, 20.0, true));
    server.tick(1).await;
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        1,
    ));
    a.send(out::use_item_on(
        0,
        [3, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        2,
    ));
    server
        .until(&a, 8, "both adjacent chest blocks placed", |state| {
            state
                .block([2, 64, 0])
                .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
                && state
                    .block([3, 64, 0])
                    .is_some_and(|id| vanilla::describe_state(id).starts_with("chest["))
        })
        .await;
    let st_left = vanilla::describe_state(a.st().block([2, 64, 0]).unwrap());
    let st_right = vanilla::describe_state(a.st().block([3, 64, 0]).unwrap());
    assert!(
        !st_left.contains("type=single") && !st_right.contains("type=single"),
        "adjacent chests must connect into double chest: [2,64,0]={st_left}, [3,64,0]={st_right}"
    );

    a.send(out::use_item_on(
        0,
        [2, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        3,
    ));
    server
        .until(&a, 8, "OpenerA opens generic_9x6 with 90 slots", |state| {
            state
                .window
                .is_some_and(|(_, menu)| menu == vanilla::menu("generic_9x6"))
                && state.window_items.len() == 90
        })
        .await;
    b.send(out::use_item_on(
        0,
        [3, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        1,
    ));
    server
        .until(
            &b,
            8,
            "OpenerB opens opposite half as generic_9x6",
            |state| {
                state
                    .window
                    .is_some_and(|(_, menu)| menu == vanilla::menu("generic_9x6"))
                    && state.window_items.len() == 90
            },
        )
        .await;

    // 54 double-chest slots + main inventory slot 0 -> menu slot 54.
    click_chest(&a, 54);
    server.settle().await;
    server.tick(1).await;
    click_chest(&a, 53);
    server.settle().await;
    server.tick(2).await;
    assert_eq!(b.st().window_items[53].name(), "stone");
    assert_eq!(b.st().window_items[53].count, 4);
    a.assert_healthy();
    b.assert_healthy();
}

async fn step_to(server: &Server, client: &Client, target: [f64; 3], on_ground: bool) {
    let mut cur = client.position();
    for _ in 0..40 {
        let dx = target[0] - cur[0];
        let dy = target[1] - cur[1];
        let dz = target[2] - cur[2];
        let dist = (dx * dx + dy * dy + dz * dz).sqrt();
        if dist <= 1.0 {
            client.move_to(target, on_ground);
            server.tick(1).await;
            return;
        }
        cur = [cur[0] + dx / dist, cur[1] + dy / dist, cur[2] + dz / dist];
        client.move_to(cur, on_ground);
        server.tick(1).await;
    }
}

/// VANILLA: `LivingEntity.drop` spawns an `ItemEntity` with `pickupDelay=40`.
/// `ItemEntity.playerTouch` (`unz/net/minecraft/world/entity/item/ItemEntity.java:356-374`)
/// awards the stack to at most one player once `pickupDelay == 0`, broadcasts
/// `ClientboundTakeItemEntityPacket`, and discards the item entity.
/// EXPECT: dropping diamonds and moving two players onto the item after 40 ticks
/// results in exactly one winner with total diamonds conserved (no duplication/loss)
/// and the item entity removed.
/// DETECTS: item duplication on simultaneous pickup, missing TakeItemEntity, or
/// persistent ghost item entity after pickup.
#[tokio::test(start_paused = true)]
async fn contested_ground_item_pickup_has_exactly_one_winner() {
    let server = Server::start(Spec::survival()).await;
    let dropper = server.join("Dropper").await;
    let contender = server.join("Contender").await;
    let spawn = dropper.position();
    step_to(
        &server,
        &dropper,
        [spawn[0] + 4.0, spawn[1], spawn[2]],
        true,
    )
    .await;
    step_to(
        &server,
        &contender,
        [spawn[0] + 4.0, spawn[1], spawn[2] + 3.0],
        true,
    )
    .await;
    server
        .fixture_inventory(&dropper, &[(36, "diamond", 3)])
        .await;
    let item_type = vanilla::entity_type("item");
    dropper.send(out::player_action(out::DROP_ALL_ITEMS, [0, 0, 0], 0, 0));
    server
        .until(&contender, 8, "dropped item entity paired", |state| {
            state.entities.values().any(|e| e.kind == item_type)
        })
        .await;
    let item_id = {
        let st = contender.st();
        let (&id, _) = st
            .entities
            .iter()
            .find(|(_, e)| e.kind == item_type)
            .unwrap();
        id
    };
    step_to(
        &server,
        &dropper,
        [spawn[0] + 7.0, spawn[1], spawn[2]],
        true,
    )
    .await;
    step_to(
        &server,
        &contender,
        [spawn[0] + 1.0, spawn[1], spawn[2] + 3.0],
        true,
    )
    .await;
    server.tick(42).await;

    let item_pos = contender
        .st()
        .entities
        .get(&item_id)
        .expect("dropped item still present after wait")
        .pos;
    let marks = (dropper.mark(), contender.mark());
    // Step both players simultaneously tick-by-tick toward opposite sides of the item
    // so neither reaches the item ahead of the other.
    let target_d = [item_pos[0] + 0.4, spawn[1], item_pos[2]];
    let target_c = [item_pos[0] - 0.4, spawn[1], item_pos[2]];
    let mut cur_d = dropper.position();
    let mut cur_c = contender.position();
    for _ in 0..40 {
        let adv = |cur: &mut [f64; 3], tgt: [f64; 3], client: &Client| -> bool {
            let d = [tgt[0] - cur[0], tgt[1] - cur[1], tgt[2] - cur[2]];
            let dist = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            if dist <= 1.0 {
                *cur = tgt;
                client.move_to(tgt, true);
                true
            } else {
                *cur = [
                    cur[0] + d[0] / dist,
                    cur[1] + d[1] / dist,
                    cur[2] + d[2] / dist,
                ];
                client.move_to(*cur, true);
                false
            }
        };
        let done_d = adv(&mut cur_d, target_d, &dropper);
        let done_c = adv(&mut cur_c, target_c, &contender);
        server.tick(1).await;
        if done_d && done_c {
            break;
        }
    }
    assert!(
        (dropper.position()[2] - item_pos[2]).abs() < 1.5
            && (contender.position()[2] - item_pos[2]).abs() < 1.5,
        "players should stand beside item_pos={item_pos:?}: Dropper={:?}, Contender={:?}",
        dropper.position(),
        contender.position()
    );
    server
        .until(&dropper, 10, "item picked up and removed", |state| {
            !state.entities.contains_key(&item_id)
        })
        .await;
    server.settle().await;
    server.tick(2).await;

    let count_diamonds = |c: &Client| -> i32 {
        c.st()
            .inventory
            .iter()
            .filter(|s| s.name() == "diamond")
            .map(|s| s.count)
            .sum()
    };
    let d_count = count_diamonds(&dropper);
    let c_count = count_diamonds(&contender);
    assert_eq!(
        d_count + c_count,
        3,
        "exact conservation: Dropper={d_count}, Contender={c_count}"
    );
    assert!(
        (d_count == 3 && c_count == 0) || (d_count == 0 && c_count == 3),
        "single-stack pickup must have one winner: Dropper={d_count}, Contender={c_count}"
    );
    let take_ids: Vec<(i32, i32, i32)> = dropper
        .events_since(marks.0)
        .iter()
        .filter_map(|e| match e.pkt {
            crate::vanilla_likeness::harness::packets::Cb::TakeItem {
                item,
                collector,
                amount,
            } if item == item_id => Some((item, collector, amount)),
            _ => None,
        })
        .collect();
    let winner_entity = if d_count == 3 {
        dropper.entity()
    } else {
        contender.entity()
    };
    assert!(
        take_ids
            .iter()
            .any(|&(_, col, amt)| col == winner_entity && amt == 3),
        "expected TakeItem for winner #{winner_entity} x3; saw {take_ids:?}\nDropper:\n{}\nContender:\n{}",
        fmt_events(&dropper.events_since(marks.0)),
        fmt_events(&contender.events_since(marks.1)),
    );
    dropper.assert_healthy();
    contender.assert_healthy();
}

/// VANILLA: `AbstractFurnaceBlockEntity` exposes `MenuType.FURNACE` (`0=input`,
/// `1=fuel`, `2=output` + 36 inventory slots = 39 slots) and 4 `ContainerData`
/// fields (`0=litTimeRemaining`, `1=litTotalTime`, `2=cookingTimer`,
/// `3=cookingTotalTime=200`), synced to every open viewer.
/// EXPECT: when ViewerA inserts `raw_iron` and `coal` while ViewerB also holds
/// the furnace open, ViewerB receives rising `ContainerSetData(prop=2)` progress
/// and sees `iron_ingot` in output slot 2 after 200 ticks.
/// DETECTS: private/non-shared furnace menus, missing ContainerData sync, or
/// broken multi-viewer output replication.
#[tokio::test(start_paused = true)]
async fn two_players_viewing_same_furnace_see_shared_smelting_progress() {
    let server = Server::start(Spec::survival()).await;
    let a = server.join("SmelterA").await;
    let b = server.join("SmelterB").await;
    server
        .fixture_inventory(
            &a,
            &[(36, "furnace", 1), (9, "raw_iron", 1), (10, "coal", 1)],
        )
        .await;
    a.send(out::use_item_on(
        0,
        [2, 63, 0],
        1,
        [0.5, 1.0, 0.5],
        false,
        0,
    ));
    server
        .until(&a, 8, "placed furnace block", |state| {
            state
                .block([2, 64, 0])
                .is_some_and(|id| vanilla::describe_state(id).starts_with("furnace["))
        })
        .await;
    let furnace_menu = vanilla::menu("furnace");
    a.send(out::use_item_on(
        0,
        [2, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        1,
    ));
    b.send(out::use_item_on(
        0,
        [2, 64, 0],
        4,
        [0.0, 0.5, 0.5],
        false,
        1,
    ));
    server
        .until(&a, 8, "SmelterA furnace menu", |state| {
            state.window.is_some_and(|(_, m)| m == furnace_menu) && state.window_items.len() == 39
        })
        .await;
    server
        .until(&b, 8, "SmelterB furnace menu", |state| {
            state.window.is_some_and(|(_, m)| m == furnace_menu) && state.window_items.len() == 39
        })
        .await;

    // Deposit raw_iron (menu slot 3 -> slot 0) and coal (menu slot 4 -> slot 1).
    click_chest(&a, 3);
    server.settle().await;
    server.tick(1).await;
    click_chest(&a, 0);
    server.settle().await;
    server.tick(1).await;
    click_chest(&a, 4);
    server.settle().await;
    server.tick(1).await;
    click_chest(&a, 1);
    server.settle().await;
    server.tick(2).await;

    let mark_b = b.mark();
    server.tick(10).await;
    let mid_b = b.events_since(mark_b);
    let saw_progress = mid_b.iter().any(|e| {
        matches!(
            e.pkt,
            crate::vanilla_likeness::harness::packets::Cb::ContainerData { prop: 2, value, .. } if value > 0
        )
    });
    assert!(
        saw_progress,
        "second furnace viewer must see ContainerData cooking progress (prop=2 > 0):\n{}",
        fmt_events(&mid_b)
    );

    server.tick(200).await;
    assert_eq!(a.st().window_items[2].name(), "iron_ingot");
    assert_eq!(a.st().window_items[2].count, 1);
    assert_eq!(b.st().window_items[2].name(), "iron_ingot");
    assert_eq!(b.st().window_items[2].count, 1);
    a.assert_healthy();
    b.assert_healthy();
}
