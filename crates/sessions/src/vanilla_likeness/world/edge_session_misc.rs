//! Client commands, bundle selection, pick-item, view-distance clamping,
//! the client-loaded timeout boundary and the idle kick (`edge_session`).
//! Status: awaiting independent validation.
//!
//! VANILLA (paths relative to `unz/net/minecraft/`):
//! - `ServerGamePacketListenerImpl.handleClientCommand` (2185-2218):
//!   PERFORM_RESPAWN returns early while `getHealth() > 0` (not won game);
//!   REQUEST_GAMERULE_VALUES sends `ClientboundGameRuleValuesPacket` only
//!   with `COMMANDS_GAMEMASTER` (`sendGameRuleValues`, otherwise just a log
//!   line). `ServerboundClientCommandPacket` reads the action with
//!   `readEnum` over 3 constants: ordinal 3 throws during decoding.
//! - `ServerboundSelectBundleItemPacket` constructor throws
//!   `IllegalArgumentException` for `selectedItemIndex < -1` (decode
//!   failure); `AbstractContainerMenu.setSelectedBundleItemIndex` ignores
//!   slot indices outside `[0, slots.size())`.
//! - `handlePickItemFromBlock` (731-751): requires
//!   `isWithinBlockInteractionRange(pos, 1.0)` =
//!   `new AABB(pos).distanceToSqr(eye) < (4.5 + 1.0)^2` (strict; eye height
//!   1.62, `world/entity/Avatar.java`), then `tryPickItem(cloneItem)`
//!   (805-823): a matching hotbar slot becomes selected; a matching main
//!   inventory slot is swapped into `getSuitableHotbarSlot()` (first empty
//!   hotbar slot from the selected one); otherwise survival changes nothing.
//!   In every in-range case it sends `ClientboundSetHeldSlotPacket(selected)`
//!   and `inventoryMenu.broadcastChanges()`.
//! - `handlePickItemFromEntity` (783-803): range
//!   `isWithinEntityInteractionRange(entity, 3.0)` (3 + 3 blocks to the
//!   AABB), `Mob.getPickResult` = the spawn egg.
//! - `server/level/ChunkMap.java` `getPlayerViewDistance` (915-917):
//!   `Mth.clamp(requestedViewDistance, 2, serverViewDistance)`;
//!   `ClientInformation` reads the view distance with `readByte` (signed);
//!   tracking changes on the next section change (`move` ->
//!   `updateChunkTracking`) to `ChunkTrackingView.Positioned(center, d)`
//!   whose `contains(x, z)` is `isWithinDistance(..., true)` (buffer 2).
//! - Client-loaded gate: the listener constructor sets
//!   `clientLoadedTimeoutTimer = 60`; `ServerPlayer.tick` calls
//!   `tickClientLoadTimeout` once per tick; `handleMovePlayer` applies a
//!   position only when `hasClientLoaded()` (timer <= 0).
//! - Idle: `ServerGamePacketListenerImpl.tick` (320-322) disconnects with
//!   `multiplayer.disconnect.idling` once
//!   `Util.getMillis() - lastActionTime > minutes * 60000`, for operators
//!   too; `/setidletimeout <minutes>` (`SetPlayerIdleTimeoutCommand`, ADMINS)
//!   replies `commands.setidletimeout.success[<minutes>]`. Keep-alive replies
//!   do not call `resetLastActionTime`; chat and commands do (`tryHandleChat`).
use super::edge_session_support::*;
use crate::vanilla_likeness::harness::backend::Backend;
use crate::vanilla_likeness::harness::codec::Rd;
use crate::vanilla_likeness::harness::packets::{Cb, out};
use crate::vanilla_likeness::harness::{AutoReply, Client, Server, Spec, fmt_events};
use crate::vanilla_likeness::vanilla::play_cb as cb;
use std::collections::{BTreeMap, BTreeSet};

/// VANILLA: `handleClientCommand` PERFORM_RESPAWN guard.
/// EXPECT: a living player's respawn request sends no Respawn, no
/// PlayerPosition and no Login-like resync; the connection stays healthy.
/// DETECTS: respawning (and teleporting) living players on request.
async fn respawn_while_alive(b: &Backend) {
    let c = b.join("AliveRespawn").await;
    settle(b).await;
    let m = c.mark();
    c.send(out::client_command(0));
    settle(b).await;
    pass(b, 3).await;
    let ev = c.events_since(m);
    assert!(
        !ev.iter()
            .any(|e| matches!(e.pkt, Cb::Respawn { .. } | Cb::PlayerPosition { .. })),
        "{}",
        fmt_events(&ev)
    );
    assert_connected(&c, m);
}

fn gamerule_values(c: &Client, mark: usize) -> Vec<BTreeMap<String, String>> {
    c.events_since(mark)
        .iter()
        .filter(|e| e.id == cb::GAME_RULE_VALUES)
        .map(|e| {
            // `ByteBufCodecs.map(HashMap::new, ResourceKey.streamCodec, STRING_UTF8)`.
            let mut r = Rd::new(&e.raw);
            let n = r.varint().expect("map size");
            let m = (0..n)
                .map(|_| (r.string().expect("key"), r.string().expect("value")))
                .collect();
            r.finish().expect("trailing bytes");
            m
        })
        .collect()
}

/// VANILLA: `sendGameRuleValues` permission check.
/// EXPECT: a non-operator's REQUEST_GAMERULE_VALUES (ordinal 2) gets no
/// packet; after `/op` the same request gets one GameRuleValues packet with
/// `minecraft:keep_inventory` = "false" (default).
/// DETECTS: leaking game rules to non-operators or no response to operators.
async fn gamerule_values_request(b: &Backend) {
    let c = b.join("RuleAsker").await;
    let m = c.mark();
    c.send(out::client_command(2));
    settle(b).await;
    pass(b, 3).await;
    assert!(
        gamerule_values(&c, m).is_empty(),
        "non-operator received game rules"
    );
    assert_connected(&c, m);
    op(b, &c, "RuleAsker").await;
    let m = c.mark();
    c.send(out::client_command(2));
    wait_for(b, &c, 10, "GameRuleValues", |st| {
        st.events[m..].iter().any(|e| e.id == cb::GAME_RULE_VALUES)
    })
    .await;
    let got = gamerule_values(&c, m);
    assert_eq!(got.len(), 1);
    assert_eq!(
        got[0].get("minecraft:keep_inventory").map(String::as_str),
        Some("false")
    );
}

/// VANILLA: `readEnum` on a 3-constant enum; `IdDispatchCodec` wrapping.
/// EXPECT: ClientCommand action 3 disconnects with the decoder failure for
/// `serverbound/minecraft:client_command`.
/// DETECTS: ignoring unknown actions instead of failing the packet.
async fn client_command_bad_action(b: &Backend) {
    let c = b.join("BadAction").await;
    let m = c.mark();
    c.send(out::client_command(3));
    wait_for(b, &c, 10, "disconnect", |st| st.closed.is_some()).await;
    assert_kicked(&c, m, &decode_failure("client_command"));
}

/// VANILLA: `ServerboundSelectBundleItemPacket` and
/// `setSelectedBundleItemIndex` bounds.
/// EXPECT: (slot 36, index -1) and (slot 9999, index 0) are accepted
/// silently; index -2 disconnects with the decoder failure for
/// `serverbound/minecraft:bundle_item_selected`.
/// DETECTS: accepting indices below -1, or kicking for an out-of-range slot.
async fn bundle_selection_bounds(b: &Backend) {
    let c = b.join("BundleSel").await;
    let m = c.mark();
    c.send_all(vec![select_bundle(36, -1), select_bundle(9999, 0)]);
    settle(b).await;
    pass(b, 2).await;
    assert_connected(&c, m);
    c.send(select_bundle(36, -2));
    wait_for(b, &c, 10, "disconnect", |st| st.closed.is_some()).await;
    assert_kicked(&c, m, &decode_failure("bundle_item_selected"));
}

/// Replaces the inventory with `(menu slot, item, count)` entries.
async fn set_inventory(b: &Backend, c: &Client, name: &str, slots: &[(usize, &str, i32)]) {
    match b {
        Backend::SmolMc(s) => s.fixture_inventory(c, slots).await,
        Backend::Stock(s) => {
            s.clear(name).await;
            for &(slot, item, n) in slots {
                let target = match slot {
                    36..=44 => format!("hotbar.{}", slot - 36),
                    9..=35 => format!("inventory.{}", slot - 9),
                    _ => panic!("test design: slot {slot}"),
                };
                s.run(
                    &format!("item replace entity {name} {target} with minecraft:{item} {n}"),
                    "Replaced ",
                )
                .await;
            }
            s.quiet().await;
        }
    }
    pass(b, 2).await;
}

/// Moves the player to the block centre `(floor(x)+0.5, y, floor(z)+0.5)`
/// (+`dx`) and returns that position.
async fn place_at(b: &Backend, c: &Client, name: &str, dx: f64) -> [f64; 3] {
    let p = position(b, c).await;
    let to = [p[0].floor() + 0.5 + dx, p[1], p[2].floor() + 0.5];
    b.move_player(c, name, to, None).await;
    settle(b).await;
    to
}

fn held_and_slots(c: &Client, m: usize) -> (Vec<i32>, BTreeMap<i16, (String, i32)>) {
    let ev = c.events_since(m);
    let held = ev
        .iter()
        .filter_map(|e| match e.pkt {
            Cb::HeldSlot { slot } => Some(slot),
            _ => None,
        })
        .collect();
    let slots = ev
        .iter()
        .filter_map(|e| match &e.pkt {
            Cb::ContainerSlot {
                window: 0,
                slot,
                item,
                ..
            } => Some((*slot, (item.name().to_owned(), item.count))),
            _ => None,
        })
        .collect();
    (held, slots)
}

/// VANILLA: `handlePickItemFromBlock` / `tryPickItem` (module doc).
/// EXPECT, survival, selected slot 0, stone block 4.5 blocks from the eye
/// (same y/z cell): (a) stone in hotbar 4 -> SetHeldSlot(4), no slot
/// change; (b) dirt in hotbar 0 and stone in inventory slot 20 ->
/// SetHeldSlot(1) (first empty hotbar slot from 0), menu slot 37 = stone,
/// menu slot 20 = empty; (c) no stone anywhere -> SetHeldSlot(0) and no
/// slot change; (d) block at exactly 5.5 -> nothing at all; moving 0.25
/// closer (5.25) -> SetHeldSlot(4).
/// DETECTS: no pick handler, creative-style item creation in survival,
/// swapping into the selected slot instead of a free one, `<=` range, or
/// not resyncing the held slot.
async fn pick_block_scenario(b: &Backend) {
    // `move_player` / `summon_mob` step ticks on stock (`tick step` needs `tick freeze`).
    b.freeze().await;
    let name = "Picker";
    let c = b.join(name).await;
    let p = place_at(b, &c, name, 0.0).await;
    let y = (p[1] + 1.62).floor() as i32;
    let (x0, z0) = (p[0].floor() as i32, p[2].floor() as i32);
    let near = [x0 + 5, y, z0];
    let edge = [x0 + 6, y, z0];
    b.set_block(near, "stone", &[]).await;
    b.set_block(edge, "stone", &[]).await;
    pass(b, 2).await;
    let stone = |n| ("stone".to_owned(), n);
    let empty = || ("air".to_owned(), 0);
    // (a)
    set_inventory(b, &c, name, &[(40, "stone", 1)]).await;
    let m = c.mark();
    c.send(pick_block(near, false));
    settle(b).await;
    pass(b, 2).await;
    assert_eq!(
        held_and_slots(&c, m),
        (vec![4], BTreeMap::new()),
        "(a) hotbar match"
    );
    // (b)
    c.send(out::set_carried_item(0));
    set_inventory(b, &c, name, &[(36, "dirt", 1), (20, "stone", 1)]).await;
    let m = c.mark();
    c.send(pick_block(near, false));
    settle(b).await;
    pass(b, 2).await;
    assert_eq!(
        held_and_slots(&c, m),
        (vec![1], BTreeMap::from([(20, empty()), (37, stone(1))])),
        "(b) main-inventory match"
    );
    // (c)
    c.send(out::set_carried_item(0));
    set_inventory(b, &c, name, &[]).await;
    let m = c.mark();
    c.send(pick_block(near, false));
    settle(b).await;
    pass(b, 2).await;
    assert_eq!(
        held_and_slots(&c, m),
        (vec![0], BTreeMap::new()),
        "(c) no match"
    );
    // (d)
    set_inventory(b, &c, name, &[(40, "stone", 1)]).await;
    let m = c.mark();
    c.send(pick_block(edge, false));
    settle(b).await;
    pass(b, 2).await;
    assert_eq!(
        held_and_slots(&c, m),
        (vec![], BTreeMap::new()),
        "(d) distance exactly 5.5"
    );
    place_at(b, &c, name, 0.25).await;
    let m = c.mark();
    c.send(pick_block(edge, false));
    settle(b).await;
    pass(b, 2).await;
    assert_eq!(held_and_slots(&c, m).0, vec![4], "(d) distance 5.25");
    c.assert_healthy();
}

/// VANILLA: `handlePickItemFromEntity` (module doc).
/// EXPECT: a cow 4 blocks away with `cow_spawn_egg` in hotbar 3 ->
/// SetHeldSlot(3); a cow 10 blocks away -> nothing; an unknown entity id ->
/// nothing.
/// DETECTS: ignoring entity picks, no range check, or kicking for unknown ids.
async fn pick_entity_scenario(b: &Backend) {
    // `move_player` / `summon_mob` step ticks on stock (`tick step` needs `tick freeze`).
    b.freeze().await;
    let name = "EntPicker";
    let c = b.join(name).await;
    let p = place_at(b, &c, name, 0.0).await;
    let near = b.summon_mob(&c, "cow", [p[0] + 4.0, p[1], p[2]]).await;
    let far = b.summon_mob(&c, "cow", [p[0] + 10.0, p[1], p[2]]).await;
    set_inventory(b, &c, name, &[(39, "cow_spawn_egg", 1)]).await;
    for (id, want) in [(far, vec![]), (i32::MAX - 7, vec![]), (near, vec![3])] {
        let m = c.mark();
        c.send(pick_entity(id, false));
        settle(b).await;
        pass(b, 2).await;
        assert_eq!(held_and_slots(&c, m).0, want, "entity {id}");
    }
    c.assert_healthy();
}

fn tracked_square(center: (i32, i32), view: i32) -> BTreeSet<(i32, i32)> {
    // `ChunkTrackingView.isWithinDistance(cx, cz, view, x, z, true)`.
    let mut out = BTreeSet::new();
    for x in center.0 - view - 3..=center.0 + view + 3 {
        for z in center.1 - view - 3..=center.1 + view + 3 {
            let dx = ((x - center.0).abs() - 2).max(0) as i64;
            let dz = ((z - center.1).abs() - 2).max(0) as i64;
            if dx * dx + dz * dz < (view as i64) * (view as i64) {
                out.insert((x, z));
            }
        }
    }
    out
}

/// VANILLA: `getPlayerViewDistance` clamp (module doc).
/// EXPECT: after requesting view distance -1, 0 or 1 and crossing into the
/// next chunk west, the held chunks are exactly the radius-2 view (a 7x7
/// square); requesting 3 gives exactly the radius-3 view (9x9).
/// DETECTS: no lower clamp (radius 0/1 views, or a negative byte read as
/// 255), or ignoring the request.
async fn view_distance_clamp(b: &Backend) {
    for (i, (requested, effective)) in [(-1i8, 2), (0, 2), (1, 2), (3, 3)].into_iter().enumerate() {
        let c = b.join(&format!("View{i}")).await;
        let p = position(b, &c).await;
        let (cx, cz) = ((p[0].floor() as i32) >> 4, (p[2].floor() as i32) >> 4);
        let want = tracked_square((cx - 1, cz), effective);
        let want2 = want.clone();
        wait_for(b, &c, 200, "initial chunks", move |st| {
            want2.iter().all(|k| st.chunks.contains_key(k))
        })
        .await;
        c.send(client_info(Info {
            view: requested,
            ..Info::default()
        }));
        settle(b).await;
        pass(b, 1).await;
        let to = [(cx * 16) as f64 - 0.5, p[1], p[2]];
        c.st().position = Some(to);
        c.send_all(vec![out::move_pos(to, true), out::client_tick_end()]);
        let want3 = want.clone();
        wait_for(
            b,
            &c,
            40,
            "chunks forgotten to the clamped view",
            move |st| st.chunks.keys().copied().collect::<BTreeSet<_>>() == want3,
        )
        .await;
        c.assert_healthy();
        c.disconnect().await;
        settle(b).await;
    }
}

/// VANILLA: idle kick (module doc).
/// EXPECT: after an operator runs `/setidletimeout 1` and stays idle
/// (keep-alive replies only), it is disconnected with
/// `multiplayer.disconnect.idling` (operators are not exempt; on SmolMC
/// exactly 1201 ticks after the command, the first tick with
/// `elapsed > 60000 ms`), while a player who chats every 200 ticks stays.
/// DETECTS: no idle kick, exempting operators, counting keep-alive as
/// activity, or `>=` instead of `>`.
async fn idle_timeout(b: &Backend) {
    let idle = b.join("IdleOp").await;
    let active = b.join("IdleActive").await;
    op(b, &idle, "IdleOp").await;
    let m = idle.mark();
    let am = active.mark();
    let sent = smol(b).map(Server::now);
    idle.send(out::chat_command("setidletimeout 1"));
    wait_for(b, &idle, 10, "setidletimeout reply", |st| {
        st.events[m..].iter().any(|e| {
            matches!(&e.pkt, Cb::SystemChat { text, .. } if text.plain() == "commands.setidletimeout.success[1]")
        })
    })
    .await;
    for _ in 0..8 {
        if idle.st().closed.is_some() {
            break;
        }
        active.send(chat("still_here"));
        pass(b, 200).await;
    }
    assert_kicked(&idle, m, "multiplayer.disconnect.idling");
    if let Some(t) = sent {
        let at: Vec<u64> = idle
            .events_since(m)
            .iter()
            .filter(|e| matches!(e.pkt, Cb::Disconnect { .. }))
            .map(|e| e.tick)
            .collect();
        assert_eq!(at, [t + 1201], "idle kick tick");
    }
    assert_connected(&active, am);
}

dual! {
    respawn_request_while_alive_is_ignored
        / stock_respawn_request_while_alive_is_ignored => respawn_while_alive();
    gamerule_values_request_requires_gamemaster
        / stock_gamerule_values_request_requires_gamemaster => gamerule_values_request();
    client_command_unknown_action_disconnects_with_decode_failure
        / stock_client_command_unknown_action_disconnects_with_decode_failure => client_command_bad_action();
    bundle_selection_index_below_minus_one_disconnects_out_of_range_slot_ignored
        / stock_bundle_selection_index_below_minus_one_disconnects_out_of_range_slot_ignored => bundle_selection_bounds();
    pick_item_from_block_hotbar_inventory_absent_and_range_boundary
        / stock_pick_item_from_block_hotbar_inventory_absent_and_range_boundary => pick_block_scenario();
    pick_item_from_entity_selects_spawn_egg_within_range_only
        / stock_pick_item_from_entity_selects_spawn_egg_within_range_only => pick_entity_scenario();
    client_view_distance_below_two_is_clamped_to_two
        / stock_client_view_distance_below_two_is_clamped_to_two => view_distance_clamp();
    idle_timeout_kicks_idle_operator_and_spares_active_player
        / stock_idle_timeout_kicks_idle_operator_and_spares_active_player => idle_timeout();
}

/// VANILLA: client-loaded gate (module doc). The Login packet is sent from
/// `placeNewPlayer` right after the listener (timer 60) is created; ticks
/// L+1 ... L+60 decrement it, so a move handled before tick L+60 (sent at
/// L+59) is ignored and one handled after tick L+60 (sent at L+60) moves the
/// player.
/// EXPECT: `gated = true`: the watcher still sees the spawn position after
/// the move sent at L+59; `gated = false`: the watcher sees the new position.
/// DETECTS: a 59- or 61-tick timeout, or timing from the first tick end.
/// LIMITS: SmolMC only (stock ticks players in real time).
async fn load_timeout_boundary(gated: bool) {
    let server = Server::start(Spec::survival()).await;
    let watcher = server.join("LoadWatch").await;
    let c = server
        .connect(
            "LoadEdge",
            AutoReply {
                player_loaded: false,
                ..AutoReply::default()
            },
        )
        .await;
    server
        .until(&c, 20, "login", |st| {
            st.entity != 0 && st.position.is_some()
        })
        .await;
    let id = c.entity();
    let login = c
        .events_since(0)
        .iter()
        .find(|e| matches!(e.pkt, Cb::Login { .. }))
        .unwrap()
        .tick;
    server
        .until(&watcher, 20, "watcher tracks mover", |st| {
            st.entities.contains_key(&id)
        })
        .await;
    let at = login + if gated { 59 } else { 60 };
    assert!(
        server.now() <= at,
        "test design: setup took until tick {}",
        server.now()
    );
    server.tick(at - server.now()).await;
    let p = c.position();
    let to = [p[0] + 1.0, p[1], p[2]];
    c.send_all(vec![out::move_pos(to, true), out::client_tick_end()]);
    server.settle().await;
    server.tick(3).await;
    let seen = watcher.st().entities.get(&id).map(|e| e.pos);
    assert_eq!(
        seen,
        Some(if gated { p } else { to }),
        "move sent at login+{}",
        at - login
    );
    c.assert_healthy();
}

#[tokio::test(start_paused = true)]
async fn move_one_tick_before_load_timeout_is_ignored() {
    load_timeout_boundary(true).await;
}

#[tokio::test(start_paused = true)]
async fn move_at_load_timeout_is_applied() {
    load_timeout_boundary(false).await;
}
